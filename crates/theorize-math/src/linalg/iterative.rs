//! Matrix-free methods for symmetric operators: Lanczos tridiagonalisation, extreme
//! eigenvalue estimates, stochastic Lanczos quadrature (SLQ) for spectral densities and
//! Hutchinson trace estimation.
//!
//! Operators implement [`LinearOperator`] (only `y = A·x` is needed). All randomness comes
//! from a seeded [`Rng`], so results are reproducible.

use serde::{Deserialize, Serialize};

use super::dense::Matrix;
use super::random::Rng;
use super::{LinalgError, Result};

/// A symmetric linear operator on ℝⁿ, known only through matrix-vector products.
pub trait LinearOperator {
    /// The dimension `n`.
    fn dim(&self) -> usize;
    /// `y ← A·x`; both slices have length [`dim`](Self::dim).
    fn matvec(&self, x: &[f64], y: &mut [f64]);
}

/// A dense square matrix viewed as an operator.
#[derive(Clone, Copy, Debug)]
pub struct DenseOperator<'a>(&'a Matrix);

impl<'a> DenseOperator<'a> {
    /// Wrap a square matrix.
    pub fn new(m: &'a Matrix) -> Result<Self> {
        if !m.is_square() {
            return Err(LinalgError::NotSquare {
                rows: m.rows(),
                cols: m.cols(),
            });
        }
        Ok(Self(m))
    }
}

impl LinearOperator for DenseOperator<'_> {
    fn dim(&self) -> usize {
        self.0.rows()
    }
    fn matvec(&self, x: &[f64], y: &mut [f64]) {
        let n = self.0.rows();
        let d = self.0.data();
        for i in 0..n {
            y[i] = d[i * n..(i + 1) * n]
                .iter()
                .zip(x)
                .map(|(a, b)| a * b)
                .sum();
        }
    }
}

/// A diagonal operator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiagonalOperator(pub Vec<f64>);

impl LinearOperator for DiagonalOperator {
    fn dim(&self) -> usize {
        self.0.len()
    }
    fn matvec(&self, x: &[f64], y: &mut [f64]) {
        for ((yi, d), xi) in y.iter_mut().zip(&self.0).zip(x) {
            *yi = d * xi;
        }
    }
}

/// An operator given by a closure `f(x, y)` writing `A·x` into `y`.
pub struct FnOperator<F> {
    pub dim: usize,
    pub f: F,
}

impl<F: Fn(&[f64], &mut [f64])> LinearOperator for FnOperator<F> {
    fn dim(&self) -> usize {
        self.dim
    }
    fn matvec(&self, x: &[f64], y: &mut [f64]) {
        (self.f)(x, y)
    }
}

/// Output of [`lanczos`]: the tridiagonal `T = tridiag(beta, alpha, beta)` with
/// `Qᵀ A Q = T`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lanczos {
    /// Diagonal of `T` (length `k`, the number of completed steps).
    pub alpha: Vec<f64>,
    /// Off-diagonal of `T` (length `k − 1`).
    pub beta: Vec<f64>,
    /// The Lanczos vectors `q₀ … q_{k−1}`, kept when reorthogonalising.
    pub basis: Option<Vec<Vec<f64>>>,
    /// Whether an invariant subspace was found (β ≈ 0) before `steps` were done.
    pub breakdown: bool,
}

/// Ritz values (ascending) and the first components of the normalised Ritz vectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RitzPairs {
    pub values: Vec<f64>,
    /// `(e₁ᵀ y_j)²`: the Gauss quadrature weights, summing to 1.
    pub weights: Vec<f64>,
}

impl Lanczos {
    /// The tridiagonal matrix `T`.
    pub fn tridiagonal(&self) -> Matrix {
        let k = self.alpha.len();
        Matrix::from_fn(k, k, |i, j| {
            if i == j {
                self.alpha[i]
            } else if i + 1 == j {
                self.beta[i]
            } else if j + 1 == i {
                self.beta[j]
            } else {
                0.0
            }
        })
    }

