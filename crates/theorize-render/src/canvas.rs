//! Drawing on a `tiny-skia` pixmap: the Blackboard palette, a world-to-pixel frame, lines,
//! markers, axes and bitmap text.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash,
    Transform,
};

use crate::font;

/// An sRGB colour with alpha in `[0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub u8, pub u8, pub u8, pub f32);

impl Rgb {
    pub const fn hex(h: u32) -> Rgb {
        Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8, 1.0)
    }
    pub fn alpha(self, a: f32) -> Rgb {
        Rgb(self.0, self.1, self.2, a.clamp(0.0, 1.0))
    }
    fn color(self) -> Color {
        let mut c = Color::from_rgba8(self.0, self.1, self.2, 255);
        c.set_alpha(self.3);
        c
    }
    /// Linear mix with `other` (`t = 0` is `self`).
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(
            m(self.0, other.0),
            m(self.1, other.1),
            m(self.2, other.2),
            self.3,
        )
    }
    /// From HSL (h in degrees, s and l in `[0, 1]`), as v1's `hsl`.
    pub fn hsl(h: f64, s: f64, l: f64) -> Rgb {
        let h = (h % 360.0 + 360.0) % 360.0 / 30.0;
        let a = s * l.min(1.0 - l);
        let f = |n: f64| {
            let k = (n + h) % 12.0;
            (255.0 * (l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))).round() as u8
        };
        Rgb(f(0.0), f(8.0), f(4.0), 1.0)
    }
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// The Blackboard palette (product design §9).
pub mod pal {
    use super::Rgb;
    pub const BG: Rgb = Rgb::hex(0x0f1013);
    pub const PANEL: Rgb = Rgb::hex(0x15171b);
    pub const PANEL2: Rgb = Rgb::hex(0x1d2026);
    pub const GRID: Rgb = Rgb::hex(0x2a2e35);
    pub const INK: Rgb = Rgb::hex(0xece8df);
    pub const MUTED: Rgb = Rgb::hex(0xa3a6ad);
    pub const ACCENT: Rgb = Rgb::hex(0x8cc8ff);
    pub const STABLE: Rgb = Rgb::hex(0x7fd6a0);
    pub const UNSTABLE: Rgb = Rgb::hex(0xff7b6b);
    pub const WARN: Rgb = Rgb::hex(0xf2c46b);
    /// Categorical series: equal-ish lightness hues that read on the dark ground.
    pub const SERIES: [Rgb; 8] = [
        Rgb::hex(0xf2c14e),
        Rgb::hex(0x5fd4c4),
        Rgb::hex(0xe88bd2),
        Rgb::hex(0xa6d86b),
        Rgb::hex(0xb39dff),
        Rgb::hex(0xf09a5b),
        Rgb::hex(0x6fb3ff),
        Rgb::hex(0xff8f8f),
    ];
    /// x-nullcline (`ẋ = 0`) and y-nullcline (`ẏ = 0`).
    pub const NULL_X: Rgb = Rgb::hex(0xf09a5b);
    pub const NULL_Y: Rgb = Rgb::hex(0xe88bd2);
}

/// Maps a world rectangle onto a pixel rectangle (y up in the world).
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    /// Pixel rectangle: left, top, width, height.
    pub px: f64,
    pub py: f64,
    pub pw: f64,
    pub ph: f64,
}

impl Frame {
    pub fn new(world: [f64; 4], px: [f64; 4]) -> Frame {
        Frame {
            x0: world[0],
            y0: world[1],
            x1: world[2],
            y1: world[3],
            px: px[0],
            py: px[1],
            pw: px[2],
            ph: px[3],
        }
    }
    pub fn sx(&self, x: f64) -> f32 {
        (self.px + (x - self.x0) / (self.x1 - self.x0) * self.pw) as f32
    }
    pub fn sy(&self, y: f64) -> f32 {
        (self.py + (self.y1 - y) / (self.y1 - self.y0) * self.ph) as f32
    }
    pub fn s(&self, p: [f64; 2]) -> (f32, f32) {
        (self.sx(p[0]), self.sy(p[1]))
    }
    /// World units per pixel (x).
    pub fn upp(&self) -> f64 {
        (self.x1 - self.x0) / self.pw
    }
}

/// A drawing surface.
pub struct Canvas {
    pub pm: Pixmap,
    pub w: u32,
    pub h: u32,
    /// Text scale: pixels per font unit.
    pub ts: f32,
}

