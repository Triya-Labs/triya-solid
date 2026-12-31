// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The attachment panel (PLAN T5.3): nozzles, supports and details with their host, axial
//! reference (from the datum, or from the host's start), azimuth with snapping (22.5° on a shell,
//! 5° on a head), frame, the nozzle's pipe, flange, projection and pad, the `standard_ref` and
//! `size_key` of a preset, and the generator's flags. Picking a vessel body in the 3D view picks
//! its element or attachment here. Every edit is one [`edits`] action, so adding a nozzle here
//! sends exactly the JSON an MCP client would.

use egui::RichText;
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::edit::ATTACHMENT_KINDS;
use triya_vessel::material::{self, Form};
use triya_vessel::model::{Attachment, AttachmentKind, AxialRef, Frame, VesselDoc};

use super::VesselPanel;
use super::edits::{self, Action, fmt_num};
use super::nozzle_panel::{self, choose, row};

const FIELD_W: f32 = 64.0;
/// How tall a drop-down's list may be before it scrolls: every nozzle type is in sight.
pub(super) const LIST_H: f32 = 320.0;

/// The element or attachment id a vessel body belongs to: `Vessel E2`, `Vessel N1 flange`,
/// `Vessel SD1 base plate` → `E2`, `N1`, `SD1`.
pub fn owner_of(body: &str) -> Option<&str> {
    body.strip_prefix("Vessel ")?.split(' ').next().filter(|s| !s.is_empty())
}

/// The body the 3D selection names first, if any.
pub(super) fn selected_body(app: &SolveApp) -> Option<String> {
    use solidcraft_engine::Sel;
    app.session.selection.iter().find_map(|s| match s {
        Sel::Body { name } => Some(name.clone()),
        Sel::Face { body, .. } | Sel::Edge { body, .. } | Sel::Vertex { body, .. } => Some(body.clone()),
        _ => None,
    })
}

/// Follow the 3D selection: a picked vessel body selects its element (the host for the next
/// attachment) or its attachment.
pub fn follow_selection(p: &mut VesselPanel, app: &SolveApp) {
    let body = selected_body(app);
    if body == p.last_selection {
        return;
    }
    p.last_selection.clone_from(&body);
    if p.no_follow {
        return;
    }
    let (Some(doc), Some(body)) = (&p.doc, body) else { return };
    let Some(id) = owner_of(&body) else { return };
    if doc.element(id).is_some() {
        p.selected_element = Some(id.to_string());
    } else if doc.attachments.iter().any(|a| a.id == id) {
        p.selected_attachment = Some(id.to_string());
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "nozzle" => "Nozzle",
        "saddle" => "Saddle",
        "leg" => "Legs",
        "bracket" => "Brackets",
        "anchor_chair" => "Anchor chairs",
        "stiffening_ring" => "Stiffening ring",
        "limpet_coil" => "Limpet coil",
        "lifting_lug" => "Lifting lug",
        "insulation_ring" => "Insulation ring",
        "clip" => "Clip",
        "jacket" => "Jacket",
        other => triya_vessel::edit::kind_label(other),
    }
}

fn axial_text(a: &Attachment) -> String {
    match a.axial.reference {
        AxialRef::Datum => format!("@{}", fmt_num(a.axial.mm)),
        AxialRef::HostFrom => format!("{}+{}", a.host, fmt_num(a.axial.mm)),
    }
}

fn frame_name(f: &Frame) -> &'static str {
    match f {
        Frame::Radial => "radial",
        Frame::SquareToWall => "square_to_wall",
        Frame::Hillside { .. } => "hillside",
        Frame::Tangential { .. } => "tangential",
        Frame::Tilted { .. } => "tilted",
        Frame::ParallelToAxis { .. } => "parallel_to_axis",
        Frame::HeadRadialAtR { .. } => "head_radial_at_r",
    }
}

