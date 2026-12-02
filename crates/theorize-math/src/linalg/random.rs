//! Random matrices and their reference densities.
//!
//! * [`Rng`]: xoshiro256** seeded through SplitMix64. Deterministic, seedable, no OS
//!   randomness, so it behaves identically on native and wasm32.
//! * Samplers normalised so spectra have `n`-independent limits: [`goe`] and [`gue`]
//!   (Wigner semicircle on `[−2, 2]`), [`wishart`] (Marchenko–Pastur with ratio `n/m`).
//! * Densities: [`semicircle_density`], [`MarchenkoPastur`], and Tracy–Widom `F₁`, `F₂`
//!   ([`TracyWidom`]).
//!
//! **Tracy–Widom source.** Rather than a hand-copied table, the table is computed: the
//! Hastings–McLeod solution `q` of Painlevé II, `q'' = s q + 2q³`, `q(s) ~ Ai(s)` as `s → ∞`,
//! is integrated backwards from `s = 8` (initial data from the Airy asymptotic series) to
//! `s = −9` with classical RK4 at step `10⁻³`, alongside `I(s) = ∫ₛ^∞ q²`,
//! `J(s) = ∫ₛ^∞ (x − s) q²` and `K(s) = ∫ₛ^∞ q`. Then (Tracy–Widom 1994, 1996)
//! `F₂ = exp(−J)`, `F₂' = I·F₂`, `F₁ = exp(−(J + K)/2)`, `F₁' = F₁·(q + I)/2`.
//! This is the method of Edelman & Persson (2005). The test suite checks the means and
//! variances against the published values (β = 2: −1.7710868, 0.8131948; β = 1: −1.2065336,
//! 1.6077810) to 1e-5. The table is tabulated on a 0.01 grid and linearly interpolated;
//! outside `[−9, 8]` the CDF is taken as 0 or 1 (both tails are below 1e-11 there).

use std::sync::OnceLock;

use num_complex::Complex64;
use serde::{Deserialize, Serialize};

use super::dense::{CMatrix, Matrix};
use super::{LinalgError, Result};

/// xoshiro256** pseudo-random generator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    s: [u64; 4],
    spare: Option<u64>,
}

impl Rng {
    /// Seed deterministically from a single integer (via SplitMix64).
    pub fn seed_from_u64(seed: u64) -> Self {
        let mut z = seed;
        let mut next = || {
            z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^ (x >> 31)
        };
        Self {
            s: [next(), next(), next(), next()],
            spare: None,
        }
    }

    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let out = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        out
    }

    /// Uniform on `[0, 1)` with 53 random bits.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform on `[a, b)`.
    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next_f64()
    }

    /// Standard normal (Box–Muller; the second value is kept for the next call).
    pub fn normal(&mut self) -> f64 {
        if let Some(bits) = self.spare.take() {
            return f64::from_bits(bits);
        }
        let u1 = 1.0 - self.next_f64(); // (0, 1]
        let u2 = self.next_f64();
        let r = (-2.0 * u1.ln()).sqrt();
        let (s, c) = (core::f64::consts::TAU * u2).sin_cos();
        self.spare = Some((r * s).to_bits());
        r * c
    }

    /// `±1` with equal probability.
    pub fn rademacher(&mut self) -> f64 {
        if self.next_u64() >> 63 == 0 {
            1.0
        } else {
            -1.0
        }
    }
}

fn require_positive(n: usize, what: &str) -> Result<()> {
    if n == 0 {
        return Err(LinalgError::InvalidArgument(format!(
            "{what} must be positive"
        )));
    }
    Ok(())
}

/// A GOE matrix scaled so the spectrum tends to the semicircle on `[−2, 2]`:
/// `H_ii ~ N(0, 2/n)`, `H_ij = H_ji ~ N(0, 1/n)`.
pub fn goe(n: usize, rng: &mut Rng) -> Result<Matrix> {
    require_positive(n, "n")?;
    let s = (1.0 / n as f64).sqrt();
    let mut h = Matrix::zeros(n, n);
    for i in 0..n {
        h.set(i, i, rng.normal() * s * 2f64.sqrt())?;
        for j in 0..i {
            let x = rng.normal() * s;
            h.set(i, j, x)?;
            h.set(j, i, x)?;
        }
    }
    Ok(h)
}

