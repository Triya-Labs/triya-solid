// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The inspector (Plan-2 C.1): only the fields that matter for what is selected. Values that
//! come from a standards table carry a source badge (two-source, one source, derived,
//! unverified, private); a diameter the element inherits shows grey until it is typed. Lengths
//! show in the display unit. Every edit is one `vessel.*` command.

use egui::RichText;
use serde_json::json;
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_stdlib::{FlangeKind, TableSet, Verified};
use triya_vessel::model::{Attachment, AttachmentKind, Element, ElementKind, VesselDoc};
use triya_vessel::nozzle::standard_name;

use super::edits::{self, Action};
use super::workspace::{button, publish};
use super::{VesselPanel, attach, stack, tree};

const FIELD_W: f32 = 76.0;

/// Where a table value came from, as the badge says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub verified: Verified,
    /// From the design's private table (`vessel.import_tables`).
    pub private: bool,
    /// The table's source line, for the hover text.
    pub from: String,
}

impl Source {
    pub fn label(&self) -> &'static str {
        if self.private {
            return "private";
        }
        match self.verified {
            Verified::TwoSource => "2-source",
            Verified::SingleSource => "1-source",
            Verified::Derived => "derived",
            _ => "unverified",
        }
    }
}

/// A source badge.
pub fn badge(ui: &mut egui::Ui, s: &Source) {
    let t = Tokens::get();
    let colour = match (s.private, s.verified) {
        (true, _) => t.accent,
        (false, Verified::TwoSource) => t.form_success,
        (false, Verified::SingleSource | Verified::Derived) => t.text_dim,
        _ => t.warning,
    };
    let tip = match (s.private, s.verified) {
        (true, _) => "From this design's private table (Import Standard Tables)".to_string(),
        (false, Verified::TwoSource) => "Checked against two independent public sources".to_string(),
        (false, Verified::SingleSource) => "From one public source".to_string(),
        (false, Verified::Derived) => "A derived default (a rule of thumb), not a code check".to_string(),
        _ => "Not verified: check this value before use".to_string(),
    };
    let tip = if s.from.is_empty() { tip } else { format!("{tip}\n{}", s.from) };
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, colour))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(s.label()).color(colour).size(10.0));
        })
        .response
        .on_hover_text(tip);
}

/// The flange row a nozzle's flange comes from, and its source.
pub fn flange_source(tables: &TableSet, private: bool, standard: &str, nps: &str, class: &str, kind: triya_stdlib::FlangeKind) -> Option<Source> {
    let nps = triya_stdlib::canonical_nps(nps);
    for (i, t) in tables.flanges.iter().enumerate() {
        if !standard.is_empty() && !t.is_for(standard) && !(private && i == 0) {
            continue;
        }
        if let Some(r) = t.rows.iter().find(|r| r.kind == kind && r.nps == nps && r.class.eq_ignore_ascii_case(class)) {
            return Some(Source { verified: r.verified, private: private && i == 0, from: t.source.clone() });
        }
    }
    None
}

/// The pipe row of a nozzle neck.
pub fn pipe_source(tables: &TableSet, nps: &str, schedule: &str) -> Option<Source> {
    let row = tables.pipe(nps, schedule)?;
    let from = tables.pipe_schedules.iter().find(|t| t.rows.iter().any(|r| std::ptr::eq(r, row))).map(|t| t.source.clone()).unwrap_or_default();
    Some(Source { verified: row.verified, private: false, from })
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let Some(doc) = p.doc.clone() else {
        ui.label("The design has no vessel. Templates… starts one; New Vessel makes a one-course vessel.");
        return;
    };
    match p.focus {
        super::Focus::Attachment => {
            // (what the size and schedule lists offer)
            if p.pipe_sizes.is_empty() {
                p.pipe_sizes = super::attach::pipe_sizes(app);
            }
            if let Some(a) = p.selected_attachment.clone().and_then(|id| doc.attachments.iter().find(|a| a.id == id).cloned()) {
                attachment(p, app, ui, &doc, &a);
            }
        }
        super::Focus::Element => {
            if let Some(e) = p.selected_element.clone().and_then(|id| doc.element(&id).cloned()) {
                element(p, ui, &doc, &e);
            }
        }
        super::Focus::Vessel => vessel(p, app, ui, &doc),
    }
}

