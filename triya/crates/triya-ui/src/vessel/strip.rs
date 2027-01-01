// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The elevation strip (Plan-2 C.2): the vessel to true scale along the bottom of the workspace,
//! its axis left to right (bottom → top for a vertical vessel), drawn from the same profiles the
//! generator revolves. Drag a seam to change the length below it (the skirt's base: its height),
//! drag a nozzle along the vessel, click `+` between two elements to insert a course there
//! (right-click it for another kind). Drags snap to 10 mm (Shift: 50 mm) and preview at once;
//! the release is one `vessel.*` command.

use cad_geom::det::DetMath as _;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};
use serde_json::json;
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_shapes::Seg;
use triya_vessel::eval::Resolved;
use triya_vessel::model::{AttachmentKind, ElementKind, VesselDoc};
use triya_vessel::nozzle::{self, V3};

use super::edits::{Action, fmt_num};
use super::labels::{self, Label};
use super::units::snap_to;
use super::view3d::{DragWhat, drag, elevation, preview};
use super::workspace::publish;
use super::{Focus, VesselPanel, tree};

/// Points along one profile piece, `(axial, radius)`.
/// A part's profile as `(axial, radius)` polylines. The pieces are `[r, z]` (`triya_shapes`), so
/// the pair is swapped here: drawing them as they come laid the vessel across its own axis.
pub fn outline(segs: &[Seg]) -> Vec<Vec<[f64; 2]>> {
    segs.iter().map(|s| sample(s).into_iter().map(|[r, z]| [z, r]).collect()).collect()
}

pub fn sample(s: &Seg) -> Vec<[f64; 2]> {
    match *s {
        Seg::Line(a, b) => vec![a, b],
        Seg::Arc { c, a, b } => {
            let (ra, rb) = ([a[0] - c[0], a[1] - c[1]], [b[0] - c[0], b[1] - c[1]]);
            let r = ra[0].det_hypot(ra[1]);
            let a0 = ra[1].det_atan2(ra[0]);
            let mut sweep = rb[1].det_atan2(rb[0]) - a0;
            // The short way round (the arcs are under 180°).
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            while sweep < -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            (0..=16).map(|i| a0 + sweep * i as f64 / 16.0).map(|t| [c[0] + r * t.det_cos(), c[1] + r * t.det_sin()]).collect()
        }
        Seg::QuarterEllipse { a, b, apex } => {
            let c = [a[0] + b[0] - apex[0], a[1] + b[1] - apex[1]];
            let (u, v) = ([a[0] - c[0], a[1] - c[1]], [b[0] - c[0], b[1] - c[1]]);
            (0..=16)
                .map(|i| i as f64 / 16.0 * std::f64::consts::FRAC_PI_2)
                .map(|t| [c[0] + u[0] * t.det_cos() + v[0] * t.det_sin(), c[1] + u[1] * t.det_cos() + v[1] * t.det_sin()])
                .collect()
        }
        #[allow(unreachable_patterns)]
        _ => Vec::new(),
    }
}

/// World `(axial, radius)` ↔ strip pixels.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub z0: f64,
    pub scale: f32,
    pub left: f32,
    pub cy: f32,
}

impl Frame {
    /// The frame that fits stations `r` into `rect`.
    pub fn fit(r: &Resolved, rect: Rect) -> Frame {
        let rmax = r.stations.iter().map(|s| s.r_from.max(s.r_to) + s.thickness).fold(100.0, f64::max);
        let len = (r.z_max - r.z_min).max(1.0);
        let sx = (rect.width() - 48.0) / len as f32;
        let sy = (rect.height() - 34.0) / (2.0 * rmax as f32 * 1.5);
        Frame { z0: r.z_min, scale: sx.min(sy).max(1e-4), left: rect.left() + 24.0, cy: rect.center().y + 4.0 }
    }

    pub fn x(&self, z: f64) -> f32 {
        self.left + (z - self.z0) as f32 * self.scale
    }

    pub fn pt(&self, z: f64, rad: f64) -> Pos2 {
        pos2(self.x(z), self.cy - rad as f32 * self.scale)
    }

