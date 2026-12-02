//! Cayley graphs and v1's layouts: rings and double rings for cyclic and dihedral-like groups,
//! torus/nested layouts for products, stress majorisation otherwise, and the layered layout of
//! the subgroup lattice. Positions are 3D (`z = 0` for flat layouts) and normalised to the unit
//! ball, as in v1.

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

use serde::Serialize;

use super::{FiniteGroup, SubgroupLattice, factorize};

/// Which Cayley-graph layout to compute.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum LayoutKind {
    /// v1's "Symmetric": a ring for cyclic groups, two rings for groups with an index-2 cyclic
    /// subgroup among the generators, nested layouts for products, stress otherwise.
    Symmetric,
    /// v1's "Spring": stress majorisation on graph distances for the chosen generators.
    Spring,
}

/// One edge `x → x·s` of a Cayley graph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CayleyEdge {
    /// Source element.
    pub from: usize,
    /// Target element `from · generator`.
    pub to: usize,
    /// The generator (an element index).
    pub generator: usize,
    /// Position of the generator in the list given (for colours).
    pub generator_index: usize,
    /// Whether the generator is an involution (drawn as one plain edge, listed once).
    pub involution: bool,
}

/// The (right) Cayley graph for a set of generators.
#[derive(Clone, Debug, Serialize)]
pub struct CayleyGraph {
    /// Vertex labels, by element index.
    pub vertices: Vec<String>,
    /// The generators, without identity or repeats.
    pub generators: Vec<usize>,
    /// Edges `x → x·s`.
    pub edges: Vec<CayleyEdge>,
    /// Number of connected components: the index of `⟨generators⟩` (one per left coset).
    pub components: usize,
}

/// A node of the lattice layout: one subgroup, or one conjugacy class of subgroups.
#[derive(Clone, Debug, Serialize)]
pub struct LatticeLayoutNode {
    /// Lattice indices of the subgroups drawn at this node.
    pub subgroups: Vec<usize>,
    /// Their common order.
    pub order: usize,
    /// Row (by order) of the node.
    pub row: usize,
    /// Horizontal position.
    pub x: f64,
    /// Vertical position (row × spacing; larger is higher in the lattice).
    pub y: f64,
    /// Whether the subgroup is normal.
    pub normal: bool,
    /// Size of its conjugacy class of subgroups.
    pub class_size: usize,
}

/// A Hasse edge of the lattice layout, between node indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LatticeLayoutEdge {
    /// The smaller subgroup's node.
    pub lower: usize,
    /// The larger subgroup's node.
    pub upper: usize,
}

/// A row of the lattice layout: all subgroups of one order.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct LatticeRow {
    /// The order of the subgroups in this row.
    pub order: usize,
    /// The row's vertical position.
    pub y: f64,
}

/// v1's layered layout of the subgroup lattice.
#[derive(Clone, Debug, Serialize)]
pub struct LatticeLayout {
    /// Nodes.
    pub nodes: Vec<LatticeLayoutNode>,
    /// Hasse edges between nodes.
    pub edges: Vec<LatticeLayoutEdge>,
    /// Rows by order, bottom (trivial) first.
    pub rows: Vec<LatticeRow>,
}

/// v1's `mulberry32` generator, reproduced bit for bit.
struct Mulberry32(u32);

