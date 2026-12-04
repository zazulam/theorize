//! Ink blocks: handwriting stored as strokes in `ink/<id>.json`, beside the documents,
//! so the Markdown stays readable and the handwriting is versioned with it.

use super::Engine;
use crate::error::{Error, Result};
use std::fmt::Write as _;
use std::path::PathBuf;
use theorize_schema::InkId;
use theorize_schema::document::{Ink, InkStroke};

/// Largest ink file accepted (a few pages of dense handwriting).
const MAX_BYTES: usize = 4 * 1024 * 1024;
/// The drawing area's width in ink units.
pub const WIDTH: f32 = 1000.0;

impl Engine {
    fn ink_path(&self, id: &InkId) -> Result<PathBuf> {
        let s = id.as_str();
        // `ink_` then a ULID: nothing that could leave the folder.
        if !s[4..].chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::Protocol(format!("bad ink id `{s}`")));
        }
        Ok(self.workspace().root.join("ink").join(format!("{s}.json")))
    }

    /// An ink block's strokes (empty if it has none yet).
    pub fn ink(&self, id: &InkId) -> Result<Ink> {
        match std::fs::read_to_string(self.ink_path(id)?) {
            Ok(t) => serde_json::from_str(&t)
                .map_err(|e| Error::Protocol(format!("ink/{}.json: {e}", id.as_str()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ink {
                v: 1,
                strokes: vec![],
            }),
            Err(e) => Err(e.into()),
        }
    }

    /// Replace an ink block's strokes.
    pub fn save_ink(&self, id: &InkId, ink: &Ink) -> Result<()> {
        for s in &ink.strokes {
            if !is_hex_colour(&s.color) || !s.width.is_finite() || s.width <= 0.0 {
                return Err(Error::Protocol(
                    "an ink stroke has a bad colour or width".into(),
                ));
            }
            if s.points.iter().flatten().any(|v| !v.is_finite()) {
                return Err(Error::Protocol(
                    "an ink stroke has a point that isn't a number".into(),
                ));
            }
        }
        let text = serde_json::to_string(&Ink {
            v: 1,
            strokes: ink.strokes.clone(),
        })
        .expect("ink serialises");
        if text.len() > MAX_BYTES {
            return Err(Error::Protocol(format!(
                "this ink block is over {} MB; split it into two",
                MAX_BYTES >> 20
            )));
        }
        let path = self.ink_path(id)?;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, text)?;
        Ok(())
    }
}

fn is_hex_colour(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// Strokes as an SVG drawing `height` ink units tall (for exports and agents).
pub fn svg(ink: &Ink, height: u32, background: Option<&str>) -> String {
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {height}" width="{WIDTH}" height="{height}">"#
    );
    if let Some(bg) = background {
        let _ = write!(out, r#"<rect width="100%" height="100%" fill="{bg}"/>"#);
    }
    for s in &ink.strokes {
        stroke_svg(&mut out, s);
    }
    out.push_str("</svg>");
    out
}

fn stroke_svg(out: &mut String, s: &InkStroke) {
    let colour = if is_hex_colour(&s.color) {
        s.color.as_str()
    } else {
        "#000000"
    };
    match s.points.as_slice() {
        [] => {}
        [p] => {
            let _ = write!(
                out,
                r#"<circle cx="{:.1}" cy="{:.1}" r="{:.2}" fill="{colour}"/>"#,
                p[0],
                p[1],
                width_at(s.width, p[2]) / 2.0
            );
        }
        pts => {
            // One segment per pair of points, so pressure can vary along the stroke.
            for w in pts.windows(2) {
                let _ = write!(
                    out,
                    r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{colour}" stroke-width="{:.2}" stroke-linecap="round"/>"#,
                    w[0][0],
                    w[0][1],
                    w[1][0],
                    w[1][1],
                    width_at(s.width, (w[0][2] + w[1][2]) / 2.0)
                );
            }
        }
    }
}

/// A stroke's width at a pressure: half the base width at no pressure, 1.5× at full.
pub fn width_at(base: f32, pressure: f32) -> f32 {
    base * (0.5 + pressure.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_draws_each_stroke() {
        let ink = Ink {
            v: 1,
            strokes: vec![
                InkStroke {
                    color: "#112233".into(),
                    width: 2.0,
                    points: vec![[10.0, 10.0, 0.5], [20.0, 30.0, 1.0]],
                },
                InkStroke {
                    color: "#445566".into(),
                    width: 4.0,
                    points: vec![[50.0, 50.0, 0.5]],
                },
            ],
        };
        let s = svg(&ink, 200, Some("#ffffff"));
        assert!(s.contains(r##"viewBox="0 0 1000 200""##));
        assert!(s.contains("<line") && s.contains("#112233"));
        assert!(s.contains("<circle") && s.contains("#445566"));
    }
}
