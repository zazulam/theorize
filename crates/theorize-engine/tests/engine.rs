//! End-to-end engine tests on a temporary workspace with native scratchpads.

use std::path::Path;
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::document::TextEdit;
use theorize_schema::protocol::{ClientMsg, DocRef, EngineMsg};
use theorize_schema::records::{CheckStatus, ExecStatus, RunStatus};
use theorize_schema::session::{ParamValue, Query, Region};
use theorize_schema::{DocId, QueryId};

const HOPF: &str = r#"# Hopf

```th
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
```

```th
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace"
check det(J) > 1
```

```th
G = S(4)
A = mat(1, 2; 3, 4)
check det(A) == -2 "det"
```
"#;

fn setup(text: &str) -> (tempfile::TempDir, Engine, DocId) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::write(tmp.path().join("hopf.md"), text).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let id = e
        .open_document(&DocRef::Path {
            path: "hopf.md".into(),
        })
        .unwrap();
    (tmp, e, id)
}

fn status(e: &Engine, doc: &DocId, label: &str) -> CheckStatus {
    e.checks(doc)
        .into_iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no claim {label}"))
        .status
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
        resolution: Some(vec![16, 16]),
        priority: Default::default(),
        progressive: false,
        coalesce_key: None,
    }
}

#[test]
fn run_params_and_reactivity() {
    let (_tmp, mut e, doc) = setup(HOPF);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, RunStatus::Ok);
    assert_eq!(status(&e, &doc, "trace"), CheckStatus::Pass);
    assert_eq!(status(&e, &doc, "det(J) > 1"), CheckStatus::Pass);
    assert_eq!(status(&e, &doc, "det"), CheckStatus::Pass);
    let j1 = e.object_by_name(&doc, "J").unwrap();
    let g1 = e.object_by_name(&doc, "G").unwrap();

    // Move mu: F and J re-run (new versions, same IDs); G's cell does not.
    let mu = e.param_by_name(&doc, "mu").unwrap();
    e.set_param(&mu.id, ParamValue::Number(-0.5)).unwrap();
    let j2 = e.object_by_name(&doc, "J").unwrap();
    assert_eq!(j2.id, j1.id);
    assert!(j2.version > j1.version);
    assert_eq!(e.object_by_name(&doc, "G").unwrap().version, g1.version);
    assert_eq!(status(&e, &doc, "trace"), CheckStatus::Pass);
    assert!(
        e.set_param(&mu.id, ParamValue::Number(5.0)).is_err(),
        "out of domain"
    );

    // The moved value survives a re-run of the declaring cell.
    e.run_document(&doc).unwrap();
    assert_eq!(
        e.param_by_name(&doc, "mu").unwrap().value,
        ParamValue::Number(-0.5)
    );
}

#[test]
fn edits_rerun_changed_cells_and_keep_claim_ids() {
    let (tmp, mut e, doc) = setup(HOPF);
    e.run_document(&doc).unwrap();
    let det_id = e
        .checks(&doc)
        .into_iter()
        .find(|c| c.label == "det")
        .unwrap()
        .id;
    let text = e.document_text(&doc).unwrap().to_owned();
    let at = text.find("mat(1, 2; 3, 4)").unwrap();
    let hash = e.document(&doc).unwrap().hash.clone();
    let edit = TextEdit {
        range: theorize_schema::document::TextRange {
            start: at,
            end: at + 15,
        },
        text: "mat(2, 0; 0, 1)".into(),
    };
    e.edit_document(&doc, std::slice::from_ref(&edit), &hash)
        .unwrap();
    let det = e
        .checks(&doc)
        .into_iter()
        .find(|c| c.label == "det")
        .unwrap();
    assert_eq!(det.status, CheckStatus::Fail, "reactive re-run after edit");
    assert_eq!(det.id, det_id, "same claim text keeps its ID");
    // A stale base hash is refused.
    assert!(e.edit_document(&doc, &[edit], &hash).is_err());
    e.save_document(&doc).unwrap();
    drop(e);

    // A new engine on the same workspace keeps claim IDs and history.
    let ws = Workspace::open(tmp.path()).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let doc2 = e
        .open_document(&DocRef::Path {
            path: "hopf.md".into(),
        })
        .unwrap();
    assert_eq!(doc2, doc);
    e.run_document(&doc).unwrap();
    let det = e
        .checks(&doc)
        .into_iter()
        .find(|c| c.label == "det")
        .unwrap();
    assert_eq!(det.id, det_id);
    assert_eq!(e.records().check_history(&det_id).unwrap().len(), 3);
}

