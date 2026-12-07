//! Density function graph: parsed from worldgen JSON into an arena, wired to seeded noises,
//! and evaluated with NoiseChunk-like caching (flat_cache / cache_2d / cache_once).

use crate::noise::{BlendedNoise, EndIslands, NoiseParams, NormalNoise};
use crate::pack::Registry;
use crate::quirks::Quirks;
use crate::rng::{AnyRng, LegacyRandom, Positional};
use anyhow::{anyhow, Result};
use serde_json::Value;
use std::collections::HashMap;

pub type NodeId = u32;

#[derive(Clone, Copy, Debug)]
pub enum Unary {
    Abs,
    Square,
    Cube,
    HalfNegative,
    QuarterNegative,
    Squeeze,
}

#[derive(Clone, Copy, Debug)]
pub enum Binary {
    Add,
    Mul,
    Min,
    Max,
}

#[derive(Clone, Debug)]
pub enum Node {
    Const(f64),
    Binary(Binary, NodeId, NodeId),
    Unary(Unary, NodeId),
    Clamp(NodeId, f64, f64),
    YGradient {
        from_y: i32,
        to_y: i32,
        from_v: f64,
        to_v: f64,
    },
    Noise {
        noise: u32,
        xz: f64,
        y: f64,
    },
    ShiftedNoise {
        sx: NodeId,
        sy: NodeId,
        sz: NodeId,
        xz: f64,
        y: f64,
        noise: u32,
    },
    ShiftA(u32),
    ShiftB(u32),
    Shift(u32),
    Weird {
        input: NodeId,
        noise: u32,
        type1: bool,
    },
    RangeChoice {
        input: NodeId,
        min: f64,
        max: f64,
        inside: NodeId,
        outside: NodeId,
    },
    Spline(u32),
    Blended(u32),
    EndIslands,
    FlatCache(NodeId),
    Cache2d(NodeId),
    CacheOnce(NodeId),
    Pass(NodeId),
    /// tectonic:config_noise and similar: noise(x*scale + sx, 0, z*scale + sz)
    ScaledShiftNoise {
        noise: u32,
        sx: NodeId,
        sz: NodeId,
        scale: f64,
    },
}

#[derive(Clone, Debug)]
pub enum SplineValue {
    Const(f32),
    Spline(u32),
}

#[derive(Clone, Debug)]
pub struct Spline {
    coord: NodeId,
    locations: Vec<f32>,
    values: Vec<SplineValue>,
    derivatives: Vec<f32>,
}

pub struct Graph {
    pub nodes: Vec<Node>,
    noises: Vec<NormalNoise>,
    splines: Vec<Spline>,
    blended: Vec<BlendedNoise>,
    end_islands: Option<EndIslands>,
    pub warnings: Vec<String>,
}

/// Per-thread evaluation scratch: one cache slot per node.
pub struct Ctx {
    keys: Vec<u64>,
    vals: Vec<f64>,
    /// last biome leaf found (see ParamList::find)
    pub biome_hint: u32,
}

const EMPTY: u64 = u64::MAX;

impl Ctx {
    pub fn new(g: &Graph) -> Self {
        Self {
            keys: vec![EMPTY; g.nodes.len()],
            vals: vec![0.0; g.nodes.len()],
            biome_hint: u32::MAX,
        }
    }
}

#[inline]
fn key2(x: i32, z: i32) -> u64 {
    ((x as u32 as u64) << 32) | (z as u32 as u64)
}
#[inline]
fn key3(x: i32, y: i32, z: i32) -> u64 {
    // y range is small; fold it into the high bits
    (((x as u32 as u64) << 32) | (z as u32 as u64))
        ^ ((y as i64 as u64).wrapping_mul(0x9E3779B97F4A7C15))
}

fn clamped_map(v: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    let t = (v - a) / (b - a);
    crate::noise::clamped_lerp(c, d, t)
}

