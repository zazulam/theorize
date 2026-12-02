//! Python cells on a real host (P2 exit criteria): the Hopf document with a lambda
//! field; dragging μ never re-runs the cell that defines it.
//!
//! Needs a Python with NumPy: `THEORIZE_TEST_PYTHON`, else `target/test-python` (created
//! with `uv` the first time). Without either, the tests print why and pass vacuously.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::document::TextEdit;
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus, RunStatus};
use theorize_schema::session::{ObjectHome, ParamValue, Query, Region};
use theorize_schema::{CellId, DocId, QueryId};

fn test_python() -> Option<PathBuf> {
    static PY: OnceLock<Option<PathBuf>> = OnceLock::new();
    PY.get_or_init(|| {
        if let Some(p) = std::env::var_os("THEORIZE_TEST_PYTHON") {
            return Some(PathBuf::from(p));
        }
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-python");
        let py = dir.join("bin/python");
        if dir.join(".ready").exists() {
            return Some(py);
        }
        let uv = theorize_engine::pyenv::find_uv()?;
        let ok = Command::new(&uv)
            .args(["venv", "--quiet", "--allow-existing", "--python", "3.12"])
            .arg(&dir)
            .status()
            .ok()?
            .success()
            && Command::new(&uv)
                .args(["pip", "install", "--quiet", "--python"])
                .arg(&py)
                .args(["numpy", "sympy"])
                .status()
                .ok()?
                .success();
        if !ok {
            return None;
        }
        std::fs::write(dir.join(".ready"), "").ok()?;
        Some(py)
    })
    .clone()
}

macro_rules! need_python {
    () => {
        match test_python() {
            Some(p) => p,
            None => {
                eprintln!("skipping: no Python with NumPy (set THEORIZE_TEST_PYTHON)");
                return;
            }
        }
    };
}

fn setup(py: &std::path::Path, text: &str) -> (tempfile::TempDir, Engine, DocId) {
    let tmp = tempfile::tempdir().unwrap();
    let mut ws = Workspace::init(tmp.path(), Some("py")).unwrap();
    ws.config.python.executable = Some(py.display().to_string());
    std::fs::write(tmp.path().join("doc.md"), text).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let id = e
        .open_document(&DocRef::Path {
            path: "doc.md".into(),
        })
        .unwrap();
    (tmp, e, id)
}

fn claim(e: &Engine, doc: &DocId, label: &str) -> theorize_schema::records::Check {
    e.checks(doc)
        .into_iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no claim {label:?} in {:?}", e.checks(doc)))
}

fn cell_ids(e: &Engine, doc: &DocId) -> Vec<CellId> {
    e.document(doc)
        .unwrap()
        .blocks
        .iter()
        .filter_map(|b| match b {
            theorize_schema::document::Block::Cell(c) => Some(c.id.clone()),
            _ => None,
        })
        .collect()
}

/// Cells executed by the latest run.
fn last_run_cells(e: &Engine, doc: &DocId) -> Vec<CellId> {
    let run = e.records().runs(doc, 1).unwrap().remove(0);
    e.records()
        .executions(&run.id)
        .unwrap()
        .into_iter()
        .map(|x| x.cell)
        .collect()
}

fn outputs_of(e: &Engine, doc: &DocId, cell: &CellId) -> Vec<CellOutput> {
    for run in e.records().runs(doc, 20).unwrap() {
        if let Some(x) = e
            .records()
            .executions(&run.id)
            .unwrap()
            .into_iter()
            .find(|x| &x.cell == cell)
        {
            return x.outputs;
        }
    }
    vec![]
}

fn q(oid: &theorize_schema::ObjectId, kind: &str, args: serde_json::Value) -> Query {
    Query {
        id: QueryId::new(),
        oid: oid.clone(),
        at_version: 0,
        kind: kind.into(),
        args,
        region: Some(Region {
            lo: vec![-2.0, -2.0],
            hi: vec![2.0, 2.0],
        }),
        resolution: Some(vec![8, 8]),
        priority: Default::default(),
        progressive: false,
        coalesce_key: None,
    }
}

const HOPF: &str = r#"# Hopf bifurcation

```python
mu = th.param("mu", 0.3, -1, 1)
F = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2),
                                 x + mu*y - y*(x**2 + y**2)))
print("defined F")
```

```python
cyc = th.limit_cycle(F, near=(0.5, 0))
th.check.approx(cyc.radius(), mu**0.5, tol=1e-3, label="radius = sqrt(mu)")
```

```th
check tr(jacobian(F, (0, 0))) ~= 2*mu "trace is 2 mu"
```
"#;

