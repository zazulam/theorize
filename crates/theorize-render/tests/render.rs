mod common;

use common::{TestEnv, first};
use serde_json::json;
use theorize_native::Value;
use theorize_render::{ViewRequest, default_kind, describe, render, supported_kinds};

fn decode(png: &[u8]) -> tiny_skia::Pixmap {
    tiny_skia::Pixmap::decode_png(png).expect("valid PNG")
}

fn px(pm: &tiny_skia::Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
    let c = pm.pixel(x, y).expect("in range").demultiply();
    (c.red(), c.green(), c.blue())
}

fn has_colour(pm: &tiny_skia::Pixmap, rgb: (u8, u8, u8), tol: i32) -> bool {
    (0..pm.height()).any(|y| {
        (0..pm.width()).any(|x| {
            let p = px(pm, x, y);
            (p.0 as i32 - rgb.0 as i32).abs() <= tol
                && (p.1 as i32 - rgb.1 as i32).abs() <= tol
                && (p.2 as i32 - rgb.2 as i32).abs() <= tol
        })
    })
}

fn distinct_colours(pm: &tiny_skia::Pixmap) -> usize {
    let mut s = std::collections::BTreeSet::new();
    for y in (0..pm.height()).step_by(3) {
        for x in (0..pm.width()).step_by(3) {
            s.insert(px(pm, x, y));
        }
    }
    s.len()
}

fn hopf_state() -> serde_json::Value {
    json!({ "camera": { "cx": 0, "cy": 0, "span": 4 }, "trajectories": [[0.1, 0]] })
}

#[test]
fn every_kind_renders_a_png_of_the_requested_size() {
    let env = first(0.3);
    let elem = match env.get("G") {
        Value::Group(g) => {
            let r = g.element("r").unwrap();
            Value::Elem(g, r)
        }
        _ => unreachable!(),
    };
    let mut cases: Vec<(String, Value)> = [
        "F", "A", "f", "G", "H", "K", "R", "g", "p", "h", "c", "B", "M", "V",
    ]
    .iter()
    .map(|n| (n.to_string(), env.get(n)))
    .collect();
    cases.push(("r".into(), elem));
    let mut drawn = 0;
    for (name, v) in &cases {
        let kinds = supported_kinds(v);
        assert!(!kinds.is_empty(), "{name} has no kinds");
        assert_eq!(default_kind(v), Some(kinds[0]));
        for k in kinds {
            let req = ViewRequest::new(k).sized(320, 240);
            let r = render(v, name, &req, &env).unwrap_or_else(|e| panic!("{name} {k}: {e}"));
            assert_eq!(r.kind, k);
            assert!(r.png.len() > 500, "{name} {k}: tiny PNG");
            let pm = decode(&r.png);
            assert_eq!((pm.width(), pm.height()), (320, 240), "{name} {k}");
            assert!(distinct_colours(&pm) > 8, "{name} {k}: blank picture");
            assert!(!r.facts.trim().is_empty(), "{name} {k}: no facts");
            assert_eq!(r.data["kind"], k);
            drawn += 1;
        }
    }
    assert!(drawn >= 20, "only {drawn} views");
}

#[test]
fn auto_kind_and_default_size() {
    let env = first(0.3);
    let r = render(&env.get("G"), "G", &ViewRequest::new("auto"), &env).unwrap();
    assert_eq!(r.kind, "cayley");
    let pm = decode(&r.png);
    assert_eq!((pm.width(), pm.height()), (800, 600));
}

#[test]
fn unsupported_kind_is_an_error() {
    let env = first(0.3);
    let e = render(&env.get("A"), "A", &ViewRequest::new("phase"), &env).unwrap_err();
    assert!(e.to_string().contains("linear-map"), "{e}");
    assert!(render(&Value::Int(3), "n", &ViewRequest::new("auto"), &env).is_err());
}

