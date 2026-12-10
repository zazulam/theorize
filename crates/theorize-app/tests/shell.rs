//! The desktop shell's wiring, checked without starting a window: what the web UI asks
//! of Tauri (commands, window dragging, dialogs) must be registered and permitted, the
//! permissions must stay the small set reviewed here, and the bundle must carry the
//! workspace's version. These are the bugs a browser test can't see: the UI runs in a
//! browser there, not in the app's WebView.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn json(rel: &str) -> serde_json::Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The web UI's TypeScript sources (tests excluded), as (path, text).
fn web_sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "generated" && name != "wasm" {
                    walk(&p, out);
                }
            } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.")
            {
                out.push((
                    p.display().to_string(),
                    std::fs::read_to_string(&p).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root().join("web/src"), &mut out);
    assert!(out.len() > 50, "web sources not found");
    out
}

/// Names passed to `invoke("…")` / `invoke<T>("…")`.
fn invoked(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("invoke") {
        rest = &rest[i + "invoke".len()..];
        let mut s = rest;
        if s.starts_with('<') {
            // skip a type argument, which may nest
            let mut depth = 0;
            let end = s.char_indices().find(|&(_, c)| {
                depth += match c {
                    '<' => 1,
                    '>' => -1,
                    _ => 0,
                };
                depth == 0
            });
            let Some((k, _)) = end else { continue };
            s = &s[k + 1..];
        }
        if let Some(s) = s.strip_prefix("(\"")
            && let Some(end) = s.find('"')
        {
            out.push(s[..end].to_string());
        }
    }
    out
}

/// The commands `main.rs` registers with `generate_handler!`.
fn registered() -> BTreeSet<String> {
    let main = read("crates/theorize-app/src/main.rs");
    let start =
        main.find("generate_handler![").expect("generate_handler!") + "generate_handler![".len();
    let end = start + main[start..].find(']').unwrap();
    main[start..end]
        .split(',')
        .map(|s| s.trim().rsplit("::").next().unwrap().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn permissions() -> BTreeSet<String> {
    let cap = json("crates/theorize-app/capabilities/default.json");
    assert_eq!(cap["windows"], serde_json::json!(["main"]));
    cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().expect("a permission by name").to_string())
        .collect()
}

#[test]
fn every_command_the_ui_invokes_is_registered() {
    let have = registered();
    let mut used = BTreeSet::new();
    for (path, src) in web_sources() {
        for name in invoked(&src) {
            assert!(
                have.contains(&name),
                "{path} invokes `{name}`, which main.rs doesn't register"
            );
            used.insert(name);
        }
    }
    let unused: Vec<_> = have.difference(&used).collect();
    assert!(
        unused.is_empty(),
        "registered but never invoked by the UI: {unused:?}"
    );
}

#[test]
fn what_the_ui_needs_from_the_window_is_permitted() {
    let perms = permissions();
    let sources = web_sources();
    let uses = |needle: &str| sources.iter().any(|(_, s)| s.contains(needle));
    // (what the UI does, the permission it needs)
    let needs = [
        ("data-tauri-drag-region", "core:window:allow-start-dragging"),
        ("@tauri-apps/plugin-dialog", "dialog:allow-open"),
    ];
    for (needle, perm) in needs {
        if uses(needle) {
            assert!(
                perms.contains(perm),
                "the UI uses {needle} but the capability lacks {perm}"
            );
        }
    }
    // The title bar is drawn by the UI (Overlay style), so it must be draggable.
    let conf = json("crates/theorize-app/tauri.conf.json");
    if conf["app"]["windows"][0]["titleBarStyle"] == "Overlay" {
        assert!(
            uses("data-tauri-drag-region"),
            "an overlay title bar needs a drag region in the UI"
        );
    }
}

#[test]
fn permissions_stay_the_reviewed_set() {
    // The web UI gets no shell, filesystem or HTTP access: the engine does that work.
    // Adding a permission is a security decision: add it here in the same change.
    let reviewed: BTreeSet<String> = [
        "core:default",
        "core:window:allow-start-dragging",
        "dialog:allow-open",
        "dialog:allow-save",
    ]
    .map(String::from)
    .into();
    assert_eq!(permissions(), reviewed);
}

#[test]
fn the_content_security_policy_is_tight_but_lets_explore_run() {
    let conf = json("crates/theorize-app/tauri.conf.json");
    let csp = conf["app"]["security"]["csp"].as_str().expect("a CSP");
    let directive = |name: &str| {
        csp.split(';')
            .map(str::trim)
            .find(|d| d.starts_with(name))
            .unwrap_or_else(|| panic!("CSP has no {name}"))
            .to_string()
    };
    assert!(
        directive("script-src").contains("'wasm-unsafe-eval'"),
        "Explore's WebAssembly"
    );
    assert!(
        !directive("script-src").contains("'unsafe-eval'"),
        "no eval for scripts"
    );
    assert!(
        !directive("script-src").contains("'unsafe-inline'"),
        "no inline scripts"
    );
    assert!(
        directive("connect-src").contains("ipc:"),
        "the engine bridge"
    );
    assert!(
        !csp.contains("http://*") && !csp.contains("https://*") && !csp.contains(" * "),
        "no wildcard origins: {csp}"
    );
}

#[test]
fn the_bundle_carries_the_workspace_version() {
    let cargo = read("Cargo.toml");
    let version = cargo
        .split("[workspace.package]")
        .nth(1)
        .and_then(|s| s.lines().find(|l| l.trim_start().starts_with("version")))
        .and_then(|l| l.split('"').nth(1))
        .expect("workspace version");
    let conf = json("crates/theorize-app/tauri.conf.json");
    assert_eq!(conf["version"], version, "tauri.conf.json version");
    assert_eq!(
        conf["identifier"], "app.theorize.desktop",
        "changing it loses users' app data"
    );
}

#[test]
fn invoke_names_are_found_in_every_form() {
    let src = r#"invoke("a"); invoke<Recent[]>("b", {}); invoke<{ name: string } | null>("c"); x.invokeLater(1);"#;
    assert_eq!(invoked(src), ["a", "b", "c"]);
}
