//! Complex analysis numerics, ported from v1 (`math-visualizer/js/complex.js`): grid sampling,
//! zeros and poles (log|f| extrema + Newton on `f` and `1/f`, orders from winding numbers,
//! residues from small circles), winding numbers and the argument principle, contour
//! integrals (adaptive Gauss–Kronrod on paths, the trapezoid rule on circles), conformal grid
//! mapping with branch-cut splitting, local linearisation (v1's probe) and drawing-tool helpers.
//!
//! Functions are closures `Fn(Complex64) -> Complex64`; a value that is not finite marks a
//! singularity.

use std::f64::consts::{PI, TAU};

use num_complex::Complex64;
use serde::Serialize;
use thiserror::Error;

use crate::ode::Rect;

type C = Complex64;

const I: C = C::new(0.0, 1.0);

fn finite(z: C) -> bool {
    z.re.is_finite() && z.im.is_finite()
}

/// Wrap an angle difference into `(-π, π]`.
fn wrap(d: f64) -> f64 {
    let mut d = d % TAU;
    if d > PI {
        d -= TAU;
    } else if d <= -PI {
        d += TAU;
    }
    d
}

/// Errors from contour computations.
#[derive(Clone, Debug, Error, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum ContourError {
    /// The path has too few points.
    #[error("the contour needs at least {needed} points")]
    TooFewPoints { needed: usize },
    /// `f` is not finite (or, for winding numbers, is zero) on the path.
    #[error("the contour passes through a singularity or zero near {at}")]
    Singular { at: Complex64 },
    /// A parameter is out of range or not finite.
    #[error("invalid input: {what}")]
    InvalidInput { what: &'static str },
    /// Adaptive quadrature hit its subdivision limit.
    #[error("quadrature did not converge (estimate {estimate}, error {error})")]
    NoConvergence { estimate: Complex64, error: f64 },
}

// ---------------------------------------------------------------------------------------------
// Sampling, derivatives, Newton

/// Samples of `f` on a regular vertex grid over a rectangle: vertex `(i, j)` is at
/// `x_min + i·dx + i(y_min + j·dy)` and its value is `values[j * nx + i]`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ComplexGrid {
    pub rect: Rect,
    pub nx: usize,
    pub ny: usize,
    pub values: Vec<Complex64>,
}

impl ComplexGrid {
    /// Sample `f` on `nx × ny` vertices spanning `rect`. Degenerate sizes or an invalid
    /// rectangle give an empty grid.
    pub fn sample<F>(f: F, rect: &Rect, nx: usize, ny: usize) -> Self
    where
        F: Fn(C) -> C,
    {
        let mut g = Self {
            rect: *rect,
            nx,
            ny,
            values: Vec::new(),
        };
        if nx < 2 || ny < 2 || !rect.is_valid() || nx.saturating_mul(ny) > 1 << 26 {
            g.nx = 0;
            g.ny = 0;
            return g;
        }
        g.values = (0..ny)
            .flat_map(|j| (0..nx).map(move |i| (i, j)))
            .map(|(i, j)| f(g.point(i, j)))
            .collect();
        g
    }

    /// Grid spacing `(dx, dy)`.
    pub fn spacing(&self) -> (f64, f64) {
        let d = |w: f64, n: usize| if n > 1 { w / (n - 1) as f64 } else { 0.0 };
        (
            d(self.rect.width(), self.nx),
            d(self.rect.height(), self.ny),
        )
    }

    /// Position of vertex `(i, j)`.
    pub fn point(&self, i: usize, j: usize) -> C {
        let (dx, dy) = self.spacing();
        C::new(
            self.rect.x_min + i as f64 * dx,
            self.rect.y_min + j as f64 * dy,
        )
    }

    /// Value at vertex `(i, j)`.
    pub fn get(&self, i: usize, j: usize) -> Option<C> {
        (i < self.nx)
            .then(|| self.values.get(j * self.nx + i).copied())
            .flatten()
    }

    /// `ln|f|` at every vertex (`+∞` where `f` is not finite, `-∞` at exact zeros).
    pub fn log_modulus(&self) -> Vec<f64> {
        self.values.iter().map(|w| log_modulus(*w)).collect()
    }

    /// `arg f ∈ (-π, π]` at every vertex (NaN where `f` is not finite).
    pub fn phase(&self) -> Vec<f64> {
        self.values
            .iter()
            .map(|w| if finite(*w) { w.arg() } else { f64::NAN })
            .collect()
    }
}

fn log_modulus(w: C) -> f64 {
    let r = w.norm();
    if r.is_nan() { f64::INFINITY } else { r.ln() }
}

/// Central-difference derivative along the real axis, `h = 10⁻⁶ · max(1, |z|)` (v1's `deriv`).
/// Exact up to `O(h²)` for holomorphic `f`.
pub fn derivative<F>(f: F, z: C) -> C
where
    F: Fn(C) -> C,
{
    let h = 1e-6 * z.norm().max(1.0);
    (f(z + h) - f(z - h)) / (2.0 * h)
}

/// Newton's method for `f(z) = 0` from `z0` with a numerical derivative (v1's `newton`):
/// at most 60 steps; accepted when `|f| < 10⁻⁶` at the end.
pub fn newton<F>(f: F, z0: C) -> Option<C>
where
    F: Fn(C) -> C,
{
    let mut z = z0;
    if !finite(z) {
        return None;
    }
    for _ in 0..60 {
        let w = f(z);
        if !finite(w) {
            return None;
        }
        if w == C::new(0.0, 0.0) {
            break;
        }
        let d = derivative(&f, z);
        if d == C::new(0.0, 0.0) {
            break;
        }
        let step = w / d;
        if !finite(step) {
            return None;
        }
        z -= step;
        if step.norm() < 1e-13 * z.norm().max(1.0) {
            break;
        }
    }
    let w = f(z);
    (finite(w) && w.norm() < 1e-6).then_some(z)
}

