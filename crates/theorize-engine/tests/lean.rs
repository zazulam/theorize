//! The Lean add-on's L0: adding and removing the add-on, Lean companions for papers
//! (a folder, or GitHub through a fake fetcher), their declarations, links from
//! statements (by hand, by `paper:` tags and by a Markdown table) and the formalized
//! status. Everything here is synthetic; nothing touches the network.

use std::io::Write;
use std::path::Path;
use theorize_engine::engine::lean::Fetch;
use theorize_engine::workspace::Workspace;
use theorize_engine::{Engine, Error, Result};
use theorize_schema::addons::AddonState;
use theorize_schema::papers::{PaperInfo, Statement, StatementStatus};

const PDF: &[u8] = b"%PDF-1.4\n% a stand-in for a paper\n%%EOF\n";

const MAIN: &str = "\
import Boxes.Basic

namespace Boxes

/-- Every box holds a small thing.
paper: lemma-1.2 -/
theorem holds_small (b : Box) : ∃ t, fits t b := by
  sorry

-- paper: Definition 1.1
@[simp] def small (t : Thing) : Prop := t.size ≤ 1

theorem unlinked : True := trivial

end Boxes
";

const BASIC: &str = "\
namespace Boxes
structure Thing where
  size : Nat
structure Box where
  room : Nat
def fits (t : Thing) (b : Box) : Prop := t.size ≤ b.room
end Boxes
";

const README: &str = "\
# A formalization

| Statement | Lean |
|---|---|
| Theorem 2 | `Boxes.unlinked` |
";

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (p, text) in files {
        let path = dir.join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

struct Setup {
    tmp: tempfile::TempDir,
    e: Engine,
    addons: std::path::PathBuf,
}

/// A workspace with one paper (`small-things`) whose map has three statements, and an
/// add-ons folder of its own.
fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    let ws = Workspace::init(&root, Some("t")).unwrap();
    let mut e = Engine::open(ws).unwrap();
    let addons = tmp.path().join("appdata/addons");
    e.set_addons_dir(&addons);
    let pdf = tmp.path().join("small-things.pdf");
    std::fs::write(&pdf, PDF).unwrap();
    let never = |_: &str| -> Result<Vec<u8>> { panic!("no download") };
    let slug = e.add_paper_with(pdf.to_str().unwrap(), &never).unwrap();
    assert_eq!(slug, "small-things");
    for (name, number) in [("Definition", "1.1"), ("Lemma", "1.2"), ("Theorem", "2")] {
        let st = Statement {
            kind: if name == "Definition" {
                "def".into()
            } else {
                name.to_lowercase()
            },
            name: name.into(),
            number: number.into(),
            ..Default::default()
        };
        e.put_statement("small-things", st, None).unwrap();
    }
    Setup { tmp, e, addons }
}

fn companion(dir: &Path) {
    write(
        dir,
        &[
            ("Boxes/Main.lean", MAIN),
            ("Boxes/Basic.lean", BASIC),
            ("README.md", README),
            ("lean-toolchain", "leanprover/lean4:v4.0.0\n"),
            ("scripts/build.sh", "echo not kept"),
            (".lake/build/Junk.lean", "theorem junk : True := trivial"),
        ],
    );
}

fn paper(e: &mut Engine) -> PaperInfo {
    e.papers().unwrap().remove(0)
}

fn lean_of(p: &PaperInfo, id: &str) -> Option<String> {
    p.statements
        .iter()
        .find(|s| s.statement.id == id)
        .unwrap()
        .statement
        .lean
        .clone()
}

fn statuses(p: &PaperInfo, id: &str) -> Vec<StatementStatus> {
    p.statements
        .iter()
        .find(|s| s.statement.id == id)
        .unwrap()
        .statuses
        .clone()
}

