//! Empirical spectra: histograms, reference laws fitted to them (Marchenko–Pastur,
//! Wigner semicircle) with a Kolmogorov–Smirnov distance, and spectral densities from
//! Lanczos tridiagonals computed elsewhere (e.g. by a Python host from Hessian–vector
//! products).

use super::iterative::{RitzPairs, SpectralDensity};
use super::random::MarchenkoPastur;
use super::{LinalgError, Matrix, Result};
use serde::{Deserialize, Serialize};

/// A histogram normalised as a density (bar areas sum to the fraction of values inside).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Histogram {
    /// `bins + 1` edges, ascending.
    pub edges: Vec<f64>,
    pub density: Vec<f64>,
    pub counts: Vec<u64>,
}

pub fn histogram(values: &[f64], bins: usize, range: Option<(f64, f64)>) -> Result<Histogram> {
    if bins == 0 || values.is_empty() {
        return Err(LinalgError::InvalidArgument(
            "need values and at least one bin".into(),
        ));
    }
    let (lo, hi) = range.unwrap_or_else(|| {
        let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let pad = ((hi - lo) * 1e-9).max(1e-12);
        (lo - pad, hi + pad)
    });
    if !(hi > lo) {
        return Err(LinalgError::InvalidArgument("empty histogram range".into()));
    }
    let w = (hi - lo) / bins as f64;
    let mut counts = vec![0u64; bins];
    for &v in values {
        if v.is_finite() && v >= lo && v <= hi {
            let k = (((v - lo) / w) as usize).min(bins - 1);
            counts[k] += 1;
        }
    }
    let n = values.len() as f64;
    Ok(Histogram {
        edges: (0..=bins).map(|k| lo + w * k as f64).collect(),
        density: counts.iter().map(|&c| c as f64 / (n * w)).collect(),
        counts,
    })
}

/// A reference law fitted to an empirical spectrum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LawFit {
    /// "marchenko-pastur" or "semicircle".
    pub law: String,
    /// The law's parameters, e.g. `{ratio, variance}` or `{radius, center}`.
    pub params: Vec<(String, f64)>,
    /// The density on a grid, for drawing.
    pub x: Vec<f64>,
    pub density: Vec<f64>,
    /// Mass of an atom at zero (Marchenko–Pastur with ratio > 1), not in `density`.
    pub atom: f64,
    /// Kolmogorov–Smirnov distance between the empirical and the law's distribution.
    pub ks: f64,
    /// The interval where the law has mass.
    pub support: (f64, f64),
    /// Values outside the support (spikes), beyond a small tolerance.
    pub outliers: Vec<f64>,
}

