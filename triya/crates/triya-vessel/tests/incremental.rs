// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 B.4: incremental regeneration. A second regeneration with nothing changed builds
//! nothing; a moved nozzle rebuilds its host (when it was cut into it) and the nozzles on that
//! host, nothing else, and the result matches a full rebuild; a regeneration is one undo step and
//! can be cancelled. The Phase B exit (vessel A, timed) is the ignored test at the end.
#![allow(clippy::print_stderr)] // measurements go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::time::Instant;

fn registered() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
}

/// A 1000 ID shell between two heads: two nozzles on the shell, one on the top head.
fn small() -> Value {
    let on_shell = |id: &str, mm: f64, angle: f64| {
        json!({"id": id, "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": mm}, "angle_deg": angle,
            "frame": {"type": "radial"}, "nps": "2", "schedule": "STD", "projection": {"from": "od", "mm": 150}})
    };
    json!({
        "schema": "triya.vessel/1.0", "id": "T8",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 1500, "thickness_mm": 10},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 10, "straight_flange_mm": 40}
        ],
        "attachments": [
            on_shell("N1", 500.0, 0.0),
            on_shell("N2", 1000.0, 180.0),
            {"id": "N3", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 90,
                "frame": {"type": "parallel_to_axis", "radius_mm": 250}, "nps": "2", "schedule": "STD", "projection": {"from": "od", "mm": 150}}
        ],
    })
}

fn regenerate(s: &mut Session, p: Value) -> (Value, f64) {
    let t = Instant::now();
    let r = s.execute("vessel.regenerate", &p).unwrap_or_else(|e| panic!("vessel.regenerate: {e}"));
    (r, t.elapsed().as_secs_f64())
}