impl Graph {
    #[inline]
    pub fn eval(&self, id: NodeId, x: i32, y: i32, z: i32, c: &mut Ctx) -> f64 {
        match &self.nodes[id as usize] {
            Node::Const(v) => *v,
            Node::Binary(op, a, b) => {
                let av = self.eval(*a, x, y, z, c);
                match op {
                    Binary::Add => av + self.eval(*b, x, y, z, c),
                    Binary::Mul => {
                        if av == 0.0 {
                            0.0
                        } else {
                            av * self.eval(*b, x, y, z, c)
                        }
                    }
                    Binary::Min => av.min(self.eval(*b, x, y, z, c)),
                    Binary::Max => av.max(self.eval(*b, x, y, z, c)),
                }
            }
            Node::Unary(op, a) => {
                let d = self.eval(*a, x, y, z, c);
                match op {
                    Unary::Abs => d.abs(),
                    Unary::Square => d * d,
                    Unary::Cube => d * d * d,
                    Unary::HalfNegative => {
                        if d > 0.0 {
                            d
                        } else {
                            d * 0.5
                        }
                    }
                    Unary::QuarterNegative => {
                        if d > 0.0 {
                            d
                        } else {
                            d * 0.25
                        }
                    }
                    Unary::Squeeze => {
                        let e = d.clamp(-1.0, 1.0);
                        e / 2.0 - e * e * e / 24.0
                    }
                }
            }
            Node::Clamp(a, lo, hi) => self.eval(*a, x, y, z, c).clamp(*lo, *hi),
            Node::YGradient {
                from_y,
                to_y,
                from_v,
                to_v,
            } => clamped_map(y as f64, *from_y as f64, *to_y as f64, *from_v, *to_v),
            Node::Noise { noise, xz, y: ys } => {
                self.noises[*noise as usize].get(x as f64 * xz, y as f64 * ys, z as f64 * xz)
            }
            Node::ShiftedNoise {
                sx,
                sy,
                sz,
                xz,
                y: ys,
                noise,
            } => {
                let d = x as f64 * xz + self.eval(*sx, x, y, z, c);
                let e = y as f64 * ys + self.eval(*sy, x, y, z, c);
                let f = z as f64 * xz + self.eval(*sz, x, y, z, c);
                self.noises[*noise as usize].get(d, e, f)
            }
            Node::ShiftA(n) => {
                self.noises[*n as usize].get(x as f64 * 0.25, 0.0, z as f64 * 0.25) * 4.0
            }
            Node::ShiftB(n) => {
                self.noises[*n as usize].get(z as f64 * 0.25, x as f64 * 0.25, 0.0) * 4.0
            }
            Node::Shift(n) => {
                self.noises[*n as usize].get(x as f64 * 0.25, y as f64 * 0.25, z as f64 * 0.25)
                    * 4.0
            }
            Node::Weird {
                input,
                noise,
                type1,
            } => {
                let d = self.eval(*input, x, y, z, c);
                let e = if *type1 {
                    if d < -0.5 {
                        0.75
                    } else if d < 0.0 {
                        1.0
                    } else if d < 0.5 {
                        1.5
                    } else {
                        2.0
                    }
                } else if d < -0.75 {
                    0.5
                } else if d < -0.5 {
                    0.75
                } else if d < 0.5 {
                    1.0
                } else if d < 0.75 {
                    2.0
                } else {
                    3.0
                };
                e * self.noises[*noise as usize]
                    .get(x as f64 / e, y as f64 / e, z as f64 / e)
                    .abs()
            }
            Node::RangeChoice {
                input,
                min,
                max,
                inside,
                outside,
            } => {
                let d = self.eval(*input, x, y, z, c);
                if d >= *min && d < *max {
                    self.eval(*inside, x, y, z, c)
                } else {
                    self.eval(*outside, x, y, z, c)
                }
            }
            Node::Spline(s) => self.spline(*s, x, y, z, c) as f64,
            Node::Blended(b) => self.blended[*b as usize].compute(x, y, z),
            Node::EndIslands => match &self.end_islands {
                Some(e) => e.compute(x, z),
                None => 0.0,
            },
            Node::FlatCache(a) => {
                let qx = x >> 2;
                let qz = z >> 2;
                let k = key2(qx, qz);
                let i = id as usize;
                if c.keys[i] == k {
                    return c.vals[i];
                }
                let v = self.eval(*a, qx << 2, 0, qz << 2, c);
                c.keys[i] = k;
                c.vals[i] = v;
                v
            }
            Node::Cache2d(a) => {
                let k = key2(x, z);
                let i = id as usize;
                if c.keys[i] == k {
                    return c.vals[i];
                }
                let v = self.eval(*a, x, y, z, c);
                c.keys[i] = k;
                c.vals[i] = v;
                v
            }
            Node::CacheOnce(a) => {
                let k = key3(x, y, z);
                let i = id as usize;
                if c.keys[i] == k {
                    return c.vals[i];
                }
                let v = self.eval(*a, x, y, z, c);
                c.keys[i] = k;
                c.vals[i] = v;
                v
            }
            Node::Pass(a) => self.eval(*a, x, y, z, c),
            Node::ScaledShiftNoise {
                noise,
                sx,
                sz,
                scale,
            } => {
                let d = x as f64 * scale + self.eval(*sx, x, y, z, c);
                let f = z as f64 * scale + self.eval(*sz, x, y, z, c);
                self.noises[*noise as usize].get(d, 0.0, f)
            }
        }
    }

