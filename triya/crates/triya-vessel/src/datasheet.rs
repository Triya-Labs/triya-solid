// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The vessel datasheet (Plan-2 G.3, `vessel.datasheet.export`, `vessel.datasheet.import`): the
//! whole vessel document as a sheet a person reads and edits in a spreadsheet, and back.
//!
//! # Layout
//! A first row `Triya vessel datasheet, triya.datasheet/1.0`, then sections, each opened by a
//! row whose first cell is its name in brackets:
//! - `[Vessel]`, `[Design data]`, `[Exchanger]`: `key, value` rows, nested fields as dotted keys
//!   (`global.orientation`, `mawp_int.kpa`);
//! - `[Elements]`, `[Nozzles]`, `[Attachments]`: a header row of dotted keys (`id, kind, host,
//!   axial.ref, axial.mm, …`), then one row per element or attachment;
//! - `[Notes]`: one note a row; `[Revisions]`: `rev, date, by, desc`.
//!
//! A cell holds a number, `true`/`false`, text, or a list or object in JSON (`[1, 2]`). Text a
//! field takes only as text is written as it is; text that would read as a number in a field
//! that also takes numbers is written in JSON quotes (`"150"`), so every cell reads back as the
//! type it was ([`types`], from the document's JSON schema). An empty cell is a field left out.
//!
//! # Import
//! CSV, tab-separated text (what Excel copies), or JSON (this layout's `sections`, or a vessel
//! document itself). With an `[Elements]` section the sheet is the whole vessel and replaces the
//! design's; without one, its rows change the design's vessel: a row whose `id` exists changes
//! the fields it gives, a new `id` is added from the kind's defaults (`vessel.attachment.add`).
//! A nozzle table pasted from another datasheet may use the usual headings (`Mark`, `Size`,
//! `Rating`, `Elevation`, `Orientation`, `Projection`, `Service`, `Schedule`, `Host`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde_json::{Map, Value, json};
use solidcraft_engine::params::{bad, str_};
use solidcraft_engine::{EngineError, Session};

use crate::model::{AttachmentKind, VesselDoc};

/// The first row's second cell.
pub const FORMAT: &str = "triya.datasheet/1.0";
/// The first row's first cell.
pub const TITLE: &str = "Triya vessel datasheet";
/// At most this much text is read (4 MiB, as a vessel document).
pub const MAX_TEXT: usize = crate::model::MAX_JSON_BYTES;
/// At most this many rows and cells in a row.
pub const MAX_ROWS: usize = 20_000;
pub const MAX_CELLS: usize = 512;
/// Nesting of dotted keys.
const MAX_DEPTH: usize = 16;

/// Sections in the order they are written.
pub const SECTIONS: [&str; 9] = ["Vessel", "Design data", "Exchanger", "Elements", "Nozzles", "Attachments", "Notes", "Revisions", "Extra"];

/// A section: `key, value` rows or a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub name: String,
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// A whole datasheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub sections: Vec<Section>,
}

impl Sheet {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

// ---------------------------------------------------------------------------------------------
// Field types

/// Every property name in the vessel document's JSON schema and the JSON types it can take.
pub fn types() -> &'static BTreeMap<String, BTreeSet<&'static str>> {
    static TYPES: OnceLock<BTreeMap<String, BTreeSet<&'static str>>> = OnceLock::new();
    TYPES.get_or_init(|| {
        let schema: Value = serde_json::from_str(include_str!("../vessel-schema.json")).unwrap_or(Value::Null);
        let defs = schema.get("$defs").cloned().unwrap_or(Value::Null);
        let mut out: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
        let mut stack = vec![&schema];
        let mut seen = 0usize;
        while let Some(v) = stack.pop() {
            seen += 1;
            if seen > 100_000 {
                break;
            }
            match v {
                Value::Object(o) => {
                    if let Some(Value::Object(props)) = o.get("properties") {
                        for (name, sub) in props {
                            let mut t = BTreeSet::new();
                            type_of(sub, &defs, &mut t, 0);
                            out.entry(name.clone()).or_default().extend(t);
                        }
                    }
                    stack.extend(o.values());
                }
                Value::Array(a) => stack.extend(a.iter()),
                _ => {}
            }
        }
        out
    })
}

fn type_word(t: &str) -> Option<&'static str> {
    Some(match t {
        "string" => "string",
        "number" | "integer" => "number",
        "boolean" => "boolean",
        "object" => "object",
        "array" => "array",
        "null" => "null",
        _ => return None,
    })
}

