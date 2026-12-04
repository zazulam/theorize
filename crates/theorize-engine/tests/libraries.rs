//! Libraries: installed from a source (here, local folders) and your own (`my/…`).

use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::DocId;
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus};

const BASE: &str = "# Base\n\n```th\nmu = param(0.3, -1, 1)\ng(x) = mu * x\n```\n";
const HOPF: &str = "# Hopf\n\n```th\nfrom base import g\nF(x, y) = (g(x) - y, x + g(y))\n```\n";
const USER: &str = "# Use\n\n```th\nfrom dyn/hopf import F\nJ = jacobian(F, (0, 0))\ncheck tr(J) ~= 2*mu \"trace\"\n```\n";

fn write(dir: &std::path::Path, files: &[(&str, &str)]) {
    for (p, t) in files {
        let abs = dir.join(p);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, t).unwrap();
    }
}

fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, tempfile::TempDir, Engine) {
    let src = tempfile::tempdir().unwrap();
    write(src.path(), &[("base.md", BASE), ("hopf.md", HOPF)]);
    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("t")).unwrap();
    write(tmp.path(), files);
    (tmp, src, Engine::open(ws).unwrap())
}

fn open(e: &mut Engine, path: &str) -> DocId {
    e.open_document(&DocRef::Path { path: path.into() })
        .unwrap()
}

/// Run a document; the first error message, if any.
fn run(e: &mut Engine, doc: &DocId) -> Option<String> {
    let run = e.run_document(doc).unwrap();
    e.records()
        .executions(&run.id)
        .unwrap()
        .into_iter()
        .filter(|x| x.status == ExecStatus::Error)
        .flat_map(|x| x.outputs)
        .find_map(|o| match o {
            CellOutput::Error { error } => Some(error.message),
            _ => None,
        })
}

fn trace(e: &Engine, doc: &DocId) -> CheckStatus {
    e.checks(doc)
        .into_iter()
        .find(|c| c.label == "trace")
        .expect("the trace claim")
        .status
}

