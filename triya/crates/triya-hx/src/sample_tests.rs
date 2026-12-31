// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 H.2, the sample library (`triya_vessel::samples`): the eight exchangers are what
//! `hx.new` makes of their designations, and every sample, vessel or exchanger, regenerates.
//!
//! `TRIYA_WRITE_SAMPLES=1 cargo test -p triya-hx --lib -- --ignored sample_tests::write_samples`
//! writes the generated samples again: the exchangers from `hx.new`, and the five vessels that
//! come from the reference documents (`triya-vessel/tests/reference/`), upgraded to model 1.0.
//! Unit tests of the library rather than a test target of their own: one more linked test
//! binary pushed the fast gate's test build past the free runner's memory (the runner was lost
//! three times on PR #49).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::time::Instant;

use serde_json::{Value, json};
use solidcraft_engine::Session;
use triya_vessel::model::VesselDoc;
use triya_vessel::samples::SAMPLES;

fn registered() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    crate::register().unwrap();
}

fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
}

/// The exchangers: sample id, designation and size, tag, title, description.
const EXCHANGERS: [(&str, &str, &str, &str, &str); 8] = [
    (
        "hx-aes",
        "AES 600-4000",
        "E-101",
        "AES exchanger, floating head with a split backing ring",
        "A removable bundle in a one-pass shell: channel with a removable cover at the front, a floating head held by a split backing ring at the rear.",
    ),
    (
        "hx-bem",
        "BEM 500-3000",
        "E-102",
        "BEM exchanger, fixed tubesheets",
        "Bonnet front, one-pass shell and a bonnet rear, both tubesheets welded to the shell: the bundle does not come out.",
    ),
    ("hx-beu", "BEU 500-3000", "E-103", "BEU exchanger, U-tube bundle", "Bonnet front and a U-tube bundle that pulls out of the one-pass shell."),
    (
        "hx-ael",
        "AEL 500-3000",
        "E-104",
        "AEL exchanger, fixed tubesheets with a channel rear",
        "Channels with removable covers at both ends of a fixed-tubesheet one-pass shell.",
    ),
    (
        "hx-aep",
        "AEP 500-3000",
        "E-105",
        "AEP exchanger, outside-packed floating head",
        "A floating head whose skirt passes through a packed stuffing box at the shell's rear.",
    ),
    (
        "hx-aet",
        "AET 500-3000",
        "E-106",
        "AET exchanger, pull-through floating head",
        "A floating head bolted straight to the floating tubesheet: the whole bundle pulls through the shell.",
    ),
    (
        "hx-aew",
        "AEW 500-3000",
        "E-107",
        "AEW exchanger, externally sealed floating tubesheet",
        "A floating tubesheet sealed by a lantern ring between packing at the rear.",
    ),
    (
        "hx-akt",
        "AKT 400/700-3000",
        "E-108",
        "AKT kettle reboiler",
        "A kettle shell around a pull-through floating-head bundle, with the weir that holds the liquid level.",
    ),
];

/// The vessels that come from the reference documents: sample id, reference file, tag, title, description.
const FROM_REFERENCES: [(&str, &str, &str, &str, &str); 5] = [
    (
        "vessel-a",
        "vessel-a",
        "V-101",
        "Process vessel on a skirt",
        "A vertical vessel with a cone between two diameters, six nozzles of every kind of frame, a manway with a davit, lifting lugs, a stiffening ring, a limpet coil and anchor chairs.",
    ),
    (
        "vessel-b",
        "vessel-b",
        "V-201",
        "Horizontal drum on saddles",
        "A horizontal drum with Klöpper heads on a fixed and a sliding saddle, a manway in the head and lifting trunnions.",
    ),
    (
        "vessel-c",
        "vessel-c",
        "V-301",
        "Small vessel on legs",
        "A vertical stainless vessel with hemispherical heads on four pipe legs, with two bracket lugs.",
    ),
    (
        "column",
        "d2-column",
        "C-201",
        "Column with trays, platform and ladder",
        "A column on a skirt with access and vent openings, fire-proofing, trays, a demister, a distributor, a platform and a ladder.",
    ),
    (
        "separator",
        "d2-drum",
        "V-202",
        "Horizontal separator with internals",
        "A horizontal separator on a fixed and a sliding saddle with a baffle, a weir and an inlet impingement plate.",
    ),
];

fn dir(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap() + "\n"
}

/// The exchanger `hx.new` makes for a sample, as its document.
fn exchanger(designation: &str, tag: &str, title: &str, description: &str) -> Value {
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": designation, "id": tag, "title": title}));
    let mut doc = triya_vessel::commands::stored_doc(&s).unwrap();
    doc.notes.insert(0, description.to_string());
    doc.to_value().unwrap()
}

