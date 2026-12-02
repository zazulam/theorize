//! 2 × 2 and 3 × 3 matrices as maps of the plane and of space: everything v1 `linalg.js`
//! computed for its views, returned as plain data instead of drawn.
//!
//! Matrices are row-major arrays ([`M2`], [`M3`]). The analysis functions
//! ([`analyze2`], [`analyze3`]) give invariants, eigen-structure (eigenlines, invariant
//! planes, complex pairs), singular axes, classification with v1's English description,
//! inverse/kernel, and polar and rotation-scale-shear decompositions. The sampling helpers
//! give the image of the unit circle/square/cube/sphere, of the integer grid, clipped
//! eigenlines, the invariant ellipse and orbit for complex eigenvalues, the probe-vector
//! readout, and the interpolations v1 animated (`(1 − t)I + tA` and the three-step SVD).

use core::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use super::Result;
use super::calculus::Rect;
use super::dense::Matrix;

/// Row-major 2 × 2 matrix `[a, b, c, d]` = `[[a, b], [c, d]]`.
pub type M2 = [f64; 4];
/// Row-major 3 × 3 matrix.
pub type M3 = [f64; 9];
pub type V2 = [f64; 2];
pub type V3 = [f64; 3];
/// A line segment.
pub type Segment = [V2; 2];

// ---------- small helpers (pure) ----------

fn amax(a: &[f64]) -> f64 {
    a.iter().fold(0.0, |m, x| m.max(x.abs()))
}
fn len2(v: V2) -> f64 {
    v[0].hypot(v[1])
}
fn len3(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn unit2(v: V2) -> V2 {
    let n = len2(v);
    if n > 0.0 { [v[0] / n, v[1] / n] } else { v }
}
fn unit3(v: V3) -> V3 {
    let n = len3(v);
    if n > 0.0 {
        [v[0] / n, v[1] / n, v[2] / n]
    } else {
        v
    }
}
fn wrap_pi(a: f64) -> f64 {
    a - TAU * (a / TAU).round()
}
fn ease(s: f64) -> f64 {
    s * s * (3.0 - 2.0 * s)
}
fn close(x: &[f64], y: &[f64], t: f64) -> bool {
    x.iter().zip(y).all(|(a, b)| (a - b).abs() <= t)
}
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Rotation by `th` radians.
pub fn rot2(th: f64) -> M2 {
    let (s, c) = th.sin_cos();
    [c, -s, s, c]
}
/// `A·B`.
pub fn mul2(a: &M2, b: &M2) -> M2 {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
    ]
}
/// `A·v`.
pub fn apply2(a: &M2, v: V2) -> V2 {
    [a[0] * v[0] + a[1] * v[1], a[2] * v[0] + a[3] * v[1]]
}
pub fn det2(a: &M2) -> f64 {
    a[0] * a[3] - a[1] * a[2]
}
/// Inverse, or `None` when `|det| ≤ 10⁻¹⁰·max|aᵢⱼ|²`.
pub fn inv2(a: &M2) -> Option<M2> {
    let d = det2(a);
    let n = amax(a);
    (d.abs() > 1e-10 * n * n && n > 0.0).then(|| [a[3] / d, -a[1] / d, -a[2] / d, a[0] / d])
}
/// `A·v`.
pub fn apply3(a: &M3, v: V3) -> V3 {
    [
        a[0] * v[0] + a[1] * v[1] + a[2] * v[2],
        a[3] * v[0] + a[4] * v[1] + a[5] * v[2],
        a[6] * v[0] + a[7] * v[1] + a[8] * v[2],
    ]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn rows3(a: &M3) -> [V3; 3] {
    [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]]
}
pub fn det3(a: &M3) -> f64 {
    dot3(
        [a[0], a[1], a[2]],
        cross([a[3], a[4], a[5]], [a[6], a[7], a[8]]),
    )
}
fn tr3(a: &M3) -> M3 {
    [a[0], a[3], a[6], a[1], a[4], a[7], a[2], a[5], a[8]]
}
/// `A·B`.
pub fn mul3(a: &M3, b: &M3) -> M3 {
    core::array::from_fn(|k| {
        let (i, j) = (k / 3, k % 3);
        a[3 * i] * b[j] + a[3 * i + 1] * b[3 + j] + a[3 * i + 2] * b[6 + j]
    })
}
const I3: M3 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
/// Inverse, or `None` when singular to working precision.
pub fn inv3(a: &M3) -> Option<M3> {
    let n = amax(a);
    let d = det3(a);
    if !(n > 0.0 && d.abs() > 1e-12 * n * n * n) {
        return None;
    }
    let r = rows3(a);
    let (c0, c1, c2) = (cross(r[1], r[2]), cross(r[2], r[0]), cross(r[0], r[1]));
    Some([
        c0[0] / d,
        c1[0] / d,
        c2[0] / d,
        c0[1] / d,
        c1[1] / d,
        c2[1] / d,
        c0[2] / d,
        c1[2] / d,
        c2[2] / d,
    ])
}
/// Largest of the row cross products (a normal to the row space when the rank is 2).
fn best_cross(r: &[V3; 3]) -> V3 {
    let mut best = [0.0; 3];
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let c = cross(r[i], r[j]);
        if len3(c) > len3(best) {
            best = c;
        }
    }
    best
}
fn longest_row(r: &[V3; 3]) -> V3 {
    r.iter()
        .fold([0.0; 3], |m, &x| if len3(x) > len3(m) { x } else { m })
}
fn rank3_tol(b: &M3, n: f64, tol: f64) -> usize {
    if det3(b).abs() > tol * n * n * n {
        3
    } else if len3(best_cross(&rows3(b))) > tol * n * n {
        2
    } else if amax(b) > tol * n {
        1
    } else {
        0
    }
}

/// Short decimal formatting for descriptions (≤ 4 decimals, Unicode minus).
pub fn fmt_num(x: f64) -> String {
    if !x.is_finite() {
        return format!("{x}");
    }
    if x.abs() < 5e-5 {
        return "0".into();
    }
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.replace('-', "−")
}
fn fmt_deg(r: f64) -> String {
    format!("{}°", fmt_num(r * 180.0 / PI))
}
fn fmt_vec(v: &[f64]) -> String {
    format!(
        "({})",
        v.iter().map(|&x| fmt_num(x)).collect::<Vec<_>>().join(", ")
    )
}

// ============================ 2 × 2 ============================

/// Eigen-structure of a real 2 × 2 matrix.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Eig2 {
    /// Two distinct real eigenvalues (descending) with unit eigenvectors (`None` for a
    /// numerically zero row pair).
    Real {
        values: [f64; 2],
        vectors: [Option<V2>; 2],
    },
    /// A double eigenvalue with a single eigenline (a Jordan block).
    Defective { value: f64, vector: V2 },
    /// `A = λI`: every vector is an eigenvector.
    Scalar { value: f64 },
    /// `λ = re ± i·im = r·e^{±iθ}`; `p + i·q` is an eigenvector for `re + i·im`, so in the
    /// basis `(p, q)` the map is `r` times a rotation by θ. `sense` is the turning sense in
    /// the plane (`+1` anticlockwise, `−1` clockwise).
    Complex {
        re: f64,
        im: f64,
        r: f64,
        theta: f64,
        p: V2,
        q: V2,
        sense: f64,
    },
}

