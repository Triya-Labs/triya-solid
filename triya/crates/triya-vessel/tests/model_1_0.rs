// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 B.1, B.2, B.3, B.5: the 1.0 model (marks, units, exchanger block, templates), the
//! 0.1 upgrade, plugin-data storage with its metadata fallback, and the placing, arranging and
//! checking commands. Nothing here regenerates: these commands are analytic and instant.

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine::doc::metadata::Owner;
use solidcraft_engine::io::{read_design, write_design, write_design_container};
use solidcraft_engine_app as _; // installs the command families when the binary loads
use triya_vessel::model::{SCHEMA, SCHEMA_0_1, VesselDoc};
use triya_vessel::storage::{META_KEY, METADATA_KEY, MODEL_KEY, REGEN_KEY};

fn registered() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn reference(name: &str) -> Value {
    let text = match name {
        "a" => include_str!("reference/vessel-a.json"),
        "b" => include_str!("reference/vessel-b.json"),
        "c" => include_str!("reference/vessel-c.json"),
        _ => include_str!("reference/every-kind.json"),
    };
    serde_json::from_str(text).unwrap()
}

fn session_with(doc: Value) -> Session {
    registered();
    let mut s = Session::default();
    run(&mut s, "vessel.new", json!({"doc": doc}));
    s
}

/// Every value of `input` is in `output` (which may add defaults), numbers compared as numbers.
fn kept(input: &Value, output: &Value, path: &str) {
    match (input, output) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in a {
                kept(v, b.get(k).unwrap_or_else(|| panic!("{path}.{k} lost")), &format!("{path}.{k}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                kept(x, y, &format!("{path}[{i}]"));
            }
        }
        (Value::Number(a), Value::Number(b)) => assert_eq!(a.as_f64(), b.as_f64(), "{path}"),
        _ => assert_eq!(input, output, "{path}"),
    }
}

fn att<'a>(doc: &'a Value, id: &str) -> &'a Value {
    doc["attachments"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap_or_else(|| panic!("no {id}"))
}

/// The beta's layout, as a 0.1 Triya wrote it: the document inside the metadata marker.
fn beta_design(doc: &Value) -> Session {
    registered();
    let mut s = Session::default();
    let mut m = s.doc.metadata.clone();
    m.set(Owner::Design, METADATA_KEY, json!({"schema": SCHEMA_0_1, "doc": doc, "generated": {"features": [], "group": null}})).unwrap();
    s.doc_mut().metadata = m;
    s
}

#[test]
fn reference_documents_upgrade_from_0_1_with_nothing_lost() {
    for name in ["a", "b", "c", "every"] {
        let v = reference(name);
        assert_eq!(v["schema"], SCHEMA_0_1, "the references are beta documents");
        let (doc, from) = VesselDoc::from_value_migrating(&v).unwrap();
        assert_eq!(from, Some(SCHEMA_0_1));
        assert_eq!(doc.schema, SCHEMA);
        let mut out = doc.to_value().unwrap();
        assert_eq!(out["schema"], SCHEMA);
        out["schema"] = json!(SCHEMA_0_1);
        kept(&v, &out, name);
        // And 1.0 reads as itself.
        let (again, from) = VesselDoc::from_value_migrating(&doc.to_value().unwrap()).unwrap();
        assert_eq!((again, from), (doc, None));
    }
    for bad in ["triya.vessel/1.1", "triya.vessel/2.0", "something/1.0", ""] {
        let mut v = reference("c");
        v["schema"] = json!(bad);
        let e = VesselDoc::from_value(&v).unwrap_err().to_string();
        assert!(e.contains("newer Triya") || e.contains("schema must be"), "{bad}: {e}");
    }
}

