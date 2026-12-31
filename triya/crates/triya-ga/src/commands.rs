// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The `vessel.ga.*` commands (Plan-2 F1, T4), registered next to `triya_vessel::COMMANDS`
//! through the engine's extension slot. They sit on the `VESSEL` tab's INSPECT panel.
//!
//! The GA is an upstream drawing of the design (decision O3): it opens in the Drawing workspace,
//! exports through upstream's `drawing.export` (PDF, DXF, SVG, PNG), and keeps the user's edits
//! across `vessel.ga.update`. The design keeps the GA's options and the drawing's id under
//! [`SHEET_KEY`].

use serde_json::{Value, json};
use solidcraft_engine::params::{bad, str_};
use solidcraft_engine::{CommandSpec, EngineError, Session};
use triya_drawing::commands::{options_from, stored_options};
use triya_drawing::model::Sheet;
use triya_vessel::commands::{METADATA_KEY, TAB};

use crate::compose::{self, Report};

macro_rules! params {
    () => {
        "size?: A0|A1|A2|A3|A4 (default A1 landscape); views?: [elevation|plan|section] (default all three); tables?: \
     [design_data|nozzle_schedule|bom|notes|revisions] (default all); scale?: 25 | \"1:25\" | null (default: the largest standard scale \
     that fits); title_block?: {title, drawing_number, project, organization, drawn_by, checked_by, date, rev} (laid over the values read \
     from the vessel); sheets?: [orientation|setting|tubesheet|baffles|bundle|nozzles|supports] (the set's other sheets; default every one \
     that applies: nozzle orientation and details with nozzles, setting plan on saddles, tubesheet layout, baffles and bundle for an exchanger, \
     support details; null = all); sheet?: bool (also return the analytic sheet the layout comes from). Unset keys keep the design's stored options."
    };
}

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("vessel.ga.generate.start", "Generate GA Drawing", generate_start).at(TAB, "INSPECT").icon("vessel_ga").enabled(has_vessel).params(
        "In the app window, without parameters: the window says that it is making the drawing set, then makes it as the Vessel panel's \
         Generate button does → started: true. With parameters, or without a window (a script, MCP): vessel.ga.generate, with its reply",
    ),
    CommandSpec::new("vessel.ga.generate", "Generate GA Drawing and Wait", generate).icon("vessel_ga").enabled(has_vessel).params(concat!(
        "The vessel's general arrangement as a drawing set of the design (Drawing workspace): views of the regenerated bodies \
         (elevation, plan, section A-A), dimensions that read the model, nozzle marks, notes, the nozzle schedule, design data, \
         parts list, drawing list, TEMA data (an exchanger) and revision tables, the OET title block; then the set's other sheets, \
         numbered in order: nozzle orientation, setting plan, tubesheet layout, baffles, tube bundle, nozzle and support details. Regenerates the vessel \
         first when it has no bodies. With a GA drawing already made it updates that one, as vessel.ga.update. One undo step. \
         fresh?: bool (a new drawing even when the design has one); open?: bool (leave the drawing open in the Drawing workspace); ",
        params!(),
        " → drawing, sheets, drawing_views, made, replaced, kept, left_out, size, scale, views, tables, options, warnings, sheet?"
    )),
    CommandSpec::new("vessel.ga.update", "Update GA Drawing", update).in_drawing().icon("vessel_ga_update").enabled(has_drawing).params(
        "With the GA drawing open (Drawing workspace): the drawing brought up to date with the vessel, the user's work kept: views stay where the user put them, a dimension, \
         note or centre line the user edited stays as it is, one the user deleted is not made again, and what was added by hand is \
         never touched; the tables, the coil bands and the orientation diagram are drawn again. One undo step of the drawing. Same parameters as \
         vessel.ga.generate (but fresh) → drawing, sheets, views, made, replaced, kept, left_out, warnings",
    ),
    CommandSpec::new("vessel.ga.export.start", "Export GA Drawing", export_start).at(TAB, "INSPECT").icon("vessel_ga_export").noundo().enabled(has_drawing).params(
        "In the app window, without parameters: the window asks where to write the drawing set's PDF → started: true. With parameters, or \
         without a window (a script, MCP): vessel.ga.export, with its reply",
    ),
    CommandSpec::new("vessel.ga.export", "Export GA Drawing to a File", export).icon("vessel_ga_export").noundo().enabled(has_drawing).params(
        "format?: pdf|dxf|svg|png|json (default: from the path's extension, else pdf; json = the analytic sheet the layout comes \
         from); path?: where to write it (desktop path; in the browser `/downloads/<name>` becomes a download; required for pdf and \
         png); sheet?: ga|orientation|setting|tubesheet|baffles|bundle|nozzles|supports|a sheet's id or name (default ga; a pdf without one \
         holds the whole set, a page a sheet, in the set's order); dpi?: png only. \
         Through upstream's drawing.export → path, filename, bytes, format, report; text (svg, dxf without a path), sheet (json)",
    ),
    CommandSpec::new("vessel.ga.preview", "Preview GA Sheet", preview).noundo().enabled(has_vessel).params(
        "The analytic GA sheet (views, dimensions, tables, title block) the drawing's layout comes from, without making or \
         changing the drawing: what the Vessel panel's Drawing page shows. Same parameters as vessel.ga.generate → size, scale, \
         views, tables, options, warnings, sheet",
    ),
];