    /// Eigen-decomposition of `T`: Ritz values and Gauss quadrature weights.
    pub fn ritz(&self) -> Result<RitzPairs> {
        let e = self.tridiagonal().hermitian_eigen()?;
        let k = self.alpha.len();
        let weights = (0..k).map(|j| e.vectors[(0, j)].powi(2)).collect();
        Ok(RitzPairs {
            values: e.values,
            weights,
        })
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// Run up to `steps` Lanczos iterations from `start`. With `reorthogonalize`, every new
/// vector is orthogonalised (twice) against all previous ones, which keeps the Ritz values
/// free of spurious copies at the cost of storing the basis.
pub fn lanczos(
    op: &impl LinearOperator,
    start: &[f64],
    steps: usize,
    reorthogonalize: bool,
) -> Result<Lanczos> {
    let n = op.dim();
    if n == 0 {
        return Err(LinalgError::Empty);
    }
    if start.len() != n {
        return Err(LinalgError::DimensionMismatch(format!(
            "start vector has length {}, expected {n}",
            start.len()
        )));
    }
    if start.iter().any(|x| !x.is_finite()) {
        return Err(LinalgError::NonFinite);
    }
    let nv = norm(start);
    if nv == 0.0 {
        return Err(LinalgError::InvalidArgument("start vector is zero".into()));
    }
    let steps = steps.min(n).max(1);
    let mut q: Vec<f64> = start.iter().map(|x| x / nv).collect();
    let mut q_prev = vec![0.0; n];
    let mut w = vec![0.0; n];
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let (mut alpha, mut beta) = (Vec::with_capacity(steps), Vec::with_capacity(steps));
    let mut beta_prev = 0.0;
    let mut breakdown = false;
    let mut scale = 0.0f64;
    for j in 0..steps {
        if reorthogonalize {
            basis.push(q.clone());
        }
        op.matvec(&q, &mut w);
        if w.iter().any(|x| !x.is_finite()) {
            return Err(LinalgError::NonFinite);
        }
        let a = dot(&q, &w);
        alpha.push(a);
        for i in 0..n {
            w[i] -= a * q[i] + beta_prev * q_prev[i];
        }
        if reorthogonalize {
            for _ in 0..2 {
                for b in &basis {
                    let c = dot(b, &w);
                    for i in 0..n {
                        w[i] -= c * b[i];
                    }
                }
            }
        }
        let b = norm(&w);
        scale = scale.max(a.abs()).max(b);
        if j + 1 == steps {
            break;
        }
        if b <= 1e-12 * scale.max(f64::MIN_POSITIVE) {
            breakdown = true;
            break;
        }
        beta.push(b);
        q_prev = core::mem::replace(&mut q, w.iter().map(|x| x / b).collect());
        beta_prev = b;
    }
    Ok(Lanczos {
        alpha,
        beta,
        basis: reorthogonalize.then_some(basis),
        breakdown,
    })
}

/// Estimates of the smallest and largest eigenvalues: extreme Ritz values after `steps`
/// reorthogonalised Lanczos steps from a random start.
pub fn extreme_eigenvalues(
    op: &impl LinearOperator,
    steps: usize,
    seed: u64,
) -> Result<(f64, f64)> {
    let mut rng = Rng::seed_from_u64(seed);
    let start: Vec<f64> = (0..op.dim()).map(|_| rng.normal()).collect();
    let r = lanczos(op, &start, steps, true)?.ritz()?;
    Ok((r.values[0], r.values[r.values.len() - 1]))
}

/// Options for [`slq_density`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlqOptions {
    /// Number of random probe vectors.
    pub probes: usize,
    /// Lanczos steps per probe.
    pub steps: usize,
    /// Gaussian broadening width; `None` means 1% of the Ritz-value range.
    pub sigma: Option<f64>,
    /// Number of grid points.
    pub grid_points: usize,
    /// Grid range; `None` means the Ritz range padded by 3σ.
    pub range: Option<(f64, f64)>,
    pub seed: u64,
}

impl Default for SlqOptions {
    fn default() -> Self {
        Self {
            probes: 16,
            steps: 40,
            sigma: None,
            grid_points: 400,
            range: None,
            seed: 0,
        }
    }
}

/// A spectral density estimate on a grid, normalised to integrate to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpectralDensity {
    pub x: Vec<f64>,
    pub density: Vec<f64>,
    /// Quadrature nodes and weights from all probes (weights sum to 1 overall).
    pub nodes: Vec<(f64, f64)>,
    pub sigma: f64,
}

