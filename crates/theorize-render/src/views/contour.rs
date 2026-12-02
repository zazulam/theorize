//! Contour plots of real functions of two variables: filled heatmap, level curves, critical
//! points.

use serde_json::json;
use theorize_math::linalg::calculus::{self, CriticalKind};
use theorize_math::ode::{self, Grid, Rect};

use super::{Ctx, Out, facts_text, func_title};
use crate::RenderError;
use crate::canvas::{LegendMark, Rgb, pal};
use crate::fmt::{self, n4, plural};

/// A dark-friendly sequential colormap (deep blue → teal → green → warm yellow).
pub fn seq(t: f64) -> Rgb {
    const STOPS: [(f64, [f64; 3]); 6] = [
        (0.0, [22.0, 24.0, 58.0]),
        (0.2, [43.0, 58.0, 122.0]),
        (0.4, [34.0, 112.0, 138.0]),
        (0.6, [52.0, 160.0, 120.0]),
        (0.8, [160.0, 200.0, 90.0]),
        (1.0, [246.0, 222.0, 120.0]),
    ];
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    for w in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if t <= b {
            let u = (t - a) / (b - a);
            let m = |k: usize| (ca[k] + (cb[k] - ca[k]) * u).round() as u8;
            return Rgb(m(0), m(1), m(2), 1.0);
        }
    }
    Rgb(246, 222, 120, 1.0)
}