fn has_vessel(s: &Session) -> std::result::Result<(), String> {
    if s.doc.metadata.get(METADATA_KEY).is_some() { Ok(()) } else { Err("the design has no vessel (vessel.new first)".into()) }
}

fn has_drawing(s: &Session) -> std::result::Result<(), String> {
    has_vessel(s)?;
    if compose::stored_drawing(s).is_some() { Ok(()) } else { Err("the design has no GA drawing (vessel.ga.generate first)".into()) }
}

fn flag(cmd: &str, p: &Value, key: &str) -> solidcraft_engine::Result<bool> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(bad(cmd, format!("`{key}` is true or false"))),
    }
}

/// The analytic sheet's summary (the 0.1 reply's keys).
fn summary(sheet: &Sheet, opts: &triya_drawing::ga::GaOptions, warnings: &[String]) -> Value {
    json!({
        "size": sheet.size.name(),
        "scale": sheet.title_block.scale,
        "views": sheet.views.iter().map(|v| json!({"name": v.name, "title": v.title, "scale": triya_drawing::plot::scale_text(v.scale)})).collect::<Vec<_>>(),
        "tables": sheet.tables.iter().map(|t| json!({"title": t.title, "rows": t.rows.len()})).collect::<Vec<_>>(),
        "options": serde_json::to_value(opts).unwrap_or(Value::Null),
        "warnings": warnings,
    })
}

fn reply(report: Report, sheet: &Sheet, opts: &triya_drawing::ga::GaOptions, with_sheet: bool) -> solidcraft_engine::Result<Value> {
    let mut out = summary(sheet, opts, &report.warnings);
    out["drawing"] = json!(report.drawing);
    out["sheets"] = report.sheets.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>().into();
    out["drawing_views"] = json!(report.views);
    out["dimensions"] = json!(report.dimensions);
    out["made"] = json!(report.made);
    out["replaced"] = json!(report.replaced);
    out["kept"] = json!(report.kept);
    out["left_out"] = json!(report.left_out);
    if with_sheet {
        out["sheet"] = serde_json::to_value(sheet).map_err(|e| EngineError::Other(e.to_string()))?;
    }
    Ok(out)
}

fn compose_cmd(s: &mut Session, p: &Value, cmd: &str, fresh: bool) -> solidcraft_engine::Result<Value> {
    if !(p.is_null() || p.is_object()) {
        return Err(bad(cmd, "parameters must be an object"));
    }
    let fresh = fresh || flag(cmd, p, "fresh")?;
    let open = flag(cmd, p, "open")?;
    let with_sheet = flag(cmd, p, "sheet")?;
    let opts = options_from(cmd, stored_options(s), p)?;
    let wanted = match p.get("sheets") {
        None => compose::stored_sheets(s),
        Some(Value::Null) => None,
        Some(v) => Some(sheet_roles(cmd, v)?),
    };
    let (report, sheet) = compose::run(s, &opts, fresh, wanted)?;
    if open && let Some(id) = solidcraft_engine::doc::ids::decode(&report.drawing) {
        s.open_drawing = Some(id);
    }
    reply(report, &sheet, &opts, with_sheet)
}

