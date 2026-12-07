//! Map tiles: `smap://localhost/tile/<generation>/<zoom>/<x>/<y>.png?shade=1`
//!
//! Zoom z means 2^-z blocks per pixel (z = 0: one block per pixel). Tiles are 256 px.
//! Biomes are sampled once per quart (4x4 blocks) at most, then expanded.

use crate::World;
use std::sync::Arc;
use tauri::http::Response;

pub const TILE: i32 = 256;

fn respond(status: u16, ctype: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", ctype)
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "max-age=3600")
        .body(body)
        .unwrap()
}

pub fn handle(world: Option<Arc<World>>, uri: &str) -> Response<Vec<u8>> {
    let path = uri.split("://").nth(1).unwrap_or(uri);
    let path = path.split_once('/').map(|(_, p)| p).unwrap_or("");
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let parts: Vec<&str> = path.trim_end_matches(".png").split('/').collect();
    if parts.len() != 5 || parts[0] != "tile" {
        return respond(404, "text/plain", b"not found".to_vec());
    }
    let Some(w) = world else {
        return respond(503, "text/plain", b"no world".to_vec());
    };
    let generation: u64 = parts[1].parse().unwrap_or(0);
    if generation != w.generation {
        return respond(410, "text/plain", b"stale".to_vec());
    }
    let (Ok(z), Ok(tx), Ok(ty)) = (
        parts[2].parse::<i32>(),
        parts[3].parse::<i32>(),
        parts[4].parse::<i32>(),
    ) else {
        return respond(400, "text/plain", b"bad tile".to_vec());
    };
    let shade = query.contains("shade=1");
    let y_layer: Option<i32> = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("y="))
        .and_then(|v| v.parse().ok());
    let png = render(&w, z, tx, ty, shade, y_layer);
    respond(200, "image/png", png)
}

/// Renders one tile to PNG.
pub fn render(w: &World, z: i32, tx: i32, ty: i32, shade: bool, y_layer: Option<i32>) -> Vec<u8> {
    let d = &w.dim;
    let mut c = d.ctx();
    // block coordinates of the tile's top-left pixel and blocks per pixel (>= 1/4)
    let (bpp_num, bpp_den) = if z <= 0 {
        (1i64 << (-z), 1i64)
    } else {
        (1, 1i64 << z)
    };
    let bx0 = (tx as i64 * TILE as i64 * bpp_num) / bpp_den;
    let bz0 = (ty as i64 * TILE as i64 * bpp_num) / bpp_den;
    // sample grid: one sample per pixel, but never finer than one quart
    let block_span = (TILE as i64 * bpp_num / bpp_den).max(4);
    let step_blocks = (bpp_num / bpp_den).max(4); // blocks between samples
    let n = (block_span / step_blocks) as usize; // samples per side
    let fallback = if d.has_surface { d.sea_level } else { 64 };
    let shade = shade && y_layer.is_none() && d.has_surface;
    // +1 border sample on the top/left for hillshading
    let mut biome = vec![0u32; n * n];
    let mut height = vec![0f32; (n + 1) * (n + 1)];
    for sj in 0..=n {
        for si in 0..=n {
            let bx = (bx0 + (si as i64 - 1) * step_blocks) as i32;
            let bz = (bz0 + (sj as i64 - 1) * step_blocks) as i32;
            let inner = si > 0 && sj > 0;
            if !inner && !shade {
                continue;
            }
            let yf = match y_layer {
                Some(y) => y as f64,
                None if shade => d.surface_yf(bx, bz, fallback, &mut c),
                None => d.surface_y(bx, bz, fallback, &mut c) as f64,
            };
            height[sj * (n + 1) + si] = yf as f32;
            if inner {
                let y = yf.floor() as i32;
                biome[(sj - 1) * n + (si - 1)] = d.biome(bx >> 2, y >> 2, bz >> 2, &mut c);
            }
        }
    }
    if shade {
        // 3x3 box blur of the height field to suppress per-quart noise
        let m = n + 1;
        let src = height.clone();
        for j in 0..m {
            for i in 0..m {
                let mut acc = 0.0;
                let mut cnt = 0.0;
                for dj in -1i32..=1 {
                    for di in -1i32..=1 {
                        let (y, x) = (j as i32 + dj, i as i32 + di);
                        if y >= 0 && x >= 0 && (y as usize) < m && (x as usize) < m {
                            acc += src[y as usize * m + x as usize];
                            cnt += 1.0;
                        }
                    }
                }
                height[j * m + i] = acc / cnt;
            }
        }
    }
    let mut px = vec![0u8; (TILE * TILE * 3) as usize];
    let scale = TILE as usize / n; // pixels per sample
    for j in 0..n {
        for i in 0..n {
            let col = w.colors[biome[j * n + i] as usize];
            let mut rgb = [
                ((col >> 16) & 255) as f32,
                ((col >> 8) & 255) as f32,
                (col & 255) as f32,
            ];
            if shade {
                let h = height[(j + 1) * (n + 1) + (i + 1)];
                let hl = height[(j + 1) * (n + 1) + i];
                let hu = height[j * (n + 1) + (i + 1)];
                // light from the north-west; scale by sample spacing so all zooms look alike
                let slope = ((h - hl) + (h - hu)) / step_blocks as f32;
                let f = 1.0 + (slope * 0.5).clamp(-0.3, 0.3);
                for v in &mut rgb {
                    *v = (*v * f).min(255.0);
                }
            }
            for dy in 0..scale {
                let row = (j * scale + dy) * TILE as usize;
                for dx in 0..scale {
                    let o = (row + i * scale + dx) * 3;
                    px[o] = rgb[0] as u8;
                    px[o + 1] = rgb[1] as u8;
                    px[o + 2] = rgb[2] as u8;
                }
            }
        }
    }
    let mut out = Vec::with_capacity(32 * 1024);
    {
        let mut e = png::Encoder::new(&mut out, TILE as u32, TILE as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_compression(png::Compression::Fast);
        let mut wr = e.write_header().unwrap();
        wr.write_image_data(&px).unwrap();
    }
    out
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if ch.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if ch.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}
