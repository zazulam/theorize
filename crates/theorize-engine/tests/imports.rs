//! `from lib/dynamics import …`: native definitions from another scratchpad.

use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::DocId;
use theorize_schema::document::{TextEdit, TextRange};
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus, RunStatus};
use theorize_schema::session::ParamValue;

const LIB: &str = r#"# Dynamics

```th
mu = param(0.3, -1, 1)
F(x, y) = (mu*x - y - x*(x^2 + y^2), x + mu*y - y*(x^2 + y^2))
helper(x) = 2x
```

```th
double(x) = helper(x) + mu
check double(1) ~= 2.3 "library claim"
```

```python
import math
slow = math.pi
```
"#;

fn ws(files: &[(&str, &str)]) -> (tempfile::TempDir, Engine) {
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    for (p, t) in files {
        let abs = tmp.path().join(p);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, t).unwrap();
    }
    let e = Engine::open(ws).unwrap();
    (tmp, e)
}

fn open(e: &mut Engine, path: &str) -> DocId {
    e.open_document(&DocRef::Path { path: path.into() })
        .unwrap()
}

fn status(e: &Engine, doc: &DocId, label: &str) -> CheckStatus {
    e.checks(doc)
        .into_iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no claim {label}: {:?}", e.checks(doc)))
        .status
}

fn num(e: &Engine, doc: &DocId, name: &str) -> f64 {
    e.param_by_name(doc, name).unwrap().value.as_f64().unwrap()
}

/// The error message of the first failing cell of the document's last run.
fn error(e: &Engine, doc: &DocId) -> String {
    let run = e.last_run(doc).unwrap();
    for ex in e.records().executions(&run.id).unwrap() {
        if ex.status == ExecStatus::Error {
            for o in ex.outputs {
                if let CellOutput::Error { error } = o {
                    return error.message;
                }
            }
        }
    }
    panic!(
        "no error in the last run: {:?}",
        e.records().executions(&run.id).unwrap()
    )
}

fn replace(e: &mut Engine, doc: &DocId, old: &str, new: &str) {
    let text = e.document_text(doc).unwrap().to_owned();
    let at = text.find(old).unwrap();
    let hash = e.document(doc).unwrap().hash.clone();
    e.edit_document(
        doc,
        &[TextEdit {
            range: TextRange {
                start: at,
                end: at + old.len(),
            },
            text: new.into(),
        }],
        &hash,
    )
    .unwrap();
}

const USER: &str = r#"# Using it

```th
from lib/dynamics import F, double as dbl
J = jacobian(F, (0, 0))
check tr(J) ~= 2*mu "trace"
check dbl(1) ~= 2 + mu "double"
```
"#;

#[test]
fn imports_bring_definitions_and_their_sliders() {
    let (_t, mut e) = ws(&[("lib/dynamics.md", LIB), ("use.md", USER)]);
    let doc = open(&mut e, "use.md");
    let run = e.run_document(&doc).unwrap();
    assert_eq!(run.status, RunStatus::Ok);
    assert_eq!(status(&e, &doc, "trace"), CheckStatus::Pass);
    assert_eq!(status(&e, &doc, "double"), CheckStatus::Pass);
    // Only what was named comes in, under the names given; the library's claims stay there.
    assert!(e.object_by_name(&doc, "F").is_some());
    assert!(e.object_by_name(&doc, "dbl").is_some());
    assert!(e.object_by_name(&doc, "double").is_none());
    assert!(e.object_by_name(&doc, "helper").is_none());
    assert!(e.checks(&doc).iter().all(|c| c.label != "library claim"));
    // The slider comes along, marked with where it's from.
    let mu = e.param_by_name(&doc, "mu").unwrap();
    assert_eq!(mu.from.as_deref(), Some("lib/dynamics"));
    assert_eq!(mu.value, ParamValue::Number(0.3));

    // Moving the copy re-evaluates what was imported with the new value.
    e.set_param(&mu.id, ParamValue::Number(-0.5)).unwrap();
    assert_eq!(status(&e, &doc, "trace"), CheckStatus::Pass);
    assert_eq!(status(&e, &doc, "double"), CheckStatus::Pass);
    let (v, _) = e.value(&doc, "J").unwrap();
    assert!(format!("{v:?}").contains("-1"), "tr J = 2μ = -1: {v:?}");
}

