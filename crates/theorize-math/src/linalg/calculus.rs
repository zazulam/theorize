//! Surfaces `z = f(x, y)` given as closures: numeric gradients and Hessians (central
//! differences), directional derivatives, Taylor quadratics, gradient-field sampling and
//! critical points with Hessian classification.
//!
//! Port of the surface view of v1 `linalg.js` (`selInfo`, `grad`, `hess`, `hessType`,
//! `findCrit`, the gradient field of `contourBase`). Step sizes and tolerances scale with the
//! domain: `L = max(width, height)`, gradient step `10⁻⁵ L`, Hessian step `2·10⁻⁴ L`, and the
//! value range of `f` over the domain is estimated robustly from a 97 × 97 sample (1st–99th
//! percentiles unless the extremes are within 4 spreads of them).

use serde::{Deserialize, Serialize};

use super::{LinalgError, Result};

/// An axis-aligned rectangle `[x0, x1] × [y0, y1]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

impl Rect {
    /// A rectangle with finite bounds and positive width and height.
    pub fn new(x0: f64, x1: f64, y0: f64, y1: f64) -> Result<Self> {
        if !(x0.is_finite()
            && x1.is_finite()
            && y0.is_finite()
            && y1.is_finite()
            && x1 > x0
            && y1 > y0)
        {
            return Err(LinalgError::InvalidArgument(
                "rectangle needs finite bounds with x1 > x0, y1 > y0".into(),
            ));
        }
        Ok(Self { x0, x1, y0, y1 })
    }
    /// `max(width, height)`: the length scale for steps and tolerances.
    pub fn scale(&self) -> f64 {
        (self.x1 - self.x0).max(self.y1 - self.y0)
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

/// Symmetric 2 × 2 Hessian `[[xx, xy], [xy, yy]]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hessian2 {
    pub xx: f64,
    pub xy: f64,
    pub yy: f64,
}

impl Hessian2 {
    /// Eigenvalues, larger first.
    pub fn eigenvalues(&self) -> [f64; 2] {
        let m = (self.xx + self.yy) / 2.0;
        let r = ((self.xx - self.yy) / 2.0).hypot(self.xy);
        [m + r, m - r]
    }
    /// Unit eigenvectors matching [`eigenvalues`](Self::eigenvalues).
    pub fn eigenvectors(&self) -> [[f64; 2]; 2] {
        let ph = 0.5 * (2.0 * self.xy).atan2(self.xx - self.yy);
        let (s, c) = ph.sin_cos();
        [[c, s], [-s, c]]
    }
    pub fn det(&self) -> f64 {
        self.xx * self.yy - self.xy * self.xy
    }
    /// `uᵀ H u`.
    pub fn quad(&self, u: [f64; 2]) -> f64 {
        self.xx * u[0] * u[0] + 2.0 * self.xy * u[0] * u[1] + self.yy * u[1] * u[1]
    }
}

/// Second-derivative-test classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CriticalKind {
    Min,
    Max,
    Saddle,
    /// Some Hessian eigenvalue is (numerically) zero: the test is inconclusive.
    Degenerate,
}

impl CriticalKind {
    /// Classify from Hessian eigenvalues with absolute tolerance `tol`.
    pub fn from_eigenvalues(ev: [f64; 2], tol: f64) -> Self {
        if ev[0].abs().min(ev[1].abs()) < tol {
            CriticalKind::Degenerate
        } else if ev[0] > 0.0 && ev[1] > 0.0 {
            CriticalKind::Min
        } else if ev[0] < 0.0 && ev[1] < 0.0 {
            CriticalKind::Max
        } else {
            CriticalKind::Saddle
        }
    }
}

/// Central-difference gradient with step `h`.
pub fn gradient(f: &impl Fn(f64, f64) -> f64, x: f64, y: f64, h: f64) -> [f64; 2] {
    [
        (f(x + h, y) - f(x - h, y)) / (2.0 * h),
        (f(x, y + h) - f(x, y - h)) / (2.0 * h),
    ]
}

/// Central-difference Hessian with step `h`.
pub fn hessian(f: &impl Fn(f64, f64) -> f64, x: f64, y: f64, h: f64) -> Hessian2 {
    let f0 = f(x, y);
    Hessian2 {
        xx: (f(x + h, y) - 2.0 * f0 + f(x - h, y)) / (h * h),
        xy: (f(x + h, y + h) - f(x + h, y - h) - f(x - h, y + h) + f(x - h, y - h)) / (4.0 * h * h),
        yy: (f(x, y + h) - 2.0 * f0 + f(x, y - h)) / (h * h),
    }
}

