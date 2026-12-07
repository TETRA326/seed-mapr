//! Developer CLI for Seed Mapr's core: sampling, rendering and structure listing.
//!
//!   seedmapr-cli sample  <seed> <qy> <qx0> <qz0> <n> <step> [mods...]
//!   seedmapr-cli render  <seed> <dim> <out.png> <cx> <cz> <blocks-per-px> <size> [--mods DIR] [--config DIR]
//!   seedmapr-cli structs <seed> <dim> <radius-chunks> [--mods DIR] [--config DIR]
//!   seedmapr-cli info    [--mods DIR] [--config DIR]

use anyhow::Result;
use rayon::prelude::*;
use seedmapr_core::{colors, pack, world::parse_seed, Pack};
use std::path::PathBuf;
use std::time::Instant;

fn opt(args: &[String], k: &str) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

fn load(args: &[String]) -> Result<Pack> {
    let t = Instant::now();
    let mut paths = vec![];
    if let Some(m) = opt(args, "--mods") {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&m)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        v.sort();
        paths.extend(v);
    }
    if let Some(i) = opt(args, "--instance") {
        paths.extend(pack::discover(&i));
    }
    let cfg = opt(args, "--config");
    let p = Pack::load(&paths, cfg.as_deref())?;
    eprintln!(
        "loaded {} sources in {:?} (loader {:?})",
        paths.len(),
        t.elapsed(),
        p.loader
    );
    for w in &p.registry.warnings {
        eprintln!("warn: {w}");
    }
    for n in &p.quirks.notes {
        eprintln!("note: {n}");
    }
    Ok(p)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("sample") => {
            let seed = parse_seed(&args[2]);
            let n = |i: usize| args[i].parse::<i32>().unwrap();
            let (qy, qx0, qz0, cnt, step) = (n(3), n(4), n(5), n(6), n(7));
            let p = load(&args)?;
            let d = p.dimension("minecraft:overworld", seed)?;
            let mut c = d.ctx();
            for j in 0..cnt {
                for i in 0..cnt {
                    let b = d.biome(qx0 + i * step, qy, qz0 + j * step, &mut c);
                    println!("{}", d.biomes[b as usize].trim_start_matches("minecraft:"));
                }
            }
        }
        Some("render") => {
            let seed = parse_seed(&args[2]);
            let dim = &args[3];
            let out = &args[4];
            let n = |i: usize| args[i].parse::<i32>().unwrap();
            let (cx, cz, bpp, size) = (n(5), n(6), n(7), n(8));
            let p = load(&args)?;
            let t = Instant::now();
            let d = p.dimension(dim, seed)?;
            eprintln!(
                "built {dim} in {:?}; {} biomes; warnings {:?}",
                t.elapsed(),
                d.biomes.len(),
                d.warnings
            );
            let cols = colors::assign(
                &d.biomes,
                |id| p.registry.get("worldgen/biome", id).cloned(),
                &Default::default(),
            );
            let t = Instant::now();
            let rows: Vec<Vec<u8>> = (0..size)
                .into_par_iter()
                .map(|py| {
                    let mut c = d.ctx();
                    let mut row = Vec::with_capacity(size as usize * 3);
                    for px in 0..size {
                        let bx = cx + (px - size / 2) * bpp;
                        let bz = cz + (py - size / 2) * bpp;
                        let b = d.surface_biome(bx >> 2, bz >> 2, 64, &mut c);
                        let col = cols[b as usize];
                        row.extend_from_slice(&[(col >> 16) as u8, (col >> 8) as u8, col as u8]);
                    }
                    row
                })
                .collect();
            let el = t.elapsed();
            eprintln!(
                "rendered {}x{} in {:?} ({:.2} us/px)",
                size,
                size,
                el,
                el.as_secs_f64() * 1e6 / (size * size) as f64
            );
            let f = std::fs::File::create(out)?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), size as u32, size as u32);
            e.set_color(png::ColorType::Rgb);
            let mut w = e.write_header()?;
            w.write_image_data(&rows.concat())?;
            if std::env::var("SM_STATS").is_ok() {
                let mut counts = std::collections::HashMap::<u32, usize>::new();
                let all = rows.concat();
                for px in all.chunks(3) {
                    let col = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | px[2] as u32;
                    *counts.entry(col).or_default() += 1;
                }
                let mut v: Vec<_> = counts.into_iter().collect();
                v.sort_by(|a, b| b.1.cmp(&a.1));
                for (col, n) in v.iter().take(60) {
                    let names: Vec<&str> = d
                        .biomes
                        .iter()
                        .zip(&cols)
                        .filter(|(_, c)| **c == *col)
                        .map(|(b, _)| b.as_str())
                        .collect();
                    println!("{n:7} #{col:06x} {}", names.join(","));
                }
            }
        }
        Some("structs") => {
            let seed = parse_seed(&args[2]);
            let dim = &args[3];
            let r: i32 = args[4].parse()?;
            let p = load(&args)?;
            let d = p.dimension(dim, seed)?;
            let t = Instant::now();
            let s = seedmapr_core::structure::Structures::new(&p.registry, &d, seed);
            for w in &s.warnings {
                eprintln!("warn: {w}");
            }
            let only: Option<std::collections::HashSet<String>> = std::env::var("SM_ONLY")
                .ok()
                .map(|v| v.split(',').map(String::from).collect());
            let found = s.in_area(&d, -r, -r, r, r, only.as_ref());
            eprintln!(
                "{} structures in {:?} ({} sets)",
                found.len(),
                t.elapsed(),
                s.sets.len()
            );
            for f in found {
                println!("{} {} {}", f.structure, f.x, f.z);
            }
        }
        Some("surf") => {
            let seed = parse_seed(&args[2]);
            let n = |i: usize| args[i].parse::<i32>().unwrap();
            let (qx0, qz0, cnt) = (n(3), n(4), n(5));
            let p = load(&args)?;
            let d = p.dimension("minecraft:overworld", seed)?;
            let mut c = d.ctx();
            for j in 0..cnt {
                for i in 0..cnt {
                    let (qx, qz) = (qx0 + i, qz0 + j);
                    let y = d.surface_y(qx << 2, qz << 2, 64, &mut c);
                    let b = d.surface_biome(qx, qz, 64, &mut c);
                    println!(
                        "{} {}",
                        y,
                        d.biomes[b as usize].trim_start_matches("minecraft:")
                    );
                }
            }
        }
        Some("info") => {
            let p = load(&args)?;
            println!("dimensions: {:?}", p.dimensions());
            for s in &p.registry.sources {
                println!("source: {s}");
            }
        }
        _ => eprintln!("see source for usage"),
    }
    Ok(())
}
