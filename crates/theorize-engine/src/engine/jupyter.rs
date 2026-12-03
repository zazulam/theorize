//! Jupyter host mode (P7): a Jupyter kernel acts as a document's Python host.
//!
//! `%load_ext theorize` then `%theorize attach scratch/notebook.md` in a notebook opens two
//! connections to the workspace's host socket (`.theorize/host.sock`, the host framing):
//!
//! - **host** (`{"type": "hello", …, "attach": {"role": "host", "doc": …, "token": …}}`):
//!   the engine drives it exactly like a host process it started (`exec`, `eval`, `bind`,
//!   …); the kernel answers on a background thread, in the notebook's namespace.
//! - **kernel** (`{"type": "attach", "role": "kernel", …}`): the notebook drives it. Each
//!   executed notebook cell is reported (`kernel.cell`): the engine mirrors it into the
//!   document as a Python cell and records it as a run, so its objects, sliders and claims
//!   appear in Theorize. `th.param` and `th.query` in the notebook go this way too.

use super::*;
use crate::hosts::{self, HostProc};
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Read one framed message (`[u32 hlen][JSON][u32 n][u64 len, bytes]*`).
pub fn read_frame(r: &mut impl Read) -> std::io::Result<(Json, Vec<Vec<u8>>)> {
    let mut b4 = [0u8; 4];
    r.read_exact(&mut b4)?;
    let mut h = vec![0u8; u32::from_le_bytes(b4) as usize];
    r.read_exact(&mut h)?;
    let header: Json = serde_json::from_slice(&h)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    r.read_exact(&mut b4)?;
    let mut frames = Vec::new();
    for _ in 0..u32::from_le_bytes(b4) {
        let mut b8 = [0u8; 8];
        r.read_exact(&mut b8)?;
        let mut f = vec![0u8; u64::from_le_bytes(b8) as usize];
        r.read_exact(&mut f)?;
        frames.push(f);
    }
    Ok((header, frames))
}

pub fn write_frame(w: &mut impl Write, header: &Json, frames: &[Vec<u8>]) -> std::io::Result<()> {
    let h = serde_json::to_vec(header).expect("JSON");
    w.write_all(&(h.len() as u32).to_le_bytes())?;
    w.write_all(&h)?;
    w.write_all(&(frames.len() as u32).to_le_bytes())?;
    for f in frames {
        w.write_all(&(f.len() as u64).to_le_bytes())?;
        w.write_all(f)?;
    }
    w.flush()
}

