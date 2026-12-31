// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The nozzle panel's rows for the shapes that are no straight round pipe: an elbow and a run
//! outside the vessel, with the opening the run leaves the skirt through, and an elliptical manway.

use serde_json::json;
use triya_vessel::bend::crossing;
use triya_vessel::model::{AttachmentKind, LongAxis, Orientation};
use triya_vessel::nozzle;

use super::VesselPanel;
use super::attach::Ed;
use super::edits;
use super::nozzle_panel::{Ctx, choose, len_to, row, small, tick};
use super::workspace::whole;

/// The ways an elbow outside can turn a nozzle pointing along `dir`.
fn turns(o: Orientation, dir: nozzle::V3) -> Vec<(&'static str, &'static str)> {
    let across = |v: nozzle::V3| nozzle::dot(v, dir).abs() < 1.0 - 1e-6;
    let mut out = Vec::new();
    if across([0.0, 0.0, 1.0]) {
        out.extend([("down", "Down"), ("up", "Up")]);
    }
    if across(nozzle::vessel_axis(o)) {
        out.extend([("clockwise", "Clockwise"), ("counterclockwise", "Counter-clockwise")]);
        if o == Orientation::Horizontal {
            out.extend([("toward_start", "To the left end"), ("toward_end", "To the right end")]);
        }
    }
    out.push(("azimuth", "To an angle"));
    out
}

/// The elbow outside and the run past it.
pub(super) fn elbow_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { outside_elbow, neck_type, manway, flange, .. } = &ed.a.kind else { return };
    // Only a pipe neck turns.
    let piped = matches!(neck_type, triya_vessel::model::NeckType::Pipe | triya_vessel::model::NeckType::Rolled | triya_vessel::model::NeckType::Hub)
        && manway.is_none()
        && !flange.as_ref().is_some_and(|f| matches!(f.kind, triya_stdlib::FlangeKind::Lwn | triya_stdlib::FlangeKind::Studding));
    if outside_elbow.is_none() && !piped {
        return;
    }
    let dir = cx.geom.as_ref().map(|g| g.frame.dir);
    row(ui, "Elbow outside", "The nozzle turns outside the vessel, and its flange or weld end is at the end of a straight run", |ui| {
        if let Some(on) = tick(ui, "elbow", outside_elbow.is_some(), "Elbow and run", "") {
            ed.actions.push(edits::outside_elbow(ed.doc, &cx.r, &cx.tables, &ed.a.id, on));
        }
        let Some(e) = outside_elbow else { return };
        let current = serde_json::to_value(e.turn).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        let options = turns(ed.doc.global.orientation, dir.unwrap_or([0.6, 0.0, 0.8]));
        if let Some(t) = choose(ui, "triya_elbow_turn", 128.0, &current, &options) {
            ed.set(&["outside_elbow", "turn"], Some(json!(t)));
        }
        if e.turn == triya_vessel::model::BendTurn::Azimuth {
            degrees(p, ui, ed, "azimuth_deg", e.azimuth_deg, "° on the vessel");
        }
    });
    let Some(e) = outside_elbow else { return };
    row(ui, "Elbow", "How far it turns, and its centreline radius: long is 1.5 times the size, short is once (ASME B16.9)", |ui| {
        degrees(p, ui, ed, "angle_deg", e.angle_deg, "°");
        let kind = if e.radius_mm.is_some() {
            "own"
        } else if e.short_radius {
            "short"
        } else {
            "long"
        };
        if let Some(k) = choose(ui, "triya_elbow_radius", 104.0, kind, &[("long", "Long radius"), ("short", "Short radius"), ("own", "Own radius")]) {
            let r = cx.geom.as_ref().and_then(|g| g.bend.as_ref()).map_or(100.0, |b| b.radius);
            cx.change(ed, |m| {
                let Some(e) = m.get_mut("outside_elbow").and_then(serde_json::Value::as_object_mut) else { return };
                e.remove("radius_mm");
                e.remove("short_radius");
                match k.as_str() {
                    "short" => {
                        e.insert("short_radius".into(), json!(true));
                    }
                    "own" => {
                        e.insert("radius_mm".into(), json!(r));
                    }
                    _ => {}
                }
            });
        }
        if e.radius_mm.is_some() {
            len_to(p, ui, ed, "R", &["outside_elbow", "radius_mm"], e.radius_mm, "");
        }
    });
    row(ui, "Run", "From where the two centrelines meet to the flange face or the weld end", |ui| {
        len_to(p, ui, ed, "", &["outside_elbow", "run_mm"], Some(e.run_mm), "");
    });
    // Where it leaves through the skirt.
    let through = cx.geom.as_ref().and_then(|g| crossing(ed.doc, &cx.r, g));
    let has = edits::has_skirt_opening(ed.doc, &ed.a.id);
    if through.is_none() && !has {
        return;
    }
    row(ui, "Skirt", "A sleeved opening where the run crosses the skirt. It follows the run", |ui| {
        if let Some(c) = &through {
            if let Some(on) = tick(ui, "skirt_opening", has, "Opening for the run", "") {
                ed.actions.push(edits::skirt_opening(ed.doc, c, on));
            }
        } else if small(ui, "Remove its opening", "The run no longer crosses the skirt", "skirt_opening") {
            let gone = triya_vessel::bend::Crossing {
                nozzle: ed.a.id.clone(),
                skirt: String::new(),
                base: 0.0,
                z: 0.0,
                dir: [0.0; 3],
                offset: 0.0,
                od: 0.0,
            };
            ed.actions.push(edits::skirt_opening(ed.doc, &gone, false));
        }
    });
}

