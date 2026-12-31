// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The sample library (Plan-2 H.2): eleven vessels and eight TEMA exchangers, finished designs to
//! open, look at and change (`vessel.sample.list`, `vessel.sample.open`). Templates
//! (`vessel.template.*`) are starting shapes that resize; samples open as they are.
//!
//! The documents are in `triya-vessel/samples/`. The exchangers were made by `hx.new` with
//! its defaults (`triya-hx/src/sample_tests.rs` writes them again with `TRIYA_WRITE_SAMPLES=1`);
//! they regenerate only where `triya_hx::register()` has run, as in every Triya app.

use serde_json::{Value, json};
use solidcraft_engine::params::bad;
use solidcraft_engine::schema::{TypedContract, output_schema_for};
use solidcraft_engine::{CommandSpec, EngineError, Session};

use crate::commands::{TAB, store};
use crate::model::{Orientation, VesselDoc};
use crate::schema::{SampleInfo, SampleListParams, SampleListReply, SampleOpenParams, SampleOpenReply};
use crate::storage;

/// The samples, vessels first, in the order the gallery shows them.
pub const SAMPLES: [(&str, &str); 19] = [
    ("vessel-a", include_str!("../samples/vessel-a.json")),
    ("vessel-b", include_str!("../samples/vessel-b.json")),
    ("vessel-c", include_str!("../samples/vessel-c.json")),
    ("nozzles", include_str!("../samples/nozzles.json")),
    ("column", include_str!("../samples/column.json")),
    ("separator", include_str!("../samples/separator.json")),
    ("jacketed-reactor", include_str!("../samples/jacketed-reactor.json")),
    ("knock-out-drum", include_str!("../samples/knock-out-drum.json")),
    ("air-receiver", include_str!("../samples/air-receiver.json")),
    ("storage-on-lugs", include_str!("../samples/storage-on-lugs.json")),
    ("filter-bolted-cover", include_str!("../samples/filter-bolted-cover.json")),
    ("hx-aes", include_str!("../samples/hx-aes.json")),
    ("hx-bem", include_str!("../samples/hx-bem.json")),
    ("hx-beu", include_str!("../samples/hx-beu.json")),
    ("hx-ael", include_str!("../samples/hx-ael.json")),
    ("hx-aep", include_str!("../samples/hx-aep.json")),
    ("hx-aet", include_str!("../samples/hx-aet.json")),
    ("hx-aew", include_str!("../samples/hx-aew.json")),
    ("hx-akt", include_str!("../samples/hx-akt.json")),
];

/// A sample's document.
pub fn sample(id: &str) -> Option<crate::Result<VesselDoc>> {
    SAMPLES.iter().find(|(s, _)| *s == id).map(|(_, text)| VesselDoc::from_json(text))
}

/// What the gallery and `vessel.sample.list` show of a sample.
pub fn info(id: &str, doc: &VesselDoc) -> SampleInfo {
    let r = crate::eval::resolve(doc).ok();
    SampleInfo {
        id: id.to_string(),
        title: doc.title.clone().unwrap_or_else(|| id.to_string()),
        description: doc.notes.first().cloned().unwrap_or_default(),
        kind: if doc.exchanger.is_some() { "exchanger" } else { "vessel" }.to_string(),
        tag: doc.id.clone(),
        orientation: if doc.global.orientation == Orientation::Vertical { "vertical" } else { "horizontal" }.to_string(),
        diameter_mm: doc.elements.iter().find_map(|e| e.diameter_mm).unwrap_or(0.0),
        // Tangent line to tangent line, or the overall length when a cover closes one end.
        length_mm: r.map(|r| r.tl_to_tl().unwrap_or(r.z_max - r.z_min)).unwrap_or(0.0),
        attachments: doc.attachments.len(),
    }
}

fn parse<P: serde::de::DeserializeOwned>(cmd: &str, p: &Value) -> solidcraft_engine::Result<P> {
    let p = if p.is_null() { json!({}) } else { p.clone() };
    serde_json::from_value(p).map_err(|e| bad(cmd, e.to_string()))
}

fn reply<T: serde::Serialize>(r: &T) -> solidcraft_engine::Result<Value> {
    serde_json::to_value(r).map_err(|e| EngineError::Other(e.to_string()))
}

fn list(_s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let _: SampleListParams = parse("vessel.sample.list", p)?;
    let mut samples = Vec::new();
    for (id, _) in SAMPLES {
        if let Some(Ok(doc)) = sample(id) {
            samples.push(info(id, &doc));
        }
    }
    reply(&SampleListReply { samples })
}

fn open(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.sample.open";
    let prm: SampleOpenParams = parse(CMD, p)?;
    if storage::has_vessel(s) && prm.replace != Some(true) {
        return Err(bad(CMD, "the design already has a vessel (replace: true opens the sample in its place)"));
    }
    let mut doc =
        sample(&prm.id).ok_or_else(|| bad(CMD, format!("no sample `{}` (vessel.sample.list)", prm.id.chars().take(40).collect::<String>())))??;
    if prm.shell == Some(true) {
        doc.attachments.clear();
    }
    let kind = if doc.exchanger.is_some() { "exchanger" } else { "vessel" };
    crate::commands::clear_generated(s)?;
    store(s, &doc, &storage::Generated::default())?;
    reply(&SampleOpenReply { doc: doc.to_value()?, sample: prm.id, kind: kind.to_string() })
}

const LIST: TypedContract<SampleListParams> = TypedContract::new();
const OPEN: TypedContract<SampleOpenParams> = TypedContract::new();

pub(crate) mod specs {
    use super::*;

    pub const SAMPLE_OPEN_SPEC: CommandSpec =
        CommandSpec::new("vessel.sample.open", "Open Sample Vessel", solidcraft_engine::checked!("vessel.sample.open", open))
            .at(TAB, "CREATE")
            .icon("vessel_sample_open")
            .doc_only()
            .contract(&OPEN)
            .output(output_schema_for::<SampleOpenReply>)
            .params(
                "id: a sample from vessel.sample.list (vessel-a, vessel-b, vessel-c, nozzles, column, separator, jacketed-reactor, knock-out-drum, \
                 air-receiver, storage-on-lugs, filter-bolted-cover, hx-aes, hx-bem, hx-beu, hx-ael, hx-aep, hx-aet, hx-aew, hx-akt); \
                 replace?: bool (default false: refused when the design already has a vessel); shell?: bool (without its attachments) \
                 → doc, sample, kind: vessel | exchanger. Nothing is built until vessel.regenerate",
            );
    pub const SAMPLE_LIST_SPEC: CommandSpec =
        CommandSpec::new("vessel.sample.list", "Sample Vessels", solidcraft_engine::checked!("vessel.sample.list", list))
            .at(TAB, "CREATE")
            .icon("vessel_sample_list")
            .noundo()
            .doc_only()
            .contract(&LIST)
            .output(output_schema_for::<SampleListReply>)
            .params("→ samples: [{id, title, description, kind: vessel | exchanger, tag, orientation, diameter_mm, length_mm (tangent to tangent, or overall), attachments}]");
}