fn vessel(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui, doc: &VesselDoc) {
    let t = Tokens::get();
    // Not a grid: its column would be as narrow as its first frame.
    ui.horizontal(|ui| {
        stack::row_label(ui, "Tag");
        if let Some(v) = p.text_field(ui, "vessel/id", &doc.id, "V-101", 120.0) {
            let v = v.trim().to_string();
            if !v.is_empty() {
                p.queue(Some(Action { id: "vessel.set", params: json!({"patch": [{"op": "replace", "path": "/id", "value": v}]}) }));
            }
        }
    });
    ui.horizontal(|ui| {
        stack::row_label(ui, "Title");
        let width = (ui.available_width() - 12.0).clamp(80.0, 280.0);
        if let Some(v) = p.text_field(ui, "vessel/title", doc.title.as_deref().unwrap_or(""), "", width) {
            let v = v.trim().to_string();
            let op = if v.is_empty() { json!({"op": "remove", "path": "/title"}) } else { json!({"op": "add", "path": "/title", "value": v}) };
            p.queue(Some(Action { id: "vessel.set", params: json!({"patch": [op]}) }));
        }
    });
    ui.add_space(4.0);
    stack::settings(p, ui, doc);
    if let Some(r) = p.resolved() {
        let u = p.units;
        let mut parts = Vec::new();
        if let Some(l) = r.tl_to_tl() {
            parts.push(format!("TL–TL {}", u.show_with(l)));
        }
        parts.push(format!("overall {}", u.show_with(r.z_max - r.z_min)));
        ui.label(RichText::new(parts.join(" · ")).color(t.text_dim));
    }
    ui.label(RichText::new(format!("{} elements · {} attachments", doc.elements.len(), doc.attachments.len())).color(t.text_dim));
    if let Some(tp) = &doc.template {
        ui.label(RichText::new(format!("Started from the template `{}` (v{})", tp.id, tp.version)).color(t.text_dim).size(11.0));
    }
    if let Some((store, legacy, migrated)) = &p.storage {
        let saved = if store == "plugin_data" {
            "Saved in the design file's Triya data (opens in SolidCraft too, which keeps it untouched)"
        } else {
            "Saved in the design's metadata (fits a plain JSON save)"
        };
        ui.label(RichText::new(saved).color(t.text_dim).size(11.0));
        if *legacy || migrated.is_some() {
            ui.label(
                RichText::new("Made by the Triya beta: it is upgraded to model 1.0 the next time it is changed or saved.")
                    .color(t.warning)
                    .size(11.0),
            );
        }
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if button(ui, "Renumber nozzles", "vessel.renumber: N1, N2, … by elevation (manways M1, …)", "renumber") {
            p.queue(Some(Action { id: "vessel.renumber", params: json!({}) }));
        }
        if button(ui, "Keep in metadata", "vessel.storage {to: metadata}: needed before a plain JSON save", "storage_metadata") {
            p.queue(Some(Action { id: "vessel.storage", params: json!({"to": "metadata"}) }));
        }
        let _ = app;
    });
}

/// The diameter an element shows: its own, else the inherited one (grey).
fn diameter(p: &VesselPanel, e: &Element) -> (Option<f64>, Option<f64>) {
    let inherited = p.resolved().and_then(|r| r.station(&e.id)).map(|s| s.diameter_mm);
    (e.diameter_mm, inherited)
}

