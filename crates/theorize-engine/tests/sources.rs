//! Course sources from a local folder: add, update (keeping the learner's answers), reset
//! from the pristine copy, refuse clashes, remove.

use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;

fn write(p: &std::path::Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const LESSON: &str = "# One\n\n::: exercise {#sum title=\"Add\"}\nWhat is 1 + 1?\n:::\n\n```th {answer=sum}\ns = ???\n```\n\n```th {check=sum hide=code}\ncheck s == 2 \"s = 1 + 1\"\n```\n";

#[test]
fn local_source_add_update_reset_remove() {
    let src = tempfile::tempdir().unwrap();
    let course = src.path().join("arith");
    write(
        &course.join("course.toml"),
        "title = \"Arithmetic\"\nlessons = [\"01-one.md\"]\npacks = [\"scipy\"]\n",
    );
    write(&course.join("01-one.md"), LESSON);
    write(&course.join("data/table.csv"), "a,b\n1,2\n");
    write(&course.join("setup.py"), "import os  # not a course file\n");

    let tmp = tempfile::tempdir().unwrap();
    let ws = Workspace::init(tmp.path(), Some("learn")).unwrap();
    let mut e = Engine::open(ws).unwrap();

    // Preview: what's there, nothing installed yet.
    let spec = src.path().display().to_string();
    let p = e.preview_course_source(&spec).unwrap();
    assert_eq!(p.courses.len(), 1);
    assert_eq!(p.courses[0].name, "arith");
    assert!(!p.courses[0].python);
    assert!(
        p.skipped.iter().any(|s| s.contains("setup.py")),
        "{:?}",
        p.skipped
    );
    assert!(!tmp.path().join("courses").exists());

    // Add: installed, listed in theorize.toml and courses.lock.
    let r = e.add_course_source(&spec).unwrap();
    assert_eq!(r.courses, ["arith"]);
    assert_eq!(r.added, ["courses/arith/01-one.md"]);
    assert_eq!(r.packs_added, ["scipy"]);
    assert!(
        e.workspace()
            .config
            .python
            .packs
            .contains(&"scipy".to_owned())
    );
    assert!(tmp.path().join("courses/arith/data/table.csv").exists());
    assert!(!tmp.path().join("courses/arith/setup.py").exists());
    let toml = std::fs::read_to_string(tmp.path().join("theorize.toml")).unwrap();
    assert!(
        toml.contains("[[courses]]") && toml.contains("local = "),
        "{toml}"
    );
    assert!(toml.contains("packs = [\"core\", \"scipy\"]"), "{toml}");
    assert!(tmp.path().join("courses.lock").exists());
    assert_eq!(e.lessons().unwrap()[0].title, "Arithmetic");
    assert!(e.add_course_source(&spec).is_err(), "added twice");

    // The learner answers; the author adds a lesson; update keeps the answer.
    let lesson = tmp.path().join("courses/arith/01-one.md");
    let answered = std::fs::read_to_string(&lesson)
        .unwrap()
        .replace("s = ???", "s = 2");
    std::fs::write(&lesson, &answered).unwrap();
    write(&course.join("02-two.md"), "# Two\n");
    write(
        &course.join("course.toml"),
        "title = \"Arithmetic\"\nlessons = [\"01-one.md\", \"02-two.md\"]\n",
    );
    let key = e.course_source_info().unwrap()[0].key.clone();
    let r = e.update_course_sources(Some(&key)).unwrap();
    assert_eq!(r[0].added, ["courses/arith/02-two.md"]);
    assert_eq!(r[0].kept, 1);
    assert!(std::fs::read_to_string(&lesson).unwrap().contains("s = 2"));
    assert_eq!(e.lessons().unwrap()[0].lessons.len(), 2);

    // Reset reads the pristine copy.
    let orig = e.lesson_original("courses/arith/01-one.md").unwrap();
    assert!(orig.contains("s = ???"));
    assert!(e.lesson_original("courses/../theorize.toml").is_none());

    // A course folder that no source installed is never overwritten.
    let other = tempfile::tempdir().unwrap();
    write(
        &other.path().join("mine/course.toml"),
        "title = \"Mine\"\nlessons = []\n",
    );
    write(
        &tmp.path().join("courses/mine/course.toml"),
        "title = \"My own\"\nlessons = []\n",
    );
    let err = e
        .add_course_source(&other.path().display().to_string())
        .unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");

    // Remove: the source goes, the learner's course stays unless asked.
    let gone = e.remove_course_source(&key, false).unwrap();
    assert_eq!(gone, ["arith"]);
    assert!(lesson.exists());
    assert!(e.course_source_info().unwrap().is_empty());
    let toml = std::fs::read_to_string(tmp.path().join("theorize.toml")).unwrap();
    assert!(!toml.contains("[[courses]]"), "{toml}");
}

#[test]
fn a_missing_lesson_is_reported() {
    let src = tempfile::tempdir().unwrap();
    write(
        &src.path().join("course.toml"),
        "title = \"Broken\"\nlessons = [\"01.md\"]\n",
    );
    let tmp = tempfile::tempdir().unwrap();
    let e = Engine::open(Workspace::init(tmp.path(), Some("w")).unwrap()).unwrap();
    let err = e
        .preview_course_source(&src.path().display().to_string())
        .unwrap_err();
    assert!(err.to_string().contains("isn't there"), "{err}");
}
