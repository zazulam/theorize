//! Evenly spaced streamlines (Jobard & Lefer, 1997) and particle advection, ported from v1's
//! `computeStreams` and `stepParticles` to world coordinates.
//!
//! Distances are Euclidean in the plane of the field, so for a view with very different x and
//! y scales, rescale the field to screen units first.

use serde::Serialize;

use super::phase::field_scale;
use super::{Rect, Rng};

/// Options for [`streamlines`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StreamlineOptions {
    /// Separation between streamlines (world units).
    pub dsep: f64,
    /// A streamline stops when it comes within `dtest_ratio · dsep` of another.
    pub dtest_ratio: f64,
    /// Integration step (world units); default `dsep / 11`.
    pub step: Option<f64>,
    /// Seed for the jittered, shuffled seed points.
    pub seed: u32,
    /// Discard streamlines with fewer points.
    pub min_points: usize,
}

impl Default for StreamlineOptions {
    fn default() -> Self {
        Self {
            dsep: 0.25,
            dtest_ratio: 0.5,
            step: None,
            seed: 7,
            min_points: 6,
        }
    }
}

/// One streamline with the field speed at each point (for colouring).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Streamline {
    pub points: Vec<[f64; 2]>,
    pub speeds: Vec<f64>,
}

/// Spatial hash of streamline samples `(x, y, line id, arclength)`.
struct Cells {
    region: Rect,
    size: f64,
    w: usize,
    h: usize,
    cells: Vec<Vec<(f64, f64, usize, f64)>>,
}

impl Cells {
    fn new(region: Rect, size: f64) -> Self {
        let w = (region.width() / size).ceil() as usize + 1;
        let h = (region.height() / size).ceil() as usize + 1;
        Self {
            region,
            size,
            w,
            h,
            cells: vec![Vec::new(); w * h],
        }
    }

    fn index(&self, v: f64, lo: f64, n: usize) -> usize {
        (((v - lo) / self.size).floor().max(0.0) as usize).min(n - 1)
    }

    fn add(&mut self, x: f64, y: f64, id: usize, arc: f64) {
        let i = self.index(x, self.region.x_min, self.w);
        let j = self.index(y, self.region.y_min, self.h);
        self.cells[j * self.w + i].push((x, y, id, arc));
    }

    /// Is any sample within `d` of `(x, y)`, ignoring samples of line `id` within `skip`
    /// arclength of `arc`?
    fn near(&self, x: f64, y: f64, d: f64, id: Option<usize>, arc: f64, skip: f64) -> bool {
        let r = self.region;
        let i0 = self.index(x - d, r.x_min, self.w);
        let i1 = self.index(x + d, r.x_min, self.w);
        let j0 = self.index(y - d, r.y_min, self.h);
        let j1 = self.index(y + d, r.y_min, self.h);
        (j0..=j1).any(|j| {
            (i0..=i1).any(|i| {
                self.cells[j * self.w + i]
                    .iter()
                    .any(|&(px, py, pid, parc)| {
                        if Some(pid) == id && (parc - arc).abs() < skip {
                            return false;
                        }
                        (px - x).powi(2) + (py - y).powi(2) < d * d
                    })
            })
        })
    }
}

