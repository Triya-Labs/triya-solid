// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! What each edit in the vessel panels sends: always a `vessel.*` command, and for a change to
//! the document a `vessel.set {patch}` with RFC 6902 operations on JSON pointers into the stored
//! document. Pure functions of the document, so a test can check that an edit in the panel is
//! exactly the JSON a script or an MCP client would send.

use serde_json::{Map, Value, json};
use triya_stdlib::{FlangeKind, TableSet};
use triya_vessel::eval::{Resolved, Seat};
use triya_vessel::model::{
    Attachment, AttachmentKind, Axial, AxialRef, ElementKind, Fitting, FlangeStandard, Frame, Global, Lean, NeckType, Orientation, ProjectionFrom,
    VesselDoc,
};
use triya_vessel::nozzle::{self, NozzleGeom, V3, default_projection_mm, frame_fits, seat_frame};
use triya_vessel::patch::escape;

/// One command the panel runs through `app.run`: `vessel.*` here, `vessel.ga.*` on the Drawing page.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub id: &'static str,
    pub params: Value,
}

impl Action {
    pub fn set(ops: Vec<Value>) -> Action {
        Action { id: "vessel.set", params: json!({ "patch": ops }) }
    }
}

/// The command changes the vessel model (so the solid is owed a regeneration).
pub fn changes_model(id: &str) -> bool {
    matches!(
        id,
        "vessel.new"
            | "vessel.set"
            | "vessel.template.new"
            | "vessel.sample.open"
            | "hx.new"
            | "hx.set"
            | "vessel.element.add"
            | "vessel.attachment.add"
            | "vessel.support.add"
            | "vessel.place"
            | "vessel.move"
            | "vessel.copy"
            | "vessel.pattern"
            | "vessel.mirror"
            | "vessel.renumber"
            | "vessel.datum"
            | "vessel.import_tables"
            | "vessel.flange_pair.insert"
            | "vessel.datasheet.import"
    )
}

/// Show or hide the weld beads of the 3D model (`global.show_welds`, display only).
pub fn show_welds(on: bool) -> Action {
    Action { id: "vessel.set", params: json!({"patch": [{"op": "add", "path": SHOW_WELDS, "value": on}]}) }
}

const SHOW_WELDS: &str = "/global/show_welds";
const UNITS: &str = "/units";

/// The change is only to what the 3D view draws beside the solid ([`show_welds`]) or to the unit
/// lengths are shown in: no regeneration is owed.
pub fn display_only(a: &Action) -> bool {
    a.id == "vessel.set"
        && a.params.as_object().is_some_and(|o| o.len() == 1)
        && a.params["patch"].as_array().is_some_and(|ops| !ops.is_empty() && ops.iter().all(|op| op["path"] == SHOW_WELDS || op["path"] == UNITS))
}

/// Why `a` would leave a nozzle that can't be placed (a size or class no table has, an elevation off
/// its host). `vessel.set` stores such a document, and no regeneration then builds any of it, so
/// the workspace refuses the edit instead. A nozzle that was already like that is not held against
/// it: the edit may be on its way to mend it.
pub fn refusal(doc: &VesselDoc, tables: &TableSet, a: &Action) -> Option<String> {
    let patch = a.params.get("patch").filter(|_| a.id == "vessel.set")?;
    // (What does not apply or read is the command's own error.)
    let after = VesselDoc::from_value(&triya_vessel::patch::apply(&doc.to_value().ok()?, patch).ok()?).ok()?;
    let r = triya_vessel::eval::resolve(&after).ok()?;
    let before = triya_vessel::eval::resolve(doc).ok();
    let is_nozzle = |x: &&Attachment| matches!(x.kind, AttachmentKind::Nozzle { .. });
    after.attachments.iter().filter(is_nozzle).find_map(|x| {
        let why = nozzle::resolve(&after, &r, x, tables).err()?;
        let old = doc.attachments.iter().find(|o| o.id == x.id);
        let was_bad = old.zip(before.as_ref()).is_some_and(|(o, r)| nozzle::resolve(doc, r, o, tables).is_err());
        (!was_bad).then(|| format!("Not changed: {} could not be built. {why}", x.mark.as_deref().unwrap_or(&x.id)))
    })
}

/// A JSON pointer from plain segments.
pub fn pointer(segments: &[&str]) -> String {
    segments.iter().map(|s| format!("/{}", escape(s))).collect()
}

fn element_index(doc: &VesselDoc, id: &str) -> Option<usize> {
    doc.elements.iter().position(|e| e.id == id)
}

fn attachment_index(doc: &VesselDoc, id: &str) -> Option<usize> {
    doc.attachments.iter().position(|a| a.id == id)
}

/// Set (or, with `None`, clear) a field of an element: `field` may be nested (`["base_ring",
/// "od_mm"]`). In an exchanger a size the whole exchanger is made from (the shell's diameter, the
/// tubes' length, a tubesheet's thickness) is set on the exchanger, and every part follows.
pub fn element_field(doc: &VesselDoc, id: &str, field: &[&str], value: Option<Value>) -> Option<Action> {
    if let ([name], Some(mm)) = (field, value.as_ref().and_then(Value::as_f64))
        && let Some(fields) = triya_hx::commands::size_fields(doc, id, name, mm)
    {
        return Some(Action { id: "hx.set", params: json!({ "fields": fields }) });
    }
    let i = element_index(doc, id)?.to_string();
    let mut segs = vec!["elements", i.as_str()];
    segs.extend_from_slice(field);
    let path = pointer(&segs);
    Some(Action::set(vec![match value {
        Some(v) => json!({"op": "add", "path": path, "value": v}),
        None => json!({"op": "remove", "path": path}),
    }]))
}

/// Set (or clear) a field of an attachment.
pub fn attachment_field(doc: &VesselDoc, id: &str, field: &[&str], value: Option<Value>) -> Option<Action> {
    let j = attachment_index(doc, id)?.to_string();
    let mut segs = vec!["attachments", j.as_str()];
    segs.extend_from_slice(field);
    let path = pointer(&segs);
    Some(Action::set(vec![match value {
        Some(v) => json!({"op": "add", "path": path, "value": v}),
        None => json!({"op": "remove", "path": path}),
    }]))
}

/// The projection nozzle `a` takes with a new size: the new size's default, when it has the old
/// size's. One that was set to something else stays as it is.
pub fn projection_for_size(a: &Attachment, nps: &str) -> Option<f64> {
    let AttachmentKind::Nozzle { nps: old, projection, .. } = &a.kind else { return None };
    let (was, now) = (default_projection_mm(old), default_projection_mm(nps));
    (projection.from == ProjectionFrom::Od && projection.mm == was && now != was).then_some(now)
}

