// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 G acceptance: weights and centres of gravity (G.1), the material take-off (G.2) and
//! the datasheet and STEP per component (G.3).
//!
//! Exit: every weight case of the reference vessels is within 2 % of the same sum taken from the
//! handbook column; an imported datasheet rebuilds vessel A (the same bodies and weights).
//! Centres of gravity and liquids are checked against closed forms on plain cylinders.
#![allow(clippy::print_stderr)] // measurements go to the test log

use cad_geom::det::DetMath as _;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::f64::consts::PI;

use serde_json::{Value, json};
use solidcraft_engine::Session;

fn reference(name: &str) -> Value {
    serde_json::from_str(match name {
        "a" => include_str!("reference/vessel-a.json"),
        "b" => include_str!("reference/vessel-b.json"),
        "c" => include_str!("reference/vessel-c.json"),
        "column" => include_str!("reference/d2-column.json"),
        _ => include_str!("reference/d2-drum.json"),
    })
    .unwrap()
}

fn session(doc: Value, join: bool) -> Session {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    s.execute("vessel.regenerate", &json!({"join_nozzles": join})).unwrap();
    s
}

fn case<'a>(w: &'a Value, name: &str) -> &'a Value {
    w["cases"].as_array().unwrap().iter().find(|c| c["case"] == name).unwrap_or_else(|| panic!("no {name} case: {w:#}"))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

/// A plain vertical (or horizontal) cylinder: 1000 ID × 10 × 2000.
fn cylinder(horizontal: bool) -> Value {
    let mut doc = json!({
        "schema": "triya.vessel/1.0", "id": "T-1",
        "elements": [{"id": "S1", "kind": "cylinder", "diameter_mm": 1000, "thickness_mm": 10, "length_mm": 2000}],
    });
    if horizontal {
        doc["global"] = json!({"orientation": "horizontal", "datum": "left_tl"});
    }
    doc
}

/// A joined nozzle weighs what it weighs apart, however wide and thin its neck (a manhole's was
/// below zero, the hole in the shell taken off it), and the total is the body's.
#[test]
fn a_joined_neck_weighs_its_own_metal() {
    let doc: Value = serde_json::from_str(include_str!("../samples/air-receiver.json")).unwrap();
    let necks = |join: bool| {
        let mut s = session(doc.clone(), join);
        let b = s.execute("vessel.bom", &json!({})).unwrap();
        let items = b["items"].as_array().unwrap().clone();
        let total: f64 = items.iter().filter_map(|i| i["weight_kg"].as_f64()).sum();
        let necks: Vec<(String, f64)> = items
            .iter()
            .filter(|i| i["description"].as_str().is_some_and(|d| d.contains(" neck ")))
            .map(|i| (i["id"].as_str().unwrap().to_string(), num(&i["weight_kg"])))
            .collect();
        (necks, total)
    };
    let ((joined, together), (apart, separate)) = (necks(true), necks(false));
    assert!(joined.iter().any(|(id, _)| id == "M1") && joined.len() == apart.len(), "{joined:?} {apart:?}");
    for ((id, a), (_, b)) in joined.iter().zip(&apart) {
        assert!(*a > 0.0 && (a - b).abs() <= 0.05 * b, "{id}: {a} kg joined, {b} kg apart");
    }
    assert!((together - separate).abs() <= 0.01 * separate, "{together} kg, {separate} kg");
}

#[test]
fn weight_cases_are_within_two_percent_of_the_handbook() {
    for v in ["a", "b", "c", "column", "drum"] {
        let mut s = session(reference(v), true);
        let w = s.execute("vessel.weights", &json!({})).unwrap();
        let bom = s.execute("vessel.bom", &json!({})).unwrap();
        for c in w["cases"].as_array().unwrap() {
            eprintln!(
                "{v} {:<10} {:>10} kg  handbook {:>10}  ({:+.2} %)  cog {}",
                c["case"].as_str().unwrap(),
                c["weight_kg"],
                c["handbook_kg"],
                num(&c["delta_pct"]),
                c["cog_mm"]
            );
            assert!(num(&c["delta_pct"]).abs() < 2.0, "{v}: {c}");
            assert!(c["cog_mm"].is_array(), "{v}: {c}");
            assert_eq!(num(&c["unplaced_kg"]), 0.0, "{v}: every built part has a centre: {c}");
        }
        // The BOM's totals are the same cases.
        let t = &bom["totals"];
        assert!((num(&t["empty_kg"]) - num(&case(&w, "empty")["weight_kg"])).abs() < 0.02, "{v}");
        assert!((num(&t["test_kg"]) - num(&case(&w, "test")["weight_kg"])).abs() < 0.02, "{v}");
        // A vertical vessel's centre is on its axis, between its ends.
        let e = case(&w, "empty");
        let inspect = s.execute("vessel.inspect", &json!({})).unwrap();
        let (lo, hi) = (num(&inspect["extent"]["z_min"]), num(&inspect["extent"]["z_max"]));
        let axial = num(&e["cog_axial_mm"]);
        assert!(axial > lo && axial < hi, "{v}: {axial} not in {lo} … {hi}");
    }
}

