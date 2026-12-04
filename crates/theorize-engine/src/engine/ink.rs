//! Ink blocks: handwriting stored as strokes in `ink/<id>.json`, beside the documents,
//! so the Markdown stays readable and the handwriting is versioned with it.

use super::Engine;
use crate::error::{Error, Result};
use std::fmt::Write as _;
use std::path::PathBuf;
use theorize_schema::InkId;
use theorize_schema::document::{Ink, InkStroke};
use theorize_schema::protocol::PendingInk;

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
                ..Default::default()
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
        // The review mark stays with the file: clients send strokes only.
        let reviewed = self.ink(id).ok().and_then(|old| old.reviewed);
        self.write_ink(
            id,
            &Ink {
                v: 1,
                strokes: ink.strokes.clone(),
                reviewed,
            },
        )
    }

    fn write_ink(&self, id: &InkId, ink: &Ink) -> Result<()> {
        let text = serde_json::to_string(ink).expect("ink serialises");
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

impl Engine {
    /// Mark an ink block's handwriting as reviewed as it is now: the user accepted a
    /// transcription of it, or said it needs none.
    pub fn mark_ink_reviewed(&self, id: &InkId) -> Result<()> {
        let mut ink = self.ink(id)?;
        if ink.strokes.is_empty() {
            return Ok(());
        }
        ink.reviewed = Some(fingerprint(&ink));
        self.write_ink(id, &ink)
    }

    /// A document's ink blocks with handwriting nobody has reviewed as text (or that
    /// changed since), in document order.
    pub fn pending_ink(&mut self, doc: &theorize_schema::DocId) -> Result<Vec<PendingInk>> {
        let d = self
            .document(doc)
            .ok_or_else(|| Error::NoDocument(doc.to_string()))?;
        let ids: Vec<InkId> = d
            .blocks
            .iter()
            .filter_map(|b| match b {
                theorize_schema::document::Block::Ink(k) => Some(k.id.clone()),
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for id in ids {
            let Ok(ink) = self.ink(&id) else { continue };
            if ink.strokes.is_empty() || ink.reviewed.as_deref() == Some(&fingerprint(&ink)) {
                continue;
            }
            out.push(PendingInk {
                ink_id: id,
                strokes: ink.strokes.len() as u32,
                changed: ink.reviewed.is_some(),
            });
        }
        Ok(out)
    }
}

/// The strokes' fingerprint (what `reviewed` records).
pub fn fingerprint(ink: &Ink) -> String {
    let text = serde_json::to_string(&ink.strokes).expect("strokes serialise");
    crate::docs::sha256_hex(text.as_bytes())[..16].to_owned()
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

/// Margin around the handwriting in a PNG, in ink units.
const PNG_MARGIN: f32 = 24.0;
/// Largest side of a PNG, in pixels.
const PNG_MAX: f32 = 2000.0;

/// The handwriting as a PNG, cropped to the strokes, dark ink on white paper (for
/// agents and recognisers). `None` if there are no strokes.
pub fn png(ink: &Ink) -> Option<Vec<u8>> {
    use tiny_skia::{Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for s in &ink.strokes {
        let pad = width_at(s.width, 1.0);
        for p in &s.points {
            x0 = x0.min(p[0] - pad);
            y0 = y0.min(p[1] - pad);
            x1 = x1.max(p[0] + pad);
            y1 = y1.max(p[1] + pad);
        }
    }
    if x0 > x1 {
        return None;
    }
    let (x0, y0) = (x0 - PNG_MARGIN, y0 - PNG_MARGIN);
    let (w, h) = (x1 + PNG_MARGIN - x0, y1 + PNG_MARGIN - y0);
    // Twice the ink units, so thin strokes stay legible, but never huge.
    let scale = (2.0f32).min(PNG_MAX / w.max(h));
    let mut pm = Pixmap::new(
        ((w * scale).ceil() as u32).max(1),
        ((h * scale).ceil() as u32).max(1),
    )?;
    pm.fill(Color::WHITE);
    let tf = Transform::from_translate(-x0, -y0).post_scale(scale, scale);
    for s in &ink.strokes {
        let mut paint = Paint::default();
        let (r, g, b) = rgb(&s.color);
        paint.set_color_rgba8(r, g, b, 255);
        paint.anti_alias = true;
        match s.points.as_slice() {
            [] => {}
            [p] => {
                if let Some(c) = PathBuilder::from_circle(p[0], p[1], width_at(s.width, p[2]) / 2.0)
                {
                    pm.fill_path(&c, &paint, FillRule::Winding, tf, None);
                }
            }
            pts => {
                for seg in pts.windows(2) {
                    let mut pb = PathBuilder::new();
                    pb.move_to(seg[0][0], seg[0][1]);
                    pb.line_to(seg[1][0], seg[1][1]);
                    let Some(path) = pb.finish() else { continue };
                    let stroke = Stroke {
                        width: width_at(s.width, (seg[0][2] + seg[1][2]) / 2.0),
                        line_cap: LineCap::Round,
                        ..Stroke::default()
                    };
                    pm.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
        }
    }
    pm.encode_png().ok()
}

fn rgb(c: &str) -> (u8, u8, u8) {
    if !is_hex_colour(c) {
        return (0, 0, 0);
    }
    let h = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0);
    (h(1), h(3), h(5))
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
            reviewed: None,
        };
        let s = svg(&ink, 200, Some("#ffffff"));
        assert!(s.contains(r##"viewBox="0 0 1000 200""##));
        assert!(s.contains("<line") && s.contains("#112233"));
        assert!(s.contains("<circle") && s.contains("#445566"));
    }

    #[test]
    fn png_is_cropped_to_the_strokes() {
        assert!(
            png(&Ink {
                v: 1,
                strokes: vec![],
                ..Default::default()
            })
            .is_none()
        );
        let ink = Ink {
            v: 1,
            strokes: vec![InkStroke {
                color: "#1a1a2e".into(),
                width: 3.0,
                points: vec![[100.0, 100.0, 0.5], [300.0, 150.0, 0.5]],
            }],
            reviewed: None,
        };
        let bytes = png(&ink).unwrap();
        let pm = tiny_skia::Pixmap::decode_png(&bytes).unwrap();
        // 200×50 of strokes, plus pen width and margins, at 2×.
        assert!((480..=520).contains(&pm.width()), "{}", pm.width());
        assert!((180..=220).contains(&pm.height()), "{}", pm.height());
        // Paper at the corner, ink in the middle of the line.
        let px = |x: u32, y: u32| pm.pixel(x, y).unwrap();
        assert_eq!(px(0, 0).red(), 255);
        assert!(px(pm.width() / 2, pm.height() / 2).red() < 128);
    }
}
