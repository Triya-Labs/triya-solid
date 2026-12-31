// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A nozzle's rows in the attachment panel: its type (a neck of pipe, rolled plate or pipe with a
//! hub, a long weld neck, a heavy barrel, a studding outlet, a coupling, a weldolet), pipe, flange or bevelled weld end, projections, pads, cover,
//! gasket and studs, and what it has inside the vessel. Every field of the document has a control
//! here; what is seldom used folds away. A row's controls wrap, so they stay in the inspector at
//! its narrow width too. Every edit is one [`edits`] action.

use egui::{Layout, RichText, vec2};
use serde_json::{Map, Value, json};
use solidcraft_theme::Tokens;
use triya_stdlib::{FlangeKind, TableSet};
use triya_vessel::eval::Resolved;
use triya_vessel::model::{
    AttachmentKind, Fitting, FlangeStandard, Frame, HolePosition, Lean, MAX_PADS, Manway, NeckType, NozzleAttach, NozzleFlange, Pad, VesselDoc,
};
use triya_vessel::nozzle::{self, NozzleGeom, TELL_TALE_MM};

use super::VesselPanel;
use super::attach::{Ed, pick, text};
use super::edits::{self, fmt_num};
use super::workspace::{publish, whole};
use super::{nozzle_parts, nozzle_shapes};

const LABEL_W: f32 = 84.0;
const FIELD_W: f32 = 56.0;
/// A field with no name before it: it has the room for a decimal.
const LONE_FIELD_W: f32 = 72.0;
/// A drop-down that shares its line with others.
const NARROW: f32 = 74.0;
/// A row's height: the tallest control's, so that every one is centred on the same line.
const ROW_H: f32 = 24.0;

/// One row: `label` in the first column (it wraps), the controls beside it, wrapping within what
/// is left of the panel's width.
pub(super) fn row(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.allocate_ui_with_layout(vec2(LABEL_W, 0.0), Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(LABEL_W);
            ui.add_space(4.0);
            let r = ui.add(egui::Label::new(label).wrap());
            if !tip.is_empty() {
                r.on_hover_text(tip);
            }
        });
        let w = ui.available_width();
        ui.vertical(|ui| {
            ui.set_max_width(w);
            ui.spacing_mut().interact_size.y = ROW_H;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
                add(ui);
            });
        });
    });
}

/// A drop-down that wraps to the next line whole.
pub(super) fn choose(ui: &mut egui::Ui, salt: &str, width: f32, current: &str, options: &[(&str, &str)]) -> Option<String> {
    let mut out = None;
    whole(ui, salt, |ui| {
        ui.spacing_mut().combo_width = width;
        out = pick(ui, salt, current, options);
    });
    out
}

/// A tick box that wraps whole; the new state when it was clicked.
pub(super) fn tick(ui: &mut egui::Ui, handle: &str, on: bool, label: &str, tip: &str) -> Option<bool> {
    let mut x = on;
    let mut out = None;
    whole(ui, handle, |ui| {
        let r = ui.checkbox(&mut x, label);
        publish(&format!("nozzle:{handle}"), r.rect);
        if r.changed() {
            out = Some(x);
        }
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
    });
    out
}

/// A length field with its name before it, wrapping whole.
fn len(p: &mut VesselPanel, ui: &mut egui::Ui, id: &str, name: &str, field: &[&str], mm: Option<f64>, hint: &str) -> Option<Option<f64>> {
    let key = format!("{id}/{}", field.join("/"));
    let mut out = None;
    whole(ui, &key, |ui| {
        if !name.is_empty() {
            ui.label(name);
        }
        out = p.len_field(ui, &key, mm, hint, if name.is_empty() { LONE_FIELD_W } else { FIELD_W });
    });
    out
}

/// A [`len`] whose value goes to (or, emptied, leaves) `field` of the attachment.
pub(super) fn len_to(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, name: &str, field: &[&str], mm: Option<f64>, hint: &str) {
    if let Some(v) = len(p, ui, &ed.a.id, name, field, mm, hint) {
        // (a field that always has a value keeps it when emptied)
        if v.is_some() || (mm.is_some() && !hint.is_empty()) {
            ed.set(field, v.map(|x| json!(x)));
        }
    }
}

/// A serde name as the document writes it.
fn code(x: serde_json::Result<Value>) -> String {
    x.ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn dim(ui: &mut egui::Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(Tokens::get().text_dim).size(11.0));
}

/// A part of the panel that folds away; open from the start when there is something in it.
pub(super) fn fold(ui: &mut egui::Ui, id: &str, name: &str, summary: &str, open: bool, add: impl FnOnce(&mut egui::Ui)) {
    let title = if summary.is_empty() { name.to_string() } else { format!("{name}: {summary}") };
    let r = egui::CollapsingHeader::new(title).id_salt(("triya_nozzle_fold", id, name)).default_open(open).show_unindented(ui, add);
    publish(&format!("nozzle:fold:{name}"), r.header_response.rect);
}

/// What the edits of several fields at once need.
pub(super) struct Ctx {
    pub r: Resolved,
    pub tables: std::rc::Rc<TableSet>,
    pub geom: Option<NozzleGeom>,
}

impl Ctx {
    pub fn change(&self, ed: &mut Ed<'_>, f: impl FnOnce(&mut Map<String, Value>)) {
        ed.actions.push(edits::nozzle_change(ed.doc, &self.r, &self.tables, &ed.a.id, f));
    }
}

