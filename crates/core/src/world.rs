//! A seeded dimension: noise router graph + biome source, with fast sampling helpers.

use crate::climate::{self, ParamList, DIMS};
use crate::density::{Builder, Ctx, Graph, NodeId, Seeding};
use crate::pack::Registry;
use crate::quirks::Quirks;
use anyhow::{anyhow, Result};
use serde_json::Value;
use std::collections::HashMap;

pub enum BiomeSource {
    MultiNoise(ParamList),
    TheEnd {
        end: u32,
        highlands: u32,
        midlands: u32,
        small: u32,
        barrens: u32,
    },
    Fixed(u32),
    Checkerboard {
        biomes: Vec<u32>,
        shift: i32,
    },
}

pub struct Router {
    pub temperature: NodeId,
    pub vegetation: NodeId,
    pub continents: NodeId,
    pub erosion: NodeId,
    pub depth: NodeId,
    pub ridges: NodeId,
    pub initial: NodeId,
}

pub struct Dimension {
    pub id: String,
    pub graph: Graph,
    pub router: Router,
    pub source: BiomeSource,
    pub biomes: Vec<String>,
    pub min_y: i32,
    pub height: i32,
    pub cell_height: i32,
    pub sea_level: i32,
    pub has_surface: bool,
    /// The router's depth depends on y (true for overworld-like dimensions).
    pub depth_varies: bool,
    pub warnings: Vec<String>,
}

/// Parses a seed the way the game does: numbers as longs, other text via String.hashCode().
pub fn parse_seed(s: &str) -> i64 {
    let t = s.trim();
    if t.is_empty() {
        return 0;
    }
    t.parse::<i64>()
        .unwrap_or_else(|_| crate::rng::java_hash(t) as i64)
}

fn norm(s: &str) -> String {
    if s.contains(':') {
        s.to_string()
    } else {
        format!("minecraft:{s}")
    }
}

pub struct BiomeIndex {
    pub ids: Vec<String>,
    map: HashMap<String, u32>,
}

impl BiomeIndex {
    fn new() -> Self {
        Self {
            ids: vec![],
            map: HashMap::new(),
        }
    }
    fn get(&mut self, id: &str) -> u32 {
        let id = norm(id);
        if let Some(i) = self.map.get(&id) {
            return *i;
        }
        self.ids.push(id.clone());
        let i = (self.ids.len() - 1) as u32;
        self.map.insert(id, i);
        i
    }
}

