//! Bit-exact ports of Minecraft's random number generators.
//!
//! `LegacyRandom` is java.util.Random (48-bit LCG); `Xoroshiro` is Xoroshiro128++ as used by
//! 1.18+ world generation. Both expose the same small API through the `Rng` trait.

use md5::{Digest, Md5};

pub trait Rng {
    fn next_long(&mut self) -> i64;
    fn next_int(&mut self) -> i32;
    fn next_int_bounded(&mut self, bound: i32) -> i32;
    fn next_float(&mut self) -> f32;
    fn next_double(&mut self) -> f64;
    fn consume(&mut self, count: usize);
    fn fork_positional(&mut self) -> Positional;
}

/// Mth.getSeed(x, y, z)
pub fn pos_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut l = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ (y as i64);
    l = l
        .wrapping_mul(l)
        .wrapping_mul(42317861)
        .wrapping_add(l.wrapping_mul(11));
    l >> 16
}

/// Java String.hashCode()
pub fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}

const MULTIPLIER: i64 = 0x5DEECE66D;
const MASK: i64 = (1 << 48) - 1;

#[derive(Clone, Debug)]
pub struct LegacyRandom {
    seed: i64,
}

impl LegacyRandom {
    pub fn new(seed: i64) -> Self {
        Self {
            seed: (seed ^ MULTIPLIER) & MASK,
        }
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MULTIPLIER) & MASK;
    }
    #[inline]
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(MULTIPLIER).wrapping_add(11)) & MASK;
        (self.seed >> (48 - bits)) as i32
    }
    /// WorldgenRandom.setLargeFeatureWithSalt
    pub fn set_large_feature_with_salt(&mut self, world_seed: i64, x: i32, z: i32, salt: i32) {
        let s = (x as i64)
            .wrapping_mul(341873128712)
            .wrapping_add((z as i64).wrapping_mul(132897987541))
            .wrapping_add(world_seed)
            .wrapping_add(salt as i64);
        self.set_seed(s);
    }
    /// WorldgenRandom.setLargeFeatureSeed
    pub fn set_large_feature_seed(&mut self, world_seed: i64, x: i32, z: i32) {
        self.set_seed(world_seed);
        let a = self.next_long();
        let b = self.next_long();
        let s = (x as i64).wrapping_mul(a) ^ (z as i64).wrapping_mul(b) ^ world_seed;
        self.set_seed(s);
    }
}

impl Rng for LegacyRandom {
    fn next_long(&mut self) -> i64 {
        let hi = self.next(32) as i64;
        let lo = self.next(32) as i64;
        (hi << 32).wrapping_add(lo)
    }
    fn next_int(&mut self) -> i32 {
        self.next(32)
    }
    fn next_int_bounded(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let j = self.next(31);
            let k = j % bound;
            if j.wrapping_sub(k).wrapping_add(bound - 1) >= 0 {
                return k;
            }
        }
    }
    fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * 5.9604645E-8f32
    }
    fn next_double(&mut self) -> f64 {
        let i = self.next(26) as i64;
        let j = self.next(27) as i64;
        ((i << 27) + j) as f64 * 1.1102230246251565E-16
    }
    fn consume(&mut self, count: usize) {
        for _ in 0..count {
            self.next(32);
        }
    }
    fn fork_positional(&mut self) -> Positional {
        Positional::Legacy(self.next_long())
    }
}

#[derive(Clone, Debug)]
pub struct Xoroshiro {
    lo: u64,
    hi: u64,
}

fn mix_stafford13(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D049BB133111EB);
    v ^ (v >> 31)
}

impl Xoroshiro {
    pub fn new(seed: i64) -> Self {
        let lo = (seed as u64) ^ 0x6A09E667F3BCC909;
        let hi = lo.wrapping_add(0x9E3779B97F4A7C15);
        Self::from_parts(mix_stafford13(lo), mix_stafford13(hi))
    }
    pub fn from_parts(lo: u64, hi: u64) -> Self {
        if lo == 0 && hi == 0 {
            return Self {
                lo: 0x9E3779B97F4A7C15,
                hi: 0x6A09E667F3BCC909,
            };
        }
        Self { lo, hi }
    }
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let lo = self.lo;
        let mut hi = self.hi;
        let r = lo.wrapping_add(hi).rotate_left(17).wrapping_add(lo);
        hi ^= lo;
        self.lo = lo.rotate_left(49) ^ hi ^ (hi << 21);
        self.hi = hi.rotate_left(28);
        r
    }
}

