// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 D2 acceptance: every new support, internal and outfit part builds and measures as its
//! closed form.
//! - D2.1: a skirt's access opening and vents (the sleeves, and the holes the skirt's own plan
//!   cuts), fire-proofing inside and out, a flared skirt, a double base ring (chairs on a ring);
//! - D2.2: channel legs from upstream's frame sizes, H-beam legs by their dimensions, leg pads,
//!   cross bracing;
//! - D2.3: slotted holes in a sliding saddle, a tee ring girder, a pipe trunnion, bracket pads;
//! - D2.4: tray support rings with downcomer bars, a demister, a baffle, a weir, an impingement
//!   plate, a distributor;
//! - D2.5: a nameplate, earthing bosses, a davit socket, a platform and a ladder.
//!
//! Each part's measured volume is compared with the closed form the plan computed (0.5 %), and
//! the main ones with a closed form written out here from the inputs alone (0.1 %).
#![allow(clippy::print_stderr)] // measurements go to the test log

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::collections::BTreeMap;
use std::f64::consts::PI;

fn regenerate(doc: Value) -> (Session, Value) {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let t = std::time::Instant::now();
    let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("regenerate {:?}; warnings: {:#}", t.elapsed(), r["warnings"]);
    (s, r)
}

fn bodies(s: &mut Session) -> BTreeMap<String, f64> {
    let m = s.execute("inspect.measure", &json!({})).unwrap();
    m["bodies"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap().to_string(), b["volume_mm3"].as_f64().unwrap_or(f64::NAN))).collect()
}

fn vol(b: &BTreeMap<String, f64>, name: &str) -> f64 {
    *b.get(name).unwrap_or_else(|| panic!("no body `{name}`: {:?}", b.keys().collect::<Vec<_>>()))
}

fn close(what: &str, measured: f64, expected: f64, tol: f64) {
    let d = (measured - expected) / expected;
    eprintln!("{what}: measured {measured:.0} expected {expected:.0} ({:+.4} %)", d * 100.0);
    assert!(d.abs() < tol, "{what}: {measured} vs {expected}");
}

/// Every support part of the reply built and measured as the plan computed it.
fn all_built(r: &Value) -> usize {
    let mut n = 0;
    for sp in r["supports"].as_array().unwrap() {
        assert_eq!(sp["built"], "built", "{sp:#}");
        for p in sp["parts"].as_array().unwrap() {
            let (e, m) = (p["expected_mm3"].as_f64().unwrap(), p["measured_mm3"].as_f64().unwrap_or(f64::NAN));
            close(p["name"].as_str().unwrap(), m, e, 5e-3);
            n += 1;
        }
    }
    n
}

fn count(b: &BTreeMap<String, f64>, prefix: &str) -> usize {
    b.keys().filter(|k| k.starts_with(prefix)).count()
}

/// The metal a radial hole of radius `r` takes from a wall `ri … ro` (midpoint rule across it).
fn hole(r: f64, ri: f64, ro: f64) -> f64 {
    let n = 200_000;
    let dy = 2.0 * r / f64::from(n);
    (0..n)
        .map(|i| {
            let y = -r + dy * (f64::from(i) + 0.5);
            2.0 * (r * r - y * y).sqrt() * ((ro * ro - y * y).sqrt() - (ri * ri - y * y).sqrt()) * dy
        })
        .sum()
}

/// The segment of a disc of radius `rr` beyond the chord `s` from its centre.
fn segment(rr: f64, s: f64) -> f64 {
    rr * rr * (s / rr).det_acos() - s * (rr * rr - s * s).sqrt()
}

fn annulus(r0: f64, r1: f64) -> f64 {
    PI * (r1 * r1 - r0 * r0)
}

fn reference(name: &str) -> Value {
    serde_json::from_str(match name {
        "column" => include_str!("reference/d2-column.json"),
        _ => include_str!("reference/d2-drum.json"),
    })
    .unwrap()
}

