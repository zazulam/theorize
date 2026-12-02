//! Generate TypeScript types and JSON Schemas from the schema crate.
//!
//! `cargo run -p theorize-schema --example codegen -- <out-dir>` writes
//! `<out-dir>/ts/*.ts` and `<out-dir>/json-schema/*.json`.

use std::path::PathBuf;
use theorize_schema::{document, protocol, records, session, workspace};
use ts_rs::{Config, TS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out: PathBuf = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "generated".into())
        .into();
    let ts_dir = out.join("ts");
    let cfg = Config::new().with_out_dir(&ts_dir).with_large_int("number");
    protocol::ClientMsg::export_all(&cfg)?;
    protocol::EngineMsg::export_all(&cfg)?;
    workspace::WorkspaceFile::export_all(&cfg)?;
    document::Document::export_all(&cfg)?;
    session::Analysis::export_all(&cfg)?;
    records::Check::export_all(&cfg)?;

    let js_dir = out.join("json-schema");
    std::fs::create_dir_all(&js_dir)?;
    let schemas = [
        ("ClientMsg", schemars::schema_for!(protocol::ClientMsg)),
        ("EngineMsg", schemars::schema_for!(protocol::EngineMsg)),
        ("Document", schemars::schema_for!(document::Document)),
        (
            "WorkspaceFile",
            schemars::schema_for!(workspace::WorkspaceFile),
        ),
        ("Query", schemars::schema_for!(session::Query)),
        ("QueryResult", schemars::schema_for!(session::QueryResult)),
        ("ObjectRecord", schemars::schema_for!(session::ObjectRecord)),
    ];
    for (name, schema) in schemas {
        std::fs::write(
            js_dir.join(format!("{name}.json")),
            serde_json::to_string_pretty(&schema)?,
        )?;
    }
    println!("wrote {} and {}", ts_dir.display(), js_dir.display());
    Ok(())
}