/// One of the elbow's angles.
fn degrees(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, field: &str, now: f64, unit: &str) {
    let key = format!("{}/outside_elbow/{field}", ed.a.id);
    whole(ui, &key, |ui| {
        if let Some(Some(x)) = p.num_field(ui, &key, Some(now), "deg", 44.0) {
            ed.set(&["outside_elbow", field], Some(json!(x)));
        }
        ui.label(unit);
    });
}

/// An elliptical manway's size, wall and cover.
pub(super) fn oval_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { oval: Some(o), neck_thk_mm, manway, .. } = &ed.a.kind else { return };
    // A size sets the inside projection its cover needs too.
    let mut sized = |p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, name: &str, field: &str, now: f64| {
        let key = format!("{}/oval/{field}", ed.a.id);
        whole(ui, &key, |ui| {
            ui.label(name);
            if let Some(Some(mm)) = p.len_field(ui, &key, Some(now), "", 56.0) {
                cx.change(ed, |m| {
                    if let Some(o) = m.get_mut("oval") {
                        o[field] = json!(mm);
                    }
                });
            }
        });
    };
    row(ui, "Opening", "Clear, inside the neck", |ui| {
        sized(p, ui, ed, "long", "long_mm", o.long_mm);
        sized(p, ui, ed, "short", "short_mm", o.short_mm);
    });
    row(ui, "Long side", "", |ui| {
        let along = o.long_axis == LongAxis::Along;
        let options = if cx.geom.as_ref().is_some_and(|_| ed.a.frame.on_head()) {
            [("around", "Around the head"), ("along", "Toward the centre")]
        } else {
            [("around", "Around the shell"), ("along", "Along the vessel")]
        };
        if let Some(k) = choose(ui, "triya_oval_axis", 130.0, if along { "along" } else { "around" }, &options) {
            cx.change(ed, |m| {
                if let Some(o) = m.get_mut("oval") {
                    o["long_axis"] = json!(k);
                }
            });
        }
    });
    row(ui, "Neck", "Rolled from plate", |ui| {
        len_to(p, ui, ed, "wall", &["neck_thk_mm"], *neck_thk_mm, "");
    });
    row(ui, "Cover", "Inside, held by two yokes and studs. Its seat is the neck's inner end, which must stand clear of the wall", |ui| {
        let covered = manway.is_some_and(|m| m.cover);
        if let Some(on) = tick(ui, "oval_cover", covered, "Cover inside", "") {
            cx.change(ed, |m| {
                m.insert("manway".into(), json!({"cover": on}));
            });
        }
        if covered {
            let thk = p.units.show(triya_vessel::oval::COVER_THK_MM);
            len_to(p, ui, ed, "thick", &["oval", "cover_thk_mm"], o.cover_thk_mm, &thk);
        }
    });
}
