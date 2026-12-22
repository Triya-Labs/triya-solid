// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! What Triya generated on a GA drawing, kept in the drawing's own properties under
//! [`PROPERTY`] (upstream keeps other tools' property keys untouched), so `vessel.ga.update`
//! knows which records are its own (Plan-2 F1.4):
//!
//! - **views** and **sheets** by role, made once and then left to the user: moved, rescaled or
//!   restyled by hand, they stay so; a view the user deleted is not made again.
//! - **items** (dimensions, marks, view titles, centre lines) by a rule key, each with a
//!   fingerprint of its record as generated: an update replaces an item whose record still has
//!   that fingerprint, keeps one the user edited (and adds no second copy), and does not bring
//!   back one the user deleted (its key goes to `removed`).
//! - **data** (the tables' grids and cell texts, the orientation diagram, the revision table): the
//!   vessel's data drawn on paper, rebuilt by every update.
//!
//! Anything else on the drawing was added by hand and is never touched.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::Session;

/// The drawing property the registry is kept under.
pub const PROPERTY: &str = "in.openengtools.triya.ga";
/// The registry's format.
pub const SCHEMA: &str = "triya.ga/1";

/// One generated item: its kind, its id and its record's fingerprint when generated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: String,
    pub id: String,
    pub hash: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registry {
    pub schema: String,
    /// The vessel's id when generated.
    pub vessel: String,
    /// Sheets by role (`ga`, `orientation`).
    pub sheets: BTreeMap<String, String>,
    /// Views by role (`elevation`, `plan`, `section`).
    pub views: BTreeMap<String, String>,
    /// Rule-keyed items.
    pub items: BTreeMap<String, Item>,
    /// Keys whose item the user deleted.
    pub removed: Vec<String>,
    /// Rebuilt-every-time records: (kind, id).
    pub data: Vec<(String, String)>,
    /// A detail view's middle on its parent's plane (model mm), by the view's key: inspect
    /// answers a detail's extents as its parent's (Plan-2 F2).
    pub regions: BTreeMap<String, [f64; 2]>,
}

impl Registry {
    /// The open drawing's registry; an empty one when it has none or it can't be read.
    pub fn load(s: &mut Session) -> Registry {
        let Ok(p) = crate::call(s, "drawing.properties", json!({})) else { return Registry::default() };
        p.pointer(&format!("/metadata/{}", PROPERTY.replace('/', "~1")))
            .cloned()
            .and_then(|v| serde_json::from_value::<Registry>(v).ok())
            .filter(|r| r.schema == SCHEMA)
            .unwrap_or_default()
    }

    /// Kept in the open drawing's properties.
    pub fn save(&mut self, s: &mut Session) -> solidcraft_engine::Result<()> {
        self.schema = SCHEMA.to_string();
        let value = serde_json::to_value(&*self).map_err(|e| solidcraft_engine::EngineError::Other(e.to_string()))?;
        crate::call(s, "drawing.properties.set", json!({"key": PROPERTY, "value": value})).map(|_| ())
    }
}

/// A record's fingerprint: FNV-1a over its JSON with the values a drawing refreshes on its own
/// (a dimension's last good reading) left out, so only a change by hand changes it.
pub fn fingerprint(record: &Value) -> String {
    fn strip(v: &Value) -> Value {
        match v {
            Value::Object(o) => {
                Value::Object(o.iter().filter(|(k, _)| !matches!(k.as_str(), "last_good" | "status")).map(|(k, v)| (k.clone(), strip(v))).collect())
            }
            Value::Array(a) => Value::Array(a.iter().map(strip).collect()),
            other => other.clone(),
        }
    }
    let text = strip(record).to_string();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The inspect command of an item kind and the parameter naming it (a dimension's record is read
/// from the drawing, see [`record`]).
fn inspect_of(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "note" => ("drawing.note.inspect", "note"),
        "centre_line" => ("drawing.center_line.inspect", "line"),
        "centre_mark" => ("drawing.center_mark.inspect", "mark"),
        "table" => ("drawing.table.inspect", "table"),
        _ => return None,
    })
}

/// An item's record as the drawing has it now: `None` when it is gone.
pub fn record(s: &mut Session, kind: &str, id: &str) -> Option<Value> {
    if kind == "dimension" {
        // Read from the drawing itself: since v0.69 inspect also lays the dimension out, and on a
        // view with centre lines that draws the whole view again, for every dimension.
        let id = solidcraft_engine::doc::ids::decode(id)?;
        return serde_json::to_value(s.drawing("vessel.ga.update").ok()?.dimension(id)?).ok();
    }
    let (cmd, key) = inspect_of(kind)?;
    let r = crate::call(s, cmd, json!({ key: id })).ok()?;
    r.get("record").cloned().or(Some(r))
}

/// The open drawing's objects of these ids deleted in one go (a view takes its annotations);
/// ids it no longer has are skipped.
pub fn delete(s: &mut Session, ids: &[String]) -> solidcraft_engine::Result<()> {
    let Some(drawing) = s.open_drawing.map(solidcraft_engine::doc::ids::encode) else { return Ok(()) };
    for chunk in ids.chunks(256) {
        let items: Vec<Value> = chunk.iter().map(|id| json!({"type": "drawing", "drawing": drawing, "object": id})).collect();
        if crate::call(s, "selection.delete", json!({ "items": items })).is_err() {
            // One of them is gone already: one at a time, skipping those.
            for it in items {
                let _ = crate::call(s, "selection.delete", json!({ "items": [it] }));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_ignore_what_the_drawing_refreshes_itself() {
        let a = json!({"id": "x", "offset_mm": 10, "last_good": 2500.0});
        let b = json!({"id": "x", "offset_mm": 10, "last_good": 2600.0});
        let c = json!({"id": "x", "offset_mm": 12, "last_good": 2500.0});
        assert_eq!(fingerprint(&a), fingerprint(&b));
        assert_ne!(fingerprint(&a), fingerprint(&c));
        let r = Registry { vessel: "V".into(), ..Default::default() };
        let back: Registry = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }
}