/// Set a nozzle's size, its default projection with it ([`projection_for_size`]).
pub fn nozzle_size(doc: &VesselDoc, id: &str, nps: &str) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let at = |field: &[&str]| pointer(&[&["attachments", &j.to_string()], field].concat());
    let mut ops = vec![json!({"op": "add", "path": at(&["nps"]), "value": nps})];
    if let Some(mm) = projection_for_size(&doc.attachments[j], nps) {
        ops.push(json!({"op": "add", "path": at(&["projection", "mm"]), "value": mm}));
    }
    Some(Action::set(ops))
}

/// The flange a nozzle gets when nothing else is asked for: a weld neck, raised face.
pub fn default_flange(nps: &str, class: u32) -> Value {
    let big = nps.parse::<f64>().is_ok_and(|n| n >= 26.0);
    json!({"standard": if big { "B16.47A" } else { "B16.5" }, "class": class, "type": "wn", "facing": "rf"})
}

/// The bevel a weld end starts with (37.5°, 1.6 mm land).
pub fn default_weld_prep() -> Value {
    serde_json::to_value(triya_vessel::model::WeldPrep::default()).unwrap_or_default()
}

/// The patch operations that leave nozzle `a` (at `/attachments/<j>`) a weld end: no flange, and
/// nothing that only a flange has; the pipe's end bevelled. One that is a weld end stays as it is.
pub fn weld_end_ops(a: &Attachment, j: &str) -> Vec<Value> {
    let AttachmentKind::Nozzle { flange, gasket, bolting, neck_type, blind_cover, manway, fitting, .. } = &a.kind else { return Vec::new() };
    let gone = [
        ("flange", flange.is_some()),
        ("gasket", gasket.is_some()),
        ("bolting", bolting.is_some()),
        ("blind_cover", *blind_cover),
        ("manway", manway.is_some()),
    ];
    let mut ops: Vec<Value> =
        gone.iter().filter(|(_, there)| *there).map(|(f, _)| json!({"op": "remove", "path": pointer(&["attachments", j, f])})).collect();
    if *neck_type == NeckType::Lwn {
        // A long weld neck is a flange's; the pipe is what is left to weld to.
        ops.push(json!({"op": "add", "path": pointer(&["attachments", j, "neck_type"]), "value": "pipe"}));
    }
    if flange.is_some() && fitting.is_none() {
        ops.push(json!({"op": "add", "path": pointer(&["attachments", j, "weld_prep"]), "value": default_weld_prep()}));
    }
    ops
}

/// The patch operations that give nozzle `a` (at `/attachments/<j>`) the flange `f`: its end is no
/// longer bevelled.
pub fn flange_ops(a: &Attachment, j: &str, f: Value) -> Vec<Value> {
    let mut ops = Vec::new();
    if matches!(a.kind, AttachmentKind::Nozzle { weld_prep: Some(_), .. }) {
        ops.push(json!({"op": "remove", "path": pointer(&["attachments", j, "weld_prep"])}));
    }
    ops.push(json!({"op": "add", "path": pointer(&["attachments", j, "flange"]), "value": f}));
    ops
}

/// Give a nozzle the flange `f`.
pub fn add_flange(doc: &VesselDoc, id: &str, f: Value) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    Some(Action::set(flange_ops(&doc.attachments[j], &j.to_string(), f)))
}

/// Change several of a nozzle's fields at once (`change` edits its JSON object). A coupling or
/// outlet, or a nozzle that just stopped being one, gets the projection its new parts have; a
/// studding outlet when its flange, size or pads change.
pub fn nozzle_change(doc: &VesselDoc, r: &Resolved, tables: &TableSet, id: &str, change: impl FnOnce(&mut Map<String, Value>)) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let a = &doc.attachments[j];
    let Ok(Value::Object(old)) = serde_json::to_value(a) else { return None };
    let mut new = old.clone();
    change(&mut new);
    let b: Attachment = serde_json::from_value(Value::Object(new.clone())).ok()?;
    let fitted = |a: &Attachment| matches!(a.kind, AttachmentKind::Nozzle { fitting: Some(_), .. });
    let studding = |a: &Attachment| matches!(&a.kind, AttachmentKind::Nozzle { flange: Some(f), .. } if f.kind == FlangeKind::Studding);
    // An elliptical manway whose size changes: its neck still ends clear of the wall, for its cover.
    if let AttachmentKind::Nozzle { oval: Some(_), manway: Some(m), inside_projection_mm: now, .. } = &b.kind
        && m.cover
        && ["oval", "manway", "neck_thk_mm"].iter().any(|k| old.get(*k) != new.get(*k))
        && let Some(seat) = triya_vessel::oval::start_inside(doc, r, &b, tables)
        && *now + 10.0 < seat
    {
        new.insert("inside_projection_mm".into(), json!(seat));
    }
    let elbow = |m: &Map<String, Value>| m.contains_key("outside_elbow");
    let bent = !elbow(&old) && elbow(&new);
    if bent && let Ok(p) = serde_json::to_value(nozzle::start_projection(doc, r, &b, tables)) {
        new.insert("projection".into(), p);
    }
    let sized = ["nps", "flange", "pad", "extra_pads"].iter().any(|k| old.get(*k) != new.get(*k));
    if fitted(a) || fitted(&b) || (sized && (studding(a) || studding(&b))) {
        new.insert("projection".into(), serde_json::to_value(nozzle::start_projection(doc, r, &b, tables)).ok()?);
    }
    let js = j.to_string();
    let path = |k: &str| pointer(&["attachments", &js, k]);
    let mut ops: Vec<Value> = old.keys().filter(|k| !new.contains_key(*k)).map(|k| json!({"op": "remove", "path": path(k)})).collect();
    ops.extend(new.iter().filter(|(k, v)| old.get(*k) != Some(v)).map(|(k, v)| json!({"op": "add", "path": path(k), "value": v})));
    // Without its elbow it no longer leaves through the skirt.
    if elbow(&old) && !elbow(&new) {
        ops.extend(remove_attachments(doc, |x| leaves_through(x, id)));
    }
    (!ops.is_empty()).then(|| Action::set(ops))
}

/// `x` is the skirt opening that nozzle `id`'s run leaves through.
fn leaves_through(x: &Attachment, id: &str) -> bool {
    matches!(&x.kind, AttachmentKind::SkirtOpening { nozzle: Some(n), .. } if n == id)
}

/// Patch steps that remove the attachments `gone` names, last first.
fn remove_attachments(doc: &VesselDoc, gone: impl Fn(&Attachment) -> bool) -> Vec<Value> {
    let at = |j: usize| json!({"op": "remove", "path": pointer(&["attachments", &j.to_string()])});
    doc.attachments.iter().enumerate().rev().filter(|(_, a)| gone(a)).map(|(j, _)| at(j)).collect()
}

/// `a` goes with whatever `gone` names: it is on one of those, or an opening for one's run.
fn goes_with(doc: &VesselDoc, a: &Attachment, gone: &dyn Fn(&Attachment) -> bool) -> bool {
    gone(a)
        || doc.parent_nozzle(a).is_some_and(gone)
        || matches!(&a.kind, AttachmentKind::SkirtOpening { nozzle: Some(n), .. } if doc.attachment(n).is_some_and(gone))
}

