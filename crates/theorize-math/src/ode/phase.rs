//! Phase-plane analysis: fixed points, their linear classification, separatrices of saddles,
//! nullclines, and equilibria of scalar equations `y' = h(t, y)`.

use num_complex::Complex64;
use serde::Serialize;

use super::Rect;
use super::contour::{Curve, contour_fn};
use super::integrate::{OdeOptions, StopReason, flow_2d};

/// Central-difference Jacobian `[[∂f/∂x, ∂f/∂y], [∂g/∂x, ∂g/∂y]]` of a planar field.
pub fn jacobian_2d<F>(f: F, x: f64, y: f64) -> [[f64; 2]; 2]
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let hx = 1e-5 * x.abs().max(1.0);
    let hy = 1e-5 * y.abs().max(1.0);
    let (ap, bp) = f(x + hx, y);
    let (am, bm) = f(x - hx, y);
    let (cp, dp) = f(x, y + hy);
    let (cm, dm) = f(x, y - hy);
    [
        [(ap - am) / (2.0 * hx), (cp - cm) / (2.0 * hy)],
        [(bp - bm) / (2.0 * hx), (dp - dm) / (2.0 * hy)],
    ]
}

/// Central-difference Jacobian of an `N`-dimensional field `f(x, out)`, row-major `n × n`
/// (`J[i * n + j] = ∂f_i/∂x_j`).
pub fn jacobian(f: &dyn Fn(&[f64], &mut [f64]), x: &[f64]) -> Vec<f64> {
    let n = x.len();
    let mut jac = vec![0.0; n * n];
    let mut xp = x.to_vec();
    let (mut fp, mut fm) = (vec![0.0; n], vec![0.0; n]);
    for j in 0..n {
        let h = 1e-5 * x[j].abs().max(1.0);
        xp[j] = x[j] + h;
        f(&xp, &mut fp);
        xp[j] = x[j] - h;
        f(&xp, &mut fm);
        xp[j] = x[j];
        for i in 0..n {
            jac[i * n + j] = (fp[i] - fm[i]) / (2.0 * h);
        }
    }
    jac
}

/// Type of an equilibrium of the linearisation `z' = J z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixedPointKind {
    /// Two distinct real eigenvalues of the same sign.
    Node,
    /// Repeated real eigenvalue with a single eigenvector.
    DegenerateNode,
    /// Repeated real eigenvalue, `J` a multiple of the identity (proper node).
    Star,
    /// Complex eigenvalues with non-zero real part.
    Spiral,
    /// Purely imaginary eigenvalues (linear centre).
    Centre,
    /// Real eigenvalues of opposite signs.
    Saddle,
    /// `det J = 0`: not determined by the linearisation.
    Degenerate,
}

/// Stability of an equilibrium as read off the linearisation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stability {
    Stable,
    Unstable,
    /// Saddles, centres and degenerate cases.
    Neutral,
}

/// Classification of a 2 × 2 Jacobian (v1's `classify`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Classification {
    pub trace: f64,
    pub det: f64,
    /// `trace² − 4 det`.
    pub discriminant: f64,
    /// Real pair ordered `λ₁ ≥ λ₂`, or a conjugate pair with positive imaginary part first.
    pub eigenvalues: [Complex64; 2],
    /// Unit eigenvectors for real eigenvalues (matching `eigenvalues`), when well defined.
    pub eigenvectors: [Option<[f64; 2]>; 2],
    pub kind: FixedPointKind,
    pub stability: Stability,
    /// Sense of rotation for spirals and centres: `+1` anticlockwise, `-1` clockwise, else 0.
    pub rotation: i8,
    /// Whether no eigenvalue has zero real part.
    pub hyperbolic: bool,
    /// Human-readable description, e.g. `"stable spiral"`.
    pub label: String,
}

