// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Material take-off (Plan-2 G.2, `vessel.mto`, `vessel.mto.export`): what the vessel is made
//! from, by stock, summed from the BOM's lines ([`crate::weights::collect`]):
//! - **plates** by material and thickness (net area: the part's volume over its thickness, so
//!   holes and openings are off; shells, cones, skirts, covers, every plate part, and rings cut
//!   from plate);
//! - **heads** by type, diameter and thickness;
//! - **pipe** by material and size (nozzle necks, coils, legs, trunnions, internal pipes);
//!   **tubes** (exchangers) by size;
//! - **flanges** by size, rating, type and facing (nozzle and body flanges);
//! - **bolting**: studs by diameter and length, nuts by diameter;
//! - **gaskets** by description;
//! - **bars and rods** by diameter, **sections** by name; concrete and wire mesh by volume;
//! - everything else by its description.
//!
//! Weights are the BOM's (measured; a part not built is listed at its handbook weight). The
//! shell courses' cut plates (the plate layout, D1.1) are listed apart, gross.

use cad_geom::det::DetMath as _;
use std::collections::BTreeMap;

use serde_json::{Value, json};
use solidcraft_engine::params::{bad, str_};
use solidcraft_engine::{EngineError, Session};

use crate::bom::{self, Item, Stock};
use crate::xlsx::{Cell, Sheet};

/// The groups, in the order they are listed.
pub const GROUPS: [&str; 12] = ["plates", "heads", "pipe", "tubes", "flanges", "studs", "nuts", "gaskets", "bars", "sections", "bulk", "other"];

/// One take-off line.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub group: &'static str,
    pub description: String,
    pub material: String,
    /// Pieces (plates and bulk: the parts that went in).
    pub qty: u32,
    /// What is bought: m² of plate, m of pipe, bar and section, m³ of bulk; pieces otherwise.
    pub amount: f64,
    pub unit: &'static str,
    pub weight_kg: f64,
}

fn mm(x: f64) -> String {
    let r = (x * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-9 { format!("{:.0}", r) } else { format!("{r}") }
}

/// The take-off key of one BOM line: (group, description, unit, amount per the whole line).
fn key(it: &Item) -> (&'static str, String, &'static str, f64) {
    let n = f64::from(it.qty.max(1));
    let vol = it.volume_mm3.or(it.handbook_mm3).unwrap_or(0.0);
    let m = it.material.to_ascii_lowercase();
    if m.contains("concrete") || m.contains("wire mesh") {
        return ("bulk", it.material.clone(), "m³", vol * 1e-9);
    }
    match &it.stock {
        Stock::Plate { thk } if *thk > 0.0 => ("plates", format!("plate {} thk", mm(*thk)), "m²", vol / thk * 1e-6),
        Stock::Head { spec } => ("heads", spec.clone(), "pcs", n),
        Stock::Pipe { od, wall, length, size } => {
            let tube = size.as_deref().is_some_and(|s| s.starts_with("tube"));
            let what = match size {
                Some(s) if tube => s.clone(),
                Some(s) => format!("pipe {s} (OD {} x {})", mm(*od), mm(*wall)),
                None => format!("pipe OD {} x {}", mm(*od), mm(*wall)),
            };
            (if tube { "tubes" } else { "pipe" }, what, "m", length * n * 1e-3)
        }
        Stock::Flange { spec } => ("flanges", spec.clone(), "pcs", n),
        Stock::Stud { dia, length } => ("studs", format!("stud bolt {} x {}", crate::bom::bolt_size(*dia), mm(*length)), "pcs", n),
        Stock::Nut { dia } => ("nuts", format!("heavy hex nut {}", crate::bom::bolt_size(*dia)), "pcs", n),
        Stock::Gasket => ("gaskets", it.description.clone(), "pcs", n),
        Stock::Bar { dia, length } => ("bars", format!("round bar dia {}", mm(*dia)), "m", length * n * 1e-3),
        Stock::Section { name, length } => ("sections", name.clone(), "m", length * n * 1e-3),
        Stock::Plate { .. } | Stock::Other => ("other", it.description.clone(), "pcs", n),
    }
}

/// The take-off of `items`, grouped and sorted.
pub fn lines(items: &[Item]) -> Vec<Line> {
    let mut map: BTreeMap<(usize, String, String), Line> = BTreeMap::new();
    for it in items {
        let (group, description, unit, amount) = key(it);
        let kg = it.weight_kg().or_else(|| it.handbook_kg()).unwrap_or(0.0);
        let g = GROUPS.iter().position(|x| *x == group).unwrap_or(GROUPS.len());
        let slot = map.entry((g, it.material.clone(), description.clone())).or_insert_with(|| Line {
            group,
            description,
            material: it.material.clone(),
            qty: 0,
            amount: 0.0,
            unit,
            weight_kg: 0.0,
        });
        slot.qty = slot.qty.saturating_add(it.qty.max(1));
        slot.amount += amount;
        slot.weight_kg += kg;
    }
    let mut out: Vec<Line> = map.into_values().collect();
    // Plates: thinnest first within a material (the BTreeMap sorted the text).
    out.sort_by(|a, b| {
        let ga = GROUPS.iter().position(|x| *x == a.group);
        let gb = GROUPS.iter().position(|x| *x == b.group);
        ga.cmp(&gb).then_with(|| a.material.cmp(&b.material)).then_with(|| natural(&a.description).cmp(&natural(&b.description)))
    });
    out
}

/// A sort key that orders the numbers inside text by value (`plate 8` before `plate 10`).
fn natural(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push((std::mem::take(&mut text), num.parse::<u64>().unwrap_or(u64::MAX)));
                num.clear();
            }
            text.push(c);
        }
    }
    out.push((text, num.parse::<u64>().unwrap_or(0)));
    out
}