/// Eigen-decomposition of a real 2 × 2 matrix (port of v1 `eig2`).
pub fn eig2(a: &M2) -> Eig2 {
    let [a0, b, c, d] = *a;
    let n = amax(a).max(1e-300);
    let h = (a0 + d) / 2.0;
    let dd = det2(a);
    let disc = h * h - dd;
    let tol = 1e-10 * n * n;
    let nullv = |l: f64| -> Option<V2> {
        let (r1, r2) = ([a0 - l, b], [c, d - l]);
        let r = if len2(r1) >= len2(r2) { r1 } else { r2 };
        (len2(r) >= 1e-9 * n).then(|| unit2([-r[1], r[0]]))
    };
    if disc < -tol {
        let be = (-disc).sqrt();
        let (p, q) = if b.abs() >= c.abs() {
            ([b, h - a0], [0.0, be])
        } else {
            ([h - d, c], [be, 0.0])
        };
        let sense = if c != 0.0 { sign(c) } else { -sign(b) };
        return Eig2::Complex {
            re: h,
            im: be,
            r: dd.sqrt(),
            theta: be.atan2(h),
            p,
            q,
            sense,
        };
    }
    if disc <= tol {
        return match nullv(h) {
            Some(v) => Eig2::Defective {
                value: h,
                vector: v,
            },
            None => Eig2::Scalar { value: h },
        };
    }
    let s = disc.sqrt();
    let l1 = if h >= 0.0 { h + s } else { h - s };
    let l2 = dd / l1;
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Eig2::Real {
        values: [hi, lo],
        vectors: [nullv(hi), nullv(lo)],
    }
}

/// SVD of a 2 × 2 matrix in angle form: `A = U Σ Vᵀ` with `Vᵀ = R(th)`,
/// `U = R(ph)·diag(1, ±1)` (`refl` when det < 0), `σ₁ ≥ σ₂ ≥ 0`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Svd2 {
    pub s1: f64,
    pub s2: f64,
    pub th: f64,
    pub ph: f64,
    pub refl: bool,
}

/// Port of v1 `svd2`.
pub fn svd2(a: &M2) -> Svd2 {
    let [a0, b, c, d] = *a;
    let (e, f, g, h) = ((a0 + d) / 2.0, (a0 - d) / 2.0, (c + b) / 2.0, (c - b) / 2.0);
    let (q, r) = (e.hypot(h), f.hypot(g));
    let (sx, sy) = (q + r, q - r);
    let (a1, a2) = (g.atan2(f), h.atan2(e));
    let (mut th, mut ph) = ((a2 - a1) / 2.0, (a2 + a1) / 2.0);
    // R(π) = −I commutes with everything, so shift both angles to keep |th| ≤ π/2
    if th > PI / 2.0 {
        th -= PI;
        ph -= PI;
    }
    if th < -PI / 2.0 {
        th += PI;
        ph += PI;
    }
    Svd2 {
        s1: sx,
        s2: sy.abs(),
        th,
        ph: wrap_pi(ph),
        refl: sy < -1e-12 * sx.max(1e-300),
    }
}

/// Right singular vectors `v₁, v₂`, left singular vectors `u₁, u₂` and `σ₁, σ₂`, with
/// `A vₖ = σₖ uₖ`. These are the axes of the ellipse that is the image of the unit circle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SingularAxes {
    pub v: [V2; 2],
    pub u: [V2; 2],
    pub sigma: [f64; 2],
}

pub fn singular_axes(a: &M2) -> SingularAxes {
    let sv = svd2(a);
    let (s, c) = sv.th.sin_cos();
    let v = [[c, -s], [s, c]];
    let (sp, cp) = sv.ph.sin_cos();
    let f = if sv.refl { -1.0 } else { 1.0 };
    let u = [[cp, sp], [-sp * f, cp * f]];
    SingularAxes {
        v,
        u,
        sigma: [sv.s1, sv.s2],
    }
}

/// The SVD animation of v1 at time `t ∈ [0, 1]`: thirds apply `Vᵀ`, then `Σ`, then `U`
/// (each eased), giving `I` at 0 and `A` at 1.
pub fn svd_animation(sv: &Svd2, t: f64) -> M2 {
    let tt = t.clamp(0.0, 1.0) * 3.0;
    let st = |k: f64| ease((tt - k).clamp(0.0, 1.0));
    let (s1, s2, s3) = (st(0.0), st(1.0), st(2.0));
    let vt = rot2(sv.th * s1);
    let sg = [1.0 + (sv.s1 - 1.0) * s2, 0.0, 0.0, 1.0 + (sv.s2 - 1.0) * s2];
    let u = if sv.refl {
        let f = (s3 * 2.0).clamp(0.0, 1.0);
        let r = (s3 * 2.0 - 1.0).clamp(0.0, 1.0);
        mul2(&rot2(sv.ph * r), &[1.0, 0.0, 0.0, 1.0 - 2.0 * f])
    } else {
        rot2(sv.ph * s3)
    };
    mul2(&u, &mul2(&sg, &vt))
}

/// `(1 − t)·I + t·A`.
pub fn lerp_identity2(a: &M2, t: f64) -> M2 {
    [
        1.0 + (a[0] - 1.0) * t,
        a[1] * t,
        a[2] * t,
        1.0 + (a[3] - 1.0) * t,
    ]
}

/// What kind of map a 2 × 2 matrix is (v1 `classify2`). Angles in radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Map2Kind {
    Zero,
    OrthogonalProjection,
    ObliqueProjection,
    /// `A² = 0`, `A ≠ 0`.
    Nilpotent,
    /// Rank 1, not a projection: collapse onto a line, then scale by `tr A`.
    RankOne {
        trace: f64,
    },
    Identity,
    HalfTurn,
    UniformScaling {
        factor: f64,
    },
    /// Scaling by `factor` combined with a half-turn.
    UniformScalingHalfTurn {
        factor: f64,
    },
    Rotation {
        angle: f64,
    },
    /// Reflection in the line at `line_angle` to the x-axis.
    Reflection {
        line_angle: f64,
    },
    RotationScaling {
        angle: f64,
        scale: f64,
    },
    ReflectionScaling {
        scale: f64,
    },
    /// `A² = I`, `A ≠ ±I`, not orthogonal.
    ObliqueReflection,
    /// `(A − I)² = 0`, `A ≠ I`.
    Shear,
    JordanBlock {
        eigenvalue: f64,
    },
    AxisScaling {
        sx: f64,
        sy: f64,
    },
    Symmetric {
        orientation_reversing: bool,
    },
    /// Complex eigenvalues of modulus 1: conjugate to a rotation.
    Elliptic {
        angle: f64,
    },
    /// Complex eigenvalues: conjugate to a rotation with scaling.
    Spiral {
        angle: f64,
        scale: f64,
    },
    TwoEigenlines {
        orientation_reversing: bool,
    },
}

