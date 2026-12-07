//! Behaviour of specific mods that lives in their Java code rather than their data files.
//!
//! Each quirk is small: a config-backed constant, a noise seeding rename, or a data-driven
//! modifier (Lithostitched) that the game applies at load time.

use crate::pack::{CondEnv, Registry};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Quirks {
    /// "<function type>/<option>" -> value
    values: HashMap<String, f64>,
    /// density function id -> wrapper JSON (lithostitched:wrap_density_function)
    wrappers: HashMap<String, Value>,
    pub notes: Vec<String>,
}

/// Strips // line comments (Tectonic writes its config with them).
fn strip_comments(s: &str) -> String {
    s.lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with("//") {
                ""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn read_json(p: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&strip_comments(&s)).ok()
}

impl Quirks {
    /// Reads mod configs from an instance's `config` folder (if given) and fills defaults.
    pub fn load(config_dir: Option<&Path>) -> (Self, CondEnv) {
        let mut q = Quirks::default();
        let mut env = CondEnv::default();

        // --- Tectonic (dev.worldgen.tectonic.config.codec.ConfigCodec defaults)
        let mut t = HashMap::from([
            ("final_multiplier", 1.125),
            ("erosion_scale", 0.25),
            ("ocean_depth", -0.15),
            ("deep_ocean_depth", -0.45),
            ("desert_dunes", 1.0),
            ("underground_rivers", 1.0),
            ("lava_rivers", 1.0),
        ]);
        let mut increased_height = false;
        if let Some(cfg) = config_dir.and_then(|d| read_json(&d.join("tectonic.json"))) {
            let sc = cfg.get("terrain_scales");
            let tg = cfg.get("feature_toggles");
            let f = |o: Option<&Value>, k: &str| o.and_then(|o| o.get(k)).and_then(|v| v.as_f64());
            let b = |o: Option<&Value>, k: &str| o.and_then(|o| o.get(k)).and_then(|v| v.as_bool());
            if let Some(v) = f(sc, "vertical_multiplier") {
                t.insert("final_multiplier", v);
            }
            if let Some(v) = f(sc, "erosion_scale") {
                t.insert("erosion_scale", v);
            }
            if let Some(v) = f(sc, "ocean_depth") {
                t.insert("ocean_depth", v);
            }
            if let Some(v) = f(sc, "deep_ocean_depth") {
                t.insert("deep_ocean_depth", v);
            }
            for (k, name) in [
                ("desert_dunes", "desert_dunes"),
                ("underground_rivers", "underground_rivers"),
                ("lava_rivers", "lava_rivers"),
            ] {
                if let Some(v) = b(tg, name) {
                    t.insert(k, if v { 1.0 } else { 0.0 });
                }
            }
            if let Some(v) = b(tg, "increased_height") {
                increased_height = v;
            }
            q.notes.push("Read Tectonic config".into());
        }
        for (k, v) in t {
            q.values.insert(format!("tectonic:config/{k}"), v);
            q.values.insert(format!("tectonic:config_noise/{k}"), v);
        }
        env.flags
            .insert("tectonic:config/increased_height".into(), increased_height);
        env.flags.insert("tectonic:config/legacy".into(), false);

        // --- Deeper Oceans (ConfigState default depth_multiplier = 2.0)
        let mut dm = 2.0;
        if let Some(v) = config_dir
            .and_then(|d| read_json(&d.join("deeper_oceans.json")))
            .and_then(|c| c.get("depth_multiplier").and_then(|v| v.as_f64()))
        {
            dm = v;
        }
        q.values
            .insert("deeper_oceans:depth_multiplier/".into(), dm);

        (q, env)
    }

    /// Collects data-driven modifiers once the registry is built.
    pub fn apply_registry(&mut self, reg: &Registry) {
        for id in reg.ids("lithostitched/worldgen_modifier") {
            let Some(m) = reg.get("lithostitched/worldgen_modifier", &id) else {
                continue;
            };
            let t = m.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if t == "lithostitched:wrap_density_function" {
                if let (Some(target), Some(w)) = (
                    m.get("target_function").and_then(|t| t.as_str()),
                    m.get("wrapper_function"),
                ) {
                    let target = if target.contains(':') {
                        target.to_string()
                    } else {
                        format!("minecraft:{target}")
                    };
                    if self.wrappers.insert(target.clone(), w.clone()).is_some() {
                        self.notes
                            .push(format!("multiple wrappers for {target}; using {id}"));
                    }
                }
            }
        }
    }

    pub fn wrapper_for(&self, id: &str) -> Option<&Value> {
        self.wrappers.get(id)
    }

    pub fn config_value(&self, ty: &str, option: &str) -> f64 {
        self.values
            .get(&format!("{ty}/{option}"))
            .copied()
            .unwrap_or(0.0)
    }

    /// Density function types that are a constant read from a mod config.
    pub fn constant_function(&self, ty: &str, o: &Value) -> Option<f64> {
        let option = o.get("option").and_then(|v| v.as_str()).unwrap_or("");
        self.values.get(&format!("{ty}/{option}")).copied()
    }

    /// Vanilla structures that a loaded mod turns off in code (YUNG's "Better ..." series).
    pub fn disabled_structures(mods: &std::collections::HashSet<String>) -> Vec<&'static str> {
        const TABLE: &[(&str, &[&str])] = &[
            (
                "bettermineshafts",
                &["minecraft:mineshaft", "minecraft:mineshaft_mesa"],
            ),
            ("betteroceanmonuments", &["minecraft:monument"]),
            ("betterstrongholds", &["minecraft:stronghold"]),
            ("betterdeserttemples", &["minecraft:desert_pyramid"]),
            ("betterjungletemples", &["minecraft:jungle_pyramid"]),
            ("betterwitchhuts", &["minecraft:swamp_hut"]),
            ("betterfortresses", &["minecraft:fortress"]),
        ];
        TABLE
            .iter()
            .filter(|(m, _)| mods.contains(*m))
            .flat_map(|(_, v)| v.iter().copied())
            .collect()
    }

    /// The name a noise is seeded with (normally its id).
    pub fn noise_seed_name(&self, id: &str) -> String {
        // Tectonic's NoisesMixin seeds tectonic:parameter/<x> as minecraft:<x>
        if let Some(rest) = id.strip_prefix("tectonic:parameter/") {
            return format!("minecraft:{rest}");
        }
        id.to_string()
    }
}
