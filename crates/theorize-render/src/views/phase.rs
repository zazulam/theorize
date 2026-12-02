//! Phase planes of planar vector fields.

use serde_json::{Value as Json, json};
use theorize_math::ode::{
    self, FixedPoint, FixedPointKind, FixedPointOptions, LimitCycle, LimitCycleOptions, OdeOptions,
    Rect, Section, SeparatrixOptions, Stability, StopReason, StreamlineOptions, Trajectory2,
    TrajectoryOptions,
};

use super::{Ctx, Out, facts_text, func_title};
use crate::RenderError;
use crate::canvas::{Canvas, Frame, LegendMark, Rgb, pal};
use crate::fmt::{self, n4, plural, pt};

const SEEDS: usize = 15;
const MAX_FP: usize = 60;
const LC_SAMPLES: usize = 40;

struct Cycle {
    lc: LimitCycle,
    centre: [f64; 2],
    r_min: f64,
    r_max: f64,
    r_mean: f64,
}

struct Traj {
    start: [f64; 2],
    tr: Trajectory2,
    forward: String,
    backward: String,
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn dist_to_poly(p: [f64; 2], pts: &[[f64; 2]]) -> f64 {
    let mut best = f64::INFINITY;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        best = best.min(dist(p, [a[0] + t * dx, a[1] + t * dy]));
    }
    if pts.len() == 1 {
        best = dist(p, pts[0]);
    }
    best
}

fn stability_word(s: Stability) -> &'static str {
    match s {
        Stability::Stable => "stable",
        Stability::Unstable => "unstable",
        Stability::Neutral => "neutral",
    }
}

fn fp_colour(fp: &FixedPoint) -> Rgb {
    let c = &fp.classification;
    match (c.kind, c.stability) {
        (FixedPointKind::Saddle, _) => pal::WARN,
        (FixedPointKind::Centre | FixedPointKind::Degenerate, _) => pal::INK,
        (_, Stability::Stable) => pal::STABLE,
        (_, Stability::Unstable) => pal::UNSTABLE,
        _ => pal::INK,
    }
}

fn fp_line(fp: &FixedPoint) -> String {
    let c = &fp.classification;
    let mut s = format!(
        "{}: {}, λ ≈ {} (trace ≈ {}, det ≈ {})",
        pt(fp.point),
        c.label,
        fmt::eig_pair(c.eigenvalues),
        n4(fmt::clean(c.trace)),
        n4(fmt::clean(c.det))
    );
    if c.rotation != 0 {
        s.push_str(if c.rotation > 0 {
            ", turning anticlockwise"
        } else {
            ", turning clockwise"
        });
    }
    if c.kind == FixedPointKind::Saddle
        && let (Some(u), Some(v)) = (c.eigenvectors[0], c.eigenvectors[1])
    {
        s.push_str(&format!(
            ", unstable direction {}, stable direction {}",
            pt(u),
            pt(v)
        ));
    }
    if !c.hyperbolic {
        s.push_str(" — not hyperbolic: the linearisation does not decide the local behaviour");
    }
    s
}

fn fp_json(fp: &FixedPoint) -> Json {
    let c = &fp.classification;
    json!({
        "point": fp.point,
        "kind": c.kind,
        "stability": c.stability,
        "label": c.label,
        "eigenvalues": c.eigenvalues.iter().map(|z| [z.re, z.im]).collect::<Vec<_>>(),
        "eigenvectors": c.eigenvectors,
        "trace": c.trace,
        "det": c.det,
        "rotation": c.rotation,
        "hyperbolic": c.hyperbolic,
        "residual": fp.residual,
    })
}

