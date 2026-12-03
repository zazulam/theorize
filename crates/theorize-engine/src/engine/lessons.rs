//! Lessons: courses of lesson documents with checked exercises.
//!
//! A course is a folder with a `course.toml`:
//!
//! ```toml
//! title = "Linear algebra"
//! summary = "Vectors, matrices as maps, eigenvalues"
//! order = 1
//! lessons = ["01-vectors.md", "02-matrices.md"]
//! ```
//!
//! Each lesson is an ordinary document with `::: exercise {#name}` blocks, an answer cell
//! (`answer=name`, starting with the placeholder `???`) and check cells (`check=name`).
//! An exercise's status comes from its check cells' current claims.

use super::Engine;
use crate::error::Result;
use theorize_schema::DocId;
use theorize_schema::document::Block;
use theorize_schema::protocol::{Course, DocRef, ExerciseProgress, ExerciseStatus, Lesson};
use theorize_schema::records::CheckStatus;

#[derive(serde::Deserialize)]
struct CourseFile {
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    order: Option<i64>,
    #[serde(default)]
    lessons: Vec<String>,
}

impl Engine {
    /// Courses under the workspace's `courses/` folder, in `order`, with progress.
    pub fn lessons(&mut self) -> Result<Vec<Course>> {
        let root = self.workspace().root.join("courses");
        let Ok(dirs) = std::fs::read_dir(&root) else {
            return Ok(vec![]);
        };
        let mut found: Vec<(i64, String, CourseFile)> = Vec::new();
        for d in dirs.flatten() {
            let f = d.path().join("course.toml");
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            match toml::from_str::<CourseFile>(&text) {
                Ok(c) => found.push((
                    c.order.unwrap_or(i64::MAX),
                    d.file_name().to_string_lossy().into_owned(),
                    c,
                )),
                Err(e) => tracing::warn!("{}: {e}", f.display()),
            }
        }
        found.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut out = Vec::new();
        for (_, dir, c) in found {
            let path = format!("courses/{dir}");
            let mut lessons = Vec::new();
            for l in &c.lessons {
                let lp = format!("{path}/{l}");
                match self.open_document(&DocRef::Path { path: lp.clone() }) {
                    Ok(id) => {
                        let title = self
                            .document(&id)
                            .map(|d| d.title.clone())
                            .unwrap_or_default();
                        let quizzes = self.quizzes_of(&lp);
                        lessons.push(Lesson {
                            quizzes,
                            exercises: self.exercise_progress(&id),
                            path: lp,
                            title,
                            doc: Some(id),
                        });
                    }
                    Err(_) => lessons.push(Lesson {
                        title: l.trim_end_matches(".md").to_owned(),
                        path: lp,
                        doc: None,
                        exercises: vec![],
                        quizzes: vec![],
                    }),
                }
            }
            out.push(Course {
                path,
                title: c.title,
                summary: c.summary,
                lessons,
            });
        }
        Ok(out)
    }

    /// Each exercise of a document and where the learner is with it.
    pub fn exercise_progress(&self, doc: &DocId) -> Vec<ExerciseProgress> {
        let Some(d) = self.document(doc) else {
            return vec![];
        };
        let checks = self.checks(doc);
        let cells: Vec<_> = d
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Cell(c) => Some(c),
                _ => None,
            })
            .collect();
        d.blocks
            .iter()
            .filter_map(|b| match b {
                Block::Exercise(x) => Some(x),
                _ => None,
            })
            .map(|x| {
                let unanswered = cells
                    .iter()
                    .any(|c| c.answer_for.as_deref() == Some(&x.id) && c.source.contains("???"));
                let check_cells: Vec<_> = cells
                    .iter()
                    .filter(|c| c.check_for.as_deref() == Some(&x.id))
                    .map(|c| &c.id)
                    .collect();
                let claims: Vec<_> = checks
                    .iter()
                    .filter(|c| check_cells.contains(&&c.cell))
                    .collect();
                // An answer that fails to run is wrong (its checks were skipped).
                let answer_failed = cells.iter().any(|c| {
                    c.answer_for.as_deref() == Some(&x.id)
                        && self.cell_status(doc, &c.id)
                            == Some(theorize_schema::records::ExecStatus::Error)
                });
                let status = if answer_failed && !unanswered {
                    ExerciseStatus::Wrong
                } else if unanswered || claims.is_empty() {
                    ExerciseStatus::Todo
                } else if claims.iter().all(|c| c.status == CheckStatus::Pass) {
                    ExerciseStatus::Done
                } else if claims.iter().any(|c| c.status == CheckStatus::Stale) {
                    ExerciseStatus::Todo
                } else {
                    ExerciseStatus::Wrong
                };
                ExerciseProgress {
                    id: x.id.clone(),
                    title: x.title.clone(),
                    status,
                }
            })
            .collect()
    }
}