#[test]
fn a_folder_companion_lists_declarations_and_links_statements() {
    let Setup { tmp, mut e, addons } = setup();
    let src = tmp.path().join("boxes-lean");
    companion(&src);
    let spec = src.display().to_string();

    // Without the add-on, a companion can't be added.
    let err = e
        .add_lean_companion("small-things", &spec)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Lean add-on"), "{err}");
    assert_eq!(e.addons()[0].state, AddonState::NotAdded);

    // Adding the add-on downloads nothing: it is a folder in the app data.
    e.add_addon("lean").unwrap();
    assert!(addons.join("lean/addon.toml").is_file());
    let info = &e.addons()[0];
    assert_eq!(info.state, AddonState::Added);
    assert!(info.bytes < 4096);

    // The companion is fetched, read, and its tags and table link three statements.
    let mut linked = e.add_lean_companion("small-things", &spec).unwrap();
    linked.sort();
    assert_eq!(linked, ["def-1.1", "lemma-1.2", "theorem-2"]);
    let root = e.workspace().root.clone();
    let toml = std::fs::read_to_string(root.join("theorize.toml")).unwrap();
    assert!(toml.contains("[[lean.companions]]"), "{toml}");
    assert!(toml.contains("paper = \"small-things\""), "{toml}");
    assert!(root.join("lean.lock").is_file());
    let copy = root.join(".theorize/lean/companions/small-things");
    assert!(copy.join("Boxes/Main.lean").is_file());
    assert!(copy.join("lean-toolchain").is_file());
    assert!(!copy.join("scripts/build.sh").exists());
    assert!(!copy.join(".lake").exists());
    // Not scratchpads: nothing under .theorize is listed.
    assert!(
        e.list_documents()
            .unwrap()
            .iter()
            .all(|d| !d.path.ends_with("README.md"))
    );

    let p = paper(&mut e);
    let c = p.lean.as_ref().unwrap();
    assert!(c.downloaded && c.commit.is_none() && c.url.is_none());
    assert_eq!((c.files, c.declarations), (2, 6));
    assert_eq!(
        lean_of(&p, "lemma-1.2").as_deref(),
        Some("Boxes.holds_small")
    );
    assert_eq!(lean_of(&p, "def-1.1").as_deref(), Some("Boxes.small"));
    assert_eq!(lean_of(&p, "theorem-2").as_deref(), Some("Boxes.unlinked"));
    assert!(statuses(&p, "lemma-1.2").contains(&StatementStatus::Formalized));
    let stored = std::fs::read_to_string(root.join("papers/small-things/statements.toml")).unwrap();
    assert!(stored.contains("lean = \"Boxes.holds_small\""), "{stored}");

    // Declarations, with full names, files and lines.
    let decls = e.lean_declarations("small-things").unwrap();
    let names: Vec<&str> = decls.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Boxes.Thing",
            "Boxes.Box",
            "Boxes.fits",
            "Boxes.holds_small",
            "Boxes.small",
            "Boxes.unlinked"
        ]
    );
    let holds = decls
        .iter()
        .find(|d| d.name == "Boxes.holds_small")
        .unwrap();
    assert_eq!(
        (holds.file.as_str(), holds.kind.as_str(), holds.line),
        ("Boxes/Main.lean", "theorem", 7)
    );

    // Its source, to read beside the paper.
    let s = e.lean_source("small-things", "Boxes.holds_small").unwrap();
    assert!(s.text.contains("theorem holds_small"));
    assert_eq!((s.decl.start, s.decl.end), (5, 8));
    assert!(s.url.is_none());

    // Linked by hand, unlinked, and a name the companion doesn't have is refused.
    e.link_lean("small-things", "theorem-2", None).unwrap();
    let p = paper(&mut e);
    assert_eq!(lean_of(&p, "theorem-2"), None);
    assert!(!statuses(&p, "theorem-2").contains(&StatementStatus::Formalized));
    e.link_lean("small-things", "theorem-2", Some("Boxes.fits"))
        .unwrap();
    assert_eq!(
        lean_of(&paper(&mut e), "theorem-2").as_deref(),
        Some("Boxes.fits")
    );
    let err = e
        .link_lean("small-things", "theorem-2", Some("Boxes.nothing"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("no declaration"), "{err}");
    // Fetching again keeps the reader's links.
    assert!(
        e.update_lean_companion("small-things", false)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        lean_of(&paper(&mut e), "theorem-2").as_deref(),
        Some("Boxes.fits")
    );

    // Removing the add-on deletes its folder only: the workspace keeps the companion,
    // the lock and the links, and statements stay formalized (not opened).
    let before = std::fs::read_to_string(root.join("theorize.toml")).unwrap();
    let freed = e.remove_addon("lean").unwrap();
    assert!(freed > 0);
    assert!(!addons.join("lean").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("theorize.toml")).unwrap(),
        before
    );
    assert!(root.join("lean.lock").is_file());
    assert!(copy.join("Boxes/Main.lean").is_file());
    let p = paper(&mut e);
    assert!(statuses(&p, "lemma-1.2").contains(&StatementStatus::Formalized));
    assert!(p.lean.is_some());
    assert!(
        e.lean_source("small-things", "Boxes.holds_small")
            .unwrap_err()
            .to_string()
            .contains("Lean add-on")
    );
    // Unlinking still works without it.
    e.link_lean("small-things", "theorem-2", None).unwrap();

    // Back again, everything is picked up.
    e.add_addon("lean").unwrap();
    assert!(e.lean_source("small-things", "Boxes.holds_small").is_ok());

    // Removing the companion takes it out of the workspace's config; links stay.
    e.remove_lean_companion("small-things").unwrap();
    let toml = std::fs::read_to_string(root.join("theorize.toml")).unwrap();
    assert!(!toml.contains("lean"), "{toml}");
    assert!(!copy.exists());
    let p = paper(&mut e);
    assert!(p.lean.is_none());
    assert_eq!(
        lean_of(&p, "lemma-1.2").as_deref(),
        Some("Boxes.holds_small")
    );
}

fn tar_gz(prefix: &str, files: &[(&str, &str)]) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    for (name, text) in files {
        let mut h = tar::Header::new_ustar();
        h.set_size(text.len() as u64);
        h.set_mode(0o644);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, format!("{prefix}/{name}"), text.as_bytes())
            .unwrap();
    }
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(&b.into_inner().unwrap()).unwrap();
    e.finish().unwrap()
}

