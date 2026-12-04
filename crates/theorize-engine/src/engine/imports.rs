//! `from lib/dynamics import F, hopf` in native cells: definitions from another
//! scratchpad of the workspace.
//!
//! The library is read (its open session's text if it is open, else the file) and
//! only the native cells the imported names need are evaluated, in isolation. The
//! sliders those cells declare come along as the importing scratchpad's own copies:
//! they start at the library's value, follow the library's default until moved, and
//! moving one changes nothing outside the importing scratchpad.

use super::libraries::Root;
use super::*;
use theorize_native::Imported;

/// Resolved imports of one cell, keyed by `(path, imported names)`.
pub(super) type ImportMap = BTreeMap<(String, Vec<String>), std::result::Result<Imported, String>>;

/// Look up a resolved import (the shared body of every environment's `Env::import`).
pub(super) fn lookup(
    imports: &ImportMap,
    path: &str,
    names: &[String],
) -> std::result::Result<Imported, String> {
    imports
        .get(&(path.to_owned(), names.to_vec()))
        .cloned()
        .unwrap_or_else(|| Err(format!("`{path}` couldn't be imported here")))
}

/// `lib/dynamics.md` → `lib/dynamics`: the form imports name a scratchpad by.
pub(super) fn import_path(doc_path: &str) -> &str {
    doc_path.strip_suffix(".md").unwrap_or(doc_path)
}

/// The imports a cell's source makes: `(path, imported names)`.
pub(super) fn imports_in(src: &str) -> Vec<(String, Vec<String>)> {
    theorize_expr::parse_cell(src)
        .0
        .into_iter()
        .filter_map(|s| match s {
            theorize_expr::Stmt::Import { path, names, .. } => {
                Some((path, names.into_iter().map(|(n, _)| n).collect()))
            }
            _ => None,
        })
        .collect()
}

/// A library's cells being evaluated: its own params and objects so far.
struct LibEnv<'a> {
    moved: &'a BTreeMap<String, ParamValue>,
    params: BTreeMap<String, ParamValue>,
    objects: BTreeMap<String, Value>,
    imports: ImportMap,
}

impl Env for LibEnv<'_> {
    fn param(&self, name: &str) -> Option<ParamValue> {
        self.params
            .get(name)
            .or_else(|| self.moved.get(name))
            .cloned()
    }
    fn object(&self, name: &str) -> Option<Value> {
        self.objects.get(name).cloned()
    }
    fn import(&self, path: &str, names: &[String]) -> std::result::Result<Imported, String> {
        lookup(&self.imports, path, names)
    }
}

impl Engine {
    /// Resolve every import in a cell's source. `moved` holds the importer's sliders
    /// that were moved away from their default (they override the library's value);
    /// `stack` the scratchpads being imported from (to catch cycles); `deps` collects
    /// every scratchpad the cell ends up depending on.
    pub(super) fn resolve_imports(
        &self,
        root: &Root,
        src: &str,
        moved: &BTreeMap<String, ParamValue>,
        stack: &mut Vec<String>,
        deps: &mut BTreeSet<String>,
    ) -> ImportMap {
        let mut out = ImportMap::new();
        for (path, names) in imports_in(src) {
            let r = self.eval_library(root, &path, &names, moved, stack, deps);
            out.insert((path, names), r);
        }
        out
    }

    /// The scratchpad `path` names (without `.md`) and its text: for one of the
    /// workspace's, the open session's text (which may have unsaved edits) or the file's.
    fn library_text(
        &self,
        root: &Root,
        path: &str,
    ) -> std::result::Result<(super::libraries::Located, String), String> {
        let loc = self.locate(root, path)?;
        if let Some(f) = &loc.file {
            let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            return Ok((loc, text));
        }
        let rel = loc.rel.clone();
        if let Some(st) = self.docs.values().find(|st| st.ix.doc.path == rel) {
            return Ok((loc, st.text.clone()));
        }
        let missing = || {
            format!(
                "There's no scratchpad `{rel}` in this workspace (paths start at the workspace folder; `my/…` is your library)"
            )
        };
        let abs = self.ws.resolve(&rel).map_err(|_| missing())?;
        std::fs::read_to_string(abs)
            .map(|t| (loc, t))
            .map_err(|_| missing())
    }

