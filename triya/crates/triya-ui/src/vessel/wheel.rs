// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The orientation wheel (Plan-2 C.2): the shell seen down the axis at the end of the elevation
//! strip, every attachment at its azimuth. Drag a marker round the wheel to turn it (5° steps,
//! Shift 22.5°; Ctrl copies), click one to select it. A marker the live checks found in a clash
//! is ringed in the warning colour. Directions come from `triya_vessel::nozzle::azimuth`, as on
//! the large orientation page ([`super::plan`]), so the wheel and the model agree.

use egui::{Align2, FontId, Pos2, Sense, Stroke, Vec2, vec2};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::model::{AttachmentKind, Global};
use triya_vessel::nozzle::azimuth;

use super::edits::fmt_num;
use super::labels::{self, Label};
use super::plan::{angle_at, screen_dir};
use super::units::snap_to;
use super::view3d::{Drag, DragWhat};
use super::workspace::publish;
use super::{VesselPanel, tree};

/// The angle a drag to screen offset `v` gives, snapped (`coarse`: 22.5°, else 5°; `free`: 0.5°).
pub fn drag_angle(g: &Global, v: Vec2, coarse: bool, free: bool) -> f64 {
    let a = angle_at(g, v);
    let step = if free {
        0.5
    } else if coarse {
        22.5
    } else {
        5.0
    };
    snap_to(a, step).rem_euclid(360.0)
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let _ = app;
    let t = Tokens::get();
    let Some(doc) = p.doc.clone() else { return };
    let g = doc.global.clone();
    let size = ui.available_width().min(ui.available_height()).clamp(120.0, 240.0);
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    publish("wheel", rect);
    let painter = ui.painter_at(rect.expand(2.0));
    let c = rect.center();
    let ring = size * 0.30;
    let at = |d: Vec2, r: f32| -> Pos2 { c + d * r };
    painter.circle_stroke(c, ring, Stroke::new(2.0, t.text));
    for i in 0..8 {
        let a = f64::from(i) * 45.0;
        let d = screen_dir(&g, azimuth(&g, a));
        let long = i % 2 == 0;
        painter.line_segment([at(d, ring), at(d, ring - if long { 7.0 } else { 4.0 })], Stroke::new(1.0, t.text_dim));
        if long {
            painter.text(at(d, ring - 15.0), Align2::CENTER_CENTER, format!("{}°", fmt_num(a)), FontId::proportional(8.5), t.text_dim);
        }
    }
    let zero = screen_dir(&g, azimuth(&g, 0.0));
    painter.arrow(c, zero * (ring * 0.45), Stroke::new(1.2, t.accent));
    let coarse = ui.input(|i| i.modifiers.shift);
    let ctrl = ui.input(|i| i.modifiers.command);
    let mut marks = Vec::new();
    // The selected one last: where markers share an angle, its grip is the one on top.
    let mut order: Vec<_> = doc.attachments.iter().enumerate().collect();
    order.sort_by_key(|(_, a)| p.selected_attachment.as_deref() == Some(a.id.as_str()));
    for (i, a) in order {
        let on_shell = matches!(
            a.kind,
            AttachmentKind::Nozzle { .. } | AttachmentKind::LiftingLug { .. } | AttachmentKind::Clip { .. } | AttachmentKind::Saddle { .. }
        );
        // (a nozzle on a nozzle turns about that nozzle, not about the vessel)
        if !on_shell || doc.parent_nozzle(a).is_some() {
            continue;
        }
        let dragging = p.drag.as_ref().filter(|d| d.id == a.id && d.what == DragWhat::Angle).map(|d| d.value);
        let angle = dragging.unwrap_or(a.angle_deg);
        let d = screen_dir(&g, azimuth(&g, angle));
        let selected = p.selected_attachment.as_deref() == Some(a.id.as_str());
        let clash = p.checks.involves(&a.id);
        let col = if selected { t.accent } else { t.text };
        let tip = at(d, ring + 16.0);
        let nozzle = matches!(a.kind, AttachmentKind::Nozzle { .. });
        if nozzle {
            painter.line_segment([at(d, ring), tip], Stroke::new(if selected { 3.0 } else { 2.0 }, col));
        } else {
            painter.rect_filled(egui::Rect::from_center_size(at(d, ring + 4.0), vec2(7.0, 7.0)), 1.0, col);
        }
        if clash {
            painter.circle_stroke(tip, 7.0, Stroke::new(1.5, t.warning));
        }
        marks.push((i, Label { id: a.id.clone(), text: tree::mark(a).to_string(), at: at(d, ring + 27.0), out: d, size: 9.5, color: col }));
        if let Some(v) = dragging {
            painter.text(c, Align2::CENTER_CENTER, format!("{}°", fmt_num(v)), FontId::proportional(12.0), t.accent);
        }
        // The marker's grip: its tip.
        let id = ui.scope_id().with(("triya_wheel", &a.id));
        let grip = egui::Rect::from_center_size(tip, vec2(16.0, 16.0));
        let r = ui.interact(grip, id, Sense::click_and_drag()).on_hover_text(format!(
            "{} at {}° (drag to turn; Ctrl copies)",
            tree::mark(a),
            fmt_num(a.angle_deg)
        ));
        publish(&format!("wheel:{}", a.id), grip);
        if r.clicked() {
            p.select_attachment(&a.id);
        }
        if r.drag_started() {
            p.select_attachment(&a.id);
            p.drag = Some(Drag { id: a.id.clone(), what: DragWhat::Angle, start: a.angle_deg, value: a.angle_deg, copy: ctrl, from: None });
        }
        let value = r.interact_pointer_pos().map(|pos| drag_angle(&g, pos - c, coarse, p.no_snap));
        if r.dragged()
            && let (Some(d), Some(v)) = (p.drag.as_mut(), value)
            && d.id == a.id
        {
            d.value = v;
            d.copy = ctrl;
        }
        if r.drag_stopped()
            && let Some(mut d) = p.drag.take()
        {
            if let Some(v) = value {
                d.value = v;
            }
            p.queue(d.commit(&doc));
        }
    }
    marks.sort_by_key(|(i, _)| *i);
    let marks: Vec<Label> = marks.into_iter().map(|(_, l)| l).collect();
    if let Some(id) = labels::show(ui, &marks, rect, "wheel:mark") {
        p.select_attachment(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drags_snap_to_five_degrees_or_a_sixteenth() {
        let g = Global::default();
        // Plant north up, clockwise from above: a little right of up is a few degrees.
        let v = screen_dir(&g, azimuth(&g, 7.0));
        assert_eq!(drag_angle(&g, v, false, false), 5.0);
        assert_eq!(drag_angle(&g, v, true, false), 0.0);
        let v = screen_dir(&g, azimuth(&g, 130.0));
        assert_eq!(drag_angle(&g, v, false, false), 130.0);
        assert_eq!(drag_angle(&g, v, true, false), 135.0);
        let v = screen_dir(&g, azimuth(&g, 358.0));
        assert_eq!(drag_angle(&g, v, false, false), 0.0, "wraps to 0");
    }
}