#[test]
#[ignore = "writes the samples; run with TRIYA_WRITE_SAMPLES=1"]
fn write_samples() {
    registered();
    if std::env::var_os("TRIYA_WRITE_SAMPLES").is_none() {
        return;
    }
    for (id, designation, tag, title, description) in EXCHANGERS {
        std::fs::write(dir("triya-vessel/samples").join(format!("{id}.json")), pretty(&exchanger(designation, tag, title, description))).unwrap();
    }
    for (id, reference, tag, title, description) in FROM_REFERENCES {
        let text = std::fs::read_to_string(dir("triya-vessel/tests/reference").join(format!("{reference}.json"))).unwrap();
        let mut doc = VesselDoc::from_json(&text).unwrap();
        doc.id = tag.to_string();
        doc.title = Some(title.to_string());
        doc.notes.insert(0, description.to_string());
        let mut value = doc.to_value().unwrap();
        // The references keep the projections their tests and drawings were checked with; a
        // sample shows the ones a new nozzle gets.
        for a in value["attachments"].as_array_mut().unwrap().iter_mut().filter(|a| a["kind"] == "nozzle") {
            let mm = triya_vessel::nozzle::default_projection_mm(a["nps"].as_str().unwrap());
            let from = if a["projection"]["from"] == "insulation" { "insulation" } else { "od" };
            a["projection"] = json!({"from": from, "mm": mm});
        }
        if value["global"]["orientation"] == "horizontal" {
            // The references put 0° on the side; a horizontal vessel's nozzles stand on top.
            value["global"]["angle_zero"] = json!("plant_north");
        }
        if id == "vessel-b" {
            // Reference B's manway leaves its Klöpper head along the head's normal; the sample's
            // is parallel to the axis, as a datasheet would have it.
            for a in value["attachments"].as_array_mut().unwrap() {
                if a["id"] == "N4" {
                    a["frame"] = json!({"type": "parallel_to_axis", "radius_mm": 0.0});
                }
            }
        }
        if id == "vessel-a" {
            // Reference A's tangential nozzle is so short that its flange cuts into the shell, and
            // its coil runs through nozzle N1; the sample has a longer nozzle, and its coil starts
            // above N1's pad. The reference stays as it is: the GA's parity lists are drawn from it.
            for a in value["attachments"].as_array_mut().unwrap() {
                if a["id"] == "N3" {
                    a["projection"] = json!({"from": "od", "mm": 300.0});
                }
                if a["id"] == "C1" {
                    a["axial"] = json!({"ref": "host_from", "mm": 800.0});
                    a["turns"] = json!(8.0);
                }
            }
        }
        std::fs::write(dir("triya-vessel/samples").join(format!("{id}.json")), pretty(&value)).unwrap();
    }
}

/// The exchanger samples are what `hx.new` makes of their designations today (the engine's
/// derived defaults moved: write them again, see the module's note), and `hx.inspect` reads them.
#[test]
fn exchanger_samples_are_what_hx_new_makes() {
    registered();
    for (id, designation, tag, title, description) in EXCHANGERS {
        let (_, text) = SAMPLES.iter().find(|(s, _)| *s == id).unwrap();
        let shipped: Value = serde_json::from_str(text).unwrap();
        assert_eq!(shipped, exchanger(designation, tag, title, description), "{id}: TRIYA_WRITE_SAMPLES=1 writes it again");
        let mut s = Session::default();
        run(&mut s, "vessel.sample.open", json!({"id": id}));
        let r = run(&mut s, "hx.inspect", json!({}));
        let letters: String = designation.chars().take(3).collect();
        assert!(r.to_string().contains(&letters), "{id}: {r}");
    }
}

/// Every sample regenerates: every nozzle joined into its host, no part missing. Native times
/// go into PROGRESS.md "Measurements". Full tier (Triya CI, `Samples`).
#[test]
#[ignore = "Plan-2 H.2: every sample regenerated, its own job runs it (Triya CI, `Samples regenerate`)"]
fn samples_regenerate() {
    registered();
    let mut lines = Vec::new();
    for (id, _) in SAMPLES {
        let mut s = Session::default();
        run(&mut s, "vessel.sample.open", json!({"id": id}));
        let t = Instant::now();
        let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{id}: {e}"));
        let secs = t.elapsed().as_secs_f64();
        let inspect = run(&mut s, "vessel.inspect", json!({}));
        let failed: Vec<&str> = inspect["flags"]
            .as_array()
            .map(|f| f.iter().filter(|x| x["boolean_failed"] == json!(true)).filter_map(|x| x["id"].as_str()).collect())
            .unwrap_or_default();
        let bodies = run(&mut s, "inspect.measure", json!({}))["bodies"].as_array().map_or(0, Vec::len);
        let warnings = r["warnings"].as_array().map_or(0, Vec::len);
        let line = format!("{id}: {bodies} bodies in {secs:.1} s, {warnings} warnings, separate nozzles {failed:?}");
        println!("{line}");
        assert!(bodies > 3, "{line}");
        assert!(failed.is_empty(), "{line}: {}", r["nozzles"]);
        lines.push(line);
    }
    println!("{}", lines.join("\n"));
}
