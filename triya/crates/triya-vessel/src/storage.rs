// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Where the vessel lives in a design (Plan-2 B.2, ADR-0005 amendment 1).
//!
//! **Plugin data** (the default since 1.0): the model is the design's plugin file
//! [`MODEL_KEY`] (`triya/model.json`), what the last regeneration built is [`REGEN_KEY`], and
//! [`META_KEY`] is upstream's record of who wrote them (`<plugin-id>/meta.json`,
//! `solidcraft_doc::plugin_data`). Upstream keeps plugin files byte for byte in `.sc`
//! containers, whether or not anything reads them, so the model has no size cap beyond
//! [`crate::model::MAX_JSON_BYTES`] and no chunking. A small marker stays in the metadata under
//! [`METADATA_KEY`] (`{"schema", "store": "plugin_data", "model": MODEL_KEY}`), so "does this
//! design have a vessel" is one metadata lookup, as before.
//!
//! **Metadata** (the beta's layout, and the fallback): the marker holds the document itself
//! (`"doc"`) or, past [`CHUNK_BYTES`], up to [`MAX_CHUNKS`] text chunks of it, plus `generated`.
//! A design with plugin data can only be saved as a container: upstream refuses a plain JSON save
//! of it. `vessel.storage {to: "metadata"}` moves a vessel that fits into the metadata for such a
//! save, and `{to: "plugin_data"}` moves it back.
//!
//! Reading takes either layout (a marker without `store` is the beta's metadata layout). Writing
//! keeps the layout the marker names; a beta design is moved to plugin data the first time a
//! command stores it.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use solidcraft_engine::doc::metadata::Owner;
use solidcraft_engine::{EngineError, Session};

use crate::model::{SCHEMA, VesselDoc};

/// The reverse-DNS metadata key of the vessel's marker (and, in the metadata layout, its data).
pub const METADATA_KEY: &str = "in.openengtools.triya.vessel";
/// Triya's plugin-data folder (`<plugin-id>/` in upstream's terms).
pub const PLUGIN_ID: &str = "triya";
/// The model, `triya.vessel/1.0` JSON.
pub const MODEL_KEY: &str = "triya/model.json";
/// What the last regeneration built: features, folder and parts with their fingerprints.
pub const REGEN_KEY: &str = "triya/regen.json";
/// Upstream's record of who wrote the plugin data.
pub const META_KEY: &str = "triya/meta.json";
/// The data format number in [`META_KEY`] (1: model 1.0).
pub const DATA_FORMAT: u32 = 1;

/// The vessel JSON goes into numbered chunk keys when the document serialises to more than this
/// (one metadata value is limited to 64 KiB upstream).
pub const CHUNK_BYTES: usize = 60 * 1024;
/// At most this many chunks (upstream limits all metadata to 256 KiB).
pub const MAX_CHUNKS: usize = 4;
/// Most part records read back.
pub const MAX_PARTS: usize = 2_000;

/// Where a vessel is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    PluginData,
    Metadata,
}

impl Store {
    pub fn name(self) -> &'static str {
        match self {
            Store::PluginData => "plugin_data",
            Store::Metadata => "metadata",
        }
    }

    pub fn parse(s: &str) -> Option<Store> {
        match s {
            "plugin_data" => Some(Store::PluginData),
            "metadata" => Some(Store::Metadata),
            _ => None,
        }
    }
}

/// What one part of the vessel (an element, a nozzle, a support) was built from and into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartRecord {
    /// Fingerprint of everything the part was built from (`regen::fingerprint`).
    pub fp: u64,
    /// The timeline features it made.
    pub features: Vec<u64>,
    /// A nozzle cut into its host: rebuilding it means rebuilding the host.
    pub joined_to: Option<String>,
    /// The regenerate report of a nozzle or support, repeated when it is kept.
    pub report: Value,
}

/// The features a regeneration made, the timeline folder that holds them, and its parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generated {
    pub features: Vec<u64>,
    /// The timeline folder (`Vessel <id>`) the features sit in.
    pub group: Option<solidcraft_engine::doc::ids::ObjectId>,
    /// By part id (an element's or attachment's id). Empty for a beta regeneration: everything
    /// it built counts as one unknown part, rebuilt in full.
    pub parts: BTreeMap<String, PartRecord>,
}

impl Generated {
    pub fn to_json(&self) -> Value {
        let parts: serde_json::Map<String, Value> = self
            .parts
            .iter()
            .map(|(k, p)| {
                let mut v = json!({"fp": format!("{:016x}", p.fp), "features": p.features});
                if let Some(h) = &p.joined_to {
                    v["joined_to"] = json!(h);
                }
                if !p.report.is_null() {
                    v["report"] = p.report.clone();
                }
                (k.clone(), v)
            })
            .collect();
        json!({"features": self.features, "group": self.group, "parts": parts})
    }

