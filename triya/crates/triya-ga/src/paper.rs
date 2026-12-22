// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Drawing `triya-drawing`'s paper (its tables and the orientation diagram) onto an upstream
//! drawing: [`PaperPlotter`] is a [`Plotter`] that collects pen strokes and texts, and
//! [`Strokes::draw`] puts them in one sheet sketch (or a view's sketch) and the texts in notes.
//!
//! A sheet sketch draws every curve with one pen and no dashes, so centre and hidden lines are
//! cut into dashes here; hatching is left out (upstream's section views hatch themselves).

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use solidcraft_engine::{EngineError, Session};
use triya_drawing::model::{Layer, LineStyle, P2};
use triya_drawing::plot::{Align, Plotter};

/// A text: `at` is where its line's middle height is, left end, middle or right end by `align`.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: P2,
    pub cap: f64,
    pub align: Align,
    pub text: String,
}

/// A sans face's capital height as a share of its size: what turns `triya-drawing`'s text
/// heights (font sizes) into upstream's cap heights.
pub const CAP: f64 = 0.72;

/// What a plot drew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strokes {
    /// Polylines (two or more points; a closed one repeats its first point).
    pub polylines: Vec<Vec<P2>>,
    /// (centre, radius, start, end) counter-clockwise, radians.
    pub arcs: Vec<(P2, f64, f64, f64)>,
    pub circles: Vec<(P2, f64)>,
    pub texts: Vec<Text>,
}

/// Dash patterns on paper (mm): on, off, on, off …
fn pattern(style: LineStyle) -> Option<&'static [f64]> {
    match style {
        LineStyle::Continuous => None,
        LineStyle::Hidden | LineStyle::Dashed => Some(&[3.0, 1.5]),
        LineStyle::Center => Some(&[12.0, 1.5, 1.5, 1.5]),
        LineStyle::Phantom => Some(&[12.0, 1.5, 1.5, 1.5, 1.5, 1.5]),
    }
}

/// A polyline cut into dashes of `pat` (the dashes are polylines of their own).
fn dashes(pts: &[P2], pat: &[f64]) -> Vec<Vec<P2>> {
    let total: f64 = pat.iter().sum();
    if total <= 0.0 {
        return vec![pts.to_vec()];
    }
    let mut out: Vec<Vec<P2>> = Vec::new();
    let (mut i, mut left, mut on) = (0usize, pat.first().copied().unwrap_or(1.0), true);
    let mut cur: Vec<P2> = pts.first().map(|p| vec![*p]).unwrap_or_default();
    for w in pts.windows(2) {
        let [a, b] = [w[0], w[1]];
        let len = a.dist(b);
        let mut t = 0.0;
        while len - t > 1e-9 {
            let step = left.min(len - t);
            t += step;
            left -= step;
            let p = a.add(b.sub(a).mul(t / len));
            if on {
                cur.push(p);
            }
            if left <= 1e-9 {
                if on && cur.len() >= 2 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                on = !on;
                i = (i + 1) % pat.len();
                left = pat.get(i).copied().unwrap_or(1.0);
                if on {
                    cur.push(p);
                }
            }
        }
    }
    if on && cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// Points on an arc, about one per 2 mm (at least 8).
fn arc_points(c: P2, r: f64, a: f64, b: f64) -> Vec<P2> {
    let mut sweep = b - a;
    while sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let n = ((r * sweep / 2.0).ceil() as usize).clamp(8, 720);
    (0..=n).map(|i| a + sweep * i as f64 / n as f64).map(|t| P2::new(c.x + r * t.det_cos(), c.y + r * t.det_sin())).collect()
}

/// Collects a plot as [`Strokes`].
#[derive(Debug, Default)]
pub struct PaperPlotter {
    pub out: Strokes,
    layer: Layer,
    style: LineStyle,
    /// Text capitals as a share of the 0.1 writers' font size: [`CAP`], or 1 for text that matches
    /// upstream's own (a dimension's text drawn fixed reads like the measured ones beside it).
    cap_of_height: f64,
}

impl PaperPlotter {
    pub fn new() -> PaperPlotter {
        PaperPlotter { cap_of_height: CAP, ..PaperPlotter::default() }
    }

    /// One whose text capitals are as tall as the font size it is given.
    pub fn with_full_caps() -> PaperPlotter {
        PaperPlotter { cap_of_height: 1.0, ..PaperPlotter::default() }
    }

    fn skip(&self) -> bool {
        self.layer == Layer::Hatch
    }

    fn push(&mut self, pts: Vec<P2>) {
        if pts.len() < 2 || pts.iter().any(|p| !p.is_finite()) {
            return;
        }
        match pattern(self.style) {
            Some(pat) => self.out.polylines.extend(dashes(&pts, pat)),
            None => self.out.polylines.push(pts),
        }
    }
}

impl Plotter for PaperPlotter {
    fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
    }
    fn set_line_style(&mut self, style: LineStyle) {
        self.style = style;
    }
    fn set_width(&mut self, _width: f64) {}
    fn line(&mut self, a: P2, b: P2) {
        if !self.skip() && a.dist(b) > 1e-6 {
            self.push(vec![a, b]);
        }
    }
    fn polyline(&mut self, pts: &[P2], closed: bool) {
        if self.skip() {
            return;
        }
        let mut v = pts.to_vec();
        v.dedup_by(|a, b| a.dist(*b) <= 1e-6);
        if closed
            && v.len() > 2
            && let Some(f) = v.first().copied()
        {
            v.push(f);
        }
        self.push(v);
    }
    fn arc(&mut self, center: P2, radius: f64, start: f64, end: f64) {
        if self.skip() || !(radius.is_finite() && radius > 1e-6 && center.is_finite() && start.is_finite() && end.is_finite()) {
            return;
        }
        match pattern(self.style) {
            Some(_) => self.push(arc_points(center, radius, start, end)),
            None => self.out.arcs.push((center, radius, start, end)),
        }
    }
    fn circle(&mut self, center: P2, radius: f64) {
        if self.skip() || !(radius.is_finite() && radius > 1e-6 && center.is_finite()) {
            return;
        }
        match pattern(self.style) {
            Some(_) => self.push(arc_points(center, radius, 0.0, std::f64::consts::TAU)),
            None => self.out.circles.push((center, radius)),
        }
    }
    fn text(&mut self, at: P2, height: f64, angle: f64, align: Align, text: &str) {
        if text.trim().is_empty() || !at.is_finite() || !(height.is_finite() && height > 0.0) {
            return;
        }
        // `height` is the font's size, as the 0.1 writers set it: its capitals are CAP of it.
        // From the baseline to the middle of the capitals, across the text's direction.
        let cap = height * self.cap_of_height;
        let up = P2::new(-angle.det_sin(), angle.det_cos());
        // Notes don't turn: text written up or down the paper (a vertical dimension's) is set level,
        // ending at its baseline point on the side the text stood, so it clears the line it labels.
        if angle.det_sin().abs() > 0.7 {
            let align = if up.x < 0.0 { Align::Right } else { Align::Left };
            self.out.texts.push(Text { at, cap, align, text: text.to_string() });
            return;
        }
        self.out.texts.push(Text { at: at.add(up.mul(cap * 0.5)), cap, align, text: text.to_string() });
    }
}