/// The set's roles a `sheets` list names (the GA is always drawn).
fn sheet_roles(cmd: &str, v: &Value) -> solidcraft_engine::Result<Vec<String>> {
    let list = v.as_array().ok_or_else(|| bad(cmd, "`sheets` is a list of sheet roles"))?;
    if list.len() > 16 {
        return Err(bad(cmd, "`sheets` has too many entries"));
    }
    let mut out: Vec<String> = Vec::new();
    for x in list {
        let r = x
            .as_str()
            .filter(|r| crate::set::ROLES.contains(r))
            .ok_or_else(|| bad(cmd, format!("`sheets`: unknown sheet {x} (one of {})", crate::set::ROLES.join(", "))))?;
        if !out.iter().any(|o| o == r) {
            out.push(r.to_string());
        }
    }
    Ok(out)
}

fn generate(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    compose_cmd(s, p, "vessel.ga.generate", false)
}

/// The app window's part in `vessel.ga.generate.start`: making the set holds the window, so a window
/// that first says so ([`window::attach`]) takes the request the ribbon's button leaves
/// ([`window::take`]).
pub mod window {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ATTACHED: AtomicBool = AtomicBool::new(false);
    static ASKED: AtomicBool = AtomicBool::new(false);

    pub fn attach() {
        ATTACHED.store(true, Ordering::Relaxed);
    }

    /// Whether the drawing set was asked for since the last call.
    pub fn take() -> bool {
        ASKED.swap(false, Ordering::Relaxed)
    }

    /// Leave it to the window; false when there is none.
    pub(super) fn ask() -> bool {
        let attached = ATTACHED.load(Ordering::Relaxed);
        if attached {
            ASKED.store(true, Ordering::Relaxed);
        }
        attached
    }
}

fn generate_start(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let plain = p.is_null() || p.as_object().is_some_and(serde_json::Map::is_empty);
    if plain && window::ask() { Ok(json!({"started": true})) } else { compose_cmd(s, p, "vessel.ga.generate.start", false) }
}

fn export_start(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    use triya_vessel::commands::window;
    if window::leave(window::Ask::ExportDrawing, p) { Ok(json!({"started": true})) } else { export(s, p) }
}

fn update(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.ga.update";
    if p.get("fresh").is_some_and(|v| v.as_bool() == Some(true)) {
        return Err(bad(cmd, "`fresh` makes a new drawing: that is vessel.ga.generate's"));
    }
    let Some(ga) = compose::stored_drawing(s) else {
        return Err(bad(cmd, "the design has no GA drawing (vessel.ga.generate first)"));
    };
    // Its undo step is the open drawing's: the GA's, so Undo in the Drawing workspace takes it back.
    if s.open_drawing != Some(ga) {
        return Err(bad(cmd, "open the GA drawing first (drawing.open), or run vessel.ga.generate"));
    }
    compose_cmd(s, p, cmd, false)
}

/// The analytic GA sheet with the set's tables (drawing list, TEMA data), as `vessel.ga.generate`
/// lays it out.
fn ga_sheet(s: &mut Session, opts: &triya_drawing::ga::GaOptions) -> solidcraft_engine::Result<(Sheet, Vec<String>)> {
    let wanted = compose::stored_sheets(s);
    triya_drawing::commands::sheet_with(s, opts, |m| compose::set_plan(m, opts, wanted.as_deref()).2)
}

fn preview(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.ga.preview";
    let opts = options_from(cmd, stored_options(s), p)?;
    let (sheet, warnings) = ga_sheet(s, &opts)?;
    let mut out = summary(&sheet, &opts, &warnings);
    out["sheet"] = serde_json::to_value(&sheet).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(out)
}

/// A file name from the drawing number.
fn file_stem(s: &Session) -> String {
    let number = triya_vessel::commands::stored_doc(s)
        .ok()
        .map(|d| d.extra.get("drawing_no").and_then(Value::as_str).map_or_else(|| format!("{}-GA-001", d.id), str::to_string))
        .unwrap_or_default();
    let raw = if number.trim().is_empty() { "drawing" } else { number.trim() };
    raw.chars().take(80).map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect()
}

