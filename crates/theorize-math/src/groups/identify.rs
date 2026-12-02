//! Isomorphism identification of small groups from element-order statistics (v1's `identify`),
//! with dihedral and dicyclic candidates confirmed by checking a presentation.

use std::collections::BTreeMap;

use serde::Serialize;

use super::{FiniteGroup, GroupError, Subgroup, factorize, sub};

/// The isomorphism type found for a group: a display name such as `Z₂ × Z₂`, `D₄`, `A₅`, and
/// whether the identification is certain (otherwise the name is a description such as
/// `a non-abelian group of order 16`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Identification {
    /// Display name.
    pub name: String,
    /// Whether the group is certainly isomorphic to the named one.
    pub certain: bool,
}

impl Identification {
    fn known(name: impl Into<String>) -> Self {
        Identification {
            name: name.into(),
            certain: true,
        }
    }
}

/// Element-order profiles that determine a group among groups of the same order (v1's table).
const NAMED: &[(&[(usize, usize)], &str)] = &[
    (&[(1, 1), (2, 3), (3, 2)], "S₃"),
    (&[(1, 1), (2, 1), (4, 6)], "Q₈"),
    (&[(1, 1), (2, 3), (3, 8)], "A₄"),
    (&[(1, 1), (2, 9), (3, 8), (4, 6)], "S₄"),
    (&[(1, 1), (2, 1), (3, 8), (4, 6), (6, 8)], "SL(2, 3)"),
    (&[(1, 1), (2, 15), (3, 20), (5, 24)], "A₅"),
    (&[(1, 1), (2, 25), (3, 20), (4, 30), (5, 24), (6, 20)], "S₅"),
];

/// Invariant factors `d₁ | d₂ | …` (ascending) of an abelian group from its order statistics.
pub(crate) fn abelian_invariants_from(n: usize, hist: &BTreeMap<usize, usize>) -> Vec<u64> {
    let mut parts: Vec<Vec<u64>> = Vec::new();
    for (p, a) in factorize(n as u64) {
        // l[k] = log_p #{x : x^(p^k) = 1}
        let mut l = vec![0u32];
        for k in 1..=a {
            let pk = p.pow(k);
            let c: usize = hist
                .iter()
                .filter(|(o, _)| pk % (**o as u64) == 0)
                .map(|(_, c)| c)
                .sum();
            let mut e = 0;
            let mut c = c as u64;
            while c > 1 && c.is_multiple_of(p) {
                c /= p;
                e += 1;
            }
            l.push(e);
        }
        // ge[k]: number of cyclic factors of order ≥ p^k
        let ge = |k: u32| {
            if k <= a {
                l[k as usize] - l[k as usize - 1]
            } else {
                0
            }
        };
        let mut pp = Vec::new();
        for k in 1..=a {
            for _ in 0..ge(k).saturating_sub(ge(k + 1)) {
                pp.push(p.pow(k));
            }
        }
        pp.sort_unstable_by(|x, y| y.cmp(x));
        parts.push(pp);
    }
    let mut inv = Vec::new();
    for i in 0.. {
        let mut d = 1;
        let mut any = false;
        for pp in &parts {
            if let Some(&q) = pp.get(i) {
                d *= q;
                any = true;
            }
        }
        if !any {
            break;
        }
        inv.push(d);
    }
    inv.reverse();
    inv
}

fn abelian_name(inv: &[u64]) -> String {
    if inv.is_empty() {
        return "1".into();
    }
    inv.iter()
        .map(|&d| format!("Z{}", sub(d)))
        .collect::<Vec<_>>()
        .join(" × ")
}

/// Identifies the group formed by `els` (a subgroup of `g`).
pub(crate) fn identify_elements(g: &FiniteGroup, els: &[usize], abelian: bool) -> Identification {
    let n = els.len();
    let hist = g.order_statistics_of(els);
    let h = |k: usize| hist.get(&k).copied().unwrap_or(0);
    if n == 1 {
        return Identification::known("1");
    }
    if h(n) > 0 {
        return Identification::known(format!("Z{}", sub(n as u64)));
    }
    if abelian {
        return Identification::known(abelian_name(&abelian_invariants_from(n, &hist)));
    }
    let prof: Vec<(usize, usize)> = hist.iter().map(|(&o, &c)| (o, c)).collect();
    if let Some((_, name)) = NAMED.iter().find(|(p, _)| *p == prof.as_slice()) {
        return Identification::known(*name);
    }
    let first = |ord: usize, outside: &[usize]| {
        els.iter()
            .copied()
            .find(|&x| g.orders[x] as usize == ord && !outside.contains(&x))
    };
    let powers = |x: usize| {
        let mut v = vec![g.identity];
        let mut y = x;
        while y != g.identity {
            v.push(y);
            y = g.mul(y, x);
        }
        v
    };
    if n.is_multiple_of(2) {
        let m = n / 2;
        if m >= 3 && h(m) > 0 && h(2) == m + usize::from(m.is_multiple_of(2)) {
            // ⟨r, s | rᵐ = s² = 1, srs = r⁻¹⟩
            if let Some(r) = first(m, &[]) {
                let rot = powers(r);
                if let Some(s) = first(2, &rot)
                    && g.mul(g.mul(s, r), s) == g.inv(r)
                {
                    return Identification::known(format!("D{}", sub(m as u64)));
                }
            }
        }
    }
    if n.is_multiple_of(4) {
        let m = n / 4;
        if m >= 2 && h(2 * m) > 0 && h(2) == 1 && h(4) == 2 * m + if m % 2 == 1 { 0 } else { 2 } {
            // ⟨a, x | a²ᵐ = 1, x² = aᵐ, x a x⁻¹ = a⁻¹⟩
            if let Some(a) = first(2 * m, &[]) {
                let cyc = powers(a);
                if let Some(&x) = els.iter().find(|x| !cyc.contains(x))
                    && g.mul(x, x) == g.pow(a, m as i64)
                    && g.conj(x, a) == g.inv(a)
                {
                    return Identification::known(format!("Dic{}", sub(m as u64)));
                }
            }
        }
    }
    Identification {
        name: format!("a non-abelian group of order {n}"),
        certain: false,
    }
}

impl FiniteGroup {
    /// The isomorphism type of the group (v1's small identification table).
    pub fn identify(&self) -> Identification {
        identify_elements(self, &(0..self.n).collect::<Vec<_>>(), self.is_abelian())
    }

    /// The isomorphism type of a subgroup.
    pub fn identify_subgroup(&self, h: &Subgroup) -> Identification {
        identify_elements(self, &h.elements, self.is_abelian_subgroup(h))
    }

    /// The isomorphism type of `G/N`.
    pub fn identify_quotient(&self, normal: &Subgroup) -> Result<Identification, GroupError> {
        Ok(self.quotient(normal)?.identify())
    }

    /// Invariant factors `[d₁, d₂, …]` with `d₁ | d₂ | …` (so `Z₂ × Z₆` gives `[2, 6]`, the
    /// trivial group `[]`), or `None` if the group is not abelian.
    pub fn abelian_invariants(&self) -> Option<Vec<u64>> {
        self.is_abelian()
            .then(|| abelian_invariants_from(self.n, &self.order_statistics()))
    }
}
