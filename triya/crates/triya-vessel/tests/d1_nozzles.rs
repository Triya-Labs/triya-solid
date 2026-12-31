// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 D1.4/D1.5 acceptance: every new nozzle type and detail on one vessel. Each nozzle joins
//! its host by the volume it should add (`nozzle::expected_change`, checked by the build), each
//! flange and detail body measures as its closed form, the elbow turns the right way, and the
//! BOM carries a line for each.
#![allow(clippy::print_stderr)] // measurements go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::collections::BTreeMap;

fn at(mm: f64) -> Value {
    json!({"ref": "datum", "mm": mm})
}

fn radial(id: &str, angle: f64, z: f64, nps: &str, extra: Value) -> Value {
    let mut v = json!({"id": id, "kind": "nozzle", "host": "S1", "axial": at(z), "angle_deg": angle, "frame": {"type": "radial"}, "nps": nps,
        "projection": {"from": "od", "mm": 250}});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn flange(class: u32, kind: &str, facing: &str) -> Value {
    json!({"standard": "B16.5", "class": class, "type": kind, "facing": facing})
}

fn vessel() -> Value {
    json!({"schema": "triya.vessel/0.1", "id": "D14",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1600, "thickness_mm": 12, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 12, "straight_flange_mm": 40}],
        "attachments": [
            radial("N1", 0.0, 600.0, "4", json!({"schedule": "80", "flange": flange(300, "lwn", "rf")})),
            radial("N2", 90.0, 600.0, "4", json!({"schedule": "160", "neck_type": "heavy_barrel", "neck_od_mm": 160, "bore_mm": 90,
                "flange": flange(600, "wn", "rtj"), "gasket": {"kind": "ring_joint"}, "bolting": {}})),
            radial("N3", 180.0, 600.0, "1", json!({"attach": "set_on", "fitting": {"type": "coupling", "class": 3000}, "projection": {"from": "od", "mm": 42}})),
            radial("N4", 270.0, 600.0, "2", json!({"fitting": {"type": "outlet", "weight": "STD"}, "projection": {"from": "od", "mm": 38.1}})),
            radial("N5", 45.0, 1500.0, "6", json!({"schedule": "40", "pad": {"width_mm": 100, "thickness_mm": 12},
                "extra_pads": [{"width_mm": 50, "thickness_mm": 10}], "flange": flange(150, "so", "rf")})),
            radial("N6", 135.0, 1500.0, "3", json!({"schedule": "40", "flange": flange(150, "lj", "ff"), "gasket": {"kind": "flat"}, "bolting": {}})),
            radial("N7", 225.0, 2000.0, "20", json!({"schedule": "STD", "flange": flange(150, "wn", "rf"), "manway": {"davit": true}, "bolting": {},
                "projection": {"from": "od", "mm": 300}})),
            radial("N8", 315.0, 2000.0, "8", json!({"schedule": "40", "flange": flange(150, "wn", "rf"), "manway": {"kind": "handhole", "hinge": true}})),
            radial("N9", 0.0, 2400.0, "3", json!({"schedule": "40", "flange": flange(150, "wn", "rf"),
                "internal": {"length_mm": 400, "elbow": {"turn": "down", "leg_mm": 600}, "perforations": {"count": 10, "dia_mm": 10}, "capped": true}})),
            {"id": "N10", "kind": "nozzle", "host": "H0", "axial": at(0.0), "frame": {"type": "parallel_to_axis", "radius_mm": 0}, "nps": "4", "schedule": "40",
             "projection": {"from": "od", "mm": 300}, "flange": flange(150, "wn", "rf"), "vortex_breaker": {}}]})
}

fn coms(s: &mut Session) -> BTreeMap<String, [f64; 3]> {
    let m = s.execute("inspect.measure", &json!({})).unwrap();
    let mut out = BTreeMap::new();
    for b in m["bodies"].as_array().unwrap() {
        let c = &b["center_of_mass"];
        out.insert(b["name"].as_str().unwrap().to_string(), [0, 1, 2].map(|i| c[i].as_f64().unwrap_or(f64::NAN)));
    }
    out
}