fn type_of(v: &Value, defs: &Value, out: &mut BTreeSet<&'static str>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Value::Object(o) = v else { return };
    match o.get("type") {
        Some(Value::String(t)) => out.extend(type_word(t)),
        Some(Value::Array(ts)) => out.extend(ts.iter().filter_map(Value::as_str).filter_map(type_word)),
        _ => {}
    }
    for k in ["enum"] {
        for x in o.get(k).and_then(Value::as_array).into_iter().flatten() {
            out.insert(match x {
                Value::String(_) => "string",
                Value::Number(_) => "number",
                Value::Bool(_) => "boolean",
                Value::Null => "null",
                Value::Array(_) => "array",
                Value::Object(_) => "object",
            });
        }
    }
    if let Some(c) = o.get("const") {
        out.insert(if c.is_string() { "string" } else { "number" });
    }
    if let Some(r) = o.get("$ref").and_then(Value::as_str)
        && let Some(name) = r.strip_prefix("#/$defs/")
        && let Some(d) = defs.get(name)
    {
        type_of(d, defs, out, depth + 1);
    }
    for k in ["anyOf", "oneOf", "allOf"] {
        for x in o.get(k).and_then(Value::as_array).into_iter().flatten() {
            type_of(x, defs, out, depth + 1);
        }
    }
}

/// Whether the field `key` (its last dotted part) only ever takes text.
fn text_only(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or(key);
    types().get(last).is_some_and(|t| !t.is_empty() && t.iter().all(|x| *x == "string" || *x == "null"))
}

/// A value as a cell.
pub fn to_cell(key: &str, v: &Value) -> String {
    match v {
        Value::String(s) if text_only(key) => {
            if s.is_empty() {
                "\"\"".into()
            } else {
                s.clone()
            }
        }
        // Text that would read back as something else goes in JSON quotes.
        Value::String(s) if s.is_empty() || serde_json::from_str::<Value>(s).is_ok() => serde_json::to_string(s).unwrap_or_default(),
        Value::String(s) => s.clone(),
        v => serde_json::to_string(v).unwrap_or_default(),
    }
}

/// A cell as a value (`None`: empty, the field left out).
pub fn from_cell(key: &str, cell: &str) -> Option<Value> {
    let t = cell.trim();
    if t.is_empty() {
        return None;
    }
    if text_only(key) {
        return Some(Value::String(if t == "\"\"" { String::new() } else { cell.to_string() }));
    }
    Some(serde_json::from_str::<Value>(t).unwrap_or_else(|_| Value::String(cell.to_string())))
}

// ---------------------------------------------------------------------------------------------
// Flatten and unflatten

/// `v`'s leaves as (dotted key, value); a list, an empty object and a scalar are leaves.
pub fn flatten(prefix: &str, v: &Value, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(o) if !o.is_empty() => {
            for (k, x) in o {
                let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&key, x, out);
            }
        }
        Value::Null => {}
        v => out.push((prefix.to_string(), v.clone())),
    }
}

/// Set the dotted `key` in `obj`.
pub fn set_path(obj: &mut Map<String, Value>, key: &str, v: Value) -> Result<(), String> {
    let parts: Vec<&str> = key.split('.').map(str::trim).collect();
    if parts.is_empty() || parts.len() > MAX_DEPTH || parts.iter().any(|p| p.is_empty()) {
        return Err(format!("`{}` is not a field name", key.chars().take(60).collect::<String>()));
    }
    let mut at = obj;
    for (i, p) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            at.insert((*p).to_string(), v);
            return Ok(());
        }
        let slot = at.entry((*p).to_string()).or_insert_with(|| Value::Object(Map::new()));
        at = match slot {
            Value::Object(o) => o,
            _ => return Err(format!("`{key}`: `{p}` has a value and fields too")),
        };
    }
    Ok(())
}

