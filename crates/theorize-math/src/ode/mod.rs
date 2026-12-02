//! Ordinary differential equations, phase planes and discrete maps.
//!
//! Ported from the v1 prototype (`math-visualizer/js/ode.js`) and extended:
//!
//! - [`integrate`]: Dormand–Prince 5(4) with adaptive steps, dense output, events and
//!   stop reasons (N-dimensional core); a fixed-step RK4; 2-D trajectory helpers.
//! - [`phase`]: fixed points (grid seeding + damped Newton), Jacobian classification,
//!   separatrices of saddles, nullclines, equilibria of scalar equations `y' = h(t, y)`.
//! - [`limit_cycle`]: Poincaré return maps on a ray and the limit cycles they reveal.
//! - [`maps`]: orbits, cobwebs, period detection, bifurcation diagrams, Lyapunov exponents.
//! - [`contour`]: marching squares with saddle disambiguation, joined into curves.
//! - [`streamlines`]: evenly spaced streamlines (Jobard–Lefer) and particle advection.
//!
//! Everything is generic over the field being analysed: vector fields are closures,
//! `Fn(f64, &[f64], &mut [f64])` for the N-dimensional solver (`t`, state, output) and
//! `Fn(f64, f64) -> (f64, f64)` for planar systems.

pub mod contour;
pub mod integrate;
pub mod limit_cycle;
pub mod maps;
pub mod phase;
pub mod streamlines;

pub use contour::{Curve, Grid, contour_fn, contour_lines, join_segments, marching_squares};
pub use integrate::{
    Crossing, DenseSegment, Event, EventHit, OdeOptions, Solution, SolverStats, StopReason,
    Trajectory2, TrajectoryOptions, flow_2d, rk4, solve, solve_with_events, trajectory_2d,
};
pub use limit_cycle::{
    LimitCycle, LimitCycleOptions, ReturnHit, Section, find_limit_cycles, return_map,
};
pub use maps::{
    BifurcationColumn, bifurcation_diagram, cobweb, detect_period, lyapunov_exponent, orbit,
    orbit_2d,
};
pub use phase::{
    Classification, Equilibrium1d, Equilibrium1dKind, FixedPoint, FixedPointKind,
    FixedPointOptions, NewtonResult, Nullclines, Separatrix, SeparatrixOptions, Stability,
    classify, equilibria_1d, field_scale, find_fixed_points, jacobian, jacobian_2d, newton_2d,
    nullclines, real_roots, separatrices,
};
pub use streamlines::{
    ParticleMove, Particles, Streamline, StreamlineOptions, advect_midpoint, streamlines,
};

use serde::{Deserialize, Serialize};

/// An axis-aligned rectangle `[x_min, x_max] × [y_min, y_max]` in the plane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl Rect {
    /// A rectangle from its bounds (not reordered; see [`Rect::is_valid`]).
    pub const fn new(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Self {
        Self {
            x_min,
            x_max,
            y_min,
            y_max,
        }
    }

    /// The square of half-width `r` centred on `(cx, cy)`.
    pub fn centred(cx: f64, cy: f64, r: f64) -> Self {
        Self::new(cx - r, cx + r, cy - r, cy + r)
    }

    /// Width `x_max - x_min`.
    pub fn width(&self) -> f64 {
        self.x_max - self.x_min
    }

    /// Height `y_max - y_min`.
    pub fn height(&self) -> f64 {
        self.y_max - self.y_min
    }

    /// Centre point.
    pub fn centre(&self) -> [f64; 2] {
        [
            0.5 * (self.x_min + self.x_max),
            0.5 * (self.y_min + self.y_max),
        ]
    }

    /// Length of the diagonal.
    pub fn diagonal(&self) -> f64 {
        self.width().hypot(self.height())
    }

    /// True when all bounds are finite and the rectangle has positive area.
    pub fn is_valid(&self) -> bool {
        [self.x_min, self.x_max, self.y_min, self.y_max]
            .iter()
            .all(|v| v.is_finite())
            && self.x_max > self.x_min
            && self.y_max > self.y_min
    }

    /// Whether `(x, y)` lies in the closed rectangle.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x_min && x <= self.x_max && y >= self.y_min && y <= self.y_max
    }

    /// The rectangle grown by `factor` about its centre (`factor = 1` is the identity).
    pub fn scaled(&self, factor: f64) -> Self {
        let [cx, cy] = self.centre();
        let (hw, hh) = (0.5 * self.width() * factor, 0.5 * self.height() * factor);
        Self::new(cx - hw, cx + hw, cy - hh, cy + hh)
    }
}

/// Small deterministic PRNG (mulberry32, as in v1) for reproducible seeding.
#[derive(Clone, Debug)]
pub(crate) struct Rng(u32);

impl Rng {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// Uniform in `[0, 1)`.
    pub(crate) fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}
