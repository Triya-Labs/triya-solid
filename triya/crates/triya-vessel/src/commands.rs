// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The `vessel.*` commands: upstream `CommandSpec`s registered through the engine's extension
//! slot (`solidcraft_engine::cmd::triya_extra::register(COMMANDS)`, done by the app at startup).
//!
//! The vessel document lives in the design's metadata under [`METADATA_KEY`] (see the crate
//! docs for why). `vessel.regenerate` runs the planned engine commands *inside* its own run,
//! the way upstream's `selection.delete` runs other commands' bodies (`spec.enabled` then
//! `spec.run`, see `crates/engine/src/cmd/delete.rs::sub`): the outer command owns the undo
//! step and the evaluation, so the whole regeneration is one undo step and a failure half-way
//! leaves the design as it was (`Session::execute` restores it). `Session::execute` itself is
//! not used for the nested calls: it would record one undo step per step.

use std::f64::consts::PI;

use serde_json::{Value, json};
use solidcraft_engine::params::{bad, num, str_};
use solidcraft_engine::{CommandSpec, EngineError, Session};

use crate::emit::{CommandCall, substitute};
use crate::model::{AttachmentKind, VesselDoc};
use crate::{VesselError, bom, emit, eval, nozzle, presets, support};

/// The reverse-DNS metadata key of the vessel's marker (see [`crate::storage`]).
pub use crate::storage::METADATA_KEY;

/// Toolbar tab. Upstream's tab names are upper-case (`SOLID`, `SHEET METAL`) and the UI translates
/// them with `tr_label`; the `VESSEL` tab is added to `toolbar::TABS` by the overlay's seam, and its
/// panels ([`PANELS`]) to `toolbar::panels` by another (both one line).
pub const TAB: &str = "VESSEL";

/// The `VESSEL` tab's panels, in ribbon order (PLAN T5.1): CREATE = new vessel and elements,
/// INSERT = attachments, supports and tables, MODIFY = regenerate and change, INSPECT = BOM and
/// inspect. Upstream already translates these headings, so the seam needs no catalog lines.
pub const PANELS: [&str; 4] = ["CREATE", "INSERT", "MODIFY", "INSPECT"];

/// In ribbon order: each panel lists its commands in this order (the first two get buttons).
pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("vessel.new", "New Vessel", new).at(TAB, "CREATE").icon("vessel_new").doc_only().params(
        "doc?: a triya.vessel/1.0 document (or 0.1, upgraded; replaces any vessel in the design); or diameter_mm, thickness_mm, length_mm (a one-cylinder \
         vessel; default 1000 × 10 × 2000), name?; replace?: bool (default false: refused when the design already has a vessel) → doc",
    ),
    crate::place::specs::TEMPLATE_NEW_SPEC,
    crate::place::specs::TEMPLATE_LIST_SPEC,
    crate::samples::specs::SAMPLE_OPEN_SPEC,
    crate::samples::specs::SAMPLE_LIST_SPEC,
    crate::edit::specs::ELEMENT_ADD,
    crate::edit::specs::FLANGE_PAIR_INSERT,
    start("vessel.attachment.add.start", "Add Nozzle or Attachment", attachment_start, "INSERT", "vessel_attachment_add").doc_only(),
    crate::edit::specs::ATTACHMENT_ADD,
    start("vessel.place.start", "Place", place_start, "INSERT", "vessel_place").doc_only(),
    crate::place::specs::PLACE_SPEC,
    crate::edit::specs::SUPPORT_ADD,
    CommandSpec::new("vessel.import_tables", "Import Standard Tables", import_tables).at(TAB, "INSERT").icon("vessel_tables_import").doc_only().params(
        "tables: {flanges?: <flange table>, supports?: <support-preset table>} (the shipped JSON table format, `docs/standards-library.md`; \
         each replaces the design's private table of that kind) | path: a JSON file of that shape (desktop) | clear: true (drops them). \
         Kept in the design, searched before the shipped tables; rows without `verified` count as unverified. At most 60 KiB → private_tables",
    ),
    CommandSpec::new("vessel.regenerate.start", "Regenerate Vessel", regenerate_start).at(TAB, "MODIFY").icon("vessel_regenerate").enabled(has_vessel).params(
        "full?: bool (default false, as for vessel.regenerate). The app window regenerates in the background and takes the vessel in when it \
         is built, as its own Regenerate button does → started: true. Without a window (a script, MCP): vessel.regenerate, with its reply",
    ),
    CommandSpec::new("vessel.regenerate", "Regenerate Vessel and Wait", regenerate).icon("vessel_regenerate").enabled(has_vessel).params(
        "join_nozzles?: bool (default true; false builds every nozzle as its own body without the boolean, a quick look); full?: bool \
         (default false: only the parts whose inputs changed are rebuilt, a moved nozzle taking its host and the nozzles on it; true: \
         all) → rebuilt, kept, removed: [part ids]; steps: [{command, params, reply}], features: [ids] (what it built, kept in the timeline folder `Vessel <id>` → group; only \
         the features of the previous regeneration are deleted first). One undo step. Also writes every dimension as a user parameter \
         V<vessel>_<element>_<field> (mm) → parameters. Nozzles are cut and joined into their host and kept when the host's measured \
         volume matches the reference; otherwise built as a separate body with flags.boolean_failed → nozzles: [{id, built: \
         joined|separate|none, expected_mm3, measured_mm3, warning}]; other attachments are not built yet → warnings. A nozzle that \
         cannot be placed is an error and nothing changes",
    ),
    start("vessel.datum.start", "Change Datum", datum_start, "MODIFY", "vessel_datum").doc_only(),
    crate::edit::specs::DATUM,
    crate::place::specs::MOVE_SPEC,
    crate::place::specs::COPY_SPEC,
    crate::place::specs::PATTERN_SPEC,
    crate::place::specs::MIRROR_SPEC,
    crate::place::specs::RENUMBER_SPEC,
    crate::place::specs::STORAGE_SPEC,
    CommandSpec::new("vessel.set", "Change Vessel", set).at(TAB, "MODIFY").icon("vessel_change").doc_only().params(
        "doc: a whole triya.vessel/1.0 document (0.1 upgraded); or patch: [{op: add|remove|replace|move|copy|test, path: JSON pointer, value?, from?}] \
         (RFC 6902 on the stored document, e.g. replace /elements/1/length_mm; what the vessel panels send); element: {id, …} (added, or \
         replaced by id), attachment: {id, …} (likewise), remove: id (an element or attachment), global: {…} (fields to change); the \
         result is validated before it is stored → doc",
    ),
    crate::place::specs::CHECK_SPEC,
    start("vessel.bom.export.start", "Export BOM", bom_export_start, "INSPECT", "vessel_bom_export").noundo(),
    crate::edit::specs::BOM_EXPORT,
    CommandSpec::new("vessel.bom", "Vessel BOM and Weights", bom_cmd).at(TAB, "INSPECT").icon("vessel_bom").noundo().enabled(has_vessel).params(
        "→ items: [{item, id, body, description, material, qty, basis: measured|measured less nozzles|computed|not built, density_kg_m3, \
         volume_mm3, weight_kg, handbook_kg, handbook (the rule), delta_pct}] (shell elements, nozzle necks and flanges, every support \
         part, any other `Vessel …` body), totals: {empty_kg, operating_kg, test_kg, water_m3, placeholders: [what is not modelled]}, \
         warnings. Weights from the measured bodies (regenerate first) × the material's density; handbook values from the dimensions",
    ),
    start("vessel.weights.start", "Vessel Weights and Centre of Gravity", weights_start, "INSPECT", "vessel_weights").noundo(),
    CommandSpec::new("vessel.weights", "Vessel Weights and Centre of Gravity (Reply)", crate::weights::weights_cmd)
        .icon("vessel_weights")
        .noundo()
        .enabled(has_vessel)
        .params(
            "items?: bool (default false: also every BOM line with its weight, kind and cog_mm) → cases: [{case: empty|operating|test|lifting|bundle, \
             weight_kg, handbook_kg (the same sum from the handbook column), delta_pct, cog_mm: [x,y,z] (model), cog_axial_mm (from the datum, \
             the drawing's elevations), cog_offset_mm: [a,b] (across the axis: x,y vertical; y,z horizontal), unplaced_kg (no centre: not \
             built), parts: [{what, kg}], left_off?: [ids]}], water_m3, contents: [{name, side, level_mm, volume_m3, kg, cog_mm}], insulation \
             (from global.insulation_thickness_mm), warnings. Contents from design_data.contents [{name?, density_kg_m3, level_mm?, side?: \
             shell|tube}] (from the bottom up, each to its level: a vertical vessel's from the datum, a horizontal one's above the inside \
             bottom; absent: full); lifting leaves out fire-proofing, platforms, ladders and design_data.lifting.exclude (include keeps \
             one); bundle: exchangers. Mass and geometry only, no code calculation. Regenerate first",
        ),
    CommandSpec::new("vessel.mto", "Material Take-off", crate::mto::mto_cmd).at(TAB, "INSPECT").icon("vessel_mto").noundo().enabled(has_vessel).params(
        "→ groups: [{group: plates|heads|pipe|tubes|flanges|studs|nuts|gaskets|bars|sections|bulk|other, weight_kg, lines: [{description, \
         material, qty, amount, unit: m²|m|m³|pcs, weight_kg}]}] (plates by material and thickness, net area; pipe and tubes by size, \
         length; flanges by size, rating, type, facing; studs and nuts by size; gaskets; bars and sections by length; concrete and wire \
         mesh by volume), total_kg, bom_measured_kg, shell_plates: [{element, ring, plates, thickness_mm, material, width_mm, length_mm}] \
         (cut sizes, where a plate layout is given), warnings. Weights as vessel.bom (regenerate first)",
    ),
    start("vessel.mto.export.start", "Export Material Take-off", mto_export_start, "INSPECT", "vessel_mto_export").noundo(),
    CommandSpec::new("vessel.mto.export", "Export Material Take-off to a File", crate::mto::mto_export).icon("vessel_mto_export").noundo().enabled(has_vessel).params(
        "format?: csv|xlsx|json (default csv); path?: where to write it (desktop path; in the browser `/downloads/<name>` becomes a download; \
         xlsx needs it) → path, filename, bytes | text, filename; warnings",
    ),
    start("vessel.datasheet.export.start", "Export Datasheet", datasheet_export_start, "INSPECT", "vessel_datasheet_export").noundo(),
    CommandSpec::new("vessel.datasheet.export", "Export Datasheet to a File", crate::datasheet::export_cmd).icon("vessel_datasheet_export").noundo().enabled(has_vessel).params(
        "format?: csv|tsv|json|xlsx (default csv: sections [Vessel], [Design data], [Exchanger] as key, value rows with dotted keys; \
         [Elements], [Nozzles], [Attachments], [Revisions] as tables; [Notes]); path?: where to write it (desktop; `/downloads/<name>` in \
         the browser; xlsx needs it) → path, filename, bytes | text, filename. vessel.datasheet.import reads it back unchanged",
    ),
    CommandSpec::new("vessel.datasheet.import", "Import Datasheet", crate::datasheet::import_cmd).at(TAB, "CREATE").icon("vessel_datasheet_import").doc_only().params(
        "text?: the sheet as CSV or tab-separated text (pasted from Excel) | sheet?: a JSON datasheet {sections: [{name, header, rows}]} or a \
         triya.vessel document | path?: a file (desktop); format?: auto|csv|tsv|json (default auto). With an [Elements] section the sheet \
         is the whole vessel and replaces the design's; without one its rows change the design's vessel (by id: changed fields; a new id \
         added from its kind's defaults). A sheet without sections is a nozzle table (headings Mark, Size, Rating, Elevation, Orientation, \
         Projection, Service, Schedule, Host) → mode: replace|change, id, added, changed, elements, attachments, nozzles. Regenerate after",
    ),
    start("vessel.export.step.start", "Export STEP per Component", step_start, "INSPECT", "vessel_step_export").noundo(),
    CommandSpec::new("vessel.export.step", "Export STEP per Component to a Folder", crate::step::step_cmd).icon("vessel_step_export").noundo().enabled(has_vessel).params(
        "dir: the folder to write in (`/downloads` in the browser: each file a download); by?: component|part (default component: an \
         exchanger's components, or a vessel's shell, nozzles, supports, internals and outfit; part: one file per element or attachment) \
         → by, files: [{group, path, bodies, bytes}]. Regenerate first",
    ),
    CommandSpec::new("vessel.inspect", "Inspect Vessel", inspect).at(TAB, "INSPECT").icon("vessel_inspect").noundo().doc_only().params(
        "→ doc, storage: {store: plugin_data|metadata, legacy, migrated_from, schema}, parts: {id: {fp, features}}, stations: [{id, kind, z_from, z_to, r_from, r_to, thickness, diameter_mm, envelope, tl, half_apex_deg, profile, detail}], \
         extent: {z_min, z_max, tl_bottom, tl_top, tl_to_tl}, warnings (parameter drift included), flags: [{id, boolean_failed, unverified_table}], parameters: \
         [{name, value, unit}], plan: [{command, params}] | plan_error, nozzles: [{id, host, origin, dir, s_inner, s_outer, s_start, s_face, \
         neck_od, neck_wall, pad, bend?, oval?, error?}], generated: [feature ids], group",
    ),
];

