//! Limit cycles of planar flows from the Poincaré return map on a ray (a transversal section).
//!
//! Not in v1: the design calls for it. A start point `p(s) = origin + s·d` on the ray is
//! integrated until the flow next crosses the section line in the same direction at a point
//! of the ray; that point's parameter is `P(s)`. Roots of `P(s) − s` are closed orbits, and
//! `P'(s*)` is the cycle's Floquet multiplier.

use serde::Serialize;

use super::integrate::{Crossing, Event, OdeOptions, StopReason, solve_with_events};
use super::phase::Stability;

/// A Poincaré section: the ray `origin + s · direction`, `s > 0`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Section {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
}

impl Section {
    /// A ray from `origin` in `direction` (normalised; `None` if zero or non-finite).
    pub fn new(origin: [f64; 2], direction: [f64; 2]) -> Option<Self> {
        let m = direction[0].hypot(direction[1]);
        (m > 0.0 && m.is_finite() && origin.iter().all(|v| v.is_finite())).then(|| Self {
            origin,
            direction: [direction[0] / m, direction[1] / m],
        })
    }

    /// The point at parameter `s`.
    pub fn point(&self, s: f64) -> [f64; 2] {
        let d = self.unit();
        [self.origin[0] + s * d[0], self.origin[1] + s * d[1]]
    }

    fn unit(&self) -> [f64; 2] {
        let m = self.direction[0].hypot(self.direction[1]);
        if m > 0.0 {
            [self.direction[0] / m, self.direction[1] / m]
        } else {
            [1.0, 0.0]
        }
    }
}

/// One application of the return map.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ReturnHit {
    /// `P(s)`: the parameter of the return point.
    pub s: f64,
    /// Return time.
    pub period: f64,
    pub point: [f64; 2],
}

/// Options for [`return_map`] and [`find_limit_cycles`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LimitCycleOptions {
    /// Scan range of the section parameter.
    pub s_min: f64,
    pub s_max: f64,
    /// Number of scan points.
    pub samples: usize,
    /// Give up on a return after this time.
    pub t_max: f64,
    /// Tolerance on `s*`.
    pub tol: f64,
    pub ode: OdeOptions,
}

impl Default for LimitCycleOptions {
    fn default() -> Self {
        Self {
            s_min: 0.0,
            s_max: 5.0,
            samples: 50,
            t_max: 200.0,
            tol: 1e-10,
            ode: OdeOptions {
                rtol: 1e-11,
                atol: 1e-13,
                ..Default::default()
            },
        }
    }
}

/// A closed orbit found on the section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LimitCycle {
    /// Section parameter of the fixed point of the return map (the "radius" for a ray from
    /// an enclosed equilibrium).
    pub s: f64,
    pub point: [f64; 2],
    pub period: f64,
    /// `P'(s*)`: the non-trivial Floquet multiplier.
    pub multiplier: f64,
    pub stability: Stability,
    /// One period of the orbit.
    pub orbit: Vec<[f64; 2]>,
}

/// The Poincaré return map `P(s)` of the planar field `f` on `section`.
/// `None` if the flow is tangent to the section there or does not return within `t_max`.
pub fn return_map<F>(f: F, section: &Section, s: f64, opts: &LimitCycleOptions) -> Option<ReturnHit>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let d = section.unit();
    let n = [-d[1], d[0]];
    let o = section.origin;
    let p = section.point(s);
    let (u, v) = f(p[0], p[1]);
    let flux = n[0] * u + n[1] * v;
    if !flux.is_finite() || flux == 0.0 || !s.is_finite() {
        return None;
    }
    let dir = if flux > 0.0 {
        Crossing::Rising
    } else {
        Crossing::Falling
    };
    let ev = Event::new(move |_, y: &[f64]| n[0] * (y[0] - o[0]) + n[1] * (y[1] - o[1]))
        .direction(dir)
        .accept(move |_, y: &[f64]| d[0] * (y[0] - o[0]) + d[1] * (y[1] - o[1]) > 0.0)
        .terminal();
    let field = |_: f64, y: &[f64], out: &mut [f64]| {
        let (a, b) = f(y[0], y[1]);
        out[0] = a;
        out[1] = b;
    };
    let sol = solve_with_events(field, 0.0, &p, opts.t_max, &opts.ode, &[ev]);
    if !matches!(sol.stop, StopReason::HitEvent { .. }) {
        return None;
    }
    let hit = sol.events.last()?;
    let s_new = d[0] * (hit.y[0] - o[0]) + d[1] * (hit.y[1] - o[1]);
    Some(ReturnHit {
        s: s_new,
        period: hit.t,
        point: [hit.y[0], hit.y[1]],
    })
}

