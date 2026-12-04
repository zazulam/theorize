//! `from lib/dynamics import F, hopf` in native cells: definitions from another
//! scratchpad of the workspace, an installed library or your own library.
//!
//! The library is read (its open session's text if it is open, else the file) and
//! only the cells the imported names need are evaluated, in isolation. The sliders
//! those cells declare come along as the importing scratchpad's own copies: they start
//! at the library's value, follow the library's default until moved, and moving one
//! changes nothing outside the importing scratchpad.
//!
//! Python cells the names need run in the importing scratchpad's Python, in a namespace
//! of the library's own; what they define is then a Python object of the importer (a
//! function the native maths calls back into, or an object queries go to). The host
//! keeps their results while nothing they used changed, so re-running the importing
//! cell doesn't re-run the library's Python. An installed library's Python runs only
//! once it is allowed to on this computer.

use super::libraries::Root;
use super::python::{HostBinding, host_value_in, param_decl, value_to_host};
use super::*;
use crate::hosts::{self, SharedHost};
use serde_json::{Value as Json, json};
use theorize_native::{Imported, ObjectInfo};

/// Resolved imports of one cell, keyed by `(path, imported names)`.
pub(super) type ImportMap = BTreeMap<(String, Vec<String>), std::result::Result<Imported, String>>;

/// The error an import gets when it needs Python and no host was given: the caller
/// starts the host and resolves again (or, previewing, shows this as it is).
pub(super) const NEEDS_PYTHON: &str =
    "This import runs Python definitions, which happens when the cell runs";

/// A Python object a cell imported, kept as the importer's own host object.
pub(super) struct PyBound {
    pub binding: HostBinding,
    pub info: ObjectInfo,
    pub backend: String,
}

/// What resolving a cell's imports needs and collects.
pub(super) struct ImportCtx<'a> {
    /// The importer's sliders moved away from their default (they override the
    /// library's value).
    pub moved: &'a BTreeMap<String, ParamValue>,
    /// The scratchpads being imported from (to catch cycles).
    pub stack: Vec<String>,
    /// Every scratchpad the cell ends up depending on.
    pub deps: BTreeSet<String>,
    /// The importer's Python host; without one, imports that need Python fail with
    /// [`NEEDS_PYTHON`].
    pub host: Option<SharedHost>,
    /// Python objects the cell itself imported, by the name it gives them.
    pub bound: BTreeMap<String, PyBound>,
    /// Names exported into each library's Python namespace (by its key): they are
    /// Python objects there, not values to bind.
    exported: BTreeMap<String, BTreeSet<String>>,
}

impl<'a> ImportCtx<'a> {
    pub(super) fn new(
        importer: &str,
        moved: &'a BTreeMap<String, ParamValue>,
        host: Option<SharedHost>,
    ) -> Self {
        ImportCtx {
            moved,
            stack: vec![importer.to_owned()],
            deps: BTreeSet::new(),
            host,
            bound: BTreeMap::new(),
            exported: BTreeMap::new(),
        }
    }
}

/// Whether any resolved import is waiting for a Python host.
pub(super) fn needs_python(m: &ImportMap) -> bool {
    m.values()
        .any(|r| r.as_ref().is_err_and(|e| e.contains(NEEDS_PYTHON)))
}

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

/// The imports a cell's source makes: `(path, [(name, local name)])`.
fn imports_with_locals(src: &str) -> Vec<(String, Vec<(String, String)>)> {
    theorize_expr::parse_cell(src)
        .0
        .into_iter()
        .filter_map(|s| match s {
            theorize_expr::Stmt::Import { path, names, .. } => Some((path, names)),
            _ => None,
        })
        .collect()
}

/// The imports a cell's source makes: `(path, imported names)`.
pub(super) fn imports_in(src: &str) -> Vec<(String, Vec<String>)> {
    imports_with_locals(src)
        .into_iter()
        .map(|(p, names)| (p, names.into_iter().map(|(n, _)| n).collect()))
        .collect()
}

/// Cells an import can run: native and Python ones.
fn runnable(lang: &CellLang) -> bool {
    matches!(lang, CellLang::Th | CellLang::Python)
}