#[test]
fn d2_column_skirt_internals_and_outfit() {
    let (mut s, r) = regenerate(reference("column"));
    let n = all_built(&r);
    eprintln!("{n} parts measured");
    let b = bodies(&mut s);
    // The skirt: 1600 ID × 10 on a 2000/1600 × 20 base ring, 2000 high; a 500 access opening
    // (sleeve 10 thk) and four 50 vents (sleeves 6 thk) through it.
    let (ri, ro) = (800.0, 810.0);
    let skirt = PI * (2.0 * ri + 10.0) * 1980.0 * 10.0 + annulus(800.0, 1000.0) * 20.0 - hole(260.0, ri, ro) - 4.0 * hole(31.0, ri, ro);
    close("skirt less its openings", vol(&b, "Vessel E0"), skirt, 1e-3);
    let rho = (ri * ri - 260.0_f64.det_powi(2)).sqrt();
    close("access sleeve", vol(&b, "Vessel SO1 sleeve"), annulus(250.0, 260.0) * (ro + 100.0 - rho), 1e-3);
    let rho = (ri * ri - 31.0_f64.det_powi(2)).sqrt();
    for k in 1..=4 {
        close(&format!("vent sleeve {k}"), vol(&b, &format!("Vessel SO2 sleeve {k}")), annulus(25.0, 31.0) * (ro + 50.0 - rho), 1e-3);
    }
    close("fire-proofing outside", vol(&b, "Vessel FP1 outside"), annulus(ro, ro + 50.0) * 300.0, 1e-3);
    close("fire-proofing inside", vol(&b, "Vessel FP1 inside"), annulus(ri - 50.0, ri) * 300.0, 1e-3);
    for k in 1..=2 {
        close(&format!("earthing boss {k}"), vol(&b, &format!("Vessel EB1 boss {k}")), PI * 25.0 * 25.0 * 40.0, 1e-3);
    }
    // Chairs on a ring: one 360° top ring to the base ring's OD with a 36 hole per chair.
    close("chair top ring", vol(&b, "Vessel AC1 top ring"), annulus(ro, 1000.0) * 25.0 - 8.0 * PI * 18.0 * 18.0 * 25.0, 1e-3);
    assert_eq!(count(&b, "Vessel AC1 ") - 1, 16, "eight chairs' two gussets each, and the ring");
    // Internals: three 50 × 10 tray rings, a 150 pad 5 off the shell between 5 mm grids.
    for k in 1..=3 {
        close(&format!("tray ring {k}"), vol(&b, &format!("Vessel TR1 ring {k}")), annulus(ri - 50.0, ri) * 10.0, 1e-3);
    }
    assert_eq!(count(&b, "Vessel TR1 ring "), 9, "three rings, two downcomer bars each");
    close("demister pad", vol(&b, "Vessel DM1 pad"), PI * 795.0 * 795.0 * 150.0, 1e-3);
    close("demister grid", vol(&b, "Vessel DM1 grid top"), PI * 795.0 * 795.0 * 5.0, 1e-3);
    close("impingement plate", vol(&b, "Vessel IP1 plate"), 300.0 * 300.0 * 10.0, 1e-3);
    // A tee ring girder: a 100 × 10 web and an 80 × 10 flange round the shell.
    close("tee girder", vol(&b, "Vessel R1 ring"), annulus(ro, ro + 100.0) * 10.0 + annulus(ro + 100.0, ro + 110.0) * 80.0, 1e-3);
    // A 6 in sch 80 pipe trunnion (168.3 × 10.97), 230 out, under its 20 end plate.
    close("trunnion pipe", vol(&b, "Vessel L1 lug"), annulus(168.3 / 2.0 - 10.97, 168.3 / 2.0) * 230.0, 1e-3);
    assert!(b.contains_key("Vessel B1 1 pad") && b.contains_key("Vessel B1 2 pad"), "bracket pads");
    // Outfit.
    close("nameplate", vol(&b, "Vessel NP1 plate"), 150.0 * 250.0 * 3.0, 1e-3);
    close("davit socket", vol(&b, "Vessel DV1 socket"), annulus(114.3 / 2.0 - 8.56, 114.3 / 2.0) * 600.0, 1e-3);
    close("platform deck", vol(&b, "Vessel PF1 deck"), annulus(ro + 150.0, ro + 1150.0) / 4.0 * 8.0, 1e-3);
    for side in ["a", "b"] {
        close(&format!("ladder rail {side}"), vol(&b, &format!("Vessel LD1 rail {side}")), 65.0 * 12.0 * 3290.0, 1e-3);
    }
    assert_eq!(count(&b, "Vessel LD1 rung "), 10, "a rung every 300 mm up 3290");
    // The BOM weighs fire-proofing as concrete and the pad as wire mesh.
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    let line = |d: &str| bom["items"].as_array().unwrap().iter().find(|i| i["description"].as_str().unwrap_or("").contains(d)).cloned().unwrap();
    assert_eq!(line("fire-proofing")["material"], "concrete", "{bom:#}");
    assert_eq!(line("demister pad")["material"], "wire mesh pad");
    let skirt_line = bom["items"].as_array().unwrap().iter().find(|i| i["id"] == "E0").unwrap();
    let (w, hb) = (skirt_line["weight_kg"].as_f64().unwrap(), skirt_line["handbook_kg"].as_f64().unwrap());
    assert!((w - hb).abs() / hb < 2e-3, "the skirt's handbook weight takes the openings off: {skirt_line}");
}

