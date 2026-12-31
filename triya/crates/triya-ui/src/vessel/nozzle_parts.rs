// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The nozzle panel's rows for how a nozzle's parts are made: a neck rolled from plate or with a
//! reinforcing hub, a flange of its own dimensions, and a material for each part. Also the flange
//! standards and ratings the panel offers, and what else changes with each.

use serde_json::json;
use triya_stdlib::{FlangeKind, TableSet};
use triya_vessel::eval::Resolved;
use triya_vessel::model::{AttachmentKind, FlangeStandard, NeckType, NozzleFlange, NozzleFlangeDims, NozzlePart, VesselDoc};
use triya_vessel::nozzle;

use super::VesselPanel;
use super::attach::Ed;
use super::edits::{self, Action};
use super::nozzle_panel::{CLASSES, choose, fold, len_to, row};
use super::workspace::whole;

/// The flange standards (`flange.standard`) and their labels.
pub const STANDARDS: [(&str, &str); 5] =
    [("B16.5", "B16.5"), ("B16.47A", "B16.47 A"), ("B16.47B", "B16.47 B"), ("EN1092-1", "EN 1092-1"), ("custom", "Own size")];

const PNS: [(u32, &str); 7] = [(6, "PN 6"), (10, "PN 10"), (16, "PN 16"), (25, "PN 25"), (40, "PN 40"), (63, "PN 63"), (100, "PN 100")];

/// The ratings of a standard: ASME classes, PN numbers, none for a flange of its own size.
pub fn ratings(standard: &str) -> &'static [(u32, &'static str)] {
    match standard {
        "EN1092-1" => &PNS,
        "custom" => &[],
        _ => &CLASSES,
    }
}

/// The PN whose flanges are nearest a class, and back (the usual pairs: Class 150 is about PN 20).
fn like_rating(class: u32, to_pn: bool) -> u32 {
    let pairs = [(150, 16), (300, 40), (400, 63), (600, 100)];
    if to_pn { pairs.iter().find(|p| class <= p.0).map_or(100, |p| p.1) } else { pairs.iter().find(|p| class <= p.1).map_or(600, |p| p.0) }
}

/// Change the flange's standard: its rating to the nearest one the new standard has in this size,
/// its type to one it has; an own-size flange starts with the dimensions the flange has now.
pub fn set_standard(doc: &VesselDoc, r: &Resolved, tables: &TableSet, id: &str, standard: &str) -> Option<Action> {
    let a = doc.attachment(id)?;
    let AttachmentKind::Nozzle { flange: Some(f), nps, .. } = &a.kind else { return None };
    let mut next = f.clone();
    next.standard = serde_json::from_value(json!(standard)).ok()?;
    next.dims = None;
    if next.standard == FlangeStandard::Custom {
        // (a studding outlet's own dimensions are its mating flange's)
        let g = nozzle::resolve(doc, r, a, tables).ok().and_then(|g| g.flange)?;
        let hub = Some(g).filter(|g| !g.integral && g.length_through_hub > g.thickness);
        next.dims = Some(NozzleFlangeDims {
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
        });
        next.class = 0;
    } else {
        let pn = |s: FlangeStandard| s == FlangeStandard::En1092_1;
        let near = match (f.class, pn(f.standard), pn(next.standard)) {
            (0, _, true) => 16,
            (0, _, false) => 150,
            (c, false, true) => like_rating(c, true),
            (c, true, false) => like_rating(c, false),
            (c, ..) => c,
        };
        let has = |c: u32, k: FlangeKind| edits::flange_in_tables(tables, standard, nps, c, k);
        if !ratings(standard).iter().any(|(c, _)| has(*c, next.kind)) {
            next.kind = FlangeKind::Wn;
        }
        next.class = ratings(standard).iter().map(|(c, _)| *c).filter(|c| has(*c, next.kind)).min_by_key(|c| c.abs_diff(near)).unwrap_or(near);
    }
    let v = serde_json::to_value(next).ok()?;
    edits::nozzle_change(doc, r, tables, id, |m| {
        m.insert("flange".into(), v);
    })
}

