//! Initial value problems: Dormand–Prince 5(4) with dense output and events, fixed-step RK4,
//! and planar trajectory helpers.
//!
//! The adaptive solver is a port of v1's `dopri` generalised to `N` dimensions, signed time
//! spans and non-autonomous fields, with Hairer's continuous extension (order 4) for dense
//! output and event location.

use serde::Serialize;

use super::Rect;

/// Why an integration stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum StopReason {
    /// Reached the end of the time span.
    Finished,
    /// Left the bounding box (the last sample is the first one outside).
    LeftDomain,
    /// The state or the field exceeded [`OdeOptions::blowup`].
    BlewUp,
    /// The field became negligible: the solution came to rest (at a fixed point).
    Stalled,
    /// Hit [`OdeOptions::max_steps`].
    MaxSteps,
    /// The step size underflowed (stiffness or a singularity in finite time).
    StepTooSmall,
    /// A terminal event fired; `index` is its position in the event list.
    HitEvent { index: usize },
    /// The field was not finite at the start, or stayed non-finite despite step reduction.
    Undefined,
    /// The input was unusable (empty or non-finite state, non-finite times).
    InvalidInput,
}

/// Options for [`solve`] and friends.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OdeOptions {
    /// Relative tolerance (per component, max norm).
    pub rtol: f64,
    /// Absolute tolerance.
    pub atol: f64,
    /// Initial step size; chosen automatically (Hairer's heuristic) when `None`.
    pub h_init: Option<f64>,
    /// Largest step size.
    pub h_max: f64,
    /// Maximum number of accepted steps.
    pub max_steps: usize,
    /// Largest Euclidean distance the state may move in one step (for smooth plots).
    pub max_step_distance: f64,
    /// Per-component bounds `[lo, hi]`; leaving them stops with [`StopReason::LeftDomain`].
    /// Components beyond the vector's length are unbounded.
    pub bounds: Option<Vec<[f64; 2]>>,
    /// Max-norm of the state or the field beyond which the solution counts as blown up.
    pub blowup: f64,
    /// Stop with [`StopReason::Stalled`] when `‖f‖∞ · max(|t_end − t|, 1) < rest_tol`.
    /// Meaningful for autonomous fields; set to `0` to disable.
    pub rest_tol: f64,
    /// Keep the dense-output coefficients so that [`Solution::interpolate`] is order 4.
    pub dense: bool,
}

impl Default for OdeOptions {
    fn default() -> Self {
        Self {
            rtol: 1e-8,
            atol: 1e-10,
            h_init: None,
            h_max: f64::INFINITY,
            max_steps: 100_000,
            max_step_distance: f64::INFINITY,
            bounds: None,
            blowup: 1e12,
            rest_tol: 1e-12,
            dense: true,
        }
    }
}

impl OdeOptions {
    /// Same options with both tolerances set (`atol = rtol · scale`).
    pub fn with_tolerance(mut self, rtol: f64, scale: f64) -> Self {
        self.rtol = rtol;
        self.atol = rtol * scale;
        self
    }
}

/// Which sign changes of an event function count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Crossing {
    /// Both directions.
    #[default]
    Any,
    /// From negative to non-negative.
    Rising,
    /// From positive to non-positive.
    Falling,
}

type EventFn<'a, T> = Box<dyn Fn(f64, &[f64]) -> T + 'a>;

/// An event: a zero crossing of `g(t, y)`, located by bisection on the dense output.
pub struct Event<'a> {
    g: EventFn<'a, f64>,
    direction: Crossing,
    stop_after: Option<usize>,
    accept: Option<EventFn<'a, bool>>,
}

impl<'a> Event<'a> {
    /// A non-terminal event on any sign change of `g`.
    pub fn new(g: impl Fn(f64, &[f64]) -> f64 + 'a) -> Self {
        Self {
            g: Box::new(g),
            direction: Crossing::Any,
            stop_after: None,
            accept: None,
        }
    }

    /// Only count crossings in this direction.
    pub fn direction(mut self, direction: Crossing) -> Self {
        self.direction = direction;
        self
    }

    /// Stop the integration at the first (accepted) crossing.
    pub fn terminal(self) -> Self {
        self.stop_after(1)
    }

    /// Stop the integration at the `n`-th accepted crossing (`n ≥ 1`).
    pub fn stop_after(mut self, n: usize) -> Self {
        self.stop_after = Some(n.max(1));
        self
    }

