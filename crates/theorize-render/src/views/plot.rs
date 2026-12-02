//! Graphs of real functions, cobwebs of 1-D maps, and parametrised curves.

use serde_json::json;
use theorize_math::ode;

use super::{Ctx, Out, facts_text, func_title};
use crate::RenderError;
use crate::canvas::{Canvas, Frame, LegendMark, pal};
use crate::fmt::{self, n4, plural, pt};

/// Robust y-range of samples: 1%–99% quantiles, widened to include 0 when close, padded.
fn y_range(ys: &[f64]) -> (f64, f64) {
    let mut v: Vec<f64> = ys.iter().copied().filter(|y| y.is_finite()).collect();
    if v.is_empty() {
        return (-1.0, 1.0);
    }
    v.sort_by(f64::total_cmp);
    let q = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    let (mut lo, mut hi) = (q(0.01), q(0.99));
    let (mn, mx) = (v[0], v[v.len() - 1]);
    // keep the true extremes unless they are far outliers
    if mx - mn < 3.0 * (hi - lo).max(1e-300) {
        lo = mn;
        hi = mx;
    }
    if hi - lo < 1e-9 * lo.abs().max(1.0) {
        lo -= 1.0;
        hi += 1.0;
    }
    if lo > 0.0 && lo < 0.25 * (hi - lo) {
        lo = 0.0;
    }
    if hi < 0.0 && -hi < 0.25 * (hi - lo) {
        hi = 0.0;
    }
    let pad = 0.08 * (hi - lo);
    (lo - pad, hi + pad)
}

fn x_range(cx: &Ctx, default: (f64, f64)) -> (f64, f64) {
    if let Some(r) = cx.region_explicit() {
        return (r[0], r[2]);
    }
    if let Some(cam) = cx.state.get("camera") {
        let span = cam.get("span").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if span > 0.0 && span.is_finite() {
            let c = cam.get("cx").and_then(|v| v.as_f64()).unwrap_or(0.0);
            return (c - span / 2.0, c + span / 2.0);
        }
    }
    default
}

/// Local extrema of samples, refined by golden-section search.
fn extrema<F: Fn(f64) -> f64>(g: &F, xs: &[f64], ys: &[f64]) -> Vec<(f64, f64, bool)> {
    let mut out = Vec::new();
    for k in 1..xs.len().saturating_sub(1) {
        let (a, b, c) = (ys[k - 1], ys[k], ys[k + 1]);
        if !(a.is_finite() && b.is_finite() && c.is_finite()) {
            continue;
        }
        let max = b > a && b >= c;
        let min = b < a && b <= c;
        if !(max || min) {
            continue;
        }
        let sgn = if max { -1.0 } else { 1.0 };
        let h = |x: f64| sgn * g(x);
        let (mut lo, mut hi) = (xs[k - 1], xs[k + 1]);
        let gr = 0.618_033_988_749_895;
        for _ in 0..60 {
            let m1 = hi - gr * (hi - lo);
            let m2 = lo + gr * (hi - lo);
            if h(m1) < h(m2) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        let x = 0.5 * (lo + hi);
        let y = g(x);
        if y.is_finite() {
            out.push((x, y, max));
        }
    }
    out
}

fn graph_polyline(fr: &Frame, xs: &[f64], ys: &[f64]) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity(xs.len());
    let h = fr.ph as f32;
    let mut prev: Option<(f32, f32)> = None;
    for (x, y) in xs.iter().zip(ys) {
        if !y.is_finite() {
            pts.push((f32::NAN, f32::NAN));
            prev = None;
            continue;
        }
        let p = (fr.sx(*x), fr.sy(*y).clamp(-4.0 * h, 5.0 * h));
        if let Some(q) = prev
            && (p.1 - q.1).abs() > 1.5 * h
        {
            pts.push((f32::NAN, f32::NAN));
        }
        pts.push(p);
        prev = Some(p);
    }
    pts
}

