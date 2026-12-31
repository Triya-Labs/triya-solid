// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The component tree (Plan-2 C.1): the vessel, its elements in stack order, and under each
//! element what sits on it (nozzles, manways, supports, details) by mark. A click selects (the
//! inspector follows; an element is also where the next quick add and attachment go); the
//! context menu moves, copies, patterns, mirrors and deletes, each one `vessel.*` command.

use egui::{RichText, Sense};
use serde_json::json;
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::model::{Attachment, AttachmentKind, Element, ElementKind, Orientation, VesselDoc};

use super::edits::{self, Action, fmt_num};
use super::units::Units;
use super::workspace::publish;
use super::{Focus, VesselPanel};

/// A head preset's short name.
pub fn preset_short(e: &Element) -> String {
    let v = serde_json::to_value(e).unwrap_or_default();
    match v.get("preset").and_then(|p| p.as_str()) {
        Some("asme_fd") => "F&D head".into(),
        Some("ellipsoidal_2_1") => "2:1 head".into(),
        Some("ellipsoidal_2_1_ug32_approx") => "2:1 head (0.9D/0.17D)".into(),
        Some("hemispherical") => "Hemi head".into(),
        Some("kloepper_din28011") => "Klöpper head".into(),
        Some("korbbogen_din28013") => "Korbbogen head".into(),
        Some("torispherical_80_10") => "80:10 head".into(),
        Some(other) => format!("{} head", other.replace('_', " ")),
        None => "Head".into(),
    }
}

/// One line for an element: kind and its main sizes.
pub fn element_line(p: &VesselPanel, e: &Element) -> String {
    let u: Units = p.units;
    let d = p.resolved().and_then(|r| r.station(&e.id)).map(|s| s.diameter_mm).or(e.diameter_mm);
    let ds = d.map(|d| u.show(d)).unwrap_or_else(|| "?".into());
    // An exchanger's parts go by their role: a tubesheet is not "a flat cover".
    if p.doc.as_ref().is_some_and(|d| d.exchanger.is_some())
        && let Some(role) = role(e)
    {
        return match &e.kind {
            ElementKind::Cylinder { length_mm, .. } => format!("{role} {ds} × {}", u.show(*length_mm)),
            _ => format!("{role} {ds}"),
        };
    }
    match &e.kind {
        ElementKind::Cylinder { length_mm, .. } => format!("Cylinder {ds} × {}", u.show(*length_mm)),
        ElementKind::Cone { length_mm, diameter_small_mm, diameter_large_mm, .. } => {
            // Lower end first, as the stack goes.
            let (a, b) = match p.resolved().and_then(|r| r.station(&e.id)) {
                Some(s) if s.r_from <= s.r_to => (*diameter_small_mm, *diameter_large_mm),
                _ => (*diameter_large_mm, *diameter_small_mm),
            };
            format!("Cone {}→{} × {}", u.show(a), u.show(b), u.show(*length_mm))
        }
        ElementKind::Head { .. } => format!("{} {ds}", preset_short(e)),
        ElementKind::Skirt { height_mm, .. } => format!("Skirt {ds} × {}", u.show(*height_mm)),
        ElementKind::FlatCover { .. } => format!("Flat cover {ds}"),
        ElementKind::BodyFlange { .. } => format!("Body flange {ds}"),
        #[allow(unreachable_patterns)]
        _ => e.kind.name().replace('_', " "),
    }
}

/// An element's description as a name: "Stationary tubesheet".
fn role(e: &Element) -> Option<String> {
    let text = e.description.as_deref()?.trim();
    let first = text.chars().next()?;
    Some(first.to_uppercase().chain(text.chars().skip(1)).collect())
}

/// What the design is when its document has no title.
pub fn design_kind(doc: &VesselDoc) -> &'static str {
    if doc.exchanger.is_some() { "Exchanger" } else { "Vessel" }
}

/// An attachment's display mark: its `mark`, else its id.
pub fn mark(a: &Attachment) -> &str {
    a.mark.as_deref().unwrap_or(&a.id)
}