#[test]
fn a_cylinder_balances_at_its_middle_and_holds_what_its_levels_say() {
    let mut doc = cylinder(false);
    doc["design_data"] = json!({"contents": [
        {"name": "light", "density_kg_m3": 800, "level_mm": 1000},
        {"name": "water", "density_kg_m3": 1000, "level_mm": 500},
    ]});
    doc["global"] = json!({"insulation_thickness_mm": 50, "insulation_density_kg_m3": 130});
    let mut s = session(doc, true);
    let w = s.execute("vessel.weights", &json!({"items": true})).unwrap();
    let e = case(&w, "empty");
    // The shell: π/4·(1020² − 1000²)·2000 × 7850.
    let shell = PI / 4.0 * (1020.0f64.det_powi(2) - 1000.0f64.det_powi(2)) * 2000.0 * 1e-9 * 7850.0;
    assert!((num(&e["weight_kg"]) - shell).abs() / shell < 1e-3, "{e}");
    let c = e["cog_mm"].as_array().unwrap();
    assert!(num(&c[0]).abs() < 0.5 && num(&c[1]).abs() < 0.5 && (num(&c[2]) - 1000.0).abs() < 0.5, "{e}");
    // The liquids fill from the bottom up: water to 500, the light one from 500 to 1000.
    let contents = w["contents"].as_array().unwrap();
    let a = PI * 500.0 * 500.0;
    let water = contents.iter().find(|x| x["name"] == "water").unwrap();
    let light = contents.iter().find(|x| x["name"] == "light").unwrap();
    assert!((num(&water["kg"]) - a * 500.0 * 1e-6).abs() < 0.5, "{water}");
    assert!((num(&light["kg"]) - a * 500.0 * 0.8e-6).abs() < 0.5, "{light}");
    assert!((num(&water["cog_axial_mm"]) - 250.0).abs() < 1.0, "{water}");
    assert!((num(&light["cog_axial_mm"]) - 750.0).abs() < 1.0, "{light}");
    // Insulation: 50 mm over the outside, 2π·(510 + 25)·50·2000 at 130 kg/m³.
    let ins = 2.0 * PI * 535.0 * 50.0 * 2000.0 * 1e-9 * 130.0;
    assert!((num(&w["insulation"]["kg"]) - ins).abs() < 0.05, "{}", w["insulation"]);
    let op = case(&w, "operating");
    let expect = num(&e["weight_kg"]) + ins + num(&water["kg"]) + num(&light["kg"]);
    assert!((num(&op["weight_kg"]) - expect).abs() < 0.05, "{op}");
    // Test: full of water.
    let t = case(&w, "test");
    assert!((num(&w["water_m3"]) - a * 2000.0 * 1e-9).abs() < 1e-3, "{w}");
    assert!((num(&t["weight_kg"]) - num(&e["weight_kg"]) - a * 2000.0 * 1e-6).abs() < 1.0, "{t}");
    assert!((num(&t["cog_axial_mm"]) - 1000.0).abs() < 0.5, "{t}");
    assert!(w["items"].as_array().unwrap().iter().all(|i| i["cog_mm"].is_array()), "{w}");
}