pub(crate) fn has_vessel(s: &Session) -> std::result::Result<(), String> {
    if s.doc.metadata.get(METADATA_KEY).is_some() { Ok(()) } else { Err("the design has no vessel (vessel.new first)".into()) }
}

pub use crate::storage::{CHUNK_BYTES, Generated, MAX_CHUNKS, chunk_key};

/// The design's vessel document (either layout), for panels that read it.
pub fn stored_doc(s: &Session) -> solidcraft_engine::Result<VesselDoc> {
    crate::storage::load(s).map(|l| l.doc)
}

/// The stored vessel and what its last regeneration made.
pub(crate) fn load(s: &Session) -> solidcraft_engine::Result<(VesselDoc, Generated)> {
    crate::storage::load(s).map(|l| (l.doc, l.generated))
}

/// Store the vessel (validated) and what was generated, in the layout the design uses.
pub(crate) fn store(s: &mut Session, doc: &VesselDoc, generated: &Generated) -> solidcraft_engine::Result<()> {
    crate::storage::store(s, doc, generated)
}

fn new(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.new";
    if s.doc.metadata.get(METADATA_KEY).is_some() && p.get("replace").and_then(Value::as_bool) != Some(true) {
        return Err(bad(cmd, "the design already has a vessel (vessel.set changes it; replace: true starts over)"));
    }
    let doc = match p.get("doc") {
        Some(v) => VesselDoc::from_value(v)?,
        None => {
            let d = num(p, "diameter_mm").unwrap_or(1000.0);
            let t = num(p, "thickness_mm").unwrap_or(10.0);
            let l = num(p, "length_mm").unwrap_or(2000.0);
            let mut doc = VesselDoc::cylinder("S1", d, t, l);
            doc.title = str_(p, "name").map(str::to_string);
            doc
        }
    };
    clear_generated(s)?;
    store(s, &doc, &Generated::default())?;
    Ok(json!({"doc": doc.to_value()?}))
}

/// Before a new vessel replaces the design's vessel (`replace: true`): delete what the old one's
/// regenerations made, and its timeline folder once that is empty, so the new vessel's features
/// neither sit beside the old bodies nor collide with their names. Features the user added stay.
/// One step of the caller's undo.
pub(crate) fn clear_generated(s: &mut Session) -> solidcraft_engine::Result<()> {
    if !crate::storage::has_vessel(s) {
        return Ok(());
    }
    // A stored vessel that no longer reads has nothing this can trust: leave the timeline.
    let Ok(old) = crate::storage::load(s) else { return Ok(()) };
    let g = old.generated;
    let mut gone: Vec<u64> = g.features.iter().copied().chain(g.parts.values().flat_map(|r| r.features.iter().copied())).collect();
    gone.sort_unstable();
    gone.dedup();
    gone.retain(|f| s.doc.feature(*f).is_some());
    if !gone.is_empty() {
        sub(s, &CommandCall { id: "timeline.delete".into(), params: json!({"features": gone}) })?;
    }
    if let Some(id) = g.group {
        let empty = s.doc.timeline_groups.iter().find(|x| x.id == id).map(|x| x.features.is_empty() && x.joints.is_empty());
        if empty == Some(true) && !s.doc.timeline_groups.iter().any(|x| x.parent == Some(id)) {
            sub(s, &CommandCall { id: "timeline.delete".into(), params: json!({"groups": [id]}) })?;
        }
    }
    Ok(())
}

