// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Plan-2 D1 acceptance: every new component builds and measures as its closed form.
//! - D1.2: an ellipsoidal head of any ratio, a conical head, an eccentric cone (the stack after it
//!   on the shifted axis), a bolted flat cover drilled like its body flange;
//! - D1.3: a body flange's gasket and studs with nuts;
//! - D1.6: a conventional jacket and a hollow half-pipe limpet coil.
#![allow(clippy::print_stderr)] // measurements go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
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
    let ca = len / rl.hypot(len);
    close("conical head", vol(&b, "Vessel K0"), revolved(&[[rl + t / ca, 0.0], [rl, 0.0], [0.0, len], [t / ca, len]]), 1e-3);
    close("cylinder", vol(&b, "Vessel S1"), PI * (510.0f64.powi(2) - 500.0f64.powi(2)) * 800.0, 1e-3);
    // The eccentric cone: an oblique frustum shell (Cavalieri: a right one's volume).
    close("eccentric cone", vol(&b, "Vessel K1"), frustum(510.0, 310.0, 500.0) - frustum(500.0, 300.0, 500.0), 2e-3);
    close("offset cylinder", vol(&b, "Vessel S2"), PI * (310.0f64.powi(2) - 300.0f64.powi(2)) * 400.0, 1e-3);
    // Ratio 3 on 600 ID: dish 100 deep; outside semi-axes 310 and 110; straight flange 40.
    let (rr, h, sf) = (300.0_f64, 100.0_f64, 40.0_f64);
    let dish = 2.0 / 3.0 * PI * ((rr + t).powi(2) * (h + t) - rr * rr * h);
    close("ellipsoidal 3:1 head", vol(&b, "Vessel H2"), dish + PI * ((rr + t).powi(2) - rr * rr) * sf, 1e-3);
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
    close("gasket", vol(&b, "Vessel F1 gasket"), PI / 4.0 * (1134.0f64.powi(2) - 1000.0f64.powi(2)) * 3.0, 1e-3);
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
    let centroid = 812.0 + 4.0 * (ro.powi(3) - ri.powi(3)) / (3.0 * PI * (ro * ro - ri * ri));
    close("hollow half-pipe coil", vol(&b, "Vessel C1 coil"), 2.0 * PI * 6.0 * area * centroid, 2e-3);
    let coil = r["supports"].as_array().unwrap().iter().find(|x| x["id"] == "C1").unwrap();
    assert_eq!(coil["parts"][0]["what"], "limpet coil NPS 2 sch 40 half pipe", "{coil:#}");
}