    fn spline(&self, s: u32, x: i32, y: i32, z: i32, c: &mut Ctx) -> f32 {
        let sp = &self.splines[s as usize];
        let f = self.eval(sp.coord, x, y, z, c) as f32;
        let locs = &sp.locations;
        // first index where f < locs[i], minus one
        let mut lo = 0usize;
        let mut hi = locs.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            if f < locs[mid] {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let i = lo as isize - 1;
        let n = locs.len() as isize - 1;
        let val = |g: &Graph, idx: usize, c: &mut Ctx| -> f32 {
            match &sp.values[idx] {
                SplineValue::Const(v) => *v,
                SplineValue::Spline(s2) => g.spline(*s2, x, y, z, c),
            }
        };
        if i < 0 {
            let v = val(self, 0, c);
            let d = sp.derivatives[0];
            return if d == 0.0 { v } else { v + d * (f - locs[0]) };
        }
        if i == n {
            let iu = n as usize;
            let v = val(self, iu, c);
            let d = sp.derivatives[iu];
            return if d == 0.0 { v } else { v + d * (f - locs[iu]) };
        }
        let iu = i as usize;
        let g = locs[iu];
        let h = locs[iu + 1];
        let k = (f - g) / (h - g);
        let l = sp.derivatives[iu];
        let m = sp.derivatives[iu + 1];
        let nv = val(self, iu, c);
        let o = val(self, iu + 1, c);
        let p = l * (h - g) - (o - nv);
        let q = -m * (h - g) + (o - nv);
        (nv + k * (o - nv)) + k * (1.0 - k) * (p + k * (q - p))
    }
}

/// Seeding context (RandomState equivalent).
pub struct Seeding {
    pub seed: i64,
    pub legacy: bool,
    pub positional: Positional,
}

impl Seeding {
    pub fn new(seed: i64, legacy: bool) -> Self {
        let mut r = AnyRng::new(seed, legacy);
        use crate::rng::Rng;
        let positional = r.fork_positional();
        Self {
            seed,
            legacy,
            positional,
        }
    }
}

/// Builds a graph from the registry, resolving references and seeding noises.
pub struct Builder<'a> {
    reg: &'a Registry,
    quirks: &'a Quirks,
    seeding: &'a Seeding,
    g: Graph,
    by_ref: HashMap<String, NodeId>,
    noise_by_id: HashMap<String, u32>,
    in_progress: Vec<String>,
    /// stack of "wrapped original" ids for lithostitched:wrapped_marker
    wrap_stack: Vec<String>,
}

fn norm(t: &str) -> String {
    if t.contains(':') {
        t.to_string()
    } else {
        format!("minecraft:{t}")
    }
}