/// A lesson's text with `???` in its answer cells replaced by [`WRONG_ANSWER`].
pub fn wrong_text(path: &str, text: &str) -> String {
    let ix = crate::docs::index(path, text);
    let mut out = text.to_owned();
    let mut ranges: Vec<_> = ix
        .doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Cell(c) if c.answer_for.is_some() => Some(c.source_range),
            _ => None,
        })
        .collect();
    ranges.sort_by_key(|r| std::cmp::Reverse(r.start));
    for r in ranges {
        let src = out[r.start..r.end].replace("???", WRONG_ANSWER);
        out.replace_range(r.start..r.end, &src);
    }
    out
}

/// A lesson's text with each answer cell's `???` replaced by the code of its exercise's
/// solution (the first fenced block in `::: solution`). Also returns what's missing:
/// exercises without an answer cell, a check cell or a solution with code.
pub fn solved_text(path: &str, text: &str) -> (String, Vec<String>) {
    let ix = crate::docs::index(path, text);
    let d = &ix.doc;
    let mut problems = Vec::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for b in &d.blocks {
        let Block::Exercise(x) = b else { continue };
        let answer = d.blocks.iter().find_map(|b| match b {
            Block::Cell(c) if c.answer_for.as_deref() == Some(&x.id) => Some(c),
            _ => None,
        });
        let has_check = d
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Cell(c) if c.check_for.as_deref() == Some(&x.id)));
        let code = d.blocks.iter().find_map(|b| match b {
            Block::Solution(n) if n.exercise.as_deref() == Some(&x.id) => first_fence(&n.body),
            _ => None,
        });
        if !has_check {
            problems.push(format!(
                "exercise `{}` has no check cell (`check={}`)",
                x.id, x.id
            ));
        }
        match (answer, code) {
            (None, _) => problems.push(format!(
                "exercise `{}` has no answer cell (`answer={}`)",
                x.id, x.id
            )),
            (Some(c), _) if !c.source.contains("???") => problems.push(format!(
                "exercise `{}`: its answer cell should start with the placeholder ???",
                x.id
            )),
            (Some(_), None) => problems.push(format!(
                "exercise `{}`: its solution has no code block to check",
                x.id
            )),
            (Some(c), Some(code)) => {
                let mut code = code;
                if !code.ends_with('\n') {
                    code.push('\n');
                }
                edits.push((c.source_range.start, c.source_range.end, code));
            }
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = text.to_owned();
    for (s, e, t) in edits {
        out.replace_range(s..e, &t);
    }
    (out, problems)
}

fn first_fence(md: &str) -> Option<String> {
    let mut lines = md.lines();
    while let Some(l) = lines.next() {
        let t = l.trim_start();
        if t.starts_with("```") {
            let mut body = String::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    return Some(body);
                }
                body.push_str(l);
                body.push('\n');
            }
            return Some(body);
        }
    }
    None
}

/// One lesson's result from [`check_lessons`].
#[derive(Debug, Clone, serde::Serialize)]
pub struct LessonCheck {
    pub path: String,
    pub exercises: usize,
    pub problems: Vec<String>,
}