/// Stochastic Lanczos quadrature estimate of the spectral density
/// `ρ(x) = (1/n) Σᵢ δ(x − λᵢ)`, broadened by a Gaussian of width σ.
pub fn slq_density(op: &impl LinearOperator, opts: &SlqOptions) -> Result<SpectralDensity> {
    let n = op.dim();
    if opts.probes == 0 || opts.steps == 0 || opts.grid_points < 2 {
        return Err(LinalgError::InvalidArgument(
            "probes, steps must be ≥ 1 and grid_points ≥ 2".into(),
        ));
    }
    let mut rng = Rng::seed_from_u64(opts.seed);
    let mut nodes = Vec::new();
    for _ in 0..opts.probes {
        let v: Vec<f64> = (0..n).map(|_| rng.rademacher()).collect();
        let r = lanczos(op, &v, opts.steps, true)?.ritz()?;
        let w = 1.0 / opts.probes as f64;
        nodes.extend(
            r.values
                .into_iter()
                .zip(r.weights.into_iter().map(|t| t * w)),
        );
    }
    density_from_nodes(nodes, opts.sigma, opts.range, opts.grid_points)
}

/// Broaden quadrature nodes `(value, weight)` into a density on a grid (Gaussian width
/// `sigma`, default 1% of the node range; grid over `range`, default the range ± 3σ).
pub fn density_from_nodes(
    nodes: Vec<(f64, f64)>,
    sigma: Option<f64>,
    range: Option<(f64, f64)>,
    grid_points: usize,
) -> Result<SpectralDensity> {
    if nodes.is_empty() || grid_points < 2 {
        return Err(LinalgError::InvalidArgument(
            "need nodes and grid_points ≥ 2".into(),
        ));
    }
    let lo = nodes.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let hi = nodes.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let sigma = match sigma {
        Some(s) if s > 0.0 && s.is_finite() => s,
        Some(_) => {
            return Err(LinalgError::InvalidArgument(
                "sigma must be positive".into(),
            ));
        }
        None => (0.01 * (hi - lo)).max(1e-12 * hi.abs().max(1.0)),
    };
    let (a, b) = range.unwrap_or((lo - 3.0 * sigma, hi + 3.0 * sigma));
    if !(b > a) {
        return Err(LinalgError::InvalidArgument("empty grid range".into()));
    }
    let m = grid_points;
    let x: Vec<f64> = (0..m)
        .map(|k| a + (b - a) * k as f64 / (m - 1) as f64)
        .collect();
    let c = 1.0 / (sigma * (2.0 * core::f64::consts::PI).sqrt());
    let density = x
        .iter()
        .map(|&t| {
            nodes
                .iter()
                .map(|&(th, w)| w * c * (-0.5 * ((t - th) / sigma).powi(2)).exp())
                .sum()
        })
        .collect();
    Ok(SpectralDensity {
        x,
        density,
        nodes,
        sigma,
    })
}

/// A Monte Carlo estimate with its standard error.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Estimate {
    pub mean: f64,
    pub std_error: f64,
}