pub fn render(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let g = f.real().map_err(RenderError::Eval)?;
    let h = |x: f64, y: f64| g.eval(&[x, y]);
    let r = cx.region_equal([-3.0, -3.0, 3.0, 3.0]);
    let rect = Rect::new(r[0], r[2], r[1], r[3]);
    let (gx, gy) = (
        (cx.w / 3).clamp(40, 400) as usize,
        (cx.h / 3).clamp(30, 400) as usize,
    );
    let grid = Grid::sample(h, &rect, gx, gy);
    let mut vals: Vec<f64> = grid
        .values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .collect();
    vals.sort_by(f64::total_cmp);
    let q = |p: f64| {
        vals.get(((vals.len().max(1) - 1) as f64 * p).round() as usize)
            .copied()
    };
    let (vmin, vmax) = (q(0.0).unwrap_or(0.0), q(1.0).unwrap_or(1.0));
    let (lo, hi) = (q(0.05).unwrap_or(vmin), q(0.95).unwrap_or(vmax));
    let (lo, hi) = if hi - lo > 1e-12 {
        (lo, hi)
    } else {
        (vmin - 1.0, vmax + 1.0)
    };
    // levels at evenly spaced quantiles (rounded to 2 significant figures), plus 0 when in range
    let step = (hi - lo) / 12.0;
    let mut levels: Vec<f64> = (1..=13)
        .filter_map(|k| q(k as f64 / 14.0))
        .map(|v| {
            if v == 0.0 {
                return 0.0;
            }
            let m = 10f64.powf(v.abs().log10().floor() - 1.0);
            (v / m).round() * m
        })
        .collect();
    if vmin < 0.0 && vmax > 0.0 {
        levels.push(0.0);
    }
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= 1e-9 * step.abs().max(1e-300));
    // colour by rank (histogram equalisation), so far-off extremes do not flatten the picture
    let cdf = |v: f64| -> f64 {
        if vals.len() < 2 {
            return 0.5;
        }
        let k = vals.partition_point(|x| *x < v);
        k as f64 / (vals.len() - 1) as f64
    };
    let levels: Vec<f64> = match cx.state.get("levels").and_then(|v| v.as_array()) {
        Some(a) => a.iter().filter_map(|v| v.as_f64()).collect(),
        None => levels,
    };
    let curves: Vec<(f64, Vec<ode::Curve>)> = levels
        .iter()
        .map(|&l| (l, ode::contour_lines(&grid, l, Some(&h))))
        .collect();
    let crect = calculus::Rect {
        x0: r[0],
        x1: r[2],
        y0: r[1],
        y1: r[3],
    };
    let crit = calculus::critical_points(&h, &crect, &Default::default()).ok();
    let bad = grid.values.len() - vals.len();

    let (sig, params, pj) = func_title(f, cx.env);
    let title = if params.is_empty() {
        format!("Contours of {sig}")
    } else {
        format!("Contours of {sig} with {params}")
    };
    let cps = crit.as_ref().map(|c| c.points.clone()).unwrap_or_default();
    let count = |k: CriticalKind| cps.iter().filter(|p| p.kind == k).count();
    let mut lines = vec![format!(
        "{title} on {}: values from ≈ {} to ≈ {} (sampled on a {gx}×{gy} grid); {} — {} minima, {} maxima, {} saddle points, {} degenerate.",
        fmt::region(r),
        n4(vmin),
        n4(vmax),
        plural(cps.len(), "critical point"),
        count(CriticalKind::Min),
        count(CriticalKind::Max),
        count(CriticalKind::Saddle),
        count(CriticalKind::Degenerate),
    )];
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    lines.push(format!(
        "Contour levels ({}, at evenly spaced quantiles of the sampled values, rounded): {}.",
        levels.len(),
        curves
            .iter()
            .map(|(l, c)| format!("{} ({})", n4(fmt::clean(*l)), plural(c.len(), "curve")))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if !cps.is_empty() {
        lines.push(
            "Critical points (Newton on ∇f = 0 from a seed grid, classified by the Hessian):"
                .into(),
        );
        for p in &cps {
            lines.push(format!(
                "- ({}, {}): {}, f ≈ {}, Hessian eigenvalues ≈ {}, {}",
                n4(fmt::clean(p.x)),
                n4(fmt::clean(p.y)),
                match p.kind {
                    CriticalKind::Min => "local minimum",
                    CriticalKind::Max => "local maximum",
                    CriticalKind::Saddle => "saddle",
                    CriticalKind::Degenerate => "degenerate (Hessian test inconclusive)",
                },
                n4(fmt::clean(p.f)),
                n4(fmt::clean(p.eigenvalues[0])),
                n4(fmt::clean(p.eigenvalues[1]))
            ));
        }
        if let Some(c) = &crit
            && c.total > c.points.len()
        {
            lines.push(format!(
                "Warning: {} critical points found, {} listed (a curve of critical points?).",
                c.total,
                c.points.len()
            ));
        }
    }
    if bad > 0 {
        lines.push(format!("Warning: {bad} grid samples are undefined."));
    }
    lines.push("Drawn: heatmap (dark blue = low → yellow = high, coloured by rank among the samples so equal colour steps hold equal areas), contour lines (dark; the zero level white), critical points (green = min, red = max, amber × = saddle).".into());
    let data = json!({
        "params": pj,
        "min": vmin, "max": vmax,
        "levels": levels,
        "curves": curves.iter().map(|(l, c)| json!({"level": l, "count": c.len()})).collect::<Vec<_>>(),
        "criticalPoints": cps,
        "undefinedSamples": bad,
    });

    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        // heatmap: the function at every pixel centre
        let ky = (fr.y1 - fr.y0) / fr.ph;
        c.pixels(|px, py| {
            let x = fr.x0 + (px as f64 + 0.5) * fr.upp();
            let y = fr.y1 - (py as f64 + 0.5) * ky;
            let v = h(x, y);
            if v.is_finite() {
                seq(cdf(v)).mix(pal::BG, 0.15)
            } else {
                pal::PANEL2
            }
        });
        c.axes(&fr);
        for (l, cs) in &curves {
            let zero = *l == 0.0;
            for cv in cs {
                let pts: Vec<(f32, f32)> = cv.points.iter().map(|p| fr.s(*p)).collect();
                if zero {
                    c.polyline(&pts, pal::INK.alpha(0.9), 1.8, None);
                } else {
                    c.polyline(&pts, pal::BG.alpha(0.55), 1.2, None);
                }
            }
        }
        for p in &cps {
            let (x, y) = fr.s([p.x, p.y]);
            match p.kind {
                CriticalKind::Min => c.circle(x, y, 6.0, Some(pal::STABLE), Some((pal::BG, 2.0))),
                CriticalKind::Max => c.circle(x, y, 6.0, Some(pal::UNSTABLE), Some((pal::BG, 2.0))),
                CriticalKind::Saddle => {
                    c.cross(x, y, 6.5, pal::BG, 6.0);
                    c.cross(x, y, 6.0, pal::WARN, 3.0);
                }
                CriticalKind::Degenerate => {
                    c.circle(x, y, 6.0, Some(pal::BG), Some((pal::INK, 2.5)))
                }
            }
        }
        c.title(&title);
        let mut legend = vec![];
        if count(CriticalKind::Min) > 0 {
            legend.push((LegendMark::Filled(pal::STABLE), "minimum"));
        }
        if count(CriticalKind::Max) > 0 {
            legend.push((LegendMark::Filled(pal::UNSTABLE), "maximum"));
        }
        if count(CriticalKind::Saddle) > 0 {
            legend.push((LegendMark::Cross(pal::WARN), "saddle"));
        }
        legend.push((LegendMark::Square(seq(0.0)), "low"));
        legend.push((LegendMark::Square(seq(1.0)), "high"));
        c.legend(&legend);
        c
    });
    Ok(Out {
        canvas,
        facts: facts_text(lines),
        data,
        region: Some(r),
    })
}
