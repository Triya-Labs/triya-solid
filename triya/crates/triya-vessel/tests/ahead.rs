// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! `vessel.regenerate` worked out by the web app's worker (`triya_vessel::ahead`): both sides run
//! here, with the bytes that would cross between them. The page's design ends as if it had built
//! the vessel itself, in one undo step and without evaluating a feature; edits made meanwhile are
//! kept; a result for another design is left alone; damaged messages are refused.
#![allow(clippy::print_stderr)] // measurements go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine::doc::display_quality::DisplayQuality;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use triya_vessel::ahead::{self, Computed, Worker};

const REGENERATE: &str = "vessel.regenerate";

/// A 1000 ID shell between two heads, a nozzle on the shell and one on the top head.
fn vessel() -> Session {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    // As the apps do at start: a program that doesn't say which source it evaluates with keeps no model.
    solidcraft_engine::io::set_evaluation_source("triya-tests");
    let nozzle = |id: &str, host: &str, mm: f64, angle: f64, frame: Value| {
        json!({"id": id, "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": mm}, "angle_deg": angle,
            "frame": frame, "nps": "2", "schedule": "STD", "projection": {"from": "od", "mm": 150}})
    };
    let doc = json!({
        "schema": "triya.vessel/1.0", "id": "T9",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 1500, "thickness_mm": 10},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "thickness_mm": 10, "straight_flange_mm": 40}
        ],
        "attachments": [
            nozzle("N1", "S1", 500.0, 0.0, json!({"type": "radial"})),
            nozzle("N3", "H1", 0.0, 90.0, json!({"type": "parallel_to_axis", "radius_mm": 250})),
        ],
    });
    let mut s = Session::default();
    run(&mut s, "vessel.new", &json!({"doc": doc}));
    s
}