fn set(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.set";
    let existing = if s.doc.metadata.get(METADATA_KEY).is_some() { Some(load(s)?) } else { None };
    let (mut doc, generated) = match p.get("doc") {
        Some(v) => (VesselDoc::from_value(v)?, existing.map(|(_, g)| g).unwrap_or_default()),
        None => existing.ok_or_else(|| EngineError::Other("the design has no vessel (vessel.new first)".into()))?,
    };
    let mut changed = p.get("doc").is_some();
    if let Some(patch) = p.get("patch") {
        // RFC 6902 on the stored document (after `doc`, before the other keys).
        let patched = crate::patch::apply(&doc.to_value()?, patch).map_err(|e| bad(cmd, e))?;
        doc = VesselDoc::from_value(&patched)?;
        changed = true;
    }
    if let Some(v) = p.get("element") {
        let e: crate::model::Element = serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`element`: {e}")))?;
        match doc.elements.iter_mut().find(|x| x.id == e.id) {
            Some(slot) => *slot = e,
            None => doc.elements.push(e),
        }
        changed = true;
    }
    if let Some(v) = p.get("attachment") {
        let a: crate::model::Attachment = serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("`attachment`: {e}")))?;
        match doc.attachments.iter_mut().find(|x| x.id == a.id) {
            Some(slot) => *slot = a,
            None => doc.attachments.push(a),
        }
        changed = true;
    }
    if let Some(v) = p.get("global") {
        let mut gv = serde_json::to_value(&doc.global).map_err(|e| EngineError::Other(e.to_string()))?;
        match (gv.as_object_mut(), v.as_object()) {
            (Some(into), Some(from)) if from.len() <= 64 => {
                for (k, x) in from {
                    into.insert(k.clone(), x.clone());
                }
            }
            _ => return Err(bad(cmd, "`global` must be an object of fields to change")),
        }
        doc.global = serde_json::from_value(gv).map_err(|e| bad(cmd, format!("`global`: {e}")))?;
        changed = true;
    }
    if let Some(id) = p.get("remove") {
        let id = id.as_str().ok_or_else(|| bad(cmd, "`remove` must be an element or attachment id"))?;
        let n = doc.elements.len() + doc.attachments.len();
        let nozzle_ids: Vec<String> =
            doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. })).map(|a| a.id.clone()).collect();
        doc.elements.retain(|e| e.id != id);
        // With what sits on it, or follows it.
        doc.attachments.retain(|a| {
            let on_it = a.host == id
                && matches!(a.kind, AttachmentKind::Nozzle { .. })
                && !doc.elements.iter().any(|e| e.id == a.host)
                && nozzle_ids.iter().any(|n| n == id);
            let follows = matches!(&a.kind, AttachmentKind::SkirtOpening { nozzle: Some(n), .. } if n == id);
            a.id != id && !on_it && !follows
        });
        if doc.elements.len() + doc.attachments.len() == n {
            return Err(bad(cmd, format!("no element or attachment `{id}`")));
        }
        changed = true;
    }
    if !changed {
        return Err(bad(cmd, "give `doc`, `patch`, `element`, `attachment`, `global` or `remove`"));
    }
    doc.validate()?;
    store(s, &doc, &generated)?;
    Ok(json!({"doc": doc.to_value()?}))
}

fn pad_json(p: &nozzle::PadGeom) -> Value {
    json!({"od": p.od, "thickness": p.thickness, "halves": p.halves, "tell_tale_mm": p.tell_tale})
}

fn station_json(st: &eval::Station) -> Value {
    let profile = match st.profile {
        eval::Profile::Straight => json!({"type": "straight"}),
        eval::Profile::Conical { knuckle_from, knuckle_to } => json!({"type": "conical", "knuckle_from": knuckle_from, "knuckle_to": knuckle_to}),
        eval::Profile::Head { side, sf, dish, shape } => {
            let side = match side {
                eval::HeadSide::CrownAtStart => "crown_at_start",
                eval::HeadSide::CrownAtEnd => "crown_at_end",
            };
            let shape = match shape {
                eval::HeadShape::Torispherical { crown_r, knuckle_r } => json!({"type": "torispherical", "crown_r": crown_r, "knuckle_r": knuckle_r}),
                eval::HeadShape::Ellipsoidal => json!({"type": "ellipsoidal"}),
            };
            json!({"type": "head", "side": side, "sf": sf, "dish": dish, "shape": shape})
        }
    };
    let detail = match st.detail {
        eval::Detail::None => Value::Null,
        eval::Detail::Flange(f) => json!({
            "type": "flange", "od": f.od, "bolt_circle": f.bolt_circle, "bolt_count": f.bolt_count, "bolt_hole": f.bolt_hole,
            "thickness": f.thickness, "hub_od": f.hub_od, "hub_len": f.hub_len, "gap": f.gap, "hub_at_start": f.hub_at_start,
        }),
        eval::Detail::BaseRing { id, od, thickness } => json!({"type": "base_ring", "id": id, "od": od, "thickness": thickness}),
    };
    json!({
        "id": st.id, "kind": st.kind, "z_from": st.z_from, "z_to": st.z_to, "r_from": st.r_from, "r_to": st.r_to,
        "thickness": st.thickness, "diameter_mm": st.diameter_mm, "envelope": st.envelope, "tl": st.tl,
        "half_apex_deg": st.half_apex_deg, "profile": profile, "detail": detail,
    })
}

/// `vessel.bom`: the items ([`crate::weights::collect`]), the weight totals and the plate list.
pub(crate) fn bom_cmd(s: &mut Session, _p: &Value) -> solidcraft_engine::Result<Value> {
    let c = crate::weights::collect(s)?;
    let w = crate::weights::cases(&c);
    let mut warnings = c.warnings.clone();
    let (doc, r) = (&c.doc, &c.r);
    let empty = w.case("empty").map_or(0.0, |k| k.weight_kg);
    let test = w.case("test").map_or(empty, |k| k.weight_kg);
    // An operating weight stated in the design data wins on the drawing, as before.
    let operating = doc.design_data.operating_weight_kg.unwrap_or_else(|| w.case("operating").map_or(empty, |k| k.weight_kg));
    let mut placeholders = vec!["test weight: empty + the vessel full of water (1000 kg/m³) less the metal inside it".to_string()];
    if doc.design_data.operating_weight_kg.is_none() && doc.design_data.contents.is_empty() {
        placeholders.push("operating weight: the vessel document has no contents, so the empty weight (plus any insulation)".to_string());
    }
    // The plate list (Plan-2 D1.1): each ring's plates, cut size from the mean diameter.
    let (rings, _, _, layout_warnings) = crate::shapes::plate_layout(doc, r);
    warnings.extend(layout_warnings);
    let plates: Vec<Value> = rings
        .iter()
        .map(|p| {
            let t = r.station(&p.element).map_or(0.0, |st| st.thickness);
            let mean_d = p.r_from + p.r_to - t;
            json!({"element": p.element, "ring": p.ring, "plates": p.plates, "thickness_mm": t,
                "width_mm": bom::round2(p.z_to - p.z_from), "length_mm": bom::round2(PI * mean_d / f64::from(p.plates.max(1))),
                "long_seams_deg": p.seams_deg})
        })
        .collect();
    let mut totals = json!({"empty_kg": bom::round2(empty), "operating_kg": bom::round2(operating), "test_kg": bom::round2(test),
        "water_m3": (w.water_mm3 * 1e-9 * 1e4).round() / 1e4, "placeholders": placeholders});
    for k in ["lifting", "bundle"] {
        if let Some(case) = w.case(k) {
            totals[format!("{k}_kg")] = json!(bom::round2(case.weight_kg));
        }
    }
    if let Some(cog) = w.case("empty").and_then(|k| k.cog) {
        totals["empty_cog_mm"] = json!(cog.map(bom::round2));
    }
    Ok(json!({
        "items": c.items.iter().enumerate().map(|(i, it)| it.to_json(i + 1)).collect::<Vec<_>>(),
        "totals": totals,
        "plates": plates,
        "warnings": warnings,
    }))
}

/// Rows and sources of the design's private tables.
fn private_summary(s: &Session) -> Value {
    let Some(v) = s.doc.metadata.get(presets::TABLES_KEY) else { return Value::Null };
    let mut out = json!({});
    for k in ["flanges", "supports"] {
        if let Some(t) = v.get(k) {
            out[k] = json!({"source": t.get("source"), "rows": t.get("rows").and_then(Value::as_array).map_or(0, Vec::len)});
        }
    }
    out
}

fn import_tables(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.import_tables";
    let clear = p.get("clear").and_then(Value::as_bool) == Some(true);
    let given = match (p.get("tables"), str_(p, "path")) {
        (Some(t), None) => Some(t.clone()),
        (None, Some(path)) => {
            let meta = std::fs::metadata(path).map_err(|e| bad(cmd, format!("`{path}`: {e}")))?;
            if meta.len() > presets::MAX_TABLES_BYTES as u64 * 4 {
                return Err(bad(cmd, format!("`{path}` is {} KiB; at most 240 KiB of JSON", meta.len() / 1024)));
            }
            let text = std::fs::read_to_string(path).map_err(|e| bad(cmd, format!("`{path}`: {e}")))?;
            Some(serde_json::from_str::<Value>(&text).map_err(|e| bad(cmd, format!("`{path}`: {e}")))?)
        }
        (Some(_), Some(_)) => return Err(bad(cmd, "give `tables` or `path`, not both")),
        (None, None) if clear => None,
        (None, None) => return Err(bad(cmd, "give `tables`, `path` or `clear: true`")),
    };
    let mut next = if clear { json!({}) } else { s.doc.metadata.get(presets::TABLES_KEY).cloned().unwrap_or_else(|| json!({})) };
    if let Some(given) = given {
        let o = given.as_object().ok_or_else(|| bad(cmd, "`tables` must be {flanges?, supports?}"))?;
        if o.is_empty() {
            return Err(bad(cmd, "`tables` names no table"));
        }
        for (k, t) in o {
            if k != "flanges" && k != "supports" {
                return Err(bad(cmd, format!("`tables` holds `flanges` and `supports`, not `{k}`")));
            }
            next[k] = t.clone();
        }
    }
    let text = serde_json::to_string(&next).map_err(|e| EngineError::Other(e.to_string()))?;
    if text.len() > presets::MAX_TABLES_BYTES {
        return Err(bad(cmd, format!("the private tables are {} KiB; a design keeps at most 60 KiB", text.len() / 1024)));
    }
    // Every row is checked before anything is stored.
    presets::with_private(triya_stdlib::TableSet::embedded().map_err(VesselError::from)?, &next).map_err(|e| bad(cmd, e.to_string()))?;
    let mut meta = s.doc.metadata.clone();
    if next.as_object().is_some_and(serde_json::Map::is_empty) {
        meta.remove(presets::TABLES_KEY);
    } else {
        meta.set(solidcraft_engine::doc::metadata::Owner::Design, presets::TABLES_KEY, next)
            .map_err(|e| bad(cmd, format!("cannot keep the tables: {e}")))?;
    }
    if meta != s.doc.metadata {
        s.doc_mut().metadata = meta;
    }
    Ok(json!({"private_tables": private_summary(s)}))
}