/// `1/f`, with non-finite values of `f` mapped to 0 (so poles become zeros).
fn reciprocal<F: Fn(C) -> C>(f: F) -> impl Fn(C) -> C {
    move |z| {
        let w = f(z);
        if finite(w) { 1.0 / w } else { C::new(0.0, 0.0) }
    }
}

// ---------------------------------------------------------------------------------------------
// Zeros and poles

/// Zero or pole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SingularityKind {
    Zero,
    Pole,
}

/// A zero or pole of `f` with its order (multiplicity) and, for poles, its residue.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Singularity {
    pub z: Complex64,
    pub kind: SingularityKind,
    /// Multiplicity of a zero / order of a pole (from the winding number of `f` on a small
    /// circle).
    pub order: u32,
    /// Residue at a pole (from the trapezoid rule on a circle).
    pub residue: Option<Complex64>,
}

/// Options for [`zeros_and_poles`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SingularityOptions {
    /// Grid vertices per row and column (extended one cell beyond the rectangle).
    pub nx: usize,
    pub ny: usize,
    /// Stop after this many candidates.
    pub max_count: usize,
    /// Merge results closer than this; default a fifth of the grid spacing.
    pub merge_tol: Option<f64>,
}

impl Default for SingularityOptions {
    fn default() -> Self {
        Self {
            nx: 80,
            ny: 80,
            max_count: 80,
            merge_tol: None,
        }
    }
}