#[test]
fn hopf_lambda_field_and_reactivity() {
    let py = need_python!();
    let (_tmp, mut e, doc) = setup(&py, HOPF);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    let outs = outputs_of(&e, &doc, &cells[0]);
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "{outs:?} {:?}",
        outputs_of(&e, &doc, &cells[1])
    );
    assert!(
        outs.iter()
            .any(|o| matches!(o, CellOutput::Text { text, .. } if text.contains("defined F"))),
        "{outs:?}"
    );

    // F lives in Python but has a native shadow: phase view, native analyses.
    let f = e.object_by_name(&doc, "F").unwrap();
    assert!(matches!(f.home, ObjectHome::Host(_)));
    assert_eq!(f.version, 1);
    assert!(f.views.contains(&"phase".to_string()), "{f:?}");
    assert!(f.summary.contains("from Python"), "{}", f.summary);
    let mu = e.param_by_name(&doc, "mu").unwrap();
    assert!(
        f.deps
            .iter()
            .any(|d| matches!(d, theorize_schema::session::Dep::Param(p) if *p == mu.id))
    );
    assert_eq!(
        claim(&e, &doc, "radius = sqrt(mu)").status,
        CheckStatus::Pass
    );
    assert_eq!(claim(&e, &doc, "trace is 2 mu").status, CheckStatus::Pass);

    // Drag μ: F's cell does not re-run; F's version moves; the readers re-run.
    e.set_param(&mu.id, ParamValue::Number(0.5)).unwrap();
    let ran = last_run_cells(&e, &doc);
    assert!(
        !ran.contains(&cells[0]),
        "the defining cell re-ran: {ran:?}"
    );
    assert!(
        ran.contains(&cells[1]) && ran.contains(&cells[2]),
        "{ran:?}"
    );
    assert_eq!(e.object_by_name(&doc, "F").unwrap().version, 2);
    let c = claim(&e, &doc, "radius = sqrt(mu)");
    assert_eq!(c.status, CheckStatus::Pass, "{c:?}");
    assert!(c.rhs.as_deref().unwrap().starts_with("0.7071"), "{c:?}");

    // Below the bifurcation there is no cycle: the claim errors, the trace still holds.
    e.set_param(&mu.id, ParamValue::Number(-0.1)).unwrap();
    let c = claim(&e, &doc, "radius = sqrt(mu)");
    assert_eq!(c.status, CheckStatus::Error, "{c:?}");
    assert!(c.message.unwrap().contains("NoLimitCycle"));
    assert_eq!(claim(&e, &doc, "trace is 2 mu").status, CheckStatus::Pass);

    // Native queries on the Python object, at the new μ.
    let f = e.object_by_name(&doc, "F").unwrap();
    let out = e
        .query(&q(&f.id, "analysis.fixedPoints", serde_json::json!({})))
        .unwrap();
    let text = serde_json::to_string(&out.msg).unwrap();
    assert!(text.contains("stable"), "{text}");
}

const MIXED: &str = r#"# Mixed

```th
A = mat(1, 2; 3, 4)
k = param(2, 1, 5)
```

```python
import math
import numpy as np
d = float(np.linalg.det(A))
th.check.approx(d, -2.0, tol=1e-9, label="det from numpy")
twice = 2 * k
G = th.VectorField(lambda x, y: (-y + 0 * math.sin(x), x))
gain = th.param("gain", 1.0, 0.1, 10, log=True)
top = gain * 3
H = th.Function(lambda x, y: gain * x * y)
```

```python
print(1 / 0)
```
"#;

#[test]
fn native_inputs_host_functions_and_errors() {
    let py = need_python!();
    let (_tmp, mut e, doc) = setup(&py, MIXED);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, RunStatus::Error);
    assert_eq!(claim(&e, &doc, "det from numpy").status, CheckStatus::Pass);

    // `math.sin` can't be traced: G is a host function, still analysable natively.
    let g = e.object_by_name(&doc, "G").unwrap();
    assert!(g.views.contains(&"phase".to_string()));
    assert!(g.facts.iter().any(|f| f.key == "native"), "{g:?}");
    let out = e
        .query(&q(&g.id, "sample.grid2d", serde_json::json!({})))
        .unwrap();
    assert_eq!(out.frames.len(), 1);
    assert_eq!(out.frames[0].len(), 8 * 8 * 2 * 8);
    let out = e
        .query(&q(&g.id, "analysis.fixedPoints", serde_json::json!({})))
        .unwrap();
    let text = serde_json::to_string(&out.msg).unwrap();
    assert!(text.contains("center") || text.contains("centre"), "{text}");

    // The failing cell: a Python traceback pointing at its line.
    let outs = outputs_of(&e, &doc, &cells[2]);
    let err = outs
        .iter()
        .find_map(|o| match o {
            CellOutput::Error { error } => Some(error.clone()),
            _ => None,
        })
        .expect("an error output");
    assert_eq!(err.name, "ZeroDivisionError");
    assert_eq!(err.line, Some(1));

    // A native param read at top level re-runs the Python cell.
    let k = e.param_by_name(&doc, "k").unwrap();
    e.set_param(&k.id, ParamValue::Number(3.0)).unwrap();
    assert!(last_run_cells(&e, &doc).contains(&cells[1]));
    let twice = e.object_by_name(&doc, "twice").unwrap();
    assert!(twice.summary.contains('6'), "{twice:?}");

    // A Python param read at top level re-runs its cell; H (traced, reads gain lazily)
    // would otherwise only bump.
    let gain = e.param_by_name(&doc, "gain").unwrap();
    let h1 = e.object_by_name(&doc, "H").unwrap().version;
    e.set_param(&gain.id, ParamValue::Number(2.0)).unwrap();
    assert!(last_run_cells(&e, &doc).contains(&cells[1]));
    assert!(e.object_by_name(&doc, "H").unwrap().version > h1);
    assert!(e.object_by_name(&doc, "top").unwrap().summary.contains('6'));
}