/// A GUE matrix scaled so the spectrum tends to the semicircle on `[−2, 2]`:
/// `H_ii ~ N(0, 1/n)`, `H_ij = conj(H_ji)` with `E|H_ij|² = 1/n`.
pub fn gue(n: usize, rng: &mut Rng) -> Result<CMatrix> {
    require_positive(n, "n")?;
    let s = (1.0 / n as f64).sqrt();
    let mut h = CMatrix::zeros(n, n);
    for i in 0..n {
        h.set(i, i, Complex64::new(rng.normal() * s, 0.0))?;
        for j in 0..i {
            let z = Complex64::new(rng.normal(), rng.normal()) * (s / 2f64.sqrt());
            h.set(i, j, z)?;
            h.set(j, i, z.conj())?;
        }
    }
    Ok(h)
}

/// A real Wishart matrix `W = X·Xᵀ/m` with `X` an `n × m` standard Gaussian matrix. Its
/// spectrum tends to Marchenko–Pastur with ratio `n/m` and variance 1.
pub fn wishart(n: usize, m: usize, rng: &mut Rng) -> Result<Matrix> {
    require_positive(n, "n")?;
    require_positive(m, "m")?;
    let x = Matrix::from_fn(n, m, |_, _| rng.normal());
    Ok(x.matmul(&x.transpose())?.scale(1.0 / m as f64))
}

/// Eigenvalues (ascending) of a fresh [`goe`] sample.
pub fn goe_eigenvalues(n: usize, rng: &mut Rng) -> Result<Vec<f64>> {
    goe(n, rng)?.hermitian_eigenvalues()
}

/// Eigenvalues (ascending) of a fresh [`gue`] sample.
pub fn gue_eigenvalues(n: usize, rng: &mut Rng) -> Result<Vec<f64>> {
    gue(n, rng)?.hermitian_eigenvalues()
}

/// Eigenvalues (ascending) of a fresh [`wishart`] sample.
pub fn wishart_eigenvalues(n: usize, m: usize, rng: &mut Rng) -> Result<Vec<f64>> {
    wishart(n, m, rng)?.hermitian_eigenvalues()
}

/// Wigner semicircle density with support `[−radius, radius]`:
/// `2/(π R²)·√(R² − x²)`. With `radius = 2` it is the limit of [`goe`] / [`gue`].
pub fn semicircle_density(x: f64, radius: f64) -> f64 {
    if !(radius > 0.0) || x.abs() >= radius {
        return 0.0;
    }
    2.0 / (core::f64::consts::PI * radius * radius) * (radius * radius - x * x).sqrt()
}

/// Marchenko–Pastur law with ratio `c = n/m > 0` and variance `σ²`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarchenkoPastur {
    pub ratio: f64,
    pub variance: f64,
}

impl MarchenkoPastur {
    pub fn new(ratio: f64, variance: f64) -> Result<Self> {
        if !(ratio > 0.0 && ratio.is_finite() && variance > 0.0 && variance.is_finite()) {
            return Err(LinalgError::InvalidArgument(
                "ratio and variance must be positive".into(),
            ));
        }
        Ok(Self { ratio, variance })
    }

    /// Support `[σ²(1 − √c)², σ²(1 + √c)²]` of the continuous part.
    pub fn support(&self) -> (f64, f64) {
        let r = self.ratio.sqrt();
        (
            self.variance * (1.0 - r).powi(2),
            self.variance * (1.0 + r).powi(2),
        )
    }

    /// Mass of the atom at zero, `max(0, 1 − 1/c)`.
    pub fn atom_at_zero(&self) -> f64 {
        (1.0 - 1.0 / self.ratio).max(0.0)
    }