/// Evenly spaced streamlines of the planar field `f` in `region`.
pub fn streamlines<F>(f: F, region: &Rect, opts: &StreamlineOptions) -> Vec<Streamline>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let dsep = opts.dsep;
    if !region.is_valid() || !dsep.is_finite() || dsep <= 0.0 {
        return Vec::new();
    }
    // cap the work: at most ~250 000 seeds
    if region.width() * region.height() / (dsep * dsep) > 250_000.0 {
        return Vec::new();
    }
    let dtest = dsep * opts.dtest_ratio.clamp(0.05, 1.0);
    let step = opts
        .step
        .filter(|s| *s > 0.0 && s.is_finite())
        .unwrap_or(dsep / 11.0);
    let refq = field_scale(&f, region);
    let dir_at = |x: f64, y: f64| -> Option<([f64; 2], f64)> {
        let (u, v) = f(x, y);
        let m = u.hypot(v);
        (m.is_finite() && m > 1e-12 * refq).then(|| ([u / m, v / m], m))
    };
    let mut cells = Cells::new(*region, dtest);
    let mut rng = Rng::new(opts.seed);
    let mut seeds = Vec::new();
    let mut y = region.y_min + dsep / 2.0;
    while y < region.y_max {
        let mut x = region.x_min + dsep / 2.0;
        while x < region.x_max {
            let jx = (rng.next_f64() - 0.5) * dsep * 0.6;
            let jy = (rng.next_f64() - 0.5) * dsep * 0.6;
            seeds.push([x + jx, y + jy]);
            x += dsep;
        }
        y += dsep;
    }
    for k in (1..seeds.len()).rev() {
        let j = ((rng.next_f64() * (k + 1) as f64) as usize).min(k);
        seeds.swap(k, j);
    }
    let max_steps = ((3.0 * (region.width() + region.height())) / step).ceil() as usize;
    let mut lines = Vec::new();
    for [sx, sy] in seeds {
        if !region.contains(sx, sy) || cells.near(sx, sy, dsep, None, 0.0, 0.0) {
            continue;
        }
        let Some((_, m0)) = dir_at(sx, sy) else {
            continue;
        };
        let id = lines.len();
        cells.add(sx, sy, id, 0.0);
        let mut half = |sign: f64| {
            let mut pts = Vec::new();
            let mut speeds = Vec::new();
            let (mut x, mut y, mut arc) = (sx, sy, 0.0);
            for k in 0..max_steps {
                let Some((d1, _)) = dir_at(x, y) else { break };
                let (xm, ym) = (x + 0.5 * step * sign * d1[0], y + 0.5 * step * sign * d1[1]);
                let Some((d2, m)) = dir_at(xm, ym) else { break };
                if d1[0] * d2[0] + d1[1] * d2[1] < 0.3 {
                    break;
                }
                let (xn, yn) = (x + step * sign * d2[0], y + step * sign * d2[1]);
                if !region.contains(xn, yn) {
                    break;
                }
                arc += step * sign;
                if cells.near(xn, yn, dtest, Some(id), arc, 3.0 * dsep) {
                    break;
                }
                cells.add(xn, yn, id, arc);
                pts.push([xn, yn]);
                speeds.push(m);
                (x, y) = (xn, yn);
                if k as f64 * step > 3.0 * dsep && (xn - sx).hypot(yn - sy) < 1.5 * step {
                    break;
                }
            }
            (pts, speeds)
        };
        let (fp, fs) = half(1.0);
        let (bp, bs) = half(-1.0);
        let n = fp.len() + bp.len() + 1;
        if n < opts.min_points.max(2) {
            continue;
        }
        let mut points: Vec<[f64; 2]> = bp.into_iter().rev().collect();
        let mut speeds: Vec<f64> = bs.into_iter().rev().collect();
        points.push([sx, sy]);
        speeds.push(m0);
        points.extend(fp);
        speeds.extend(fs);
        lines.push(Streamline { points, speeds });
    }
    lines
}

/// One explicit-midpoint step of `p' = f(p)` with time step `dt`; `None` if the field is not
/// finite along the way.
pub fn advect_midpoint<F>(f: F, p: [f64; 2], dt: f64) -> Option<[f64; 2]>
where
    F: Fn(f64, f64) -> (f64, f64),
{
    let (u, v) = f(p[0], p[1]);
    let (u2, v2) = f(p[0] + 0.5 * dt * u, p[1] + 0.5 * dt * v);
    let q = [p[0] + dt * u2, p[1] + dt * v2];
    (q[0].is_finite() && q[1].is_finite()).then_some(q)
}

/// A moved particle: a trail segment to draw.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ParticleMove {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub speed: f64,
}

/// A population of particles advected by a planar field and respawned at random in a region
/// when they age out, stall, or leave it (v1's particle field).
#[derive(Clone, Debug)]
pub struct Particles {
    pub positions: Vec<[f64; 2]>,
    pub age: Vec<f64>,
    pub life: Vec<f64>,
    pub region: Rect,
    rng: Rng,
}

impl Particles {
    /// `n` particles spread uniformly over `region`, with staggered ages.
    pub fn new(n: usize, region: Rect, seed: u32) -> Self {
        let mut p = Self {
            positions: vec![[0.0; 2]; n],
            age: vec![0.0; n],
            life: vec![0.0; n],
            region,
            rng: Rng::new(seed),
        };
        for i in 0..n {
            p.respawn(i, true);
        }
        p
    }

