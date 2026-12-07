# Seed Mapr

A desktop seed map viewer for **Minecraft Java Edition** that understands your **mods and datapacks**.
Point it at a launcher instance and it reads the worldgen data straight out of the mod jars — no
game running in the background.

- **Biomes** — exact for vanilla (checked sample-for-sample against
  [cubiomes](https://github.com/Cubitect/cubiomes)), and data-driven for modded worldgen
  (Terralith, Tectonic, Nullscape, Lithostitched modifiers, …).
- **Structures** — placement from `structure_set` data (random spread, concentric rings, exclusion
  zones, frequency reducers), with a biome check at the structure's start height. Structures that
  rely on custom mod code are marked **≈ approximate**.
- **Fast** — Rust world generation, multi-threaded tile rendering, ~2 µs per biome sample.
- Biome colours: the familiar AMIDST/cubiomes palette for vanilla; modded biomes get colours
  from keywords and their own grass/foliage colours, nudged apart so no two look alike.
  Click a swatch in the Biomes tab to change one.
- Structure icons: drop PNG/SVG files into the icons folder shown in the **Info** tab, named
  `<namespace>/<structure>.png` (e.g. `cataclysm/acropolis.png`). Everything else gets a
  keyword-based default icon.

## Using it

1. Download the installer from the latest
   [Build workflow run](../../actions/workflows/build.yml) (artifact **SeedMapr-windows**) or a release.
2. On first start, pick your instance (Prism, MultiMC, CurseForge, Modrinth, ATLauncher and the
   vanilla launcher are detected), or browse to the folder that contains `mods`.
3. Enter a seed and press **Show map**.

Right-click the map to copy coordinates. Click a structure for its coordinates and a `/tp` command.
The ⌖ button next to a structure type jumps to the nearest one.

## Supported now

| | |
|---|---|
| Minecraft | Java 1.21.1 |
| Loaders | vanilla, NeoForge (Fabric data loading works; untested) |
| Dimensions | any `minecraft:noise` dimension: Overworld, Nether, End and modded ones |

Planned: more versions in the version menu, Fabric testing, world-save reading polish, a 3D view
when zoomed in.

## Mod-specific behaviour

Some mods change worldgen in Java code. Seed Mapr re-implements the ones that matter
(`crates/core/src/quirks.rs`):

- **Tectonic** — `tectonic:config` / `tectonic:config_noise` density functions (read from
  `config/tectonic.json`, defaults otherwise), its built-in datapack and overlays, and its noise
  re-seeding.
- **Lithostitched** — `wrap_density_function` modifiers.
- **Deeper Oceans** — `depth_multiplier`.
- **YUNG's Better …** — the vanilla structures they replace are hidden.

Custom structure placements from other mods (Cataclysm, YUNG's API, …) are treated as random
spread with their spacing/separation/salt, so they may show a few structures that do not
actually generate.

## Development

```
crates/core   world generation (no UI)
crates/cli    developer CLI: sample / render / structs / info
src-tauri     desktop app (Tauri 2)
ui            map UI (Vite + TypeScript + Leaflet)
scripts       bundle_vanilla.py builds crates/core/vanilla/<version>.zip from misode/mcmeta
```

```sh
cd ui && npm install && cd ..
ui/node_modules/.bin/tauri dev          # run the app
ui/node_modules/.bin/tauri build        # installer
cargo run -p seedmapr-cli --release -- render 12345 minecraft:overworld out.png 0 0 16 512 --instance <path>
```

Vanilla worldgen data comes from [misode/mcmeta](https://github.com/misode/mcmeta).
Algorithms follow Minecraft's own code, with [cubiomes](https://github.com/Cubitect/cubiomes) and
[deepslate](https://github.com/misode/deepslate) as references.