/// Fit Marchenko–Pastur with ratio `p/n` to eigenvalues of a sample covariance
/// `XᵀX/n` (X with `n` rows of `p` features). The variance is the mean eigenvalue.
pub fn fit_marchenko_pastur(eigs: &[f64], ratio: f64) -> Result<LawFit> {
    // Spikes inflate the mean; estimate the bulk's variance without them (a few rounds).
    let mut variance = eigs.iter().sum::<f64>() / eigs.len().max(1) as f64;
    let n_eff = eigs.len().max(1) as f64;
    for _ in 0..4 {
        let (_, b) = MarchenkoPastur::new(ratio, variance.max(1e-300))?.support();
        let edge = b * (1.0 + 4.0 * n_eff.powf(-2.0 / 3.0));
        let bulk: Vec<f64> = eigs.iter().copied().filter(|&e| e <= edge).collect();
        if bulk.is_empty() {
            break;
        }
        // The bulk's mean, scaled for the eigenvalues that are spikes (removed).
        let v =
            bulk.iter().sum::<f64>() / eigs.len() as f64 * (eigs.len() as f64 / bulk.len() as f64);
        if (v - variance).abs() <= 1e-12 * variance.abs() {
            break;
        }
        variance = v;
    }
    // Rounding leaves the zero eigenvalues of wide data at ±1e-15 or so: make them 0.
    let eps = 1e-9 * variance.abs().max(1e-300);
    let eigs: Vec<f64> = eigs
        .iter()
        .map(|&e| if e.abs() < eps { 0.0 } else { e })
        .collect();
    let eigs = eigs.as_slice();
    let mp = MarchenkoPastur::new(ratio, variance.max(1e-300))?;
    let (a, b) = mp.support();
    let atom = mp.atom_at_zero();
    // CDF on a fine grid over the support (trapezoid), plus the atom.
    let m = 2000;
    let xs: Vec<f64> = (0..=m).map(|k| a + (b - a) * k as f64 / m as f64).collect();
    let dens: Vec<f64> = xs.iter().map(|&x| mp.density(x)).collect();
    let mut cdf = vec![atom; xs.len()];
    for k in 1..xs.len() {
        cdf[k] = cdf[k - 1] + 0.5 * (dens[k] + dens[k - 1]) * (xs[k] - xs[k - 1]);
    }
    let scale = (1.0 - atom) / (cdf[m] - atom).max(1e-300);
    for c in cdf.iter_mut() {
        *c = atom + (*c - atom) * scale;
    }
    let law_cdf = |x: f64| -> f64 {
        if x < 0.0 {
            0.0
        } else if x <= a {
            atom
        } else if x >= b {
            1.0
        } else {
            let t = (x - a) / (b - a) * m as f64;
            let k = (t as usize).min(m - 1);
            let f = t - k as f64;
            cdf[k] * (1.0 - f) + cdf[k + 1] * f
        }
    };
    // Edges fluctuate on the Tracy–Widom scale, ~ n^(-2/3): only call clear excursions outliers.
    let tol = (4.0 * (eigs.len().max(1) as f64).powf(-2.0 / 3.0) * b).max(1e-3 * (b - a));
    Ok(LawFit {
        law: "marchenko-pastur".into(),
        params: vec![("ratio".into(), ratio), ("variance".into(), variance)],
        x: xs.clone(),
        density: dens.iter().map(|d| d * scale).collect(),
        atom,
        ks: ks_distance_atoms(eigs, law_cdf, |x| if x <= 0.0 { 0.0 } else { law_cdf(x) }),
        support: (a, b),
        outliers: eigs
            .iter()
            .copied()
            .filter(|&e| e > b + tol || (e < a - tol && e > tol))
            .collect(),
    })
}

/// Fit a Wigner semicircle (centre = mean, radius = 2 × standard deviation).
pub fn fit_semicircle(eigs: &[f64]) -> Result<LawFit> {
    let n = eigs.len().max(1) as f64;
    let center = eigs.iter().sum::<f64>() / n;
    let var = eigs.iter().map(|e| (e - center).powi(2)).sum::<f64>() / n;
    let r = 2.0 * var.sqrt();
    if !(r > 0.0) {
        return Err(LinalgError::InvalidArgument(
            "all eigenvalues are equal".into(),
        ));
    }
    let pi = core::f64::consts::PI;
    let density = |x: f64| -> f64 {
        let u = x - center;
        if u.abs() >= r {
            0.0
        } else {
            2.0 / (pi * r * r) * (r * r - u * u).sqrt()
        }
    };
    let cdf = |x: f64| -> f64 {
        let u = ((x - center) / r).clamp(-1.0, 1.0);
        0.5 + (u * (1.0 - u * u).sqrt() + u.asin()) / pi
    };
    let m = 400;
    let xs: Vec<f64> = (0..=m)
        .map(|k| center - r + 2.0 * r * k as f64 / m as f64)
        .collect();
    let tol = 1e-3 * r;
    Ok(LawFit {
        law: "semicircle".into(),
        params: vec![("center".into(), center), ("radius".into(), r)],
        density: xs.iter().map(|&x| density(x)).collect(),
        x: xs,
        atom: 0.0,
        ks: ks_distance(eigs, cdf),
        support: (center - r, center + r),
        outliers: eigs
            .iter()
            .copied()
            .filter(|e| (e - center).abs() > r + tol)
            .collect(),
    })
}

