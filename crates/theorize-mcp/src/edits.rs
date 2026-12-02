//! Edits as agents write them: anchored on text, not byte offsets.
//!
//! Each edit is one of
//! - `{ "find": "exact text", "replace": "new text" }` (the text must occur exactly once,
//!   or give `"occurrence": n` counting from 1),
//! - `{ "insert_after": "exact text", "text": "…" }` / `{ "insert_before": …, "text": … }`,
//! - `{ "append": "…" }` (end of the document),
//! - `{ "start": n, "end": m, "text": "…" }` (byte offsets, for clients that track them).

use serde_json::Value as Json;
use theorize_schema::document::{TextEdit, TextRange};

pub fn parse(text: &str, edits: &Json) -> Result<Vec<TextEdit>, String> {
    let list = edits.as_array().ok_or("`edits` must be a list")?;
    let mut out = Vec::with_capacity(list.len());
    for (i, e) in list.iter().enumerate() {
        let s = |k: &str| e.get(k).and_then(Json::as_str);
        let at = |needle: &str| {
            locate(text, needle, e.get("occurrence").and_then(Json::as_u64))
                .map_err(|m| format!("edit {}: {m}", i + 1))
        };
        let edit = if let Some(find) = s("find") {
            let start = at(find)?;
            TextEdit {
                range: TextRange {
                    start,
                    end: start + find.len(),
                },
                text: s("replace").unwrap_or("").to_owned(),
            }
        } else if let Some(anchor) = s("insert_after") {
            let p = at(anchor)? + anchor.len();
            TextEdit {
                range: TextRange { start: p, end: p },
                text: s("text")
                    .ok_or(format!("edit {}: insert_after needs `text`", i + 1))?
                    .to_owned(),
            }
        } else if let Some(anchor) = s("insert_before") {
            let p = at(anchor)?;
            TextEdit {
                range: TextRange { start: p, end: p },
                text: s("text")
                    .ok_or(format!("edit {}: insert_before needs `text`", i + 1))?
                    .to_owned(),
            }
        } else if let Some(t) = s("append") {
            let sep = if text.ends_with('\n') || text.is_empty() {
                ""
            } else {
                "\n"
            };
            TextEdit {
                range: TextRange {
                    start: text.len(),
                    end: text.len(),
                },
                text: format!("{sep}{t}"),
            }
        } else if let (Some(a), Some(b)) = (
            e.get("start").and_then(Json::as_u64),
            e.get("end").and_then(Json::as_u64),
        ) {
            TextEdit {
                range: TextRange {
                    start: a as usize,
                    end: b as usize,
                },
                text: s("text").unwrap_or("").to_owned(),
            }
        } else {
            return Err(format!(
                "edit {}: give `find`+`replace`, `insert_after`/`insert_before`+`text`, `append`, or `start`+`end`+`text`",
                i + 1
            ));
        };
        out.push(edit);
    }
    Ok(out)
}

fn locate(text: &str, needle: &str, occurrence: Option<u64>) -> Result<usize, String> {
    if needle.is_empty() {
        return Err("the anchor text is empty".into());
    }
    let hits: Vec<usize> = text.match_indices(needle).map(|(i, _)| i).collect();
    match (hits.len(), occurrence) {
        (0, _) => Err(format!(
            "{needle:?} does not occur in the document (read it again; anchors must match exactly)"
        )),
        (_, Some(n)) => hits
            .get((n as usize).saturating_sub(1))
            .copied()
            .ok_or(format!("{needle:?} occurs only {} times", hits.len())),
        (1, None) => Ok(hits[0]),
        (n, None) => Err(format!(
            "{needle:?} occurs {n} times; add surrounding text to make it unique, or give `occurrence`"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn anchors() {
        let t = "a = 1\nb = 2\nb = 2\n";
        let e = parse(
            t,
            &json!([{ "find": "a = 1", "replace": "a = 3" }, { "append": "c = 4" }]),
        )
        .unwrap();
        assert_eq!(e[0].range, TextRange { start: 0, end: 5 });
        assert_eq!(e[1].text, "c = 4");
        assert!(
            parse(t, &json!([{ "find": "b = 2", "replace": "" }]))
                .unwrap_err()
                .contains("2 times")
        );
        let e = parse(
            t,
            &json!([{ "insert_after": "b = 2\n", "occurrence": 2, "text": "x" }]),
        )
        .unwrap();
        assert_eq!(e[0].range.start, t.len());
        assert!(parse(t, &json!([{ "find": "zzz", "replace": "" }])).is_err());
    }
}