/// Give nozzle `id` an elbow outside the vessel, or take it away.
pub fn outside_elbow(doc: &VesselDoc, r: &Resolved, tables: &TableSet, id: &str, on: bool) -> Option<Action> {
    let a = doc.attachment(id)?;
    let dir = nozzle::resolve(doc, r, a, tables).ok()?.frame.dir;
    let turn = triya_vessel::bend::default_turn(doc.global.orientation, dir);
    nozzle_change(doc, r, tables, id, |m| {
        if !on {
            m.remove("outside_elbow");
            return;
        }
        m.insert("outside_elbow".into(), json!({"turn": turn, "run_mm": 1.0}));
        let run = serde_json::from_value::<Attachment>(Value::Object(m.clone())).map_or(300.0, |b| triya_vessel::bend::start_run(&b));
        m.insert("outside_elbow".into(), json!({"turn": turn, "run_mm": run}));
    })
}

/// The opening the run of nozzle `id` leaves the skirt through: made, 25 mm clear of the pipe all
/// round, or taken away.
pub fn skirt_opening(doc: &VesselDoc, c: &triya_vessel::bend::Crossing, on: bool) -> Option<Action> {
    if !on {
        let ops = remove_attachments(doc, |x| leaves_through(x, &c.nozzle));
        return (!ops.is_empty()).then(|| Action::set(ops));
    }
    let clear = ((c.od + 50.0) / 10.0).ceil() * 10.0;
    Some(Action {
        id: "vessel.attachment.add",
        params: json!({"attachment": {"kind": "skirt_opening", "host": c.skirt, "purpose": "pipe_sleeve", "diameter_mm": clear,
            "axial": {"ref": "host_from", "mm": round3(c.z - c.base)}, "nozzle": c.nozzle}}),
    })
}

/// Whether the run of nozzle `id` has its opening in the skirt.
pub fn has_skirt_opening(doc: &VesselDoc, id: &str) -> bool {
    doc.attachments.iter().any(|x| leaves_through(x, id))
}

/// Whether nozzle `a` has a neck that another nozzle can sit on.
pub fn carries(doc: &VesselDoc, a: &Attachment) -> bool {
    let mut on = a.clone();
    on.id = "on".into();
    on.host = a.id.clone();
    on.axial = Axial { reference: AxialRef::HostFrom, mm: 0.0 };
    on.frame = Frame::Radial;
    matches!(a.kind, AttachmentKind::Nozzle { .. }) && doc.on_nozzle(&on).is_ok()
}

/// A new nozzle on the neck of nozzle `id`: a branch about half its size, half way along.
pub fn add_on_nozzle(id: &str) -> Action {
    Action { id: "vessel.attachment.add", params: json!({"attachment": {"kind": "nozzle", "host": id}}) }
}