fn element(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, e: &Element) {
    let t = Tokens::get();
    let mut actions: Vec<Option<Action>> = Vec::new();
    ui.label(RichText::new(format!("{} · {}", e.mark.as_deref().unwrap_or(&e.id), tree::element_line(p, e))).strong());
    let st = p.resolved().and_then(|r| r.station(&e.id)).cloned();
    egui::Grid::new("triya_element_main").spacing([6.0, 4.0]).show(ui, |ui| {
        match &e.kind {
            ElementKind::Cone { diameter_small_mm, diameter_large_mm, length_mm, .. } => {
                // Lower (first in the stack) and upper ends, as they sit.
                let small_first = st.as_ref().is_some_and(|s| s.r_from <= s.r_to);
                let (lo, hi) = if small_first { (*diameter_small_mm, *diameter_large_mm) } else { (*diameter_large_mm, *diameter_small_mm) };
                ui.label("Lower end D");
                if let Some(Some(x)) = p.len_field(ui, &format!("{}/cone_lo", e.id), Some(lo), "", FIELD_W) {
                    actions.push(cone_ends(doc, &e.id, x, hi));
                }
                ui.end_row();
                ui.label("Upper end D");
                if let Some(Some(x)) = p.len_field(ui, &format!("{}/cone_hi", e.id), Some(hi), "", FIELD_W) {
                    actions.push(cone_ends(doc, &e.id, lo, x));
                }
                ui.end_row();
                ui.label("Length");
                if let Some(Some(x)) = p.len_field(ui, &format!("{}/length_mm", e.id), Some(*length_mm), "", FIELD_W) {
                    actions.push(edits::element_field(doc, &e.id, &["length_mm"], Some(json!(x))));
                }
                ui.end_row();
            }
            _ => {
                let (own, inherited) = diameter(p, e);
                ui.label("Diameter");
                let hint = inherited.map(|d| p.units.show(d)).unwrap_or_default();
                ui.horizontal(|ui| {
                    if let Some(v) = p.len_field(ui, &format!("{}/d", e.id), own, &hint, FIELD_W) {
                        actions.push(edits::element_field(doc, &e.id, &["diameter_mm"], v.map(|x| json!(x))));
                    }
                    if own.is_none() {
                        ui.label(RichText::new("inherited").color(t.text_dim).size(10.0));
                    }
                });
                ui.end_row();
                let length = match &e.kind {
                    ElementKind::Cylinder { length_mm, .. } => Some(("Length", "length_mm", *length_mm)),
                    ElementKind::Skirt { height_mm, .. } => Some(("Height", "height_mm", *height_mm)),
                    _ => None,
                };
                if let Some((label, field, l)) = length {
                    ui.label(label);
                    if let Some(Some(x)) = p.len_field(ui, &format!("{}/{field}", e.id), Some(l), "", FIELD_W) {
                        actions.push(edits::element_field(doc, &e.id, &[field], Some(json!(x))));
                    }
                    ui.end_row();
                }
            }
        }
        ui.label("Wall");
        if let Some(Some(x)) = p.len_field(ui, &format!("{}/t", e.id), Some(e.thickness_mm), "", FIELD_W) {
            actions.push(edits::element_field(doc, &e.id, &["thickness_mm"], Some(json!(x))));
        }
        ui.end_row();
        if let Some(s) = &st {
            ui.label(RichText::new("From / to").color(t.text_dim));
            ui.label(RichText::new(format!("{} → {}", p.units.show(s.z_from), p.units.show_with(s.z_to))).color(t.text_dim));
            ui.end_row();
        }
    });
    if let ElementKind::BodyFlange { flange_ref: Some(f), .. } = &e.kind {
        let private = p.private_flanges;
        if let Some(tables) = p.tables.clone()
            && let Some(src) = flange_source(&tables, private, &f.standard, &f.nps_or_dn, &rating(&f.class), f.kind)
        {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Flange row").color(t.text_dim));
                badge(ui, &src);
            });
        }
    }
    ui.separator();
    stack::detail(p, ui, doc, e, &mut actions);
    let n = doc.elements.len();
    let i = doc.elements.iter().position(|x| x.id == e.id).unwrap_or(0);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(i > 0, egui::Button::new("Move down the stack")).clicked() {
            actions.push(edits::move_element(doc, p.resolved(), &e.id, -1));
        }
        if ui.add_enabled(i + 1 < n, egui::Button::new("Move up the stack")).clicked() {
            actions.push(edits::move_element(doc, p.resolved(), &e.id, 1));
        }
        let r = ui.add_enabled(n > 1, egui::Button::new("Delete"));
        publish(&format!("inspector:delete:{}", e.id), r.rect);
        if r.on_hover_text("Delete the element and what sits on it").clicked() {
            actions.push(edits::delete_element(doc, p.resolved(), &e.id));
        }
    });
    for a in actions {
        p.queue(a);
    }
}

/// A cone's ends set to `lower` and `upper` (whichever is larger is the large end).
fn cone_ends(doc: &VesselDoc, id: &str, lower: f64, upper: f64) -> Option<Action> {
    let i = doc.elements.iter().position(|e| e.id == id)?.to_string();
    let (large, small) = if lower >= upper { (lower, upper) } else { (upper, lower) };
    Some(Action {
        id: "vessel.set",
        params: json!({"patch": [
            {"op": "add", "path": edits::pointer(&["elements", &i, "diameter_large_mm"]), "value": large},
            {"op": "add", "path": edits::pointer(&["elements", &i, "diameter_small_mm"]), "value": small},
        ]}),
    })
}