impl Map2Kind {
    /// The sentence v1 displayed.
    pub fn describe(&self) -> String {
        let rev = |r: bool| if r { ", reversing orientation" } else { "" };
        match *self {
            Map2Kind::Zero => "Zero map: everything goes to 0".into(),
            Map2Kind::OrthogonalProjection => "Orthogonal projection onto a line".into(),
            Map2Kind::ObliqueProjection => "Oblique projection onto a line".into(),
            Map2Kind::Nilpotent => {
                "Nilpotent (A² = 0): the plane folds onto ker A, then to 0".into()
            }
            Map2Kind::RankOne { trace } => {
                format!(
                    "Rank 1: the plane collapses onto a line, which is then scaled by tr A = {}",
                    fmt_num(trace)
                )
            }
            Map2Kind::Identity => "Identity".into(),
            Map2Kind::HalfTurn => "Half-turn: rotation by 180°".into(),
            Map2Kind::UniformScaling { factor } => {
                format!("Uniform scaling by {}", fmt_num(factor))
            }
            Map2Kind::UniformScalingHalfTurn { factor } => {
                format!("Uniform scaling by {} with a half-turn", fmt_num(factor))
            }
            Map2Kind::Rotation { angle } => format!("Rotation by {}", fmt_deg(angle)),
            Map2Kind::Reflection { line_angle } => {
                format!(
                    "Reflection in the line at {} to the x-axis",
                    fmt_deg(line_angle)
                )
            }
            Map2Kind::RotationScaling { angle, scale } => {
                format!(
                    "Rotation by {} and scaling by {}",
                    fmt_deg(angle),
                    fmt_num(scale)
                )
            }
            Map2Kind::ReflectionScaling { scale } => {
                format!("Reflection, then scaling by {}", fmt_num(scale))
            }
            Map2Kind::ObliqueReflection => "Oblique reflection (A² = I, A ≠ ±I)".into(),
            Map2Kind::Shear => "Shear: A − I ≠ 0 but (A − I)² = 0".into(),
            Map2Kind::JordanBlock { eigenvalue } => format!(
                "Jordan block: scaling by {} combined with a shear; not diagonalizable",
                fmt_num(eigenvalue)
            ),
            Map2Kind::AxisScaling { sx, sy } => {
                format!(
                    "Scaling along the axes by {} and {}",
                    fmt_num(sx),
                    fmt_num(sy)
                )
            }
            Map2Kind::Symmetric {
                orientation_reversing,
            } => {
                format!(
                    "Symmetric: stretches along perpendicular eigenvectors{}",
                    rev(orientation_reversing)
                )
            }
            Map2Kind::Elliptic { angle } => {
                format!("Elliptic: conjugate to a rotation by {}", fmt_deg(angle))
            }
            Map2Kind::Spiral { angle, scale } => format!(
                "Spiral: conjugate to a rotation by {} with scaling by {}",
                fmt_deg(angle),
                fmt_num(scale)
            ),
            Map2Kind::TwoEigenlines {
                orientation_reversing,
            } => {
                format!(
                    "Stretches along two eigenlines{}",
                    rev(orientation_reversing)
                )
            }
        }
    }
}

/// Port of v1 `classify2`.
pub fn classify2(a: &M2, e: &Eig2) -> Map2Kind {
    let [a0, b, c, d] = *a;
    let n = amax(a);
    let dd = det2(a);
    if n < 1e-12 {
        return Map2Kind::Zero;
    }
    let tl = 1e-6 * (n * n).max(1.0);
    let ct = 1e-4 * n * n;
    let aa = mul2(a, a);
    let sym = (b - c).abs() <= 1e-9 * n;
    if dd.abs() <= 1e-10 * n * n {
        if close(&aa, a, tl) {
            return if sym {
                Map2Kind::OrthogonalProjection
            } else {
                Map2Kind::ObliqueProjection
            };
        }
        if close(&aa, &[0.0; 4], tl) {
            return Map2Kind::Nilpotent;
        }
        return Map2Kind::RankOne { trace: a0 + d };
    }
    let h = (a0 + d) / 2.0;
    if close(a, &[h, 0.0, 0.0, h], 1e-9 * n) {
        if (h - 1.0).abs() < 1e-9 {
            return Map2Kind::Identity;
        }
        if (h + 1.0).abs() < 1e-9 {
            return Map2Kind::HalfTurn;
        }
        return if h > 0.0 {
            Map2Kind::UniformScaling { factor: h }
        } else {
            Map2Kind::UniformScalingHalfTurn { factor: -h }
        };
    }
    let ata = [
        a0 * a0 + c * c,
        a0 * b + c * d,
        a0 * b + c * d,
        b * b + d * d,
    ];
    if close(&ata, &[1.0, 0.0, 0.0, 1.0], ct) {
        return if dd > 0.0 {
            Map2Kind::Rotation { angle: c.atan2(a0) }
        } else {
            Map2Kind::Reflection {
                line_angle: c.atan2(a0) / 2.0,
            }
        };
    }
    let k = (ata[0] + ata[3]) / 2.0;
    if (ata[0] - ata[3]).abs() <= ct && ata[1].abs() <= ct {
        return if dd > 0.0 {
            Map2Kind::RotationScaling {
                angle: c.atan2(a0),
                scale: k.sqrt(),
            }
        } else {
            Map2Kind::ReflectionScaling { scale: k.sqrt() }
        };
    }
    if close(&aa, &[1.0, 0.0, 0.0, 1.0], tl) {
        return Map2Kind::ObliqueReflection;
    }
    if let Eig2::Defective { value, .. } = *e {
        return if (value - 1.0).abs() < 1e-9 {
            Map2Kind::Shear
        } else {
            Map2Kind::JordanBlock { eigenvalue: value }
        };
    }
    if sym {
        return if b.abs() <= 1e-9 * n {
            Map2Kind::AxisScaling { sx: a0, sy: d }
        } else {
            Map2Kind::Symmetric {
                orientation_reversing: dd < 0.0,
            }
        };
    }
    if let Eig2::Complex { theta, r, .. } = *e {
        return if (dd - 1.0).abs() <= ct {
            Map2Kind::Elliptic { angle: theta }
        } else {
            Map2Kind::Spiral {
                angle: theta,
                scale: r,
            }
        };
    }
    Map2Kind::TwoEigenlines {
        orientation_reversing: dd < 0.0,
    }
}

/// Polar decomposition `A = R·S` of a 2 × 2 matrix: `R` orthogonal (`angle` of its first
/// column; `reflection` when det R = −1), `S` symmetric positive semidefinite.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polar2 {
    pub rotation: M2,
    pub stretch: M2,
    pub angle: f64,
    pub reflection: bool,
}

/// `A = R(angle)·diag(1, ±1)·diag(sx, sy)·[[1, shear], [0, 1]]` (Gram–Schmidt on the
/// columns). Undefined when the first column is zero.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RotationScaleShear {
    pub angle: f64,
    pub reflection: bool,
    pub scale: [f64; 2],
    pub shear: f64,
}

impl RotationScaleShear {
    /// Recompose the matrix.
    pub fn matrix(&self) -> M2 {
        let f = if self.reflection { -1.0 } else { 1.0 };
        let q = mul2(&rot2(self.angle), &[1.0, 0.0, 0.0, f]);
        mul2(
            &q,
            &[
                self.scale[0],
                self.scale[0] * self.shear,
                0.0,
                self.scale[1],
            ],
        )
    }
}

/// Rotation-scale-shear factorisation, or `None` if the first column is zero.
pub fn rotation_scale_shear(a: &M2) -> Option<RotationScaleShear> {
    let c1 = [a[0], a[2]];
    let c2 = [a[1], a[3]];
    let sx = len2(c1);
    if !(sx > 1e-300) || !sx.is_finite() {
        return None;
    }
    let e1 = [c1[0] / sx, c1[1] / sx];
    let e2 = [-e1[1], e1[0]];
    let r12 = e1[0] * c2[0] + e1[1] * c2[1];
    let r22 = e2[0] * c2[0] + e2[1] * c2[1];
    Some(RotationScaleShear {
        angle: e1[1].atan2(e1[0]),
        reflection: r22 < 0.0,
        scale: [sx, r22.abs()],
        shear: r12 / sx,
    })
}

/// Polar decomposition of a 2 × 2 matrix.
pub fn polar2(a: &M2) -> Result<Polar2> {
    let p = Matrix::new(2, 2, a.to_vec())?.polar()?;
    let r: M2 = core::array::from_fn(|k| p.unitary.data()[k]);
    let s: M2 = core::array::from_fn(|k| p.positive.data()[k]);
    Ok(Polar2 {
        rotation: r,
        stretch: s,
        angle: r[2].atan2(r[0]),
        reflection: det2(&r) < 0.0,
    })
}