/// What a nozzle is, as the panel's Type list and the place tool name it (a neck type that has no
/// entry there goes by its own name).
pub fn type_of(a: &Attachment) -> String {
    match &a.kind {
        AttachmentKind::Nozzle { oval: Some(_), .. } => "oval".into(),
        AttachmentKind::Nozzle { fitting: Some(Fitting::Coupling { .. }), .. } => "coupling".into(),
        AttachmentKind::Nozzle { fitting: Some(Fitting::Outlet { .. }), .. } => "weldolet".into(),
        AttachmentKind::Nozzle { flange: Some(f), neck_type: NeckType::Pipe, .. } if matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding) => {
            f.kind.code().into()
        }
        AttachmentKind::Nozzle { neck_type, .. } => {
            serde_json::to_value(neck_type).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// `nps` when `has` it, else the size of `sizes` (smallest first) nearest to it.
pub fn nearest_size(sizes: &[String], nps: &str, has: impl Fn(&str) -> bool) -> Option<String> {
    let at = sizes.iter().position(|s| triya_stdlib::canonical_nps(s) == triya_stdlib::canonical_nps(nps)).unwrap_or(0);
    sizes.iter().enumerate().filter(|(_, s)| has(s)).min_by_key(|(i, _)| i.abs_diff(at)).map(|(_, s)| s.clone())
}

/// The sizes the pipe tables have, smallest first.
pub fn sizes(tables: &TableSet) -> Vec<String> {
    let mut out: Vec<(&str, f64)> = Vec::new();
    for r in tables.pipe_rows() {
        if !out.iter().any(|(n, _)| *n == r.nps) {
            out.push((&r.nps, r.od));
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.into_iter().map(|(n, _)| n.to_string()).collect()
}

/// The fitting a coupling (a half coupling, class 3000) or a weldolet (STD) starts as.
pub fn default_fitting(kind: &str) -> Option<Value> {
    match kind {
        "coupling" => Some(json!({"type": "coupling", "class": 3000, "full": false})),
        "weldolet" => Some(json!({"type": "outlet", "weight": "STD"})),
        _ => None,
    }
}

/// The tables have `fitting` (as [`default_fitting`] writes it) in size `nps`.
pub fn fitting_in_tables(tables: &TableSet, fitting: &Value, nps: &str) -> bool {
    match serde_json::from_value::<Fitting>(fitting.clone()) {
        Ok(Fitting::Coupling { class, .. }) => tables.coupling(nps, &class.to_string()).is_some(),
        Ok(Fitting::Outlet { weight }) => tables.outlet(nps, &weight).is_some() && tables.pipe(nps, &weight).is_some(),
        Err(_) => false,
    }
}

/// The table row of a `kind` flange of `standard` (as the document writes it), size and class or PN.
fn flange_row<'a>(tables: &'a TableSet, standard: &str, nps: &str, class: u32, kind: FlangeKind) -> Option<&'a triya_stdlib::FlangeRow> {
    let std: FlangeStandard = serde_json::from_value(json!(standard)).ok()?;
    let key = if std == FlangeStandard::En1092_1 { format!("PN{class}") } else { class.to_string() };
    tables.flange_in(nozzle::standard_name(std), nps, &key, kind)
}

/// The tables have a `kind` (`wn`, `so`, …) flange of `standard`, size and class (or PN). A long
/// weld neck and a studding outlet are made from the weld neck's row; a flange of its own size
/// needs none.
pub fn flange_in_tables(tables: &TableSet, standard: &str, nps: &str, class: u32, kind: FlangeKind) -> bool {
    let row = if matches!(kind, FlangeKind::Lwn | FlangeKind::Studding) { FlangeKind::Wn } else { kind };
    standard == "custom" || flange_row(tables, standard, nps, class, row).is_some()
}

/// The outside diameter a heavy barrel starts with: the weld neck's hub of the nozzle's flange
/// (class 300 without one), else 1.4 times the pipe's.
fn barrel_od(tables: &TableSet, nps: &str, flange: Option<&Value>) -> f64 {
    let class = flange.and_then(|f| f["class"].as_u64()).and_then(|c| u32::try_from(c).ok()).unwrap_or(300);
    let std = flange.and_then(|f| f["standard"].as_str()).unwrap_or("B16.5");
    let pipe = tables.pipe(nps, "STD").map_or(60.3, |p| p.od);
    flange_row(tables, std, nps, class, FlangeKind::Wn).map(|f| f.hub_od).filter(|d| *d > pipe).unwrap_or((1.4 * pipe).round())
}

/// The hub a pipe neck starts with: twice the wall of the pipe above it, and as high as that or 50 mm.
fn default_hub(pipe_wall: f64) -> Value {
    let thk = (2.0 * pipe_wall).ceil();
    json!({"thk_mm": thk, "height_mm": thk.max(50.0)})
}

/// An elliptical manway starts as 16 by 12 in clear in a 12 mm neck.
pub const OVAL_START: (f64, f64, f64) = (406.0, 305.0, 12.0);

/// Make nozzle `id` another type: `pipe`, `rolled`, `hub`, `lwn`, `heavy_barrel`, `studding`,
/// `coupling`, `weldolet` or `oval` (an elliptical manway, 16 by 12 in). What the new type cannot have goes; what it needs takes its default
/// (a rolled neck the pipe's own size); the size moves to the nearest one the tables have.
pub fn nozzle_type(doc: &VesselDoc, r: &Resolved, tables: &TableSet, id: &str, to: &str) -> Option<Action> {
    let a = doc.attachment(id)?;
    let was = type_of(a);
    if was == to {
        return None;
    }
    let std_pipe = |nps: &str| tables.pipe(nps, "STD").map(|p| (p.od, p.wall));
    // The pipe the neck is made of now (a forging's or fitting's is the size's own).
    let now = match was.as_str() {
        "pipe" | "rolled" | "hub" => nozzle::resolve(doc, r, a, tables).ok().map(|g| (g.pipe_od, (g.pipe_od - g.neck_id()) / 2.0)),
        _ => None,
    };
    nozzle_change(doc, r, tables, id, |m| {
        let was_fitting = m.remove("fitting").is_some();
        for k in ["neck_od_mm", "bore_mm", "hub", "oval"] {
            m.remove(k);
        }
        if matches!(was.as_str(), "rolled" | "oval") {
            // (its plate's thickness, not a pipe's)
            m.remove("neck_thk_mm");
        }
        if was == "oval" {
            // (its cover was inside)
            m.remove("manway");
            m.remove("inside_projection_mm");
        }
        if !matches!(to, "pipe" | "rolled" | "hub") {
            m.remove("outside_elbow");
        }
        m.insert("neck_type".into(), json!("pipe"));
        let nps = m.get("nps").and_then(Value::as_str).unwrap_or("2").to_string();
        if let Some(f) = default_fitting(to) {
            for k in [
                "flange",
                "manway",
                "gasket",
                "bolting",
                "blind_cover",
                "weld_prep",
                "internal",
                "pad",
                "extra_pads",
                "schedule",
                "neck_thk_mm",
                "inside_projection_mm",
            ] {
                m.remove(k);
            }
            if let Some(n) = nearest_size(&sizes(tables), &nps, |n| fitting_in_tables(tables, &f, n)) {
                m.insert("nps".into(), json!(n));
            }
            m.insert("attach".into(), json!("set_on"));
            m.insert("fitting".into(), f);
            return;
        }
        if to == "oval" {
            for k in ["flange", "gasket", "bolting", "blind_cover", "weld_prep", "internal", "vortex_breaker", "schedule"] {
                m.remove(k);
            }
            let (long, short, wall) = OVAL_START;
            m.insert("nps".into(), json!("16"));
            m.insert("neck_type".into(), json!("rolled"));
            m.insert("neck_thk_mm".into(), json!(wall));
            m.insert("oval".into(), json!({"long_mm": long, "short_mm": short}));
            m.insert("manway".into(), json!({}));
            m.insert("attach".into(), json!("set_in"));
            return;
        }
        if !m.contains_key("schedule") && !m.contains_key("neck_thk_mm") {
            m.insert("schedule".into(), json!("STD"));
        }
        if was_fitting {
            m.insert("attach".into(), json!("set_in"));
        }
        if (was_fitting || was == "oval" || matches!(to, "lwn" | "studding")) && !m.get("flange").is_some_and(Value::is_object) {
            m.remove("weld_prep");
            m.insert("flange".into(), default_flange(&nps, 150));
        }
        if let Some(Value::Object(f)) = m.get_mut("flange") {
            let (std, class) = (f.get("standard").and_then(Value::as_str).unwrap_or("B16.5"), f.get("class").and_then(Value::as_u64).unwrap_or(150));
            if matches!(to, "lwn" | "studding") {
                if !flange_in_tables(tables, std, &nps, u32::try_from(class).unwrap_or(150), FlangeKind::Wn) {
                    *f = default_flange(&nps, 150).as_object().cloned().unwrap_or_default();
                }
                f.insert("type".into(), json!(to));
            } else if f.get("type").and_then(Value::as_str).is_some_and(|t| matches!(t, "lwn" | "studding")) {
                f.insert("type".into(), json!("wn"));
            }
        }
        match to {
            "lwn" => {
                m.insert("neck_type".into(), json!("lwn"));
                let own = m.get("flange").filter(|f| f["standard"] == "custom" && f["dims"]["hub_od_mm"].is_null());
                if own.is_some() {
                    // (no table gives the neck of a flange of its own size)
                    m.insert("neck_od_mm".into(), json!(barrel_od(tables, &nps, own)));
                }
            }
            "rolled" => {
                if let Some((od, wall)) = now.or_else(|| std_pipe(&nps)) {
                    m.remove("schedule");
                    m.insert("neck_type".into(), json!("rolled"));
                    m.insert("neck_od_mm".into(), json!(round3(od)));
                    m.insert("neck_thk_mm".into(), json!(round3(wall)));
                }
            }
            "hub" => {
                if let Some((_, wall)) = now.filter(|_| was != "rolled").or_else(|| std_pipe(&nps)) {
                    m.insert("neck_type".into(), json!("hub"));
                    m.insert("hub".into(), default_hub(wall));
                }
            }
            "heavy_barrel" => {
                let od = barrel_od(tables, &nps, m.get("flange").filter(|f| f.is_object()));
                m.insert("neck_type".into(), json!("heavy_barrel"));
                m.insert("neck_od_mm".into(), json!(od));
            }
            _ => {}
        }
    })
}

/// The face of a nozzle that runs along the vessel's axis, as its height from the datum.
pub fn face_level(doc: &VesselDoc, g: &NozzleGeom) -> f64 {
    let ax = nozzle::vessel_axis(doc.global.orientation);
    nozzle::dot(g.frame.at(g.s_face), ax)
}

/// The nozzles whose faces can be levelled with `a`'s: those along the vessel's axis on its host,
/// `a` among them (couplings and outlets have their table's length).
pub fn level_group<'a>(doc: &'a VesselDoc, a: &Attachment) -> Vec<&'a Attachment> {
    let takes = |b: &Attachment| {
        b.host == a.host
            && matches!(b.frame, Frame::ParallelToAxis { .. })
            && b.lean() == Lean::default()
            && matches!(b.kind, AttachmentKind::Nozzle { fitting: None, .. })
    };
    if takes(a) { doc.attachments.iter().filter(|b| takes(b)).collect() } else { Vec::new() }
}