fn frame_label(name: &str) -> &'static str {
    match name {
        "radial" => "Radial",
        "square_to_wall" => "Square to the wall",
        "hillside" => "Hillside",
        "tangential" => "Tangential",
        "tilted" => "Tilted",
        "parallel_to_axis" => "Parallel to axis (head)",
        "head_radial_at_r" => "Normal to head at R",
        _ => "?",
    }
}

const FRAMES: [&str; 7] = ["radial", "square_to_wall", "hillside", "tangential", "tilted", "parallel_to_axis", "head_radial_at_r"];

/// A frame of type `name` with its parameter at a starting value.
fn default_frame(name: &str) -> Value {
    match name {
        "hillside" => json!({"type": "hillside", "offset_mm": 100.0}),
        "tangential" => json!({"type": "tangential"}),
        "tilted" => json!({"type": "tilted", "tilt_deg": 15.0}),
        "square_to_wall" => json!({"type": "square_to_wall"}),
        "parallel_to_axis" => json!({"type": "parallel_to_axis", "radius_mm": 0.0}),
        "head_radial_at_r" => json!({"type": "head_radial_at_r", "radius_mm": 0.0}),
        _ => json!({"type": "radial"}),
    }
}

/// A combo box over `options`; returns the pick when it differs from `current`.
pub(super) fn pick(ui: &mut egui::Ui, salt: &str, current: &str, options: &[(&str, &str)]) -> Option<String> {
    let mut x = current.to_string();
    let shown = options.iter().find(|(v, _)| *v == current).map_or(current, |(_, l)| *l);
    egui::ComboBox::from_id_salt(salt).selected_text(shown).height(LIST_H).show_ui(ui, |ui| {
        for (v, l) in options {
            ui.selectable_value(&mut x, v.to_string(), *l);
        }
    });
    (x != current).then_some(x)
}

pub fn show(p: &mut VesselPanel, app: &SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    if p.pipe_sizes.is_empty() {
        p.pipe_sizes = pipe_sizes(app);
    }
    let Some(doc) = p.doc.clone() else {
        ui.label("The design has no vessel. New makes a one-cylinder vessel to start from.");
        return;
    };
    let mut actions: Vec<Option<Action>> = Vec::new();
    ui.horizontal(|ui| {
        let mut follow = !p.no_follow;
        ui.checkbox(&mut follow, "Follow 3D selection").on_hover_text("Picking a vessel body in the view selects its element or attachment here");
        p.no_follow = !follow;
        let mut snap = !p.no_snap;
        ui.checkbox(&mut snap, "Snap angles")
            .on_hover_text("The arrows beside an angle step 22.5° on shells and 5° on heads (a typed angle is kept as typed)");
        p.no_snap = !snap;
    });
    egui::ScrollArea::both().id_salt("triya_attach_rows").max_height(280.0).show(ui, |ui| {
        egui::Grid::new("triya_attach_grid").striped(true).spacing([6.0, 3.0]).show(ui, |ui| {
            for h in ["id", "kind", "host", "axial", "angle", "flags"] {
                ui.label(RichText::new(h).color(t.text_dim).size(11.0));
            }
            ui.end_row();
            for a in &doc.attachments {
                let selected = p.selected_attachment.as_deref() == Some(a.id.as_str());
                if ui.selectable_label(selected, RichText::new(&a.id).strong()).on_hover_text("Show its fields below").clicked() {
                    p.selected_attachment = Some(a.id.clone());
                }
                ui.label(kind_label(a.kind.name()));
                ui.label(&a.host);
                ui.label(axial_text(a));
                ui.label(format!("{}°", fmt_num(a.angle_deg)));
                ui.horizontal(|ui| {
                    if a.flags.boolean_failed {
                        ui.label(RichText::new("separate").color(t.warning))
                            .on_hover_text("The kernel's join failed: built as a separate body (see the BOM)");
                    }
                    if a.flags.unverified_table {
                        ui.label(RichText::new("unverified").color(t.warning)).on_hover_text("A dimension came from a table row not marked verified");
                    }
                });
                ui.end_row();
            }
        });
    });
    // Add on the selected element (or the command's default host).
    ui.horizontal(|ui| {
        let key = egui::Id::unique("triya_attach_new_kind");
        let mut kind: String = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| "nozzle".into());
        egui::ComboBox::from_id_salt("triya_attach_kind").selected_text(kind_label(&kind)).show_ui(ui, |ui| {
            for k in ATTACHMENT_KINDS {
                ui.selectable_value(&mut kind, k.to_string(), kind_label(k));
            }
        });
        ui.data_mut(|d| d.insert_temp(key, kind.clone()));
        let host = p.selected_element.clone().filter(|h| doc.element(h).is_some());
        let label = match &host {
            Some(h) => format!("Add on {h}"),
            None => "Add".into(),
        };
        if ui.button(label).on_hover_text("vessel.attachment.add: defaults from the host and the presets").clicked() {
            actions.push(Some(edits::add_attachment(&kind, host.as_deref())));
        }
    });
    if let Some(id) = p.selected_attachment.clone()
        && let Some(a) = doc.attachments.iter().find(|a| a.id == id).cloned()
    {
        ui.separator();
        detail(p, app, ui, &doc, &a, &mut actions);
    }
    for a in actions {
        p.queue(a);
    }
}

