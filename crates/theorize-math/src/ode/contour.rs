//! Marching squares on a sampled grid, with saddle disambiguation by the cell-centre value and
//! a discontinuity filter (v1's `contour`), plus joining of segments into curves.

use std::collections::HashMap;

use serde::Serialize;

use super::Rect;

/// Scalar samples on a regular vertex grid: vertex `(i, j)` is at
/// `(x_min + i·dx, y_min + j·dy)` and its value is `values[j * nx + i]`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Grid {
    pub x_min: f64,
    pub y_min: f64,
    pub dx: f64,
    pub dy: f64,
    pub nx: usize,
    pub ny: usize,
    pub values: Vec<f64>,
}

impl Grid {
    /// Sample `f` at the `nx × ny` vertices spanning `region` (corners included).
    /// Degenerate sizes (`nx < 2`, `ny < 2`) or an invalid region give an empty grid.
    pub fn sample<F>(f: F, region: &Rect, nx: usize, ny: usize) -> Self
    where
        F: Fn(f64, f64) -> f64,
    {
        if nx < 2 || ny < 2 || !region.is_valid() {
            return Self {
                x_min: region.x_min,
                y_min: region.y_min,
                dx: 0.0,
                dy: 0.0,
                nx: 0,
                ny: 0,
                values: Vec::new(),
            };
        }
        let dx = region.width() / (nx - 1) as f64;
        let dy = region.height() / (ny - 1) as f64;
        let mut values = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                values.push(f(
                    region.x_min + i as f64 * dx,
                    region.y_min + j as f64 * dy,
                ));
            }
        }
        Self {
            x_min: region.x_min,
            y_min: region.y_min,
            dx,
            dy,
            nx,
            ny,
            values,
        }
    }

    /// Value at vertex `(i, j)`.
    pub fn get(&self, i: usize, j: usize) -> Option<f64> {
        (i < self.nx)
            .then(|| self.values.get(j * self.nx + i).copied())
            .flatten()
    }

    /// Position of vertex `(i, j)`.
    pub fn point(&self, i: usize, j: usize) -> [f64; 2] {
        [
            self.x_min + i as f64 * self.dx,
            self.y_min + j as f64 * self.dy,
        ]
    }

    fn is_consistent(&self) -> bool {
        self.nx >= 2 && self.ny >= 2 && self.values.len() == self.nx * self.ny
    }
}

/// A polyline. Closed curves do not repeat their first point.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Curve {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