/// Check every lesson of the courses in `root`: as written (no cell errors, every claim
/// outside exercises passes, exercises wait for an answer) and with the solutions filled
/// in (every exercise done). Works on copies in a temporary folder; `root` isn't touched.
pub fn check_lessons(
    root: &std::path::Path,
    only: Option<&str>,
    mut progress: impl FnMut(&str),
) -> Result<Vec<LessonCheck>> {
    let tmp = std::env::temp_dir().join(format!("theorize-lessons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let (plain, solved) = (tmp.join("as-written"), tmp.join("solved"));
    copy_tree(root, &plain)?;
    copy_tree(root, &solved)?;
    let mut setup = Engine::open(crate::workspace::Workspace::open(&plain)?)?;
    let courses = setup.lessons()?;
    drop(setup);
    let mut reports = Vec::new();
    let mut fixes: Vec<(String, Vec<String>)> = Vec::new();
    for l in courses
        .iter()
        .filter(|c| {
            only.is_none_or(|o| {
                c.path.trim_start_matches("courses/")
                    == o.trim_start_matches("courses/").trim_end_matches('/')
            })
        })
        .flat_map(|c| &c.lessons)
    {
        let mut problems = Vec::new();
        match std::fs::read_to_string(root.join(&l.path)) {
            Ok(text) => {
                let (s, mut p) = solved_text(&l.path, &text);
                if has_engine_ids(&text) {
                    p.push(
                        "the file has engine IDs (`theorize lessons clean` removes them)".into(),
                    );
                }
                std::fs::write(solved.join(&l.path), s)?;
                problems = p;
            }
            Err(e) => problems.push(format!("can't read it: {e}")),
        }
        fixes.push((l.path.clone(), problems));
    }
    let wrong = tmp.join("wrong");
    copy_tree(root, &wrong)?;
    for (path, _) in &fixes {
        if let Ok(t) = std::fs::read_to_string(root.join(path)) {
            std::fs::write(wrong.join(path), wrong_text(path, &t))?;
        }
    }
    for (pass, dir) in [
        ("as written", &plain),
        ("solved", &solved),
        ("wrong answers", &wrong),
    ] {
        let mut engine = Engine::open(crate::workspace::Workspace::open(dir)?)?;
        for (path, problems) in fixes.iter_mut() {
            progress(&format!("{path} ({pass})"));
            let original = std::fs::read_to_string(root.join(&*path)).unwrap_or_default();
            problems.extend(judge(&mut engine, path, pass, &original)?);
        }
    }
    for (path, problems) in fixes {
        let exercises = std::fs::read_to_string(plain.join(&path))
            .map(|t| {
                crate::docs::index(&path, &t)
                    .doc
                    .blocks
                    .iter()
                    .filter(|b| matches!(b, Block::Exercise(_)))
                    .count()
            })
            .unwrap_or(0);
        reports.push(LessonCheck {
            path,
            exercises,
            problems,
        });
    }
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(reports)
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let name = e.file_name();
        if name == ".theorize" || name == "export" || name == ".git" {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            copy_tree(&p, &to.join(&name))?;
        } else {
            std::fs::copy(&p, to.join(&name))?;
        }
    }
    Ok(())
}

/// Remove engine IDs (`id: doc_…`, `{#c_…}`, `{#v_…}`, `{#f_…}`) from a lesson's text,
/// keeping exercise names and other attributes. Course files are kept ID-free so that
/// every copy gets fresh IDs.
pub fn strip_engine_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_front = false;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let t = line.trim_end();
        if n == 0 && t == "---" {
            in_front = true;
        } else if in_front && t == "---" {
            in_front = false;
        } else if in_front && t.starts_with("id: doc_") {
            continue;
        }
        let mut l = line.to_owned();
        for p in ["#c_", "#v_", "#f_"] {
            while let Some(a) = l.find(p) {
                let end = l[a..]
                    .find(|c: char| c.is_whitespace() || c == '}')
                    .map_or(l.len(), |e| a + e);
                let mut start = a;
                // `{#c_… key=v}` → `{key=v}`; `{#c_…}` → nothing
                let after = l[end..].trim_start_matches(' ');
                if l[..a].ends_with('{') && after.starts_with('}') {
                    start = a - 1;
                    let close = end + (l[end..].len() - after.len()) + 1;
                    let before = l[..start].trim_end_matches(' ').len();
                    l.replace_range(before..close, "");
                    continue;
                }
                let end = if l[end..].starts_with(' ') {
                    end + 1
                } else {
                    end
                };
                l.replace_range(start..end, "");
            }
        }
        out.push_str(&l);
    }
    out
}