#[test]
fn model_1_0_fields_round_trip_and_marks_stay_unique() {
    let mut v = reference("c");
    v["schema"] = json!(SCHEMA);
    v["units"] = json!({"display": "inch"});
    v["template"] = json!({"id": "vertical-legs", "version": 1});
    v["exchanger"] = json!({"designation": "AES", "shell_passes": 1, "future": {"kept": true}});
    v["attachments"][1]["mark"] = json!("N10");
    v["elements"][1]["mark"] = json!("SHELL");
    let doc = VesselDoc::from_value(&v).unwrap();
    kept(&v, &doc.to_value().unwrap(), "c");
    assert_eq!(doc.mark_of("N1"), "N10");
    assert_eq!(doc.mark_of("N2"), "N2", "no mark: the id");
    assert_eq!(doc.mark_of("E2"), "SHELL");
    let mut twice = v.clone();
    twice["attachments"][2]["mark"] = json!("N10");
    assert!(VesselDoc::from_value(&twice).unwrap_err().to_string().contains("used twice"));
    let mut big = v.clone();
    big["exchanger"]["blob"] = json!("x".repeat(600 * 1024));
    assert!(VesselDoc::from_value(&big).is_err(), "the exchanger block is capped");
    let mut unit = v;
    unit["units"] = json!({"display": "furlong"});
    assert!(VesselDoc::from_value(&unit).is_err());
}

#[test]
fn schema_file_lists_the_1_0_fields() {
    let schema = VesselDoc::json_schema();
    let props = &schema["properties"];
    for key in ["units", "template", "exchanger"] {
        assert!(props.get(key).is_some(), "{key}");
    }
    let text = include_str!("../vessel-schema.json");
    assert!(text.contains("\"mark\""), "the checked-in schema is regenerated (TRIYA_BLESS=1)");
}

#[test]
fn a_new_vessel_lives_in_plugin_data_with_a_metadata_marker() {
    const NOTES: usize = 150;
    let mut s = session_with(reference("c"));
    let marker = s.doc.metadata.get(METADATA_KEY).unwrap().clone();
    assert_eq!(marker, json!({"schema": SCHEMA, "store": "plugin_data", "model": MODEL_KEY}));
    let model: Value = serde_json::from_slice(s.doc.plugin_data[MODEL_KEY].as_bytes()).unwrap();
    assert_eq!(model["schema"], SCHEMA);
    let meta: Value = serde_json::from_slice(s.doc.plugin_data[META_KEY].as_bytes()).unwrap();
    assert_eq!((meta["plugin"].as_str(), meta["format"].as_u64()), (Some("triya"), Some(1)));
    assert!(s.doc.plugin_data.contains_key(REGEN_KEY));
    // The vessel is bigger than one metadata value may be, and still fine.
    let mut doc = reference("c");
    doc["notes"] = json!((0..NOTES).map(|i| format!("{i}: {}", "a long general note ".repeat(50))).collect::<Vec<_>>());
    let r = run(&mut s, "vessel.set", json!({"doc": doc}));
    assert_eq!(r["doc"]["notes"].as_array().map(Vec::len), Some(NOTES));
    assert!(s.doc.plugin_data[MODEL_KEY].as_bytes().len() > 64 * 1024);
    // Saved as a container and opened again: the same vessel.
    let opened = read_design(&write_design_container(&s.doc).unwrap()).unwrap();
    let mut o = Session::default();
    o.doc = opened.into();
    assert_eq!(triya_vessel::commands::stored_doc(&o).unwrap(), triya_vessel::commands::stored_doc(&s).unwrap());
    // Undo takes the plugin file with it.
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(s.doc.plugin_data[MODEL_KEY].as_bytes().len() < 64 * 1024);
}

#[test]
fn the_metadata_layout_is_the_plain_json_fallback() {
    let mut s = session_with(reference("b"));
    assert!(write_design(&s.doc).is_err(), "upstream refuses plain JSON with plugin data");
    let r = run(&mut s, "vessel.storage", json!({"to": "metadata"}));
    assert_eq!(r["store"], "metadata");
    assert!(s.doc.plugin_data.is_empty(), "the plugin files go");
    let text = write_design(&s.doc).unwrap();
    let opened = read_design(&text).unwrap();
    let mut o = Session::default();
    o.doc = opened.into();
    registered();
    let inspected = run(&mut o, "vessel.inspect", json!({}));
    assert_eq!(inspected["storage"]["store"], "metadata");
    assert_eq!(inspected["doc"]["id"], reference("b")["id"]);
    // Edits keep the layout the design chose; moving back is one command.
    run(&mut o, "vessel.set", json!({"global": {"corrosion_allowance_mm": 2.0}}));
    assert_eq!(run(&mut o, "vessel.inspect", json!({}))["storage"]["store"], "metadata");
    run(&mut o, "vessel.storage", json!({}));
    assert_eq!(run(&mut o, "vessel.inspect", json!({}))["storage"]["store"], "plugin_data");
    assert!(o.doc.metadata.get(METADATA_KEY).unwrap().get("doc").is_none());
    // Too big for the metadata: refused, nothing changes.
    let mut doc = reference("b");
    doc["notes"] = json!((0..200).map(|i| format!("{i}: {}", "x".repeat(2000))).collect::<Vec<_>>());
    run(&mut o, "vessel.set", json!({"doc": doc}));
    let before = o.doc.plugin_data.clone();
    assert!(o.execute("vessel.storage", &json!({"to": "metadata"})).is_err());
    assert_eq!(o.doc.plugin_data, before);
}

