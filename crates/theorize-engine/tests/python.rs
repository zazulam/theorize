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
        let py = theorize_engine::pyenv::venv_python(&dir);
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

const ML: &str = r#"# Edge of stability

```python
import numpy as np
import torch
torch.manual_seed(0)
X = torch.linspace(-2, 2, 64, dtype=torch.float64)[:, None]
y = torch.sin(2 * X) + 0.3 * torch.cos(5 * X)
net = torch.nn.Sequential(torch.nn.Linear(1, 32), torch.nn.Tanh(), torch.nn.Linear(32, 32), torch.nn.Tanh(), torch.nn.Linear(32, 1)).double()
M = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))
```

```python
lr = th.param("lr", 0.1, 0.02, 0.2, log=True)
run = th.optimize(M, lr=float(lr), steps=2000, sharpness_every=100)
late = [s for st, s in zip(run.history["sharpness_step"], run.history["sharpness"]) if st >= 1000]
th.check.approx(max(late), 2 / float(lr), tol=0.15, label="edge of stability: sharpness ≈ 2/η")
```

```python
torch.manual_seed(1)
small = torch.nn.Sequential(torch.nn.Linear(2, 8), torch.nn.Tanh(), torch.nn.Linear(8, 1)).double()
Xs = torch.randn(40, 2, dtype=torch.float64)
ys = (Xs[:, :1] * Xs[:, 1:]).tanh()
S = th.Model(small, loss=torch.nn.functional.mse_loss, data=(Xs, ys))
from torch.func import functional_call, hessian
names = [n for n, _ in small.named_parameters()]
shapes = [p.shape for p in small.parameters()]
flat0 = torch.cat([p.detach().reshape(-1) for p in small.parameters()])
def L(flat):
    ps, i = {}, 0
    for n, sh in zip(names, shapes):
        k = int(torch.tensor(sh).prod())
        ps[n] = flat[i:i + k].reshape(sh); i += k
    return torch.nn.functional.mse_loss(functional_call(small, ps, (Xs,)), ys)
exact = torch.linalg.eigvalsh(hessian(L)(flat0))
exact_top = float(exact[-1])
exact_trace = float(exact.sum())
W = np.random.default_rng(0).standard_normal((3000, 400))
rng = np.random.default_rng(1)
centers = rng.normal(0, 6, (3, 20))
labels = np.repeat([0, 1, 2], 100)
D = th.Dataset(centers[labels] + rng.normal(0, 1, (300, 20)), labels=labels)
```
"#;

