//! A plain-data summary of a group (v1's "Facts" panel).

use serde::Serialize;

use super::{FiniteGroup, Identification, LatticeOptions};

/// Facts about a group, as v1's side panel lists them.
#[derive(Clone, Debug, Serialize)]
pub struct GroupFacts {
    /// Display name.
    pub name: String,
    /// `|G|`.
    pub order: usize,
    /// Isomorphism type.
    pub identification: Identification,
    /// Whether `G` is abelian.
    pub abelian: bool,
    /// Number of elements of order `|G|` (0 unless cyclic).
    pub cyclic_generators: usize,
    /// Invariant factors when abelian.
    pub abelian_invariants: Option<Vec<u64>>,
    /// `|Z(G)|`.
    pub centre_order: usize,
    /// `|[G, G]|`.
    pub derived_order: usize,
    /// Number of conjugacy classes.
    pub class_count: usize,
    /// Class sizes, increasing (the class equation).
    pub class_sizes: Vec<usize>,
    /// The class equation as text, `120 = 1 + 10 + 15 + …`.
    pub class_equation: String,
    /// `(order, count)` for each element order.
    pub element_orders: Vec<(usize, usize)>,
    /// lcm of element orders.
    pub exponent: u64,
    /// Nilpotency class if nilpotent.
    pub nilpotency_class: Option<usize>,
    /// Whether solvable.
    pub solvable: bool,
    /// Orders along the derived series `G ⊳ G′ ⊳ …`.
    pub derived_series_orders: Vec<usize>,
    /// Names along the derived series, as v1 shows them (`G`, `A₄`, `Z₂ × Z₂`, `1`).
    pub derived_series_names: Vec<String>,
    /// Number of subgroups found.
    pub subgroup_count: usize,
    /// Number of normal subgroups found.
    pub normal_subgroup_count: usize,
    /// Whether the normal-subgroup search finished (fails only with thousands of them).
    pub normal_subgroups_complete: bool,
    /// Number of conjugacy classes of subgroups found.
    pub subgroup_class_count: usize,
    /// Whether the subgroup search finished.
    pub lattice_complete: bool,
    /// Divisors of `|G|` with no subgroup of that order (where Lagrange's converse fails);
    /// empty if the lattice is incomplete.
    pub lagrange_missing: Vec<usize>,
}

impl FiniteGroup {
    /// Computes [`GroupFacts`] (including the subgroup lattice with default limits).
    pub fn facts(&self) -> GroupFacts {
        let n = self.n;
        let classes = self.conjugacy_classes();
        let sizes = classes.sizes();
        let stats = self.order_statistics();
        let lower = self.lower_central_series();
        let derived = self.derived_series();
        let lat = self.subgroups();
        let normal = self.normal_subgroups_limited(LatticeOptions::default());
        let names = derived
            .iter()
            .map(|d| match d.order() {
                o if o == n => "G".to_string(),
                1 => "1".to_string(),
                o => {
                    let id = self.identify_subgroup(d);
                    if id.certain {
                        id.name
                    } else {
                        format!("[order {o}]")
                    }
                }
            })
            .collect();
        let lagrange_missing = if lat.complete {
            (1..=n)
                .filter(|d| n.is_multiple_of(*d) && !lat.subgroups.iter().any(|s| s.order == *d))
                .collect()
        } else {
            Vec::new()
        };
        GroupFacts {
            name: self.name.clone(),
            order: n,
            identification: self.identify(),
            abelian: self.is_abelian(),
            cyclic_generators: stats.get(&n).copied().unwrap_or(0),
            abelian_invariants: self.abelian_invariants(),
            centre_order: self.centre().order(),
            derived_order: derived.get(1).unwrap_or(&derived[0]).order(),
            class_count: classes.classes.len(),
            class_equation: format!(
                "{n} = {}",
                sizes
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
            class_sizes: sizes,
            element_orders: stats.into_iter().collect(),
            exponent: self.exponent(),
            nilpotency_class: lower
                .last()
                .is_some_and(|l| l.order() == 1)
                .then(|| lower.len() - 1),
            solvable: derived.last().is_some_and(|d| d.order() == 1),
            derived_series_orders: derived.iter().map(|d| d.order()).collect(),
            derived_series_names: names,
            subgroup_count: lat.len(),
            normal_subgroup_count: normal.0.len(),
            normal_subgroups_complete: normal.1,
            subgroup_class_count: lat.classes.len(),
            lattice_complete: lat.complete,
            lagrange_missing,
        }
    }
}
