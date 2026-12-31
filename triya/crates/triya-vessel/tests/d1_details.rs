// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 D1 acceptance: every new component builds and measures as its closed form.
//! - D1.2: an ellipsoidal head of any ratio, a conical head, an eccentric cone (the stack after it
//!   on the shifted axis), a bolted flat cover drilled like its body flange;
//! - D1.3: a body flange's gasket and studs with nuts;
//! - D1.6: a conventional jacket and a hollow half-pipe limpet coil.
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

/// Every body: volume, centre of mass.
fn bodies(s: &mut Session) -> BTreeMap<String, (f64, [f64; 3])> {
    let m = s.execute("inspect.measure", &json!({})).unwrap();
    let mut out = BTreeMap::new();
    for b in m["bodies"].as_array().unwrap() {
        let c = &b["center_of_mass"];
        let com = [c[0].as_f64().unwrap_or(f64::NAN), c[1].as_f64().unwrap_or(f64::NAN), c[2].as_f64().unwrap_or(f64::NAN)];
        out.insert(b["name"].as_str().unwrap().to_string(), (b["volume_mm3"].as_f64().unwrap_or(f64::NAN), com));
    }
    out
}

fn vol(b: &BTreeMap<String, (f64, [f64; 3])>, name: &str) -> f64 {
    b.get(name).unwrap_or_else(|| panic!("no body `{name}`: {:?}", b.keys().collect::<Vec<_>>())).0
}

fn close(what: &str, measured: f64, expected: f64, tol: f64) {
    let d = (measured - expected) / expected;
    eprintln!("{what}: measured {measured:.0} expected {expected:.0} ({:+.4} %)", d * 100.0);
    assert!(d.abs() < tol, "{what}: {measured} vs {expected}");
}

/// A closed (r, z) polygon revolved about the axis (Pappus).
fn revolved(pts: &[[f64; 2]]) -> f64 {
    let mut m = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        m += (a[0] + b[0]) * (a[0] * b[1] - b[0] * a[1]);
    }
    (2.0 * PI * m / 6.0).abs()
}

fn frustum(r0: f64, r1: f64, h: f64) -> f64 {
    PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1)
}

/// Every detail part of the reply measured as computed.
fn details_built(r: &Value) -> usize {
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

#[test]
fn d1_2_heads_and_cones_match_their_closed_forms() {
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D12",
        "elements": [
            {"id": "K0", "kind": "cone", "length_mm": 400, "diameter_small_mm": 0, "diameter_large_mm": 1000, "thickness_mm": 10},
            {"id": "S1", "kind": "cylinder", "length_mm": 800, "thickness_mm": 10},
            {"id": "K1", "kind": "cone", "length_mm": 500, "diameter_small_mm": 600, "diameter_large_mm": 1000, "thickness_mm": 10,
             "eccentric": {"flat_side_deg": 0}},
            {"id": "S2", "kind": "cylinder", "length_mm": 400, "thickness_mm": 10},
            {"id": "H2", "kind": "head", "preset": "ellipsoidal", "ratio": 3, "straight_flange_mm": 40, "thickness_mm": 10}]});
    let (mut s, r) = regenerate(doc);
    let b = bodies(&mut s);
    let t = 10.0;
    // The conical head: apex on the axis inside, a small flat t / cos α outside.
    let (rl, len) = (500.0_f64, 400.0_f64);
    let ca = len / rl.det_hypot(len);
    close("conical head", vol(&b, "Vessel K0"), revolved(&[[rl + t / ca, 0.0], [rl, 0.0], [0.0, len], [t / ca, len]]), 1e-3);
    close("cylinder", vol(&b, "Vessel S1"), PI * (510.0f64.det_powi(2) - 500.0f64.det_powi(2)) * 800.0, 1e-3);
    // The eccentric cone: an oblique frustum shell (Cavalieri: a right one's volume).
    close("eccentric cone", vol(&b, "Vessel K1"), frustum(510.0, 310.0, 500.0) - frustum(500.0, 300.0, 500.0), 2e-3);
    close("offset cylinder", vol(&b, "Vessel S2"), PI * (310.0f64.det_powi(2) - 300.0f64.det_powi(2)) * 400.0, 1e-3);
    // Ratio 3 on 600 ID: dish 100 deep; outside semi-axes 310 and 110; straight flange 40.
    let (rr, h, sf) = (300.0_f64, 100.0_f64, 40.0_f64);
    let dish = 2.0 / 3.0 * PI * ((rr + t).det_powi(2) * (h + t) - rr * rr * h);
    close("ellipsoidal 3:1 head", vol(&b, "Vessel H2"), dish + PI * ((rr + t).det_powi(2) - rr * rr) * sf, 1e-3);
    // The run after the eccentric cone sits 200 mm toward 0° (plant north, +Y): its flat side
    // lines up with the large end's.
    let (_, com) = b["Vessel S2"];
    assert!(com[0].abs() < 0.5 && (com[1] - 200.0).abs() < 0.5, "S2 centre {com:?}");
    let (_, com) = b["Vessel H2"];
    assert!((com[1] - 200.0).abs() < 0.5, "H2 centre {com:?}");
    let k0 = r["warnings"].as_array().unwrap().iter().filter(|w| w.as_str().unwrap_or("").contains("K0")).count();
    assert!(k0 <= 1, "{:#}", r["warnings"]);
}

