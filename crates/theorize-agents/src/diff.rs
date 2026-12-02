//! Turn a whole-file write into reviewable edits: one per changed run of lines.

use theorize_schema::document::{TextEdit, TextRange};

/// Edits (byte ranges into `old`) that turn `old` into `new`, one per changed hunk.
pub fn line_edits(old: &str, new: &str) -> Vec<TextEdit> {
    let diff = similar::TextDiff::from_lines(old, new);
    let mut out = Vec::new();
    // Byte offsets of each old line's start.
    let mut starts = vec![0usize];
    for (i, b) in old.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    let at = |line: usize| starts.get(line).copied().unwrap_or(old.len());
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    for op in diff.ops() {
        let (tag, o, n) = op.as_tag_tuple();
        if tag == similar::DiffTag::Equal {
            continue;
        }
        let start = at(o.start).min(old.len());
        let end = at(o.end).min(old.len());
        let text: String = new_lines
            .get(n.clone())
            .map(|l| l.concat())
            .unwrap_or_default();
        out.push(TextEdit {
            range: TextRange { start, end },
            text,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &str, edits: &[TextEdit]) -> String {
        let mut s = old.to_owned();
        let mut e = edits.to_vec();
        e.sort_by_key(|x| std::cmp::Reverse(x.range.start));
        for x in e {
            s.replace_range(x.range.start..x.range.end, &x.text);
        }
        s
    }

    #[test]
    fn hunks_round_trip() {
        let old = "# T\n\nμ is here\n\n```th\nx = 1\n```\n";
        let new = "# T\n\nμ is here, now\n\n```th\nx = 1\ny = 2\n```\n\nEnd.\n";
        let e = line_edits(old, new);
        assert_eq!(e.len(), 3, "{e:?}");
        assert_eq!(apply(old, &e), new);
        assert!(line_edits(old, old).is_empty());
        assert_eq!(apply("", &line_edits("", "a\n")), "a\n");
    }
}
