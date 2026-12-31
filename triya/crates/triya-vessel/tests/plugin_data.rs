// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN-2 A.8 spike (decision T2): a vessel document kept in the design's plugin data
//! (`Document.plugin_data["triya/model.json"]`) next to the metadata marker survives a container
//! save and open by upstream's own reader and writer, byte for byte, with no Triya code involved.
//! A plain JSON save of such a design is refused by upstream (it can't carry plugin data), which
//! Phase B designs around it with `vessel.storage {to: "metadata"}`.

use cad_geom::det::DetMath as _;
use serde_json::json;
use solidcraft_engine::Session;
use solidcraft_engine::io::{read_design, write_design, write_design_container};
use solidcraft_engine_app as _; // installs the command families when the binary loads

const KEY: &str = "triya/model.json";

fn vessel_session() -> Session {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let script: serde_json::Value = serde_json::from_str(include_str!("../examples/vessel-a-shell.json")).unwrap();
    let doc = script["commands"][0]["params"]["doc"].clone();
    assert!(doc.is_object(), "the example script starts with vessel.new {{doc}}");
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    s
}

#[test]
fn plugin_data_survives_an_upstream_container_round_trip() {
    let mut s = vessel_session();
    let model = s.execute("vessel.inspect", &json!({})).unwrap().to_string().into_bytes();
    // Bigger than one metadata value may be (64 KiB), as an exchanger's model will be.
    let mut big = model.clone();
    big.resize(300 * 1024, b' ');
    s.doc_mut().plugin_data.insert(KEY.into(), big.clone().into());
    let marker = s.doc.metadata.get(triya_vessel::commands::METADATA_KEY).cloned();
    assert!(marker.is_some(), "the vessel's metadata key is there too");

    let bytes = write_design_container(&s.doc).unwrap();
    let opened = read_design(&bytes).unwrap();
    assert_eq!(opened.plugin_data[KEY].as_bytes(), big.as_slice(), "the bytes, unchanged");
    assert_eq!(opened.metadata.get(triya_vessel::commands::METADATA_KEY), marker.as_ref());
    let resaved = read_design(&write_design_container(&opened).unwrap()).unwrap();
    assert_eq!(resaved.plugin_data[KEY].as_bytes(), big.as_slice(), "a second save keeps them");
}

#[test]
fn a_plain_json_save_refuses_plugin_data() {
    let mut s = vessel_session();
    assert!(write_design(&s.doc).is_err(), "a new vessel lives in plugin data (Plan-2 B.2)");
    s.execute("vessel.storage", &json!({"to": "metadata"})).unwrap();
    assert!(write_design(&s.doc).is_ok(), "moved to the metadata fallback it saves as plain JSON");
    s.doc_mut().plugin_data.insert(KEY.into(), b"{}".to_vec().into());
    assert!(write_design(&s.doc).is_err(), "upstream refuses plain JSON with plugin data: hence the metadata fallback");
}

/// `fixtures/saved-on-0.55.sc` is `examples/cylinder.json` saved by Triya's CLI on SolidCraft
/// v0.55.0 (design format 78).
#[test]
fn a_design_saved_on_v0_55_opens_with_its_vessel_and_rebuilds() {
    opens_and_rebuilds(include_bytes!("fixtures/saved-on-0.55.sc"));
}

/// `fixtures/saved-on-0.69.sc` is the same vessel saved in a browser by the live 0.3.0-beta, on
/// SolidCraft v0.69.1 (design format 98): the base before v0.78.0.
#[test]
fn a_design_saved_by_the_0_3_0_beta_opens_with_its_vessel_and_rebuilds() {
    opens_and_rebuilds(include_bytes!("fixtures/saved-on-0.69.sc"));
}

/// The vessel is read, its features are recognised as its own (nothing is rebuilt or left behind)
/// and a full rebuild gives the volume π·(510² − 500²)·2000.
fn opens_and_rebuilds(design: &[u8]) {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::new(read_design(design).unwrap());
    let vessel = s.execute("vessel.inspect", &json!({})).unwrap();
    assert_eq!(vessel["doc"]["elements"].as_array().map(Vec::len), Some(1));
    let features = s.doc.features.len();
    let same = s.execute("vessel.regenerate", &json!({})).unwrap();
    assert_eq!((&same["rebuilt"], &same["kept"]), (&json!([]), &json!(["S1"])));

    let full = s.execute("vessel.regenerate", &json!({"full": true})).unwrap();
    assert_eq!(full["rebuilt"], json!(["S1"]));
    assert_eq!(s.doc.features.len(), features, "the old features are replaced, not added to");
    let volume = s.execute("inspect.measure", &json!({})).unwrap()["bodies"][0]["volume_mm3"].as_f64().unwrap();
    let exact = std::f64::consts::PI * (510.0f64.det_powi(2) - 500.0f64.det_powi(2)) * 2000.0;
    assert!((volume / exact - 1.0).abs() < 1e-3, "{volume} mm³, {exact} exactly");
}