#[test]
fn d1_2_d1_3_bolted_cover_gasket_and_studs() {
    let dims = json!({"od_mm": 1255, "bolt_circle_mm": 1170, "bolt_count": 28, "bolt_hole_mm": 33, "thickness_mm": 60, "hub_od_mm": 1060, "hub_len_mm": 120});
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D13",
        "elements": [
            {"id": "S1", "kind": "cylinder", "diameter_mm": 1000, "length_mm": 600, "thickness_mm": 8},
            {"id": "F1", "kind": "body_flange", "thickness_mm": 8, "explicit": dims, "gasket_gap_mm": 3,
             "gasket": {"kind": "flat"}, "bolting": {}},
            {"id": "C1", "kind": "flat_cover", "bolted": true, "thickness_mm": 50}]});
    let (mut s, r) = regenerate(doc);
    let b = bodies(&mut s);
    let hole = PI * 16.5 * 16.5 * 50.0;
    close("bolted cover", vol(&b, "Vessel C1"), PI * 627.5 * 627.5 * 50.0 - 28.0 * hole, 1e-3);
    close("gasket", vol(&b, "Vessel F1 gasket"), PI / 4.0 * (1134.0f64.det_powi(2) - 1000.0f64.det_powi(2)) * 3.0, 1e-3);
    // Studs M30 (the hole less 3): flange 60 + gap 3 + cover 50 + two nuts 30 + 7.5 past each.
    let stud = PI / 4.0 * 900.0 * 188.0;
    let nut = (3f64.sqrt() / 2.0 * 48.2 * 48.2 - PI * 225.0) * 30.0;
    close("stud", vol(&b, "Vessel F1 stud"), stud, 1e-3);
    close("nut", vol(&b, "Vessel F1 nut"), nut, 2e-3);
    for i in 1..28 {
        close(&format!("stud {i}"), vol(&b, &format!("Vessel F1 stud {i}")), stud, 1e-3);
        close(&format!("far nut {i}"), vol(&b, &format!("Vessel F1 nut far {i}")), nut, 2e-3);
    }
    assert!(details_built(&r) >= 4);
    // The BOM counts the studs and nuts as patterned lines.
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    let studs = bom["items"].as_array().unwrap().iter().find(|i| i["description"].as_str().unwrap_or("").starts_with("stud bolt")).unwrap();
    assert_eq!(studs["qty"], 28, "{studs}");
}