#[test]
fn each_scratchpad_moves_its_own_copy() {
    let two = USER.replace("Using it", "Another");
    let (_t, mut e) = ws(&[("lib/dynamics.md", LIB), ("use.md", USER), ("two.md", &two)]);
    let lib = open(&mut e, "lib/dynamics.md");
    let a = open(&mut e, "use.md");
    let b = open(&mut e, "two.md");
    for d in [&lib, &a, &b] {
        e.run_document(d).unwrap();
    }
    let mu_a = e.param_by_name(&a, "mu").unwrap();
    e.set_param(&mu_a.id, ParamValue::Number(0.9)).unwrap();
    assert_eq!(num(&e, &a, "mu"), 0.9);
    assert_eq!(
        num(&e, &b, "mu"),
        0.3,
        "another importer keeps its own value"
    );
    assert_eq!(num(&e, &lib, "mu"), 0.3, "the library keeps its own value");
}

#[test]
fn library_edits_reach_importers_and_unmoved_sliders_follow_the_default() {
    let two = USER.replace("Using it", "Another");
    let (_t, mut e) = ws(&[("lib/dynamics.md", LIB), ("use.md", USER), ("two.md", &two)]);
    let lib = open(&mut e, "lib/dynamics.md");
    let a = open(&mut e, "use.md");
    let b = open(&mut e, "two.md");
    for d in [&lib, &a, &b] {
        e.run_document(d).unwrap();
    }
    let mu_b = e.param_by_name(&b, "mu").unwrap();
    e.set_param(&mu_b.id, ParamValue::Number(-0.2)).unwrap();

    // A new default in the library: the untouched copy follows, the moved one stays.
    replace(&mut e, &lib, "param(0.3, -1, 1)", "param(0.5, -1, 1)");
    assert_eq!(num(&e, &a, "mu"), 0.5);
    assert_eq!(num(&e, &b, "mu"), -0.2);
    assert_eq!(
        e.param_by_name(&b, "mu").unwrap().default,
        ParamValue::Number(0.5)
    );

    // A changed definition reaches the importers without running them by hand.
    replace(&mut e, &lib, "helper(x) + mu", "helper(x) + 2mu");
    assert_eq!(status(&e, &a, "double"), CheckStatus::Fail);
    assert_eq!(status(&e, &b, "double"), CheckStatus::Fail);
}

#[test]
fn import_errors_say_what_to_do() {
    let cyc_a = "```th\nfrom b import g\nf(x) = g(x)\n```\n";
    let cyc_b = "```th\nfrom a import f\ng(x) = x\n```\n";
    let cases: &[(&str, &str)] = &[
        ("from lib/nope import F", "no scratchpad `lib/nope.md`"),
        (
            "from lib/dynamics import G",
            "It defines: F, double, helper, mu",
        ),
        ("from lib/dynamics import slow", "defined by a Python cell"),
        (
            "from lib/dynamics import mu as m",
            "sliders keep their name",
        ),
        (
            "from a import f",
            "import each other in a circle: c → a → b → a",
        ),
    ];
    for (line, want) in cases {
        let text = format!("```th\n{line}\n```\n");
        let (_t, mut e) = ws(&[
            ("lib/dynamics.md", LIB),
            ("a.md", cyc_a),
            ("b.md", cyc_b),
            ("c.md", &text),
        ]);
        let doc = open(&mut e, "c.md");
        e.run_document(&doc).unwrap();
        let msg = error(&e, &doc);
        assert!(msg.contains(want), "{line}: {msg}");
    }

    // A name the importer defines itself clashes with an imported slider.
    let text = "```th\nmu = 1\n```\n\n```th\nfrom lib/dynamics import F\n```\n";
    let (_t, mut e) = ws(&[("lib/dynamics.md", LIB), ("c.md", text)]);
    let doc = open(&mut e, "c.md");
    e.run_document(&doc).unwrap();
    assert!(error(&e, &doc).contains("`mu`"), "{}", error(&e, &doc));
}

#[test]
fn imports_through_another_library_and_in_previews() {
    let mid = "```th\nfrom lib/dynamics import F\nfrom lib/dynamics import double\nquad(x) = 2 * double(x)\n```\n";
    let user = "```th\nfrom lib/mid import quad\ncheck quad(1) ~= 4.6 \"quad\"\n```\n";
    let (_t, mut e) = ws(&[
        ("lib/dynamics.md", LIB),
        ("lib/mid.md", mid),
        ("use.md", user),
    ]);
    let doc = open(&mut e, "use.md");
    e.run_document(&doc).unwrap();
    assert_eq!(status(&e, &doc, "quad"), CheckStatus::Pass);
    let mu = e
        .param_by_name(&doc, "mu")
        .expect("a slider two imports away comes along");
    assert_eq!(mu.from.as_deref(), Some("lib/mid"));

    // Previews of proposed text evaluate imports too.
    let text = e.document_text(&doc).unwrap().replace("4.6", "5");
    let p = e.preview(&doc, "use.md", &text);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(p.checks[0].status, CheckStatus::Fail);
}