const FORMATS: [&str; 5] = ["pdf", "dxf", "svg", "png", "json"];

fn export(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.ga.export";
    if !(p.is_null() || p.is_object()) {
        return Err(bad(cmd, "parameters must be an object"));
    }
    let path = str_(p, "path").filter(|t| !t.trim().is_empty());
    let by_ext = path.and_then(|t| t.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    let format = match str_(p, "format") {
        Some(f) => f.to_ascii_lowercase(),
        None => by_ext.filter(|e| FORMATS.contains(&e.as_str())).unwrap_or_else(|| "pdf".into()),
    };
    if !FORMATS.contains(&format.as_str()) {
        return Err(bad(cmd, "`format` is pdf, dxf, svg, png or json"));
    }
    let filename = format!("{}.{format}", file_stem(s));
    if format == "json" {
        let (sheet, warnings) = ga_sheet(s, &stored_options(s))?;
        let bytes = serde_json::to_vec_pretty(&sheet).map_err(|e| EngineError::Other(e.to_string()))?;
        if let Some(path) = path {
            solidcraft_engine::io::vfs::write(path, &bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            return Ok(json!({"path": path, "filename": filename, "bytes": bytes.len(), "format": format, "warnings": warnings}));
        }
        return Ok(json!({"filename": filename, "format": format, "bytes": bytes.len(), "sheet": sheet, "warnings": warnings}));
    }
    if matches!(format.as_str(), "pdf" | "png") && path.is_none() {
        return Err(bad(cmd, format!("a {format} is written to a file: give `path`")));
    }
    let drawing = compose::stored_drawing(s).ok_or_else(|| bad(cmd, "the design has no GA drawing (vessel.ga.generate first)"))?;
    let before = s.open_drawing;
    s.open_drawing = Some(drawing);
    let result = export_open(s, p, cmd, &format, path);
    s.open_drawing = before;
    let mut out = result?;
    out["filename"] = json!(filename);
    Ok(out)
}

fn export_open(s: &mut Session, p: &Value, cmd: &str, format: &str, path: Option<&str>) -> solidcraft_engine::Result<Value> {
    let reg = crate::registry::Registry::load(s);
    let sheet = match str_(p, "sheet") {
        Some(name) => Some(reg.sheets.get(name).cloned().unwrap_or_else(|| name.to_string())),
        None if format == "pdf" => None,
        None => Some(reg.sheets.get("ga").cloned().ok_or_else(|| bad(cmd, "the GA drawing has no GA sheet"))?),
    };
    let mut q = json!({"format": format});
    if let Some(sheet) = sheet {
        q["sheet"] = json!(sheet);
    } else {
        // The whole set in its order (not the unprinted cut sheet).
        let order = compose::set_order(&reg);
        if !order.is_empty() {
            q["sheets"] = json!(order);
        }
    }
    if let Some(path) = path {
        q["path"] = json!(path);
    }
    if format == "png"
        && let Some(dpi) = p.get("dpi").filter(|v| !v.is_null())
    {
        q["dpi"] = dpi.clone();
    }
    let r = crate::call(s, "drawing.export", q)?;
    let mut out =
        json!({"format": format, "bytes": r.get("bytes").cloned().unwrap_or(Value::Null), "report": r.get("report").cloned().unwrap_or(Value::Null)});
    if let Some(path) = path {
        out["path"] = json!(path);
    }
    for k in ["svg", "dxf"] {
        if let Some(t) = r.get(k) {
            out["text"] = t.clone();
        }
    }
    if let Some(o) = r.get("outside_sheet").filter(|v| v.as_array().is_some_and(|a| !a.is_empty())) {
        out["outside_sheet"] = o.clone();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_named_and_on_the_vessel_tab() {
        let ids: Vec<&str> = COMMANDS.iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            ["vessel.ga.generate.start", "vessel.ga.generate", "vessel.ga.update", "vessel.ga.export.start", "vessel.ga.export", "vessel.ga.preview"]
        );
        assert!(triya_drawing::commands::SHEET_KEY.starts_with("in.openengtools.triya."));
    }
}