fn align_name(a: Align) -> &'static str {
    match a {
        Align::Left => "left",
        Align::Center => "centre",
        Align::Right => "right",
    }
}

fn xy(p: P2) -> Value {
    json!([round(p.x), round(p.y)])
}

/// To 1 µm, so the saved drawing reads cleanly.
fn round(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Ids a draw made: the sketch's and every note's, as (kind, id).
pub type Made = Vec<(String, String)>;

impl Strokes {
    pub fn is_empty(&self) -> bool {
        self.polylines.is_empty() && self.arcs.is_empty() && self.circles.is_empty() && self.texts.is_empty()
    }

    /// Everything moved by `d`.
    pub fn shift(&mut self, d: P2) {
        for l in &mut self.polylines {
            for p in l.iter_mut() {
                *p = p.add(d);
            }
        }
        for a in &mut self.arcs {
            a.0 = a.0.add(d);
        }
        for c in &mut self.circles {
            c.0 = c.0.add(d);
        }
        for t in &mut self.texts {
            t.at = t.at.add(d);
        }
    }

    /// The curves as a sketch named `name` of `owner` (a sheet: paper mm; a view: model mm in its
    /// plane), and the texts as notes on `sheet` (paper mm from its corner). Returns what it made.
    pub fn draw(&self, s: &mut Session, owner: &str, name: &str, sheet: &str) -> solidcraft_engine::Result<Made> {
        let mut made = Made::new();
        if !(self.polylines.is_empty() && self.arcs.is_empty() && self.circles.is_empty()) {
            let r = crate::call(s, "drawing.sketch.create", json!({"owner": owner, "name": name}))?;
            let id = crate::text(&r, "sketch").ok_or_else(|| EngineError::Other("drawing.sketch.create gave no sketch".into()))?;
            let drawn = self.draw_curves(s);
            let finished = crate::call(s, "sketch.finish", json!({}));
            drawn?;
            finished?;
            made.push(("sketch".into(), id));
        }
        for t in &self.texts {
            let r = crate::call(
                s,
                "drawing.note.add",
                json!({"anchor": {"sheet": sheet}, "at": xy(t.at), "content": t.text, "cap_mm": round(t.cap.clamp(0.5, 100.0)), "align": align_name(t.align)}),
            )?;
            if let Some(id) = crate::text(&r, "note").or_else(|| r.pointer("/record/id").and_then(Value::as_str).map(str::to_string)) {
                made.push(("note".into(), id));
            }
        }
        Ok(made)
    }

    /// Strokes drawn in paper mm (from the sheet's corner) put on view `frame`: the curves in a
    /// sketch of the view (model mm in its plane), the texts in notes on the view, so all of it
    /// moves with the view.
    pub fn draw_on_view(&self, s: &mut Session, frame: &crate::frame::ViewFrame, name: &str) -> solidcraft_engine::Result<Made> {
        let k = 1.0 / frame.scale;
        let plane = |p: P2| P2::new((p.x - frame.at.x) * k + frame.centre[0], (p.y - frame.at.y) * k + frame.centre[1]);
        let curves = Strokes {
            polylines: self.polylines.iter().map(|l| l.iter().map(|p| plane(*p)).collect()).collect(),
            arcs: self.arcs.iter().map(|(c, r, a, b)| (plane(*c), r * k, *a, *b)).collect(),
            circles: self.circles.iter().map(|(c, r)| (plane(*c), r * k)).collect(),
            texts: Vec::new(),
        };
        let mut made = curves.draw(s, &frame.id, name, "")?;
        for t in &self.texts {
            let at = t.at.sub(frame.at);
            let r = crate::call(
                s,
                "drawing.note.add",
                json!({"anchor": {"view": frame.id}, "at": xy(at), "content": t.text, "cap_mm": round(t.cap.clamp(0.5, 100.0)), "align": align_name(t.align)}),
            )?;
            if let Some(id) = crate::text(&r, "note") {
                made.push(("note".into(), id));
            }
        }
        Ok(made)
    }

    fn draw_curves(&self, s: &mut Session) -> solidcraft_engine::Result<()> {
        for l in &self.polylines {
            let closed = l.len() > 3 && l.first().zip(l.last()).is_some_and(|(a, b)| a.dist(*b) <= 1e-6);
            let pts: Vec<Value> = if closed { l[..l.len() - 1].iter().map(|p| xy(*p)).collect() } else { l.iter().map(|p| xy(*p)).collect() };
            crate::call(s, "sketch.line", json!({"points": pts, "closed": closed, "infer": false, "connect": false}))?;
        }
        for (c, r, a, b) in &self.arcs {
            let p = |t: f64| P2::new(c.x + r * t.det_cos(), c.y + r * t.det_sin());
            let mut sweep = (b - a).to_degrees();
            while sweep <= 0.0 {
                sweep += 360.0;
            }
            if sweep >= 359.999 {
                crate::call(s, "sketch.circle.center", json!({"center": xy(*c), "radius": round(*r), "connect": false}))?;
            } else {
                crate::call(s, "sketch.arc.center_point", json!({"center": xy(*c), "start": xy(p(*a)), "sweep": round(sweep), "connect": false}))?;
            }
        }
        for (c, r) in &self.circles {
            crate::call(s, "sketch.circle.center", json!({"center": xy(*c), "radius": round(*r), "connect": false}))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_lines_are_cut_into_dashes_and_hatching_is_left_out() {
        let mut p = PaperPlotter::new();
        p.set_layer(Layer::Center);
        p.set_line_style(LineStyle::Center);
        p.line(P2::new(0.0, 0.0), P2::new(33.0, 0.0));
        // 12 on, 1.5 off, 1.5 on, 1.5 off: 16.5 a period, so two periods.
        assert_eq!(p.out.polylines.len(), 4, "{:?}", p.out.polylines);
        assert!((p.out.polylines[0][1].x - 12.0).abs() < 1e-9);
        p.set_layer(Layer::Hatch);
        p.set_line_style(LineStyle::Continuous);
        p.line(P2::new(0.0, 0.0), P2::new(10.0, 10.0));
        assert_eq!(p.out.polylines.len(), 4);
        p.set_layer(Layer::Text);
        p.text(P2::new(5.0, 5.0), 2.5, 0.0, Align::Left, "N1");
        assert!((p.out.texts[0].at.y - (5.0 + 2.5 * CAP / 2.0)).abs() < 1e-12 && (p.out.texts[0].cap - 1.8).abs() < 1e-12);
        p.set_layer(Layer::Frame);
        p.polyline(&[P2::new(0.0, 0.0), P2::new(1.0, 0.0), P2::new(1.0, 1.0)], true);
        assert_eq!(p.out.polylines.last().map(Vec::len), Some(4));
    }
}