#[test]
fn ml_views_edge_of_stability_mp_and_hessian_density() {
    let py = need_python!();
    if !Command::new(&py)
        .args(["-c", "import torch"])
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("skipping: torch is not installed in {}", py.display());
        return;
    }
    let (_tmp, mut e, doc) = setup(&py, ML);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "{:?} {:?}",
        outputs_of(&e, &doc, &cells[1]),
        outputs_of(&e, &doc, &cells[2])
    );
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        theorize_schema::protocol::EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    let float = |e: &Engine, n: &str| -> f64 {
        let o = e.object_by_name(&doc, n).unwrap();
        o.facts
            .iter()
            .find(|f| f.key == "value")
            .and_then(|f| {
                f.value
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .or(f.value.as_f64())
            })
            .unwrap_or_else(|| panic!("{o:?}"))
    };

    // 1. Edge of stability: GD's sharpness settles at 2/η.
    let c = claim(&e, &doc, "edge of stability: sharpness ≈ 2/η");
    assert_eq!(c.status, CheckStatus::Pass, "{c:?}");
    let r = e.object_by_name(&doc, "run").unwrap();
    assert_eq!(r.ty.name, "OptimizerRun");
    assert_eq!(r.views, vec!["optimizer".to_string()]);
    let out = e
        .query(&q(&r.id, "run.history", serde_json::json!({})))
        .unwrap();
    let h = payload(&out);
    assert_eq!(h["eos"], 20.0);
    assert!(out.frames.len() >= 3, "loss, step and sharpness arrays");

    // 2. Marchenko–Pastur: a NumPy array too big for a native copy is fetched in binary.
    let w = e.object_by_name(&doc, "W").unwrap();
    assert_eq!(w.views[0], "projection", "{w:?}");
    let out = e
        .query(&q(&w.id, "spectrum.density", serde_json::json!({})))
        .unwrap();
    let p = payload(&out);
    assert_eq!(p["fit"]["law"], "marchenko-pastur");
    assert!(
        p["fit"]["ks"].as_f64().unwrap() < 0.03,
        "{}",
        p["fit"]["ks"]
    );

    // 3. The MLP's Hessian density by stochastic Lanczos quadrature matches its exact spectrum.
    let s = e.object_by_name(&doc, "S").unwrap();
    assert_eq!(s.ty.name, "Model");
    assert!(s.views.contains(&"hessian".to_string()));
    let out = e
        .query(&q(
            &s.id,
            "spectrum.hessian",
            serde_json::json!({ "probes": 8, "steps": 40 }),
        ))
        .unwrap();
    let p = payload(&out);
    let top = float(&e, "exact_top");
    let lmax = p["lambda_max"].as_f64().unwrap();
    assert!(
        (lmax - top).abs() <= 0.02 * top.abs(),
        "SLQ λ_max {lmax} vs exact {top}"
    );
    let mass: f64 = p["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n[1].as_f64().unwrap())
        .sum();
    assert!((mass - 1.0).abs() < 1e-6, "{mass}");
    let tr = p["trace"]["mean"].as_f64().unwrap();
    let exact_tr = float(&e, "exact_trace");
    assert!(
        (tr - exact_tr).abs()
            <= 4.0 * p["trace"]["std_error"].as_f64().unwrap() + 0.05 * exact_tr.abs(),
        "trace {tr} vs {exact_tr}"
    );

    // 4. A dataset: PCA separates the three clusters; labels come from the host.
    let d = e.object_by_name(&doc, "D").unwrap();
    assert_eq!(d.ty.name, "Dataset");
    assert_eq!(d.views[0], "projection");
    let out = e
        .query(&q(&d.id, "project.pca", serde_json::json!({ "k": 2 })))
        .unwrap();
    let p = payload(&out);
    assert!(p["explained"][0].as_f64().unwrap() > 0.3, "{p}");
    let out = e
        .query(&q(&d.id, "data.labels", serde_json::json!({})))
        .unwrap();
    assert_eq!(payload(&out)["classes"], serde_json::json!([0, 1, 2]));

    // Moving η re-runs the optimizer cell (lr is read at top level) and the claim follows.
    let lr = e.param_by_name(&doc, "lr").unwrap();
    e.set_param(&lr.id, ParamValue::Number(0.05)).unwrap();
    let c = claim(&e, &doc, "edge of stability: sharpness ≈ 2/η");
    assert_eq!(c.status, CheckStatus::Pass, "{c:?}");
}

#[test]
fn model_probes_layers_weights_and_loss_slices() {
    let py = need_python!();
    if !Command::new(&py)
        .args(["-c", "import torch"])
        .status()
        .is_ok_and(|s| s.success())
    {
        return;
    }
    let text = "# Probes\n\n```python\nimport torch\ntorch.manual_seed(0)\nnet = torch.nn.Sequential(torch.nn.Linear(20, 300), torch.nn.ReLU(), torch.nn.Linear(300, 1)).double()\nX = torch.randn(100, 20, dtype=torch.float64)\ny = X[:, :1]\nM = th.Model(net, loss=torch.nn.functional.mse_loss, data=(X, y))\n```\n";
    let (_tmp, mut e, doc) = setup(&py, text);
    e.run_document(&doc).unwrap();
    let m = e.object_by_name(&doc, "M").unwrap();
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        theorize_schema::protocol::EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    let layers = payload(
        &e.query(&q(&m.id, "model.layers", serde_json::json!({})))
            .unwrap(),
    );
    assert_eq!(layers["layers"][0]["name"], "0.weight");
    assert_eq!(layers["layers"][0]["shape"], serde_json::json!([300, 20]));
    // A freshly initialised 300 × 20 layer: random, so Marchenko–Pastur fits its weights.
    let s = payload(
        &e.query(&q(
            &m.id,
            "spectrum.layer",
            serde_json::json!({ "layer": "0.weight" }),
        ))
        .unwrap(),
    );
    assert_eq!(s["fit"]["law"], "marchenko-pastur", "{s}");
    assert!(
        s["fit"]["ks"].as_f64().unwrap() < 0.12,
        "{}",
        s["fit"]["ks"]
    );
    // A 2-D loss slice: a grid, with the current loss at its centre.
    let out = e
        .query(&q(
            &m.id,
            "model.loss_slice",
            serde_json::json!({ "dims": 2, "n": 11, "span": 0.5 }),
        ))
        .unwrap();
    let p = payload(&out);
    assert_eq!(out.frames[0].len(), 11 * 11 * 8);
    let vals: Vec<f64> = out.frames[0]
        .chunks(8)
        .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert!((vals[5 * 11 + 5] - p["center"].as_f64().unwrap()).abs() < 1e-12);
    let sharp = payload(
        &e.query(&q(&m.id, "model.sharpness", serde_json::json!({})))
            .unwrap(),
    );
    assert!(sharp["lambda_max"].as_f64().unwrap() > 0.0);
}