fn run(s: &mut Session, id: &str, params: &Value) -> Value {
    s.execute(id, params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn computed(worker: &mut Worker, s: &Session, with_model: bool) -> Computed {
    let request = ahead::request(s, REGENERATE, &json!({}), with_model).unwrap();
    ahead::read(&worker.answer(&request).unwrap()).unwrap()
}

/// Take a worker's result in, as the page does: the command's reply.
fn accept(s: &mut Session, done: Computed) -> Value {
    let params = json!({});
    done.offer(s, REGENERATE, &params);
    let reply = s.execute(REGENERATE, &params);
    assert!(ahead::withdraw(s), "the command looked at the offer");
    reply.unwrap_or_else(|e| panic!("{e}"))
}

fn volumes(s: &Session) -> Vec<(String, f64)> {
    let state = s.model.state();
    let mut v: Vec<_> =
        state.bodies.iter().map(|b| (b.name.clone(), solidcraft_engine::kernel::measure(&b.body).map(|m| m.volume).unwrap_or(f64::NAN))).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn names(r: &Value, key: &str) -> Vec<String> {
    let mut v: Vec<String> = r[key].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
    v.sort();
    v
}

fn stored(s: &Session) -> triya_vessel::VesselDoc {
    triya_vessel::storage::load(s).unwrap().doc
}

/// The page ends with the design, the bodies and the reply of building it there, evaluates no
/// feature, and one undo takes it all back. A nozzle moved next is built by the same worker, which
/// rebuilds only its host's parts though it was sent no model.
#[test]
fn the_page_takes_the_workers_vessel_without_building_it() {
    let mut page = vessel();
    let mut here = page.scratch();
    let expected = run(&mut here, REGENERATE, &json!({}));
    let mut worker = Worker::default();
    let mut done = computed(&mut worker, &page, false);
    while done.warm(DisplayQuality::Normal) {}
    let (warm, bodies) = done.warmed();
    assert!(warm == bodies && bodies > 0, "{warm} of {bodies} pictures made");
    let steps = page.undo.len();
    let before = page.doc.clone();
    let reply = accept(&mut page, done);
    assert_eq!(page.model.last_recomputed, 0, "every feature taken from the worker");
    assert_eq!((&reply["rebuilt"], &reply["nozzles"], &reply["warnings"]), (&expected["rebuilt"], &expected["nozzles"], &expected["warnings"]));
    assert_eq!(volumes(&page), volumes(&here));
    assert!(*page.doc == *here.doc, "the same design");
    assert!(page.model.state().bodies.iter().all(|b| b.reference_ready()), "the first frame has every picture");
    assert_eq!(page.undo.len(), steps + 1);

    run(&mut page, "vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100.0}}));
    run(&mut here, "vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100.0}}));
    let expected = run(&mut here, REGENERATE, &json!({}));
    let done = computed(&mut worker, &page, false);
    let reply = accept(&mut page, done);
    assert_eq!(names(&reply, "rebuilt"), ["N1", "S1"]);
    assert_eq!(reply["kept"], expected["kept"]);
    assert_eq!(page.model.last_recomputed, 0);
    assert_eq!(volumes(&page), volumes(&here));

    run(&mut page, "edit.undo", &json!({}));
    run(&mut page, "edit.undo", &json!({}));
    run(&mut page, "edit.undo", &json!({}));
    assert_eq!((page.doc.features.len(), page.model.state().bodies.len()), (before.features.len(), 0));
}

/// A new worker sent the model (a design opened from a file) builds only what changed.
#[test]
fn a_new_worker_takes_the_model_it_is_sent() {
    let mut page = vessel();
    run(&mut page, REGENERATE, &json!({}));
    run(&mut page, "vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100.0}}));
    let mut here = page.scratch();
    run(&mut here, REGENERATE, &json!({}));
    let done = computed(&mut Worker::default(), &page, true);
    let reply = accept(&mut page, done);
    assert_eq!(names(&reply, "rebuilt"), ["N1", "S1"]);
    assert_eq!(page.model.last_recomputed, 0);
    assert_eq!(volumes(&page), volumes(&here));
}

/// Edited while the worker built it: the edit is kept with the finished geometry, and the next
/// regeneration builds the edited part only. A design changed in another way is no longer the one
/// the worker had.
#[test]
fn an_edit_made_meanwhile_is_kept() {
    let mut page = vessel();
    let sent = page.doc.clone();
    let mut worker = Worker::default();
    let mut done = computed(&mut worker, &page, false);
    run(&mut page, "vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100.0}}));
    assert!(ahead::same_but_for_vessel(&sent, &page.doc));
    let edited = stored(&page);
    done.rebase(&page).unwrap();
    accept(&mut page, done);
    assert_eq!(page.model.last_recomputed, 0);
    assert_eq!(stored(&page), edited);
    let reply = run(&mut page, REGENERATE, &json!({}));
    assert_eq!(names(&reply, "rebuilt"), ["N1", "S1"]);

    run(&mut page, "solid.box", &json!({"length": 10, "width": 10, "height": 10}));
    assert!(!ahead::same_but_for_vessel(&sent, &page.doc));
}

/// An offer is for one command on one design: anything else runs as usual.
#[test]
fn an_offer_for_another_design_is_not_taken() {
    let mut page = vessel();
    let done = computed(&mut Worker::default(), &page, false);
    let params = json!({});
    done.offer(&mut page, REGENERATE, &params);
    run(&mut page, "vessel.move", &json!({"ids": "N1", "by": {"axial_mm": 100.0}}));
    let mut here = page.scratch();
    here.model.unprime();
    run(&mut here, REGENERATE, &params);
    run(&mut page, REGENERATE, &params);
    assert!(ahead::withdraw(&mut page), "the command looked at the offer");
    assert!(*page.doc == *here.doc, "the design of building the moved nozzle here");
    assert_eq!(volumes(&page), volumes(&here));
}

/// A command that fails in the worker comes back as its own message; damaged or foreign messages
/// are refused.
#[test]
fn failures_and_damaged_messages_are_errors() {
    let mut page = vessel();
    assert!(ahead::request(&page, "file.save", &json!({}), false).is_err());
    let mut worker = Worker::default();
    let request = ahead::request(&page, REGENERATE, &json!({"full": "yes"}), false).unwrap();
    let e = worker.answer(&request).unwrap_err().to_string();
    assert!(e.contains("`full` must be true or false"), "{e}");
    let request = ahead::request(&page, REGENERATE, &json!({}), false).unwrap();
    for cut in [0, 3, 4, 7, 9, 60, request.len() / 2, request.len() - 1] {
        assert!(worker.answer(&request[..cut]).is_err(), "cut at {cut}");
    }
    assert!(worker.answer(b"TVQ1\xff\xff\xff\xff").is_err());
    let reply = worker.answer(&request).unwrap();
    for cut in [0, 3, 4, 7, 9, 60, reply.len() / 2, reply.len() - 1] {
        assert!(ahead::read(&reply[..cut]).is_err(), "cut at {cut}");
    }
    assert!(ahead::read(&request).is_err(), "a request is not a reply");
    // The worker goes on after a failure.
    let done = ahead::read(&reply).unwrap();
    accept(&mut page, done);
    assert_eq!(page.model.last_recomputed, 0);
}