fn inspect(s: &mut Session, _p: &Value) -> solidcraft_engine::Result<Value> {
    let loaded = crate::storage::load(s)?;
    let storage =
        json!({"store": loaded.store.name(), "legacy": loaded.legacy, "migrated_from": loaded.migrated_from, "schema": crate::model::SCHEMA});
    let (mut doc, generated) = (loaded.doc, loaded.generated);
    let tables = presets::tables(s)?;
    let (applied, preset_warnings) = presets::apply(&mut doc, &tables, presets::private_support_tables(s))?;
    let flags: Vec<Value> = doc
        .attachments
        .iter()
        .filter(|a| a.flags != crate::model::Flags::default())
        .map(|a| json!({"id": a.id, "boolean_failed": a.flags.boolean_failed, "unverified_table": a.flags.unverified_table}))
        .collect();
    let mut out = json!({
        "doc": doc.to_value()?, "flags": flags,
        "generated": generated.features, "group": generated.group,
        "stations": [], "plan": null, "plan_error": null, "warnings": [], "parameters": [], "nozzles": [], "supports": [],
        "presets": applied.iter().map(presets::Applied::to_json).collect::<Vec<_>>(),
        "private_tables": private_summary(s),
        "storage": storage,
        "parts": generated.parts.iter().map(|(id, p)| (id.clone(), json!({"fp": format!("{:016x}", p.fp), "features": p.features}))).collect::<serde_json::Map<_, _>>(),
    });
    match eval::resolve_with(&doc, &tables) {
        Ok(r) => {
            out["stations"] = r.stations.iter().map(station_json).collect();
            out["extent"] = json!({"z_min": r.z_min, "z_max": r.z_max, "tl_bottom": r.tl_bottom, "tl_top": r.tl_top, "tl_to_tl": r.tl_to_tl()});
            let emitted = emit::parameters(&doc.id, &r);
            // A parameter the user changed in the table no longer matches the document; the next
            // regenerate rewrites it (`vessel-schema.md` §6).
            let table = sub(s, &CommandCall { id: "parameters.list".into(), params: json!({"filter": "user"}) }).unwrap_or(Value::Null);
            let mut warnings = r.warnings.clone();
            warnings.extend(preset_warnings.iter().cloned());
            for row in table.get("parameters").and_then(Value::as_array).into_iter().flatten() {
                let (Some(name), Some(value)) = (row.get("name").and_then(Value::as_str), row.get("value").and_then(Value::as_f64)) else { continue };
                if let Some(p) = emitted.iter().find(|p| p.name == name)
                    && (p.value - value).abs() > 1e-6 * p.value.abs().max(1.0)
                {
                    warnings
                        .push(format!("parameter `{name}` is {value} in the design but {} in the vessel (the next regenerate rewrites it)", p.value));
                }
            }
            out["warnings"] = json!(warnings);
            out["parameters"] = emitted.into_iter().map(|p| json!({"name": p.name, "value": p.value, "unit": p.unit})).collect();
            match emit::plan(&r) {
                Ok(p) => out["plan"] = p.into_iter().map(|c| json!({"command": c.id, "params": c.params})).collect(),
                Err(e) => out["plan_error"] = json!(e.to_string()),
            }
            out["nozzles"] = doc
                .attachments
                .iter()
                .filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .map(|a| match nozzle::resolve(&doc, &r, a, &tables) {
                    Ok(g) => json!({
                        "bend": g.bend.as_ref().map(|b| json!({"angle_deg": b.angle_deg, "radius": b.radius, "corner": g.frame.at(b.s_corner),
                            "s_corner": b.s_corner, "dir": b.tip.frame.dir, "run_start": b.tip.frame.s_outer, "run_face": b.tip.s_face})),
                        "oval": g.oval.map(|o| json!({"long": g.neck_id(), "short": g.neck_id() - 2.0 * o.less, "long_dir": o.long})),
                        "id": g.id, "host": g.host, "origin": g.frame.origin, "dir": g.frame.dir, "s_inner": g.frame.s_inner,
                        "s_outer": g.frame.s_outer, "s_start": g.s_start, "s_face": g.s_face, "neck_od": g.neck_od, "neck_wall": g.neck_wall,
                        "pad": g.pad.as_ref().map(pad_json),
                        "bevel": g.bevel.as_ref().map(|b| json!({"angle_deg": b.angle_deg, "land_mm": b.land, "depth_mm": b.depth()})), "manway": g.manway, "davit": g.davit,
                        "s_neck_end": g.s_neck_end, "flange": g.tip().flange.map(|f| json!({"kind": f.kind.code(), "od": f.od, "bolt_circle": f.bolt_circle,
                            "bolt_count": f.bolt_count, "bolt_hole": f.bolt_hole, "thickness": f.thickness, "hub_od": f.hub_od, "rf_d": f.rf_d, "rf_h": f.rf_h,
                            "integral": f.integral, "lap": f.lap, "bolt_d": f.bolt_d, "tapped": f.tapped, "first_hole_deg": f.first_hole_deg,
                            "groove": f.groove.map(|(p, d, w)| json!({"pitch_d": p, "depth": d, "width": w}))})),
                        "neck_top_od": g.neck_top_od, "pipe_od": g.pipe_od,
                        "hub": g.hub.map(|(s0, s1)| json!({"height": s0 - g.frame.s_outer, "taper": s1 - s0})), "socket": g.socket.map(|(d, h)| json!({"d": d, "depth": h})),
                        "lap": g.lap.map(|(d, t)| json!({"d": d, "thickness": t})), "fitting": g.fitting,
                        "extra_pads": g.extra_pads.iter().map(pad_json).collect::<Vec<_>>(),
                        "warnings": g.warnings,
                    }),
                    Err(e) => json!({"id": a.id, "error": e.to_string()}),
                })
                .collect();
            out["supports"] = doc
                .attachments
                .iter()
                .filter(|a| !matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .map(|a| match support::resolve(&doc, &r, a, &tables) {
                    Ok(g) => json!({
                        "id": g.id, "kind": g.kind, "host": g.host, "volume_mm3": g.volume(), "warnings": g.warnings,
                        "parts": g.parts.iter().map(|p| json!({"name": p.name, "what": p.what, "volume_mm3": p.volume})).collect::<Vec<_>>(),
                    }),
                    Err(e) => json!({"id": a.id, "kind": a.kind.name(), "error": e.to_string()}),
                })
                .collect();
            // The gaskets, bolting, covers, internals and vortex breakers (Plan-2 D1.3–D1.5).
            let geoms: Vec<nozzle::NozzleGeom> = doc
                .attachments
                .iter()
                .filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
                .filter_map(|a| nozzle::resolve(&doc, &r, a, &tables).ok())
                .collect();
            match crate::detail::resolve_all(&doc, &r, &tables, &geoms) {
                Ok((details, warnings)) => {
                    out["details"] = details
                        .iter()
                        .map(|g| json!({
                            "id": g.id, "kind": g.kind, "host": g.host, "warnings": g.warnings,
                            "parts": g.parts.iter().map(|p| json!({"name": p.name, "what": p.what, "volume_mm3": p.volume, "copies": p.copies})).collect::<Vec<_>>(),
                        }))
                        .collect();
                    out["detail_warnings"] = json!(warnings);
                }
                Err(e) => out["details_error"] = json!(e.to_string()),
            }
        }
        Err(e) => out["plan_error"] = json!(e.to_string()),
    }
    Ok(out)
}

/// Run another command's body inside this one (the outer command owns the undo step), the way
/// upstream's `selection.delete` does.
pub(crate) fn sub(s: &mut Session, call: &CommandCall) -> solidcraft_engine::Result<Value> {
    let spec = solidcraft_engine::find_command(&call.id).ok_or_else(|| EngineError::UnknownCommand(call.id.clone()))?;
    (spec.enabled)(s).map_err(|why| EngineError::Disabled(spec.id.to_string(), why))?;
    let r = (spec.run)(s, &call.params)?;
    if call.id == "solid.coil" {
        number_in_kernel_order(s);
    }
    s.refresh();
    Ok(r)
}

/// Number the faces of the coil just made in the kernel's order, not by their place. By place, two
/// turns' faces level with each other are told apart on a mesh of the whole coil at 0.01 mm (v0.78's
/// `naming::PieceCentres`): millions of triangles and 14 s in the browser, each time a changed coil
/// is saved or sent back by the worker. A coil is one screw sweep, whose faces the kernel always
/// gives in the same order. The setting is SolidCraft's own, saved in the design and followed by
/// unmodified SolidCraft, so a face has the same name in both.
fn number_in_kernel_order(s: &mut Session) {
    if let Some(coil) = s.doc_mut().features.last_mut() {
        coil.kernel_piece_order = true;
    }
}

/// The timeline folder name the vessel's features are kept in.
pub fn group_name(doc: &VesselDoc) -> String {
    format!("Vessel {}", doc.id)
}

/// How far the running `vessel.regenerate` has got, for a progress bar: the shell, then each
/// nozzle and support, then the parameters. One regeneration at a time is what a UI shows; the
/// counters are process-wide. The web app's worker, which shares no memory with the page, sends
/// each stage on ([`progress::listen`]) and the page shows what it receives ([`progress::show`]).
pub mod progress {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    static DONE: AtomicUsize = AtomicUsize::new(0);
    static TOTAL: AtomicUsize = AtomicUsize::new(0);
    static LABEL: Mutex<String> = Mutex::new(String::new());
    static LISTENER: OnceLock<fn(usize, usize, &str)> = OnceLock::new();
    /// Longest label shown.
    const MAX_LABEL: usize = 200;

    /// `(stages done, stages in all, what is being built)`; `(0, 0, "")` before the first.
    pub fn get() -> (usize, usize, String) {
        let label = LABEL.lock().map(|l| l.clone()).unwrap_or_default();
        (DONE.load(Ordering::Relaxed), TOTAL.load(Ordering::Relaxed), label)
    }

    /// Call `f` at each stage from now on (once a process; a second listener is ignored).
    pub fn listen(f: fn(usize, usize, &str)) {
        let _ = LISTENER.set(f);
    }

    /// Show a stage another instance of the app reached.
    pub fn show(done: usize, total: usize, label: &str) {
        let label: String = label.chars().take(MAX_LABEL).collect();
        store(done.min(total), total, &label);
    }

    pub(crate) fn set(done: usize, total: usize, label: &str) {
        store(done, total, label);
        if let Some(f) = LISTENER.get() {
            f(done, total, label);
        }
    }

    fn store(done: usize, total: usize, label: &str) {
        DONE.store(done, Ordering::Relaxed);
        TOTAL.store(total, Ordering::Relaxed);
        if let Ok(mut l) = LABEL.lock() {
            label.clone_into(&mut l);
        }
    }
}

fn regenerate(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    // Built already, by the web app's worker (see `ahead`): take it in.
    if let Some(reply) = crate::ahead::take(s, "vessel.regenerate", p) {
        return Ok(reply);
    }
    let r = regenerate_inner(s, p);
    crate::regen::cancel::clear();
    r
}

/// The app window's part in `vessel.regenerate.start`: a window that regenerates beside itself says
/// so ([`window::attach`]) and takes the requests the ribbon's button leaves ([`window::take`]).
/// `vessel.regenerate` itself always builds before it returns, which a script counts on.
pub mod window {
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

    static ATTACHED: AtomicBool = AtomicBool::new(false);
    /// 0: none; 1: regenerate; 2: rebuild every part.
    static ASKED: AtomicU8 = AtomicU8::new(0);

    pub fn attach() {
        ATTACHED.store(true, Ordering::Relaxed);
        ASKS.with_borrow_mut(|asks| {
            asks.get_or_insert_default();
        });
    }

    /// What a ribbon button leaves to the window because its command needs an answer first (where
    /// to write a file, which datum) or takes what is selected there: run bare, such a command only
    /// says which parameter is missing.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Ask {
        AddAttachment,
        Place,
        Datum,
        ExportBom,
        ExportMto,
        ExportDatasheet,
        ExportStep,
        ExportDrawing,
        Weights,
    }

    thread_local! {
        /// The requests left on the window's thread, where the ribbon's commands run too; `None` on
        /// a thread with no window (a worker's commands run there and then).
        static ASKS: std::cell::RefCell<Option<Vec<Ask>>> = const { std::cell::RefCell::new(None) };
    }

    /// The next request, oldest first.
    pub fn take_ask() -> Option<Ask> {
        ASKS.with_borrow_mut(|asks| asks.as_mut().filter(|a| !a.is_empty()).map(|a| a.remove(0)))
    }

    /// Leave `what` to the window; false when there is none, or the caller gave parameters (a
    /// script that says what it wants).
    pub fn leave(what: Ask, params: &serde_json::Value) -> bool {
        let bare = params.is_null() || params.as_object().is_some_and(serde_json::Map::is_empty);
        bare && ASKS.with_borrow_mut(|asks| {
            let Some(asks) = asks.as_mut() else { return false };
            if asks.len() < 16 && !asks.contains(&what) {
                asks.push(what);
            }
            true
        })
    }

    /// The regeneration asked for since the last call: whether every part is rebuilt.
    pub fn take() -> Option<bool> {
        match ASKED.swap(0, Ordering::Relaxed) {
            0 => None,
            n => Some(n == 2),
        }
    }

    /// Leave it to the window; false when there is none.
    pub(super) fn ask(full: bool) -> bool {
        let attached = ATTACHED.load(Ordering::Relaxed);
        if attached {
            ASKED.fetch_max(if full { 2 } else { 1 }, Ordering::Relaxed);
        }
        attached
    }
}