impl Curve {
    /// Arc length, including the closing segment of a closed curve.
    pub fn length(&self) -> f64 {
        let open: f64 = self.points.windows(2).map(|w| dist(w[0], w[1])).sum();
        match (self.closed, self.points.first(), self.points.last()) {
            (true, Some(&a), Some(&b)) => open + dist(a, b),
            _ => open,
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Segments of the level set as pairs of edge ids, with the crossing point of each edge.
struct RawContour {
    segments: Vec<(usize, usize)>,
    points: HashMap<usize, [f64; 2]>,
}

fn march(grid: &Grid, level: f64, check: Option<&dyn Fn(f64, f64) -> f64>) -> RawContour {
    let mut raw = RawContour {
        segments: Vec::new(),
        points: HashMap::new(),
    };
    if !grid.is_consistent() {
        return raw;
    }
    let nx = grid.nx;
    let v = |i: usize, j: usize| grid.values[j * nx + i] - level;
    // Edge ids: 2·(j·nx + i) for (i,j)–(i+1,j), 2·(j·nx + i) + 1 for (i,j)–(i,j+1).
    let mut bad: HashMap<usize, bool> = HashMap::new();
    let mut crossing =
        |id: usize, (i0, j0): (usize, usize), (i1, j1): (usize, usize)| -> Option<usize> {
            let (a, b) = (v(i0, j0), v(i1, j1));
            if (a > 0.0) == (b > 0.0) {
                return None;
            }
            if let Some(&is_bad) = bad.get(&id) {
                return Some(if is_bad { usize::MAX } else { id });
            }
            let [xa, ya] = grid.point(i0, j0);
            let [xb, yb] = grid.point(i1, j1);
            let at = |t: f64| [xa + t * (xb - xa), ya + t * (yb - ya)];
            let (p, is_bad) = match check {
                None => (at(a / (a - b)), false),
                Some(f) => {
                    // Bisect along the edge: converges to a root, or to a pole where |f| explodes.
                    let (mut lo, mut hi) = (0.0f64, 1.0f64);
                    let mut ok = true;
                    for _ in 0..48 {
                        let mid = 0.5 * (lo + hi);
                        let q = at(mid);
                        let g = f(q[0], q[1]) - level;
                        if g.is_nan() {
                            ok = false;
                            break;
                        }
                        if g == 0.0 {
                            (lo, hi) = (mid, mid);
                            break;
                        }
                        if (g > 0.0) == (a > 0.0) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    let p = at(0.5 * (lo + hi));
                    let g = f(p[0], p[1]) - level;
                    (p, !ok || g.is_nan() || g.abs() > a.abs().max(b.abs()))
                }
            };
            bad.insert(id, is_bad);
            if is_bad {
                return Some(usize::MAX);
            }
            raw.points.insert(id, p);
            Some(id)
        };
    for j in 0..grid.ny - 1 {
        for i in 0..nx - 1 {
            let (a, b, c, d) = (v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1));
            if !(a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite()) {
                continue;
            }
            let sa = a > 0.0;
            if sa == (b > 0.0) && sa == (c > 0.0) && sa == (d > 0.0) {
                continue;
            }
            let h = |i: usize, j: usize| 2 * (j * nx + i);
            let e = [
                crossing(h(i, j), (i, j), (i + 1, j)),
                crossing(h(i + 1, j) + 1, (i + 1, j), (i + 1, j + 1)),
                crossing(h(i, j + 1), (i, j + 1), (i + 1, j + 1)),
                crossing(h(i, j) + 1, (i, j), (i, j + 1)),
            ];
            let hits: Vec<usize> = e.iter().flatten().copied().collect();
            let mut seg = |p: usize, q: usize| {
                if p != usize::MAX && q != usize::MAX {
                    raw.segments.push((p, q));
                }
            };
            match hits.len() {
                2 => seg(hits[0], hits[1]),
                4 => {
                    // saddle cell: decide the pairing by the value at the centre
                    let [e0, e1, e2, e3] = [hits[0], hits[1], hits[2], hits[3]];
                    if (0.25 * (a + b + c + d) > 0.0) == sa {
                        seg(e0, e1);
                        seg(e2, e3);
                    } else {
                        seg(e3, e0);
                        seg(e1, e2);
                    }
                }
                _ => {}
            }
        }
    }
    raw
}

/// The level set `{grid = level}` as unjoined segments.
///
/// `check`, if given, is the sampled function itself: each crossing is refined by bisection
/// along its edge and discarded if `|check − level|` there exceeds both endpoint values
/// (a jump through a pole, not a root). Without it, crossings are linearly interpolated.
pub fn marching_squares(
    grid: &Grid,
    level: f64,
    check: Option<&dyn Fn(f64, f64) -> f64>,
) -> Vec<[[f64; 2]; 2]> {
    let raw = march(grid, level, check);
    raw.segments
        .iter()
        .filter_map(|&(p, q)| Some([*raw.points.get(&p)?, *raw.points.get(&q)?]))
        .collect()
}

/// The level set `{grid = level}` joined into curves (exact joining via shared grid edges).
pub fn contour_lines(
    grid: &Grid,
    level: f64,
    check: Option<&dyn Fn(f64, f64) -> f64>,
) -> Vec<Curve> {
    let raw = march(grid, level, check);
    chain(&raw.segments, |id| {
        raw.points.get(&id).copied().unwrap_or([f64::NAN; 2])
    })
}

/// The level set `{f = level}` in `region` on an `nx × ny` vertex grid, joined into curves.
pub fn contour_fn<F>(f: F, region: &Rect, nx: usize, ny: usize, level: f64) -> Vec<Curve>
where
    F: Fn(f64, f64) -> f64,
{
    let grid = Grid::sample(&f, region, nx, ny);
    contour_lines(&grid, level, Some(&f))
}

/// Join an arbitrary soup of segments into polylines, merging endpoints closer than `tol`.
pub fn join_segments(segments: &[[[f64; 2]; 2]], tol: f64) -> Vec<Curve> {
    let tol = if tol > 0.0 && tol.is_finite() {
        tol
    } else {
        1e-12
    };
    let key = |p: [f64; 2]| ((p[0] / tol).round() as i64, (p[1] / tol).round() as i64);
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut nodes: Vec<[f64; 2]> = Vec::new();
    let mut node_of = |p: [f64; 2]| -> usize {
        let (kx, ky) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids) = buckets.get(&(kx + dx, ky + dy))
                    && let Some(&id) = ids.iter().find(|&&id| dist(nodes[id], p) <= tol)
                {
                    return id;
                }
            }
        }
        nodes.push(p);
        buckets.entry((kx, ky)).or_default().push(nodes.len() - 1);
        nodes.len() - 1
    };
    let segs: Vec<(usize, usize)> = segments
        .iter()
        .filter(|s| s.iter().flatten().all(|v| v.is_finite()))
        .map(|s| (node_of(s[0]), node_of(s[1])))
        .filter(|(a, b)| a != b)
        .collect();
    chain(&segs, |id| nodes[id])
}