/// The nozzle types of the panel; `forged` only where the document has it.
const TYPES: [(&str, &str); 9] = [
    ("pipe", "Pipe neck"),
    ("rolled", "Rolled plate neck"),
    ("hub", "Pipe with a hub"),
    ("lwn", "Long weld neck"),
    ("heavy_barrel", "Heavy barrel"),
    ("studding", "Studding outlet"),
    ("coupling", "Coupling"),
    ("weldolet", "Weldolet"),
    ("oval", "Elliptical manway"),
];

pub(super) fn nozzle(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let AttachmentKind::Nozzle { flange, fitting, service, oval, .. } = &ed.a.kind else { return };
    let (Some(r), Some(tables)) = (p.resolved().cloned(), p.tables.clone()) else {
        dim(ui, "The vessel does not resolve: see its checks.");
        return;
    };
    let geom = match nozzle::resolve(ed.doc, &r, ed.a, &tables) {
        Ok(g) => Some(g),
        Err(e) => {
            // (which nozzle is plain here)
            let text = e.to_string();
            let own = text.split_once(&format!("`{}`: ", ed.a.id)).map_or(text.as_str(), |x| x.1);
            ui.label(RichText::new(own).color(Tokens::get().error));
            None
        }
    };
    let cx = Ctx { r, tables, geom };
    row(ui, "Type", "", |ui| {
        let current = edits::type_of(ed.a);
        if let Some(to) = choose(ui, "triya_nozzle_type", 120.0, &current, &TYPES) {
            ed.actions.push(edits::nozzle_type(ed.doc, &cx.r, &cx.tables, &ed.a.id, &to));
        }
    });
    match fitting {
        Some(f) => fitting_rows(p, ui, ed, &cx, f),
        None if oval.is_some() => {
            nozzle_shapes::oval_rows(p, ui, ed, &cx);
            projection_rows(p, ui, ed);
        }
        None => {
            neck_rows(p, ui, ed, &cx);
            match flange {
                Some(f) => flange_rows(p, ui, ed, &cx, f),
                None => weld_end_rows(p, ui, ed),
            }
            projection_rows(p, ui, ed);
            nozzle_shapes::elbow_rows(p, ui, ed, &cx);
        }
    }
    attach_row(ui, ed, &cx);
    row(ui, "Service", "What it is for, in the nozzle schedule", |ui| {
        text(p, ui, ed, &["service"], service.as_deref(), 140.0);
    });
    nozzle_parts::material_rows(p, ui, ed);
    pad_rows(p, ui, ed, &cx);
    if flange.is_some() {
        cover_rows(p, ui, ed, &cx);
    }
    // (nothing goes in through an elliptical manway's cover, or past another nozzle's bore)
    if oval.is_none() && ed.doc.parent_nozzle(ed.a).is_none() {
        inside_rows(p, ui, ed, &cx);
    }
    level_rows(p, ui, ed, &cx);
}

/// The size picker, over the sizes `has` keeps (and the current one).
fn size_pick(p: &VesselPanel, ui: &mut egui::Ui, nps: &str, has: impl Fn(&str) -> bool) -> Option<String> {
    let sizes: Vec<(String, String)> =
        p.pipe_sizes.iter().filter(|(n, _)| n == nps || has(n)).map(|(n, _)| (n.clone(), format!("NPS {n}"))).collect();
    let opts: Vec<(&str, &str)> = sizes.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    choose(ui, "triya_nozzle_nps", NARROW, nps, &opts)
}

/// A coupling's or weldolet's rows: its size and rating; its length is its table's.
fn fitting_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx, f: &Fitting) {
    let AttachmentKind::Nozzle { nps, .. } = &ed.a.kind else { return };
    let now = serde_json::to_value(f).unwrap_or_default();
    let has = |f: &Value, n: &str| edits::fitting_in_tables(&cx.tables, f, n);
    // Another rating: the size moves to the nearest one that is made in it.
    let refit = |ed: &mut Ed<'_>, field: &str, v: Value| {
        let mut next = now.clone();
        next[field] = v;
        let Some(n) = edits::nearest_size(&edits::sizes(&cx.tables), nps, |n| has(&next, n)) else { return };
        cx.change(ed, |m| {
            if !has(&next, nps) {
                m.insert("nps".into(), json!(n));
            }
            m.insert("fitting".into(), next);
        });
    };
    row(ui, "Size", "", |ui| {
        if let Some(n) = size_pick(p, ui, nps, |n| has(&now, n)) {
            cx.change(ed, |m| {
                m.insert("nps".into(), json!(n));
            });
        }
        match f {
            Fitting::Coupling { class, full } => {
                if let Some(c) = choose(ui, "triya_coupling_class", NARROW, &class.to_string(), &[("3000", "Cl 3000"), ("6000", "Cl 6000")]) {
                    refit(ed, "class", json!(c.parse::<u32>().unwrap_or(3000)));
                }
                let current = if *full { "full" } else { "half" };
                if let Some(x) = choose(ui, "triya_coupling_full", NARROW, current, &[("half", "Half"), ("full", "Full")]) {
                    refit(ed, "full", json!(x == "full"));
                }
            }
            Fitting::Outlet { weight } => {
                if let Some(w) = choose(ui, "triya_outlet_weight", NARROW, weight, &[("STD", "STD"), ("XS", "XS")]) {
                    refit(ed, "weight", json!(w));
                }
            }
        }
    });
    if let Some(g) = &cx.geom {
        row(ui, "Its body", "From the fitting's table", |ui| {
            let (u, len) = (p.units, g.s_face - g.frame.s_outer);
            ui.label(format!("OD {} · bore {} · {} outside", u.show(g.neck_od), u.show(g.neck_id()), u.show(len)));
        });
    }
}