/// A ribbon button's command: left to the window ([`window::Ask`]), else the command itself.
macro_rules! starts {
    ($($name:ident, $ask:ident, $run:path;)*) => {
        $(pub(crate) fn $name(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
            if window::leave(window::Ask::$ask, p) { Ok(json!({"started": true})) } else { $run(s, p) }
        })*
    };
}

starts! {
    attachment_start, AddAttachment, crate::edit::attachment_add;
    place_start, Place, crate::place::place_cmd;
    datum_start, Datum, crate::edit::datum;
    bom_export_start, ExportBom, crate::edit::bom_export;
    mto_export_start, ExportMto, crate::mto::mto_export;
    datasheet_export_start, ExportDatasheet, crate::datasheet::export_cmd;
    step_start, ExportStep, crate::step::step_cmd;
    weights_start, Weights, crate::weights::weights_cmd;
}

/// The help of a `.start` command.
const START: &str = "In the app window, without parameters: the window asks for what is missing (a file, a choice) or takes what is selected there \
     → started: true. With parameters, or without a window (a script, MCP): the command of the same name without `.start`, with its reply";

const fn start(
    id: &'static str,
    label: &'static str,
    run: fn(&mut Session, &Value) -> solidcraft_engine::Result<Value>,
    panel: &'static str,
    icon: &'static str,
) -> CommandSpec {
    CommandSpec::new(id, label, run).at(TAB, panel).icon(icon).enabled(has_vessel).params(START)
}

fn regenerate_start(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    if window::ask(flag(p, "full", false)?) { Ok(json!({"started": true})) } else { regenerate(s, p) }
}

fn flag(p: &Value, key: &str, default: bool) -> solidcraft_engine::Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(bad("vessel.regenerate", format!("`{key}` must be true or false"))),
    }
}

fn cancelled() -> solidcraft_engine::Result<()> {
    if crate::regen::cancel::requested() { Err(EngineError::Other("vessel.regenerate: cancelled".into())) } else { Ok(()) }
}

/// Whether the user parameter `name` already holds this value, unit and comment.
fn parameter_current(s: &Session, p: &emit::Param) -> bool {
    s.doc.params.iter().any(|q| {
        q.name == p.name
            && q.unit == p.unit
            && q.comment == p.comment
            && q.expr.trim().parse::<f64>().is_ok_and(|v| v == p.value || (v - p.value).abs() <= 1e-12 * p.value.abs().max(1.0))
    })
}