/// Zeros and poles of `f` in `rect` (v1's `findSing`): strict local minima (zeros) and maxima
/// (poles) of `ln|f|` on a grid seed Newton on `f` or `1/f`; the order is the winding number of
/// `f` on a small circle, which also rejects false candidates (removable singularities, minima
/// of `|f|` that are not zeros, essential singularities' artefacts). Residues of poles come
/// from the trapezoid rule on a circle.
pub fn zeros_and_poles<F>(f: F, rect: &Rect, opts: &SingularityOptions) -> Vec<Singularity>
where
    F: Fn(C) -> C,
{
    if !rect.is_valid() || opts.nx < 2 || opts.ny < 2 {
        return Vec::new();
    }
    let (nx, ny) = (opts.nx.min(4096), opts.ny.min(4096));
    let dx = rect.width() / (nx - 1) as f64;
    let dy = rect.height() / (ny - 1) as f64;
    // one extra cell all round so extrema on the rectangle's edge are interior to the grid
    let ext = Rect::new(
        rect.x_min - dx,
        rect.x_max + dx,
        rect.y_min - dy,
        rect.y_max + dy,
    );
    let grid = ComplexGrid::sample(&f, &ext, nx + 2, ny + 2);
    let l = grid.log_modulus();
    let (gx, gy) = (grid.nx, grid.ny);
    let h = dx.min(dy);
    let tol = opts.merge_tol.filter(|t| *t > 0.0).unwrap_or(0.2 * h);
    let keep = Rect::new(
        rect.x_min - 1e-9 * h,
        rect.x_max + 1e-9 * h,
        rect.y_min - 1e-9 * h,
        rect.y_max + 1e-9 * h,
    );
    let inv = reciprocal(&f);
    let mut found: Vec<(C, SingularityKind)> = Vec::new();
    'scan: for j in 1..gy.saturating_sub(1) {
        for i in 1..gx.saturating_sub(1) {
            if found.len() >= opts.max_count {
                break 'scan;
            }
            let c = l[j * gx + i];
            let (mut is_min, mut is_max) = (true, true);
            for b in [j - 1, j, j + 1] {
                for a in [i - 1, i, i + 1] {
                    if a == i && b == j {
                        continue;
                    }
                    // Ties (a root midway between grid lines of a symmetric function)
                    // go to the cell with the lower index, so exactly one qualifies.
                    let (nb, cur) = (b * gx + a, j * gx + i);
                    let q = l[nb];
                    is_min &= q > c || (q == c && nb > cur);
                    is_max &= q < c || (q == c && nb > cur);
                }
            }
            let kind = match (is_min, is_max) {
                (true, _) => SingularityKind::Zero,
                (_, true) => SingularityKind::Pole,
                _ => continue,
            };
            let z0 = grid.point(i, j);
            let z = match kind {
                SingularityKind::Zero => newton(&f, z0),
                SingularityKind::Pole => newton(&inv, z0),
            };
            let Some(z) = z else { continue };
            if !keep.contains(z.re, z.im) || found.iter().any(|(q, _)| (q - z).norm() < tol) {
                continue;
            }
            found.push((z, kind));
        }
    }
    let mut out = Vec::with_capacity(found.len());
    for (k, &(z, kind)) in found.iter().enumerate() {
        let dn = found
            .iter()
            .enumerate()
            .filter(|&(m, _)| m != k)
            .map(|(_, (q, _))| (q - z).norm())
            .fold(f64::INFINITY, f64::min);
        let rho = (0.5 * h).min(0.4 * dn);
        let Ok(w) = winding_around_circle(&f, z, rho) else {
            continue;
        };
        let order = match kind {
            SingularityKind::Zero if w > 0 => w,
            SingularityKind::Pole if w < 0 => -w,
            _ => continue,
        };
        let residue = match kind {
            SingularityKind::Pole => residue(&f, z, (0.45 * dn).min(4.0 * h), 256).ok(),
            SingularityKind::Zero => None,
        };
        out.push(Singularity {
            z,
            kind,
            order: order.unsigned_abs() as u32,
            residue,
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Winding numbers and the argument principle

/// Winding number of the closed polygon `path` (last point joined to the first) around `q`.
/// `None` for fewer than two points or if the polygon passes through `q`.
pub fn winding_number(path: &[C], q: C) -> Option<i64> {
    if path.len() < 2 || !finite(q) {
        return None;
    }
    let mut total = 0.0;
    for k in 0..path.len() {
        let (a, b) = (path[k] - q, path[(k + 1) % path.len()] - q);
        if a == C::new(0.0, 0.0) || b == C::new(0.0, 0.0) || !finite(a) || !finite(b) {
            return None;
        }
        // signed angle subtended by the edge; |d| = π means the edge passes through q
        let d = (b / a).arg();
        if (d.abs() - PI).abs() < 1e-14 {
            return None;
        }
        total += d;
    }
    Some((total / TAU).round() as i64)
}

/// Total change of `arg f` along the polyline `path` (closed if `closed`), tracked adaptively:
/// each piece is subdivided until `arg f` turns by less than π/8 across it. Fails if `f` is
/// zero or not finite on the path.
pub fn arg_change<F>(f: F, path: &[C], closed: bool) -> Result<f64, ContourError>
where
    F: Fn(C) -> C,
{
    if path.len() < 2 {
        return Err(ContourError::TooFewPoints { needed: 2 });
    }
    let eval = |z: C| -> Result<C, ContourError> {
        let w = f(z);
        if finite(w) && w != C::new(0.0, 0.0) && finite(z) {
            Ok(w)
        } else {
            Err(ContourError::Singular { at: z })
        }
    };
    let pts = resample(path, closed, 256);
    let mut total = 0.0;
    let mut za = pts[0];
    let mut wa = eval(za)?;
    let mut budget = 200_000usize;
    for &zb in &pts[1..] {
        let wb = eval(zb)?;
        total += arg_piece(&eval, za, zb, wa, wb, 0, &mut budget)?;
        (za, wa) = (zb, wb);
    }
    Ok(total)
}

fn arg_piece(
    eval: &impl Fn(C) -> Result<C, ContourError>,
    za: C,
    zb: C,
    wa: C,
    wb: C,
    depth: u32,
    budget: &mut usize,
) -> Result<f64, ContourError> {
    let zm = 0.5 * (za + zb);
    let wm = eval(zm)?;
    let (d1, d2) = (wrap(wm.arg() - wa.arg()), wrap(wb.arg() - wm.arg()));
    if depth >= 40 || *budget == 0 || (d1.abs() < PI / 8.0 && d2.abs() < PI / 8.0) {
        if (d1 + d2).abs() >= PI {
            // could not resolve the turn: the path grazes a zero or pole
            return Err(ContourError::Singular { at: zm });
        }
        return Ok(d1 + d2);
    }
    *budget -= 1;
    Ok(arg_piece(eval, za, zm, wa, wm, depth + 1, budget)?
        + arg_piece(eval, zm, zb, wm, wb, depth + 1, budget)?)
}

/// Winding number of `f ∘ γ` around 0 for the closed polyline `γ = path`: by the argument
/// principle, the number of zeros minus poles of `f` enclosed (counted with multiplicity
/// and winding).
pub fn winding_of_image<F>(f: F, path: &[C]) -> Result<i64, ContourError>
where
    F: Fn(C) -> C,
{
    Ok((arg_change(f, path, true)? / TAU).round() as i64)
}

/// Winding number of `f` around 0 on the circle `|z − c| = r` (v1's `windAround`, adaptive).
pub fn winding_around_circle<F>(f: F, c: C, r: f64) -> Result<i64, ContourError>
where
    F: Fn(C) -> C,
{
    if !(r > 0.0 && r.is_finite() && finite(c)) {
        return Err(ContourError::InvalidInput {
            what: "circle radius must be positive",
        });
    }
    winding_of_image(f, &circle_points(c, r, 64))
}

// ---------------------------------------------------------------------------------------------
// Paths

/// `n` points on the circle `|z − c| = r`, anticlockwise from `c + r` (not repeating it).
pub fn circle_points(c: C, r: f64, n: usize) -> Vec<C> {
    (0..n)
        .map(|k| c + r * C::from_polar(1.0, TAU * k as f64 / n as f64))
        .collect()
}

/// Resample the closed polyline `path` to `n` points equally spaced in arc length
/// (v1's `resampleClosed`). Empty if `path` is empty or `n = 0`.
pub fn resample_closed(path: &[C], n: usize) -> Vec<C> {
    if path.is_empty() || n == 0 {
        return Vec::new();
    }
    let mut q = path.to_vec();
    q.push(path[0]);
    let mut cum = vec![0.0];
    for w in q.windows(2) {
        cum.push(cum.last().copied().unwrap_or(0.0) + (w[1] - w[0]).norm());
    }
    let total = cum.last().copied().unwrap_or(0.0);
    let mut out = Vec::with_capacity(n);
    let mut j = 0;
    for k in 0..n {
        let t = total * k as f64 / n as f64;
        while j < cum.len() - 2 && cum[j + 1] < t {
            j += 1;
        }
        let len = cum[j + 1] - cum[j];
        let u = if len > 0.0 { (t - cum[j]) / len } else { 0.0 };
        out.push(q[j] + u * (q[j + 1] - q[j]));
    }
    out
}

/// The polyline (closed: back to its first point) with every edge split so that there are at
/// least about `min_points` points in all.
fn resample(path: &[C], closed: bool, min_points: usize) -> Vec<C> {
    let mut verts = path.to_vec();
    if closed {
        verts.push(path[0]);
    }
    let total: f64 = verts.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
    let mut out = vec![verts[0]];
    for w in verts.windows(2) {
        let len = (w[1] - w[0]).norm();
        let k = if total > 0.0 && total.is_finite() {
            ((len / total * min_points as f64).ceil() as usize).clamp(1, min_points)
        } else {
            1
        };
        for s in 1..=k {
            out.push(w[0] + (w[1] - w[0]) * (s as f64 / k as f64));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Contour integrals and residues

// Gauss–Kronrod 7–15 (QUADPACK qk15) on [-1, 1].
const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];
const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// One G7K15 panel of `g` on `[a, b]`: (Kronrod estimate, |Kronrod − Gauss|).
fn gk15(
    g: &impl Fn(f64) -> Result<C, ContourError>,
    a: f64,
    b: f64,
) -> Result<(C, f64), ContourError> {
    let (c, h) = (0.5 * (a + b), 0.5 * (b - a));
    let fc = g(c)?;
    let mut k = fc * WGK[7];
    let mut gs = fc * WG[3];
    for j in 0..7 {
        let x = h * XGK[j];
        let s = g(c - x)? + g(c + x)?;
        k += s * WGK[j];
        if j % 2 == 1 {
            gs += s * WG[j / 2];
        }
    }
    Ok((k * h, ((k - gs) * h).norm()))
}

/// `∫_a^b f(γ(t)) γ'(t) dt` by adaptive Gauss–Kronrod (7–15): panels are bisected until each
/// one's error estimate is below `tol · max(1, |panel|) · (panel length / (b − a))`.
pub fn integrate_path<F, G, D>(
    f: F,
    gamma: G,
    dgamma: D,
    a: f64,
    b: f64,
    tol: f64,
) -> Result<C, ContourError>
where
    F: Fn(C) -> C,
    G: Fn(f64) -> C,
    D: Fn(f64) -> C,
{
    if !(a.is_finite() && b.is_finite()) || tol.is_nan() || tol <= 0.0 {
        return Err(ContourError::InvalidInput {
            what: "finite limits and positive tolerance",
        });
    }
    if a == b {
        return Ok(C::new(0.0, 0.0));
    }
    let g = |t: f64| -> Result<C, ContourError> {
        let z = gamma(t);
        let v = f(z) * dgamma(t);
        if finite(v) {
            Ok(v)
        } else {
            Err(ContourError::Singular { at: z })
        }
    };
    let span = (b - a).abs();
    let mut stack = vec![(a, b, 0u32)];
    let mut total = C::new(0.0, 0.0);
    let mut worst = 0.0f64;
    let mut panels = 0usize;
    while let Some((lo, hi, depth)) = stack.pop() {
        panels += 1;
        let (v, err) = gk15(&g, lo, hi)?;
        let allowed = tol * v.norm().max(1.0) * ((hi - lo).abs() / span);
        if err <= allowed || depth >= 50 || panels > 20_000 {
            if err > allowed {
                worst = worst.max(err);
            }
            total += v;
        } else {
            let mid = 0.5 * (lo + hi);
            stack.push((mid, hi, depth + 1));
            stack.push((lo, mid, depth + 1));
        }
    }
    if worst > 0.0 && worst > 1e3 * tol * total.norm().max(1.0) {
        return Err(ContourError::NoConvergence {
            estimate: total,
            error: worst,
        });
    }
    Ok(total)
}

/// `∫_γ f(z) dz` along the polyline `path` (closed: back to its first point), adaptive
/// Gauss–Kronrod on each edge.
pub fn integrate_polyline<F>(f: F, path: &[C], closed: bool, tol: f64) -> Result<C, ContourError>
where
    F: Fn(C) -> C,
{
    if path.len() < 2 {
        return Err(ContourError::TooFewPoints { needed: 2 });
    }
    let n = path.len();
    let edges = if closed { n } else { n - 1 };
    let mut total = C::new(0.0, 0.0);
    for k in 0..edges {
        let (p, q) = (path[k], path[(k + 1) % n]);
        if !(finite(p) && finite(q)) {
            return Err(ContourError::InvalidInput {
                what: "non-finite path point",
            });
        }
        total += integrate_path(&f, |t| p + (q - p) * t, |_| q - p, 0.0, 1.0, tol)?;
    }
    Ok(total)
}

/// `∮ f(z) dz` on the circle `|z − c| = r` (anticlockwise) by the `n`-point trapezoid rule,
/// which converges geometrically for functions analytic near the circle.
pub fn integrate_circle<F>(f: F, c: C, r: f64, n: usize) -> Result<C, ContourError>
where
    F: Fn(C) -> C,
{
    Ok(TAU * I * residue(f, c, r, n)?)
}

/// The residue `(1/2πi) ∮ f dz` on the circle `|z − z0| = r`, i.e. the mean of
/// `f(z0 + e) · e` over `n` equally spaced `e` (v1's `residue`). This is the sum of the
/// residues inside the circle; take `r` smaller than the distance to other singularities.
pub fn residue<F>(f: F, z0: C, r: f64, n: usize) -> Result<C, ContourError>
where
    F: Fn(C) -> C,
{
    if !(r > 0.0 && r.is_finite() && finite(z0)) || n == 0 {
        return Err(ContourError::InvalidInput {
            what: "positive radius and point count",
        });
    }
    let mut s = C::new(0.0, 0.0);
    for k in 0..n {
        let e = C::from_polar(r, TAU * k as f64 / n as f64);
        let v = f(z0 + e) * e;
        if !finite(v) {
            return Err(ContourError::Singular { at: z0 + e });
        }
        s += v;
    }
    Ok(s / n as f64)
}

/// Everything v1's contour panel shows for a loop (v1's `computeLoop`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LoopAnalysis {
    /// `∮_γ f dz`.
    pub integral: Complex64,
    /// `2πi Σ n(γ, p) Res_p f` over the given poles (the residue theorem's prediction).
    pub residue_sum: Complex64,
    /// `Σ n(γ, z) · mult(z)` over the given zeros.
    pub zeros_inside: i64,
    /// `Σ n(γ, p) · order(p)` over the given poles.
    pub poles_inside: i64,
    /// Winding number of `f ∘ γ` around 0 (equals `zeros_inside − poles_inside`).
    pub winding_of_image: i64,
}

/// Integral, residue sum, zero/pole counts and the winding of `f ∘ γ` for the closed
/// polyline `path`, given the singularities found by [`zeros_and_poles`].
pub fn analyse_loop<F>(
    f: F,
    path: &[C],
    singularities: &[Singularity],
    tol: f64,
) -> Result<LoopAnalysis, ContourError>
where
    F: Fn(C) -> C,
{
    let integral = integrate_polyline(&f, path, true, tol)?;
    let winding_of_image = winding_of_image(&f, path)?;
    let (mut zeros_inside, mut poles_inside, mut res) = (0i64, 0i64, C::new(0.0, 0.0));
    for s in singularities {
        let Some(n) = winding_number(path, s.z).filter(|&n| n != 0) else {
            continue;
        };
        match s.kind {
            SingularityKind::Zero => zeros_inside += n * i64::from(s.order),
            SingularityKind::Pole => {
                poles_inside += n * i64::from(s.order);
                if let Some(r) = s.residue {
                    res += r * n as f64;
                }
            }
        }
    }
    Ok(LoopAnalysis {
        integral,
        residue_sum: TAU * I * res,
        zeros_inside,
        poles_inside,
        winding_of_image,
    })
}

// ---------------------------------------------------------------------------------------------
// Conformal grids and mapping curves

/// A grid in the `z`-plane whose image under `f` is drawn (v1's mapping view).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "type")]
pub enum GridSpec {
    /// `lines + 1` vertical and horizontal lines across the square of half-width
    /// `half_width` about `centre`.
    Cartesian {
        centre: Complex64,
        half_width: f64,
        lines: usize,
    },
    /// `circles + 1` circles with radii from `r_inner` to `r_outer`, and `rays` rays.
    Polar {
        centre: Complex64,
        r_inner: f64,
        r_outer: f64,
        circles: usize,
        rays: usize,
    },
}

/// Which family a grid line belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GridFamily {
    /// `Re z` constant.
    Vertical,
    /// `Im z` constant.
    Horizontal,
    /// `|z − c|` constant.
    Circle,
    /// `arg(z − c)` constant.
    Ray,
}

/// One line of a grid, sampled.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GridLine {
    pub family: GridFamily,
    /// Position within the family, in `[0, 1]` (for colour ramps).
    pub t: f64,
    pub points: Vec<Complex64>,
}

/// The lines of a grid, each sampled at `samples` points (v1's `gridLines`).
pub fn grid_lines(spec: &GridSpec, samples: usize) -> Vec<GridLine> {
    let m = samples.max(2);
    let lin = |a: f64, b: f64, j: usize| a + (b - a) * j as f64 / (m - 1) as f64;
    let mut out = Vec::new();
    match *spec {
        GridSpec::Cartesian {
            centre: c,
            half_width: h,
            lines,
        } => {
            if !(h > 0.0 && h.is_finite() && finite(c)) {
                return out;
            }
            let n = lines.clamp(1, 10_000);
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let x = c.re - h + 2.0 * h * t;
                let y = c.im - h + 2.0 * h * t;
                out.push(GridLine {
                    family: GridFamily::Vertical,
                    t,
                    points: (0..m)
                        .map(|j| C::new(x, lin(c.im - h, c.im + h, j)))
                        .collect(),
                });
                out.push(GridLine {
                    family: GridFamily::Horizontal,
                    t,
                    points: (0..m)
                        .map(|j| C::new(lin(c.re - h, c.re + h, j), y))
                        .collect(),
                });
            }
        }
        GridSpec::Polar {
            centre: c,
            r_inner,
            r_outer,
            circles,
            rays,
        } => {
            if !(r_outer > 0.0 && r_outer.is_finite() && r_inner.is_finite() && finite(c)) {
                return out;
            }
            let r0 = r_inner.clamp(0.0, 0.98 * r_outer);
            let n = circles.clamp(1, 10_000);
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let r = r0 + (r_outer - r0) * t;
                if r < 1e-9 {
                    continue;
                }
                out.push(GridLine {
                    family: GridFamily::Circle,
                    t,
                    points: (0..m)
                        .map(|j| c + C::from_polar(r, lin(0.0, TAU, j)))
                        .collect(),
                });
            }
            let rs = r0.max(r_outer * 1e-3);
            for k in 0..rays.min(10_000) {
                let a = TAU * k as f64 / rays as f64;
                out.push(GridLine {
                    family: GridFamily::Ray,
                    t: k as f64 / rays as f64,
                    points: (0..m)
                        .map(|j| c + C::from_polar(lin(rs, r_outer, j), a))
                        .collect(),
                });
            }
        }
    }
    out
}

