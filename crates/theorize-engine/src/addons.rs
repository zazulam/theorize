//! Add-ons (product design §14.6.1): optional parts of Theorize, each with its own folder
//! in the app data, `addons/<id>/`, holding an `addon.toml` that says which of its parts
//! are added. Nothing in a workspace belongs to an add-on, so removing one deletes that
//! folder and nothing else; a link inside it (such as an existing toolchain the user
//! chose to reuse) is removed as a link, never followed.
//!
//! The registry is [`ADDONS`]. An add-on's first part is added by [`add`]; later parts
//! (Lean's **Checking**) download what they need when the user asks for them.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use theorize_schema::addons::{AddonInfo, AddonPart, AddonState};

/// An add-on Theorize knows about.
pub struct AddonDef {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub parts: &'static [PartDef],
}

pub struct PartDef {
    pub id: &'static str,
    pub name: &'static str,
    pub gives: &'static str,
    pub downloads: &'static str,
    /// Whether this version can add it.
    pub available: bool,
}

pub const LEAN: &str = "lean";

pub const ADDONS: &[AddonDef] = &[AddonDef {
    id: LEAN,
    name: "Lean",
    summary: "Link a paper to its Lean formalization: list its declarations, link them to the paper's statements (formalized), and read their source beside the paper.",
    parts: &[
        PartDef {
            id: "lean",
            name: "Lean",
            gives: "Lean companions for papers, their declarations, the formalized status, Lean source beside the paper",
            downloads: "Nothing (a companion is fetched like a library, when you add it)",
            available: true,
        },
        PartDef {
            id: "checking",
            name: "Checking",
            gives: "Lean cells, proofs as claims, agent proofs checked by Lean, goals in the inspector",
            downloads: "The Lean toolchain and Mathlib's prebuilt files (several GB)",
            available: false,
        },
    ],
}];

const META: &str = "addon.toml";

#[derive(Debug, Default, Serialize, Deserialize)]
struct AddonFile {
    /// The parts added, by id.
    #[serde(default)]
    parts: Vec<String>,
    #[serde(default)]
    added: Option<String>,
}

/// Where add-ons live: `addons/` in the app data folder (`THEORIZE_DATA_DIR` overrides).
pub fn default_dir() -> PathBuf {
    crate::pyenv::data_dir().join("addons")
}

fn def(id: &str) -> Result<&'static AddonDef> {
    ADDONS
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| Error::Protocol(format!("There's no add-on `{id}`")))
}

fn read(root: &Path, id: &str) -> Option<AddonFile> {
    let text = std::fs::read_to_string(root.join(id).join(META)).ok()?;
    toml::from_str(&text).ok()
}

/// Whether the add-on is on this computer.
pub fn is_added(root: &Path, id: &str) -> bool {
    read(root, id).is_some()
}

/// Every add-on Theorize knows, with its state here.
pub fn list(root: &Path) -> Vec<AddonInfo> {
    ADDONS
        .iter()
        .map(|a| {
            let dir = root.join(a.id);
            let file = read(root, a.id);
            AddonInfo {
                id: a.id.into(),
                name: a.name.into(),
                summary: a.summary.into(),
                state: if file.is_some() {
                    AddonState::Added
                } else {
                    AddonState::NotAdded
                },
                parts: a
                    .parts
                    .iter()
                    .map(|p| AddonPart {
                        id: p.id.into(),
                        name: p.name.into(),
                        gives: p.gives.into(),
                        downloads: p.downloads.into(),
                        available: p.available,
                        installed: file
                            .as_ref()
                            .is_some_and(|f| f.parts.iter().any(|x| x == p.id)),
                    })
                    .collect(),
                bytes: if file.is_some() { size(&dir) } else { 0 },
                folder: dir.display().to_string(),
                added: file.and_then(|f| f.added),
            }
        })
        .collect()
}

/// Add an add-on's first part: its folder and `addon.toml`. Downloads nothing.
pub fn add(root: &Path, id: &str) -> Result<()> {
    let a = def(id)?;
    if is_added(root, id) {
        return Ok(());
    }
    let dir = root.join(a.id);
    std::fs::create_dir_all(&dir)?;
    let file = AddonFile {
        parts: vec![a.parts[0].id.into()],
        added: Some(
            jiff::Timestamp::now()
                .to_string()
                .chars()
                .take(10)
                .collect(),
        ),
    };
    let text = format!(
        "# Written by Theorize: the parts of this add-on that are added. Removing the add-on\n# deletes this folder and nothing else.\n{}",
        toml::to_string(&file).map_err(|e| Error::Protocol(e.to_string()))?
    );
    std::fs::write(dir.join(META), text)?;
    Ok(())
}

/// Remove an add-on: delete `addons/<id>/` (links in it are removed, not followed).
/// Returns the bytes freed.
pub fn remove(root: &Path, id: &str) -> Result<u64> {
    let a = def(id)?;
    let dir = root.join(a.id);
    let Ok(meta) = std::fs::symlink_metadata(&dir) else {
        return Ok(0);
    };
    if meta.file_type().is_symlink() {
        // Not ours to empty: the link goes, what it points at stays.
        std::fs::remove_file(&dir)?;
        return Ok(0);
    }
    let bytes = size(&dir);
    std::fs::remove_dir_all(&dir)?;
    Ok(bytes)
}

/// The bytes of the files under `p`, without following links.
pub fn size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            Ok(t) if t.is_symlink() => std::fs::symlink_metadata(e.path())
                .map(|m| m.len())
                .unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_list_and_remove() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("addons");
        let lean = |r: &Path| list(r).into_iter().find(|a| a.id == LEAN).unwrap();
        assert_eq!(lean(&root).state, AddonState::NotAdded);
        assert_eq!(lean(&root).bytes, 0);
        add(&root, LEAN).unwrap();
        let info = lean(&root);
        assert_eq!(info.state, AddonState::Added);
        assert!(info.parts[0].installed && info.parts[0].available);
        assert!(!info.parts[1].installed && !info.parts[1].available);
        assert!(info.bytes > 0);
        assert!(info.added.is_some());
        assert!(add(&root, "nope").is_err());
        let freed = remove(&root, LEAN).unwrap();
        assert!(freed > 0);
        assert!(!root.join(LEAN).exists());
        assert_eq!(remove(&root, LEAN).unwrap(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn removing_never_follows_a_link_out() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("addons");
        add(&root, LEAN).unwrap();
        // Something of the user's that the add-on's folder links to (an elan install).
        let theirs = tmp.path().join("elan");
        std::fs::create_dir_all(theirs.join("toolchains")).unwrap();
        std::fs::write(theirs.join("toolchains/keep"), "x").unwrap();
        std::os::unix::fs::symlink(&theirs, root.join(LEAN).join("elan")).unwrap();
        remove(&root, LEAN).unwrap();
        assert!(theirs.join("toolchains/keep").exists());
        assert!(!root.join(LEAN).exists());
    }
}