impl Mulberry32 {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let a = self.0;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

fn hypot3(x: f64, y: f64, z: f64) -> f64 {
    (x * x + y * y + z * z).sqrt()
}

/// Centre on the centroid and scale into the unit ball.
fn normalise(p: &mut [[f64; 3]]) {
    let n = p.len() as f64;
    if p.is_empty() {
        return;
    }
    let mut c = [0.0; 3];
    for q in p.iter() {
        for d in 0..3 {
            c[d] += q[d] / n;
        }
    }
    let mut r: f64 = 0.0;
    for q in p.iter_mut() {
        for d in 0..3 {
            q[d] -= c[d];
        }
        r = r.max(hypot3(q[0], q[1], q[2]));
    }
    if r > 0.0 {
        for q in p.iter_mut() {
            for v in q.iter_mut() {
                *v /= r;
            }
        }
    }
}

/// Angle of slot `k` of `m` on a ring, starting at the top and going clockwise.
fn ang(k: usize, m: usize) -> f64 {
    PI / 2.0 - TAU * k as f64 / m as f64
}

impl FiniteGroup {
    /// The Cayley graph for `gens` (identity and repeats dropped; out-of-range indices ignored).
    pub fn cayley_graph(&self, gens: &[usize]) -> CayleyGraph {
        let mut g: Vec<usize> = Vec::new();
        for &s in gens {
            if s < self.n && s != self.identity && !g.contains(&s) {
                g.push(s);
            }
        }
        let mut edges = Vec::new();
        for (k, &s) in g.iter().enumerate() {
            let inv = self.orders[s] == 2;
            for x in 0..self.n {
                let y = self.mul(x, s);
                if inv && y < x {
                    continue;
                }
                edges.push(CayleyEdge {
                    from: x,
                    to: y,
                    generator: s,
                    generator_index: k,
                    involution: inv,
                });
            }
        }
        let sub = self.closure_bits(&g).iter().count();
        CayleyGraph {
            vertices: self.labels.clone(),
            generators: g,
            edges,
            components: self.n / sub,
        }
    }

    /// Cayley-graph vertex positions for `gens` (v1's layouts). `dim` is 2 or 3 (other values
    /// mean 2). [`LayoutKind::Symmetric`] uses the group's default generators to find its
    /// structure and falls back to stress on `gens`.
    pub fn cayley_layout(&self, kind: LayoutKind, gens: &[usize], dim: usize) -> Vec<[f64; 3]> {
        let dim = if dim == 3 { 3 } else { 2 };
        let gens: Vec<usize> = gens.iter().copied().filter(|&s| s < self.n).collect();
        let gens = if gens.is_empty() {
            self.generators.clone()
        } else {
            gens
        };
        if kind == LayoutKind::Symmetric
            && let Some(p) = self.nice_layout(dim)
        {
            return p;
        }
        self.stress_layout(&gens, dim)
    }

    /// v1's `baseLayout`: the symmetric layout, or stress on the default generators.
    fn base_layout(&self, dim: usize) -> Vec<[f64; 3]> {
        self.nice_layout(dim)
            .unwrap_or_else(|| self.stress_layout(&self.generators.clone(), dim))
    }

