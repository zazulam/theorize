//! Run history (P7): what each run left behind, and what changed between two runs.
//!
//! At the end of every run the engine stores a *manifest*: the document text it ran, the
//! params' values, every object's type, summary and facts, and every claim's result. A run
//! then reopens as it was (read-only, with its recorded outputs), and two runs compare by
//! code (per cell), params, claims, objects and the snapshots taken during each.

use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use theorize_schema::document::Block;
use theorize_schema::records::Check;
use theorize_schema::session::{ObjectRecord, Param};

/// The state a run leaves behind.
pub fn manifest(text: &str, params: &[Param], objects: &[ObjectRecord], checks: &[Check]) -> Json {
    json!({
        "text": text,
        "params": params.iter().map(|p| json!({ "name": p.name, "value": p.value })).collect::<Vec<_>>(),
        "objects": objects.iter().filter(|o| !o.names.is_empty()).map(|o| json!({
            "name": o.names[0],
            "type": o.ty.name,
            "summary": o.summary,
            "status": o.status,
            "facts": o.facts.iter().map(|f| json!({ "key": f.key, "label": f.label, "value": f.value })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "checks": checks.iter().map(|c| json!({
            "id": c.id, "label": c.label, "expr": c.expr, "status": c.status,
            "lhs": c.lhs, "rhs": c.rhs, "err": c.err, "tol": c.tol, "message": c.message,
        })).collect::<Vec<_>>(),
    })
}

/// Claims passed and failed (or errored) in a manifest.
pub fn tally(m: &Json) -> (u32, u32) {
    let mut pass = 0;
    let mut fail = 0;
    for c in m["checks"].as_array().into_iter().flatten() {
        match c["status"].as_str() {
            Some("pass") => pass += 1,
            Some("fail") | Some("error") => fail += 1,
            _ => {}
        }
    }
    (pass, fail)
}

fn by<'a>(v: &'a Json, list: &str, key: &str) -> BTreeMap<String, &'a Json> {
    v[list]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x[key].as_str().map(|k| (k.to_owned(), x)))
        .collect()
}

/// Line diff of two texts: `[{op: " " | "+" | "-", text}]`, with unchanged runs longer
/// than `context` lines on each side folded into `{op: "…", count}`.
fn line_diff(a: &str, b: &str, context: usize) -> Vec<Json> {
    let d = similar::TextDiff::from_lines(a, b);
    let mut out = Vec::new();
    for group in d.grouped_ops(context) {
        if !out.is_empty() {
            out.push(json!({ "op": "…" }));
        }
        for op in group {
            for ch in d.iter_changes(&op) {
                let op = match ch.tag() {
                    similar::ChangeTag::Equal => " ",
                    similar::ChangeTag::Insert => "+",
                    similar::ChangeTag::Delete => "-",
                };
                out.push(json!({ "op": op, "text": ch.value().trim_end_matches('\n') }));
            }
        }
    }
    out
}

/// What changed from run `a` to run `b` (manifests, plus each run's snapshots).
pub fn compare(path: &str, a: &Json, b: &Json, snaps_a: Vec<Json>, snaps_b: Vec<Json>) -> Json {
    let ta = a["text"].as_str().unwrap_or("");
    let tb = b["text"].as_str().unwrap_or("");
    // Code, cell by cell (cells keep their IDs across edits).
    let cells = |t: &str| -> Vec<(String, String, String)> {
        crate::docs::index(path, t)
            .doc
            .blocks
            .iter()
            .filter_map(|bl| match bl {
                Block::Cell(c) => Some((
                    c.id.to_string(),
                    serde_json::to_value(&c.lang)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                        .unwrap_or_default(),
                    c.source.clone(),
                )),
                _ => None,
            })
            .collect()
    };
    let ca = cells(ta);
    let cb = cells(tb);
    let mut code = Vec::new();
    for (id, lang, src) in &cb {
        match ca.iter().find(|(i, _, _)| i == id) {
            None => code.push(json!({ "cell": id, "lang": lang, "change": "added", "diff": line_diff("", src, 3) })),
            Some((_, _, old)) if old != src => {
                code.push(json!({ "cell": id, "lang": lang, "change": "changed", "diff": line_diff(old, src, 2) }))
            }
            _ => {}
        }
    }
    for (id, lang, src) in &ca {
        if !cb.iter().any(|(i, _, _)| i == id) {
            code.push(json!({ "cell": id, "lang": lang, "change": "removed", "diff": line_diff(src, "", 3) }));
        }
    }
    let prose_changed = {
        let strip = |t: &str, cs: &[(String, String, String)]| {
            let mut s = t.to_owned();
            for (_, _, src) in cs {
                s = s.replacen(src.as_str(), "", 1);
            }
            s
        };
        strip(ta, &ca) != strip(tb, &cb)
    };

    // Params.
    let (pa, pb) = (by(a, "params", "name"), by(b, "params", "name"));
    let mut params = Vec::new();
    for name in pa.keys().chain(pb.keys().filter(|k| !pa.contains_key(*k))) {
        let va = pa
            .get(name)
            .map(|p| p["value"].clone())
            .unwrap_or(Json::Null);
        let vb = pb
            .get(name)
            .map(|p| p["value"].clone())
            .unwrap_or(Json::Null);
        params.push(json!({ "name": name, "a": va, "b": vb, "changed": va != vb }));
    }

    // Claims, matched by label.
    let (ka, kb) = (by(a, "checks", "label"), by(b, "checks", "label"));
    let mut claims = Vec::new();
    for label in ka.keys().chain(kb.keys().filter(|k| !ka.contains_key(*k))) {
        let x = ka.get(label).copied();
        let y = kb.get(label).copied();
        let st = |c: Option<&Json>| c.map(|c| c["status"].clone()).unwrap_or(Json::Null);
        let changed = st(x) != st(y)
            || x.map(|c| (&c["lhs"], &c["rhs"])) != y.map(|c| (&c["lhs"], &c["rhs"]));
        claims.push(json!({ "label": label, "a": x, "b": y, "changed": changed }));
    }

    // Objects: summary and facts that changed.
    let (oa, ob) = (by(a, "objects", "name"), by(b, "objects", "name"));
    let mut objects = Vec::new();
    for name in oa.keys().chain(ob.keys().filter(|k| !oa.contains_key(*k))) {
        let x = oa.get(name).copied();
        let y = ob.get(name).copied();
        let change = match (x, y) {
            (None, Some(_)) => "added",
            (Some(_), None) => "removed",
            _ => "same",
        };
        let mut facts = Vec::new();
        if let (Some(x), Some(y)) = (x, y) {
            let (fx, fy) = (by(x, "facts", "key"), by(y, "facts", "key"));
            for key in fx.keys().chain(fy.keys().filter(|k| !fx.contains_key(*k))) {
                let vx = fx
                    .get(key)
                    .map(|f| f["value"].clone())
                    .unwrap_or(Json::Null);
                let vy = fy
                    .get(key)
                    .map(|f| f["value"].clone())
                    .unwrap_or(Json::Null);
                if vx != vy {
                    let label = fy
                        .get(key)
                        .or(fx.get(key))
                        .map(|f| f["label"].clone())
                        .unwrap_or_default();
                    facts.push(json!({ "key": key, "label": label, "a": vx, "b": vy }));
                }
            }
        }
        let summary_changed = x.map(|o| &o["summary"]) != y.map(|o| &o["summary"]);
        let change = if change == "same" && (summary_changed || !facts.is_empty()) {
            "changed"
        } else {
            change
        };
        objects.push(json!({
            "name": name,
            "type": y.or(x).map(|o| o["type"].clone()).unwrap_or_default(),
            "change": change,
            "a": x.map(|o| o["summary"].clone()),
            "b": y.map(|o| o["summary"].clone()),
            "facts": facts,
        }));
    }

    json!({
        "code": code,
        "prose_changed": prose_changed,
        "text": line_diff(ta, tb, 2),
        "params": params,
        "claims": claims,
        "objects": objects,
        "snapshots": { "a": snaps_a, "b": snaps_b },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_folds_unchanged_runs() {
        let a = (0..20).map(|i| format!("line {i}\n")).collect::<String>();
        let b = a.replace("line 10\n", "line ten\n");
        let d = line_diff(&a, &b, 1);
        let ops: Vec<&str> = d.iter().map(|x| x["op"].as_str().unwrap()).collect();
        assert_eq!(ops, vec![" ", "-", "+", " "]);
    }
}