#[test]
fn a_horizontal_drum_half_full_has_its_liquid_low() {
    let mut doc = cylinder(true);
    // Half full: the level at the axis, 500 above the inside bottom.
    doc["design_data"] = json!({"contents": [{"density_kg_m3": 1000, "level_mm": 500}]});
    let mut s = session(doc, true);
    let w = s.execute("vessel.weights", &json!({})).unwrap();
    let l = &w["contents"][0];
    let half = PI * 500.0 * 500.0 / 2.0 * 2000.0;
    assert!((num(&l["volume_m3"]) * 1e9 - half).abs() / half < 1e-3, "{l}");
    // The half disc's centroid: 4r/(3π) below the axis, at the middle along it.
    let c = l["cog_mm"].as_array().unwrap();
    assert!((num(&c[0]) - 1000.0).abs() < 0.5, "{l}");
    assert!((num(&c[2]) + 4.0 * 500.0 / (3.0 * PI)).abs() < 0.5, "{l}");
    assert_eq!(l["cog_offset_mm"][1], c[2], "{l}");
}

#[test]
fn lifting_leaves_off_what_is_fitted_after_erection() {
    let mut s = session(reference("column"), false);
    let w = s.execute("vessel.weights", &json!({})).unwrap();
    let left: Vec<&str> = case(&w, "lifting")["left_off"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    for id in ["FP1", "PF1", "LD1"] {
        assert!(left.contains(&id), "{left:?}");
    }
    let (e, l) = (num(&case(&w, "empty")["weight_kg"]), num(&case(&w, "lifting")["weight_kg"]));
    assert!(l < e, "{l} {e}");
    // The design data can keep one and leave another off.
    let mut doc = reference("column");
    doc["design_data"]["lifting"] = json!({"include": ["LD1"], "exclude": ["NP1"]});
    s.execute("vessel.set", &json!({"doc": doc})).unwrap();
    let w = s.execute("vessel.weights", &json!({})).unwrap();
    let left: Vec<&str> = case(&w, "lifting")["left_off"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert!(left.contains(&"NP1") && !left.contains(&"LD1"), "{left:?}");
}

#[test]
fn the_take_off_adds_up_to_the_bom() {
    let mut s = session(reference("column"), false);
    let m = s.execute("vessel.mto", &json!({})).unwrap();
    let groups: Vec<&str> = m["groups"].as_array().unwrap().iter().map(|g| g["group"].as_str().unwrap()).collect();
    eprintln!("{m:#}");
    for g in ["plates", "heads", "bars", "bulk"] {
        assert!(groups.contains(&g), "{g} in {groups:?}");
    }
    assert!((num(&m["total_kg"]) - num(&m["bom_measured_kg"])).abs() < 0.05, "{m}");
    // Plates by thickness: each line's area × thickness × density is its weight (net areas).
    for l in m["groups"].as_array().unwrap().iter().find(|g| g["group"] == "plates").unwrap()["lines"].as_array().unwrap() {
        let thk: f64 = l["description"].as_str().unwrap().trim_start_matches("plate ").trim_end_matches(" thk").parse().unwrap();
        let rho = triya_vessel::bom::density(l["material"].as_str().unwrap());
        let kg = num(&l["amount"]) * 1e6 * thk * 1e-9 * rho;
        // The amount is rounded to 0.001 m².
        let slack = 0.0005 * 1e6 * thk * 1e-9 * rho;
        assert!((kg - num(&l["weight_kg"])).abs() < 0.01 * kg.max(1.0) + slack, "{l}");
    }
    // Vessel A: necks by size and flanges by rating.
    let mut s = session(reference("a"), false);
    let m = s.execute("vessel.mto", &json!({})).unwrap();
    let lines: Vec<&Value> = m["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap()).collect();
    assert!(lines.iter().any(|l| l["group"] == "flanges" && l["description"].as_str().unwrap().starts_with("NPS 6 Cl 150 WN RF")), "{m:#}");
    assert!(lines.iter().any(|l| l["group"] == "pipe" && l["description"].as_str().unwrap().contains("NPS 6 sch STD")), "{m:#}");
    // Exports: CSV text, and an xlsx workbook on disk.
    let csv = s.execute("vessel.mto.export", &json!({})).unwrap();
    assert!(csv["text"].as_str().unwrap().starts_with("group,description,material,qty,amount,unit,weight_kg"), "{csv}");
    let dir = std::env::temp_dir().join(format!("triya-g-mto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a-mto.xlsx");
    s.execute("vessel.mto.export", &json!({"format": "xlsx", "path": path.to_str().unwrap()})).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    assert!(s.execute("vessel.mto.export", &json!({"format": "xlsx"})).is_err(), "xlsx needs a path");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every body's volume by name.
fn volumes(s: &mut Session) -> Vec<(String, i64)> {
    let m = s.execute("inspect.measure", &json!({})).unwrap();
    let mut v: Vec<(String, i64)> = m["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| Some((b["name"].as_str()?.to_string(), (b["volume_mm3"].as_f64()? / 1000.0).round() as i64)))
        .collect();
    v.sort();
    v
}

#[test]
fn an_imported_datasheet_rebuilds_vessel_a() {
    let mut s = session(reference("a"), false);
    let want_bodies = volumes(&mut s);
    let want_w = s.execute("vessel.weights", &json!({})).unwrap();
    for format in ["csv", "tsv", "json"] {
        let sheet = s.execute("vessel.datasheet.export", &json!({"format": format})).unwrap();
        let text = sheet["text"].as_str().unwrap();
        if format == "csv" {
            assert!(text.starts_with("Triya vessel datasheet,triya.datasheet/1.0"), "{text}");
            assert!(text.contains("[Nozzles]") && text.contains("[Elements]") && text.contains("[Design data]"), "{text}");
        }
        // A new design, the sheet pasted in, regenerated.
        let mut t = Session::default();
        let r = t.execute("vessel.datasheet.import", &json!({"text": text})).unwrap();
        assert_eq!(r["mode"], "replace", "{r}");
        t.execute("vessel.regenerate", &json!({"join_nozzles": false})).unwrap();
        assert_eq!(volumes(&mut t), want_bodies, "{format}");
        let got_w = t.execute("vessel.weights", &json!({})).unwrap();
        assert_eq!(got_w["cases"], want_w["cases"], "{format}");
    }
}

#[test]
fn a_pasted_nozzle_table_changes_the_vessel() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": reference("a")})).unwrap();
    // As Excel copies it: tabs, a header row, one changed nozzle and one new one.
    let text =
        "Mark\tSize\tRating\tElevation\tOrientation\tProjection\tService\nN1\t6\t150\t600\t0\t\tFeed inlet\nN9\t3\t300\t4000\t200\t250\tVent\n";
    let r = s.execute("vessel.datasheet.import", &json!({"text": text})).unwrap();
    assert_eq!(r["mode"], "change", "{r}");
    assert_eq!(r["added"], json!(["N9"]), "{r}");
    assert_eq!(r["changed"], json!(["N1"]), "{r}");
    let doc = s.execute("vessel.inspect", &json!({})).unwrap()["doc"].clone();
    let n9 = doc["attachments"].as_array().unwrap().iter().find(|a| a["id"] == "N9").unwrap();
    assert_eq!(n9["host"], "E3", "elevation 4000 is on the upper course: {n9}");
    assert_eq!(n9["flange"]["class"], 300, "{n9}");
    let n1 = doc["attachments"].as_array().unwrap().iter().find(|a| a["id"] == "N1").unwrap();
    assert_eq!(n1["service"], "Feed inlet");
    assert_eq!(num(&n1["projection"]["mm"]), 1100.0, "an empty cell keeps the field: {n1}");
    // One undo step puts it back.
    s.execute("edit.undo", &json!({})).unwrap();
    let doc = s.execute("vessel.inspect", &json!({})).unwrap()["doc"].clone();
    assert!(doc["attachments"].as_array().unwrap().iter().all(|a| a["id"] != "N9"));
}

#[test]
fn step_files_per_group() {
    let mut s = session(reference("a"), false);
    let dir = std::env::temp_dir().join(format!("triya-g-step-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let r = s.execute("vessel.export.step", &json!({"dir": dir.to_str().unwrap()})).unwrap();
    let groups: Vec<&str> = r["files"].as_array().unwrap().iter().map(|f| f["group"].as_str().unwrap()).collect();
    assert!(groups.contains(&"shell") && groups.contains(&"nozzles") && groups.contains(&"supports"), "{r}");
    for f in r["files"].as_array().unwrap() {
        let text = std::fs::read_to_string(f["path"].as_str().unwrap()).unwrap();
        assert!(text.starts_with("ISO-10303-21;"), "{f}");
    }
    let r = s.execute("vessel.export.step", &json!({"dir": dir.to_str().unwrap(), "by": "part"})).unwrap();
    assert!(r["files"].as_array().unwrap().iter().any(|f| f["group"] == "N1"), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}
