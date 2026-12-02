//! Discrete dynamical systems `x ↦ f(x)`: orbits, cobweb diagrams, period detection,
//! bifurcation diagrams and Lyapunov exponents.
//!
//! v1 has no maps module; this follows the design (§5.2, "orbit and cobweb for maps").

use serde::Serialize;

/// The orbit `x₀, f(x₀), …, fⁿ(x₀)` (`n + 1` points), truncated at the first non-finite value.
pub fn orbit<F>(f: F, x0: f64, n: usize) -> Vec<f64>
where
    F: Fn(f64) -> f64,
{
    let mut out = Vec::with_capacity(n.min(1 << 20) + 1);
    let mut x = x0;
    if !x.is_finite() {
        return out;
    }
    out.push(x);
    for _ in 0..n {
        x = f(x);
        if !x.is_finite() {
            break;
        }
        out.push(x);
    }
    out
}

/// The orbit of a planar map, truncated at the first non-finite point.
pub fn orbit_2d<F>(f: F, p0: [f64; 2], n: usize) -> Vec<[f64; 2]>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let mut out = Vec::with_capacity(n.min(1 << 20) + 1);
    let [mut x, mut y] = p0;
    if !(x.is_finite() && y.is_finite()) {
        return out;
    }
    out.push(p0);
    for _ in 0..n {
        (x, y) = f(x, y);
        if !(x.is_finite() && y.is_finite()) {
            break;
        }
        out.push([x, y]);
    }
    out
}

/// The cobweb path of a 1-D map: `(x₀, 0) → (x₀, x₁) → (x₁, x₁) → (x₁, x₂) → …` for `n`
/// iterations, to be drawn over the graph of `f` and the diagonal.
pub fn cobweb<F>(f: F, x0: f64, n: usize) -> Vec<[f64; 2]>
where
    F: Fn(f64) -> f64,
{
    let xs = orbit(f, x0, n);
    let mut path = Vec::with_capacity(2 * xs.len());
    if let Some(&first) = xs.first() {
        path.push([first, 0.0]);
    }
    for w in xs.windows(2) {
        path.push([w[0], w[1]]);
        path.push([w[1], w[1]]);
    }
    path
}

/// The smallest period `p ≤ max_period` of the attractor reached from `x0` after `transient`
/// iterations: the next `2p` iterates repeat with period `p` to within `tol`
/// (relative to `max(1, |x|)`). `None` if no period is detected (chaos, divergence, slow
/// convergence).
pub fn detect_period<F>(
    f: F,
    x0: f64,
    transient: usize,
    max_period: usize,
    tol: f64,
) -> Option<usize>
where
    F: Fn(f64) -> f64,
{
    let mut x = x0;
    for _ in 0..transient {
        x = f(x);
        if !x.is_finite() {
            return None;
        }
    }
    let tail = orbit(&f, x, 3 * max_period.max(1));
    if tail.len() < 3 * max_period.max(1) + 1 {
        return None;
    }
    (1..=max_period).find(|&p| {
        (0..2 * p).all(|k| (tail[k + p] - tail[k]).abs() <= tol * tail[k].abs().max(1.0))
    })
}

/// One parameter value of a bifurcation diagram and the attractor samples there.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BifurcationColumn {
    pub param: f64,
    pub values: Vec<f64>,
}

/// Sample the bifurcation diagram of the family `x ↦ f(r, x)` for `n_params` values of `r`
/// in `[r_min, r_max]`: from `x0`, discard `transient` iterates, keep the next `keep`.
pub fn bifurcation_diagram<F>(
    f: F,
    r_min: f64,
    r_max: f64,
    n_params: usize,
    x0: f64,
    transient: usize,
    keep: usize,
) -> Vec<BifurcationColumn>
where
    F: Fn(f64, f64) -> f64,
{
    if !(r_min.is_finite() && r_max.is_finite()) || n_params == 0 {
        return Vec::new();
    }
    (0..n_params)
        .map(|k| {
            let r = if n_params == 1 {
                r_min
            } else {
                r_min + (r_max - r_min) * k as f64 / (n_params - 1) as f64
            };
            let mut x = x0;
            for _ in 0..transient {
                x = f(r, x);
                if !x.is_finite() {
                    break;
                }
            }
            let values = if x.is_finite() {
                orbit(|x| f(r, x), x, keep).split_off(1)
            } else {
                Vec::new()
            };
            BifurcationColumn { param: r, values }
        })
        .collect()
}