fn regenerate_inner(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    // `join_nozzles: false` builds every nozzle as its own body without trying the boolean, for a
    // quick look (T7.2); `full: true` rebuilds every part even when nothing it is built from
    // changed (Plan-2 B.4).
    let join_nozzles = flag(p, "join_nozzles", true)?;
    let full = flag(p, "full", false)?;
    let (mut doc, previous) = load(s)?;
    let tables = presets::tables(s)?;
    // Presets first: an attachment with a `size_key` takes its row's fields (private table
    // first), so importing a table changes what is built.
    let (applied, preset_warnings) = presets::apply(&mut doc, &tables, presets::private_support_tables(s))?;
    let resolved = eval::resolve_with(&doc, &tables)?;
    // Every nozzle is placed before anything is built: a nozzle that cannot be placed is an
    // error in the document, and the design stays as it was.
    let mut nozzles = Vec::new();
    for a in &doc.attachments {
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            nozzles.push(nozzle::resolve(&doc, &resolved, a, &tables)?);
        }
    }
    // A nozzle on a nozzle is cut into that one: after it.
    nozzles.sort_by_key(|g| doc.element(&g.host).is_none());
    // Likewise every support and detail; a kind not built yet is reported.
    let mut supports = Vec::new();
    let mut pending = Vec::new();
    for a in &doc.attachments {
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            continue;
        }
        match support::resolve(&doc, &resolved, a, &tables) {
            Ok(g) => supports.push(g),
            Err(VesselError::NotSupportedYet(what)) => pending.push(format!("attachment `{}` ({}): not built yet ({what})", a.id, a.kind.name())),
            Err(e) => return Err(e.into()),
        }
    }
    // Gaskets, bolting, covers, internals (Plan-2 D1.3–D1.5): separate bodies, built as supports.
    let (details, detail_pending) = crate::detail::resolve_all(&doc, &resolved, &tables, &nozzles)?;
    supports.extend(details);
    pending.extend(detail_pending);
    // Every part and its fingerprint (see `regen`).
    let mut plans: Vec<crate::regen::PartPlan> = Vec::new();
    let mut element_plans: std::collections::BTreeMap<String, crate::regen::ElementPlan> = std::collections::BTreeMap::new();
    let mut steps_planned = 0usize;
    for st in &resolved.stations {
        let plan = crate::regen::element(&doc, &resolved, st)?;
        steps_planned += plan.calls.len() + plan.extra.len();
        if steps_planned > emit::MAX_STEPS {
            return Err(VesselError::Invalid(format!("the plan exceeds {} steps", emit::MAX_STEPS)).into());
        }
        plans.push(crate::regen::PartPlan { id: st.id.clone(), fp: plan.fp, host: None });
        element_plans.insert(st.id.clone(), plan);
    }
    let fp_of = |plans: &[crate::regen::PartPlan], id: &str| plans.iter().find(|p| p.id == id).map_or(0, |p| p.fp);
    for g in &nozzles {
        let fp = crate::regen::nozzle(g, join_nozzles, fp_of(&plans, &g.host));
        plans.push(crate::regen::PartPlan { id: g.id.clone(), fp, host: Some(g.host.clone()) });
    }
    for g in &supports {
        plans.push(crate::regen::PartPlan { id: g.id.clone(), fp: crate::regen::fingerprint(&["support", &format!("{g:?}")]), host: None });
    }
    let alive = |f: u64| s.doc.feature(f).is_some();
    let keep = crate::regen::keep(&previous.parts, &plans, full, &alive);
    // What goes: the features of every part not kept, and anything a regeneration before
    // part records (the beta) made. A feature the user added, even inside the vessel's folder,
    // stays.
    let covered: std::collections::BTreeSet<u64> = previous.parts.values().flat_map(|r| r.features.iter().copied()).collect();
    let mut stale: Vec<u64> = Vec::new();
    for (id, rec) in &previous.parts {
        if !keep.contains(id) {
            stale.extend(rec.features.iter().copied());
        }
    }
    stale.extend(previous.features.iter().copied().filter(|f| !covered.contains(f)));
    stale.sort_unstable();
    stale.dedup();
    stale.retain(|f| s.doc.feature(*f).is_some());
    if !stale.is_empty() {
        sub(s, &CommandCall { id: "timeline.delete".into(), params: json!({"features": stale}) })?;
    }
    let rebuild = |id: &str| !keep.contains(id);
    let to_build = plans.iter().filter(|p| rebuild(&p.id)).count();
    let stages = to_build + 2;
    let mut stage = 0;
    progress::set(stage, stages, "shell");
    let mut steps: Vec<Value> = Vec::new();
    let mut features: Vec<u64> = Vec::new();
    let mut parts: std::collections::BTreeMap<String, crate::storage::PartRecord> = std::collections::BTreeMap::new();
    let mut rebuilt: Vec<String> = Vec::new();
    let fp_now = |id: &str| plans.iter().find(|p| p.id == id).map_or(0, |p| p.fp);
    let mut warnings: Vec<String> = resolved.warnings.clone();
    warnings.extend(preset_warnings);
    let mut extra_params = Vec::new();
    // Supports and details first: one body per part, placed against the shell, never joined to
    // it, so nothing they make depends on the shells. Built before them they stay ahead of every
    // shell and nozzle in the timeline, and a rebuilt shell (a moved nozzle) does not replay them
    // (Plan-2 D1: a hollow limpet coil takes over a second a turn to sweep).
    let mut built_supports = Vec::new();
    for g in &supports {
        let kept = previous.parts.get(&g.id).filter(|_| !rebuild(&g.id));
        let report = match kept {
            Some(rec) => {
                parts.insert(g.id.clone(), rec.clone());
                rec.report.clone()
            }
            None => {
                cancelled()?;
                stage += 1;
                progress::set(stage, stages, &format!("{} {}", g.kind, g.id));
                let mut f = Vec::new();
                let report = build_support(s, g, &mut f, &mut steps);
                features.extend(f.iter().copied());
                parts.insert(g.id.clone(), crate::storage::PartRecord { fp: fp_now(&g.id), features: f, joined_to: None, report: report.clone() });
                rebuilt.push(g.id.clone());
                if let Some(a) = doc.attachments.iter_mut().find(|a| a.id == g.id) {
                    a.flags.boolean_failed = report.get("built").and_then(Value::as_str) != Some("built");
                    let preset = applied.iter().find(|p| p.id == g.id);
                    a.flags.unverified_table = g.unverified_table || preset.is_some_and(|p| !p.verified.is_trusted());
                }
                report
            }
        };
        if let Some(pr) = applied.iter().find(|p| p.id == g.id).filter(|p| !p.verified.is_trusted()) {
            warnings.push(format!("attachment `{}`: preset {} is {:?} in its table", g.id, pr.row, pr.verified));
        }
        warnings.extend(g.warnings.iter().cloned());
        if let Some(w) = report.get("warning").and_then(Value::as_str) {
            warnings.push(w.to_string());
        }
        extra_params.extend(g.params.iter().cloned());
        built_supports.push(report);
    }
    for st in &resolved.stations {
        if !rebuild(&st.id) {
            if let Some(rec) = previous.parts.get(&st.id) {
                warnings.extend(rec.report.get("warning").and_then(Value::as_str).map(str::to_string));
                parts.insert(st.id.clone(), rec.clone());
            }
            continue;
        }
        cancelled()?;
        stage += 1;
        progress::set(stage, stages, &format!("element {}", st.id));
        let mut f = Vec::new();
        let mut report = Value::Null;
        if let Some(plan) = element_plans.get(&st.id) {
            run_calls(s, &plan.calls, &mut f, &mut steps)?;
            if !plan.extra.is_empty() {
                let mut trial = s.scratch();
                let (mut f2, mut st2) = (Vec::new(), Vec::new());
                match run_calls(&mut trial, &plan.extra, &mut f2, &mut st2).and_then(|()| s.accept_computed(trial)) {
                    Ok(()) => {
                        f.extend(f2);
                        steps.extend(st2);
                    }
                    // Kept with the element, so it is said again until the element changes.
                    Err(e) => {
                        let warning = format!("element `{}` stays without its holes: {e}", st.id);
                        report = json!({"warning": warning});
                        warnings.push(warning);
                    }
                }
            }
        }
        // A sketch left open by a failed plan would be odd; the plan closes its own.
        s.active_sketch = None;
        features.extend(f.iter().copied());
        parts.insert(st.id.clone(), crate::storage::PartRecord { fp: fp_now(&st.id), features: f, joined_to: None, report });
        rebuilt.push(st.id.clone());
    }
    // Nozzles, one at a time, each tried on a scratch copy and kept only when the kernel's
    // result measures as expected; otherwise built as separate bodies and flagged.
    let mut built_nozzles = Vec::new();
    for mut g in nozzles {
        let Some(host) = resolved.station(&g.host) else { continue };
        let kept = previous.parts.get(&g.id).filter(|_| !rebuild(&g.id));
        let report = match kept {
            Some(rec) => {
                parts.insert(g.id.clone(), rec.clone());
                rec.report.clone()
            }
            None => {
                cancelled()?;
                stage += 1;
                progress::set(stage, stages, &format!("nozzle {}", g.id));
                let mut f = Vec::new();
                let apart = |name: &str| {
                    parts.iter().any(|(id, p)| {
                        name == nozzle::body_name(id, "neck (separate)") && p.report.get("built").and_then(Value::as_str) == Some("separate")
                    })
                };
                let into = nozzle::body_of_host(&doc, &resolved, &g.host, &apart);
                let report = build_nozzle(s, &doc, &resolved, host, &into, &mut g, join_nozzles, &mut f, &mut steps);
                let joined_to = (report.get("built").and_then(Value::as_str) == Some("joined")).then(|| g.host.clone());
                features.extend(f.iter().copied());
                parts.insert(g.id.clone(), crate::storage::PartRecord { fp: fp_now(&g.id), features: f, joined_to, report: report.clone() });
                rebuilt.push(g.id.clone());
                if let Some(a) = doc.attachments.iter_mut().find(|a| a.id == g.id) {
                    let flange_ok = report.get("flange").is_none_or(|f| f == "built") && report.get("run").is_none_or(|f| f == "built");
                    let built = report.get("built").and_then(Value::as_str);
                    // Not joined on request is not a failure.
                    a.flags.boolean_failed = !(built == Some("joined") || (!join_nozzles && built == Some("separate"))) || !flange_ok;
                    a.flags.unverified_table = g.unverified_table;
                }
                report
            }
        };
        warnings.extend(g.warnings.iter().cloned());
        if let Some(a) = doc.attachments.iter().find(|a| a.id == g.id) {
            extra_params.extend(nozzle::parameters(&doc.id, &doc.global, a, &g));
        }
        for key in ["warning", "run_warning", "flange_warning"] {
            if let Some(w) = report.get(key).and_then(Value::as_str) {
                warnings.push(w.to_string());
            }
        }
        built_nozzles.push(report);
    }
    // Commands of crates above this one, run once everything is built (an exchanger's stacked
    // units, Plan-2 E1). What they make belongs to no part, so the next regeneration deletes it
    // first and they run again; a failure is a warning.
    for planned in crate::ext::post(s, &doc, &resolved) {
        let outcome = planned.map_err(|e| e.to_string()).and_then(|calls| {
            if calls.is_empty() {
                return Ok((Vec::new(), Vec::new()));
            }
            cancelled().map_err(|e| e.to_string())?;
            let mut trial = s.scratch();
            let (mut f, mut st) = (Vec::new(), Vec::new());
            run_calls(&mut trial, &calls, &mut f, &mut st).and_then(|()| s.accept_computed(trial)).map(|()| (f, st)).map_err(|e| e.to_string())
        });
        match outcome {
            Ok((f, st)) => {
                features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
                steps.extend(st);
            }
            Err(e) => warnings.push(format!("after the build: {e}")),
        }
    }
    warnings.extend(pending);
    cancelled()?;
    // Every feature of the vessel, kept ones first in timeline order, then the new ones.
    let mut all: Vec<u64> =
        previous.features.iter().copied().filter(|f| parts.values().any(|r| r.features.contains(f)) && !features.contains(f)).collect();
    for r in parts.values() {
        for f in &r.features {
            if !all.contains(f) && !features.contains(f) {
                all.push(*f);
            }
        }
    }
    all.extend(features.iter().copied());
    // The new features go into the vessel's own timeline folder: the previous one when it is
    // still there (the user may have renamed or moved it), else a new one.
    let new_built: Vec<u64> = features.iter().copied().filter(|id| s.doc.feature(*id).is_some()).collect();
    let all_built: Vec<u64> = all.iter().copied().filter(|id| s.doc.feature(*id).is_some()).collect();
    let kept_group = previous.group.filter(|g| s.doc.timeline_groups.iter().any(|x| x.id == *g));
    let group = into_folder(s, &doc, kept_group, &new_built, &all_built, &mut warnings);
    // Every dimension as a user parameter (created or updated when it changed; nothing drives
    // from them yet).
    progress::set(stages - 1, stages, "parameters");
    let mut parameters = Vec::new();
    for prm in emit::parameters(&doc.id, &resolved).into_iter().chain(extra_params) {
        if !parameter_current(s, &prm) {
            let params = json!({"name": prm.name, "expression": prm.value, "unit": prm.unit, "comment": prm.comment});
            sub(s, &CommandCall { id: "parameters.change".into(), params })
                .map_err(|e| EngineError::Other(format!("vessel parameter `{}`: {e}", prm.name)))?;
        }
        parameters.push(prm.name);
    }
    let kept_ids: Vec<&String> = plans.iter().map(|p| &p.id).filter(|id| keep.contains(*id)).collect();
    let removed: Vec<&String> = previous.parts.keys().filter(|id| !plans.iter().any(|p| &&p.id == id)).collect();
    store(s, &doc, &Generated { features: all.clone(), group, parts })?;
    progress::set(stages, stages, "done");
    Ok(json!({"steps": steps, "features": all, "group": group, "parameters": parameters, "nozzles": built_nozzles,
        "supports": built_supports, "presets": applied.iter().map(presets::Applied::to_json).collect::<Vec<_>>(), "warnings": warnings,
        "rebuilt": rebuilt, "kept": kept_ids, "removed": removed}))
}

