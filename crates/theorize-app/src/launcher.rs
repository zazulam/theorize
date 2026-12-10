//! The launcher (product design §6.1–6.2): recent workspaces, new workspace, examples,
//! and the Python environment setup.

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::Manager;
use theorize_engine::pyenv;
use theorize_engine::workspace::Workspace;

#[derive(Serialize, serde::Deserialize, Clone)]
pub struct Recent {
    pub name: String,
    pub root: String,
    /// RFC 3339.
    pub opened: String,
}

fn recent_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("recent.json"))
}

fn load(app: &tauri::AppHandle) -> Vec<Recent> {
    recent_file(app)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Record that a workspace was opened (newest first, at most 12).
pub fn remember(app: &tauri::AppHandle, root: &Path, name: &str) {
    let Some(file) = recent_file(app) else {
        return;
    };
    let root_s = root.display().to_string();
    let mut list: Vec<Recent> = load(app).into_iter().filter(|r| r.root != root_s).collect();
    list.insert(
        0,
        Recent {
            name: name.to_owned(),
            root: root_s,
            opened: jiff::Timestamp::now().to_string(),
        },
    );
    list.truncate(12);
    if let Some(d) = file.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(file, serde_json::to_vec_pretty(&list).unwrap_or_default());
}

/// Recent workspaces that still exist.
#[tauri::command]
pub fn recent_workspaces(app: tauri::AppHandle) -> Vec<Recent> {
    load(&app)
        .into_iter()
        .filter(|r| Path::new(&r.root).join("theorize.toml").exists())
        .collect()
}

/// Make `dir` a workspace (with a first scratchpad) and return its path.
#[tauri::command]
pub fn create_workspace(dir: String, name: Option<String>) -> Result<String, String> {
    let ws = Workspace::init(Path::new(&dir), name.as_deref()).map_err(|e| e.to_string())?;
    let first = ws.root.join("scratch/first.md");
    if !first.exists() {
        std::fs::create_dir_all(ws.root.join("scratch")).map_err(|e| e.to_string())?;
        std::fs::write(
            &first,
            "# First scratchpad\n\nWrite prose with maths like $f(x) = x^2 + 1$, then add a cell.\n\n```th\nf(x) = x^2 + 1\n```\n",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(ws.root.display().to_string())
}

/// A bundled example: id, title, and (workspace path, text) files.
type Example = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Examples that need more than the core Python pack.
const EXAMPLE_PACKS: &[(&str, &str)] = &[
    ("ml", "[python]\npacks = [\"core\", \"torch\"]\n"),
    (
        "algebra",
        "[python]\npacks = [\"core\", \"torch\", \"sage\"]\n",
    ),
];

const EXAMPLES: &[Example] = &[
    (
        "hopf",
        "Hopf bifurcation",
        &[(
            "scratch/hopf.md",
            include_str!("../../../examples/basics/scratch/hopf-python.md"),
        )],
    ),
    (
        "ml",
        "Edge of stability and spectra",
        &[
            (
                "scratch/edge-of-stability.md",
                include_str!("../../../examples/ml/scratch/edge-of-stability.md"),
            ),
            (
                "scratch/marchenko-pastur.md",
                include_str!("../../../examples/ml/scratch/marchenko-pastur.md"),
            ),
            (
                "scratch/hessian.md",
                include_str!("../../../examples/ml/scratch/hessian.md"),
            ),
        ],
    ),
    (
        "algebra",
        "Characters and equivariance",
        &[
            (
                "scratch/characters.md",
                include_str!("../../../examples/algebra/scratch/characters.md"),
            ),
            (
                "scratch/equivariance.md",
                include_str!("../../../examples/algebra/scratch/equivariance.md"),
            ),
        ],
    ),
    (
        "native-tour",
        "A tour of native maths",
        &[(
            "scratch/tour.md",
            include_str!("../../../examples/basics/scratch/first.md"),
        )],
    ),
];

/// Copy a bundled example into `dest/<id>` as a new workspace; returns its path.
#[tauri::command]
pub fn create_example(id: String, dest: String) -> Result<String, String> {
    let (_, title, files) = EXAMPLES
        .iter()
        .find(|(i, _, _)| *i == id)
        .ok_or_else(|| format!("no example {id}"))?;
    let root = Path::new(&dest).join(&id);
    if root.join("theorize.toml").exists() {
        // The same form of the path as a new copy gets (Workspace::init resolves it).
        let root = std::fs::canonicalize(&root).map_err(|e| e.to_string())?;
        return Ok(root.display().to_string());
    }
    let ws = Workspace::init(&root, Some(title)).map_err(|e| e.to_string())?;
    if let Some((_, extra)) = EXAMPLE_PACKS.iter().find(|(i, _)| *i == id) {
        let cfg = ws.root.join("theorize.toml");
        let mut toml = std::fs::read_to_string(&cfg).map_err(|e| e.to_string())?;
        toml.push('\n');
        toml.push_str(extra);
        std::fs::write(&cfg, toml).map_err(|e| e.to_string())?;
    }
    for (rel, text) in *files {
        let p = ws.root.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        // Each copy gets fresh document IDs (the engine writes new ones on open).
        std::fs::write(&p, strip_ids(text)).map_err(|e| e.to_string())?;
    }
    Ok(ws.root.display().to_string())
}

/// Remove the `id:` front-matter line and `{#…}` block IDs, so the engine assigns new ones.
fn strip_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if line.starts_with("id: doc_") {
            continue;
        }
        let mut l = line.to_owned();
        // Only engine IDs (`c_…`, `v_…`, `f_…`): exercise names (`{#sum}`) stay.
        if let (Some(a), Some(b)) = (l.find("{#"), l.find('}'))
            && b > a
            && ["c_", "v_", "f_"].iter().any(|p| l[a + 2..].starts_with(p))
        {
            let inner = &l[a + 2..b];
            let rest: String = inner
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ");
            let replacement = if rest.is_empty() {
                String::new()
            } else {
                format!("{{{rest}}}")
            };
            l = format!(
                "{}{}{}",
                l[..a].trim_end(),
                if replacement.is_empty() { "" } else { " " },
                replacement
            ) + &l[b + 1..];
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// The bundled courses (`lessons/` in the repository, embedded by build.rs).
mod bundled_lessons {
    include!(concat!(env!("OUT_DIR"), "/lessons.rs"));
}

/// Create the Lessons workspace in `dest/lessons`, or bring an existing one up to date:
/// new lessons are added and course files refreshed; lessons already there (with your
/// answers) are left alone. Returns its path.
#[tauri::command]
pub fn create_lessons(dest: String) -> Result<String, String> {
    let root = Path::new(&dest).join("lessons");
    let ws = if root.join("theorize.toml").exists() {
        Workspace::open(&root).map_err(|e| e.to_string())?
    } else {
        let ws = Workspace::init(&root, Some("Lessons")).map_err(|e| e.to_string())?;
        let cfg = ws.root.join("theorize.toml");
        let mut toml = std::fs::read_to_string(&cfg).map_err(|e| e.to_string())?;
        toml.push_str("\n[python]\npacks = [\"core\", \"torch\", \"boost\"]\n");
        std::fs::write(&cfg, toml).map_err(|e| e.to_string())?;
        ws
    };
    for (rel, text) in bundled_lessons::FILES {
        let p = ws.root.join(rel);
        if p.exists() && !rel.ends_with("course.toml") {
            continue;
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, strip_ids(text)).map_err(|e| e.to_string())?;
    }
    Ok(ws.root.display().to_string())
}

/// The original text of a bundled lesson (to reset an exercise or a whole lesson).
#[tauri::command]
pub fn lesson_original(path: String) -> Option<String> {
    bundled_lessons::FILES
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, t)| strip_ids(t))
}

#[cfg(test)]
mod tests {
    #[test]
    fn exercise_names_survive_copying() {
        let t = "::: exercise {#sum title=\"A\"}\n:::\n```th {#c_01Y answer=sum}\ns = ???\n```\n";
        let s = super::strip_ids(t);
        assert!(s.contains("{#sum title=\"A\"}"), "{s}");
        assert!(s.contains("```th {answer=sum}"), "{s}");
        assert!(!super::bundled_lessons::FILES.is_empty());
    }

    #[test]
    fn examples_get_fresh_ids() {
        let t = "---\nid: doc_01X\ntheorize: 1\n---\n# T\n\n```th {#c_01Y name=\"s\"}\nx = 1\n```\n\n::: view {#v_01Z of=\"F\" kind=\"phase\"}\n:::\n";
        let s = super::strip_ids(t);
        assert!(
            !s.contains("doc_01X") && !s.contains("#c_") && !s.contains("#v_"),
            "{s}"
        );
        assert!(s.contains("```th {name=\"s\"}"), "{s}");
        assert!(s.contains("::: view {of=\"F\" kind=\"phase\"}"), "{s}");
        for (_, _, files) in super::EXAMPLES {
            assert!(!files.is_empty());
        }
    }

    #[test]
    fn a_new_workspace_gets_a_first_scratchpad_and_isnt_made_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ws");
        let root = super::create_workspace(dir.display().to_string(), Some("Mine".into())).unwrap();
        let first = std::path::Path::new(&root).join("scratch/first.md");
        assert!(first.exists() && std::path::Path::new(&root).join("theorize.toml").exists());
        // An existing workspace is refused and left as it is.
        std::fs::write(&first, "# Edited\n").unwrap();
        let err = super::create_workspace(dir.display().to_string(), None).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "# Edited\n");
    }

    #[test]
    fn every_example_opens_cleanly_with_fresh_ids() {
        use theorize_schema::document::Severity;
        let tmp = tempfile::tempdir().unwrap();
        for (id, _, files) in super::EXAMPLES {
            let root =
                super::create_example(id.to_string(), tmp.path().display().to_string()).unwrap();
            for (rel, _) in *files {
                let text = std::fs::read_to_string(std::path::Path::new(&root).join(rel)).unwrap();
                let ix = theorize_engine::docs::index(rel, &text);
                let errors: Vec<_> = ix
                    .diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .collect();
                assert!(errors.is_empty(), "example {id}: {rel}: {errors:?}");
                assert!(
                    !text.contains("{#c_") && !text.contains("id: doc_"),
                    "example {id}: {rel} kept its IDs"
                );
            }
            // Asking again opens the copy that's there.
            assert_eq!(
                super::create_example(id.to_string(), tmp.path().display().to_string()).unwrap(),
                root
            );
        }
        assert!(super::create_example("nope".into(), tmp.path().display().to_string()).is_err());
    }

    #[test]
    fn the_bundled_lessons_open_cleanly() {
        use theorize_schema::document::Severity;
        for (path, text) in super::bundled_lessons::FILES {
            if !path.ends_with(".md") {
                continue;
            }
            let ix = theorize_engine::docs::index(path, &super::strip_ids(text));
            let errors: Vec<_> = ix
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{path}: {errors:?}");
        }
    }
}

