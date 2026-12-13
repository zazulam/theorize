//! Python cells: running them on the document's host, registering what they define,
//! and keeping host objects reactive (technical design §6.2, §7).
//!
//! A Python object gets a **native shadow** when the host can describe it in `th`
//! syntax (numbers, small arrays, functions the tracer could follow). The engine then
//! answers queries itself and re-evaluates the shadow when a param moves, so dragging a
//! slider never re-runs the cell. Objects without a native form are either host
//! functions (the native maths calls back into Python for values) or opaque (queries go
//! to the host).

use super::*;
use crate::hosts::{self, HostCall, HostProc, SharedHost, Watchdog};
use crate::pyenv;
use serde_json::{Value as Json, json};
use std::sync::Mutex;
use theorize_native::{FuncDef, FuncKind, HostFn, ObjectInfo};
use theorize_schema::records::CheckStatus;
use theorize_schema::session::{Fact, HostState, ParamDomain, ParamKind, Region, Scale, TypeRef};

/// What the engine keeps about an object defined by a Python cell.
pub(super) struct HostBinding {
    /// No native value: native code can't use it; queries go to the host.
    pub opaque: bool,
    /// The native form, re-evaluated when one of `param_deps` moves.
    pub shadow: Option<String>,
    /// Params the value depends on without re-running its cell.
    pub param_deps: BTreeSet<String>,
    /// Params the host read while evaluating the object for queries.
    pub reads: Arc<Mutex<BTreeSet<String>>>,
    /// For big arrays and datasets: the host query that returns the data as a matrix,
    /// fetched (in binary) when a native query needs it.
    pub materialize: Option<String>,
    /// The fetched matrix.
    pub matrix: Mutex<Option<Value>>,
    /// Queries the host answers better than the native shadow (GAP's exact character
    /// table for a Sage group); the shadow answers if the host fails.
    pub prefer_host: Vec<String>,
}

/// A JSON array of strings, in order.
fn list(v: &Json) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}

type Exec = (ExecStatus, Vec<CellOutput>, Vec<ObjectId>);

fn strs(v: &Json) -> BTreeSet<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect()
}

fn error_out(cell: &CellId, name: &str, message: String, hint: Option<&str>) -> CellOutput {
    CellOutput::Error {
        error: ErrorInfo {
            name: name.into(),
            message,
            traceback: vec![],
            cell: Some(cell.clone()),
            line: None,
            hint: hint.map(str::to_owned),
        },
    }
}

impl Engine {
    /// The interrupt handle for running cells (usable without the engine lock).
    pub fn interrupter(&self) -> crate::hosts::Interrupter {
        self.interrupter.clone()
    }

    /// The document's host, if one is running.
    pub fn host_info(&self, doc: &DocId) -> Option<theorize_schema::session::HostInfo> {
        self.hosts.get(doc).map(|h| hosts::lock(h).info.clone())
    }

    /// Forget a host that has exited (its namespace is gone).
    pub(super) fn check_host(&mut self, doc: &DocId) {
        let dead = self
            .hosts
            .get(doc)
            .is_some_and(|h| hosts::lock(h).is_dead());
        if dead {
            self.forget_host(doc);
        }
    }

    fn forget_host(&mut self, doc: &DocId) {
        if let Some(h) = self.hosts.remove(doc) {
            let info = {
                let mut p = hosts::lock(&h);
                p.info.state = HostState::Dead;
                p.info.clone()
            };
            self.emit(EngineMsg::HostStateMsg { host: info });
        }
        self.interrupter.forget(doc);
        if let Some(st) = self.docs.get_mut(doc) {
            st.host_ran.clear();
        }
    }

    /// Stop the document's host; the next Python run starts a fresh one.
    pub fn stop_host(&mut self, doc: &DocId) {
        if let Some(h) = self.hosts.get(doc) {
            hosts::lock(h).shutdown();
        }
        self.forget_host(doc);
    }

    /// Start (or reuse) the document's host. Setup progress goes to `outputs`.
    pub(super) fn ensure_host(
        &mut self,
        doc: &DocId,
        outputs: &mut Vec<CellOutput>,
    ) -> Result<SharedHost> {
        self.check_host(doc);
        if let Some(h) = self.hosts.get(doc) {
            return Ok(h.clone());
        }
        let mut notes = Vec::new();
        let env = pyenv::ensure(&self.ws, &mut |m| notes.push(m.to_owned()))?;
        outputs.extend(notes.iter().map(|n| text_out(n)));
        let pkg = pyenv::host_package(&self.ws.state_dir())?;
        let mut proc = HostProc::spawn(&env, &pkg, &self.ws.root, doc)?;
        let shm = self.ws.state_dir().join("shm");
        proc.send(
            &json!({ "type": "init", "doc": doc, "root": self.ws.root, "shm": shm,
                     "params": self.param_values_json(doc) }),
            &[],
        )?;
        self.interrupter.register(doc, proc.pid());
        self.emit(EngineMsg::HostStateMsg {
            host: proc.info.clone(),
        });
        if let Some(st) = self.docs.get_mut(doc) {
            st.host_ran.clear();
        }
        let h = Arc::new(Mutex::new(proc));
        self.hosts.insert(doc.clone(), h.clone());
        Ok(h)
    }