/// Full analysis of a 2 × 2 map (v1's three inspector panels).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map2Analysis {
    pub matrix: M2,
    pub det: f64,
    pub trace: f64,
    pub rank: usize,
    /// `det(λI − A)` ascending: `[det A, −tr A, 1]`.
    pub char_poly: [f64; 3],
    pub eigen: Eig2,
    pub svd: Svd2,
    pub singular_axes: SingularAxes,
    /// `σ₁/σ₂` (`∞` when singular).
    pub condition: f64,
    pub kind: Map2Kind,
    pub description: String,
    pub inverse: Option<M2>,
    /// For rank 1: unit vectors spanning `ker A` and `im A`.
    pub kernel: Option<V2>,
    pub image: Option<V2>,
    pub polar: Polar2,
    pub rotation_scale_shear: Option<RotationScaleShear>,
}

/// Analyse a 2 × 2 matrix.
pub fn analyze2(a: &M2) -> Result<Map2Analysis> {
    if a.iter().any(|x| !x.is_finite()) {
        return Err(super::LinalgError::NonFinite);
    }
    let n = amax(a);
    let det = det2(a);
    let trace = a[0] + a[3];
    let rank = if n < 1e-12 {
        0
    } else if det.abs() <= 1e-10 * n * n {
        1
    } else {
        2
    };
    let eigen = eig2(a);
    let svd = svd2(a);
    let (kernel, image) = if rank == 1 {
        let (r0, r1) = ([a[0], a[1]], [a[2], a[3]]);
        let r = if len2(r0) >= len2(r1) { r0 } else { r1 };
        let (c0, c1) = ([a[0], a[2]], [a[1], a[3]]);
        let col = if len2(c0) >= len2(c1) { c0 } else { c1 };
        (Some(unit2([-r[1], r[0]])), Some(unit2(col)))
    } else {
        (None, None)
    };
    let kind = classify2(a, &eigen);
    Ok(Map2Analysis {
        matrix: *a,
        det,
        trace,
        rank,
        char_poly: [det, -trace, 1.0],
        eigen,
        svd,
        singular_axes: singular_axes(a),
        condition: if svd.s2 > 1e-12 * svd.s1.max(1e-300) {
            svd.s1 / svd.s2
        } else {
            f64::INFINITY
        },
        description: kind.describe(),
        kind,
        inverse: if rank == 2 { inv2(a) } else { None },
        kernel,
        image,
        polar: polar2(a)?,
        rotation_scale_shear: rotation_scale_shear(a),
    })
}

/// `n` points of the image of the unit circle (an ellipse with semi-axes σ₁, σ₂).
pub fn unit_circle_image(a: &M2, n: usize) -> Vec<V2> {
    (0..n)
        .map(|k| {
            let (s, c) = (TAU * k as f64 / n as f64).sin_cos();
            apply2(a, [c, s])
        })
        .collect()
}

/// Image of the unit square: `0, Ae₁, Ae₁ + Ae₂, Ae₂`. Its signed area is `det A`.
pub fn unit_square_image(a: &M2) -> [V2; 4] {
    let (a1, a2) = ([a[0], a[2]], [a[1], a[3]]);
    [[0.0, 0.0], a1, [a1[0] + a2[0], a1[1] + a2[1]], a2]
}

/// Parameter interval `[t0, t1]` of the line `o + t·d` inside `r`, if any.
pub fn clip_line(o: V2, d: V2, r: &Rect) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for (k, (lo, hi)) in [(r.x0, r.x1), (r.y0, r.y1)].into_iter().enumerate() {
        if d[k].abs() < 1e-300 {
            if o[k] < lo || o[k] > hi {
                return None;
            }
            continue;
        }
        let (p, q) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
        t0 = t0.max(p.min(q));
        t1 = t1.min(p.max(q));
    }
    (t0 < t1).then_some((t0, t1))
}

fn clipped(o: V2, d: V2, r: &Rect) -> Option<Segment> {
    clip_line(o, d, r).map(|(t0, t1)| {
        [
            [o[0] + t0 * d[0], o[1] + t0 * d[1]],
            [o[0] + t1 * d[0], o[1] + t1 * d[1]],
        ]
    })
}

/// Image of the integer grid, clipped to a window (v1 `drawLattice`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridImage {
    /// Images of the vertical lines `x = k` (`k ≠ 0`): through `k·Ae₁` along `Ae₂`.
    pub vertical: Vec<Segment>,
    /// Images of the horizontal lines `y = k` (`k ≠ 0`): through `k·Ae₂` along `Ae₁`.
    pub horizontal: Vec<Segment>,
    /// Image of the y-axis (along `Ae₂`) and of the x-axis (along `Ae₁`).
    pub y_axis: Option<Segment>,
    pub x_axis: Option<Segment>,
    /// Only every `stride`-th line is included, to keep at most ~140 per family.
    pub stride: [i64; 2],
}

pub fn grid_image(a: &M2, window: &Rect) -> GridImage {
    let (a1, a2) = ([a[0], a[2]], [a[1], a[3]]);
    let d = det2(a);
    let n = amax(a).max(1e-12);
    let (mut kx, mut ky) = ([-40.0f64, 40.0], [-40.0f64, 40.0]);
    if d.abs() > 1e-6 * n * n
        && let Some(mi) = inv2(a)
    {
        let q = [
            [window.x0, window.y0],
            [window.x1, window.y0],
            [window.x0, window.y1],
            [window.x1, window.y1],
        ]
        .map(|p| apply2(&mi, p));
        kx = [
            q.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min).floor(),
            q.iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil(),
        ];
        ky = [
            q.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min).floor(),
            q.iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil(),
        ];
    }
    let clampk = |k: [f64; 2]| [k[0].max(-5000.0) as i64, k[1].min(5000.0) as i64];
    let (kx, ky) = (clampk(kx), clampk(ky));
    let fam = |ks: [i64; 2], base: V2, dir: V2| -> (Vec<Segment>, i64) {
        let st = ((ks[1] - ks[0]) as f64 / 140.0).ceil().max(1.0) as i64;
        if len2(dir) < 1e-12 * n {
            return (Vec::new(), st);
        }
        let mut out = Vec::new();
        let mut k = (ks[0] as f64 / st as f64).ceil() as i64 * st;
        while k <= ks[1] {
            if k != 0
                && let Some(s) = clipped([k as f64 * base[0], k as f64 * base[1]], dir, window)
            {
                out.push(s);
            }
            k += st;
        }
        (out, st)
    };
    let (vertical, sx) = fam(kx, a1, a2);
    let (horizontal, sy) = fam(ky, a2, a1);
    GridImage {
        vertical,
        horizontal,
        y_axis: (len2(a2) > 1e-12 * n)
            .then(|| clipped([0.0, 0.0], a2, window))
            .flatten(),
        x_axis: (len2(a1) > 1e-12 * n)
            .then(|| clipped([0.0, 0.0], a1, window))
            .flatten(),
        stride: [sx, sy],
    }
}

/// A real eigenline, clipped to a window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EigenLine {
    pub eigenvalue: f64,
    /// Unit eigenvector `u`; `A u = λ u`.
    pub direction: V2,
    pub segment: Option<Segment>,
    /// The eigenvalue is double (defective case).
    pub double: bool,
}

/// The real eigenlines of `a` clipped to `window` (empty for complex or scalar matrices).
pub fn eigen_lines(a: &M2, window: &Rect) -> Vec<EigenLine> {
    match eig2(a) {
        Eig2::Real { values, vectors } => values
            .iter()
            .zip(vectors)
            .filter_map(|(&l, v)| {
                v.map(|u| EigenLine {
                    eigenvalue: l,
                    direction: u,
                    segment: clipped([0.0, 0.0], u, window),
                    double: false,
                })
            })
            .collect(),
        Eig2::Defective { value, vector } => {
            vec![EigenLine {
                eigenvalue: value,
                direction: vector,
                segment: clipped([0.0, 0.0], vector, window),
                double: true,
            }]
        }
        _ => Vec::new(),
    }
}

