// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The nozzle panel's rows for how a nozzle's parts are made: a neck of pipe, rolled from plate or
//! with a reinforcing hub, a flange of its own dimensions, and a material for each part. Also the
//! flange standards, ratings and types the panel offers, and what else changes with each.

use serde_json::{Value, json};
use triya_stdlib::{FlangeKind, TableSet};
use triya_vessel::eval::Resolved;
use triya_vessel::model::{Attachment, AttachmentKind, FlangeStandard, NeckType, NozzlePart, VesselDoc};
use triya_vessel::nozzle::{self, NozzleGeom};

use super::VesselPanel;
use super::attach::pick;
use super::edits::{self, Action};

/// The flange standards (`flange.standard`) and their labels.
pub const STANDARDS: [(&str, &str); 5] =
    [("B16.5", "B16.5"), ("B16.47A", "B16.47 A"), ("B16.47B", "B16.47 B"), ("EN1092-1", "EN 1092-1"), ("custom", "Own size")];

const CLASSES: [(&str, &str); 7] =
    [("150", "Cl 150"), ("300", "Cl 300"), ("400", "Cl 400"), ("600", "Cl 600"), ("900", "Cl 900"), ("1500", "Cl 1500"), ("2500", "Cl 2500")];
const PNS: [(&str, &str); 7] =
    [("6", "PN 6"), ("10", "PN 10"), ("16", "PN 16"), ("25", "PN 25"), ("40", "PN 40"), ("63", "PN 63"), ("100", "PN 100")];

/// The ratings of a standard: ASME classes, PN numbers, none for a flange of its own size.
pub fn ratings(standard: FlangeStandard) -> &'static [(&'static str, &'static str)] {
    match standard {
        FlangeStandard::En1092_1 => &PNS,
        FlangeStandard::Custom => &[],
        _ => &CLASSES,
    }
}

/// The flange types a standard has.
pub fn kinds(standard: FlangeStandard) -> &'static [(&'static str, &'static str)] {
    const ALL: [(&str, &str); 8] = [
        ("wn", "WN"),
        ("so", "SO"),
        ("th", "Threaded"),
        ("lwn", "LWN"),
        ("blind", "Blind"),
        ("studding", "Studding outlet"),
        ("lj", "LJ"),
        ("sw", "SW"),
    ];
    // EN 1092-1's lap joint and socket weld are not in the tables.
    if standard == FlangeStandard::En1092_1 { ALL.split_at(6).0 } else { &ALL }
}

/// The PN whose flanges are nearest a class, and back (the usual pairs: Class 150 is about PN 20).
fn like_rating(class: u32, to_pn: bool) -> u32 {
    let pairs = [(150, 16), (300, 40), (400, 63), (600, 100)];
    if to_pn { pairs.iter().find(|p| class <= p.0).map_or(100, |p| p.1) } else { pairs.iter().find(|p| class <= p.1).map_or(600, |p| p.0) }
}

fn path(doc: &VesselDoc, a: &Attachment, field: &[&str]) -> Option<String> {
    let j = doc.attachments.iter().position(|x| x.id == a.id)?.to_string();
    Some(edits::pointer(&[&["attachments", j.as_str()], field].concat()))
}