    /// Ignore crossings for which `accept(t, y)` is false (e.g. off a Poincaré ray).
    pub fn accept(mut self, accept: impl Fn(f64, &[f64]) -> bool + 'a) -> Self {
        self.accept = Some(Box::new(accept));
        self
    }
}

impl std::fmt::Debug for Event<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event")
            .field("direction", &self.direction)
            .field("stop_after", &self.stop_after)
            .field("has_accept", &self.accept.is_some())
            .finish_non_exhaustive()
    }
}

/// A located event crossing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EventHit {
    /// Index of the event in the list passed to [`solve_with_events`].
    pub event: usize,
    pub t: f64,
    pub y: Vec<f64>,
}

/// Work counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SolverStats {
    pub accepted: usize,
    pub rejected: usize,
    pub evaluations: usize,
}

/// Continuous extension over one accepted step: `y(t0 + θh)` for `θ ∈ [0, 1]`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DenseSegment {
    pub t0: f64,
    pub h: f64,
    /// Five coefficient vectors of length `dim`, concatenated.
    coeffs: Vec<f64>,
}

impl DenseSegment {
    fn eval_into(&self, theta: f64, out: &mut [f64]) {
        let n = out.len();
        let th1 = 1.0 - theta;
        for (i, o) in out.iter_mut().enumerate() {
            let r = |k: usize| self.coeffs[k * n + i];
            *o = r(0) + theta * (r(1) + th1 * (r(2) + theta * (r(3) + th1 * r(4))));
        }
    }
}

/// The result of an integration: samples at the accepted steps plus optional dense output.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Solution {
    /// State dimension.
    pub dim: usize,
    /// Sample times (monotone in the direction of integration).
    pub t: Vec<f64>,
    /// Samples, row-major: `y[k * dim .. (k + 1) * dim]` is the state at `t[k]`.
    pub y: Vec<f64>,
    pub stop: StopReason,
    /// Accepted event crossings, in time order.
    pub events: Vec<EventHit>,
    pub stats: SolverStats,
    #[serde(skip)]
    dense: Vec<DenseSegment>,
}

impl Solution {
    fn empty(dim: usize, stop: StopReason) -> Self {
        Self {
            dim,
            t: Vec::new(),
            y: Vec::new(),
            stop,
            events: Vec::new(),
            stats: SolverStats::default(),
            dense: Vec::new(),
        }
    }

    /// Number of samples.
    pub fn len(&self) -> usize {
        self.t.len()
    }

    /// True when there are no samples.
    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    /// The `k`-th sampled state.
    pub fn state(&self, k: usize) -> Option<&[f64]> {
        self.y.get(k * self.dim..(k + 1) * self.dim)
    }

    /// The last sampled state.
    pub fn final_state(&self) -> Option<&[f64]> {
        self.len().checked_sub(1).and_then(|k| self.state(k))
    }

    /// The last sample time.
    pub fn final_time(&self) -> Option<f64> {
        self.t.last().copied()
    }

    /// Iterator over `(t, state)` samples.
    pub fn samples(&self) -> impl Iterator<Item = (f64, &[f64])> {
        self.t
            .iter()
            .copied()
            .zip(self.y.chunks_exact(self.dim.max(1)))
    }

    /// Samples projected onto two components (e.g. a phase portrait).
    pub fn points_2d(&self, i: usize, j: usize) -> Vec<[f64; 2]> {
        if i >= self.dim || j >= self.dim {
            return Vec::new();
        }
        self.y
            .chunks_exact(self.dim)
            .map(|s| [s[i], s[j]])
            .collect()
    }

    /// The state at time `t` inside the integrated span: order-4 dense output when available,
    /// linear interpolation between samples otherwise. `None` outside the span.
    pub fn interpolate(&self, t: f64) -> Option<Vec<f64>> {
        let (&first, &last) = (self.t.first()?, self.t.last()?);
        let (lo, hi) = if first <= last {
            (first, last)
        } else {
            (last, first)
        };
        if !(t >= lo && t <= hi) {
            return None;
        }
        let forward = last >= first;
        // index of the last sample not past t in the direction of integration
        let k = self
            .t
            .partition_point(|&s| if forward { s <= t } else { s >= t });
        let k = k.saturating_sub(1).min(self.len().saturating_sub(1));
        let mut out = vec![0.0; self.dim];
        if let Some(seg) = self
            .dense
            .get(k)
            .filter(|_| self.dense.len() + 1 >= self.len())
        {
            let theta = if seg.h == 0.0 {
                0.0
            } else {
                (t - seg.t0) / seg.h
            };
            seg.eval_into(theta.clamp(0.0, 1.0), &mut out);
            return Some(out);
        }
        let a = self.state(k)?;
        let Some(b) = self.state(k + 1) else {
            return Some(a.to_vec());
        };
        let (ta, tb) = (self.t[k], self.t[k + 1]);
        let u = if tb == ta { 0.0 } else { (t - ta) / (tb - ta) };
        for ((o, &p), &q) in out.iter_mut().zip(a).zip(b) {
            *o = p + u * (q - p);
        }
        Some(out)
    }
}