/// Describe where one end of a trajectory goes.
fn fate(
    tr: &Trajectory2,
    forward: bool,
    fps: &[FixedPoint],
    cycles: &[Cycle],
    span: f64,
    view: &Rect,
) -> String {
    let (stop, pts, t_end): (Option<StopReason>, Vec<[f64; 2]>, f64) = if forward {
        (
            tr.stop_forward,
            tr.points[tr.start_index..].to_vec(),
            *tr.t.last().unwrap_or(&0.0),
        )
    } else {
        let mut p = tr.points[..=tr.start_index].to_vec();
        p.reverse();
        (tr.stop_backward, p, *tr.t.first().unwrap_or(&0.0))
    };
    let Some(stop) = stop else {
        return "not integrated".into();
    };
    let last = *pts.last().unwrap_or(&[f64::NAN, f64::NAN]);
    let near_fp = fps
        .iter()
        .map(|f| (dist(f.point, last), f))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let tol = 0.01 * span;
    match stop {
        StopReason::Stalled | StopReason::Finished => {
            if let Some((d, f)) = near_fp
                && d < tol
            {
                let verb = if stop == StopReason::Stalled {
                    "comes to rest at"
                } else if forward {
                    "approaches"
                } else {
                    "tends to"
                };
                return format!(
                    "{verb} the fixed point {} ({})",
                    pt(f.point),
                    f.classification.label
                );
            }
            for c in cycles {
                // the tail (last quarter) must hug the cycle
                let tail = &pts[pts.len() * 3 / 4..];
                let dmax = tail
                    .iter()
                    .map(|p| dist_to_poly(*p, &c.lc.orbit))
                    .fold(0.0, f64::max);
                if dmax < tol {
                    let on_start = dist_to_poly(pts[0], &c.lc.orbit) < 1e-3 * span;
                    return if on_start {
                        format!(
                            "lies on the {} limit cycle around {}",
                            stability_word(c.lc.stability),
                            pt(c.centre)
                        )
                    } else {
                        format!(
                            "approaches the {} limit cycle around {}",
                            stability_word(c.lc.stability),
                            pt(c.centre)
                        )
                    };
                }
            }
            // closed orbit? (e.g. around a centre)
            if let Some(tp) = closed_orbit(
                &pts,
                if forward {
                    &tr.t[tr.start_index..]
                } else {
                    &[]
                },
                span,
            ) {
                return format!(
                    "appears periodic: returns to its start after t ≈ {}",
                    n4(tp)
                );
            }
            if stop == StopReason::Stalled {
                format!("comes to rest near {}", pt(last))
            } else {
                let where_ = if view.contains(last[0], last[1]) {
                    "inside"
                } else {
                    "outside"
                };
                format!(
                    "still moving at t = {}; ends at {} ({where_} the view)",
                    n4(t_end),
                    pt(last)
                )
            }
        }
        StopReason::LeftDomain => format!(
            "escapes: leaves the computation box (4× the view) at t ≈ {}",
            n4(t_end)
        ),
        StopReason::BlewUp => format!("blows up (|state| > 10¹²) at t ≈ {}", n4(t_end)),
        StopReason::StepTooSmall => format!(
            "the step size underflowed at t ≈ {} (blow-up in finite time or stiffness)",
            n4(t_end)
        ),
        StopReason::MaxSteps => format!("stopped at the step limit at t ≈ {}", n4(t_end)),
        StopReason::Undefined => "the field is undefined along it".into(),
        StopReason::InvalidInput => "invalid start".into(),
        StopReason::HitEvent { .. } => "stopped at an event".into(),
    }
}

/// Return time if a forward orbit comes back to its start after going away.
fn closed_orbit(pts: &[[f64; 2]], t: &[f64], span: f64) -> Option<f64> {
    if t.len() != pts.len() || pts.len() < 10 {
        return None;
    }
    let p0 = pts[0];
    let mut away = false;
    let reach = pts.iter().map(|p| dist(*p, p0)).fold(0.0, f64::max);
    if reach < 1e-3 * span {
        return None;
    }
    for (k, p) in pts.iter().enumerate() {
        let d = dist(*p, p0);
        if d > 0.3 * reach {
            away = true;
        } else if away && d < 2e-3 * span {
            return Some(t[k] - t[0]);
        }
    }
    None
}

