// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The section picture of the selected nozzle, under the inspector: the nozzle cut along its axis
//! and drawn to scale, its axis upright, with what each length is measured from. It follows a
//! size while it is typed, before Enter: the text in the fields is put into a copy of the nozzle
//! that only this picture sees. What is cut comes from [`triya_vessel::section`].

use std::collections::HashMap;

use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use triya_vessel::model::{Attachment, AttachmentKind, Frame, LengthUnit, NozzleAttach, ProjectionFrom};
use triya_vessel::nozzle::{self, NozzleGeom};
use triya_vessel::section::{self, Cut, NozzleSection, P2, Piece};

use super::VesselPanel;
use super::edits::{self, parse_mm};
use super::units::Units;
use super::workspace::{publish, toggle};

/// Room beside the drawing for the sizes, above it for the flange's and under it for a caption.
const LEFT: f32 = 90.0;
const RIGHT: f32 = 74.0;
const TOP: f32 = 20.0;
const BOTTOM: f32 = 16.0;
/// A size and the word under it.
const VALUE: f32 = 11.0;
const WORD: f32 = 9.5;
const LABEL_H: f32 = 25.0;
/// An inspector shorter than this starts with the picture folded away.
const TALL: f32 = 380.0;
/// The line between the fields and the picture, with the space it keeps.
const SEPARATOR: f32 = 6.0;

/// The picture's height in an inspector `h` tall (its heading not counted).
fn height(h: f32) -> f32 {
    (0.38 * h).clamp(150.0, 235.0)
}

/// The nozzle as the fields stand now: what is typed and not entered yet put into a copy of it.
/// Each field that does not read as a size, or does not make a nozzle, keeps its last value.
pub fn as_typed(a: &Attachment, editing: &HashMap<String, String>, units: Units, neck_od: Option<f64>) -> Attachment {
    let mut out = a.clone();
    let pre = format!("{}/", a.id);
    let mut typed: Vec<(&str, &str)> = editing.iter().filter_map(|(k, v)| Some((k.strip_prefix(&pre)?, v.trim()))).collect();
    typed.sort_unstable();
    for (path, text) in typed {
        let (parent, last) = path.rsplit_once('/').unwrap_or(("", path));
        let is_length = last == "mm" || last.ends_with("_mm");
        // A pad's diameter is kept as its width.
        let pad_od = last == "od" && (parent == "pad" || parent.starts_with("extra_pads/"));
        if !(is_length || pad_od || last == "deg" || last.ends_with("_deg") || last.ends_with("count")) {
            continue;
        }
        let value = if text.is_empty() {
            None
        } else if is_length || pad_od {
            let Some(x) = units.parse(text) else { continue };
            Some(json!(x))
        } else {
            let Some(x) = parse_mm(text) else { continue };
            Some(if last.ends_with("count") { json!(x.round().max(0.0) as u32) } else { json!(x) })
        };
        let (field, value) = if pad_od {
            let width = value.and_then(|v| v.as_f64()).zip(neck_od).and_then(|(od, neck)| edits::pad_width(od, neck));
            let Some(w) = width else { continue };
            ("width_mm", Some(json!(w)))
        } else {
            (last, value)
        };
        let Ok(mut v) = serde_json::to_value(&out) else { continue };
        let at = if parent.is_empty() { String::new() } else { format!("/{parent}") };
        let Some(Value::Object(m)) = v.pointer_mut(&at) else { continue };
        match value {
            Some(x) => m.insert(field.into(), x),
            None => m.remove(field),
        };
        if let Ok(next) = serde_json::from_value(v) {
            out = next;
        }
    }
    out
}

/// What the picture shows.
struct Shown {
    /// The nozzle this one is on.
    on_nozzle: bool,
    g: NozzleGeom,
    s: NozzleSection,
    a: Attachment,
    insulation: f64,
    host_wall: f64,
}