/// Classify the equilibrium of `z' = J z` from trace, determinant and discriminant,
/// with tolerances relative to the size of `J`.
pub fn classify(j: [[f64; 2]; 2]) -> Classification {
    let [[a, b], [c, d]] = j;
    let tr = a + d;
    let det = a * d - b * c;
    let disc = tr * tr - 4.0 * det;
    let n = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
    let e1 = 1e-7 * n + 1e-13;
    let e2 = 1e-7 * n * n + 1e-15;
    let real = disc >= -e2;
    let eigenvalues = if real {
        let r = disc.max(0.0).sqrt();
        let q = 0.5 * (tr + if tr >= 0.0 { r } else { -r });
        let l1 = q;
        let l2 = if q != 0.0 { det / q } else { 0.5 * (tr - r) };
        [
            Complex64::new(l1.max(l2), 0.0),
            Complex64::new(l1.min(l2), 0.0),
        ]
    } else {
        let w = 0.5 * (-disc).sqrt();
        [Complex64::new(0.5 * tr, w), Complex64::new(0.5 * tr, -w)]
    };
    let side = if tr < 0.0 {
        Stability::Stable
    } else {
        Stability::Unstable
    };
    let word = if tr < 0.0 { "stable" } else { "unstable" };
    let (kind, stability, label) = if n < 1e-12 {
        (
            FixedPointKind::Degenerate,
            Stability::Neutral,
            "degenerate (J = 0)".to_owned(),
        )
    } else if det < -e2 {
        (
            FixedPointKind::Saddle,
            Stability::Neutral,
            "saddle".to_owned(),
        )
    } else if det <= e2 {
        let l = if tr.abs() <= e1 {
            "degenerate (both eigenvalues 0)"
        } else {
            "degenerate (det J = 0)"
        };
        (FixedPointKind::Degenerate, Stability::Neutral, l.to_owned())
    } else if tr.abs() <= e1 {
        (
            FixedPointKind::Centre,
            Stability::Neutral,
            "centre (linear)".to_owned(),
        )
    } else if disc < -e2 {
        (FixedPointKind::Spiral, side, format!("{word} spiral"))
    } else if disc <= e2 {
        if b.abs() <= e1 && c.abs() <= e1 {
            (
                FixedPointKind::Star,
                side,
                format!("{word} star (proper node)"),
            )
        } else {
            (
                FixedPointKind::DegenerateNode,
                side,
                format!("{word} degenerate node"),
            )
        }
    } else {
        (FixedPointKind::Node, side, format!("{word} node"))
    };
    let eigenvectors = if real {
        eigenvalues.map(|l| {
            let l = l.re;
            let p = [b, l - a];
            let q = [l - d, c];
            let v = if p[0].hypot(p[1]) >= q[0].hypot(q[1]) {
                p
            } else {
                q
            };
            let m = v[0].hypot(v[1]);
            (m > 1e-9 * (n + 1e-300)).then(|| [v[0] / m, v[1] / m])
        })
    } else {
        [None, None]
    };
    let rotation = if real {
        0
    } else if c > 0.0 {
        1
    } else {
        -1
    };
    let hyperbolic = !matches!(kind, FixedPointKind::Centre | FixedPointKind::Degenerate);
    Classification {
        trace: tr,
        det,
        discriminant: disc,
        eigenvalues,
        eigenvectors,
        kind,
        stability,
        rotation,
        hyperbolic,
        label,
    }
}

/// Result of [`newton_2d`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NewtonResult {
    pub x: f64,
    pub y: f64,
    /// `|f(x, y)|` at the result.
    pub residual: f64,
}