#[derive(Serialize)]
pub struct PythonStatus {
    /// "ready", "missing", "no-uv".
    state: String,
    python: Option<String>,
    source: Option<String>,
    packs: Vec<String>,
    requirements: Vec<String>,
    dir: Option<String>,
}

/// Which Python a workspace's cells would use, without installing anything.
#[tauri::command]
pub fn python_status(root: String) -> Result<PythonStatus, String> {
    let ws = Workspace::open(Path::new(&root)).map_err(|e| e.to_string())?;
    let cfg = &ws.config.python;
    Ok(match pyenv::find(&ws) {
        Some(env) => PythonStatus {
            state: "ready".into(),
            python: Some(env.python.display().to_string()),
            source: Some(env.source.into()),
            packs: cfg.packs.clone(),
            requirements: env.requirements,
            dir: env.dir.map(|d| d.display().to_string()),
        },
        None => {
            let (reqs, dir) = pyenv::managed_spec(&cfg.version, &cfg.packs);
            PythonStatus {
                state: if pyenv::find_uv().is_some() {
                    "missing"
                } else {
                    "no-uv"
                }
                .into(),
                python: None,
                source: None,
                packs: cfg.packs.clone(),
                requirements: reqs,
                dir: Some(dir.display().to_string()),
            }
        }
    })
}

/// Create the workspace's managed Python environment (can take a minute).
#[tauri::command]
pub async fn python_install(root: String) -> Result<PythonStatus, String> {
    let r = root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ws = Workspace::open(Path::new(&r)).map_err(|e| e.to_string())?;
        pyenv::ensure(&ws, &mut |m| tracing::info!("{m}")).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    python_status(root)
}