/// `patch` laid over `base` (objects merged, everything else replaced).
pub fn merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(slot) if slot.is_object() && v.is_object() => merge(slot, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// Export

fn keys_section(name: &str, v: &Value) -> Option<Section> {
    let mut leaves = Vec::new();
    flatten("", v, &mut leaves);
    if leaves.is_empty() {
        return None;
    }
    Some(Section {
        name: name.into(),
        header: vec!["key".into(), "value".into()],
        rows: leaves.iter().map(|(k, x)| vec![k.clone(), to_cell(k, x)]).collect(),
    })
}

/// Columns first in a table when present.
const LEAD: [&str; 8] = ["id", "kind", "host", "axial.ref", "axial.mm", "angle_deg", "description", "service"];

fn table_section(name: &str, rows: &[Value]) -> Option<Section> {
    if rows.is_empty() {
        return None;
    }
    let flat: Vec<Vec<(String, Value)>> = rows
        .iter()
        .map(|r| {
            let mut l = Vec::new();
            flatten("", r, &mut l);
            l
        })
        .collect();
    let mut header: Vec<String> = Vec::new();
    for k in LEAD {
        if flat.iter().any(|r| r.iter().any(|(x, _)| x == k)) {
            header.push(k.to_string());
        }
    }
    for r in &flat {
        for (k, _) in r {
            if !header.contains(k) {
                header.push(k.clone());
            }
        }
    }
    let body =
        flat.iter().map(|r| header.iter().map(|h| r.iter().find(|(k, _)| k == h).map_or(String::new(), |(k, v)| to_cell(k, v))).collect()).collect();
    Some(Section { name: name.into(), header, rows: body })
}

/// The datasheet of `doc`.
pub fn export(doc: &VesselDoc) -> crate::Result<Sheet> {
    let v = doc.to_value()?;
    let Value::Object(top) = &v else { return Err(crate::VesselError::Invalid("the vessel is not an object".into())) };
    let mut head = Map::new();
    for (k, x) in top {
        if !["elements", "attachments", "design_data", "exchanger", "notes", "revisions"].contains(&k.as_str()) {
            head.insert(k.clone(), x.clone());
        }
    }
    let mut sections = Vec::new();
    sections.extend(keys_section("Vessel", &Value::Object(head)));
    if let Some(d) = top.get("design_data") {
        sections.extend(keys_section("Design data", d));
    }
    if let Some(x) = top.get("exchanger") {
        sections.extend(keys_section("Exchanger", x));
    }
    let list = |k: &str| top.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    sections.extend(table_section("Elements", &list("elements")));
    let (nozzles, others): (Vec<Value>, Vec<Value>) =
        list("attachments").into_iter().partition(|a| a.get("kind").and_then(Value::as_str) == Some("nozzle"));
    sections.extend(table_section("Nozzles", &nozzles));
    sections.extend(table_section("Attachments", &others));
    let notes = list("notes");
    if !notes.is_empty() {
        sections.push(Section {
            name: "Notes".into(),
            header: vec!["note".into()],
            rows: notes.iter().map(|n| vec![n.as_str().unwrap_or("").to_string()]).collect(),
        });
    }
    sections.extend(table_section("Revisions", &list("revisions")));
    Ok(Sheet { sections })
}

/// The sheet's rows (title row, then each section's name, header and rows).
pub fn rows(sheet: &Sheet) -> Vec<Vec<String>> {
    let mut out = vec![vec![TITLE.to_string(), FORMAT.to_string()]];
    for s in &sheet.sections {
        out.push(vec![]);
        out.push(vec![format!("[{}]", s.name)]);
        out.push(s.header.clone());
        out.extend(s.rows.iter().cloned());
    }
    out
}

fn csv_cell(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || (sep == ',' && (s.starts_with(' ') || s.ends_with(' '))) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The sheet as CSV (`sep` ',') or tab-separated text (`sep` '\t').
pub fn to_text(sheet: &Sheet, sep: char) -> String {
    let mut out = String::new();
    for r in rows(sheet) {
        out.push_str(&r.iter().map(|c| csv_cell(c, sep)).collect::<Vec<_>>().join(&sep.to_string()));
        out.push_str("\r\n");
    }
    out
}

/// The sheet as JSON: `{datasheet, sections: [{name, header, rows}]}`.
pub fn to_json(sheet: &Sheet) -> Value {
    json!({
        "datasheet": FORMAT,
        "sections": sheet.sections.iter().map(|s| json!({"name": s.name, "header": s.header, "rows": s.rows})).collect::<Vec<_>>(),
    })
}

/// The sheet as an `.xlsx` workbook (one worksheet, as the CSV).
pub fn to_xlsx(sheet: &Sheet) -> Result<Vec<u8>, String> {
    use crate::xlsx::Cell;
    let names: BTreeSet<String> = sheet.sections.iter().map(|s| format!("[{}]", s.name)).collect();
    let rows = rows(sheet)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let head = i == 0 || r.first().is_some_and(|c| names.contains(c));
            r.into_iter().map(|c| if head { Cell::Head(c) } else { Cell::Text(c) }).collect()
        })
        .collect();
    crate::xlsx::write(&[crate::xlsx::Sheet { name: "Datasheet".into(), rows }])
}

// ---------------------------------------------------------------------------------------------
// Reading text