impl Dimension {
    /// `presets` maps multi-noise preset ids (minecraft:overworld, minecraft:nether) to their biome lists.
    pub fn build(
        reg: &Registry,
        quirks: &Quirks,
        presets: &HashMap<String, Value>,
        dim_id: &str,
        seed: i64,
    ) -> Result<Self> {
        let dim = reg
            .get("dimension", dim_id)
            .ok_or_else(|| anyhow!("dimension {dim_id} not found"))?;
        let gen = dim
            .get("generator")
            .ok_or_else(|| anyhow!("dimension {dim_id} has no generator"))?;
        let gtype = norm(gen.get("type").and_then(|t| t.as_str()).unwrap_or(""));
        if gtype != "minecraft:noise" {
            return Err(anyhow!("generator type {gtype} is not supported yet"));
        }
        let settings = match gen.get("settings") {
            Some(Value::String(s)) => reg
                .get("worldgen/noise_settings", &norm(s))
                .cloned()
                .ok_or_else(|| anyhow!("noise settings {s} not found"))?,
            Some(v @ Value::Object(_)) => v.clone(),
            _ => return Err(anyhow!("bad noise settings")),
        };
        let legacy = settings
            .get("legacy_random_source")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let noise = settings.get("noise").cloned().unwrap_or(Value::Null);
        let min_y = noise.get("min_y").and_then(|v| v.as_i64()).unwrap_or(-64) as i32;
        let height = noise.get("height").and_then(|v| v.as_i64()).unwrap_or(384) as i32;
        let size_v = noise
            .get("size_vertical")
            .and_then(|v| v.as_i64())
            .unwrap_or(2) as i32;
        let sea_level = settings
            .get("sea_level")
            .and_then(|v| v.as_i64())
            .unwrap_or(63) as i32;

        let seeding = Seeding::new(seed, legacy);
        let mut b = Builder::new(reg, quirks, &seeding);
        let router_json = settings.get("noise_router").cloned().unwrap_or(Value::Null);
        let field = |b: &mut Builder, k: &str| -> Result<NodeId> {
            match router_json.get(k) {
                Some(v) => b.parse(v),
                None => b.parse(&Value::from(0)),
            }
        };
        let router = Router {
            temperature: field(&mut b, "temperature")?,
            vegetation: field(&mut b, "vegetation")?,
            continents: field(&mut b, "continents")?,
            erosion: field(&mut b, "erosion")?,
            depth: field(&mut b, "depth")?,
            ridges: field(&mut b, "ridges")?,
            initial: field(&mut b, "initial_density_without_jaggedness")?,
        };
        let graph = b.finish();

        let mut idx = BiomeIndex::new();
        let bs = gen.get("biome_source").cloned().unwrap_or(Value::Null);
        let btype = norm(bs.get("type").and_then(|t| t.as_str()).unwrap_or(""));
        let source = match btype.as_str() {
            "minecraft:multi_noise" => {
                let list = match bs.get("biomes") {
                    Some(Value::Array(a)) => a.clone(),
                    _ => {
                        let preset = bs
                            .get("preset")
                            .and_then(|p| p.as_str())
                            .map(norm)
                            .unwrap_or_default();
                        // a parameter-list registry entry may itself point at a preset
                        let preset = reg
                            .get("worldgen/multi_noise_biome_source_parameter_list", &preset)
                            .and_then(|p| p.get("preset").and_then(|x| x.as_str()).map(norm))
                            .unwrap_or(preset);
                        presets
                            .get(&preset)
                            .and_then(|v| v.as_array())
                            .cloned()
                            .ok_or_else(|| anyhow!("unknown biome preset {preset}"))?
                    }
                };
                let mut pts = vec![];
                for e in &list {
                    let Some(bid) = e.get("biome").and_then(|b| b.as_str()) else {
                        continue;
                    };
                    let Some(p) = e.get("parameters") else {
                        continue;
                    };
                    pts.push((climate::parse_point(p), idx.get(bid)));
                }
                BiomeSource::MultiNoise(
                    ParamList::new(pts).ok_or_else(|| anyhow!("empty biome list"))?,
                )
            }
            "minecraft:the_end" => BiomeSource::TheEnd {
                end: idx.get("minecraft:the_end"),
                highlands: idx.get("minecraft:end_highlands"),
                midlands: idx.get("minecraft:end_midlands"),
                small: idx.get("minecraft:small_end_islands"),
                barrens: idx.get("minecraft:end_barrens"),
            },
            "minecraft:fixed" => BiomeSource::Fixed(
                idx.get(
                    bs.get("biome")
                        .and_then(|b| b.as_str())
                        .unwrap_or("minecraft:plains"),
                ),
            ),
            "minecraft:checkerboard" => {
                let ids: Vec<String> = reg
                    .holder_set("worldgen/biome", bs.get("biomes").unwrap_or(&Value::Null))
                    .into_iter()
                    .collect();
                let mut ids = ids;
                ids.sort();
                let shift = bs.get("scale").and_then(|v| v.as_i64()).unwrap_or(2) as i32 + 2;
                BiomeSource::Checkerboard {
                    biomes: ids.iter().map(|i| idx.get(i)).collect(),
                    shift,
                }
            }
            other => return Err(anyhow!("biome source {other} is not supported yet")),
        };

        let warnings = graph.warnings.clone();
        let mut d = Dimension {
            id: dim_id.to_string(),
            graph,
            router,
            source,
            biomes: idx.ids,
            min_y,
            height,
            cell_height: size_v * 4,
            sea_level,
            has_surface: true,
            depth_varies: false,
            warnings,
        };
        // Dimensions whose initial density never crosses the surface threshold (e.g. the Nether)
        let mut c = d.ctx();
        d.has_surface = (0..16).any(|i| d.surface(i * 1000, i * 777, &mut c) != i32::MAX);
        d.depth_varies = (0..8).any(|i| {
            let (x, z) = (i * 1234, i * -987);
            let a = d.graph.eval(d.router.depth, x, d.min_y, z, &mut c);
            let b = d
                .graph
                .eval(d.router.depth, x, d.min_y + d.height - 1, z, &mut c);
            (a - b).abs() > 0.5
        });
        Ok(d)
    }

    pub fn ctx(&self) -> Ctx {
        Ctx::new(&self.graph)
    }

    #[inline]
    pub fn climate(&self, qx: i32, qy: i32, qz: i32, c: &mut Ctx) -> [i64; DIMS] {
        let (x, y, z) = (qx << 2, qy << 2, qz << 2);
        let g = &self.graph;
        let r = &self.router;
        climate::target(
            g.eval(r.temperature, x, y, z, c),
            g.eval(r.vegetation, x, y, z, c),
            g.eval(r.continents, x, y, z, c),
            g.eval(r.erosion, x, y, z, c),
            g.eval(r.depth, x, y, z, c),
            g.eval(r.ridges, x, y, z, c),
        )
    }