impl Rng for Xoroshiro {
    fn next_long(&mut self) -> i64 {
        self.next_u64() as i64
    }
    fn next_int(&mut self) -> i32 {
        self.next_u64() as i32
    }
    fn next_int_bounded(&mut self, bound: i32) -> i32 {
        let b = bound as u64;
        let mut l = self.next_u64() & 0xFFFF_FFFF;
        let mut m = l * b;
        let mut low = m & 0xFFFF_FFFF;
        if low < b {
            let t = ((!bound).wrapping_add(1) as u32 as u64) % b;
            while low < t {
                l = self.next_u64() & 0xFFFF_FFFF;
                m = l * b;
                low = m & 0xFFFF_FFFF;
            }
        }
        (m >> 32) as i32
    }
    fn next_float(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 * 5.9604645E-8f32
    }
    fn next_double(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * 1.1102230246251565E-16
    }
    fn consume(&mut self, count: usize) {
        for _ in 0..count {
            self.next_u64();
        }
    }
    fn fork_positional(&mut self) -> Positional {
        let lo = self.next_u64();
        let hi = self.next_u64();
        Positional::Xoroshiro(lo, hi)
    }
}

/// Either kind of generator, chosen by a noise settings' `legacy_random_source` flag.
#[derive(Clone, Debug)]
pub enum AnyRng {
    Legacy(LegacyRandom),
    Xoro(Xoroshiro),
}

impl AnyRng {
    pub fn new(seed: i64, legacy: bool) -> Self {
        if legacy {
            AnyRng::Legacy(LegacyRandom::new(seed))
        } else {
            AnyRng::Xoro(Xoroshiro::new(seed))
        }
    }
}

macro_rules! dispatch {
    ($s:ident, $r:ident => $e:expr) => {
        match $s {
            AnyRng::Legacy($r) => $e,
            AnyRng::Xoro($r) => $e,
        }
    };
}

impl Rng for AnyRng {
    fn next_long(&mut self) -> i64 {
        dispatch!(self, r => r.next_long())
    }
    fn next_int(&mut self) -> i32 {
        dispatch!(self, r => r.next_int())
    }
    fn next_int_bounded(&mut self, b: i32) -> i32 {
        dispatch!(self, r => r.next_int_bounded(b))
    }
    fn next_float(&mut self) -> f32 {
        dispatch!(self, r => r.next_float())
    }
    fn next_double(&mut self) -> f64 {
        dispatch!(self, r => r.next_double())
    }
    fn consume(&mut self, c: usize) {
        dispatch!(self, r => r.consume(c))
    }
    fn fork_positional(&mut self) -> Positional {
        dispatch!(self, r => r.fork_positional())
    }
}

/// PositionalRandomFactory
#[derive(Clone, Copy, Debug)]
pub enum Positional {
    Legacy(i64),
    Xoroshiro(u64, u64),
}

impl Positional {
    pub fn from_hash_of(&self, name: &str) -> AnyRng {
        match *self {
            Positional::Legacy(seed) => {
                AnyRng::Legacy(LegacyRandom::new(java_hash(name) as i64 ^ seed))
            }
            Positional::Xoroshiro(lo, hi) => {
                let d = Md5::digest(name.as_bytes());
                let a = u64::from_be_bytes(d[0..8].try_into().unwrap());
                let b = u64::from_be_bytes(d[8..16].try_into().unwrap());
                AnyRng::Xoro(Xoroshiro::from_parts(a ^ lo, b ^ hi))
            }
        }
    }
    pub fn at(&self, x: i32, y: i32, z: i32) -> AnyRng {
        let s = pos_seed(x, y, z);
        match *self {
            Positional::Legacy(seed) => AnyRng::Legacy(LegacyRandom::new(s ^ seed)),
            Positional::Xoroshiro(lo, hi) => {
                AnyRng::Xoro(Xoroshiro::from_parts((s as u64) ^ lo, hi))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_matches() {
        // new java.util.Random(0).nextInt() == -1155484576, nextLong after that
        let mut r = LegacyRandom::new(0);
        assert_eq!(r.next_int(), -1155484576);
        let mut r = LegacyRandom::new(42);
        assert_eq!(r.next_int_bounded(10), 0);
        assert_eq!(r.next_int_bounded(10), 3);
    }
    #[test]
    fn hash() {
        assert_eq!(
            java_hash("minecraft:overworld"),
            "minecraft:overworld"
                .encode_utf16()
                .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
        );
        assert_eq!(java_hash("hello"), 99162322);
    }
}