    /// Density of the continuous part: `√((b − x)(x − a)) / (2π σ² c x)` on `[a, b]`.
    pub fn density(&self, x: f64) -> f64 {
        let (a, b) = self.support();
        if x <= a || x >= b || x <= 0.0 {
            return 0.0;
        }
        ((b - x) * (x - a)).sqrt() / (2.0 * core::f64::consts::PI * self.variance * self.ratio * x)
    }
}

/// Tabulated Tracy–Widom distribution for β = 1 or 2 (see the module docs for the method).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TracyWidom {
    pub beta: u8,
    /// Grid, ascending.
    pub s: Vec<f64>,
    pub cdf: Vec<f64>,
    pub pdf: Vec<f64>,
}

const TW_S_MAX: f64 = 8.0;
const TW_S_MIN: f64 = -9.0;
const TW_GRID: f64 = 0.01;
const TW_STEP: f64 = 1e-3;

static TW1: OnceLock<TracyWidom> = OnceLock::new();
static TW2: OnceLock<TracyWidom> = OnceLock::new();

impl TracyWidom {
    /// The cached table for β = 1 or 2.
    pub fn get(beta: u8) -> Result<&'static TracyWidom> {
        match beta {
            1 => Ok(TW1.get_or_init(|| Self::compute_unchecked(1))),
            2 => Ok(TW2.get_or_init(|| Self::compute_unchecked(2))),
            _ => Err(LinalgError::InvalidArgument(
                "Tracy–Widom tables exist for β = 1, 2".into(),
            )),
        }
    }

    fn compute_unchecked(beta: u8) -> Self {
        let (ai, aip) = airy_large(TW_S_MAX);
        let s0 = TW_S_MAX;
        // y = [q, q', I, J, K]
        let i0 = aip * aip - s0 * ai * ai; // ∫ₛ^∞ Ai² exactly
        let mut y = [ai, aip, i0, i0 / (2.0 * s0.sqrt()), ai / s0.sqrt()];
        let f = |s: f64, y: &[f64; 5]| -> [f64; 5] {
            [
                y[1],
                s * y[0] + 2.0 * y[0].powi(3),
                -y[0] * y[0],
                -y[2],
                -y[0],
            ]
        };
        let per = (TW_GRID / TW_STEP).round() as usize;
        let n = ((TW_S_MAX - TW_S_MIN) / TW_GRID).round() as usize;
        let mut rows = Vec::with_capacity(n + 1);
        let record = |s: f64, y: &[f64; 5]| {
            let (q, i, j, k) = (y[0], y[2], y[3], y[4]);
            if beta == 2 {
                let f2 = (-j).exp();
                (s, f2, i * f2)
            } else {
                let f1 = (-(j + k) / 2.0).exp();
                (s, f1, f1 * (q + i) / 2.0)
            }
        };
        rows.push(record(s0, &y));
        let h = -TW_STEP;
        for g in 1..=n {
            for k in 0..per {
                let s = s0 - ((g - 1) * per + k) as f64 * TW_STEP;
                let k1 = f(s, &y);
                let y2: [f64; 5] = core::array::from_fn(|t| y[t] + 0.5 * h * k1[t]);
                let k2 = f(s + 0.5 * h, &y2);
                let y3: [f64; 5] = core::array::from_fn(|t| y[t] + 0.5 * h * k2[t]);
                let k3 = f(s + 0.5 * h, &y3);
                let y4: [f64; 5] = core::array::from_fn(|t| y[t] + h * k3[t]);
                let k4 = f(s + h, &y4);
                y = core::array::from_fn(|t| {
                    y[t] + h / 6.0 * (k1[t] + 2.0 * k2[t] + 2.0 * k3[t] + k4[t])
                });
            }
            rows.push(record(s0 - g as f64 * TW_GRID, &y));
        }
        rows.reverse();
        TracyWidom {
            beta,
            s: rows.iter().map(|r| r.0).collect(),
            cdf: rows.iter().map(|r| r.1.clamp(0.0, 1.0)).collect(),
            pdf: rows.iter().map(|r| r.2.max(0.0)).collect(),
        }
    }

    fn interp(&self, s: f64, v: &[f64], below: f64, above: f64) -> f64 {
        let (lo, hi) = (self.s[0], self.s[self.s.len() - 1]);
        if !(s >= lo) {
            return if s.is_nan() { f64::NAN } else { below };
        }
        if s >= hi {
            return above;
        }
        let t = (s - lo) / TW_GRID;
        let k = (t.floor() as usize).min(self.s.len() - 2);
        let w = t - k as f64;
        v[k] * (1.0 - w) + v[k + 1] * w
    }

    /// Cumulative distribution function.
    pub fn cdf_at(&self, s: f64) -> f64 {
        self.interp(s, &self.cdf, 0.0, 1.0)
    }

    /// Density.
    pub fn pdf_at(&self, s: f64) -> f64 {
        self.interp(s, &self.pdf, 0.0, 0.0)
    }
}