/// Change the flange's type. A long weld neck and a studding outlet are nozzle types of their own:
/// the neck goes with them, and is a pipe again after them.
pub fn set_kind(doc: &VesselDoc, r: &Resolved, tables: &TableSet, id: &str, kind: &str) -> Option<Action> {
    if matches!(kind, "lwn" | "studding") {
        return edits::nozzle_type(doc, r, tables, id, kind);
    }
    edits::nozzle_change(doc, r, tables, id, |m| {
        if m.get("neck_type") == Some(&json!("lwn")) {
            m.insert("neck_type".into(), json!("pipe"));
            m.remove("neck_od_mm");
            m.remove("bore_mm");
        }
        if let Some(f) = m.get_mut("flange") {
            f["type"] = json!(kind);
        }
    })
}

/// The row of a neck that is not plain pipe: rolled plate's diameter and wall, or a hub's size.
pub(super) fn neck_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let AttachmentKind::Nozzle { neck_type, neck_od_mm, bore_mm, neck_thk_mm, hub, .. } = &ed.a.kind else { return };
    if *neck_type == NeckType::Rolled {
        row(ui, "Neck", "Plate rolled to this diameter, outside or inside", |ui| {
            let by_bore = neck_od_mm.is_none();
            let (now, field) = if by_bore { (bore_mm, "bore_mm") } else { (neck_od_mm, "neck_od_mm") };
            if choose(ui, "triya_rolled_by", 44.0, field, &[("neck_od_mm", "OD"), ("bore_mm", "ID")]).is_some()
                && let (Some(d), Some(t), Some(j)) = (now, neck_thk_mm, ed.doc.attachments.iter().position(|x| x.id == ed.a.id))
            {
                // The same neck, by its other diameter.
                let (to, d) = if by_bore { ("neck_od_mm", d + 2.0 * t) } else { ("bore_mm", d - 2.0 * t) };
                let path = |f: &str| edits::pointer(&["attachments", &j.to_string(), f]);
                ed.actions.push(Some(Action::set(vec![
                    json!({"op": "remove", "path": path(field)}),
                    json!({"op": "add", "path": path(to), "value": (d * 1000.0).round() / 1000.0}),
                ])));
            }
            len_to(p, ui, ed, "", &[field], *now, "");
            len_to(p, ui, ed, "wall", &["neck_thk_mm"], *neck_thk_mm, "");
        });
    }
    if let (NeckType::Hub, Some(h)) = (neck_type, hub) {
        let tip = "The whole wall at the shell; the straight part's height, from the shell's outside to where the taper starts; the taper's angle to the nozzle's axis";
        row(ui, "Hub", tip, |ui| {
            len_to(p, ui, ed, "thick", &["hub", "thk_mm"], Some(h.thk_mm), "");
            len_to(p, ui, ed, "height", &["hub", "height_mm"], Some(h.height_mm), "");
            let key = format!("{}/hub/bevel_deg", ed.a.id);
            whole(ui, &key, |ui| {
                ui.label("taper");
                if let Some(Some(x)) = p.num_field(ui, &key, Some(h.bevel_deg), "deg", 40.0) {
                    ed.set(&["hub", "bevel_deg"], Some(json!(x)));
                }
                ui.label("°");
            });
        });
    }
}