/// Hutchinson's estimator `tr A ≈ (1/k) Σ vᵀAv` with Rademacher probes.
pub fn hutchinson_trace(op: &impl LinearOperator, probes: usize, seed: u64) -> Result<Estimate> {
    if probes == 0 {
        return Err(LinalgError::InvalidArgument("probes must be ≥ 1".into()));
    }
    let n = op.dim();
    let mut rng = Rng::seed_from_u64(seed);
    let mut y = vec![0.0; n];
    let samples: Vec<f64> = (0..probes)
        .map(|_| {
            let v: Vec<f64> = (0..n).map(|_| rng.rademacher()).collect();
            op.matvec(&v, &mut y);
            dot(&v, &y)
        })
        .collect();
    let k = probes as f64;
    let mean = samples.iter().sum::<f64>() / k;
    let var = if probes > 1 {
        samples.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / (k - 1.0)
    } else {
        0.0
    };
    Ok(Estimate {
        mean,
        std_error: (var / k).sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::random::{goe, semicircle_density};
    use super::*;

    #[test]
    fn lanczos_extremes_of_diagonal() {
        let d = DiagonalOperator((1..=200).map(|k| k as f64 * 0.5).collect());
        let (lo, hi) = extreme_eigenvalues(&d, 80, 42).unwrap();
        assert!((lo - 0.5).abs() < 1e-6, "{lo}");
        assert!((hi - 100.0).abs() < 1e-6, "{hi}");
    }

    #[test]
    fn full_lanczos_recovers_spectrum_and_breaks_down() {
        let vals = vec![-3.0, 1.0, 2.0, 2.5, 7.0];
        let d = DiagonalOperator(vals.clone());
        let l = lanczos(&d, &[1.0; 5], 10, true).unwrap();
        assert_eq!(l.alpha.len(), 5);
        let r = l.ritz().unwrap();
        for (a, b) in r.values.iter().zip(&vals) {
            assert!((a - b).abs() < 1e-10);
        }
        assert!((r.weights.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // start in a 2-dimensional invariant subspace: breakdown after 2 steps
        let l = lanczos(&d, &[1.0, 1.0, 0.0, 0.0, 0.0], 5, false).unwrap();
        assert!(l.breakdown && l.alpha.len() == 2);
        assert!(lanczos(&d, &[0.0; 5], 3, false).is_err());
        assert!(lanczos(&d, &[1.0; 4], 3, false).is_err());
    }

    #[test]
    fn slq_of_goe_approximates_semicircle() {
        let mut rng = Rng::seed_from_u64(11);
        let h = goe(600, &mut rng).unwrap();
        let op = DenseOperator::new(&h).unwrap();
        let opts = SlqOptions {
            probes: 20,
            steps: 60,
            sigma: Some(0.08),
            grid_points: 400,
            range: Some((-3.0, 3.0)),
            seed: 5,
        };
        let rho = slq_density(&op, &opts).unwrap();
        let dx = 6.0 / 399.0;
        let mass: f64 = rho.density.iter().sum::<f64>() * dx;
        assert!((mass - 1.0).abs() < 0.01, "{mass}");
        let l1: f64 = rho
            .x
            .iter()
            .zip(&rho.density)
            .map(|(&x, &d)| (d - semicircle_density(x, 2.0)).abs())
            .sum::<f64>()
            * dx;
        assert!(l1 < 0.1, "L1 distance {l1}");
    }

    #[test]
    fn hutchinson_is_exact_on_diagonals_and_close_otherwise() {
        let d = DiagonalOperator(vec![1.0, -2.0, 5.0, 0.5]);
        let e = hutchinson_trace(&d, 3, 1).unwrap();
        assert!((e.mean - 4.5).abs() < 1e-12 && e.std_error < 1e-12);
        let mut rng = Rng::seed_from_u64(2);
        let a = goe(100, &mut rng).unwrap();
        let tr = a.trace().unwrap();
        let e = hutchinson_trace(&DenseOperator::new(&a).unwrap(), 400, 9).unwrap();
        assert!(
            (e.mean - tr).abs() < 5.0 * e.std_error + 1e-9,
            "{} vs {tr} ± {}",
            e.mean,
            e.std_error
        );
    }
}
