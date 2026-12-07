//! Biome colours: the AMIDST/cubiomes palette for vanilla, keyword- and data-derived colours for
//! modded biomes, nudged apart so no two biomes in a pack look alike.

use serde_json::Value;

#[rustfmt::skip]
pub const VANILLA: &[(&str, u32)] = &[
    ("minecraft:ocean", 0x000070),
    ("minecraft:plains", 0x8db360),
    ("minecraft:desert", 0xfa9418),
    ("minecraft:windswept_hills", 0x606060),
    ("minecraft:forest", 0x056621),
    ("minecraft:taiga", 0x0b6a5f),
    ("minecraft:swamp", 0x07f9b2),
    ("minecraft:river", 0x0000ff),
    ("minecraft:nether_wastes", 0x572526),
    ("minecraft:the_end", 0x8080ff),
    ("minecraft:frozen_ocean", 0x7070d6),
    ("minecraft:frozen_river", 0xa0a0ff),
    ("minecraft:snowy_plains", 0xffffff),
    ("minecraft:mushroom_fields", 0xff00ff),
    ("minecraft:beach", 0xfade55),
    ("minecraft:jungle", 0x507b0a),
    ("minecraft:sparse_jungle", 0x60930f),
    ("minecraft:deep_ocean", 0x000030),
    ("minecraft:stony_shore", 0xa2a284),
    ("minecraft:snowy_beach", 0xfaf0c0),
    ("minecraft:birch_forest", 0x307444),
    ("minecraft:dark_forest", 0x40511a),
    ("minecraft:snowy_taiga", 0x31554a),
    ("minecraft:old_growth_pine_taiga", 0x596651),
    ("minecraft:windswept_forest", 0x5b7352),
    ("minecraft:savanna", 0xbdb25f),
    ("minecraft:savanna_plateau", 0xa79d64),
    ("minecraft:badlands", 0xd94515),
    ("minecraft:wooded_badlands", 0xb09765),
    ("minecraft:small_end_islands", 0x4b4bab),
    ("minecraft:end_midlands", 0xc9c959),
    ("minecraft:end_highlands", 0xb5b536),
    ("minecraft:end_barrens", 0x7070cc),
    ("minecraft:warm_ocean", 0x0000ac),
    ("minecraft:lukewarm_ocean", 0x000090),
    ("minecraft:cold_ocean", 0x202070),
    ("minecraft:deep_lukewarm_ocean", 0x000040),
    ("minecraft:deep_cold_ocean", 0x202038),
    ("minecraft:deep_frozen_ocean", 0x404090),
    ("minecraft:the_void", 0x000000),
    ("minecraft:sunflower_plains", 0xb5db88),
    ("minecraft:windswept_gravelly_hills", 0x888888),
    ("minecraft:flower_forest", 0x2d8e49),
    ("minecraft:ice_spikes", 0xb4dcdc),
    ("minecraft:old_growth_birch_forest", 0x589c6c),
    ("minecraft:old_growth_spruce_taiga", 0x818e79),
    ("minecraft:windswept_savanna", 0xe5da87),
    ("minecraft:eroded_badlands", 0xff6d3d),
    ("minecraft:bamboo_jungle", 0x849500),
    ("minecraft:soul_sand_valley", 0x4d3a2e),
    ("minecraft:crimson_forest", 0x981a11),
    ("minecraft:warped_forest", 0x49907b),
    ("minecraft:basalt_deltas", 0x645f63),
    ("minecraft:dripstone_caves", 0x4e3012),
    ("minecraft:lush_caves", 0x283c00),
    ("minecraft:meadow", 0x60a445),
    ("minecraft:grove", 0x47726c),
    ("minecraft:snowy_slopes", 0xc4c4c4),
    ("minecraft:jagged_peaks", 0xdcdcc8),
    ("minecraft:frozen_peaks", 0xb0b3ce),
    ("minecraft:stony_peaks", 0x7b8f74),
    ("minecraft:deep_dark", 0x031f29),
    ("minecraft:mangrove_swamp", 0x2ccc8e),
    ("minecraft:cherry_grove", 0xff91c8),
    ("minecraft:pale_garden", 0x696d95),
];