/// Directional derivative `∇f·u` along the unit vector at `angle` (radians from the x-axis).
pub fn directional_derivative(
    f: &impl Fn(f64, f64) -> f64,
    x: f64,
    y: f64,
    angle: f64,
    h: f64,
) -> f64 {
    let g = gradient(f, x, y, h);
    let (s, c) = angle.sin_cos();
    g[0] * c + g[1] * s
}

/// The quadratic Taylor model of `f` at `(x0, y0)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Taylor2 {
    pub x0: f64,
    pub y0: f64,
    pub f0: f64,
    pub grad: [f64; 2],
    pub hessian: Hessian2,
}

impl Taylor2 {
    /// Tangent plane `f0 + ∇f·(p − p0)`.
    pub fn linear(&self, x: f64, y: f64) -> f64 {
        self.f0 + self.grad[0] * (x - self.x0) + self.grad[1] * (y - self.y0)
    }
    /// Quadratic approximation `f0 + ∇f·d + ½ dᵀHd`.
    pub fn quadratic(&self, x: f64, y: f64) -> f64 {
        self.linear(x, y) + 0.5 * self.hessian.quad([x - self.x0, y - self.y0])
    }
}

/// Quadratic Taylor model at `(x, y)`; `scale` is the length scale of interest (steps are
/// `10⁻⁵·scale` for the gradient and `2·10⁻⁴·scale` for the Hessian).
pub fn taylor2(f: &impl Fn(f64, f64) -> f64, x: f64, y: f64, scale: f64) -> Result<Taylor2> {
    if !(scale > 0.0 && scale.is_finite() && x.is_finite() && y.is_finite()) {
        return Err(LinalgError::InvalidArgument(
            "need finite point and positive scale".into(),
        ));
    }
    let f0 = f(x, y);
    Ok(Taylor2 {
        x0: x,
        y0: y,
        f0,
        grad: gradient(f, x, y, 1e-5 * scale),
        hessian: hessian(f, x, y, 2e-4 * scale),
    })
}

/// Robust value range of `f` over a rectangle (the colour range of v1's contour plot).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueRange {
    pub lo: f64,
    pub hi: f64,
}

/// Robust value range from a 97 × 97 grid sample.
pub fn value_range(f: &impl Fn(f64, f64) -> f64, rect: &Rect) -> ValueRange {
    const NS: usize = 96;
    let mut fin = Vec::with_capacity((NS + 1) * (NS + 1));
    for j in 0..=NS {
        for i in 0..=NS {
            let v = f(
                rect.x0 + (rect.x1 - rect.x0) * i as f64 / NS as f64,
                rect.y0 + (rect.y1 - rect.y0) * j as f64 / NS as f64,
            );
            if v.is_finite() {
                fin.push(v);
            }
        }
    }
    let (mut lo, mut hi) = (-1.0, 1.0);
    if !fin.is_empty() {
        fin.sort_by(f64::total_cmp);
        let q = |t: f64| fin[((t * (fin.len() - 1) as f64).round() as usize).min(fin.len() - 1)];
        let (p1, p99) = (q(0.01), q(0.99));
        let mid = p99 - p1;
        lo = if fin[0] < p1 - 4.0 * mid { p1 } else { fin[0] };
        hi = if fin[fin.len() - 1] > p99 + 4.0 * mid {
            p99
        } else {
            fin[fin.len() - 1]
        };
        if !(hi - lo > 1e-12 * hi.abs().max(1.0)) {
            lo -= 1.0;
            hi += 1.0;
        }
    }
    ValueRange { lo, hi }
}

/// Everything v1's inspector showed for a selected point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointInfo {
    pub taylor: Taylor2,
    pub grad_norm: f64,
    /// Hessian eigenvalues, larger first.
    pub eigenvalues: [f64; 2],
    pub det_hessian: f64,
    /// Unit direction `u` and `D_u f = ∇f·u`.
    pub direction: [f64; 2],
    pub directional_derivative: f64,
    /// Hessian shape at this point (whether or not it is critical).
    pub shape: CriticalKind,
    /// `|∇f|` is negligible relative to the value range over the domain.
    pub is_critical: bool,
}