fn list(r: &Value, key: &str) -> Vec<String> {
    let mut v: Vec<String> = r[key].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Every body by name, with its volume.
fn volumes(s: &Session) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = s
        .model
        .state()
        .bodies
        .iter()
        .map(|b| (b.name.clone(), solidcraft_engine::kernel::measure(&b.body).map(|m| m.volume).unwrap_or(f64::NAN)))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// The same bodies with the same volumes as a fresh full regeneration of the stored vessel.
fn same_as_full(s: &mut Session) {
    let doc = s.execute("vessel.inspect", &json!({})).unwrap()["doc"].clone();
    let mut fresh = Session::default();
    fresh.execute("vessel.new", &json!({"doc": doc})).unwrap();
    regenerate(&mut fresh, json!({}));
    let (a, b) = (volumes(s), volumes(&fresh));
    assert_eq!(a.iter().map(|x| &x.0).collect::<Vec<_>>(), b.iter().map(|x| &x.0).collect::<Vec<_>>());
    for ((name, va), (_, vb)) in a.iter().zip(&b) {
        assert!((va - vb).abs() <= 1e-6 * vb.abs().max(1.0), "{name}: {va} vs {vb} (full rebuild)");
    }
}

/// The host the move took with it, when the nozzle was cut into it.
fn joined(r: &Value, id: &str) -> bool {
    r["nozzles"].as_array().is_some_and(|a| a.iter().any(|n| n["id"] == id && n["built"] == "joined"))
}

#[test]
fn moving_a_nozzle_rebuilds_its_host_and_the_nozzles_on_it() {
    registered();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": small()})).unwrap();
    let (r, t_full) = regenerate(&mut s, json!({}));
    assert_eq!(list(&r, "rebuilt"), ["H0", "H1", "N1", "N2", "N3", "S1"]);
    let features = r["features"].clone();

    // Nothing changed: nothing is built, and the design is untouched.
    let before = s.doc.clone();
    let (r, t_none) = regenerate(&mut s, json!({}));
    assert!(list(&r, "rebuilt").is_empty(), "{}", r["rebuilt"]);
    assert_eq!(list(&r, "kept").len(), 6);
    assert_eq!(r["features"], features);
    assert_eq!(before.features, s.doc.features, "no feature was touched");

    // The head nozzle turned: the head and its nozzle only.
    s.execute("vessel.move", &json!({"ids": "N3", "by": {"angle_deg": 90}})).unwrap();
    let undo = s.undo.len();
    let (r, t_head) = regenerate(&mut s, json!({}));
    let expect: Vec<&str> = if joined(&r, "N3") { vec!["H1", "N3"] } else { vec!["N3"] };
    assert_eq!(list(&r, "rebuilt"), expect, "{}", r["warnings"]);
    assert_eq!(s.undo.len(), undo + 1, "one undo step");
    same_as_full(&mut s);

    // A shell nozzle moved up: the shell and both its nozzles (or only the nozzle, separate).
    s.execute("vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100}})).unwrap();
    let (r, t_shell) = regenerate(&mut s, json!({}));
    let rebuilt = list(&r, "rebuilt");
    assert!(rebuilt.contains(&"N1".to_string()), "{rebuilt:?}");
    for id in &rebuilt {
        assert!(["S1", "N1", "N2"].contains(&id.as_str()), "{id} rebuilt: {rebuilt:?}");
    }
    if joined(&r, "N1") {
        assert_eq!(rebuilt, ["N1", "N2", "S1"]);
    }
    same_as_full(&mut s);

    // A removed nozzle: its features go, its host is rebuilt when it was cut into it.
    s.execute("vessel.set", &json!({"remove": "N2"})).unwrap();
    let (r, _) = regenerate(&mut s, json!({}));
    assert_eq!(list(&r, "removed"), ["N2"]);
    same_as_full(&mut s);

    // `full` rebuilds everything; undo takes one regeneration back.
    let (r, _) = regenerate(&mut s, json!({"full": true}));
    assert_eq!(list(&r, "rebuilt").len(), 5);
    let bodies = volumes(&s).len();
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(volumes(&s).len(), bodies);
    eprintln!("small vessel: full {t_full:.2} s, nothing changed {t_none:.3} s, head nozzle moved {t_head:.2} s, shell nozzle moved {t_shell:.2} s");
}

/// A feature of the user's own after the vessel does not stop the next change: what is rebuilt
/// goes into the vessel's folder, ahead of the user's (a folder is one run of features, so the
/// folder was refused, and the whole regeneration with it).
#[test]
fn a_feature_of_the_users_after_the_vessel_does_not_stop_a_change() {
    registered();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": small()})).unwrap();
    let (r, _) = regenerate(&mut s, json!({}));
    let folder = r["group"].clone();
    let sketch = s.execute("sketch.create", &json!({"plane": "XY", "name": "Mine"})).unwrap()["sketch"].clone();
    s.execute("sketch.rectangle.two_point", &json!({"p0": [3000, 0], "p1": [3100, 100], "sketch": sketch})).unwrap();
    s.execute("sketch.finish", &json!({})).unwrap();
    let mine = s.execute("solid.extrude", &json!({"sketch": sketch, "distance": 50, "body_name": "My box"})).unwrap()["feature"].as_u64();
    let count = s.doc.features.len();
    for by in [json!({"angle_deg": 90}), json!({"angle_deg": 45})] {
        s.execute("vessel.move", &json!({"ids": "N3", "by": by})).unwrap();
        let (r, _) = regenerate(&mut s, json!({}));
        assert!(!r["warnings"].to_string().contains("history folder"), "{}", r["warnings"]);
        assert_eq!(r["group"], folder, "the same folder");
        assert_eq!(s.doc.timeline_groups.len(), 1);
        let built = r["features"].as_array().unwrap().len();
        assert_eq!(s.doc.timeline_groups[0].features.len(), built, "every feature of the vessel is in its folder");
        assert_eq!(s.doc.features.last().map(|f| f.id), mine, "the user's box stays last");
        assert_eq!(s.doc.features.len(), count);
        assert!(s.model.state().body("My box").is_some());
    }
}

/// A hole the user cut in the shell is still there after the shell was rebuilt for a moved nozzle.
#[test]
fn a_hole_of_the_users_in_the_shell_stays_when_a_nozzle_moves() {
    registered();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": small()})).unwrap();
    regenerate(&mut s, json!({}));
    let shell = |s: &Session| volumes(s).into_iter().find(|(n, _)| n == "Vessel S1").map(|(_, v)| v).unwrap();
    let whole = shell(&s);
    let sketch = s.execute("sketch.create", &json!({"plane": "XZ", "name": "Mine"})).unwrap()["sketch"].clone();
    s.execute("sketch.circle.center", &json!({"center": [0, -750], "radius": 60, "sketch": sketch})).unwrap();
    s.execute("sketch.finish", &json!({})).unwrap();
    let cut = json!({"sketch": sketch, "distance": 2000, "operation": "cut", "targets": ["Vessel S1"]});
    let mine = s.execute("solid.extrude", &cut).unwrap()["feature"].as_u64().unwrap();
    let hole = whole - shell(&s);
    assert!(hole > 1e5, "a hole of 120 mm through 10 mm: {hole}");
    s.execute("vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100}})).unwrap();
    let (r, _) = regenerate(&mut s, json!({}));
    assert!(list(&r, "rebuilt").contains(&"S1".to_string()), "{}", r["rebuilt"]);
    assert!(s.model.result(mine).is_some_and(|x| x.error.is_none()));
    let left = whole - shell(&s);
    assert!((left - hole).abs() < 1e-3 * hole, "the hole: {left} after, {hole} before");
}

#[test]
fn a_cancelled_regeneration_leaves_the_design_as_it_was() {
    registered();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": small()})).unwrap();
    let before = s.doc.clone();
    triya_vessel::regen::cancel::request(std::thread::current().id());
    let e = s.execute("vessel.regenerate", &json!({})).unwrap_err().to_string();
    assert!(e.contains("cancelled"), "{e}");
    assert_eq!(*before, *s.doc, "the design is as it was");
    // The request was for that run only.
    assert!(!triya_vessel::regen::cancel::requested());
    let (r, _) = regenerate(&mut s, json!({}));
    assert_eq!(list(&r, "rebuilt").len(), 6);
}

/// Phase B exit: on reference vessel A, one nozzle moved rebuilds only its host and the nozzles
/// on it. Times are printed against the provisional targets (desktop < 1 s, Chrome < 3 s).
#[test]
#[ignore = "runs in its own CI job: cargo test -p triya-vessel --test incremental -- --ignored"]
fn phase_b_exit_vessel_a_one_nozzle_moved() {
    registered();
    let doc: Value = serde_json::from_str(include_str!("reference/vessel-a.json")).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc.clone()})).unwrap();
    let (r, t_full) = regenerate(&mut s, json!({}));
    eprintln!("vessel A full regeneration: {t_full:.1} s, rebuilt {:?}", list(&r, "rebuilt"));
    let (r, t_none) = regenerate(&mut s, json!({}));
    assert!(list(&r, "rebuilt").is_empty(), "{}", r["rebuilt"]);
    let host = doc["attachments"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["id"] == "N1"))
        .map(|n| n["host"].as_str().unwrap_or("").to_string())
        .unwrap_or_default();
    let on_host: Vec<String> = doc["attachments"]
        .as_array()
        .map(|a| {
            a.iter().filter(|x| x["kind"] == "nozzle" && x["host"] == host.as_str()).filter_map(|x| x["id"].as_str().map(str::to_string)).collect()
        })
        .unwrap_or_default();
    s.execute("vessel.move", &json!({"ids": "N1", "by": {"angle_deg": 10}})).unwrap();
    let (r, t_moved) = regenerate(&mut s, json!({}));
    let rebuilt = list(&r, "rebuilt");
    eprintln!(
        "vessel A: nothing changed {t_none:.2} s; N1 moved {t_moved:.2} s (target < 1 s desktop), rebuilt {rebuilt:?}; host {host}, nozzles on it {on_host:?}; joined: {}",
        joined(&r, "N1")
    );
    assert!(rebuilt.contains(&"N1".to_string()));
    for id in &rebuilt {
        assert!(*id == host || on_host.contains(id), "{id} rebuilt: {rebuilt:?}");
    }
    let t = Instant::now();
    same_as_full(&mut s);
    eprintln!("vessel A full rebuild after the move (for comparison): {:.1} s", t.elapsed().as_secs_f64());

    // With nozzles as separate bodies (the quick look, `join_nozzles: false`) a moved nozzle
    // rebuilds only itself.
    let mut q = Session::default();
    q.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let (_, t_full) = regenerate(&mut q, json!({"join_nozzles": false}));
    q.execute("vessel.move", &json!({"ids": "N1", "by": {"angle_deg": 10}})).unwrap();
    let (r, t_moved) = regenerate(&mut q, json!({"join_nozzles": false}));
    eprintln!("vessel A, nozzles separate: full {t_full:.2} s; N1 moved {t_moved:.2} s, rebuilt {:?}", list(&r, "rebuilt"));
    assert_eq!(list(&r, "rebuilt"), ["N1"]);
}