fn shown(p: &VesselPanel, a: &Attachment, cut: Option<Cut>) -> Result<Shown, String> {
    let (Some(doc), Some(r), Some(tables)) = (&p.doc, p.resolved(), &p.tables) else {
        return Err("The vessel does not resolve: see its checks.".into());
    };
    let g = nozzle::resolve(doc, r, a, tables).map_err(|e| e.to_string())?;
    let host = r.station(&g.host).ok_or("The nozzle's host is gone.")?;
    let cut = cut.unwrap_or_else(|| section::best_cut(nozzle::host_axis(&doc.global, host), host, &g));
    let s = section::nozzle_section(doc, r, a, &g, tables, cut).map_err(|e| e.to_string())?;
    Ok(Shown { on_nozzle: host.neck.is_some(), g, s, a: a.clone(), insulation: doc.global.insulation_thickness_mm, host_wall: host.thickness })
}

/// The selected nozzle, when the inspector shows one.
fn selected(p: &VesselPanel) -> Option<Attachment> {
    let a = p.doc.as_ref()?.attachment(p.selected_attachment.as_deref()?)?;
    (p.page == super::Page::Inspector && p.focus == super::Focus::Attachment && matches!(a.kind, AttachmentKind::Nozzle { .. })).then(|| a.clone())
}

/// Whether the picture is open: as it was last left in an inspector this tall or this short (one
/// opened beside plenty of room must not push the fields out of a small window).
fn open(p: &VesselPanel, h: f32) -> bool {
    p.section_open[usize::from(h >= TALL)].unwrap_or(h >= TALL)
}

/// How much of an inspector `h` tall the picture takes, its heading included; 0 without a nozzle.
pub(super) fn room(p: &VesselPanel, ui: &egui::Ui, h: f32) -> f32 {
    // The line, the heading's row and the gap above each of them.
    let s = ui.spacing();
    let button = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * s.button_padding.y;
    let heading = SEPARATOR + button.max(s.interact_size.y) + 2.0 * s.item_spacing.y;
    match (selected(p).is_some(), open(p, h)) {
        (false, _) => 0.0,
        (true, true) => heading + s.item_spacing.y + height(h),
        (true, false) => heading,
    }
}

/// The picture under an inspector `h` tall.
pub(super) fn show(p: &mut VesselPanel, ui: &mut egui::Ui, h: f32) {
    let Some(a) = selected(p) else { return };
    let t = Tokens::get();
    let open = open(p, h);
    ui.add(egui::Separator::default().spacing(SEPARATOR));
    let cut = p.section_cut.as_ref().filter(|(id, _)| *id == a.id).map(|(_, c)| *c);
    let saved = shown(p, &a, cut);
    let mut pick = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let label = if open { "Section ▾" } else { "Section ▸" };
        let r = ui.add(egui::Label::new(RichText::new(label).strong()).selectable(false).sense(Sense::click()));
        publish("section:fold", r.rect);
        if r.on_hover_text("The nozzle cut along its axis, to scale. It follows the sizes as you type them").clicked() {
            p.section_open[usize::from(h >= TALL)] = Some(!open);
        }
        if let (true, Ok(s)) = (open, &saved)
            && s.s.both
        {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (c, label, name) in [(Cut::Along, "along", "section:along"), (Cut::Across, "across", "section:across")] {
                    let tip = match (c, s.on_nozzle) {
                        (Cut::Along, false) => "Cut along the vessel's axis",
                        (Cut::Across, false) => "Cut across the vessel's axis",
                        (Cut::Along, true) => "Cut along the pipe it is on",
                        (Cut::Across, true) => "Cut across the pipe it is on",
                    };
                    if toggle(ui, s.s.cut == c, label, tip, name) {
                        pick = Some(c);
                    }
                }
                ui.label(RichText::new("cut").color(t.text_dim).size(11.0));
            });
        }
    });
    if let Some(c) = pick {
        p.section_cut = Some((a.id.clone(), c));
    }
    if !open {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height(h)), Sense::hover());
    publish("section", rect);
    let painter = ui.painter_at(rect);
    // The nozzle as it is typed; where that makes no nozzle, the one there is, dimmed, and why.
    let neck_od = saved.as_ref().ok().map(|s| s.g.neck_od);
    let typed = as_typed(&a, &p.editing, p.units, neck_od);
    let field = p.typing.as_deref().and_then(|k| k.strip_prefix(&format!("{}/", a.id)));
    let (now, why) = if typed == a {
        (saved, None)
    } else {
        match shown(p, &typed, cut) {
            Ok(s) => (Ok(s), None),
            Err(e) => (saved, Some(e)),
        }
    };
    match (now, why) {
        (Ok(s), None) => paint(&painter, rect, &s, p.units, field, 1.0),
        (Ok(s), Some(why)) => {
            paint(&painter, rect, &s, p.units, None, 0.3);
            message(&painter, rect, &why);
        }
        (Err(e), _) => message(&painter, rect, &e),
    }
}