/// The image `f(path)` split into continuous pieces: breaks where `f` is not finite or
/// `|f| > 1e15`, and — if `max_jump` is given — where consecutive images are farther apart
/// than `max_jump` even after subdividing the edge (a branch cut or pole crossing). Edges whose
/// image merely moves fast get extra points instead.
pub fn map_polyline<F>(f: F, path: &[C], max_jump: Option<f64>) -> Vec<Vec<C>>
where
    F: Fn(C) -> C,
{
    let ok = |w: C| finite(w) && w.norm() <= 1e15;
    let jump = max_jump.filter(|j| *j > 0.0 && j.is_finite());
    let mut pieces: Vec<Vec<C>> = Vec::new();
    let mut cur: Vec<C> = Vec::new();
    let mut prev: Option<(C, C)> = None;
    for &z in path {
        let w = f(z);
        if !ok(w) || !finite(z) {
            if cur.len() > 1 {
                pieces.push(std::mem::take(&mut cur));
            }
            cur.clear();
            prev = None;
            continue;
        }
        if let (Some((zp, wp)), Some(j)) = (prev, jump)
            && (w - wp).norm() > j
        {
            let mut fill = Vec::new();
            if bridge(&f, zp, z, wp, w, j, 0, &mut fill) {
                cur.extend(fill);
            } else {
                if cur.len() > 1 {
                    pieces.push(std::mem::take(&mut cur));
                }
                cur.clear();
            }
        }
        cur.push(w);
        prev = Some((z, w));
    }
    if cur.len() > 1 {
        pieces.push(cur);
    }
    pieces
}

