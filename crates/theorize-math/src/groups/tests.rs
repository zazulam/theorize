//! Tests from known facts about small groups.

use proptest::prelude::*;

use super::*;

fn g_of(r: Result<FiniteGroup, GroupError>) -> FiniteGroup {
    r.expect("group")
}

fn perm(s: &str) -> Perm {
    Perm::parse(s).expect("perm")
}

/* ---------- permutations and Schreier–Sims ---------- */

#[test]
fn perm_composition_is_right_to_left() {
    let p = &perm("(1 2)") * &perm("(2 3)");
    assert_eq!(p, perm("(1 2 3)"));
    assert_eq!(perm("(1 2)(2 3)"), perm("(1 2 3)"));
    assert_eq!(p.to_string(), "(1 2 3)");
    assert_eq!(Perm::identity().to_string(), "e");
    assert_eq!(perm("(1 3 2)(4 5)").order(), malachite::Natural::from(6u32));
    assert_eq!(perm("(1 2 3)").inverse(), perm("(1 3 2)"));
    assert_eq!(perm("(1 2 3 4)").pow(2), perm("(1 3)(2 4)"));
    assert!(perm("(1 2 3)").is_even());
    assert!(!perm("(1 2)").is_even());
    assert_eq!(perm("(5 1)").cycles(), vec![vec![0, 4]]);
    assert_eq!(Perm::from_images(&[1, 0, 2]).unwrap(), perm("(1 2)"));
    assert!(Perm::from_images(&[0, 0]).is_err());
}

#[test]
fn perm_parse_errors() {
    for bad in [
        "", "(1 2", "1 2)", "((1 2))", "(1 1)", "(0 1)", "(a b)", "x",
    ] {
        assert!(Perm::parse_list(bad).is_err(), "{bad:?} should fail");
    }
    let l = Perm::parse_list("(1 2 3), (1 2); e").unwrap();
    assert_eq!(l.len(), 3);
    assert!(l[2].is_identity());
}

#[test]
fn a5_order_by_schreier_sims() {
    let g = PermGroup::parse("(1 2 3 4 5), (1 2 3)").unwrap();
    assert_eq!(g.order_u128(), Some(60));
    assert!(g.contains(&perm("(1 2)(3 4)")));
    assert!(!g.contains(&perm("(1 2)")));
    assert!(!g.contains(&perm("(1 6)")));
    assert_eq!(g.elements(100).unwrap().len(), 60);
    assert!(g.elements(59).is_err());
}

#[test]
fn s10_from_cycle_and_transposition() {
    let g = PermGroup::parse("(1 2 3 4 5 6 7 8 9 10), (1 2)").unwrap();
    assert_eq!(g.order_u128(), Some(3_628_800));
    assert!(g.contains(&perm("(3 7)(1 9 10)")));
    assert_eq!(g.orbit_lengths().iter().product::<usize>(), 3_628_800);
}

#[test]
fn s30_order_is_30_factorial() {
    let cyc: Vec<usize> = (0..30).collect();
    let g = PermGroup::new(&[Perm::cycle(&cyc).unwrap(), Perm::cycle(&[0, 1]).unwrap()]);
    let f30: malachite::Natural = (1..=30u32).fold(malachite::Natural::from(1u32), |a, k| {
        a * malachite::Natural::from(k)
    });
    assert_eq!(g.order(), f30);
}

