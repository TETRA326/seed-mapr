//! Ports of ImprovedNoise, PerlinNoise, NormalNoise, BlendedNoise and SimplexNoise.

use crate::rng::{AnyRng, LegacyRandom, Rng};

const GRADIENT: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

#[inline]
fn grad_dot(h: u8, x: f64, y: f64, z: f64) -> f64 {
    let g = &GRADIENT[(h & 15) as usize];
    g[0] * x + g[1] * y + g[2] * z
}
#[inline]
fn smoothstep(x: f64) -> f64 {
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}
#[inline]
pub fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
#[inline]
fn lerp2(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> f64 {
    lerp(b, lerp(a, c, d), lerp(a, e, f))
}
#[inline]
#[allow(clippy::too_many_arguments)]
fn lerp3(
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
    g: f64,
    h: f64,
    i: f64,
    j: f64,
    k: f64,
) -> f64 {
    lerp(c, lerp2(a, b, d, e, f, g), lerp2(a, b, h, i, j, k))
}
#[inline]
pub fn lfloor(x: f64) -> i64 {
    let i = x as i64;
    if x < i as f64 {
        i - 1
    } else {
        i
    }
}
#[inline]
pub fn ifloor(x: f64) -> i32 {
    let i = x as i32;
    if x < i as f64 {
        i - 1
    } else {
        i
    }
}
#[inline]
pub fn wrap(x: f64) -> f64 {
    x - lfloor(x / 3.3554432E7 + 0.5) as f64 * 3.3554432E7
}
pub fn clamped_lerp(a: f64, b: f64, t: f64) -> f64 {
    if t < 0.0 {
        a
    } else if t > 1.0 {
        b
    } else {
        lerp(t, a, b)
    }
}

#[derive(Clone)]
pub struct ImprovedNoise {
    p: [u8; 256],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}

impl ImprovedNoise {
    pub fn new(r: &mut impl Rng) -> Self {
        let xo = r.next_double() * 256.0;
        let yo = r.next_double() * 256.0;
        let zo = r.next_double() * 256.0;
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256 {
            let j = r.next_int_bounded(256 - i as i32) as usize;
            p.swap(i, i + j);
        }
        Self { p, xo, yo, zo }
    }
    #[inline]
    fn perm(&self, i: i32) -> i32 {
        self.p[(i & 0xFF) as usize] as i32
    }
    pub fn noise(&self, x: f64, y: f64, z: f64, y_scale: f64, y_max: f64) -> f64 {
        let d = x + self.xo;
        let e = y + self.yo;
        let f = z + self.zo;
        let i = ifloor(d);
        let j = ifloor(e);
        let k = ifloor(f);
        let g = d - i as f64;
        let h = e - j as f64;
        let l = f - k as f64;
        let o = if y_scale != 0.0 {
            let m = if y_max >= 0.0 && y_max < h { y_max } else { h };
            (m / y_scale + 1.0E-7f32 as f64).floor() * y_scale
        } else {
            0.0
        };
        self.sample_and_lerp(i, j, k, g, h - o, l, h)
    }
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn sample_and_lerp(&self, x: i32, y: i32, z: i32, dx: f64, dy: f64, dz: f64, ody: f64) -> f64 {
        let i = self.perm(x);
        let j = self.perm(x + 1);
        let k = self.perm(i + y);
        let l = self.perm(i + y + 1);
        let m = self.perm(j + y);
        let n = self.perm(j + y + 1);
        let d = grad_dot(self.perm(k + z) as u8, dx, dy, dz);
        let e = grad_dot(self.perm(m + z) as u8, dx - 1.0, dy, dz);
        let f = grad_dot(self.perm(l + z) as u8, dx, dy - 1.0, dz);
        let g = grad_dot(self.perm(n + z) as u8, dx - 1.0, dy - 1.0, dz);
        let h = grad_dot(self.perm(k + z + 1) as u8, dx, dy, dz - 1.0);
        let o = grad_dot(self.perm(m + z + 1) as u8, dx - 1.0, dy, dz - 1.0);
        let q = grad_dot(self.perm(l + z + 1) as u8, dx, dy - 1.0, dz - 1.0);
        let r = grad_dot(self.perm(n + z + 1) as u8, dx - 1.0, dy - 1.0, dz - 1.0);
        lerp3(
            smoothstep(dx),
            smoothstep(ody),
            smoothstep(dz),
            d,
            e,
            f,
            g,
            h,
            o,
            q,
            r,
        )
    }
}

#[derive(Clone)]
pub struct PerlinNoise {
    levels: Vec<Option<ImprovedNoise>>,
    amplitudes: Vec<f64>,
    lowest_freq_input: f64,
    lowest_freq_value: f64,
}

impl PerlinNoise {
    /// PerlinNoise.create (new factory)
    pub fn create(r: &mut AnyRng, first_octave: i32, amplitudes: &[f64]) -> Self {
        let n = amplitudes.len();
        let f = r.fork_positional();
        let mut levels = Vec::with_capacity(n);
        for (k, a) in amplitudes.iter().enumerate() {
            if *a != 0.0 {
                let mut rr = f.from_hash_of(&format!("octave_{}", first_octave + k as i32));
                levels.push(Some(ImprovedNoise::new(&mut rr)));
            } else {
                levels.push(None);
            }
        }
        Self::finish(levels, amplitudes.to_vec(), first_octave)
    }
    /// Legacy sequential construction (used by BlendedNoise and legacy nether biomes)
    pub fn create_legacy(r: &mut impl Rng, first_octave: i32, amplitudes: &[f64]) -> Self {
        let n = amplitudes.len() as i32;
        let j = -first_octave;
        let mut levels: Vec<Option<ImprovedNoise>> = vec![None; n as usize];
        let zero = ImprovedNoise::new(r);
        if j >= 0 && j < n && amplitudes[j as usize] != 0.0 {
            levels[j as usize] = Some(zero);
        }
        let mut k = j - 1;
        while k >= 0 {
            if k < n {
                if amplitudes[k as usize] != 0.0 {
                    levels[k as usize] = Some(ImprovedNoise::new(r));
                } else {
                    r.consume(262);
                }
            } else {
                r.consume(262);
            }
            k -= 1;
        }
        Self::finish(levels, amplitudes.to_vec(), first_octave)
    }
    fn finish(levels: Vec<Option<ImprovedNoise>>, amplitudes: Vec<f64>, first_octave: i32) -> Self {
        let n = amplitudes.len() as i32;
        Self {
            levels,
            amplitudes,
            lowest_freq_input: 2f64.powi(first_octave),
            lowest_freq_value: 2f64.powi(n - 1) / (2f64.powi(n) - 1.0),
        }
    }
    pub fn get(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut d = 0.0;
        let mut e = self.lowest_freq_input;
        let mut f = self.lowest_freq_value;
        for (i, lvl) in self.levels.iter().enumerate() {
            if let Some(n) = lvl {
                let g = n.noise(wrap(x * e), wrap(y * e), wrap(z * e), 0.0, 0.0);
                d += self.amplitudes[i] * g * f;
            }
            e *= 2.0;
            f /= 2.0;
        }
        d
    }
    pub fn octave(&self, i: usize) -> Option<&ImprovedNoise> {
        let len = self.levels.len();
        if i >= len {
            return None;
        }
        self.levels[len - 1 - i].as_ref()
    }
    fn max_value(&self) -> f64 {
        // edgeValue(2.0)
        let mut d = 0.0;
        let mut e = self.lowest_freq_value;
        for (i, l) in self.levels.iter().enumerate() {
            if l.is_some() {
                d += self.amplitudes[i] * 2.0 * e;
            }
            e /= 2.0;
        }
        d
    }
}

#[derive(Clone, Debug)]
pub struct NoiseParams {
    pub first_octave: i32,
    pub amplitudes: Vec<f64>,
}

impl NoiseParams {
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            first_octave: v.get("firstOctave")?.as_i64()? as i32,
            amplitudes: v
                .get("amplitudes")?
                .as_array()?
                .iter()
                .map(|a| a.as_f64().unwrap_or(0.0))
                .collect(),
        })
    }
}