#[test]
fn edits_rerun_and_host_restart() {
    let py = need_python!();
    let text = "# R\n\n```python\nx = 21\n```\n\n```python\ny = x * 2\nprint(y)\n```\n";
    let (_tmp, mut e, doc) = setup(&py, text);
    let cells = cell_ids(&e, &doc);
    e.run_document(&doc).unwrap();
    assert!(e.host_info(&doc).is_some());

    // A fresh host has no namespace: running the second cell alone re-runs the first.
    e.stop_host(&doc);
    let run = e.run_cells(&doc, &[cells[1].clone()], false).unwrap();
    assert_eq!(run.status, RunStatus::Ok);
    assert_eq!(last_run_cells(&e, &doc), cells);

    // Editing the first cell re-runs both (reactive mode).
    let src = e.document_text(&doc).unwrap().to_owned();
    let at = src.find("x = 21").unwrap();
    let hash = e.document(&doc).unwrap().hash.clone();
    e.edit_document(
        &doc,
        &[TextEdit {
            range: theorize_schema::document::TextRange {
                start: at,
                end: at + 6,
            },
            text: "x = 50".into(),
        }],
        &hash,
    )
    .unwrap();
    let outs = outputs_of(&e, &doc, &cells[1]);
    assert!(
        outs.iter()
            .any(|o| matches!(o, CellOutput::Text { text, .. } if text.contains("100"))),
        "{outs:?}"
    );
    assert_eq!(e.records().runs(&doc, 1).unwrap()[0].status, RunStatus::Ok);
    let _ = ExecStatus::Ok;
}

const TORCH: &str = r#"# Torch

```python
import torch
torch.manual_seed(0)
net = torch.nn.Sequential(torch.nn.Linear(2, 16), torch.nn.Tanh(), torch.nn.Linear(16, 2)).double()

def neural(x, y):
    x, y = torch.as_tensor(x, dtype=torch.float64), torch.as_tensor(y, dtype=torch.float64)
    return net(torch.stack([x, y], -1)).detach().unbind(-1)

N = th.VectorField(neural)
W = net[0].weight.detach()
L = th.Function(lambda x, y: torch.log(1 + torch.exp(x - 2*y)))
R = th.grad(lambda x, y: torch.relu(torch.as_tensor(x)) * y)
```

```th
check L(0, 0) ~= log(2) "softplus traced"
check R(1, 2) ~= (2, 1) "torch.func grad"
```
"#;

#[test]
fn torch_models_fields_and_autodiff() {
    let py = need_python!();
    let has_torch = Command::new(&py)
        .args(["-c", "import torch"])
        .status()
        .is_ok_and(|s| s.success());
    if !has_torch {
        eprintln!("skipping: torch is not installed in {}", py.display());
        return;
    }
    let (_tmp, mut e, doc) = setup(&py, TORCH);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "{:?}",
        outputs_of(&e, &doc, &cells[0])
    );
    assert_eq!(claim(&e, &doc, "softplus traced").status, CheckStatus::Pass);
    let r = claim(&e, &doc, "torch.func grad");
    assert_eq!(r.status, CheckStatus::Pass, "{r:?}");

    // The model: an opaque object; its questions go to the host.
    let net = e.object_by_name(&doc, "net").unwrap();
    assert_eq!(net.ty.name, "Model");
    assert!(
        net.facts
            .iter()
            .any(|f| f.key == "parameters" && f.value == 82),
        "{net:?}"
    );
    let out = e
        .query(&q(&net.id, "model.summary", serde_json::json!({})))
        .unwrap();
    let text = serde_json::to_string(&out.msg).unwrap();
    assert!(text.contains("0.weight"), "{text}");

    // The weight matrix is small: a native matrix with native facts.
    let w = e.object_by_name(&doc, "W").unwrap();
    assert!(w.facts.iter().any(|f| f.key == "rank"), "{w:?}");
    assert_eq!(w.backend, "torch");

    // The neural field: a host function, sampled in one batched call.
    let n = e.object_by_name(&doc, "N").unwrap();
    assert!(n.views.contains(&"phase".to_string()));
    let out = e
        .query(&q(&n.id, "sample.grid2d", serde_json::json!({})))
        .unwrap();
    assert_eq!(out.frames[0].len(), 8 * 8 * 2 * 8);
    let t0 = std::time::Instant::now();
    e.query(&q(
        &n.id,
        "trajectory",
        serde_json::json!({ "start": [0.5, 0.5], "t": 5.0 }),
    ))
    .unwrap();
    eprintln!("neural trajectory through the host: {:?}", t0.elapsed());
}