/// IPython magics and shell escapes, commented out so the mirrored cell is plain Python.
fn plain_python(src: &str) -> String {
    src.lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with('%') || t.starts_with('!') {
                format!("# {l}")
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl Engine {
    /// Open (or create) the document at `path` for a kernel; returns its ID.
    fn kernel_document(&mut self, path: &str) -> Result<DocId> {
        let abs = self.ws.resolve(path)?;
        if !abs.exists() {
            let title = std::path::Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().replace(['-', '_'], " "))
                .unwrap_or_default();
            let text = format!(
                "# {title}\n\nThis scratchpad mirrors a Jupyter notebook: each cell the notebook runs appears below, with its objects, sliders and claims.\n\n"
            );
            return self.create_document(path, Some(&text));
        }
        self.open_document(&DocRef::Path {
            path: path.to_owned(),
        })
    }

    /// Make a connected kernel the document's Python host (replacing any host process).
    pub fn attach_host(
        &mut self,
        path: &str,
        r: Box<dyn Read + Send>,
        w: Box<dyn Write + Send>,
        hello: &Json,
    ) -> Result<DocId> {
        let doc = self.kernel_document(path)?;
        if let Some(old) = self.hosts.remove(&doc) {
            hosts::lock(&old).shutdown();
        }
        let mut proc = HostProc::attach(r, w, hello, &self.ws.root, &doc)?;
        let shm = self.ws.state_dir().join("shm");
        proc.send(
            &json!({ "type": "init", "doc": doc, "root": self.ws.root, "shm": shm,
                     "params": self.param_values_json(&doc) }),
            &[],
        )?;
        self.emit(EngineMsg::HostStateMsg {
            host: proc.info.clone(),
        });
        if let Some(st) = self.docs.get_mut(&doc) {
            st.host_ran.clear();
        }
        self.hosts.insert(doc.clone(), Arc::new(Mutex::new(proc)));
        Ok(doc)
    }

    /// A request from a notebook (the kernel connection).
    pub fn kernel_request(&mut self, doc: &DocId, msg: &Json) -> (Json, Vec<Vec<u8>>) {
        let r = match msg["type"].as_str().unwrap_or("") {
            "param.declare" => {
                let cell = msg["cell"]
                    .as_str()
                    .and_then(|c| CellId::parse(c).ok())
                    .unwrap_or_default();
                Ok((self.declare_param(doc, &cell, msg), vec![]))
            }
            "query" => Ok(self.answer_host_query(doc, msg)),
            "kernel.cell" => self.kernel_cell(doc, msg).map(|run| {
                (
                    json!({ "type": "kernel.cell.reply", "run": run.id, "status": run.status }),
                    vec![],
                )
            }),
            t => Err(Error::Protocol(format!("unknown kernel request {t:?}"))),
        };
        r.unwrap_or_else(|e| (json!({ "type": "error", "error": e.to_string() }), vec![]))
    }

    /// Mirror a notebook cell into the document and record what it did as a run.
    fn kernel_cell(&mut self, doc: &DocId, msg: &Json) -> Result<Run> {
        let id = msg["cell"]
            .as_str()
            .and_then(|c| CellId::parse(c).ok())
            .ok_or_else(|| Error::Protocol("kernel.cell needs a cell ID".into()))?;
        let src = plain_python(msg["source"].as_str().unwrap_or(""));
        let src = src.trim_end();
        // 1. The cell in the document: replace its source, or append it.
        let (text, hash, existing) = {
            let st = self
                .docs
                .get(doc)
                .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
            (
                st.text.clone(),
                st.ix.doc.hash.clone(),
                st.cell(&id).map(|c| (c.source.clone(), c.source_range)),
            )
        };
        let edit = match existing {
            Some((old, _)) if old.trim_end() == src => None,
            Some((_, range)) => Some(TextEdit {
                range,
                text: format!("{src}\n"),
            }),
            None => {
                let sep = if text.ends_with("\n\n") || text.is_empty() {
                    ""
                } else if text.ends_with('\n') {
                    "\n"
                } else {
                    "\n\n"
                };
                Some(TextEdit {
                    range: theorize_schema::document::TextRange {
                        start: text.len(),
                        end: text.len(),
                    },
                    text: format!("{sep}```python {{#{id}}}\n{src}\n```\n"),
                })
            }
        };
        if let Some(e) = edit {
            self.edit_document_with(doc, &[e], &hash, Autorun::None)?;
        }
        let cell = self.docs[doc]
            .cell(&id)
            .cloned()
            .ok_or_else(|| Error::Protocol("the mirrored cell did not parse".into()))?;
        let host = self.hosts.get(doc).cloned().ok_or_else(|| {
            Error::Host("the kernel is not attached as this document's host".into())
        })?;

        // 2. A run of that one cell, with what the kernel reported.
        let mut run = Run {
            id: RunId::new(),
            doc: doc.clone(),
            started: now(),
            ended: None,
            status: RunStatus::Running,
            doc_hash: self.docs[doc].ix.doc.hash.clone(),
            provenance: self.provenance(),
            pinned: false,
            label: Some("notebook".into()),
            passed: None,
            failed: None,
        };
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunStarted { run: run.clone() });
        let outputs: Vec<CellOutput> = msg["outputs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| serde_json::from_value(o.clone()).ok())
            .collect();
        let declared: BTreeSet<String> = msg["declared"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect();
        let t0 = Instant::now();
        let (status, outputs, defines) = self.finish_python(
            doc,
            &cell,
            &run.id,
            &host,
            msg["done"].clone(),
            declared,
            outputs,
        )?;
        let exec = CellExecution {
            run: run.id.clone(),
            cell: id.clone(),
            seq: 1,
            status,
            source_hash: docs::sha256_hex(cell.source.as_bytes()),
            duration_ms: msg["duration_ms"]
                .as_f64()
                .unwrap_or(t0.elapsed().as_secs_f64() * 1e3),
            outputs,
            defines,
        };
        self.records.put_execution(&exec)?;
        if let Some(st) = self.docs.get_mut(doc) {
            st.last_run_hash
                .insert(id.clone(), exec.source_hash.clone());
        }
        self.emit(EngineMsg::CellDone {
            doc: doc.clone(),
            execution: exec.clone(),
        });
        run.status = if status == ExecStatus::Error {
            RunStatus::Error
        } else {
            RunStatus::Ok
        };
        run.ended = Some(now());
        let m = history::manifest(
            &self.docs[doc].text,
            &self.params(doc),
            &self.objects(doc),
            &self.checks(doc),
        );
        let (passed, failed) = history::tally(&m);
        run.passed = Some(passed);
        run.failed = Some(failed);
        self.records.put_manifest(&run.id, &m)?;
        self.records.put_run(&run)?;
        self.emit(EngineMsg::RunEnded { run: run.clone() });
        Ok(run)
    }
}

/// Serve `.theorize/host.sock`: kernels attach here (blocking; one thread per connection).
pub fn serve_host_socket(
    engine: Arc<Mutex<Engine>>,
    sock: std::path::PathBuf,
    token: String,
) -> std::io::Result<()> {
    let _ = std::fs::remove_file(&sock);
    let listener = std::os::unix::net::UnixListener::bind(&sock)?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let engine = engine.clone();
            let token = token.clone();
            std::thread::spawn(move || {
                if let Err(e) = host_connection(stream, engine, &token) {
                    tracing::debug!("kernel connection ended: {e}");
                }
            });
        }
    });
    Ok(())
}