impl<'a> Builder<'a> {
    pub fn new(reg: &'a Registry, quirks: &'a Quirks, seeding: &'a Seeding) -> Self {
        Self {
            reg,
            quirks,
            seeding,
            g: Graph {
                nodes: vec![],
                noises: vec![],
                splines: vec![],
                blended: vec![],
                end_islands: None,
                warnings: vec![],
            },
            by_ref: HashMap::new(),
            noise_by_id: HashMap::new(),
            in_progress: vec![],
            wrap_stack: vec![],
        }
    }

    pub fn finish(self) -> Graph {
        self.g
    }

    fn push(&mut self, n: Node) -> NodeId {
        self.g.nodes.push(n);
        (self.g.nodes.len() - 1) as NodeId
    }

    fn warn(&mut self, s: String) {
        if !self.g.warnings.contains(&s) {
            log::warn!("{s}");
            self.g.warnings.push(s);
        }
    }

    pub fn reference(&mut self, id: &str) -> Result<NodeId> {
        let id = norm(id);
        if let Some(n) = self.by_ref.get(&id) {
            return Ok(*n);
        }
        if self.in_progress.contains(&id) {
            return Err(anyhow!("cyclic density function reference {id}"));
        }
        self.in_progress.push(id.clone());
        let r = if let Some(wrapper) = self.quirks.wrapper_for(&id).cloned() {
            self.wrap_stack.push(id.clone());
            let r = self.parse(&wrapper);
            self.wrap_stack.pop();
            r
        } else {
            self.parse_original(&id)
        };
        self.in_progress.pop();
        let n = r?;
        self.by_ref.insert(id, n);
        Ok(n)
    }

    fn parse_original(&mut self, id: &str) -> Result<NodeId> {
        let v = self
            .reg
            .get("worldgen/density_function", id)
            .ok_or_else(|| anyhow!("missing density function {id}"))?
            .clone();
        self.parse(&v)
    }

    fn noise(&mut self, v: &Value) -> Result<u32> {
        let (key, params) = match v {
            Value::String(s) => {
                let id = norm(s);
                if let Some(n) = self.noise_by_id.get(&id) {
                    return Ok(*n);
                }
                let p = self
                    .reg
                    .get("worldgen/noise", &id)
                    .and_then(NoiseParams::from_json)
                    .ok_or_else(|| anyhow!("missing noise {id}"))?;
                (id, p)
            }
            other => {
                let p = NoiseParams::from_json(other).ok_or_else(|| anyhow!("bad inline noise"))?;
                (format!("inline:{}", self.g.noises.len()), p)
            }
        };
        let s = self.seeding;
        let nn = if s.legacy && key == "minecraft:temperature" {
            NormalNoise::create_legacy_nether(
                &mut LegacyRandom::new(s.seed),
                &NoiseParams {
                    first_octave: -7,
                    amplitudes: vec![1.0, 1.0],
                },
            )
        } else if s.legacy && key == "minecraft:vegetation" {
            NormalNoise::create_legacy_nether(
                &mut LegacyRandom::new(s.seed.wrapping_add(1)),
                &NoiseParams {
                    first_octave: -7,
                    amplitudes: vec![1.0, 1.0],
                },
            )
        } else if s.legacy && key == "minecraft:offset" {
            NormalNoise::create(
                &mut s.positional.from_hash_of("minecraft:offset"),
                &NoiseParams {
                    first_octave: 0,
                    amplitudes: vec![0.0],
                },
            )
        } else {
            let seed_name = self.quirks.noise_seed_name(&key);
            NormalNoise::create(&mut s.positional.from_hash_of(&seed_name), &params)
        };
        self.g.noises.push(nn);
        let idx = (self.g.noises.len() - 1) as u32;
        self.noise_by_id.insert(key, idx);
        Ok(idx)
    }

    fn arg(&mut self, o: &Value, k: &str) -> Result<NodeId> {
        match o.get(k) {
            Some(v) => self.parse(v),
            None => Err(anyhow!("density function missing field {k}")),
        }
    }

    fn num(o: &Value, k: &str) -> f64 {
        o.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
    }

