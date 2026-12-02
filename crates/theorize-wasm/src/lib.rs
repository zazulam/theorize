//! WebAssembly bindings for the app's Explore mode and fast paths (technical design §5.4):
//! the same native maths and `th` evaluation as the engine, with no round trip.
//!
//! Data crosses as JSON strings (schema types) and `Float64Array`s for arrays.

use std::collections::BTreeMap;
use theorize_native::{self as native, Env, Value};
use theorize_schema::session::{ParamValue, Region};
use wasm_bindgen::prelude::*;

/// Shorthand maths (`a/b`, `sum_(i=1)^n`, `RR`) to LaTeX for KaTeX.
#[wasm_bindgen(js_name = shorthandToLatex)]
pub fn shorthand_to_latex(src: &str) -> Result<String, JsError> {
    theorize_expr::shorthand_to_latex(src).map_err(|e| JsError::new(&e.to_string()))
}

/// Static analysis of a `th` cell: `{ defines, reads, diagnostics }` as JSON.
#[wasm_bindgen(js_name = analyseCell)]
pub fn analyse_cell(src: &str) -> String {
    let a = native::analyse_cell(src);
    serde_json::json!({
        "defines": a.defines,
        "reads": a.reads,
        "diagnostics": a.diagnostics.iter().map(|(m, r)| serde_json::json!({ "message": m, "range": r.as_ref().map(|r| [r.start, r.end]) })).collect::<Vec<_>>(),
    })
    .to_string()
}

/// A scratch session: cells run in order against shared names and params.
#[wasm_bindgen]
#[derive(Default)]
pub struct Session {
    objects: BTreeMap<String, Value>,
    params: BTreeMap<String, ParamValue>,
}

struct SessionEnv<'a>(&'a Session);

impl Env for SessionEnv<'_> {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.0.params.get(name).cloned()
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.0.objects.get(name).cloned()
    }
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Session {
        Session::default()
    }

    /// Run a `th` cell. Returns `{ objects, params, checks, outputs, error }` as JSON.
    pub fn run(&mut self, src: &str) -> String {
        let eval = native::run_cell(src, &SessionEnv(self));
        let mut objects = Vec::new();
        for o in eval.objects {
            objects.push(serde_json::json!({
                "name": o.name, "line": o.line, "type": o.info.ty, "summary": o.info.summary,
                "latex": o.info.latex, "facts": o.info.facts, "views": o.info.views, "queries": o.info.queries,
                "repr": o.value.repr(),
            }));
            self.objects.insert(o.name, o.value);
        }
        let mut params = Vec::new();
        for p in eval.params {
            let value = self
                .params
                .get(&p.name)
                .filter(|v| native::param_in_domain(v, &p.domain))
                .cloned()
                .unwrap_or(p.default.clone());
            self.params.insert(p.name.clone(), value.clone());
            params.push(serde_json::json!({ "name": p.name, "kind": p.kind, "domain": p.domain, "value": value, "default": p.default }));
        }
        let checks: Vec<_> = eval
            .checks
            .iter()
            .map(|c| serde_json::json!({ "label": c.label, "expr": c.expr, "status": c.status, "lhs": c.lhs, "rhs": c.rhs, "err": c.err, "message": c.message }))
            .collect();
        serde_json::json!({ "objects": objects, "params": params, "checks": checks, "outputs": eval.outputs, "error": eval.error }).to_string()
    }

    /// Set a param's value (JSON `ParamValue`). Re-run the cells that read it afterwards.
    #[wasm_bindgen(js_name = setParam)]
    pub fn set_param(&mut self, name: &str, value_json: &str) -> Result<(), JsError> {
        let v: ParamValue =
            serde_json::from_str(value_json).map_err(|e| JsError::new(&e.to_string()))?;
        self.params.insert(name.to_owned(), v);
        Ok(())
    }

    /// Answer a query on a named object. `region` is `[xmin, ymin, xmax, ymax]` or empty.
    pub fn query(
        &self,
        name: &str,
        kind: &str,
        args_json: &str,
        region: &[f64],
        resolution: &[u32],
    ) -> Result<QueryOut, JsError> {
        let v = self
            .objects
            .get(name)
            .ok_or_else(|| JsError::new(&format!("no object `{name}`")))?;
        let args: serde_json::Value = if args_json.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_str(args_json).map_err(|e| JsError::new(&e.to_string()))?
        };
        let region = (region.len() == 4).then(|| Region {
            lo: vec![region[0], region[1]],
            hi: vec![region[2], region[3]],
        });
        let res = (!resolution.is_empty()).then_some(resolution);
        let a = native::query(v, kind, &args, region.as_ref(), res, &SessionEnv(self))
            .map_err(|e| JsError::new(&e))?;
        Ok(QueryOut {
            payload: a.payload.to_string(),
            frames: a.frames,
        })
    }
}

/// A query answer: JSON payload plus f64 arrays referenced by index.
#[wasm_bindgen]
pub struct QueryOut {
    payload: String,
    frames: Vec<Vec<u8>>,
}

#[wasm_bindgen]
impl QueryOut {
    #[wasm_bindgen(getter)]
    pub fn payload(&self) -> String {
        self.payload.clone()
    }

    /// Buffer `i` as a `Float64Array`.
    pub fn buffer(&self, i: usize) -> Vec<f64> {
        self.frames
            .get(i)
            .map(|b| {
                b.as_chunks::<8>()
                    .0
                    .iter()
                    .map(|c| f64::from_le_bytes(*c))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(getter, js_name = bufferCount)]
    pub fn buffer_count(&self) -> usize {
        self.frames.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_runs_cells_across_calls() {
        let mut s = Session::new();
        let out: serde_json::Value =
            serde_json::from_str(&s.run("mu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y, x + mu*y)"))
                .unwrap();
        assert_eq!(out["objects"][0]["type"]["name"], "VectorField");
        let out: serde_json::Value =
            serde_json::from_str(&s.run("G = D(4)\ncheck order(G) == 8")).unwrap();
        assert_eq!(out["checks"][0]["status"], "pass");
        let q = s
            .query("F", "sample.grid2d", "", &[-1.0, -1.0, 1.0, 1.0], &[4, 4])
            .unwrap();
        assert_eq!(q.buffer(0).len(), 4 * 4 * 2);
        assert!(shorthand_to_latex("a/b").unwrap().contains("frac"));
    }
}