    pub(super) fn param_values_json(&self, doc: &DocId) -> Json {
        let mut m = serde_json::Map::new();
        if let Some(st) = self.docs.get(doc) {
            for (n, p) in &st.params {
                let v = match (&p.param.kind, &p.param.value) {
                    (ParamKind::Int, ParamValue::Number(x)) => json!(x.round() as i64),
                    (_, v) => serde_json::to_value(v).unwrap_or(Json::Null),
                };
                m.insert(n.clone(), v);
            }
        }
        Json::Object(m)
    }

    /// Send current param values to the document's host, if it runs.
    pub(super) fn push_param_values(&mut self, doc: &DocId) {
        let values = self.param_values_json(doc);
        if let Some(h) = self.hosts.get(doc) {
            let _ = hosts::lock(h).send(&json!({ "type": "param.values", "values": values }), &[]);
        }
    }

    /// Allow or refuse Python code that hasn't run yet (see [`Engine`]'s agent gate):
    /// with `false`, only cells that already ran in this host, unchanged, may run again.
    pub fn allow_new_python(&mut self, allow: bool) {
        self.python_new_code = allow;
    }

    /// Run one Python cell on the document's host.
    pub(super) fn exec_python(
        &mut self,
        doc: &DocId,
        cell: &CellBlock,
        run: &RunId,
    ) -> Result<Exec> {
        let mut outputs = Vec::new();
        if !self.python_new_code {
            let st = &self.docs[doc];
            let known = st.host_ran.contains(&cell.id)
                && st.last_run_hash.get(&cell.id)
                    == Some(&docs::sha256_hex(cell.source.as_bytes()));
            if !known {
                outputs.push(text_out(
                    "skipped: this Python code hasn't run yet, and the agent has no `run` permission (run it yourself, or set `[agents] run = \"allowed\"`)",
                ));
                return Ok((ExecStatus::Skipped, outputs, vec![]));
            }
        }
        let host = match self.ensure_host(doc, &mut outputs) {
            Ok(h) => h,
            Err(e) => {
                outputs.push(error_out(
                    &cell.id,
                    "HostUnavailable",
                    e.to_string(),
                    Some("native (`th`) cells still run without Python"),
                ));
                return Ok((ExecStatus::Error, outputs, vec![]));
            }
        };
        let defines = self.docs[doc]
            .analysis
            .get(&cell.id)
            .map(|a| a.defines.clone())
            .unwrap_or_default();
        let inputs = self.native_inputs(doc, &cell.id);
        let sent = (|| -> Result<u32> {
            let mut h = hosts::lock(&host);
            if !inputs.is_empty() {
                h.send(&json!({ "type": "bind", "values": inputs }), &[])?;
            }
            h.send(
                &json!({ "type": "exec", "cell": cell.id, "source": cell.source, "defines": defines }),
                &[],
            )?;
            h.info.state = HostState::Busy;
            Ok(h.pid())
        })();
        let pid = match sent {
            Ok(p) => p,
            Err(e) => return Ok(self.host_failed(doc, &cell.id, e, outputs)),
        };
        let _watchdog = cell
            .options
            .timeout_s
            .filter(|t| *t > 0.0)
            .map(|t| Watchdog::start(pid, std::time::Duration::from_secs_f64(t)));

        let mut declared: BTreeSet<String> = BTreeSet::new();
        let done = loop {
            let r = hosts::lock(&host).recv();
            let (msg, _frames) = match r {
                Ok(m) => m,
                Err(e) => return Ok(self.host_failed(doc, &cell.id, e, outputs)),
            };
            match msg["type"].as_str().unwrap_or("") {
                "exec.output" => {
                    if let Ok(out) = serde_json::from_value::<CellOutput>(msg["output"].clone()) {
                        self.emit(EngineMsg::CellOutputMsg {
                            doc: doc.clone(),
                            cell: cell.id.clone(),
                            output: out.clone(),
                        });
                        push_output(&mut outputs, out);
                    }
                }
                "param.declare" => {
                    let reply = self.declare_param(doc, &cell.id, &msg);
                    if reply.get("error").is_none() {
                        declared.insert(msg["name"].as_str().unwrap_or("").to_owned());
                    }
                    if let Err(e) = hosts::lock(&host).send(&reply, &[]) {
                        return Ok(self.host_failed(doc, &cell.id, e, outputs));
                    }
                }
                "query" => {
                    let (reply, frames) = self.answer_host_query(doc, &msg);
                    let refs: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
                    if let Err(e) = hosts::lock(&host).send(&reply, &refs) {
                        return Ok(self.host_failed(doc, &cell.id, e, outputs));
                    }
                }
                "exec.done" => break msg,
                _ => {}
            }
        };
        hosts::lock(&host).info.state = HostState::Idle;
        self.finish_python(doc, cell, run, &host, done, declared, outputs)
    }

