// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Every part of the bill of materials and of the take-off carries a material of its own product
//! form (`material.rs`). Nothing is built here: the lists come from the sizes.

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use triya_vessel::material::{Form, Library};

fn session(doc: Value) -> Session {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap_or_else(|e| panic!("{e}"));
    s
}

/// (id, description, material) of every line.
fn lines(s: &mut Session) -> Vec<(String, String, String)> {
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    let text = |i: &Value, k: &str| i[k].as_str().unwrap_or("").to_string();
    bom["items"].as_array().unwrap().iter().map(|i| (text(i, "id"), text(i, "description"), text(i, "material"))).collect()
}

fn of<'a>(all: &'a [(String, String, String)], id: &str, what: &str) -> &'a str {
    let hit = all.iter().find(|(i, d, _)| i == id && d.contains(what));
    &hit.unwrap_or_else(|| panic!("no `{what}` for {id}: {all:#?}")).2
}

fn samples() -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for dir in ["samples", "tests/reference"] {
        for f in std::fs::read_dir(format!("{}/{dir}", env!("CARGO_MANIFEST_DIR"))).unwrap() {
            let path = f.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            // (an exchanger's own parts are the crate's above)
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_default()).unwrap_or_default();
            if !name.starts_with("hx") && doc["elements"].is_array() {
                out.push((name, doc));
            }
        }
    }
    out
}

/// No part of a vessel of a known plate is listed in a material its form does not come in.
#[test]
fn every_part_of_the_samples_has_a_material_of_its_form() {
    let lib = Library::get();
    let docs = samples();
    assert!(docs.len() >= 8, "{}", docs.len());
    for (name, mut doc) in docs {
        // As a person starts: nothing named but the vessel's plate.
        if let Some(o) = doc["global"].as_object_mut() {
            o.remove("materials");
        }
        for list in ["elements", "attachments"] {
            for x in doc[list].as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
                x.remove("material");
                x.remove("materials");
            }
        }
        for plate in ["SA-516 Gr.70", "SA-240 316L"] {
            doc["global"]["default_material"] = json!(plate);
            let mut s = session(doc.clone());
            for (id, what, material) in lines(&mut s) {
                let is = |f: Form| assert!(lib.is_in(&material, f), "{name} {id} {what}: {material} is no {f:?}");
                match what.as_str() {
                    w if w.starts_with("stud bolt") => is(Form::Bolting),
                    w if w.starts_with("heavy hex nut") => is(Form::Nut),
                    w if w.starts_with("flange ") || w.contains("blind cover") || w.starts_with("studding outlet") => is(Form::Forging),
                    w if w.contains("elbow") => is(Form::Fitting),
                    w if w.starts_with("internal pipe") || w.starts_with("limpet coil") => is(Form::Pipe),
                    w if w.contains("gasket") || w.contains("octagonal ring") => {
                        assert!(["spiral wound", "sheet", "ring joint"].contains(&material.as_str()), "{name} {id} {what}: {material}");
                    }
                    w if w.contains("(concrete)") => assert_eq!(material, "concrete"),
                    w if w.contains("(wire mesh)") => assert_eq!(material, "wire mesh pad"),
                    w if w.contains(" pad ") => is(Form::Plate),
                    _ => assert!(lib.row(&material).is_some(), "{name} {id} {what}: {material}"),
                }
            }
        }
    }
}

fn vessel(global: Value, attachments: Value) -> Value {
    json!({"schema": "triya.vessel/0.1", "id": "M", "global": global,
        "elements": [
            {"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 12, "straight_flange_mm": 40}],
        "attachments": attachments})
}

fn nozzle(id: &str, angle: f64, more: Value) -> Value {
    let mut a = json!({"id": id, "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": 1500}, "angle_deg": angle,
        "frame": {"type": "radial"}, "nps": "4", "schedule": "80", "projection": {"from": "od", "mm": 200},
        "flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf"}});
    for (k, v) in more.as_object().unwrap() {
        a[k] = v.clone();
    }
    a
}

/// The part's own material, then the nozzle's in the part's form, then the vessel's of that form.
#[test]
fn a_part_takes_the_nearest_material_that_is_named() {
    let bolted = json!({"pad": {"width_mm": 80, "thickness_mm": 12}, "blind_cover": true});
    let with = |k: &str, v: Value| {
        let mut b = bolted.clone();
        b[k] = v;
        b
    };
    let doc = vessel(
        json!({"materials": {"forging": "SA-350 LF2", "bolting": "SA-320 Gr.L7"}}),
        json!([
            nozzle("N1", 0.0, bolted.clone()),
            nozzle("N2", 90.0, with("material", json!("SA-312 TP316L"))),
            nozzle("N3", 180.0, with("materials", json!({"neck": "SA-333 Gr.6", "flange": "house forging"}))),
            nozzle("N4", 270.0, with("material", json!("P265GH")))
        ]),
    );
    let mut s = session(doc);
    let all = lines(&mut s);
    let row = |id: &str| {
        [
            of(&all, id, "neck"),
            of(&all, id, "flange "),
            of(&all, id, " pad "),
            of(&all, id, "blind cover"),
            of(&all, id, "stud bolt"),
            of(&all, id, "heavy hex nut"),
        ]
    };
    assert_eq!(row("N1"), ["SA-106 Gr.B", "SA-350 LF2", "SA-516 Gr.70", "SA-350 LF2", "SA-320 Gr.L7", "SA-194 Gr.2H"]);
    assert_eq!(row("N2"), ["SA-312 TP316L", "SA-182 F316L", "SA-240 316L", "SA-182 F316L", "SA-320 Gr.L7", "SA-194 Gr.2H"]);
    assert_eq!(row("N3"), ["SA-333 Gr.6", "house forging", "SA-516 Gr.70", "SA-350 LF2", "SA-320 Gr.L7", "SA-194 Gr.2H"]);
    assert_eq!(row("N4"), ["P265GH", "P265GH", "P265GH", "P265GH", "SA-320 Gr.L7", "SA-194 Gr.2H"]);
    // The take-off buys the same names.
    let mto = s.execute("vessel.mto", &json!({})).unwrap().to_string();
    for m in ["SA-106 Gr.B", "SA-182 F316L", "house forging", "SA-194 Gr.2H"] {
        assert!(mto.contains(m), "{m}: {mto}");
    }
    // A plate nobody knows stands for everything but the bolts.
    let mut s = session(vessel(json!({"default_material": "P265GH"}), json!([nozzle("N1", 0.0, bolted)])));
    let all = lines(&mut s);
    assert_eq!((of(&all, "N1", "neck"), of(&all, "N1", "flange "), of(&all, "N1", "stud bolt")), ("P265GH", "P265GH", "bolting steel"));
}