#[test]
fn errors_skip_dependents_and_report_lines() {
    let (_tmp, mut e, doc) = setup(
        "```th\na = 1\nb = nope + 1\n```\n\n```th\nc = b * 2\n```\n\n```th\nd = a + 1\ncheck d == 2\n```\n",
    );
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, RunStatus::Error);
    let ex = e.records().executions(&run.id).unwrap();
    assert_eq!(
        ex.iter().map(|x| x.status).collect::<Vec<_>>(),
        [ExecStatus::Error, ExecStatus::Skipped, ExecStatus::Ok]
    );
    let theorize_schema::records::CellOutput::Error { error } = ex[0].outputs.last().unwrap()
    else {
        panic!()
    };
    assert_eq!(error.line, Some(2));
    assert!(error.message.contains("nope"));
    // `a` was defined before the error and stays available.
    assert_eq!(e.checks(&doc)[0].status, CheckStatus::Pass);
}

#[test]
fn duplicate_definitions_and_cycles_are_diagnostics() {
    let (_tmp, mut e, doc) =
        setup("```th\na = 1\n```\n\n```th\na = 2\n```\n\n```th\nx = y\n```\n\n```th\ny = x\n```\n");
    let d = e.diagnostics(&doc);
    assert!(
        d.iter().any(|d| d.message.contains("already defined")),
        "{d:?}"
    );
    assert!(d.iter().any(|d| d.message.contains("cycle")), "{d:?}");
    let _ = e.run_document(&doc).unwrap();
}

#[test]
fn queries_answer_natively_and_cache() {
    let (_tmp, mut e, doc) = setup(HOPF);
    e.run_document(&doc).unwrap();
    let f = e.object_by_name(&doc, "F").unwrap();
    assert!(f.queries.contains(&"analysis.fixedPoints".to_string()));

    let out = e
        .query(&q(&f.id, "sample.grid2d", serde_json::json!({})))
        .unwrap();
    let EngineMsg::Result(r) = &out.msg else {
        panic!("{:?}", out.msg)
    };
    assert_eq!(r.buffers[0].shape, vec![16, 16, 2]);
    assert_eq!(out.frames[0].len(), 16 * 16 * 2 * 8);
    let again = e
        .query(&q(&f.id, "sample.grid2d", serde_json::json!({})))
        .unwrap();
    let EngineMsg::Result(r2) = &again.msg else {
        panic!()
    };
    assert_eq!(r2.cache, theorize_schema::session::CacheStatus::Hit);

    let out = e
        .query(&q(&f.id, "analysis.fixedPoints", serde_json::json!({})))
        .unwrap();
    let EngineMsg::Result(r) = out.msg else {
        panic!()
    };
    let items = r.payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);

    let out = e
        .query(&q(&f.id, "analysis.limitCycles", serde_json::json!({})))
        .unwrap();
    let EngineMsg::Result(r) = out.msg else {
        panic!()
    };
    let s = r.payload["items"][0]["s"].as_f64().unwrap();
    assert!((s - 0.3_f64.sqrt()).abs() < 1e-3, "radius {s}");

    let g = e.object_by_name(&doc, "G").unwrap();
    let out = e
        .query(&q(&g.id, "structure.subgroups", serde_json::json!({})))
        .unwrap();
    let EngineMsg::Result(r) = out.msg else {
        panic!()
    };
    assert_eq!(
        r.payload["lattice"]["subgroups"].as_array().unwrap().len(),
        30
    );

    // A query at an old version is cancelled, not answered with stale data.
    let mut old = q(&f.id, "sample.grid2d", serde_json::json!({}));
    old.at_version = f.version + 100;
    let EngineMsg::Result(r) = e.query(&old).unwrap().msg else {
        panic!()
    };
    assert_eq!(r.status, theorize_schema::session::ResultStatus::Cancelled);
}

#[test]
fn handle_speaks_the_protocol() {
    let (_tmp, mut e, _doc) = setup(HOPF);
    let out = e
        .handle(ClientMsg::Hello {
            protocol: 1,
            client: "test".into(),
            token: None,
        })
        .unwrap();
    assert!(matches!(out.msg, EngineMsg::Welcome { .. }));
    assert!(
        e.handle(ClientMsg::Hello {
            protocol: 99,
            client: "test".into(),
            token: None
        })
        .is_err()
    );
    let out = e.handle(ClientMsg::DocList {}).unwrap();
    let EngineMsg::DocList { docs } = out.msg else {
        panic!()
    };
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].title, "Hopf");
}