#[derive(Clone)]
pub struct NormalNoise {
    first: PerlinNoise,
    second: PerlinNoise,
    value_factor: f64,
    pub max_value: f64,
}

const INPUT_FACTOR: f64 = 1.0181268882175227;

impl NormalNoise {
    pub fn create(r: &mut AnyRng, p: &NoiseParams) -> Self {
        let first = PerlinNoise::create(r, p.first_octave, &p.amplitudes);
        let second = PerlinNoise::create(r, p.first_octave, &p.amplitudes);
        Self::finish(first, second, p)
    }
    pub fn create_legacy_nether(r: &mut impl Rng, p: &NoiseParams) -> Self {
        let first = PerlinNoise::create_legacy(r, p.first_octave, &p.amplitudes);
        let second = PerlinNoise::create_legacy(r, p.first_octave, &p.amplitudes);
        Self::finish(first, second, p)
    }
    fn finish(first: PerlinNoise, second: PerlinNoise, p: &NoiseParams) -> Self {
        let mut lo = i32::MAX;
        let mut hi = i32::MIN;
        for (i, a) in p.amplitudes.iter().enumerate() {
            if *a != 0.0 {
                lo = lo.min(i as i32);
                hi = hi.max(i as i32);
            }
        }
        let dev = 0.1 * (1.0 + 1.0 / ((hi - lo) as f64 + 1.0));
        let value_factor = 0.16666666666666666 / dev;
        let max_value = (first.max_value() + second.max_value()) * value_factor;
        Self {
            first,
            second,
            value_factor,
            max_value,
        }
    }
    #[inline]
    pub fn get(&self, x: f64, y: f64, z: f64) -> f64 {
        (self.first.get(x, y, z)
            + self
                .second
                .get(x * INPUT_FACTOR, y * INPUT_FACTOR, z * INPUT_FACTOR))
            * self.value_factor
    }
}