    pub fn z(&self, x: f32) -> f64 {
        self.z0 + f64::from((x - self.left) / self.scale)
    }
}

/// The length an element's far seam sets, and its field.
fn length_of(doc: &VesselDoc, id: &str) -> Option<f64> {
    match &doc.element(id)?.kind {
        ElementKind::Cylinder { length_mm, .. } | ElementKind::Cone { length_mm, .. } => Some(*length_mm),
        ElementKind::Skirt { height_mm, .. } => Some(*height_mm),
        _ => None,
    }
}

/// Which side of the strip an attachment at `angle` is drawn on: +1 up (from 0°), −1 down (from
/// 180°), so that one at 0° and one at 180° stand opposite each other.
fn side(angle: f64) -> f64 {
    if (angle + 1e-6).rem_euclid(360.0) < 180.0 { 1.0 } else { -1.0 }
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    let Some((doc, r)) = preview(p) else {
        ui.label(RichText::new("Elevation").strong());
        ui.label(RichText::new("No vessel yet.").color(t.text_dim));
        return;
    };
    let _ = app;
    let units = p.units;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Elevation").strong());
        if let Some(l) = r.tl_to_tl() {
            ui.label(RichText::new(format!("TL–TL {}", units.show_with(l))).color(t.text_dim));
        }
        // Heads make the overall length fractional; the nearest millimetre is enough here.
        ui.label(RichText::new(format!("overall {}", units.show_with((r.z_max - r.z_min).round()))).color(t.text_dim));
        ui.add(egui::Label::new(RichText::new("drag seams and nozzles · + inserts a course").color(t.text_dim).size(10.0)).truncate());
    });
    let size = ui.available_size().max(vec2(120.0, 60.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    publish("strip", rect);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, t.panel.gamma_multiply(0.6));
    // The scale comes from the stored model, so it holds still while a drag previews.
    let base = p.resolved().cloned().unwrap_or_else(|| r.clone());
    let f = Frame::fit(&base, rect);
    let ink = t.text;
    let dim = t.text_dim;
    // Centre line.
    painter.add(egui::Shape::dashed_line(&[pos2(rect.left() + 4.0, f.cy), pos2(rect.right() - 4.0, f.cy)], Stroke::new(1.0, dim), 8.0, 4.0));
    // Elements: their profiles, mirrored; the selected one filled lightly.
    for part in triya_vessel::shapes::revolved(&r) {
        let selected = p.focus == Focus::Element && p.selected_element.as_deref() == Some(part.id.as_str());
        if selected && let Some(st) = r.station(&part.id) {
            let rad = st.r_from.max(st.r_to) + st.thickness;
            painter.rect_filled(Rect::from_two_pos(f.pt(st.z_from, rad), f.pt(st.z_to, -rad)), 0.0, t.accent.gamma_multiply(0.12));
        }
        for pts in outline(&part.segs) {
            for sign in [1.0, -1.0] {
                let line: Vec<Pos2> = pts.iter().map(|q| f.pt(q[0], sign * q[1])).collect();
                painter.add(egui::Shape::line(line, Stroke::new(if selected { 1.8 } else { 1.2 }, if selected { t.accent } else { ink })));
            }
        }
    }
    // The datum.
    let x0 = f.x(0.0);
    if rect.x_range().contains(x0) {
        painter.text(pos2(x0, rect.bottom() - 2.0), Align2::CENTER_BOTTOM, "▲0", FontId::proportional(10.0), t.accent);
    }
    // A click on an element selects it.
    if resp.clicked()
        && let Some(q) = resp.interact_pointer_pos()
    {
        let z = f.z(q.x);
        if let Some(st) = r.stations.iter().find(|s| (s.z_from..=s.z_to).contains(&z)) {
            p.select_element(&st.id);
        }
    }
    attachments(p, ui, &doc, &r, &f, rect);
    seams(p, ui, &doc, &r, &f, rect);
}

use egui::RichText;