#[test]
fn d1_6_jacket_and_hollow_half_pipe_coil() {
    let at = |mm: f64| json!({"ref": "host_from", "mm": mm});
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D16",
        "elements": [{"id": "E1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 3000, "thickness_mm": 12}],
        "attachments": [
            {"id": "J1", "kind": "jacket", "host": "E1", "axial": at(200.0), "gap_mm": 50, "thickness_mm": 8, "length_mm": 1000},
            {"id": "C1", "kind": "limpet_coil", "host": "E1", "axial": at(1600.0), "pipe_nps": "2", "schedule": "40", "pitch_mm": 150, "turns": 6,
             "hand": "rh", "half_pipe": true}]});
    let (mut s, r) = regenerate(doc);
    let b = bodies(&mut s);
    let ann = |a: f64, c: f64| PI * (c * c - a * a);
    close("jacket shell", vol(&b, "Vessel J1 shell"), ann(862.0, 870.0) * 1000.0, 1e-3);
    close("jacket closure", vol(&b, "Vessel J1 closure 1"), ann(812.0, 862.0) * 8.0, 1e-3);
    // The half pipe 60.3 × 3.91 on the shell's outside (812): V = 2π · turns · ∫ r dA.
    let (ro, ri) = (30.15_f64, 30.15_f64 - 3.91);
    let area = PI / 2.0 * (ro * ro - ri * ri);
    let centroid = 812.0 + 4.0 * (ro.det_powi(3) - ri.det_powi(3)) / (3.0 * PI * (ro * ro - ri * ri));
    close("hollow half-pipe coil", vol(&b, "Vessel C1 coil"), 2.0 * PI * 6.0 * area * centroid, 2e-3);
    let coil = r["supports"].as_array().unwrap().iter().find(|x| x["id"] == "C1").unwrap();
    assert_eq!(coil["parts"][0]["what"], "limpet coil NPS 2 sch 40 half pipe", "{coil:#}");
    // Its faces are numbered in the kernel's order: by place, v0.78 meshes the whole coil at 0.01 mm
    // to name them (14 s in the browser for vessel A's).
    let by_order: Vec<bool> = s.doc.features.iter().filter(|f| f.kind.type_name() == "CoilFeature").map(|f| f.kernel_piece_order).collect();
    assert_eq!(by_order, [true]);
    let faces = s.execute("model.faces", &json!({"body": "Vessel C1 coil"})).unwrap();
    let names: std::collections::BTreeSet<&str> = faces["faces"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str()).collect();
    assert_eq!(names.len(), faces["faces"].as_array().unwrap().len(), "every face has its own name");
}

#[test]
fn d1_3_girth_flange_pair_splits_a_cylinder_and_keeps_the_length() {
    let at = |mm: f64| json!({"ref": "host_from", "mm": mm});
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D17",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 8, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 2000, "thickness_mm": 8},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 8, "straight_flange_mm": 40}],
        "attachments": [
            {"id": "N1", "kind": "nozzle", "host": "S1", "axial": at(400.0), "angle_deg": 0, "frame": {"type": "radial"}, "nps": "2",
             "schedule": "80", "projection": {"from": "od", "mm": 150}},
            {"id": "N2", "kind": "nozzle", "host": "S1", "axial": at(1600.0), "angle_deg": 90, "frame": {"type": "radial"}, "nps": "2",
             "schedule": "80", "projection": {"from": "od", "mm": 150}}]});
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let before = s.execute("vessel.inspect", &json!({})).unwrap();
    let flange = json!({"explicit": {"od_mm": 1255, "bolt_circle_mm": 1170, "bolt_count": 28, "bolt_hole_mm": 33, "thickness_mm": 60,
        "hub_od_mm": 1060, "hub_len_mm": 120}, "gasket_gap_mm": 3, "gasket": {"kind": "flat"}, "bolting": {}});
    // Refusals: not a cylinder, outside it, no dimensions, too close to an end.
    assert!(s.execute("vessel.flange_pair.insert", &json!({"host": "H0", "flange": flange})).is_err());
    assert!(s.execute("vessel.flange_pair.insert", &json!({"host": "S1", "at_mm": 2500, "flange": flange})).is_err());
    assert!(s.execute("vessel.flange_pair.insert", &json!({"host": "S1"})).is_err());
    assert!(s.execute("vessel.flange_pair.insert", &json!({"host": "S1", "at_mm": 50, "flange": flange})).is_err());
    let undo = s.undo.len();
    let r = s.execute("vessel.flange_pair.insert", &json!({"host": "S1", "at_mm": 1000, "flange": flange})).unwrap();
    assert_eq!(s.undo.len(), undo + 1, "one undo step");
    assert_eq!(r["ids"], json!(["E1", "E2", "E3"]), "{r:#}");
    assert_eq!(r["moved"], json!(["N2"]), "{r:#}");
    let pair = r["pair_mm"].as_f64().unwrap();
    // Two hubbed flanges (60 + 120 each) and the gasket gap.
    assert!((pair - 363.0).abs() < 1e-6, "{pair}");
    let after = s.execute("vessel.inspect", &json!({})).unwrap();
    assert_eq!(after["extent"], before["extent"], "the overall length is kept");
    let z = |v: &Value, id: &str| v["nozzles"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["origin"].clone();
    assert_eq!(z(&after, "N1"), z(&before, "N1"));
    assert_eq!(z(&after, "N2"), z(&before, "N2"));
    let r = {
        let t = std::time::Instant::now();
        let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{e}"));
        eprintln!("regenerate {:?}; warnings: {:#}", t.elapsed(), r["warnings"]);
        r
    };
    let b = bodies(&mut s);
    let ring = PI * (627.5f64.det_powi(2) - 500.0f64.det_powi(2)) * 60.0 - 28.0 * PI * 16.5 * 16.5 * 60.0;
    // The hub tapers from the shell's outside (508) at the weld end to 530 at the ring.
    let hub = frustum(508.0, 530.0, 120.0) - PI * 500.0 * 500.0 * 120.0;
    close("lower flange", vol(&b, "Vessel E1"), ring + hub, 2e-3);
    close("upper flange", vol(&b, "Vessel E2"), ring + hub, 2e-3);
    close("gasket", vol(&b, "Vessel E1 gasket"), PI / 4.0 * (1134.0f64.det_powi(2) - 1000.0f64.det_powi(2)) * 3.0, 1e-3);
    close("lower piece", vol(&b, "Vessel S1"), PI * (508.0f64.det_powi(2) - 250_000.0) * (1000.0 - pair / 2.0), 2e-2);
    close("upper piece", vol(&b, "Vessel E3"), PI * (508.0f64.det_powi(2) - 250_000.0) * (1000.0 - pair / 2.0), 2e-2);
    assert!(details_built(&r) >= 3);
    for n in r["nozzles"].as_array().unwrap() {
        assert_eq!(n["built"], "joined", "{n:#}");
    }
}

