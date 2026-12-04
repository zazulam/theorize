//! Host processes (technical design §6.1 `hosts`, data model §8.2).
//!
//! One Python host per document, started on its first Python cell. The engine talks to
//! it over the child's stdin/stdout with the engine's binary framing
//! (`[u32 hlen][JSON][u32 n][u64 len, bytes]*`); frames of 1 MB or more go through files
//! in `.theorize/shm/` instead of the pipe. The conversation is synchronous: the engine
//! sends a request and reads until its reply, answering the host's own requests
//! (`param.declare`, `query`) in between.

use crate::error::{Error, Result};
use crate::pyenv::PythonEnv;
use serde_json::{Value as Json, json};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use theorize_native::HostEval;
use theorize_schema::session::{Backend, HostInfo, HostState};
use theorize_schema::{DocId, HostId};

const SHM_MIN: usize = 1 << 20;
const STDERR_LINES: usize = 60;

/// A running host: a child process the engine started, or an attached one (a Jupyter
/// kernel connected over the workspace's host socket).
pub struct HostProc {
    child: Option<Child>,
    w: BufWriter<Box<dyn Write + Send>>,
    r: BufReader<Box<dyn Read + Send>>,
    /// Attached (not ours to kill): shutting down only detaches.
    pub attached: bool,
    pub info: HostInfo,
    shm: PathBuf,
    stderr: Arc<Mutex<VecDeque<String>>>,
    next_id: u64,
    dead: bool,
}

pub type SharedHost = Arc<Mutex<HostProc>>;