fn word<T: serde::Serialize>(x: &T) -> String {
    serde_json::to_value(x).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// The nozzle's geometry as it is now, if it resolves.
fn geom(doc: &VesselDoc, r: Option<&Resolved>, tables: Option<&TableSet>, a: &Attachment) -> Option<NozzleGeom> {
    nozzle::resolve(doc, r?, a, tables?).ok()
}

/// Change the flange's standard: its rating to the nearest of the new one, its type to one the
/// standard has; an own-size flange starts with the dimensions the flange has now.
pub fn set_standard(doc: &VesselDoc, r: Option<&Resolved>, tables: Option<&TableSet>, a: &Attachment, standard: &str) -> Option<Action> {
    let AttachmentKind::Nozzle { flange: Some(f), .. } = &a.kind else { return None };
    let mut next = f.clone();
    next.standard = serde_json::from_value(json!(standard)).ok()?;
    let pn = |s: FlangeStandard| s == FlangeStandard::En1092_1;
    next.dims = None;
    if next.standard == FlangeStandard::Custom {
        // (a studding outlet's own dimensions are its mating flange's)
        let now = geom(doc, r, tables, a).and_then(|g| g.flange);
        let hub = now.filter(|g| !g.integral && g.length_through_hub > g.thickness);
        next.dims = Some(match now {
            Some(g) => triya_vessel::model::NozzleFlangeDims {
                od_mm: g.od,
                bolt_circle_mm: g.bolt_circle,
                bolt_count: g.bolt_count,
                bolt_hole_mm: g.mating_hole,
                thickness_mm: g.mating_thk,
                hub_od_mm: hub.map(|g| g.hub_od),
                hub_len_mm: hub.map(|g| ((g.length_through_hub - g.thickness) * 100.0).round() / 100.0),
                rf_d_mm: (g.rf_d > 0.0).then_some(g.rf_d),
                rf_h_mm: (g.rf_d > 0.0).then_some(g.rf_h),
                bore_mm: matches!(g.kind, FlangeKind::So | FlangeKind::Lj | FlangeKind::Sw).then_some(g.bore),
                bolt_dia_mm: Some(g.bolt_d),
            },
            None => return None,
        });
        next.class = 0;
    } else {
        next.class = match (f.class, pn(f.standard), pn(next.standard)) {
            (0, _, to) => {
                if to {
                    16
                } else {
                    150
                }
            }
            (c, false, true) => like_rating(c, true),
            (c, true, false) => like_rating(c, false),
            (c, ..) => c,
        };
        if !kinds(next.standard).iter().any(|(k, _)| *k == next.kind.code()) {
            next.kind = FlangeKind::Wn;
        }
    }
    Some(Action::set(vec![json!({"op": "add", "path": path(doc, a, &["flange"])?, "value": next})]))
}

/// Change the flange's type. A studding outlet has no neck of its own and stands only as high as
/// its tapped holes need, so its projection changes with it (and back).
pub fn set_kind(doc: &VesselDoc, r: Option<&Resolved>, tables: Option<&TableSet>, a: &Attachment, kind: &str) -> Option<Action> {
    let AttachmentKind::Nozzle { flange: Some(f), neck_type, .. } = &a.kind else { return None };
    let kind = FlangeKind::parse(kind)?;
    let mut ops = vec![json!({"op": "add", "path": path(doc, a, &["flange", "type"])?, "value": kind.code()})];
    let mut next = a.clone();
    if let AttachmentKind::Nozzle { flange: Some(f), .. } = &mut next.kind {
        f.kind = kind;
    }
    let own_neck = matches!(kind, FlangeKind::Studding | FlangeKind::Lwn);
    if own_neck && matches!(neck_type, NeckType::Rolled | NeckType::Hub) || kind == FlangeKind::Studding && *neck_type != NeckType::Pipe {
        for op in neck_ops(doc, r, tables, a, "pipe")? {
            ops.push(op);
        }
        if let AttachmentKind::Nozzle { neck_type, neck_od_mm, bore_mm, neck_thk_mm, hub, .. } = &mut next.kind {
            (*neck_type, *neck_od_mm, *bore_mm, *neck_thk_mm, *hub) = (NeckType::Pipe, None, None, None, None);
        }
    }
    if (kind == FlangeKind::Studding) != (f.kind == FlangeKind::Studding)
        && let (Some(r), Some(tables)) = (r, tables)
    {
        ops.push(json!({"op": "add", "path": path(doc, a, &["projection"])?, "value": nozzle::start_projection(doc, r, &next, tables)}));
    }
    Some(Action::set(ops))
}

fn neck_ops(doc: &VesselDoc, r: Option<&Resolved>, tables: Option<&TableSet>, a: &Attachment, how: &str) -> Option<Vec<Value>> {
    let AttachmentKind::Nozzle { neck_thk_mm, neck_od_mm, bore_mm, hub, .. } = &a.kind else { return None };
    let add = |field: &str, v: Value| Some(json!({"op": "add", "path": path(doc, a, &[field])?, "value": v}));
    let mut ops = vec![add("neck_type", json!(how))?];
    // The pipe as it is now (inside a hub, or the rolled neck).
    let now = geom(doc, r, tables, a).map(|g| (g.pipe_od, (g.pipe_od - g.neck_id()) / 2.0));
    let round = |x: f64| (x * 100.0).round() / 100.0;
    let had = [("neck_thk_mm", neck_thk_mm.is_some()), ("neck_od_mm", neck_od_mm.is_some()), ("bore_mm", bore_mm.is_some()), ("hub", hub.is_some())];
    for (field, _) in had.iter().filter(|h| h.1) {
        ops.push(json!({"op": "remove", "path": path(doc, a, &[field])?}));
    }
    match how {
        "rolled" => {
            let (od, wall) = now?;
            ops.push(add("neck_od_mm", json!(round(od)))?);
            ops.push(add("neck_thk_mm", json!(round(wall)))?);
        }
        "hub" => {
            // Twice the pipe's wall, as high as the hub is thick or 50 mm.
            let thk = (2.0 * now?.1).ceil();
            ops.push(add("hub", json!({"thk_mm": thk, "height_mm": thk.max(50.0)}))?);
        }
        _ => {}
    }
    Some(ops)
}

/// Make the neck of pipe, of rolled plate (starting at the pipe's own size) or of pipe with a hub.
pub fn set_neck(doc: &VesselDoc, r: Option<&Resolved>, tables: Option<&TableSet>, a: &Attachment, how: &str) -> Option<Action> {
    neck_ops(doc, r, tables, a, how).map(Action::set)
}

/// The panel's rows, inside its two-column grid.
pub fn rows(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, a: &Attachment, actions: &mut Vec<Option<Action>>) {
    let AttachmentKind::Nozzle { neck_type, neck_od_mm, bore_mm, neck_thk_mm, hub, flange, fitting, .. } = &a.kind else { return };
    let own_neck = flange.as_ref().is_some_and(|f| matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding));
    if fitting.is_none() && !own_neck && matches!(neck_type, NeckType::Pipe | NeckType::Rolled | NeckType::Hub) {
        ui.label("Neck").on_hover_text("Pipe; plate rolled to any diameter; or pipe with a thicker hub at the shell that tapers to the pipe");
        ui.vertical(|ui| {
            let how = [("pipe", "Pipe"), ("rolled", "Rolled plate"), ("hub", "Pipe with a hub")];
            if let Some(x) = pick(ui, "triya_neck_made", &word(neck_type), &how) {
                let tables = p.tables.clone();
                actions.push(set_neck(doc, p.resolved(), tables.as_deref(), a, &x));
            }
            match (neck_type, hub) {
                (NeckType::Rolled, _) => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().combo_width = 44.0;
                        let by_bore = neck_od_mm.is_none();
                        let (now, field) = if by_bore { (bore_mm, "bore_mm") } else { (neck_od_mm, "neck_od_mm") };
                        if pick(ui, "triya_rolled_by", field, &[("neck_od_mm", "OD"), ("bore_mm", "ID")]).is_some()
                            && let (Some(d), Some(t)) = (now, neck_thk_mm)
                        {
                            // The same neck, by its other diameter.
                            let (to, d) = if by_bore { ("neck_od_mm", d + 2.0 * t) } else { ("bore_mm", d - 2.0 * t) };
                            if let (Some(from), Some(to)) = (path(doc, a, &[field]), path(doc, a, &[to])) {
                                actions.push(Some(Action::set(vec![
                                    json!({"op": "remove", "path": from}),
                                    json!({"op": "add", "path": to, "value": (d * 100.0).round() / 100.0}),
                                ])));
                            }
                        }
                        if let Some(Some(x)) = p.len_field(ui, &format!("{}/{field}", a.id), *now, "", 60.0) {
                            actions.push(edits::attachment_field(doc, &a.id, &[field], Some(json!(x))));
                        }
                        ui.label("wall");
                        if let Some(Some(x)) = p.len_field(ui, &format!("{}/rolled_thk", a.id), *neck_thk_mm, "", 44.0) {
                            actions.push(edits::attachment_field(doc, &a.id, &["neck_thk_mm"], Some(json!(x))));
                        }
                    });
                }
                (NeckType::Hub, Some(h)) => {
                    let fields = [
                        ("thk_mm", "thick", h.thk_mm, "The whole wall at the shell"),
                        ("height_mm", "height", h.height_mm, "The straight part, from the shell's outside to where the taper starts"),
                        ("bevel_deg", "taper °", h.bevel_deg, "The taper's angle to the nozzle's axis"),
                    ];
                    ui.horizontal_wrapped(|ui| {
                        for (field, label, value, tip) in fields {
                            ui.label(label).on_hover_text(tip);
                            let key = format!("{}/hub/{field}", a.id);
                            let typed = if field == "bevel_deg" {
                                p.num_field(ui, &key, Some(value), "", 36.0)
                            } else {
                                p.len_field(ui, &key, Some(value), "", 40.0)
                            };
                            if let Some(Some(x)) = typed {
                                actions.push(edits::attachment_field(doc, &a.id, &["hub", field], Some(json!(x))));
                            }
                        }
                    });
                }
                _ => {}
            }
        });
        ui.end_row();
    }
    if let Some(d) = flange.as_ref().and_then(|f| f.dims) {
        ui.label("Flange size").on_hover_text("The flange's own dimensions. Thickness without the raised face; hub length behind the ring.");
        egui::Grid::new("triya_flange_dims").num_columns(4).spacing([6.0, 3.0]).show(ui, |ui| {
            let fields: [(&str, &str, Option<f64>, bool); 11] = [
                ("od_mm", "OD", Some(d.od_mm), false),
                ("thickness_mm", "Thickness", Some(d.thickness_mm), false),
                ("bolt_circle_mm", "Bolt circle", Some(d.bolt_circle_mm), false),
                ("bolt_count", "Bolts", Some(f64::from(d.bolt_count)), false),
                ("bolt_hole_mm", "Hole", Some(d.bolt_hole_mm), false),
                ("bolt_dia_mm", "Stud", d.bolt_dia_mm, true),
                ("hub_od_mm", "Hub OD", d.hub_od_mm, true),
                ("hub_len_mm", "Hub length", d.hub_len_mm, true),
                ("rf_d_mm", "Face OD", d.rf_d_mm, true),
                ("rf_h_mm", "Face height", d.rf_h_mm, true),
                ("bore_mm", "Bore", d.bore_mm, true),
            ];
            for (k, (field, label, value, may_clear)) in fields.into_iter().enumerate() {
                ui.label(label);
                let key = format!("{}/flange/dims/{field}", a.id);
                let hint = if may_clear { "none" } else { "" };
                let count = field == "bolt_count";
                let typed = if count { p.num_field(ui, &key, value, hint, 52.0) } else { p.len_field(ui, &key, value, hint, 52.0) };
                match typed {
                    Some(Some(x)) => {
                        let v = if count { json!(x.round().max(0.0) as u32) } else { json!(x) };
                        actions.push(edits::attachment_field(doc, &a.id, &["flange", "dims", field], Some(v)));
                    }
                    Some(None) if may_clear && value.is_some() => actions.push(edits::attachment_field(doc, &a.id, &["flange", "dims", field], None)),
                    _ => {}
                }
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.end_row();
    }
}

/// A material for each part the nozzle has; an empty one follows the nozzle's own material (the
/// row under it), else the vessel's.
pub fn material_rows(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, a: &Attachment, actions: &mut Vec<Option<Action>>) {
    let AttachmentKind::Nozzle { materials, flange, pad, manway, .. } = &a.kind else { return };
    let studding = flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Studding);
    let parts = [
        ("neck", "Neck material", &materials.neck, NozzlePart::Neck, !studding),
        ("flange", "Flange material", &materials.flange, NozzlePart::Flange, flange.is_some()),
        ("pad", "Pad material", &materials.pad, NozzlePart::Pad, pad.is_some()),
        ("cover", "Cover material", &materials.cover, NozzlePart::Cover, manway.is_some_and(|m| m.cover) || materials.cover.is_some()),
    ];
    for (field, label, now, part, there) in parts {
        if !there {
            continue;
        }
        ui.label(label);
        // What it is when nothing is typed.
        let mut plain = a.clone();
        if let AttachmentKind::Nozzle { materials, .. } = &mut plain.kind {
            match part {
                NozzlePart::Neck => materials.neck = None,
                NozzlePart::Flange => materials.flange = None,
                NozzlePart::Pad => materials.pad = None,
                NozzlePart::Cover => materials.cover = None,
            }
        }
        let hint = plain.part_material(part).unwrap_or(&doc.global.default_material).to_string();
        if let Some(v) = p.text_field(ui, &format!("{}/materials/{field}", a.id), now.as_deref().unwrap_or(""), &hint, 140.0) {
            let v = v.trim();
            let mut next = serde_json::to_value(materials).unwrap_or_else(|_| json!({}));
            if let Some(o) = next.as_object_mut() {
                if v.is_empty() {
                    o.remove(field);
                } else {
                    o.insert(field.into(), json!(v));
                }
            }
            actions.push(edits::attachment_field(doc, &a.id, &["materials"], Some(next)));
        }
        ui.end_row();
    }
}