#[test]
fn rubiks_cube_group_order() {
    // The six face turns on the 48 movable facets (GAP's standard numbering).
    let gens = "( 1, 3, 8, 6)( 2, 5, 7, 4)( 9,33,25,17)(10,34,26,18)(11,35,27,19);
        ( 9,11,16,14)(10,13,15,12)( 1,17,41,40)( 4,20,44,37)( 6,22,46,35);
        (17,19,24,22)(18,21,23,20)( 6,25,43,16)( 7,28,42,13)( 8,30,41,11);
        (25,27,32,30)(26,29,31,28)( 3,38,43,19)( 5,36,45,21)( 8,33,48,24);
        (33,35,40,38)(34,37,39,36)( 3, 9,46,32)( 2,12,47,29)( 1,14,48,27);
        (41,43,48,46)(42,45,47,44)(14,22,30,38)(15,23,31,39)(16,24,32,40)";
    let g = PermGroup::parse(gens).unwrap();
    assert_eq!(g.order_u128(), Some(43_252_003_274_489_856_000));
    let x = g.random_element(7);
    assert!(g.contains(&x));
    assert!(!g.contains(&perm("(1 3)")));
}

#[test]
fn trivial_perm_group() {
    let g = PermGroup::new(&[]);
    assert_eq!(g.order_u128(), Some(1));
    assert!(g.contains(&Perm::identity()));
    assert_eq!(g.elements(1).unwrap(), vec![Perm::identity()]);
}

/* ---------- families ---------- */

#[test]
fn family_orders_and_labels() {
    assert_eq!(g_of(FiniteGroup::symmetric(4)).order(), 24);
    assert_eq!(g_of(FiniteGroup::alternating(5)).order(), 60);
    assert_eq!(g_of(FiniteGroup::alternating(6)).order(), 360);
    assert_eq!(g_of(FiniteGroup::dicyclic(3)).order(), 12);
    assert_eq!(
        g_of(FiniteGroup::dihedral(4)).labels(),
        ["e", "r", "r²", "r³", "s", "sr", "sr²", "sr³"]
    );
    assert_eq!(
        g_of(FiniteGroup::dicyclic(2)).labels(),
        ["e", "a", "a²", "a³", "x", "ax", "a²x", "a³x"]
    );
    assert_eq!(
        FiniteGroup::quaternion().labels(),
        ["1", "−1", "i", "−i", "j", "−j", "k", "−k"]
    );
    let s3 = g_of(FiniteGroup::symmetric(3));
    assert_eq!(
        s3.labels(),
        ["e", "(2 3)", "(1 2)", "(1 2 3)", "(1 3 2)", "(1 3)"]
    );
    assert_eq!(s3.name(), "S₃");
    let p = g_of(FiniteGroup::direct_product(
        &g_of(FiniteGroup::cyclic(2)),
        &g_of(FiniteGroup::cyclic(4)),
    ));
    assert_eq!(p.name(), "Z₂ × Z₄");
    assert_eq!(p.label(5), "(1, 1)");
    assert!(p.is_additive());
    assert!(FiniteGroup::symmetric(7).is_err());
    assert!(FiniteGroup::dihedral(0).is_err());
    assert!(FiniteGroup::cyclic(5000).is_err());
}

#[test]
fn every_family_generates_itself() {
    let mut gs = vec![FiniteGroup::quaternion(), FiniteGroup::klein()];
    for n in 1..=7 {
        gs.push(g_of(FiniteGroup::cyclic(n)));
        gs.push(g_of(FiniteGroup::dihedral(n)));
        gs.push(g_of(FiniteGroup::dicyclic(n)));
    }
    for n in 1..=6 {
        gs.push(g_of(FiniteGroup::symmetric(n)));
        gs.push(g_of(FiniteGroup::alternating(n)));
    }
    for g in &gs {
        assert_eq!(
            g.subgroup(g.generators()).order(),
            g.order(),
            "{}",
            g.name()
        );
    }
}

#[test]
fn element_lookup() {
    let d4 = g_of(FiniteGroup::dihedral(4));
    assert_eq!(d4.element("sr²"), Some(6));
    assert_eq!(d4.element("s r^2"), Some(6));
    assert_eq!(d4.element("r^2 s"), Some(6)); // r²s = sr⁻² = sr²
    assert_eq!(d4.element("r s"), d4.element("sr³"));
    assert_eq!(d4.element("e"), Some(0));
    assert_eq!(d4.element("q"), None);
    let q8 = FiniteGroup::quaternion();
    assert_eq!(q8.element("-i"), Some(3));
    assert_eq!(q8.element("ij"), q8.element("k"));
    assert_eq!(q8.element("ji"), q8.element("-k"));
    let s4 = g_of(FiniteGroup::symmetric(4));
    assert_eq!(s4.label(s4.element("(2,1)").unwrap()), "(1 2)");
    let z = g_of(FiniteGroup::cyclic(12));
    assert_eq!(z.element("-1"), Some(11));
    assert_eq!(z.element("15"), Some(3));
    assert!(z.parse_element("x").is_err());
}

