//! Linear maps (2×2 and 3×3 geometry) and matrix heatmaps.

use serde_json::json;
use theorize_math::linalg::Matrix;
use theorize_math::linalg::geometry::{
    self, Eig2, Kernel3, Map2Analysis, Map3Analysis, apply2, apply3,
};
use theorize_native::Value;

use super::{Ctx, Out, facts_text};
use crate::RenderError;
use crate::canvas::{Canvas, Frame, LegendMark, Rgb, pal};
use crate::fmt::{self, n4};

const E1: Rgb = Rgb::hex(0xff7b6b);
const E2: Rgb = Rgb::hex(0x8cc8ff);
const E3: Rgb = Rgb::hex(0x7fd6a0);
const SING: Rgb = Rgb::hex(0xe88bd2);

fn matrix<'a>(cx: &Ctx<'a>) -> Result<&'a Matrix, RenderError> {
    match cx.value {
        Value::Matrix(m) => Ok(m),
        _ => Err(RenderError::Eval("not a matrix".into())),
    }
}

fn entries(m: &Matrix) -> Vec<f64> {
    (0..m.rows())
        .flat_map(|i| (0..m.cols()).map(move |j| (i, j)))
        .map(|(i, j)| m.get(i, j).unwrap_or(f64::NAN))
        .collect()
}