    pub fn parse(&mut self, v: &Value) -> Result<NodeId> {
        match v {
            Value::Number(n) => Ok(self.push(Node::Const(n.as_f64().unwrap_or(0.0)))),
            Value::String(s) => self.reference(s),
            Value::Object(_) => self.parse_obj(v),
            _ => Err(anyhow!("bad density function {v}")),
        }
    }

    fn parse_obj(&mut self, o: &Value) -> Result<NodeId> {
        let t = norm(o.get("type").and_then(|t| t.as_str()).unwrap_or(""));
        let tt = t.strip_prefix("minecraft:").unwrap_or("");
        Ok(match tt {
            "constant" => self.push(Node::Const(Self::num(o, "argument"))),
            "add" | "mul" | "min" | "max" => {
                let a = self.arg(o, "argument1")?;
                let b = self.arg(o, "argument2")?;
                let op = match tt {
                    "add" => Binary::Add,
                    "mul" => Binary::Mul,
                    "min" => Binary::Min,
                    _ => Binary::Max,
                };
                self.push(Node::Binary(op, a, b))
            }
            "abs" | "square" | "cube" | "half_negative" | "quarter_negative" | "squeeze" => {
                let a = self.arg(o, "argument")?;
                let op = match tt {
                    "abs" => Unary::Abs,
                    "square" => Unary::Square,
                    "cube" => Unary::Cube,
                    "half_negative" => Unary::HalfNegative,
                    "quarter_negative" => Unary::QuarterNegative,
                    _ => Unary::Squeeze,
                };
                self.push(Node::Unary(op, a))
            }
            "clamp" => {
                let a = self.arg(o, "input")?;
                self.push(Node::Clamp(a, Self::num(o, "min"), Self::num(o, "max")))
            }
            "y_clamped_gradient" => self.push(Node::YGradient {
                from_y: Self::num(o, "from_y") as i32,
                to_y: Self::num(o, "to_y") as i32,
                from_v: Self::num(o, "from_value"),
                to_v: Self::num(o, "to_value"),
            }),
            "noise" => {
                let n = self.noise(o.get("noise").unwrap_or(&Value::Null))?;
                self.push(Node::Noise {
                    noise: n,
                    xz: Self::num(o, "xz_scale"),
                    y: Self::num(o, "y_scale"),
                })
            }
            "shifted_noise" => {
                let n = self.noise(o.get("noise").unwrap_or(&Value::Null))?;
                let sx = self.arg(o, "shift_x")?;
                let sy = self.arg(o, "shift_y")?;
                let sz = self.arg(o, "shift_z")?;
                self.push(Node::ShiftedNoise {
                    sx,
                    sy,
                    sz,
                    xz: Self::num(o, "xz_scale"),
                    y: Self::num(o, "y_scale"),
                    noise: n,
                })
            }
            "shift_a" | "shift_b" | "shift" => {
                let n = self.noise(o.get("argument").unwrap_or(&Value::Null))?;
                self.push(match tt {
                    "shift_a" => Node::ShiftA(n),
                    "shift_b" => Node::ShiftB(n),
                    _ => Node::Shift(n),
                })
            }
            "weird_scaled_sampler" => {
                let input = self.arg(o, "input")?;
                let n = self.noise(o.get("noise").unwrap_or(&Value::Null))?;
                let type1 = o
                    .get("rarity_value_mapper")
                    .and_then(|v| v.as_str())
                    .unwrap_or("type_1")
                    == "type_1";
                self.push(Node::Weird {
                    input,
                    noise: n,
                    type1,
                })
            }
            "range_choice" => {
                let input = self.arg(o, "input")?;
                let inside = self.arg(o, "when_in_range")?;
                let outside = self.arg(o, "when_out_of_range")?;
                self.push(Node::RangeChoice {
                    input,
                    min: Self::num(o, "min_inclusive"),
                    max: Self::num(o, "max_exclusive"),
                    inside,
                    outside,
                })
            }
            "spline" => {
                let s = self.spline(o.get("spline").unwrap_or(&Value::Null))?;
                match s {
                    SplineValue::Const(v) => self.push(Node::Const(v as f64)),
                    SplineValue::Spline(i) => self.push(Node::Spline(i)),
                }
            }
            "old_blended_noise" => {
                let s = self.seeding;
                let mut r = if s.legacy {
                    AnyRng::Legacy(LegacyRandom::new(s.seed))
                } else {
                    s.positional.from_hash_of("minecraft:terrain")
                };
                let b = BlendedNoise::new(
                    &mut r,
                    Self::num(o, "xz_scale"),
                    Self::num(o, "y_scale"),
                    Self::num(o, "xz_factor"),
                    Self::num(o, "y_factor"),
                    Self::num(o, "smear_scale_multiplier"),
                );
                self.g.blended.push(b);
                let i = (self.g.blended.len() - 1) as u32;
                self.push(Node::Blended(i))
            }
            "end_islands" => {
                if self.g.end_islands.is_none() {
                    self.g.end_islands = Some(EndIslands::new(self.seeding.seed));
                }
                self.push(Node::EndIslands)
            }
            "flat_cache" => {
                let a = self.arg(o, "argument")?;
                self.push(Node::FlatCache(a))
            }
            "cache_2d" => {
                let a = self.arg(o, "argument")?;
                self.push(Node::Cache2d(a))
            }
            "cache_once" => {
                let a = self.arg(o, "argument")?;
                self.push(Node::CacheOnce(a))
            }
            "interpolated" | "cache_all_in_cell" => {
                let a = self.arg(o, "argument")?;
                self.push(Node::Pass(a))
            }
            "blend_density" => {
                let a = self.arg(o, "argument")?;
                self.push(Node::Pass(a))
            }
            "blend_alpha" => self.push(Node::Const(1.0)),
            "blend_offset" | "beardifier" => self.push(Node::Const(0.0)),
            _ => return self.parse_modded(&t, o),
        })
    }