#[derive(Clone)]
pub struct BlendedNoise {
    min_limit: PerlinNoise,
    max_limit: PerlinNoise,
    main: PerlinNoise,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
}

impl BlendedNoise {
    pub fn new(
        r: &mut impl Rng,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear: f64,
    ) -> Self {
        let a16 = vec![1.0; 16];
        let a8 = vec![1.0; 8];
        let min_limit = PerlinNoise::create_legacy(r, -15, &a16);
        let max_limit = PerlinNoise::create_legacy(r, -15, &a16);
        let main = PerlinNoise::create_legacy(r, -7, &a8);
        Self {
            min_limit,
            max_limit,
            main,
            xz_multiplier: 684.412 * xz_scale,
            y_multiplier: 684.412 * y_scale,
            xz_factor,
            y_factor,
            smear_scale_multiplier: smear,
        }
    }
    pub fn compute(&self, bx: i32, by: i32, bz: i32) -> f64 {
        let d = bx as f64 * self.xz_multiplier;
        let e = by as f64 * self.y_multiplier;
        let f = bz as f64 * self.xz_multiplier;
        let g = d / self.xz_factor;
        let h = e / self.y_factor;
        let i = f / self.xz_factor;
        let j = self.y_multiplier * self.smear_scale_multiplier;
        let k = j / self.y_factor;
        let mut l = 0.0;
        let mut m = 0.0;
        let mut n = 0.0;
        let mut o = 1.0;
        for p in 0..8 {
            if let Some(nz) = self.main.octave(p) {
                n += nz.noise(wrap(g * o), wrap(h * o), wrap(i * o), k * o, h * o) / o;
            }
            o /= 2.0;
        }
        let q = (n / 10.0 + 1.0) / 2.0;
        let bl2 = q >= 1.0;
        let bl3 = q <= 0.0;
        o = 1.0;
        for r in 0..16 {
            let s = wrap(d * o);
            let t = wrap(e * o);
            let u = wrap(f * o);
            let v = j * o;
            if !bl2 {
                if let Some(nz) = self.min_limit.octave(r) {
                    l += nz.noise(s, t, u, v, e * o) / o;
                }
            }
            if !bl3 {
                if let Some(nz) = self.max_limit.octave(r) {
                    m += nz.noise(s, t, u, v, e * o) / o;
                }
            }
            o /= 2.0;
        }
        clamped_lerp(l / 512.0, m / 512.0, q) / 128.0
    }
}