fn neck_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { nps, schedule, neck_thk_mm, neck_type, neck_od_mm, bore_mm, flange, .. } = &ed.a.kind else { return };
    // A rolled neck has its own diameter and wall: the size is what its flange goes by.
    let rolled = *neck_type == NeckType::Rolled;
    row(ui, if rolled { "Nominal size" } else { "Pipe" }, if rolled { "The size its flange goes by" } else { "" }, |ui| {
        if let Some(n) = size_pick(p, ui, nps, |_| true) {
            if flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Studding) {
                cx.change(ed, |m| {
                    m.insert("nps".into(), json!(n));
                });
            } else {
                ed.actions.push(edits::nozzle_size(ed.doc, &ed.a.id, &n));
            }
        }
        if rolled {
            return;
        }
        let schedules: Vec<String> = p.pipe_sizes.iter().find(|(n, _)| n == nps).map(|(_, s)| s.clone()).unwrap_or_default();
        let opts: Vec<(&str, &str)> = schedules.iter().map(|s| (s.as_str(), s.as_str())).collect();
        if let Some(s) = choose(ui, "triya_nozzle_sched", NARROW, schedule.as_deref().unwrap_or(""), &opts) {
            ed.set(&["schedule"], Some(json!(s)));
        }
        len_to(p, ui, ed, "or wall", &["neck_thk_mm"], *neck_thk_mm, "sch");
    });
    nozzle_parts::neck_rows(p, ui, ed);
    let forged = matches!(neck_type, NeckType::Lwn | NeckType::HeavyBarrel) || flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Lwn);
    if forged {
        row(ui, "Neck", "The forged neck's outside diameter and bore. Empty: the flange's hub, and the pipe's bore", |ui| {
            let (od, bore) = cx.geom.as_ref().map(|g| (p.units.show(g.neck_od), p.units.show(g.neck_id()))).unwrap_or_default();
            // (a heavy barrel's outside diameter is its own: there is no table to fall back on)
            let hint = if *neck_type == NeckType::HeavyBarrel { "" } else { od.as_str() };
            len_to(p, ui, ed, "OD", &["neck_od_mm"], *neck_od_mm, hint);
            len_to(p, ui, ed, "bore", &["bore_mm"], *bore_mm, &bore);
        });
    }
}

/// Every class the flange tables have, smallest first, with its label.
pub(super) const CLASSES: [(u32, &str); 7] =
    [(150, "Cl 150"), (300, "Cl 300"), (400, "Cl 400"), (600, "Cl 600"), (900, "Cl 900"), (1500, "Cl 1500"), (2500, "Cl 2500")];

const FLANGE_TYPES: [(&str, &str, FlangeKind); 8] = [
    ("wn", "WN", FlangeKind::Wn),
    ("so", "SO", FlangeKind::So),
    ("th", "Threaded", FlangeKind::Th),
    ("lwn", "LWN", FlangeKind::Lwn),
    ("blind", "Blind", FlangeKind::Blind),
    ("studding", "Studding", FlangeKind::Studding),
    ("lj", "LJ", FlangeKind::Lj),
    ("sw", "SW", FlangeKind::Sw),
];