/// Inspect `f` at `(x, y)` with direction `angle`, using `rect` for scales.
pub fn point_info(
    f: &impl Fn(f64, f64) -> f64,
    rect: &Rect,
    x: f64,
    y: f64,
    angle: f64,
) -> Result<PointInfo> {
    let l = rect.scale();
    let vr = value_range(f, rect);
    let taylor = taylor2(f, x, y, l)?;
    if !taylor.f0.is_finite() {
        return Err(LinalgError::InvalidArgument(
            "f is undefined at this point".into(),
        ));
    }
    let g = taylor.grad;
    let gn = g[0].hypot(g[1]);
    let ev = taylor.hessian.eigenvalues();
    let (s, c) = angle.sin_cos();
    Ok(PointInfo {
        taylor,
        grad_norm: gn,
        eigenvalues: ev,
        det_hessian: taylor.hessian.det(),
        direction: [c, s],
        directional_derivative: g[0] * c + g[1] * s,
        shape: CriticalKind::from_eigenvalues(ev, hess_tol(&vr, l)),
        is_critical: gn < 1e-5 * ((vr.hi - vr.lo) / l),
    })
}

fn hess_tol(vr: &ValueRange, l: f64) -> f64 {
    1e-3 * ((vr.hi - vr.lo) / (l * l)).max(f64::MIN_POSITIVE)
}

/// One gradient-field sample.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldSample {
    pub x: f64,
    pub y: f64,
    pub grad: [f64; 2],
    pub magnitude: f64,
}

/// Gradient samples on a cell-centred grid, with the 90th-percentile magnitude (v1 scales
/// arrow lengths by `√(|∇f| / typical)`, capped at 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientField {
    pub samples: Vec<FieldSample>,
    pub typical_magnitude: f64,
}

/// Sample `∇f` at the centres of an `nx × ny` grid of cells over `rect`.
pub fn gradient_field(
    f: &impl Fn(f64, f64) -> f64,
    rect: &Rect,
    nx: usize,
    ny: usize,
) -> Result<GradientField> {
    if nx == 0 || ny == 0 {
        return Err(LinalgError::InvalidArgument(
            "grid must be at least 1 × 1".into(),
        ));
    }
    let h = 1e-4 * rect.scale();
    let mut samples = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            let x = rect.x0 + (rect.x1 - rect.x0) * (i as f64 + 0.5) / nx as f64;
            let y = rect.y0 + (rect.y1 - rect.y0) * (j as f64 + 0.5) / ny as f64;
            let g = gradient(f, x, y, h);
            samples.push(FieldSample {
                x,
                y,
                grad: g,
                magnitude: g[0].hypot(g[1]),
            });
        }
    }
    let mut ms: Vec<f64> = samples
        .iter()
        .map(|s| s.magnitude)
        .filter(|m| m.is_finite())
        .collect();
    ms.sort_by(f64::total_cmp);
    let typical = ms
        .get(((ms.len().max(1) - 1) as f64 * 0.9) as usize)
        .copied()
        .filter(|&m| m > 0.0)
        .unwrap_or(1.0);
    Ok(GradientField {
        samples,
        typical_magnitude: typical,
    })
}

/// A critical point with its Hessian.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CriticalPoint {
    pub x: f64,
    pub y: f64,
    pub f: f64,
    pub hessian: Hessian2,
    /// Hessian eigenvalues, larger first.
    pub eigenvalues: [f64; 2],
    pub kind: CriticalKind,
}

/// Options for [`critical_points`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CriticalOptions {
    /// Newton seeds per axis (v1: 15, so 225 seeds).
    pub seeds_per_axis: usize,
    /// Newton iterations per seed.
    pub max_iter: usize,
    /// Keep at most this many points (v1: 48).
    pub max_points: usize,
}

impl Default for CriticalOptions {
    fn default() -> Self {
        Self {
            seeds_per_axis: 15,
            max_iter: 50,
            max_points: 48,
        }
    }
}

/// Result of [`critical_points`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CriticalPoints {
    /// Sorted by kind (min, max, saddle, degenerate), then x, then y; truncated to
    /// `max_points`.
    pub points: Vec<CriticalPoint>,
    /// Number found before truncation. Many (v1: > 16) suggests a curve of critical points.
    pub total: usize,
}