const ALGEBRA: &str = r#"# Representations and equivariance

```python
import numpy as np
def perm_matrix(p, n):
    M = np.zeros((n, n))
    for i in range(n):
        M[p[i] if i < len(p) else i, i] = 1
    return M
gens = ["(1 2 3 4)", "(1 2)"]
from theorize.algebra import parse_perm
P = th.Representation(gens, [perm_matrix(parse_perm(g, 4), 4) for g in gens])
Bad = th.Representation(gens, [perm_matrix(parse_perm(gens[0], 4), 4), np.eye(4) * -1 + 0.5])
```

```python
import torch
torch.manual_seed(0)
cnn = torch.nn.Sequential(torch.nn.Conv2d(1, 4, 3, padding=1, padding_mode="circular"), torch.nn.ReLU(),
                          torch.nn.Conv2d(4, 1, 3, padding=1, padding_mode="circular"))
xs = torch.randn(4, 1, 12, 12)
C4 = th.actions.rotations()
with torch.no_grad():
    plain = th.equivariance(cnn, xs, C4)
    sym = th.equivariance(th.symmetrize(cnn, C4), xs, C4)
th.check(not plain.equivariant, label="a plain CNN is not rotation-equivariant")
th.check(sym.equivariant, label="the group-averaged CNN is")
```
"#;

#[test]
fn representations_and_the_equivariance_tester() {
    let py = need_python!();
    if !Command::new(&py)
        .args(["-c", "import torch"])
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!("skipping: torch is not installed in {}", py.display());
        return;
    }
    let (_tmp, mut e, doc) = setup(&py, ALGEBRA);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "{:?} {:?}",
        outputs_of(&e, &doc, &cells[0]),
        outputs_of(&e, &doc, &cells[1])
    );
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        theorize_schema::protocol::EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    // The permutation representation of S₄: trivial ⊕ standard, from the engine's table.
    let p = e.object_by_name(&doc, "P").unwrap();
    assert_eq!(p.ty.name, "Representation");
    let out = e
        .query(&q(&p.id, "rep.character", serde_json::json!({})))
        .unwrap();
    let r = payload(&out);
    assert_eq!(r["order"], 24);
    assert_eq!(r["homomorphism"], true);
    assert_eq!(r["decomposition"], "χ1 ⊕ χ4", "{r}");
    let degrees: Vec<u64> = r["table"]["characters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["degree"].as_u64().unwrap())
        .collect();
    assert_eq!(degrees, vec![1, 1, 2, 3, 3]);
    let bad = e.object_by_name(&doc, "Bad").unwrap();
    assert!(
        bad.summary.contains("not a homomorphism"),
        "{}",
        bad.summary
    );

    // The equivariance tester tells a plain CNN from a symmetrised one.
    for label in [
        "a plain CNN is not rotation-equivariant",
        "the group-averaged CNN is",
    ] {
        let c = claim(&e, &doc, label);
        assert_eq!(c.status, CheckStatus::Pass, "{c:?}");
    }
    let plain = e.object_by_name(&doc, "plain").unwrap();
    assert_eq!(plain.views, vec!["equivariance".to_string()]);
    let out = e
        .query(&q(
            &plain.id,
            "eq.example",
            serde_json::json!({ "element": 1 }),
        ))
        .unwrap();
    let x = payload(&out);
    assert_eq!(x["element"], "r");
    assert!(x["error"].as_f64().unwrap() > 0.05, "{x}");
    assert!(out.frames.len() >= 5, "x, g·x, f(g·x), g·f(x), difference");
}