/// Set the flange faces of nozzles `ids` to `level` (from the datum, along the vessel's axis), each
/// projection still measured from where it was. The message says which one cannot reach it.
pub fn level_faces(doc: &VesselDoc, r: &Resolved, tables: &TableSet, ids: &[String], level: f64) -> Result<Option<Action>, String> {
    let ax = nozzle::vessel_axis(doc.global.orientation);
    let mut ops = Vec::new();
    for id in ids {
        let j = attachment_index(doc, id).ok_or_else(|| format!("no `{id}`"))?;
        let mut a = doc.attachments[j].clone();
        let g = nozzle::resolve(doc, r, &a, tables).map_err(|e| e.to_string())?;
        let along = nozzle::dot(g.frame.dir, ax);
        if along.abs() < 0.5 {
            return Err(format!("{id} does not run along the vessel's axis"));
        }
        let moved = (level - face_level(doc, &g)) / along;
        // (projections are kept to a thousandth)
        if moved.abs() < 1e-3 {
            continue;
        }
        let AttachmentKind::Nozzle { projection, .. } = &mut a.kind else { continue };
        projection.mm = round3(projection.mm + moved);
        let mm = projection.mm;
        nozzle::resolve(doc, r, &a, tables).map_err(|_| format!("{id}'s flange would sink into the head at that level"))?;
        ops.push(json!({"op": "add", "path": pointer(&["attachments", &j.to_string(), "projection", "mm"]), "value": mm}));
    }
    Ok((!ops.is_empty()).then(|| Action::set(ops)))
}

/// The X and Y directions a head is laid out in: in plan, east and north; on a horizontal vessel,
/// to the right and up, seen from its left end.
fn head_axes(g: &Global) -> (V3, V3) {
    match g.orientation {
        Orientation::Vertical => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Orientation::Horizontal => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
    }
}

/// A head nozzle's place as X and Y from the head's centre.
pub fn head_xy(g: &Global, a: &Attachment) -> Option<(f64, f64)> {
    let (Frame::ParallelToAxis { radius_mm } | Frame::HeadRadialAtR { radius_mm }) = a.frame else { return None };
    let u = nozzle::azimuth(g, a.angle_deg);
    let (x, y) = head_axes(g);
    Some((round3(radius_mm * nozzle::dot(u, x)), round3(radius_mm * nozzle::dot(u, y))))
}

/// Put head nozzle `id` at `x`, `y` from the head's centre (its radius and angle follow).
pub fn set_head_xy(doc: &VesselDoc, id: &str, x: f64, y: f64) -> Option<Action> {
    let j = attachment_index(doc, id)?.to_string();
    let (ex, ey) = head_axes(&doc.global);
    let radius = (x * x + y * y).sqrt();
    let mut ops = vec![json!({"op": "add", "path": pointer(&["attachments", &j, "frame", "radius_mm"]), "value": round6(radius)})];
    if radius > 1e-6 {
        let u = nozzle::add(nozzle::mul(ex, x / radius), nozzle::mul(ey, y / radius));
        let deg = round6(triya_vessel::shapes::angle_deg(&doc.global, u).rem_euclid(360.0));
        ops.push(json!({"op": "add", "path": pointer(&["attachments", &j, "angle_deg"]), "value": deg}));
    }
    Some(Action::set(ops))
}

/// Leave a nozzle a weld end: the pipe's plain end, to weld the piping to.
pub fn weld_end(doc: &VesselDoc, id: &str) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let ops = weld_end_ops(&doc.attachments[j], &j.to_string());
    (!ops.is_empty()).then(|| Action::set(ops))
}

/// Set one field of `global`.
pub fn global_field(field: &str, value: Value) -> Action {
    Action::set(vec![json!({"op": "add", "path": pointer(&["global", field]), "value": value})])
}

/// Move element `id` one place up (`-1`) or down (`+1`) the stack.
pub fn move_element(doc: &VesselDoc, r: Option<&Resolved>, id: &str, by: isize) -> Option<Action> {
    let i = element_index(doc, id)?;
    let to = i.checked_add_signed(by).filter(|t| *t < doc.elements.len())?;
    let mut ops = vec![json!({"op": "move", "from": pointer(&["elements", &i.to_string()]), "path": pointer(&["elements", &to.to_string()])})];
    // The new bottom element has nothing below to inherit from: it keeps the diameter it has now.
    let bottom = if to == 0 {
        doc.elements.get(i)
    } else if i == 0 {
        doc.elements.get(1)
    } else {
        None
    };
    if let Some(e) = bottom
        && e.diameter_mm.is_none()
        && let Some(st) = r.and_then(|r| r.station(&e.id))
    {
        ops.push(json!({"op": "add", "path": pointer(&["elements", "0", "diameter_mm"]), "value": st.diameter_mm}));
    }
    Some(Action::set(ops))
}

/// Delete element `id` and the attachments that sit on it (one patch, one undo step).
pub fn delete_element(doc: &VesselDoc, r: Option<&Resolved>, id: &str) -> Option<Action> {
    let i = element_index(doc, id)?;
    let mut ops = remove_attachments(doc, |a| goes_with(doc, a, &|x| x.host == id));
    ops.push(json!({"op": "remove", "path": pointer(&["elements", &i.to_string()])}));
    // The element that becomes the bottom keeps the diameter it inherited from this one.
    if i == 0
        && let Some(next) = doc.elements.get(1)
        && next.diameter_mm.is_none()
        && let Some(st) = r.and_then(|r| r.station(&next.id))
    {
        ops.push(json!({"op": "add", "path": pointer(&["elements", "0", "diameter_mm"]), "value": st.diameter_mm}));
    }
    Some(Action::set(ops))
}

/// Delete attachment `id`, with the nozzles on it and the skirt opening of its run.
pub fn delete_attachment(doc: &VesselDoc, id: &str) -> Option<Action> {
    attachment_index(doc, id)?;
    Some(Action::set(remove_attachments(doc, |a| goes_with(doc, a, &|x| x.id == id))))
}

/// Delete attachment `id` of `doc`, when there is a document.
pub fn delete_attachment_by_id(doc: Option<&VesselDoc>, id: &str) -> Option<Action> {
    delete_attachment(doc?, id)
}