    fn respawn(&mut self, i: usize, initial: bool) {
        let r = self.region;
        self.positions[i] = [
            r.x_min + self.rng.next_f64() * r.width(),
            r.y_min + self.rng.next_f64() * r.height(),
        ];
        self.life[i] = 50.0 + self.rng.next_f64() * 130.0;
        self.age[i] = if initial {
            self.rng.next_f64() * self.life[i]
        } else {
            0.0
        };
    }

    /// Advance every particle by one midpoint step of `dt`, shortened so that no particle
    /// moves more than `max_disp`. Returns the trail segments of the particles that moved.
    pub fn step<F>(&mut self, f: F, dt: f64, max_disp: f64) -> Vec<ParticleMove>
    where
        F: Fn(f64, f64) -> (f64, f64),
    {
        let refq = field_scale(&f, &self.region);
        let r = self.region;
        let margin = 0.01 * r.width().max(r.height());
        let mut moves = Vec::with_capacity(self.positions.len());
        for i in 0..self.positions.len() {
            let p = self.positions[i];
            let (u, v) = f(p[0], p[1]);
            let m = u.hypot(v);
            if !m.is_finite() || m <= 1e-9 * refq || self.age[i] > self.life[i] {
                self.respawn(i, false);
                continue;
            }
            let h = if max_disp > 0.0 && m * dt.abs() > max_disp {
                max_disp / m * dt.signum()
            } else {
                dt
            };
            match advect_midpoint(&f, p, h) {
                Some(q)
                    if q[0] >= r.x_min - margin
                        && q[0] <= r.x_max + margin
                        && q[1] >= r.y_min - margin
                        && q[1] <= r.y_max + margin =>
                {
                    moves.push(ParticleMove {
                        from: p,
                        to: q,
                        speed: m,
                    });
                    self.positions[i] = q;
                    self.age[i] += 1.0;
                }
                _ => self.respawn(i, false),
            }
        }
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_streamlines_are_circles_and_separated() {
        let region = Rect::centred(0.0, 0.0, 2.0);
        let opts = StreamlineOptions {
            dsep: 0.2,
            ..Default::default()
        };
        let lines = streamlines(|x, y| (-y, x), &region, &opts);
        assert!(lines.len() >= 5, "{}", lines.len());
        for l in &lines {
            assert_eq!(l.points.len(), l.speeds.len());
            let r0 = l.points[0][0].hypot(l.points[0][1]);
            // midpoint steps along circles drift slowly outward; radius stays nearly constant
            assert!(
                l.points
                    .iter()
                    .all(|p| (p[0].hypot(p[1]) - r0).abs() < 0.05 * r0.max(0.2))
            );
        }
        // distinct lines keep at least dtest apart (sampled check)
        for (a, la) in lines.iter().enumerate() {
            for lb in lines.iter().skip(a + 1) {
                for p in la.points.iter().step_by(5) {
                    for q in lb.points.iter().step_by(5) {
                        assert!((p[0] - q[0]).hypot(p[1] - q[1]) > 0.09);
                    }
                }
            }
        }
        assert!(
            streamlines(
                |x, y| (x, y),
                &region,
                &StreamlineOptions { dsep: 0.0, ..opts }
            )
            .is_empty()
        );
    }

    #[test]
    fn particles_follow_the_flow() {
        let q = advect_midpoint(|_, _| (1.0, 2.0), [0.0, 0.0], 0.5).unwrap();
        assert_eq!(q, [0.5, 1.0]);
        let mut ps = Particles::new(200, Rect::centred(0.0, 0.0, 1.0), 3);
        let moves = ps.step(|_, _| (1.0, 0.0), 0.01, 1.0);
        assert!(moves.len() > 150);
        assert!(
            moves
                .iter()
                .all(|m| (m.to[0] - m.from[0] - 0.01).abs() < 1e-12)
        );
        let moves = ps.step(|_, _| (100.0, 0.0), 1.0, 0.05);
        assert!(
            moves
                .iter()
                .all(|m| (m.to[0] - m.from[0] - 0.05).abs() < 1e-12)
        );
    }
}