/// The host body's measured volume.
fn volume(s: &mut Session, body: &str) -> solidcraft_engine::Result<f64> {
    let r = sub(s, &CommandCall { id: "inspect.measure".into(), params: json!({"bodies": [body]}) })?;
    r.get("total").and_then(|t| t.get("volume_mm3")).and_then(Value::as_f64).ok_or_else(|| EngineError::Other(format!("cannot measure `{body}`")))
}

/// The features the step `cmd` made, from its reply. A transfer into a component makes one per
/// body and lists them; missed here, they would stay behind at the next regeneration.
fn made(cmd: &str, reply: &Value) -> Vec<u64> {
    match cmd {
        "sketch.finish" => Vec::new(),
        "component.move_bodies" => reply.get("features").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).collect(),
        _ => ["sketch", "feature"].iter().filter_map(|key| reply.get(*key).and_then(Value::as_u64)).collect(),
    }
}

/// Put the features `new` that a regeneration made into the vessel's timeline folder: the previous
/// one (`kept`) when it is still there (the user may have renamed or moved it), else a new one
/// holding `all` the vessel's features. A folder is one run of features, and the user may have
/// added features of their own after the vessel: the new ones then move up to the folder's end,
/// ahead of the user's. A folder is only how the history reads, so a refusal is a warning and the
/// vessel is still built.
fn into_folder(
    s: &mut Session,
    doc: &VesselDoc,
    kept: Option<solidcraft_engine::doc::ids::ObjectId>,
    new: &[u64],
    all: &[u64],
    warnings: &mut Vec<String>,
) -> Option<solidcraft_engine::doc::ids::ObjectId> {
    let first_new = s.doc.features.iter().position(|f| new.contains(&f.id));
    let Some(first_new) = first_new else { return kept };
    let in_folder: Vec<u64> = s.doc.timeline_groups.iter().filter(|g| Some(g.id) == kept).flat_map(|g| g.features.iter().copied()).collect();
    let end = s.doc.features.iter().rposition(|f| !new.contains(&f.id) && (all.contains(&f.id) || in_folder.contains(&f.id)));
    if let Some(end) = end.filter(|end| end + 1 < first_new)
        && let Some(after) = s.doc.features.get(end).map(|f| f.id)
    {
        // Refused when it would break one of the user's features: then the folder is refused too.
        let _ = sub(s, &CommandCall { id: "timeline.reorder_many".into(), params: json!({"features": new, "after": after}) });
    }
    if let Some(g) = kept
        && sub(s, &CommandCall { id: "timeline.move_to_group".into(), params: json!({"features": new, "group": g}) }).is_ok()
    {
        return Some(g);
    }
    match sub(s, &CommandCall { id: "timeline.group".into(), params: json!({"name": group_name(doc), "features": all}) }) {
        Ok(r) => r.get("group").and_then(solidcraft_engine::doc::ids::ObjectId::from_json),
        Err(e) => {
            warnings.push(format!("the rebuilt features stay outside the history folder `{}`: {e}", group_name(doc)));
            kept
        }
    }
}

/// Run `calls` on `s`, collecting the features they make and their steps.
fn run_calls(s: &mut Session, calls: &[CommandCall], features: &mut Vec<u64>, steps: &mut Vec<Value>) -> solidcraft_engine::Result<()> {
    let mut replies: Vec<Value> = Vec::with_capacity(calls.len());
    for call in calls {
        let params = substitute(&call.params, &replies)?;
        let started = web_time::Instant::now();
        let reply = sub(s, &CommandCall { id: call.id.clone(), params: params.clone() })
            .map_err(|e| EngineError::Other(format!("vessel step `{}`: {e}", call.id)))?;
        let ms = started.elapsed().as_secs_f64() * 1e3;
        for id in made(&call.id, &reply) {
            if !features.contains(&id) {
                features.push(id);
            }
        }
        steps.push(json!({"command": call.id, "params": params, "reply": reply, "ms": (ms * 10.0).round() / 10.0}));
        replies.push(reply);
    }
    Ok(())
}