/// CSV or tab-separated text as rows of cells (RFC 4180 quoting either way: Excel quotes a cell
/// holding a tab, a newline or a quote when it copies). `sep`: `None` guesses (a tab anywhere:
/// tabs; else commas, or semicolons when the first line has more of them).
pub fn parse_text(text: &str, sep: Option<char>) -> Result<Vec<Vec<String>>, String> {
    if text.len() > MAX_TEXT {
        return Err(format!("the text is {} KiB; at most {} KiB", text.len() / 1024, MAX_TEXT / 1024));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let sep = sep.unwrap_or_else(|| {
        if text.contains('\t') {
            '\t'
        } else {
            let first = text.lines().next().unwrap_or("");
            if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' }
        }
    });
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let push_row = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| -> Result<(), String> {
        if rows.len() >= MAX_ROWS {
            return Err(format!("at most {MAX_ROWS} rows"));
        }
        rows.push(std::mem::take(row));
        Ok(())
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == sep {
            if row.len() >= MAX_CELLS {
                return Err(format!("at most {MAX_CELLS} cells in a row"));
            }
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            push_row(&mut row, &mut rows)?;
        } else {
            cell.push(c);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        push_row(&mut row, &mut rows)?;
    }
    Ok(rows)
}

fn section_name(row: &[String]) -> Option<String> {
    let first = row.first()?.trim();
    let name = first.strip_prefix('[')?.strip_suffix(']')?.trim();
    (row.iter().skip(1).all(|c| c.trim().is_empty()) && !name.is_empty()).then(|| name.to_string())
}

fn blank(row: &[String]) -> bool {
    row.iter().all(|c| c.trim().is_empty())
}

/// Rows as a sheet. Rows before the first section (the title) are skipped; rows with no section
/// at all are read as a nozzle table (a schedule pasted on its own).
pub fn sheet_from_rows(rows: Vec<Vec<String>>) -> Result<Sheet, String> {
    let has_sections = rows.iter().any(|r| section_name(r).is_some());
    let mut sheet = Sheet::default();
    let mut current: Option<Section> = if has_sections { None } else { Some(Section { name: "Nozzles".into(), ..Section::default() }) };
    for r in rows {
        if let Some(name) = section_name(&r) {
            if let Some(s) = current.take() {
                sheet.sections.push(s);
            }
            current = Some(Section { name, ..Section::default() });
            continue;
        }
        if blank(&r) {
            continue;
        }
        let Some(s) = current.as_mut() else { continue };
        if s.header.is_empty() {
            s.header = r.iter().map(|c| c.trim().to_string()).collect();
        } else {
            s.rows.push(r);
        }
    }
    if let Some(s) = current.take() {
        sheet.sections.push(s);
    }
    Ok(sheet)
}

/// A JSON datasheet (`{sections: […]}`) as a sheet.
pub fn sheet_from_json(v: &Value) -> Result<Sheet, String> {
    let list = v.get("sections").and_then(Value::as_array).ok_or("a JSON datasheet has `sections`")?;
    if list.len() > 64 {
        return Err("at most 64 sections".into());
    }
    let mut sheet = Sheet::default();
    let text = |x: &Value| match x {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        x => x.to_string(),
    };
    for s in list {
        let name = s.get("name").and_then(Value::as_str).ok_or("each section has a `name`")?.to_string();
        let header: Vec<String> = s.get("header").and_then(Value::as_array).map(|h| h.iter().map(text).collect()).unwrap_or_default();
        let mut rows = Vec::new();
        for r in s.get("rows").and_then(Value::as_array).into_iter().flatten().take(MAX_ROWS) {
            rows.push(r.as_array().map(|c| c.iter().take(MAX_CELLS).map(text).collect()).unwrap_or_default());
        }
        sheet.sections.push(Section { name, header, rows });
    }
    Ok(sheet)
}

// ---------------------------------------------------------------------------------------------
// Back to a document

/// A heading pasted from another datasheet's nozzle table, as the field it names.
fn alias(header: &str) -> Option<&'static str> {
    let h = header.trim().to_lowercase();
    let h = h.trim_end_matches(['.', ':']).trim();
    let h = h.split(" (").next().unwrap_or(h).trim();
    Some(match h {
        "mark" | "tag" | "nozzle" | "nozzle mark" | "item" | "no" => "id",
        "size" | "nps" | "size (nps)" => "nps",
        "rating" | "class" | "flange class" | "flange rating" => "flange.class",
        "schedule" | "sch" | "sch." => "schedule",
        "elevation" | "elev" | "el" | "height" => "axial.mm",
        "orientation" | "angle" | "azimuth" => "angle_deg",
        "projection" | "outside projection" | "projection outside" | "standout" | "stand-out" => "projection.mm",
        "inside projection" | "projection inside" | "inward projection" => "inside_projection_mm",
        "service" | "duty" | "function" => "service",
        "host" | "on" | "element" => "host",
        "facing" | "face" => "flange.facing",
        "flange type" | "type" => "flange.type",
        _ => return None,
    })
}

/// Whether a flange's class or type, as typed, says there is no flange.
pub fn weld_end(text: &str) -> bool {
    let t = text.trim().to_lowercase().replace(['-', '_', '.'], " ");
    matches!(t.trim(), "bw" | "we" | "be" | "none" | "no flange" | "plain end") || t.contains("weld end") || t.contains("butt weld")
}

/// A section's key-value rows as an object.
fn keys_object(s: &Section) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    // The header row is `key, value`; a sheet typed without it has its first pair there.
    let mut rows = s.rows.clone();
    if !(s.header.first().is_some_and(|h| h.eq_ignore_ascii_case("key"))) {
        rows.insert(0, s.header.clone());
    }
    for r in rows {
        let Some(k) = r.first().map(|k| k.trim()).filter(|k| !k.is_empty()) else { continue };
        if let Some(v) = r.get(1).and_then(|c| from_cell(k, c)) {
            set_path(&mut out, k, v).map_err(|e| format!("[{}] {e}", s.name))?;
        }
    }
    Ok(out)
}