fn paint(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.color());
    p.anti_alias = true;
    p
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        let mut pm = Pixmap::new(w.max(1), h.max(1)).expect("non-zero size");
        pm.fill(pal::BG.color());
        let ts = ((w.min(h) as f32) / 300.0).round().clamp(1.0, 4.0);
        Canvas { pm, w, h, ts }
    }

    pub fn png(&self) -> Vec<u8> {
        self.pm.encode_png().unwrap_or_default()
    }

    /// Set every pixel to an opaque colour `f(x, y)` (row-major, top-left origin).
    pub fn pixels(&mut self, f: impl Fn(u32, u32) -> Rgb) {
        let w = self.w;
        let data = self.pm.data_mut();
        for (k, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let c = f(k as u32 % w, k as u32 / w);
            px[0] = c.0;
            px[1] = c.1;
            px[2] = c.2;
            px[3] = 255;
        }
    }

    /// Set pixels from a precomputed opaque colour buffer (`w × h`).
    pub fn put(&mut self, cols: &[Rgb]) {
        for (px, c) in self
            .pm
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(cols)
        {
            px[0] = c.0;
            px[1] = c.1;
            px[2] = c.2;
            px[3] = 255;
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
            let mut p = paint(c);
            p.anti_alias = false;
            self.pm.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, width: f32) {
        let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
        self.polyline(&pts, c, width, None);
    }

    /// A polyline; non-finite points break it.
    pub fn polyline(&mut self, pts: &[(f32, f32)], c: Rgb, width: f32, dash: Option<&[f32]>) {
        let mut pb = PathBuilder::new();
        let mut pen = false;
        let lim = 1e5f32;
        for &(x, y) in pts {
            if !(x.is_finite() && y.is_finite()) || x.abs() > lim || y.abs() > lim {
                pen = false;
                continue;
            }
            if pen {
                pb.line_to(x, y);
            } else {
                pb.move_to(x, y);
                pen = true;
            }
        }
        let Some(path) = pb.finish() else { return };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: dash.and_then(|d| StrokeDash::new(d.to_vec(), 0.0)),
            ..Stroke::default()
        };
        self.pm
            .stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb, width: f32) {
        self.polyline(&[a, b], c, width, None);
    }

    pub fn polygon(&mut self, pts: &[(f32, f32)], fill: Option<Rgb>, stroke: Option<(Rgb, f32)>) {
        let mut pb = PathBuilder::new();
        for (k, &(x, y)) in pts.iter().enumerate() {
            if k == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.close();
        let Some(path) = pb.finish() else { return };
        if let Some(f) = fill {
            self.pm.fill_path(
                &path,
                &paint(f),
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
        if let Some((c, w)) = stroke {
            let s = Stroke {
                width: w,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint(c), &s, Transform::identity(), None);
        }
    }

    pub fn circle(
        &mut self,
        x: f32,
        y: f32,
        r: f32,
        fill: Option<Rgb>,
        stroke: Option<(Rgb, f32)>,
    ) {
        let Some(path) = PathBuilder::from_circle(x, y, r.max(0.1)) else {
            return;
        };
        if let Some(f) = fill {
            self.pm.fill_path(
                &path,
                &paint(f),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        if let Some((c, w)) = stroke {
            let s = Stroke {
                width: w,
                ..Stroke::default()
            };
            self.pm
                .stroke_path(&path, &paint(c), &s, Transform::identity(), None);
        }
    }

    /// A filled triangular arrowhead at `tip` pointing along `(dx, dy)` (pixels).
    pub fn arrowhead(&mut self, tip: (f32, f32), dir: (f32, f32), size: f32, c: Rgb) {
        let m = dir.0.hypot(dir.1);
        if m.is_nan() || m <= 1e-6 {
            return;
        }
        let (ux, uy) = (dir.0 / m, dir.1 / m);
        let (nx, ny) = (-uy, ux);
        let back = (tip.0 - ux * size, tip.1 - uy * size);
        let w = size * 0.5;
        self.polygon(
            &[
                tip,
                (back.0 + nx * w, back.1 + ny * w),
                (back.0 - nx * w, back.1 - ny * w),
            ],
            Some(c),
            None,
        );
    }

    /// An arrow from `a` to `b` with a head.
    pub fn arrow(&mut self, a: (f32, f32), b: (f32, f32), c: Rgb, width: f32, head: f32) {
        let d = (b.0 - a.0, b.1 - a.1);
        let m = d.0.hypot(d.1);
        if m < 1e-3 {
            return;
        }
        let h = head.min(m * 0.6);
        let stem = (b.0 - d.0 / m * h * 0.8, b.1 - d.1 / m * h * 0.8);
        self.line(a, stem, c, width);
        self.arrowhead(b, d, h, c);
    }

    pub fn cross(&mut self, x: f32, y: f32, r: f32, c: Rgb, width: f32) {
        self.line((x - r, y - r), (x + r, y + r), c, width);
        self.line((x - r, y + r), (x + r, y - r), c, width);
    }

    /// Text with its top-left corner at `(x, y)`; returns the width drawn.
    pub fn text(&mut self, x: f32, y: f32, s: &str, c: Rgb) -> f32 {
        self.text_scaled(x, y, s, c, self.ts)
    }

    pub fn text_scaled(&mut self, x: f32, y: f32, s: &str, c: Rgb, k: f32) -> f32 {
        let mut p = paint(c);
        p.anti_alias = false;
        let mut pen = x;
        let mut pb = PathBuilder::new();
        let mut any = false;
        for ch in s.chars() {
            let (cells, adv) = font::glyph(ch);
            for (cx, cy) in cells {
                if let Some(r) = Rect::from_xywh(
                    (pen + cx as f32 * k).round(),
                    (y + cy as f32 * k).round(),
                    k,
                    k,
                ) {
                    pb.push_rect(r);
                    any = true;
                }
            }
            pen += adv as f32 * k;
        }
        if any && let Some(path) = pb.finish() {
            self.pm
                .fill_path(&path, &p, FillRule::Winding, Transform::identity(), None);
        }
        pen - x - k
    }

    pub fn text_width(&self, s: &str) -> f32 {
        font::width(s) as f32 * self.ts
    }

    /// Glyph height (cap height) in pixels.
    pub fn text_height(&self) -> f32 {
        7.0 * self.ts
    }

    /// Text on a dark rounded-ish backing so it reads over busy pictures.
    pub fn label(&mut self, x: f32, y: f32, s: &str, c: Rgb) {
        let w = self.text_width(s);
        let h = self.text_height();
        let p = 2.0 * self.ts;
        self.rect(x - p, y - p, w + 2.0 * p, h + 2.0 * p, pal::BG.alpha(0.78));
        self.text(x, y, s, c);
    }

    /// Text centred on `(x, y)`.
    pub fn text_centred(&mut self, x: f32, y: f32, s: &str, c: Rgb) {
        let w = self.text_width(s);
        let h = self.text_height();
        self.text(x - w / 2.0, y - h / 2.0, s, c);
    }

    /// Title at the top-left on a panel band.
    pub fn title(&mut self, s: &str) {
        let pad = 4.0 * self.ts;
        let w = self.text_width(s);
        self.rect(
            0.0,
            0.0,
            w + 2.0 * pad,
            self.text_height() + 2.0 * pad,
            pal::PANEL.alpha(0.88),
        );
        self.text(pad, pad, s, pal::INK);
    }

    /// A legend box at the top-right: (swatch drawer, label) rows.
    pub fn legend(&mut self, items: &[(LegendMark, &str)]) {
        if items.is_empty() {
            return;
        }
        let ts = self.ts;
        let pad = 4.0 * ts;
        let row = 11.0 * ts;
        let sw = 12.0 * ts;
        let tw = items
            .iter()
            .map(|(_, s)| self.text_width(s))
            .fold(0.0, f32::max);
        let bw = pad * 3.0 + sw + tw;
        let bh = pad * 2.0 + row * items.len() as f32 - 4.0 * ts;
        let x = self.w as f32 - bw - 6.0 * ts;
        let y = 6.0 * ts;
        self.rect(x, y, bw, bh, pal::PANEL.alpha(0.9));
        self.stroke_rect(x, y, bw, bh, pal::GRID, 1.0);
        for (k, (m, s)) in items.iter().enumerate() {
            let cy = y + pad + row * k as f32 + 3.5 * ts;
            let cx = x + pad + sw / 2.0;
            self.legend_mark(*m, cx, cy, sw);
            self.text(x + 2.0 * pad + sw, cy - 3.5 * ts, s, pal::INK);
        }
    }

    pub fn legend_mark(&mut self, m: LegendMark, cx: f32, cy: f32, sw: f32) {
        let ts = self.ts;
        match m {
            LegendMark::Line(c, w) => self.line((cx - sw / 2.0, cy), (cx + sw / 2.0, cy), c, w),
            LegendMark::Dashed(c, w) => self.polyline(
                &[(cx - sw / 2.0, cy), (cx + sw / 2.0, cy)],
                c,
                w,
                Some(&[3.0 * ts, 2.0 * ts]),
            ),
            LegendMark::Filled(c) => self.circle(cx, cy, 3.5 * ts, Some(c), Some((pal::BG, 1.5))),
            LegendMark::Hollow(c) => self.circle(cx, cy, 3.0 * ts, Some(pal::BG), Some((c, 2.0))),
            LegendMark::Cross(c) => self.cross(cx, cy, 3.0 * ts, c, 2.0),
            LegendMark::Square(c) => {
                self.rect(cx - 4.0 * ts, cy - 4.0 * ts, 8.0 * ts, 8.0 * ts, c);
                self.stroke_rect(
                    cx - 4.0 * ts,
                    cy - 4.0 * ts,
                    8.0 * ts,
                    8.0 * ts,
                    pal::MUTED,
                    1.0,
                );
            }
            LegendMark::Ring(c) => {
                self.circle(cx, cy, 3.5 * ts, Some(pal::BG), Some((c, 2.0)));
                self.circle(cx, cy, 1.2 * ts, Some(c), None);
            }
        }
    }

    /// Light grid, axes through the origin when visible, and tick numbers.
    pub fn axes(&mut self, f: &Frame) {
        let ts = self.ts;
        let xt = ticks(f.x0, f.x1, (f.pw / (70.0 * ts as f64)).max(2.0));
        let yt = ticks(f.y0, f.y1, (f.ph / (55.0 * ts as f64)).max(2.0));
        let (top, bot) = (f.py as f32, (f.py + f.ph) as f32);
        let (lft, rgt) = (f.px as f32, (f.px + f.pw) as f32);
        for &x in &xt.0 {
            let sxp = f.sx(x);
            self.line((sxp, top), (sxp, bot), pal::GRID.alpha(0.55), 1.0);
        }
        for &y in &yt.0 {
            let syp = f.sy(y);
            self.line((lft, syp), (rgt, syp), pal::GRID.alpha(0.55), 1.0);
        }
        if f.x0 <= 0.0 && f.x1 >= 0.0 {
            let sxp = f.sx(0.0);
            self.line((sxp, top), (sxp, bot), pal::GRID.mix(pal::MUTED, 0.35), 1.5);
        }
        if f.y0 <= 0.0 && f.y1 >= 0.0 {
            let syp = f.sy(0.0);
            self.line((lft, syp), (rgt, syp), pal::GRID.mix(pal::MUTED, 0.35), 1.5);
        }
        // tick numbers along the bottom and left edges
        let th = self.text_height();
        for &x in &xt.0 {
            let s = tick_label(x, xt.1);
            let w = self.text_width(&s);
            let sxp = f.sx(x) - w / 2.0;
            if sxp > lft + 30.0 * ts && sxp + w < rgt - 2.0 {
                self.label(sxp, bot - th - 3.0 * ts, &s, pal::MUTED);
            }
        }
        for &y in &yt.0 {
            let s = tick_label(y, yt.1);
            let syp = f.sy(y) - th / 2.0;
            if syp > top + 16.0 * ts && syp + th < bot - th - 6.0 * ts {
                self.label(lft + 3.0 * ts, syp, &s, pal::MUTED);
            }
        }
    }
}

/// Legend swatches.
#[derive(Clone, Copy, Debug)]
pub enum LegendMark {
    Line(Rgb, f32),
    Dashed(Rgb, f32),
    Filled(Rgb),
    Hollow(Rgb),
    Cross(Rgb),
    Square(Rgb),
    Ring(Rgb),
}

/// "Nice" tick positions covering `[a, b]`, about `n` of them, and the step.
pub fn ticks(a: f64, b: f64, n: f64) -> (Vec<f64>, f64) {
    let span = b - a;
    if !(span > 0.0 && span.is_finite()) {
        return (vec![], 1.0);
    }
    let raw = span / n.max(1.0);
    let mag = 10f64.powf(raw.log10().floor());
    let r = raw / mag;
    let step = mag
        * if r < 1.5 {
            1.0
        } else if r < 3.0 {
            2.0
        } else if r < 7.0 {
            5.0
        } else {
            10.0
        };
    let mut out = Vec::new();
    let mut k = (a / step).ceil();
    while k * step <= b + 1e-9 * span {
        let v = k * step;
        out.push(if v.abs() < 1e-12 * step { 0.0 } else { v });
        k += 1.0;
    }
    (out, step)
}

fn tick_label(v: f64, step: f64) -> String {
    let dec = (-step.log10().floor()).max(0.0) as usize;
    let s = format!("{v:.dec$}");
    let s = if s.starts_with('-') && s.trim_start_matches(['-', '0', '.']).is_empty() {
        s[1..].to_owned()
    } else {
        s
    };
    s.replace('-', "−")
}