impl HostProc {
    /// Start `python -m theorize.host` for a document and wait for its `hello`.
    pub fn spawn(env: &PythonEnv, host_pkg: &Path, root: &Path, doc: &DocId) -> Result<HostProc> {
        let old = std::env::var_os("PYTHONPATH");
        let pythonpath = std::env::join_paths(
            std::iter::once(host_pkg.to_path_buf())
                .chain(old.iter().flat_map(std::env::split_paths)),
        )
        .map_err(|e| Error::Host(format!("PYTHONPATH: {e}")))?;
        let mut cmd = Command::new(&env.python);
        no_window(&mut cmd);
        if let Some(fallback) = openmp_fallback(&env.python) {
            cmd.env("DYLD_FALLBACK_LIBRARY_PATH", fallback);
        }
        let mut child = cmd
            .args(["-X", "utf8", "-u", "-m", "theorize.host"])
            .env("PYTHONPATH", pythonpath)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("THEORIZE_HOST", "1")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Host(format!("could not start {}: {e}", env.python.display())))?;
        let stderr = Arc::new(Mutex::new(VecDeque::new()));
        if let Some(err) = child.stderr.take() {
            let tail = stderr.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(|l| l.ok()) {
                    tracing::debug!(target: "theorize::host", "{line}");
                    let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                    if t.len() == STDERR_LINES {
                        t.pop_front();
                    }
                    t.push_back(line);
                }
            });
        }
        let pid = child.id();
        let w =
            BufWriter::new(Box::new(child.stdin.take().expect("piped")) as Box<dyn Write + Send>);
        let r =
            BufReader::new(Box::new(child.stdout.take().expect("piped")) as Box<dyn Read + Send>);
        let mut h = HostProc {
            child: Some(child),
            attached: false,
            w,
            r,
            info: HostInfo {
                id: HostId::new(),
                language: "python".into(),
                doc: Some(doc.clone()),
                state: HostState::Starting,
                version: String::new(),
                executable: env.python.display().to_string(),
                pid,
                backends: vec![],
            },
            shm: root.join(".theorize/shm"),
            stderr,
            next_id: 0,
            dead: false,
        };
        let (hello, _) = h.recv().map_err(|e| {
            Error::Host(format!(
                "the Python host did not start ({e}). {}",
                h.stderr_tail()
            ))
        })?;
        h.greet(&hello)?;
        Ok(h)
    }

    /// A host that connected to the engine (a Jupyter kernel): `hello` is its first
    /// message, already read.
    pub fn attach(
        r: Box<dyn Read + Send>,
        w: Box<dyn Write + Send>,
        hello: &Json,
        root: &Path,
        doc: &DocId,
    ) -> Result<HostProc> {
        let mut h = HostProc {
            child: None,
            attached: true,
            w: BufWriter::new(w),
            r: BufReader::new(r),
            info: HostInfo {
                id: HostId::new(),
                language: "python".into(),
                doc: Some(doc.clone()),
                state: HostState::Starting,
                version: String::new(),
                executable: String::new(),
                pid: hello["pid"].as_u64().unwrap_or(0) as u32,
                backends: vec![],
            },
            shm: root.join(".theorize/shm"),
            stderr: Arc::new(Mutex::new(VecDeque::new())),
            next_id: 0,
            dead: false,
        };
        h.greet(hello)?;
        Ok(h)
    }

    fn greet(&mut self, hello: &Json) -> Result<()> {
        let h = self;
        if hello["type"] != "hello" {
            return Err(Error::Host(format!(
                "unexpected first message from host: {hello}"
            )));
        }
        if hello["protocol"] != 1 {
            return Err(Error::Host(format!(
                "host protocol {} does not match the engine's (1)",
                hello["protocol"]
            )));
        }
        // Interrupts and kills go to the interpreter itself. On Windows that isn't the
        // process we started when python.exe is a venv launcher, so trust the hello's pid.
        if let Some(pid) = hello["pid"].as_u64().filter(|&p| p > 0) {
            h.info.pid = pid as u32;
        }
        h.info.version = hello["version"].as_str().unwrap_or("?").to_owned();
        if let Some(e) = hello["executable"].as_str() {
            h.info.executable = e.to_owned();
        }
        h.info.backends =
            serde_json::from_value::<Vec<Backend>>(hello["capabilities"]["backends"].clone())
                .unwrap_or_default();
        h.info.state = HostState::Idle;
        Ok(())
    }

    pub fn is_dead(&mut self) -> bool {
        if !self.dead
            && let Some(c) = self.child.as_mut()
            && matches!(c.try_wait(), Ok(Some(_)))
        {
            self.dead = true;
            self.info.state = HostState::Dead;
        }
        self.dead
    }

    pub fn pid(&self) -> u32 {
        self.info.pid
    }

    /// The last lines the host wrote to stderr, for error messages.
    pub fn stderr_tail(&self) -> String {
        let t = self.stderr.lock().unwrap_or_else(|e| e.into_inner());
        let lines: Vec<&str> = t.iter().map(String::as_str).collect();
        let n = lines.len();
        lines[n.saturating_sub(12)..].join("\n")
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn send(&mut self, header: &Json, frames: &[&[u8]]) -> Result<()> {
        let mut header = header.clone();
        let mut shm = Vec::new();
        let mut bodies: Vec<&[u8]> = Vec::with_capacity(frames.len());
        for (i, f) in frames.iter().enumerate() {
            if f.len() >= SHM_MIN {
                std::fs::create_dir_all(&self.shm)?;
                let path = self.shm.join(format!("e-{}.bin", ulid::Ulid::generate()));
                std::fs::write(&path, f)?;
                shm.push(json!([i, path.display().to_string(), f.len()]));
                bodies.push(&[]);
            } else {
                bodies.push(f);
            }
        }
        if !shm.is_empty() {
            header["_shm"] = Json::Array(shm);
        }
        let h = serde_json::to_vec(&header).expect("JSON");
        let res = (|| -> std::io::Result<()> {
            self.w.write_all(&(h.len() as u32).to_le_bytes())?;
            self.w.write_all(&h)?;
            self.w.write_all(&(bodies.len() as u32).to_le_bytes())?;
            for b in &bodies {
                self.w.write_all(&(b.len() as u64).to_le_bytes())?;
                self.w.write_all(b)?;
            }
            self.w.flush()
        })();
        res.map_err(|e| self.died(e))
    }

    pub fn recv(&mut self) -> Result<(Json, Vec<Vec<u8>>)> {
        let res = (|| -> std::io::Result<(Json, Vec<Vec<u8>>)> {
            let mut b4 = [0u8; 4];
            self.r.read_exact(&mut b4)?;
            let mut h = vec![0u8; u32::from_le_bytes(b4) as usize];
            self.r.read_exact(&mut h)?;
            let mut header: Json = serde_json::from_slice(&h)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            self.r.read_exact(&mut b4)?;
            let n = u32::from_le_bytes(b4) as usize;
            let mut frames = Vec::with_capacity(n);
            for _ in 0..n {
                let mut b8 = [0u8; 8];
                self.r.read_exact(&mut b8)?;
                let mut f = vec![0u8; u64::from_le_bytes(b8) as usize];
                self.r.read_exact(&mut f)?;
                frames.push(f);
            }
            if let Some(Json::Array(shm)) = header.as_object_mut().and_then(|o| o.remove("_shm")) {
                for e in shm {
                    let (Some(i), Some(p)) = (e[0].as_u64(), e[1].as_str()) else {
                        continue;
                    };
                    let bytes = std::fs::read(p)?;
                    let _ = std::fs::remove_file(p);
                    if let Some(slot) = frames.get_mut(i as usize) {
                        *slot = bytes;
                    }
                }
            }
            Ok((header, frames))
        })();
        res.map_err(|e| self.died(e))
    }

    fn died(&mut self, e: std::io::Error) -> Error {
        // Give the stderr reader a moment to collect the traceback.
        std::thread::sleep(std::time::Duration::from_millis(50));
        self.dead = true;
        self.info.state = HostState::Dead;
        let tail = self.stderr_tail();
        Error::Host(if tail.is_empty() {
            format!("the Python host stopped ({e})")
        } else {
            format!("the Python host stopped ({e}):\n{tail}")
        })
    }

    pub fn shutdown(&mut self) {
        if self.attached {
            // A kernel keeps running; it only stops being this document's host.
            if !self.dead {
                let _ = self.send(&json!({ "type": "detach" }), &[]);
            }
            self.dead = true;
            self.info.state = HostState::Dead;
            return;
        }
        if self.child.is_none() {
            return;
        }
        if !self.dead {
            let _ = self.send(&json!({ "type": "shutdown" }), &[]);
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            while std::time::Instant::now() < deadline {
                if matches!(self.child.as_mut().map(Child::try_wait), Some(Ok(Some(_)))) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.dead = true;
        self.info.state = HostState::Dead;
    }
}

impl Drop for HostProc {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Lock a shared host, ignoring poisoning (a panic elsewhere shouldn't wedge the host).
pub fn lock(h: &SharedHost) -> std::sync::MutexGuard<'_, HostProc> {
    h.lock().unwrap_or_else(|e| e.into_inner())
}

/// A host function seen by the native maths: each batch is one `eval` call.
pub struct HostCall {
    pub host: SharedHost,
    /// The name the host knows the function by (a namespace name or a query temp).
    pub name: String,
    pub fkind: &'static str,
    pub nvars: usize,
    /// Params the host read while evaluating (the object depends on them).
    pub reads: Arc<Mutex<BTreeSet<String>>>,
}

impl HostEval for HostCall {
    fn eval_batch(&self, points: &[f64], n: usize) -> std::result::Result<Vec<f64>, String> {
        let mut h = lock(&self.host);
        if h.is_dead() {
            return Err("the Python host has stopped; run the cell again".into());
        }
        let id = h.next_id();
        let bytes: Vec<u8> = points.iter().flat_map(|x| x.to_le_bytes()).collect();
        h.send(
            &json!({ "type": "eval", "id": id, "name": self.name, "kind": "call", "n": n,
                     "fkind": self.fkind, "nvars": self.nvars }),
            &[&bytes],
        )
        .map_err(|e| e.to_string())?;
        loop {
            let (msg, frames) = h.recv().map_err(|e| e.to_string())?;
            if msg["type"] != "eval.result" || msg["id"] != id {
                continue; // stray output from an earlier cell; nothing else is in flight
            }
            if let Some(rs) = msg["paramReads"].as_array() {
                let mut reads = self.reads.lock().unwrap_or_else(|e| e.into_inner());
                reads.extend(rs.iter().filter_map(|r| r.as_str().map(str::to_owned)));
            }
            if msg["ok"] != true {
                return Err(msg["error"]
                    .as_str()
                    .unwrap_or("host evaluation failed")
                    .to_owned());
            }
            let f = frames.first().ok_or("host returned no values")?;
            return Ok(f
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| f64::from_le_bytes(*c))
                .collect());
        }
    }
}

/// Interrupts running cells without the engine lock (the engine is busy running them).
#[derive(Clone, Default)]
pub struct Interrupter {
    pids: Arc<Mutex<HashMap<DocId, u32>>>,
}

impl Interrupter {
    pub fn register(&self, doc: &DocId, pid: u32) {
        self.pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(doc.clone(), pid);
    }

    pub fn forget(&self, doc: &DocId) {
        self.pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(doc);
    }

    /// Interrupt the document's host (a KeyboardInterrupt in the running cell).
    pub fn interrupt(&self, doc: &DocId) -> bool {
        let pid = self
            .pids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(doc)
            .copied();
        match pid {
            Some(p) => signal(p, Sig::Interrupt),
            None => false,
        }
    }
}

/// Windows: start a console program without opening a console window (the app is a GUI
/// process, so each child would otherwise get one).
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// What to do to a host process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sig {
    /// A KeyboardInterrupt in the running cell.
    Interrupt,
    /// End the process.
    Kill,
}

#[cfg(unix)]
pub fn signal(pid: u32, sig: Sig) -> bool {
    let s = match sig {
        Sig::Interrupt => libc::SIGINT,
        Sig::Kill => libc::SIGKILL,
    };
    // SAFETY: kill(2) with a pid we spawned; no memory is shared.
    unsafe { libc::kill(pid as libc::pid_t, s) == 0 }
}

/// Windows has no SIGINT for a process without a console: the host waits on a named
/// event (`Local\theorize-interrupt-<pid>`, see `theorize/host.py`) and raises
/// KeyboardInterrupt in its main thread when it's set.
#[cfg(windows)]
pub fn signal(pid: u32, sig: Sig) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_TERMINATE, SetEvent, TerminateProcess,
    };
    // SAFETY: handles are opened, used and closed here; the names are NUL-terminated.
    unsafe {
        match sig {
            Sig::Interrupt => {
                let name: Vec<u16> = format!("Local\\theorize-interrupt-{pid}")
                    .encode_utf16()
                    .chain([0])
                    .collect();
                let h = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                if h.is_null() {
                    return false;
                }
                let ok = SetEvent(h) != 0;
                CloseHandle(h);
                ok
            }
            Sig::Kill => {
                let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if h.is_null() {
                    return false;
                }
                let ok = TerminateProcess(h, 1) != 0;
                CloseHandle(h);
                ok
            }
        }
    }
}

