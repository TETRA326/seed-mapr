//! Structure placement from structure_set data, with an approximate biome check.
//!
//! Placement (which chunks can hold a structure) is exact for random_spread and
//! concentric_rings. The biome check samples the biome at the chunk centre at the
//! structure's start height (or the estimated surface), which can produce a few false
//! positives where the real game would reject a start for terrain reasons.

use crate::density::Ctx;
use crate::pack::Registry;
use crate::rng::{LegacyRandom, Rng};
use crate::world::Dimension;
use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub enum Reduction {
    Default,
    Legacy1,
    Legacy2,
    Legacy3,
}

#[derive(Clone, Debug)]
pub struct Exclusion {
    pub other_sets: Vec<usize>,
    pub chunks: i32,
}

#[derive(Debug)]
pub enum Placement {
    Spread {
        spacing: i32,
        separation: i32,
        triangular: bool,
        min_chunk_distance: i32,
    },
    Rings {
        distance: i32,
        spread: i32,
        count: i32,
        preferred: HashSet<String>,
        positions: OnceLock<Vec<(i32, i32)>>,
    },
}

#[derive(Debug)]
pub struct SetInfo {
    pub id: String,
    pub structures: Vec<(usize, i32)>,
    pub placement: Placement,
    pub salt: i32,
    pub frequency: f32,
    pub reduction: Reduction,
    pub exclusion: Option<Exclusion>,
    pub locate_offset: (i32, i32),
    pub placement_type: String,
}

#[derive(Clone, Debug)]
pub enum YMode {
    Surface(i32),
    Fixed(i32),
}

#[derive(Debug)]
pub struct StructInfo {
    pub id: String,
    /// false when the structure type or its placement runs custom mod code we can only approximate
    pub exact: bool,
    pub kind: String,
    pub biome_ok: Vec<bool>,
    pub y: YMode,
}

#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub structure: String,
    pub exact: bool,
    pub set: String,
    pub x: i32,
    pub z: i32,
}

pub struct Structures {
    pub sets: Vec<SetInfo>,
    pub structs: Vec<StructInfo>,
    pub seed: i64,
    pub warnings: Vec<String>,
}

fn norm(s: &str) -> String {
    if s.contains(':') {
        s.to_string()
    } else {
        format!("minecraft:{s}")
    }
}

fn anchor(v: &Value, min_y: i32, top: i32) -> Option<i32> {
    if let Some(a) = v.get("absolute").and_then(|x| x.as_i64()) {
        return Some(a as i32);
    }
    if let Some(a) = v.get("above_bottom").and_then(|x| x.as_i64()) {
        return Some(min_y + a as i32);
    }
    if let Some(a) = v.get("below_top").and_then(|x| x.as_i64()) {
        return Some(top - a as i32);
    }
    None
}

/// Rough single value for a HeightProvider / VerticalAnchor.
fn height_value(v: &Value, min_y: i32, top: i32) -> Option<i32> {
    if let Some(n) = v.as_i64() {
        return Some(n as i32);
    }
    if let Some(a) = anchor(v, min_y, top) {
        return Some(a);
    }
    if let Some(a) = v.get("value") {
        return height_value(a, min_y, top);
    }
    let lo = v
        .get("min_inclusive")
        .and_then(|x| height_value(x, min_y, top));
    let hi = v
        .get("max_inclusive")
        .and_then(|x| height_value(x, min_y, top));
    match (lo, hi) {
        (Some(a), Some(b)) => Some((a + b) / 2),
        (Some(a), None) | (None, Some(a)) => Some(a),
        _ => None,
    }
}