/// Tracy–Widom CDF `F_β(s)` for β = 1, 2.
pub fn tracy_widom_cdf(beta: u8, s: f64) -> Result<f64> {
    Ok(TracyWidom::get(beta)?.cdf_at(s))
}

/// Tracy–Widom density `F_β'(s)` for β = 1, 2.
pub fn tracy_widom_pdf(beta: u8, s: f64) -> Result<f64> {
    Ok(TracyWidom::get(beta)?.pdf_at(s))
}

/// `(Ai(x), Ai'(x))` for large positive `x` from the asymptotic series (accurate to
/// double precision for `x ≥ 5`).
fn airy_large(x: f64) -> (f64, f64) {
    let zeta = 2.0 / 3.0 * x.powf(1.5);
    let (mut u, mut su, mut sv) = (1.0f64, 1.0f64, 1.0f64);
    let mut zk = 1.0;
    for k in 1..20 {
        let kf = k as f64;
        u *= (6.0 * kf - 5.0) * (6.0 * kf - 3.0) * (6.0 * kf - 1.0)
            / ((2.0 * kf - 1.0) * 216.0 * kf);
        let v = -(6.0 * kf + 1.0) / (6.0 * kf - 1.0) * u;
        zk *= -zeta;
        let (tu, tv) = (u / zk, v / zk);
        su += tu;
        sv += tv;
        if tu.abs() < 1e-17 {
            break;
        }
    }
    let e = (-zeta).exp() / (2.0 * core::f64::consts::PI.sqrt());
    (e * su / x.powf(0.25), -e * x.powf(0.25) * sv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_normalish() {
        let mut a = Rng::seed_from_u64(7);
        let mut b = Rng::seed_from_u64(7);
        assert_eq!(a.next_u64(), b.next_u64());
        let n = 100_000;
        let xs: Vec<f64> = (0..n).map(|_| a.normal()).collect();
        let mean = xs.iter().sum::<f64>() / n as f64;
        let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
        assert!(
            mean.abs() < 0.02 && (var - 1.0).abs() < 0.02,
            "{mean} {var}"
        );
    }

    #[test]
    fn airy_large_argument() {
        // Ai(10) = 1.104753255289869e-10, Ai'(10) = −3.520633676738539e-10 (DLMF §9.2)
        let (ai, aip) = airy_large(10.0);
        assert!((ai / 1.104_753_255_289_869e-10 - 1.0).abs() < 1e-9, "{ai}");
        assert!(
            (aip / -3.520_633_676_738_539e-10 - 1.0).abs() < 1e-6,
            "{aip}"
        );
    }

    #[test]
    fn marchenko_pastur_integrates_to_one() {
        for c in [0.25, 0.5, 1.0, 2.0] {
            let mp = MarchenkoPastur::new(c, 1.0).unwrap();
            let (a, b) = mp.support();
            // x = a + (b − a)(1 − cos t)/2 removes the square-root endpoint singularities
            let n = 20_000;
            let mut s = 0.0;
            for k in 0..n {
                let t = core::f64::consts::PI * (k as f64 + 0.5) / n as f64;
                let x = a + (b - a) * (1.0 - t.cos()) / 2.0;
                let dx = (b - a) * t.sin() / 2.0 * core::f64::consts::PI / n as f64;
                s += mp.density(x) * dx;
            }
            // c = 1 has a 1/√x singularity at 0 where the substitution is weaker
            let tol = if c == 1.0 { 1e-3 } else { 1e-6 };
            assert!((s + mp.atom_at_zero() - 1.0).abs() < tol, "c = {c}: {s}");
        }
        assert!(MarchenkoPastur::new(-1.0, 1.0).is_err());
    }

    #[test]
    fn semicircle_integrates_to_one() {
        let n = 100_000;
        let s: f64 = (0..n)
            .map(|k| {
                semicircle_density(-2.0 + 4.0 * (k as f64 + 0.5) / n as f64, 2.0) * 4.0 / n as f64
            })
            .sum();
        assert!((s - 1.0).abs() < 1e-6);
    }

    #[test]
    fn goe_spectrum_matches_semicircle() {
        let mut rng = Rng::seed_from_u64(1);
        let ev = goe_eigenvalues(400, &mut rng).unwrap();
        // compare the empirical CDF with the semicircle CDF at a few points
        let cdf = |x: f64| {
            0.5 + (x * (4.0 - x * x).sqrt() / 4.0 + (x / 2.0).asin()) / core::f64::consts::PI
        };
        for x in [-1.5, -0.5, 0.0, 0.7, 1.4] {
            let emp = ev.iter().filter(|&&e| e <= x).count() as f64 / ev.len() as f64;
            assert!((emp - cdf(x)).abs() < 0.03, "x = {x}: {emp} vs {}", cdf(x));
        }
        let gev = gue_eigenvalues(200, &mut rng).unwrap();
        assert!(gev[0] > -2.3 && gev[199] < 2.3);
    }

    #[test]
    fn wishart_spectrum_in_mp_support() {
        let mut rng = Rng::seed_from_u64(3);
        let ev = wishart_eigenvalues(100, 400, &mut rng).unwrap();
        let (a, b) = MarchenkoPastur::new(0.25, 1.0).unwrap().support();
        assert!(ev[0] > a - 0.1 && ev[99] < b + 0.15, "{} {}", ev[0], ev[99]);
        let mean = ev.iter().sum::<f64>() / 100.0;
        assert!((mean - 1.0).abs() < 0.05);
    }

    fn moments(tw: &TracyWidom) -> (f64, f64, f64) {
        let h = TW_GRID;
        let (mut m0, mut m1, mut m2) = (0.0, 0.0, 0.0);
        for k in 0..tw.s.len() {
            let w = if k == 0 || k + 1 == tw.s.len() {
                0.5
            } else {
                1.0
            } * h;
            let (s, p) = (tw.s[k], tw.pdf[k]);
            m0 += w * p;
            m1 += w * p * s;
            m2 += w * p * s * s;
        }
        (m0, m1, m2 - m1 * m1)
    }

    #[test]
    fn tracy_widom_moments() {
        let tw2 = TracyWidom::get(2).unwrap();
        let (m0, mean, var) = moments(tw2);
        assert!((m0 - 1.0).abs() < 1e-5, "{m0}");
        assert!((mean + 1.771_086_8).abs() < 1e-5, "{mean}");
        assert!((var - 0.813_194_8).abs() < 1e-5, "{var}");
        let tw1 = TracyWidom::get(1).unwrap();
        let (m0, mean, var) = moments(tw1);
        assert!((m0 - 1.0).abs() < 1e-5, "{m0}");
        assert!((mean + 1.206_533_6).abs() < 1e-5, "{mean}");
        assert!((var - 1.607_781_0).abs() < 1e-5, "{var}");
        // CDF is monotone and hits its known value F₂(−2) ≈ 0.4132
        assert!(tw2.cdf.windows(2).all(|w| w[0] <= w[1] + 1e-15));
        assert!((tracy_widom_cdf(2, -2.0).unwrap() - 0.413_2).abs() < 2e-3);
        assert!(tracy_widom_cdf(3, 0.0).is_err());
    }
}