#[test]
fn d1_4_d1_5_every_nozzle_type_and_detail_builds() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": vessel()})).unwrap();
    let t = std::time::Instant::now();
    let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("regenerate {:?}\nwarnings: {:#}", t.elapsed(), r["warnings"]);
    for n in r["nozzles"].as_array().unwrap() {
        eprintln!("{} {} expected {} measured {} flange {}", n["id"], n["built"], n["expected_mm3"], n["measured_mm3"], n["flange"]);
        assert_eq!(n["built"], "joined", "{n:#}");
        if n.get("flange").is_some() {
            assert_eq!(n["flange"], "built", "{n:#}");
        }
    }
    let mut parts = 0;
    for sp in r["supports"].as_array().unwrap() {
        assert_eq!(sp["built"], "built", "{sp:#}");
        for p in sp["parts"].as_array().unwrap() {
            let (e, m) = (p["expected_mm3"].as_f64().unwrap(), p["measured_mm3"].as_f64().unwrap_or(f64::NAN));
            eprintln!("{}: measured {m:.0} expected {e:.0} ({:+.4} %)", p["name"], (m - e) / e * 100.0);
            assert!(((m - e) / e).abs() < 5e-3, "{p:#}");
            parts += 1;
        }
    }
    assert!(sp_has(&r, "N7#detail", &["Vessel N7 cover", "Vessel N7 davit post", "Vessel N7 gasket", "Vessel N7 stud"]));
    assert!(sp_has(&r, "N8#detail", &["Vessel N8 cover", "Vessel N8 hinge pin", "Vessel N8 hinge lug 1"]));
    assert!(sp_has(&r, "N9#detail", &["Vessel N9 internal pipe", "Vessel N9 elbow", "Vessel N9 leg", "Vessel N9 cap"]));
    assert!(sp_has(&r, "N10#detail", &["Vessel N10 vortex plate 1", "Vessel N10 vortex plate 2a"]));
    assert!(sp_has(&r, "N2#detail", &["Vessel N2 gasket", "Vessel N2 stud", "Vessel N2 nut"]));
    assert!(parts >= 20, "{parts}");
    // The elbow carries the pipe on inward (−Y from the inside surface at 800) and turns down.
    let c = coms(&mut s);
    let elbow = c["Vessel N9 elbow"];
    let leg = c["Vessel N9 leg"];
    assert!(elbow[1] < 800.0 - 400.0 && elbow[2] < 2400.0, "elbow centre {elbow:?}");
    assert!(leg[2] < 2400.0 - 100.0 && (leg[1] - elbow[1]).abs() < 100.0, "leg centre {leg:?}");
    // The BOM: a line for each detail, studs counted.
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    let items = bom["items"].as_array().unwrap();
    let find = |what: &str| items.iter().find(|i| i["description"].as_str().unwrap_or("").contains(what)).cloned();
    for what in ["davit post", "90° elbow", "vortex breaker", "hinge pin", "manway cover", "handhole cover", "octagonal ring", "stud bolt"] {
        assert!(find(what).is_some(), "no BOM line for {what}: {:#}", bom["items"]);
    }
    // Flanges (an integral ring, an RTJ groove, a lap-joint flange behind its lap) against their
    // table rows.
    for i in items.iter().filter(|i| i["description"].as_str().unwrap_or("").starts_with("flange ")) {
        let d = i["delta_pct"].as_f64().unwrap();
        eprintln!("{} {}: {} kg, handbook {} kg ({d:+.2} %)", i["id"], i["description"], i["weight_kg"], i["handbook_kg"]);
        assert!(d.abs() < 0.2, "{i:#}");
    }
    let studs = items.iter().filter(|i| i["id"] == "N2" && i["description"].as_str().unwrap_or("").starts_with("stud bolt")).count();
    assert_eq!(studs, 1);
    assert!(bom["warnings"].as_array().unwrap().is_empty(), "{:#}", bom["warnings"]);
}