/// Build one nozzle into its host (tried on a scratch copy, kept when the host's measured
/// volume changes by the expected amount), else as a separate body, else not at all: a kernel
/// failure never fails the regeneration; then its flange (bolt holes patterned, else one by
/// one, else none; else no flange). → `{id, built: joined|separate|none, expected_mm3, measured_mm3, warning?,
/// flange?: built|without bolt holes|none, bolt_count?, flange_warning?}`. `join: false` skips the boolean.
#[allow(clippy::too_many_arguments)]
fn build_nozzle(
    s: &mut Session,
    doc: &VesselDoc,
    r: &eval::Resolved,
    host: &eval::Station,
    host_body: &str,
    g: &mut nozzle::NozzleGeom,
    join: bool,
    features: &mut Vec<u64>,
    steps: &mut Vec<Value>,
) -> Value {
    let joined = (|| -> std::result::Result<(Vec<u64>, Vec<Value>, Session, f64, f64), String> {
        if !join {
            return Err(String::new());
        }
        let calls = nozzle::plan_into(&doc.global, r, host, g, host_body).map_err(|e| e.to_string())?;
        let expected = nozzle::expected_change(&doc.global, host, g, 96).ok_or("no reference volume")?;
        let before = volume(s, host_body).map_err(|e| e.to_string())?;
        let mut trial = s.scratch();
        let (mut f, mut st) = (Vec::new(), Vec::new());
        run_calls(&mut trial, &calls, &mut f, &mut st).map_err(|e| e.to_string())?;
        let after = volume(&mut trial, host_body).map_err(|e| e.to_string())?;
        let change = after - before;
        if (change - expected).abs() > nozzle::tolerance(expected, before) {
            return Err(format!("the host's volume changed by {change:.0} mm³, {expected:.0} mm³ expected"));
        }
        Ok((f, st, trial, expected, change))
    })();
    // Installing the trial can still be refused (the session changed under it): that counts as a
    // failed join, so the separate-body fallback runs.
    let joined =
        joined.and_then(|(f, st, trial, expected, change)| s.accept_computed(trial).map(|()| (f, st, expected, change)).map_err(|e| e.to_string()));
    let mut out = match joined {
        Ok((f, st, expected, change)) => {
            features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
            steps.extend(st);
            json!({"id": g.id, "built": "joined", "expected_mm3": expected, "measured_mm3": change, "manway": g.manway, "davit": g.davit})
        }
        Err(why) => {
            let mut trial = s.scratch();
            let (mut f, mut st) = (Vec::new(), Vec::new());
            match run_calls(&mut trial, &nozzle::plan_separate(&doc.global, g), &mut f, &mut st).and_then(|()| s.accept_computed(trial)) {
                Ok(()) => {
                    features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
                    steps.extend(st);
                    let mut out = json!({"id": g.id, "built": "separate", "manway": g.manway, "davit": g.davit});
                    if join {
                        out["warning"] = json!(format!("nozzle `{}`: {why}; kept as a separate body (flags.boolean_failed)", g.id));
                    }
                    out
                }
                Err(e) => {
                    let why = if join { format!("{why}; the separate body failed too") } else { "the separate body failed".to_string() };
                    return json!({"id": g.id, "built": "none", "warning": format!("nozzle `{}`: {why} ({e}); not built", g.id)});
                }
            }
        }
    };
    // The elbow outside and the run past it, bodies of their own.
    let bent = crate::bend::parts(&doc.global, g);
    if !bent.is_empty() {
        let mut trial = s.scratch();
        let (mut f, mut st) = (Vec::new(), Vec::new());
        let tried = bent.iter().try_for_each(|p| {
            run_calls(&mut trial, &p.calls, &mut f, &mut st)?;
            let v = volume(&mut trial, &p.name)?;
            if (v - p.volume).abs() > support::tolerance(p.volume) {
                return Err(EngineError::Other(format!("{} measures {v:.0} mm³, {:.0} mm³ expected", p.name, p.volume)));
            }
            Ok(())
        });
        match tried.and_then(|()| s.accept_computed(trial)) {
            Ok(()) => {
                features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
                steps.extend(st);
                out["run"] = json!("built");
            }
            Err(e) => {
                out["run"] = json!("none");
                out["run_warning"] = json!(format!("nozzle `{}`: its elbow and run are not built ({e})", g.id));
            }
        }
    }
    // The flange is its own body, built after the neck so a kernel failure on it never costs
    // the neck: its holes patterned, else cut one by one, else the plain ring, else none.
    if let Some(fl) = g.tip().flange {
        let mut why = Vec::new();
        for holes in [nozzle::BoltHoles::Pattern, nozzle::BoltHoles::Each, nozzle::BoltHoles::None] {
            let mut trial = s.scratch();
            let (mut f, mut st) = (Vec::new(), Vec::new());
            match run_calls(&mut trial, &nozzle::flange_calls(&doc.global, g, holes), &mut f, &mut st).and_then(|()| s.accept_computed(trial)) {
                Ok(()) => {
                    features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
                    steps.extend(st);
                    out["flange"] = json!(if holes == nozzle::BoltHoles::None { "without bolt holes" } else { "built" });
                    if holes != nozzle::BoltHoles::None {
                        out["bolt_count"] = json!(fl.bolt_count);
                    }
                    break;
                }
                Err(e) => why.push(e.to_string()),
            }
        }
        if out.get("flange").is_none() {
            out["flange"] = json!("none");
        }
        if !why.is_empty() {
            let what = match out["flange"].as_str() {
                Some("built") => "bolt holes cut one by one",
                Some("without bolt holes") => "built without its bolt holes",
                _ => "not built",
            };
            out["flange_warning"] = json!(format!("nozzle `{}`: flange {what} ({})", g.id, why.join("; ")));
        }
    }
    out
}

/// Build a support's parts (all in one go, else part by part so one kernel failure costs only
/// that part) and check each body's measured volume. → `{id, kind, built: built|partly|none,
/// parts: [{name, what, expected_mm3, measured_mm3}], warning?}`.
fn build_support(s: &mut Session, g: &support::SupportGeom, features: &mut Vec<u64>, steps: &mut Vec<Value>) -> Value {
    let mut built: Vec<&support::Part> = Vec::new();
    let mut why: Vec<String> = Vec::new();
    let mut degraded = false;
    let mut trial = s.scratch();
    let (mut f, mut st) = (Vec::new(), Vec::new());
    let all = g.parts.iter().try_for_each(|p| run_calls(&mut trial, &p.calls, &mut f, &mut st)).and_then(|()| s.accept_computed(trial));
    if all.is_ok() {
        features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
        steps.extend(st);
        built.extend(g.parts.iter());
    } else {
        for first in &g.parts {
            // The part, else its simpler fallbacks in turn.
            let mut next = Some(first);
            while let Some(p) = next {
                let mut trial = s.scratch();
                let (mut f, mut st) = (Vec::new(), Vec::new());
                match run_calls(&mut trial, &p.calls, &mut f, &mut st).and_then(|()| s.accept_computed(trial)) {
                    Ok(()) => {
                        features.extend(f.into_iter().filter(|id| !features.contains(id)).collect::<Vec<_>>());
                        steps.extend(st);
                        if !std::ptr::eq(p, first) {
                            degraded = true;
                            why.push(format!("{} built as {}", p.name, p.what));
                        }
                        built.push(p);
                        break;
                    }
                    Err(e) => why.push(format!("{}: {e}", p.name)),
                }
                next = p.fallback.as_deref();
            }
        }
    }
    let mut parts = Vec::new();
    // Each distinct body is measured once: a moved copy has the volume of the part it was made
    // from (measuring a baffle with 2,000 holes takes the kernel seconds).
    let mut volumes: std::collections::BTreeMap<&str, Option<f64>> = std::collections::BTreeMap::new();
    for p in &built {
        let known = p.copy_of.as_deref().and_then(|of| volumes.get(of).copied());
        let measured = known.unwrap_or_else(|| volume(s, &p.name).ok());
        volumes.insert(&p.name, measured);
        if let Some(m) = measured
            && (m - p.volume).abs() > support::tolerance(p.volume)
        {
            why.push(format!("{} measures {m:.0} mm³, {:.0} mm³ expected", p.name, p.volume));
        }
        parts.push(json!({"name": p.name, "what": p.what, "expected_mm3": p.volume, "measured_mm3": measured}));
    }
    let state = match built.len() {
        n if n == g.parts.len() && !degraded => "built",
        0 => "none",
        _ => "partly",
    };
    let mut out = json!({"id": g.id, "kind": g.kind, "built": state, "parts": parts});
    if !why.is_empty() {
        out["warning"] = json!(format!("{} `{}`: {}", g.kind, g.id, why.join("; ")));
    }
    out
}