pub fn render(cx: &Ctx) -> Result<Out, RenderError> {
    let f = cx.func()?;
    let field = f.field2().map_err(RenderError::Eval)?;
    let r = cx.region_equal([-3.0, -3.0, 3.0, 3.0]);
    let rect = Rect::new(r[0], r[2], r[1], r[3]);
    let span = rect.width().max(rect.height());
    let mut warnings: Vec<String> = Vec::new();

    // fixed points
    let fpo = FixedPointOptions {
        nx: SEEDS,
        ny: SEEDS,
        max_points: MAX_FP,
        ..Default::default()
    };
    let fps = ode::find_fixed_points(&field, &rect, &fpo);
    if fps.len() >= MAX_FP {
        warnings.push(format!(
            "fixed-point search capped at {MAX_FP}; there may be more"
        ));
    }

    // limit cycles: Poincaré sections on rays from each non-saddle equilibrium
    let show_cycles = cx.bool(&["layers", "limitCycles"], true);
    let mut cycles: Vec<Cycle> = Vec::new();
    let big = rect.scaled(4.0);
    let lc_ode = OdeOptions {
        rtol: 1e-9,
        atol: 1e-12 * span.max(1e-300),
        bounds: Some(vec![[big.x_min, big.x_max], [big.y_min, big.y_max]]),
        max_steps: 20_000,
        ..Default::default()
    };
    let centres: Vec<&FixedPoint> = fps
        .iter()
        .filter(|p| p.classification.kind != FixedPointKind::Saddle)
        .filter(|p| rect.contains(p.point[0], p.point[1]))
        .collect();
    if show_cycles {
        for c in centres.iter().take(8) {
            let Some(sec) = Section::new(c.point, [1.0, 0.0]) else {
                continue;
            };
            let opts = LimitCycleOptions {
                s_min: 1e-3 * span,
                s_max: span * 0.75,
                samples: LC_SAMPLES,
                t_max: 100.0,
                tol: 1e-9 * span,
                ode: lc_ode.clone(),
            };
            for lc in ode::find_limit_cycles(&field, &sec, &opts) {
                if lc.orbit.len() < 3 {
                    continue;
                }
                if cycles
                    .iter()
                    .any(|q| dist_to_poly(lc.point, &q.lc.orbit) < 1e-3 * span)
                {
                    continue;
                }
                let ds: Vec<f64> = lc.orbit.iter().map(|p| dist(*p, c.point)).collect();
                let r_min = ds.iter().copied().fold(f64::INFINITY, f64::min);
                let r_max = ds.iter().copied().fold(0.0, f64::max);
                let r_mean = ds.iter().sum::<f64>() / ds.len() as f64;
                cycles.push(Cycle {
                    lc,
                    centre: c.point,
                    r_min,
                    r_max,
                    r_mean,
                });
            }
        }
    }

    // trajectories
    let t_span = cx.f64("t").filter(|t| *t > 0.0).unwrap_or(30.0).min(1e4);
    let topts = TrajectoryOptions {
        t_forward: t_span,
        t_backward: t_span,
        bounds: Some(big),
        ode: OdeOptions {
            max_step_distance: span / 300.0,
            ..Default::default()
        },
    };
    let mut trajs: Vec<Traj> = Vec::new();
    for p0 in cx.points("trajectories").into_iter().take(64) {
        let tr = ode::trajectory_2d(&field, p0, &topts);
        let forward = fate(&tr, true, &fps, &cycles, span, &rect);
        let backward = fate(&tr, false, &fps, &cycles, span, &rect);
        trajs.push(Traj {
            start: p0,
            tr,
            forward,
            backward,
        });
    }

    // separatrices
    let show_sep = cx.bool(&["layers", "separatrices"], true);
    let mut seps = Vec::new();
    if show_sep {
        let so = SeparatrixOptions {
            offset: 1e-4 * span,
            t_max: 40.0,
            ode: OdeOptions {
                bounds: Some(vec![
                    [rect.scaled(1.6).x_min, rect.scaled(1.6).x_max],
                    [rect.scaled(1.6).y_min, rect.scaled(1.6).y_max],
                ]),
                max_step_distance: span / 300.0,
                ..Default::default()
            },
        };
        for fp in fps
            .iter()
            .filter(|p| p.classification.kind == FixedPointKind::Saddle)
            .take(12)
        {
            seps.extend(ode::separatrices(&field, fp, &so));
        }
    }

    // nullclines
    let show_null = cx.bool(&["layers", "nullclines"], true);
    let nulls = show_null.then(|| {
        let nx = (cx.w / 4).clamp(60, 240) as usize;
        let ny = (cx.h / 4).clamp(60, 240) as usize;
        ode::nullclines(&field, &rect, nx, ny)
    });

    let field_mode = cx
        .str(&["layers", "field"])
        .unwrap_or("streamlines")
        .to_owned();

    // ── facts ──
    let (sig, params, pj) = func_title(f, cx.env);
    let title = if params.is_empty() {
        format!("Phase plane of {sig}")
    } else {
        format!("Phase plane of {sig} with {params}")
    };
    let mut summary = format!("{title} on {}: ", fmt::region(r));
    summary.push_str(&plural(fps.len(), "fixed point"));
    if !fps.is_empty() {
        let shown: Vec<String> = fps
            .iter()
            .take(6)
            .map(|p| {
                format!(
                    "{} {}, λ ≈ {}",
                    pt(p.point),
                    p.classification.label,
                    fmt::eig_pair(p.classification.eigenvalues)
                )
            })
            .collect();
        summary.push_str(" — ");
        summary.push_str(&shown.join("; "));
        if fps.len() > 6 {
            summary.push_str(&format!("; and {} more", fps.len() - 6));
        }
    }
    summary.push('.');
    if show_cycles {
        if cycles.is_empty() {
            summary.push_str(" No limit cycle found.");
        } else {
            for c in &cycles {
                summary.push_str(&format!(
                    " Limit cycle around {}, radius ≈ {} ({}, period ≈ {}).",
                    pt(c.centre),
                    n4(c.r_mean),
                    stability_word(c.lc.stability),
                    n4(c.lc.period)
                ));
            }
        }
    }
    for t in &trajs {
        summary.push_str(&format!(" Trajectory from {}: {}.", pt(t.start), t.forward));
    }

    let mut lines = vec![summary, String::new()];
    lines.push(format!("Region: {} (x by y).", fmt::region(r)));
    if !params.is_empty() {
        lines.push(format!("Depends on: {params}."));
    }
    lines.push(format!(
        "Fixed points ({}; damped Newton from a {SEEDS}×{SEEDS} seed grid over the region, classified by the finite-difference Jacobian):",
        fps.len()
    ));
    for p in &fps {
        let off = if rect.contains(p.point[0], p.point[1]) {
            ""
        } else {
            " [just outside the view]"
        };
        lines.push(format!("- {}{off}", fp_line(p)));
    }
    if show_cycles {
        lines.push(format!(
            "Limit cycles ({}; Poincaré return map on the ray y = y₀, x > x₀ from each non-saddle equilibrium in view, {LC_SAMPLES} samples on s ∈ (0, {}], Dormand–Prince rtol 1e-9):",
            cycles.len(),
            n4(span * 0.75)
        ));
        if centres.is_empty() {
            lines.push(
                "- not searched: no spiral, node or centre in view to put a section on".into(),
            );
        }
        for c in &cycles {
            let shape = if (c.r_max - c.r_min) < 1e-3 * c.r_mean.max(1e-300) {
                "a circle".to_owned()
            } else {
                format!("distance from it {}–{}", n4(c.r_min), n4(c.r_max))
            };
            lines.push(format!(
                "- around {}: {}, radius ≈ {} (mean distance from {}; {shape}), crosses the section at {}, period ≈ {}, Floquet multiplier ≈ {}",
                pt(c.centre),
                stability_word(c.lc.stability),
                n4(c.r_mean),
                pt(c.centre),
                pt(c.lc.point),
                n4(c.lc.period),
                fmt::num(c.lc.multiplier, 3)
            ));
        }
    }
    if let Some(n) = &nulls {
        lines.push(format!(
            "Nullclines (marching squares): ẋ = 0 (orange) {}, ẏ = 0 (pink) {}; fixed points are where they cross.",
            plural(n.x.len(), "curve"),
            plural(n.y.len(), "curve")
        ));
    }
    if show_sep {
        let saddles = fps
            .iter()
            .filter(|p| p.classification.kind == FixedPointKind::Saddle)
            .count();
        if saddles > 0 {
            lines.push(format!(
                "Separatrices: {} branches from {} (stable manifolds dashed, unstable solid, amber).",
                seps.len(),
                plural(saddles, "saddle")
            ));
        }
    }
    if !trajs.is_empty() {
        lines.push(format!(
            "Trajectories ({}; Dormand–Prince 5(4), t ∈ [−{}, {}]):",
            trajs.len(),
            n4(t_span),
            n4(t_span)
        ));
        for t in &trajs {
            lines.push(format!(
                "- from {}: forward, {}; backward, {}",
                pt(t.start),
                t.forward,
                t.backward
            ));
        }
    }
    lines.push(format!(
        "Drawn: {}, nullclines (ẋ = 0 orange, ẏ = 0 pink), fixed points (filled green = stable, hollow red = unstable, amber × = saddle, ringed white = centre or degenerate), limit cycles (green = stable, dashed red = unstable), trajectories (sky blue, backward part fainter, arrows show forward time).",
        match field_mode.as_str() {
            "arrows" => "direction arrows (length ~ log speed)",
            "none" => "no field",
            _ => "evenly spaced streamlines (grey, brighter = faster, arrows show direction)",
        }
    ));
    if !warnings.is_empty() {
        lines.push(format!("Warnings: {}.", warnings.join("; ")));
    }
    lines.push("All values are numerical approximations.".into());

    let data = json!({
        "params": pj,
        "fixedPoints": fps.iter().map(fp_json).collect::<Vec<_>>(),
        "limitCycles": cycles.iter().map(|c| json!({
            "centre": c.centre,
            "radius": c.r_mean,
            "radiusMin": c.r_min,
            "radiusMax": c.r_max,
            "point": c.lc.point,
            "period": c.lc.period,
            "multiplier": c.lc.multiplier,
            "stability": c.lc.stability,
        })).collect::<Vec<_>>(),
        "trajectories": trajs.iter().map(|t| json!({
            "start": t.start,
            "forward": t.forward,
            "backward": t.backward,
            "stopForward": t.tr.stop_forward,
            "stopBackward": t.tr.stop_backward,
            "end": t.tr.points.last(),
        })).collect::<Vec<_>>(),
        "nullclines": nulls.as_ref().map(|n| json!({ "x": n.x.len(), "y": n.y.len() })),
        "separatrices": seps.len(),
        "methods": {
            "fixedPoints": "newton-grid",
            "limitCycles": "poincare-return-map",
            "trajectories": "dormand-prince-5(4)",
        },
        "warnings": warnings,
    });

    // ── drawing ──
    let canvas = cx.canvas().map(|mut c| {
        let fr = cx.frame(r);
        c.axes(&fr);
        match field_mode.as_str() {
            "arrows" => draw_arrows(&mut c, &fr, &field),
            "none" => {}
            _ => draw_streamlines(&mut c, &fr, &field, &rect, span),
        }
        if let Some(n) = &nulls {
            for (curves, col) in [(&n.x, pal::NULL_X), (&n.y, pal::NULL_Y)] {
                for cv in curves {
                    let pts: Vec<(f32, f32)> = cv.points.iter().map(|p| fr.s(*p)).collect();
                    c.polyline(&pts, col.alpha(0.85), 1.8 * c.ts.min(2.0) / 1.4, None);
                }
            }
        }
        for s in &seps {
            let pts: Vec<(f32, f32)> = s.points.iter().map(|p| fr.s(*p)).collect();
            let dash = [6.0, 4.0];
            c.polyline(
                &pts,
                pal::WARN.alpha(0.9),
                1.6,
                if s.stable { Some(&dash) } else { None },
            );
        }
        for t in &trajs {
            draw_traj(&mut c, &fr, t);
        }
        for cy in &cycles {
            let mut pts: Vec<(f32, f32)> = cy.lc.orbit.iter().map(|p| fr.s(*p)).collect();
            if let Some(&p0) = pts.first() {
                pts.push(p0);
            }
            c.polyline(&pts, pal::BG.alpha(0.8), 7.0, None);
            let (col, dash): (Rgb, Option<&[f32]>) = match cy.lc.stability {
                Stability::Stable => (pal::STABLE, None),
                Stability::Unstable => (pal::UNSTABLE, Some(&[8.0, 5.0])),
                Stability::Neutral => (pal::WARN, None),
            };
            c.polyline(&pts, col, 3.5, dash);
            // direction of motion
            let k = pts.len() / 3;
            if k + 1 < pts.len() {
                let d = (pts[k + 1].0 - pts[k].0, pts[k + 1].1 - pts[k].1);
                c.arrowhead(pts[k], d, 11.0, col);
            }
        }
        for p in &fps {
            draw_fp(&mut c, &fr, p);
        }
        c.title(&title);
        let mut legend: Vec<(LegendMark, &str)> = Vec::new();
        if nulls.is_some() {
            legend.push((LegendMark::Line(pal::NULL_X, 2.0), "x' = 0"));
            legend.push((LegendMark::Line(pal::NULL_Y, 2.0), "y' = 0"));
        }
        let has = |k: FixedPointKind, s: Option<Stability>| {
            fps.iter().any(|p| {
                p.classification.kind == k
                    || (s.is_some()
                        && Some(p.classification.stability) == s
                        && !matches!(
                            p.classification.kind,
                            FixedPointKind::Saddle
                                | FixedPointKind::Centre
                                | FixedPointKind::Degenerate
                        ))
            })
        };
        if has(FixedPointKind::Degenerate, Some(Stability::Stable)) {
            legend.push((LegendMark::Filled(pal::STABLE), "stable"));
        }
        if has(FixedPointKind::Degenerate, Some(Stability::Unstable)) {
            legend.push((LegendMark::Hollow(pal::UNSTABLE), "unstable"));
        }
        if has(FixedPointKind::Saddle, None) {
            legend.push((LegendMark::Cross(pal::WARN), "saddle"));
        }
        if has(FixedPointKind::Centre, None) || has(FixedPointKind::Degenerate, None) {
            legend.push((LegendMark::Ring(pal::INK), "centre/degenerate"));
        }
        if !cycles.is_empty() {
            legend.push((LegendMark::Line(pal::STABLE, 3.0), "limit cycle"));
        }
        if !trajs.is_empty() {
            legend.push((LegendMark::Line(pal::ACCENT, 2.5), "trajectory"));
        }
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

fn draw_fp(c: &mut Canvas, fr: &Frame, p: &FixedPoint) {
    let (x, y) = fr.s(p.point);
    let r = 4.0 * c.ts.max(1.5);
    let col = fp_colour(p);
    let k = &p.classification;
    match (k.kind, k.stability) {
        (FixedPointKind::Saddle, _) => {
            c.cross(x, y, r * 1.05, pal::BG, 6.0);
            c.cross(x, y, r, col, 3.0);
        }
        (FixedPointKind::Centre | FixedPointKind::Degenerate, _) => {
            c.circle(x, y, r, Some(pal::BG), Some((col, 2.5)));
            c.circle(x, y, r * 0.35, Some(col), None);
        }
        (_, Stability::Stable) => c.circle(x, y, r, Some(col), Some((pal::BG, 2.0))),
        _ => {
            c.circle(x, y, r + 1.5, None, Some((pal::BG, 2.0)));
            c.circle(x, y, r, Some(pal::BG), Some((col, 2.5)));
        }
    }
}

fn draw_traj(c: &mut Canvas, fr: &Frame, t: &Traj) {
    let pts: Vec<(f32, f32)> = t.tr.points.iter().map(|p| fr.s(*p)).collect();
    let k = t.tr.start_index;
    let back = &pts[..=k.min(pts.len().saturating_sub(1))];
    let fwd = &pts[k.min(pts.len().saturating_sub(1))..];
    c.polyline(back, pal::ACCENT.alpha(0.45), 1.8, None);
    c.polyline(fwd, pal::BG.alpha(0.5), 5.0, None);
    c.polyline(fwd, pal::ACCENT, 2.4, None);
    // arrowheads along the forward part, spaced along the arc and kept apart on screen
    let mut acc = 0.0f32;
    let mut next = 50.0f32;
    let mut placed: Vec<(f32, f32)> = Vec::new();
    for w in fwd.windows(2) {
        let d = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let l = d.0.hypot(d.1);
        if !l.is_finite() || placed.len() >= 8 {
            continue;
        }
        acc += l;
        if acc >= next && l > 0.0 {
            let p = w[1];
            let inside = p.0 > 0.0 && p.1 > 0.0 && p.0 < c.w as f32 && p.1 < c.h as f32;
            let clear = placed.iter().all(|q| (q.0 - p.0).hypot(q.1 - p.1) > 90.0);
            if inside && clear {
                c.arrowhead(p, d, 10.0, pal::ACCENT);
                placed.push(p);
                next = acc + 120.0;
            }
        }
    }
    let (x, y) = fr.s(t.start);
    c.circle(x, y, 4.5, Some(pal::ACCENT), Some((pal::BG, 1.5)));
}

fn draw_streamlines<F: Fn(f64, f64) -> (f64, f64)>(
    c: &mut Canvas,
    fr: &Frame,
    field: &F,
    rect: &Rect,
    span: f64,
) {
    let opts = StreamlineOptions {
        dsep: span / 30.0,
        ..Default::default()
    };
    let lines = ode::streamlines(field, rect, &opts);
    let mut sp: Vec<f64> = lines
        .iter()
        .flat_map(|l| l.speeds.iter().copied())
        .filter(|s| s.is_finite())
        .collect();
    sp.sort_by(f64::total_cmp);
    let q = |p: f64| sp.get(((sp.len() as f64 - 1.0) * p) as usize).copied();
    let (lo, hi) = (q(0.05).unwrap_or(0.0), q(0.95).unwrap_or(1.0));
    let norm = |s: f64| {
        let a = (s.max(1e-300).ln() - lo.max(1e-300).ln())
            / (hi.max(1e-300).ln() - lo.max(1e-300).ln()).max(1e-9);
        a.clamp(0.0, 1.0) as f32
    };
    for l in &lines {
        let pts: Vec<(f32, f32)> = l.points.iter().map(|p| fr.s(*p)).collect();
        let mean = l.speeds.iter().sum::<f64>() / l.speeds.len().max(1) as f64;
        let a = norm(mean);
        let col = pal::GRID.mix(pal::MUTED, 0.35 + 0.5 * a).alpha(0.8);
        c.polyline(&pts, col, 1.2, None);
        if pts.len() >= 4 {
            let m = pts.len() / 2;
            let d = (pts[m + 1].0 - pts[m - 1].0, pts[m + 1].1 - pts[m - 1].1);
            c.arrowhead(pts[m], d, 6.5, col);
        }
    }
}

fn draw_arrows<F: Fn(f64, f64) -> (f64, f64)>(c: &mut Canvas, fr: &Frame, field: &F) {
    let step = 34.0 * (c.ts / 2.0).max(0.75);
    let nx = (fr.pw / step as f64).floor() as usize;
    let ny = (fr.ph / step as f64).floor() as usize;
    let mut v = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let px = fr.px + (i as f64 + 0.5) * fr.pw / nx as f64;
            let py = fr.py + (j as f64 + 0.5) * fr.ph / ny as f64;
            let x = fr.x0 + (px - fr.px) * fr.upp();
            let y = fr.y1 - (py - fr.py) * (fr.y1 - fr.y0) / fr.ph;
            let (u, w) = field(x, y);
            v.push((px as f32, py as f32, u, w));
        }
    }
    let mags: Vec<f64> = v
        .iter()
        .map(|a| a.2.hypot(a.3))
        .filter(|m| m.is_finite())
        .collect();
    let mx = mags.iter().copied().fold(0.0, f64::max).max(1e-300);
    for (px, py, u, w) in v {
        let m = u.hypot(w);
        if !(m.is_finite() && m > 0.0) {
            continue;
        }
        let l = (0.35 + 0.65 * ((1.0 + 9.0 * m / mx).ln() / 10f64.ln())) as f32 * step * 0.8;
        let (dx, dy) = ((u / m) as f32 * l, (-w / m) as f32 * l);
        let a = (px - dx / 2.0, py - dy / 2.0);
        let b = (px + dx / 2.0, py + dy / 2.0);
        c.arrow(a, b, pal::MUTED.alpha(0.7), 1.3, 6.0);
    }
}