/// (keywords, colour) checked in order against the biome path.
#[rustfmt::skip]
const KEYWORDS: &[(&[&str], u32)] = &[
    (&["deep_dark", "sculk"], 0x031f29),
    (&["frozen_ocean", "icy_ocean", "glacial_ocean"], 0x7070d6),
    (&["deep_ocean", "abyss", "trench"], 0x000030),
    (&["warm_ocean", "tropical_ocean", "coral", "reef"], 0x0000ac),
    (&["ocean", "sea", "lagoon"], 0x000070),
    (&["frozen_river", "icy_river"], 0xa0a0ff),
    (&["river", "stream", "creek", "lake", "pond"], 0x0000ff),
    (&["snowy_beach", "frozen_beach"], 0xfaf0c0),
    (&["beach", "shore", "coast", "sand", "dune"], 0xfade55),
    (&["mushroom", "fung"], 0xff00ff),
    (&["cherry", "blossom", "sakura", "pink"], 0xff91c8),
    (&["ice_spike", "glacier", "glacial", "iceberg", "ice"], 0xb4dcdc),
    (&["snow", "frozen", "frost", "tundra", "arctic", "polar", "alpine"], 0xe8e8f0),
    (&["volcan", "lava", "magma", "ash", "basalt", "scorch", "molten", "yellowstone", "geyser"], 0x7a5a40),
    (&["crimson", "nether", "hell", "infern"], 0x981a11),
    (&["soul"], 0x4d3a2e),
    (&["^end_", "the_end", "void", "chorus", "^ender"], 0x8080ff),
    (&["desert", "arid", "dry", "waste", "outback"], 0xfa9418),
    (&["badland", "mesa", "canyon", "red_rock", "painted"], 0xd94515),
    (&["savanna", "shrub", "scrub", "brushland"], 0xbdb25f),
    (&["warped"], 0x49907b),
    (&["bamboo"], 0x849500),
    (&["jungle", "rainforest", "tropical"], 0x507b0a),
    (&["mangrove"], 0x2ccc8e),
    (&["swamp", "marsh", "bog", "wetland", "fen", "bayou"], 0x07f9b2),
    (&["dripstone", "stalact"], 0x4e3012),
    (&["lush", "moss"], 0x283c00),
    (&["cave", "cavern", "underground", "grotto", "hollow", "chasm"], 0x3a2a1a),
    (&["pale"], 0x696d95),
    (&["dark_forest", "shadow", "gloom", "haunted", "spooky", "dead"], 0x40511a),
    (&["birch", "aspen"], 0x307444),
    (&["taiga", "spruce", "pine", "boreal", "conifer", "fir", "redwood"], 0x0b6a5f),
    (&["mountain", "peak", "crag", "cliff", "summit", "highland", "rock", "stone", "gravel", "range", "alps", "spire", "pillar"], 0x7b8f74),
    (&["moor", "heath", "lavender", "amethyst", "crystal"], 0x8a6aa0),
    (&["autumn", "maple", "orchard"], 0xb5651d),
    (&["flower", "bloom", "garden"], 0x2d8e49),
    (&["meadow", "plain", "prairie", "grassland", "steppe", "field", "valley", "pasture", "downs"], 0x8db360),
    (&["forest", "wood", "grove", "thicket", "glade", "oak"], 0x056621),
    (&["hill", "slope", "plateau", "upland", "mesa"], 0x606060),
    (&["island", "isle", "atoll"], 0x6fa040),
];

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn rgb(c: u32) -> [f64; 3] {
    [
        ((c >> 16) & 255) as f64 / 255.0,
        ((c >> 8) & 255) as f64 / 255.0,
        (c & 255) as f64 / 255.0,
    ]
}

fn to_u32(c: [f64; 3]) -> u32 {
    let f = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (f(c[0]) << 16) | (f(c[1]) << 8) | f(c[2])
}