/// Damped Newton iteration for `f(x, y) = 0` with a numerical Jacobian. `scale` is the size
/// of the region of interest (used in the stopping test). `None` if `f` is not finite at the
/// start.
pub fn newton_2d<F>(f: F, x: f64, y: f64, scale: f64) -> Option<NewtonResult>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let (mut x, mut y) = (x, y);
    let (mut f0, mut f1) = f(x, y);
    let mut r = f0.hypot(f1);
    if !r.is_finite() {
        return None;
    }
    for _ in 0..60 {
        if r == 0.0 {
            break;
        }
        let [[a, b], [c, d]] = jacobian_2d(&f, x, y);
        let det = a * d - b * c;
        if det == 0.0 || !det.is_finite() {
            break;
        }
        let dx = (d * f0 - b * f1) / det;
        let dy = (a * f1 - c * f0) / det;
        let mut lam = 1.0;
        let mut next = None;
        for _ in 0..14 {
            let (nx, ny) = (x - lam * dx, y - lam * dy);
            let (g0, g1) = f(nx, ny);
            let nr = g0.hypot(g1);
            if nr < r {
                next = Some((nx, ny, g0, g1, nr));
                break;
            }
            lam *= 0.5;
        }
        let Some((nx, ny, g0, g1, nr)) = next else {
            break;
        };
        let step = lam * dx.hypot(dy);
        (x, y, f0, f1, r) = (nx, ny, g0, g1, nr);
        if step < 1e-15 * (scale.abs() + x.abs() + y.abs()) {
            break;
        }
    }
    Some(NewtonResult { x, y, residual: r })
}

/// A typical speed of the field over `region`: the 85th percentile of `|f|` on a 24 × 16 grid
/// (v1's reference speed, used to scale tolerances). Returns 1 if nothing finite is found.
pub fn field_scale<F>(f: F, region: &Rect) -> f64
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let mut speeds = Vec::with_capacity(384);
    for j in 0..16 {
        for i in 0..24 {
            let x = region.x_min + (i as f64 + 0.5) / 24.0 * region.width();
            let y = region.y_min + (j as f64 + 0.5) / 16.0 * region.height();
            let (u, v) = f(x, y);
            let m = u.hypot(v);
            if m.is_finite() {
                speeds.push(m);
            }
        }
    }
    speeds.sort_by(f64::total_cmp);
    match speeds.get(((speeds.len().max(1) - 1) as f64 * 0.85) as usize) {
        Some(&q) if q > 0.0 => q,
        _ => 1.0,
    }
}

/// Options for [`find_fixed_points`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FixedPointOptions {
    /// Newton seeds per row.
    pub nx: usize,
    /// Newton seeds per column.
    pub ny: usize,
    /// Seeds cover the region scaled by this factor about its centre.
    pub seed_margin: f64,
    /// Accept a root when `|f| ≤ residual_tol`; default `1e-9 · field_scale + 1e-13`.
    pub residual_tol: Option<f64>,
    /// Roots closer than this are merged; default `1e-6 ·` region diagonal.
    pub min_separation: Option<f64>,
    /// Stop after this many distinct points.
    pub max_points: usize,
}

impl Default for FixedPointOptions {
    fn default() -> Self {
        Self {
            nx: 15,
            ny: 15,
            seed_margin: 1.1,
            residual_tol: None,
            min_separation: None,
            max_points: 60,
        }
    }
}

/// An equilibrium of a planar field with its linearisation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FixedPoint {
    pub point: [f64; 2],
    pub residual: f64,
    pub jacobian: [[f64; 2]; 2],
    pub classification: Classification,
}

/// Fixed points of the planar field `f` in `region`: damped Newton from a grid of seeds,
/// deduplicated, classified, and sorted by distance from the region's centre.
pub fn find_fixed_points<F>(f: F, region: &Rect, opts: &FixedPointOptions) -> Vec<FixedPoint>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    if !region.is_valid() || opts.nx == 0 || opts.ny == 0 {
        return Vec::new();
    }
    let tol = opts
        .residual_tol
        .unwrap_or_else(|| 1e-9 * field_scale(&f, region) + 1e-13);
    let sep = opts.min_separation.unwrap_or(1e-6 * region.diagonal());
    let seeds = region.scaled(opts.seed_margin.max(0.0));
    let keep = region.scaled(1.02);
    let scale = region.width().max(region.height());
    let mut out: Vec<FixedPoint> = Vec::new();
    'grid: for j in 0..opts.ny {
        for i in 0..opts.nx {
            if out.len() >= opts.max_points {
                break 'grid;
            }
            let x = seeds.x_min + (i as f64 + 0.5) / opts.nx as f64 * seeds.width();
            let y = seeds.y_min + (j as f64 + 0.5) / opts.ny as f64 * seeds.height();
            let Some(r) = newton_2d(&f, x, y, scale) else {
                continue;
            };
            if r.residual.is_nan() || r.residual > tol || !keep.contains(r.x, r.y) {
                continue;
            }
            if out
                .iter()
                .any(|q| (q.point[0] - r.x).hypot(q.point[1] - r.y) < sep)
            {
                continue;
            }
            let jac = jacobian_2d(&f, r.x, r.y);
            out.push(FixedPoint {
                point: [r.x, r.y],
                residual: r.residual,
                jacobian: jac,
                classification: classify(jac),
            });
        }
    }
    let [cx, cy] = region.centre();
    let dist = |p: &FixedPoint| (p.point[0] - cx).hypot(p.point[1] - cy);
    out.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    out
}