#[test]
fn an_installed_library_is_imported_by_name_updated_and_removed() {
    let (tmp, src, mut e) = setup(&[("use.md", USER)]);
    let local = src.path().display().to_string();
    let libs = e.add_library(&local, Some("dyn")).unwrap();
    let lib = &libs.installed[0];
    assert_eq!(lib.name, "dyn");
    assert!(lib.downloaded);
    let pads: Vec<(&str, Vec<&str>)> = lib
        .scratchpads
        .iter()
        .map(|p| {
            (
                p.path.as_str(),
                p.names.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        pads,
        [("dyn/base", vec!["g", "mu"]), ("dyn/hopf", vec!["F", "g"])]
    );
    let toml = std::fs::read_to_string(tmp.path().join("theorize.toml")).unwrap();
    assert!(
        toml.contains("[[libraries]]") && toml.contains("name = \"dyn\""),
        "{toml}"
    );
    assert!(tmp.path().join("libraries.lock").exists());
    // Kept outside the scratchpads.
    assert!(tmp.path().join(".theorize/libraries/dyn/hopf.md").exists());
    assert!(!tmp.path().join("dyn").exists());

    let doc = open(&mut e, "use.md");
    assert_eq!(run(&mut e, &doc), None);
    assert_eq!(trace(&e, &doc), CheckStatus::Pass);
    let mu = e.param_by_name(&doc, "mu").unwrap();
    assert_eq!(mu.from.as_deref(), Some("dyn/hopf"));

    // The source changes; nothing happens until the library is updated.
    write(
        src.path(),
        &[("base.md", &BASE.replace("mu * x", "2 * mu * x"))],
    );
    assert_eq!(run(&mut e, &doc), None);
    assert_eq!(trace(&e, &doc), CheckStatus::Pass);
    e.update_libraries(Some("dyn"), false).unwrap();
    assert_eq!(
        trace(&e, &doc),
        CheckStatus::Fail,
        "updating re-ran the importer"
    );

    e.remove_library("dyn").unwrap();
    let toml = std::fs::read_to_string(tmp.path().join("theorize.toml")).unwrap();
    assert!(!toml.contains("[[libraries]]"), "{toml}");
    assert!(!tmp.path().join(".theorize/libraries/dyn").exists());
    let msg = run(&mut e, &doc).expect("an error once removed");
    assert!(msg.contains("no scratchpad `dyn/hopf.md`"), "{msg}");
}

#[test]
fn after_a_clone_libraries_download_at_their_locked_commit() {
    let (tmp, src, mut e) = setup(&[("use.md", USER)]);
    e.add_library(&src.path().display().to_string(), Some("dyn"))
        .unwrap();
    // A fresh clone has theorize.toml and libraries.lock but not .theorize/.
    std::fs::remove_dir_all(tmp.path().join(".theorize/libraries")).unwrap();
    let doc = open(&mut e, "use.md");
    let msg = run(&mut e, &doc).expect("not downloaded");
    assert!(msg.contains("isn't downloaded on this computer"), "{msg}");
    let libs = e.libraries().unwrap();
    assert!(!libs.installed[0].downloaded);
    e.update_libraries(None, true).unwrap();
    assert_eq!(trace(&e, &doc), CheckStatus::Pass);
}

#[test]
fn library_names_must_be_unambiguous() {
    let (_tmp, src, mut e) = setup(&[("dyn/notes.md", "# Notes\n")]);
    let local = src.path().display().to_string();
    let err = e.add_library(&local, Some("dyn")).unwrap_err().to_string();
    assert!(err.contains("has a folder `dyn`"), "{err}");
    let err = e.add_library(&local, Some("my")).unwrap_err().to_string();
    assert!(err.contains("your own library"), "{err}");
    e.add_library(&local, Some("dyn2")).unwrap();
    let err = e.add_library(&local, Some("dyn2")).unwrap_err().to_string();
    assert!(err.contains("already a library called `dyn2`"), "{err}");
    let empty = tempfile::tempdir().unwrap();
    let err = e
        .add_library(&empty.path().display().to_string(), Some("empty"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("no scratchpads"), "{err}");
}

/// The only test that sets `THEORIZE_LIBRARY` (tests in this file share the process).
#[test]
fn your_library_is_shared_by_every_workspace() {
    let mine = tempfile::tempdir().unwrap();
    let personal = mine.path().join("Theorize Library");
    // SAFETY: no other test in this binary reads or writes the environment.
    unsafe { std::env::set_var("THEORIZE_LIBRARY", &personal) };

    let tools = "# Tools\n\n```th\nsq(x) = x^2\n```\n";
    let (_a, _src, mut e) = setup(&[("tools.md", tools)]);
    let doc = open(&mut e, "tools.md");
    let libs = e.add_to_personal_library(&doc, false).unwrap();
    assert_eq!(libs.personal_path, personal.display().to_string());
    assert_eq!(libs.personal[0].path, "my/tools");
    assert_eq!(libs.personal[0].names, ["sq"]);
    assert!(
        personal.join("theorize.toml").exists(),
        "it opens as a workspace"
    );
    let again = e
        .add_to_personal_library(&doc, false)
        .unwrap_err()
        .to_string();
    assert!(again.contains("already has tools.md"), "{again}");
    e.add_to_personal_library(&doc, true).unwrap();

    // Another workspace imports it.
    let user = "# Use\n\n```th\nfrom my/tools import sq\ncheck sq(3) == 9 \"sq\"\n```\n";
    let (_b, _src2, mut other) = setup(&[("use.md", user)]);
    let d = open(&mut other, "use.md");
    assert_eq!(run(&mut other, &d), None);
    assert_eq!(other.checks(&d)[0].status, CheckStatus::Pass);

    // Its scratchpads import each other by their paths in it.
    write(
        &personal,
        &[(
            "more.md",
            "# More\n\n```th\nfrom tools import sq\nquad(x) = sq(sq(x))\n```\n",
        )],
    );
    let user2 = "# Use\n\n```th\nfrom my/more import quad\ncheck quad(2) == 16 \"quad\"\n```\n";
    let (_c, _src3, mut third) = setup(&[("use.md", user2)]);
    let d = open(&mut third, "use.md");
    assert_eq!(run(&mut third, &d), None);
    assert_eq!(third.checks(&d)[0].status, CheckStatus::Pass);

    // Edits saved to your library (from another window or editor) reach open
    // scratchpads that import them.
    assert!(
        !third.poll_library_changes().unwrap(),
        "the first look only records"
    );
    assert!(!third.poll_library_changes().unwrap());
    write(
        &personal,
        &[("tools.md", "# Tools\n\n```th\nsq(x) = x^2 + 1\n```\n")],
    );
    assert!(third.poll_library_changes().unwrap());
    assert_eq!(third.checks(&d)[0].status, CheckStatus::Fail, "re-ran");
    // Nothing imports this one: nothing runs.
    write(&personal, &[("notes.md", "# Notes\n")]);
    assert!(third.poll_library_changes().unwrap());
    assert_eq!(third.checks(&d)[0].status, CheckStatus::Fail);

    let missing = "```th\nfrom my/nope import x\n```\n";
    let (_d, _src4, mut fourth) = setup(&[("use.md", missing)]);
    let d = open(&mut fourth, "use.md");
    let msg = run(&mut fourth, &d).unwrap();
    assert!(
        msg.contains("Your library") && msg.contains("nope.md"),
        "{msg}"
    );
}