/// A library's cells being evaluated: its own params and objects so far.
struct LibEnv<'a> {
    moved: &'a BTreeMap<String, ParamValue>,
    params: BTreeMap<String, ParamValue>,
    objects: BTreeMap<String, Value>,
    imports: ImportMap,
    /// Sliders the library's Python declared: `th.param` objects in its namespace.
    py_params: BTreeSet<String>,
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

/// A Python object a library cell defined.
struct PyObject {
    value: Value,
    info: ObjectInfo,
    binding: HostBinding,
    backend: String,
}

impl Engine {
    /// Resolve every import in a cell's source. `into` is the library whose cell this
    /// is (its key), or `None` for the importing scratchpad itself: imported Python
    /// objects are put in that namespace.
    pub(super) fn resolve_imports(
        &self,
        root: &Root,
        src: &str,
        into: Option<&str>,
        cx: &mut ImportCtx,
    ) -> ImportMap {
        let mut out = ImportMap::new();
        for (path, names) in imports_with_locals(src) {
            let r = self.eval_library(root, &path, &names, into, cx);
            out.insert((path, names.into_iter().map(|(n, _)| n).collect()), r);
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
        wanted: &[(String, String)],
        into: Option<&str>,
        cx: &mut ImportCtx,
    ) -> std::result::Result<Imported, String> {
        let (loc, text) = self.library_text(root, path)?;
        if cx.stack.contains(&loc.key) {
            let mut chain: Vec<&str> = cx.stack.iter().map(String::as_str).collect();
            chain.push(&loc.key);
            return Err(format!(
                "These scratchpads import each other in a circle: {}",
                chain.join(" → ")
            ));
        }
        cx.deps.insert(loc.key.clone());
        let mut lib = DocState::new(text.clone(), docs::index(&loc.rel, &text));
        analyse(&mut lib);

        // The cells the wanted names need, following what they read.
        let mut need: BTreeSet<CellId> = BTreeSet::new();
        let mut python: Option<String> = None;
        let mut todo: Vec<(String, Option<String>)> =
            wanted.iter().map(|(n, _)| (n.clone(), None)).collect();
        while let Some((name, via)) = todo.pop() {
            let Some(cell_id) = lib.definer.get(&name).cloned() else {
                if via.is_none() {
                    let mut have: Vec<&str> = lib
                        .definer
                        .iter()
                        .filter(|(_, c)| lib.cell(c).is_some_and(|c| runnable(&c.lang)))
                        .map(|(n, _)| n.as_str())
                        .collect();
                    have.sort_unstable();
                    return Err(if have.is_empty() {
                        format!("`{path}` doesn't define `{name}`: it has no definitions")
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
            if !runnable(&cell.lang) {
                continue;
            }
            if cell.lang == CellLang::Python && python.is_none() {
                python = Some(via.clone().unwrap_or_else(|| name.clone()));
            }
            if need.insert(cell_id.clone()) {
                for r in lib.analysis[&cell_id].reads.iter() {
                    todo.push((r.clone(), Some(via.clone().unwrap_or_else(|| name.clone()))));
                }
            }
        }
        if let Some(name) = &python {
            if let Root::Library(lib_name) = &loc.root
                && !self.library_allows_python(lib_name)
            {
                return Err(format!(
                    "`{name}` in `{path}` is defined in Python, and the library `{lib_name}` isn't allowed to run Python on this computer. Allow it in Libraries (⌘K), or with `theorize library allow-python {lib_name}`, if you trust its code"
                ));
            }
            if !self.python_new_code {
                return Err(format!(
                    "`{name}` in `{path}` is defined in Python, and the agent has no `run` permission"
                ));
            }
            if cx.host.is_none() {
                return Err(NEEDS_PYTHON.to_owned());
            }
        }
        let need: Vec<CellId> = need.into_iter().collect();
        let order = plan(&lib, &need, false);
        if order.len() < need.len() {
            return Err(format!(
                "`{path}` has cells that depend on each other in a circle; fix that there first"
            ));
        }

        cx.stack.push(loc.key.clone());
        let r = self.run_library_cells(&lib, &loc, path, &order, wanted, into, cx);
        cx.stack.pop();
        r
    }

    /// Run a library's planned cells and collect what `wanted` names.
    #[allow(clippy::too_many_arguments)]
    fn run_library_cells(
        &self,
        lib: &DocState,
        loc: &super::libraries::Located,
        path: &str,
        order: &[CellId],
        wanted: &[(String, String)],
        into: Option<&str>,
        cx: &mut ImportCtx,
    ) -> std::result::Result<Imported, String> {
        let moved = cx.moved;
        let mut env = LibEnv {
            moved,
            params: BTreeMap::new(),
            objects: BTreeMap::new(),
            imports: ImportMap::new(),
            py_params: BTreeSet::new(),
        };
        let mut out = Imported::default();
        let mut py: BTreeMap<String, PyObject> = BTreeMap::new();
        // Names that are Python objects in the library's namespace (not values to bind).
        let mut in_ns: BTreeSet<String> = BTreeSet::new();
        // Once one Python cell really ran, the later ones run again too.
        let mut force = false;
        for cell_id in order {
            let cell = lib.cell(cell_id).expect("planned cells exist");
            let src = cell.source.clone();
            if cell.lang == CellLang::Python {
                let host = cx.host.clone().expect("checked before planning");
                let done = self.run_library_python(
                    &host, lib, loc, cell_id, &src, &mut env, &in_ns, force, &mut out,
                )?;
                if done["cached"] != true {
                    force = true;
                }
                if done["status"] != "ok" {
                    let e: Option<ErrorInfo> = serde_json::from_value(done["error"].clone()).ok();
                    let (name, msg, line) = e
                        .map(|e| (e.name, e.message, e.line))
                        .unwrap_or_else(|| ("Error".into(), "the cell failed".into(), None));
                    let line = line
                        .map(|l| format!(", line {l} of its cell"))
                        .unwrap_or_default();
                    return Err(format!("In `{path}` (Python{line}): {name}: {msg}"));
                }
                let described: Vec<Json> = done["objects"].as_array().cloned().unwrap_or_default();
                for d in described {
                    let Some(name) = d["name"].as_str().map(str::to_owned) else {
                        continue;
                    };
                    let (value, info, binding, backend) =
                        host_value_in(&env, &|n| env.params.contains_key(n), &host, &d);
                    if binding.opaque {
                        env.objects.remove(&name);
                    } else {
                        env.objects.insert(name.clone(), value.clone());
                    }
                    in_ns.insert(name.clone());
                    py.insert(
                        name,
                        PyObject {
                            value,
                            info,
                            binding,
                            backend,
                        },
                    );
                }
                continue;
            }
            env.imports = self.resolve_imports(&loc.root, &src, Some(&loc.key), cx);
            let eval = native::run_cell(&src, &env);
            if let Some(e) = eval.error {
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
            let exported = cx.exported.get(&loc.key);
            for o in eval.objects {
                if exported.is_some_and(|e| e.contains(&o.name)) {
                    // Imported from Python: it lives in this library's namespace too.
                    in_ns.insert(o.name.clone());
                } else {
                    in_ns.remove(&o.name);
                    py.remove(&o.name);
                }
                env.objects.insert(o.name, o.value);
            }
        }
        let mut export: Vec<(String, String)> = Vec::new();
        for (name, local) in wanted {
            if let Some(p) = py.remove(name) {
                out.values.insert(name.clone(), p.value.clone());
                export.push((name.clone(), local.clone()));
                match into {
                    None => {
                        cx.bound.insert(
                            local.clone(),
                            PyBound {
                                binding: p.binding,
                                info: p.info,
                                backend: p.backend,
                            },
                        );
                    }
                    Some(k) => {
                        cx.exported
                            .entry(k.to_owned())
                            .or_default()
                            .insert(local.clone());
                    }
                }
            } else if let Some(v) = env.objects.get(name) {
                out.values.insert(name.clone(), v.clone());
            } else if !env.params.contains_key(name) {
                return Err(format!("`{path}` didn't produce `{name}`"));
            }
        }
        if !export.is_empty()
            && let Some(host) = &cx.host
        {
            hosts::lock(host)
                .send(
                    &json!({ "type": "lib.export", "key": loc.key, "into": into, "names": export }),
                    &[],
                )
                .map_err(|e| format!("the Python host stopped: {e}"))?;
        }
        Ok(out)
    }

    /// Run one of a library's Python cells on the importer's host (or reuse its last
    /// result): returns the host's report. Sliders it declares join `out`.
    #[allow(clippy::too_many_arguments)]
    fn run_library_python(
        &self,
        host: &SharedHost,
        lib: &DocState,
        loc: &super::libraries::Located,
        cell_id: &CellId,
        src: &str,
        env: &mut LibEnv,
        in_ns: &BTreeSet<String>,
        force: bool,
        out: &mut Imported,
    ) -> std::result::Result<Json, String> {
        let a = &lib.analysis[cell_id];
        // Cell ids are new each time the library is read: name the cell by its place.
        let nth = lib.cells().position(|c| &c.id == cell_id).unwrap_or(0) + 1;
        let mut bind = serde_json::Map::new();
        for r in &a.reads {
            if in_ns.contains(r) || env.py_params.contains(r) {
                continue; // already a Python object in the library's namespace
            }
            if let Some(v) = env.params.get(r) {
                bind.insert(r.clone(), serde_json::to_value(v).unwrap_or(Json::Null));
            } else if let Some(v) = env.objects.get(r) {
                bind.insert(r.clone(), value_to_host(r, v, ""));
            }
        }
        let bind = Json::Object(bind);
        let fp = docs::sha256_hex(format!("{src}\u{0}{bind}").as_bytes());
        let host_err = |e: crate::error::Error| format!("the Python host stopped: {e}");
        let mut h = hosts::lock(host);
        h.send(
            &json!({ "type": "lib.exec", "key": loc.key, "cell": format!("{}#{nth}", loc.key),
                     "source": src, "defines": a.defines, "bind": bind, "fp": fp, "force": force }),
            &[],
        )
        .map_err(host_err)?;
        let mut declare = |msg: &Json| -> std::result::Result<f64, String> {
            let decl = param_decl(msg)?;
            let v = env
                .moved
                .get(&decl.name)
                .filter(|v| native::param_in_domain(v, &decl.domain))
                .cloned()
                .unwrap_or_else(|| decl.default.clone());
            env.params.insert(decl.name.clone(), v.clone());
            env.py_params.insert(decl.name.clone());
            out.param_values.insert(decl.name.clone(), v.clone());
            if !out.params.iter().any(|p| p.name == decl.name) {
                out.params.push(decl);
            }
            Ok(v.as_f64().unwrap_or(f64::NAN))
        };
        loop {
            let (msg, _) = h.recv().map_err(host_err)?;
            match msg["type"].as_str().unwrap_or("") {
                "param.declare" => {
                    let reply = match declare(&msg) {
                        Ok(v) => json!({ "type": "param.declare.reply", "pid": null, "value": v }),
                        Err(e) => json!({ "type": "param.declare.reply", "error": e }),
                    };
                    h.send(&reply, &[]).map_err(host_err)?;
                }
                "query" => {
                    h.send(
                        &json!({ "type": "query.reply", "error": "queries aren't available while a library is being imported" }),
                        &[],
                    )
                    .map_err(host_err)?;
                }
                "lib.exec.done" => {
                    // A reused result: the sliders it declared, again.
                    for d in msg["declared"].as_array().into_iter().flatten() {
                        declare(d)?;
                    }
                    return Ok(msg);
                }
                _ => {} // printed output: a library's prints aren't shown here
            }
        }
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
        self.rerun_importers_of(&BTreeSet::from([path]), Some(changed))
    }

    /// Re-run the cells of open scratchpads (but `except`) that import from any of
    /// `keys` (import paths as the workspace names them: `lib/x`, `my/hopf`).
    pub(super) fn rerun_importers_of(
        &mut self,
        keys: &BTreeSet<String>,
        except: Option<&DocId>,
    ) -> Result<()> {
        let targets: Vec<(DocId, Vec<CellId>)> = self
            .docs
            .iter()
            .filter(|(id, _)| Some(*id) != except)
            .filter_map(|(id, st)| {
                let cells: Vec<CellId> = st
                    .cells()
                    .filter(|c| {
                        c.lang == CellLang::Th
                            && (st
                                .import_deps
                                .get(&c.id)
                                .is_some_and(|d| d.iter().any(|k| keys.contains(k)))
                                || imports_in(&c.source).iter().any(|(p, _)| keys.contains(p)))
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