/// A Python with the `sage` pack (passagemath): `THEORIZE_TEST_SAGE`, else `target/test-sage`.
fn sage_python() -> Option<PathBuf> {
    let p = std::env::var_os("THEORIZE_TEST_SAGE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-sage/bin/python")
        });
    Command::new(&p)
        .args(["-c", "import sage.all__sagemath_gap"])
        .status()
        .is_ok_and(|s| s.success())
        .then_some(p)
}

const SAGE: &str = r#"# Sage groups

```python
from sage.all__sagemath_gap import SymmetricGroup, AlternatingGroup, DihedralGroup, QuaternionGroup
G = SymmetricGroup(4)
A5 = AlternatingGroup(5)
D6 = DihedralGroup(6)
Q = QuaternionGroup()
```

```th
H = S(4)
```
"#;

#[test]
fn sage_groups_exact_characters_agree_with_the_native_tables() {
    let Some(py) = sage_python() else {
        eprintln!("skipping: no Python with passagemath (set THEORIZE_TEST_SAGE)");
        return;
    };
    let (_tmp, mut e, doc) = setup(&py, SAGE);
    let cells = cell_ids(&e, &doc);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "{:?}",
        outputs_of(&e, &doc, &cells[0])
    );
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        theorize_schema::protocol::EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    // The native S(4) and Sage's SymmetricGroup(4) are the same object to the views.
    let g = e.object_by_name(&doc, "G").unwrap();
    assert!(g.views.contains(&"cayley".to_string()), "{g:?}");
    assert!(g.views.contains(&"character-table".to_string()), "{g:?}");
    for name in ["G", "A5", "D6", "Q"] {
        let o = e.object_by_name(&doc, name).unwrap();
        let exact = payload(
            &e.query(&q(&o.id, "structure.characters", serde_json::json!({})))
                .unwrap(),
        );
        assert_eq!(exact["method"], "GAP (exact)", "{name}");
        // The engine's numeric table for the same group, from the same generators.
        let classes = |t: &serde_json::Value| -> Vec<(u64, u64)> {
            let mut v: Vec<(u64, u64)> = t["classes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| (c["size"].as_u64().unwrap(), c["order"].as_u64().unwrap()))
                .collect();
            v.sort();
            v
        };
        let degrees = |t: &serde_json::Value| -> Vec<u64> {
            t["characters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["degree"].as_u64().unwrap())
                .collect()
        };
        let native = theorize_native::character_table_of_permutations(&match name {
            "G" => vec!["(1 2 3 4)".to_string(), "(1 2)".to_string()],
            "A5" => vec!["(1 2 3 4 5)".to_string(), "(3 4 5)".to_string()],
            "D6" => vec!["(1 2 3 4 5 6)".to_string(), "(1 6)(2 5)(3 4)".to_string()],
            _ => vec![
                "(1 2 3 4)(5 6 7 8)".to_string(),
                "(1 5 3 7)(2 8 4 6)".to_string(),
            ],
        })
        .unwrap();
        assert_eq!(degrees(&exact), degrees(&native), "{name}");
        assert_eq!(classes(&exact), classes(&native), "{name}");
        // Same multiset of character values on each class type.
        let sums = |t: &serde_json::Value| -> Vec<i64> {
            let mut v: Vec<i64> = t["characters"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|c| c["values"].as_array().unwrap().iter())
                .map(|v| (v["re"].as_f64().unwrap() * 1e6).round() as i64)
                .collect();
            v.sort();
            v
        };
        assert_eq!(sums(&exact), sums(&native), "{name}");
    }
    let g = e.object_by_name(&doc, "G").unwrap();
    let t = payload(
        &e.query(&q(&g.id, "structure.characters", serde_json::json!({})))
            .unwrap(),
    );
    assert_eq!(degrees_of(&t), vec![1, 1, 2, 3, 3]);
    let a5 = e.object_by_name(&doc, "A5").unwrap();
    let t = payload(
        &e.query(&q(&a5.id, "structure.characters", serde_json::json!({})))
            .unwrap(),
    );
    let texts: Vec<String> = t["characters"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| {
            c["values"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v["text"].as_str().map(str::to_owned))
        })
        .collect();
    assert!(texts.iter().any(|s| s == "(1 + √5)/2"), "{texts:?}");
}

fn degrees_of(t: &serde_json::Value) -> Vec<u64> {
    t["characters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["degree"].as_u64().unwrap())
        .collect()
}

const NOTEBOOK: &[&str] = &[
    "%load_ext theorize",
    "%theorize attach scratch/notebook.md",
    "import numpy as np\nmu = th.param(\"mu\", 0.3, -1, 1)\nF = th.VectorField(lambda x, y: (mu*x - y - x*(x**2 + y**2), x + mu*y - y*(x**2 + y**2)))",
    "W = np.random.default_rng(0).standard_normal((40, 20))\nth.check(float(mu) > 0, label=\"mu is positive\")",
    "cyc = th.limit_cycle(F, near=(0.5, 0))\nth.check.approx(cyc.radius(), float(mu)**0.5, tol=1e-3, label=\"radius = sqrt(mu)\")",
];

#[test]
fn a_jupyter_kernel_acts_as_a_host() {
    use std::io::{BufRead, Write};
    let py = need_python!();
    if !Command::new(&py)
        .args(["-c", "import ipykernel, jupyter_client"])
        .status()
        .is_ok_and(|s| s.success())
    {
        eprintln!(
            "skipping: ipykernel / jupyter_client are not installed in {}",
            py.display()
        );
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut ws = Workspace::init(tmp.path(), Some("nb")).unwrap();
    ws.config.python.executable = Some(py.display().to_string());
    let root = ws.root.clone();
    let engine = std::sync::Arc::new(std::sync::Mutex::new(Engine::open(ws).unwrap()));
    {
        let engine = engine.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let _ = rt.block_on(theorize_engine::server::serve_all(engine, None, None));
        });
    }
    let state = root.join(".theorize");
    for _ in 0..200 {
        if state.join("host.socket").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    // A real kernel (ipykernel), with the repo's `theorize` package importable.
    let pkg = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../python");
    let driver = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/support/jupyter_driver.py");
    let mut child = Command::new(&py)
        .arg(&driver)
        .arg(&root)
        .arg(&pkg)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut read_until = |marker: &str| -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut l = String::new();
            assert!(
                out.read_line(&mut l).unwrap() > 0,
                "driver exited: {lines:?}"
            );
            if l.trim() == marker {
                return lines;
            }
            lines.push(l.trim().to_owned());
        }
    };
    read_until("KERNEL READY");
    for c in NOTEBOOK {
        writeln!(stdin, "{c}\n#---").unwrap();
    }
    writeln!(stdin, "#END").unwrap();
    let cells = read_until("BATCH DONE");
    assert!(
        !cells
            .iter()
            .any(|c| c.contains("ERROR") || c.contains("[theorize] couldn")),
        "{cells:#?}"
    );
    assert!(
        cells[1].contains("attached to scratch/notebook.md"),
        "{cells:#?}"
    );

    // The notebook's cells are in the scratchpad, recorded as runs, with their objects.
    let mut e = engine.lock().unwrap();
    let doc = e
        .open_document(&DocRef::Path {
            path: "scratch/notebook.md".into(),
        })
        .unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    assert_eq!(text.matches("```python {#c_").count(), 3, "{text}");
    assert_eq!(e.object_by_name(&doc, "F").unwrap().ty.name, "VectorField");
    let w = e.object_by_name(&doc, "W").unwrap();
    assert!(
        w.summary.contains("40×20") || w.summary.contains("40"),
        "{}",
        w.summary
    );
    assert!(
        e.param_by_name(&doc, "mu").is_some(),
        "the notebook's slider"
    );
    for label in ["mu is positive", "radius = sqrt(mu)"] {
        assert_eq!(claim(&e, &doc, label).status, CheckStatus::Pass, "{label}");
    }
    let runs = e.records().runs(&doc, 20).unwrap();
    assert_eq!(runs.len(), 3);
    assert!(runs.iter().all(|r| r.label.as_deref() == Some("notebook")));

    // The engine uses the kernel as the host: a query evaluates the notebook's own objects…
    let wq = e
        .query(&q(&w.id, "spectrum.density", serde_json::json!({})))
        .unwrap();
    match &wq.msg {
        theorize_schema::protocol::EngineMsg::Result(r) => {
            assert!(r.payload["histogram"].is_object(), "{}", r.payload)
        }
        m => panic!("{m:?}"),
    }
    // …moving the slider updates the kernel's value, and running the scratchpad runs its
    // cells in the notebook's namespace.
    let pid = e.param_by_name(&doc, "mu").unwrap().id.clone();
    e.set_param(
        &pid,
        serde_json::from_value(serde_json::json!(0.5)).unwrap(),
    )
    .unwrap();
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, RunStatus::Ok);
    assert_eq!(
        claim(&e, &doc, "radius = sqrt(mu)").status,
        CheckStatus::Pass
    );
    drop(e);
    writeln!(stdin, "print(float(mu), round(cyc.radius(), 4))\n#END").unwrap();
    let after = read_until("BATCH DONE");
    assert!(
        after[0].contains("0.5 0.7071"),
        "the kernel saw the slider and the re-run: {after:?}"
    );
    drop(stdin);
    let _ = child.wait();
}