/// Change element `id` to another kind: the id, wall, diameter, material and description stay;
/// the new kind's fields take their defaults (what `vessel.element.add` would give it there).
pub fn change_kind(doc: &VesselDoc, r: Option<&Resolved>, id: &str, kind: &str) -> Option<Action> {
    let i = element_index(doc, id)?;
    let e = doc.elements.get(i)?;
    if e.kind.name() == kind {
        return None;
    }
    let near = r.and_then(|r| r.station(id));
    let mut m = triya_vessel::edit::element_defaults("vessel.set", kind, near).ok()?;
    m.insert("id".into(), json!(e.id));
    m.insert("thickness_mm".into(), json!(e.thickness_mm));
    if let Some(d) = e.diameter_mm {
        m.insert("diameter_mm".into(), json!(d));
    }
    if let Some(x) = &e.material {
        m.insert("material".into(), json!(x));
    }
    if let Some(x) = &e.description {
        m.insert("description".into(), json!(x));
    }
    if kind == "body_flange" {
        // A table row to start from: the shell's flange at Cl 150.
        let nps = (near.map_or(1000.0, |s| s.diameter_mm) / 25.4).round();
        let standard = if nps >= 26.0 { "B16.47A" } else { "B16.5" };
        m.insert("flange_ref".into(), json!({"standard": standard, "nps_or_dn": fmt_num(nps), "class": 150, "type": "wn"}));
    }
    Some(Action::set(vec![json!({"op": "replace", "path": pointer(&["elements", &i.to_string()]), "value": Value::Object(m)})]))
}

/// Insert a new element of `kind` after `after` (or at the default place).
pub fn insert_element(kind: &str, after: Option<&str>) -> Action {
    let mut p = json!({ "kind": kind });
    if let Some(a) = after {
        p["after"] = json!(a);
    }
    Action { id: "vessel.element.add", params: p }
}

/// Add an attachment of `kind` on `host` (`None`: the command's default host).
pub fn add_attachment(kind: &str, host: Option<&str>) -> Action {
    let mut a = json!({ "kind": kind });
    if let Some(h) = host {
        a["host"] = json!(h);
    }
    Action { id: "vessel.attachment.add", params: json!({ "attachment": a }) }
}

/// Change an attachment's axial reference, rewriting `mm` so it stays where it is.
pub fn axial_ref(doc: &VesselDoc, r: &Resolved, id: &str, to: AxialRef) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let a = doc.attachments.get(j)?;
    if a.axial.reference == to {
        return None;
    }
    let host = r.station(&a.host)?;
    let mm = match to {
        AxialRef::Datum => a.axial.mm + host.z_from,
        AxialRef::HostFrom => a.axial.mm - host.z_from,
    };
    let js = j.to_string();
    Some(Action::set(vec![json!({"op": "add", "path": pointer(&["attachments", &js, "axial"]), "value": {"ref": to, "mm": round3(mm)}})]))
}

/// Nozzle `a`'s projection measured from another reference (`cl`, `od`, `insulation`), its face
/// where it is.
pub fn projection_from(doc: &VesselDoc, r: &Resolved, tables: &TableSet, a: &Attachment, from: &str) -> Option<f64> {
    let g = triya_vessel::nozzle::resolve(doc, r, a, tables).ok()?;
    let start = match from {
        "cl" => 0.0,
        "insulation" => g.frame.s_outer + doc.global.insulation_thickness_mm,
        _ => g.frame.s_outer,
    };
    // (with an elbow: to the corner)
    Some(round3(g.bend.as_ref().map_or(g.s_face, |b| b.s_corner) - start))
}

/// The pad a nozzle gets when one is asked for.
pub fn default_pad() -> Value {
    json!({"width_mm": 100.0, "thickness_mm": 10.0})
}

/// Give nozzle `id` the frame `f`, leaning no way.
pub fn set_frame(doc: &VesselDoc, id: &str, f: Value) -> Option<Action> {
    let mut ops = vec![json!({"op": "add", "path": pointer(&["attachments", &attachment_index(doc, id)?.to_string(), "frame"]), "value": f})];
    ops.extend(lean_op(doc, id, None));
    Some(Action::set(ops))
}

/// The patch that sets a nozzle's `lean`, or takes it away; `None` when it has none to take.
fn lean_op(doc: &VesselDoc, id: &str, to: Option<Lean>) -> Option<Value> {
    let j = attachment_index(doc, id)?;
    let AttachmentKind::Nozzle { lean, .. } = &doc.attachments[j].kind else { return None };
    let path = pointer(&["attachments", &j.to_string(), "lean"]);
    match to.filter(|l| *l != Lean::default()) {
        Some(l) if *lean == Some(l) => None,
        Some(l) => Some(json!({"op": "add", "path": path, "value": l})),
        None => lean.map(|_| json!({"op": "remove", "path": path})),
    }
}

/// Lean nozzle `id` this far in all along the vessel (on a head: away from its axis) and sideways.
/// Along a shell a radial nozzle becomes a `tilted` one, which the view's tilt handle turns too.
pub fn set_lean(doc: &VesselDoc, id: &str, to: Lean) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let a = &doc.attachments[j];
    let Lean { tilt_deg, side_deg } = to;
    let mut ops = Vec::new();
    let lean = if matches!(a.frame, Frame::Radial | Frame::Tilted { .. }) {
        let f = if to == Lean::default() { Frame::Radial } else { Frame::Tilted { tilt_deg } };
        if f != a.frame {
            ops.push(json!({"op": "add", "path": pointer(&["attachments", &j.to_string(), "frame"]), "value": f}));
        }
        Lean { tilt_deg: 0.0, side_deg }
    } else {
        to
    };
    ops.extend(lean_op(doc, id, Some(lean)));
    (!ops.is_empty()).then(|| Action::set(ops))
}

/// The width beyond a neck of `neck_od` of a pad of outside diameter `od`.
pub fn pad_width(od: f64, neck_od: f64) -> Option<f64> {
    Some(round3((od - neck_od) / 2.0)).filter(|w| *w > 0.0)
}

/// Move an attachment to another host, keeping its place: a datum-referenced elevation stays;
/// one measured from its host is re-measured from the new host's start.
pub fn rehost(doc: &VesselDoc, r: &Resolved, id: &str, host: &str) -> Option<Action> {
    let j = attachment_index(doc, id)?;
    let a = doc.attachments.get(j)?;
    let neck = doc.element(host).is_none();
    if a.host == host || a.id == host || (neck && !doc.attachment(host).is_some_and(|p| carries(doc, p))) {
        return None;
    }
    let js = j.to_string();
    // To a nozzle's neck or from one: half way along the new host, straight out of it.
    if neck || doc.parent_nozzle(a).is_some() {
        let new = r.station(host);
        let frame = new.map_or(Frame::Radial, |st| seat_frame(st, 0.0));
        let mm = new.filter(|st| st.takes() != Some(Seat::Head)).map_or(0.0, |st| st.length() / 2.0);
        return Some(Action::set(vec![
            json!({"op": "add", "path": pointer(&["attachments", &js, "host"]), "value": host}),
            json!({"op": "add", "path": pointer(&["attachments", &js, "axial"]), "value": {"ref": "host_from", "mm": round3(mm)}}),
            json!({"op": "add", "path": pointer(&["attachments", &js, "frame"]), "value": frame}),
        ]));
    }
    let mut ops = vec![json!({"op": "add", "path": pointer(&["attachments", &js, "host"]), "value": host})];
    if a.axial.reference == AxialRef::HostFrom
        && let (Some(old), Some(new)) = (r.station(&a.host), r.station(host))
    {
        let mut mm = a.axial.mm + old.z_from - new.z_from;
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            // On a head a nozzle is placed by its radius; one from elsewhere starts half way along a shell.
            if new.takes() == Some(Seat::Head) {
                mm = 0.0;
            } else if mm <= 0.0 || mm >= new.length() {
                mm = new.length() / 2.0;
            }
        }
        ops.push(json!({"op": "add", "path": pointer(&["attachments", &js, "axial", "mm"]), "value": round3(mm)}));
    }
    // From a shell to a head or back: the frame its new host starts with.
    if matches!(a.kind, AttachmentKind::Nozzle { .. })
        && let Some(new) = r.station(host)
        && !frame_fits(new, &a.frame)
    {
        ops.push(json!({"op": "add", "path": pointer(&["attachments", &js, "frame"]), "value": seat_frame(new, 0.0)}));
        ops.extend(lean_op(doc, id, None));
    }
    Some(Action::set(ops))
}