fn message(painter: &Painter, rect: Rect, text: &str) {
    let t = Tokens::get();
    // Which nozzle it is stands over the fields.
    let mut text = match text.strip_prefix("invalid vessel: ").unwrap_or(text) {
        s if s.starts_with("nozzle `") => s.split_once("`: ").map_or(s, |x| x.1),
        s => s,
    }
    .replace('`', "");
    if let Some(c) = text.get(..1).map(str::to_uppercase) {
        text.replace_range(..1, &c);
    }
    let galley = painter.layout(text, FontId::proportional(12.0), t.warning, rect.width() - 24.0);
    let at = Rect::from_center_size(rect.center(), galley.size());
    painter.rect_filled(at.expand(6.0), 4.0, t.panel);
    painter.galley(at.min, galley, t.warning);
}

/// From the section's millimetres to the screen.
struct View {
    k: f32,
    /// Where the nozzle's axis is, and `s = 0`.
    x: f32,
    y: f32,
}

impl View {
    /// `s` in the middle of `rect`, its axis on `rect`'s own middle as near as it fits.
    fn fit(rect: Rect, s: &NozzleSection) -> View {
        let (w, h) = ((s.hi[0] - s.lo[0]).max(1.0) as f32, (s.hi[1] - s.lo[1]).max(1.0) as f32);
        let k = (rect.width() / w).min(rect.height() / h);
        let mid = [0.5 * (s.lo[0] + s.hi[0]) as f32, 0.5 * (s.lo[1] + s.hi[1]) as f32];
        View { k, x: rect.center().x - mid[0] * k, y: rect.center().y + mid[1] * k }
    }

    fn x(&self, across: f64) -> f32 {
        self.x + across as f32 * self.k
    }

    fn y(&self, s: f64) -> f32 {
        self.y - s as f32 * self.k
    }

    fn at(&self, p: P2) -> Pos2 {
        pos2(self.x(p[0]), self.y(p[1]))
    }
}