// Dormand–Prince 5(4) tableau.
const C2: f64 = 1.0 / 5.0;
const C3: f64 = 3.0 / 10.0;
const C4: f64 = 4.0 / 5.0;
const C5: f64 = 8.0 / 9.0;
const A21: f64 = 1.0 / 5.0;
const A31: f64 = 3.0 / 40.0;
const A32: f64 = 9.0 / 40.0;
const A41: f64 = 44.0 / 45.0;
const A42: f64 = -56.0 / 15.0;
const A43: f64 = 32.0 / 9.0;
const A51: f64 = 19372.0 / 6561.0;
const A52: f64 = -25360.0 / 2187.0;
const A53: f64 = 64448.0 / 6561.0;
const A54: f64 = -212.0 / 729.0;
const A61: f64 = 9017.0 / 3168.0;
const A62: f64 = -355.0 / 33.0;
const A63: f64 = 46732.0 / 5247.0;
const A64: f64 = 49.0 / 176.0;
const A65: f64 = -5103.0 / 18656.0;
const A71: f64 = 35.0 / 384.0;
const A73: f64 = 500.0 / 1113.0;
const A74: f64 = 125.0 / 192.0;
const A75: f64 = -2187.0 / 6784.0;
const A76: f64 = 11.0 / 84.0;
const E1: f64 = 71.0 / 57600.0;
const E3: f64 = -71.0 / 16695.0;
const E4: f64 = 71.0 / 1920.0;
const E5: f64 = -17253.0 / 339200.0;
const E6: f64 = 22.0 / 525.0;
const E7: f64 = -1.0 / 40.0;
// Continuous extension (Hairer, Nørsett & Wanner, `dopri5`).
const D1: f64 = -12715105075.0 / 11282082432.0;
const D3: f64 = 87487479700.0 / 32700410799.0;
const D4: f64 = -10690763975.0 / 1880347072.0;
const D5: f64 = 701980252875.0 / 199316789632.0;
const D6: f64 = -1453857185.0 / 822651844.0;
const D7: f64 = 69997945.0 / 29380423.0;

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}

fn all_finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn crossed(dir: Crossing, g0: f64, g1: f64) -> bool {
    let rising = g0 < 0.0 && g1 >= 0.0;
    let falling = g0 > 0.0 && g1 <= 0.0;
    match dir {
        Crossing::Any => rising || falling,
        Crossing::Rising => rising,
        Crossing::Falling => falling,
    }
}

/// Integrate `y' = f(t, y)` from `(t0, y0)` to `t_end` (which may be before `t0`).
///
/// `f(t, y, out)` writes the field into `out`. See [`solve_with_events`].
pub fn solve<F>(f: F, t0: f64, y0: &[f64], t_end: f64, opts: &OdeOptions) -> Solution
where
    F: Fn(f64, &[f64], &mut [f64]),
{
    solve_with_events(f, t0, y0, t_end, opts, &[])
}