fn round(x: f64, digits: i32) -> f64 {
    let f = 10f64.det_powi(digits);
    (x * f).round() / f
}

fn line_json(l: &Line) -> Value {
    json!({"group": l.group, "description": l.description, "material": l.material, "qty": l.qty,
        "amount": round(l.amount, 3), "unit": l.unit, "weight_kg": bom::round2(l.weight_kg)})
}

/// The shell courses' cut plates (where a plate layout is given).
fn shell_plates(doc: &crate::model::VesselDoc, r: &crate::eval::Resolved) -> Vec<Value> {
    let (rings, _, _, _) = crate::shapes::plate_layout(doc, r);
    rings
        .iter()
        .map(|p| {
            let t = r.station(&p.element).map_or(0.0, |st| st.thickness);
            let material = doc
                .elements
                .iter()
                .find(|e| e.id == p.element)
                .and_then(|e| e.material.clone())
                .unwrap_or_else(|| doc.global.default_material.clone());
            let mean_d = p.r_from + p.r_to - t;
            json!({"element": p.element, "ring": p.ring, "plates": p.plates, "thickness_mm": t, "material": material,
                "width_mm": bom::round2(p.z_to - p.z_from), "length_mm": bom::round2(std::f64::consts::PI * mean_d / f64::from(p.plates.max(1)))})
        })
        .collect()
}

/// `vessel.mto`'s reply.
pub fn mto(s: &mut Session) -> solidcraft_engine::Result<Value> {
    let c = crate::weights::collect(s)?;
    let lines = lines(&c.items);
    let total: f64 = lines.iter().map(|l| l.weight_kg).sum();
    let bom_kg: f64 = c.items.iter().filter_map(Item::weight_kg).sum();
    let mut groups = Vec::new();
    for g in GROUPS {
        let mine: Vec<Value> = lines.iter().filter(|l| l.group == g).map(line_json).collect();
        if !mine.is_empty() {
            let kg: f64 = lines.iter().filter(|l| l.group == g).map(|l| l.weight_kg).sum();
            groups.push(json!({"group": g, "weight_kg": bom::round2(kg), "lines": mine}));
        }
    }
    Ok(json!({
        "vessel": c.doc.id,
        "groups": groups,
        "total_kg": bom::round2(total),
        "bom_measured_kg": bom::round2(bom_kg),
        "shell_plates": shell_plates(&c.doc, &c.r),
        "warnings": c.warnings,
    }))
}

pub(crate) fn mto_cmd(s: &mut Session, _p: &Value) -> solidcraft_engine::Result<Value> {
    mto(s)
}

/// CSV text: one quoted field where needed (RFC 4180).
pub fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

const HEADER: [&str; 7] = ["group", "description", "material", "qty", "amount", "unit", "weight_kg"];

fn csv(m: &Value) -> String {
    let mut out = HEADER.join(",") + "\n";
    let text = |v: &Value| match v {
        Value::String(s) => csv_field(s),
        Value::Null => String::new(),
        v => v.to_string(),
    };
    for g in m["groups"].as_array().into_iter().flatten() {
        for l in g["lines"].as_array().into_iter().flatten() {
            let row: Vec<String> = HEADER.iter().map(|k| text(&l[*k])).collect();
            out.push_str(&row.join(","));
            out.push('\n');
        }
    }
    out.push_str(&format!("total,,,,,kg,{}\n", text(&m["total_kg"])));
    let plates = m["shell_plates"].as_array().cloned().unwrap_or_default();
    if !plates.is_empty() {
        out.push_str("\nshell plates (cut sizes)\nelement,ring,plates,thickness_mm,material,width_mm,length_mm\n");
        for p in plates {
            let row: Vec<String> =
                ["element", "ring", "plates", "thickness_mm", "material", "width_mm", "length_mm"].iter().map(|k| text(&p[*k])).collect();
            out.push_str(&row.join(","));
            out.push('\n');
        }
    }
    out
}

fn cell(v: &Value) -> Cell {
    match v {
        Value::Number(n) => n.as_f64().map_or(Cell::Empty, Cell::from),
        Value::String(s) => Cell::Text(s.clone()),
        Value::Null => Cell::Empty,
        v => Cell::Text(v.to_string()),
    }
}