#[test]
fn a_beta_design_opens_upgrades_and_moves_to_plugin_data() {
    let mut s = beta_design(&reference("c"));
    let inspected = run(&mut s, "vessel.inspect", json!({}));
    assert_eq!(inspected["storage"], json!({"store": "metadata", "legacy": true, "migrated_from": SCHEMA_0_1, "schema": SCHEMA}));
    assert_eq!(inspected["doc"]["schema"], SCHEMA, "read as 1.0");
    // The first change stores it as 1.0 in plugin data.
    run(&mut s, "vessel.renumber", json!({}));
    let inspected = run(&mut s, "vessel.inspect", json!({}));
    assert_eq!(inspected["storage"]["store"], "plugin_data");
    assert_eq!(inspected["storage"]["migrated_from"], Value::Null);
    assert!(s.doc.metadata.get(METADATA_KEY).unwrap().get("doc").is_none());
    // A beta design saved as plain JSON with chunks reads too.
    let mut doc = reference("c");
    doc["notes"] = json!((0..40).map(|i| format!("{i}: {}", "y".repeat(2000))).collect::<Vec<_>>());
    let text = serde_json::to_string(&doc).unwrap();
    let mut b = Session::default();
    let mut m = b.doc.metadata.clone();
    let half = text.len() / 2;
    m.set(Owner::Design, METADATA_KEY, json!({"schema": SCHEMA_0_1, "chunks": 2})).unwrap();
    m.set(Owner::Design, &triya_vessel::storage::chunk_key(1), json!({"text": &text[..half]})).unwrap();
    m.set(Owner::Design, &triya_vessel::storage::chunk_key(2), json!({"text": &text[half..]})).unwrap();
    b.doc_mut().metadata = m;
    assert_eq!(run(&mut b, "vessel.inspect", json!({}))["doc"]["notes"].as_array().map(Vec::len), Some(40));
}

#[test]
fn templates_start_valid_vessels_and_resize() {
    registered();
    let mut s = Session::default();
    let list = run(&mut s, "vessel.template.list", json!({}));
    let ids: Vec<&str> = list["templates"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        ["vertical-skirt", "vertical-legs", "horizontal-saddles", "column", "jacketed-reactor", "knock-out-drum", "air-receiver", "storage-on-lugs"]
    );
    for id in ids {
        let mut t = Session::default();
        let r = run(&mut t, "vessel.template.new", json!({"template": id}));
        assert_eq!(r["doc"]["template"]["id"], id);
        let check = run(&mut t, "vessel.check", json!({}));
        assert!(check["errors"].as_array().unwrap().is_empty() && check["clashes"].as_array().unwrap().is_empty(), "{id}: {check}");
    }
    let r = run(&mut s, "vessel.template.new", json!({"template": "horizontal-saddles", "id": "V-900", "diameter_mm": 1500, "length_mm": 7000}));
    let doc = triya_vessel::commands::stored_doc(&s).unwrap();
    let res = triya_vessel::eval::resolve(&doc).unwrap();
    assert!((res.tl_to_tl().unwrap() - 7000.0).abs() < 0.5, "{:?}", res.tl_to_tl());
    assert_eq!(r["doc"]["elements"][0]["diameter_mm"], 1500.0);
    assert_eq!(r["doc"]["id"], "V-900");
    assert!(s.execute("vessel.template.new", &json!({"template": "column"})).is_err(), "the design has a vessel");
    assert!(s.execute("vessel.template.new", &json!({"template": "teapot", "replace": true})).is_err());
    assert!(s.execute("vessel.template.new", &json!({"template": "column", "replace": true, "length_mm": 10})).is_err(), "shorter than the heads");
}