/// Limit cycles crossing `section` with parameter in `[s_min, s_max]`: sign changes of
/// `P(s) − s` on a scan, refined by the Illinois method, with multiplier and stability.
///
/// The scan is done for the flow and for the time-reversed flow, so unstable cycles are
/// found even when orbits outside them escape. Brackets where `|P(s) − s|` stays below
/// `100 · tol` are ignored, so a centre's continuum of closed orbits does not produce
/// spurious cycles.
pub fn find_limit_cycles<F>(f: F, section: &Section, opts: &LimitCycleOptions) -> Vec<LimitCycle>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let (a, b) = (opts.s_min.max(0.0), opts.s_max);
    if !(a.is_finite() && b.is_finite() && b > a) || opts.samples < 2 {
        return Vec::new();
    }
    let tol = opts.tol.max(f64::EPSILON);
    let backward = |x: f64, y: f64| {
        let (u, v) = f(x, y);
        (-u, -v)
    };
    let mut roots = scan_roots(&f, section, opts, a, b);
    for r in scan_roots(backward, section, opts, a, b) {
        if !roots.iter().any(|q| (q - r).abs() < 1e3 * tol) {
            roots.push(r);
        }
    }
    roots.sort_by(f64::total_cmp);
    roots
        .into_iter()
        .filter_map(|s| {
            let h = 1e-5 * s.abs().max(1e-3);
            let deriv = |g: &dyn Fn(f64, f64) -> (f64, f64)| -> Option<(f64, f64)> {
                let hit = return_map(g, section, s, opts)?;
                let p = return_map(g, section, s + h, opts)?;
                let m = return_map(g, section, s - h, opts)?;
                Some(((p.s - m.s) / (2.0 * h), hit.period))
            };
            let (multiplier, period) =
                deriv(&f).or_else(|| deriv(&backward).map(|(m, t)| (1.0 / m, t)))?;
            let stability = if (multiplier.abs() - 1.0).abs() < 1e-6 {
                Stability::Neutral
            } else if multiplier.abs() < 1.0 {
                Stability::Stable
            } else {
                Stability::Unstable
            };
            let start = section.point(s);
            let mut ode = opts.ode.clone();
            ode.rest_tol = 0.0;
            let orbit = super::integrate::flow_2d(&f, start, period, &ode).points_2d(0, 1);
            Some(LimitCycle {
                s,
                point: start,
                period,
                multiplier,
                stability,
                orbit,
            })
        })
        .collect()
}