#[test]
fn ids_are_written_on_open() {
    let (tmp, _e, _doc) = setup(HOPF);
    let text = std::fs::read_to_string(Path::new(tmp.path()).join("hopf.md")).unwrap();
    assert!(text.starts_with("---\nid: doc_"));
    assert_eq!(text.matches("```th {#c_").count(), 3);
}

#[test]
fn typing_above_the_front_matter_keeps_the_document_id() {
    let (tmp, mut e, doc) = setup(HOPF);
    let hash = e.document(&doc).unwrap().hash.clone();
    let edit = TextEdit {
        range: theorize_schema::document::TextRange { start: 0, end: 0 },
        text: "oops\n".into(),
    };
    e.edit_document(&doc, &[edit], &hash).unwrap();
    assert_eq!(e.document(&doc).unwrap().id, doc);
    e.save_document(&doc).unwrap();
    drop(e);
    // After a restart the file still opens as the same document.
    let ws = Workspace::open(tmp.path()).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let again = e
        .open_document(&DocRef::Path {
            path: "hopf.md".into(),
        })
        .unwrap();
    assert_eq!(again, doc);
    assert!(e.open_document(&DocRef::Id(doc.clone())).is_ok());
}

#[test]
fn queries_for_the_app_views() {
    let text = "# Q\n\n```th\nA = mat(1, 2, 3; 4, 5, 6)\nh(x, y) = x^2 + y^2\nm(x) := 3.5*x*(1 - x)\nF(x, y) = (-y, x)\ng(z) = z^2\n```\n";
    let (_tmp, mut e, doc) = setup(text);
    e.run_document(&doc).unwrap();
    let oid = |e: &Engine, n: &str| e.object_by_name(&doc, n).unwrap().id;
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    let floats = |b: &[u8]| -> Vec<f64> {
        b.chunks(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
            .collect()
    };

    // Matrix entries, row-major.
    let a = oid(&e, "A");
    let out = e
        .query(&q(&a, "structure.entries", serde_json::json!({})))
        .unwrap();
    assert_eq!(payload(&out)["rows"], 2);
    assert_eq!(floats(&out.frames[0]), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

    // Several contour levels in one query.
    let h = oid(&e, "h");
    let out = e
        .query(&q(
            &h,
            "contour",
            serde_json::json!({ "levels": [0.5, 1.0, 2.0] }),
        ))
        .unwrap();
    let sets = payload(&out);
    assert_eq!(sets.as_array().unwrap().len(), 3);
    assert!(!sets[1]["curves"].as_array().unwrap().is_empty());

    // Values at points (fields give 2 per point; complex functions re, im).
    let f = oid(&e, "F");
    let out = e
        .query(&q(
            &f,
            "sample.points",
            serde_json::json!({ "points": [[1, 0], [0, 2]] }),
        ))
        .unwrap();
    assert_eq!(floats(&out.frames[0]), vec![-0.0, 1.0, -2.0, 0.0]);
    let g = oid(&e, "g");
    let out = e
        .query(&q(
            &g,
            "sample.points",
            serde_json::json!({ "points": [[0, 1]] }),
        ))
        .unwrap();
    assert_eq!(floats(&out.frames[0]), vec![-1.0, 0.0]);

    // 1-D maps sample like functions; complex functions bring their GLSL library.
    let m = oid(&e, "m");
    let mut qm = q(&m, "sample.grid1d", serde_json::json!({}));
    qm.region = Some(Region {
        lo: vec![0.0],
        hi: vec![1.0],
    });
    qm.resolution = Some(vec![3]);
    let out = e.query(&qm).unwrap();
    assert_eq!(floats(&out.frames[1]), vec![0.0, 0.875, 0.0]);
    let out = e
        .query(&q(&g, "expr.compile", serde_json::json!({})))
        .unwrap();
    assert!(payload(&out)["lib"].as_str().unwrap().contains("vec2"));
}

#[test]
fn random_matrices_spectra_and_projections() {
    let text = "# RMT\n\n```th\nX = randn(1500, 300, 1)\nH = goe(400, 2)\nC = cov(X)\ncheck order(S(3)) == 6\n```\n";
    let (_tmp, mut e, doc) = setup(text);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, theorize_schema::records::RunStatus::Ok);
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    // A data matrix: Marchenko–Pastur fits its covariance spectrum (the P5 exit check).
    let x = e.object_by_name(&doc, "X").unwrap();
    assert_eq!(x.views[0], "projection");
    let out = e
        .query(&q(&x.id, "spectrum.density", serde_json::json!({})))
        .unwrap();
    let p = payload(&out);
    assert_eq!(p["of"], "covariance");
    assert_eq!(p["fit"]["law"], "marchenko-pastur");
    assert!(
        p["fit"]["ks"].as_f64().unwrap() < 0.03,
        "{}",
        p["fit"]["ks"]
    );
    assert!((p["fit"]["params"]["ratio"].as_f64().unwrap() - 0.2).abs() < 1e-12);
    // A symmetric random matrix: semicircle.
    let h = e.object_by_name(&doc, "H").unwrap();
    let out = e
        .query(&q(
            &h.id,
            "spectrum.density",
            serde_json::json!({ "bins": 30 }),
        ))
        .unwrap();
    let p = payload(&out);
    assert_eq!(p["fit"]["law"], "semicircle");
    assert!(
        p["fit"]["ks"].as_f64().unwrap() < 0.04,
        "{}",
        p["fit"]["ks"]
    );
    assert_eq!(p["histogram"]["counts"].as_array().unwrap().len(), 30);
    // PCA of the data: coordinates for every row, explained variance in order.
    let out = e
        .query(&q(&x.id, "project.pca", serde_json::json!({ "k": 3 })))
        .unwrap();
    let p = payload(&out);
    assert_eq!(out.frames[0].len(), 1500 * 3 * 8);
    let ex: Vec<f64> = p["explained"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(ex[0] >= ex[1] && ex[1] >= ex[2] && ex[0] < 0.02, "{ex:?}");
    // cov(X) is the 300 × 300 covariance, square and symmetric.
    let c = e.object_by_name(&doc, "C").unwrap();
    assert_eq!(c.ty.params["n"], 300);
}

#[test]
fn character_tables_of_native_groups() {
    let text = "# Characters\n\n```th\nG = S(4)\nA = A(5)\nZ6 = Z(6)\n```\n";
    let (_tmp, mut e, doc) = setup(text);
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, theorize_schema::records::RunStatus::Ok);
    let payload = |o: &theorize_engine::Outgoing| match &o.msg {
        EngineMsg::Result(r) => r.payload.clone(),
        m => panic!("{m:?}"),
    };
    let table = |e: &mut theorize_engine::Engine, name: &str| {
        let o = e.object_by_name(&doc, name).unwrap();
        assert!(o.views.contains(&"character-table".to_string()), "{o:?}");
        payload(
            &e.query(&q(&o.id, "structure.characters", serde_json::json!({})))
                .unwrap(),
        )
    };
    let rows = |t: &serde_json::Value| -> Vec<Vec<String>> {
        t["characters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                c["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["text"].as_str().unwrap().to_owned())
                    .collect()
            })
            .collect()
    };
    // The P6 exit check: S₄'s table, exactly (classes e, (12)(34), (12), (123), (1234)).
    let t = table(&mut e, "G");
    assert_eq!(t["exact"], true);
    let sizes: Vec<u64> = t["classes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["size"].as_u64().unwrap())
        .collect();
    assert_eq!(sizes, vec![1, 3, 6, 8, 6]);
    assert_eq!(
        rows(&t),
        [
            ["1", "1", "1", "1", "1"],
            ["1", "1", "-1", "1", "-1"],
            ["2", "2", "0", "-1", "0"],
            ["3", "-1", "1", "0", "-1"],
            ["3", "-1", "-1", "0", "1"],
        ]
        .iter()
        .map(|r| r.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .collect::<Vec<_>>()
    );
    // A₅: the golden ratio.
    let t = table(&mut e, "A");
    assert!(rows(&t).concat().contains(&"(1 + √5)/2".to_string()));
    // Z₆: complex characters (indicator 0), sixth roots of unity.
    let t = table(&mut e, "Z6");
    assert_eq!(t["characters"].as_array().unwrap().len(), 6);
    assert!(
        rows(&t).concat().contains(&"1/2 + √3/2·i".to_string()),
        "{:?}",
        rows(&t)
    );
}

const HOPF_NATIVE: &str = "# Hopf\n\nFor $mu > 0$ a limit cycle of radius $sqrt(mu)$ appears.\n\n```th {#c_01M8P7HISTORY0000000000001}\nmu = param(0.3, -1, 1)\nF(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))\ncheck tr(jacobian(F, (0, 0))) ~= 0.6 \"trace is 0.6\"\n```\n\n::: view {#v_01M8P7HISTORY0000000000002 of=\"F\" kind=\"phase\" height=360}\ntrajectories: [[0.1, 0]]\n:::\n\nThe end.\n";

#[test]
fn run_history_figures_and_html_export() {
    let (_tmp, mut e, doc) = setup(HOPF_NATIVE);
    let r1 = e.run_document(&doc).unwrap();
    assert_eq!((r1.passed, r1.failed), (Some(1), Some(0)));
    // Edit the code, and move μ: the claim fails, and the second run differs from the first.
    let text = e.document_text(&doc).unwrap().to_owned();
    let at = text.find("(0, 0)))").unwrap();
    let hash = e.document(&doc).unwrap().hash.clone();
    e.edit_document_with(
        &doc,
        &[theorize_schema::document::TextEdit {
            range: theorize_schema::document::TextRange {
                start: at,
                end: at + 6,
            },
            text: "(0.0, 0.0)".into(),
        }],
        &hash,
        theorize_schema::protocol::Autorun::None,
    )
    .unwrap();
    let pid = e.param_by_name(&doc, "mu").unwrap().id.clone();
    e.set_param(
        &pid,
        serde_json::from_value(serde_json::json!(0.4)).unwrap(),
    )
    .unwrap();
    let r2 = e.run_document(&doc).unwrap();
    assert_eq!((r2.passed, r2.failed), (Some(0), Some(1)));
    let d = e.compare_runs(&r1.id, &r2.id).unwrap();
    assert_eq!(d["code"][0]["change"], "changed", "{d}");
    let diff: Vec<String> = d["code"][0]["diff"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{}{}",
                l["op"].as_str().unwrap(),
                l["text"].as_str().unwrap_or("")
            )
        })
        .collect();
    assert!(
        diff.iter()
            .any(|l| l.starts_with('-') && l.contains("(0, 0)")),
        "{diff:?}"
    );
    assert!(
        diff.iter()
            .any(|l| l.starts_with('+') && l.contains("(0.0, 0.0)")),
        "{diff:?}"
    );
    let mu = d["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "mu")
        .unwrap();
    assert_eq!(
        (mu["a"].clone(), mu["b"].clone()),
        (serde_json::json!(0.3), serde_json::json!(0.4))
    );
    let claim = &d["claims"][0];
    assert_eq!(
        (claim["a"]["status"].as_str(), claim["b"]["status"].as_str()),
        (Some("pass"), Some("fail"))
    );
    // The first run reopens as it was.
    let m = e.run_manifest(&r1.id).unwrap().unwrap();
    assert!(m["text"].as_str().unwrap().contains("(0, 0)))"));
    // Label, star, and restore its code (one edit; nothing re-runs).
    let r = e.label_run(&r1.id, Some("before".into()), true).unwrap();
    assert_eq!((r.label.as_deref(), r.pinned), (Some("before"), true));
    e.restore_run(&doc, &r1.id).unwrap();
    assert!(e.document_text(&doc).unwrap().contains("(0, 0)))"));

    // Freeze the phase plane as a figure (drawn headlessly), below its view.
    let (fig, snap) = e
        .freeze_figure(
            &doc,
            Some("v_01M8P7HISTORY0000000000002"),
            "F",
            "phase",
            serde_json::json!({}),
            None,
            "The limit cycle at μ = 0.3.",
            None,
        )
        .unwrap();
    let t = e.document_text(&doc).unwrap();
    let block = format!(
        "::: figure {{#{fig} from=\"v_01M8P7HISTORY0000000000002\" snap=\"{snap}\"}}\nThe limit cycle at μ = 0.3.\n:::"
    );
    assert!(t.contains(&block), "{t}");
    assert!(
        t.find(&block).unwrap() > t.find("::: view").unwrap()
            && t.find(&block).unwrap() < t.find("The end.").unwrap()
    );
    let blocks = &e.document(&doc).unwrap().blocks;
    assert!(blocks.iter().any(|b| matches!(b, theorize_schema::document::Block::Figure(f) if f.snapshot.as_ref().map(|s| s.as_str()) == Some(snap.as_str()))));
    assert_eq!(
        e.records().snapshot(snap.as_str()).unwrap().unwrap()["run"],
        serde_json::json!(r2.id)
    );

    // Export: one self-contained file with typeset maths, the view and the figure as images.
    let html = e
        .export_html(
            &doc,
            &theorize_engine::export::ExportOptions {
                code: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(html.contains("<h1>Hopf</h1>"));
    assert!(
        html.contains(r#"data-tex="\sqrt{\mu}""#) || html.contains("data-tex=\"\\sqrt"),
        "maths placeholders"
    );
    assert_eq!(
        html.matches("data:image/png;base64,").count(),
        2,
        "the live view and the figure"
    );
    assert!(
        html.contains("katex.render") && html.contains("data:font/woff2;base64,"),
        "KaTeX bundled"
    );
    assert!(html.contains("trace is 0.6"));
    assert!(!html.contains("src=\"http"), "no external resources");
    let path = e.export_to(&doc, None, &Default::default()).unwrap();
    assert!(
        path.starts_with("export/") && path.ends_with(".html"),
        "{path}"
    );
}

#[test]
fn lesson_exercises_wait_then_check_the_answer() {
    use theorize_schema::protocol::ExerciseStatus;
    let text = "# L\n\n::: exercise {#sum title=\"Add\"}\nCompute $2 + 3$ as `s`.\n:::\n\n```th {answer=sum}\ns = ???\n```\n\n```th {check=sum hide=code}\ncheck s == 5 \"s is 2 + 3\"\n```\n\n::: hint\nCount.\n:::\n\n::: solution\n```th\ns = 5\n```\n:::\n";
    let (_tmp, mut e, doc) = setup(text);
    assert!(e.diagnostics(&doc).is_empty(), "{:?}", e.diagnostics(&doc));
    let run = e.run_document(&doc).unwrap();
    assert_eq!(
        run.status,
        RunStatus::Ok,
        "an unanswered exercise isn't an error"
    );
    let ex = e.records().executions(&run.id).unwrap();
    assert!(ex.iter().all(|x| x.status == ExecStatus::Skipped));
    assert_eq!(e.exercise_progress(&doc)[0].status, ExerciseStatus::Todo);

    let answer = |e: &mut Engine, v: &str| {
        let text = e.document_text(&doc).unwrap().to_owned();
        let at = text.find("s = ").unwrap();
        let end = at + text[at..].find('\n').unwrap();
        let hash = e.document(&doc).unwrap().hash.clone();
        let edit = TextEdit {
            range: theorize_schema::document::TextRange { start: at, end },
            text: format!("s = {v}"),
        };
        e.edit_document(&doc, &[edit], &hash).unwrap();
    };
    answer(&mut e, "6");
    assert_eq!(e.exercise_progress(&doc)[0].status, ExerciseStatus::Wrong);
    answer(&mut e, "2 + 3");
    assert_eq!(e.exercise_progress(&doc)[0].status, ExerciseStatus::Done);

    let (solved, problems) = theorize_engine::engine::lessons::solved_text("l.md", text);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(
        solved.contains("```th {answer=sum}\ns = 5\n```"),
        "{solved}"
    );
}

#[test]
fn vectors_act_with_matrices_and_index_from_one() {
    let text = "# V\n\n```th\nA = mat(2, 1; 1, 3)\nv = (3, 4)\nw = (1, -2)\ncheck A * v == (10, 15) \"matvec\"\ncheck (v + w)/2 == (2, 1) \"halve\"\ncheck dot(v, w) == -5 \"dot\"\ncheck cross((1, 0, 0), (0, 1, 0)) == (0, 0, 1) \"cross\"\ncheck v[2] == 4 \"index\"\ncheck A[1, 2] == 1 \"entry\"\ncheck (1 2 3)(1 2) == (1 3) \"perm equality\"\nP(x, y) = x^2 * y\nPx = d(P, x)\ncheck Px(1, 3) ~= 6 \"partial derivative\"\n```\n";
    let (_tmp, mut e, doc) = setup(text);
    e.run_document(&doc).unwrap();
    for l in [
        "matvec",
        "halve",
        "dot",
        "cross",
        "index",
        "entry",
        "perm equality",
        "partial derivative",
    ] {
        assert_eq!(status(&e, &doc, l), CheckStatus::Pass, "{l}");
    }
}

#[test]
fn group_elements_are_values_and_underscore_names_are_private() {
    let text = "# G\n\n```th\nG = D(4)\nx = elem(G, r*s)\ny = elem(G, s*r^3)\ncheck x == y \"rs = sr^3\"\ncheck order(G, e) == 1 \"identity\"\n```\n\n```th\n_t = 1\n```\n\n```th\n_t = 2\n```\n";
    let (_tmp, mut e, doc) = setup(text);
    assert!(e.diagnostics(&doc).is_empty(), "{:?}", e.diagnostics(&doc));
    e.run_document(&doc).unwrap();
    assert_eq!(status(&e, &doc, "rs = sr^3"), CheckStatus::Pass);
    assert_eq!(status(&e, &doc, "identity"), CheckStatus::Pass);
}

#[test]
fn quizzes_are_checked_before_writing_and_scored_on_submit() {
    let lesson = "# L\n\nSome lesson.\n";
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::create_dir_all(tmp.path().join("courses/c")).unwrap();
    std::fs::write(
        tmp.path().join("courses/c/course.toml"),
        "title = \"C\"\nlessons = [\"01-l.md\"]\n",
    )
    .unwrap();
    std::fs::write(tmp.path().join("courses/c/01-l.md"), lesson).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let quiz = |ans: &str| {
        format!(
            "# Quiz: L\n\n::: exercise {{#q1 title=\"Add\"}}\nStore 2 + 3 as `q1`.\n:::\n\n```th {{answer=q1}}\nq1 = ???\n```\n\n```th {{check=q1 hide=code}}\ncheck q1 == 5 \"the sum\"\n```\n\n::: solution\n```th\nq1 = {ans}\n```\n:::\n\n::: exercise {{#q2}}\nTrue or false: 1 > 2. Store \"t\" or \"f\" as `q2`.\n:::\n\n```th {{answer=q2}}\nq2 = ???\n```\n\n```th {{check=q2 hide=code}}\ncheck q2 == \"f\" \"1 > 2 is false\"\n```\n\n::: solution\n```th\nq2 = \"f\"\n```\n:::\n"
        )
    };
    let l = "courses/c/01-l.md";
    let bad = e.write_quiz(l, &quiz("6"), None).unwrap();
    let problems = bad.expect_err("a wrong solution is refused");
    assert!(problems.iter().any(|p| p.contains("q1")), "{problems:?}");
    assert!(!tmp.path().join("quizzes").exists());
    let path = e
        .write_quiz(l, &quiz("5"), None)
        .unwrap()
        .expect("accepted");
    assert_eq!(path, "quizzes/c/01-l-1.md");
    assert!(
        std::fs::read_dir(tmp.path().join(".theorize/tmp"))
            .unwrap()
            .next()
            .is_none()
    );

    let doc = e
        .open_document(&DocRef::Path { path: path.clone() })
        .unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    let at = text.find("q1 = ???").unwrap();
    let hash = e.document(&doc).unwrap().hash.clone();
    let edit = TextEdit {
        range: theorize_schema::document::TextRange {
            start: at,
            end: at + 8,
        },
        text: "q1 = 2 + 3".into(),
    };
    e.edit_document(&doc, &[edit], &hash).unwrap();
    let a = e.submit_quiz(&doc).unwrap();
    assert_eq!((a.score, a.total), (1, 2));
    assert_eq!(a.questions[0].answer, "q1 = 2 + 3");
    let q = e.quizzes_of(l);
    assert_eq!((q.len(), q[0].best, q[0].attempts), (1, Some(1), 1));
    let lessons = e.lessons().unwrap();
    assert_eq!(lessons[0].lessons[0].quizzes.len(), 1);
    assert!(
        theorize_engine::engine::quiz::skill("quiz", Some(l))
            .unwrap()
            .contains(l)
    );
}

#[test]
fn infinity_is_not_approximately_finite() {
    let (_tmp, mut e, doc) = setup(
        "# I\n\n```th\ncheck exp(1000) ~= 0.5 \"overflow\"\ncheck 2 ~= 2.0000000001 \"close\"\n```\n",
    );
    e.run_document(&doc).unwrap();
    assert_eq!(status(&e, &doc, "overflow"), CheckStatus::Fail);
    assert_eq!(status(&e, &doc, "close"), CheckStatus::Pass);
}

#[test]
fn quiz_validation_catches_weak_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    std::fs::create_dir_all(tmp.path().join("courses/c")).unwrap();
    std::fs::write(tmp.path().join("courses/c/01-l.md"), "# L\n").unwrap();
    let mut e = Engine::open(ws).unwrap();
    let quiz = |check: &str, hide: &str| {
        format!(
            "# Q\n\n::: exercise {{#q1}}\nStore 5 as `q1`.\n:::\n\n```th {{answer=q1}}\nq1 = ???\n```\n\n```th {{check=q1{hide}}}\n{check}\n```\n\n::: solution\n```th\nq1 = 5\n```\n:::\n"
        )
    };
    let problems = |e: &mut Engine, t: String| {
        e.write_quiz("courses/c/01-l.md", &t, None)
            .unwrap()
            .expect_err("refused")
    };
    let p = problems(&mut e, quiz("check 7 == 7 \"q1\"", " hide=code"));
    assert!(p.iter().any(|m| m.contains("never reads")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("wrong answer")), "{p:?}");
    let p = problems(&mut e, quiz("check q1 == 5", " hide=code"));
    assert!(p.iter().any(|m| m.contains("label")), "{p:?}");
    let p = problems(&mut e, quiz("check q1 == 5 \"q1\"", ""));
    assert!(p.iter().any(|m| m.contains("hide=code")), "{p:?}");
    assert!(
        e.write_quiz(
            "courses/c/01-l.md",
            &quiz("check q1 == 5 \"q1\"", " hide=code"),
            None
        )
        .unwrap()
        .is_ok()
    );
}

#[test]
fn new_documents_get_one_front_matter() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let doc = e.create_document("scratch/idea.md", None).unwrap();
    let text = e.document_text(&doc).unwrap().to_owned();
    let hash = e.document(&doc).unwrap().hash.clone();
    let edit = TextEdit {
        range: theorize_schema::document::TextRange {
            start: text.len(),
            end: text.len(),
        },
        text: "Words.\n\n```th\na = 1\ncheck a == 1 \"one\"\n```\n".into(),
    };
    e.edit_document(&doc, &[edit], &hash).unwrap();
    let after = std::fs::read_to_string(tmp.path().join("scratch/idea.md")).unwrap_or_default();
    let mem = e.document_text(&doc).unwrap().to_owned();
    assert_eq!(
        mem.matches("\n---\n").count() + usize::from(mem.starts_with("---\n")),
        2,
        "{mem}"
    );
    assert!(
        after.is_empty() || after.matches("id: doc_").count() == 1,
        "{after}"
    );
}

/// Ink blocks: parsed from the document, strokes saved beside it, drawn in exports.
#[test]
fn ink_blocks_save_and_export() {
    use theorize_schema::document::{Block, Ink, InkStroke};
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("ink")).unwrap();
    std::fs::write(
        tmp.path().join("notes.md"),
        "# Notes\n\n::: ink {#ink_01JINKTEST000000000000000 height=240}\nThe chain rule\n:::\n",
    )
    .unwrap();
    let mut e = Engine::open(ws).unwrap();
    let doc = e
        .open_document(&DocRef::Path {
            path: "notes.md".into(),
        })
        .unwrap();
    let block = e
        .document(&doc)
        .unwrap()
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Ink(k) => Some(k.clone()),
            _ => None,
        })
        .expect("an ink block");
    assert_eq!(block.height, 240);
    assert_eq!(block.caption, "The chain rule");
    assert!(e.ink(&block.id).unwrap().strokes.is_empty());

    let ink = Ink {
        v: 1,
        strokes: vec![InkStroke {
            color: "#1f2937".into(),
            width: 3.0,
            points: vec![[100.0, 100.0, 0.4], [180.0, 120.0, 0.8]],
        }],
        reviewed: None,
    };
    e.save_ink(&block.id, &ink).unwrap();
    assert!(
        tmp.path()
            .join("ink/ink_01JINKTEST000000000000000.json")
            .exists()
    );
    assert_eq!(e.ink(&block.id).unwrap(), ink);

    let bad = Ink {
        v: 1,
        strokes: vec![InkStroke {
            color: "red".into(),
            width: 1.0,
            points: vec![],
        }],
        reviewed: None,
    };
    assert!(e.save_ink(&block.id, &bad).is_err());

    let out = e.export_html(&doc, &Default::default()).unwrap();
    assert!(
        out.contains(r#"<figure class="ink"><svg"#) && out.contains("#1f2937"),
        "{out}"
    );
    assert!(out.contains("The chain rule"));
}