/// `sup |F_n(x) − F(x)|` for the empirical distribution of `values`, for a law with
/// CDF `cdf` (right-continuous) and left limits `cdf_left` (they differ only at atoms).
pub fn ks_distance_atoms(
    values: &[f64],
    cdf: impl Fn(f64) -> f64,
    cdf_left: impl Fn(f64) -> f64,
) -> f64 {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    let n = v.len() as f64;
    let mut d: f64 = 0.0;
    let mut i = 0;
    while i < v.len() {
        let x = v[i];
        let mut j = i;
        while j < v.len() && v[j] == x {
            j += 1;
        }
        // Just before x the empirical CDF is i/n; at x it is j/n.
        d = d
            .max((cdf_left(x) - i as f64 / n).abs())
            .max((cdf(x) - j as f64 / n).abs());
        i = j;
    }
    d
}

/// [`ks_distance_atoms`] for a continuous law.
pub fn ks_distance(values: &[f64], cdf: impl Fn(f64) -> f64) -> f64 {
    ks_distance_atoms(values, &cdf, &cdf)
}

/// Eigenvalues of the sample covariance `XᵀX / n` of `x` (`n` rows × `p` columns),
/// ascending. Uses the smaller Gram matrix when `p > n` and pads with zeros.
pub fn covariance_eigenvalues(x: &Matrix) -> Result<Vec<f64>> {
    let (n, p) = (x.rows(), x.cols());
    if n == 0 || p == 0 {
        return Err(LinalgError::InvalidArgument("empty data matrix".into()));
    }
    let xt = x.transpose();
    let small = if p <= n {
        xt.matmul(x)?
    } else {
        x.matmul(&xt)?
    };
    let small = small.scale(1.0 / n as f64);
    let mut e = small.hermitian_eigen()?.values;
    e.extend(std::iter::repeat_n(0.0, p.saturating_sub(n)));
    e.sort_by(f64::total_cmp);
    Ok(e)
}

/// Gauss quadrature nodes (Ritz values) and weights of a Lanczos tridiagonal `(α, β)`.
pub fn gauss_nodes(alpha: &[f64], beta: &[f64]) -> Result<RitzPairs> {
    let k = alpha.len();
    if k == 0 || beta.len() + 1 < k {
        return Err(LinalgError::InvalidArgument(
            "need α (k) and β (k − 1)".into(),
        ));
    }
    let t = Matrix::from_fn(k, k, |i, j| {
        if i == j {
            alpha[i]
        } else if i + 1 == j {
            beta[i]
        } else if j + 1 == i {
            beta[j]
        } else {
            0.0
        }
    });
    let e = t.hermitian_eigen()?;
    Ok(RitzPairs {
        weights: (0..k).map(|j| e.vectors[(0, j)].powi(2)).collect(),
        values: e.values,
    })
}

/// Spectral density from several Lanczos tridiagonals (one per random probe), as in
/// stochastic Lanczos quadrature; each probe weighs equally.
pub fn density_from_tridiagonals(
    tridiagonals: &[(Vec<f64>, Vec<f64>)],
    sigma: Option<f64>,
    grid_points: usize,
) -> Result<SpectralDensity> {
    density_from_tridiagonals_in(tridiagonals, sigma, None, grid_points)
}