impl Structures {
    pub fn new(reg: &Registry, dim: &Dimension, seed: i64) -> Self {
        let mut warnings = vec![];
        let top = dim.min_y + dim.height;
        let biome_pos: HashMap<&str, usize> = dim
            .biomes
            .iter()
            .enumerate()
            .map(|(i, b)| (b.as_str(), i))
            .collect();
        let mut structs: Vec<StructInfo> = vec![];
        let mut struct_idx: HashMap<String, usize> = HashMap::new();
        let set_ids = reg.ids("worldgen/structure_set");
        let set_pos: HashMap<String, usize> = set_ids
            .iter()
            .enumerate()
            .map(|(i, s)| (s.clone(), i))
            .collect();

        let disabled = crate::quirks::Quirks::disabled_structures(&reg.mods);
        let mut sets = vec![];
        for sid in &set_ids {
            let Some(sv) = reg.get("worldgen/structure_set", sid) else {
                continue;
            };
            let mut entries = vec![];
            for e in sv
                .get("structures")
                .and_then(|s| s.as_array())
                .into_iter()
                .flatten()
            {
                let Some(stid) = e.get("structure").and_then(|s| s.as_str()).map(norm) else {
                    continue;
                };
                if disabled.contains(&stid.as_str()) {
                    continue;
                }
                let w = e.get("weight").and_then(|w| w.as_i64()).unwrap_or(1) as i32;
                let idx = *struct_idx.entry(stid.clone()).or_insert_with(|| {
                    let st = reg
                        .get("worldgen/structure", &stid)
                        .cloned()
                        .unwrap_or(Value::Null);
                    let biomes =
                        reg.holder_set("worldgen/biome", st.get("biomes").unwrap_or(&Value::Null));
                    let mut ok = vec![false; dim.biomes.len()];
                    for b in &biomes {
                        if let Some(i) = biome_pos.get(b.as_str()) {
                            ok[*i] = true;
                        }
                    }
                    let kind = norm(st.get("type").and_then(|t| t.as_str()).unwrap_or(""));
                    let projected = st.get("project_start_to_heightmap").is_some();
                    let sh = st
                        .get("start_height")
                        .and_then(|h| height_value(h, dim.min_y, top));
                    let y = match (projected, sh) {
                        (true, s) => YMode::Surface(s.unwrap_or(0)),
                        (false, Some(h)) => YMode::Fixed(h),
                        (false, None) => YMode::Surface(0),
                    };
                    let exact = kind.starts_with("minecraft:") || kind == "yungsapi:yung_jigsaw";
                    structs.push(StructInfo {
                        id: stid.clone(),
                        exact,
                        kind,
                        biome_ok: ok,
                        y,
                    });
                    structs.len() - 1
                });
                entries.push((idx, w));
            }
            let p = sv.get("placement").cloned().unwrap_or(Value::Null);
            let ptype = norm(p.get("type").and_then(|t| t.as_str()).unwrap_or(""));
            let gi = |k: &str, d: i64| p.get(k).and_then(|v| v.as_i64()).unwrap_or(d) as i32;
            let salt = gi("salt", 0);
            let frequency = p.get("frequency").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let reduction = match p
                .get("frequency_reduction_method")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
            {
                "legacy_type_1" => Reduction::Legacy1,
                "legacy_type_2" => Reduction::Legacy2,
                "legacy_type_3" => Reduction::Legacy3,
                _ => Reduction::Default,
            };
            let ex = p
                .get("exclusion_zone")
                .or_else(|| p.get("super_exclusion_zone"));
            let exclusion = ex.map(|e| {
                let other = e.get("other_set").and_then(|o| o.as_str()).unwrap_or("");
                let ids: Vec<String> = match other.strip_prefix('#') {
                    Some(t) => reg.tag("worldgen/structure_set", t).into_iter().collect(),
                    None => vec![norm(other)],
                };
                Exclusion {
                    other_sets: ids.iter().filter_map(|i| set_pos.get(i).copied()).collect(),
                    chunks: e.get("chunk_count").and_then(|c| c.as_i64()).unwrap_or(0) as i32,
                }
            });
            let lo = p.get("locate_offset").and_then(|v| v.as_array());
            let locate_offset = lo
                .map(|a| {
                    (
                        a.first().and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                        a.get(2).and_then(|x| x.as_i64()).unwrap_or(0) as i32,
                    )
                })
                .unwrap_or((0, 0));
            let placement = if ptype == "minecraft:concentric_rings" {
                Placement::Rings {
                    distance: gi("distance", 32),
                    spread: gi("spread", 3),
                    count: gi("count", 128),
                    preferred: reg.holder_set(
                        "worldgen/biome",
                        p.get("preferred_biomes").unwrap_or(&Value::Null),
                    ),
                    positions: OnceLock::new(),
                }
            } else if p.get("spacing").is_some() {
                if ptype != "minecraft:random_spread" {
                    warnings.push(format!("{sid}: placement {ptype} treated as random_spread"));
                }
                Placement::Spread {
                    spacing: gi("spacing", 1).max(1),
                    separation: gi("separation", 0),
                    triangular: p.get("spread_type").and_then(|s| s.as_str()) == Some("triangular"),
                    min_chunk_distance: gi("chunk_distance_to_first_ring", 0),
                }
            } else {
                warnings.push(format!("{sid}: placement {ptype} not supported"));
                continue;
            };
            sets.push(SetInfo {
                id: sid.clone(),
                structures: entries,
                placement,
                salt,
                frequency,
                reduction,
                exclusion,
                locate_offset,
                placement_type: ptype,
            });
        }
        // `continue` above can shift indices; re-map exclusion references by id.
        let pos2: HashMap<String, usize> = sets
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.clone(), i))
            .collect();
        for s in &mut sets {
            if let Some(ex) = &mut s.exclusion {
                ex.other_sets = ex
                    .other_sets
                    .iter()
                    .filter_map(|i| pos2.get(&set_ids[*i]).copied())
                    .collect();
            }
        }
        // Drop sets that can never generate in this dimension.
        let keep: Vec<bool> = sets
            .iter()
            .map(|s| {
                s.structures
                    .iter()
                    .any(|(i, _)| structs[*i].biome_ok.iter().any(|b| *b))
            })
            .collect();
        let mut remap = vec![usize::MAX; sets.len()];
        let mut kept = vec![];
        for (i, s) in sets.into_iter().enumerate() {
            if keep[i] {
                remap[i] = kept.len();
                kept.push(s);
            }
        }
        for s in &mut kept {
            if let Some(ex) = &mut s.exclusion {
                ex.other_sets = ex
                    .other_sets
                    .iter()
                    .filter_map(|i| (remap[*i] != usize::MAX).then_some(remap[*i]))
                    .collect();
            }
        }
        Self {
            sets: kept,
            structs,
            seed,
            warnings,
        }
    }

    fn reduce(&self, s: &SetInfo, cx: i32, cz: i32) -> bool {
        if s.frequency >= 1.0 {
            return true;
        }
        let mut r = LegacyRandom::new(0);
        match s.reduction {
            Reduction::Default => {
                r.set_large_feature_with_salt(self.seed, s.salt, cx, cz);
                r.next_float() < s.frequency
            }
            Reduction::Legacy1 => {
                let m = cx >> 4;
                let n = cz >> 4;
                r.set_seed(((m ^ (n << 4)) as i64) ^ self.seed);
                r.next_int();
                r.next_int_bounded((1.0f32 / s.frequency) as i32) == 0
            }
            Reduction::Legacy2 => {
                r.set_large_feature_with_salt(self.seed, cx, cz, 10387320);
                r.next_float() < s.frequency
            }
            Reduction::Legacy3 => {
                r.set_large_feature_seed(self.seed, cx, cz);
                r.next_double() < s.frequency as f64
            }
        }
    }

    /// Candidate chunk of the spread region containing (rx, rz) region coords.
    fn spread_candidate(&self, s: &SetInfo, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let Placement::Spread {
            spacing,
            separation,
            triangular,
            ..
        } = s.placement
        else {
            return None;
        };
        let mut r = LegacyRandom::new(0);
        r.set_large_feature_with_salt(self.seed, rx, rz, s.salt);
        let range = (spacing - separation).max(1);
        let off = |r: &mut LegacyRandom| {
            if triangular {
                (r.next_int_bounded(range) + r.next_int_bounded(range)) / 2
            } else {
                r.next_int_bounded(range)
            }
        };
        let ox = off(&mut r);
        let oz = off(&mut r);
        Some((rx * spacing + ox, rz * spacing + oz))
    }

    /// isPlacementChunk + frequency (no exclusion zones)
    fn placement_chunk(&self, si: usize, cx: i32, cz: i32, dim: &Dimension) -> bool {
        let s = &self.sets[si];
        let base = match &s.placement {
            Placement::Spread {
                spacing,
                min_chunk_distance,
                ..
            } => {
                let rx = cx.div_euclid(*spacing);
                let rz = cz.div_euclid(*spacing);
                self.spread_candidate(s, rx, rz) == Some((cx, cz))
                    && (*min_chunk_distance == 0
                        || (cx as i64 * cx as i64 + cz as i64 * cz as i64)
                            >= (*min_chunk_distance as i64).pow(2))
            }
            Placement::Rings { .. } => self.ring_positions(si, dim).contains(&(cx, cz)),
        };
        base && self.reduce(s, cx, cz)
    }

    fn excluded(&self, s: &SetInfo, cx: i32, cz: i32, dim: &Dimension) -> bool {
        let Some(ex) = &s.exclusion else { return false };
        let r = ex.chunks;
        for &o in &ex.other_sets {
            match &self.sets[o].placement {
                Placement::Spread { spacing, .. } => {
                    let sp = *spacing;
                    for rx in (cx - r).div_euclid(sp)..=(cx + r).div_euclid(sp) {
                        for rz in (cz - r).div_euclid(sp)..=(cz + r).div_euclid(sp) {
                            if let Some((x, z)) = self.spread_candidate(&self.sets[o], rx, rz) {
                                if (x - cx).abs() <= r
                                    && (z - cz).abs() <= r
                                    && self.placement_chunk(o, x, z, dim)
                                {
                                    return true;
                                }
                            }
                        }
                    }
                }
                Placement::Rings { .. } => {
                    if self
                        .ring_positions(o, dim)
                        .iter()
                        .any(|(x, z)| (x - cx).abs() <= r && (z - cz).abs() <= r)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn biome_ok(&self, st: &StructInfo, cx: i32, cz: i32, dim: &Dimension, c: &mut Ctx) -> bool {
        let bx = cx * 16 + 8;
        let bz = cz * 16 + 8;
        let fallback = if dim.has_surface { dim.sea_level } else { 64 };
        let y = match st.y {
            YMode::Surface(off) => dim.surface_y(bx, bz, fallback, c) + off,
            YMode::Fixed(y) => y,
        };
        let b = dim.biome(bx >> 2, y >> 2, bz >> 2, c);
        st.biome_ok.get(b as usize).copied().unwrap_or(false)
    }

    /// Chooses the structure for a placement chunk like ChunkGenerator.createStructures.
    fn pick(&self, s: &SetInfo, cx: i32, cz: i32, dim: &Dimension, c: &mut Ctx) -> Option<usize> {
        if s.structures.len() == 1 {
            let i = s.structures[0].0;
            return self.biome_ok(&self.structs[i], cx, cz, dim, c).then_some(i);
        }
        let mut list = s.structures.clone();
        let mut r = LegacyRandom::new(0);
        r.set_large_feature_seed(self.seed, cx, cz);
        let mut total: i32 = list.iter().map(|e| e.1).sum();
        while !list.is_empty() && total > 0 {
            let mut j = r.next_int_bounded(total);
            let mut k = 0;
            for e in &list {
                j -= e.1;
                if j < 0 {
                    break;
                }
                k += 1;
            }
            let k = k.min(list.len() - 1);
            let e = list[k];
            if self.biome_ok(&self.structs[e.0], cx, cz, dim, c) {
                return Some(e.0);
            }
            list.remove(k);
            total -= e.1;
        }
        None
    }

    fn found(&self, s: &SetInfo, st: usize, cx: i32, cz: i32) -> Found {
        let exact_placement = matches!(
            s.placement_type.as_str(),
            "minecraft:random_spread" | "minecraft:concentric_rings"
        );
        Found {
            structure: self.structs[st].id.clone(),
            exact: self.structs[st].exact && exact_placement,
            set: s.id.clone(),
            x: cx * 16
                + if s.locate_offset == (0, 0) {
                    8
                } else {
                    s.locate_offset.0
                },
            z: cz * 16
                + if s.locate_offset == (0, 0) {
                    8
                } else {
                    s.locate_offset.1
                },
        }
    }

    /// All structures whose start chunk lies in the chunk rectangle [min, max] (inclusive).
    pub fn in_area(
        &self,
        dim: &Dimension,
        min_cx: i32,
        min_cz: i32,
        max_cx: i32,
        max_cz: i32,
        only: Option<&HashSet<String>>,
    ) -> Vec<Found> {
        let mut out = vec![];
        let mut c = dim.ctx();
        for (si, s) in self.sets.iter().enumerate() {
            if let Some(f) = only {
                if !s
                    .structures
                    .iter()
                    .any(|(i, _)| f.contains(&self.structs[*i].id))
                {
                    continue;
                }
            }
            match &s.placement {
                Placement::Spread { spacing, .. } => {
                    let sp = *spacing;
                    for rx in min_cx.div_euclid(sp)..=max_cx.div_euclid(sp) {
                        for rz in min_cz.div_euclid(sp)..=max_cz.div_euclid(sp) {
                            let Some((x, z)) = self.spread_candidate(s, rx, rz) else {
                                continue;
                            };
                            if x < min_cx || x > max_cx || z < min_cz || z > max_cz {
                                continue;
                            }
                            if !self.placement_chunk(si, x, z, dim) || self.excluded(s, x, z, dim) {
                                continue;
                            }
                            if let Some(st) = self.pick(s, x, z, dim, &mut c) {
                                out.push(self.found(s, st, x, z));
                            }
                        }
                    }
                }
                Placement::Rings { .. } => {
                    for &(x, z) in self.ring_positions(si, dim) {
                        if x < min_cx || x > max_cx || z < min_cz || z > max_cz {
                            continue;
                        }
                        if !self.reduce(s, x, z) || self.excluded(s, x, z, dim) {
                            continue;
                        }
                        if let Some(st) = self.pick(s, x, z, dim, &mut c) {
                            out.push(self.found(s, st, x, z));
                        }
                    }
                }
            }
        }
        out
    }

    /// ChunkGeneratorStructureState.generateRingPositions
    pub fn ring_positions(&self, si: usize, dim: &Dimension) -> &Vec<(i32, i32)> {
        let Placement::Rings {
            distance,
            spread,
            count,
            preferred,
            positions,
        } = &self.sets[si].placement
        else {
            static EMPTY: Vec<(i32, i32)> = Vec::new();
            return &EMPTY;
        };
        positions.get_or_init(|| {
            let pref: Vec<bool> = dim.biomes.iter().map(|b| preferred.contains(b)).collect();
            let mut r = LegacyRandom::new(self.seed);
            let mut angle = r.next_double() * std::f64::consts::PI * 2.0;
            let mut ring_count = 0;
            let mut ring = 0;
            let mut spread = *spread;
            let mut jobs: Vec<(i32, i32, i64)> = vec![];
            for i in 0..*count {
                let dist = (4 * distance + distance * ring * 6) as f64
                    + (r.next_double() - 0.5) * (*distance as f64 * 2.5);
                let cx = (angle.cos() * dist).round() as i32;
                let cz = (angle.sin() * dist).round() as i32;
                let fork_seed = r.next_long();
                jobs.push((cx, cz, fork_seed));
                angle += std::f64::consts::PI * 2.0 / spread as f64;
                ring_count += 1;
                if ring_count == spread {
                    ring += 1;
                    ring_count = 0;
                    spread += 2 * spread / (ring + 1);
                    spread = spread.min(count - i);
                    angle += r.next_double() * std::f64::consts::PI * 2.0;
                }
            }
            jobs.par_iter()
                .map(|&(cx, cz, fs)| {
                    let mut c = dim.ctx();
                    let mut rr = LegacyRandom::new(fs);
                    match find_biome_horizontal(
                        dim,
                        (cx << 4) + 8,
                        0,
                        (cz << 4) + 8,
                        112,
                        &pref,
                        &mut rr,
                        &mut c,
                    ) {
                        Some((x, z)) => (x >> 4, z >> 4),
                        None => (cx, cz),
                    }
                })
                .collect()
        })
    }
}

/// BiomeSource.findBiomeHorizontal(x, y, z, radius, 1, predicate, random, false)
#[allow(clippy::too_many_arguments)]
fn find_biome_horizontal(
    dim: &Dimension,
    x: i32,
    y: i32,
    z: i32,
    radius: i32,
    ok: &[bool],
    r: &mut LegacyRandom,
    c: &mut Ctx,
) -> Option<(i32, i32)> {
    let qx = x >> 2;
    let qz = z >> 2;
    let qr = radius >> 2;
    let qy = y >> 2;
    let mut result = None;
    let mut found = 0;
    c.biome_hint = u32::MAX;
    let ring = qr;
    for dz in -ring..=ring {
        for dx in -ring..=ring {
            let sx = qx + dx;
            let sz = qz + dz;
            let b = dim.biome(sx, qy, sz, c);
            if !ok.get(b as usize).copied().unwrap_or(false) {
                continue;
            }
            if result.is_none() || r.next_int_bounded(found + 1) == 0 {
                result = Some((sx << 2, sz << 2));
            }
            found += 1;
        }
    }
    result
}