    /// Read leniently: anything malformed reads as absent (the next regeneration rebuilds it).
    pub fn from_json(g: Option<&Value>) -> Generated {
        let ids = |v: Option<&Value>| -> Vec<u64> {
            v.and_then(Value::as_array).map(|a| a.iter().take(crate::emit::MAX_STEPS).filter_map(Value::as_u64).collect()).unwrap_or_default()
        };
        let features = ids(g.and_then(|g| g.get("features")));
        let group = g.and_then(|g| g.get("group")).and_then(solidcraft_engine::doc::ids::ObjectId::from_json);
        let mut parts = BTreeMap::new();
        if let Some(map) = g.and_then(|g| g.get("parts")).and_then(Value::as_object) {
            for (k, v) in map.iter().take(MAX_PARTS) {
                let Some(fp) = v.get("fp").and_then(Value::as_str).and_then(|h| u64::from_str_radix(h, 16).ok()) else { continue };
                let joined_to = v.get("joined_to").and_then(Value::as_str).map(str::to_string);
                let report = v.get("report").cloned().unwrap_or(Value::Null);
                parts.insert(k.clone(), PartRecord { fp, features: ids(v.get("features")), joined_to, report });
            }
        }
        Generated { features, group, parts }
    }
}

/// A stored vessel, read back.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub doc: VesselDoc,
    pub generated: Generated,
    pub store: Store,
    /// The marker names no `store`: the beta's metadata layout.
    pub legacy: bool,
    /// The schema the stored document was upgraded from (`triya.vessel/0.1`).
    pub migrated_from: Option<&'static str>,
}

/// The metadata key of chunk `n` (1-based); it holds `{"text": <a piece of the JSON>}`.
pub fn chunk_key(n: usize) -> String {
    format!("{METADATA_KEY}.chunk-{n}")
}

fn other(e: impl std::fmt::Display) -> EngineError {
    EngineError::Other(e.to_string())
}

pub fn has_vessel(s: &Session) -> bool {
    s.doc.metadata.get(METADATA_KEY).is_some()
}

/// The stored vessel and what its last regeneration made.
pub fn load(s: &Session) -> solidcraft_engine::Result<Loaded> {
    let head = s.doc.metadata.get(METADATA_KEY).ok_or_else(|| other("the design has no vessel (vessel.new first)"))?;
    let legacy = head.get("store").is_none();
    let store = match head.get("store") {
        None => Store::Metadata,
        Some(v) => v.as_str().and_then(Store::parse).ok_or_else(|| other(format!("`{METADATA_KEY}.store` must be plugin_data or metadata")))?,
    };
    let (doc, migrated_from, generated) = match store {
        Store::PluginData => {
            let bytes = s.doc.plugin_data.get(MODEL_KEY).ok_or_else(|| other(format!("the vessel's plugin file `{MODEL_KEY}` is missing")))?;
            let text = std::str::from_utf8(bytes.as_bytes()).map_err(|_| other(format!("`{MODEL_KEY}` is not UTF-8 text")))?;
            if text.len() > crate::model::MAX_JSON_BYTES {
                return Err(other(format!("`{MODEL_KEY}` is larger than {} MiB", crate::model::MAX_JSON_BYTES >> 20)));
            }
            let v: Value = serde_json::from_str(text).map_err(|e| other(format!("`{MODEL_KEY}`: {e}")))?;
            let (doc, from) = VesselDoc::from_value_migrating(&v)?;
            let regen = s.doc.plugin_data.get(REGEN_KEY).and_then(|b| serde_json::from_slice::<Value>(b.as_bytes()).ok());
            (doc, from, Generated::from_json(regen.as_ref()))
        }
        Store::Metadata => {
            let (doc, from) = match (head.get("doc"), head.get("chunks").and_then(Value::as_u64)) {
                (Some(doc), _) => VesselDoc::from_value_migrating(doc)?,
                (None, Some(n)) if (1..=MAX_CHUNKS as u64).contains(&n) => {
                    let mut text = String::new();
                    for i in 1..=n as usize {
                        let part = s.doc.metadata.get(&chunk_key(i)).and_then(|c| c.get("text")).and_then(Value::as_str);
                        text.push_str(part.ok_or_else(|| other(format!("the vessel's chunk {i} of {n} is missing")))?);
                    }
                    let v: Value = serde_json::from_str(&text).map_err(|e| other(format!("vessel JSON: {e}")))?;
                    VesselDoc::from_value_migrating(&v)?
                }
                (None, Some(n)) => return Err(other(format!("the vessel is stored in {n} chunks; at most {MAX_CHUNKS} are read"))),
                (None, None) => return Err(other(format!("`{METADATA_KEY}` holds no `doc`"))),
            };
            (doc, from, Generated::from_json(head.get("generated")))
        }
    };
    Ok(Loaded { doc, generated, store, legacy, migrated_from })
}