fn flange_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx, f: &NozzleFlange) {
    let AttachmentKind::Nozzle { nps, .. } = &ed.a.kind else { return };
    row(ui, "Flange", "Only what the tables have for this size", |ui| {
        let std = code(serde_json::to_value(f.standard));
        let has = |std: &str, class: u32, kind: FlangeKind| edits::flange_in_tables(&cx.tables, std, nps, class, kind);
        let made = |s: &str| nozzle_parts::ratings(s).iter().any(|(c, _)| has(s, *c, FlangeKind::Wn));
        let standards: Vec<_> = nozzle_parts::STANDARDS.into_iter().filter(|(s, _)| *s == std || *s == "custom" || made(s)).collect();
        if let Some(s) = choose(ui, "triya_flange_std", NARROW, &std, &standards) {
            ed.actions.push(nozzle_parts::set_standard(ed.doc, &cx.r, &cx.tables, &ed.a.id, &s));
        }
        let classes: Vec<(String, &str)> =
            nozzle_parts::ratings(&std).iter().filter(|(c, _)| *c == f.class || has(&std, *c, f.kind)).map(|(c, l)| (c.to_string(), *l)).collect();
        let classes: Vec<(&str, &str)> = classes.iter().map(|(c, l)| (c.as_str(), *l)).collect();
        if f.standard != FlangeStandard::Custom
            && let Some(c) = choose(ui, "triya_flange_class", NARROW, &f.class.to_string(), &classes)
            && let Ok(c) = c.parse::<u32>()
        {
            cx.change(ed, |m| {
                if let Some(f) = m.get_mut("flange") {
                    f["class"] = json!(c);
                }
            });
        }
        let kinds: Vec<(&str, &str)> =
            FLANGE_TYPES.iter().filter(|(_, _, k)| *k == f.kind || has(&std, f.class, *k)).map(|(k, l, _)| (*k, *l)).collect();
        if let Some(k) = choose(ui, "triya_flange_type", NARROW, &code(serde_json::to_value(f.kind)), &kinds) {
            ed.actions.push(nozzle_parts::set_kind(ed.doc, &cx.r, &cx.tables, &ed.a.id, &k));
        }
        if let Some(x) =
            choose(ui, "triya_flange_facing", NARROW, &code(serde_json::to_value(f.facing)), &[("rf", "RF"), ("ff", "FF"), ("rtj", "RTJ")])
        {
            ed.set(&["flange", "facing"], Some(json!(x)));
        }
        // (a studding outlet has no pipe to leave)
        if f.kind != FlangeKind::Studding && small(ui, "Weld end", "No flange: the pipe ends bevelled, to weld the piping to", "weld_end") {
            ed.actions.push(edits::weld_end(ed.doc, &ed.a.id));
        }
    });
    nozzle_parts::flange_size_rows(p, ui, ed, f);
    row(ui, "Bolt holes", "Where the first hole is, from the centreline along the vessel (level, on a nozzle along the vessel's axis)", |ui| {
        let (current, deg) = match f.holes {
            HolePosition::Straddle => ("straddle", None),
            HolePosition::OnCentreline => ("on_centreline", None),
            HolePosition::Turned { deg } => ("turned", Some(deg)),
        };
        let options = [("straddle", "Straddle the centrelines"), ("on_centreline", "On the centrelines"), ("turned", "Turned by an angle")];
        if let Some(x) = choose(ui, "triya_flange_holes", 150.0, current, &options) {
            let mut v = json!({"at": x});
            if x == "turned" {
                // From where they are now, by a quarter of the pitch.
                v["deg"] = json!(cx.geom.as_ref().and_then(|g| g.flange).map_or(5.0, |g| round1(90.0 / f64::from(g.bolt_count.max(1)))));
            }
            ed.set(&["flange", "holes"], Some(v));
        }
        if let Some(d) = deg {
            let key = format!("{}/flange/holes/deg", ed.a.id);
            whole(ui, &key, |ui| {
                if let Some(Some(x)) = p.num_field(ui, &key, Some(d), "deg", 44.0) {
                    ed.set(&["flange", "holes", "deg"], Some(json!(x)));
                }
                ui.label("° from straddling").on_hover_text("Counter-clockwise, looking at the flange's face");
            });
        }
    });
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// A small button that wraps whole.
pub(super) fn small(ui: &mut egui::Ui, label: &str, tip: &str, handle: &str) -> bool {
    let r = ui.small_button(label).on_hover_text(tip);
    publish(&format!("nozzle:{handle}"), r.rect);
    r.clicked()
}

fn weld_end_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let AttachmentKind::Nozzle { nps, weld_prep, .. } = &ed.a.kind else { return };
    row(ui, "Flange", "", |ui| {
        ui.label("none: weld end");
        if small(ui, "Add flange", "A weld neck flange, class 150", "add_flange") {
            ed.actions.push(edits::add_flange(ed.doc, &ed.a.id, edits::default_flange(nps, 150)));
        }
    });
    row(
        ui,
        "Weld bevel",
        "The angle from the plane of the pipe's end, and the flat (land) left at the bore. A wall over 22 mm gets the compound bevel",
        |ui| {
            if let Some(on) = tick(ui, "bevel", weld_prep.is_some(), "Bevelled end", "") {
                ed.set(&["weld_prep"], on.then(edits::default_weld_prep));
            }
            if let Some(w) = weld_prep {
                let key = format!("{}/weld_prep/angle_deg", ed.a.id);
                whole(ui, &key, |ui| {
                    if let Some(Some(x)) = p.num_field(ui, &key, Some(w.angle_deg), "deg", 40.0) {
                        ed.set(&["weld_prep", "angle_deg"], Some(json!(x)));
                    }
                    ui.label("°");
                });
                len_to(p, ui, ed, "land", &["weld_prep", "land_mm"], Some(w.land_mm), "");
            }
        },
    );
}

fn projection_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let AttachmentKind::Nozzle { projection, inside_projection_mm, attach, .. } = &ed.a.kind else { return };
    let tip = "Along the nozzle to its flange face, or to the pipe's end on a weld end. With an elbow outside: to where the two centrelines meet.";
    row(ui, "Outside projection", tip, |ui| {
        let from = code(serde_json::to_value(projection.from));
        // What the frame measures `cl` from: a head has no centreline to start at.
        let (cl, od) = match ed.a.frame {
            Frame::ParallelToAxis { .. } => ("from the tangent line", "from the head's outside"),
            Frame::HeadRadialAtR { .. } => ("from the head's surface", "from the head's outside"),
            _ if ed.doc.parent_nozzle(ed.a).is_some() => ("from the pipe's centreline", "from the pipe's outside"),
            _ => ("from the vessel's centreline", "from the shell's outside"),
        };
        if let Some(f) = choose(ui, "triya_proj_from", 140.0, &from, &[("od", od), ("insulation", "from the insulation"), ("cl", cl)]) {
            // The face stays where it is: only the number changes.
            let mm = p.resolved().zip(p.tables.as_deref()).and_then(|(r, tb)| edits::projection_from(ed.doc, r, tb, ed.a, &f));
            ed.set(&["projection"], Some(json!({"from": f, "mm": mm.unwrap_or(projection.mm)})));
        }
        len_to(p, ui, ed, "", &["projection", "mm"], Some(projection.mm), "");
    });
    row(ui, "Inside projection", "How far the pipe reaches into the vessel, from the inside of the wall. 0: cut flush with it.", |ui| {
        if *attach == NozzleAttach::SetOn {
            ui.label("a set-on pipe stops at the outside");
            return;
        }
        len_to(p, ui, ed, "", &["inside_projection_mm"], Some(*inside_projection_mm), "");
        if *inside_projection_mm == 0.0 {
            ui.label("flush with the inside");
        } else if small(ui, "Flush", "End the pipe flush with the inside of the wall", "flush") {
            ed.set(&["inside_projection_mm"], Some(json!(0.0)));
        }
    });
}