#[derive(Clone)]
pub struct SimplexNoise {
    p: [i32; 512],
}

const SQRT3: f64 = 1.7320508075688772;
const F2: f64 = 0.5 * (SQRT3 - 1.0);
const G2: f64 = (3.0 - SQRT3) / 6.0;

impl SimplexNoise {
    pub fn new(r: &mut impl Rng) -> Self {
        let _xo = r.next_double();
        let _yo = r.next_double();
        let _zo = r.next_double();
        let mut p = [0i32; 512];
        for (i, v) in p.iter_mut().enumerate().take(256) {
            *v = i as i32;
        }
        for i in 0..256 {
            let j = r.next_int_bounded(256 - i as i32) as usize;
            p.swap(i, j + i);
        }
        Self { p }
    }
    #[inline]
    fn perm(&self, i: i32) -> i32 {
        self.p[(i & 0xFF) as usize]
    }
    fn corner(idx: i32, x: f64, y: f64, z: f64, base: f64) -> f64 {
        let mut f = base - x * x - y * y - z * z;
        if f < 0.0 {
            0.0
        } else {
            f *= f;
            let g = &GRADIENT[idx as usize];
            f * f * (g[0] * x + g[1] * y + g[2] * z)
        }
    }
    pub fn get2(&self, x: f64, y: f64) -> f64 {
        let d = (x + y) * F2;
        let i = ifloor(x + d);
        let j = ifloor(y + d);
        let e = (i + j) as f64 * G2;
        let f = i as f64 - e;
        let g = j as f64 - e;
        let h = x - f;
        let k = y - g;
        let (l, m) = if h > k { (1, 0) } else { (0, 1) };
        let n = h - l as f64 + G2;
        let o = k - m as f64 + G2;
        let q = h - 1.0 + 2.0 * G2;
        let r = k - 1.0 + 2.0 * G2;
        let s = i & 0xFF;
        let t = j & 0xFF;
        let u = self.perm(s + self.perm(t)) % 12;
        let v = self.perm(s + l + self.perm(t + m)) % 12;
        let w = self.perm(s + 1 + self.perm(t + 1)) % 12;
        70.0 * (Self::corner(u, h, k, 0.0, 0.5)
            + Self::corner(v, n, o, 0.0, 0.5)
            + Self::corner(w, q, r, 0.0, 0.5))
    }
}

/// DensityFunctions.EndIslandDensityFunction
#[derive(Clone)]
pub struct EndIslands {
    noise: SimplexNoise,
}

impl EndIslands {
    pub fn new(seed: i64) -> Self {
        let mut r = LegacyRandom::new(seed);
        r.consume(17292);
        Self {
            noise: SimplexNoise::new(&mut r),
        }
    }
    fn height(&self, i: i32, j: i32) -> f32 {
        let k = i / 2;
        let l = j / 2;
        let m = i % 2;
        let n = j % 2;
        let mut f = 100.0f32 - ((i as i64 * i as i64 + j as i64 * j as i64) as f32).sqrt() * 8.0;
        f = f.clamp(-100.0, 80.0);
        for o in -12..=12 {
            for p in -12..=12 {
                let q = (k + o) as i64;
                let r = (l + p) as i64;
                if q * q + r * r > 4096 && self.noise.get2(q as f64, r as f64) < -0.9f32 as f64 {
                    let g = ((q as f32).abs() * 3439.0 + (r as f32).abs() * 147.0) % 13.0 + 9.0;
                    let h = (m - o * 2) as f32;
                    let s = (n - p * 2) as f32;
                    let mut t = 100.0 - (h * h + s * s).sqrt() * g;
                    t = t.clamp(-100.0, 80.0);
                    f = f.max(t);
                }
            }
        }
        f
    }
    pub fn compute(&self, bx: i32, bz: i32) -> f64 {
        (self.height(bx / 8, bz / 8) as f64 - 8.0) / 128.0
    }
}