/// The inside of the closed line `pts`, whatever its shape: the trapezia between its corners'
/// levels.
fn filled(pts: &[Pos2], colour: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    let mut levels: Vec<f32> = pts.iter().map(|p| p.y).collect();
    levels.sort_by(f32::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    for band in levels.windows(2) {
        let [y0, y1] = band else { continue };
        let mid = 0.5 * (y0 + y1);
        let mut across: Vec<[f32; 3]> = Vec::new();
        for (a, b) in pts.iter().zip(pts.iter().skip(1).chain(pts.first())) {
            if (a.y < mid) != (b.y < mid) {
                let x = |y: f32| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                across.push([x(mid), x(*y0), x(*y1)]);
            }
        }
        across.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for [l, r] in across.as_chunks::<2>().0 {
            let i = mesh.vertices.len() as u32;
            for (x, y) in [(l[1], y0), (r[1], y0), (r[2], y1), (l[2], y1)] {
                mesh.colored_vertex(pos2(x, *y), colour);
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
    }
    mesh
}

/// A size beside the drawing: its value, the words under it, and the level it belongs to.
struct Size {
    y: f32,
    value: String,
    words: Vec<String>,
    /// Being typed.
    on: bool,
    /// What its line points at (the left column).
    to: Option<Pos2>,
}

impl Size {
    fn height(&self) -> f32 {
        LABEL_H + (self.words.len().max(1) - 1) as f32 * (WORD + 1.5)
    }
}

/// Move the sizes of one column apart, in order, within `lo` to `hi`.
fn spread(sizes: &mut [Size], lo: f32, hi: f32) {
    sizes.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut from = lo;
    for s in sizes.iter_mut() {
        s.y = s.y.max(from + s.height() / 2.0);
        from = s.y + s.height() / 2.0;
    }
    let mut to = hi;
    for s in sizes.iter_mut().rev() {
        s.y = s.y.min(to - s.height() / 2.0);
        to = s.y - s.height() / 2.0;
    }
}

fn paint(painter: &Painter, rect: Rect, d: &Shown, units: Units, typing: Option<&str>, strength: f32) {
    let t = Tokens::get();
    let ink = |c: Color32| t.panel.lerp_to_gamma(c, strength);
    let (text, dim, accent) = (ink(t.text), ink(t.text_dim), ink(t.accent));
    // (drawn as wide as it is in the plane, its sizes read as they are)
    let (real, g, s) = (&d.g, &d.s.seen, &d.s);
    let bend = real.bend.as_deref();
    let f = &g.frame;
    let inner = Rect::from_min_max(rect.min + vec2(LEFT, TOP), rect.max - vec2(RIGHT, BOTTOM));
    let v = View::fit(inner, s);
    let typed = |names: &[&str]| typing.is_some_and(|k| names.iter().any(|n| k.starts_with(n)));

    // The metal.
    for a in &s.areas {
        let (c, k) = match a.piece {
            Piece::Shell => (t.text_dim, 0.40),
            Piece::Neck => (t.accent, 0.50),
            Piece::Flange => (t.accent, 0.72),
            Piece::Pad => (t.surface_accent, 0.60),
            Piece::Gasket => (t.mesh_accent, 0.85),
            Piece::Cover => (t.accent, 0.32),
            Piece::Bolting => (t.text, 0.55),
            Piece::InternalPipe => (t.accent, 0.25),
        };
        let pts: Vec<Pos2> = a.outline.iter().map(|p| v.at(*p)).collect();
        painter.add(Shape::mesh(filled(&pts, ink(t.panel.lerp_to_gamma(c, k)))));
        painter.add(Shape::closed_line(pts, Stroke::new(0.9, text)));
    }
    // Where the wall goes on past the picture: over its straight end, a break line.
    for [a, b] in &s.breaks {
        let (a, b) = (v.at(*a), v.at(*b));
        let (mid, along) = (a + (b - a) * 0.5, (b - a).normalized());
        let out = vec2(along.y, -along.x) * 3.0;
        let pts = vec![a - along * 4.0, mid - along * 2.0 + out * 0.2, mid + out, mid - out, mid + along * 2.0 - out * 0.2, b + along * 4.0];
        painter.add(Shape::line(pts, Stroke::new(1.0, dim)));
    }
    for line in &s.insulation {
        let pts: Vec<Pos2> = line.iter().map(|p| v.at(*p)).collect();
        painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, dim), 5.0, 3.0));
    }
    // The nozzle's axis.
    let foot_of_axis = pos2(v.x(0.0), v.y(s.lo[1]) + 5.0);
    let mut axis: Vec<Pos2> = s.run.iter().rev().map(|p| v.at(*p)).collect();
    if axis.is_empty() {
        axis.push(pos2(v.x(0.0), v.y(s.hi[1]) - 5.0));
    }
    axis.push(foot_of_axis);
    painter.extend(Shape::dashed_line_with_offset(&axis, Stroke::new(0.8, dim), &[9.0, 2.0], &[3.0, 3.0], 0.0));

    // The right column: what is measured along the axis, and from where.
    let AttachmentKind::Nozzle { projection, .. } = &d.a.kind else { return };
    // (a longer size would run out of its column)
    let show = |mm: f64| units.show(if units.0 == LengthUnit::Mm { (mm * 100.0).round() / 100.0 } else { mm });
    // (with an elbow, to where the two centrelines meet)
    let end = bend.map_or(g.s_face, |b| b.s_corner);
    let (from, words): (f64, &[&str]) = match projection.from {
        ProjectionFrom::Od => (f.s_outer, &["outside"]),
        ProjectionFrom::Insulation => (f.s_outer + d.insulation, &["from", "insulation"]),
        ProjectionFrom::Cl if matches!(d.a.frame, Frame::ParallelToAxis { .. }) => (0.0, &["from tangent", "line"]),
        ProjectionFrom::Cl if d.a.frame.on_head() => (0.0, &["from surface"]),
        ProjectionFrom::Cl => (0.0, &["from vessel", "centreline"]),
    };
    let line_x = inner.right() + 9.0;
    let foot = rect.bottom() - BOTTOM;
    // A level's extension line, from `from` across out to the dimension line.
    let level = |from: f32, y: f32, c: Color32| painter.line_segment([pos2(from, y), pos2(line_x + 3.0, y)], Stroke::new(0.7, c));
    let arrow = |y: f32, down: bool, c: Color32| {
        let k = if down { -1.0 } else { 1.0 };
        painter.add(Shape::convex_polygon(vec![pos2(line_x, y), pos2(line_x - 2.5, y + 6.0 * k), pos2(line_x + 2.5, y + 6.0 * k)], c, Stroke::NONE));
    };
    let mut right: Vec<Size> = Vec::new();
    {
        let on = typed(&["projection/"]);
        let c = if on { accent } else { text };
        let (y0, y1) = (v.y(from), v.y(end));
        let widest = if bend.is_some() { 0.0 } else { g.flange.map_or(g.neck_r(end), |f| f.od / 2.0).max(g.lap.map_or(0.0, |l| l.0 / 2.0)) };
        level(v.x(widest), y1, dim);
        // (the centreline of a large vessel is far under the picture: the line runs off it)
        let away = y0 > foot;
        let bottom = y0.min(foot);
        if !away {
            level(v.x(0.0), y0, dim);
            arrow(y0, true, c);
        }
        painter.line_segment([pos2(line_x, y1), pos2(line_x, bottom)], Stroke::new(1.0, c));
        arrow(y1, false, c);
        if away {
            painter.line_segment([pos2(line_x - 4.0, bottom - 7.0), pos2(line_x + 4.0, bottom - 11.0)], Stroke::new(1.0, c));
            painter.line_segment([pos2(line_x - 4.0, bottom - 3.0), pos2(line_x + 4.0, bottom - 7.0)], Stroke::new(1.0, c));
        }
        let mut lines: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
        if bend.is_some() {
            lines.push("to the corner".into());
        }
        if from != f.s_outer {
            // (a head's or a cone's is not a round number)
            lines.extend([format!("({}", units.show(((end - f.s_outer) * 10.0).round() / 10.0)), "outside)".into()]);
        }
        right.push(Size { y: 0.5 * (v.y(f.s_outer) + y1), value: show(end - from), words: lines, on, to: None });
    }
    if g.attach == NozzleAttach::SetOn {
        right.push(Size { y: v.y(f.s_outer) + 12.0, value: String::new(), words: vec!["set on".into()], on: false, to: None });
    } else if g.inside_projection > 0.0 {
        let on = typed(&["inside_projection_mm"]);
        let c = if on { accent } else { text };
        let (y0, y1) = (v.y(g.s_start), v.y(f.s_inner));
        level(v.x(g.neck_r(g.s_start)), y0, dim);
        level(v.x(0.0), y1, dim);
        painter.line_segment([pos2(line_x, y0), pos2(line_x, y1)], Stroke::new(1.0, c));
        if y0 - y1 > 14.0 {
            arrow(y0, true, c);
            arrow(y1, false, c);
        }
        right.push(Size { y: 0.5 * (y0 + y1), value: show(g.inside_projection), words: vec!["inside".into()], on, to: None });
    } else {
        level(v.x(g.neck_r(f.s_inner)), v.y(f.s_inner), dim);
        let on = typed(&["inside_projection_mm"]);
        right.push(Size { y: v.y(f.s_inner), value: String::new(), words: vec!["flush inside".into()], on, to: None });
    }

    // The left column: what the parts are, a line to each.
    let mut left: Vec<Size> = Vec::new();
    let clear = f.s_outer + g.pads_thickness();
    let studding = g.flange.is_some_and(|x| x.tapped.is_some());
    let neck_s = 0.5 * (clear + if studding { end } else { g.s_neck_end });
    let wall = (g.neck_r(neck_s) - g.neck_id() / 2.0) / 2.0;
    let neck = v.at([-(g.neck_id() / 2.0 + wall), neck_s]);
    let name = match (&g.fitting, studding, g.hub.is_some()) {
        (Some(x), ..) => x.split(' ').next().unwrap_or("fitting").to_string(),
        (_, true, _) => "outlet".into(),
        (.., true) => "hub".into(),
        _ => "neck".into(),
    };
    let neck_fields = ["neck_", "bore_mm", "hub/", "oval/"];
    let (value, words) = match real.oval {
        Some(o) => (
            format!("{} × {}", show(real.neck_id()), show(real.neck_id() - 2.0 * o.less)),
            vec!["opening,".into(), format!("{} wall", show(real.neck_wall))],
        ),
        None => (format!("{} × {}", show(g.neck_od), show(g.neck_wall)), vec![name]),
    };
    left.push(Size { y: neck.y, value, words, on: typed(&neck_fields), to: Some(neck) });
    if let Some(b) = bend {
        let to = match s.run[..] {
            [a, z] => [0.75 * a[0] + 0.25 * z[0], 0.75 * a[1] + 0.25 * z[1]],
            // (out of the picture: where it leaves)
            _ => [0.0, g.s_neck_end],
        };
        let to = v.at(to);
        let words = vec![format!("run, {}°", edits::fmt_num(b.angle_deg)), "elbow".into()];
        left.push(Size { y: to.y, value: show(b.tip.s_face), words, on: typed(&["outside_elbow/"]), to: Some(to) });
    }
    let mut under = 0.0;
    let real_pads = real.pad.iter().chain(real.extra_pads.iter());
    for (i, (pad, whole)) in g.pad.iter().chain(g.extra_pads.iter()).zip(real_pads).enumerate() {
        // The pad's outer edge, wherever the wall is there.
        let edge = s.areas.iter().filter(|a| a.piece == Piece::Pad).flat_map(|a| &a.outline).filter(|p| (p[0] + pad.od / 2.0).abs() < 1e-3);
        let (n, sum) = edge.fold((0, 0.0), |(n, sum), p| (n + 1, sum + p[1]));
        let to = v.at([-pad.od / 2.0, if n > 0 { sum / f64::from(n) } else { f.s_outer + under }]);
        under += pad.thickness;
        let (word, on) =
            if i == 0 { ("pad".to_string(), typed(&["pad/"])) } else { (format!("pad {}", i + 1), typed(&[&format!("extra_pads/{}/", i - 1)])) };
        left.push(Size { y: to.y, value: format!("{} × {}", show(whole.od), show(pad.thickness)), words: vec![word], on, to: Some(to) });
    }
    // The wall at its left end.
    let shell = s.breaks.iter().filter(|b| b[0][0] < 0.0 && b[1][0] < 0.0).map(|[a, b]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]).next_back();
    let shell = shell.unwrap_or([-g.neck_od / 2.0 - 0.5 * d.host_wall, 0.5 * (f.s_inner + f.s_outer)]);
    let to = v.at(shell);
    left.push(Size { y: to.y + LABEL_H * 0.6, value: show(d.host_wall), words: vec![format!("{} wall", g.host)], on: false, to: Some(to) });

    let (lo, hi) = (rect.top() + 2.0, rect.bottom() - 2.0);
    spread(&mut left, lo, hi);
    spread(&mut right, lo, hi);
    for (sizes, x, align) in [(&left, rect.left() + LEFT - 14.0, Align2::RIGHT_CENTER), (&right, line_x + 6.0, Align2::LEFT_CENTER)] {
        for z in sizes {
            let c = if z.on { accent } else { text };
            let mut y = z.y - z.height() / 2.0 + VALUE / 2.0 + 1.0;
            if let Some(to) = z.to {
                painter.line_segment([pos2(x + 3.0, z.y), to], Stroke::new(0.7, if z.on { accent } else { dim }));
                painter.circle_filled(to, 1.8, c);
            }
            if z.value.is_empty() {
                y = z.y;
            } else {
                painter.text(pos2(x, y), align, &z.value, FontId::proportional(VALUE), c);
                y += VALUE + 1.0;
            }
            for w in &z.words {
                painter.text(pos2(x, y), align, w, FontId::proportional(WORD), if z.on { accent } else { dim });
                y += WORD + 1.5;
            }
        }
    }

    // Over it, the flange or the end; under it, which side is which.
    let y = rect.top() + 6.0;
    let tip = real.tip();
    let covered = s.areas.iter().any(|a| a.piece == Piece::Cover);
    let what = match (&tip.flange, &tip.bevel) {
        _ if real.oval.is_some() => if covered { "elliptical, cover inside" } else { "elliptical, weld end" }.into(),
        (Some(fl), _) => format!("flange OD {}", show(fl.od)),
        (None, Some(b)) => format!("weld end, {}° bevel", edits::fmt_num(b.angle_deg)),
        (None, None) if tip.fitting.is_none() => "weld end, square".into(),
        _ => tip.fitting.clone().unwrap_or_default(),
    };
    painter.text(
        pos2(if s.run.is_empty() { v.x(0.0) } else { inner.center().x }, y),
        Align2::CENTER_CENTER,
        what,
        FontId::proportional(WORD + 0.5),
        if typed(&["flange/", "weld_prep/"]) { accent } else { dim },
    );
    painter.text(
        pos2(v.x(0.0), rect.bottom() - 7.0),
        Align2::CENTER_CENTER,
        if d.on_nozzle { format!("inside {}", real.host) } else { "inside the vessel".into() },
        FontId::proportional(WORD),
        dim,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_engine::Session;
    use solidcraft_ui_egui::{Services, SolveApp};

    const VESSEL_A: &str = include_str!("../../../triya-vessel/tests/reference/vessel-a.json");

    fn panel(patch: Value) -> VesselPanel {
        crate::register().unwrap();
        let mut app = SolveApp::new(Session::default(), Services::default());
        app.run("vessel.new", json!({"doc": serde_json::from_str::<Value>(VESSEL_A).unwrap()})).unwrap();
        app.run("vessel.set", json!({"patch": patch})).unwrap();
        let mut p = VesselPanel::default();
        p.sync(&app);
        p.select_attachment("N1");
        p.page = super::super::Page::Inspector;
        p
    }

    fn texts(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }

    /// The picture's texts and where they are, in an inspector 304 wide and `h` tall.
    fn painted(p: &mut VesselPanel, h: f32) -> Vec<(String, Rect)> {
        let ctx = egui::Context::default();
        let mut out = Vec::new();
        for _ in 0..2 {
            let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(304.0);
                show(p, ui, h);
            });
            o.textures_delta.clear();
            out.clear();
            o.shapes.iter().for_each(|c| texts(&c.shape, &mut out));
        }
        out
    }

    fn all(t: &[(String, Rect)]) -> String {
        t.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_picture_follows_a_size_while_it_is_typed() {
        let mut p = panel(json!([
            {"op": "add", "path": "/attachments/0/projection", "value": {"from": "od", "mm": 200}},
            {"op": "add", "path": "/attachments/0/pad", "value": {"width_mm": 100, "thickness_mm": 10}},
        ]));
        let t = all(&painted(&mut p, 600.0));
        for want in ["200", "outside", "flush inside", "168.3 × ", "neck", "368.3 × 10", "pad", "wall", "flange OD", "inside the vessel"] {
            assert!(t.contains(want), "`{want}` not in the picture:\n{t}");
        }
        // Typed, not entered: the picture has it, the vessel does not.
        let before = p.doc.clone();
        for (field, text) in [("projection/mm", "325"), ("inside_projection_mm", "60 mm"), ("pad/od", "400"), ("pad/thickness_mm", "14")] {
            p.editing.insert(format!("N1/{field}"), text.into());
        }
        let t = all(&painted(&mut p, 600.0));
        for want in ["325", "60", "inside", "400 × 14"] {
            assert!(t.contains(want), "`{want}` not in the picture:\n{t}");
        }
        assert!(!t.contains("flush") && p.doc == before && p.take_queued().is_empty());
        // A size that makes no nozzle says why; text that is no size changes nothing.
        p.editing.clear();
        p.editing.insert("N1/projection/mm".into(), "20".into());
        let t = all(&painted(&mut p, 600.0));
        assert!(t.contains("not outside the shell"), "{t}");
        p.editing.insert("N1/projection/mm".into(), "2x".into());
        assert!(all(&painted(&mut p, 600.0)).contains("200"));
        // In inches it reads and shows inches.
        p.editing.clear();
        p.units = Units(triya_vessel::model::LengthUnit::Inch);
        p.editing.insert("N1/projection/mm".into(), "10".into());
        let t = all(&painted(&mut p, 600.0));
        assert!(t.contains("10\n") && t.contains("6.626 × "), "{t}");
    }

    #[test]
    fn the_sizes_stay_in_the_picture_and_off_each_other() {
        let cases = [
            json!([{"op": "add", "path": "/attachments/0/projection", "value": {"from": "cl", "mm": 1100}}]),
            json!([{"op": "add", "path": "/attachments/0/inside_projection_mm", "value": 5},
                {"op": "add", "path": "/attachments/0/blind_cover", "value": true},
                {"op": "add", "path": "/attachments/0/pad", "value": {"width_mm": 100, "thickness_mm": 10}},
                {"op": "add", "path": "/attachments/0/extra_pads", "value": [{"width_mm": 60, "thickness_mm": 10}]}]),
            json!([{"op": "remove", "path": "/attachments/0/flange"}, {"op": "add", "path": "/attachments/0/weld_prep", "value": {}},
                {"op": "add", "path": "/attachments/0/attach", "value": "set_on"}]),
            json!([{"op": "remove", "path": "/attachments/0/flange"}, {"op": "remove", "path": "/attachments/0/schedule"},
                {"op": "add", "path": "/attachments/0/nps", "value": "2"}, {"op": "add", "path": "/attachments/0/projection", "value": {"from": "od", "mm": 40}},
                {"op": "add", "path": "/attachments/0/fitting", "value": {"type": "coupling", "class": 3000}}]),
            json!([{"op": "add", "path": "/attachments/0/projection", "value": {"from": "od", "mm": 500}},
                {"op": "add", "path": "/attachments/0/outside_elbow", "value": {"turn": "down", "run_mm": 1100}}]),
            json!([{"op": "add", "path": "/attachments/0/projection", "value": {"from": "od", "mm": 500}},
                {"op": "add", "path": "/attachments/0/outside_elbow", "value": {"turn": "clockwise", "angle_deg": 45, "run_mm": 400}}]),
        ];
        for patch in cases {
            let mut p = panel(patch.clone());
            p.section_open = [Some(true); 2];
            for h in [300.0, 640.0] {
                let mut t = painted(&mut p, h);
                // (the heading's own row is laid out by egui)
                t.retain(|x| !matches!(x.0.as_str(), "Section ▾" | "cut" | "along" | "across"));
                for (i, (what, r)) in t.iter().enumerate() {
                    assert!(r.left() >= 0.0 && r.right() <= 312.5, "{patch}: `{what}` at {r:?}");
                    for (other, o) in &t[..i] {
                        assert!(!r.shrink(1.5).intersects(o.shrink(1.5)), "{patch}: `{what}` {r:?} on `{other}` {o:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_short_inspector_starts_with_the_picture_folded() {
        let room = |p: &VesselPanel, h: f32| {
            let mut out = 0.0;
            egui::Context::default().run_ui(egui::RawInput::default(), |ui| out = room(p, ui, h)).textures_delta.clear();
            out
        };
        let mut p = panel(json!([]));
        assert!(room(&p, 300.0) < 40.0 && room(&p, 640.0) > 200.0);
        assert!(!all(&painted(&mut p, 300.0)).contains("neck"));
        p.section_open = [Some(true), None];
        assert!(all(&painted(&mut p, 300.0)).contains("neck"));
        // Nothing for what is no nozzle.
        p.select_vessel();
        assert_eq!(room(&p, 640.0), 0.0);
    }

    #[test]
    fn any_shape_is_filled_as_large_as_it_is() {
        // An L, whose fan from one corner would fill its notch.
        let l = [[0.0, 0.0], [40.0, 0.0], [40.0, 10.0], [10.0, 10.0], [10.0, 30.0], [0.0, 30.0]].map(|p: [f32; 2]| pos2(p[0], p[1]));
        let m = filled(&l, Color32::WHITE);
        let area: f32 = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|i| m.vertices[t[i] as usize].pos);
                ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0
            })
            .sum();
        assert!((area - 600.0).abs() < 1e-3, "{area}");
    }
}