#[test]
fn hopf_unstable_spiral_with_limit_cycle() {
    let env = first(0.3);
    let req = ViewRequest::new("phase").with_state(hopf_state());
    let (facts, data) = describe(&env.get("F"), "F", &req, &env).unwrap();
    let fps = data["fixedPoints"].as_array().unwrap();
    assert_eq!(fps.len(), 1, "{facts}");
    let p = fps[0]["point"].as_array().unwrap();
    assert!(p[0].as_f64().unwrap().abs() < 1e-8 && p[1].as_f64().unwrap().abs() < 1e-8);
    assert_eq!(fps[0]["kind"], "spiral");
    assert_eq!(fps[0]["stability"], "unstable");
    let ev = fps[0]["eigenvalues"].as_array().unwrap();
    assert!((ev[0][0].as_f64().unwrap() - 0.3).abs() < 1e-5);
    assert!((ev[0][1].as_f64().unwrap().abs() - 1.0).abs() < 1e-5);
    assert!(facts.contains("1 fixed point"), "{facts}");
    assert!(facts.contains("unstable spiral"), "{facts}");
    assert!(facts.contains("0.3 ± 1i"), "{facts}");
    let lcs = data["limitCycles"].as_array().unwrap();
    assert_eq!(lcs.len(), 1, "{facts}");
    let rad = lcs[0]["radius"].as_f64().unwrap();
    assert!((rad - 0.3f64.sqrt()).abs() < 1e-3, "radius {rad}");
    assert_eq!(lcs[0]["stability"], "stable");
    assert!((lcs[0]["period"].as_f64().unwrap() - std::f64::consts::TAU).abs() < 1e-3);
    assert!(facts.contains("radius ≈ 0.5477"), "{facts}");
    assert!(
        facts.contains("approaches the stable limit cycle"),
        "{facts}"
    );
    assert!(facts.contains("mu = 0.3"), "{facts}");
    assert_eq!(data["params"]["mu"]["value"], 0.3);
}

#[test]
fn hopf_stable_spiral_without_cycle() {
    let env = first(-0.1);
    let req = ViewRequest::new("phase").with_state(hopf_state());
    let (facts, data) = describe(&env.get("F"), "F", &req, &env).unwrap();
    let fps = data["fixedPoints"].as_array().unwrap();
    assert_eq!(fps.len(), 1, "{facts}");
    assert_eq!(fps[0]["kind"], "spiral");
    assert_eq!(fps[0]["stability"], "stable");
    assert!(facts.contains("stable spiral") && !facts.contains("unstable spiral"));
    assert!(facts.contains("−0.1 ± 1i"), "{facts}");
    assert!(
        data["limitCycles"].as_array().unwrap().is_empty(),
        "{facts}"
    );
    assert!(facts.contains("No limit cycle"), "{facts}");
    assert!(facts.contains("mu = −0.1"), "{facts}");
}

#[test]
fn params_from_env_override_captured_values() {
    // F captured mu = 0.3, but the env now says −0.1
    let env03 = first(0.3);
    let mut env = TestEnv::default();
    env.params.insert("mu".into(), -0.1);
    let (_, data) = describe(
        &env03.get("F"),
        "F",
        &ViewRequest::new("phase").with_state(hopf_state()),
        &env,
    )
    .unwrap();
    assert_eq!(data["fixedPoints"][0]["stability"], "stable");
}

#[test]
fn saddle_field_has_separatrices_and_three_points() {
    let env = first(0.3);
    let (facts, data) = describe(&env.get("V"), "V", &ViewRequest::new("phase"), &env).unwrap();
    let fps = data["fixedPoints"].as_array().unwrap();
    assert_eq!(fps.len(), 3, "{facts}");
    assert_eq!(fps.iter().filter(|p| p["kind"] == "saddle").count(), 1);
    assert_eq!(data["separatrices"], 4);
}

#[test]
fn phase_pixels() {
    let env = first(0.3);
    let req = ViewRequest::new("phase").with_state(hopf_state());
    let r = render(&env.get("F"), "F", &req, &env).unwrap();
    let pm = decode(&r.png);
    assert_eq!((pm.width(), pm.height()), (800, 600));
    // mostly background in the bottom-right corner (clear of title and legend; streamlines
    // and grid lines may cross it)
    let bg = (770..790)
        .flat_map(|x| (570..590).map(move |y| (x, y)))
        .filter(|&(x, y)| px(&pm, x, y) == (0x0f, 0x10, 0x13))
        .count();
    assert!(bg > 200, "{bg} of 400 corner pixels are background");
    // the trajectory in the accent colour, the stable limit cycle in green
    assert!(has_colour(&pm, (0x8c, 0xc8, 0xff), 2));
    assert!(has_colour(&pm, (0x7f, 0xd6, 0xa0), 2));
    let reg = r.region.unwrap();
    assert!((reg[2] - reg[0] - 4.0).abs() < 1e-12);
    assert!((reg[3] - reg[1] - 3.0).abs() < 1e-12);
}

