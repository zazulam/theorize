//! Claims over a family (`check … for x in … if …`) and assumptions (`assume …`).

use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{Check, CheckStatus};

/// Run one `th` cell; its claims, in order.
fn claims(cell: &str) -> Vec<Check> {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::write(
        tmp.path().join("t.md"),
        format!("# T\n\n```th\n{cell}\n```\n"),
    )
    .unwrap();
    let mut e = Engine::open(ws).unwrap();
    let doc = e
        .open_document(&DocRef::Path {
            path: "t.md".into(),
        })
        .unwrap();
    e.run_document(&doc).unwrap();
    let mut cs = e.checks(&doc);
    cs.sort_by_key(|c| c.label.clone());
    cs
}

fn one(cell: &str) -> Check {
    let cs = claims(cell);
    assert_eq!(cs.len(), 1, "{cs:?}");
    cs.into_iter().next().unwrap()
}

fn msg(c: &Check) -> &str {
    c.message.as_deref().unwrap_or("")
}

#[test]
fn a_claim_holds_for_every_member_and_reports_its_slack() {
    let c = one("check order(center(G)) >= 1 for G in groups(12)");
    assert_eq!(c.status, CheckStatus::Pass, "{c:?}");
    // 24 groups of order ≤ 12; the centreless ones are where the bound is tight.
    assert!(msg(&c).starts_with("Holds for all 24"), "{}", msg(&c));
    assert!(msg(&c).contains("tight for Z₁, D₃, D₅, A₄"), "{}", msg(&c));

    let c = one("check n^2 - n + 41 > 0 for n in ints(1, 50)");
    assert_eq!(msg(&c), "Holds for all 50; least slack 41, for 1");
}

#[test]
fn a_failing_family_names_its_smallest_counterexample() {
    let c = one("check abelian(G) for G in groups(8) if order(G) == 8");
    assert_eq!(c.status, CheckStatus::Fail);
    assert_eq!(
        msg(&c),
        "Fails for G = D₄; also Q₈: 2 of 5 fail (9 left out by the condition)"
    );
    // Euler's polynomial gives primes for n = 1…40, not 41.
    let c = one("check isprime(n^2 - n + 41) for n in ints(1, 45)");
    assert!(msg(&c).starts_with("Fails for n = 41"), "{}", msg(&c));
    assert_eq!(c.lhs.as_deref(), Some("false"));
}

#[test]
fn families_are_lists_integers_groups_and_their_elements() {
    assert_eq!(
        one("check x > 0 for x in (1, 2.5, 7)").status,
        CheckStatus::Pass
    );
    let c = one("check order(g) <= 4 for g in D(4)");
    assert_eq!(msg(&c), "Holds for all 8; tight for r, r³");
    let c = one("check order(G) <= 15 for G in groups(15)");
    assert!(msg(&c).starts_with("Holds for all 28"), "{}", msg(&c));
    let c = one("check abelian(G) for G in groups(15) if abelian(G)");
    assert!(
        msg(&c).contains("(8 left out by the condition)"),
        "{}",
        msg(&c)
    );
}

#[test]
fn an_empty_family_or_a_bad_one_is_reported_not_passed() {
    let c = one("check 1 == 1 for G in groups(6) if order(G) == 7");
    assert_eq!(c.status, CheckStatus::Unmet);
    let c = one("check x > 0 for x in 3");
    assert_eq!(c.status, CheckStatus::Error);
    assert!(msg(&c).contains("runs over a list"), "{}", msg(&c));
    let c = one("check 1 == 1 for G in groups(16)");
    assert_eq!(c.status, CheckStatus::Error);
    let c = one("check x > 0 for x in (1, 2) if x");
    assert_eq!(c.status, CheckStatus::Error);
    assert!(msg(&c).contains("true or false"), "{}", msg(&c));
    // The member's name stays local to the claim.
    let cs = claims("x = 5\ncheck x > 0 for x in (1, 2)\ncheck x == 5");
    assert!(cs.iter().all(|c| c.status == CheckStatus::Pass), "{cs:?}");
}

#[test]
fn an_assumption_that_fails_makes_the_later_claims_not_examples() {
    let cs =
        claims("A = mat(1, 2; 3, 4)\nassume det(A) == 0 \"singular\"\ncheck rank(A) < 2 \"rank\"");
    let [a, r] = &cs[..] else { panic!("{cs:?}") };
    assert_eq!(a.label, "assume singular");
    assert_eq!(a.status, CheckStatus::Unmet);
    assert_eq!(r.status, CheckStatus::Unmet);
    assert!(msg(r).contains("“singular” doesn't hold"), "{}", msg(r));

    let cs =
        claims("A = mat(2, 4; 1, 2)\nassume det(A) == 0 \"singular\"\ncheck rank(A) < 2 \"rank\"");
    assert!(cs.iter().all(|c| c.status == CheckStatus::Pass), "{cs:?}");
}