#[test]
fn from_table_validates() {
    let z3 = FiniteGroup::from_table(
        "Z3",
        &[0, 1, 2, 1, 2, 0, 2, 0, 1],
        vec!["0".into(), "1".into(), "2".into()],
    )
    .unwrap();
    assert_eq!(z3.identify().name, "Z₃");
    let l = |k: usize| (0..k).map(|i| i.to_string()).collect::<Vec<_>>();
    assert!(FiniteGroup::from_table("bad", &[0, 1, 2], l(2)).is_err());
    assert!(FiniteGroup::from_table("bad", &[0, 1, 1, 1], l(2)).is_err());
    // a Latin square with identity that is not associative (order 5 loop)
    let loop5 = [
        0, 1, 2, 3, 4, 1, 0, 3, 4, 2, 2, 4, 0, 1, 3, 3, 2, 4, 0, 1, 4, 3, 1, 2, 0,
    ];
    assert!(matches!(
        FiniteGroup::from_table("loop", &loop5, l(5)),
        Err(GroupError::InvalidTable(_))
    ));
}

#[test]
fn permutation_groups_from_text() {
    let g = FiniteGroup::from_permutation_str("(1 2 3 4), (1 2)").unwrap();
    assert_eq!(g.order(), 24);
    assert_eq!(g.name(), "⟨(1 2 3 4), (1 2)⟩");
    assert_eq!(g.identify().name, "S₄");
    assert_eq!(g.label(g.identity()), "e");
    let big = FiniteGroup::from_permutation_str("(1 2 3 4 5 6 7 8), (1 2)");
    assert!(matches!(big, Err(GroupError::TooLarge { .. })));
    let triv = FiniteGroup::from_permutation_str("e").unwrap();
    assert_eq!(triv.order(), 1);
    assert_eq!(triv.name(), "⟨e⟩");
}

/* ---------- structure ---------- */

#[test]
fn s4_subgroups() {
    let s4 = g_of(FiniteGroup::symmetric(4));
    let lat = s4.subgroups();
    assert!(lat.complete);
    assert_eq!(lat.len(), 30);
    let normal: Vec<usize> = lat
        .normal()
        .iter()
        .map(|&i| lat.subgroups[i].order)
        .collect();
    assert_eq!(normal, vec![1, 4, 12, 24]);
    assert_eq!(lat.classes.len(), 11);
    let ns: Vec<usize> = s4.normal_subgroups().iter().map(Subgroup::order).collect();
    assert_eq!(ns, vec![1, 4, 12, 24]);
    let v4 = &s4.normal_subgroups()[1];
    assert_eq!(s4.identify_subgroup(v4).name, "Z₂ × Z₂");
    assert_eq!(s4.identify_quotient(v4).unwrap().name, "S₃");
    let f = s4.facts();
    assert_eq!(f.derived_series_names, ["G", "A₄", "Z₂ × Z₂", "1"]);
    assert!(f.solvable);
    assert_eq!(f.nilpotency_class, None);
    assert_eq!(f.class_sizes, [1, 3, 6, 6, 8]);
}

