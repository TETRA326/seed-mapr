//! Seed Mapr core: data-driven Minecraft Java world generation (biomes + structure placement).

pub mod climate;
pub mod colors;
pub mod density;
pub mod noise;
pub mod pack;
pub mod quirks;
pub mod rng;
pub mod structure;
pub mod world;

use anyhow::Result;
use pack::{Loader, Registry, Source};
use quirks::Quirks;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const VANILLA_1_21_1: &[u8] = include_bytes!("../vanilla/1.21.1.zip");

/// Loaded data for one modpack (independent of seed).
pub struct Pack {
    pub registry: Registry,
    pub quirks: Quirks,
    pub presets: HashMap<String, Value>,
    pub loader: Loader,
}

impl Pack {
    /// `paths`: mod jars, datapack zips or folders (lowest priority first).
    /// `config_dir`: the instance's `config` folder, for mods whose worldgen reads config.
    pub fn load(paths: &[PathBuf], config_dir: Option<&Path>) -> Result<Self> {
        let vanilla = Source::from_zip_bytes("vanilla 1.21.1", VANILLA_1_21_1)?;
        let mut presets = HashMap::new();
        {
            let vreg = Registry::build(
                std::slice::from_ref(&vanilla),
                Loader::Vanilla,
                Default::default(),
            );
            for (preset, dim) in [
                ("minecraft:overworld", "minecraft:overworld"),
                ("minecraft:nether", "minecraft:the_nether"),
            ] {
                if let Some(b) = vreg
                    .get("dimension", dim)
                    .and_then(|d| d.pointer("/generator/biome_source/biomes"))
                {
                    presets.insert(preset.to_string(), b.clone());
                }
            }
        }
        let mut sources = vec![vanilla];
        let mut warnings = vec![];
        let loaded: Vec<Result<Source>> = {
            use rayon::prelude::*;
            paths
                .par_iter()
                .map(|p| {
                    if p.is_dir() {
                        Source::from_dir(p)
                    } else {
                        Source::from_zip_path(p)
                    }
                })
                .collect()
        };
        for s in loaded {
            match s {
                Ok(s) => sources.push(s),
                Err(e) => warnings.push(format!("{e:#}")),
            }
        }
        let loader = sources
            .iter()
            .find_map(|s| s.loader_hint())
            .unwrap_or(Loader::Vanilla);
        let (mut quirks, env) = Quirks::load(config_dir);
        let mut registry = Registry::build(&sources, loader, env);
        registry.warnings.extend(warnings);
        quirks.apply_registry(&registry);
        Ok(Self {
            registry,
            quirks,
            presets,
            loader,
        })
    }

    pub fn dimensions(&self) -> Vec<String> {
        self.registry.ids("dimension")
    }

    pub fn dimension(&self, id: &str, seed: i64) -> Result<world::Dimension> {
        world::Dimension::build(&self.registry, &self.quirks, &self.presets, id, seed)
    }
}

#[cfg(test)]
mod tests {
    use crate::Pack;

    fn grid(seed: i64, qy: i32, qx0: i32, qz0: i32, step: i32, expect: &[&str]) {
        let p = Pack::load(&[], None).unwrap();
        let d = p.dimension("minecraft:overworld", seed).unwrap();
        let mut c = d.ctx();
        for (k, e) in expect.iter().enumerate() {
            let (i, j) = ((k % 5) as i32, (k / 5) as i32);
            let b = d.biome(qx0 + i * step, qy, qz0 + j * step, &mut c);
            assert_eq!(
                d.biomes[b as usize],
                format!("minecraft:{e}"),
                "seed {seed} sample {k}"
            );
        }
    }

    /// Reference values from cubiomes (MC_1_21_1, getBiomeAt scale 4).
    #[test]
    fn vanilla_biomes_match_cubiomes() {
        grid(
            12345,
            16,
            -2000,
            -2000,
            400,
            &[
                "cold_ocean",
                "frozen_ocean",
                "snowy_taiga",
                "deep_cold_ocean",
                "old_growth_birch_forest",
                "birch_forest",
                "forest",
                "ocean",
                "beach",
                "dripstone_caves",
                "forest",
                "savanna",
                "wooded_badlands",
                "desert",
                "savanna",
                "river",
                "deep_ocean",
                "river",
                "grove",
                "ocean",
                "dripstone_caves",
                "grove",
                "frozen_ocean",
                "river",
                "windswept_forest",
            ],
        );
        grid(
            -4172144997902289642,
            -10,
            300,
            -900,
            333,
            &[
                "river",
                "lukewarm_ocean",
                "lush_caves",
                "taiga",
                "snowy_taiga",
                "river",
                "savanna",
                "jungle",
                "dripstone_caves",
                "deep_frozen_ocean",
                "ocean",
                "desert",
                "river",
                "sparse_jungle",
                "forest",
                "beach",
                "lukewarm_ocean",
                "warm_ocean",
                "warm_ocean",
                "savanna_plateau",
                "deep_lukewarm_ocean",
                "warm_ocean",
                "warm_ocean",
                "deep_lukewarm_ocean",
                "lukewarm_ocean",
            ],
        );
    }
}
