//! Render every view of the example objects to PNGs and print their facts and timings.
//!
//! `cargo run --release -p theorize-render --example snapshots -- [out-dir]`

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use serde_json::json;
use theorize_native::Value;
use theorize_render::{ViewRequest, render, supported_kinds};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("theorize-render"));
    std::fs::create_dir_all(&out).expect("create output dir");
    for mu in [0.3, -0.1] {
        let env = common::first(mu);
        let state = json!({ "camera": { "cx": 0, "cy": 0, "span": 4 }, "trajectories": [[0.1, 0], [1.5, 1.0]] });
        let req = ViewRequest::new("phase").with_state(state);
        let t = Instant::now();
        let r = render(&env.get("F"), "F", &req, &env).expect("phase");
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let path = out.join(format!("F-phase-mu{mu}.png"));
        std::fs::write(&path, &r.png).expect("write");
        println!(
            "== F phase μ = {mu} ({ms:.1} ms) → {}\n{}\n",
            path.display(),
            r.facts
        );
    }
    let env = common::first(0.3);
    let req = ViewRequest::new("phase").with_state(json!({
        "layers": { "field": "arrows" },
        "trajectories": [[2.0, -2.0]],
    }));
    let r = render(&env.get("F"), "F", &req, &env).expect("phase");
    std::fs::write(out.join("F-phase-arrows.png"), &r.png).expect("write");
    let mut objs: Vec<(String, Value)> = [
        "A", "f", "G", "H", "K", "R", "g", "p", "h", "c", "B", "M", "V",
    ]
    .iter()
    .map(|n| (n.to_string(), env.get(n)))
    .collect();
    if let Value::Group(g) = env.get("G") {
        let r = g.element("r").expect("r");
        objs.push(("r".into(), Value::Elem(g, r)));
    }
    for (name, v) in &objs {
        for k in supported_kinds(v) {
            let req = ViewRequest::new(k);
            let t = Instant::now();
            let r = render(v, name, &req, &env).expect("render");
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let path = out.join(format!("{name}-{k}.png"));
            std::fs::write(&path, &r.png).expect("write");
            println!(
                "== {name} {k} ({ms:.1} ms) → {}\n{}\n",
                path.display(),
                r.facts
            );
        }
    }
}