#[test]
fn d4_structure() {
    let d4 = g_of(FiniteGroup::dihedral(4));
    let lat = d4.subgroups();
    assert_eq!(lat.len(), 10);
    let z = d4.centre();
    assert_eq!(z.elements(), &[0, 2]); // {e, r²}
    let r2 = d4.subgroup(&[d4.element("r^2").unwrap()]);
    assert_eq!(z, r2);
    let q = d4.quotient(&r2).unwrap();
    assert_eq!(q.order(), 4);
    assert_eq!(
        q.identify(),
        Identification {
            name: "Z₂ × Z₂".into(),
            certain: true
        }
    );
    assert_eq!(q.labels(), ["H", "rH", "sH", "srH"]);
    assert_eq!(q.name(), "D₄ / ⟨r²⟩");
    assert_eq!(d4.identify().name, "D₄");
    assert_eq!(d4.facts().nilpotency_class, Some(2));
    // ⟨s⟩ is not normal: no quotient
    let s = d4.subgroup(&[4]);
    assert!(!d4.is_normal(&s));
    assert_eq!(d4.quotient(&s).unwrap_err(), GroupError::NotNormal);
    assert_eq!(d4.normaliser(&s).order(), 4);
    assert_eq!(d4.centraliser(&[1]).order(), 4);
    let c = d4.left_cosets(&s);
    assert_eq!(c.reps.len(), 4);
    assert_eq!(c.members[0], s.elements());
    let rc = d4.right_cosets(&s);
    assert_ne!(c.coset_of, rc.coset_of);
}

#[test]
fn s5_class_equation() {
    let s5 = g_of(FiniteGroup::symmetric(5));
    let cl = s5.conjugacy_classes();
    assert_eq!(cl.sizes(), vec![1, 10, 15, 20, 20, 24, 30]);
    assert_eq!(cl.sizes().iter().sum::<usize>(), 120);
    assert_eq!(cl.classes[0], vec![s5.identity()]);
    assert_eq!(s5.identify().name, "S₅");
}

#[test]
fn a5_is_simple() {
    let a5 = g_of(FiniteGroup::alternating(5));
    assert_eq!(a5.normal_subgroups().len(), 2);
    let lat = a5.subgroups();
    assert_eq!(lat.len(), 59);
    assert_eq!(lat.normal().len(), 2);
    assert_eq!(a5.identify().name, "A₅");
    assert!(!a5.is_solvable());
    assert_eq!(a5.derived_subgroup().order(), 60);
}

#[test]
fn q8_all_subgroups_normal() {
    let q8 = FiniteGroup::quaternion();
    let lat = q8.subgroups();
    assert_eq!(lat.len(), 6);
    assert!(lat.subgroups.iter().all(|s| s.normal));
    assert_eq!(q8.centre().order(), 2);
    assert_eq!(q8.identify().name, "Q₈");
    assert_eq!(g_of(FiniteGroup::dicyclic(2)).identify().name, "Q₈");
}

#[test]
fn cyclic_subgroups() {
    let z12 = g_of(FiniteGroup::cyclic(12));
    assert_eq!(z12.subgroups().len(), 6);
    assert_eq!(z12.identify().name, "Z₁₂");
    assert_eq!(z12.abelian_invariants(), Some(vec![12]));
    let lay = z12.lattice_layout(&z12.subgroups(), false);
    assert_eq!(lay.nodes.len(), 6);
    assert_eq!(lay.edges.len(), 7);
}

#[test]
fn dicyclic_identification() {
    for n in 3..=6 {
        let g = g_of(FiniteGroup::dicyclic(n));
        assert_eq!(g.order(), 4 * n);
        let id = g.identify();
        assert!(id.certain);
        assert_eq!(id.name, format!("Dic{}", super::sub(n as u64)));
    }
}

