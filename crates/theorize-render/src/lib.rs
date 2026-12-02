//! Theorize headless renderer: draws views of native objects to PNG with `tiny-skia` and
//! writes a precise text description ("facts") of what each picture shows, for agents
//! (MCP `snapshot_view`) and for accessibility summaries.
//!
//! ```ignore
//! let r = theorize_render::render(&value, "F", &ViewRequest::new("phase"), &env)?;
//! std::fs::write("F.png", &r.png)?;
//! println!("{}", r.facts);
//! ```
//!
//! Everything is computed on the calling thread (no threads, no IO), so the crate also
//! builds for `wasm32-unknown-unknown`.

mod canvas;
mod fmt;
mod font;
mod views;

use std::sync::Arc;

use serde_json::{Value as Json, json};
use theorize_native::{Env, FuncDef, FuncKind, Value};

pub use canvas::Rgb;

/// What to draw.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ViewRequest {
    /// The view kind (see [`supported_kinds`]), or `"auto"` for the object's default.
    pub kind: String,
    /// The view state: `camera {cx, cy, span}`, `trajectories [[x, y], …]`, `layers {…}`,
    /// `selection`, `x0`, … (any may be missing; `{}` is fine).
    #[serde(default)]
    pub state: Json,
    /// Image size in pixels (800 × 600 when 0).
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

impl ViewRequest {
    /// A request for `kind` with an empty state at the default size.
    pub fn new(kind: &str) -> ViewRequest {
        ViewRequest {
            kind: kind.to_owned(),
            state: json!({}),
            width: 0,
            height: 0,
        }
    }

    /// The same request with a state.
    pub fn with_state(mut self, state: Json) -> ViewRequest {
        self.state = state;
        self
    }

    /// The same request at another size.
    pub fn sized(mut self, width: u32, height: u32) -> ViewRequest {
        self.width = width;
        self.height = height;
        self
    }
}

/// A drawn view.
#[derive(Clone, Debug)]
pub struct Rendered {
    /// PNG bytes.
    pub png: Vec<u8>,
    /// The kind actually drawn.
    pub kind: String,
    /// A multi-line text description of what the view shows.
    pub facts: String,
    /// The same facts, structured.
    pub data: Json,
    /// `[xmin, ymin, xmax, ymax]` drawn, for 2-D views.
    pub region: Option<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RenderError {
    #[error("{ty} `{name}` has no `{kind}` view; available: {available}")]
    UnsupportedKind {
        ty: String,
        name: String,
        kind: String,
        available: String,
    },
    #[error("{ty} `{name}` has no views")]
    NoViews { ty: String, name: String },
    #[error("{0}")]
    Eval(String),
    #[error("image size {0}×{1} is out of range (1–4096)")]
    BadSize(u32, u32),
}

/// The view kind drawn for `"auto"`.
pub fn default_kind(value: &Value) -> Option<&'static str> {
    supported_kinds(value).first().copied()
}

/// Every view kind this renderer can draw for `value`, default first.
pub fn supported_kinds(value: &Value) -> Vec<&'static str> {
    match value {
        Value::Func(f) => match (f.kind, f.vars.len()) {
            (FuncKind::Field, 2) => vec!["phase"],
            (FuncKind::Real, 1) => vec!["plot"],
            (FuncKind::Real, 2) => vec!["contour"],
            (FuncKind::Complex, 1) => vec!["domain-colouring"],
            (FuncKind::Map, 1) => vec!["cobweb", "plot"],
            (FuncKind::Curve, 1) => vec!["curve"],
            _ => vec![],
        },
        Value::Matrix(m) => {
            if m.rows() == m.cols() && (m.rows() == 2 || m.rows() == 3) {
                vec!["linear-map", "matrix"]
            } else {
                vec!["matrix"]
            }
        }
        Value::Group(_) | Value::Subgroup(..) => vec!["cayley", "table", "lattice"],
        Value::Elem(..) => vec!["cayley", "table"],
        Value::Zmod(_) => vec!["table"],
        _ => vec![],
    }
}

fn resolve_kind(value: &Value, name: &str, kind: &str) -> Result<&'static str, RenderError> {
    let kinds = supported_kinds(value);
    if kinds.is_empty() {
        return Err(RenderError::NoViews {
            ty: value.type_name().into(),
            name: name.into(),
        });
    }
    let want = match kind {
        "" | "auto" => kinds[0],
        "domain-coloring" | "domain" => "domain-colouring",
        "heatmap" => "matrix",
        "graph" => "plot",
        k => k,
    };
    kinds
        .iter()
        .find(|k| **k == want)
        .copied()
        .ok_or_else(|| RenderError::UnsupportedKind {
            ty: value.type_name().into(),
            name: name.into(),
            kind: kind.into(),
            available: kinds.join(", "),
        })
}

/// Draw `value` as `req.kind` and describe it.
pub fn render(
    value: &Value,
    name: &str,
    req: &ViewRequest,
    env: &dyn Env,
) -> Result<Rendered, RenderError> {
    run(value, name, req, env, true)
}

/// The facts of a view without drawing it (cheaper: no rasterising, no PNG encoding).
pub fn describe(
    value: &Value,
    name: &str,
    req: &ViewRequest,
    env: &dyn Env,
) -> Result<(String, Json), RenderError> {
    let r = run(value, name, req, env, false)?;
    Ok((r.facts, r.data))
}

fn run(
    value: &Value,
    name: &str,
    req: &ViewRequest,
    env: &dyn Env,
    draw: bool,
) -> Result<Rendered, RenderError> {
    let kind = resolve_kind(value, name, &req.kind)?;
    let (w, h) = (
        if req.width == 0 { 800 } else { req.width },
        if req.height == 0 { 600 } else { req.height },
    );
    if w > 4096 || h > 4096 {
        return Err(RenderError::BadSize(w, h));
    }
    let value = with_current_params(value, env);
    let cx = views::Ctx {
        value: &value,
        name,
        state: &req.state,
        w,
        h,
        draw,
        env,
    };
    let out = views::dispatch(kind, &cx)?;
    let mut data = out.data;
    if let Json::Object(m) = &mut data {
        m.insert("kind".into(), json!(kind));
        m.insert("object".into(), json!(name));
        m.insert("type".into(), json!(value.type_name()));
        if let Some(r) = out.region {
            m.insert("region".into(), json!(r));
        }
    }
    Ok(Rendered {
        png: out.canvas.map(|c| c.png()).unwrap_or_default(),
        kind: kind.to_owned(),
        facts: out.facts,
        data,
        region: out.region,
    })
}

/// A function whose captured param values are replaced by the env's current ones.
fn with_current_params(value: &Value, env: &dyn Env) -> Value {
    let Value::Func(f) = value else {
        return value.clone();
    };
    let mut changed = false;
    let mut def: FuncDef = (**f).clone();
    for (k, v) in def.env.iter_mut() {
        if let Some(x) = env.param(k).and_then(|p| p.as_f64())
            && x != *v
        {
            *v = x;
            changed = true;
        }
    }
    if changed {
        Value::Func(Arc::new(def))
    } else {
        value.clone()
    }
}