/// `text` split into pieces whose JSON string form stays within `limit` bytes.
fn split_escaped(text: &str, limit: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut piece = String::new();
    let mut cost = 2; // the quotes
    for c in text.chars() {
        let n = match c {
            '"' | '\\' | '\n' | '\r' | '\t' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        };
        if cost + n > limit && !piece.is_empty() {
            pieces.push(std::mem::take(&mut piece));
            cost = 2;
        }
        piece.push(c);
        cost += n;
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

/// The layout the next store uses: the marker's, a beta (unmarked) design moving to plugin data.
pub fn current_store(s: &Session) -> Store {
    match s.doc.metadata.get(METADATA_KEY).and_then(|h| h.get("store")).and_then(Value::as_str).and_then(Store::parse) {
        Some(st) => st,
        None => Store::PluginData,
    }
}

/// Store the vessel (validated) and what was generated, in the layout the design uses.
pub fn store(s: &mut Session, doc: &VesselDoc, generated: &Generated) -> solidcraft_engine::Result<()> {
    store_in(s, doc, generated, current_store(s))
}

/// Store the vessel in `to`, removing it from the other layout. Writes only what changed, so a
/// store of the same vessel leaves the design untouched.
pub fn store_in(s: &mut Session, doc: &VesselDoc, generated: &Generated, to: Store) -> solidcraft_engine::Result<()> {
    doc.validate()?;
    let value = doc.to_value()?;
    let text = serde_json::to_string(&value).map_err(other)?;
    let fail = |e: solidcraft_engine::doc::DocError| other(format!("cannot store the vessel: {e}"));
    let mut meta = s.doc.metadata.clone();
    for i in 1..=MAX_CHUNKS {
        meta.remove(&chunk_key(i));
    }
    let mut plugin = s.doc.plugin_data.clone();
    match to {
        Store::PluginData => {
            if text.len() > crate::model::MAX_JSON_BYTES {
                return Err(other(format!("the vessel document is {} KiB; at most {} MiB", text.len() / 1024, crate::model::MAX_JSON_BYTES >> 20)));
            }
            let regen = serde_json::to_vec(&generated.to_json()).map_err(other)?;
            let meta_record =
                json!({"plugin": PLUGIN_ID, "name": triya_brand::APP_NAME, "plugin_version": triya_brand::VERSION, "format": DATA_FORMAT});
            let meta_bytes = serde_json::to_vec(&meta_record).map_err(other)?;
            plugin.insert(MODEL_KEY.into(), text.into_bytes().into());
            plugin.insert(REGEN_KEY.into(), regen.into());
            plugin.insert(META_KEY.into(), meta_bytes.into());
            meta.set(Owner::Design, METADATA_KEY, json!({"schema": SCHEMA, "store": Store::PluginData.name(), "model": MODEL_KEY})).map_err(fail)?;
        }
        Store::Metadata => {
            let gen_ = generated.to_json();
            let head = if text.len() <= CHUNK_BYTES {
                json!({"schema": SCHEMA, "store": Store::Metadata.name(), "doc": value, "generated": gen_})
            } else {
                // Upstream wants an object under each key: `{"text": …}`, the wrapper inside the budget.
                let pieces = split_escaped(&text, CHUNK_BYTES - 16);
                if pieces.len() > MAX_CHUNKS {
                    return Err(other(format!(
                        "the vessel document is {} KiB; at most {} KiB can be kept in the design's metadata (keep it in plugin data: vessel.storage {{to: \"plugin_data\"}})",
                        text.len() / 1024,
                        MAX_CHUNKS * CHUNK_BYTES / 1024
                    )));
                }
                for (i, piece) in pieces.iter().enumerate() {
                    meta.set(Owner::Design, &chunk_key(i + 1), json!({"text": piece})).map_err(fail)?;
                }
                json!({"schema": SCHEMA, "store": Store::Metadata.name(), "chunks": pieces.len(), "generated": gen_})
            };
            meta.set(Owner::Design, METADATA_KEY, head).map_err(fail)?;
            plugin.retain(|k, _| !k.starts_with("triya/"));
        }
    }
    if meta != s.doc.metadata {
        s.doc_mut().metadata = meta;
    }
    if plugin != s.doc.plugin_data {
        s.doc_mut().plugin_data = plugin;
    }
    Ok(())
}

/// Remove the vessel from the design (both layouts).
pub fn remove(s: &mut Session) {
    let mut meta = s.doc.metadata.clone();
    meta.remove(METADATA_KEY);
    for i in 1..=MAX_CHUNKS {
        meta.remove(&chunk_key(i));
    }
    if meta != s.doc.metadata {
        s.doc_mut().metadata = meta;
    }
    if s.doc.plugin_data.keys().any(|k| k.starts_with("triya/")) {
        s.doc_mut().plugin_data.retain(|k, _| !k.starts_with("triya/"));
    }
}