/// One line for an attachment.
pub fn attachment_line(a: &Attachment) -> String {
    let angle = format!("{}°", fmt_num(a.angle_deg));
    match &a.kind {
        AttachmentKind::Nozzle { nps, flange, manway, service, oval, .. } => {
            let rating = flange.as_ref().map(|f| format!(" {}", f.rating().replace("Cl ", "Cl"))).unwrap_or_default();
            let what = if manway.is_some() { " manway" } else { "" };
            let svc = service.as_deref().map(|s| format!(" · {s}")).unwrap_or_default();
            // (an elliptical one is known by its opening)
            let size = oval.as_ref().map_or_else(|| format!("{nps}″"), |o| format!("{} × {}", fmt_num(o.long_mm), fmt_num(o.short_mm)));
            format!("{size}{rating}{what} · {angle}{svc}")
        }
        AttachmentKind::Leg { count, .. } => format!("Legs ×{count}"),
        AttachmentKind::Bracket { count, .. } => format!("Brackets ×{count}"),
        AttachmentKind::AnchorChair { count, .. } => format!("Anchor chairs ×{count}"),
        AttachmentKind::Saddle { .. } => format!("Saddle · {angle}"),
        AttachmentKind::StiffeningRing { .. } => "Stiffening ring".into(),
        AttachmentKind::InsulationRing { .. } => "Insulation ring".into(),
        AttachmentKind::LimpetCoil { .. } => "Limpet coil".into(),
        AttachmentKind::LiftingLug { .. } => format!("Lifting lug · {angle}"),
        AttachmentKind::Clip { .. } => format!("Clip · {angle}"),
        #[allow(unreachable_patterns)]
        // D2's kinds by name; a kind it does not know yet shows its id.
        _ => match triya_vessel::edit::kind_label(a.kind.name()) {
            "?" => a.kind.name().replace('_', " "),
            label => label.to_string(),
        },
    }
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    let Some(doc) = p.doc.clone() else {
        ui.label(RichText::new("Vessel").strong());
        if super::workspace::button(
            ui,
            "Exchanger…",
            "Start a TEMA shell-and-tube exchanger from its designation (replaces the current vessel)",
            "tree:exchanger",
        ) {
            p.gallery.open = true;
            p.gallery.mode = super::gallery::Mode::Exchanger;
        }
        ui.label(
            RichText::new("No vessel in this design. Templates… starts one, Samples… opens a finished one; New Vessel makes a single course.")
                .color(t.text_dim),
        );
        if super::workspace::button(ui, "Templates…", "Start from a template", "tree:templates") {
            p.gallery.open = true;
            p.gallery.mode = super::gallery::Mode::Templates;
        }
        if super::workspace::button(ui, "Samples…", "Open a finished sample vessel or exchanger", "tree:samples") {
            p.gallery.open = true;
            p.gallery.mode = super::gallery::Mode::Samples;
        }
        return;
    };
    let _ = app;
    let vessel_sel = p.focus == Focus::Vessel;
    let title = format!("{} · {}", doc.id, doc.title.clone().unwrap_or_else(|| design_kind(&doc).into()));
    let r = row(ui, vessel_sel, RichText::new(title).strong(), 0.0).on_hover_text("The vessel's settings in the inspector");
    publish("tree:vessel", r.rect);
    if r.clicked() {
        p.select_vessel();
        p.page = super::Page::Inspector;
    }
    let along = if doc.global.orientation == Orientation::Horizontal { "left → right" } else { "bottom → top" };
    ui.label(RichText::new(format!("Elements, {along}")).color(t.text_dim).size(11.0));
    let mut actions: Vec<Option<Action>> = Vec::new();
    let n = doc.elements.len();
    egui::ScrollArea::vertical().id_salt("triya_tree_scroll").auto_shrink([false, false]).show(ui, |ui| {
        for (i, e) in doc.elements.iter().enumerate() {
            let selected = p.focus == Focus::Element && p.selected_element.as_deref() == Some(e.id.as_str());
            let host_of_sel = p.focus == Focus::Attachment && p.selected_element.as_deref() == Some(e.id.as_str());
            let text = RichText::new(format!("{}  {}", e.mark.as_deref().unwrap_or(&e.id), element_line(p, e)));
            let text = if host_of_sel { text.color(t.accent) } else { text };
            let r = row(ui, selected, text, 0.0);
            publish(&format!("tree:{}", e.id), r.rect);
            if r.clicked() {
                p.select_element(&e.id);
            }
            r.context_menu(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new("Move toward the start")).clicked() {
                    actions.push(edits::move_element(&doc, p.resolved(), &e.id, -1));
                    ui.close();
                }
                if ui.add_enabled(i + 1 < n, egui::Button::new("Move toward the end")).clicked() {
                    actions.push(edits::move_element(&doc, p.resolved(), &e.id, 1));
                    ui.close();
                }
                if ui.add_enabled(n > 1, egui::Button::new("Delete (with what sits on it)")).clicked() {
                    actions.push(edits::delete_element(&doc, p.resolved(), &e.id));
                    ui.close();
                }
            });
            for a in doc.attachments.iter().filter(|a| a.host == e.id) {
                attachment_row(p, ui, a, 16.0, &mut actions);
                // The nozzles on this one, under it.
                for b in doc.attachments.iter().filter(|b| b.host == a.id) {
                    attachment_row(p, ui, b, 32.0, &mut actions);
                }
            }
        }
        // Attachments whose host is gone (a hand-edited document): still listed, to fix or delete.
        let orphans: Vec<&Attachment> = doc.attachments.iter().filter(|a| doc.element(&a.host).is_none() && doc.parent_nozzle(a).is_none()).collect();
        if !orphans.is_empty() {
            ui.label(RichText::new("Not on any element").color(t.warning).size(11.0));
            for a in orphans {
                attachment_row(p, ui, a, 16.0, &mut actions);
            }
        }
    });
    for a in actions {
        p.queue(a);
    }
}