/// The workbook: the take-off, and the shell plates when there is a layout.
fn workbook(m: &Value) -> Result<Vec<u8>, String> {
    let mut rows = vec![HEADER.iter().map(|h| Cell::Head((*h).to_string())).collect::<Vec<_>>()];
    for g in m["groups"].as_array().into_iter().flatten() {
        for l in g["lines"].as_array().into_iter().flatten() {
            rows.push(HEADER.iter().map(|k| cell(&l[*k])).collect());
        }
    }
    rows.push(vec![Cell::Head("total".into()), Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty, Cell::from("kg"), cell(&m["total_kg"])]);
    let mut sheets = vec![Sheet { name: "MTO".into(), rows }];
    let plates = m["shell_plates"].as_array().cloned().unwrap_or_default();
    if !plates.is_empty() {
        let cols = ["element", "ring", "plates", "thickness_mm", "material", "width_mm", "length_mm"];
        let mut rows = vec![cols.iter().map(|h| Cell::Head((*h).to_string())).collect::<Vec<_>>()];
        rows.extend(plates.iter().map(|p| cols.iter().map(|k| cell(&p[*k])).collect()));
        sheets.push(Sheet { name: "Shell plates".into(), rows });
    }
    crate::xlsx::write(&sheets)
}

/// Write `bytes` to `path` (desktop; `/downloads/<name>` in the browser becomes a download).
pub(crate) fn write_out(cmd: &str, path: &str, bytes: &[u8]) -> solidcraft_engine::Result<()> {
    if path.trim().is_empty() || path.len() > 4096 {
        return Err(bad(cmd, "`path` must be a file path"));
    }
    solidcraft_engine::io::vfs::write(path, bytes).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}

pub(crate) fn mto_export(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.mto.export";
    let format = match p.get("format") {
        None | Some(Value::Null) => "csv",
        Some(Value::String(f)) if ["csv", "xlsx", "json"].contains(&f.as_str()) => f.as_str(),
        Some(_) => return Err(bad(cmd, "`format` is csv, xlsx or json")),
    };
    let path = match p.get("path") {
        None | Some(Value::Null) => None,
        Some(Value::String(_)) => str_(p, "path"),
        Some(_) => return Err(bad(cmd, "`path` must be a file path")),
    };
    let m = mto(s)?;
    let filename = format!("{}-mto.{format}", m["vessel"].as_str().unwrap_or("vessel"));
    let bytes = match format {
        "xlsx" => workbook(&m).map_err(|e| EngineError::Other(format!("xlsx: {e}")))?,
        "json" => serde_json::to_string_pretty(&m).map_err(|e| EngineError::Other(e.to_string()))?.into_bytes(),
        _ => csv(&m).into_bytes(),
    };
    match path {
        Some(path) => {
            write_out(cmd, path, &bytes)?;
            Ok(json!({"path": path, "filename": filename, "bytes": bytes.len(), "warnings": m["warnings"]}))
        }
        None if format == "xlsx" => Err(bad(cmd, "an xlsx workbook needs `path` (where to write it)")),
        None => Ok(json!({"text": String::from_utf8_lossy(&bytes), "filename": filename, "warnings": m["warnings"]})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(stock: Stock, qty: u32, vol: f64, material: &str) -> Item {
        Item {
            id: "X".into(),
            body: None,
            description: "thing".into(),
            material: material.into(),
            qty,
            basis: "measured",
            volume_mm3: Some(vol),
            handbook_mm3: None,
            handbook_rule: None,
            density: 7850.0,
            cog: None,
            kind: "cylinder".into(),
            stock,
        }
    }

    #[test]
    fn lines_group_by_stock() {
        let items = vec![
            item(Stock::Plate { thk: 10.0 }, 1, 1e9, "SA-516"),
            item(Stock::Plate { thk: 10.0 }, 1, 1e9, "SA-516"),
            item(Stock::Plate { thk: 8.0 }, 1, 8e8, "SA-516"),
            item(Stock::Stud { dia: 16.0, length: 90.0 }, 8, 1e5, "bolting steel"),
            item(Stock::Pipe { od: 168.3, wall: 7.11, length: 500.0, size: Some("NPS 6 sch STD".into()) }, 1, 1e6, "SA-106"),
            item(Stock::Other, 1, 1e6, "concrete"),
        ];
        let l = lines(&items);
        let plate10 = l.iter().find(|x| x.description == "plate 10 thk").unwrap();
        assert_eq!(plate10.qty, 2);
        assert!((plate10.amount - 200.0).abs() < 1e-9, "{plate10:?}");
        assert!((plate10.weight_kg - 2.0 * 7850.0).abs() < 1e-6);
        // Thinner plate first.
        let i8 = l.iter().position(|x| x.description == "plate 8 thk").unwrap();
        let i10 = l.iter().position(|x| x.description == "plate 10 thk").unwrap();
        assert!(i8 < i10);
        let studs = l.iter().find(|x| x.group == "studs").unwrap();
        assert_eq!((studs.qty, studs.amount), (8, 8.0));
        assert_eq!(studs.description, "stud bolt M16 x 90");
        let pipe = l.iter().find(|x| x.group == "pipe").unwrap();
        assert!((pipe.amount - 0.5).abs() < 1e-12);
        assert!(l.iter().any(|x| x.group == "bulk" && x.unit == "m³"));
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }
}