    /// Stress majorisation by stochastic gradient descent (Zheng, Pawar and Goodman) on graph
    /// distances, seeded deterministically as in v1.
    pub fn stress_layout(&self, gens: &[usize], dim: usize) -> Vec<[f64; 3]> {
        let n = self.n;
        let mut p = vec![[0.0f64; 3]; n];
        if n == 1 {
            return p;
        }
        let mut nb: Vec<Vec<usize>> = vec![Vec::new(); n];
        for x in 0..n {
            for &s in gens {
                let y = self.mul(x, s);
                if y != x {
                    nb[x].push(y);
                    nb[y].push(x);
                }
            }
        }
        let mut dist = vec![-1.0f32; n * n];
        let mut q = vec![0usize; n];
        let mut max_d: f32 = 1.0;
        for a in 0..n {
            let r = a * n;
            dist[r + a] = 0.0;
            q[0] = a;
            let (mut h, mut t) = (0, 1);
            while h < t {
                let x = q[h];
                h += 1;
                for &y in &nb[x] {
                    if dist[r + y] < 0.0 {
                        dist[r + y] = dist[r + x] + 1.0;
                        q[t] = y;
                        t += 1;
                        max_d = max_d.max(dist[r + y]);
                    }
                }
            }
        }
        for d in &mut dist {
            if *d < 0.0 {
                *d = max_d + 1.0;
            }
        }
        let seed = gens
            .iter()
            .fold(17u64, |a, &g| a.wrapping_mul(31).wrapping_add(g as u64));
        let seed = (n as u64).wrapping_mul(7919).wrapping_add(seed);
        let mut rnd = Mulberry32(seed as u32);
        let max_d = f64::from(max_d);
        for pi in p.iter_mut() {
            for v in pi.iter_mut().take(dim) {
                *v = (rnd.next() - 0.5) * max_d;
            }
        }
        let mut pairs: Vec<u32> = Vec::with_capacity(n * (n - 1) / 2);
        for i in 0..n {
            for j in i + 1..n {
                pairs.push((i * n + j) as u32);
            }
        }
        let dmax = max_d + 1.0;
        let (eta_max, eta_min, iters) = (dmax * dmax, 0.01, 36);
        let lam = (eta_max / eta_min).ln() / f64::from(iters - 1);
        for t in 0..iters {
            let eta = eta_max * (-lam * f64::from(t)).exp();
            for k in (1..pairs.len()).rev() {
                let r = (rnd.next() * (k + 1) as f64) as usize;
                pairs.swap(k, r);
            }
            for &pr in &pairs {
                let pr = pr as usize;
                let (i, j) = (pr / n, pr % n);
                let d = f64::from(dist[pr]);
                let w = 1.0 / (d * d);
                let mu = (w * eta).min(1.0);
                let mut dx = p[i][0] - p[j][0];
                let mut dy = p[i][1] - p[j][1];
                let mut dz = p[i][2] - p[j][2];
                let mut m = hypot3(dx, dy, dz);
                if m < 1e-9 {
                    dx = rnd.next() - 0.5;
                    dy = rnd.next() - 0.5;
                    dz = if dim == 3 { rnd.next() - 0.5 } else { 0.0 };
                    m = hypot3(dx, dy, dz);
                }
                let r = mu * (m - d) / (2.0 * m);
                p[i][0] -= r * dx;
                p[j][0] += r * dx;
                p[i][1] -= r * dy;
                p[j][1] += r * dy;
                if dim == 3 {
                    p[i][2] -= r * dz;
                    p[j][2] += r * dz;
                }
            }
        }
        normalise(&mut p);
        p
    }

    /// Element ↦ slot on a ring, when a default generator has order `n`.
    fn ring_index(&self) -> Option<Vec<usize>> {
        if self.n == 1 {
            return Some(vec![0]);
        }
        let c = *self
            .generators
            .iter()
            .find(|&&g| self.orders[g] as usize == self.n)?;
        let mut at = vec![0; self.n];
        let mut x = self.identity;
        for k in 0..self.n {
            at[x] = k;
            x = self.mul(x, c);
        }
        Some(at)
    }

    /// Two rings: a default generator `c` of order `n/2` and another `t` outside `⟨c⟩`.
    fn two_ring(&self) -> Option<(usize, Vec<usize>, Vec<bool>)> {
        let n = self.n;
        if n % 2 == 1 || n < 4 {
            return None;
        }
        let c = *self
            .generators
            .iter()
            .find(|&&g| self.orders[g] as usize == n / 2)?;
        let inc = self.closure_bits(&[c]);
        let t = *self.generators.iter().find(|&&g| !inc.contains(g))?;
        let m = n / 2;
        let mut at = vec![0; n];
        let mut side = vec![false; n];
        let mut x = self.identity;
        for k in 0..m {
            at[x] = k;
            let y = self.mul(x, t);
            at[y] = k;
            side[y] = true;
            x = self.mul(x, c);
        }
        Some((m, at, side))
    }