fn attach_row(ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { attach, .. } = &ed.a.kind else { return };
    row(ui, "Attach", "Set in: through the wall. Set on: standing on it", |ui| {
        if let Some(x) = choose(ui, "triya_nozzle_attach", NARROW, &code(serde_json::to_value(attach)), &[("set_in", "Set in"), ("set_on", "Set on")])
        {
            cx.change(ed, |m| {
                if x == "set_on" {
                    // Nothing of a set-on pipe is inside.
                    m.insert("inside_projection_mm".into(), json!(0.0));
                }
                m.insert("attach".into(), json!(x));
            });
        }
    });
}

/// One pad's fields: its outside diameter and its width beyond the neck (either sets the other)
/// and its thickness. `field`: where the pad is in the attachment.
fn pad_size(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, field: &[&str], pd: &Pad, neck_od: Option<f64>) {
    let at = |k: &'static str| [field, &[k]].concat();
    if let Some(d) = neck_od
        && let Some(Some(od)) = len(p, ui, &ed.a.id, "OD", &at("od"), Some(d + 2.0 * pd.width_mm), "")
    {
        match edits::pad_width(od, d) {
            Some(w) => ed.set(&at("width_mm"), Some(json!(w))),
            None => p.error = Some(format!("the pad's OD must be larger than the neck's {}", p.units.show(d))),
        }
    }
    len_to(p, ui, ed, "width", &at("width_mm"), Some(pd.width_mm), "");
    len_to(p, ui, ed, "thick", &at("thickness_mm"), Some(pd.thickness_mm), "");
}

fn pad_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { pad, extra_pads, .. } = &ed.a.kind else { return };
    let neck_od = cx.geom.as_ref().map(|g| g.neck_od);
    let summary = match pad {
        None => "none".to_string(),
        Some(pd) => {
            let od = neck_od.map_or(String::new(), |d| format!("OD {} × ", p.units.show(d + 2.0 * pd.width_mm)));
            let more = if extra_pads.is_empty() { String::new() } else { format!(" + {}", extra_pads.len()) };
            format!("{od}{}{more}", p.units.show(pd.thickness_mm))
        }
    };
    let id = ed.a.id.clone();
    fold(ui, &id, "Pad", &summary, pad.is_some(), |ui| {
        row(ui, "", "", |ui| {
            if let Some(on) = tick(ui, "pad", pad.is_some(), "Reinforcing pad", "") {
                cx.change(ed, |m| {
                    m.remove("extra_pads");
                    if on {
                        m.insert("pad".into(), edits::default_pad())
                    } else {
                        m.remove("pad")
                    };
                });
            }
        });
        let Some(pd) = pad else { return };
        row(ui, "Size", "The pad's outside diameter, or its width beyond the pipe: either sets the other", |ui| {
            pad_size(p, ui, ed, &["pad"], pd, neck_od);
        });
        row(ui, "Made as", "", |ui| {
            if let Some(on) =
                tick(ui, "pad_halves", pd.halves, "Two halves", "Split across the vessel's axis, to fit round a nozzle that is already in")
            {
                ed.set(&["pad", "halves"], on.then_some(json!(true)));
            }
            let tip = "The hole that shows a leak behind the pad: on the vessel's axis, one in each half";
            if let Some(on) = tick(ui, "pad_tell_tale", pd.tell_tale_mm.is_some(), "Tell-tale hole", tip) {
                ed.set(&["pad", "tell_tale_mm"], on.then_some(json!(TELL_TALE_MM)));
            }
            if pd.tell_tale_mm.is_some() {
                len_to(p, ui, ed, "dia", &["pad", "tell_tale_mm"], pd.tell_tale_mm, "");
            }
        });
        for (k, e) in extra_pads.iter().enumerate() {
            let k_ = k.to_string();
            row(ui, &format!("Pad {}", k + 2), "On the pad under it, and no wider", |ui| {
                pad_size(p, ui, ed, &["extra_pads", &k_], e, neck_od);
                if small(ui, "Remove", "Take this pad off", &format!("pad_remove:{}", k + 2)) {
                    cx.change(ed, |m| {
                        if let Some(Value::Array(pads)) = m.get_mut("extra_pads")
                            && k < pads.len()
                        {
                            pads.remove(k);
                        }
                    });
                }
            });
        }
        if extra_pads.len() < MAX_PADS {
            row(ui, "", "", |ui| {
                if small(ui, "Add a pad on top", "Another pad on this one, narrower", "pad_add") {
                    let below = extra_pads.last().unwrap_or(pd);
                    let next = json!({"width_mm": (below.width_mm * 0.7).round().max(1.0).min(below.width_mm), "thickness_mm": below.thickness_mm});
                    cx.change(ed, |m| match m.get_mut("extra_pads") {
                        Some(Value::Array(pads)) => pads.push(next),
                        _ => {
                            m.insert("extra_pads".into(), json!([next]));
                        }
                    });
                }
            });
        }
    });
}