fn attachments(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, r: &Resolved, f: &Frame, rect: Rect) {
    let t = Tokens::get();
    let axis = nozzle::vessel_axis(doc.global.orientation);
    let coarse = ui.input(|i| i.modifiers.shift);
    let step = p.units.snap_mm(coarse);
    let tables = p.tables.clone();
    let mut marks = Vec::new();
    // The selected one last: where nozzles share a place, its knob is the one on top.
    let mut order: Vec<_> = doc.attachments.iter().enumerate().collect();
    order.sort_by_key(|(_, a)| p.selected_attachment.as_deref() == Some(a.id.as_str()));
    for (i, a) in order {
        let selected = p.selected_attachment.as_deref() == Some(a.id.as_str());
        let col = if selected { t.accent } else { t.text };
        let st = r.station(&a.host);
        match &a.kind {
            AttachmentKind::Nozzle { .. } => {
                let Some(g) = tables.as_deref().and_then(|tb| nozzle::resolve(doc, r, a, tb).ok()) else { continue };
                let sd = side(a.angle_deg);
                let to2 = |q: V3| -> Pos2 {
                    let ax = nozzle::dot(q, axis);
                    let radial = [q[0] - axis[0] * ax, q[1] - axis[1] * ax, q[2] - axis[2] * ax];
                    f.pt(ax, sd * nozzle::norm(radial))
                };
                let root = to2(g.frame.at(g.frame.s_outer));
                let face = to2(g.frame.at(g.s_face));
                let face = if (face - root).length() < 8.0 { root + (face - root).normalized() * 8.0 } else { face };
                painter_line(ui, root, face, col, if selected { 3.0 } else { 2.0 });
                let perp = (face - root).normalized().rot90() * 4.0;
                painter_line(ui, face - perp, face + perp, col, 2.0);
                let out = (face - root).normalized();
                marks.push((i, Label { id: a.id.clone(), text: tree::mark(a).to_string(), at: face + out * 9.0, out, size: 10.0, color: col }));
                // The knob at the face moves it along the vessel (not on heads: there it sits at a radius).
                let on_head = a.frame.on_head();
                let knob = Rect::from_center_size(face, vec2(14.0, 14.0));
                let resp = ui.interact(
                    knob,
                    egui::Id::unique(("triya_strip_nozzle", &a.id)),
                    if on_head { Sense::click() } else { Sense::click_and_drag() },
                );
                publish(&format!("strip:nozzle:{}", a.id), knob);
                if resp.clicked() {
                    p.select_attachment(&a.id);
                }
                if !on_head {
                    let z = elevation(r, a);
                    follow(p, &resp, &a.id, DragWhat::Axial, z, |start, dx| snap_to(start + f64::from(dx / f.scale), step));
                }
                if resp.hovered() {
                    resp.on_hover_text(format!("{} {} · {}", tree::mark(a), tree::attachment_line(a), p.units.show_with(elevation(r, a))));
                }
            }
            AttachmentKind::StiffeningRing { .. } | AttachmentKind::InsulationRing { .. } => {
                if let Some(s) = st {
                    let z = elevation(r, a);
                    let rad = s.r_from.max(s.r_to) + s.thickness + 30.0;
                    ui.painter().line_segment([f.pt(z, rad), f.pt(z, -rad)], Stroke::new(2.0, col));
                }
            }
            AttachmentKind::LimpetCoil { .. } => {
                if let Some(s) = st {
                    let z = elevation(r, a);
                    let rad = s.r_from.max(s.r_to) + s.thickness;
                    ui.painter().rect_stroke(
                        Rect::from_two_pos(f.pt(z, rad + 15.0), f.pt(z + 200.0, -rad - 15.0)),
                        0.0,
                        Stroke::new(1.0, col),
                        egui::StrokeKind::Middle,
                    );
                }
            }
            _ => {
                // Supports and details: a small block at their elevation on the shell.
                if let Some(s) = st {
                    let z = elevation(r, a);
                    let rad = s.r_from.max(s.r_to) + s.thickness;
                    let sd = side(a.angle_deg);
                    let at = f.pt(z, sd * rad);
                    let block = Rect::from_center_size(at + vec2(0.0, -sd as f32 * 5.0), vec2(10.0, 10.0));
                    ui.painter().rect_filled(block, 1.0, if selected { t.accent } else { Color32::from_gray(140) });
                    let resp = ui.interact(block, egui::Id::unique(("triya_strip_att", &a.id)), Sense::click());
                    publish(&format!("strip:att:{}", a.id), block);
                    if resp.clicked() {
                        p.select_attachment(&a.id);
                    }
                }
            }
        }
    }
    marks.sort_by_key(|(i, _)| *i);
    let marks: Vec<Label> = marks.into_iter().map(|(_, l)| l).collect();
    if let Some(id) = labels::show(ui, &marks, rect, "strip:mark") {
        p.select_attachment(&id);
    }
}