/// A table section's rows as objects (a nozzle table's headings read through [`alias`]).
fn table_objects(s: &Section, nozzles: bool) -> Result<Vec<Value>, String> {
    let header: Vec<String> = s
        .header
        .iter()
        .map(|h| {
            let h = h.trim();
            if nozzles && !h.contains('.') && h != "id" {
                alias(h).map_or_else(|| h.to_string(), str::to_string)
            } else {
                alias(h).filter(|a| *a == "id" && !h.eq_ignore_ascii_case("id")).map_or_else(|| h.to_string(), str::to_string)
            }
        })
        .collect();
    let mut out = Vec::new();
    for (i, r) in s.rows.iter().enumerate() {
        if blank(r) {
            continue;
        }
        let mut obj = Map::new();
        for (h, c) in header.iter().zip(r) {
            if h.is_empty() {
                continue;
            }
            if let Some(v) = from_cell(h, c) {
                set_path(&mut obj, h, v).map_err(|e| format!("[{}] row {}: {e}", s.name, i + 1))?;
            }
        }
        if nozzles {
            obj.entry("kind").or_insert(json!("nozzle"));
            // An elevation alone is from the datum; a projection alone from the shell.
            if let Some(Value::Object(ax)) = obj.get_mut("axial") {
                ax.entry("ref").or_insert(json!("datum"));
            }
            if let Some(Value::Object(pr)) = obj.get_mut("projection") {
                pr.entry("from").or_insert(json!("od"));
            }
        }
        // `BW` or `weld end` where the flange's class or type goes: the nozzle has none.
        let says = |k: &str| obj.get("flange").and_then(|f| f.get(k)).and_then(Value::as_str).is_some_and(weld_end);
        if nozzles && (says("class") || says("type")) {
            obj.insert("flange".into(), Value::Null);
        }
        // `PN 16` where the class goes: an EN 1092-1 flange.
        if nozzles && let Some(Value::Object(f)) = obj.get_mut("flange") {
            let pn = f.get("class").and_then(Value::as_str).map(|c| c.trim().to_lowercase());
            if let Some(n) = pn.as_deref().and_then(|c| c.strip_prefix("pn")).and_then(|n| n.trim().parse::<u32>().ok()) {
                f.insert("class".into(), json!(n));
                f.insert("standard".into(), json!("EN1092-1"));
            }
        }
        if !obj.is_empty() {
            out.push(Value::Object(obj));
        }
    }
    Ok(out)
}

/// What a sheet asks for.
#[derive(Clone, Debug)]
pub enum Import {
    /// A whole vessel.
    Whole(Box<VesselDoc>),
    /// Changes to the design's vessel: fields for the top, the design data and the exchanger;
    /// element and attachment rows by id.
    Changes {
        top: Map<String, Value>,
        design_data: Map<String, Value>,
        exchanger: Map<String, Value>,
        elements: Vec<Value>,
        attachments: Vec<Value>,
        notes: Option<Vec<String>>,
        revisions: Option<Vec<Value>>,
    },
}

/// Read a sheet.
pub fn read(sheet: &Sheet) -> Result<Import, String> {
    let known: Vec<&str> = SECTIONS.to_vec();
    for s in &sheet.sections {
        if !known.iter().any(|k| k.eq_ignore_ascii_case(&s.name)) {
            return Err(format!("unknown section [{}] (sections: {})", s.name.chars().take(40).collect::<String>(), SECTIONS.join(", ")));
        }
    }
    let top = sheet.section("Vessel").map(keys_object).transpose()?.unwrap_or_default();
    let design_data = sheet.section("Design data").map(keys_object).transpose()?.unwrap_or_default();
    let exchanger = sheet.section("Exchanger").map(keys_object).transpose()?.unwrap_or_default();
    let elements = sheet.section("Elements").map(|s| table_objects(s, false)).transpose()?;
    let mut attachments = sheet.section("Nozzles").map(|s| table_objects(s, true)).transpose()?.unwrap_or_default();
    attachments.extend(sheet.section("Attachments").map(|s| table_objects(s, false)).transpose()?.unwrap_or_default());
    let notes = sheet.section("Notes").map(|s| {
        let mut n: Vec<String> = Vec::new();
        if !s.header.first().is_some_and(|h| h.eq_ignore_ascii_case("note")) {
            n.extend(s.header.first().cloned());
        }
        n.extend(s.rows.iter().filter_map(|r| r.first().cloned()).filter(|x| !x.trim().is_empty()));
        n
    });
    let revisions = sheet.section("Revisions").map(|s| table_objects(s, false)).transpose()?;
    let mut extra = sheet.section("Extra").map(keys_object).transpose()?.unwrap_or_default();
    let Some(elements) = elements else {
        let mut top = top;
        if !extra.is_empty() {
            top.insert("extra".into(), Value::Object(std::mem::take(&mut extra)));
        }
        return Ok(Import::Changes { top, design_data, exchanger, elements: Vec::new(), attachments, notes, revisions });
    };
    let mut v = top;
    v.entry("schema").or_insert(json!(crate::model::SCHEMA));
    if !extra.is_empty() {
        v.insert("extra".into(), Value::Object(extra));
    }
    if !design_data.is_empty() {
        v.insert("design_data".into(), Value::Object(design_data));
    }
    if !exchanger.is_empty() {
        v.insert("exchanger".into(), Value::Object(exchanger));
    }
    v.insert("elements".into(), Value::Array(elements));
    v.insert("attachments".into(), Value::Array(attachments));
    if let Some(n) = notes {
        v.insert("notes".into(), json!(n));
    }
    if let Some(r) = revisions {
        v.insert("revisions".into(), Value::Array(r));
    }
    let doc = VesselDoc::from_value(&Value::Object(v)).map_err(|e| e.to_string())?;
    Ok(Import::Whole(Box::new(doc)))
}

