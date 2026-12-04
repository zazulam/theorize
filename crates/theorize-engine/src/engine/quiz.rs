//! Quizzes: exercise documents that test a lesson, written by an agent (the `quiz`
//! skill), checked by the engine before the learner sees them, and scored on submit.
//!
//! A quiz lives in `quizzes/<course>/<lesson>-<n>.md` with front matter
//! `quiz: <lesson path>`.

use super::Engine;
use crate::error::{Error, Result};
use theorize_schema::DocId;
use theorize_schema::document::Block;
use theorize_schema::protocol::{DocRef, ExerciseStatus, QuizAttempt, QuizQuestion, QuizSummary};

/// Built-in agent skills (instructions, with `{{lesson}}` filled in).
pub fn skill(name: &str, lesson: Option<&str>) -> Option<String> {
    let text = match name {
        "quiz" => include_str!("../skills/quiz.md"),
        "tutor" => include_str!("../skills/tutor.md"),
        "handwriting" => include_str!("../skills/handwriting.md"),
        _ => return None,
    };
    Some(text.replace("{{lesson}}", lesson.unwrap_or("")))
}

impl Engine {
    /// Quiz files (workspace paths) in `quizzes/`.
    fn quiz_paths(&self) -> Vec<String> {
        let root = self.workspace().root.join("quizzes");
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "md")
                    && let Some(rel) = self.workspace().relative(&p)
                {
                    out.push(rel);
                }
            }
        }
        out.sort();
        out
    }

    /// Quizzes on a lesson, oldest first.
    pub fn quizzes_of(&mut self, lesson: &str) -> Vec<QuizSummary> {
        let mut out = Vec::new();
        for path in self.quiz_paths() {
            let Ok(id) = self.open_document(&DocRef::Path { path: path.clone() }) else {
                continue;
            };
            let Some(d) = self.document(&id) else {
                continue;
            };
            if d.quiz.as_deref() != Some(lesson) {
                continue;
            }
            let questions = d
                .blocks
                .iter()
                .filter(|b| matches!(b, Block::Exercise(_)))
                .count() as u32;
            let title = d.title.clone();
            let attempts = self.records().quiz_attempts(&id).unwrap_or_default();
            out.push(QuizSummary {
                path,
                doc: id,
                title,
                questions,
                attempts: attempts.len() as u32,
                best: attempts.iter().map(|a| a.score).max(),
            });
        }
        out
    }

    /// Run a quiz and record the attempt.
    pub fn submit_quiz(&mut self, doc: &DocId) -> Result<QuizAttempt> {
        let d = self
            .document(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let lesson = d
            .quiz
            .clone()
            .ok_or_else(|| Error::Protocol("this document isn't a quiz".into()))?;
        let quiz = d.path.clone();
        self.run_document(doc)?;
        let d = self.document(doc).cloned().expect("still open");
        let progress = self.exercise_progress(doc);
        let questions: Vec<QuizQuestion> = d
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Exercise(x) => Some(x),
                _ => None,
            })
            .map(|x| {
                let answer = d
                    .blocks
                    .iter()
                    .find_map(|b| match b {
                        Block::Cell(c) if c.answer_for.as_deref() == Some(&x.id) => {
                            Some(c.source.trim().to_owned())
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                QuizQuestion {
                    id: x.id.clone(),
                    title: x.title.clone(),
                    prompt: x.body.clone(),
                    status: progress
                        .iter()
                        .find(|p| p.id == x.id)
                        .map_or(ExerciseStatus::Todo, |p| p.status),
                    answer,
                }
            })
            .collect();
        let attempt = QuizAttempt {
            doc: doc.clone(),
            quiz,
            lesson,
            at: super::now(),
            score: questions
                .iter()
                .filter(|q| q.status == ExerciseStatus::Done)
                .count() as u32,
            total: questions.len() as u32,
            questions,
        };
        self.records().put_quiz_attempt(&attempt)?;
        Ok(attempt)
    }

    /// Check a quiz's text before it's written: as written it runs with every question
    /// waiting, and with its solutions filled in every question is right. Returns the
    /// problems (empty when it's good).
    pub fn validate_quiz(&mut self, text: &str) -> Result<Vec<String>> {
        self.validate_quiz_as(text, text)
    }

    /// [`Engine::validate_quiz`], counting lines in `original` (the author's text, before
    /// the engine added front matter).
    pub fn validate_quiz_as(&mut self, text: &str, original: &str) -> Result<Vec<String>> {
        let ix = crate::docs::index("quiz.md", text);
        let n = ix
            .doc
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::Exercise(_)))
            .count();
        if n == 0 {
            return Ok(vec!["a quiz needs at least one `::: exercise`".into()]);
        }
        let (solved, mut problems) = super::lessons::solved_text("quiz.md", text);
        let wrong = super::lessons::wrong_text("quiz.md", text);
        // Quiz checks are hidden: their code would give the answers away.
        for b in &ix.doc.blocks {
            if let Block::Cell(c) = b
                && let Some(x) = &c.check_for
                && c.options.hide != theorize_schema::document::HidePolicy::Code
            {
                problems.push(format!("exercise `{x}`: its check cell needs `hide=code`"));
            }
        }
        let dir = self.workspace().state_dir().join("tmp");
        std::fs::create_dir_all(&dir)?;
        let stamp = theorize_schema::RunId::new();
        for (pass, body) in [
            ("as written", text),
            ("solved", solved.as_str()),
            ("wrong answers", wrong.as_str()),
        ] {
            let rel = format!(
                ".theorize/tmp/quiz-{}-{}.md",
                stamp.as_str(),
                pass.replace(' ', "-")
            );
            let abs = self.workspace().resolve(&rel)?;
            std::fs::write(&abs, crate::engine::lessons::strip_engine_ids(body))?;
            let result = super::lessons::judge(self, &rel, pass, original);
            if let Ok(id) = self.open_document(&DocRef::Path { path: rel.clone() }) {
                self.close_document(&id);
            }
            let _ = std::fs::remove_file(&abs);
            problems.extend(result?);
        }
        Ok(problems)
    }

    /// Write a quiz on `lesson` (validated first). `replace` overwrites a quiz that
    /// hasn't been attempted yet. Returns its path, or the problems found.
    pub fn write_quiz(
        &mut self,
        lesson: &str,
        text: &str,
        replace: Option<&str>,
    ) -> Result<std::result::Result<String, Vec<String>>> {
        if self
            .open_document(&DocRef::Path {
                path: lesson.to_owned(),
            })
            .is_err()
        {
            return Ok(Err(vec![format!("no lesson at `{lesson}`")]));
        }
        // Our front matter, whatever the text had.
        let body = match text.strip_prefix("---\n") {
            Some(rest) => rest.split_once("\n---\n").map_or(text, |(_, b)| b),
            None => text,
        };
        let full = format!(
            "---\ntheorize: 1\nquiz: {lesson}\n---\n{}",
            body.trim_start()
        );
        // Line numbers in messages count from the author's text: pad it to line up.
        let pad = full.lines().count() - body.trim_start().lines().count();
        let original = format!("{}{}", "\n".repeat(pad), body.trim_start());
        let problems = self.validate_quiz_as(&full, &original)?;
        if !problems.is_empty() {
            return Ok(Err(problems));
        }
        let path = match replace {
            Some(p) => {
                let id = self.open_document(&DocRef::Path { path: p.to_owned() });
                match id {
                    Ok(id)
                        if self.document(&id).and_then(|d| d.quiz.as_deref()) == Some(lesson) =>
                    {
                        if !self.records().quiz_attempts(&id)?.is_empty() {
                            return Ok(Err(vec![format!(
                                "`{p}` has been attempted; write a new quiz instead"
                            )]));
                        }
                        self.close_document(&id);
                        p.to_owned()
                    }
                    _ => return Ok(Err(vec![format!("`{p}` isn't a quiz on `{lesson}`")])),
                }
            }
            None => {
                let mut parts = lesson.trim_start_matches("courses/").rsplitn(2, '/');
                let stem = parts
                    .next()
                    .unwrap_or("lesson")
                    .trim_end_matches(".md")
                    .to_owned();
                let course = parts.next().unwrap_or("misc").to_owned();
                let mut n = 1;
                loop {
                    let p = format!("quizzes/{course}/{stem}-{n}.md");
                    if !self.workspace().resolve(&p)?.exists() {
                        break p;
                    }
                    n += 1;
                }
            }
        };
        let abs = self.workspace().resolve(&path)?;
        if let Some(d) = abs.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&abs, &full)?;
        self.open_document(&DocRef::Path { path: path.clone() })?;
        Ok(Ok(path))
    }

    /// Forget an open document (and stop its host).
    pub fn close_document(&mut self, id: &DocId) {
        self.stop_host(id);
        if let Some(st) = self.docs.remove(id) {
            self.paths.remove(&st.ix.doc.path);
        }
    }
}
