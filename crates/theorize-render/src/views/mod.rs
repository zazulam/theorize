//! The view kinds. Each computes its analyses once, describes them, and draws them when asked.

mod complex;
mod contour;
mod groups;
mod linear;
mod phase;
mod plot;

use serde_json::{Value as Json, json};
use theorize_native::{Env, FuncDef, Value};

use crate::RenderError;
use crate::canvas::{Canvas, Frame};
use crate::fmt;

pub struct Ctx<'a> {
    pub value: &'a Value,
    pub name: &'a str,
    pub state: &'a Json,
    pub w: u32,
    pub h: u32,
    pub draw: bool,
    pub env: &'a dyn Env,
}

pub struct Out {
    pub canvas: Option<Canvas>,
    pub facts: String,
    pub data: Json,
    pub region: Option<[f64; 4]>,
}

pub fn dispatch(kind: &str, cx: &Ctx) -> Result<Out, RenderError> {
    match kind {
        "phase" => phase::render(cx),
        "plot" => plot::plot(cx),
        "cobweb" => plot::cobweb(cx),
        "curve" => plot::curve(cx),
        "contour" => contour::render(cx),
        "domain-colouring" => complex::render(cx),
        "linear-map" => linear::linear_map(cx),
        "matrix" => linear::heatmap(cx),
        "cayley" => groups::cayley(cx),
        "table" => groups::table(cx),
        "lattice" => groups::lattice(cx),
        other => Err(RenderError::Eval(format!("unknown view kind `{other}`"))),
    }
}

// ── state helpers ────────────────────────────────────────────────────────────

impl Ctx<'_> {
    pub fn f64(&self, key: &str) -> Option<f64> {
        self.state
            .get(key)
            .and_then(Json::as_f64)
            .filter(|x| x.is_finite())
    }
    pub fn bool(&self, path: &[&str], default: bool) -> bool {
        let mut v = self.state;
        for k in path {
            match v.get(k) {
                Some(x) => v = x,
                None => return default,
            }
        }
        v.as_bool().unwrap_or(default)
    }
    pub fn str(&self, path: &[&str]) -> Option<&str> {
        let mut v = self.state;
        for k in path {
            v = v.get(k)?;
        }
        v.as_str()
    }
    pub fn points(&self, key: &str) -> Vec<[f64; 2]> {
        self.state
            .get(key)
            .and_then(Json::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        let p = p.as_array()?;
                        Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
                    })
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn canvas(&self) -> Option<Canvas> {
        self.draw.then(|| Canvas::new(self.w, self.h))
    }

    /// A world rectangle with equal x and y scales: from `camera {cx, cy, span}` (span = x
    /// width), else the square `[−d, d]² ` (or `default`) fitted inside the image.
    pub fn region_equal(&self, default: [f64; 4]) -> [f64; 4] {
        let aspect = self.h as f64 / self.w as f64;
        if let Some(cam) = self.state.get("camera") {
            let g = |k: &str| cam.get(k).and_then(Json::as_f64).filter(|x| x.is_finite());
            if let Some(span) = g("span").filter(|s| *s > 0.0) {
                let (cx, cy) = (g("cx").unwrap_or(0.0), g("cy").unwrap_or(0.0));
                let hh = span * aspect / 2.0;
                return [cx - span / 2.0, cy - hh, cx + span / 2.0, cy + hh];
            }
        }
        if let Some(r) = self.region_explicit() {
            return r;
        }
        let [x0, y0, x1, y1] = default;
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (mut w, mut h) = (x1 - x0, y1 - y0);
        if h / w > aspect {
            w = h / aspect;
        } else {
            h = w * aspect;
        }
        [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]
    }

    /// `state.region = [xmin, ymin, xmax, ymax]`, if given.
    pub fn region_explicit(&self) -> Option<[f64; 4]> {
        let a = self.state.get("region")?.as_array()?;
        let v: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
        (v.len() == 4 && v[2] > v[0] && v[3] > v[1] && v.iter().all(|x| x.is_finite()))
            .then(|| [v[0], v[1], v[2], v[3]])
    }

    /// The pixel frame for a world rectangle filling the image.
    pub fn frame(&self, r: [f64; 4]) -> Frame {
        Frame::new(r, [0.0, 0.0, self.w as f64, self.h as f64])
    }

    pub fn func(&self) -> Result<&FuncDef, RenderError> {
        match self.value {
            Value::Func(f) => Ok(f),
            _ => Err(RenderError::Eval("not a function".into())),
        }
    }
}

/// `"mu = 0.3"` for each param or numeric constant a function reads, and the JSON map.
pub fn params(f: &FuncDef, env: &dyn Env) -> (String, Json) {
    let mut parts = Vec::new();
    let mut map = serde_json::Map::new();
    for (k, v) in &f.env {
        let is_param = env.param(k).is_some();
        parts.push(format!("{k} = {}", fmt::num(*v, 6)));
        map.insert(k.clone(), json!({ "value": v, "param": is_param }));
    }
    (parts.join(", "), Json::Object(map))
}

/// `F(x, y)` with param values: `F(x, y) with mu = 0.3`.
pub fn func_title(f: &FuncDef, env: &dyn Env) -> (String, String, Json) {
    let sig = format!("{}({})", f.name, f.vars.join(", "));
    let (p, pj) = params(f, env);
    (sig, p, pj)
}

/// Join facts lines.
pub fn facts_text(lines: Vec<String>) -> String {
    lines
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