#[test]
fn d1_1_plate_layout_ring_and_longitudinal_seams() {
    let at = |mm: f64| json!({"ref": "host_from", "mm": mm});
    let nozzle = |id: &str, angle: f64, z: f64| {
        json!({"id": id, "kind": "nozzle", "host": "E1", "axial": at(z), "angle_deg": angle, "frame": {"type": "radial"}, "nps": "2",
            "schedule": "80", "projection": {"from": "od", "mm": 150}})
    };
    // Three rings 1000 wide, two plates each; seams at 0/180, then 90/270, then 180/0.
    let doc = json!({"schema": "triya.vessel/0.1", "id": "D11",
        "elements": [{"id": "E1", "kind": "cylinder", "diameter_mm": 1000, "length_mm": 3000, "thickness_mm": 10,
            "plates": {"plate_width_mm": 1000, "long_seams": 2}}],
        "attachments": [nozzle("N1", 90.0, 1500.0), nozzle("N2", 45.0, 1500.0), nozzle("N3", 45.0, 980.0)]});
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let c = s.execute("vessel.check", &json!({})).unwrap();
    let rings = c["plate_rings"].as_array().unwrap();
    assert_eq!(rings.len(), 3, "{c:#}");
    assert_eq!(rings[1]["long_seams_deg"], json!([90.0, 270.0]), "{c:#}");
    assert_eq!(rings[2]["long_seams_deg"], json!([180.0, 0.0]), "{c:#}");
    let seams: Vec<f64> = c["seams"].as_array().unwrap().iter().map(|x| x["z_mm"].as_f64().unwrap()).collect();
    assert_eq!(seams, [1000.0, 2000.0], "{c:#}");
    let near: Vec<(String, Option<f64>)> =
        c["seam_near"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap().to_string(), x["azimuth_deg"].as_f64())).collect();
    // N1 sits on ring 2's 90° seam, N3 20 mm from the ring seam at 1000; N2 is clear of both.
    assert!(near.contains(&("N1".into(), Some(90.0))), "{near:?}");
    assert!(near.contains(&("N3".into(), None)), "{near:?}");
    assert!(!near.iter().any(|(id, _)| id == "N2"), "{near:?}");
    assert_eq!(c["ok"], false);
    // The BOM's plate list: 3 rings × 2 plates, 1000 wide, half the mean circumference long.
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    let plates = bom["plates"].as_array().unwrap();
    assert_eq!(plates.len(), 3, "{bom:#}");
    let half = (PI * 1010.0 / 2.0 * 100.0).round() / 100.0;
    assert_eq!(plates[0]["length_mm"].as_f64().unwrap(), half, "{:#}", plates[0]);
    assert_eq!(plates[0]["width_mm"].as_f64().unwrap(), 1000.0);
}