/// Stopping a running cell: a KeyboardInterrupt in that cell (SIGINT on Unix, the named
/// event on Windows), and the host lives on for the next run.
#[test]
fn interrupt_stops_a_running_cell_and_the_host_survives() {
    let py = need_python!();
    let (tmp, mut e, doc) = setup(
        &py,
        "# Stop\n\n```python\nimport time, pathlib\npathlib.Path('started').write_text('1')\nfor _ in range(600):\n    time.sleep(0.1)\nslow = 1\n```\n\n```python\nquick = 2\n```\n",
    );
    let cells = cell_ids(&e, &doc);
    let started = tmp.path().join("started");
    let interrupter = e.interrupter();
    let d = doc.clone();
    // Interrupt once the cell says it is running (not while the host is still starting).
    let stopper = std::thread::spawn(move || {
        for _ in 0..1200 {
            if started.exists() {
                std::thread::sleep(std::time::Duration::from_millis(200));
                return interrupter.interrupt(&d);
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        false
    });
    let t0 = std::time::Instant::now();
    e.run_cells(&doc, &[cells[0].clone()], false).unwrap();
    let elapsed = t0.elapsed();
    assert!(stopper.join().unwrap(), "the interrupt was not delivered");
    assert!(
        elapsed < std::time::Duration::from_secs(40),
        "the cell ran to the end ({elapsed:?}): the interrupt did nothing"
    );
    let outs = outputs_of(&e, &doc, &cells[0]);
    assert!(
        outs.iter()
            .any(|o| matches!(o, CellOutput::Error { error } if error.name == "KeyboardInterrupt")),
        "expected a KeyboardInterrupt, got {outs:?}"
    );

    // The same host runs the next cell.
    let pid = e.host_info(&doc).map(|h| h.pid);
    e.run_cells(&doc, &[cells[1].clone()], false).unwrap();
    let outs = outputs_of(&e, &doc, &cells[1]);
    assert!(
        !outs.iter().any(|o| matches!(o, CellOutput::Error { .. })),
        "the host did not survive the interrupt: {outs:?}"
    );
    assert_eq!(
        e.host_info(&doc).map(|h| h.pid),
        pid,
        "the host was restarted"
    );
}

// ── importing Python definitions from another scratchpad ─────────────────────

const PY_LIB: &str = r#"# Fit

```th
k = param(2, 0, 5)
```

```python
import numpy as np
a = th.param("a", 0.5, 0, 1)
runs = globals().get("runs", 0) + 1
scale = 3.0
def g(x):
    return k * x + a
h = th.Function(lambda x: float(np.floor(x)) + float(a))
```

```python
def broken():
    return 1 / 0
oops = broken()
```
"#;

const PY_USER: &str = r#"# Use

```th
from lib/fit import g, h, scale, runs
check g(1) ~= 2.5 "g"
check h(1.5) ~= 1.5 "h, evaluated in Python"
check scale == 3 "scale"
check runs == 1 "ran once"
```

```python
y = g(2.0) + scale
```

```th
check y ~= 7.5 "python sees g"
```
"#;

fn status_of(e: &Engine, doc: &DocId, label: &str) -> CheckStatus {
    claim(e, doc, label).status
}

#[test]
fn python_definitions_import_into_native_and_python_cells() {
    let py = need_python!();
    let (tmp, mut e, doc) = setup(&py, PY_USER);
    std::fs::create_dir_all(tmp.path().join("lib")).unwrap();
    std::fs::write(tmp.path().join("lib/fit.md"), PY_LIB).unwrap();
    e.run_document(&doc).unwrap();
    for label in [
        "g",
        "h, evaluated in Python",
        "scale",
        "ran once",
        "python sees g",
    ] {
        assert_eq!(status_of(&e, &doc, label), CheckStatus::Pass, "{label}");
    }
    // `g` is this scratchpad's Python object now.
    let g = e.object_by_name(&doc, "g").unwrap();
    assert!(matches!(g.home, ObjectHome::Host(_)), "{:?}", g.home);

    // The slider the library's Python declared came along.
    let a = e.param_by_name(&doc, "a").unwrap();
    assert_eq!(a.from.as_deref(), Some("lib/fit"));
    // Moving it changes g without running the library's Python again.
    e.set_param(&a.id, ParamValue::Number(1.0)).unwrap();
    assert_eq!(status_of(&e, &doc, "g"), CheckStatus::Fail);
    assert_eq!(
        status_of(&e, &doc, "h, evaluated in Python"),
        CheckStatus::Fail
    );
    assert_eq!(status_of(&e, &doc, "ran once"), CheckStatus::Pass);
    assert_eq!(status_of(&e, &doc, "python sees g"), CheckStatus::Fail);
    // A native value the Python cell uses changed: it runs again.
    let k = e.param_by_name(&doc, "k").unwrap();
    e.set_param(&k.id, ParamValue::Number(3.0)).unwrap();
    assert_eq!(status_of(&e, &doc, "ran once"), CheckStatus::Fail);

    // A fresh host runs the import again.
    e.stop_host(&doc);
    e.run_document(&doc).unwrap();
    assert_eq!(status_of(&e, &doc, "scale"), CheckStatus::Pass);
    assert_eq!(status_of(&e, &doc, "python sees g"), CheckStatus::Fail);

    // A failing Python cell says where.
    let text = PY_USER.replace("import g, h, scale, runs", "import oops");
    std::fs::write(tmp.path().join("bad.md"), text).unwrap();
    let bad = e
        .open_document(&DocRef::Path {
            path: "bad.md".into(),
        })
        .unwrap();
    e.run_document(&bad).unwrap();
    let cells = cell_ids(&e, &bad);
    let msg = outputs_of(&e, &bad, &cells[0])
        .into_iter()
        .find_map(|o| match o {
            CellOutput::Error { error } => Some(error.message),
            _ => None,
        })
        .expect("an import error");
    assert!(
        msg.contains("In `lib/fit` (Python, line 2") && msg.contains("ZeroDivisionError"),
        "{msg}"
    );
}

#[test]
fn an_installed_librarys_python_runs_only_once_allowed() {
    let py = need_python!();
    let src = tempfile::tempdir().unwrap();
    std::fs::write(src.path().join("fit.md"), PY_LIB).unwrap();
    let user = "# Use\n\n```th\nfrom fitlib/fit import scale\ncheck scale == 3 \"scale\"\n```\n";
    let (_tmp, mut e, doc) = setup(&py, user);
    let libs = e
        .add_library(&src.path().display().to_string(), Some("fitlib"))
        .unwrap();
    let names = &libs.installed[0].scratchpads[0].names;
    for n in ["a", "g", "k", "runs", "scale"] {
        assert!(names.iter().any(|x| x == n), "{n} in {names:?}");
    }
    assert!(!names.iter().any(|x| x == "np"), "{names:?}");
    assert!(!libs.installed[0].python);

    e.run_document(&doc).unwrap();
    let cells = cell_ids(&e, &doc);
    let msg = format!("{:?}", outputs_of(&e, &doc, &cells[0]));
    assert!(msg.contains("isn't allowed to run Python"), "{msg}");
    assert!(e.host_info(&doc).is_none(), "no Python started");

    let libs = e.allow_library_python("fitlib", true).unwrap();
    assert!(libs.installed[0].python);
    assert_eq!(status_of(&e, &doc, "scale"), CheckStatus::Pass);
}