/// An element hook's commands belong to the element: run with it, not again while it is unchanged,
/// and a failure is a warning (said again until the element changes) that leaves the element whole.
#[test]
fn element_hooks_run_with_their_element() {
    registered();
    // Other tests in this file share the registry: only this vessel's id is hooked.
    triya_vessel::ext::register_element("incremental test", |doc, _, st| {
        let radius = match (doc.id.as_str(), st.id.as_str()) {
            ("HOOKED", "H0") => 50.0,
            ("HOOKED", "H1") => -1.0,
            _ => return Ok(Vec::new()),
        };
        Ok(vec![triya_vessel::emit::CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": radius, "height": 2000, "base": [0, 0, -1000], "axis": [0, 0, 1], "operation": "cut",
                "targets": [format!("Vessel {}", st.id)], "name": format!("{} hook hole", st.id)}),
        }])
    });
    let volume = |s: &Session, id: &str| volumes(s).into_iter().find(|(n, _)| *n == format!("Vessel {id}")).unwrap().1;
    let mut plain = Session::default();
    plain.execute("vessel.new", &json!({"doc": small()})).unwrap();
    regenerate(&mut plain, json!({}));

    let mut doc = small();
    doc["id"] = json!("HOOKED");
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let warned = |r: &Value| list(r, "warnings").iter().filter(|w| w.contains("`H1` stays without its holes")).count();
    let (r, _) = regenerate(&mut s, json!({}));
    assert_eq!(warned(&r), 1, "{:?}", r["warnings"]);
    assert!(volume(&s, "H0") < volume(&plain, "H0") - 1e4, "the hole is cut");
    assert!((volume(&s, "H1") - volume(&plain, "H1")).abs() < 1.0, "the failed one leaves the head as it was");
    let (r, _) = regenerate(&mut s, json!({}));
    assert_eq!((list(&r, "rebuilt").len(), warned(&r)), (0, 1), "nothing is built again and the warning stays");
}