/// Try to connect `wa = f(za)` to `wb = f(zb)` with intermediate images, each step below
/// `jump`; false if a discontinuity persists down to depth 12.
#[allow(clippy::too_many_arguments)]
fn bridge<F: Fn(C) -> C>(
    f: &F,
    za: C,
    zb: C,
    wa: C,
    wb: C,
    jump: f64,
    depth: u32,
    out: &mut Vec<C>,
) -> bool {
    if (wb - wa).norm() <= jump {
        return true;
    }
    if depth >= 12 {
        return false;
    }
    let zm = 0.5 * (za + zb);
    let wm = f(zm);
    if !(finite(wm) && wm.norm() <= 1e15) {
        return false;
    }
    let mark = out.len();
    if bridge(f, za, zm, wa, wm, jump, depth + 1, out) {
        out.push(wm);
        if bridge(f, zm, zb, wm, wb, jump, depth + 1, out) {
            return true;
        }
    }
    out.truncate(mark);
    false
}

/// The image of one grid line under `f`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MappedLine {
    pub family: GridFamily,
    pub t: f64,
    pub pieces: Vec<Vec<Complex64>>,
}

/// Images of the lines of `spec` under `f` (see [`map_polyline`] for `max_jump`).
pub fn conformal_grid<F>(
    f: F,
    spec: &GridSpec,
    samples: usize,
    max_jump: Option<f64>,
) -> Vec<MappedLine>
where
    F: Fn(C) -> C,
{
    grid_lines(spec, samples)
        .into_iter()
        .map(|l| MappedLine {
            family: l.family,
            t: l.t,
            pieces: map_polyline(&f, &l.points, max_jump),
        })
        .collect()
}