/// Whether a course file carries engine IDs.
pub fn has_engine_ids(text: &str) -> bool {
    text.lines().any(|l| l.starts_with("id: doc_"))
        || ["{#c_", "{#v_", "{#f_"].iter().any(|p| text.contains(p))
}

/// The wrong answer the "wrong answers" pass puts in place of `???`.
pub const WRONG_ANSWER: &str = "-987654.321";

/// Run a lesson or quiz `pass` and say what's wrong. Passes:
/// - "as written": no cell fails, every claim outside exercises passes, every exercise
///   waits for its answer; and the exercises are well formed (labelled claims, check
///   cells that read the answer);
/// - "solved" (solutions in the answer cells): every exercise is done;
/// - "wrong answers" (`???` replaced by [`WRONG_ANSWER`]): no exercise is done.
///
/// Line numbers are counted in `original`, the text as its author wrote it.
pub fn judge(engine: &mut Engine, path: &str, pass: &str, original: &str) -> Result<Vec<String>> {
    use theorize_schema::records::ExecStatus;
    let mut problems = Vec::new();
    let id = match engine.open_document(&DocRef::Path {
        path: path.to_owned(),
    }) {
        Ok(id) => id,
        Err(e) => {
            problems.push(format!("{pass}: {e}"));
            return Ok(problems);
        }
    };
    let wrong_pass = pass == "wrong answers";
    if !wrong_pass {
        for d in engine.diagnostics(&id) {
            if d.severity == theorize_schema::document::Severity::Error {
                problems.push(format!("{pass}: {}", d.message));
            }
        }
    }
    let run = match engine.run_document(&id) {
        Ok(r) => r,
        Err(e) => {
            problems.push(format!("{pass}: run failed: {e}"));
            return Ok(problems);
        }
    };
    let Some(doc) = engine.document(&id).cloned() else {
        return Ok(problems);
    };
    // Cells by position, with the line each starts on in the author's text.
    let orig = crate::docs::index(path, original).doc;
    let orig_text = original;
    let orig_lines: Vec<usize> = orig
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Cell(c) => Some(
                orig_text[..c.range.start.min(orig_text.len())]
                    .lines()
                    .count()
                    + 1,
            ),
            _ => None,
        })
        .collect();
    let cells: Vec<&theorize_schema::document::CellBlock> = doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Cell(c) => Some(c),
            _ => None,
        })
        .collect();
    let where_ = |cell: &theorize_schema::CellId| -> String {
        let Some(k) = cells.iter().position(|c| &c.id == cell) else {
            return "a cell".into();
        };
        let c = cells[k];
        let line = orig_lines.get(k).copied().unwrap_or(0);
        match (&c.answer_for, &c.check_for) {
            (Some(x), _) if pass == "solved" => {
                format!("exercise `{x}`: the solution's code (line {line})")
            }
            (Some(x), _) => format!("exercise `{x}`: the answer cell (line {line})"),
            (_, Some(x)) => format!("exercise `{x}`: the check cell (line {line})"),
            _ => format!("the cell at line {line}"),
        }
    };
    let exercise_cells: Vec<theorize_schema::CellId> = cells
        .iter()
        .filter(|c| c.check_for.is_some() || c.answer_for.is_some())
        .map(|c| c.id.clone())
        .collect();

    if wrong_pass {
        for x in engine.exercise_progress(&id) {
            if x.status == ExerciseStatus::Done {
                problems.push(format!(
                    "exercise `{}`: the wrong answer {WRONG_ANSWER} passes its check, so the check doesn't really test the answer",
                    x.id
                ));
            }
        }
        return Ok(problems);
    }

    for e in engine.records().executions(&run.id)? {
        if e.status == ExecStatus::Error {
            let msg = e
                .outputs
                .iter()
                .find_map(|o| match o {
                    theorize_schema::records::CellOutput::Error { error } => {
                        Some(format!("{}: {}", error.name, error.message))
                    }
                    _ => None,
                })
                .unwrap_or_default();
            problems.push(format!("{pass}: {} failed: {msg}", where_(&e.cell)));
        }
    }
    for c in engine.checks(&id) {
        let in_exercise = exercise_cells.contains(&c.cell);
        if c.status != CheckStatus::Pass && (pass == "solved" || !in_exercise) {
            problems.push(format!(
                "{pass}: claim “{}” in {} is {:?}{}",
                c.label,
                where_(&c.cell),
                c.status,
                match (&c.lhs, &c.rhs) {
                    (Some(l), Some(r)) => format!(": {l} vs {r}"),
                    _ => c
                        .message
                        .as_deref()
                        .map(|m| format!(": {m}"))
                        .unwrap_or_default(),
                }
            ));
        }
        // An unlabelled claim shows its own code, which gives the answer away.
        let checking = cells
            .iter()
            .any(|x| x.id == c.cell && x.check_for.is_some());
        if pass == "solved"
            && checking
            && (c.label.trim().is_empty() || c.label.trim() == c.expr.trim())
        {
            problems.push(format!(
                "{}: give the claim `{}` a label saying what it tests (unlabelled, it shows its code, which gives the answer away)",
                where_(&c.cell),
                c.expr.trim()
            ));
        }
    }
    for x in engine.exercise_progress(&id) {
        let want = if pass == "solved" {
            ExerciseStatus::Done
        } else {
            ExerciseStatus::Todo
        };
        if x.status != want {
            problems.push(format!(
                "{pass}: exercise `{}` is {:?}, expected {:?}",
                x.id, x.status, want
            ));
        }
    }
    // Check cells must read what the learner defines.
    if pass == "as written" {
        for a in cells.iter().filter(|c| c.answer_for.is_some()) {
            let x = a.answer_for.as_deref().unwrap_or("");
            let defined = engine
                .cell_names(&id, &a.id)
                .map(|n| n.0)
                .unwrap_or_default();
            let reads = cells
                .iter()
                .filter(|c| c.check_for.as_deref() == Some(x))
                .any(|c| {
                    engine
                        .cell_names(&id, &c.id)
                        .is_some_and(|(_, r)| r.iter().any(|n| defined.contains(n)))
                });
            if !defined.is_empty() && !reads {
                problems.push(format!(
                    "exercise `{x}`: its check cell never reads {}, so it can't test the answer",
                    defined
                        .iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
    }
    Ok(problems)
}

#[cfg(test)]
mod tests {
    #[test]
    fn engine_ids_are_stripped_and_exercise_names_kept() {
        let t = "---\nid: doc_01X\ntheorize: 1\n---\n# T\n\n```th {#c_01Y answer=sum}\ns = ???\n```\n\n```th {#c_01Z}\nx = 1\n```\n\n::: view {#v_01W of=\"F\" kind=\"phase\"}\n:::\n\n::: exercise {#sum title=\"A\"}\n:::\n";
        let s = super::strip_engine_ids(t);
        assert!(!super::has_engine_ids(&s), "{s}");
        assert!(s.contains("```th {answer=sum}\n"), "{s}");
        assert!(s.contains("```th\nx = 1"), "{s}");
        assert!(s.contains("::: view {of=\"F\" kind=\"phase\"}"), "{s}");
        assert!(s.contains("::: exercise {#sum title=\"A\"}"), "{s}");
        assert!(s.starts_with("---\ntheorize: 1\n---\n"), "{s}");
    }
}