fn cover_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { flange: Some(f), manway, gasket, bolting, blind_cover, .. } = &ed.a.kind else { return };
    let covered = manway.is_some_and(|m| m.cover) || (*blind_cover && manway.is_none());
    let mut parts: Vec<&str> = Vec::new();
    match manway {
        Some(m) => parts.push(match m.kind {
            triya_vessel::model::ManwayKind::Manway => "manway",
            triya_vessel::model::ManwayKind::Handhole => "handhole",
            triya_vessel::model::ManwayKind::Inspection => "inspection opening",
        }),
        None if *blind_cover => parts.push("blind cover"),
        None => {}
    }
    // (a cover says enough: its gasket and studs would run past a narrow panel)
    if parts.is_empty() {
        parts.extend(gasket.map(|_| "gasket"));
        parts.extend(bolting.map(|_| "studs"));
    }
    let summary = if parts.is_empty() { "none".to_string() } else { parts.join(", ") };
    let id = ed.a.id.clone();
    fold(ui, &id, "Cover, gasket and studs", &summary, !parts.is_empty(), |ui| {
        row(ui, "Cover", "", |ui| {
            if manway.is_none()
                && f.kind != FlangeKind::Blind
                && let Some(on) = tick(ui, "blind_cover", *blind_cover, "Blind cover", "A blind flange with its gasket and studs")
            {
                ed.set(&["blind_cover"], on.then_some(json!(true)));
            }
            if let Some(on) = tick(ui, "manway", manway.is_some(), "Manway", "A manway, handhole or inspection opening") {
                cx.change(ed, |m| {
                    m.remove("blind_cover");
                    if on {
                        m.insert("manway".into(), json!({"davit": false}))
                    } else {
                        m.remove("manway")
                    };
                });
            }
        });
        if let Some(m) = manway {
            manway_row(ui, ed, m);
        }
        row(ui, "Gasket", "", |ui| {
            // With a cover the gasket comes by itself.
            let none = if covered { "With the cover" } else { "None" };
            let mut kinds = vec![("", none), ("spiral_wound", "Spiral wound"), ("flat", "Flat"), ("ring_joint", "Ring joint")];
            if f.facing != triya_vessel::model::Facing::Rtj {
                kinds.pop();
            }
            let current = gasket.map(|g| code(serde_json::to_value(g.kind))).unwrap_or_default();
            if let Some(k) = choose(ui, "triya_gasket_kind", 110.0, &current, &kinds) {
                ed.set(&["gasket"], (!k.is_empty()).then(|| json!({"kind": k})));
            }
            if let Some(g) = gasket
                && g.kind != triya_vessel::model::GasketKind::RingJoint
            {
                len_to(p, ui, ed, "ID", &["gasket", "id_mm"], g.id_mm, "auto");
                len_to(p, ui, ed, "OD", &["gasket", "od_mm"], g.od_mm, "auto");
                len_to(p, ui, ed, "thick", &["gasket", "thickness_mm"], g.thickness_mm, "auto");
            }
        });
        row(ui, "Studs", "", |ui| {
            let by_cover = bolting.is_none() && *blind_cover;
            if let Some(on) = tick(ui, "studs", bolting.is_some() || by_cover, "Studs", "Through every hole, to the cover or a mating flange") {
                // (the blind cover's own studs become ones that can be changed)
                ed.set(&["bolting"], (on || by_cover).then(|| json!({"nuts": true})));
            }
            if let Some(b) = bolting {
                let auto = cx.geom.as_ref().and_then(|g| g.flange).map(|f| p.units.show(f.bolt_d)).unwrap_or_else(|| "auto".into());
                len_to(p, ui, ed, "dia", &["bolting", "stud_dia_mm"], b.stud_dia_mm, &auto);
                if let Some(on) = tick(ui, "nuts", b.nuts, "Nuts", "") {
                    ed.set(&["bolting", "nuts"], Some(json!(on)));
                }
            } else if by_cover {
                dim(ui, "with the cover");
            }
        });
    });
}

fn manway_row(ui: &mut egui::Ui, ed: &mut Ed<'_>, m: &Manway) {
    row(ui, "Opening", "", |ui| {
        let kinds = [("manway", "Manway"), ("handhole", "Handhole"), ("inspection", "Inspection")];
        if let Some(k) = choose(ui, "triya_manway_kind", 90.0, &code(serde_json::to_value(m.kind)), &kinds) {
            ed.set(&["manway", "kind"], Some(json!(k)));
        }
        if let Some(on) = tick(ui, "manway_cover", m.cover, "cover", "A blind cover on the flange") {
            ed.set(&["manway", "cover"], Some(json!(on)));
        }
        if let Some(on) = tick(ui, "manway_davit", m.davit, "davit", "A davit that carries the cover") {
            ed.set(&["manway"], Some(json!({"kind": m.kind, "cover": m.cover, "davit": on, "hinge": m.hinge && !on})));
        }
        if let Some(on) = tick(ui, "manway_hinge", m.hinge, "hinge", "A hinge on the flange that carries the cover") {
            ed.set(&["manway"], Some(json!({"kind": m.kind, "cover": m.cover, "davit": m.davit && !on, "hinge": on})));
        }
    });
}