fn lab(c: u32) -> [f64; 3] {
    let lin = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb(c).map(lin);
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn delta(a: u32, b: u32) -> f64 {
    let (p, q) = (lab(a), lab(b));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

fn rgb_to_hsl(c: u32) -> [f64; 3] {
    let [r, g, b] = rgb(c);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max == min {
        return [0.0, 0.0, l];
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, s, l]
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> u32 {
    let h = h.rem_euclid(1.0);
    if s == 0.0 {
        return to_u32([l, l, l]);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let f = |mut t: f64| {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    to_u32([f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)])
}

/// Base colour for one biome, before de-duplication.
pub fn base_color(id: &str, data: Option<&Value>) -> (u32, bool) {
    if let Some((_, c)) = VANILLA.iter().find(|(n, _)| *n == id) {
        return (*c, true);
    }
    let path = id
        .split_once(':')
        .map(|(_, p)| p)
        .unwrap_or(id)
        .to_lowercase();
    let last = path.rsplit('/').next().unwrap_or(&path).to_string();
    if let Some((_, c)) = VANILLA
        .iter()
        .find(|(n, _)| n.trim_start_matches("minecraft:") == last)
    {
        return (*c, false);
    }
    for (kws, c) in KEYWORDS {
        if kws.iter().any(|k| match k.strip_prefix('^') {
            Some(p) => last.starts_with(p),
            None => path.contains(k),
        }) {
            return (*c, false);
        }
    }
    // Fall back to the biome's own grass/foliage/water colours, then to a hash.
    if let Some(eff) = data.and_then(|d| d.get("effects")) {
        for k in ["grass_color", "foliage_color"] {
            if let Some(c) = eff.get(k).and_then(|v| v.as_u64()) {
                return (c as u32 & 0xFFFFFF, false);
            }
        }
        if let Some(t) = data
            .and_then(|d| d.get("temperature"))
            .and_then(|v| v.as_f64())
        {
            let h = (0.33 - (t.clamp(-0.5, 2.0) / 2.0) * 0.3).rem_euclid(1.0);
            return (hsl_to_rgb(h, 0.55, 0.45), false);
        }
    }
    let h = fnv(id);
    (
        hsl_to_rgb(
            (h % 360) as f64 / 360.0,
            0.55 + ((h >> 9) % 30) as f64 / 100.0,
            0.35 + ((h >> 17) % 30) as f64 / 100.0,
        ),
        false,
    )
}

pub const MIN_DELTA: f64 = 9.0;

/// Assigns colours to a list of biomes so that modded biomes stay at least MIN_DELTA apart
/// (CIE76) from every other biome. Vanilla colours are never changed. `overrides` wins.
pub fn assign(
    ids: &[String],
    data: impl Fn(&str) -> Option<Value>,
    overrides: &std::collections::HashMap<String, u32>,
) -> Vec<u32> {
    let mut out = vec![0u32; ids.len()];
    let mut fixed: Vec<u32> = vec![];
    let mut pending = vec![];
    for (i, id) in ids.iter().enumerate() {
        if let Some(c) = overrides.get(id) {
            out[i] = *c;
            fixed.push(*c);
            continue;
        }
        let (c, vanilla) = base_color(id, data(id).as_ref());
        if vanilla {
            out[i] = c;
            fixed.push(c);
        } else {
            pending.push((i, c));
        }
    }
    // Candidate offsets around the base colour, nearest first, so related biomes keep a
    // family resemblance (all "highlands" stay greyish, all oceans stay blue).
    let mut offsets: Vec<(f64, f64, f64, f64)> = vec![];
    for dh in -4..=4 {
        for dl in -6..=6 {
            for ds in -2..=2 {
                let (h, l, sat) = (dh as f64 * 0.02, dl as f64 * 0.04, ds as f64 * 0.1);
                let cost = (h / 0.02).abs() * 1.2 + (l / 0.04).abs() + (sat / 0.1).abs() * 0.8;
                offsets.push((cost, h, l, sat));
            }
        }
    }
    offsets.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for (i, base) in pending {
        let [h, s, l] = rgb_to_hsl(base);
        let seed = fnv(&ids[i]);
        let flip = if seed & 1 == 0 { 1.0 } else { -1.0 };
        let mut best = base;
        let mut best_d = fixed
            .iter()
            .map(|f| delta(base, *f))
            .fold(f64::MAX, f64::min);
        if best_d < MIN_DELTA {
            for (_, dh, dl, ds) in &offsets {
                let cand = hsl_to_rgb(
                    h + dh * flip,
                    (s + ds).clamp(0.05, 1.0),
                    (l + dl * flip).clamp(0.1, 0.93),
                );
                let d = fixed
                    .iter()
                    .map(|f| delta(cand, *f))
                    .fold(f64::MAX, f64::min);
                if d > best_d {
                    best_d = d;
                    best = cand;
                }
                if best_d >= MIN_DELTA {
                    break;
                }
            }
        }
        out[i] = best;
        fixed.push(best);
    }
    out
}