/// A bounding rectangle for a cloud of image points that ignores outliers: the
/// `[quantile, 1 − quantile]` range in each coordinate, padded by `pad` (v1's `fitW` uses
/// 0.03 and 1.25). `None` with fewer than four finite points.
pub fn robust_bounds(points: &[C], quantile: f64, pad: f64) -> Option<Rect> {
    let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = points
        .iter()
        .filter(|w| finite(**w))
        .map(|w| (w.re, w.im))
        .unzip();
    if xs.len() < 4 {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    ys.sort_by(f64::total_cmp);
    let q = quantile.clamp(0.0, 0.5);
    let pick =
        |v: &[f64], t: f64| v[((t * (v.len() - 1) as f64).round() as usize).min(v.len() - 1)];
    let (x0, x1, y0, y1) = (
        pick(&xs, q),
        pick(&xs, 1.0 - q),
        pick(&ys, q),
        pick(&ys, 1.0 - q),
    );
    let (cx, cy) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
    let p = if pad > 0.0 { pad } else { 1.0 };
    let hw = (0.5 * (x1 - x0) * p).max(1e-9);
    let hh = (0.5 * (y1 - y0) * p).max(1e-9);
    Some(Rect::new(cx - hw, cx + hw, cy - hh, cy + hh))
}

/// How `f` acts near a point (v1's probe): `f(z) ≈ f(z₀) + f'(z₀)(z − z₀)`, a rotation by
/// `arg f'` and scaling by `|f'|`, conformal where `f' ≠ 0`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LocalMap {
    pub z: Complex64,
    pub value: Complex64,
    pub derivative: Complex64,
    /// `|f'(z₀)|`.
    pub scale: f64,
    /// `arg f'(z₀)` in radians.
    pub rotation: f64,
    /// Whether angles are preserved (`f'(z₀) ≠ 0`, finite).
    pub conformal: bool,
}

/// The local linearisation of `f` at `z`.
pub fn local_map<F>(f: F, z: C) -> LocalMap
where
    F: Fn(C) -> C,
{
    let value = f(z);
    let d = derivative(&f, z);
    let scale = d.norm();
    LocalMap {
        z,
        value,
        derivative: d,
        scale,
        rotation: d.arg(),
        conformal: scale > 1e-9 && scale.is_finite(),
    }
}

/// Short horizontal and vertical segments through `z` (half-length `half`, `n` points each)
/// whose images show the local action of `f` (v1's probe arms).
pub fn probe_arms(z: C, half: f64, n: usize) -> [Vec<C>; 2] {
    let n = n.max(2);
    let s = |j: usize| -half + 2.0 * half * j as f64 / (n - 1) as f64;
    [
        (0..n).map(|j| z + s(j)).collect(),
        (0..n).map(|j| z + I * s(j)).collect(),
    ]
}