/// The turns an elbow can make on a nozzle along `dir`: across it, not along it.
fn turns(doc: &VesselDoc, dir: nozzle::V3) -> Vec<(&'static str, &'static str)> {
    let ax = nozzle::vessel_axis(doc.global.orientation);
    let along = |v: nozzle::V3| nozzle::dot(v, dir).abs() > 1.0 - 1e-6;
    let mut out = vec![("", "No elbow")];
    if !along([0.0, 0.0, 1.0]) {
        out.extend([("down", "Elbow down"), ("up", "Elbow up")]);
    }
    if !along(ax) {
        out.extend([("clockwise", "Elbow clockwise"), ("counterclockwise", "Elbow counter-cw")]);
    }
    out
}

fn inside_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let AttachmentKind::Nozzle { internal, vortex_breaker, neck_type, fitting, oval, .. } = &ed.a.kind else { return };
    let mut parts: Vec<&str> = Vec::new();
    if let Some(i) = internal {
        parts.push(if i.perforations.is_some() { "sparger" } else { "internal pipe" });
    }
    if vortex_breaker.is_some() {
        parts.push("vortex breaker");
    }
    let summary = if parts.is_empty() { "nothing".to_string() } else { parts.join(", ") };
    let id = ed.a.id.clone();
    let neck_od = cx.geom.as_ref().map_or(100.0, |g| g.neck_od);
    fold(ui, &id, "Inside the vessel", &summary, !parts.is_empty(), |ui| {
        // Only a pipe neck carries on inside.
        if internal.is_some() || (fitting.is_none() && oval.is_none() && matches!(neck_type, NeckType::Pipe | NeckType::Rolled | NeckType::Hub)) {
            row(ui, "Internal pipe", "The nozzle's pipe carried on inside the vessel", |ui| {
                if let Some(on) = tick(ui, "internal", internal.is_some(), "Pipe inside", "") {
                    ed.set(&["internal"], on.then(|| json!({"length_mm": (2.0 * neck_od).round()})));
                }
                if let Some(i) = internal {
                    len_to(p, ui, ed, "length", &["internal", "length_mm"], Some(i.length_mm), "");
                }
            });
        }
        if let Some(i) = internal {
            row(ui, "Elbow", "", |ui| {
                let options = turns(ed.doc, cx.geom.as_ref().map_or([1.0, 0.0, 0.0], |g| g.frame.dir));
                let current = i.elbow.map(|e| code(serde_json::to_value(e.turn))).unwrap_or_default();
                if let Some(t) = choose(ui, "triya_internal_elbow", 130.0, &current, &options) {
                    let leg = i.elbow.map_or((2.0 * neck_od).round(), |e| e.leg_mm);
                    let short = i.elbow.is_some_and(|e| e.short_radius);
                    ed.set(&["internal", "elbow"], (!t.is_empty()).then(|| json!({"turn": t, "leg_mm": leg, "short_radius": short})));
                }
                if let Some(e) = i.elbow {
                    len_to(p, ui, ed, "leg", &["internal", "elbow", "leg_mm"], Some(e.leg_mm), "");
                    if let Some(on) = tick(ui, "internal_short", e.short_radius, "Short radius", "1 D instead of 1.5 D") {
                        ed.set(&["internal", "elbow", "short_radius"], Some(json!(on)));
                    }
                }
            });
            row(ui, "Sparger", "Holes along the last straight run", |ui| {
                if let Some(on) = tick(ui, "internal_holes", i.perforations.is_some(), "Holes", "") {
                    ed.set(&["internal", "perforations"], on.then(|| json!({"count": 6, "dia_mm": (neck_od / 8.0).round().max(3.0)})));
                }
                if let Some(h) = i.perforations {
                    let key = format!("{}/internal/perforations/count", ed.a.id);
                    whole(ui, &key, |ui| {
                        if let Some(Some(n)) = p.num_field(ui, &key, Some(f64::from(h.count)), "", 36.0) {
                            let n = n.round().clamp(1.0, f64::from(triya_vessel::detail::MAX_PERFORATIONS)) as u32;
                            ed.set(&["internal", "perforations", "count"], Some(json!(n)));
                        }
                        ui.label("×");
                    });
                    len_to(p, ui, ed, "dia", &["internal", "perforations", "dia_mm"], Some(h.dia_mm), "");
                }
                if let Some(on) = tick(ui, "internal_capped", i.capped, "Capped end", "") {
                    ed.set(&["internal", "capped"], Some(json!(on)));
                }
            });
        }
        row(ui, "Vortex breaker", "Over an outlet, inside the vessel", |ui| {
            let current = vortex_breaker.map(|v| code(serde_json::to_value(v.style))).unwrap_or_default();
            if let Some(k) = choose(ui, "triya_vortex", 110.0, &current, &[("", "None"), ("cross", "Crossed plates"), ("plate", "Flat plate")]) {
                match (k.is_empty(), vortex_breaker) {
                    (true, _) => ed.set(&["vortex_breaker"], None),
                    (false, Some(_)) => ed.set(&["vortex_breaker", "style"], Some(json!(k))),
                    (false, None) => ed.set(&["vortex_breaker"], Some(json!({"style": k}))),
                }
            }
            if let Some(v) = vortex_breaker {
                let (w, h) = (p.units.show(2.0 * neck_od), p.units.show(0.5 * neck_od));
                len_to(p, ui, ed, "width", &["vortex_breaker", "width_mm"], v.width_mm, &w);
                len_to(p, ui, ed, "height", &["vortex_breaker", "height_mm"], v.height_mm, &h);
                let six = p.units.show(6.0);
                len_to(p, ui, ed, "thick", &["vortex_breaker", "thk_mm"], v.thk_mm, &six);
            }
        });
    });
}