/// The angle step an attachment snaps to: 22.5° on a shell, 5° on a head.
pub fn snap_step(doc: &VesselDoc, host: &str) -> f64 {
    match doc.element(host).map(|e| &e.kind) {
        Some(ElementKind::Head { .. } | ElementKind::FlatCover { .. }) => 5.0,
        _ => 22.5,
    }
}

/// `deg` snapped to `step` (when > 0), in [0, 360).
pub fn snap(deg: f64, step: f64) -> f64 {
    let a = if step > 0.0 { (deg / step).round() * step } else { deg };
    let a = a.rem_euclid(360.0);
    if (a - 360.0).abs() < 1e-9 { 0.0 } else { round3(a) }
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// A number typed in a field: `1200`, `1200 mm`, `1,200.5`; `None` for anything else.
pub fn parse_mm(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches("mm").trim_end_matches('°').trim_end_matches("deg").trim().replace(',', "");
    t.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// A number for display: no trailing zeros, at most three decimals.
pub fn fmt_num(x: f64) -> String {
    let s = format!("{:.3}", round3(x));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_c() -> VesselDoc {
        VesselDoc::from_json(include_str!("../../../triya-vessel/tests/reference/vessel-c.json")).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn edits_are_patches_on_json_pointers() {
        let doc = doc_c();
        let a = element_field(&doc, "E2", &["length_mm"], Some(json!(2600.0))).unwrap();
        assert_eq!(a, Action { id: "vessel.set", params: json!({"patch": [{"op": "add", "path": "/elements/1/length_mm", "value": 2600.0}]}) });
        let a = element_field(&doc, "E1", &["diameter_mm"], None).unwrap();
        assert_eq!(a.params["patch"][0], json!({"op": "remove", "path": "/elements/0/diameter_mm"}));
        let a = move_element(&doc, None, "E2", 1).unwrap();
        assert_eq!(a.params["patch"][0], json!({"op": "move", "from": "/elements/1", "path": "/elements/2"}));
        assert!(move_element(&doc, None, "E3", 1).is_none());
        assert!(move_element(&doc, None, "E1", -1).is_none());
        let a = delete_element(&doc, None, "E2").unwrap();
        let ops = a.params["patch"].as_array().unwrap();
        // N1, N2, B1, I1, CL1 sit on E2: removed last first, then the element.
        assert_eq!(ops.len(), 6);
        assert_eq!(ops[0]["path"], "/attachments/6");
        assert_eq!(ops[5]["path"], "/elements/1");
        assert_eq!(pointer(&["global", "a/b~c"]), "/global/a~1b~0c");
        assert_eq!(snap(47.0, 22.5), 45.0);
        assert_eq!(snap(359.0, 22.5), 0.0);
        assert_eq!(snap(-3.0, 5.0), 355.0);
        assert_eq!(snap_step(&doc, "E3"), 5.0);
        assert_eq!(snap_step(&doc, "E2"), 22.5);
        assert_eq!(parse_mm(" 1,200.5 mm"), Some(1200.5));
        assert_eq!(parse_mm("abc"), None);
        assert_eq!(fmt_num(2400.0), "2400");
        assert_eq!(fmt_num(12.3456), "12.346");
    }

    #[test]
    fn a_new_bottom_element_keeps_its_diameter() {
        let doc = doc_c();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let d = r.station("E2").unwrap().diameter_mm;
        assert!(doc.element("E2").unwrap().diameter_mm.is_none(), "E2 inherits");
        // Moving E2 to the bottom, or E1 up past it, or deleting E1: E2 gets E1's diameter.
        let want = json!({"op": "add", "path": "/elements/0/diameter_mm", "value": d});
        assert_eq!(move_element(&doc, Some(&r), "E2", -1).unwrap().params["patch"][1], want);
        assert_eq!(move_element(&doc, Some(&r), "E1", 1).unwrap().params["patch"][1], want);
        let ops = delete_element(&doc, Some(&r), "E1").unwrap().params["patch"].as_array().cloned().unwrap();
        assert_eq!(ops.last(), Some(&want));
        // Elsewhere nothing is added.
        assert_eq!(move_element(&doc, Some(&r), "E3", -1).unwrap().params["patch"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn axial_reference_changes_keep_the_place() {
        let doc = doc_c();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        // N1 is 300 from the datum on E2, whose start is the straight flange's top (25).
        let a = axial_ref(&doc, &r, "N1", AxialRef::HostFrom).unwrap();
        assert_eq!(a.params["patch"][0]["value"], json!({"ref": "host_from", "mm": 275.0}));
        let a = rehost(&doc, &r, "I1", "E1").unwrap();
        // I1: 1200 from E2's start → from E1's start (the hemisphere's crown, −450 below the TL).
        let e1 = r.station("E1").unwrap().z_from;
        let e2 = r.station("E2").unwrap().z_from;
        assert_eq!(a.params["patch"][1]["value"], json!(round3(1200.0 + e2 - e1)));
        // A nozzle taken from the shell to a head, or back, gets a frame its new host takes.
        let a = rehost(&doc, &r, "N1", "E3").unwrap();
        assert_eq!(
            a.params["patch"][1],
            json!({"op": "add", "path": "/attachments/1/frame", "value": {"type": "parallel_to_axis", "radius_mm": 0.0}})
        );
        let a = rehost(&doc, &r, "N3", "E2").unwrap();
        assert_eq!(a.params["patch"][1]["value"], json!(1200.0));
        assert_eq!(a.params["patch"][2]["value"], json!({"type": "radial"}));
        // The projection read from another reference: the flange face stays (N3: 900 from the
        // tangent line of a hemisphere of 450 inside, 8 thick).
        let tables = TableSet::embedded().unwrap();
        let n3 = doc.attachment("N3").unwrap();
        assert_eq!(projection_from(&doc, &r, &tables, n3, "od"), Some(442.0));
        assert_eq!(projection_from(&doc, &r, &tables, n3, "cl"), Some(900.0));
        let k = change_kind(&doc, Some(&r), "E2", "cone").unwrap();
        assert_eq!(k.params["patch"][0]["value"]["kind"], "cone");
        assert_eq!(k.params["patch"][0]["value"]["thickness_mm"], 8.0);
    }

    /// A vessel to try the nozzle edits on: a shell with a 2:1 head on top, three nozzles on it.
    fn drum() -> (VesselDoc, Resolved, TableSet) {
        let top = |id: &str, nps: &str, x: f64, mm: f64| {
            json!({"id": id, "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0.0}, "angle_deg": x,
                "frame": {"type": "parallel_to_axis", "radius_mm": 400.0}, "nps": nps, "schedule": "STD", "flange": default_flange(nps, 150),
                "projection": {"from": "od", "mm": mm}})
        };
        let doc = VesselDoc::from_value(&json!({"schema": "triya.vessel/1.0", "id": "D", "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1600, "thickness_mm": 12},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 12}],
            "attachments": [
                {"id": "N1", "kind": "nozzle", "host": "S1", "axial": {"ref": "datum", "mm": 1000.0}, "angle_deg": 90, "nps": "4", "schedule": "40",
                 "flange": default_flange("4", 300), "projection": {"from": "od", "mm": 200.0}, "pad": default_pad()},
                top("N2", "2", 0.0, 200.0), top("N3", "6", 120.0, 250.0), top("N4", "3", 240.0, 300.0)]}))
        .unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        (doc, r, TableSet::embedded().unwrap())
    }

    fn applied(doc: &VesselDoc, a: &Action) -> VesselDoc {
        VesselDoc::from_value(&triya_vessel::patch::apply(&doc.to_value().unwrap(), &a.params["patch"]).unwrap()).unwrap()
    }

    #[test]
    fn a_nozzle_changes_type_and_back() {
        let (doc, r, tables) = drum();
        for to in ["rolled", "hub", "lwn", "heavy_barrel", "studding", "coupling", "weldolet"] {
            let d = applied(&doc, &nozzle_type(&doc, &r, &tables, "N1", to).unwrap());
            let a = d.attachment("N1").unwrap();
            assert_eq!(type_of(a), to);
            let g = nozzle::resolve(&d, &r, a, &tables).unwrap_or_else(|e| panic!("{to}: {e}"));
            // (a coupling's table has one source, and says so)
            assert!(g.warnings.iter().all(|w| w.contains("SingleSource")), "{to}: {:?}", g.warnings);
            assert_eq!(g.fitting.is_some(), matches!(to, "coupling" | "weldolet"));
            // And back to a pipe neck, as a new nozzle has it.
            let d = applied(&d, &nozzle_type(&d, &r, &tables, "N1", "pipe").unwrap());
            let a = d.attachment("N1").unwrap();
            assert_eq!(type_of(a), "pipe");
            let g = nozzle::resolve(&d, &r, a, &tables).unwrap_or_else(|e| panic!("{to} and back: {e}"));
            assert_eq!((g.neck_od, g.flange.map(|f| f.kind)), (114.3, Some(FlangeKind::Wn)), "{to}");
            assert!((g.s_face - g.frame.s_outer - 200.0).abs() < 1e-6, "{to}");
        }
        assert!(nozzle_type(&doc, &r, &tables, "N1", "pipe").is_none());
        // A 6 in nozzle made a coupling takes the largest one there is.
        let d = applied(&doc, &nozzle_type(&doc, &r, &tables, "N3", "coupling").unwrap());
        assert!(matches!(&d.attachment("N3").unwrap().kind, AttachmentKind::Nozzle { nps, .. } if nps == "4"));
    }

    #[test]
    fn a_weld_end_is_bevelled_and_a_flange_takes_the_bevel_away() {
        let (doc, ..) = drum();
        let d = applied(&doc, &weld_end(&doc, "N1").unwrap());
        assert!(matches!(d.attachment("N1").unwrap().kind, AttachmentKind::Nozzle { flange: None, weld_prep: Some(w), .. } if w.angle_deg == 37.5));
        assert!(weld_end(&d, "N1").is_none(), "it is one already");
        let d = applied(&d, &add_flange(&d, "N1", default_flange("4", 150)).unwrap());
        assert!(matches!(d.attachment("N1").unwrap().kind, AttachmentKind::Nozzle { flange: Some(_), weld_prep: None, .. }));
    }

    #[test]
    fn head_nozzles_take_one_level() {
        let (doc, r, tables) = drum();
        let ids: Vec<String> = level_group(&doc, doc.attachment("N2").unwrap()).iter().map(|a| a.id.clone()).collect();
        assert_eq!(ids, ["N2", "N3", "N4"]);
        assert!(level_group(&doc, doc.attachment("N1").unwrap()).is_empty());
        let d = applied(&doc, &level_faces(&doc, &r, &tables, &ids, 3700.0).unwrap().unwrap());
        for id in &ids {
            let g = nozzle::resolve(&d, &r, d.attachment(id).unwrap(), &tables).unwrap();
            assert!((face_level(&d, &g) - 3700.0).abs() < 1e-3, "{id}");
        }
        assert!(level_faces(&d, &r, &tables, &ids, 3700.0).unwrap().is_none(), "level already");
        assert!(level_faces(&doc, &r, &tables, &ids, 3300.0).unwrap_err().contains("sink into the head"));
    }

    #[test]
    fn x_and_y_place_a_head_nozzle() {
        let (doc, ..) = drum();
        // 0° is north, clockwise: N3 is at 120°, east and south.
        let (x, y) = head_xy(&doc.global, doc.attachment("N3").unwrap()).unwrap();
        assert_eq!((x, y), (346.41, -200.0));
        let d = applied(&doc, &set_head_xy(&doc, "N3", -300.0, 400.0).unwrap());
        let a = d.attachment("N3").unwrap();
        assert_eq!(a.frame, Frame::ParallelToAxis { radius_mm: 500.0 });
        assert!((a.angle_deg - 323.130102).abs() < 1e-5, "{}", a.angle_deg);
        assert_eq!(head_xy(&d.global, a), Some((-300.0, 400.0)));
        // The centre: the angle stays.
        let d = applied(&d, &set_head_xy(&d, "N3", 0.0, 0.0).unwrap());
        assert_eq!(d.attachment("N3").unwrap().frame, Frame::ParallelToAxis { radius_mm: 0.0 });
        assert!(head_xy(&doc.global, doc.attachment("N1").unwrap()).is_none());
        // Horizontal: right and up from the left end; 0° is up, 90° to the right.
        let g = Global { orientation: Orientation::Horizontal, ..Global::default() };
        let mut a = doc.attachment("N2").unwrap().clone();
        a.angle_deg = 90.0;
        assert_eq!(head_xy(&g, &a), Some((400.0, 0.0)));
        a.angle_deg = 0.0;
        assert_eq!(head_xy(&g, &a), Some((0.0, 400.0)));
    }
}