// ---------------------------------------------------------------------------------------------
// Commands

fn format_of(cmd: &str, p: &Value, allowed: &[&str], default: &'static str) -> solidcraft_engine::Result<String> {
    match p.get("format") {
        None | Some(Value::Null) => Ok(default.to_string()),
        Some(Value::String(f)) if allowed.contains(&f.as_str()) => Ok(f.clone()),
        Some(_) => Err(bad(cmd, format!("`format` is {}", allowed.join(", ")))),
    }
}

fn path_of<'a>(cmd: &str, p: &'a Value) -> solidcraft_engine::Result<Option<&'a str>> {
    match p.get("path") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(_)) => Ok(str_(p, "path")),
        Some(_) => Err(bad(cmd, "`path` must be a file path")),
    }
}

pub(crate) fn export_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.datasheet.export";
    let format = format_of(cmd, p, &["csv", "tsv", "json", "xlsx"], "csv")?;
    let path = path_of(cmd, p)?;
    let doc = crate::commands::stored_doc(s)?;
    let sheet = export(&doc)?;
    let filename = format!("{}-datasheet.{format}", doc.id);
    let bytes = match format.as_str() {
        "xlsx" => to_xlsx(&sheet).map_err(|e| EngineError::Other(format!("xlsx: {e}")))?,
        "json" => serde_json::to_string_pretty(&to_json(&sheet)).map_err(|e| EngineError::Other(e.to_string()))?.into_bytes(),
        "tsv" => to_text(&sheet, '\t').into_bytes(),
        _ => to_text(&sheet, ',').into_bytes(),
    };
    match path {
        Some(path) => {
            crate::mto::write_out(cmd, path, &bytes)?;
            Ok(json!({"path": path, "filename": filename, "bytes": bytes.len()}))
        }
        None if format == "xlsx" => Err(bad(cmd, "an xlsx workbook needs `path` (where to write it)")),
        None => Ok(json!({"text": String::from_utf8_lossy(&bytes), "filename": filename})),
    }
}

/// The sheet in `p` (`sheet`, `text` or `path`).
fn given_sheet(cmd: &str, p: &Value) -> solidcraft_engine::Result<Sheet> {
    let format = format_of(cmd, p, &["auto", "csv", "tsv", "json"], "auto")?;
    let text = match (p.get("sheet"), p.get("text"), path_of(cmd, p)?) {
        (Some(v), None, None) if v.is_object() => {
            return if v.get("sections").is_some() {
                sheet_from_json(v).map_err(|e| bad(cmd, e))
            } else {
                let doc = VesselDoc::from_value(v)?;
                export(&doc).map_err(EngineError::from)
            };
        }
        (Some(_), None, None) => return Err(bad(cmd, "`sheet` is a JSON datasheet or a vessel document")),
        (None, Some(Value::String(t)), None) => t.clone(),
        (None, Some(_), None) => return Err(bad(cmd, "`text` is the sheet as CSV, tab-separated text or JSON")),
        (None, None, Some(path)) => solidcraft_engine::io::vfs::read_to_string(path, MAX_TEXT).map_err(|e| bad(cmd, format!("`{path}`: {e}")))?,
        (None, None, None) => return Err(bad(cmd, "give `text`, `sheet` or `path`")),
        _ => return Err(bad(cmd, "give one of `text`, `sheet` and `path`")),
    };
    if text.len() > MAX_TEXT {
        return Err(bad(cmd, format!("the sheet is {} KiB; at most {} KiB", text.len() / 1024, MAX_TEXT / 1024)));
    }
    let json_like = text.trim_start().starts_with('{');
    if format == "json" || (format == "auto" && json_like) {
        let v: Value = serde_json::from_str(&text).map_err(|e| bad(cmd, format!("JSON: {e}")))?;
        return given_sheet(cmd, &json!({"sheet": v}));
    }
    let sep = match format.as_str() {
        "csv" => Some(','),
        "tsv" => Some('\t'),
        _ => None,
    };
    let rows = parse_text(&text, sep).map_err(|e| bad(cmd, e))?;
    sheet_from_rows(rows).map_err(|e| bad(cmd, e))
}