/// The drawing tool's eraser: remove points within `radius` of `z` from the curves, splitting
/// them where points were removed and dropping pieces with fewer than two points. `None` if
/// nothing was within reach.
pub fn erase_near(curves: &[Vec<C>], z: C, radius: f64) -> Option<Vec<Vec<C>>> {
    let mut hit = false;
    let mut out = Vec::new();
    for curve in curves {
        let mut seg = Vec::new();
        for &q in curve {
            if (q - z).norm() < radius {
                hit = true;
                if seg.len() > 1 {
                    out.push(std::mem::take(&mut seg));
                }
                seg.clear();
            } else {
                seg.push(q);
            }
        }
        if seg.len() > 1 {
            out.push(seg);
        }
    }
    hit.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: C, b: C, tol: f64) -> bool {
        (a - b).norm() < tol
    }

    #[test]
    fn winding_of_unit_circle() {
        let circle = circle_points(C::new(0.0, 0.0), 1.0, 100);
        assert_eq!(winding_number(&circle, C::new(0.0, 0.0)), Some(1));
        assert_eq!(winding_number(&circle, C::new(2.0, 0.0)), Some(0));
        let rev: Vec<C> = circle.iter().rev().copied().collect();
        assert_eq!(winding_number(&rev, C::new(0.1, 0.2)), Some(-1));
        assert_eq!(winding_number(&circle, circle[3]), None);
        assert_eq!(winding_number(&circle[..1], C::new(0.0, 0.0)), None);
        // twice round
        let twice: Vec<C> = circle.iter().chain(&circle).copied().collect();
        assert_eq!(winding_number(&twice, C::new(0.0, 0.0)), Some(2));
    }

    #[test]
    fn integral_of_one_over_z() {
        let want = C::new(0.0, TAU);
        let v = integrate_circle(|z| 1.0 / z, C::new(0.0, 0.0), 1.0, 64).unwrap();
        assert!(close(v, want, 1e-12), "{v}");
        // along a square polyline, adaptively
        let sq = [
            C::new(1.0, -1.0),
            C::new(1.0, 1.0),
            C::new(-1.0, 1.0),
            C::new(-1.0, -1.0),
        ];
        let v = integrate_polyline(|z| 1.0 / z, &sq, true, 1e-12).unwrap();
        assert!(close(v, want, 1e-10), "{v}");
        // and around a point outside: 0
        let v = integrate_circle(|z| 1.0 / z, C::new(3.0, 0.0), 1.0, 64).unwrap();
        assert!(v.norm() < 1e-12);
    }

    #[test]
    fn path_integral_of_polynomial() {
        let end = C::new(1.0, 1.0);
        let v = integrate_polyline(|z| z * z, &[C::new(0.0, 0.0), end], false, 1e-12).unwrap();
        assert!(close(v, end * end * end / 3.0, 1e-14));
        let semicircle = integrate_path(
            |z| z.conj(),
            |t| C::from_polar(1.0, t),
            |t| I * C::from_polar(1.0, t),
            0.0,
            PI,
            1e-12,
        )
        .unwrap();
        assert!(close(semicircle, C::new(0.0, PI), 1e-12));
        assert!(matches!(
            integrate_polyline(
                |z| 1.0 / z,
                &[C::new(-1.0, 0.0), C::new(1.0, 0.0)],
                false,
                1e-10
            ),
            Err(ContourError::Singular { .. }) | Err(ContourError::NoConvergence { .. })
        ));
    }

    #[test]
    fn residue_of_lorentzian() {
        let f = |z: C| 1.0 / (z * z + 1.0);
        let r = residue(f, I, 0.5, 256).unwrap();
        assert!(close(r, C::new(0.0, -0.5), 1e-12), "{r}");
    }

    #[test]
    fn roots_of_unity() {
        let s = zeros_and_poles(
            |z| z * z * z - 1.0,
            &Rect::centred(0.0, 0.0, 1.5),
            &Default::default(),
        );
        assert_eq!(s.len(), 3, "{s:?}");
        for k in 0..3 {
            let root = C::from_polar(1.0, TAU * k as f64 / 3.0);
            let hit = s.iter().find(|x| close(x.z, root, 1e-9)).expect("root");
            assert_eq!((hit.kind, hit.order), (SingularityKind::Zero, 1));
        }
    }

    #[test]
    fn simple_poles() {
        let f = |z: C| 1.0 / (z * (z - 1.0));
        let s = zeros_and_poles(f, &Rect::new(-1.3, 2.1, -1.2, 1.1), &Default::default());
        assert_eq!(s.len(), 2, "{s:?}");
        for (p, res) in [(0.0, -1.0), (1.0, 1.0)] {
            let hit = s
                .iter()
                .find(|x| close(x.z, C::new(p, 0.0), 1e-8))
                .expect("pole");
            assert_eq!((hit.kind, hit.order), (SingularityKind::Pole, 1));
            assert!(close(hit.residue.unwrap(), C::new(res, 0.0), 1e-10));
        }
    }

    #[test]
    fn argument_principle() {
        let f = |z: C| z * z * (z - 0.5) / (z + 0.3);
        assert_eq!(winding_around_circle(f, C::new(0.0, 0.0), 1.0), Ok(2));
        let s = zeros_and_poles(f, &Rect::centred(0.0, 0.0, 1.5), &Default::default());
        let zero2 = s.iter().find(|x| x.z.norm() < 1e-6).expect("double zero");
        assert_eq!((zero2.kind, zero2.order), (SingularityKind::Zero, 2));
        let pole = s
            .iter()
            .find(|x| x.kind == SingularityKind::Pole)
            .expect("pole");
        assert!(close(pole.z, C::new(-0.3, 0.0), 1e-9) && pole.order == 1);
        // Res at -0.3 of z²(z−0.5)/(z+0.3) = 0.09 · (−0.8)
        assert!(close(pole.residue.unwrap(), C::new(-0.072, 0.0), 1e-10));
        let gamma = circle_points(C::new(0.0, 0.0), 1.0, 400);
        let a = analyse_loop(f, &gamma, &s, 1e-10).unwrap();
        assert_eq!(
            (a.zeros_inside, a.poles_inside, a.winding_of_image),
            (3, 1, 2)
        );
        assert!(
            close(a.integral, a.residue_sum, 1e-8),
            "{} vs {}",
            a.integral,
            a.residue_sum
        );
        // through a pole: error
        let through = winding_around_circle(|z: C| 1.0 / (z - 1.0), C::new(0.0, 0.0), 1.0);
        assert!(matches!(through, Err(ContourError::Singular { .. })));
    }

    #[test]
    fn higher_order_pole_and_removable_singularity() {
        let f = |z: C| z.exp() / (z * z * z);
        let s = zeros_and_poles(f, &Rect::centred(0.0, 0.0, 1.0), &Default::default());
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].kind, s[0].order), (SingularityKind::Pole, 3));
        assert!(close(s[0].residue.unwrap(), C::new(0.5, 0.0), 1e-10));
        // sin z / z: no zero or pole at 0
        let s = zeros_and_poles(
            |z: C| z.sin() / z,
            &Rect::centred(0.0, 0.0, 2.0),
            &Default::default(),
        );
        assert!(s.is_empty(), "{s:?}");
    }

    #[test]
    fn conformal_grid_images() {
        let spec = GridSpec::Cartesian {
            centre: C::new(0.0, 0.0),
            half_width: 1.0,
            lines: 4,
        };
        let lines = conformal_grid(|z| z * z, &spec, 50, Some(0.5));
        assert_eq!(lines.len(), 10);
        // Im z = 1 maps to the parabola u = v²/4 − 1
        let top = lines
            .iter()
            .find(|l| l.family == GridFamily::Horizontal && l.t == 1.0)
            .unwrap();
        assert_eq!(top.pieces.len(), 1);
        assert!(
            top.pieces[0]
                .iter()
                .all(|w| (w.re - (w.im * w.im / 4.0 - 1.0)).abs() < 1e-12)
        );
        // log across its branch cut splits the circle's image in two
        let polar = GridSpec::Polar {
            centre: C::new(0.0, 0.0),
            r_inner: 0.0,
            r_outer: 1.0,
            circles: 2,
            rays: 8,
        };
        let lines = conformal_grid(|z: C| z.ln(), &polar, 100, Some(0.5));
        let circle = lines
            .iter()
            .find(|l| l.family == GridFamily::Circle && l.t == 1.0)
            .unwrap();
        assert_eq!(
            circle.pieces.len(),
            2,
            "split where the circle crosses the cut at -1"
        );
        let away = map_polyline(
            |z: C| z.ln(),
            &circle_points(C::new(2.0, 0.0), 1.0, 100),
            Some(0.5),
        );
        assert_eq!(away.len(), 1);
        assert_eq!(
            lines.iter().filter(|l| l.family == GridFamily::Ray).count(),
            8
        );
        // a fast but continuous map gets bridged, not split
        let fast = map_polyline(
            |z| 40.0 * z,
            &[C::new(0.0, 0.0), C::new(0.1, 0.0)],
            Some(0.5),
        );
        assert_eq!(fast.len(), 1);
        assert!(fast[0].len() > 8);
    }

    #[test]
    fn probe_and_helpers() {
        let m = local_map(|z| z * z, C::new(1.0, 1.0));
        assert!(close(m.derivative, C::new(2.0, 2.0), 1e-8));
        assert!((m.rotation - PI / 4.0).abs() < 1e-8 && m.conformal);
        assert!(!local_map(|z| z * z, C::new(0.0, 0.0)).conformal);
        let pts = resample_closed(
            &[
                C::new(0.0, 0.0),
                C::new(1.0, 0.0),
                C::new(1.0, 1.0),
                C::new(0.0, 1.0),
            ],
            8,
        );
        assert_eq!(pts.len(), 8);
        assert!(close(pts[1], C::new(0.5, 0.0), 1e-12) && close(pts[5], C::new(0.5, 1.0), 1e-12));
        let er = erase_near(std::slice::from_ref(&pts), C::new(1.0, 0.5), 0.3).unwrap();
        assert_eq!(er.len(), 2);
        assert!(erase_near(&[pts], C::new(9.0, 9.0), 0.3).is_none());
        let b = robust_bounds(&circle_points(C::new(2.0, 0.0), 1.0, 200), 0.0, 1.0).unwrap();
        assert!((b.x_min - 1.0).abs() < 1e-9 && (b.x_max - 3.0).abs() < 1e-9);
        let [h, v] = probe_arms(C::new(0.0, 0.0), 1.0, 3);
        assert_eq!((h[2], v[0]), (C::new(1.0, 0.0), C::new(0.0, -1.0)));
        let g = ComplexGrid::sample(|z| z, &Rect::new(0.0, 1.0, 0.0, 1.0), 3, 3);
        assert_eq!(g.get(2, 1), Some(C::new(1.0, 0.5)));
        assert!(
            ComplexGrid::sample(|z| z, &Rect::new(0.0, 1.0, 0.0, 1.0), 1, 3)
                .values
                .is_empty()
        );
    }
}

#[cfg(test)]
mod tie_tests {
    use super::*;

    #[test]
    fn symmetric_poles_between_grid_lines_are_found() {
        // Poles at ±i fall exactly midway between rows of the default grid on [-3, 3]².
        let f = |z: C| (z * z - 1.0) / (z * z + 1.0);
        let s = zeros_and_poles(
            f,
            &Rect::new(-3.0, 3.0, -3.0, 3.0),
            &SingularityOptions::default(),
        );
        let poles = s.iter().filter(|x| x.kind == SingularityKind::Pole).count();
        let zeros = s.iter().filter(|x| x.kind == SingularityKind::Zero).count();
        assert_eq!((zeros, poles), (2, 2), "{s:?}");
    }
}