/// Rolled necks, the hub neck, studding outlets, threaded, metric and custom flanges, on a shell
/// and a head: each joins by its reference volume, each flange weighs as its row, and each part
/// has its own material in the parts list and the take-off.
fn parts_vessel() -> Value {
    let en = |class: u32, kind: &str| json!({"standard": "EN1092-1", "class": class, "type": kind, "facing": "rf"});
    let mut on_lines = flange(150, "studding", "rf");
    on_lines["holes"] = json!({"at": "on_centreline"});
    json!({"schema": "triya.vessel/0.1", "id": "PT",
        "elements": [
            {"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 12, "straight_flange_mm": 40}],
        "attachments": [
            radial("N1", 0.0, 700.0, "24", json!({"neck_type": "rolled", "neck_od_mm": 610, "neck_thk_mm": 12, "flange": en(10, "wn"),
                "pad": {"width_mm": 100, "thickness_mm": 12, "halves": true},
                "materials": {"neck": "SA-516 70", "flange": "SA-105", "pad": "SA-36", "cover": "SA-240 304"}, "manway": {"davit": true}, "bolting": {}})),
            radial("N2", 90.0, 700.0, "6", json!({"schedule": "40", "neck_type": "hub", "hub": {"thk_mm": 30, "height_mm": 40}, "flange": flange(300, "wn", "rf")})),
            radial("N3", 180.0, 700.0, "4", json!({"schedule": "80", "flange": on_lines, "blind_cover": true,
                "projection": {"from": "od", "mm": 60}})),
            radial("N4", 270.0, 700.0, "2", json!({"schedule": "80", "flange": flange(150, "th", "rf")})),
            radial("N5", 60.0, 1900.0, "4", json!({"schedule": "40", "flange": en(16, "so"), "bolting": {}})),
            radial("N6", 180.0, 1900.0, "10", json!({"neck_type": "rolled", "bore_mm": 250, "neck_thk_mm": 10, "flange": {"standard": "custom", "type": "so", "facing": "rf",
                "dims": {"od_mm": 420, "bolt_circle_mm": 365, "bolt_count": 12, "bolt_hole_mm": 26, "thickness_mm": 30, "rf_d_mm": 320, "rf_h_mm": 3}}})),
            {"id": "N7", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 0, "frame": {"type": "head_radial_at_r", "radius_mm": 400},
             "nps": "3", "schedule": "80", "neck_type": "hub", "hub": {"thk_mm": 20, "height_mm": 30, "bevel_deg": 45}, "flange": null, "weld_prep": {},
             "projection": {"from": "od", "mm": 200}},
            {"id": "N8", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 180, "frame": {"type": "head_radial_at_r", "radius_mm": 300},
             "nps": "2", "schedule": "80", "attach": "set_on", "flange": en(40, "studding"), "projection": {"from": "od", "mm": 60}}]})
}

fn check_built(s: &mut Session, r: &Value, built: &str) -> Value {
    eprintln!("warnings: {:#}", r["warnings"]);
    for n in r["nozzles"].as_array().unwrap() {
        eprintln!("{} {} expected {} measured {} flange {}", n["id"], n["built"], n["expected_mm3"], n["measured_mm3"], n["flange"]);
        assert_eq!(n["built"], built, "{n:#}");
        assert!(n["flange"].is_null() || n["flange"] == "built", "{n:#}");
    }
    for p in r["supports"].as_array().unwrap().iter().flat_map(|sp| sp["parts"].as_array().unwrap()) {
        let (e, m) = (p["expected_mm3"].as_f64().unwrap(), p["measured_mm3"].as_f64().unwrap_or(f64::NAN));
        assert!(((m - e) / e).abs() < 5e-3, "{p:#}");
    }
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    for i in bom["items"].as_array().unwrap().iter().filter(|i| i["delta_pct"].is_number() && i["id"].as_str().is_some_and(|x| x.starts_with('N'))) {
        eprintln!("{} {} [{}]: {} kg ({} %)", i["id"], i["description"], i["material"], i["weight_kg"], i["delta_pct"]);
        assert!(i["delta_pct"].as_f64().unwrap().abs() < 1.0, "{i:#}");
    }
    bom
}

#[test]
fn rolled_hub_studding_threaded_metric_and_custom_nozzles_build() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": parts_vessel()})).unwrap();
    let r = s.execute("vessel.regenerate", &json!({"join_nozzles": true})).unwrap_or_else(|e| panic!("{e}"));
    let bom = check_built(&mut s, &r, "joined");
    let line = |id: &str, what: &str| {
        let hit = bom["items"].as_array().unwrap().iter().find(|i| i["id"] == id && i["description"].as_str().unwrap_or("").contains(what));
        hit.unwrap_or_else(|| panic!("no `{what}` line for {id}: {:#}", bom["items"])).clone()
    };
    assert_eq!(line("N1", "neck")["material"], "SA-516 70");
    assert_eq!(line("N1", "flange wn")["material"], "SA-105");
    let pad = line("N1", "pad");
    assert_eq!((&pad["material"], &pad["qty"]), (&json!("SA-36"), &json!(2)));
    // On the round shell the pad is a little more than its flat ring.
    let flat = std::f64::consts::PI / 4.0 * (810.0 * 810.0 - 610.0 * 610.0) * 12.0 * 7.85e-6;
    let kg = pad["weight_kg"].as_f64().unwrap();
    assert!(kg > flat && kg < 1.08 * flat, "{kg} kg, flat {flat:.2}");
    assert_eq!(line("N1", "manway cover")["material"], "SA-240 304");
    let takeoff = s.execute("vessel.mto", &json!({})).unwrap();
    let lines: Vec<&Value> = takeoff["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap()).collect();
    for m in ["SA-516 70", "SA-105", "SA-36", "SA-240 304"] {
        assert!(lines.iter().any(|l| l["material"] == m), "{m}: {:#}", takeoff["groups"]);
    }
    for what in ["DN 600 PN 10 WN RF EN 1092-1", "DN 100 PN 16 SO RF EN 1092-1", "NPS 4 Cl 150 STUDDING OUTLET", "OD 420 x 30"] {
        let there = lines.iter().any(|l| l["description"].as_str().unwrap_or("").contains(what));
        assert!(there, "{what}: {:#}", takeoff["groups"]);
    }

    // The same nozzles as separate bodies (the browser's quick build).
    let r = s.execute("vessel.regenerate", &json!({"join_nozzles": false, "full": true})).unwrap_or_else(|e| panic!("{e}"));
    let apart = check_built(&mut s, &r, "separate");
    // The pad is not drawn then, but it weighs what it did.
    let again =
        apart["items"].as_array().unwrap().iter().find(|i| i["id"] == "N1" && i["description"].as_str().unwrap_or("").contains("pad")).unwrap();
    assert_eq!(again["weight_kg"], pad["weight_kg"], "{again:#}");
}

/// Nozzles that turn outside the vessel (one through the skirt), nozzles on nozzles and elliptical
/// manways, on a vessel that stands on a skirt.
fn shapes_vessel() -> Value {
    let wn = flange(150, "wn", "rf");
    json!({"schema": "triya.vessel/0.1", "id": "T5", "global": {"datum": "bottom_tl"},
        "elements": [
            {"id": "K1", "kind": "skirt", "height_mm": 2000, "thickness_mm": 12},
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1600, "thickness_mm": 12, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 12, "straight_flange_mm": 40}],
        "attachments": [
            {"id": "N1", "kind": "nozzle", "host": "H0", "axial": {"ref": "host_from", "mm": 0}, "frame": {"type": "parallel_to_axis", "radius_mm": 0},
             "nps": "6", "schedule": "40", "projection": {"from": "od", "mm": 450}, "flange": wn,
             "outside_elbow": {"turn": "azimuth", "azimuth_deg": 90, "run_mm": 1100}},
            {"id": "SO1", "kind": "skirt_opening", "host": "K1", "axial": {"ref": "host_from", "mm": 900}, "purpose": "pipe_sleeve",
             "diameter_mm": 220, "nozzle": "N1"},
            {"id": "N1A", "kind": "nozzle", "host": "N1", "axial": {"ref": "host_from", "mm": 250}, "angle_deg": 180, "frame": {"type": "radial"},
             "nps": "2", "schedule": "80", "projection": {"from": "od", "mm": 120}, "flange": wn},
            radial("N2", 180.0, 900.0, "8", json!({"schedule": "40", "flange": null, "weld_prep": {}, "pad": {"width_mm": 80, "thickness_mm": 12},
                "projection": {"from": "od", "mm": 550}, "outside_elbow": {"turn": "down", "run_mm": 600}})),
            radial("N3", 270.0, 900.0, "4", json!({"schedule": "80", "flange": wn, "projection": {"from": "od", "mm": 300},
                "outside_elbow": {"turn": "up", "angle_deg": 45, "short_radius": true, "run_mm": 300}})),
            radial("N4", 0.0, 900.0, "24", json!({"schedule": "STD", "flange": wn, "projection": {"from": "od", "mm": 450}, "manway": {}})),
            {"id": "N4A", "kind": "nozzle", "host": "N4", "axial": {"ref": "host_from", "mm": 150}, "angle_deg": 0, "frame": {"type": "radial"},
             "nps": "2", "schedule": "80", "projection": {"from": "od", "mm": 200}, "flange": null, "weld_prep": {}},
            radial("M1", 90.0, 2200.0, "16", json!({"neck_type": "rolled", "neck_thk_mm": 12, "oval": {"long_mm": 406, "short_mm": 305}, "manway": {},
                "projection": {"from": "od", "mm": 150}, "inside_projection_mm": 60, "pad": {"width_mm": 80, "thickness_mm": 12}})),
            radial("M2", 270.0, 2200.0, "16", json!({"neck_type": "rolled", "neck_thk_mm": 12, "attach": "set_on",
                "oval": {"long_mm": 500, "short_mm": 300, "long_axis": "along"}, "projection": {"from": "od", "mm": 200}})),
            {"id": "M3", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 45,
             "frame": {"type": "parallel_to_axis", "radius_mm": 300}, "nps": "16", "neck_type": "rolled", "neck_thk_mm": 12,
             "oval": {"long_mm": 406, "short_mm": 305}, "projection": {"from": "od", "mm": 200}}]})
}

#[test]
fn elbows_nozzles_on_nozzles_and_elliptical_manways_build() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": shapes_vessel()})).unwrap();
    let r = s.execute("vessel.regenerate", &json!({"join_nozzles": true})).unwrap_or_else(|e| panic!("{e}"));
    let bom = check_built(&mut s, &r, "joined");
    assert!(sp_has(&r, "M1#detail", &["Vessel M1 cover", "Vessel M1 gasket", "Vessel M1 yoke", "Vessel M1 cover stud"]));
    // The outlet turns east and leaves the skirt 450 under the head's outside.
    let c = coms(&mut s);
    let (elbow, run, face) = (c["Vessel N1 elbow outside"], c["Vessel N1 run"], c["Vessel N1 flange"]);
    let corner = -(40.0 + 400.0 + 12.0 + 450.0);
    assert!((run[2] - corner).abs() < 1.0 && run[1].abs() < 1.0 && face[0] > 1000.0 && face[0] < 1100.0, "run {run:?} flange {face:?}");
    assert!(elbow[0] > 0.0 && elbow[2] > corner, "elbow {elbow:?}");
    // Its opening is where it leaves.
    let sleeve = c["Vessel SO1 sleeve 1"];
    assert!((sleeve[2] - corner).abs() < 1.0 && sleeve[0] > 700.0 && sleeve[1].abs() < 1.0, "sleeve {sleeve:?}");
    // The weld end points down; the vent stands on the manway's neck.
    assert!(c["Vessel N2 run"][2] < 900.0 - 300.0);
    let lines = bom["items"].as_array().unwrap();
    let line = |id: &str, what: &str| {
        let hit = lines.iter().find(|i| i["id"] == id && i["description"].as_str().unwrap_or("").contains(what));
        hit.unwrap_or_else(|| panic!("no `{what}` line for {id}: {:#}", bom["items"])).clone()
    };
    for (id, what) in
        [("N1", "90° elbow"), ("N1", "run OD"), ("N3", "short radius"), ("M1", "elliptical"), ("M1", "yoke"), ("N1A", "flange wn"), ("N4A", "neck")]
    {
        line(id, what);
    }

    // Moving a nozzle takes what is on it along, and rebuilds it alone.
    s.execute("vessel.set", &json!({"patch": [{"op": "replace", "path": "/attachments/5/projection/mm", "value": 500}]})).unwrap();
    let r = s.execute("vessel.regenerate", &json!({"join_nozzles": true})).unwrap();
    check_built(&mut s, &r, "joined");

    // As separate bodies (the browser's quick build).
    let r = s.execute("vessel.regenerate", &json!({"join_nozzles": false, "full": true})).unwrap_or_else(|e| panic!("{e}"));
    check_built(&mut s, &r, "separate");

    // Deleting a nozzle deletes what is on it.
    s.execute("vessel.set", &json!({"remove": ["N1", "N4"]})).unwrap();
    let left = s.execute("vessel.inspect", &json!({})).unwrap()["doc"]["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(left, ["N2", "N3", "M1", "M2", "M3"]);
}

/// What cannot be built is refused with its reason, before any geometry.
#[test]
fn nozzle_parts_that_do_not_fit_are_refused() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let wn = flange(150, "wn", "rf");
    for (extra, why) in [
        (json!({"neck_type": "rolled", "neck_thk_mm": 10}), "neck_od_mm"),
        (json!({"neck_type": "rolled", "neck_thk_mm": 10, "neck_od_mm": 200, "bore_mm": 180}), "either"),
        (json!({"neck_type": "rolled", "neck_thk_mm": 100, "neck_od_mm": 200}), "no bore"),
        (json!({"neck_type": "hub"}), "needs `hub`"),
        (json!({"hub": {"thk_mm": 20, "height_mm": 30}}), "neck_type: hub"),
        (json!({"neck_type": "hub", "hub": {"thk_mm": 5, "height_mm": 30}, "schedule": "40"}), "thicker"),
        (json!({"neck_type": "hub", "hub": {"thk_mm": 30, "height_mm": 240}, "schedule": "40"}), "lengthen"),
        (json!({"schedule": "40", "flange": {"standard": "custom", "type": "so", "facing": "ff"}}), "dims"),
        (
            json!({"schedule": "40", "flange": {"standard": "B16.5", "class": 150, "type": "so", "facing": "ff", "dims": {"od_mm": 1, "bolt_circle_mm": 1, "bolt_count": 1, "bolt_hole_mm": 1, "thickness_mm": 1}}}),
            "custom",
        ),
        (json!({"schedule": "40", "flange": {"standard": "EN1092-1", "class": 150, "type": "wn", "facing": "rf"}}), "PN150"),
        (json!({"neck_type": "rolled", "neck_od_mm": 300, "neck_thk_mm": 10, "flange": wn}), "does not fit"),
        (json!({"schedule": "40", "outside_elbow": {"turn": "down", "run_mm": 400}, "projection": {"from": "od", "mm": 100}}), "at least"),
        (json!({"schedule": "40", "outside_elbow": {"turn": "down", "run_mm": 100}, "projection": {"from": "od", "mm": 400}}), "run"),
        (json!({"schedule": "40", "outside_elbow": {"turn": "azimuth", "run_mm": 400}, "projection": {"from": "od", "mm": 400}}), "along the nozzle"),
        (json!({"neck_type": "lwn", "schedule": "40", "flange": wn, "outside_elbow": {"run_mm": 400}}), "pipe neck"),
        (json!({"neck_type": "rolled", "neck_thk_mm": 10, "oval": {"long_mm": 300, "short_mm": 400}}), "less than"),
        (json!({"neck_type": "rolled", "neck_thk_mm": 10, "oval": {"long_mm": 400, "short_mm": 300}, "flange": wn}), "no flange"),
        (json!({"schedule": "40", "host": "N1"}), "sits on"),
    ] {
        let doc = json!({"schema": "triya.vessel/0.1", "id": "R", "elements": [{"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 1500, "thickness_mm": 12}],
            "attachments": [radial("N1", 0.0, 700.0, "4", extra.clone())]});
        let mut s = Session::default();
        let new = s.execute("vessel.new", &json!({"doc": doc}));
        let said = match new.and_then(|_| s.execute("vessel.regenerate", &json!({}))) {
            Ok(r) => format!("{} {}", r["warnings"], r["nozzles"]),
            Err(e) => e.to_string(),
        };
        assert!(said.contains(why), "{extra}: wanted `{why}` in: {said}");
    }
}

fn sp_has(r: &Value, id: &str, names: &[&str]) -> bool {
    let Some(sp) = r["supports"].as_array().unwrap().iter().find(|x| x["id"] == id) else { return false };
    names.iter().all(|n| sp["parts"].as_array().unwrap().iter().any(|p| p["name"] == *n))
}

/// Plan-2 D1 exit: vessel A rebuilt with every new nozzle type and detail beside its own six
/// nozzles, a plate layout on its bottom shell and a girth flange pair in its upper shell.
#[test]
fn d1_exit_vessel_a_with_every_new_nozzle_type() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut doc: Value = serde_json::from_str(include_str!("reference/vessel-a.json")).unwrap();
    let on = |id: &str, host: &str, z: f64, angle: f64, nps: &str, extra: Value| {
        let mut v = json!({"id": id, "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": z}, "angle_deg": angle,
            "frame": {"type": "radial"}, "nps": nps, "projection": {"from": "od", "mm": 250}});
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let added = [
        on("N11", "E3", 400.0, 0.0, "3", json!({"schedule": "80", "flange": flange(300, "lwn", "rf")})),
        on(
            "N12",
            "E3",
            400.0,
            180.0,
            "4",
            json!({"schedule": "160", "neck_type": "heavy_barrel", "neck_od_mm": 160, "bore_mm": 90,
            "flange": flange(600, "wn", "rtj"), "gasket": {"kind": "ring_joint"}, "bolting": {}}),
        ),
        on(
            "N13",
            "E3",
            2000.0,
            0.0,
            "1",
            json!({"attach": "set_on", "fitting": {"type": "coupling", "class": 3000}, "projection": {"from": "od", "mm": 42}}),
        ),
        on("N14", "E3", 2000.0, 180.0, "2", json!({"fitting": {"type": "outlet", "weight": "STD"}, "projection": {"from": "od", "mm": 38.1}})),
        on(
            "N15",
            "E5",
            500.0,
            0.0,
            "6",
            json!({"schedule": "40", "pad": {"width_mm": 100, "thickness_mm": 14},
            "extra_pads": [{"width_mm": 50, "thickness_mm": 10}], "flange": flange(150, "so", "rf")}),
        ),
        on("N16", "E5", 500.0, 180.0, "3", json!({"schedule": "40", "flange": flange(150, "lj", "ff"), "gasket": {"kind": "flat"}, "bolting": {}})),
        on(
            "N17",
            "E5",
            1500.0,
            0.0,
            "8",
            json!({"schedule": "40", "flange": flange(150, "wn", "rf"), "manway": {"kind": "handhole", "hinge": true}}),
        ),
        on(
            "N18",
            "E5",
            1500.0,
            180.0,
            "3",
            json!({"schedule": "40", "flange": flange(150, "wn", "rf"),
            "internal": {"length_mm": 600, "elbow": {"turn": "down", "leg_mm": 500}, "perforations": {"count": 12, "dia_mm": 10}, "capped": true}}),
        ),
        json!({"id": "N19", "kind": "nozzle", "host": "E1", "axial": {"ref": "host_from", "mm": 0}, "frame": {"type": "parallel_to_axis", "radius_mm": 0},
            "nps": "4", "schedule": "40", "projection": {"from": "od", "mm": 300}, "flange": flange(150, "wn", "rf"), "vortex_breaker": {}}),
    ];
    doc["attachments"].as_array_mut().unwrap().extend(added);
    doc["elements"][2]["plates"] = json!({"plate_width_mm": 1500, "long_seams": 2, "first_seam_deg": 45});
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    // A girth flange pair 1000 up the upper shell (E3 2500 long; the ring R1 sits at 1250).
    let pair = json!({"explicit": {"od_mm": 1860, "bolt_circle_mm": 1770, "bolt_count": 40, "bolt_hole_mm": 33, "thickness_mm": 70,
        "hub_od_mm": 1680, "hub_len_mm": 100}, "gasket_gap_mm": 3, "gasket": {"kind": "flat"}, "bolting": {}});
    let r = s.execute("vessel.flange_pair.insert", &json!({"host": "E3", "at_mm": 1000, "flange": pair})).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("flange pair: {} mm, moved {}", r["pair_mm"], r["moved"]);
    let check = s.execute("vessel.check", &json!({})).unwrap();
    eprintln!("check: clashes {} seam_near {}", check["clashes"], check["seam_near"]);
    assert!(check["clashes"].as_array().unwrap().is_empty(), "{:#}", check["clashes"]);
    assert_eq!(check["plate_rings"].as_array().unwrap().len(), 2, "{:#}", check["plate_rings"]);
    let t = std::time::Instant::now();
    let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("regenerate {:?}\nwarnings: {:#}", t.elapsed(), r["warnings"]);
    for n in r["nozzles"].as_array().unwrap() {
        eprintln!("{} {} expected {} measured {}", n["id"], n["built"], n["expected_mm3"], n["measured_mm3"]);
        assert_eq!(n["built"], "joined", "{n:#}");
    }
    let mut parts = 0;
    for sp in r["supports"].as_array().unwrap() {
        assert_eq!(sp["built"], "built", "{sp:#}");
        for p in sp["parts"].as_array().unwrap() {
            let (e, m) = (p["expected_mm3"].as_f64().unwrap(), p["measured_mm3"].as_f64().unwrap_or(f64::NAN));
            assert!(((m - e) / e).abs() < 5e-3, "{p:#}");
            parts += 1;
        }
    }
    for id in ["N12#detail", "N16#detail", "N17#detail", "N18#detail", "N19#detail", "M1#detail"] {
        assert!(r["supports"].as_array().unwrap().iter().any(|x| x["id"] == id), "no {id}");
    }
    assert!(parts >= 30, "{parts}");
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    assert!(bom["warnings"].as_array().unwrap().is_empty(), "{:#}", bom["warnings"]);
    assert_eq!(bom["plates"].as_array().unwrap().len(), 2);
    let (mut w, mut h) = (0.0, 0.0);
    for it in bom["items"].as_array().unwrap() {
        if let (Some(x), Some(y)) = (it["weight_kg"].as_f64(), it["handbook_kg"].as_f64()) {
            w += x;
            h += y;
        }
    }
    eprintln!("vessel A (D1): {w:.1} kg, handbook {h:.1} kg");
    assert!((w / h - 1.0).abs() < 0.02, "{w} vs {h}");
}

/// A blind cover on any flange, a bevelled weld end (thin and over 22 mm), pads in halves with
/// tell-tale holes on the shell, a head and under another pad, and turned bolt holes: each joins by
/// its reference volume, and every part measures as its closed form.
#[test]
fn covers_bevels_and_split_pads_build() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let split = |w: f64| json!({"width_mm": w, "thickness_mm": 12, "halves": true, "tell_tale_mm": 11});
    let on_head = |id: &str, host: &str, frame: Value, extra: Value| {
        let mut v = radial(id, 60.0, 0.0, "4", extra);
        v["host"] = json!(host);
        v["frame"] = frame;
        v["schedule"] = json!("80");
        v
    };
    let mut doc = vessel();
    doc["attachments"] = json!([
        radial(
            "N1",
            0.0,
            600.0,
            "4",
            json!({"schedule": "40", "blind_cover": true,
            "flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf", "holes": {"at": "on_centreline"}}})
        ),
        radial(
            "N2",
            90.0,
            600.0,
            "4",
            json!({"schedule": "160", "blind_cover": true,
            "flange": {"standard": "B16.5", "class": 600, "type": "wn", "facing": "rtj", "holes": {"at": "turned", "deg": 10}}})
        ),
        radial("N3", 180.0, 600.0, "6", json!({"schedule": "40", "weld_prep": {}, "pad": split(100.0)})),
        radial(
            "N4",
            270.0,
            600.0,
            "8",
            json!({"neck_thk_mm": 30, "weld_prep": {}, "pad": {"width_mm": 120, "thickness_mm": 12, "tell_tale_mm": 11},
            "extra_pads": [split(60.0)]})
        ),
        radial(
            "N5",
            45.0,
            1600.0,
            "3",
            json!({"schedule": "80", "frame": {"type": "tilted", "tilt_deg": 30}, "weld_prep": {"angle_deg": 30, "land_mm": 2},
            "pad": split(60.0), "projection": {"from": "od", "mm": 300}})
        ),
        on_head(
            "N6",
            "H1",
            json!({"type": "parallel_to_axis", "radius_mm": 350}),
            json!({"weld_prep": {}, "pad": split(60.0), "projection": {"from": "od", "mm": 300}})
        ),
        on_head("N7", "H0", json!({"type": "head_radial_at_r", "radius_mm": 300}), json!({"weld_prep": {}, "pad": split(60.0)})),
    ]);
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let r = s.execute("vessel.regenerate", &json!({})).unwrap_or_else(|e| panic!("{e}"));
    for n in r["nozzles"].as_array().unwrap() {
        let (e, m) = (n["expected_mm3"].as_f64().unwrap(), n["measured_mm3"].as_f64().unwrap_or(f64::NAN));
        eprintln!("{} {} expected {e:.0} measured {m:.0} ({:+.3} %)", n["id"], n["built"], (m - e) / e * 100.0);
        assert_eq!(n["built"], "joined", "{n:#}");
        // The bevel and the cuts are well inside this: a pad's gaps alone are over 1 %.
        assert!(((m - e) / e).abs() < 2e-3, "{n:#}");
    }
    for id in ["N1", "N2"] {
        let names = ["cover", "gasket", "stud", "nut", "nut far"].map(|p| format!("Vessel {id} {p}"));
        assert!(sp_has(&r, &format!("{id}#detail"), &names.each_ref().map(String::as_str)), "{:#}", r["supports"]);
    }
    for sp in r["supports"].as_array().unwrap() {
        for p in sp["parts"].as_array().unwrap() {
            let (e, m) = (p["expected_mm3"].as_f64().unwrap(), p["measured_mm3"].as_f64().unwrap_or(f64::NAN));
            assert!(((m - e) / e).abs() < 5e-3, "{p:#}");
        }
    }
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    for (id, what) in [("N1", "blind cover"), ("N1", "spiral-wound gasket"), ("N2", "octagonal ring"), ("N2", "stud bolt")] {
        let found = bom["items"].as_array().unwrap().iter().any(|i| i["id"] == id && i["description"].as_str().unwrap_or("").contains(what));
        assert!(found, "no {what} for {id}: {:#}", bom["items"]);
    }
    let seen = s.execute("vessel.inspect", &json!({})).unwrap();
    let n = |id: &str| seen["nozzles"].as_array().unwrap().iter().find(|n| n["id"] == id).cloned().unwrap();
    assert_eq!(n("N1")["flange"]["first_hole_deg"], 0.0);
    assert_eq!(n("N2")["flange"]["first_hole_deg"], 32.5);
    assert_eq!(n("N5")["bevel"]["angle_deg"], 30.0);
}
