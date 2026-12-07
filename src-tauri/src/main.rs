// Seed Mapr desktop app: Tauri shell around seedmapr-core.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod instances;
mod tiles;

use seedmapr_core::{colors, structure::Structures, world::Dimension, Pack};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{Manager, State};

pub struct World {
    pub dim: Dimension,
    pub colors: Vec<u32>,
    pub structures: Structures,
    pub generation: u64,
}

#[derive(Default)]
pub struct AppState {
    pack: RwLock<Option<Arc<Pack>>>,
    world: RwLock<Option<Arc<World>>>,
    generation: Mutex<u64>,
    color_overrides: RwLock<HashMap<String, u32>>,
}

type Res<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
struct PackInfo {
    sources: Vec<String>,
    dimensions: Vec<String>,
    loader: String,
    warnings: Vec<String>,
    notes: Vec<String>,
    mods: usize,
    millis: u128,
}

/// Loads mods/datapacks/config from an instance folder (the folder that contains `mods`).
/// `world` optionally adds that save's datapacks on top.
#[tauri::command]
async fn load_instance(
    state: State<'_, AppState>,
    path: String,
    world: Option<String>,
) -> Res<PackInfo> {
    let t = std::time::Instant::now();
    let dir = PathBuf::from(&path);
    let mut paths = seedmapr_core::pack::discover(&dir);
    if let Some(w) = &world {
        let wd = dir.join("saves").join(w).join("datapacks");
        if let Ok(rd) = std::fs::read_dir(&wd) {
            let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
            v.sort();
            paths.extend(v);
        }
    }
    let cfg = dir.join("config");
    let pack = tauri::async_runtime::spawn_blocking(move || {
        Pack::load(&paths, cfg.is_dir().then_some(cfg.as_path()))
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    let info = PackInfo {
        sources: pack.registry.sources.clone(),
        dimensions: pack.dimensions(),
        loader: format!("{:?}", pack.loader),
        warnings: pack.registry.warnings.clone(),
        notes: pack.quirks.notes.clone(),
        mods: pack.registry.mods.len(),
        millis: t.elapsed().as_millis(),
    };
    *state.pack.write().unwrap() = Some(Arc::new(pack));
    *state.world.write().unwrap() = None;
    Ok(info)
}

/// Vanilla only (no instance selected).
#[tauri::command]
async fn load_vanilla(state: State<'_, AppState>) -> Res<PackInfo> {
    let t = std::time::Instant::now();
    let pack = Pack::load(&[], None).map_err(err)?;
    let info = PackInfo {
        sources: pack.registry.sources.clone(),
        dimensions: pack.dimensions(),
        loader: "Vanilla".into(),
        warnings: vec![],
        notes: vec![],
        mods: 0,
        millis: t.elapsed().as_millis(),
    };
    *state.pack.write().unwrap() = Some(Arc::new(pack));
    *state.world.write().unwrap() = None;
    Ok(info)
}

#[derive(Serialize)]
struct BiomeEntry {
    id: String,
    color: String,
}

#[derive(Serialize)]
struct StructEntry {
    id: String,
    set: String,
    exact: bool,
    /// expected starts per 100x100 chunks (before biome checks)
    density: f32,
}

#[derive(Serialize)]
struct WorldInfo {
    generation: u64,
    seed: String,
    dimension: String,
    biomes: Vec<BiomeEntry>,
    structures: Vec<StructEntry>,
    warnings: Vec<String>,
    sea_level: i32,
    millis: u128,
}

#[tauri::command]
async fn open_world(state: State<'_, AppState>, seed: String, dimension: String) -> Res<WorldInfo> {
    let t = std::time::Instant::now();
    let pack = state.pack.read().unwrap().clone().ok_or("no pack loaded")?;
    let seed_v = seedmapr_core::world::parse_seed(&seed);
    let overrides = state.color_overrides.read().unwrap().clone();
    let dim_id = dimension.clone();
    let built = tauri::async_runtime::spawn_blocking(
        move || -> anyhow::Result<(Dimension, Vec<u32>, Structures)> {
            let dim = pack.dimension(&dim_id, seed_v)?;
            let cols = colors::assign(
                &dim.biomes,
                |id| pack.registry.get("worldgen/biome", id).cloned(),
                &overrides,
            );
            let st = Structures::new(&pack.registry, &dim, seed_v);
            Ok((dim, cols, st))
        },
    )
    .await
    .map_err(err)?
    .map_err(err)?;
    let (dim, cols, st) = built;
    let generation = {
        let mut g = state.generation.lock().unwrap();
        *g += 1;
        *g
    };
    let mut warnings = dim.warnings.clone();
    warnings.extend(st.warnings.iter().cloned());
    let mut structs: Vec<StructEntry> = vec![];
    let mut seen = HashSet::new();
    for s in &st.sets {
        for (i, _) in &s.structures {
            let si = &st.structs[*i];
            if seen.insert(si.id.clone()) {
                let exact = si.exact
                    && matches!(
                        s.placement_type.as_str(),
                        "minecraft:random_spread" | "minecraft:concentric_rings"
                    );
                let density = match &s.placement {
                    seedmapr_core::structure::Placement::Spread { spacing, .. } => {
                        10000.0 * s.frequency.min(1.0) / (*spacing as f32 * *spacing as f32)
                    }
                    seedmapr_core::structure::Placement::Rings { .. } => 0.0,
                };
                structs.push(StructEntry {
                    id: si.id.clone(),
                    set: s.id.clone(),
                    exact,
                    density,
                });
            }
        }
    }
    structs.sort_by(|a, b| a.id.cmp(&b.id));
    let info = WorldInfo {
        generation,
        seed: seed_v.to_string(),
        dimension: dimension.clone(),
        biomes: dim
            .biomes
            .iter()
            .zip(&cols)
            .map(|(b, c)| BiomeEntry {
                id: b.clone(),
                color: format!("#{c:06x}"),
            })
            .collect(),
        structures: structs,
        warnings,
        sea_level: dim.sea_level,
        millis: t.elapsed().as_millis(),
    };
    *state.world.write().unwrap() = Some(Arc::new(World {
        dim,
        colors: cols,
        structures: st,
        generation,
    }));
    Ok(info)
}

#[derive(Serialize)]
struct Probe {
    biome: String,
    y: i32,
}

#[tauri::command]
fn probe(state: State<'_, AppState>, x: i32, z: i32) -> Res<Probe> {
    let w = state.world.read().unwrap().clone().ok_or("no world")?;
    let mut c = w.dim.ctx();
    let fallback = if w.dim.has_surface {
        w.dim.sea_level
    } else {
        64
    };
    let y = w.dim.surface_y(x, z, fallback, &mut c);
    let b = w.dim.biome(x >> 2, y >> 2, z >> 2, &mut c);
    Ok(Probe {
        biome: w.dim.biomes[b as usize].clone(),
        y,
    })
}

/// Structures whose start chunk is inside the block rectangle, limited to `only` ids.
#[tauri::command]
async fn structures_in(
    state: State<'_, AppState>,
    min_x: i32,
    min_z: i32,
    max_x: i32,
    max_z: i32,
    only: Vec<String>,
) -> Res<Vec<seedmapr_core::structure::Found>> {
    let w = state.world.read().unwrap().clone().ok_or("no world")?;
    if only.is_empty() {
        return Ok(vec![]);
    }
    let only: HashSet<String> = only.into_iter().collect();
    tauri::async_runtime::spawn_blocking(move || {
        w.structures.in_area(
            &w.dim,
            min_x >> 4,
            min_z >> 4,
            max_x >> 4,
            max_z >> 4,
            Some(&only),
        )
    })
    .await
    .map_err(err)
}

/// Nearest structure of a type, searching outward in square rings up to `radius` blocks.
#[tauri::command]
async fn locate(
    state: State<'_, AppState>,
    ids: Vec<String>,
    x: i32,
    z: i32,
    radius: i32,
) -> Res<Option<seedmapr_core::structure::Found>> {
    let w = state.world.read().unwrap().clone().ok_or("no world")?;
    tauri::async_runtime::spawn_blocking(move || {
        let only: HashSet<String> = ids.into_iter().collect();
        let (cx, cz) = (x >> 4, z >> 4);
        let max = (radius >> 4).max(1);
        let mut r = 32;
        loop {
            let found = w
                .structures
                .in_area(&w.dim, cx - r, cz - r, cx + r, cz + r, Some(&only));
            let best = found.into_iter().min_by_key(|f| {
                let dx = (f.x - x) as i64;
                let dz = (f.z - z) as i64;
                dx * dx + dz * dz
            });
            if let Some(b) = best {
                return Some(b);
            }
            if r >= max {
                return None;
            }
            r = (r * 2).min(max);
        }
    })
    .await
    .map_err(err)
}

#[tauri::command]
fn set_color_overrides(state: State<'_, AppState>, overrides: HashMap<String, String>) {
    let parsed = overrides
        .into_iter()
        .filter_map(|(k, v)| {
            u32::from_str_radix(v.trim_start_matches('#'), 16)
                .ok()
                .map(|c| (k, c))
        })
        .collect();
    *state.color_overrides.write().unwrap() = parsed;
}

fn config_dir(app: &tauri::AppHandle) -> PathBuf {
    let d = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&d);
    d
}

#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> serde_json::Value {
    std::fs::read_to_string(config_dir(&app).join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::json!({}))
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: serde_json::Value) -> Res<()> {
    std::fs::write(
        config_dir(&app).join("settings.json"),
        serde_json::to_string_pretty(&settings).map_err(err)?,
    )
    .map_err(err)
}