pub fn plot(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let g = f.real().map_err(RenderError::Eval)?;
    let h = |x: f64| g.eval(&[x]);
    let default = if f.kind == theorize_native::FuncKind::Map {
        // a map's interesting range is where its orbits live
        let orbit = ode::orbit(h, cx.f64("x0").unwrap_or(0.1), 200);
        let fin: Vec<f64> = orbit.into_iter().filter(|v| v.abs() < 1e6).collect();
        let lo = fin.iter().copied().fold(0.0, f64::min);
        let hi = fin.iter().copied().fold(1.0, f64::max);
        let pad = 0.1 * (hi - lo);
        (lo - pad, hi + pad)
    } else {
        (-5.0, 5.0)
    };
    let (x0, x1) = x_range(cx, default);
    let n = (cx.w as usize * 2).clamp(200, 4000);
    let xs: Vec<f64> = (0..n)
        .map(|i| x0 + (x1 - x0) * i as f64 / (n - 1) as f64)
        .collect();
    let ys: Vec<f64> = xs.iter().map(|x| h(*x)).collect();
    let (y0, y1) = match cx.region_explicit() {
        Some(r) => (r[1], r[3]),
        None => y_range(&ys),
    };
    let r = [x0, y0, x1, y1];
    let bad = ys.iter().filter(|y| !y.is_finite()).count();
    let zeros = ode::real_roots(h, x0, x1, 400, 1e-10);
    let ext = extrema(&h, &xs, &ys);
    let fin: Vec<f64> = ys.iter().copied().filter(|y| y.is_finite()).collect();
    let (mn, mx) = (
        fin.iter().copied().fold(f64::INFINITY, f64::min),
        fin.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let (sig, params, pj) = func_title(f, cx.env);
    let what = if f.kind == theorize_native::FuncKind::Map {
        "Graph of the map"
    } else {
        "Graph of"
    };
    let title = if params.is_empty() {
        format!("{what} {sig}")
    } else {
        format!("{what} {sig} with {params}")
    };
    let mut lines = vec![format!(
        "{title} for x ∈ [{}, {}] (view y ∈ [{}, {}]): {}, {}.",
        n4(x0),
        n4(x1),
        n4(y0),
        n4(y1),
        plural(zeros.len(), "zero"),
        plural(ext.len(), "local extremum").replace("extremums", "extrema")
    )];
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    if !fin.is_empty() {
        lines.push(format!(
            "Sampled range ({n} samples): min ≈ {}, max ≈ {}.",
            n4(mn),
            n4(mx)
        ));
    }
    if !zeros.is_empty() {
        lines.push(format!(
            "Zeros (sign changes refined by bisection, plus touching zeros): {}.",
            zeros
                .iter()
                .take(40)
                .map(|z| format!("x ≈ {}", n4(fmt::clean(*z))))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (x, y, max) in ext.iter().take(40) {
        lines.push(format!(
            "- local {} at ({}, {})",
            if *max { "maximum" } else { "minimum" },
            n4(fmt::clean(*x)),
            n4(fmt::clean(*y))
        ));
    }
    if bad > 0 {
        lines.push(format!(
            "Warning: {bad} of {n} samples are undefined or infinite (poles or domain gaps; the curve is broken there)."
        ));
    }
    lines.push("Drawn: the graph (sky blue), zeros (white rings), extrema (amber dots).".into());

    let data = json!({
        "params": pj,
        "xRange": [x0, x1],
        "yView": [y0, y1],
        "min": mn, "max": mx,
        "zeros": zeros,
        "extrema": ext.iter().map(|(x, y, m)| json!({"x": x, "y": y, "kind": if *m {"max"} else {"min"}})).collect::<Vec<_>>(),
        "undefinedSamples": bad,
    });

    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        c.axes(&fr);
        let pts = graph_polyline(&fr, &xs, &ys);
        c.polyline(&pts, pal::BG.alpha(0.6), 5.0, None);
        c.polyline(&pts, pal::ACCENT, 2.4, None);
        for z in &zeros {
            let (x, y) = fr.s([*z, 0.0]);
            c.circle(x, y, 4.5, Some(pal::BG), Some((pal::INK, 2.0)));
        }
        for (x, y, _) in &ext {
            let (x, y) = fr.s([*x, *y]);
            c.circle(x, y, 4.0, Some(pal::WARN), Some((pal::BG, 1.5)));
        }
        c.title(&title);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    })
}

pub fn cobweb(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let g = f.real().map_err(RenderError::Eval)?;
    let h = |x: f64| g.eval(&[x]);
    let x0 = cx.f64("x0").unwrap_or(0.1);
    let n = cx.f64("n").unwrap_or(60.0).clamp(1.0, 5000.0) as usize;
    let orbit = ode::orbit(h, x0, n);
    let web = ode::cobweb(h, x0, n);
    // region: the orbit's hull (and [0, 1] when it lies inside it), square
    let r = if cx.region_explicit().is_some() || cx.state.get("camera").is_some() {
        cx.region_equal([0.0, 0.0, 1.0, 1.0])
    } else {
        let fin: Vec<f64> = orbit.iter().copied().filter(|v| v.abs() < 1e6).collect();
        let mut lo = fin.iter().copied().fold(x0, f64::min);
        let mut hi = fin.iter().copied().fold(x0, f64::max);
        if lo >= -0.5 && hi <= 1.5 {
            lo = lo.min(0.0);
            hi = hi.max(1.0);
        }
        if hi - lo < 1e-6 {
            lo -= 1.0;
            hi += 1.0;
        }
        let pad = 0.08 * (hi - lo);
        cx.region_equal([lo - pad, lo - pad, hi + pad, hi + pad])
    };
    let (lo, hi) = (r[0], r[2]);
    let fixed: Vec<(f64, f64)> = ode::real_roots(|x| h(x) - x, lo, hi, 400, 1e-10)
        .into_iter()
        .map(|x| {
            let e = 1e-6 * x.abs().max(1.0);
            (x, (h(x + e) - h(x - e)) / (2.0 * e))
        })
        .collect();
    let period = ode::detect_period(h, x0, 1000, 64, 1e-9);
    let lyap = ode::lyapunov_exponent(h, x0, 1000, 2000);
    let diverged = orbit.len() < n + 1 || orbit.last().is_some_and(|v| v.abs() > 1e6);

    let (sig, params, pj) = func_title(f, cx.env);
    let title = if params.is_empty() {
        format!("Cobweb of {sig}")
    } else {
        format!("Cobweb of {sig} with {params}")
    };
    let first: Vec<String> = orbit.iter().take(8).map(|v| n4(*v)).collect();
    let fate = if diverged {
        "the orbit diverges".to_owned()
    } else if let Some(p) = period {
        if p == 1 {
            let lim = ode::orbit(h, x0, 1000).last().copied().unwrap_or(f64::NAN);
            format!("the orbit converges to the fixed point x* ≈ {}", n4(lim))
        } else {
            let tail = ode::orbit(h, x0, 1000 + p);
            let cyc: Vec<String> = tail[tail.len() - p..].iter().map(|v| n4(*v)).collect();
            format!(
                "the orbit settles on a period-{p} cycle {{{}}}",
                cyc.join(", ")
            )
        }
    } else {
        "no period ≤ 64 detected after 1000 iterations (chaotic or slowly converging)".to_owned()
    };
    let mut lines = vec![format!(
        "{title}: orbit from x₀ = {}, {n} iterations drawn on {}; {fate}.",
        n4(x0),
        fmt::region(r)
    )];
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    lines.push(format!("First iterates: {}.", first.join(", ")));
    lines.push(format!(
        "Fixed points of the map in view ({}; roots of f(x) − x): {}",
        fixed.len(),
        if fixed.is_empty() {
            "none.".to_owned()
        } else {
            fixed
                .iter()
                .map(|(x, d)| {
                    format!(
                        "x* ≈ {} with f′(x*) ≈ {} ({})",
                        n4(fmt::clean(*x)),
                        n4(*d),
                        if d.abs() < 1.0 - 1e-9 {
                            "attracting"
                        } else if d.abs() > 1.0 + 1e-9 {
                            "repelling"
                        } else {
                            "neutral"
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
                + "."
        }
    ));
    if let Some(l) = lyap {
        lines.push(format!(
            "Lyapunov exponent along the orbit ≈ {} ({}; 2000 iterations after 1000 transient).",
            fmt::num(l, 3),
            if l > 1e-3 {
                "positive: chaotic"
            } else if l < -1e-3 {
                "negative: attracting"
            } else {
                "near zero"
            }
        ));
    }
    lines.push(
        "Drawn: graph of f (sky blue), diagonal y = x (grey dashed), cobweb path (amber, fading in from the start), x₀ (white ring), fixed points (green = attracting, red = repelling)."
            .into(),
    );
    let data = json!({
        "params": pj,
        "x0": x0,
        "iterations": n,
        "orbit": orbit.iter().take(200).collect::<Vec<_>>(),
        "fixedPoints": fixed.iter().map(|(x, d)| json!({"x": x, "derivative": d})).collect::<Vec<_>>(),
        "period": period,
        "lyapunov": lyap,
        "diverged": diverged,
    });

    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        c.axes(&fr);
        let ds = [fr.s([r[0], r[0]]), fr.s([r[2], r[2]])];
        c.polyline(&ds, pal::MUTED.alpha(0.6), 1.3, Some(&[6.0, 5.0]));
        let m = (cx.w as usize * 2).clamp(200, 3000);
        let xs: Vec<f64> = (0..m)
            .map(|i| r[0] + (r[2] - r[0]) * i as f64 / (m - 1) as f64)
            .collect();
        let ys: Vec<f64> = xs.iter().map(|x| h(*x)).collect();
        let pts = graph_polyline(&fr, &xs, &ys);
        c.polyline(&pts, pal::ACCENT, 2.4, None);
        let k = web.len().max(2) as f32;
        for (i, w) in web.windows(2).enumerate() {
            let a = 0.35 + 0.65 * (1.0 - i as f32 / k).powf(0.5);
            c.line(fr.s(w[0]), fr.s(w[1]), pal::WARN.alpha(a), 1.4);
        }
        for (x, d) in &fixed {
            let (px, py) = fr.s([*x, *x]);
            let col = if d.abs() < 1.0 {
                pal::STABLE
            } else {
                pal::UNSTABLE
            };
            if d.abs() < 1.0 {
                c.circle(px, py, 5.0, Some(col), Some((pal::BG, 1.5)));
            } else {
                c.circle(px, py, 5.0, Some(pal::BG), Some((col, 2.5)));
            }
        }
        let (px, py) = fr.s([x0, 0.0]);
        c.circle(px, py, 5.0, Some(pal::BG), Some((pal::INK, 2.0)));
        c.title(&title);
        c.legend(&[
            (LegendMark::Line(pal::ACCENT, 2.5), "y = f(x)"),
            (LegendMark::Dashed(pal::MUTED, 1.5), "y = x"),
            (LegendMark::Line(pal::WARN, 1.5), "orbit"),
        ]);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    })
}

pub fn curve(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let g = f.vector().map_err(RenderError::Eval)?;
    let t0 = cx.f64("t0").unwrap_or(0.0);
    let t1 = cx.f64("t1").unwrap_or(std::f64::consts::TAU);
    let n = 2000usize;
    let dim = g.dim();
    let raw: Vec<Vec<f64>> = (0..n)
        .map(|i| g.eval(&[t0 + (t1 - t0) * i as f64 / (n - 1) as f64]))
        .collect();
    // 3-D curves: oblique (cabinet) projection
    let proj = |v: &[f64]| -> [f64; 2] {
        match v.len() {
            0 => [f64::NAN, f64::NAN],
            1 => [v[0], 0.0],
            2 => [v[0], v[1]],
            _ => [v[0] - 0.35 * v[2] * 0.866, v[1] - 0.35 * v[2] * 0.5],
        }
    };
    let pts: Vec<[f64; 2]> = raw.iter().map(|v| proj(v)).collect();
    let fin: Vec<[f64; 2]> = pts
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    let (mut bx0, mut by0, mut bx1, mut by1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for p in &fin {
        bx0 = bx0.min(p[0]);
        by0 = by0.min(p[1]);
        bx1 = bx1.max(p[0]);
        by1 = by1.max(p[1]);
    }
    if fin.is_empty() {
        (bx0, by0, bx1, by1) = (-1.0, -1.0, 1.0, 1.0);
    }
    let pad = 0.1 * (bx1 - bx0).max(by1 - by0).max(1e-6);
    let r = cx.region_equal([bx0 - pad, by0 - pad, bx1 + pad, by1 + pad]);
    let length: f64 = raw
        .windows(2)
        .map(|w| {
            w[0].iter()
                .zip(&w[1])
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .filter(|d| d.is_finite())
        .sum();
    let closed = raw.first().zip(raw.last()).is_some_and(|(a, b)| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>()
            .sqrt()
            < 1e-6 * length.max(1e-300)
    });
    let (sig, params, pj) = func_title(f, cx.env);
    let title = if params.is_empty() {
        format!("Curve {sig}")
    } else {
        format!("Curve {sig} with {params}")
    };
    let mut lines = vec![format!(
        "{title} in ℝ{} for t ∈ [{}, {}]: {}, arc length ≈ {}; starts at {} and ends at {}.",
        match dim {
            2 => "²".to_owned(),
            3 => "³ (drawn in an oblique projection: x right, y up, z receding at 30°, scale 0.35)"
                .to_owned(),
            d => format!("^{d}"),
        },
        n4(t0),
        n4(t1),
        if closed { "closed" } else { "not closed" },
        n4(length),
        raw.first().map(|v| vec_str(v)).unwrap_or_default(),
        raw.last().map(|v| vec_str(v)).unwrap_or_default(),
    )];
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    if !fin.is_empty() {
        lines.push(format!(
            "Bounding box (drawn coordinates): x ∈ [{}, {}], y ∈ [{}, {}].",
            n4(bx0),
            n4(bx1),
            n4(by0),
            n4(by1)
        ));
    }
    if fin.len() < n {
        lines.push(format!(
            "Warning: {} of {n} samples are undefined.",
            n - fin.len()
        ));
    }
    lines.push("Drawn: the curve (sky blue), start (white ring) and arrows in the direction of increasing t.".into());
    let data = json!({
        "params": pj,
        "t": [t0, t1],
        "dim": dim,
        "closed": closed,
        "length": length,
        "bbox": [bx0, by0, bx1, by1],
        "start": raw.first(),
        "end": raw.last(),
    });
    let canvas = cx.canvas().map(|mut c: Canvas| {
        let fr = cx.frame(r);
        c.axes(&fr);
        let sp: Vec<(f32, f32)> = pts.iter().map(|p| fr.s(*p)).collect();
        c.polyline(&sp, pal::BG.alpha(0.6), 5.0, None);
        c.polyline(&sp, pal::ACCENT, 2.4, None);
        for k in [n / 8, 3 * n / 8, 5 * n / 8, 7 * n / 8] {
            if k + 1 < sp.len() {
                let d = (sp[k + 1].0 - sp[k - 1].0, sp[k + 1].1 - sp[k - 1].1);
                c.arrowhead(sp[k], d, 10.0, pal::ACCENT);
            }
        }
        if let Some(p) = pts.first() {
            let (x, y) = fr.s(*p);
            c.circle(x, y, 5.0, Some(pal::BG), Some((pal::INK, 2.0)));
        }
        c.title(&title);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    })
}

fn vec_str(v: &[f64]) -> String {
    if v.len() == 2 {
        return pt([v[0], v[1]]);
    }
    format!(
        "({})",
        v.iter()
            .map(|x| n4(fmt::clean(*x)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