#[test]
fn identification_table() {
    let id = |g: FiniteGroup| g.identify().name;
    assert_eq!(id(g_of(FiniteGroup::symmetric(3))), "S₃");
    assert_eq!(id(g_of(FiniteGroup::dihedral(3))), "S₃");
    assert_eq!(id(g_of(FiniteGroup::alternating(4))), "A₄");
    assert_eq!(id(g_of(FiniteGroup::dihedral(6))), "D₆");
    assert_eq!(id(FiniteGroup::klein()), "Z₂ × Z₂");
    assert_eq!(id(g_of(FiniteGroup::alternating(3))), "Z₃");
    let z2 = g_of(FiniteGroup::cyclic(2));
    let z6 = g_of(FiniteGroup::cyclic(6));
    let z4 = g_of(FiniteGroup::cyclic(4));
    let p = g_of(FiniteGroup::direct_product(&z2, &z6));
    assert_eq!(id(p.clone()), "Z₂ × Z₆");
    assert_eq!(p.abelian_invariants(), Some(vec![2, 6]));
    assert_eq!(
        g_of(FiniteGroup::direct_product(&z4, &z6)).abelian_invariants(),
        Some(vec![2, 12])
    );
    assert_eq!(
        id(g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::cyclic(3)),
            &z4
        ))),
        "Z₁₂"
    );
    // D₂ × Z₂ ... and a group outside the table
    let q8z2 = g_of(FiniteGroup::direct_product(&FiniteGroup::quaternion(), &z2));
    assert!(!q8z2.identify().certain);
    // SL(2, 3) as the binary tetrahedral group would need matrices; A₄ × Z₂ is not in the table either
    let a4z2 = g_of(FiniteGroup::direct_product(
        &g_of(FiniteGroup::alternating(4)),
        &z2,
    ));
    assert_eq!(a4z2.identify().name, "a non-abelian group of order 24");
}

#[test]
fn a4_lagrange_converse_fails() {
    let a4 = g_of(FiniteGroup::alternating(4));
    let f = a4.facts();
    assert_eq!(f.lagrange_missing, vec![6]);
    assert_eq!(f.subgroup_count, 10);
    assert_eq!(f.normal_subgroup_count, 3);
    assert_eq!(f.class_equation, "12 = 1 + 3 + 4 + 4");
}

#[test]
fn normal_subgroups_agree_with_lattice() {
    let groups = vec![
        g_of(FiniteGroup::dihedral(6)),
        g_of(FiniteGroup::dihedral(8)),
        g_of(FiniteGroup::dicyclic(4)),
        g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::symmetric(3)),
            &g_of(FiniteGroup::cyclic(2)),
        )),
        g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::cyclic(2)),
            &FiniteGroup::klein(),
        )),
        g_of(FiniteGroup::symmetric(4)),
    ];
    for g in &groups {
        let lat = g.subgroups();
        assert!(lat.complete);
        let a: Vec<Subgroup> = lat
            .normal()
            .iter()
            .map(|&i| lat.subgroups[i].subgroup.clone())
            .collect();
        let mut b = g.normal_subgroups();
        b.sort_by(|x, y| {
            x.order()
                .cmp(&y.order())
                .then(x.elements().cmp(y.elements()))
        });
        let mut a2 = a.clone();
        a2.sort_by(|x, y| {
            x.order()
                .cmp(&y.order())
                .then(x.elements().cmp(y.elements()))
        });
        assert_eq!(a2, b, "{}", g.name());
    }
    // Z₂³ has 16 subgroups
    let z2 = g_of(FiniteGroup::cyclic(2));
    let z2c = g_of(FiniteGroup::direct_product(
        &g_of(FiniteGroup::direct_product(&z2, &z2)),
        &z2,
    ));
    assert_eq!(z2c.subgroups().len(), 16);
    // D₈ (order 16) has 19 subgroups
    assert_eq!(g_of(FiniteGroup::dihedral(8)).subgroups().len(), 19);
}

#[test]
fn lattice_hasse_and_classes() {
    let s3 = g_of(FiniteGroup::symmetric(3));
    let lat = s3.subgroups();
    assert_eq!(lat.len(), 6);
    assert_eq!(lat.hasse_edges().len(), 8); // {e} under 4 proper subgroups, each maximal in S₃
    assert_eq!(lat.classes.len(), 4);
    let top = lat.subgroups.last().unwrap();
    assert_eq!(top.name, "G");
    assert_eq!(top.below.len(), 4);
    assert_eq!(lat.subgroups[0].name, "{e}");
    let lay = s3.lattice_layout(&lat, true);
    assert_eq!(lay.nodes.len(), 4);
    assert_eq!(lay.rows.len(), 4);
}