    fn parse_modded(&mut self, t: &str, o: &Value) -> Result<NodeId> {
        match t {
            "lithostitched:wrapped_marker" => {
                let id = self
                    .wrap_stack
                    .last()
                    .cloned()
                    .ok_or_else(|| anyhow!("wrapped_marker outside wrapper"))?;
                // parse the original definition of the wrapped function, without re-wrapping
                let saved = self.wrap_stack.pop();
                let r = self.parse_original(&id);
                if let Some(s) = saved {
                    self.wrap_stack.push(s);
                }
                r
            }
            "tectonic:config_noise" => {
                let n = self.noise(o.get("noise").unwrap_or(&Value::Null))?;
                let sx = self.arg(o, "shift_x")?;
                let sz = self.arg(o, "shift_z")?;
                let opt = o.get("option").and_then(|v| v.as_str()).unwrap_or("");
                let scale = self.quirks.config_value(t, opt);
                Ok(self.push(Node::ScaledShiftNoise {
                    noise: n,
                    sx,
                    sz,
                    scale,
                }))
            }
            _ => {
                if let Some(v) = self.quirks.constant_function(t, o) {
                    return Ok(self.push(Node::Const(v)));
                }
                self.warn(format!(
                    "unsupported density function type {t}; treated as 0"
                ));
                Ok(self.push(Node::Const(0.0)))
            }
        }
    }

    fn spline(&mut self, v: &Value) -> Result<SplineValue> {
        if let Some(n) = v.as_f64() {
            return Ok(SplineValue::Const(n as f32));
        }
        let coord = self.arg(v, "coordinate")?;
        let pts = v
            .get("points")
            .and_then(|p| p.as_array())
            .cloned()
            .unwrap_or_default();
        if pts.is_empty() {
            return Ok(SplineValue::Const(0.0));
        }
        let mut sp = Spline {
            coord,
            locations: vec![],
            values: vec![],
            derivatives: vec![],
        };
        for p in &pts {
            sp.locations.push(Self::num(p, "location") as f32);
            sp.derivatives.push(Self::num(p, "derivative") as f32);
            let val = self.spline(p.get("value").unwrap_or(&Value::from(0)))?;
            sp.values.push(val);
        }
        self.g.splines.push(sp);
        Ok(SplineValue::Spline((self.g.splines.len() - 1) as u32))
    }
}