/// Plan-2 H.2: the sample library. Eleven vessels and eight exchangers, each a valid document
/// that opens in an empty design, resolves, and passes the geometric checks (no clashes, no
/// errors); the exchangers' own checks and regeneration are in `triya-hx/src/sample_tests.rs`.
#[test]
fn every_sample_opens_resolves_and_checks_clean() {
    registered();
    let mut s = Session::default();
    let list = run(&mut s, "vessel.sample.list", json!({}));
    let samples = list["samples"].as_array().unwrap();
    let kinds = |k: &str| samples.iter().filter(|x| x["kind"] == k).count();
    assert_eq!((kinds("vessel"), kinds("exchanger")), (11, 8), "{list}");
    for x in samples {
        let id = x["id"].as_str().unwrap();
        assert!(!x["title"].as_str().unwrap().is_empty() && x["diameter_mm"].as_f64().unwrap() > 0.0, "{x}");
        assert!(x["length_mm"].as_f64().unwrap() > 0.0, "{id}: no tangent lines");
        let mut t = Session::default();
        let r = run(&mut t, "vessel.sample.open", json!({"id": id}));
        assert_eq!(r["sample"], id);
        assert_eq!(r["doc"]["schema"], "triya.vessel/1.0", "{id}: samples are saved in the current model");
        let doc = triya_vessel::commands::stored_doc(&t).unwrap();
        triya_vessel::eval::resolve(&doc).unwrap_or_else(|e| panic!("{id}: {e}"));
        if x["kind"] == "vessel" {
            assert!(doc.attachments.len() >= 5, "{id}: a sample shows a finished vessel");
            let check = run(&mut t, "vessel.check", json!({"clearance_mm": 0}));
            assert!(check["errors"].as_array().unwrap().is_empty() && check["clashes"].as_array().unwrap().is_empty(), "{id}: {check}");
        }
        assert!(t.execute("vessel.sample.open", &json!({"id": id})).is_err(), "{id}: refused over a vessel without replace");
        let shell = run(&mut t, "vessel.sample.open", json!({"id": id, "replace": true, "shell": true}));
        assert_eq!(shell["doc"]["attachments"].as_array().map_or(0, Vec::len), 0);
    }
    assert!(s.execute("vessel.sample.open", &json!({"id": "teapot"})).is_err());
    // One undo step takes the opened sample away again.
    let mut u = Session::default();
    let before = u.undo.len();
    run(&mut u, "vessel.sample.open", json!({"id": "vessel-b"}));
    assert_eq!(u.undo.len(), before + 1);
}

#[test]
fn place_by_ray_puts_a_nozzle_where_the_ray_meets_the_shell() {
    // Vessel C: vertical, 900 ID × 8 hemispherical heads, a 2400 shell from the bottom TL.
    let mut s = session_with(reference("c"));
    let undo = s.undo.len();
    // From +X (azimuth 90° with plant north = +Y clockwise) at elevation 1000.
    let r = run(&mut s, "vessel.place", json!({"ray": {"origin": [5000, 0, 1000], "dir": [-1, 0, 0]}, "mark": "N9"}));
    assert_eq!(s.undo.len(), undo + 1);
    assert_eq!(r["host"], "E2");
    assert_eq!(r["picked"]["angle_deg"], 90.0);
    assert!((r["picked"]["radius_mm"].as_f64().unwrap() - 458.0).abs() < 1e-6, "{}", r["picked"]);
    let n = &r["attachment"];
    assert_eq!(n["mark"], "N9");
    assert_eq!(n["frame"]["type"], "radial");
    let from = n["axial"]["mm"].as_f64().unwrap();
    assert!((from - (1000.0 - r["picked"]["axial_mm"].as_f64().unwrap() + r["picked"]["from_host_mm"].as_f64().unwrap())).abs() < 0.1);
    // On the top head: parallel to the axis at the hit's radius.
    let r = run(&mut s, "vessel.place", json!({"ray": {"origin": [200, 0, 9000], "dir": [0, 0, -1]}}));
    assert_eq!(r["host"], "E3");
    assert_eq!(r["attachment"]["frame"], json!({"type": "parallel_to_axis", "radius_mm": 200.0}));
    // A miss, a nozzle where it cannot go, and a ray at a skirt-less leg: refused, nothing changes.
    let before = triya_vessel::commands::stored_doc(&s).unwrap();
    assert!(s.execute("vessel.place", &json!({"ray": {"origin": [5000, 0, 1000], "dir": [1, 0, 0]}})).is_err());
    assert!(
        s.execute("vessel.place", &json!({"at": {"host": "E2", "from_host_mm": 5}, "attachment": {"nps": "24"}})).is_err(),
        "half the neck off the shell"
    );
    assert!(s.execute("vessel.place", &json!({"ray": {"origin": [5000, 0, 1000], "dir": [-1, 0, 0]}, "at": {"host": "E2"}})).is_err());
    assert_eq!(triya_vessel::commands::stored_doc(&s).unwrap(), before);
    // By numbers, from the datum.
    let r = run(&mut s, "vessel.place", json!({"at": {"axial_mm": 600, "angle_deg": 200}, "attachment": {"nps": "2", "schedule": "40S"}}));
    assert_eq!((r["host"].as_str(), r["attachment"]["angle_deg"].as_f64()), (Some("E2"), Some(200.0)));
}