/// The dimensions of a flange of its own size.
pub(super) fn flange_size_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, f: &NozzleFlange) {
    let Some(d) = &f.dims else { return };
    row(ui, "Flange ring", "Thickness without the raised face", |ui| {
        len_to(p, ui, ed, "OD", &["flange", "dims", "od_mm"], Some(d.od_mm), "");
        len_to(p, ui, ed, "thick", &["flange", "dims", "thickness_mm"], Some(d.thickness_mm), "");
        len_to(p, ui, ed, "bore", &["flange", "dims", "bore_mm"], d.bore_mm, "auto");
    });
    row(ui, "Bolting", "The bolt circle, the holes and the studs that go in them", |ui| {
        len_to(p, ui, ed, "circle", &["flange", "dims", "bolt_circle_mm"], Some(d.bolt_circle_mm), "");
        let key = format!("{}/flange/dims/bolt_count", ed.a.id);
        whole(ui, &key, |ui| {
            if let Some(Some(n)) = p.num_field(ui, &key, Some(f64::from(d.bolt_count)), "", 36.0) {
                ed.set(&["flange", "dims", "bolt_count"], Some(json!(n.round().max(0.0) as u32)));
            }
            ui.label("holes");
        });
        len_to(p, ui, ed, "hole", &["flange", "dims", "bolt_hole_mm"], Some(d.bolt_hole_mm), "");
        len_to(p, ui, ed, "stud", &["flange", "dims", "bolt_dia_mm"], d.bolt_dia_mm, "auto");
    });
    row(ui, "Flange hub", "Behind the ring. Without one it is a plate ring", |ui| {
        len_to(p, ui, ed, "OD", &["flange", "dims", "hub_od_mm"], d.hub_od_mm, "none");
        len_to(p, ui, ed, "length", &["flange", "dims", "hub_len_mm"], d.hub_len_mm, "none");
    });
    row(ui, "Raised face", "", |ui| {
        len_to(p, ui, ed, "OD", &["flange", "dims", "rf_d_mm"], d.rf_d_mm, "none");
        len_to(p, ui, ed, "height", &["flange", "dims", "rf_h_mm"], d.rf_h_mm, "none");
    });
}

/// A material for each part the nozzle has; an empty one follows the nozzle's own material, else
/// the vessel's.
pub(super) fn material_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let AttachmentKind::Nozzle { materials, flange, pad, manway, blind_cover, .. } = &ed.a.kind else { return };
    let studding = flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Studding);
    let covered = manway.map_or(*blind_cover, |m| m.cover);
    let parts = [
        ("neck", "Neck", &materials.neck, NozzlePart::Neck, !studding),
        ("flange", if studding { "Outlet" } else { "Flange" }, &materials.flange, NozzlePart::Flange, flange.is_some()),
        ("pad", "Pad", &materials.pad, NozzlePart::Pad, pad.is_some()),
        ("cover", "Cover", &materials.cover, NozzlePart::Cover, covered || materials.cover.is_some()),
    ];
    let own = parts.iter().filter(|x| x.2.is_some()).count();
    let summary = match own {
        0 => "all as the nozzle".to_string(),
        n => format!("{n} of its own"),
    };
    let id = ed.a.id.clone();
    fold(ui, &id, "Materials", &summary, own > 0, |ui| {
        for (field, label, now, part, there) in parts {
            if !there {
                continue;
            }
            // What it is when nothing is typed.
            let mut plain = ed.a.clone();
            if let AttachmentKind::Nozzle { materials, .. } = &mut plain.kind {
                match part {
                    NozzlePart::Neck => materials.neck = None,
                    NozzlePart::Flange => materials.flange = None,
                    NozzlePart::Pad => materials.pad = None,
                    NozzlePart::Cover => materials.cover = None,
                }
            }
            let hint = plain.part_material(part).unwrap_or(&ed.doc.global.default_material).to_string();
            row(ui, label, "Empty: the nozzle's own material, or the vessel's", |ui| {
                let Some(v) = p.text_field(ui, &format!("{id}/materials/{field}"), now.as_deref().unwrap_or(""), &hint, 140.0) else { return };
                let v = v.trim();
                if v.is_empty() && now.is_none() {
                    return;
                }
                let mut next = serde_json::to_value(materials).unwrap_or_else(|_| json!({}));
                if let Some(o) = next.as_object_mut() {
                    if v.is_empty() {
                        o.remove(field)
                    } else {
                        o.insert(field.into(), json!(v))
                    };
                }
                let next = Some(next).filter(|v| v.as_object().is_some_and(|o| !o.is_empty()));
                ed.set(&["materials"], next);
            });
        }
    });
}