/// The selected attachment and where its edits go.
pub(super) struct Ed<'a> {
    pub doc: &'a VesselDoc,
    pub a: &'a Attachment,
    pub actions: &'a mut Vec<Option<Action>>,
}

impl Ed<'_> {
    pub fn set(&mut self, field: &[&str], v: Option<Value>) {
        self.actions.push(edits::attachment_field(self.doc, &self.a.id, field, v));
    }
}

/// A text field; emptied, it leaves the attachment.
pub(super) fn text(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, field: &[&str], value: Option<&str>, width: f32) {
    let key = format!("{}/{}", ed.a.id, field.join("/"));
    if let Some(v) = p.text_field(ui, &key, value.unwrap_or(""), "", width) {
        let v = v.trim().to_string();
        ed.set(field, (!v.is_empty()).then(|| json!(v)));
    }
}

pub(super) fn detail(p: &mut VesselPanel, app: &SolveApp, ui: &mut egui::Ui, doc: &VesselDoc, a: &Attachment, actions: &mut Vec<Option<Action>>) {
    let t = Tokens::get();
    let resolved = p.resolved().cloned();
    let step = if p.no_snap { 0.0 } else { edits::snap_step(doc, &a.host) };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} · {}", a.id, kind_label(a.kind.name()))).strong());
        if ui.small_button("Delete").clicked() {
            actions.push(edits::delete_attachment(doc, &a.id));
            p.selected_attachment = None;
        }
        if edits::carries(doc, a) {
            let r = ui.small_button("Add a nozzle on it").on_hover_text("A branch on this nozzle's neck: a drain, a vent, an instrument");
            super::workspace::publish("nozzle:add_on", r.rect);
            if r.clicked() {
                actions.push(Some(edits::add_on_nozzle(&a.id)));
            }
        }
    });
    if a.flags.boolean_failed {
        ui.label(RichText::new("The last regenerate could not join this into its host: it is a separate body.").color(t.warning));
    }
    if a.flags.unverified_table {
        ui.label(RichText::new("A dimension came from a table row not marked verified.").color(t.warning));
    }
    let mut ed = Ed { doc, a, actions };
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        // Host, synced with the 3D selection.
        row(ui, "Host", "", |ui| {
            let mut hosts: Vec<(&str, String)> = doc.elements.iter().map(|e| (e.id.as_str(), e.id.clone())).collect();
            // A nozzle also goes on another nozzle's neck.
            if matches!(a.kind, AttachmentKind::Nozzle { .. }) && !doc.attachments.iter().any(|b| b.host == a.id) {
                let necks = doc.attachments.iter().filter(|b| b.id != a.id && edits::carries(doc, b));
                hosts.extend(necks.map(|b| (b.id.as_str(), format!("nozzle {}", super::tree::mark(b)))));
            }
            let hosts: Vec<(&str, &str)> = hosts.iter().map(|(id, l)| (*id, l.as_str())).collect();
            if let (Some(h), Some(r)) = (choose(ui, "triya_attach_host", 80.0, &a.host, &hosts), resolved.as_ref()) {
                ed.actions.push(edits::rehost(doc, r, &a.id, &h));
            }
            let picked = selected_body(app).and_then(|b| owner_of(&b).map(str::to_string)).filter(|id| doc.element(id).is_some() && *id != a.host);
            if let (Some(h), Some(r)) = (picked, resolved.as_ref())
                && ui.small_button(format!("Use {h} (3D selection)")).clicked()
            {
                ed.actions.push(edits::rehost(doc, r, &a.id, &h));
            }
        });
        row(ui, "Axial", "", |ui| {
            let current = if a.axial.reference == AxialRef::Datum { "datum" } else { "host_from" };
            // (along a nozzle it is on, only from where that one's straight pipe starts)
            let refs: &[(&str, &str)] = match doc.parent_nozzle(a) {
                Some(_) => &[("host_from", "from the nozzle's root")],
                None => &[("datum", "from the datum"), ("host_from", "from the host's start")],
            };
            if let (Some(to), Some(r)) = (choose(ui, "triya_attach_ref", 130.0, current, refs), resolved.as_ref()) {
                let to = if to == "datum" { AxialRef::Datum } else { AxialRef::HostFrom };
                ed.actions.push(edits::axial_ref(doc, r, &a.id, to));
            }
            let key = format!("{}/axial/mm", a.id);
            if let Some(Some(x)) = p.len_field(ui, &key, Some(a.axial.mm), "", FIELD_W) {
                ed.set(&["axial", "mm"], Some(json!(x)));
            }
        });
        row(ui, "Angle", "", |ui| {
            let key = format!("{}/angle_deg", a.id);
            if let Some(Some(x)) = p.num_field(ui, &key, Some(a.angle_deg), "deg", 52.0) {
                ed.set(&["angle_deg"], Some(json!(x.rem_euclid(360.0))));
            }
            let by = if step > 0.0 { step } else { 1.0 };
            if ui.small_button("<").on_hover_text(format!("−{}°", fmt_num(by))).clicked() {
                ed.set(&["angle_deg"], Some(json!(edits::snap(a.angle_deg - by, step))));
            }
            if ui.small_button(">").on_hover_text(format!("+{}°", fmt_num(by))).clicked() {
                ed.set(&["angle_deg"], Some(json!(edits::snap(a.angle_deg + by, step))));
            }
            if step > 0.0 {
                ui.label(RichText::new(format!("< > step {}°", fmt_num(step))).color(t.text_dim).size(11.0));
            }
        });
        row(ui, "Frame", "", |ui| {
            // Only what the host takes: a nozzle's frames differ between shells and heads.
            let host = resolved.as_ref().and_then(|r| r.station(&a.host));
            let takes = |f: &str| match host {
                // (a cylinder's radial is square to it)
                Some(st) if f == "square_to_wall" && st.kind != "cone" => a.frame == Frame::SquareToWall,
                Some(st) if matches!(a.kind, AttachmentKind::Nozzle { .. }) => {
                    serde_json::from_value::<Frame>(default_frame(f)).is_ok_and(|f| triya_vessel::nozzle::frame_fits(st, &f))
                }
                _ => true,
            };
            let frames: Vec<(&str, &str)> = FRAMES.iter().filter(|f| takes(f)).map(|f| (*f, frame_label(f))).collect();
            if let Some(f) = choose(ui, "triya_attach_frame", 140.0, frame_name(&a.frame), &frames) {
                let mut v = default_frame(&f);
                match (a.frame, host) {
                    // Between the two head frames the radius stays.
                    (Frame::ParallelToAxis { radius_mm } | Frame::HeadRadialAtR { radius_mm }, _) if v.get("radius_mm").is_some() => {
                        v["radius_mm"] = json!(radius_mm);
                    }
                    _ => {}
                }
                ed.actions.push(edits::set_frame(doc, &a.id, v));
            }
            let (field, value, clearable) = match a.frame {
                Frame::Hillside { offset_mm } => ("offset_mm", Some(offset_mm), false),
                Frame::Tangential { offset_mm } => ("offset_mm", offset_mm, true),
                // (a nozzle's is in its own row below)
                Frame::Tilted { tilt_deg } if !matches!(a.kind, AttachmentKind::Nozzle { .. }) => ("tilt_deg", Some(tilt_deg), false),
                Frame::ParallelToAxis { radius_mm } | Frame::HeadRadialAtR { radius_mm } => ("radius_mm", Some(radius_mm), false),
                Frame::Radial | Frame::SquareToWall | Frame::Tilted { .. } => ("", None, false),
            };
            if !field.is_empty() {
                let key = format!("{}/frame/{field}", a.id);
                let r = if field == "tilt_deg" {
                    p.num_field(ui, &key, value, "", FIELD_W)
                } else {
                    p.len_field(ui, &key, value, if clearable { "auto" } else { "" }, FIELD_W)
                };
                match r {
                    Some(Some(x)) => ed.set(&["frame", field], Some(json!(x))),
                    Some(None) if clearable => ed.set(&["frame", field], None),
                    _ => {}
                }
            }
        });
        if let AttachmentKind::Nozzle { .. } = &a.kind {
            nozzle_panel::lean_row(p, ui, &mut ed);
            nozzle_panel::head_xy_row(p, ui, &mut ed);
            nozzle_panel::nozzle(p, ui, &mut ed);
        } else {
            preset(p, app, ui, &mut ed);
        }
        let nozzle = matches!(a.kind, AttachmentKind::Nozzle { .. });
        let tip = if nozzle { "For the whole nozzle: each part takes it in its own form (pipe, forging, plate)" } else { "Empty: the vessel's" };
        row(ui, "Material", tip, |ui| {
            let (form, usual) = if nozzle { (Form::Pipe, "as the vessel".to_string()) } else { material::usual_of_support(&doc.global, a) };
            if let Some(m) = p.material_field(ui, &format!("{}/material", a.id), a.material.as_deref().unwrap_or(""), &usual, form) {
                ed.set(&["material"], (!m.is_empty()).then(|| json!(m)));
            }
        });
        row(ui, "Description", "", |ui| text(p, ui, &mut ed, &["description"], a.description.as_deref(), 180.0));
    });
    // Everything else (a saddle's plates, a coil's pitch, …) as the attachment's own JSON.
    egui::CollapsingHeader::new("All fields (JSON)").id_salt(("triya_attach_json", &a.id)).show(ui, |ui| {
        let key = format!("{}/json", a.id);
        let current = serde_json::to_string_pretty(a).unwrap_or_default();
        let mut buf = p.editing.get(&key).cloned().unwrap_or_else(|| current.clone());
        if ui.add(egui::TextEdit::multiline(&mut buf).code_editor().desired_width(f32::INFINITY).desired_rows(8)).changed() {
            p.editing.insert(key.clone(), buf.clone());
        }
        if ui.button("Apply").on_hover_text("vessel.set: replace this attachment with the JSON above").clicked() {
            match serde_json::from_str::<Value>(&buf) {
                Ok(v) => {
                    if let Some(j) = doc.attachments.iter().position(|x| x.id == a.id) {
                        ed.actions.push(Some(Action {
                            id: "vessel.set",
                            params: json!({"patch": [{"op": "replace", "path": edits::pointer(&["attachments", &j.to_string()]), "value": v}]}),
                        }));
                    }
                    p.editing.remove(&key);
                }
                Err(e) => p.error = Some(format!("JSON: {e}")),
            }
        }
    });
}