/// Critical points of `f` in `rect`: Newton's method on `∇f = 0` from a grid of seeds, with
/// the Hessian pseudo-inverted along its eigenvectors (directions with negligible curvature
/// are skipped) and steps capped at `L/4`; converged points are deduplicated (distance
/// `< 2·10⁻³ L`), numerical plateaus rejected, and each point classified by its Hessian.
pub fn critical_points(
    f: &impl Fn(f64, f64) -> f64,
    rect: &Rect,
    opts: &CriticalOptions,
) -> Result<CriticalPoints> {
    if opts.seeds_per_axis == 0 {
        return Err(LinalgError::InvalidArgument(
            "need at least one seed per axis".into(),
        ));
    }
    let l = rect.scale();
    let vr = value_range(f, rect);
    let (hg, hh) = (1e-5 * l, 2e-4 * l);
    let gs = ((vr.hi - vr.lo) / l).max(f64::MIN_POSITIVE);
    let n = opts.seeds_per_axis;
    let mut found: Vec<[f64; 2]> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let mut p = [
                rect.x0 + (rect.x1 - rect.x0) * (i as f64 + 0.5) / n as f64,
                rect.y0 + (rect.y1 - rect.y0) * (j as f64 + 0.5) / n as f64,
            ];
            let mut best: Option<[f64; 2]> = None;
            let mut bg = f64::INFINITY;
            for _ in 0..opts.max_iter {
                let g = gradient(f, p[0], p[1], hg);
                let gn = g[0].hypot(g[1]);
                if !gn.is_finite() {
                    break;
                }
                if gn < bg {
                    bg = gn;
                    best = Some(p);
                }
                if gn < 1e-13 * gs {
                    break;
                }
                let h = hessian(f, p[0], p[1], hh);
                let ls = h.eigenvalues();
                let lm = ls[0].abs().max(ls[1].abs());
                if !(lm > 0.0) || !lm.is_finite() {
                    break;
                }
                let es = h.eigenvectors();
                let mut st = [0.0, 0.0];
                for k in 0..2 {
                    if ls[k].abs() > 1e-7 * lm {
                        let c = (g[0] * es[k][0] + g[1] * es[k][1]) / ls[k];
                        st[0] += c * es[k][0];
                        st[1] += c * es[k][1];
                    }
                }
                let sl = st[0].hypot(st[1]);
                if sl > 0.25 * l {
                    st = [st[0] * 0.25 * l / sl, st[1] * 0.25 * l / sl];
                }
                p = [p[0] - st[0], p[1] - st[1]];
                let m = 0.3 * l;
                if p[0] < rect.x0 - m
                    || p[0] > rect.x1 + m
                    || p[1] < rect.y0 - m
                    || p[1] > rect.y1 + m
                {
                    break;
                }
                if sl < 1e-13 * l {
                    break;
                }
            }
            let Some(b) = best else { continue };
            if !(bg < 1e-6 * gs) || !rect.contains(b[0], b[1]) {
                continue;
            }
            if found
                .iter()
                .any(|q| (q[0] - b[0]).hypot(q[1] - b[1]) < 2e-3 * l)
            {
                continue;
            }
            // reject numerical plateaus, where f is constant to rounding on a neighbourhood
            let f0 = f(b[0], b[1]);
            let (mut lo, mut hi) = (f0, f0);
            for k in 0..12 {
                let t = core::f64::consts::TAU * k as f64 / 12.0;
                let v = f(b[0] + 0.05 * l * t.cos(), b[1] + 0.05 * l * t.sin());
                lo = lo.min(v);
                hi = hi.max(v);
            }
            if hi - lo > 1e-7 * (vr.hi - vr.lo) {
                found.push(b);
            }
        }
    }
    let tol = hess_tol(&vr, l);
    let mut points: Vec<CriticalPoint> = found
        .into_iter()
        .map(|[x, y]| {
            let h = hessian(f, x, y, hh);
            let ev = h.eigenvalues();
            CriticalPoint {
                x,
                y,
                f: f(x, y),
                hessian: h,
                eigenvalues: ev,
                kind: CriticalKind::from_eigenvalues(ev, tol),
            }
        })
        .collect();
    points.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(a.x.total_cmp(&b.x))
            .then(a.y.total_cmp(&b.y))
    });
    let total = points.len();
    points.truncate(opts.max_points);
    Ok(CriticalPoints { points, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crit(f: impl Fn(f64, f64) -> f64, r: Rect) -> Vec<CriticalPoint> {
        critical_points(&f, &r, &CriticalOptions::default())
            .unwrap()
            .points
    }

    fn has(ps: &[CriticalPoint], x: f64, y: f64, kind: CriticalKind) -> bool {
        ps.iter()
            .any(|p| (p.x - x).abs() < 1e-5 && (p.y - y).abs() < 1e-5 && p.kind == kind)
    }

    #[test]
    fn saddle_of_x2_minus_y2() {
        let ps = crit(
            |x, y| x * x - y * y,
            Rect::new(-2.0, 2.0, -2.0, 2.0).unwrap(),
        );
        assert_eq!(ps.len(), 1);
        assert!(has(&ps, 0.0, 0.0, CriticalKind::Saddle));
        let e = ps[0].eigenvalues;
        assert!((e[0] - 2.0).abs() < 1e-4 && (e[1] + 2.0).abs() < 1e-4);
    }

    #[test]
    fn quartic_double_well_has_nine_points() {
        // x⁴ + y⁴ − 2(x² + y²): max at 0, minima at (±1, ±1), saddles at (0, ±1), (±1, 0)
        let ps = crit(
            |x, y| x.powi(4) + y.powi(4) - 2.0 * (x * x + y * y),
            Rect::new(-2.0, 2.0, -2.0, 2.0).unwrap(),
        );
        assert_eq!(ps.len(), 9, "{ps:?}");
        assert!(has(&ps, 0.0, 0.0, CriticalKind::Max));
        for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            assert!(has(&ps, x, y, CriticalKind::Min));
        }
        for (x, y) in [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)] {
            assert!(has(&ps, x, y, CriticalKind::Saddle));
        }
        assert!(ps.windows(2).all(|w| w[0].kind <= w[1].kind));
    }

    #[test]
    fn cubic_min_max_and_saddles() {
        // x³ − 3x + y³ − 3y: min (1, 1), max (−1, −1), saddles (1, −1), (−1, 1)
        let ps = crit(
            |x, y| x.powi(3) - 3.0 * x + y.powi(3) - 3.0 * y,
            Rect::new(-2.0, 2.0, -2.0, 2.0).unwrap(),
        );
        assert_eq!(ps.len(), 4);
        assert!(has(&ps, 1.0, 1.0, CriticalKind::Min));
        assert!(has(&ps, -1.0, -1.0, CriticalKind::Max));
        assert!(has(&ps, 1.0, -1.0, CriticalKind::Saddle));
        assert!(has(&ps, -1.0, 1.0, CriticalKind::Saddle));
    }

    #[test]
    fn rosenbrock_minimum() {
        let ps = crit(
            |x, y| (1.0 - x).powi(2) + 100.0 * (y - x * x).powi(2),
            Rect::new(-2.0, 2.0, -1.0, 3.0).unwrap(),
        );
        assert_eq!(ps.len(), 1, "{ps:?}");
        assert!((ps[0].x - 1.0).abs() < 1e-5 && (ps[0].y - 1.0).abs() < 1e-5);
        assert_eq!(ps[0].kind, CriticalKind::Min);
    }

    #[test]
    fn monkey_saddle_is_degenerate() {
        let ps = crit(
            |x, y| x.powi(3) - 3.0 * x * y * y,
            Rect::new(-1.5, 1.5, -1.5, 1.5).unwrap(),
        );
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].kind, CriticalKind::Degenerate);
        assert!(ps[0].x.hypot(ps[0].y) < 1e-3);
    }

    #[test]
    fn derivatives_and_taylor() {
        let f = |x: f64, y: f64| x.exp() * y.sin();
        let (x, y) = (0.3, 0.8);
        let t = taylor2(&f, x, y, 1.0).unwrap();
        assert!((t.grad[0] - f(x, y)).abs() < 1e-8);
        assert!((t.grad[1] - x.exp() * y.cos()).abs() < 1e-8);
        assert!((t.hessian.xx - f(x, y)).abs() < 1e-5);
        assert!((t.hessian.xy - x.exp() * y.cos()).abs() < 1e-5);
        assert!((t.hessian.yy + f(x, y)).abs() < 1e-5);
        // quadratic error is O(d³)
        let d = 1e-2;
        assert!((t.quadratic(x + d, y - d) - f(x + d, y - d)).abs() < 1e-5);
        let du = directional_derivative(&f, x, y, core::f64::consts::FRAC_PI_2, 1e-5);
        assert!((du - x.exp() * y.cos()).abs() < 1e-8);
        let r = Rect::new(-2.0, 2.0, -2.0, 2.0).unwrap();
        let info = point_info(&|x: f64, y: f64| x * x + y * y, &r, 0.0, 0.0, 0.0).unwrap();
        assert!(info.is_critical && info.shape == CriticalKind::Min);
        let fld = gradient_field(&|x: f64, y: f64| x * x + y * y, &r, 8, 8).unwrap();
        assert_eq!(fld.samples.len(), 64);
        assert!(
            fld.samples
                .iter()
                .all(|s| (s.grad[0] - 2.0 * s.x).abs() < 1e-6)
        );
        assert!(Rect::new(1.0, 0.0, 0.0, 1.0).is_err());
    }
}