/// For complex eigenvalues: the invariant ellipse `{cos s·p + sin s·q}` (scaled to
/// max radius 1.4) and an orbit of `A/r` on it, which turns by θ per step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComplexOrbit {
    pub ellipse: Vec<V2>,
    pub orbit: Vec<V2>,
    pub angle: f64,
    pub modulus: f64,
    pub clockwise: bool,
}

pub fn complex_orbit(a: &M2) -> Option<ComplexOrbit> {
    let Eig2::Complex {
        r,
        theta,
        p,
        q,
        sense,
        ..
    } = eig2(a)
    else {
        return None;
    };
    let at = |s: f64, sc: f64| {
        [
            sc * (s.cos() * p[0] + s.sin() * q[0]),
            sc * (s.cos() * p[1] + s.sin() * q[1]),
        ]
    };
    let rm = (0..64)
        .map(|k| len2(at(TAU * k as f64 / 64.0, 1.0)))
        .fold(0.0, f64::max);
    if !(rm > 0.0 && r > 0.0) {
        return None;
    }
    let sc = 1.4 / rm;
    let ellipse = (0..=120).map(|k| at(TAU * k as f64 / 120.0, sc)).collect();
    let b = a.map(|x| x / r);
    let steps = ((TAU / theta.max(0.05)).ceil() as usize + 1).min(24);
    let mut z = [sc * p[0], sc * p[1]];
    let mut orbit = Vec::with_capacity(steps);
    for _ in 0..steps {
        orbit.push(z);
        z = apply2(&b, z);
    }
    Some(ComplexOrbit {
        ellipse,
        orbit,
        angle: theta,
        modulus: r,
        clockwise: sense < 0.0,
    })
}

/// The probe-vector readout of v1 (`probeInfo`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub av: V2,
    /// `Av ≈ 0`: `v` is in the kernel.
    pub in_kernel: bool,
    /// `Av` within 1.5° of the line of `v`: `v` is (nearly) an eigenvector.
    pub is_eigenvector: bool,
    /// Signed angle from `v` to `Av`.
    pub angle: f64,
    /// Rayleigh quotient `v·Av / v·v` (the eigenvalue when `is_eigenvector`).
    pub rayleigh: f64,
}

pub fn probe(a: &M2, v: V2) -> Probe {
    let av = apply2(a, v);
    let (nv, na) = (len2(v), len2(av));
    let n = amax(a).max(1e-12);
    let in_kernel = na < 1e-3 * n * nv;
    let cr = v[0] * av[1] - v[1] * av[0];
    let angle = cr.atan2(v[0] * av[0] + v[1] * av[1]);
    let is_eigenvector = !in_kernel && angle.sin().abs() < (1.5f64).to_radians().sin();
    let rayleigh = if nv > 0.0 {
        (v[0] * av[0] + v[1] * av[1]) / (nv * nv)
    } else {
        0.0
    };
    Probe {
        av,
        in_kernel,
        is_eigenvector,
        angle,
        rayleigh,
    }
}

// ============================ 3 × 3 ============================

/// Real roots of `λ³ + aλ² + bλ + c` (v1 `cubic`): one real root polished by Newton, then
/// the deflated quadratic. `complex` holds `(re, im)` of the conjugate pair if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CubicRoots {
    pub real: Vec<f64>,
    pub complex: Option<(f64, f64)>,
}

pub fn cubic_roots(a: f64, b: f64, c: f64) -> CubicRoots {
    let p = b - a * a / 3.0;
    let q = 2.0 * a * a * a / 27.0 - a * b / 3.0 + c;
    let disc = q * q / 4.0 + p * p * p / 27.0;
    let mut x = if disc >= 0.0 {
        let s = disc.sqrt();
        (-q / 2.0 + s).cbrt() + (-q / 2.0 - s).cbrt()
    } else {
        let m = 2.0 * (-p / 3.0).sqrt();
        m * ((3.0 * q / (p * m)).clamp(-1.0, 1.0).acos() / 3.0).cos()
    };
    x -= a / 3.0;
    let poly = |t: f64| ((t + a) * t + b) * t + c;
    for _ in 0..8 {
        let f = poly(x);
        let df = (3.0 * x + 2.0 * a) * x + b;
        if df == 0.0 {
            break;
        }
        let y = x - f / df;
        if !(poly(y).abs() < f.abs()) {
            break;
        }
        x = y;
    }
    let a1 = a + x;
    let b1 = b + a1 * x;
    let h = -a1 / 2.0;
    let dq = h * h - b1;
    if dq < 0.0 {
        return CubicRoots {
            real: vec![x],
            complex: Some((h, (-dq).sqrt())),
        };
    }
    let s = dq.sqrt();
    let r1 = if h >= 0.0 { h + s } else { h - s };
    let r2 = if r1 != 0.0 { b1 / r1 } else { h - s };
    CubicRoots {
        real: vec![x, r1, r2],
        complex: None,
    }
}

/// A real eigenvalue of a 3 × 3 matrix with its multiplicities and eigenspace.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EigGroup3 {
    pub value: f64,
    pub algebraic: usize,
    pub geometric: usize,
    /// Eigenline direction when the eigenspace is a line.
    pub line: Option<V3>,
    /// Normal of the eigenplane when the eigenspace is a plane.
    pub plane_normal: Option<V3>,
}

/// A complex-conjugate eigenpair `r·e^{±iθ}`: `p + i·q` is an eigenvector and the plane
/// spanned by `p, q` (normal `plane_normal`) is invariant, turned by θ and scaled by `r`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComplexPair3 {
    pub re: f64,
    pub im: f64,
    pub r: f64,
    pub theta: f64,
    pub p: V3,
    pub q: V3,
    pub plane_normal: V3,
}

/// Eigen-structure of a 3 × 3 matrix (v1 `eig3`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eig3 {
    pub trace: f64,
    /// Sum of principal 2 × 2 minors.
    pub minor_sum: f64,
    pub det: f64,
    /// Real eigenvalues, descending, grouped by (numerical) equality.
    pub groups: Vec<EigGroup3>,
    pub complex: Option<ComplexPair3>,
}