/// Walk segments sharing node ids into maximal chains.
fn chain(segs: &[(usize, usize)], pos: impl Fn(usize) -> [f64; 2]) -> Vec<Curve> {
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &(a, b)) in segs.iter().enumerate() {
        at.entry(a).or_default().push(k);
        at.entry(b).or_default().push(k);
    }
    let mut used = vec![false; segs.len()];
    let mut curves = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (first, mut end) = segs[start];
        let mut ids = std::collections::VecDeque::from([first, end]);
        let next_from = |node: usize, used: &mut Vec<bool>| -> Option<usize> {
            let k = *at.get(&node)?.iter().find(|&&k| !used[k])?;
            used[k] = true;
            let (a, b) = segs[k];
            Some(if a == node { b } else { a })
        };
        let mut closed = false;
        while let Some(n) = next_from(end, &mut used) {
            if n == first {
                closed = true;
                break;
            }
            ids.push_back(n);
            end = n;
        }
        if !closed {
            let mut begin = first;
            while let Some(n) = next_from(begin, &mut used) {
                ids.push_front(n);
                begin = n;
            }
        }
        curves.push(Curve {
            points: ids.into_iter().map(&pos).collect(),
            closed,
        });
    }
    curves
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn unit_circle_is_one_closed_curve_of_length_two_pi() {
        let curves = contour_fn(
            |x, y| x * x + y * y - 1.0,
            &Rect::centred(0.0, 0.0, 1.5),
            151,
            151,
            0.0,
        );
        assert_eq!(curves.len(), 1);
        assert!(curves[0].closed);
        let l = curves[0].length();
        assert!((l - 2.0 * PI).abs() < 2e-3, "{l}");
        assert!(
            curves[0]
                .points
                .iter()
                .all(|p| (p[0].hypot(p[1]) - 1.0).abs() < 1e-3)
        );
    }

    #[test]
    fn saddle_cells_are_disambiguated() {
        // xy = 0.01: two hyperbola branches that never touch
        let curves = contour_fn(|x, y| x * y, &Rect::centred(0.0, 0.0, 1.0), 20, 20, 0.01);
        assert_eq!(curves.len(), 2);
        assert!(curves.iter().all(|c| !c.closed));
        for c in &curves {
            assert!(c.points.iter().all(|p| p[0] * p[1] > 0.0));
        }
    }

    #[test]
    fn poles_are_not_contours() {
        // tan-like jump: 1/x has a sign change at 0 but no root
        let curves = contour_fn(
            |x, _| 1.0 / (x - 0.013),
            &Rect::centred(0.0, 0.0, 1.0),
            30,
            30,
            0.0,
        );
        assert!(curves.is_empty(), "{curves:?}");
    }

    #[test]
    fn joining_soup_and_bad_input() {
        let segs = [
            [[1.0, 0.0], [2.0, 0.0]],
            [[0.0, 0.0], [1.0, 0.0]],
            [[2.0, 0.0], [2.0, 1.0]],
        ];
        let c = join_segments(&segs, 1e-9);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].points,
            vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0]]
        );
        let g = Grid::sample(|x, _| x, &Rect::new(0.0, 1.0, 0.0, 1.0), 1, 5);
        assert!(contour_lines(&g, 0.5, None).is_empty());
        let mut g = Grid::sample(|x, _| x, &Rect::new(0.0, 1.0, 0.0, 1.0), 3, 3);
        g.values.pop();
        assert!(marching_squares(&g, 0.5, None).is_empty());
    }
}