/// NPS sizes of the shipped pipe tables (smallest first) and each size's schedules.
pub(super) fn pipe_sizes(app: &SolveApp) -> Vec<(String, Vec<String>)> {
    let Ok(tables) = triya_vessel::presets::tables(&app.session) else { return Vec::new() };
    let mut sizes: Vec<(String, f64, Vec<String>)> = Vec::new();
    for r in tables.pipe_rows() {
        match sizes.iter_mut().find(|(n, ..)| *n == r.nps) {
            Some((_, _, s)) => {
                if !s.contains(&r.schedule) {
                    s.push(r.schedule.clone());
                }
            }
            None => sizes.push((r.nps.clone(), r.od, vec![r.schedule.clone()])),
        }
    }
    sizes.sort_by(|a, b| a.1.total_cmp(&b.1));
    sizes.into_iter().map(|(n, _, s)| (n, s)).collect()
}

/// `standard_ref` + `size_key` of a support or detail, with the preset keys the tables have.
fn preset(p: &mut VesselPanel, app: &SolveApp, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let kind = ed.a.kind.name();
    row(ui, "Size key", "", |ui| {
        let key = format!("{}/size_key", ed.a.id);
        if let Some(v) = p.text_field(ui, &key, ed.a.size_key.as_deref().unwrap_or(""), "OD1600", 80.0) {
            let v = v.trim().to_string();
            ed.set(&["size_key"], (!v.is_empty()).then(|| json!(v)));
        }
        let keys: Vec<String> = triya_vessel::presets::tables(&app.session)
            .map(|t| t.supports.iter().flat_map(|tb| tb.rows.iter()).filter(|r| r.kind == kind).map(|r| r.size_key.clone()).collect())
            .unwrap_or_default();
        if !keys.is_empty() {
            egui::ComboBox::from_id_salt("triya_size_keys").selected_text("presets").show_ui(ui, |ui| {
                for k in keys.iter().take(200) {
                    if ui.selectable_label(ed.a.size_key.as_deref() == Some(k.as_str()), k).clicked() {
                        ed.set(&["size_key"], Some(json!(k)));
                    }
                }
            });
        }
    });
    row(ui, "Standard", "", |ui| {
        let r = ed.a.standard_ref.as_ref().map(|r| serde_json::to_value(r).unwrap_or_default()).unwrap_or_default();
        for (field, hint, w) in [("org", "org", 52.0), ("number", "number", 80.0), ("rev", "rev", 30.0)] {
            let key = format!("{}/standard_ref/{field}", ed.a.id);
            let current = r.get(field).and_then(Value::as_str).unwrap_or("");
            if let Some(v) = p.text_field(ui, &key, current, hint, w) {
                let mut next = if r.is_object() { r.clone() } else { json!({"org": "", "number": "", "rev": ""}) };
                if let Some(o) = next.as_object_mut() {
                    o.insert(field.to_string(), json!(v.trim()));
                }
                let empty = ["org", "number", "rev"].iter().all(|k| next.get(*k).and_then(Value::as_str).is_none_or(str::is_empty));
                ed.set(&["standard_ref"], (!empty).then_some(next));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn bodies_name_their_owner() {
        assert_eq!(super::owner_of("Vessel E2"), Some("E2"));
        assert_eq!(super::owner_of("Vessel N1 flange"), Some("N1"));
        assert_eq!(super::owner_of("Vessel SD1 base plate"), Some("SD1"));
        assert_eq!(super::owner_of("Body1"), None);
    }
}