pub fn eig3(a: &M3) -> Eig3 {
    let n = amax(a).max(1e-300);
    let tr = a[0] + a[4] + a[8];
    let m2 = a[0] * a[4] - a[1] * a[3] + a[0] * a[8] - a[2] * a[6] + a[4] * a[8] - a[5] * a[7];
    let d = det3(a);
    let rt = cubic_roots(-tr, m2, -d);
    let ctol = 1e-4 * n;
    let mut reals = rt.real.clone();
    let mut cx = rt.complex;
    if let Some((re, im)) = cx
        && im < ctol
    {
        reals.push(re);
        reals.push(re);
        cx = None;
    }
    reals.sort_by(|x, y| y.total_cmp(x));
    let mut groups: Vec<(f64, usize)> = Vec::new();
    for l in reals {
        if let Some(g) = groups.iter_mut().find(|g| (g.0 - l).abs() < ctol) {
            g.0 = (g.0 * g.1 as f64 + l) / (g.1 + 1) as f64;
            g.1 += 1;
        } else {
            groups.push((l, 1));
        }
    }
    let groups = groups
        .into_iter()
        .map(|(l, k)| {
            let mut b = *a;
            b[0] -= l;
            b[4] -= l;
            b[8] -= l;
            let r = rank3_tol(&b, n, 1e-4);
            let rows = rows3(&b);
            if r == 0 {
                return EigGroup3 {
                    value: l,
                    algebraic: k,
                    geometric: 3,
                    line: None,
                    plane_normal: None,
                };
            }
            let g = (3 - r).clamp(1, k);
            if g == 1 {
                EigGroup3 {
                    value: l,
                    algebraic: k,
                    geometric: 1,
                    line: Some(unit3(best_cross(&rows))),
                    plane_normal: None,
                }
            } else {
                EigGroup3 {
                    value: l,
                    algebraic: k,
                    geometric: g,
                    line: None,
                    plane_normal: Some(unit3(longest_row(&rows))),
                }
            }
        })
        .collect();
    let complex = cx.map(|(re, im)| {
        // rows of A − λI over ℂ; their largest complex cross product is the eigenvector
        type C = (f64, f64);
        let cm = |x: C, y: C| (x.0 * y.0 - x.1 * y.1, x.0 * y.1 + x.1 * y.0);
        let cs = |x: C, y: C| (x.0 - y.0, x.1 - y.1);
        let r: [[C; 3]; 3] = core::array::from_fn(|i| {
            core::array::from_fn(|j| {
                if i == j {
                    (a[3 * i + j] - re, -im)
                } else {
                    (a[3 * i + j], 0.0)
                }
            })
        });
        let ccross = |u: [C; 3], v: [C; 3]| -> [C; 3] {
            [
                cs(cm(u[1], v[2]), cm(u[2], v[1])),
                cs(cm(u[2], v[0]), cm(u[0], v[2])),
                cs(cm(u[0], v[1]), cm(u[1], v[0])),
            ]
        };
        let mut best = [(0.0, 0.0); 3];
        let mut bn = -1.0;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let c = ccross(r[i], r[j]);
            let m = c.iter().map(|z| z.0 * z.0 + z.1 * z.1).sum::<f64>().sqrt();
            if m > bn {
                bn = m;
                best = c;
            }
        }
        let p = [best[0].0, best[1].0, best[2].0];
        let q = [best[0].1, best[1].1, best[2].1];
        ComplexPair3 {
            re,
            im,
            r: re.hypot(im),
            theta: im.atan2(re),
            p,
            q,
            plane_normal: unit3(cross(p, q)),
        }
    });
    Eig3 {
        trace: tr,
        minor_sum: m2,
        det: d,
        groups,
        complex,
    }
}

/// Dimension of a subspace, for descriptions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Subspace {
    Point,
    Line,
    Plane,
}

impl Subspace {
    fn of_rank(r: usize) -> Self {
        match r {
            0 => Subspace::Point,
            1 => Subspace::Line,
            _ => Subspace::Plane,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Subspace::Point => "a point",
            Subspace::Line => "a line",
            Subspace::Plane => "a plane",
        }
    }
}

/// What kind of map a 3 × 3 matrix is (v1 `classify3`). Angles in radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Map3Kind {
    Zero,
    OrthogonalProjection {
        onto: Subspace,
    },
    ObliqueProjection {
        onto: Subspace,
    },
    /// `A³ = 0`.
    Nilpotent,
    Singular {
        rank: usize,
        onto: Subspace,
    },
    Identity,
    UniformScaling {
        factor: f64,
    },
    Rotation {
        angle: f64,
        axis: Option<V3>,
    },
    Reflection {
        normal: Option<V3>,
    },
    Rotoreflection {
        angle: f64,
    },
    /// `A² = I`, not orthogonal.
    ObliqueReflection,
    /// Every eigenvalue 1, `A ≠ I`.
    Shear,
    NotDiagonalizable {
        eigenvalue: f64,
        algebraic: usize,
        geometric: usize,
    },
    Symmetric,
    ComplexPair {
        orientation_reversing: bool,
    },
    Diagonalizable {
        orientation_reversing: bool,
    },
}

impl Map3Kind {
    /// The sentence v1 displayed.
    pub fn describe(&self) -> String {
        let rev = |r: bool| if r { ", reversing orientation" } else { "" };
        match *self {
            Map3Kind::Zero => "Zero map".into(),
            Map3Kind::OrthogonalProjection { onto } => {
                format!("Orthogonal projection onto {}", onto.name())
            }
            Map3Kind::ObliqueProjection { onto } => {
                format!("Oblique projection onto {}", onto.name())
            }
            Map3Kind::Nilpotent => "Nilpotent: A³ = 0".into(),
            Map3Kind::Singular { rank, onto } => format!(
                "Singular (rank {rank}): space collapses onto {}",
                onto.name()
            ),
            Map3Kind::Identity => "Identity".into(),
            Map3Kind::UniformScaling { factor } => {
                format!("Uniform scaling by {}", fmt_num(factor))
            }
            Map3Kind::Rotation { angle, axis } => format!(
                "Rotation by {}{}",
                fmt_deg(angle),
                axis.map_or(String::new(), |v| format!(
                    " about the axis {}",
                    fmt_vec(&v)
                ))
            ),
            Map3Kind::Reflection { normal } => {
                format!(
                    "Reflection in a plane{}",
                    normal.map_or(String::new(), |v| format!(", normal {}", fmt_vec(&v)))
                )
            }
            Map3Kind::Rotoreflection { angle } => {
                format!(
                    "Rotoreflection: rotation by {} composed with a reflection",
                    fmt_deg(angle)
                )
            }
            Map3Kind::ObliqueReflection => "Oblique reflection (A² = I)".into(),
            Map3Kind::Shear => "Shear: every eigenvalue is 1, yet A ≠ I; not diagonalizable".into(),
            Map3Kind::NotDiagonalizable {
                eigenvalue,
                algebraic,
                geometric,
            } => format!(
                "Not diagonalizable: λ = {} has multiplicity {algebraic} but only {geometric} independent eigenvector{}",
                fmt_num(eigenvalue),
                if geometric > 1 { "s" } else { "" }
            ),
            Map3Kind::Symmetric => {
                "Symmetric: three perpendicular eigenvectors (spectral theorem)".into()
            }
            Map3Kind::ComplexPair {
                orientation_reversing,
            } => format!(
                "Turns a plane (complex pair) and stretches along a real eigenline{}",
                rev(orientation_reversing)
            ),
            Map3Kind::Diagonalizable {
                orientation_reversing,
            } => {
                format!(
                    "Diagonalizable over ℝ: stretches along three eigenlines{}",
                    rev(orientation_reversing)
                )
            }
        }
    }
}

/// Numerical rank of a 3 × 3 matrix with v1's tolerance.
pub fn rank3(a: &M3) -> usize {
    let n = amax(a);
    if n < 1e-12 { 0 } else { rank3_tol(a, n, 1e-9) }
}

