//! Domain colouring of complex functions (v1's "Enhanced" style).

use num_complex::Complex64 as C;
use serde_json::json;
use theorize_math::complex::{self as cx_math, SingularityKind, SingularityOptions};
use theorize_math::ode::Rect;

use super::{Ctx, Out, facts_text, func_title};
use crate::RenderError;
use crate::canvas::{LegendMark, Rgb, pal};
use crate::fmt::{self, n4, plural};

fn fract(x: f64) -> f64 {
    x - x.floor()
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// v1's `hue`: `0.5 + 0.5 cos(2π(h − (0, 1/3, 2/3)))`.
fn hue(h: f64) -> [f64; 3] {
    let t = std::f64::consts::TAU;
    [
        0.5 + 0.5 * (t * h).cos(),
        0.5 + 0.5 * (t * (h - 1.0 / 3.0)).cos(),
        0.5 + 0.5 * (t * (h - 2.0 / 3.0)).cos(),
    ]
}

/// Zeros and poles in `rect`. The grid search in `theorize-math` compares neighbouring samples
/// strictly, so a zero exactly midway between two grid lines of a symmetric function (common:
/// `z² − 1` on a centred view) ties and is missed. Searching two slightly offset, irrationally
/// shifted grids and merging the results avoids those ties.
fn singularities(f: &dyn Fn(C) -> C, rect: &Rect) -> Vec<cx_math::Singularity> {
    let (w, h) = (rect.width(), rect.height());
    let mut out: Vec<cx_math::Singularity> = Vec::new();
    for (n, ox, oy) in [(84usize, 0.371, 0.229), (97, 0.613, 0.457)] {
        let ny = ((n as f64) * h / w.max(h)).round().max(8.0) as usize;
        let nx = ((n as f64) * w / w.max(h)).round().max(8.0) as usize;
        let (dx, dy) = (w / (nx - 1) as f64, h / (ny - 1) as f64);
        let r = Rect::new(
            rect.x_min - ox * dx,
            rect.x_max + (1.0 - ox) * dx,
            rect.y_min - oy * dy,
            rect.y_max + (1.0 - oy) * dy,
        );
        let opts = SingularityOptions {
            nx: nx + 1,
            ny: ny + 1,
            ..Default::default()
        };
        for s in cx_math::zeros_and_poles(f, &r, &opts) {
            let inside = rect.contains(s.z.re, s.z.im);
            let dup = out.iter().any(|q| (q.z - s.z).norm() < 1e-6 * w.max(h));
            if inside && !dup {
                out.push(s);
            }
        }
    }
    out.sort_by(|a, b| a.z.re.total_cmp(&b.z.re).then(a.z.im.total_cmp(&b.z.im)));
    out
}

pub fn render(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let g = f.complex().map_err(RenderError::Eval)?;
    let r = cx.region_equal([-2.0, -2.0, 2.0, 2.0]);
    let rect = Rect::new(r[0], r[2], r[1], r[3]);
    let sing = singularities(&|z| g.eval(z), &rect);
    let zeros: Vec<_> = sing
        .iter()
        .filter(|s| s.kind == SingularityKind::Zero)
        .collect();
    let poles: Vec<_> = sing
        .iter()
        .filter(|s| s.kind == SingularityKind::Pole)
        .collect();

    let (sig, params, pj) = func_title(f, cx.env);
    let title = if params.is_empty() {
        format!("Domain colouring of {sig}")
    } else {
        format!("Domain colouring of {sig} with {params}")
    };
    let order_word = |k: u32, zero: bool| match (k, zero) {
        (1, true) => "simple".to_owned(),
        (2, true) => "double".to_owned(),
        (1, false) => "simple".to_owned(),
        (k, true) => format!("multiplicity {k}"),
        (k, false) => format!("order {k}"),
    };
    let list = |v: &[&cx_math::Singularity], zero: bool| -> String {
        v.iter()
            .map(|s| {
                let mut t = format!("z = {} ({}", fmt::complex(s.z), order_word(s.order, zero));
                if let Some(res) = s.residue {
                    t.push_str(&format!(", residue ≈ {}", fmt::complex(res)));
                }
                t.push(')');
                t
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    let section = |v: &[&cx_math::Singularity], zero: bool, word: &str| -> String {
        if v.is_empty() {
            format!("no {word}s")
        } else {
            format!("{} — {}", plural(v.len(), word), list(v, zero))
        }
    };
    let mut lines = vec![format!(
        "{title} on {} (Re z by Im z): {}. {}.",
        fmt::region(r),
        section(&zeros, true, "zero"),
        section(&poles, false, "pole")
    )];
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    let zsum: u32 = zeros.iter().map(|s| s.order).sum();
    let psum: u32 = poles.iter().map(|s| s.order).sum();
    lines.push(format!(
        "Counted with multiplicity: {zsum} zeros, {psum} poles in view (Z − P = {}).",
        zsum as i64 - psum as i64
    ));
    lines.push("Method: zeros and poles are strict local minima/maxima of log|f| on two offset grids (about 84 and 97 points across) refined by Newton on f or 1/f; orders are winding numbers of f on small circles; residues by the trapezoid rule on a circle (numeric).".into());
    lines.push("Colouring: hue = arg f(z) (red at arg 0, green at 2π/3, blue at −2π/3; hues cycle once anticlockwise around a simple zero and clockwise around a simple pole); brightness ramps up within each band where |f| doubles (log₂|f| bands); dark rays every 30° of arg; undefined or huge values (|f| > 10³⁰) are pale grey. Zeros are marked with white rings, poles with white ×.".into());
    let data = json!({
        "params": pj,
        "zeros": zeros.iter().map(|s| json!({"z": [s.z.re, s.z.im], "order": s.order})).collect::<Vec<_>>(),
        "poles": poles.iter().map(|s| json!({"z": [s.z.re, s.z.im], "order": s.order, "residue": s.residue.map(|r| [r.re, r.im])})).collect::<Vec<_>>(),
        "method": "log-modulus+newton",
    });

    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        let (w, h) = (cx.w as usize, cx.h as usize);
        let ky = (fr.y1 - fr.y0) / fr.ph;
        let mut hs = vec![f64::NAN; w * h];
        let mut lm = vec![f64::NAN; w * h];
        for j in 0..h {
            let y = fr.y1 - (j as f64 + 0.5) * ky;
            for i in 0..w {
                let x = fr.x0 + (i as f64 + 0.5) * fr.upp();
                let v = g.eval(C::new(x, y));
                let m = v.norm();
                if m.is_finite() && m <= 1e30 {
                    hs[j * w + i] = v.im.atan2(v.re) / std::f64::consts::TAU;
                    lm[j * w + i] = m.max(1e-30).log2();
                }
            }
        }
        // fwidth(v) ≈ |∂x v| + |∂y v| from forward differences (backward at the edges)
        let fw = |a: &[f64], i: usize, j: usize, map: &dyn Fn(f64) -> f64| -> f64 {
            let at = |i: usize, j: usize| map(a[j * w + i]);
            let v = at(i, j);
            let dx = if i + 1 < w {
                at(i + 1, j) - v
            } else {
                v - at(i - 1, j)
            };
            let dy = if j + 1 < h {
                at(i, j + 1) - v
            } else {
                v - at(i, j - 1)
            };
            let s = dx.abs() + dy.abs();
            if s.is_finite() { s } else { 0.0 }
        };
        let id = |x: f64| x;
        let shift = |x: f64| fract(x + 0.5);
        let mut cols = vec![Rgb(245, 245, 245, 1.0); w * h];
        for j in 0..h {
            for i in 0..w {
                let k = j * w + i;
                let hh = hs[k];
                if !hh.is_finite() {
                    continue;
                }
                let base = hue(hh);
                let m = fract(lm[k]);
                let wh = fw(&hs, i, j, &id).min(fw(&hs, i, j, &shift));
                let dh = (fract(hh * 12.0 + 0.5) - 0.5).abs();
                let lh = 1.0 - smoothstep(0.0, 1.4 * wh * 12.0 + 1e-5, dh);
                let b = 0.55 + 0.45 * m;
                let dark = 1.0 - 0.7 * lh * 0.55;
                let ch = |x: f64| (x * b * dark * 255.0).round().clamp(0.0, 255.0) as u8;
                cols[k] = Rgb(ch(base[0]), ch(base[1]), ch(base[2]), 1.0);
            }
        }
        c.put(&cols);
        // light axes over the colouring
        if fr.x0 <= 0.0 && fr.x1 >= 0.0 {
            let x = fr.sx(0.0);
            c.line((x, 0.0), (x, cx.h as f32), pal::BG.alpha(0.35), 1.0);
        }
        if fr.y0 <= 0.0 && fr.y1 >= 0.0 {
            let y = fr.sy(0.0);
            c.line((0.0, y), (cx.w as f32, y), pal::BG.alpha(0.35), 1.0);
        }
        for s in &sing {
            let (x, y) = fr.s([s.z.re, s.z.im]);
            match s.kind {
                SingularityKind::Zero => {
                    c.circle(x, y, 7.0, None, Some((pal::BG, 4.5)));
                    c.circle(x, y, 7.0, None, Some((pal::INK, 2.2)));
                }
                SingularityKind::Pole => {
                    c.cross(x, y, 7.0, pal::BG, 5.5);
                    c.cross(x, y, 6.5, pal::INK, 2.4);
                }
            }
        }
        c.title(&title);
        let mut legend = vec![];
        if !zeros.is_empty() {
            legend.push((LegendMark::Hollow(pal::INK), "zero"));
        }
        if !poles.is_empty() {
            legend.push((LegendMark::Cross(pal::INK), "pole"));
        }
        c.legend(&legend);
        // axis numbers along the edges
        let (xt, xs) = crate::canvas::ticks(fr.x0, fr.x1, 8.0);
        for x in xt {
            let s = n4(x);
            let px = fr.sx(x) - c.text_width(&s) / 2.0;
            if px > 4.0 && px < cx.w as f32 - 40.0 {
                c.label(px, cx.h as f32 - c.text_height() - 6.0, &s, pal::INK);
            }
        }
        let _ = xs;
        let (yt, _) = crate::canvas::ticks(fr.y0, fr.y1, 6.0);
        for y in yt {
            let s = fmt::complex(C::new(0.0, y));
            let py = fr.sy(y) - c.text_height() / 2.0;
            if py > 30.0 && py < cx.h as f32 - 40.0 {
                c.label(6.0, py, &s, pal::INK);
            }
        }
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    })
}