/// Interrupts (then kills) a host if a cell runs past its timeout.
pub struct Watchdog {
    done: Arc<std::sync::atomic::AtomicBool>,
}

impl Watchdog {
    pub fn start(pid: u32, timeout: std::time::Duration) -> Watchdog {
        use std::sync::atomic::Ordering;
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = done.clone();
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            let mut interrupted = false;
            while !d.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(20));
                let el = t0.elapsed();
                if !interrupted && el >= timeout {
                    signal(pid, Sig::Interrupt);
                    interrupted = true;
                } else if interrupted && el >= timeout + std::time::Duration::from_secs(3) {
                    signal(pid, Sig::Kill);
                    return;
                }
            }
        });
        Watchdog { done }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.done.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// macOS: XGBoost and LightGBM wheels look for OpenMP (`libomp.dylib`) only where
/// Homebrew puts it. scikit-learn ships its own copy; offering it as a fallback lets them
/// load on Macs without `brew install libomp` (dyld tries the fallback path only after the
/// libraries' own search fails, so a Homebrew copy still wins).
fn openmp_fallback(python: &Path) -> Option<std::ffi::OsString> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let env_dir = python.parent()?.parent()?;
    let lib = env_dir.join("lib");
    let dylibs = std::fs::read_dir(&lib)
        .ok()?
        .flatten()
        .map(|e| e.path().join("site-packages/sklearn/.dylibs"))
        .find(|p| p.join("libomp.dylib").exists())?;
    let mut v = dylibs.into_os_string();
    match std::env::var_os("DYLD_FALLBACK_LIBRARY_PATH") {
        Some(old) => {
            v.push(":");
            v.push(old);
        }
        None => {
            // dyld's defaults, which setting the variable would otherwise replace.
            if let Some(home) = std::env::var_os("HOME") {
                v.push(":");
                v.push(home);
                v.push("/lib");
            }
            v.push(":/usr/local/lib:/usr/lib");
        }
    }
    Some(v)
}