/// Room for one small tag ("separate", "unverified") after a row, with its gap.
const TAG_WIDTH: f32 = 62.0;

/// A selectable row that never makes the dock wider: text that does not fit beside `reserve` points
/// ends in an ellipsis and is whole in the tooltip.
fn row(ui: &mut egui::Ui, selected: bool, text: RichText, reserve: f32) -> egui::Response {
    let whole = text.text().to_string();
    let room = (ui.available_width() - reserve).max(40.0);
    ui.scope(|ui| {
        ui.set_max_width(room);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let r = ui.selectable_label(selected, text.clone());
        let full = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
        if full.size().x + 2.0 * ui.spacing().button_padding.x > room { r.on_hover_text(whole) } else { r }
    })
    .inner
}

/// An attachment's row, `indent` in from its element's.
fn attachment_row(p: &mut VesselPanel, ui: &mut egui::Ui, a: &Attachment, indent: f32, actions: &mut Vec<Option<Action>>) {
    let t = Tokens::get();
    let selected = p.focus == Focus::Attachment && p.selected_attachment.as_deref() == Some(a.id.as_str());
    let r = ui
        .horizontal(|ui| {
            ui.add_space(indent);
            let tags = [a.flags.boolean_failed, a.flags.unverified_table].iter().filter(|on| **on).count();
            let r = row(ui, selected, RichText::new(format!("{}  {}", mark(a), attachment_line(a))), TAG_WIDTH * tags as f32);
            if a.flags.boolean_failed {
                ui.label(RichText::new("separate").color(t.warning).size(10.0)).on_hover_text("The kernel's join failed: built as a separate body");
            }
            if a.flags.unverified_table {
                ui.label(RichText::new("unverified").color(t.warning).size(10.0))
                    .on_hover_text("A dimension came from a table row not marked verified");
            }
            r
        })
        .inner;
    publish(&format!("tree:{}", a.id), r.rect);
    if r.clicked() {
        p.select_attachment(&a.id);
    }
    let r = r.interact(Sense::click());
    r.context_menu(|ui| {
        if item(ui, "Copy (next to it)", "copy") {
            actions.push(Some(Action { id: "vessel.copy", params: json!({"ids": a.id, "by": {"angle_deg": 45.0}}) }));
            ui.close();
        }
        for n in [2u32, 4, 8] {
            if item(ui, &format!("Pattern ×{n} around"), &format!("pattern{n}")) {
                actions.push(Some(Action { id: "vessel.pattern", params: json!({"id": a.id, "count": n}) }));
                ui.close();
            }
        }
        if item(ui, "Mirror across the 0°–180° plane", "mirror") {
            actions.push(Some(Action { id: "vessel.mirror", params: json!({"ids": a.id, "about": {"angle_deg": 0.0}}) }));
            ui.close();
        }
        if item(ui, "Delete", "delete") {
            actions.push(edits::delete_attachment_by_id(p.doc.as_ref(), &a.id));
            ui.close();
        }
    });
}

/// A context-menu row that publishes its handle `triya:menu:<name>`.
fn item(ui: &mut egui::Ui, label: &str, name: &str) -> bool {
    let r = ui.button(label);
    publish(&format!("menu:{name}"), r.rect);
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_row_never_widens_the_dock() {
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        for _ in 0..2 {
            seen.clear();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(200.0);
                    for (text, reserve) in
                        [("N1", 0.0), ("M1  24″ Cl150 manway · 180° · Manway for the internals", 0.0), ("N4  2″ Cl300 · 225° · Sample", TAG_WIDTH)]
                    {
                        seen.push((row(ui, false, RichText::new(text), reserve).rect.width(), 200.0 - reserve));
                    }
                });
            });
            out.textures_delta.clear();
        }
        assert_eq!(seen.len(), 3);
        assert!(seen.iter().all(|(width, room)| *width <= room + 0.5), "{seen:?}");
        assert!(seen[0].0 < 60.0, "a short row keeps its own width: {seen:?}");
    }
}