    /// v1's `niceLayout`.
    fn nice_layout(&self, dim: usize) -> Option<Vec<[f64; 3]>> {
        let n = self.n;
        let mut p = vec![[0.0f64; 3]; n];
        if n == 1 {
            return Some(p);
        }
        if self.factors.is_some() {
            return Some(self.product_layout(dim));
        }
        if let Some(r) = self.ring_index() {
            for (i, pi) in p.iter_mut().enumerate() {
                let a = ang(r[i], n);
                *pi = if dim == 3 {
                    [a.cos(), 0.0, a.sin()]
                } else {
                    [a.cos(), a.sin(), 0.0]
                };
            }
            return Some(p);
        }
        let (m, at, side) = self.two_ring()?;
        for i in 0..n {
            if m == 2 {
                let x = if at[i] == 1 { 0.75 } else { -0.75 };
                let y = if side[i] { -0.75 } else { 0.75 };
                p[i] = if dim == 3 { [x, 0.0, y] } else { [x, y, 0.0] };
                continue;
            }
            let a = ang(at[i], m);
            p[i] = if dim == 3 {
                [a.cos(), if side[i] { -0.55 } else { 0.55 }, a.sin()]
            } else {
                let r = if side[i] { 0.52 } else { 1.0 };
                [r * a.cos(), r * a.sin(), 0.0]
            };
        }
        normalise(&mut p);
        Some(p)
    }

    /// v1's `prodLayout`: a torus for two cyclic factors in 3D, else the smaller factor's
    /// layout nested at each vertex of the larger's.
    fn product_layout(&self, dim: usize) -> Vec<[f64; 3]> {
        let (a, b) = self.factors().expect("a product");
        let nb = b.n;
        let n = self.n;
        let mut p = vec![[0.0f64; 3]; n];
        let swap = a.n < b.n;
        let (o, inner) = if swap { (b, a) } else { (a, b) };
        let idx = |i: usize| -> (usize, usize) {
            let (x, y) = (i / nb, i % nb);
            if swap { (y, x) } else { (x, y) }
        };
        if dim == 3
            && o.n > 2
            && let (Some(ro), Some(ri)) = (o.ring_index(), inner.ring_index())
        {
            let r = if inner.n > 1 { 0.42 } else { 0.0 };
            for (i, pi) in p.iter_mut().enumerate() {
                let (oi, si) = idx(i);
                let al = ang(ro[oi], o.n);
                let be = TAU * ri[si] as f64 / inner.n as f64;
                let rr = 1.0 + r * be.cos();
                *pi = [rr * al.cos(), r * be.sin(), rr * al.sin()];
            }
            normalise(&mut p);
            return p;
        }
        let po = o.base_layout(dim);
        let pi_ = inner.base_layout(dim);
        let mut dmin = if o.n > 1 { f64::INFINITY } else { 2.0 };
        for i in 0..o.n {
            for j in i + 1..o.n {
                dmin = dmin.min(hypot3(
                    po[i][0] - po[j][0],
                    po[i][1] - po[j][1],
                    po[i][2] - po[j][2],
                ));
            }
        }
        let rho = (0.36 * dmin).min(0.55);
        for (i, pi) in p.iter_mut().enumerate() {
            let (oi, si) = idx(i);
            for d in 0..3 {
                pi[d] = po[oi][d] + rho * pi_[si][d];
            }
        }
        normalise(&mut p);
        p
    }