#[test]
fn move_copy_pattern_mirror_and_renumber() {
    let mut s = session_with(reference("b"));
    // N1 at datum 500, angle 0 on the horizontal shell; move it along and around. Moved to a place
    // from the datum it goes on measuring from the datum.
    let r = run(&mut s, "vessel.move", json!({"ids": "N1", "to": {"axial_mm": 900}}));
    assert_eq!(att(&r["doc"], "N1")["axial"], json!({"ref": "datum", "mm": 900.0}));
    run(&mut s, "vessel.move", json!({"ids": "N1", "to": {"axial_mm": 500}}));
    let r = run(&mut s, "vessel.move", json!({"ids": "N1", "by": {"axial_mm": 250, "angle_deg": -30}}));
    let n1 = att(&r["doc"], "N1");
    assert_eq!((n1["axial"]["mm"].as_f64(), n1["angle_deg"].as_f64()), (Some(750.0), Some(330.0)));
    let r = run(&mut s, "vessel.move", json!({"ids": ["N1"], "to": {"from_host_mm": 1200, "angle_deg": 15}}));
    let n1 = att(&r["doc"], "N1");
    assert_eq!((n1["axial"]["ref"].as_str(), n1["axial"]["mm"].as_f64(), n1["angle_deg"].as_f64()), (Some("host_from"), Some(1200.0), Some(15.0)));
    assert!(s.execute("vessel.move", &json!({"ids": ["N1", "N2"], "to": {"angle_deg": 0}})).is_err(), "to moves one");
    assert!(s.execute("vessel.move", &json!({"ids": "NOPE", "by": {"angle_deg": 1}})).is_err());
    // Copies get fresh ids and no marks.
    let r = run(&mut s, "vessel.copy", json!({"ids": "N2", "count": 2, "by": {"axial_mm": -300}}));
    let made: Vec<&str> = r["ids"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(made, ["N5", "N6"]);
    let n2 = att(&r["doc"], "N2")["axial"]["mm"].as_f64().unwrap();
    assert_eq!(att(&r["doc"], "N6")["axial"]["mm"].as_f64(), Some(n2 - 600.0));
    // A pattern of four lifting lugs from one.
    let r = run(&mut s, "vessel.pattern", json!({"id": "T1", "count": 4}));
    assert_eq!(r["ids"].as_array().map(Vec::len), Some(3));
    let a0 = att(&r["doc"], "T1")["angle_deg"].as_f64().unwrap();
    let last = r["ids"][2].as_str().unwrap();
    assert_eq!(att(&r["doc"], last)["angle_deg"].as_f64(), Some((a0 + 270.0).rem_euclid(360.0)));
    // Mirror the head nozzle to the other head, and a shell nozzle about the midplane.
    let tl = triya_vessel::eval::resolve(&triya_vessel::commands::stored_doc(&s).unwrap()).unwrap();
    let mid = 0.5 * (tl.tl_bottom.unwrap() + tl.tl_top.unwrap());
    let r = run(&mut s, "vessel.mirror", json!({"ids": ["N4", "N3"], "about": {"axial_mm": mid}}));
    let (m4, m3) = (r["ids"][0].as_str().unwrap(), r["ids"][1].as_str().unwrap());
    assert_eq!(att(&r["doc"], m4)["host"], "E1", "the head at the other end");
    let z3 = att(&r["doc"], "N3")["axial"]["mm"].as_f64().unwrap();
    assert!((att(&r["doc"], m3)["axial"]["mm"].as_f64().unwrap() - (2.0 * mid - z3)).abs() < 1e-6);
    let r = run(&mut s, "vessel.mirror", json!({"ids": "N2", "about": {"angle_deg": 90}, "copy": false}));
    assert_eq!(r["ids"][0], "N2");
    // Renumber by elevation: marks N1… in order up the axis; manways get M; ids never change.
    let r = run(&mut s, "vessel.renumber", json!({}));
    let marks = r["marks"].as_object().unwrap();
    let doc = &r["doc"];
    let mut by_mark: Vec<(String, f64)> = marks
        .iter()
        .map(|(id, m)| {
            (
                m.as_str().unwrap().to_string(),
                triya_vessel::eval::resolve(&VesselDoc::from_value(doc).unwrap())
                    .map(|res| {
                        let a = att(doc, id);
                        let st = res.station(a["host"].as_str().unwrap()).unwrap();
                        if a["axial"]["ref"] == "datum" { a["axial"]["mm"].as_f64().unwrap() } else { st.z_from + a["axial"]["mm"].as_f64().unwrap() }
                    })
                    .unwrap(),
            )
        })
        .collect();
    by_mark.sort_by_key(|(m, _)| (m[..1].to_string(), m[1..].parse::<u32>().unwrap()));
    for family in ["N", "M"] {
        let one: Vec<&(String, f64)> = by_mark.iter().filter(|(m, _)| m.starts_with(family)).collect();
        assert!(one.windows(2).all(|w| w[0].1 <= w[1].1), "{by_mark:?}");
    }
    // The two manways (the head nozzle and its mirror) are a family of their own.
    assert_eq!(by_mark.iter().filter(|(m, _)| m.starts_with('M')).count(), 2, "{by_mark:?}");
    assert!(doc["attachments"].as_array().unwrap().iter().any(|a| a["id"] == "N1"));
    let supports = run(&mut s, "vessel.renumber", json!({"kind": "support", "prefix": "SP", "start": 10}));
    assert_eq!(supports["marks"]["S1"], "SP10");
}

/// A mirrored nozzle is the picture of the first in the mirror, whichever way it stands: its face
/// lands at the reflected point.
#[test]
fn mirrored_nozzles_are_true_reflections() {
    let face = |doc: &Value, id: &str| {
        let doc = VesselDoc::from_value(doc).unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let a = doc.attachment(id).unwrap();
        let g = triya_vessel::nozzle::resolve(&doc, &r, a, &triya_stdlib::TableSet::embedded().unwrap()).unwrap();
        g.frame.at(g.s_face)
    };
    let nozzles = [
        json!({"frame": {"type": "hillside", "offset_mm": 300}}),
        json!({"frame": {"type": "tangential"}}),
        json!({"frame": {"type": "tilted", "tilt_deg": 25}}),
        json!({"frame": {"type": "tilted", "tilt_deg": -30}, "lean": {"side_deg": 20}}),
        json!({"frame": {"type": "hillside", "offset_mm": -200}, "lean": {"tilt_deg": 15, "side_deg": 10}}),
    ];
    for n in nozzles {
        let mut a = json!({"id": "N1", "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": 1100}, "angle_deg": 0,
            "nps": "4", "schedule": "STD", "projection": {"from": "od", "mm": 500}});
        a.as_object_mut().unwrap().extend(n.as_object().unwrap().clone());
        let mut s = session_with(json!({"schema": "triya.vessel/1.0", "id": "T",
            "global": {"angle_zero": "plus_x", "angle_sense": "counterclockwise_from_above", "datum": "bottom_seam"},
            "elements": [{"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 3000, "thickness_mm": 12}],
            "attachments": [a]}));
        // Through the plane of plant 0 and 180: y changes sign. Then level at 1500: z does.
        let r = run(&mut s, "vessel.mirror", json!({"ids": "N1", "about": {"angle_deg": 0}}));
        let ([x, y, z], m) = (face(&r["doc"], "N1"), face(&r["doc"], r["ids"][0].as_str().unwrap()));
        assert!((m[0] - x).abs() + (m[1] + y).abs() + (m[2] - z).abs() < 1e-6, "{n}: {m:?} of {:?}", [x, y, z]);
        let r = run(&mut s, "vessel.mirror", json!({"ids": "N1", "about": {"axial_mm": 1500}}));
        let m = face(&r["doc"], r["ids"][0].as_str().unwrap());
        assert!((m[0] - x).abs() + (m[1] - y).abs() + (m[2] - (3000.0 - z)).abs() < 1e-6, "{n}: {m:?} of {:?}", [x, y, z]);
    }
}

#[test]
fn check_finds_clashes_rings_and_seams() {
    let mut s = session_with(reference("a"));
    let r = run(&mut s, "vessel.check", json!({}));
    assert!(r["errors"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(r["seams"].as_array().map(Vec::len), Some(5), "E1|E2|E3|E4|E5|E6: five girth seams (the skirt's weld is not one)");
    assert!(!r["not_checked"].as_array().unwrap().iter().any(|v| v == "AC1"), "chairs have an envelope since D2: {r}");
    // Put a copy of N2 right on top of it: they clash.
    run(&mut s, "vessel.copy", json!({"ids": "N2"}));
    let r = run(&mut s, "vessel.check", json!({}));
    assert!(!r["ok"].as_bool().unwrap());
    let clash = r["clashes"].as_array().unwrap();
    assert!(clash.iter().any(|c| c["a"] == "N2" || c["b"] == "N2"), "{r}");
    // Move the copy around by 90°: no clash, but within a 2 m clearance.
    let copy = clash.iter().find_map(|c| [c["a"].as_str(), c["b"].as_str()].into_iter().flatten().find(|x| *x != "N2")).unwrap().to_string();
    run(&mut s, "vessel.move", json!({"ids": copy, "by": {"angle_deg": 90}}));
    let r = run(&mut s, "vessel.check", json!({"clearance_mm": 2000}));
    assert!(r["clashes"].as_array().unwrap().iter().all(|c| c["a"] != copy && c["b"] != copy), "{r}");
    assert!(r["near"].as_array().unwrap().iter().any(|c| c["a"] == copy || c["b"] == copy), "{r}");
    // A nozzle right at the E2|E3 seam is reported.
    run(&mut s, "vessel.place", json!({"at": {"host": "E3", "from_host_mm": 80, "angle_deg": 45}, "attachment": {"nps": "2"}}));
    let r = run(&mut s, "vessel.check", json!({}));
    assert!(r["seam_near"].as_array().unwrap().iter().any(|n| n["seam"] == json!(["E2", "E3"])), "{r}");
    assert!(s.execute("vessel.check", &json!({"clearance_mm": -1})).is_err());
}

#[test]
fn a_replacing_vessel_takes_the_old_ones_bodies_away() {
    registered();
    let mut s = Session::default();
    // Vessel B's shell, built; then sample C's shell in its place, and a template in C's place.
    run(&mut s, "vessel.sample.open", json!({"id": "vessel-b", "shell": true}));
    run(&mut s, "vessel.regenerate", json!({}));
    let user = s.doc.features.len();
    assert!(user > 0);
    run(&mut s, "vessel.sample.open", json!({"id": "vessel-c", "shell": true, "replace": true}));
    assert!(s.doc.features.is_empty() && s.doc.timeline_groups.is_empty(), "vessel B's features and folder are gone");
    let r = run(&mut s, "vessel.regenerate", json!({}));
    let c = s.doc.features.len();
    assert_eq!(r["features"].as_array().map(Vec::len), Some(c));
    assert_eq!(s.doc.timeline_groups.len(), 1);
    // One undo brings vessel B back with its bodies.
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.features.len(), user);
    // `vessel.new` and templates clear the same way.
    run(&mut s, "vessel.new", json!({"replace": true}));
    assert!(s.doc.features.is_empty());
}