    /// Evaluate what `from path import names` needs from the library.
    fn eval_library(
        &self,
        root: &Root,
        path: &str,
        wanted: &[String],
        moved: &BTreeMap<String, ParamValue>,
        stack: &mut Vec<String>,
        deps: &mut BTreeSet<String>,
    ) -> std::result::Result<Imported, String> {
        let (loc, text) = self.library_text(root, path)?;
        if stack.contains(&loc.key) {
            let mut chain: Vec<&str> = stack.iter().map(String::as_str).collect();
            chain.push(&loc.key);
            return Err(format!(
                "These scratchpads import each other in a circle: {}",
                chain.join(" → ")
            ));
        }
        deps.insert(loc.key.clone());
        let mut lib = DocState::new(text.clone(), docs::index(&loc.rel, &text));
        analyse(&mut lib);

        // The cells the wanted names need, following what they read.
        let mut need: BTreeSet<CellId> = BTreeSet::new();
        let mut todo: Vec<(String, Option<String>)> =
            wanted.iter().map(|n| (n.clone(), None)).collect();
        while let Some((name, via)) = todo.pop() {
            let Some(cell_id) = lib.definer.get(&name).cloned() else {
                if via.is_none() {
                    let mut have: Vec<&str> = lib
                        .definer
                        .iter()
                        .filter(|(_, c)| lib.cell(c).is_some_and(|c| c.lang == CellLang::Th))
                        .map(|(n, _)| n.as_str())
                        .collect();
                    have.sort_unstable();
                    return Err(if have.is_empty() {
                        format!(
                            "`{path}` doesn't define `{name}`: it has no native (th) definitions"
                        )
                    } else {
                        format!(
                            "`{path}` doesn't define `{name}`. It defines: {}",
                            have.join(", ")
                        )
                    });
                }
                continue; // a built-in, a group generator or a name the cell defines itself
            };
            let cell = lib.cell(&cell_id).expect("definer cells exist");
            if cell.lang != CellLang::Th {
                return Err(match via {
                    None => format!(
                        "`{name}` is defined by a Python cell in `{path}`; only native (th) definitions can be imported for now"
                    ),
                    Some(v) => format!(
                        "`{v}` in `{path}` uses `{name}`, which a Python cell defines; only native (th) definitions can be imported for now"
                    ),
                });
            }
            if need.insert(cell_id.clone()) {
                for r in lib.analysis[&cell_id].reads.iter() {
                    todo.push((r.clone(), Some(via.clone().unwrap_or_else(|| name.clone()))));
                }
            }
        }
        let need: Vec<CellId> = need.into_iter().collect();
        let order = plan(&lib, &need, false);
        if order.len() < need.len() {
            return Err(format!(
                "`{path}` has cells that depend on each other in a circle; fix that there first"
            ));
        }

        stack.push(loc.key.clone());
        let mut env = LibEnv {
            moved,
            params: BTreeMap::new(),
            objects: BTreeMap::new(),
            imports: ImportMap::new(),
        };
        let mut out = Imported::default();
        for cell_id in &order {
            let src = lib
                .cell(cell_id)
                .expect("planned cells exist")
                .source
                .clone();
            env.imports = self.resolve_imports(&loc.root, &src, moved, stack, deps);
            let eval = native::run_cell(&src, &env);
            if let Some(e) = eval.error {
                stack.pop();
                let line = e
                    .line
                    .map(|l| format!(" (line {l} of its cell)"))
                    .unwrap_or_default();
                return Err(format!("In `{path}`{line}: {}", e.message));
            }
            for decl in eval.params {
                let v = moved
                    .get(&decl.name)
                    .filter(|v| native::param_in_domain(v, &decl.domain))
                    .cloned()
                    .unwrap_or_else(|| decl.default.clone());
                env.params.insert(decl.name.clone(), v.clone());
                out.param_values.insert(decl.name.clone(), v);
                out.params.push(decl);
            }
            for o in eval.objects {
                env.objects.insert(o.name, o.value);
            }
        }
        stack.pop();
        for name in wanted {
            if let Some(v) = env.objects.get(name) {
                out.values.insert(name.clone(), v.clone());
            } else if !env.params.contains_key(name) {
                return Err(format!("`{path}` didn't produce `{name}`"));
            }
        }
        Ok(out)
    }

    /// After `path`'s text changed: re-run, in other open scratchpads, the cells that
    /// import from it (directly or through another library).
    pub(super) fn rerun_importers(&mut self, changed: &DocId) -> Result<()> {
        let Some(path) = self
            .docs
            .get(changed)
            .map(|st| import_path(&st.ix.doc.path).to_owned())
        else {
            return Ok(());
        };
        let targets: Vec<(DocId, Vec<CellId>)> = self
            .docs
            .iter()
            .filter(|(id, _)| *id != changed)
            .filter_map(|(id, st)| {
                let cells: Vec<CellId> = st
                    .cells()
                    .filter(|c| {
                        c.lang == CellLang::Th
                            && (st.import_deps.get(&c.id).is_some_and(|d| d.contains(&path))
                                || imports_in(&c.source).iter().any(|(p, _)| *p == path))
                    })
                    .map(|c| c.id.clone())
                    .collect();
                (!cells.is_empty()).then(|| (id.clone(), cells))
            })
            .collect();
        for (doc, cells) in targets {
            self.run_cells(&doc, &cells, true)?;
        }
        Ok(())
    }
}
