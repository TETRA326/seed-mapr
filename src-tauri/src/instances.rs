//! Finds Minecraft instances from common launchers and reads world saves.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
pub struct Instance {
    pub name: String,
    pub launcher: String,
    pub path: String,
    pub mods: usize,
}

fn count_mods(p: &Path) -> usize {
    std::fs::read_dir(p.join("mods"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().map(|x| x == "jar").unwrap_or(false))
                .count()
        })
        .unwrap_or(0)
}

fn push_children(out: &mut Vec<Instance>, root: &Path, launcher: &str, sub: Option<&str>) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    v.sort();
    for p in v {
        let game = match sub {
            Some(s) if p.join(s).is_dir() => p.join(s),
            Some(_) if p.join(".minecraft").is_dir() => p.join(".minecraft"),
            _ => p.clone(),
        };
        if !game.join("mods").is_dir() && !game.join("saves").is_dir() {
            continue;
        }
        out.push(Instance {
            name: p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            launcher: launcher.into(),
            path: game.to_string_lossy().to_string(),
            mods: count_mods(&game),
        });
    }
}

#[tauri::command]
pub fn detect_instances() -> Vec<Instance> {
    let mut out = vec![];
    let roaming = dirs::config_dir(); // %APPDATA% on Windows, ~/.config on Linux
    let home = dirs::home_dir();
    let data = dirs::data_dir();
    let mut roots: Vec<(PathBuf, &str, Option<&str>)> = vec![];
    for base in [
        roaming.clone(),
        data.clone(),
        home.as_ref().map(|h| h.join(".local/share")),
    ]
    .into_iter()
    .flatten()
    {
        roots.push((
            base.join("PrismLauncher/instances"),
            "Prism",
            Some("minecraft"),
        ));
        roots.push((base.join("MultiMC/instances"), "MultiMC", Some("minecraft")));
        roots.push((base.join("ModrinthApp/profiles"), "Modrinth", None));
        roots.push((base.join("com.modrinth.theseus/profiles"), "Modrinth", None));
        roots.push((base.join(".ftba/instances"), "FTB", None));
        roots.push((base.join("ATLauncher/instances"), "ATLauncher", None));
        roots.push((
            base.join("gdlauncher_carbon/data/instances"),
            "GDLauncher",
            Some("instance"),
        ));
    }
    if let Some(h) = &home {
        roots.push((h.join("curseforge/minecraft/Instances"), "CurseForge", None));
        roots.push((
            h.join("Documents/Curseforge/Minecraft/Instances"),
            "CurseForge",
            None,
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for (r, l, s) in roots {
        if seen.insert(r.clone()) {
            push_children(&mut out, &r, l, s);
        }
    }
    for p in [
        roaming.map(|r| r.join(".minecraft")),
        home.map(|h| h.join(".minecraft")),
    ]
    .into_iter()
    .flatten()
    {
        if p.is_dir() && seen.insert(p.clone()) {
            out.push(Instance {
                name: ".minecraft".into(),
                launcher: "Vanilla launcher".into(),
                path: p.to_string_lossy().to_string(),
                mods: count_mods(&p),
            });
        }
    }
    out
}

#[derive(Serialize)]
pub struct WorldSave {
    pub folder: String,
    pub name: String,
    pub seed: Option<String>,
    pub version: Option<String>,
}

#[derive(serde::Deserialize)]
struct LevelDat {
    #[serde(rename = "Data")]
    data: LevelData,
}

#[derive(serde::Deserialize)]
struct LevelData {
    #[serde(rename = "LevelName")]
    level_name: Option<String>,
    #[serde(rename = "WorldGenSettings")]
    world_gen_settings: Option<WorldGen>,
    #[serde(rename = "RandomSeed")]
    random_seed: Option<i64>,
    #[serde(rename = "Version")]
    version: Option<Version>,
}

#[derive(serde::Deserialize)]
struct WorldGen {
    seed: i64,
}

#[derive(serde::Deserialize)]
struct Version {
    #[serde(rename = "Name")]
    name: Option<String>,
}

fn read_level(p: &Path) -> Option<LevelData> {
    use std::io::Read;
    let f = std::fs::File::open(p).ok()?;
    let mut d = flate2::read::GzDecoder::new(f);
    let mut buf = vec![];
    d.read_to_end(&mut buf).ok()?;
    fastnbt::from_bytes::<LevelDat>(&buf).ok().map(|l| l.data)
}

/// Worlds in `<instance>/saves`, with their seed read from level.dat.
#[tauri::command]
pub fn list_worlds(path: String) -> Vec<WorldSave> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(Path::new(&path).join("saves")) else {
        return out;
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("level.dat").is_file())
        .collect();
    v.sort();
    for p in v {
        let folder = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let lvl = read_level(&p.join("level.dat"));
        out.push(WorldSave {
            name: lvl
                .as_ref()
                .and_then(|l| l.level_name.clone())
                .unwrap_or_else(|| folder.clone()),
            seed: lvl
                .as_ref()
                .and_then(|l| {
                    l.world_gen_settings
                        .as_ref()
                        .map(|w| w.seed)
                        .or(l.random_seed)
                })
                .map(|s| s.to_string()),
            version: lvl
                .as_ref()
                .and_then(|l| l.version.as_ref().and_then(|v| v.name.clone())),
            folder,
        });
    }
    out
}
