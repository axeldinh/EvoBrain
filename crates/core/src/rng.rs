//! Small deterministic RNG (PCG32), identical on every platform.
//!
//! We avoid external RNG crates so that a world file + seed replays the
//! exact same history on a phone, a Mac or a server.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rng {
    state: u64,
    inc: u64,
    /// Second value of the last Box–Muller pair, not yet used.
    #[serde(default)]
    spare: Option<f32>,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng {
            state: 0,
            inc: (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) << 1) | 1,
            spare: None,
        };
        r.next_u32();
        r.state = r.state.wrapping_add(seed);
        r.next_u32();
        r
    }

    /// Derive an independent child generator (used for each newborn agent).
    pub fn fork(&mut self) -> Rng {
        let a = self.next_u32() as u64;
        let b = self.next_u32() as u64;
        Rng::new((a << 32) | b)
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(6364136223846793005).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform integer in [0, n).
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next_u32() as u64 * n as u64) >> 32) as usize
    }

    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    /// Standard normal (Box–Muller; each pair gives two values).
    pub fn normal(&mut self) -> f32 {
        if let Some(z) = self.spare.take() {
            return z;
        }
        let u1 = self.f32().max(1e-7);
        let u2 = self.f32();
        let r = (-2.0 * u1.ln()).sqrt();
        let (s, c) = (std::f32::consts::TAU * u2).sin_cos();
        self.spare = Some(r * s);
        r * c
    }
}

/// Bins of the inverse normal CDF table used by [`Rng::normal_fast`].
const NORM_BINS: usize = 1024;

fn norm_table() -> &'static [f32; NORM_BINS + 1] {
    use std::sync::OnceLock;
    static T: OnceLock<Box<[f32; NORM_BINS + 1]>> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Box::new([0.0f32; NORM_BINS + 1]);
        for (k, x) in t.iter_mut().enumerate() {
            // Quantile at the bin edge; the two ends use the half-bin
            // quantile so the table stays finite.
            let p = (k as f64 / NORM_BINS as f64)
                .clamp(0.5 / NORM_BINS as f64, 1.0 - 0.5 / NORM_BINS as f64);
            *x = inv_norm_cdf(p) as f32;
        }
        t
    })
}

/// Inverse standard normal CDF (Acklam's rational approximation,
/// relative error < 1.2e-9), computed once to fill the table.
fn inv_norm_cdf(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969683028665376e1,
        2.209460984245205e2,
        -2.759285104469687e2,
        1.383577518672690e2,
        -3.066479806614716e1,
        2.506628277459239,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e1,
        1.615858368580409e2,
        -1.556989798598866e2,
        6.680131188771972e1,
        -1.328068155288572e1,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-3,
        -3.223964580411365e-1,
        -2.400758277161838,
        -2.549732539343734,
        4.374664141464968,
        2.938163982698783,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-3,
        3.224671290700398e-1,
        2.445134137142996,
        3.754408661907416,
    ];
    let pl = 0.02425;
    if p < pl {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= 1.0 - pl {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        -inv_norm_cdf(1.0 - p)
    }
}

impl Rng {
    /// Approximately standard normal from one random number: a table of
    /// the inverse CDF, interpolated (tails cut at about ±3.3). Several
    /// times faster than [`Rng::normal`]; used for neuron noise.
    #[inline]
    pub fn normal_fast(&mut self) -> f32 {
        let t = norm_table();
        let u = self.next_u32();
        let k = (u >> 22) as usize; // 10 bits: bin
        let f = ((u >> 6) & 0xFFFF) as f32 * (1.0 / 65_536.0); // position in bin
        t[k] + (t[k + 1] - t[k]) * f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_fast_moments() {
        let mut r = Rng::new(3);
        let n = 200_000;
        let (mut s, mut s2) = (0.0f64, 0.0f64);
        for _ in 0..n {
            let z = r.normal_fast() as f64;
            s += z;
            s2 += z * z;
        }
        let m = s / n as f64;
        let var = s2 / n as f64 - m * m;
        assert!(m.abs() < 0.01, "mean {m}");
        assert!((var - 1.0).abs() < 0.02, "var {var}");
    }

    #[test]
    fn deterministic() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    #[test]
    fn f32_in_range() {
        let mut r = Rng::new(1);
        for _ in 0..10_000 {
            let x = r.f32();
            assert!((0.0..1.0).contains(&x));
        }
    }
}