    /// v1's layered lattice layout: rows by order, barycentric ordering within rows, and for
    /// cyclic groups the divisor lattice spread out by prime exponents. With `by_class`, one
    /// node per conjugacy class of subgroups.
    pub fn lattice_layout(&self, lat: &SubgroupLattice, by_class: bool) -> LatticeLayout {
        let subs = &lat.subgroups;
        let groups: Vec<Vec<usize>> = if by_class {
            lat.classes.clone()
        } else {
            (0..subs.len()).map(|i| vec![i]).collect()
        };
        let mut node_of = vec![0usize; subs.len()];
        for (i, ids) in groups.iter().enumerate() {
            for &j in ids {
                node_of[j] = i;
            }
        }
        let k = groups.len();
        let order: Vec<usize> = groups.iter().map(|ids| subs[ids[0]].order).collect();
        let mut dn: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); k];
        let mut up: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); k];
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        for (ki, s) in subs.iter().enumerate() {
            for &j in &s.below {
                let (a, b) = (node_of[j], node_of[ki]);
                if seen.insert((a, b)) {
                    edges.push(LatticeLayoutEdge { lower: a, upper: b });
                    dn[b].insert(a);
                    up[a].insert(b);
                }
            }
        }
        let orders: Vec<usize> = order
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); orders.len()];
        let mut row_of = vec![0; k];
        for i in 0..k {
            let r = orders.binary_search(&order[i]).expect("present");
            row_of[i] = r;
            rows[r].push(i);
        }
        let mut xn = vec![0.0f64; k];
        let spread = |r: &[usize], xn: &mut [f64]| {
            for (p, &i) in r.iter().enumerate() {
                xn[i] = (p as f64 + 0.5) / r.len() as f64 - 0.5;
            }
        };
        for r in &rows {
            spread(r, &mut xn);
        }
        let bary = |r: &mut Vec<usize>, nbr: &[BTreeSet<usize>], xn: &mut [f64]| {
            let b: Vec<(usize, f64)> = r
                .iter()
                .map(|&i| {
                    let s = &nbr[i];
                    let v = if s.is_empty() {
                        xn[i]
                    } else {
                        s.iter().map(|&j| xn[j]).sum::<f64>() / s.len() as f64
                    };
                    (i, v)
                })
                .collect();
            let mut sorted = b;
            sorted.sort_by(|a, c| a.1.total_cmp(&c.1));
            *r = sorted.into_iter().map(|(i, _)| i).collect();
            spread(r, xn);
        };
        for _ in 0..6 {
            for r in rows.iter_mut().skip(1) {
                bary(r, &dn, &mut xn);
            }
            for r in (0..rows.len().saturating_sub(1)).rev() {
                bary(&mut rows[r], &up, &mut xn);
            }
        }
        let max_c = rows.iter().map(Vec::len).max().unwrap_or(1) as f64;
        let dy = (max_c / (rows.len().max(2) as f64) * 0.9).max(1.3);
        let mut x = vec![0.0; k];
        let mut y = vec![0.0; k];
        for (ri, r) in rows.iter().enumerate() {
            let span = (r.len() as f64).max(0.55 * max_c);
            for &i in r {
                x[i] = xn[i] * span;
                y[i] = ri as f64 * dy;
            }
        }
        if self.is_cyclic() && self.n > 1 {
            let ps: Vec<u64> = factorize(self.n as u64).iter().map(|f| f.0).collect();
            let dirs: Vec<f64> = if ps.len() == 1 {
                vec![0.0]
            } else {
                (0..ps.len())
                    .map(|k| match k {
                        0 => -1.0,
                        1 => 1.0,
                        _ => 0.45 * if k % 2 == 1 { 1.0 } else { -1.0 },
                    })
                    .collect()
            };
            for i in 0..k {
                let mut o = order[i] as u64;
                let mut xx = 0.0;
                for (kk, &p) in ps.iter().enumerate() {
                    while o.is_multiple_of(p) {
                        o /= p;
                        xx += dirs[kk];
                    }
                }
                x[i] = xx * 1.4;
            }
        }
        let nodes = (0..k)
            .map(|i| {
                let h = &subs[groups[i][0]];
                LatticeLayoutNode {
                    subgroups: groups[i].clone(),
                    order: order[i],
                    row: row_of[i],
                    x: x[i],
                    y: y[i],
                    normal: h.normal,
                    class_size: lat.classes[h.class].len(),
                }
            })
            .collect();
        let rows = orders
            .iter()
            .enumerate()
            .map(|(ri, &o)| LatticeRow {
                order: o,
                y: ri as f64 * dy,
            })
            .collect();
        LatticeLayout { nodes, edges, rows }
    }
}