/// Level the flange faces of the nozzles along the vessel's axis on this one's head.
fn level_rows(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>, cx: &Ctx) {
    let group = edits::level_group(ed.doc, ed.a);
    let Some(own) = cx.geom.as_ref().map(|g| round1(edits::face_level(ed.doc, g))).filter(|_| group.len() > 1) else { return };
    let id = ed.a.id.clone();
    fold(ui, &id, "Level flange faces", &format!("{} nozzles on {}", group.len(), ed.a.host), false, |ui| {
        let key = egui::Id::unique(("triya_level_off", &ed.a.host));
        let mut off: Vec<String> = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        row(ui, "Nozzles", "Their faces, from the datum", |ui| {
            for b in &group {
                let z = nozzle::resolve(ed.doc, &cx.r, b, &cx.tables).ok().map(|g| p.units.show(round1(edits::face_level(ed.doc, &g))));
                let label = format!("{} at {}", b.mark.as_deref().unwrap_or(&b.id), z.as_deref().unwrap_or("?"));
                if let Some(on) = tick(ui, &format!("level:{}", b.id), !off.contains(&b.id), &label, "") {
                    if on { off.retain(|x| *x != b.id) } else { off.push(b.id.clone()) }
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(key, off.clone()));
        row(ui, "Level", "From the datum, along the vessel's axis. It starts at this nozzle's face", |ui| {
            let typed = egui::Id::unique(("triya_level_at", &ed.a.id));
            let mut level = ui.data(|d| d.get_temp::<f64>(typed)).unwrap_or(own);
            if let Some(v) = len(p, ui, &ed.a.id, "", &["level"], Some(level), "") {
                level = v.unwrap_or(own);
                ui.data_mut(|d| d.insert_temp(typed, level));
            }
            let ids: Vec<String> = group.iter().map(|b| b.id.clone()).filter(|x| !off.contains(x)).collect();
            if small(ui, &format!("Set {} to this level", ids.len()), "Each keeps its place; only how far it stands out changes", "level") {
                match edits::level_faces(ed.doc, &cx.r, &cx.tables, &ids, level) {
                    Ok(a) => {
                        ed.actions.push(a);
                        ui.data_mut(|d| d.remove_temp::<f64>(typed));
                    }
                    Err(e) => p.error = Some(e),
                }
            }
        });
    });
}

/// How a nozzle leans from its frame's direction: along the vessel (on a head, away from its
/// axis) and sideways, each as the view square to it shows it.
pub(super) fn lean_row(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let now = ed.a.lean();
    let (first, tip) = if ed.a.frame.on_head() {
        ("outward", "Degrees from its frame's direction, about where it leaves the head. Outward: away from the vessel's axis. Sideways: round it")
    } else {
        ("along", "Degrees from its frame's direction, about where it leaves the shell. Along: toward the vessel's end. Sideways: round the shell")
    };
    row(ui, "Tilt", tip, |ui| {
        for (name, field, value) in [(first, "tilt_deg", now.tilt_deg), ("sideways", "side_deg", now.side_deg)] {
            let key = format!("{}/lean/{field}", ed.a.id);
            whole(ui, &key, |ui| {
                ui.label(name);
                if let Some(v) = p.num_field(ui, &key, Some(value), "0", 44.0) {
                    let v = v.unwrap_or(0.0);
                    let to = if field == "tilt_deg" { Lean { tilt_deg: v, ..now } } else { Lean { side_deg: v, ..now } };
                    ed.actions.push(edits::set_lean(ed.doc, &ed.a.id, to));
                }
                ui.label("°");
            });
        }
        // What the two come to, where that is not plain from one of them.
        let square = p.resolved().zip(p.tables.as_deref()).and_then(|(r, tb)| {
            let g = nozzle::resolve(ed.doc, r, ed.a, tb).ok()?;
            nozzle::from_square_deg(&ed.doc.global, r.station(&ed.a.host)?, &g)
        });
        if let Some(d) = square.filter(|_| now != Lean::default()) {
            dim(ui, format!("{}° from square to the wall", fmt_num(round1(d))));
        }
    });
}

/// A head nozzle's X and Y from the head's centre (the radius and angle follow).
pub(super) fn head_xy_row(p: &mut VesselPanel, ui: &mut egui::Ui, ed: &mut Ed<'_>) {
    let Some((x, y)) = edits::head_xy(&ed.doc.global, ed.a) else { return };
    let tip = match ed.doc.global.orientation {
        triya_vessel::model::Orientation::Vertical => "From the head's centre in plan: X to the east, Y to the north",
        triya_vessel::model::Orientation::Horizontal => "From the head's centre, seen from the vessel's left end: X to the right, Y up",
    };
    row(ui, "From centre", tip, |ui| {
        if let Some(Some(v)) = len(p, ui, &ed.a.id, "X", &["x"], Some(x), "") {
            ed.actions.push(edits::set_head_xy(ed.doc, &ed.a.id, v, y));
        }
        if let Some(Some(v)) = len(p, ui, &ed.a.id, "Y", &["y"], Some(y), "") {
            ed.actions.push(edits::set_head_xy(ed.doc, &ed.a.id, x, v));
        }
        if let Frame::ParallelToAxis { radius_mm } | Frame::HeadRadialAtR { radius_mm } = ed.a.frame {
            dim(ui, format!("R {} at {}°", p.units.show(radius_mm), fmt_num(ed.a.angle_deg)));
        }
    });
}
