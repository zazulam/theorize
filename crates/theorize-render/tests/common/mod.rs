//! Example objects for the tests and the snapshot example, built with the native runtime.

#![allow(dead_code)]

use std::collections::BTreeMap;

use theorize_native::{Env, Value, run_cell};
use theorize_schema::session::ParamValue;

/// A tiny environment: params and objects by name.
#[derive(Default)]
pub struct TestEnv {
    pub params: BTreeMap<String, f64>,
    pub objects: BTreeMap<String, Value>,
}

impl Env for TestEnv {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.params.get(name).map(|x| ParamValue::Number(*x))
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.objects.get(name).cloned()
    }
}

impl TestEnv {
    /// Run a cell and keep its objects and params.
    pub fn run(&mut self, src: &str) {
        let out = run_cell(src, self);
        assert!(out.error.is_none(), "cell failed: {:?}", out.error);
        for p in out.params {
            self.params
                .entry(p.name)
                .or_insert(p.default.as_f64().unwrap_or(0.0));
        }
        for o in out.objects {
            self.objects.insert(o.name, o.value);
        }
    }

    pub fn get(&self, name: &str) -> Value {
        self.objects
            .get(name)
            .cloned()
            .unwrap_or_else(|| panic!("no object {name}"))
    }
}

pub const HOPF: &str =
    "mu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))";

/// The objects of `examples/basics/scratch/first.md`, plus a few more kinds.
pub fn first(mu: f64) -> TestEnv {
    let mut env = TestEnv::default();
    env.params.insert("mu".into(), mu);
    env.run(HOPF);
    env.run("A = mat(1, 2; 3, 4)\nf(z) = (z^2 - 1)/(z^2 + 1)");
    env.run("G = D(4)\nH = subgroup(G, r^2)\nK = subgroup(G, s)\nR = Zmod(8)");
    env.run("r0 = param(3.7, 0, 4)\ng(x) := r0*x*(1 - x)");
    env.run("p(x) = x^3 - 2*x\nh(x, y) = x^2 - y^2 + x*y/2 - x^4/4");
    env.run("c(t) = (cos(3*t), sin(2*t))");
    env.run("B = mat(0, -1, 0; 1, 0, 0; 0, 0, 2)\nM = mat(1, 2, 3, 4; 0, -1, 2, 5; 3, 3, 0, -2)");
    env.run("V(x, y) = (y, x - x^3)");
    env
}