/// Options for [`separatrices`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SeparatrixOptions {
    /// Distance from the saddle along the eigenvector at which to start.
    pub offset: f64,
    /// Integration time for each branch.
    pub t_max: f64,
    pub ode: OdeOptions,
}

impl Default for SeparatrixOptions {
    fn default() -> Self {
        Self {
            offset: 1e-4,
            t_max: 30.0,
            ode: OdeOptions::default(),
        }
    }
}

/// One branch of a stable or unstable manifold of a saddle.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Separatrix {
    pub saddle: [f64; 2],
    /// `true` for the stable manifold (integrated backwards in time).
    pub stable: bool,
    /// `+1` or `-1`: which side of the saddle along the eigenvector.
    pub branch: i8,
    /// Points starting next to the saddle.
    pub points: Vec<[f64; 2]>,
    pub stop: StopReason,
}

/// The four separatrices of a saddle: unstable branches integrated forwards and stable ones
/// backwards from `saddle ± offset · v`. Empty if `fp` is not a saddle with both eigenvectors.
pub fn separatrices<F>(f: F, fp: &FixedPoint, opts: &SeparatrixOptions) -> Vec<Separatrix>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let c = &fp.classification;
    let (Some(vu), Some(vs)) = (c.eigenvectors[0], c.eigenvectors[1]) else {
        return Vec::new();
    };
    if c.kind != FixedPointKind::Saddle {
        return Vec::new();
    }
    let [x, y] = fp.point;
    let mut out = Vec::with_capacity(4);
    for sign in [1i8, -1] {
        let s = f64::from(sign) * opts.offset;
        for (stable, v, t) in [(false, vu, opts.t_max), (true, vs, -opts.t_max)] {
            let sol = flow_2d(&f, [x + s * v[0], y + s * v[1]], t, &opts.ode);
            out.push(Separatrix {
                saddle: fp.point,
                stable,
                branch: sign,
                points: sol.points_2d(0, 1),
                stop: sol.stop,
            });
        }
    }
    out
}

/// Zero sets of the two components of a planar field.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Nullclines {
    /// Curves where `x' = 0`.
    pub x: Vec<Curve>,
    /// Curves where `y' = 0`.
    pub y: Vec<Curve>,
}

/// Nullclines of `f` in `region` by marching squares on an `nx × ny` vertex grid.
pub fn nullclines<F>(f: F, region: &Rect, nx: usize, ny: usize) -> Nullclines
where
    F: Fn(f64, f64) -> (f64, f64),
{
    Nullclines {
        x: contour_fn(|x, y| f(x, y).0, region, nx, ny, 0.0),
        y: contour_fn(|x, y| f(x, y).1, region, nx, ny, 0.0),
    }
}