/// Integrate `y' = f(t, y)` with Dormand–Prince 5(4), locating event crossings.
///
/// Never panics: bad input yields an empty solution with [`StopReason::InvalidInput`]
/// (or [`StopReason::Undefined`] if the field is not finite at the start).
pub fn solve_with_events<F>(
    f: F,
    t0: f64,
    y0: &[f64],
    t_end: f64,
    opts: &OdeOptions,
    events: &[Event<'_>],
) -> Solution
where
    F: Fn(f64, &[f64], &mut [f64]),
{
    let n = y0.len();
    if n == 0 || !all_finite(y0) || !t0.is_finite() || !t_end.is_finite() {
        return Solution::empty(n, StopReason::InvalidInput);
    }
    let mut sol = Solution::empty(n, StopReason::Finished);
    let mut stats = SolverStats::default();
    let mut eval = |t: f64, y: &[f64], out: &mut [f64]| {
        stats.evaluations += 1;
        f(t, y, out);
    };

    let dir = if t_end >= t0 { 1.0 } else { -1.0 };
    let span = (t_end - t0).abs();
    let rtol = if opts.rtol > 0.0 { opts.rtol } else { 1e-8 };
    let atol = if opts.atol >= 0.0 { opts.atol } else { 0.0 };
    let h_max = if opts.h_max > 0.0 {
        opts.h_max
    } else {
        f64::INFINITY
    }
    .min(span.max(f64::MIN_POSITIVE));
    let blowup = if opts.blowup > 0.0 {
        opts.blowup
    } else {
        f64::INFINITY
    };

    let mut t = t0;
    let mut y = y0.to_vec();
    let mut k1 = vec![0.0; n];
    eval(t, &y, &mut k1);
    sol.t.push(t);
    sol.y.extend_from_slice(&y);
    if !all_finite(&k1) {
        sol.stop = StopReason::Undefined;
        sol.stats = stats;
        return sol;
    }

    let out_of_bounds = |y: &[f64]| {
        opts.bounds
            .as_ref()
            .is_some_and(|b| b.iter().zip(y).any(|(&[lo, hi], &v)| !(v >= lo && v <= hi)))
    };

    let mut h = match opts.h_init {
        Some(h) if h > 0.0 && h.is_finite() => h.min(h_max),
        _ => initial_step(&mut eval, t, &y, &k1, dir, rtol, atol, h_max),
    };

    let mut g_prev: Vec<f64> = events.iter().map(|e| (e.g)(t, &y)).collect();
    let mut hit_counts = vec![0usize; events.len()];

    let (mut k2, mut k3, mut k4, mut k5, mut k6, mut k7) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    let mut ytmp = vec![0.0; n];
    let mut ynew = vec![0.0; n];
    let mut yi = vec![0.0; n];
    let mut seg = DenseSegment {
        t0,
        h: 0.0,
        coeffs: vec![0.0; 5 * n],
    };
    let mut bad_tries = 0u32;

    let stop = loop {
        let remaining = (t_end - t) * dir;
        if remaining <= 1e-13 * span.max(t.abs()).max(1e-300) {
            break StopReason::Finished;
        }
        if opts.rest_tol > 0.0 && max_abs(&k1) * remaining.max(1.0) < opts.rest_tol {
            break StopReason::Stalled;
        }
        if stats.accepted >= opts.max_steps {
            break StopReason::MaxSteps;
        }
        if h < 64.0 * f64::EPSILON * t.abs().max(1.0) {
            break StopReason::StepTooSmall;
        }
        let last = h >= remaining;
        if last {
            h = remaining;
        }
        let hs = dir * h;

        for i in 0..n {
            ytmp[i] = y[i] + hs * A21 * k1[i];
        }
        eval(t + C2 * hs, &ytmp, &mut k2);
        for i in 0..n {
            ytmp[i] = y[i] + hs * (A31 * k1[i] + A32 * k2[i]);
        }
        eval(t + C3 * hs, &ytmp, &mut k3);
        for i in 0..n {
            ytmp[i] = y[i] + hs * (A41 * k1[i] + A42 * k2[i] + A43 * k3[i]);
        }
        eval(t + C4 * hs, &ytmp, &mut k4);
        for i in 0..n {
            ytmp[i] = y[i] + hs * (A51 * k1[i] + A52 * k2[i] + A53 * k3[i] + A54 * k4[i]);
        }
        eval(t + C5 * hs, &ytmp, &mut k5);
        for i in 0..n {
            ytmp[i] =
                y[i] + hs * (A61 * k1[i] + A62 * k2[i] + A63 * k3[i] + A64 * k4[i] + A65 * k5[i]);
        }
        eval(t + hs, &ytmp, &mut k6);
        for i in 0..n {
            ynew[i] =
                y[i] + hs * (A71 * k1[i] + A73 * k3[i] + A74 * k4[i] + A75 * k5[i] + A76 * k6[i]);
        }
        let t_new = if last { t_end } else { t + hs };
        eval(t_new, &ynew, &mut k7);

        let mut err: f64 = 0.0;
        for i in 0..n {
            let e =
                hs * (E1 * k1[i] + E3 * k3[i] + E4 * k4[i] + E5 * k5[i] + E6 * k6[i] + E7 * k7[i]);
            let sc = atol + rtol * y[i].abs().max(ynew[i].abs());
            err = err.max(if sc > 0.0 {
                e.abs() / sc
            } else {
                e.abs() / f64::MIN_POSITIVE
            });
        }
        if err.is_nan() || err > 1e300 || !all_finite(&ynew) || !all_finite(&k7) {
            stats.rejected += 1;
            bad_tries += 1;
            if bad_tries > 200 {
                break StopReason::Undefined;
            }
            h *= 0.25;
            continue;
        }
        if err > 1.0 {
            stats.rejected += 1;
            h *= (0.9 * err.powf(-0.2)).max(0.1);
            continue;
        }
        let moved = ynew
            .iter()
            .zip(&y)
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f64>()
            .sqrt();
        if moved > opts.max_step_distance {
            stats.rejected += 1;
            h *= (0.9 * opts.max_step_distance / moved).max(0.1);
            continue;
        }
        bad_tries = 0;

        // Dense output coefficients for this step.
        seg.t0 = t;
        seg.h = t_new - t;
        for i in 0..n {
            let ydiff = ynew[i] - y[i];
            let bspl = hs * k1[i] - ydiff;
            seg.coeffs[i] = y[i];
            seg.coeffs[n + i] = ydiff;
            seg.coeffs[2 * n + i] = bspl;
            seg.coeffs[3 * n + i] = ydiff - hs * k7[i] - bspl;
            seg.coeffs[4 * n + i] =
                hs * (D1 * k1[i] + D3 * k3[i] + D4 * k4[i] + D5 * k5[i] + D6 * k6[i] + D7 * k7[i]);
        }

        // Events.
        let mut terminal: Option<usize> = None;
        let mut hits: Vec<(f64, usize)> = Vec::new();
        for (idx, ev) in events.iter().enumerate() {
            let g1 = (ev.g)(t_new, &ynew);
            let g0 = g_prev[idx];
            g_prev[idx] = g1;
            if !crossed(ev.direction, g0, g1) {
                continue;
            }
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            for _ in 0..100 {
                if (hi - lo) * seg.h.abs() <= 4.0 * f64::EPSILON * t.abs().max(1.0) {
                    break;
                }
                let mid = 0.5 * (lo + hi);
                seg.eval_into(mid, &mut yi);
                let gm = (ev.g)(t + mid * seg.h, &yi);
                if crossed(ev.direction, g0, gm) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hits.push((hi, idx));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (theta, idx) in hits {
            let th = if theta >= 1.0 { 1.0 } else { theta };
            let te = if th >= 1.0 { t_new } else { t + th * seg.h };
            seg.eval_into(th, &mut yi);
            if th >= 1.0 {
                yi.copy_from_slice(&ynew);
            }
            let ev = &events[idx];
            if ev.accept.as_ref().is_some_and(|a| !a(te, &yi)) {
                continue;
            }
            sol.events.push(EventHit {
                event: idx,
                t: te,
                y: yi.clone(),
            });
            hit_counts[idx] += 1;
            if ev.stop_after.is_some_and(|k| hit_counts[idx] >= k) {
                terminal = Some(idx);
                break;
            }
        }

        stats.accepted += 1;
        if opts.dense {
            sol.dense.push(seg.clone());
        }
        if let Some(idx) = terminal {
            if let Some((te, ye)) = sol.events.last().map(|e| (e.t, e.y.clone())) {
                sol.t.push(te);
                sol.y.extend_from_slice(&ye);
            }
            break StopReason::HitEvent { index: idx };
        }

        t = t_new;
        std::mem::swap(&mut y, &mut ynew);
        std::mem::swap(&mut k1, &mut k7);
        sol.t.push(t);
        sol.y.extend_from_slice(&y);

        if out_of_bounds(&y) {
            break StopReason::LeftDomain;
        }
        if max_abs(&y) > blowup || max_abs(&k1) > blowup {
            break StopReason::BlewUp;
        }
        let fac = (0.9 * err.max(1e-10).powf(-0.2)).min(5.0);
        h = (h * fac).min(h_max);
    };
    sol.stop = stop;
    sol.stats = stats;
    sol
}

/// Hairer's starting step heuristic.
#[allow(clippy::too_many_arguments)]
fn initial_step(
    eval: &mut impl FnMut(f64, &[f64], &mut [f64]),
    t: f64,
    y: &[f64],
    f0: &[f64],
    dir: f64,
    rtol: f64,
    atol: f64,
    h_max: f64,
) -> f64 {
    let n = y.len() as f64;
    let sk = |v: f64| atol + rtol * v.abs();
    let dnf = (f0
        .iter()
        .zip(y)
        .map(|(&f, &v)| (f / sk(v)).powi(2))
        .sum::<f64>()
        / n)
        .sqrt();
    let dny = (y.iter().map(|&v| (v / sk(v)).powi(2)).sum::<f64>() / n).sqrt();
    let mut h = if dnf <= 1e-5 || dny <= 1e-5 {
        1e-6
    } else {
        0.01 * dny / dnf
    };
    h = h.min(h_max);
    let y1: Vec<f64> = y.iter().zip(f0).map(|(&v, &f)| v + dir * h * f).collect();
    let mut f1 = vec![0.0; y.len()];
    eval(t + dir * h, &y1, &mut f1);
    let der2 = (f1
        .iter()
        .zip(f0)
        .zip(y)
        .map(|((&a, &b), &v)| ((a - b) / sk(v)).powi(2))
        .sum::<f64>()
        / n)
        .sqrt()
        / h;
    let der12 = der2.abs().max(dnf);
    let h1 = if !der12.is_finite() {
        h * 1e-3
    } else if der12 <= 1e-15 {
        (h * 1e-3).max(1e-6)
    } else {
        (0.01 / der12).powf(0.2)
    };
    (100.0 * h).min(h1).min(h_max).max(f64::MIN_POSITIVE)
}

/// Classic fixed-step fourth-order Runge–Kutta: `steps` steps of size `h` (may be negative).
///
/// Stops early with [`StopReason::Undefined`] on a non-finite state or
/// [`StopReason::BlewUp`] beyond `1e12`.
pub fn rk4<F>(f: F, t0: f64, y0: &[f64], h: f64, steps: usize) -> Solution
where
    F: Fn(f64, &[f64], &mut [f64]),
{
    let n = y0.len();
    if n == 0 || !all_finite(y0) || !t0.is_finite() || !h.is_finite() {
        return Solution::empty(n, StopReason::InvalidInput);
    }
    let mut sol = Solution::empty(n, StopReason::Finished);
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    let mut y = y0.to_vec();
    let mut t = t0;
    sol.t.push(t);
    sol.y.extend_from_slice(&y);
    for _ in 0..steps {
        f(t, &y, &mut k1);
        for i in 0..n {
            tmp[i] = y[i] + 0.5 * h * k1[i];
        }
        f(t + 0.5 * h, &tmp, &mut k2);
        for i in 0..n {
            tmp[i] = y[i] + 0.5 * h * k2[i];
        }
        f(t + 0.5 * h, &tmp, &mut k3);
        for i in 0..n {
            tmp[i] = y[i] + h * k3[i];
        }
        f(t + h, &tmp, &mut k4);
        sol.stats.evaluations += 4;
        for i in 0..n {
            y[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
        t += h;
        sol.stats.accepted += 1;
        if !all_finite(&y) {
            sol.stop = StopReason::Undefined;
            break;
        }
        sol.t.push(t);
        sol.y.extend_from_slice(&y);
        if max_abs(&y) > 1e12 {
            sol.stop = StopReason::BlewUp;
            break;
        }
    }
    sol
}

/// Options for planar trajectories through a point.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TrajectoryOptions {
    /// Time to integrate forwards (`≥ 0`).
    pub t_forward: f64,
    /// Time to integrate backwards (`≥ 0`).
    pub t_backward: f64,
    /// Stop on leaving this box.
    pub bounds: Option<Rect>,
    /// Solver options (`bounds` there is overridden by the box above when set).
    pub ode: OdeOptions,
}

impl Default for TrajectoryOptions {
    fn default() -> Self {
        Self {
            t_forward: 20.0,
            t_backward: 20.0,
            bounds: None,
            ode: OdeOptions::default(),
        }
    }
}

/// A planar trajectory through a point, backward part reversed and joined to the forward part.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trajectory2 {
    /// Signed times (negative before the start point).
    pub t: Vec<f64>,
    pub points: Vec<[f64; 2]>,
    /// Index of the start point in `t`/`points`.
    pub start_index: usize,
    /// Why the backward part stopped (`None` if not integrated).
    pub stop_backward: Option<StopReason>,
    /// Why the forward part stopped (`None` if not integrated).
    pub stop_forward: Option<StopReason>,
}

impl Trajectory2 {
    /// The point at signed time `t`, linearly interpolated between samples.
    pub fn point_at(&self, t: f64) -> Option<[f64; 2]> {
        let k = self.t.partition_point(|&s| s <= t);
        if k == 0 {
            return (self.t.first() == Some(&t)).then(|| self.points[0]);
        }
        let a = k - 1;
        if a + 1 >= self.t.len() {
            return (self.t.last() == Some(&t)).then(|| self.points[a]);
        }
        let u = (t - self.t[a]) / (self.t[a + 1] - self.t[a]);
        let (p, q) = (self.points[a], self.points[a + 1]);
        Some([p[0] + u * (q[0] - p[0]), p[1] + u * (q[1] - p[1])])
    }
}

/// Integrate the autonomous planar field `(x, y) ↦ f(x, y)` from `p0` up to signed time `t_end`.
pub fn flow_2d<F>(f: F, p0: [f64; 2], t_end: f64, opts: &OdeOptions) -> Solution
where
    F: Fn(f64, f64) -> (f64, f64),
{
    solve(
        |_, y: &[f64], out: &mut [f64]| {
            let (u, v) = f(y[0], y[1]);
            out[0] = u;
            out[1] = v;
        },
        0.0,
        &p0,
        t_end,
        opts,
    )
}

/// The trajectory of the planar autonomous field `f` through `p0`, forwards and backwards
/// (v1's `integ`).
pub fn trajectory_2d<F>(f: F, p0: [f64; 2], opts: &TrajectoryOptions) -> Trajectory2
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let mut ode = opts.ode.clone();
    if let Some(b) = opts.bounds {
        ode.bounds = Some(vec![[b.x_min, b.x_max], [b.y_min, b.y_max]]);
    }
    // `span` is a duration; the solver handles negative (backward) end times directly.
    let run = |span: f64, sign: f64| {
        (span.is_finite() && span > 0.0).then(|| flow_2d(&f, p0, sign * span, &ode))
    };
    let bw = run(opts.t_backward, -1.0);
    let fw = run(opts.t_forward, 1.0);

    let mut t = Vec::new();
    let mut points = Vec::new();
    if let Some(b) = &bw {
        for (s, p) in b.samples().collect::<Vec<_>>().into_iter().rev() {
            t.push(s);
            points.push([p[0], p[1]]);
        }
    }
    if t.is_empty() {
        t.push(0.0);
        points.push(p0);
    }
    let start_index = t.len() - 1;
    if let Some(fw) = &fw {
        for (s, p) in fw.samples().skip(1) {
            t.push(s);
            points.push([p[0], p[1]]);
        }
    }
    Trajectory2 {
        t,
        points,
        start_index,
        stop_backward: bw.map(|s| s.stop),
        stop_forward: fw.map(|s| s.stop),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn harmonic(_: f64, y: &[f64], out: &mut [f64]) {
        out[0] = y[1];
        out[1] = -y[0];
    }

    #[test]
    fn harmonic_oscillator_conserves_energy_over_ten_periods() {
        let opts = OdeOptions {
            rtol: 1e-10,
            atol: 1e-12,
            ..Default::default()
        };
        let sol = solve(harmonic, 0.0, &[1.0, 0.0], 20.0 * PI, &opts);
        assert_eq!(sol.stop, StopReason::Finished);
        for (_, s) in sol.samples() {
            let e = 0.5 * (s[0] * s[0] + s[1] * s[1]);
            assert!((e - 0.5).abs() < 1e-6, "energy drift {e}");
        }
        let end = sol.final_state().unwrap();
        assert!((end[0] - 1.0).abs() < 1e-6 && end[1].abs() < 1e-6);
        assert!((sol.final_time().unwrap() - 20.0 * PI).abs() < 1e-12);
    }

    #[test]
    fn exponential_decay_matches_exp_including_dense_output() {
        let opts = OdeOptions {
            rtol: 1e-8,
            atol: 1e-12,
            ..Default::default()
        };
        let sol = solve(|_, y, o| o[0] = -y[0], 0.0, &[1.0], 10.0, &opts);
        assert_eq!(sol.stop, StopReason::Finished);
        for (t, s) in sol.samples() {
            assert!(
                (s[0] - (-t).exp()).abs() <= 1e-7 * (-t).exp() + 1e-12,
                "t={t}"
            );
        }
        for k in 0..200 {
            let t = 0.05 * k as f64 + 0.0123;
            let y = sol.interpolate(t).unwrap()[0];
            assert!(
                (y - (-t).exp()).abs() <= 1e-6 * (-t).exp() + 1e-12,
                "dense t={t}"
            );
        }
        assert!(sol.interpolate(10.5).is_none());
    }

    #[test]
    fn backward_integration_and_nonautonomous_field() {
        // y' = t, y(2) = 2  =>  y = t²/2
        let sol = solve(
            |t, _, o| o[0] = t,
            2.0,
            &[2.0],
            -1.0,
            &OdeOptions::default(),
        );
        assert_eq!(sol.stop, StopReason::Finished);
        let end = sol.final_state().unwrap()[0];
        assert!((end - 0.5).abs() < 1e-9);
        let mid = sol.interpolate(0.5).unwrap()[0];
        assert!((mid - 0.125).abs() < 1e-8);
    }

    #[test]
    fn stop_reasons() {
        let o = OdeOptions::default();
        // blow-up: y' = y², y(0) = 1 explodes at t = 1
        let s = solve(|_, y, out| out[0] = y[0] * y[0], 0.0, &[1.0], 2.0, &o);
        assert!(
            matches!(s.stop, StopReason::BlewUp | StopReason::StepTooSmall),
            "{:?}",
            s.stop
        );
        // left domain
        let ob = OdeOptions {
            bounds: Some(vec![[-1.0, 1.0]]),
            ..o.clone()
        };
        let s = solve(|_, _, out| out[0] = 1.0, 0.0, &[0.0], 5.0, &ob);
        assert_eq!(s.stop, StopReason::LeftDomain);
        // at rest
        let s = solve(|_, y, out| out[0] = -y[0], 0.0, &[0.0], 5.0, &o);
        assert_eq!(s.stop, StopReason::Stalled);
        // max steps
        let om = OdeOptions {
            max_steps: 3,
            h_max: 0.01,
            ..o.clone()
        };
        let s = solve(harmonic, 0.0, &[1.0, 0.0], 5.0, &om);
        assert_eq!(s.stop, StopReason::MaxSteps);
        // undefined and invalid
        let s = solve(|_, _, out| out[0] = f64::NAN, 0.0, &[0.0], 1.0, &o);
        assert_eq!(s.stop, StopReason::Undefined);
        let s = solve(harmonic, 0.0, &[], 1.0, &o);
        assert_eq!(s.stop, StopReason::InvalidInput);
        let s = solve(harmonic, 0.0, &[f64::NAN, 0.0], 1.0, &o);
        assert_eq!(s.stop, StopReason::InvalidInput);
    }

    #[test]
    fn terminal_event_locates_zero_crossing() {
        // x = cos t: first falling crossing of x = 0 at π/2, second (rising) at 3π/2
        let ev = Event::new(|_, y: &[f64]| y[0])
            .direction(Crossing::Rising)
            .terminal();
        let opts = OdeOptions {
            rtol: 1e-10,
            atol: 1e-12,
            ..Default::default()
        };
        let s = solve_with_events(harmonic, 0.0, &[1.0, 0.0], 10.0, &opts, &[ev]);
        assert_eq!(s.stop, StopReason::HitEvent { index: 0 });
        assert!((s.final_time().unwrap() - 1.5 * PI).abs() < 1e-9);
        assert_eq!(s.events.len(), 1);
        // non-terminal: count all crossings in [0, 10]
        let ev = Event::new(|_, y: &[f64]| y[0]);
        let s = solve_with_events(harmonic, 0.0, &[1.0, 0.0], 10.0, &opts, &[ev]);
        assert_eq!(s.events.len(), 3); // π/2, 3π/2, 5π/2
    }

    #[test]
    fn rk4_is_fourth_order() {
        let err = |h: f64| {
            let n = (1.0 / h).round() as usize;
            let s = rk4(|_, y, o| o[0] = -y[0], 0.0, &[1.0], h, n);
            (s.final_state().unwrap()[0] - (-1.0f64).exp()).abs()
        };
        let ratio = err(0.1) / err(0.05);
        assert!(ratio > 14.0 && ratio < 18.0, "{ratio}");
    }

    #[test]
    fn planar_trajectory_joins_both_directions() {
        let opts = TrajectoryOptions {
            t_forward: 1.0,
            t_backward: 1.0,
            ..Default::default()
        };
        let tr = trajectory_2d(|x, y| (y, -x), [1.0, 0.0], &opts);
        assert_eq!(tr.points[tr.start_index], [1.0, 0.0]);
        assert_eq!(tr.stop_forward, Some(StopReason::Finished));
        assert_eq!(tr.stop_backward, Some(StopReason::Finished));
        assert!((tr.t[0] + 1.0).abs() < 1e-12 && (tr.t.last().unwrap() - 1.0).abs() < 1e-12);
        let p = tr.points[0];
        assert!((p[0] - 1f64.cos()).abs() < 1e-7 && (p[1] - 1f64.sin()).abs() < 1e-7);
        assert!(tr.t.windows(2).all(|w| w[1] > w[0]));
    }
}