/// The Lyapunov exponent `lim (1/n) Σ ln|f'(xₖ)|` of a 1-D map along the orbit of `x0`
/// (after `transient` iterations), with `f'` by central differences. `None` if the orbit
/// diverges or `n = 0`. Super-stable points (`f' = 0`) contribute `ln(1e-300)`.
pub fn lyapunov_exponent<F>(f: F, x0: f64, transient: usize, n: usize) -> Option<f64>
where
    F: Fn(f64) -> f64,
{
    if n == 0 {
        return None;
    }
    let mut x = x0;
    for _ in 0..transient {
        x = f(x);
        if !x.is_finite() {
            return None;
        }
    }
    let mut sum = 0.0;
    for _ in 0..n {
        let h = 1e-7 * x.abs().max(1.0);
        let d = (f(x + h) - f(x - h)) / (2.0 * h);
        if !d.is_finite() {
            return None;
        }
        sum += d.abs().max(1e-300).ln();
        x = f(x);
        if !x.is_finite() {
            return None;
        }
    }
    Some(sum / n as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logistic(r: f64) -> impl Fn(f64) -> f64 {
        move |x| r * x * (1.0 - x)
    }

    #[test]
    fn logistic_periods() {
        assert_eq!(detect_period(logistic(2.8), 0.2, 2000, 64, 1e-9), Some(1));
        assert_eq!(detect_period(logistic(3.2), 0.2, 2000, 64, 1e-9), Some(2));
        assert_eq!(detect_period(logistic(3.5), 0.2, 2000, 64, 1e-9), Some(4));
        assert_eq!(detect_period(logistic(3.9), 0.2, 2000, 64, 1e-9), None);
    }

    #[test]
    fn lyapunov_signs() {
        let l = lyapunov_exponent(logistic(4.0), 0.1234, 100, 100_000).unwrap();
        assert!((l - 2f64.ln()).abs() < 0.05, "{l}");
        assert!(lyapunov_exponent(logistic(3.2), 0.2, 1000, 1000).unwrap() < 0.0);
    }

    #[test]
    fn cobweb_and_orbits() {
        let c = cobweb(|x| 0.5 * x, 1.0, 2);
        assert_eq!(
            c,
            vec![
                [1.0, 0.0],
                [1.0, 0.5],
                [0.5, 0.5],
                [0.5, 0.25],
                [0.25, 0.25]
            ]
        );
        assert_eq!(orbit(|x| x * x, 10.0, 20).len(), 9); // 10^(2^9) overflows to ∞
        let o = orbit_2d(|x, y| (y, -x), [1.0, 0.0], 4);
        assert_eq!(o.last(), Some(&[1.0, 0.0]));
        assert!(orbit(|x| x, f64::NAN, 3).is_empty());
    }

    #[test]
    fn bifurcation_columns() {
        let cols = bifurcation_diagram(|r, x| r * x * (1.0 - x), 2.5, 3.2, 3, 0.2, 2000, 8);
        assert_eq!(cols.len(), 3);
        let distinct = |v: &[f64]| {
            let mut d: Vec<f64> = Vec::new();
            for &x in v {
                if !d.iter().any(|q| (q - x).abs() < 1e-6) {
                    d.push(x);
                }
            }
            d.len()
        };
        assert_eq!(distinct(&cols[0].values), 1);
        assert_eq!(distinct(&cols[2].values), 2);
        assert_eq!(cols[2].values.len(), 8);
    }
}