    fn host_failed(
        &mut self,
        doc: &DocId,
        cell: &CellId,
        e: Error,
        mut outputs: Vec<CellOutput>,
    ) -> Exec {
        self.forget_host(doc);
        outputs.push(error_out(
            cell,
            "HostDied",
            e.to_string(),
            Some("the Python process stopped (a crash, or it was killed after a timeout); the next run starts a fresh one"),
        ));
        (ExecStatus::Error, outputs, vec![])
    }

    /// Register what a finished Python cell reported.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn finish_python(
        &mut self,
        doc: &DocId,
        cell: &CellBlock,
        run: &RunId,
        host: &SharedHost,
        done: Json,
        declared: BTreeSet<String>,
        mut outputs: Vec<CellOutput>,
    ) -> Result<Exec> {
        let ok = done["status"] == "ok";
        let prov = self.provenance();
        {
            let st = self.docs.get_mut(doc).expect("doc open");
            st.py_reads
                .insert(cell.id.clone(), strs(&done["paramReads"]));
            st.host_ran.insert(cell.id.clone());
            if ok {
                // Params this cell used to declare but no longer does.
                st.params
                    .retain(|n, p| p.param.owner.cell != cell.id || declared.contains(n));
            }
        }

        // Objects.
        let mut defined = Vec::new();
        let mut keep: Vec<String> = Vec::new();
        for d in done["objects"].as_array().cloned().unwrap_or_default() {
            let Some(name) = d["name"].as_str().map(str::to_owned) else {
                continue;
            };
            let (value, info, binding, backend) = self.host_value(doc, host, &d);
            keep.push(name.clone());
            let st = self.docs.get_mut(doc).expect("doc open");
            let hid = hosts::lock(host).info.id.clone();
            defined.push(upsert_object(
                st,
                &self.events,
                NewObject {
                    doc,
                    cell: &cell.id,
                    run,
                    name,
                    line: 1,
                    value,
                    info,
                    home: ObjectHome::Host(hid),
                    backend: &backend,
                    host: Some(binding),
                },
            ));
        }
        let st = self.docs.get_mut(doc).expect("doc open");
        let keep_refs: BTreeSet<&str> = keep.iter().map(String::as_str).collect();
        remove_stale(st, &self.events, &cell.id, &keep_refs);

        // Claims. If the cell failed, claims it didn't reach stay, marked as errors.
        let mut checks: Vec<native::CheckEval> = done["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(check_eval)
            .collect();
        let error: Option<ErrorInfo> = (!ok)
            .then(|| serde_json::from_value::<ErrorInfo>(done["error"].clone()).ok())
            .flatten();
        if let Some(err) = &error {
            let reported: BTreeSet<String> = checks.iter().map(|c| c.expr.clone()).collect();
            for c in st.checks.values().filter(|c| c.cell == cell.id) {
                if !reported.contains(&c.expr) {
                    checks.push(native::CheckEval {
                        label: c.label.clone(),
                        expr: c.expr.clone(),
                        status: CheckStatus::Error,
                        lhs: None,
                        rhs: None,
                        err: None,
                        tol: c.tol,
                        message: Some(format!(
                            "the cell stopped before this claim: {}: {}",
                            err.name, err.message
                        )),
                        anchors: c.anchors.clone(),
                        assume: c.assume,
                    });
                }
            }
        }
        register_checks(
            st,
            &self.events,
            &self.records,
            &prov,
            doc,
            &cell.id,
            run,
            checks,
            &mut outputs,
        )?;
        if let Some(v) = done.get("value").filter(|v| !v.is_null()) {
            outputs.push(CellOutput::Value {
                repr: v["repr"].as_str().unwrap_or("").to_owned(),
                latex: v["latex"].as_str().map(str::to_owned),
                oid: None,
            });
        }
        let status = match error {
            Some(err) => {
                outputs.push(CellOutput::Error {
                    error: ErrorInfo {
                        cell: Some(cell.id.clone()),
                        ..err
                    },
                });
                ExecStatus::Error
            }
            None if !ok => {
                outputs.push(error_out(&cell.id, "Error", "the cell failed".into(), None));
                ExecStatus::Error
            }
            None => ExecStatus::Ok,
        };
        Ok((status, outputs, defined))
    }

    /// `param.declare` from the host: register the param, reply with its value.
    pub(super) fn declare_param(&mut self, doc: &DocId, cell: &CellId, msg: &Json) -> Json {
        let reply = |e: String| json!({ "type": "param.declare.reply", "error": e });
        let decl = match param_decl(msg) {
            Ok(d) => d,
            Err(e) => return reply(e),
        };
        if let Some(other) = self.docs[doc].params.get(&decl.name)
            && &other.param.owner.cell != cell
        {
            return reply(format!(
                "`{}` is already a param declared in another cell",
                decl.name
            ));
        }
        let st = self.docs.get_mut(doc).expect("doc open");
        let p = upsert_param(st, &self.events, doc, cell, decl);
        json!({ "type": "param.declare.reply", "pid": p.id, "value": p.value.as_f64() })
    }

    /// Native values a Python cell reads (numbers, vectors, matrices; others as handles).
    fn native_inputs(&self, doc: &DocId, cell: &CellId) -> serde_json::Map<String, Json> {
        let st = &self.docs[doc];
        let mut out = serde_json::Map::new();
        let Some(a) = st.analysis.get(cell) else {
            return out;
        };
        for n in &a.reads {
            if let Some(p) = st.params.get(n) {
                let native_owner =
                    st.cell(&p.param.owner.cell).map(|c| c.lang.clone()) == Some(CellLang::Th);
                if native_owner {
                    out.insert(
                        n.clone(),
                        serde_json::to_value(&p.param.value).unwrap_or(Json::Null),
                    );
                }
            } else if let Some(e) = st.objects.get(n)
                && e.host.is_none()
            {
                out.insert(n.clone(), value_to_host(n, &e.value, &e.record.summary));
            }
        }
        out
    }

    /// Value, info and binding for an object the host described.
    fn host_value(
        &self,
        doc: &DocId,
        host: &SharedHost,
        d: &Json,
    ) -> (Value, ObjectInfo, HostBinding, String) {
        let st = &self.docs[doc];
        host_value_in(&DocEnvRef { st }, &|n| st.params.contains_key(n), host, d)
    }

    /// Re-evaluate Python objects that depend on a moved param (outside `skip` cells,
    /// which re-run anyway). Returns the names whose version changed.
    pub(super) fn bump_host_objects(
        &mut self,
        doc: &DocId,
        param: &str,
        skip: &BTreeSet<CellId>,
    ) -> BTreeSet<String> {
        let Some(st) = self.docs.get(doc) else {
            return BTreeSet::new();
        };
        let names: Vec<String> = st
            .objects
            .iter()
            .filter(|(_, e)| {
                !skip.contains(&e.record.provenance.cell)
                    && e.host.as_ref().is_some_and(|h| {
                        h.param_deps.contains(param)
                            || h.reads
                                .lock()
                                .unwrap_or_else(|x| x.into_inner())
                                .contains(param)
                    })
            })
            .map(|(n, _)| n.clone())
            .collect();
        let mut bumped = BTreeSet::new();
        for n in names {
            let st = &self.docs[doc];
            let e = &st.objects[&n];
            let fresh = e
                .host
                .as_ref()
                .and_then(|h| h.shadow.as_deref())
                .and_then(|src| shadow(&DocEnvRef { st }, src, &n, &Json::Null).ok());
            let st = self.docs.get_mut(doc).expect("doc open");
            let e = st.objects.get_mut(&n).expect("listed");
            if let Some(o) = fresh {
                e.value = o.value;
                e.record.facts = o.info.facts;
                e.record.summary = if matches!(e.value, Value::Func(_)) {
                    format!("{} · from Python", o.info.summary)
                } else {
                    o.info.summary
                };
            }
            e.record.version += 1;
            let rec = e.record.clone();
            self.emit(EngineMsg::ObjectUpsert { object: rec });
            bumped.insert(n);
        }
        bumped
    }

    /// The host half of a query on an opaque object (`model.summary`, …).
    pub(super) fn host_query(
        &mut self,
        doc: &DocId,
        name: &str,
        kind: &str,
        args: &Json,
    ) -> Result<native::Answer> {
        let host = self.hosts.get(doc).cloned().ok_or_else(|| {
            Error::Query(format!(
                "`{name}` lives in Python, and the host is not running; run its cell"
            ))
        })?;
        let mut h = hosts::lock(&host);
        let id = h.next_id();
        h.send(
            &json!({ "type": "eval", "id": id, "name": name, "kind": kind, "args": args }),
            &[],
        )?;
        loop {
            let (msg, frames) = h.recv()?;
            if msg["type"] != "eval.result" || msg["id"] != id {
                continue;
            }
            if msg["ok"] != true {
                return Err(Error::Query(
                    msg["error"]
                        .as_str()
                        .unwrap_or("host query failed")
                        .to_owned(),
                ));
            }
            return Ok(native::Answer {
                payload: msg["payload"].clone(),
                buffers: vec![],
                frames,
                warnings: vec![],
            });
        }
    }

    /// The matrix behind a big array or dataset, fetched from the host once.
    pub(super) fn materialized(&mut self, doc: &DocId, name: &str) -> Result<Option<Value>> {
        let kind = {
            let e = &self.docs[doc].objects[name];
            match e.host.as_ref() {
                Some(h) => {
                    if let Some(v) = h.matrix.lock().unwrap_or_else(|x| x.into_inner()).clone() {
                        return Ok(Some(v));
                    }
                    match &h.materialize {
                        Some(k) => k.clone(),
                        None => return Ok(None),
                    }
                }
                None => return Ok(None),
            }
        };
        let v = self.fetch_matrix(doc, name, &kind)?;
        if let Some(h) = self.docs[doc].objects[name].host.as_ref() {
            *h.matrix.lock().unwrap_or_else(|x| x.into_inner()) = Some(v.clone());
        }
        Ok(Some(v))
    }

    /// Ask the host for `name`'s data as a matrix (binary frames) and build it.
    fn fetch_matrix(&mut self, doc: &DocId, name: &str, kind: &str) -> Result<Value> {
        self.fetch_matrix_with(doc, name, kind, &json!({}))
    }

    pub(super) fn fetch_matrix_with(
        &mut self,
        doc: &DocId,
        name: &str,
        kind: &str,
        args: &Json,
    ) -> Result<Value> {
        let a = self.host_query(doc, name, kind, args)?;
        let r = &a.payload["matrix"];
        let shape: Vec<usize> = r["shape"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_u64().map(|v| v as usize))
            .collect();
        let buf = a
            .frames
            .get(r["buffer"].as_u64().unwrap_or(0) as usize)
            .ok_or_else(|| Error::Query("the host sent no matrix data".into()))?;
        let data: Vec<f64> = buf
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_le_bytes(*c))
            .collect();
        let (rows, cols) = match shape.as_slice() {
            [r, c] => (*r, *c),
            [n] => (*n, 1),
            _ => return Err(Error::Query("the host's matrix has no shape".into())),
        };
        if data.len() != rows * cols {
            return Err(Error::Query("the host's matrix has the wrong size".into()));
        }
        let m = theorize_math::linalg::Matrix::from_fn(rows, cols, |i, j| data[i * cols + j]);
        Ok(Value::Matrix(Arc::new(m)))
    }

    /// `spectrum.hessian` for a model: Lanczos in the host (Hessian–vector products),
    /// the density here (Gauss quadrature, Gaussian broadening).
    pub(super) fn hessian_density(
        &mut self,
        doc: &DocId,
        name: &str,
        args: &Json,
    ) -> Result<native::Answer> {
        let a = self.host_query(doc, name, "model.lanczos", args)?;
        let p = &a.payload;
        let floats = |v: &Json| -> Vec<f64> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(Json::as_f64)
                .collect()
        };
        let tris: Vec<(Vec<f64>, Vec<f64>)> = p["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| (floats(&r["alpha"]), floats(&r["beta"])))
            .collect();
        let sigma = args.get("sigma").and_then(Json::as_f64);
        let grid = args.get("grid").and_then(Json::as_u64).unwrap_or(400) as usize;
        // Ritz values first, to place the grid 5σ past the extremes (tails fade out on log axes).
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for (a, b) in &tris {
            if let Ok(r) = theorize_math::linalg::spectra::gauss_nodes(a, b) {
                for v in r.values {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        let s = sigma.unwrap_or_else(|| (0.01 * (hi - lo)).max(1e-12 * hi.abs().max(1.0)));
        let range = (lo.is_finite() && hi.is_finite()).then_some((lo - 5.0 * s, hi + 5.0 * s));
        let d = theorize_math::linalg::spectra::density_from_tridiagonals_in(
            &tris,
            Some(s),
            range,
            grid.clamp(16, 4000),
        )
        .map_err(|e| Error::Query(e.to_string()))?;
        let lmax = d
            .nodes
            .iter()
            .map(|n| n.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let lmin = d.nodes.iter().map(|n| n.0).fold(f64::INFINITY, f64::min);
        let negative: f64 = d.nodes.iter().filter(|n| n.0 < 0.0).map(|n| n.1).sum();
        // Negative directions that matter at the scale of the spectrum (not round-off-sized ones).
        let significant: f64 = d
            .nodes
            .iter()
            .filter(|n| n.0 < -1e-3 * lmax.abs())
            .map(|n| n.1)
            .sum();
        Ok(native::Answer {
            payload: json!({
                "method": p["method"],
                "x": d.x, "density": d.density, "sigma": d.sigma,
                "nodes": d.nodes.iter().map(|(v, w)| json!([v, w])).collect::<Vec<_>>(),
                "lambda_max": lmax, "lambda_min": lmin, "negative_mass": negative,
                "negative_mass_significant": significant,
                "n": p["n"], "probes": p["probes"], "steps": p["steps"], "trace": p["trace"],
            }),
            buffers: vec![],
            frames: vec![],
            warnings: vec![],
        })
    }

    /// Params a host function read while answering queries become its dependencies.
    pub(super) fn note_host_reads(&mut self, doc: &DocId, name: &str) {
        let Some(st) = self.docs.get_mut(doc) else {
            return;
        };
        let params: BTreeMap<String, ParamId> = st
            .params
            .iter()
            .map(|(n, p)| (n.clone(), p.param.id.clone()))
            .collect();
        let Some(e) = st.objects.get_mut(name) else {
            return;
        };
        let Some(h) = e.host.as_mut() else {
            return;
        };
        let reads: Vec<String> = h
            .reads
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .iter()
            .filter(|r| !h.param_deps.contains(*r))
            .cloned()
            .collect();
        if reads.is_empty() {
            return;
        }
        for r in reads {
            if let Some(pid) = params.get(&r) {
                e.record.deps.push(Dep::Param(pid.clone()));
            }
            h.param_deps.insert(r);
        }
        e.record.deps.sort();
        e.record.deps.dedup();
        let rec = e.record.clone();
        self.emit(EngineMsg::ObjectUpsert { object: rec });
    }

    /// A `th.query(...)` from running Python code.
    pub(super) fn answer_host_query(&mut self, doc: &DocId, msg: &Json) -> (Json, Vec<Vec<u8>>) {
        let fail = |e: String| (json!({ "type": "query.reply", "error": e }), vec![]);
        let target = &msg["target"];
        let value = if let Some(n) = target["name"].as_str() {
            match self.docs[doc].objects.get(n).and_then(ObjectEntry::native) {
                Some(v) => v,
                None => return fail(format!("no object `{n}` the engine can analyse")),
            }
        } else if target["inline"].is_object() {
            let Some(host) = self.hosts.get(doc).cloned() else {
                return fail("no host".into());
            };
            let (v, _, b, _) = self.host_value(doc, &host, &target["inline"]);
            match (&b.materialize, b.opaque) {
                (Some(kind), _) => {
                    let name = target["inline"]["name"].as_str().unwrap_or("").to_owned();
                    match self.fetch_matrix(doc, &name, kind) {
                        Ok(m) => m,
                        Err(e) => return fail(e.to_string()),
                    }
                }
                (None, true) => {
                    return fail(
                        "the engine has no analyses for this kind of Python object".into(),
                    );
                }
                (None, false) => v,
            }
        } else {
            return fail("query needs a target".into());
        };
        let mut args = msg["args"].clone();
        let region: Option<Region> = args
            .as_object_mut()
            .and_then(|o| o.remove("region"))
            .and_then(|r| serde_json::from_value(r).ok());
        let kind = msg["kind"].as_str().unwrap_or("");
        let st = &self.docs[doc];
        match native::query(
            &value,
            kind,
            &args,
            region.as_ref(),
            None,
            &DocEnvRef { st },
        ) {
            Ok(a) => (
                json!({ "type": "query.reply", "payload": a.payload, "buffers": a.buffers, "warnings": a.warnings }),
                a.frames,
            ),
            Err(e) => fail(e),
        }
    }
}

/// Evaluate a native form in the document's environment, checked against sample
/// values from Python (`check`: `{points, values}`, and `check_name`, the object the
/// values belong to). Returns the object called `name`.
/// Value, info and binding for an object the host described; a native form is checked
/// in `env`, and `is_param` says which names are sliders.
pub(super) fn host_value_in(
    env: &dyn Env,
    is_param: &dyn Fn(&str) -> bool,
    host: &SharedHost,
    d: &Json,
) -> (Value, ObjectInfo, HostBinding, String) {
    let name = d["name"].as_str().unwrap_or("?").to_owned();
    let backend = d["backend"].as_str().unwrap_or("python").to_owned();
    let summary = d["summary"].as_str().unwrap_or("").to_owned();
    let mut param_deps: BTreeSet<String> = strs(&d["paramReads"])
        .into_iter()
        .filter(|n| is_param(n))
        .collect();
    let reads = Arc::new(Mutex::new(BTreeSet::new()));
    let mut note: Option<String> = d["traceError"].as_str().map(str::to_owned);

    // 1. A native shadow, checked against values the host computed.
    if let Some(src) = d["native"]["source"].as_str() {
        match shadow(env, src, &name, &d["native"]) {
            Ok(o) => {
                let mut info = o.info;
                if matches!(o.value, Value::Func(_)) {
                    info.summary = format!("{} · from Python", info.summary);
                }
                param_deps.extend(info.reads.iter().filter(|r| is_param(r)).cloned());
                return (
                    o.value,
                    info,
                    HostBinding {
                        opaque: false,
                        shadow: Some(src.to_owned()),
                        param_deps,
                        reads,
                        materialize: None,
                        matrix: Mutex::new(None),
                        prefer_host: list(&d["prefer_host"]),
                    },
                    backend,
                );
            }
            Err(e) => note = Some(e),
        }
    }

    // 2. A host function: native maths, values from Python.
    if let Some(c) = d["callable"].as_object() {
        let fkind = match c.get("kind").and_then(Json::as_str).unwrap_or("real") {
            "field" => ("field", FuncKind::Field),
            "complex" => ("complex", FuncKind::Complex),
            "curve" => ("curve", FuncKind::Curve),
            "map" => ("map", FuncKind::Map),
            _ => ("real", FuncKind::Real),
        };
        let nvars = c.get("nvars").and_then(Json::as_u64).unwrap_or(1) as usize;
        let vars: Vec<String> = c
            .get("vars")
            .and_then(Json::as_array)
            .map(|v| {
                v.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_else(|| (1..=nvars).map(|i| format!("x{i}")).collect());
        let dim = c
            .get("dim")
            .and_then(Json::as_u64)
            .map(|d| d as usize)
            .unwrap_or(match fkind.1 {
                FuncKind::Real => 1,
                FuncKind::Complex => 2,
                FuncKind::Curve => 2,
                _ => nvars,
            });
        let call = HostCall {
            host: host.clone(),
            name: d["hostName"].as_str().unwrap_or(&name).to_owned(),
            fkind: fkind.0,
            nvars,
            reads: reads.clone(),
        };
        let def = FuncDef::hosted(
            &name,
            vars,
            fkind.1,
            HostFn {
                eval: Arc::new(call),
                dim: if fkind.1 == FuncKind::Complex { 2 } else { dim },
            },
        );
        let value = Value::Func(Arc::new(def));
        let mut info = native::describe_value(&name, &value, BTreeSet::new());
        info.summary = summary;
        if let Some(n) = note {
            info.facts.push(Fact {
                key: "native".into(),
                label: "native form".into(),
                value: json!(format!("none, evaluated in Python ({n})")),
                latex: None,
                confidence: theorize_schema::session::Confidence::Exact,
                tol: None,
            });
        }
        return (
            value,
            info,
            HostBinding {
                opaque: false,
                shadow: None,
                param_deps,
                reads,
                materialize: None,
                matrix: Mutex::new(None),
                prefer_host: list(&d["prefer_host"]),
            },
            backend,
        );
    }

    // 3. Opaque: metadata here, value in Python.
    let info = ObjectInfo {
        ty: serde_json::from_value::<TypeRef>(d["type"].clone())
            .unwrap_or_else(|_| TypeRef::new("PythonObject")),
        summary: summary.clone(),
        latex: d["latex"].as_str().map(str::to_owned),
        facts: serde_json::from_value(d["facts"].clone()).unwrap_or_default(),
        views: list(&d["views"]),
        queries: list(&d["queries"]),
        reads: BTreeSet::new(),
    };
    (
        Value::Str(summary.into()),
        info,
        HostBinding {
            opaque: true,
            shadow: None,
            param_deps,
            reads,
            materialize: d["materialize"].as_str().map(str::to_owned),
            matrix: Mutex::new(None),
            prefer_host: list(&d["prefer_host"]),
        },
        backend,
    )
}

/// The slider a host's `param.declare` asks for.
pub(super) fn param_decl(msg: &Json) -> std::result::Result<native::ParamDecl, String> {
    let name = msg["name"].as_str().unwrap_or("").to_owned();
    let f = |k: &str| msg[k].as_f64().unwrap_or(f64::NAN);
    let (v, lo, hi) = (f("value"), f("lo"), f("hi"));
    if name.is_empty() {
        return Err("a param needs a name".into());
    }
    if !(lo < hi && (lo..=hi).contains(&v)) {
        return Err(format!(
            "`{name}` needs lo < hi and lo ≤ value ≤ hi (got {v} in [{lo}, {hi}])"
        ));
    }
    let int = msg["int"] == true;
    let (kind, domain) = if int {
        (
            ParamKind::Int,
            ParamDomain::Integers {
                lo: lo.ceil() as i64,
                hi: hi.floor() as i64,
            },
        )
    } else {
        let scale = if msg["log"] == true {
            Scale::Log
        } else {
            Scale::Linear
        };
        if scale == Scale::Log && lo <= 0.0 {
            return Err("a log-scale param needs lo > 0".into());
        }
        (
            ParamKind::Real,
            ParamDomain::Interval {
                lo,
                hi,
                scale,
                step: None,
            },
        )
    };
    Ok(native::ParamDecl {
        name,
        kind,
        domain,
        default: ParamValue::Number(if int { v.round() } else { v }),
        from: None,
    })
}

fn shadow(
    env: &dyn Env,
    src: &str,
    name: &str,
    spec: &Json,
) -> std::result::Result<native::NativeObject, String> {
    let ev = native::run_cell(src, env);
    if let Some(e) = ev.error {
        return Err(format!("native form rejected: {}", e.message));
    }
    let check_name = spec["check_name"].as_str().unwrap_or(name);
    let pts = spec["check"]["points"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let vals = spec["check"]["values"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !pts.is_empty()
        && let Some(Value::Func(f)) = ev
            .objects
            .iter()
            .find(|o| o.name == check_name)
            .map(|o| &o.value)
    {
        let flat: Vec<f64> = pts
            .iter()
            .flat_map(|p| p.as_array().cloned().unwrap_or_default())
            .filter_map(|x| x.as_f64())
            .collect();
        let got = f.sample(&flat, pts.len())?;
        let want: Vec<f64> = vals
            .iter()
            .flat_map(|v| v.as_array().cloned().unwrap_or_default())
            .filter_map(|x| x.as_f64())
            .collect();
        if got.len() != want.len() {
            return Err(format!(
                "native form has {} values per point, Python gives {}",
                got.len() / pts.len().max(1),
                want.len() / pts.len().max(1)
            ));
        }
        for (g, w) in got.iter().zip(&want) {
            if (g - w).abs() > 1e-6 * (1.0 + w.abs()) {
                return Err(format!(
                    "traced form disagrees with the Python function ({g} vs {w}); it reads something the tracer can't see"
                ));
            }
        }
    }
    ev.objects
        .into_iter()
        .find(|o| o.name == name)
        .ok_or_else(|| format!("native form did not define `{name}`"))
}

fn check_eval(c: &Json) -> native::CheckEval {
    let s = |k: &str| c[k].as_str().map(str::to_owned);
    native::CheckEval {
        label: s("label").unwrap_or_default(),
        expr: s("expr").unwrap_or_default(),
        status: match c["status"].as_str() {
            Some("pass") => CheckStatus::Pass,
            Some("fail") => CheckStatus::Fail,
            _ => CheckStatus::Error,
        },
        lhs: s("lhs"),
        rhs: s("rhs"),
        err: c["err"].as_f64(),
        tol: c["tol"].as_f64(),
        message: s("message"),
        anchors: Vec::new(),
        assume: false,
    }
}

/// Append output, merging consecutive text on the same stream.
fn push_output(outputs: &mut Vec<CellOutput>, out: CellOutput) {
    if let (
        Some(CellOutput::Text { stream: s0, text }),
        CellOutput::Text {
            stream: s1,
            text: t1,
        },
    ) = (outputs.last_mut(), &out)
        && s0 == s1
    {
        text.push_str(t1);
        return;
    }
    outputs.push(out);
}

/// A native value as the host receives it.
pub(super) fn value_to_host(name: &str, v: &Value, summary: &str) -> Json {
    match v {
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        Value::Real(x) => json!(x),
        Value::Complex(z) => json!({ "kind": "complex", "re": z.re, "im": z.im }),
        Value::Tuple(xs) => {
            json!({ "kind": "tuple", "items": xs.iter().map(|x| value_to_host(name, x, "")).collect::<Vec<_>>() })
        }
        Value::Matrix(m) => json!({ "kind": "matrix", "rows": (0..m.rows())
            .map(|i| (0..m.cols()).map(|j| m.get(i, j).unwrap_or(f64::NAN)).collect::<Vec<_>>())
            .collect::<Vec<_>>() }),
        _ => json!({ "kind": "opaque", "name": name, "summary": summary }),
    }
}

/// Python cells upstream of `order` that haven't run in the current host (a fresh host
/// has an empty namespace).
pub(super) fn unrun_python_ancestors(st: &DocState, order: &[CellId]) -> Vec<CellId> {
    // Python cells, and native cells holding Python objects they imported.
    let is_py = |c: &CellId| {
        st.cell(c).is_some_and(|b| b.lang == CellLang::Python)
            || st
                .objects
                .values()
                .any(|e| &e.record.provenance.cell == c && e.host.is_some())
    };
    if !order.iter().any(is_py) {
        return vec![];
    }
    let planned: BTreeSet<&CellId> = order.iter().collect();
    let mut seen: BTreeSet<CellId> = BTreeSet::new();
    let mut stack: Vec<CellId> = order.iter().filter(|c| is_py(c)).cloned().collect();
    while let Some(c) = stack.pop() {
        for r in st
            .analysis
            .get(&c)
            .map(|a| a.reads.iter())
            .into_iter()
            .flatten()
        {
            if let Some(d) = st.definer.get(r)
                && d != &c
                && seen.insert(d.clone())
            {
                stack.push(d.clone());
            }
        }
    }
    seen.into_iter()
        .filter(|c| is_py(c) && !st.host_ran.contains(c) && !planned.contains(c))
        .collect()
}