    /// getNoiseBiome(quartX, quartY, quartZ)
    pub fn biome(&self, qx: i32, qy: i32, qz: i32, c: &mut Ctx) -> u32 {
        match &self.source {
            BiomeSource::MultiNoise(p) => {
                let t = self.climate(qx, qy, qz, c);
                p.find(&t, &mut c.biome_hint)
            }
            BiomeSource::Fixed(b) => *b,
            BiomeSource::Checkerboard { biomes, shift } => {
                let n = biomes.len() as i32;
                if n == 0 {
                    return 0;
                }
                let i = ((qx >> shift) + (qz >> shift)).rem_euclid(n);
                biomes[i as usize]
            }
            BiomeSource::TheEnd {
                end,
                highlands,
                midlands,
                small,
                barrens,
            } => {
                let bx = qx << 2;
                let by = qy << 2;
                let bz = qz << 2;
                let sx = bx >> 4;
                let sz = bz >> 4;
                if (sx as i64) * (sx as i64) + (sz as i64) * (sz as i64) <= 4096 {
                    return *end;
                }
                let n = (sx * 2 + 1) * 8;
                let o = (sz * 2 + 1) * 8;
                let d = self.graph.eval(self.router.erosion, n, by, o, c);
                if d > 0.25 {
                    *highlands
                } else if d >= -0.0625 {
                    *midlands
                } else if d < -0.21875 {
                    *small
                } else {
                    *barrens
                }
            }
        }
    }

    /// NoiseChunk.preliminarySurfaceLevel: top-down scan of initial density, cell-height steps.
    pub fn surface(&self, bx: i32, bz: i32, c: &mut Ctx) -> i32 {
        let x = (bx >> 2) << 2;
        let z = (bz >> 2) << 2;
        let mut y = self.min_y + self.height;
        while y >= self.min_y {
            if self.graph.eval(self.router.initial, x, y, z, c) > 0.390625 {
                return y;
            }
            y -= self.cell_height;
        }
        i32::MAX
    }

    /// Biome at the (approximate) terrain surface, or at `fallback_y` where there is none.
    pub fn surface_biome(&self, qx: i32, qz: i32, fallback_y: i32, c: &mut Ctx) -> u32 {
        let y = self.surface_y(qx << 2, qz << 2, fallback_y, c);
        self.biome(qx, y >> 2, qz, c)
    }

    /// Height where the climate `depth` parameter crosses 0 — by construction the level where
    /// surface biomes are selected. Bisection over the build height (depth falls with y).
    pub fn depth_zero_y(&self, bx: i32, bz: i32, c: &mut Ctx) -> i32 {
        let x = (bx >> 2) << 2;
        let z = (bz >> 2) << 2;
        let d = |y: i32, c: &mut Ctx| self.graph.eval(self.router.depth, x, y, z, c);
        let mut lo = self.min_y;
        let mut hi = self.min_y + self.height - 1;
        if d(lo, c) <= 0.0 {
            return lo;
        }
        if d(hi, c) > 0.0 {
            return hi;
        }
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if d(m, c) > 0.0 {
                lo = m
            } else {
                hi = m
            }
        }
        lo
    }

    /// Surface height used for map display and structure checks.
    /// Fractional version of `depth_zero_y` (linear interpolation of the crossing), used for
    /// smooth hillshading.
    pub fn surface_yf(&self, bx: i32, bz: i32, fallback_y: i32, c: &mut Ctx) -> f64 {
        if !self.has_surface || !self.depth_varies {
            return self.surface_y(bx, bz, fallback_y, c) as f64;
        }
        let y = self.depth_zero_y(bx, bz, c);
        let x = (bx >> 2) << 2;
        let z = (bz >> 2) << 2;
        let a = self.graph.eval(self.router.depth, x, y, z, c);
        let b = self.graph.eval(self.router.depth, x, y + 1, z, c);
        if a > 0.0 && b <= 0.0 && a != b {
            y as f64 + a / (a - b)
        } else {
            y as f64
        }
    }

    pub fn surface_y(&self, bx: i32, bz: i32, fallback_y: i32, c: &mut Ctx) -> i32 {
        let top = self.min_y + self.height - 1;
        if !self.has_surface {
            return fallback_y.clamp(self.min_y, top);
        }
        if self.depth_varies {
            return self.depth_zero_y(bx, bz, c);
        }
        let s = self.surface(bx, bz, c);
        if s == i32::MAX {
            fallback_y
        } else {
            s.clamp(self.min_y, top)
        }
    }
}