/// Lay the changes over `doc` → (added ids, changed ids).
fn apply(cmd: &str, s: &Session, doc: &mut VesselDoc, ch: Import) -> solidcraft_engine::Result<(Vec<String>, Vec<String>)> {
    let Import::Changes { top, design_data, exchanger, elements, attachments, notes, revisions } = ch else {
        return Err(bad(cmd, "not a list of changes"));
    };
    let (mut added, mut changed) = (Vec::new(), Vec::new());
    let mut v = doc.to_value()?;
    merge(&mut v, &Value::Object(top));
    if !design_data.is_empty() {
        let slot = v.as_object_mut().map(|o| o.entry("design_data").or_insert_with(|| json!({})));
        if let Some(slot) = slot {
            merge(slot, &Value::Object(design_data));
        }
    }
    if !exchanger.is_empty() {
        let slot = v.as_object_mut().map(|o| o.entry("exchanger").or_insert_with(|| json!({})));
        if let Some(slot) = slot {
            merge(slot, &Value::Object(exchanger));
        }
    }
    if let Some(n) = notes {
        v["notes"] = json!(n);
    }
    if let Some(r) = revisions {
        v["revisions"] = Value::Array(r);
    }
    *doc = VesselDoc::from_value(&v)?;
    for e in elements {
        let Some(id) = e.get("id").and_then(Value::as_str).map(str::to_string) else { return Err(bad(cmd, "an element row has no `id`")) };
        let Some(pos) = doc.elements.iter().position(|x| x.id == id) else {
            return Err(bad(
                cmd,
                format!(
                    "no element `{}` (a sheet without [Elements] changes the vessel; give the whole sheet to add elements)",
                    id.chars().take(40).collect::<String>()
                ),
            ));
        };
        let mut cur = serde_json::to_value(&doc.elements[pos]).map_err(|e| EngineError::Other(e.to_string()))?;
        merge(&mut cur, &e);
        doc.elements[pos] = serde_json::from_value(cur).map_err(|e| bad(cmd, format!("element `{id}`: {e}")))?;
        changed.push(id);
    }
    for a in attachments {
        let Some(id) = a.get("id").and_then(Value::as_str).map(str::to_string) else {
            return Err(bad(cmd, "an attachment row has no `id` (or `Mark`)"));
        };
        match doc.attachments.iter().position(|x| x.id == id) {
            Some(pos) => {
                let mut cur = serde_json::to_value(&doc.attachments[pos]).map_err(|e| EngineError::Other(e.to_string()))?;
                merge(&mut cur, &a);
                // What only a weld end has goes with a flange given, what only a flange has without.
                if let (Some(f), Some(o)) = (a.get("flange"), cur.as_object_mut()) {
                    for k in if f.is_null() { &["gasket", "bolting", "blind_cover"][..] } else { &["weld_prep"][..] } {
                        o.remove(*k);
                    }
                }
                doc.attachments[pos] = serde_json::from_value(cur).map_err(|e| bad(cmd, format!("`{id}`: {e}")))?;
                changed.push(id);
            }
            None => {
                let kind = a.get("kind").and_then(Value::as_str).unwrap_or("nozzle").to_string();
                let r = crate::edit::resolved(doc)?;
                let mut given = a.clone();
                // An elevation from the datum names its host when the row does not.
                if given.get("host").is_none()
                    && given.pointer("/axial/ref").and_then(Value::as_str) == Some("datum")
                    && let Some(z) = given.pointer("/axial/mm").and_then(Value::as_f64)
                    && let Some(h) = crate::place::host_at(doc, &r, z)
                {
                    given["host"] = json!(h);
                }
                // Plain fields shape the kind's defaults; objects (`flange`, `axial`, …) are merged
                // into them field by field, so a row's `flange.class` keeps the default standard.
                let plain: serde_json::Map<String, Value> = given
                    .as_object()
                    .map(|o| o.iter().filter(|(_, v)| !v.is_object()).map(|(k, v)| (k.clone(), v.clone())).collect())
                    .unwrap_or_default();
                let att = crate::edit::make_attachment(cmd, s, doc, &r, &kind, Some(&Value::Object(plain)))?;
                let mut cur = serde_json::to_value(&att).map_err(|e| EngineError::Other(e.to_string()))?;
                merge(&mut cur, &given);
                let att: crate::model::Attachment = serde_json::from_value(cur).map_err(|e| bad(cmd, format!("`{id}`: {e}")))?;
                added.push(att.id.clone());
                doc.attachments.push(att);
            }
        }
    }
    doc.validate()?;
    Ok((added, changed))
}