fn attachment(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui, doc: &VesselDoc, a: &Attachment) {
    let t = Tokens::get();
    let mut actions: Vec<Option<Action>> = Vec::new();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tree::mark(a)).strong().size(15.0));
        ui.label(RichText::new(tree::attachment_line(a)).color(t.text_dim));
    });
    // Source badges for what comes from the tables.
    ui.horizontal_wrapped(|ui| {
        if let Some(tables) = p.tables.clone() {
            if let AttachmentKind::Nozzle { nps, schedule, flange, .. } = &a.kind {
                if let Some(s) = schedule.as_deref().and_then(|s| pipe_source(&tables, nps, s)) {
                    ui.label(RichText::new("Pipe").color(t.text_dim).size(11.0));
                    badge(ui, &s);
                }
                if let Some(f) = flange {
                    // A long weld neck and a studding outlet have the weld neck's ring.
                    let kind = if matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding) { FlangeKind::Wn } else { f.kind };
                    if let Some(s) = flange_source(&tables, p.private_flanges, standard_name(f.standard), nps, &f.class_key(), kind) {
                        ui.label(RichText::new("Flange").color(t.text_dim).size(11.0));
                        badge(ui, &s);
                    }
                }
            }
            if let Some(s) = p.applied.get(&a.id) {
                ui.label(RichText::new("Preset").color(t.text_dim).size(11.0));
                badge(ui, s);
            }
        }
    });
    egui::Grid::new("triya_attachment_mark").spacing([6.0, 4.0]).show(ui, |ui| {
        ui.label("Mark");
        if let Some(v) = p.text_field(ui, &format!("{}/mark", a.id), a.mark.as_deref().unwrap_or(""), &a.id, 80.0) {
            let v = v.trim().to_string();
            actions.push(edits::attachment_field(doc, &a.id, &["mark"], (!v.is_empty()).then(|| json!(v))));
        }
        ui.end_row();
    });
    // Copy, pattern, mirror.
    ui.horizontal_wrapped(|ui| {
        if button(ui, "Copy", "vessel.copy: a copy 45° round (Ctrl-drag a handle in the view to place it)", "inspector:copy") {
            actions.push(Some(Action { id: "vessel.copy", params: json!({"ids": a.id, "by": {"angle_deg": 45.0}}) }));
        }
        let key = egui::Id::unique("triya_pattern_count");
        let mut n: u32 = ui.data(|d| d.get_temp::<u32>(key)).unwrap_or(4);
        ui.add(egui::DragValue::new(&mut n).range(2..=72).prefix("×"));
        ui.data_mut(|d| d.insert_temp(key, n));
        if button(ui, "Pattern", "vessel.pattern: this many equally round the vessel, the original included", "inspector:pattern") {
            actions.push(Some(Action { id: "vessel.pattern", params: json!({"id": a.id, "count": n}) }));
        }
        if button(ui, "Mirror", "vessel.mirror: a copy across the plane through 0° and 180°", "inspector:mirror") {
            actions.push(Some(Action { id: "vessel.mirror", params: json!({"ids": a.id, "about": {"angle_deg": 0.0}}) }));
        }
    });
    ui.separator();
    attach::detail(p, app, ui, doc, a, &mut actions);
    for a in actions {
        p.queue(a);
    }
}

/// Every attachment's applied preset row (support and detail presets), by attachment id.
pub fn applied(doc: &VesselDoc, tables: &TableSet, private: usize) -> std::collections::HashMap<String, Source> {
    let mut d = doc.clone();
    match triya_vessel::presets::apply(&mut d, tables, private) {
        Ok((applied, _)) => {
            applied.into_iter().map(|a| (a.id, Source { verified: a.verified, private: a.private, from: format!("preset row {}", a.row) })).collect()
        }
        Err(_) => Default::default(),
    }
}

/// A body flange's class as a number (named ratings: 0, matching no B16 row).
fn rating(r: &triya_vessel::model::Rating) -> String {
    match r {
        triya_vessel::model::Rating::Class(c) => c.to_string(),
        triya_vessel::model::Rating::Named(s) => s.clone(),
    }
}