#[test]
fn a_github_companion_is_pinned_to_a_commit_and_downloads_at_it_after_a_clone() {
    let Setup {
        tmp: _tmp, mut e, ..
    } = setup();
    e.add_addon("lean").unwrap();
    let commit = "a".repeat(40);
    let tarball = tar_gz(
        "boxes-lean-aaaa",
        &[
            ("lean/Boxes/Main.lean", MAIN),
            ("lean/Boxes/Basic.lean", BASIC),
            (
                "other/Elsewhere.lean",
                "theorem elsewhere : True := trivial",
            ),
        ],
    );
    let resolved = std::cell::Cell::new(0);
    let resolve = |repo: &str, r: Option<&str>| -> Result<String> {
        assert_eq!((repo, r), ("someone/boxes-lean", Some("v1")));
        resolved.set(resolved.get() + 1);
        Ok(commit.clone())
    };
    let download = |url: &str| -> Result<Vec<u8>> {
        if url == format!("https://codeload.github.com/someone/boxes-lean/tar.gz/{commit}") {
            Ok(tarball.clone())
        } else {
            Err(Error::Protocol(format!("unexpected {url}")))
        }
    };
    let fetch = Fetch {
        resolve: &resolve,
        download: &download,
    };
    let linked = e
        .add_lean_companion_with(
            "small-things",
            "https://github.com/someone/boxes-lean/tree/v1/lean",
            &fetch,
        )
        .unwrap();
    assert_eq!(linked.len(), 2);
    let p = paper(&mut e);
    let c = p.lean.as_ref().unwrap();
    assert_eq!(c.source, "github:someone/boxes-lean/lean@v1");
    assert_eq!(c.commit.as_deref(), Some(commit.as_str()));
    assert_eq!(
        c.url.as_deref(),
        Some(format!("https://github.com/someone/boxes-lean/tree/{commit}/lean").as_str())
    );
    assert_eq!(c.files, 2, "only the folder asked for");
    let s = e.lean_source("small-things", "Boxes.holds_small").unwrap();
    assert_eq!(
        s.url.unwrap(),
        format!("https://github.com/someone/boxes-lean/blob/{commit}/lean/Boxes/Main.lean#L5-L8")
    );
    let root = e.workspace().root.clone();
    let lock = std::fs::read_to_string(root.join("lean.lock")).unwrap();
    assert!(lock.contains(&commit), "{lock}");
    let toml = std::fs::read_to_string(root.join("theorize.toml")).unwrap();
    assert!(toml.contains("github = \"someone/boxes-lean\""), "{toml}");

    // After a clone the copy isn't here: it downloads at the locked commit.
    std::fs::remove_dir_all(root.join(".theorize/lean")).unwrap();
    let p = paper(&mut e);
    assert!(!p.lean.as_ref().unwrap().downloaded);
    assert!(e.lean_declarations("small-things").is_err());
    e.update_lean_companion_with("small-things", true, &fetch)
        .unwrap();
    assert_eq!(resolved.get(), 1, "the locked commit, not the ref's newest");
    assert!(paper(&mut e).lean.unwrap().downloaded);

    // One companion per paper.
    let err = e
        .add_lean_companion_with("small-things", "github:someone/other", &fetch)
        .unwrap_err()
        .to_string();
    assert!(err.contains("already has"), "{err}");
}

#[test]
fn a_companion_needs_lean_files_and_a_paper() {
    let Setup { tmp, mut e, .. } = setup();
    e.add_addon("lean").unwrap();
    let empty = tmp.path().join("no-lean");
    write(&empty, &[("README.md", "# nothing here")]);
    let err = e
        .add_lean_companion("small-things", &empty.display().to_string())
        .unwrap_err()
        .to_string();
    assert!(err.contains("no Lean files"), "{err}");
    let toml = std::fs::read_to_string(e.workspace().root.join("theorize.toml")).unwrap();
    assert!(!toml.contains("lean"));
    let src = tmp.path().join("boxes-lean");
    companion(&src);
    assert!(
        e.add_lean_companion("no-such-paper", &src.display().to_string())
            .is_err()
    );
}

#[test]
fn courses_and_libraries_say_they_want_an_add_on() {
    let Setup { tmp, mut e, .. } = setup();
    let course = tmp.path().join("course-src");
    write(
        &course,
        &[
            (
                "course.toml",
                "title = \"Boxes\"\nlessons = [\"01.md\"]\nrequires = [\"lean\"]\n",
            ),
            ("01.md", "# One\n"),
        ],
    );
    let preview = e
        .preview_course_source(&course.display().to_string())
        .unwrap();
    assert_eq!(preview.courses[0].requires, ["lean"]);
    let lib = tmp.path().join("lib-src");
    write(
        &lib,
        &[
            ("course.toml", "title = \"Lib\"\nrequires = [\"lean\"]\n"),
            ("tools.md", "# Tools\n\n```th\nk = 2\n```\n"),
        ],
    );
    let libs = e
        .add_library(&lib.display().to_string(), Some("boxlib"))
        .unwrap();
    assert_eq!(libs.installed[0].requires, ["lean"]);
}