/// Custom structure icons: PNG/SVG files in <config>/icons named `<namespace>/<path>.png`
/// or `<namespace>__<path with / as _>.png`. Returns id -> data URL.
#[tauri::command]
fn load_icons(app: tauri::AppHandle) -> (String, HashMap<String, String>) {
    let dir = config_dir(&app).join("icons");
    let _ = std::fs::create_dir_all(&dir);
    let mut out = HashMap::new();
    fn walk(base: &std::path::Path, d: &std::path::Path, out: &mut HashMap<String, String>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let mime = match ext.as_str() {
                "png" => "image/png",
                "svg" => "image/svg+xml",
                "webp" => "image/webp",
                _ => continue,
            };
            let rel = p
                .strip_prefix(base)
                .unwrap()
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            let id = match rel.split_once('/') {
                Some((ns, path)) => format!("{ns}:{path}"),
                None => match rel.split_once("__") {
                    Some((ns, path)) => format!("{ns}:{path}"),
                    None => format!("minecraft:{rel}"),
                },
            };
            if let Ok(bytes) = std::fs::read(&p) {
                out.insert(id, format!("data:{mime};base64,{}", tiles::base64(&bytes)));
            }
        }
    }
    walk(&dir, &dir, &mut out);
    (dir.to_string_lossy().to_string(), out)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .register_asynchronous_uri_scheme_protocol("smap", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let state = app.state::<AppState>();
            let world = state.world.read().unwrap().clone();
            let uri = request.uri().to_string();
            rayon::spawn(move || {
                let resp = tiles::handle(world, &uri);
                responder.respond(resp);
            });
        })
        .invoke_handler(tauri::generate_handler![
            load_instance,
            load_vanilla,
            open_world,
            probe,
            structures_in,
            locate,
            set_color_overrides,
            get_settings,
            save_settings,
            load_icons,
            instances::detect_instances,
            instances::list_worlds,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Seed Mapr");
}