/// Real roots of `f` on `[lo, hi]` (v1's `roots1`): sign changes on `n` intervals refined by
/// bisection, plus touching (even-multiplicity) zeros found by golden-section search on `|f|`
/// that reach `|f| < tol`. Sorted ascending.
pub fn real_roots<F>(f: F, lo: f64, hi: f64, n: usize, tol: f64) -> Vec<f64>
where
    F: Fn(f64) -> f64,
{
    if !(lo.is_finite() && hi.is_finite() && hi > lo) || n == 0 {
        return Vec::new();
    }
    let ys: Vec<f64> = (0..=n)
        .map(|k| lo + (hi - lo) * k as f64 / n as f64)
        .collect();
    let vs: Vec<f64> = ys.iter().map(|&y| f(y)).collect();
    let mut out: Vec<f64> = Vec::new();
    let mut push = |y: f64| {
        if !out.iter().any(|q| (q - y).abs() < (hi - lo) * 1e-6) {
            out.push(y);
        }
    };
    for k in 0..n {
        let (a, b) = (vs[k], vs[k + 1]);
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        if a == 0.0 {
            push(ys[k]);
            continue;
        }
        if (a > 0.0) != (b > 0.0) && b != 0.0 {
            let (mut l, mut r, mut fl) = (ys[k], ys[k + 1], a);
            for _ in 0..80 {
                let m = 0.5 * (l + r);
                let fm = f(m);
                if fm == 0.0 {
                    l = m;
                    r = m;
                    break;
                }
                if (fm > 0.0) == (fl > 0.0) {
                    l = m;
                    fl = fm;
                } else {
                    r = m;
                }
            }
            let y = 0.5 * (l + r);
            // reject jumps through poles: |f| must actually be small there
            if f(y).abs() <= tol * 1e3 + a.abs().min(b.abs()) {
                push(y);
            }
        } else if k > 0 && a.abs() < vs[k - 1].abs() && a.abs() <= b.abs() {
            let (mut l, mut r) = (ys[k - 1], ys[k + 1]);
            let g = (5f64.sqrt() - 1.0) / 2.0;
            for _ in 0..80 {
                let m1 = r - g * (r - l);
                let m2 = l + g * (r - l);
                if f(m1).abs() < f(m2).abs() {
                    r = m2;
                } else {
                    l = m1;
                }
            }
            let y = 0.5 * (l + r);
            if f(y).abs() < tol {
                push(y);
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// Stability type of an equilibrium `y = y*` of `y' = h(t, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Equilibrium1dKind {
    Stable,
    Unstable,
    StableNonHyperbolic,
    UnstableNonHyperbolic,
    SemiStable,
    /// `∂h/∂y` changes sign over the time window.
    ChangesWithTime,
}

/// A constant solution `y = y*` of `y' = h(t, y)`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Equilibrium1d {
    pub y: f64,
    pub kind: Equilibrium1dKind,
    /// `∂h/∂y` at the centre of the time window.
    pub slope: f64,
}

/// Equilibria of the scalar equation `y' = h(t, y)` for `y ∈ [y_min, y_max]` that hold for all
/// `t ∈ [t_min, t_max]` (checked at nine times), with their stability (v1's `findEq1D`).
pub fn equilibria_1d<F>(h: F, t_range: (f64, f64), y_range: (f64, f64)) -> Vec<Equilibrium1d>
where
    F: Fn(f64, f64) -> f64,
{
    let ((t0, t1), (y0, y1)) = (t_range, y_range);
    if !(t0.is_finite() && t1.is_finite() && y0.is_finite() && y1.is_finite() && y1 > y0) {
        return Vec::new();
    }
    let tc = 0.5 * (t0 + t1);
    let ts: Vec<f64> = (0..9).map(|k| t0 + (t1 - t0) * k as f64 / 8.0).collect();
    // reference size of h
    let mut mags: Vec<f64> = (0..16)
        .flat_map(|j| {
            ts.iter()
                .map(move |&t| (t, y0 + (y1 - y0) * (j as f64 + 0.5) / 16.0))
        })
        .map(|(t, y)| h(t, y).abs())
        .filter(|m| m.is_finite())
        .collect();
    mags.sort_by(f64::total_cmp);
    let refq = match mags.get(((mags.len().max(1) - 1) as f64 * 0.85) as usize) {
        Some(&q) if q > 0.0 => q,
        _ => 1.0,
    };
    let tol = 1e-9 * refq + 1e-12;
    real_roots(|y| h(tc, y), y0, y1, 600, tol)
        .into_iter()
        .filter(|&y| ts.iter().all(|&t| h(t, y).abs() <= 1e-7 * refq + 1e-10))
        .map(|y| {
            let e = 1e-5 * y.abs().max(1.0);
            let ds: Vec<f64> = ts
                .iter()
                .map(|&t| (h(t, y + e) - h(t, y - e)) / (2.0 * e))
                .collect();
            let kind = if ds.iter().all(|&d| d < -1e-7) {
                Equilibrium1dKind::Stable
            } else if ds.iter().all(|&d| d > 1e-7) {
                Equilibrium1dKind::Unstable
            } else if ds.iter().all(|d| d.abs() <= 1e-7) {
                let q = 1e-3 * (y1 - y0);
                let (up, dn) = (h(tc, y + q), h(tc, y - q));
                if up < 0.0 && dn > 0.0 {
                    Equilibrium1dKind::StableNonHyperbolic
                } else if up > 0.0 && dn < 0.0 {
                    Equilibrium1dKind::UnstableNonHyperbolic
                } else {
                    Equilibrium1dKind::SemiStable
                }
            } else {
                Equilibrium1dKind::ChangesWithTime
            };
            Equilibrium1d {
                y,
                kind,
                slope: ds[4],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lotka_volterra_interior_point_is_a_centre() {
        let lv = |x: f64, y: f64| (x * (1.0 - y), y * (x - 1.0));
        let fps = find_fixed_points(lv, &Rect::new(-0.5, 2.5, -0.5, 2.5), &Default::default());
        assert_eq!(fps.len(), 2, "{fps:?}");
        let c = fps
            .iter()
            .find(|p| (p.point[0] - 1.0).abs() < 1e-8)
            .expect("(1,1)");
        assert!((c.point[1] - 1.0).abs() < 1e-8);
        assert_eq!(c.classification.kind, FixedPointKind::Centre);
        assert_eq!(c.classification.rotation, 1);
        let o = fps
            .iter()
            .find(|p| p.point[0].abs() < 1e-8)
            .expect("origin");
        assert_eq!(o.classification.kind, FixedPointKind::Saddle);
    }

    #[test]
    fn saddle_and_its_separatrices() {
        let f = |x: f64, y: f64| (x, -y);
        let fps = find_fixed_points(f, &Rect::centred(0.0, 0.0, 2.0), &Default::default());
        assert_eq!(fps.len(), 1);
        let c = &fps[0].classification;
        assert_eq!(c.kind, FixedPointKind::Saddle);
        assert_eq!(c.stability, Stability::Neutral);
        assert!(
            (c.eigenvalues[0].re - 1.0).abs() < 1e-9 && (c.eigenvalues[1].re + 1.0).abs() < 1e-9
        );
        let vu = c.eigenvectors[0].unwrap();
        assert!(vu[0].abs() > 0.999999 && vu[1].abs() < 1e-6);
        let opts = SeparatrixOptions {
            t_max: 20.0,
            ode: OdeOptions {
                bounds: Some(vec![[-3.0, 3.0], [-3.0, 3.0]]),
                ..Default::default()
            },
            ..Default::default()
        };
        let seps = separatrices(f, &fps[0], &opts);
        assert_eq!(seps.len(), 4);
        for s in &seps {
            let last = *s.points.last().unwrap();
            if s.stable {
                assert!(last[0].abs() < 1e-9 && last[1].abs() > 2.9, "{last:?}");
            } else {
                assert!(last[1].abs() < 1e-9 && last[0].abs() > 2.9, "{last:?}");
            }
            assert_eq!(s.stop, StopReason::LeftDomain);
        }
    }

    #[test]
    fn stable_spiral_eigenvalues() {
        let fps = find_fixed_points(
            |x, y| (-x - y, x - y),
            &Rect::centred(0.0, 0.0, 3.0),
            &Default::default(),
        );
        assert_eq!(fps.len(), 1);
        let c = &fps[0].classification;
        assert_eq!(c.kind, FixedPointKind::Spiral);
        assert_eq!(c.stability, Stability::Stable);
        assert_eq!(c.label, "stable spiral");
        let [l1, l2] = c.eigenvalues;
        assert!((l1 - Complex64::new(-1.0, 1.0)).norm() < 1e-8);
        assert!((l2 - Complex64::new(-1.0, -1.0)).norm() < 1e-8);
    }

    #[test]
    fn classification_cases() {
        assert_eq!(
            classify([[-1.0, 0.0], [0.0, -2.0]]).kind,
            FixedPointKind::Node
        );
        assert_eq!(
            classify([[2.0, 0.0], [0.0, 2.0]]).kind,
            FixedPointKind::Star
        );
        assert_eq!(
            classify([[2.0, 1.0], [0.0, 2.0]]).kind,
            FixedPointKind::DegenerateNode
        );
        assert_eq!(
            classify([[1.0, 0.0], [0.0, 0.0]]).kind,
            FixedPointKind::Degenerate
        );
        assert_eq!(classify([[0.0; 2]; 2]).kind, FixedPointKind::Degenerate);
        let c = classify([[1.0, 0.0], [0.0, 3.0]]);
        assert_eq!(
            (c.kind, c.stability),
            (FixedPointKind::Node, Stability::Unstable)
        );
        assert!(classify([[1.0, 0.0], [0.0, 3.0]]).hyperbolic);
    }

    #[test]
    fn nd_jacobian() {
        let f = |x: &[f64], o: &mut [f64]| {
            o[0] = x[0] * x[1];
            o[1] = x[2].sin();
            o[2] = x[0] + 2.0 * x[2];
        };
        let j = jacobian(&f, &[2.0, 3.0, 0.0]);
        let want = [3.0, 2.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 2.0];
        assert!(
            j.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-8),
            "{j:?}"
        );
    }

    #[test]
    fn nullclines_of_linear_system_are_lines() {
        let nc = nullclines(
            |x, y| (x - y, x + y),
            &Rect::centred(0.1, 0.05, 2.0),
            41,
            41,
        );
        assert_eq!(nc.x.len(), 1);
        assert!(nc.x[0].points.iter().all(|p| (p[0] - p[1]).abs() < 1e-9));
        assert_eq!(nc.y.len(), 1);
        assert!(nc.y[0].points.iter().all(|p| (p[0] + p[1]).abs() < 1e-9));
    }

    #[test]
    fn scalar_equilibria() {
        let eq = equilibria_1d(|_, y| y * (1.0 - y), (0.0, 5.0), (-0.5, 1.7));
        assert_eq!(eq.len(), 2);
        assert!(eq[0].y.abs() < 1e-9 && eq[0].kind == Equilibrium1dKind::Unstable);
        assert!((eq[1].y - 1.0).abs() < 1e-9 && eq[1].kind == Equilibrium1dKind::Stable);
        // y' = -y³ : non-hyperbolic stable; y' = y² : semi-stable
        let eq = equilibria_1d(|_, y| -y * y * y, (0.0, 1.0), (-1.03, 1.0));
        assert_eq!(eq.len(), 1);
        assert_eq!(eq[0].kind, Equilibrium1dKind::StableNonHyperbolic);
        let eq = equilibria_1d(|_, y| y * y, (0.0, 1.0), (-1.03, 1.0));
        assert_eq!(eq[0].kind, Equilibrium1dKind::SemiStable);
        // y' = t − y² has no constant solutions
        assert!(equilibria_1d(|t, y| t - y * y, (-3.0, 3.0), (-2.0, 2.0)).is_empty());
    }

    #[test]
    fn real_roots_skip_poles() {
        let r = real_roots(|x| 1.0 / x, -1.0, 1.3, 100, 1e-12);
        assert!(r.is_empty());
        let r = real_roots(|x| x * x - 2.0, -3.0, 3.0, 100, 1e-12);
        assert_eq!(r.len(), 2);
        assert!((r[1] - 2f64.sqrt()).abs() < 1e-12);
    }
}