/// Port of v1 `classify3`.
pub fn classify3(a: &M3, e: &Eig3) -> Map3Kind {
    let n = amax(a);
    if n < 1e-12 {
        return Map3Kind::Zero;
    }
    let d = det3(a);
    let ct = 1e-4 * n * n;
    let tl = 1e-6 * (n * n).max(1.0);
    let aa = mul3(a, a);
    let sym = (a[1] - a[3]).abs() <= 1e-9 * n
        && (a[2] - a[6]).abs() <= 1e-9 * n
        && (a[5] - a[7]).abs() <= 1e-9 * n;
    let r = rank3_tol(a, n, 1e-9);
    if r < 3 {
        let onto = Subspace::of_rank(r);
        if close(&aa, a, tl) {
            return if sym {
                Map3Kind::OrthogonalProjection { onto }
            } else {
                Map3Kind::ObliqueProjection { onto }
            };
        }
        if close(&mul3(&aa, a), &[0.0; 9], tl) {
            return Map3Kind::Nilpotent;
        }
        return Map3Kind::Singular { rank: r, onto };
    }
    let h = e.trace / 3.0;
    if close(a, &[h, 0.0, 0.0, 0.0, h, 0.0, 0.0, 0.0, h], 1e-9 * n) {
        return if (h - 1.0).abs() < 1e-9 {
            Map3Kind::Identity
        } else {
            Map3Kind::UniformScaling { factor: h }
        };
    }
    if close(&mul3(&tr3(a), a), &I3, ct) {
        let tr = e.trace;
        if d > 0.0 {
            let axis = e
                .groups
                .iter()
                .find(|g| (g.value - 1.0).abs() < 1e-3 && g.line.is_some())
                .and_then(|g| g.line);
            return Map3Kind::Rotation {
                angle: ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos(),
                axis,
            };
        }
        let normal = e
            .groups
            .iter()
            .find(|g| (g.value + 1.0).abs() < 1e-3 && g.line.is_some())
            .and_then(|g| g.line);
        if (tr - 1.0).abs() < 1e-3 {
            return Map3Kind::Reflection { normal };
        }
        return Map3Kind::Rotoreflection {
            angle: ((tr + 1.0) / 2.0).clamp(-1.0, 1.0).acos(),
        };
    }
    if close(&aa, &I3, tl) {
        return Map3Kind::ObliqueReflection;
    }
    if let Some(def) = e.groups.iter().find(|g| g.geometric < g.algebraic) {
        if e.groups.len() == 1 && (def.value - 1.0).abs() < 1e-6 {
            return Map3Kind::Shear;
        }
        return Map3Kind::NotDiagonalizable {
            eigenvalue: def.value,
            algebraic: def.algebraic,
            geometric: def.geometric,
        };
    }
    if sym {
        return Map3Kind::Symmetric;
    }
    if e.complex.is_some() {
        return Map3Kind::ComplexPair {
            orientation_reversing: d < 0.0,
        };
    }
    Map3Kind::Diagonalizable {
        orientation_reversing: d < 0.0,
    }
}

/// Kernel of a 3 × 3 matrix.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kernel3 {
    Trivial,
    Line(V3),
    /// The plane with this unit normal.
    Plane {
        normal: V3,
    },
    All,
}

/// Full analysis of a 3 × 3 map (v1's inspector).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map3Analysis {
    pub matrix: M3,
    pub det: f64,
    pub trace: f64,
    pub rank: usize,
    /// `det(λI − A)` ascending: `[−det, minor_sum, −tr, 1]`.
    pub char_poly: [f64; 4],
    pub eigen: Eig3,
    pub kind: Map3Kind,
    pub description: String,
    pub inverse: Option<M3>,
    pub kernel: Kernel3,
    /// Volume of the image of the unit cube, `|det A|`.
    pub volume: f64,
    pub orientation_reversing: bool,
    /// Singular values, descending (semi-axes of the image of the unit sphere).
    pub singular_values: [f64; 3],
}

/// Analyse a 3 × 3 matrix.
pub fn analyze3(a: &M3) -> Result<Map3Analysis> {
    if a.iter().any(|x| !x.is_finite()) {
        return Err(super::LinalgError::NonFinite);
    }
    let eigen = eig3(a);
    let rank = rank3(a);
    let rows = rows3(a);
    let kernel = match rank {
        3 => Kernel3::Trivial,
        2 => Kernel3::Line(unit3(best_cross(&rows))),
        1 => Kernel3::Plane {
            normal: unit3(longest_row(&rows)),
        },
        _ => Kernel3::All,
    };
    let kind = classify3(a, &eigen);
    let sv = Matrix::new(3, 3, a.to_vec())?.singular_values()?;
    let d = eigen.det;
    Ok(Map3Analysis {
        matrix: *a,
        det: d,
        trace: eigen.trace,
        rank,
        char_poly: [-d, eigen.minor_sum, -eigen.trace, 1.0],
        kind,
        description: kind.describe(),
        inverse: if rank == 3 { inv3(a) } else { None },
        kernel,
        volume: d.abs(),
        orientation_reversing: d < 0.0,
        singular_values: [sv[0], sv[1], sv[2]],
        eigen,
    })
}

/// `(1 − t)·I + t·A`.
pub fn lerp_identity3(a: &M3, t: f64) -> M3 {
    core::array::from_fn(|i| {
        if i % 4 == 0 {
            1.0 - t + a[i] * t
        } else {
            a[i] * t
        }
    })
}

/// Image of the unit cube `[0, 1]³`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CubeImage {
    /// Images of the corners; corner `k` is `(k & 1, k >> 1 & 1, k >> 2 & 1)`.
    pub vertices: [V3; 8],
    pub edges: [(usize, usize); 12],
    /// Quads, corner indices in cyclic order.
    pub faces: [[usize; 4]; 6],
    /// Signed volume `det A`.
    pub signed_volume: f64,
}

pub fn unit_cube_image(a: &M3) -> CubeImage {
    let vertices = core::array::from_fn(|k| {
        apply3(
            a,
            [(k & 1) as f64, ((k >> 1) & 1) as f64, ((k >> 2) & 1) as f64],
        )
    });
    CubeImage {
        vertices,
        edges: [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ],
        faces: [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ],
        signed_volume: det3(a),
    }
}

/// Image of the unit sphere as polylines: `n_lat − 1` parallels and `n_lon` meridians,
/// each with `samples` points.
pub fn unit_sphere_image(a: &M3, n_lat: usize, n_lon: usize, samples: usize) -> Vec<Vec<V3>> {
    let mut out = Vec::new();
    for i in 1..n_lat {
        let phi = PI * i as f64 / n_lat as f64;
        out.push(
            (0..=samples)
                .map(|k| {
                    let t = TAU * k as f64 / samples.max(1) as f64;
                    apply3(a, [phi.sin() * t.cos(), phi.sin() * t.sin(), phi.cos()])
                })
                .collect(),
        );
    }
    for j in 0..n_lon {
        let t = TAU * j as f64 / n_lon as f64;
        out.push(
            (0..=samples)
                .map(|k| {
                    let phi = PI * k as f64 / samples.max(1) as f64;
                    apply3(a, [phi.sin() * t.cos(), phi.sin() * t.sin(), phi.cos()])
                })
                .collect(),
        );
    }
    out
}