fn mat_str(m: &Matrix) -> String {
    let rows: Vec<String> = (0..m.rows())
        .map(|i| {
            (0..m.cols())
                .map(|j| n4(m.get(i, j).unwrap_or(f64::NAN)))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect();
    format!("[{}]", rows.join("; "))
}

fn vstr(v: &[f64]) -> String {
    format!(
        "({})",
        v.iter()
            .map(|x| n4(fmt::clean(*x)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

pub fn linear_map(cx: &Ctx) -> Result<Out, RenderError> {
    let m = matrix(cx)?;
    let a = entries(m);
    match m.rows() {
        2 => {
            let an = geometry::analyze2(&[a[0], a[1], a[2], a[3]])
                .map_err(|e| RenderError::Eval(e.to_string()))?;
            Ok(map2(cx, m, &an))
        }
        3 => {
            let arr: [f64; 9] = a.try_into().map_err(|_| RenderError::Eval("3×3".into()))?;
            let an = geometry::analyze3(&arr).map_err(|e| RenderError::Eval(e.to_string()))?;
            Ok(map3(cx, m, &an))
        }
        _ => Err(RenderError::Eval(
            "linear-map needs a 2×2 or 3×3 matrix".into(),
        )),
    }
}

fn eig2_text(e: &Eig2) -> String {
    match e {
        Eig2::Real { values, vectors } => {
            let v = |k: usize| vectors[k].map(|v| vstr(&v)).unwrap_or("—".into());
            format!(
                "real eigenvalues λ₁ ≈ {} (eigenvector {}), λ₂ ≈ {} (eigenvector {})",
                n4(fmt::clean(values[0])),
                v(0),
                n4(fmt::clean(values[1])),
                v(1)
            )
        }
        Eig2::Defective { value, vector } => format!(
            "a double eigenvalue λ ≈ {} with a single eigenline along {} (Jordan block)",
            n4(fmt::clean(*value)),
            vstr(vector)
        ),
        Eig2::Scalar { value } => format!(
            "A = {}·I: every vector is an eigenvector",
            n4(fmt::clean(*value))
        ),
        Eig2::Complex {
            re, im, r, theta, ..
        } => format!(
            "complex eigenvalues λ ≈ {} ± {}i = {}·e^(±{}i): in a suitable basis A scales by {} and turns by {}° ({})",
            n4(fmt::clean(*re)),
            n4(fmt::clean(*im)),
            n4(*r),
            n4(*theta),
            n4(*r),
            n4(theta.to_degrees()),
            "no real eigenvectors"
        ),
    }
}

fn map2(cx: &Ctx, m: &Matrix, an: &Map2Analysis) -> Out {
    let a = an.matrix;
    let sa = &an.singular_axes;
    // region: unit square, unit circle and their images, with margin
    let corners = [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
    let mut ext: f64 = 1.25;
    for c in corners {
        let p = apply2(&a, c);
        ext = ext.max(p[0].abs()).max(p[1].abs());
    }
    ext = ext.max(sa.sigma[0]);
    let ext = (ext * 1.18).min(1e6);
    let r = cx.region_equal([-ext, -ext, ext, ext]);
    let name = cx.name;
    let mut lines = vec![format!(
        "Linear map {name} = {} on ℝ² (view {}): {}.",
        mat_str(m),
        fmt::region(r),
        an.description
    )];
    lines.push(format!(
        "det = {}, trace = {}, rank {}; areas scale by |det| = {}{}.",
        n4(fmt::clean(an.det)),
        n4(fmt::clean(an.trace)),
        an.rank,
        n4(an.det.abs()),
        if an.det < 0.0 {
            "; orientation reversing"
        } else if an.det > 0.0 {
            "; orientation preserving"
        } else {
            "; singular"
        }
    ));
    lines.push(format!(
        "Characteristic polynomial λ² − ({})λ + ({}); {}.",
        n4(fmt::clean(an.trace)),
        n4(fmt::clean(an.det)),
        eig2_text(&an.eigen)
    ));
    lines.push(format!(
        "Singular values σ₁ ≈ {}, σ₂ ≈ {} (condition number {}): the unit circle maps to an ellipse with semi-axes σ₁·{} and σ₂·{}, images of the right singular vectors {} and {}.",
        n4(sa.sigma[0]),
        n4(sa.sigma[1]),
        if an.condition.is_finite() { format!("≈ {}", n4(an.condition)) } else { "∞".into() },
        vstr(&sa.u[0]),
        vstr(&sa.u[1]),
        vstr(&sa.v[0]),
        vstr(&sa.v[1])
    ));
    if let Some(inv) = an.inverse {
        lines.push(format!(
            "Inverse ≈ [{}, {}; {}, {}].",
            n4(fmt::clean(inv[0])),
            n4(fmt::clean(inv[1])),
            n4(fmt::clean(inv[2])),
            n4(fmt::clean(inv[3]))
        ));
    }
    if let (Some(k), Some(i)) = (an.kernel, an.image) {
        lines.push(format!(
            "Kernel: the line along {}; image: the line along {}.",
            vstr(&k),
            vstr(&i)
        ));
    }
    lines.push(format!(
        "Images of the basis: A·e₁ = {}, A·e₂ = {}.",
        vstr(&[a[0], a[2]]),
        vstr(&[a[1], a[3]])
    ));
    lines.push("Drawn: the image of the integer grid on [−3, 3]² (faint blue), the unit square and its image (filled; red tint when orientation reverses), the unit circle (dashed) and its image ellipse, e₁ and A·e₁ (red), e₂ and A·e₂ (blue), real eigenlines (amber dashed, labelled by λ), the ellipse's singular axes (pink).".into());
    let data = json!({
        "matrix": [[a[0], a[1]], [a[2], a[3]]],
        "det": an.det,
        "trace": an.trace,
        "rank": an.rank,
        "description": an.description,
        "eigen": an.eigen,
        "singularValues": sa.sigma,
        "condition": if an.condition.is_finite() { json!(an.condition) } else { json!(null) },
        "kind": an.kind,
        "inverse": an.inverse,
    });

    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        c.axes(&fr);
        let s = |p: [f64; 2]| fr.s(p);
        let img = |p: [f64; 2]| fr.s(apply2(&a, p));
        // image of the integer grid
        let k: i64 = 3;
        for i in -k..=k {
            let t = i as f64;
            let l1: Vec<(f32, f32)> = (0..=20)
                .map(|u| img([t, -(k as f64) + 2.0 * k as f64 * u as f64 / 20.0]))
                .collect();
            let l2: Vec<(f32, f32)> = (0..=20)
                .map(|u| img([-(k as f64) + 2.0 * k as f64 * u as f64 / 20.0, t]))
                .collect();
            c.polyline(&l1, E2.alpha(0.22), 1.0, None);
            c.polyline(&l2, E2.alpha(0.22), 1.0, None);
        }
        // unit square and its image
        let sq = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let sq0: Vec<(f32, f32)> = sq.iter().map(|p| s(*p)).collect();
        let sq1: Vec<(f32, f32)> = sq.iter().map(|p| img(*p)).collect();
        c.polygon(&sq0, None, Some((pal::MUTED.alpha(0.6), 1.2)));
        let tint = if an.det < 0.0 { E1 } else { E2 };
        c.polygon(&sq1, Some(tint.alpha(0.16)), Some((tint.alpha(0.8), 1.5)));
        // unit circle and its image
        let circ: Vec<[f64; 2]> = (0..=180)
            .map(|u| {
                let t = std::f64::consts::TAU * u as f64 / 180.0;
                [t.cos(), t.sin()]
            })
            .collect();
        let c0: Vec<(f32, f32)> = circ.iter().map(|p| s(*p)).collect();
        let c1: Vec<(f32, f32)> = circ.iter().map(|p| img(*p)).collect();
        c.polyline(&c0, pal::MUTED.alpha(0.7), 1.3, Some(&[5.0, 4.0]));
        c.polyline(&c1, pal::INK.alpha(0.85), 2.0, None);
        // singular axes of the ellipse
        for kk in 0..2 {
            let u = sa.u[kk];
            let sg = sa.sigma[kk];
            if sg > 1e-12 {
                c.line(
                    s([-u[0] * sg, -u[1] * sg]),
                    s([u[0] * sg, u[1] * sg]),
                    SING.alpha(0.85),
                    1.6,
                );
            }
        }
        // eigenlines
        let mut eig_lines: Vec<([f64; 2], f64)> = vec![];
        match an.eigen {
            Eig2::Real { values, vectors } => {
                for kk in 0..2 {
                    if let Some(v) = vectors[kk] {
                        eig_lines.push((v, values[kk]));
                    }
                }
            }
            Eig2::Defective { value, vector } => eig_lines.push((vector, value)),
            _ => {}
        }
        for (v, l) in &eig_lines {
            let big = 4.0 * ext;
            c.polyline(
                &[s([-v[0] * big, -v[1] * big]), s([v[0] * big, v[1] * big])],
                pal::WARN.alpha(0.85),
                1.6,
                Some(&[8.0, 5.0]),
            );
            // label near the edge of the view
            let t = 0.8 * ext / v[0].abs().max(v[1].abs()).max(1e-9);
            let (x, y) = s([v[0] * t, v[1] * t]);
            let lab = format!("λ={}", n4(fmt::clean(*l)));
            c.label(x + 6.0, y + 4.0, &lab, pal::WARN);
        }
        // basis vectors and images
        c.arrow(s([0.0, 0.0]), s([1.0, 0.0]), E1.alpha(0.55), 1.6, 9.0);
        c.arrow(s([0.0, 0.0]), s([0.0, 1.0]), E2.alpha(0.55), 1.6, 9.0);
        c.arrow(s([0.0, 0.0]), img([1.0, 0.0]), E1, 3.0, 13.0);
        c.arrow(s([0.0, 0.0]), img([0.0, 1.0]), E2, 3.0, 13.0);
        let p1 = img([1.0, 0.0]);
        let p2 = img([0.0, 1.0]);
        c.label(p1.0 + 6.0, p1.1 - 16.0, "Ae₁", E1);
        c.label(p2.0 + 6.0, p2.1 - 16.0, "Ae₂", E2);
        c.title(&format!(
            "Linear map {name}: det {}, trace {}",
            n4(fmt::clean(an.det)),
            n4(fmt::clean(an.trace))
        ));
        let mut legend = vec![
            (LegendMark::Line(E1, 3.0), "e₁, Ae₁"),
            (LegendMark::Line(E2, 3.0), "e₂, Ae₂"),
            (LegendMark::Line(pal::INK, 2.0), "image of circle"),
            (LegendMark::Line(SING, 2.0), "singular axes"),
        ];
        if !eig_lines.is_empty() {
            legend.push((LegendMark::Dashed(pal::WARN, 2.0), "eigenlines"));
        }
        c.legend(&legend);
        c
    });
    Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    }
}

/// Oblique view of 3-space: yaw then pitch, orthographic.
fn project(p: [f64; 3]) -> [f64; 2] {
    let (yaw, pitch) = (35f64.to_radians(), 22f64.to_radians());
    // world: x right, y depth, z up — we treat input (x, y, z) with z up
    let (x, y, z) = (p[0], p[1], p[2]);
    let xr = x * yaw.cos() - y * yaw.sin();
    let yr = x * yaw.sin() + y * yaw.cos();
    [xr, z * pitch.cos() + yr * pitch.sin()]
}

fn map3(cx: &Ctx, m: &Matrix, an: &Map3Analysis) -> Out {
    let a = an.matrix;
    let cube = geometry::unit_cube_image(&a);
    // fit the unit cube, its image and the origin, centred on their bounding box
    let (mut x0, mut x1, mut y0, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for k in 0..8 {
        let v = [(k & 1) as f64, ((k >> 1) & 1) as f64, ((k >> 2) & 1) as f64];
        for p in [project(v), project(apply3(&a, v))] {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
    }
    let ext = 0.5 * (x1 - x0).max(y1 - y0).max(1.0) * 1.25;
    let (mx, my) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
    let r = cx.region_equal([mx - ext, my - ext, mx + ext, my + ext]);
    let ext = ext.min(1e6) + mx.abs().max(my.abs());
    let name = cx.name;
    let e = &an.eigen;
    let mut eig = Vec::new();
    for g in &e.groups {
        let mut s = format!("λ ≈ {}", n4(fmt::clean(g.value)));
        if g.algebraic > 1 {
            s.push_str(&format!(
                " (algebraic multiplicity {}, geometric {})",
                g.algebraic, g.geometric
            ));
        }
        if let Some(l) = g.line {
            s.push_str(&format!(", eigenline along {}", vstr(&l)));
        }
        if let Some(nrm) = g.plane_normal {
            s.push_str(&format!(", eigenplane with normal {}", vstr(&nrm)));
        }
        eig.push(s);
    }
    if let Some(cp) = &e.complex {
        eig.push(format!(
            "λ ≈ {} ± {}i = {}·e^(±{}i): the plane with normal {} is turned by {}° and scaled by {}",
            n4(fmt::clean(cp.re)),
            n4(fmt::clean(cp.im)),
            n4(cp.r),
            n4(cp.theta),
            vstr(&cp.plane_normal),
            n4(cp.theta.to_degrees()),
            n4(cp.r)
        ));
    }
    let mut lines = vec![format!(
        "Linear map {name} = {} on ℝ³: {}.",
        mat_str(m),
        an.description
    )];
    lines.push(format!(
        "det = {} (the unit cube's image has volume {}{}), trace = {}, rank {}.",
        n4(fmt::clean(an.det)),
        n4(an.volume),
        if an.orientation_reversing {
            ", orientation reversed"
        } else {
            ""
        },
        n4(fmt::clean(an.trace)),
        an.rank
    ));
    lines.push(format!("Eigen-structure: {}.", eig.join("; ")));
    lines.push(format!(
        "Singular values ≈ {}, {}, {} (semi-axes of the image of the unit sphere).",
        n4(an.singular_values[0]),
        n4(an.singular_values[1]),
        n4(an.singular_values[2])
    ));
    match an.kernel {
        Kernel3::Trivial => {}
        Kernel3::Line(v) => lines.push(format!("Kernel: the line along {}.", vstr(&v))),
        Kernel3::Plane { normal } => {
            lines.push(format!("Kernel: the plane with normal {}.", vstr(&normal)))
        }
        Kernel3::All => lines.push("Kernel: all of ℝ³.".into()),
    }
    lines.push("Drawn in an orthographic oblique view (azimuth 35°, elevation 22°, z up): the unit cube (grey), its image parallelepiped (blue faces; red when orientation reverses), e₁, e₂, e₃ and their images (red, blue, green), real eigenlines (amber dashed).".into());
    let data = json!({
        "matrix": [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]],
        "det": an.det,
        "trace": an.trace,
        "rank": an.rank,
        "description": an.description,
        "eigen": an.eigen,
        "singularValues": an.singular_values,
        "kernel": an.kernel,
        "kind": an.kind,
    });
    let canvas = cx.canvas().map(|mut c: Canvas| {
        let fr: Frame = cx.frame(r);
        let s = |p: [f64; 3]| fr.s(project(p));
        // ground axes
        for (v, col) in [
            ([1.0, 0.0, 0.0], E1),
            ([0.0, 1.0, 0.0], E2),
            ([0.0, 0.0, 1.0], E3),
        ] {
            let big = 3.0 * ext;
            c.polyline(
                &[
                    s([-v[0] * big, -v[1] * big, -v[2] * big]),
                    s([v[0] * big, v[1] * big, v[2] * big]),
                ],
                col.alpha(0.18),
                1.0,
                None,
            );
        }
        let corner = |k: usize| [(k & 1) as f64, ((k >> 1) & 1) as f64, ((k >> 2) & 1) as f64];
        for (i, j) in cube.edges {
            c.line(s(corner(i)), s(corner(j)), pal::MUTED.alpha(0.55), 1.2);
        }
        let tint = if an.orientation_reversing { E1 } else { E2 };
        for f in cube.faces {
            let pts: Vec<(f32, f32)> = f.iter().map(|&k| s(cube.vertices[k])).collect();
            c.polygon(&pts, Some(tint.alpha(0.07)), None);
        }
        for (i, j) in cube.edges {
            c.line(
                s(cube.vertices[i]),
                s(cube.vertices[j]),
                tint.alpha(0.9),
                1.6,
            );
        }
        for g in &e.groups {
            if let Some(v) = g.line {
                let big = 3.0 * ext;
                c.polyline(
                    &[
                        s([-v[0] * big, -v[1] * big, -v[2] * big]),
                        s([v[0] * big, v[1] * big, v[2] * big]),
                    ],
                    pal::WARN.alpha(0.8),
                    1.5,
                    Some(&[8.0, 5.0]),
                );
            }
        }
        let o = s([0.0; 3]);
        for (k, col) in [E1, E2, E3].into_iter().enumerate() {
            let mut v = [0.0; 3];
            v[k] = 1.0;
            c.arrow(o, s(v), col.alpha(0.5), 1.5, 9.0);
            let im = apply3(&a, v);
            c.arrow(o, s(im), col, 3.0, 12.0);
            let p = s(im);
            c.label(
                p.0 + 6.0,
                p.1 - 14.0,
                &format!("Ae{}", ["₁", "₂", "₃"][k]),
                col,
            );
        }
        c.title(&format!(
            "Linear map {name}: det {}, trace {}",
            n4(fmt::clean(an.det)),
            n4(fmt::clean(an.trace))
        ));
        c.legend(&[
            (LegendMark::Line(E1, 3.0), "e₁, Ae₁"),
            (LegendMark::Line(E2, 3.0), "e₂, Ae₂"),
            (LegendMark::Line(E3, 3.0), "e₃, Ae₃"),
            (LegendMark::Line(tint, 2.0), "image of cube"),
            (LegendMark::Dashed(pal::WARN, 2.0), "eigenlines"),
        ]);
        c
    });
    Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    }
}

pub fn heatmap(cx: &Ctx) -> Result<Out, RenderError> {
    let m = matrix(cx)?;
    let (nr, nc) = (m.rows(), m.cols());
    let a = entries(m);
    let amax = a
        .iter()
        .copied()
        .filter(|x| x.is_finite())
        .map(f64::abs)
        .fold(0.0, f64::max);
    let (mn, mx) = (
        a.iter().copied().fold(f64::INFINITY, f64::min),
        a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let name = cx.name;
    let nnz = a
        .iter()
        .filter(|x| x.abs() > 1e-12 * amax.max(1e-300))
        .count();
    let mut lines = vec![format!(
        "Matrix {name}: {nr}×{nc}, entries from {} to {} (max |a| = {}), {nnz} non-zero of {}.",
        n4(mn),
        n4(mx),
        n4(amax),
        nr * nc
    )];
    if nr * nc <= 36 {
        lines.push(format!("Entries: {}.", mat_str(m)));
    }
    let mut data = json!({
        "rows": nr, "cols": nc,
        "min": mn, "max": mx, "maxAbs": amax,
        "nonzero": nnz,
    });
    if let Ok(k) = m.rank(None) {
        lines.push(format!("Rank {k} (numerical, from the SVD)."));
        data["rank"] = json!(k);
    }
    if nr == nc {
        if let (Ok(d), Ok(t)) = (m.det(), m.trace()) {
            lines.push(format!(
                "det ≈ {}, trace = {}; {}.",
                n4(fmt::clean(d)),
                n4(fmt::clean(t)),
                if m.is_symmetric(1e-12) {
                    "symmetric"
                } else {
                    "not symmetric"
                }
            ));
            data["det"] = json!(d);
            data["trace"] = json!(t);
        }
        if nr <= 16
            && let Ok(ev) = m.eigenvalues()
        {
            let mut ev = ev;
            ev.sort_by(|x, y| y.re.total_cmp(&x.re).then(y.im.total_cmp(&x.im)));
            lines.push(format!(
                "Eigenvalues ≈ {}.",
                ev.iter()
                    .map(|z| fmt::complex(*z))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            data["eigenvalues"] = json!(ev.iter().map(|z| [z.re, z.im]).collect::<Vec<_>>());
        }
    }
    if nr.max(nc) <= 64
        && let Ok(sv) = m.singular_values()
    {
        lines.push(format!(
            "Singular values ≈ {}.",
            sv.iter()
                .take(16)
                .map(|x| n4(*x))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        data["singularValues"] = json!(sv);
    }
    lines.push("Drawn: one cell per entry, row 1 at the top; blue = negative, orange = positive, intensity ∝ |a| / max |a|; values printed when the cells are large enough.".into());

    let canvas = cx.canvas().map(|mut c| {
        let ts = c.ts;
        let top = 22.0 * ts;
        let pad = 10.0 * ts;
        let avail_w = cx.w as f32 - 2.0 * pad;
        let avail_h = cx.h as f32 - top - pad;
        let cell = (avail_w / nc as f32).min(avail_h / nr as f32);
        let x0 = (cx.w as f32 - cell * nc as f32) / 2.0;
        let y0 = top + (avail_h - cell * nr as f32) / 2.0;
        let neg = Rgb::hex(0x6fb3ff);
        let pos = Rgb::hex(0xf09a5b);
        for i in 0..nr {
            for j in 0..nc {
                let v = a[i * nc + j];
                let t = if amax > 0.0 { (v / amax) as f32 } else { 0.0 };
                let col = if !v.is_finite() {
                    pal::WARN
                } else if t < 0.0 {
                    pal::PANEL2.mix(neg, (-t).powf(0.7))
                } else {
                    pal::PANEL2.mix(pos, t.powf(0.7))
                };
                c.rect(x0 + j as f32 * cell, y0 + i as f32 * cell, cell, cell, col);
            }
        }
        if cell >= 5.0 {
            for i in 0..=nr {
                let y = y0 + i as f32 * cell;
                c.line((x0, y), (x0 + nc as f32 * cell, y), pal::BG, 1.0);
            }
            for j in 0..=nc {
                let x = x0 + j as f32 * cell;
                c.line((x, y0), (x, y0 + nr as f32 * cell), pal::BG, 1.0);
            }
        }
        // values when they fit
        let labels: Vec<String> = a.iter().map(|v| n4(fmt::clean(*v))).collect();
        let wmax = labels.iter().map(|s| c.text_width(s)).fold(0.0, f32::max);
        if wmax < cell - 6.0 && c.text_height() < cell - 4.0 {
            for i in 0..nr {
                for j in 0..nc {
                    let s = &labels[i * nc + j];
                    c.text_centred(
                        x0 + (j as f32 + 0.5) * cell,
                        y0 + (i as f32 + 0.5) * cell,
                        s,
                        pal::INK,
                    );
                }
            }
        }
        c.title(&format!("Matrix {name} ({nr}×{nc})"));
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: None,
    })
}