#[test]
fn lattice_cap_reports_incomplete() {
    let s4 = g_of(FiniteGroup::symmetric(4));
    let lat = s4.subgroup_lattice(LatticeOptions {
        max_subgroups: 20,
        max_work: u64::MAX,
    });
    assert!(!lat.complete);
    assert!(lat.len() <= 20 + 1);
}

#[test]
fn commutators_and_series() {
    let s3 = g_of(FiniteGroup::symmetric(3));
    assert_eq!(s3.derived_subgroup().order(), 3);
    assert!(s3.is_solvable());
    assert!(!s3.is_nilpotent());
    let q8 = FiniteGroup::quaternion();
    assert!(q8.is_nilpotent());
    assert_eq!(q8.exponent(), 4);
    let s4 = g_of(FiniteGroup::symmetric(4));
    assert_eq!(s4.conjugacy_class(s4.element("(1 2)").unwrap()).len(), 6);
}

#[test]
fn words_in_generators() {
    let d4 = g_of(FiniteGroup::dihedral(4));
    let gens = d4.generators().to_vec();
    let w = d4.word(&gens, d4.element("sr").unwrap()).unwrap();
    assert_eq!(w.len(), 2);
    let back = w
        .iter()
        .fold(d4.identity(), |x, &(s, e)| d4.mul(x, d4.pow(s, e)));
    assert_eq!(back, d4.element("sr").unwrap());
    let z = g_of(FiniteGroup::cyclic(12));
    assert_eq!(z.word_string(&z.word(&[1], 11).unwrap()), "−1");
    assert_eq!(z.word_string(&z.word(&[1], 3).unwrap()), "3·1");
    assert!(d4.word(&[1], 4).is_none());
    assert_eq!(d4.word_string(&[(1, 2), (4, 1)]), "r² s");
}

/* ---------- Cayley graphs and layouts ---------- */

#[test]
fn cayley_graphs_and_layouts() {
    let d4 = g_of(FiniteGroup::dihedral(4));
    let cg = d4.cayley_graph(d4.generators());
    assert_eq!(cg.edges.len(), 8 + 4); // r: 8 arrows, s: 4 plain edges
    assert_eq!(cg.components, 1);
    assert_eq!(d4.cayley_graph(&[1]).components, 2);
    for g in [
        d4,
        g_of(FiniteGroup::symmetric(4)),
        g_of(FiniteGroup::cyclic(7)),
        FiniteGroup::klein(),
        g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::cyclic(3)),
            &g_of(FiniteGroup::cyclic(4)),
        )),
        g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::symmetric(3)),
            &g_of(FiniteGroup::cyclic(2)),
        )),
    ] {
        for kind in [LayoutKind::Symmetric, LayoutKind::Spring] {
            for dim in [2, 3] {
                let p = g.cayley_layout(kind, g.generators(), dim);
                assert_eq!(p.len(), g.order());
                let r = p
                    .iter()
                    .map(|q| (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt())
                    .fold(0.0, f64::max);
                assert!(p.iter().flatten().all(|v| v.is_finite()));
                assert!(
                    (r - 1.0).abs() < 1e-9,
                    "{} {kind:?} {dim}: radius {r}",
                    g.name()
                );
                if dim == 2 {
                    assert!(p.iter().all(|q| q[2] == 0.0));
                }
            }
        }
    }
    // the spring layout is deterministic
    let s4 = g_of(FiniteGroup::symmetric(4));
    assert_eq!(
        s4.stress_layout(s4.generators(), 2),
        s4.stress_layout(s4.generators(), 2)
    );
}

/* ---------- timing ---------- */