pub(crate) fn import_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.datasheet.import";
    let sheet = given_sheet(cmd, p)?;
    let import = read(&sheet).map_err(|e| bad(cmd, e))?;
    let existing = crate::storage::load(s).ok();
    let (doc, mode, added, changed) = match import {
        Import::Whole(doc) => {
            doc.validate()?;
            let ids = doc.elements.iter().map(|e| e.id.clone()).chain(doc.attachments.iter().map(|a| a.id.clone())).collect();
            (*doc, "replace", ids, Vec::new())
        }
        ch => {
            let Some(l) = existing.as_ref() else {
                return Err(bad(cmd, "the design has no vessel: give the whole datasheet (with its [Elements]) or start one with vessel.new"));
            };
            let mut doc = l.doc.clone();
            let (added, changed) = apply(cmd, s, &mut doc, ch)?;
            (doc, "change", added, changed)
        }
    };
    let generated = existing.map(|l| l.generated).unwrap_or_default();
    crate::commands::store(s, &doc, &generated)?;
    let out = json!({"mode": mode, "id": doc.id, "added": added, "changed": changed,
        "elements": doc.elements.len(), "attachments": doc.attachments.len(),
        "nozzles": doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. })).count()});
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_keep_their_type() {
        // `nps` only takes text: written as it is, read back as text.
        assert_eq!(to_cell("nps", &json!("6")), "6");
        assert_eq!(from_cell("nps", "6"), Some(json!("6")));
        // A number stays a number; text that looks like one is quoted where numbers are allowed.
        assert_eq!(to_cell("mm", &json!(600)), "600");
        assert_eq!(from_cell("mm", "600"), Some(json!(600)));
        assert_eq!(to_cell("whatever", &json!("12")), "\"12\"");
        assert_eq!(from_cell("whatever", "\"12\""), Some(json!("12")));
        assert_eq!(from_cell("whatever", "plain text"), Some(json!("plain text")));
        assert_eq!(to_cell("bolting", &json!({})), "{}");
        assert_eq!(from_cell("bolting", "{}"), Some(json!({})));
        assert_eq!(from_cell("mm", "  "), None);
        assert_eq!(to_cell("service", &json!("")), "\"\"");
        assert_eq!(from_cell("service", "\"\""), Some(json!("")));
        assert!(types().get("nps").is_some_and(|t| t.contains("string")));
    }

    #[test]
    fn text_round_trips_through_quotes() {
        let rows = vec![vec!["a,b".to_string(), "say \"hi\"".to_string(), "line\nbreak".to_string()], vec!["x".into()]];
        let sheet = Sheet { sections: vec![Section { name: "Notes".into(), header: vec!["note".into()], rows: rows.clone() }] };
        for sep in [',', '\t'] {
            let text = to_text(&sheet, sep);
            let back = parse_text(&text, Some(sep)).unwrap();
            let head = back.iter().position(|r| r == &vec!["note".to_string()]).unwrap();
            assert_eq!(back[head + 1], rows[0], "{sep:?}");
            assert_eq!(back[head + 2], rows[1]);
        }
        assert_eq!(parse_text("a;b;c\n1;2;3", None).unwrap()[1], vec!["1", "2", "3"]);
        assert!(parse_text(&"x\n".repeat(MAX_ROWS + 1), None).is_err());
    }

    #[test]
    fn paths_set_and_merge() {
        let mut o = Map::new();
        set_path(&mut o, "a.b.c", json!(1)).unwrap();
        set_path(&mut o, "a.d", json!(2)).unwrap();
        assert_eq!(Value::Object(o.clone()), json!({"a": {"b": {"c": 1}, "d": 2}}));
        assert!(set_path(&mut o, "a.b.c.d", json!(1)).is_err());
        assert!(set_path(&mut o, "a..b", json!(1)).is_err());
        let mut base = json!({"x": {"y": 1, "z": 2}, "k": 1});
        merge(&mut base, &json!({"x": {"y": 5}, "k": [1]}));
        assert_eq!(base, json!({"x": {"y": 5, "z": 2}, "k": [1]}));
    }

    #[test]
    fn a_pasted_schedule_is_a_nozzle_table() {
        let text = "Mark\tSize\tRating\tElevation\tOrientation\tProjection\tService\nN7\t4\t300\t1500\t45\t200\tVent\n";
        let sheet = sheet_from_rows(parse_text(text, None).unwrap()).unwrap();
        let Import::Changes { attachments, .. } = read(&sheet).unwrap() else { panic!("changes") };
        assert_eq!(
            attachments[0],
            json!({"id": "N7", "kind": "nozzle", "nps": "4", "flange": {"class": 300}, "axial": {"ref": "datum", "mm": 1500},
                "angle_deg": 45, "projection": {"from": "od", "mm": 200}, "service": "Vent"})
        );
    }

    #[test]
    fn every_reference_vessel_round_trips() {
        for text in [
            include_str!("../tests/reference/vessel-a.json"),
            include_str!("../tests/reference/vessel-b.json"),
            include_str!("../tests/reference/vessel-c.json"),
            include_str!("../tests/reference/d2-column.json"),
            include_str!("../tests/reference/d2-drum.json"),
            include_str!("../tests/reference/every-kind.json"),
        ] {
            let doc = VesselDoc::from_json(text).unwrap();
            let sheet = export(&doc).unwrap();
            for sep in [',', '\t'] {
                let back = sheet_from_rows(parse_text(&to_text(&sheet, sep), Some(sep)).unwrap()).unwrap();
                let Import::Whole(got) = read(&back).unwrap() else { panic!("whole") };
                let mut want = doc.clone();
                // Nozzles come first on the sheet.
                want.attachments.sort_by_key(|a| !matches!(a.kind, AttachmentKind::Nozzle { .. }));
                assert_eq!(*got, want, "{}", doc.id);
            }
            let back = sheet_from_json(&to_json(&sheet)).unwrap();
            assert!(matches!(read(&back).unwrap(), Import::Whole(_)));
        }
    }
}