#[test]
fn default_region_contains_the_square() {
    let env = first(0.3);
    let r = describe(&env.get("F"), "F", &ViewRequest::new("phase"), &env).unwrap();
    let reg: Vec<f64> = serde_json::from_value(r.1["region"].clone()).unwrap();
    assert_eq!(reg, vec![-4.0, -3.0, 4.0, 3.0]);
    assert!(r.0.contains("[−4, 4] × [−3, 3]"), "{}", r.0);
}

#[test]
fn d4_cayley_facts() {
    let env = first(0.3);
    let (facts, data) = describe(&env.get("G"), "G", &ViewRequest::new("cayley"), &env).unwrap();
    assert!(facts.contains("order 8"), "{facts}");
    assert_eq!(data["order"], 8);
    assert!(facts.contains("D₄"), "{facts}");
    assert!(facts.contains("8 = 1 + 1 + 2 + 2 + 2"), "{facts}");
    assert_eq!(data["components"], 1);
}

#[test]
fn subgroup_views() {
    let env = first(0.3);
    let (facts, data) = describe(&env.get("H"), "H", &ViewRequest::new("table"), &env).unwrap();
    assert!(facts.contains("index 4"), "{facts}");
    assert!(facts.contains("normal"), "{facts}");
    assert!(facts.contains("every block is a single colour"), "{facts}");
    assert_eq!(data["subgroup"]["index"], 4);
    assert_eq!(data["subgroup"]["normal"], true);
    let (facts, _) = describe(&env.get("K"), "K", &ViewRequest::new("table"), &env).unwrap();
    assert!(facts.contains("not normal"), "{facts}");
    assert!(facts.contains("some blocks mix colours"), "{facts}");
    let (facts, data) = describe(&env.get("G"), "G", &ViewRequest::new("lattice"), &env).unwrap();
    assert_eq!(data["lattice"]["count"], 10, "{facts}");
    assert_eq!(data["lattice"]["normal"], 6, "{facts}");
}

#[test]
fn linear_map_facts() {
    let env = first(0.3);
    let (facts, data) =
        describe(&env.get("A"), "A", &ViewRequest::new("linear-map"), &env).unwrap();
    assert!((data["det"].as_f64().unwrap() + 2.0).abs() < 1e-12);
    assert!(facts.contains("det = −2"), "{facts}");
    assert!(facts.contains("orientation reversing"), "{facts}");
    assert!(facts.contains("Singular values"), "{facts}");
}

#[test]
fn complex_zeros_and_poles() {
    let env = first(0.3);
    let (facts, data) = describe(
        &env.get("f"),
        "f",
        &ViewRequest::new("domain-colouring"),
        &env,
    )
    .unwrap();
    assert_eq!(data["zeros"].as_array().unwrap().len(), 2, "{facts}");
    assert_eq!(data["poles"].as_array().unwrap().len(), 2, "{facts}");
    assert!(facts.contains("2 zeros"), "{facts}");
}

#[test]
fn cobweb_logistic() {
    let env = first(0.3);
    let req = ViewRequest::new("cobweb").with_state(json!({ "x0": 0.2 }));
    let (facts, data) = describe(&env.get("g"), "g", &req, &env).unwrap();
    assert!(data["lyapunov"].as_f64().unwrap() > 0.0, "{facts}");
    assert!(facts.contains("r0 = 3.7"), "{facts}");
    assert_eq!(data["fixedPoints"].as_array().unwrap().len(), 2, "{facts}");
}

#[test]
fn plot_zeros() {
    let env = first(0.3);
    let (facts, data) = describe(&env.get("p"), "p", &ViewRequest::new("plot"), &env).unwrap();
    assert_eq!(data["zeros"].as_array().unwrap().len(), 3, "{facts}");
    assert_eq!(data["extrema"].as_array().unwrap().len(), 2, "{facts}");
}