#[test]
fn s5_lattice_is_fast() {
    let s5 = g_of(FiniteGroup::symmetric(5));
    let t = std::time::Instant::now();
    let lat = s5.subgroups();
    let dt = t.elapsed();
    eprintln!("S5 subgroup lattice: {} subgroups in {dt:?}", lat.len());
    assert!(lat.complete);
    assert_eq!(lat.len(), 156);
    assert_eq!(lat.classes.len(), 19);
    assert_eq!(lat.normal().len(), 3);
    assert!(dt.as_secs_f64() < 1.0);
}

/* ---------- laws on random elements ---------- */

fn sample_groups() -> Vec<FiniteGroup> {
    vec![
        g_of(FiniteGroup::symmetric(4)),
        g_of(FiniteGroup::dihedral(7)),
        g_of(FiniteGroup::dicyclic(5)),
        FiniteGroup::quaternion(),
        g_of(FiniteGroup::alternating(5)),
        g_of(FiniteGroup::direct_product(
            &g_of(FiniteGroup::dihedral(3)),
            &g_of(FiniteGroup::cyclic(4)),
        )),
        g_of(FiniteGroup::from_permutation_str("(1 2 3)(4 5), (1 4)")),
        g_of(FiniteGroup::symmetric(4))
            .quotient(&g_of(FiniteGroup::symmetric(4)).normal_subgroups()[1])
            .unwrap(),
    ]
}

proptest! {
    #[test]
    fn group_laws(gi in 0usize..8, a in 0usize..10_000, b in 0usize..10_000, c in 0usize..10_000) {
        let gs = sample_groups();
        let g = &gs[gi];
        let n = g.order();
        let (a, b, c) = (a % n, b % n, c % n);
        prop_assert_eq!(g.mul(g.mul(a, b), c), g.mul(a, g.mul(b, c)));
        prop_assert_eq!(g.mul(a, g.inv(a)), g.identity());
        prop_assert_eq!(g.mul(g.inv(a), a), g.identity());
        prop_assert_eq!(g.mul(g.identity(), a), a);
        prop_assert_eq!(g.pow(a, g.element_order(a) as i64), g.identity());
        prop_assert_eq!(g.inv(g.mul(a, b)), g.mul(g.inv(b), g.inv(a)));
    }

    #[test]
    fn perm_group_closure(seed1 in any::<u64>(), seed2 in any::<u64>()) {
        let g = PermGroup::parse("(1 2 3 4 5 6 7), (1 2)(3 6), (2 5 7)").unwrap();
        let x = g.random_element(seed1);
        let y = g.random_element(seed2);
        prop_assert!(g.contains(&(&x * &y)));
        prop_assert!(g.contains(&x.inverse()));
        prop_assert_eq!(&(&x * &x.inverse()), &Perm::identity());
        let z = g.random_element(seed1 ^ seed2);
        prop_assert_eq!(&(&(&x * &y) * &z), &(&x * &(&y * &z)));
    }

    #[test]
    fn perm_display_round_trips(images in Just((0..9usize).collect::<Vec<_>>()).prop_shuffle()) {
        let p = Perm::from_images(&images).unwrap();
        prop_assert_eq!(Perm::parse(&p.to_string()).unwrap(), p);
    }
}

#[test]
fn larger_lattices_and_caps() {
    let a6 = g_of(FiniteGroup::alternating(6));
    let lat = a6.subgroups();
    assert!(lat.complete);
    assert_eq!(lat.len(), 501);
    assert_eq!(lat.classes.len(), 22);
    let z2 = g_of(FiniteGroup::cyclic(2));
    let mut g = z2.clone();
    for _ in 0..9 {
        g = g_of(FiniteGroup::direct_product(&g, &z2));
    }
    assert_eq!(g.order(), 1024);
    assert!(!g.subgroups().complete);
    let (ns, complete) = g.normal_subgroups_limited(LatticeOptions::default());
    assert!(!complete);
    assert!(ns.len() <= 2000);
}