/// Rotation by `degrees` about `axis` (Rodrigues), as in v1's presets.
pub fn rotation3(axis: V3, degrees: f64) -> M3 {
    let [x, y, z] = unit3(axis);
    let (s, c) = degrees.to_radians().sin_cos();
    let k = 1.0 - c;
    [
        c + x * x * k,
        x * y * k - z * s,
        x * z * k + y * s,
        y * x * k + z * s,
        c + y * y * k,
        y * z * k - x * s,
        z * x * k - y * s,
        z * y * k + x * s,
        c + z * z * k,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn presets_2x2_classify_like_v1() {
        let s3 = 3f64.sqrt() / 2.0;
        let rot = analyze2(&rot2(PI / 3.0)).unwrap();
        assert!(matches!(rot.kind, Map2Kind::Rotation { angle } if near(angle, PI / 3.0)));
        assert!(
            matches!(rot.eigen, Eig2::Complex { theta, r, .. } if near(theta, PI / 3.0) && near(r, 1.0))
        );
        assert_eq!(rot.description, "Rotation by 60°");
        assert_eq!(
            analyze2(&[1.0, 1.0, 0.0, 1.0]).unwrap().kind,
            Map2Kind::Shear
        );
        let refl = analyze2(&[0.5, s3, s3, -0.5]).unwrap();
        assert!(
            matches!(refl.kind, Map2Kind::Reflection { line_angle } if near(line_angle, PI / 6.0))
        );
        assert_eq!(
            analyze2(&[0.8, 0.4, 0.4, 0.2]).unwrap().kind,
            Map2Kind::OrthogonalProjection
        );
        assert!(matches!(
            analyze2(&[2.0, 0.0, 0.0, 0.5]).unwrap().kind,
            Map2Kind::AxisScaling { .. }
        ));
        assert!(matches!(
            analyze2(&[1.0, -1.0, 0.5, 0.8]).unwrap().kind,
            Map2Kind::Spiral { .. }
        ));
        assert!(
            matches!(analyze2(&[2.0, 1.0, -0.25, 1.0]).unwrap().kind, Map2Kind::JordanBlock { eigenvalue } if near(eigenvalue, 1.5))
        );
        assert!(matches!(
            analyze2(&[2.0, 1.0, 1.0, 1.5]).unwrap().kind,
            Map2Kind::Symmetric {
                orientation_reversing: false
            }
        ));
        assert!(matches!(
            analyze2(&[1.25, 0.75, 0.5, 1.0]).unwrap().kind,
            Map2Kind::TwoEigenlines { .. }
        ));
        assert_eq!(analyze2(&[0.0; 4]).unwrap().kind, Map2Kind::Zero);
    }

    #[test]
    fn analysis_2x2_numbers() {
        let a = [1.0, 2.0, 3.0, 4.0];
        let m = analyze2(&a).unwrap();
        assert!(near(m.det, -2.0) && m.rank == 2 && m.char_poly == [-2.0, -5.0, 1.0]);
        let Eig2::Real { values, vectors } = m.eigen else {
            panic!()
        };
        for (l, v) in values.iter().zip(vectors) {
            let v = v.unwrap();
            let av = apply2(&a, v);
            assert!(near(av[0], l * v[0]) && near(av[1], l * v[1]));
        }
        // singular axes: A v = σ u
        let sa = m.singular_axes;
        for k in 0..2 {
            let av = apply2(&a, sa.v[k]);
            assert!(
                near(av[0], sa.sigma[k] * sa.u[k][0]) && near(av[1], sa.sigma[k] * sa.u[k][1]),
                "{k}"
            );
        }
        assert!(near(sa.sigma[0] * sa.sigma[1], 2.0));
        // SVD animation and decompositions reconstruct A
        let end = svd_animation(&m.svd, 1.0);
        assert!(close(&end, &a, 1e-12));
        assert!(close(
            &svd_animation(&m.svd, 0.0),
            &[1.0, 0.0, 0.0, 1.0],
            1e-12
        ));
        assert!(close(&m.rotation_scale_shear.unwrap().matrix(), &a, 1e-12));
        assert!(close(&mul2(&m.polar.rotation, &m.polar.stretch), &a, 1e-12));
        assert!(m.polar.reflection && m.rotation_scale_shear.unwrap().reflection);
        let inv = m.inverse.unwrap();
        assert!(close(&mul2(&a, &inv), &[1.0, 0.0, 0.0, 1.0], 1e-12));
        let sing = analyze2(&[1.0, 2.0, 2.0, 4.0]).unwrap();
        assert_eq!(sing.rank, 1);
        let k = sing.kernel.unwrap();
        assert!(len2(apply2(&[1.0, 2.0, 2.0, 4.0], k)) < 1e-12);
    }

    #[test]
    fn sampling_helpers_2x2() {
        let w = Rect::new(-2.5, 2.5, -2.5, 2.5).unwrap();
        let g = grid_image(&[1.0, 0.0, 0.0, 1.0], &w);
        assert_eq!(g.vertical.len(), 4);
        assert_eq!(g.horizontal.len(), 4);
        assert!(g.x_axis.is_some() && g.y_axis.is_some());
        let circ = unit_circle_image(&[2.0, 0.0, 0.0, 0.5], 64);
        assert!(
            circ.iter()
                .all(|p| near((p[0] / 2.0).powi(2) + (p[1] / 0.5).powi(2), 1.0))
        );
        let sq = unit_square_image(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(sq[2], [3.0, 7.0]);
        let lines = eigen_lines(&[2.0, 0.0, 0.0, 0.5], &w);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].segment.is_some() && near(lines[0].eigenvalue, 2.0));
        let orb = complex_orbit(&rot2(PI / 3.0)).unwrap();
        assert_eq!(orb.orbit.len(), 7);
        let r0 = len2(orb.orbit[0]);
        assert!(orb.orbit.iter().all(|p| (len2(*p) - r0).abs() < 1e-9));
        assert!(!orb.clockwise);
        let pr = probe(&[2.0, 0.0, 0.0, 0.5], [1.0, 0.0]);
        assert!(pr.is_eigenvector && near(pr.rayleigh, 2.0));
        let pr = probe(&[1.0, 2.0, 2.0, 4.0], [2.0, -1.0]);
        assert!(pr.in_kernel);
        assert!(close(
            &lerp_identity2(&[3.0, 1.0, 1.0, 3.0], 0.5),
            &[2.0, 0.5, 0.5, 2.0],
            0.0
        ));
    }

    #[test]
    fn presets_3x3_classify_like_v1() {
        let r = analyze3(&rotation3([1.0, 1.0, 1.0], 75.0)).unwrap();
        let Map3Kind::Rotation { angle, axis } = r.kind else {
            panic!("{:?}", r.kind)
        };
        assert!((angle - 75f64.to_radians()).abs() < 1e-9);
        let ax = axis.unwrap();
        assert!((dot3(ax, [1.0, 1.0, 1.0]).abs() - 3f64.sqrt()).abs() < 1e-6);
        assert!(r.eigen.complex.is_some());
        assert_eq!(
            analyze3(&[1.0, 0.0, 0.8, 0.0, 1.0, 0.5, 0.0, 0.0, 1.0])
                .unwrap()
                .kind,
            Map3Kind::Shear
        );
        let t = 1.0 / 3.0;
        let proj = analyze3(&[2.0 * t, -t, -t, -t, 2.0 * t, -t, -t, -t, 2.0 * t]).unwrap();
        assert_eq!(
            proj.kind,
            Map3Kind::OrthogonalProjection {
                onto: Subspace::Plane
            }
        );
        assert!(
            matches!(proj.kernel, Kernel3::Line(v) if (dot3(v, [1.0, 1.0, 1.0]).abs() - 3f64.sqrt()).abs() < 1e-9)
        );
        let refl = analyze3(&[0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(matches!(
            refl.kind,
            Map3Kind::Reflection { normal: Some(_) }
        ));
        let nd = analyze3(&[1.2, 1.0, 0.0, 0.0, 1.2, 0.0, 0.0, 0.0, 0.6]).unwrap();
        assert!(
            matches!(nd.kind, Map3Kind::NotDiagonalizable { eigenvalue, algebraic: 2, geometric: 1 } if (eigenvalue - 1.2).abs() < 1e-6)
        );
        assert_eq!(
            analyze3(&[2.0, 1.0, 0.0, 1.0, 3.0, 0.5, 0.0, 0.5, 1.0])
                .unwrap()
                .kind,
            Map3Kind::Symmetric
        );
        let a = [1.5, 0.4, 0.2, 0.1, 1.0, 0.3, 0.2, 0.5, 0.6];
        let m = analyze3(&a).unwrap();
        assert!((m.volume - det3(&a).abs()).abs() < 1e-15);
        assert!((m.singular_values.iter().product::<f64>() - m.volume).abs() < 1e-12);
        for g in &m.eigen.groups {
            let v = g.line.unwrap();
            let av = apply3(&a, v);
            assert!((0..3).all(|i| (av[i] - g.value * v[i]).abs() < 1e-9));
        }
        let cube = unit_cube_image(&a);
        assert_eq!(cube.vertices[7], apply3(&a, [1.0, 1.0, 1.0]));
        let sph = unit_sphere_image(&I3, 6, 8, 16);
        assert_eq!(sph.len(), 5 + 8);
        assert!(sph.iter().flatten().all(|p| (len3(*p) - 1.0).abs() < 1e-12));
    }
}