fn lock(e: &Arc<Mutex<Engine>>) -> std::sync::MutexGuard<'_, Engine> {
    e.lock().unwrap_or_else(|p| p.into_inner())
}

fn host_connection(
    mut stream: std::os::unix::net::UnixStream,
    engine: Arc<Mutex<Engine>>,
    token: &str,
) -> Result<()> {
    let (hello, _) = read_frame(&mut stream)?;
    let attach = &hello["attach"];
    let refuse = |stream: &mut std::os::unix::net::UnixStream, e: &str| {
        let _ = write_frame(stream, &json!({ "type": "error", "error": e }), &[]);
    };
    if attach["token"].as_str() != Some(token) {
        refuse(
            &mut stream,
            "wrong or missing token (read it from .theorize/engine.token)",
        );
        return Err(Error::Protocol("kernel: bad token".into()));
    }
    let path = attach["doc"].as_str().unwrap_or("notebook.md").to_owned();
    match attach["role"].as_str() {
        Some("host") => {
            let r = stream.try_clone()?;
            let res = lock(&engine).attach_host(
                &path,
                Box::new(r),
                Box::new(stream.try_clone()?),
                &hello,
            );
            match res {
                // The engine now owns the stream (it drives it, under its own lock).
                Ok(_) => Ok(()),
                Err(e) => {
                    refuse(&mut stream, &e.to_string());
                    Err(e)
                }
            }
        }
        Some("kernel") => {
            let doc = match lock(&engine).kernel_document(&path) {
                Ok(d) => d,
                Err(e) => {
                    refuse(&mut stream, &e.to_string());
                    return Err(e);
                }
            };
            write_frame(
                &mut stream,
                &json!({ "type": "attached", "doc": doc, "path": path }),
                &[],
            )?;
            loop {
                let (msg, _) = match read_frame(&mut stream) {
                    Ok(m) => m,
                    Err(_) => return Ok(()),
                };
                let (mut reply, frames) = lock(&engine).kernel_request(&doc, &msg);
                if let Some(id) = msg.get("id") {
                    reply["id"] = id.clone();
                }
                write_frame(&mut stream, &reply, &frames)?;
            }
        }
        _ => {
            refuse(&mut stream, "attach.role must be \"host\" or \"kernel\"");
            Err(Error::Protocol("kernel: bad role".into()))
        }
    }
}