fn painter_line(ui: &egui::Ui, a: Pos2, b: Pos2, col: Color32, w: f32) {
    ui.painter().line_segment([a, b], Stroke::new(w, col));
}

fn seams(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, r: &Resolved, f: &Frame, rect: Rect) {
    let t = Tokens::get();
    let coarse = ui.input(|i| i.modifiers.shift);
    let step = p.units.snap_mm(coarse);
    let n = r.stations.len();
    for (i, st) in r.stations.iter().enumerate() {
        // The far end of an element with a length: drag it.
        if let Some(len) = length_of(doc, &st.id) {
            let skirt = st.kind == "skirt";
            // A skirt hangs from the bottom head: its free end is its base (z_from).
            let z = if skirt { st.z_from } else { st.z_to };
            let rad = st.r_from.max(st.r_to) + st.thickness;
            let top = f.pt(z, rad + 12.0 / f.scale as f64);
            let bottom = f.pt(z, -rad - 12.0 / f.scale as f64);
            let grip = Rect::from_center_size(pos2(top.x, top.y), vec2(14.0, 14.0));
            let resp =
                ui.interact(grip.union(Rect::from_center_size(bottom, vec2(14.0, 14.0))), egui::Id::unique(("triya_seam", &st.id)), Sense::drag());
            let hot = resp.hovered() || resp.dragged();
            let col = if hot { t.accent } else { t.text_dim };
            ui.painter().add(egui::Shape::dashed_line(&[top, bottom], Stroke::new(if hot { 1.6 } else { 1.0 }, col), 4.0, 3.0));
            let tri = vec![top + vec2(-5.0, -6.0), top + vec2(5.0, -6.0), top];
            ui.painter().add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
            publish(&format!("strip:seam:{}", st.id), grip);
            let sign = if skirt { -1.0 } else { 1.0 };
            follow(p, &resp, &st.id, DragWhat::Length, len, |start, dx| snap_to(start + sign * f64::from(dx / f.scale), step).max(step));
            if hot {
                ctx_cursor(ui);
                let label = p.drag.as_ref().filter(|d| d.id == st.id).map_or(len, |d| d.value);
                ui.painter().text(
                    top + vec2(4.0, -8.0),
                    Align2::LEFT_BOTTOM,
                    format!("{} {}", st.id, p.units.show_with(label)),
                    FontId::proportional(11.0),
                    t.accent,
                );
            }
        }
        // `+` between two elements (not between a skirt and its head).
        if i + 1 < n && st.kind != "skirt" {
            let z = st.z_to;
            let at = pos2(f.x(z), (rect.bottom() - 10.0).min(f.cy + 60.0).max(f.cy + 8.0));
            let plus = Rect::from_center_size(at, vec2(14.0, 14.0));
            let resp = ui.interact(plus, egui::Id::unique(("triya_plus", &st.id)), Sense::click());
            let col = if resp.hovered() { t.accent } else { t.text_dim };
            ui.painter().circle_stroke(at, 6.0, Stroke::new(1.2, col));
            ui.painter().text(at, Align2::CENTER_CENTER, "+", FontId::proportional(11.0), col);
            publish(&format!("strip:plus:{}", st.id), plus);
            if resp.clicked() {
                p.queue(Some(Action { id: "vessel.element.add", params: json!({"kind": "cylinder", "after": st.id}) }));
            }
            let id = st.id.clone();
            resp.on_hover_text(format!("Insert a course after {id} (right-click: another kind)")).context_menu(|ui| {
                for (label, kind) in [("Cylinder", "cylinder"), ("Cone", "cone"), ("Body flange pair", "flange_pair")] {
                    if ui.button(label).clicked() {
                        let a = if kind == "flange_pair" {
                            let saved = p.selected_element.replace(id.clone());
                            let a = super::workspace::quick_add_action(p, "flange_pair");
                            p.selected_element = saved;
                            a
                        } else {
                            Some(Action { id: "vessel.element.add", params: json!({"kind": kind, "after": id}) })
                        };
                        p.queue(a);
                        ui.close();
                    }
                }
            });
        }
    }
    let _ = fmt_num;
}