/// Roots of `P(s) − s` for the field `f` on a scan of `[a, b]`.
fn scan_roots<F>(f: F, section: &Section, opts: &LimitCycleOptions, a: f64, b: f64) -> Vec<f64>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let disp = |s: f64| return_map(&f, section, s, opts).map(|h| h.s - s);
    let n = opts.samples;
    // avoid s = 0 exactly (often an equilibrium)
    let ss: Vec<f64> = (0..n)
        .map(|k| a + (b - a) * (k as f64 + if a == 0.0 { 0.5 } else { 0.0 }) / (n - 1) as f64)
        .map(|s| s.min(b))
        .collect();
    let ds: Vec<Option<f64>> = ss.iter().map(|&s| disp(s)).collect();
    let tol = opts.tol.max(f64::EPSILON);
    let mut roots: Vec<f64> = Vec::new();
    for k in 0..n - 1 {
        let (Some(da), Some(db)) = (ds[k], ds[k + 1]) else {
            continue;
        };
        if (da > 0.0) == (db > 0.0) || da.abs().max(db.abs()) < 100.0 * tol {
            continue;
        }
        // Illinois (modified regula falsi)
        let (mut x0, mut x1, mut f0, mut f1) = (ss[k], ss[k + 1], da, db);
        let mut side = 0i8;
        let mut root = None;
        for _ in 0..200 {
            let x = (x0 * f1 - x1 * f0) / (f1 - f0);
            let Some(fx) = disp(x) else { break };
            if fx == 0.0 {
                root = Some(x);
                break;
            }
            if (fx > 0.0) == (f1 > 0.0) {
                (x1, f1) = (x, fx);
                if side == -1 {
                    f0 *= 0.5;
                }
                side = -1;
            } else {
                (x0, f0) = (x, fx);
                if side == 1 {
                    f1 *= 0.5;
                }
                side = 1;
            }
            if (x1 - x0).abs() < tol {
                root = Some(0.5 * (x0 + x1));
                break;
            }
        }
        if let Some(r) = root
            && !roots.iter().any(|q| (q - r).abs() < 1e3 * tol)
        {
            roots.push(r);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn hopf(mu: f64) -> impl Fn(f64, f64) -> (f64, f64) {
        move |x, y| {
            let r2 = x * x + y * y;
            (mu * x - y - x * r2, x + mu * y - y * r2)
        }
    }

    #[test]
    fn hopf_normal_form_has_cycle_of_radius_sqrt_mu() {
        let sec = Section::new([0.0, 0.0], [1.0, 0.0]).unwrap();
        let opts = LimitCycleOptions {
            s_max: 2.0,
            samples: 20,
            ..Default::default()
        };
        let cycles = find_limit_cycles(hopf(0.3), &sec, &opts);
        assert_eq!(cycles.len(), 1, "{cycles:?}");
        let c = &cycles[0];
        assert!((c.s - 0.3f64.sqrt()).abs() < 1e-4, "{}", c.s);
        assert!((c.period - 2.0 * PI).abs() < 1e-4, "{}", c.period);
        assert_eq!(c.stability, Stability::Stable);
        // multiplier exp(-2μ · 2π)
        assert!(
            (c.multiplier - (-1.2 * PI).exp()).abs() < 1e-3,
            "{}",
            c.multiplier
        );
        assert!(
            c.orbit
                .iter()
                .all(|p| (p[0].hypot(p[1]) - 0.3f64.sqrt()).abs() < 1e-6)
        );
    }

    #[test]
    fn hopf_below_threshold_has_no_cycle() {
        let sec = Section::new([0.0, 0.0], [1.0, 0.0]).unwrap();
        let opts = LimitCycleOptions {
            s_max: 2.0,
            samples: 20,
            ..Default::default()
        };
        assert!(find_limit_cycles(hopf(-0.1), &sec, &opts).is_empty());
    }

    #[test]
    fn unstable_cycle_and_centre() {
        // time-reversed Hopf: unstable cycle
        let rev = |x, y| {
            let (u, v) = hopf(0.3)(x, y);
            (-u, -v)
        };
        let sec = Section::new([0.0, 0.0], [0.0, 1.0]).unwrap();
        let opts = LimitCycleOptions {
            s_max: 2.0,
            samples: 20,
            ..Default::default()
        };
        let c = find_limit_cycles(rev, &sec, &opts);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].stability, Stability::Unstable);
        // a linear centre: every orbit closes, no isolated cycle reported
        assert!(find_limit_cycles(|x, y| (-y, x), &sec, &opts).is_empty());
        let r = return_map(|x, y| (-y, x), &sec, 1.0, &opts).unwrap();
        assert!((r.s - 1.0).abs() < 1e-8 && (r.period - 2.0 * PI).abs() < 1e-8);
        assert!(Section::new([0.0, 0.0], [0.0, 0.0]).is_none());
    }
}
