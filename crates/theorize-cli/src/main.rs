//! `theorize`: the command-line front end to the engine.
//!
//! - `theorize init [DIR]`: make a workspace.
//! - `theorize run DOC`: run a scratchpad headlessly and print its objects and claims.
//! - `theorize check [DOC…]`: run scratchpads and exit non-zero if any claim fails.
//! - `theorize serve`: hold the workspace and serve clients on `.theorize/engine.sock`.

mod agents;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use theorize_engine::Engine;
use theorize_engine::workspace::Workspace;
use theorize_schema::protocol::DocRef;
use theorize_schema::records::{CellOutput, CheckStatus, ExecStatus, RunStatus};

#[derive(Parser)]
#[command(
    name = "theorize",
    version,
    about = "Theorize: an integrated maths environment"
)]
struct Cli {
    /// Workspace folder (default: the nearest folder with theorize.toml, upward from here).
    #[arg(long, short = 'w', global = true)]
    workspace: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a workspace (theorize.toml and .theorize/).
    Init {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Run a scratchpad headlessly and print its objects, params and claims.
    Run {
        doc: PathBuf,
        /// Print the engine's events as JSON lines instead of a summary.
        #[arg(long)]
        json: bool,
    },
    /// Run scratchpads (all of them if none given) and fail if any claim fails.
    Check { docs: Vec<PathBuf> },
    /// Export a scratchpad as one self-contained HTML file (runs it first).
    Export {
        doc: PathBuf,
        /// Output file (default: export/<name>.html in the workspace).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Include the code cells, not just their outputs and claims.
        #[arg(long)]
        code: bool,
        /// Use the recorded outputs instead of running the scratchpad.
        #[arg(long)]
        no_run: bool,
    },
    /// A scratchpad's runs, newest first, numbered as in the app (1 is the first run);
    /// `--compare A B` shows what changed between two (numbers, run IDs, or `latest`).
    Runs {
        doc: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[arg(long, num_args = 2, value_names = ["A", "B"])]
        compare: Option<Vec<String>>,
    },
    /// Serve the engine on the workspace socket.
    Serve {
        /// Also serve WebSocket on this loopback address (for the web UI in a browser,
        /// during development), e.g. 127.0.0.1:7357.
        #[arg(long)]
        http: Option<std::net::SocketAddr>,
    },
    /// Serve the workspace to an AI agent over MCP (stdio); `mcp install` registers it.
    Mcp(agents::McpArgs),
    /// Review what agents proposed.
    Proposals {
        #[command(subcommand)]
        action: Option<agents::ProposalAction>,
    },
    /// What agents did, newest last.
    Activity {
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Quizzes on lessons: check and write one, or show the attempts.
    Quiz {
        #[command(subcommand)]
        action: QuizAction,
    },
    /// Courses and lessons in this workspace (`list` by default).
    Lessons {
        #[command(subcommand)]
        action: Option<LessonsAction>,
    },
    /// Libraries to import from: installed ones (`from <name>/… import F`) and your own
    /// (`from my/… import F`) (`list` by default).
    Library {
        #[command(subcommand)]
        action: Option<LibraryAction>,
    },
    /// The Python environment that runs Python cells (`status` by default).
    Env {
        #[command(subcommand)]
        action: Option<EnvAction>,
    },
}

#[derive(clap::Subcommand)]
enum LibraryAction {
    /// Libraries and the scratchpads each holds, with what they define.
    List,
    /// Add a library: `github:owner/repo[/dir][@ref]`, a github.com URL, or a folder.
    Add {
        source: String,
        /// How imports name it (default: the repository's or folder's name).
        #[arg(long)]
        name: Option<String>,
        /// Let its Python definitions run on this computer when imported (only for
        /// code you trust).
        #[arg(long)]
        allow_python: bool,
    },
    /// Let a library's Python definitions run on this computer when imported (only for
    /// code you trust), or with --off stop them.
    AllowPython {
        name: String,
        #[arg(long)]
        off: bool,
    },
    /// Fetch libraries again (all, or one) at the newest commit of their ref.
    Update {
        name: Option<String>,
        /// Instead, download the commits in libraries.lock for libraries missing on
        /// this computer (after cloning a workspace).
        #[arg(long)]
        locked: bool,
    },
    /// Stop using a library.
    Remove { name: String },
    /// Copy a scratchpad into your library, so any workspace can import it as `my/…`.
    Mine {
        doc: PathBuf,
        /// Replace a scratchpad of the same name already there.
        #[arg(long)]
        overwrite: bool,
    },
}

fn library_command(w: Option<&Path>, action: Option<LibraryAction>) -> Result<ExitCode> {
    let ws = workspace_for(w)?;
    let mut engine = Engine::open(ws)?;
    let libs = match action.unwrap_or(LibraryAction::List) {
        LibraryAction::List => engine.libraries()?,
        LibraryAction::Add {
            source,
            name,
            allow_python,
        } => {
            println!("Fetching {source}…");
            let before: Vec<String> = engine
                .libraries()?
                .installed
                .into_iter()
                .map(|l| l.name)
                .collect();
            let libs = engine.add_library(&source, name.as_deref())?;
            let added = libs
                .installed
                .iter()
                .find(|l| !before.contains(&l.name))
                .map(|l| l.name.clone());
            match added.filter(|_| allow_python) {
                Some(n) => engine.allow_library_python(&n, true)?,
                None => libs,
            }
        }
        LibraryAction::AllowPython { name, off } => {
            let l = engine.allow_library_python(&name, !off)?;
            if off {
                println!("{name}'s Python definitions won't run here.");
            } else {
                println!("{name}'s Python definitions run here when imported.");
            }
            l
        }
        LibraryAction::Update { name, locked } => {
            engine.update_libraries(name.as_deref(), locked)?
        }
        LibraryAction::Remove { name } => {
            let l = engine.remove_library(&name)?;
            println!("Removed {name}.");
            l
        }
        LibraryAction::Mine { doc, overwrite } => {
            let (_, rel) = locate(w, &doc)?;
            let id = engine.open_document(&DocRef::Path { path: rel })?;
            engine.add_to_personal_library(&id, overwrite)?
        }
    };
    let pads = |ps: &[theorize_schema::protocol::LibraryPad]| {
        for p in ps {
            let names = if p.names.is_empty() {
                "(no definitions)".to_owned()
            } else {
                p.names.join(", ")
            };
            println!("    {}: {names}", p.path);
        }
    };
    if libs.installed.is_empty() {
        println!("No installed libraries (add one with `theorize library add github:owner/repo`).");
    }
    for l in &libs.installed {
        let at = l
            .commit
            .as_deref()
            .map(|c| format!(" at {}", &c[..12.min(c.len())]))
            .unwrap_or_default();
        let missing = if l.downloaded {
            ""
        } else {
            " (not downloaded: theorize library update --locked)"
        };
        let python = if l.python { " (runs Python)" } else { "" };
        println!("{}  {}{at}{python}{missing}", l.name, l.source);
        pads(&l.scratchpads);
    }
    println!("my  {}", libs.personal_path);
    if libs.personal.is_empty() {
        println!("    (empty: `theorize library mine <scratchpad>` copies one in)");
    }
    pads(&libs.personal);
    Ok(ExitCode::SUCCESS)
}

#[derive(clap::Subcommand)]
enum QuizAction {
    /// Check a quiz file (as written and with its solutions) and write it into quizzes/.
    Write {
        /// The lesson it tests (workspace path).
        #[arg(long)]
        lesson: String,
        /// The quiz in Markdown.
        file: PathBuf,
        /// Rewrite this unsubmitted quiz instead of adding a new one.
        #[arg(long)]
        replace: Option<String>,
    },
    /// Quizzes on a lesson and their attempts.
    History {
        #[arg(long)]
        lesson: String,
    },
}

fn quiz_command(ws: Workspace, action: QuizAction) -> Result<ExitCode> {
    let mut engine = Engine::open(ws)?;
    match action {
        QuizAction::Write {
            lesson,
            file,
            replace,
        } => {
            let text = std::fs::read_to_string(&file)?;
            match engine.write_quiz(&lesson, &text, replace.as_deref())? {
                Ok(path) => {
                    println!("{path}");
                    Ok(ExitCode::SUCCESS)
                }
                Err(problems) => {
                    for p in problems {
                        println!("✗ {p}");
                    }
                    Ok(ExitCode::FAILURE)
                }
            }
        }
        QuizAction::History { lesson } => {
            if engine
                .open_document(&DocRef::Path {
                    path: lesson.clone(),
                })
                .is_err()
            {
                eprintln!("no lesson at `{lesson}`");
                return Ok(ExitCode::FAILURE);
            }
            for q in engine.quizzes_of(&lesson) {
                println!(
                    "{}  {} questions, {} attempts{}",
                    q.path,
                    q.questions,
                    q.attempts,
                    q.best.map(|b| format!(", best {b}")).unwrap_or_default()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[derive(clap::Subcommand)]
enum LessonsAction {
    /// Add courses from GitHub (`github:owner/repo[/folder][@ref]` or a github.com URL)
    /// or from a local folder. Shows what the source holds and asks before installing.
    Add {
        source: String,
        /// Install without asking.
        #[arg(long)]
        yes: bool,
    },
    /// The course sources of this workspace and what was installed from each.
    Sources,
    /// Fetch course sources again and install new lessons (your answers are kept).
    Update {
        /// Only this source (its key, from `lessons sources`).
        key: Option<String>,
    },
    /// Stop using a course source. Its courses stay in courses/ unless --delete-courses.
    Remove {
        key: String,
        #[arg(long)]
        delete_courses: bool,
    },
    /// For lesson authors: remove engine IDs from course files (opening a course in the
    /// app writes them; the bundled courses are kept without).
    Clean,
    /// Each course's lessons and your progress through their exercises.
    List,
    /// For lesson authors: run every lesson as written and with its solutions filled in,
    /// and report anything that fails (works on copies; your answers aren't touched).
    Check {
        /// Only this course (its folder name, e.g. `linear-algebra`).
        course: Option<String>,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn lessons_command(ws: Workspace, action: Option<LessonsAction>) -> Result<ExitCode> {
    use theorize_schema::protocol::ExerciseStatus;
    match action.unwrap_or(LessonsAction::List) {
        LessonsAction::Add { source, yes } => {
            let mut engine = Engine::open(ws)?;
            println!("Fetching {source}…");
            let p = engine.preview_course_source(&source)?;
            if let Some(c) = &p.commit {
                println!("{} at {}", p.source, &c[..12]);
            }
            for c in &p.courses {
                println!(
                    "  {} ({} lessons{}) → courses/{}",
                    c.title,
                    c.lessons,
                    if c.python { ", with Python cells" } else { "" },
                    c.name
                );
            }
            let packs: Vec<&str> = p
                .courses
                .iter()
                .flat_map(|c| c.packs.iter().map(String::as_str))
                .collect();
            if !packs.is_empty() {
                println!(
                    "  needs Python packs: {} (added to this workspace)",
                    packs.join(", ")
                );
            }
            if !p.skipped.is_empty() {
                println!("  left out (not course files): {}", p.skipped.join(", "));
            }
            if p.courses.iter().any(|c| c.python) {
                println!(
                    "Python cells in these lessons run on this computer when you run them. Only add courses from people you trust."
                );
            }
            if !yes {
                use std::io::Write;
                print!("Install? [y/N] ");
                std::io::stdout().flush()?;
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                if !matches!(answer.trim(), "y" | "Y" | "yes") {
                    println!("Nothing installed.");
                    return Ok(ExitCode::SUCCESS);
                }
            }
            let r = engine.add_course_source(&source)?;
            println!(
                "Installed {} ({} lessons). `theorize lessons update` fetches new versions.",
                r.courses.join(", "),
                r.added.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::Sources => {
            let engine = Engine::open(ws)?;
            let all = engine.course_source_info()?;
            if all.is_empty() {
                println!(
                    "No course sources. Add one with `theorize lessons add github:owner/repo` or a folder."
                );
            }
            for s in all {
                let at = s
                    .commit
                    .as_deref()
                    .map(|c| format!(" at {}", &c[..12]))
                    .unwrap_or_default();
                println!("{}  {}{at}", s.key, s.source);
                if s.courses.is_empty() {
                    println!("  not installed yet: run `theorize lessons update`");
                } else {
                    println!("  courses: {}", s.courses.join(", "));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::Update { key } => {
            let mut engine = Engine::open(ws)?;
            for r in engine.update_course_sources(key.as_deref())? {
                let at = r
                    .commit
                    .as_deref()
                    .map(|c| format!(" at {}", &c[..12]))
                    .unwrap_or_default();
                println!(
                    "{}{at}: {} new lessons, {} kept as you left them",
                    r.source,
                    r.added.len(),
                    r.kept
                );
                for a in &r.added {
                    println!("  + {a}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::Remove {
            key,
            delete_courses,
        } => {
            let mut engine = Engine::open(ws)?;
            let courses = engine.remove_course_source(&key, delete_courses)?;
            if delete_courses {
                println!("Removed {key} and its courses: {}", courses.join(", "));
            } else {
                println!(
                    "Removed {key}. Its courses stay in courses/ ({}).",
                    courses.join(", ")
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::List => {
            let mut engine = Engine::open(ws)?;
            let courses = engine.lessons()?;
            if courses.is_empty() {
                println!("No courses here (a course is a folder in courses/ with a course.toml).");
            }
            for c in courses {
                let (done, all) = c
                    .lessons
                    .iter()
                    .flat_map(|l| &l.exercises)
                    .fold((0, 0), |(d, a), x| {
                        (d + (x.status == ExerciseStatus::Done) as usize, a + 1)
                    });
                println!("{}  ({done}/{all} exercises)", c.title);
                for l in &c.lessons {
                    let marks: String = l
                        .exercises
                        .iter()
                        .map(|x| match x.status {
                            ExerciseStatus::Done => '✓',
                            ExerciseStatus::Wrong => '✗',
                            ExerciseStatus::Todo => '·',
                        })
                        .collect();
                    println!("  {:<44} {marks}", l.title);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::Clean => {
            use theorize_engine::engine::lessons::{has_engine_ids, strip_engine_ids};
            let mut n = 0;
            let mut stack = vec![ws.root.join("courses")];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.extension().is_some_and(|x| x == "md") {
                        let t = std::fs::read_to_string(&p)?;
                        if has_engine_ids(&t) {
                            std::fs::write(&p, strip_engine_ids(&t))?;
                            println!(
                                "cleaned {}",
                                p.strip_prefix(&ws.root).unwrap_or(&p).display()
                            );
                            n += 1;
                        }
                    }
                }
            }
            println!("{n} files cleaned");
            Ok(ExitCode::SUCCESS)
        }
        LessonsAction::Check { course, json } => {
            let reports = theorize_engine::engine::lessons::check_lessons(
                &ws.root,
                course.as_deref(),
                |what| {
                    if !json {
                        eprintln!("checking {what}");
                    }
                },
            )?;
            let bad = reports.iter().filter(|r| !r.problems.is_empty()).count();
            if json {
                println!("{}", serde_json::to_string_pretty(&reports)?);
            } else {
                for r in &reports {
                    let mark = if r.problems.is_empty() { "✓" } else { "✗" };
                    println!("{mark} {} ({} exercises)", r.path, r.exercises);
                    for p in &r.problems {
                        println!("    {p}");
                    }
                }
                println!("\n{} lessons, {bad} with problems", reports.len());
            }
            Ok(if bad == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
    }
}

#[derive(clap::Subcommand)]
enum EnvAction {
    /// Which interpreter Python cells use, and what it has installed.
    Status,
    /// Create the managed environment for the workspace's `[python] packs` now.
    Install,
    /// Every managed Python environment: size, packages, and which workspaces use it.
    List,
    /// Remove managed environments no workspace uses any more (shows them first; `--yes`
    /// deletes). Removed ones are recreated if a workspace needs them again.
    Prune {
        #[arg(long)]
        yes: bool,
    },
    /// Register a Jupyter kernel for this workspace (adds the `jupyter` pack): pick
    /// "Theorize (<workspace>)" in Jupyter or VS Code, then `%theorize attach doc.md`.
    Jupyter,
}

fn env_command(ws: Workspace, action: Option<EnvAction>) -> Result<ExitCode> {
    if let Some(a @ (EnvAction::List | EnvAction::Prune { .. })) = &action {
        let envs = pyenv::managed_envs();
        let gb = |b: u64| format!("{:.2} GB", b as f64 / 1e9);
        let unused: Vec<_> = envs.iter().filter(|e| e.users.is_empty()).collect();
        if let EnvAction::List = a {
            for e in &envs {
                println!(
                    "{}  {:>8}  {}",
                    e.dir.file_name().unwrap_or_default().to_string_lossy(),
                    gb(e.bytes),
                    e.requirements.join(", ")
                );
                if e.users.is_empty() {
                    println!("      no workspace uses it (theorize env prune removes it)");
                }
                for u in &e.users {
                    println!("      used by {}", u.display());
                }
            }
            println!(
                "{} environments, {} in all",
                envs.len(),
                gb(envs.iter().map(|e| e.bytes).sum())
            );
            return Ok(ExitCode::SUCCESS);
        }
        let yes = matches!(a, EnvAction::Prune { yes: true });
        if unused.is_empty() {
            println!("Every managed environment is in use.");
            return Ok(ExitCode::SUCCESS);
        }
        for e in &unused {
            println!(
                "{} {}  {:>8}  {}",
                if yes { "removing" } else { "would remove" },
                e.dir.file_name().unwrap_or_default().to_string_lossy(),
                gb(e.bytes),
                e.requirements.join(", ")
            );
            if yes {
                pyenv::remove_env(e)?;
            }
        }
        let freed = gb(unused.iter().map(|e| e.bytes).sum());
        if yes {
            println!("Freed {freed}.");
        } else {
            println!("{freed} would be freed: run `theorize env prune --yes`.");
        }
        return Ok(ExitCode::SUCCESS);
    }
    use theorize_engine::pyenv;
    let cfg = &ws.config.python;
    let env = match action.unwrap_or(EnvAction::Status) {
        EnvAction::List | EnvAction::Prune { .. } => unreachable!("handled above"),
        EnvAction::Install => pyenv::ensure(&ws, &mut |m| eprintln!("{m}"))?,
        EnvAction::Jupyter => {
            let mut ws = ws;
            if !ws.config.python.packs.iter().any(|p| p == "jupyter") {
                add_pack(&ws, "jupyter")?;
                ws.config.python.packs.push("jupyter".into());
            }
            let env = pyenv::ensure(&ws, &mut |m| eprintln!("{m}"))?;
            let dir = pyenv::install_kernel(&ws, &env)?;
            println!(
                "Registered the Jupyter kernel \"Theorize ({})\" ({})",
                ws.config.workspace.name,
                dir.display()
            );
            println!("In a notebook on that kernel: %theorize attach scratch/notebook.md");
            println!("(the Theorize app, or `theorize serve`, must be open on this workspace)");
            return Ok(ExitCode::SUCCESS);
        }
        EnvAction::Status => match pyenv::find(&ws) {
            Some(e) => e,
            None => {
                let (reqs, dir) = pyenv::managed_spec(&cfg.version, &cfg.packs);
                println!("Python: not set up yet (it is created on the first Python run)");
                println!("  packs      {}", cfg.packs.join(", "));
                println!("  installs   {}", reqs.join(" "));
                println!("  into       {}", dir.display());
                println!(
                    "Run `theorize env install` to create it now, or set `[python] executable` in theorize.toml."
                );
                return Ok(ExitCode::SUCCESS);
            }
        },
    };
    println!("Python: {} (from {})", env.python.display(), env.source);
    if !env.requirements.is_empty() {
        println!("  packs      {}", cfg.packs.join(", "));
    }
    let pkg = pyenv::host_package(&ws.ensure_state_dir()?)?;
    let doc = theorize_schema::DocId::new();
    match theorize_engine::hosts::HostProc::spawn(&env, &pkg, &ws.root, &doc) {
        Ok(mut h) => {
            println!("  version    {}", h.info.version);
            for b in &h.info.backends {
                let v = b.version.as_deref().unwrap_or("");
                if b.available {
                    println!("  ✓ {:<8} {v}", b.name);
                } else {
                    println!("  · {:<8} not installed", b.name);
                }
            }
            h.shutdown();
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            println!("  ✗ the host does not start: {e}");
            Ok(ExitCode::from(1))
        }
    }
}

fn workspace_for(w: Option<&Path>) -> Result<Workspace> {
    Ok(match w {
        Some(w) => Workspace::open(w)?,
        None => Workspace::discover(&std::env::current_dir()?)?,
    })
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("THEORIZE_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    match real_main() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Env { action } => env_command(workspace_for(cli.workspace.as_deref())?, action),
        Command::Library { action } => library_command(cli.workspace.as_deref(), action),
        Command::Quiz { action } => quiz_command(workspace_for(cli.workspace.as_deref())?, action),
        Command::Lessons { action } => {
            lessons_command(workspace_for(cli.workspace.as_deref())?, action)
        }
        Command::Init { dir, name } => {
            let ws = Workspace::init(&dir, name.as_deref())?;
            println!(
                "Created workspace “{}” in {}",
                ws.meta().name,
                ws.root.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Run { doc, json } => {
            let (ws, rel) = locate(cli.workspace.as_deref(), &doc)?;
            let mut engine = Engine::open(ws)?;
            let events = json.then(|| engine.subscribe());
            let id = engine.open_document(&DocRef::Path { path: rel })?;
            let run = engine.run_document(&id)?;
            if let Some(mut rx) = events {
                while let Ok(ev) = rx.try_recv() {
                    println!("{}", serde_json::to_string(&ev.msg)?);
                }
                return Ok(exit_for(&engine, &id, run.status));
            }
            print_summary(&engine, &id, &run.id)?;
            Ok(exit_for(&engine, &id, run.status))
        }
        Command::Export {
            doc,
            out,
            code,
            no_run,
        } => {
            let (ws, rel) = locate(cli.workspace.as_deref(), &doc)?;
            let mut engine = Engine::open(ws)?;
            let id = engine.open_document(&DocRef::Path { path: rel })?;
            if !no_run {
                engine.run_document(&id)?;
            }
            let opts = theorize_engine::export::ExportOptions {
                code,
                ..Default::default()
            };
            match out {
                Some(out) => {
                    let html = engine.export_html(&id, &opts)?;
                    std::fs::write(&out, &html)?;
                    println!("{} ({} KB)", out.display(), html.len() / 1024);
                }
                None => {
                    let path = engine.export_to(&id, None, &opts)?;
                    println!("{path}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Runs {
            doc,
            limit,
            compare,
        } => {
            let (ws, rel) = locate(cli.workspace.as_deref(), &doc)?;
            let mut engine = Engine::open(ws)?;
            let id = engine.open_document(&DocRef::Path { path: rel })?;
            let runs = engine.records().runs(&id, 100_000)?;
            let total = runs.len();
            let pick = |s: &str| -> Result<theorize_schema::RunId> {
                if s == "latest" {
                    return runs
                        .first()
                        .map(|r| r.id.clone())
                        .ok_or_else(|| anyhow::anyhow!("no runs yet"));
                }
                if let Ok(n) = s.parse::<usize>() {
                    return (1..=total)
                        .contains(&n)
                        .then(|| runs[total - n].id.clone())
                        .ok_or_else(|| anyhow::anyhow!("runs are numbered 1 to {total}"));
                }
                theorize_schema::RunId::parse(s).map_err(|e| anyhow::anyhow!("{s}: {e}"))
            };
            match compare {
                Some(ab) => {
                    let d = engine.compare_runs(&pick(&ab[0])?, &pick(&ab[1])?)?;
                    print_compare(&d);
                }
                None => {
                    for (i, r) in runs.iter().take(limit as usize).enumerate() {
                        let claims = match (r.passed, r.failed) {
                            (Some(p), Some(f)) if p + f > 0 => format!("{p}✓ {f}✗"),
                            (Some(_), Some(_)) => "no claims".into(),
                            _ => String::new(),
                        };
                        println!(
                            "{:>3} {} {:<19} {:<8} {:<10} {}",
                            total - i,
                            if r.pinned { "★" } else { " " },
                            r.started.get(..19).unwrap_or(&r.started).replace('T', " "),
                            format!("{:?}", r.status).to_lowercase(),
                            claims,
                            r.label
                                .as_deref()
                                .map(|l| format!("“{l}”"))
                                .unwrap_or_default(),
                        );
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Check { docs } => {
            let ws = match &cli.workspace {
                Some(w) => Workspace::open(w)?,
                None => Workspace::discover(&std::env::current_dir()?)?,
            };
            let paths = if docs.is_empty() {
                ws.document_paths()?
            } else {
                docs.iter()
                    .map(|d| relative_to(&ws, d))
                    .collect::<Result<_>>()?
            };
            let mut engine = Engine::open(ws)?;
            let names = engine.anchor_names();
            let mut failed = 0;
            let mut total = 0;
            for p in paths {
                let id = engine.open_document(&DocRef::Path { path: p.clone() })?;
                let run = engine.run_document(&id)?;
                let checks = engine.checks(&id);
                if checks.is_empty() && run.status == RunStatus::Ok {
                    continue;
                }
                println!("{p}");
                if run.status == RunStatus::Error {
                    println!("  ✗ run failed");
                    failed += 1;
                }
                for c in checks {
                    total += 1;
                    // Not an example: neither passing nor failing.
                    let unmet = c.status == CheckStatus::Unmet;
                    let ok = c.status == CheckStatus::Pass;
                    if !ok && !unmet {
                        failed += 1;
                    }
                    println!(
                        "  {} {}{}{}",
                        if ok {
                            "✓"
                        } else if unmet {
                            "–"
                        } else {
                            "✗"
                        },
                        c.label,
                        cites(&names, &c.anchors),
                        c.message.map(|m| format!(" — {m}")).unwrap_or_default()
                    );
                }
            }
            println!("\n{} claims, {} failing", total, failed);
            Ok(if failed == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::Mcp(args) => {
            if let Some(url) = &args.proxy {
                let token = std::env::var("THEORIZE_MCP_TOKEN")
                    .map_err(|_| anyhow::anyhow!("--proxy needs THEORIZE_MCP_TOKEN"))?;
                theorize_agents::proxy::proxy_stdio(url, &token)?;
                return Ok(ExitCode::SUCCESS);
            }
            agents::mcp(workspace_for(cli.workspace.as_deref())?, args)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Proposals { action } => {
            agents::proposals(
                workspace_for(cli.workspace.as_deref())?,
                action.unwrap_or(agents::ProposalAction::List { all: false }),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Activity { limit } => {
            agents::activity(workspace_for(cli.workspace.as_deref())?, limit)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve { http } => {
            let ws = match &cli.workspace {
                Some(w) => Workspace::open(w)?,
                None => Workspace::discover(&std::env::current_dir()?)?,
            };
            let state = ws.state_dir();
            let engine = Engine::open(ws)?;
            eprintln!(
                "Serving on {}",
                theorize_engine::server::socket_path(&state).display()
            );
            if let Some(a) = http {
                eprintln!(
                    "and on ws://{a} (token in {})",
                    state.join("engine.token").display()
                );
            }
            let rt = tokio::runtime::Runtime::new()?;
            let engine = std::sync::Arc::new(std::sync::Mutex::new(engine));
            rt.block_on(async {
                // The agent panel's hub, so clients can start ACP agents on this engine.
                let hub = theorize_agents::AgentHub::start(engine.clone()).await?;
                let ext = hub.extension();
                tokio::select! {
                    r = theorize_engine::server::serve_all(engine, http, Some(ext)) => r.map_err(anyhow::Error::from),
                    _ = tokio::signal::ctrl_c() => Ok(()),
                }
            })?;
            let _ = std::fs::remove_file(theorize_engine::server::socket_path(&state));
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Find the workspace for a document path and the document's workspace-relative path.
fn locate(ws: Option<&Path>, doc: &Path) -> Result<(Workspace, String)> {
    let abs = doc
        .canonicalize()
        .with_context(|| format!("no such file {}", doc.display()))?;
    let ws = match ws {
        Some(w) => Workspace::open(w)?,
        None => Workspace::discover(&abs)?,
    };
    let rel = relative_to(&ws, &abs)?;
    Ok((ws, rel))
}

fn relative_to(ws: &Workspace, doc: &Path) -> Result<String> {
    let abs = doc
        .canonicalize()
        .with_context(|| format!("no such file {}", doc.display()))?;
    match ws.relative(&abs) {
        Some(r) => Ok(r),
        None => bail!(
            "{} is not inside the workspace {}",
            doc.display(),
            ws.root.display()
        ),
    }
}

fn exit_for(engine: &Engine, id: &theorize_schema::DocId, status: RunStatus) -> ExitCode {
    let failing = engine
        .checks(id)
        .iter()
        .any(|c| !matches!(c.status, CheckStatus::Pass | CheckStatus::Unmet));
    if status == RunStatus::Ok && !failing {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_summary(
    engine: &Engine,
    id: &theorize_schema::DocId,
    run: &theorize_schema::RunId,
) -> Result<()> {
    let doc = engine.document(id).context("document vanished")?;
    println!("{} ({})", doc.title, doc.path);
    for d in engine.diagnostics(id) {
        println!("  ! {}", d.message);
    }
    for e in engine.records().executions(run)? {
        let mark = match e.status {
            ExecStatus::Ok => "✓",
            ExecStatus::Error => "✗",
            ExecStatus::Skipped => "–",
            _ => "·",
        };
        println!("\n{mark} cell {} ({:.1} ms)", e.cell, e.duration_ms);
        for o in &e.outputs {
            match o {
                CellOutput::Text { text, .. } => println!("    {text}"),
                CellOutput::Value { repr, .. } => println!("    = {repr}"),
                CellOutput::Error { error } => {
                    println!("    {}: {}", error.name, error.message);
                    if let Some(h) = &error.hint {
                        println!("    hint: {h}");
                    }
                }
                CellOutput::Check { .. } | CellOutput::Rich { .. } => {}
            }
        }
    }
    let params = engine.params(id);
    if !params.is_empty() {
        println!("\nParams");
        for p in params {
            println!("  {:<10} = {}", p.name, serde_json::to_string(&p.value)?);
        }
    }
    let objects = engine.objects(id);
    if !objects.is_empty() {
        println!("\nObjects");
        for o in objects {
            println!(
                "  {:<10} {:<16} {}",
                o.names.join(", "),
                o.ty.name,
                o.summary
            );
            for f in o.facts.iter().take(6) {
                println!("  {:<10}   {} = {}", "", f.label, fmt_value(&f.value));
            }
        }
    }
    let checks = engine.checks(id);
    if !checks.is_empty() {
        println!("\nClaims");
        let names = engine.anchor_names();
        for c in checks {
            let mark = match c.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Fail => "✗",
                CheckStatus::Error => "!",
                CheckStatus::Stale => "~",
                CheckStatus::Unmet => "–",
            };
            let detail = match (&c.lhs, &c.rhs) {
                (Some(l), Some(r)) => format!("  ({l} vs {r})"),
                _ => String::new(),
            };
            println!(
                "  {mark} {}{}{detail}{}",
                c.label,
                cites(&names, &c.anchors),
                c.message.map(|m| format!(" — {m}")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

/// The paper statements a claim cites, by their headings: ` [Lemma 2.1, Equation (4)]`.
fn cites(names: &theorize_engine::engine::papers::AnchorNames, anchors: &[String]) -> String {
    if anchors.is_empty() {
        return String::new();
    }
    let all: Vec<String> = anchors.iter().map(|k| names.text(k)).collect();
    format!(" [{}]", all.join(", "))
}

fn fmt_value(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A run comparison as text (the app shows the same in its Runs panel).
fn print_compare(d: &serde_json::Value) {
    let short = |v: &serde_json::Value| v.to_string();
    let changed: Vec<&serde_json::Value> = d["code"].as_array().into_iter().flatten().collect();
    println!("Code");
    if changed.is_empty() && d["prose_changed"] != true {
        println!("  unchanged");
    }
    for c in changed {
        println!(
            "  {} cell {}",
            c["change"].as_str().unwrap_or(""),
            c["cell"].as_str().unwrap_or("")
        );
        for l in c["diff"].as_array().into_iter().flatten() {
            match l["op"].as_str() {
                Some("…") => println!("    …"),
                Some(op) => println!("    {op} {}", l["text"].as_str().unwrap_or("")),
                None => {}
            }
        }
    }
    if d["prose_changed"] == true {
        println!("  prose changed");
    }
    println!("Params");
    for p in d["params"].as_array().into_iter().flatten() {
        let mark = if p["changed"] == true { "→" } else { "=" };
        println!(
            "  {}  {} {mark} {}",
            p["name"].as_str().unwrap_or(""),
            short(&p["a"]),
            short(&p["b"])
        );
    }
    println!("Claims");
    let st = |c: &serde_json::Value| match c["status"].as_str() {
        Some("pass") => "✓",
        Some("fail") => "✗",
        Some("error") => "!",
        Some(_) => "○",
        None => "–",
    };
    for c in d["claims"].as_array().into_iter().flatten() {
        let vals = |c: &serde_json::Value| match (c["lhs"].as_str(), c["rhs"].as_str()) {
            (Some(l), Some(r)) => format!(" ({l} vs {r})"),
            _ => String::new(),
        };
        if c["changed"] == true && st(&c["a"]) == st(&c["b"]) {
            println!(
                "  {} {}{} → {}{}",
                c["label"].as_str().unwrap_or(""),
                st(&c["a"]),
                vals(&c["a"]),
                st(&c["b"]),
                vals(&c["b"])
            );
        } else {
            println!(
                "  {} {} → {}",
                c["label"].as_str().unwrap_or(""),
                st(&c["a"]),
                st(&c["b"])
            );
        }
    }
    println!("Objects");
    for o in d["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["change"] != "same")
    {
        println!(
            "  {} ({}) {}",
            o["name"].as_str().unwrap_or(""),
            o["type"].as_str().unwrap_or(""),
            o["change"].as_str().unwrap_or("")
        );
        if o["change"] == "changed" && o["a"] != o["b"] {
            println!(
                "    {} → {}",
                o["a"].as_str().unwrap_or(""),
                o["b"].as_str().unwrap_or("")
            );
        }
        for f in o["facts"].as_array().into_iter().flatten() {
            println!(
                "    {}: {} → {}",
                f["label"].as_str().unwrap_or(""),
                short(&f["a"]),
                short(&f["b"])
            );
        }
    }
}

/// Add a pack to `[python] packs` in theorize.toml, keeping the rest of the file as it is.
fn add_pack(ws: &Workspace, pack: &str) -> Result<()> {
    let path = ws.root.join("theorize.toml");
    let text = std::fs::read_to_string(&path)?;
    let mut out = String::new();
    let mut in_python = false;
    let mut done = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if in_python && !done {
                out.push_str(&format!("packs = [\"core\", \"{pack}\"]\n"));
                done = true;
            }
            in_python = t == "[python]";
        }
        if in_python && !done && t.starts_with("packs") && t.contains('[') && t.ends_with(']') {
            let close = line.rfind(']').expect("checked");
            let inner = line[line.find('[').expect("checked") + 1..close].trim();
            let sep = if inner.is_empty() { "" } else { ", " };
            out.push_str(&format!("{}{sep}\"{pack}\"]\n", &line[..close]));
            done = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !done {
        if in_python {
            out.push_str(&format!("packs = [\"core\", \"{pack}\"]\n"));
        } else {
            out.push_str(&format!("\n[python]\npacks = [\"core\", \"{pack}\"]\n"));
        }
    }
    std::fs::write(&path, out)?;
    Ok(())
}