fn ctx_cursor(ui: &egui::Ui) {
    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
}

/// Follow a strip drag along the axis: the value is `f(start, total dx)`; the release commits.
fn follow(p: &mut VesselPanel, resp: &egui::Response, id: &str, what: DragWhat, current: f64, f: impl Fn(f64, f32) -> f64) {
    drag(p, resp, id, what, current, false, |start, by| f(start, by.x));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_sample_from_end_to_end() {
        let pts = sample(&Seg::Arc { c: [0.0, 0.0], a: [1.0, 0.0], b: [0.0, 1.0] });
        assert_eq!(pts.len(), 17);
        assert!((pts[0][0] - 1.0).abs() < 1e-12 && (pts[16][1] - 1.0).abs() < 1e-12);
        let pts = sample(&Seg::QuarterEllipse { a: [2.0, 0.0], b: [0.0, 1.0], apex: [2.0, 1.0] });
        assert!((pts[0][0] - 2.0).abs() < 1e-12 && (pts[16][1] - 1.0).abs() < 1e-12);
        // Mid-point of the ellipse x²/4 + y² = 1 at 45°.
        let m = pts[8];
        assert!((m[0] * m[0] / 4.0 + m[1] * m[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_profile_lies_along_the_strip() {
        let doc = VesselDoc::from_json(include_str!("../../../triya-vessel/tests/reference/vessel-a.json")).unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 180.0));
        let f = Frame::fit(&r, rect);
        let rmax = r.stations.iter().map(|s| s.r_from.max(s.r_to) + s.thickness).fold(0.0, f64::max);
        let pts: Vec<[f64; 2]> = triya_vessel::shapes::revolved(&r).iter().flat_map(|p| outline(&p.segs)).flatten().collect();
        let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q[0]), hi.max(q[0])));
        // The outline runs the vessel's length along the strip (to the crown's outside, one wall
        // past z_max), never more than its radius out.
        let wall = r.stations.iter().map(|s| s.thickness).fold(0.0, f64::max);
        assert!((lo - r.z_min).abs() < 1.0 && hi > r.z_max - 1.0 && hi < r.z_max + wall + 1.0, "{lo} … {hi}");
        for q in &pts {
            assert!(q[1].abs() <= rmax + 1e-6, "{q:?}");
            assert!(rect.expand(1.0).contains(f.pt(q[0], q[1])), "{q:?}");
        }
    }

    #[test]
    fn the_frame_maps_both_ways() {
        let doc = VesselDoc::from_json(include_str!("../../../triya-vessel/tests/reference/vessel-a.json")).unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let f = Frame::fit(&r, Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 180.0)));
        assert!((f.z(f.x(1234.0)) - 1234.0).abs() < 1e-3);
        assert!(f.x(r.z_max) <= 800.0 && f.x(r.z_min) >= 0.0);
        assert_eq!(side(90.0), 1.0);
        assert_eq!(side(270.0), -1.0);
        assert_eq!((side(0.0), side(180.0), side(360.0), side(179.0), side(-1.0)), (1.0, -1.0, 1.0, 1.0, -1.0));
    }
}
