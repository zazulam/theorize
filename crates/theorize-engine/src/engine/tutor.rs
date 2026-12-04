//! Guided lessons: what an agent may see and change in a lesson while it tutors.
//!
//! In a course, lessons are guided unless `course.toml` says `tutor = "open"`. While an
//! exercise isn't done, an agent reading the lesson doesn't get its hidden check cells
//! or its solution (they hold the answer), sees its check claims only by label and
//! status, and can't edit the learner's answer cell, the checks or the solution. Once the
//! learner has finished an exercise, it's shown in full, so the agent can go through it.
//!
//! The agent could still work an answer out itself: the `tutor` skill (skills/tutor.md)
//! asks it to guide with questions instead. This keeps it from passing on what it
//! can't help seeing.

use super::Engine;
use std::collections::HashSet;
use theorize_schema::document::{Block, TextRange};
use theorize_schema::protocol::ExerciseStatus;
use theorize_schema::{CellId, DocId};

/// The parts of a guided lesson an agent mustn't see or change right now.
#[derive(Debug, Clone, Default)]
pub struct Guard {
    /// Check cells of exercises that aren't done: their claims show by label only.
    pub hidden_cells: HashSet<CellId>,
    /// Text to replace when an agent reads the lesson, with what to put instead.
    pub hidden: Vec<(TextRange, String)>,
    /// Text an agent may not edit: answer cells, hidden checks, solutions.
    pub protected: Vec<(TextRange, &'static str)>,
}

impl Guard {
    /// The lesson's text with the hidden parts replaced.
    pub fn redact(&self, text: &str) -> String {
        let mut parts = self.hidden.clone();
        parts.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let mut out = text.to_owned();
        for (r, with) in parts {
            if r.end <= out.len() && out.is_char_boundary(r.start) && out.is_char_boundary(r.end) {
                out.replace_range(r.start..r.end, &with);
            }
        }
        out
    }

    /// Why an edit of `range` isn't allowed, if it isn't.
    pub fn refuses(&self, range: &TextRange) -> Option<&'static str> {
        self.protected.iter().find_map(|(r, why)| {
            let touches = if range.start == range.end {
                range.start > r.start && range.start < r.end
            } else {
                range.start < r.end && range.end > r.start
            };
            touches.then_some(*why)
        })
    }
}

impl Engine {
    /// Whether `doc` is a guided lesson: in a course whose `course.toml` doesn't set
    /// `tutor = "open"`.
    pub fn guided(&self, doc: &DocId) -> bool {
        let Some(d) = self.document(doc) else {
            return false;
        };
        let mut parts = d.path.split('/');
        let (Some("courses"), Some(course)) = (parts.next(), parts.next()) else {
            return false;
        };
        let toml = self
            .workspace()
            .root
            .join("courses")
            .join(course)
            .join("course.toml");
        #[derive(serde::Deserialize)]
        struct Tutor {
            #[serde(default)]
            tutor: Option<String>,
        }
        match std::fs::read_to_string(toml) {
            Ok(t) => toml::from_str::<Tutor>(&t)
                .map(|c| c.tutor.as_deref() != Some("open"))
                .unwrap_or(true),
            Err(_) => false,
        }
    }

    /// What to keep from an agent in a guided lesson (`None` if `doc` isn't one).
    pub fn tutor_guard(&self, doc: &DocId) -> Option<Guard> {
        if !self.guided(doc) {
            return None;
        }
        let d = self.document(doc)?;
        let done: HashSet<String> = self
            .exercise_progress(doc)
            .into_iter()
            .filter(|x| x.status == ExerciseStatus::Done)
            .map(|x| x.id)
            .collect();
        let mut g = Guard::default();
        let mut last: Option<String> = None;
        for b in &d.blocks {
            match b {
                Block::Exercise(x) => last = Some(x.id.clone()),
                Block::Cell(c) => {
                    if c.answer_for.is_some() {
                        g.protected.push((
                            c.range,
                            "this is the learner's answer cell: suggest, and let them write it",
                        ));
                    }
                    if let Some(x) = &c.check_for
                        && !done.contains(x)
                    {
                        g.hidden_cells.insert(c.id.clone());
                        let lang = match c.lang {
                            theorize_schema::document::CellLang::Th => "th",
                            _ => "python",
                        };
                        g.hidden.push((
                            c.range,
                            format!(
                                "```{lang} {{check={x} hide=code}}\n# (hidden while the exercise isn't done: \
                                 its claims are listed by label and status)\n```"
                            ),
                        ));
                        g.protected
                            .push((c.range, "this is the exercise's hidden check"));
                    }
                }
                Block::Solution(n) => {
                    let x = n
                        .exercise
                        .clone()
                        .or_else(|| last.clone())
                        .unwrap_or_default();
                    if !done.contains(&x) {
                        g.hidden.push((
                            n.range,
                            "::: solution\n(hidden while the exercise isn't done: the learner can open \
                             it with the Solution button)\n:::"
                                .to_owned(),
                        ));
                        g.protected
                            .push((n.range, "this is the exercise's solution"));
                    }
                }
                _ => {}
            }
        }
        Some(g)
    }

    /// A document's text as an agent may read it: guided lessons come redacted.
    pub fn agent_text(&self, doc: &DocId) -> Option<String> {
        let text = self.document_text(doc)?;
        Some(match self.tutor_guard(doc) {
            Some(g) => g.redact(text),
            None => text.to_owned(),
        })
    }
}