#[test]
fn d2_drum_saddle_slots_baffle_and_weir() {
    let (mut s, r) = regenerate(reference("drum"));
    all_built(&r);
    let b = bodies(&mut s);
    // Two 24 bolts in 30 holes; the sliding saddle's are 60 × 30 slots along the axis.
    let plate = 1100.0 * 200.0 * 16.0;
    close("fixed saddle base", vol(&b, "Vessel S1 base plate"), plate - 2.0 * PI * 15.0 * 15.0 * 16.0, 1e-3);
    close("sliding saddle base", vol(&b, "Vessel S2 base plate"), plate - 2.0 * (30.0 * 30.0 + PI * 15.0 * 15.0) * 16.0, 1e-3);
    // A 300 deep window in a baffle 3 short of the 1200 shell; a 400 weir.
    close("baffle", vol(&b, "Vessel BF1 plate"), (PI * 597.0 * 597.0 - segment(597.0, 300.0)) * 8.0, 1e-3);
    close("weir", vol(&b, "Vessel WR1 plate"), segment(600.0, 200.0) * 10.0, 1e-3);
    close("nameplate", vol(&b, "Vessel NP1 plate"), 150.0 * 250.0 * 3.0, 1e-3);
    close("earthing boss", vol(&b, "Vessel EB1 boss"), PI * 25.0 * 25.0 * 40.0, 1e-3);
}

#[test]
fn d2_channel_and_beam_legs_with_pads_and_bracing() {
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D2L",
        "elements": [
            {"id": "E1", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 8, "straight_flange_mm": 40},
            {"id": "E2", "kind": "cylinder", "length_mm": 2000, "thickness_mm": 8},
            {"id": "E3", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 8, "straight_flange_mm": 40}],
        "attachments": [
            {"id": "LG1", "kind": "leg", "host": "E2", "axial": {"ref": "host_from", "mm": 600}, "count": 4,
             "section": {"channel": {"size": "RSC 152x76"}}, "length_mm": 1500, "bracing": {"rod_dia_mm": 16}},
            {"id": "LG2", "kind": "leg", "host": "E2", "axial": {"ref": "host_from", "mm": 600}, "count": 4, "start_angle_deg": 45,
             "section": {"beam": {"height_mm": 150, "width_mm": 150, "web_mm": 7, "flange_mm": 10}}, "length_mm": 1500,
             "pad": {"width_mm": 250, "length_mm": 400, "thk_mm": 10}}]});
    let (mut s, r) = regenerate(doc);
    all_built(&r);
    let b = bodies(&mut s);
    let channel = solidcraft_doc::frame::sizes::find("RSC 152x76").unwrap().area;
    for n in 1..=4 {
        close(&format!("channel leg {n}"), vol(&b, &format!("Vessel LG1 leg {n}")), channel * 1500.0, 2e-3);
        // Flanges, web and four root fillets (radius = the web, upstream's default).
        let beam = 2.0 * 150.0 * 10.0 + 130.0 * 7.0 + 4.0 * (1.0 - PI / 4.0) * 7.0 * 7.0;
        close(&format!("beam leg {n}"), vol(&b, &format!("Vessel LG2 leg {n}")), beam * 1500.0, 1e-3);
        assert!(b.contains_key(&format!("Vessel LG2 leg {n} pad")), "leg {n} pad");
    }
    assert_eq!(count(&b, "Vessel LG1 brace "), 8, "X bracing in each of the four bays");
}

/// D2 exit: every attachment kind can be placed from the workspace (`vessel.attachment.add`
/// with its defaults, as the panel's Add does) and resolves on a vertical column; the horizontal
/// kinds on a drum.
#[test]
fn every_kind_is_placeable_with_its_defaults() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    for (fixture, kinds) in [
        ("column", triya_vessel::edit::ATTACHMENT_KINDS.iter().filter(|k| **k != "saddle").copied().collect::<Vec<_>>()),
        ("drum", vec!["saddle", "baffle", "weir", "impingement_plate", "distributor", "nameplate", "earthing_boss", "tray_ring"]),
    ] {
        let mut doc = reference(fixture);
        doc["attachments"] = json!([]);
        let mut s = Session::default();
        s.execute("vessel.new", &json!({"doc": doc})).unwrap();
        for kind in &kinds {
            let r = s.execute("vessel.attachment.add", &json!({"kind": kind})).unwrap_or_else(|e| panic!("{fixture} {kind}: {e}"));
            assert!(r["id"].as_str().is_some_and(|id| id.starts_with(triya_vessel::edit::prefix(kind))), "{kind}: {r}");
            assert_ne!(triya_vessel::edit::kind_label(kind), "?", "{kind} has a label");
        }
        let bom = s.execute("vessel.bom", &json!({})).unwrap();
        let w: Vec<&str> = bom["warnings"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|w| w.contains("attachment `")).collect();
        assert!(w.is_empty(), "{fixture}: {w:?}");
        let check = s.execute("vessel.check", &json!({})).unwrap();
        assert!(check["errors"].as_array().unwrap().is_empty(), "{fixture}: {check}");
    }
}