/// [`density_from_tridiagonals`] over a given grid range (`None`: the node range ± 3σ).
pub fn density_from_tridiagonals_in(
    tridiagonals: &[(Vec<f64>, Vec<f64>)],
    sigma: Option<f64>,
    range: Option<(f64, f64)>,
    grid_points: usize,
) -> Result<SpectralDensity> {
    if tridiagonals.is_empty() {
        return Err(LinalgError::InvalidArgument("no Lanczos runs".into()));
    }
    let w = 1.0 / tridiagonals.len() as f64;
    let mut nodes = Vec::new();
    for (a, b) in tridiagonals {
        let r = gauss_nodes(a, b)?;
        nodes.extend(
            r.values
                .into_iter()
                .zip(r.weights.into_iter().map(|t| t * w)),
        );
    }
    super::iterative::density_from_nodes(nodes, sigma, range, grid_points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linalg::iterative::{DenseOperator, lanczos};
    use crate::linalg::random::{Rng, goe_eigenvalues};

    fn randn(n: usize, p: usize, seed: u64) -> Matrix {
        let mut rng = Rng::seed_from_u64(seed);
        Matrix::from_fn(n, p, |_, _| rng.normal())
    }

    #[test]
    fn marchenko_pastur_fits_gaussian_data() {
        let x = randn(2000, 500, 7);
        let e = covariance_eigenvalues(&x).unwrap();
        let fit = fit_marchenko_pastur(&e, 500.0 / 2000.0).unwrap();
        assert!(fit.ks < 0.03, "KS {}", fit.ks);
        assert!(fit.outliers.len() <= 3, "{:?}", fit.outliers);
        // A spiked covariance doesn't fit, and the spike is reported.
        let mut rng = Rng::seed_from_u64(8);
        let y = Matrix::from_fn(2000, 200, |_, j| {
            rng.normal() * if j == 0 { 4.0 } else { 1.0 }
        });
        let e = covariance_eigenvalues(&y).unwrap();
        let fit = fit_marchenko_pastur(&e, 200.0 / 2000.0).unwrap();
        assert!(fit.outliers.iter().any(|&o| o > 10.0), "{:?}", fit.outliers);
    }

    #[test]
    fn wide_data_has_an_atom() {
        let x = randn(200, 400, 3);
        let e = covariance_eigenvalues(&x).unwrap();
        assert_eq!(e.len(), 400);
        let fit = fit_marchenko_pastur(&e, 2.0).unwrap();
        assert!((fit.atom - 0.5).abs() < 1e-12);
        assert!(fit.ks < 0.05, "KS {}", fit.ks);
    }

    #[test]
    fn semicircle_fits_goe() {
        let mut rng = Rng::seed_from_u64(11);
        let e = goe_eigenvalues(600, &mut rng).unwrap();
        let fit = fit_semicircle(&e).unwrap();
        assert!(fit.ks < 0.03, "KS {}", fit.ks);
        let h = histogram(&e, 40, None).unwrap();
        let area: f64 = h
            .density
            .iter()
            .zip(h.edges.windows(2))
            .map(|(d, w)| d * (w[1] - w[0]))
            .sum();
        assert!((area - 1.0).abs() < 1e-9);
    }

    #[test]
    fn density_from_tridiagonals_matches_slq() {
        let x = randn(60, 40, 5);
        let c = x.transpose().matmul(&x).unwrap().scale(1.0 / 60.0);
        let op = DenseOperator::new(&c).unwrap();
        let mut rng = Rng::seed_from_u64(1);
        let mut tris = Vec::new();
        for _ in 0..8 {
            let v: Vec<f64> = (0..40).map(|_| rng.rademacher()).collect();
            let l = lanczos(&op, &v, 40, true).unwrap();
            tris.push((l.alpha, l.beta));
        }
        let d = density_from_tridiagonals(&tris, None, 200).unwrap();
        let exact = c.hermitian_eigen().unwrap().values;
        let top = d
            .nodes
            .iter()
            .map(|n| n.0)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((top - exact[exact.len() - 1]).abs() < 1e-6 * exact[exact.len() - 1]);
        let mass: f64 = d.nodes.iter().map(|n| n.1).sum();
        assert!((mass - 1.0).abs() < 1e-9);
    }
}
