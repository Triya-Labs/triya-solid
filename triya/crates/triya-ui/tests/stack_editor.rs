// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T5.2: the stack editor. The panel shows the elements with their live stations, every
//! edit is a `vessel.set` JSON-pointer patch (or another `vessel.*` command) run through
//! `app.run`, a diameter change at the bottom propagates up the stack, and Regenerate runs off
//! the window thread.

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::vessel::edits;
use triya_ui::vessel::{Page, VesselPanel};

fn app_with(doc: &str) -> SolveApp {
    triya_ui::register().unwrap();
    // As the apps do at start: the worker's finished model is read only from a program that says so.
    solidcraft_engine::io::set_evaluation_source("triya-tests");
    let mut app = SolveApp::new(Session::default(), Services::default());
    let doc: Value = serde_json::from_str(doc).unwrap();
    app.run("vessel.new", json!({"doc": doc})).unwrap();
    app.ui.tab = triya_vessel::commands::TAB.into();
    app
}

/// Every piece of text one frame of the panel painted.
fn painted(panel: &mut VesselPanel, app: &mut SolveApp) -> String {
    let ctx = egui::Context::default();
    let mut text = String::new();
    // Grids lay themselves out on the first frame and paint on the next.
    for _ in 0..3 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                panel.sync(app);
                panel.contents(app, ui);
            });
        });
        out.textures_delta.clear();
        text.clear();
        for c in &out.shapes {
            collect(&c.shape, &mut text);
        }
    }
    text
}

fn collect(shape: &egui::Shape, text: &mut String) {
    match shape {
        egui::Shape::Text(t) => {
            text.push_str(t.galley.text());
            text.push('\n');
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, text)),
        _ => {}
    }
}

fn doc(app: &SolveApp) -> triya_vessel::VesselDoc {
    triya_vessel::commands::stored_doc(&app.session).unwrap()
}

#[test]
fn the_stack_shows_elements_and_live_stations() {
    let mut app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    let mut panel = VesselPanel::default();
    panel.page = Page::Stack;
    panel.selected_element = Some("E1".into());
    let text = painted(&mut panel, &mut app);
    for want in ["E1", "E2", "E3", "Head", "Hemispherical", "Straight flange", "Cylinder", "TL–TL 2450", "Bottom TL", "bottom → top", "2425"] {
        assert!(text.contains(want), "`{want}` not painted:\n{text}");
    }
    // Drawing alone changes nothing.
    assert!(panel.take_queued().is_empty());
}

#[test]
fn edits_are_vessel_patches_and_a_diameter_change_propagates() {
    let mut app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    let mut panel = VesselPanel::default();
    let d = doc(&app);
    let undo = app.session.undo.len();
    // The bottom head's diameter from 900 to 1000: E2 and E3 inherit it.
    let a = edits::element_field(&d, "E1", &["diameter_mm"], Some(json!(1000.0))).unwrap();
    assert!(a.id.starts_with("vessel."));
    assert_eq!(a.params, json!({"patch": [{"op": "add", "path": "/elements/0/diameter_mm", "value": 1000.0}]}));
    panel.run(&mut app, a).unwrap();
    assert_eq!(app.session.undo.len(), undo + 1, "one edit, one undo step");
    let i = app.run("vessel.inspect", json!({})).unwrap();
    let st = |id: &str| i["stations"].as_array().unwrap().iter().find(|s| s["id"] == id).cloned().unwrap();
    assert_eq!(st("E2")["diameter_mm"], 1000.0);
    assert_eq!(st("E3")["r_from"], 500.0);
    // Downstream: N1 on E2 now meets a 1000 shell (its neck starts on the bigger radius).
    let n1 = i["nozzles"].as_array().unwrap().iter().find(|n| n["id"] == "N1").cloned().unwrap();
    assert!((n1["s_inner"].as_f64().unwrap() - 500.0).abs() < 1.0, "{n1}");
    // The same JSON through MCP's engine.execute would do the same: the panel adds nothing.
    let mut s = Session::default();
    s.execute(
        "vessel.new",
        &json!({"doc": serde_json::from_str::<Value>(include_str!("../../triya-vessel/tests/reference/vessel-c.json")).unwrap()}),
    )
    .unwrap();
    s.execute("vessel.set", &json!({"patch": [{"op": "add", "path": "/elements/0/diameter_mm", "value": 1000.0}]})).unwrap();
    assert_eq!(triya_vessel::commands::stored_doc(&s).unwrap(), doc(&app));

    // Insert, move, change kind, delete: each a vessel command.
    let r = panel.run(&mut app, edits::insert_element("cylinder", Some("E2"))).unwrap();
    assert_eq!(r["id"], "E4");
    let d = doc(&app);
    let ids = |d: &triya_vessel::VesselDoc| d.elements.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&d), ["E1", "E2", "E4", "E3"]);
    panel.run(&mut app, edits::move_element(&d, None, "E4", -1).unwrap()).unwrap();
    assert_eq!(ids(&doc(&app)), ["E1", "E4", "E2", "E3"]);
    let d = doc(&app);
    let r = triya_vessel::eval::resolve(&d).unwrap();
    panel.run(&mut app, edits::change_kind(&d, Some(&r), "E4", "cone").unwrap()).unwrap();
    assert_eq!(doc(&app).element("E4").unwrap().kind.name(), "cone");
    let d = doc(&app);
    panel.run(&mut app, edits::delete_element(&d, None, "E4").unwrap()).unwrap();
    assert_eq!(ids(&doc(&app)), ["E1", "E2", "E3"]);
    // A bad value is refused by the command and shown; the design is unchanged.
    let before = doc(&app);
    let d = doc(&app);
    assert!(panel.run(&mut app, edits::element_field(&d, "E2", &["length_mm"], Some(json!(-1.0))).unwrap()).is_none());
    assert_eq!(doc(&app), before);
    // Every action the panel can make is a vessel command.
    for a in [
        edits::global_field("default_material", json!("SA-240 304")),
        edits::add_attachment("nozzle", Some("E2")),
        edits::insert_element("head", None),
    ] {
        assert!(a.id.starts_with("vessel."), "{}", a.id);
    }
}

#[test]
fn the_datum_selector_keeps_nozzles_in_place() {
    let mut app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    let mut panel = VesselPanel::default();
    let r = panel.run(&mut app, edits::Action { id: "vessel.datum", params: json!({"datum": "bottom_seam"}) }).unwrap();
    assert_eq!(r["shift_mm"], -25.0);
    let n1 = doc(&app).attachments.iter().find(|a| a.id == "N1").map(|a| a.axial.mm);
    assert_eq!(n1, Some(275.0));
}

/// Held by every test here that regenerates: the progress the window shows is the process's, so
/// two regenerations at once would read each other's.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static REGENERATING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    REGENERATING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[test]
fn the_welds_switch_is_saved_and_owes_no_regeneration() {
    let mut app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    let mut panel = VesselPanel::default();
    assert!(doc(&app).global.show_welds, "on in a new vessel");
    panel.run(&mut app, edits::show_welds(false)).unwrap();
    assert!(!doc(&app).global.show_welds && !panel.regen.stale);
    panel.run(&mut app, edits::show_welds(true)).unwrap();
    assert!(doc(&app).global.show_welds && !panel.regen.stale);
    // Any other change to the vessel does.
    let d = doc(&app);
    panel.run(&mut app, edits::element_field(&d, "E1", &["diameter_mm"], Some(json!(1000.0))).unwrap()).unwrap();
    assert!(panel.regen.stale);
}

#[test]
fn regenerate_runs_off_the_window_thread() {
    let _one = one_at_a_time();
    let mut app = app_with(&json!({"schema": "triya.vessel/0.1", "id": "D1", "elements": [{"id": "E1", "kind": "cylinder", "diameter_mm": 1000, "thickness_mm": 10, "length_mm": 2000}]}).to_string());
    let undo = app.session.undo.len();
    let ctx = egui::Context::default();
    let mut regen = triya_ui::vessel::regen::Regen::default();
    regen.start(&mut app, true, false, false);
    assert!(regen.busy());
    let t0 = std::time::Instant::now();
    let done = loop {
        if let Some(d) = regen.poll(&mut app, &ctx) {
            break d;
        }
        assert!(t0.elapsed().as_secs() < 300, "regeneration did not finish");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    match done {
        triya_ui::vessel::regen::Finished::Done(v) => assert_eq!(v["features"].as_array().map(Vec::len), Some(2), "{v}"),
        triya_ui::vessel::regen::Finished::Failed(e) => panic!("{e}"),
        triya_ui::vessel::regen::Finished::Stopped => panic!("stopped"),
    }
    assert_eq!(app.session.model.state().bodies.len(), 1);
    assert_eq!(app.session.undo.len(), undo + 1, "one undo step, as from the ribbon");
    assert_eq!(triya_vessel::commands::progress::get().0, triya_vessel::commands::progress::get().1);
    // The design changing meanwhile drops the result.
    regen.start(&mut app, true, false, false);
    app.run("vessel.set", json!({"global": {"default_material": "SA-240 304"}})).unwrap();
    let done = loop {
        if let Some(d) = regen.poll(&mut app, &ctx) {
            break d;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(matches!(done, triya_ui::vessel::regen::Finished::Failed(e) if e.contains("changed")));
}

/// The web app's worker (`triya_ui::vessel::regen::Background`) on a thread, one answer behind a
/// gate: what the page does while its worker is still building can be tested step by step.
#[derive(Default)]
struct Beside {
    worker: std::rc::Rc<std::cell::RefCell<triya_vessel::ahead::Worker>>,
    request: std::cell::RefCell<Option<Vec<u8>>>,
    /// The worker has finished: the next poll answers.
    open: std::cell::Cell<bool>,
    /// The next answer is that the worker is gone.
    broken: std::cell::Cell<bool>,
    started: std::cell::Cell<usize>,
    stopped: std::cell::Cell<usize>,
}

impl triya_ui::vessel::regen::Background for Beside {
    fn start(&self, request: Vec<u8>) -> bool {
        self.started.set(self.started.get() + 1);
        self.request.borrow_mut().replace(request).is_none()
    }

    fn poll(&self) -> Option<triya_ui::vessel::regen::Answer> {
        use triya_ui::vessel::regen::Answer;
        if !self.open.get() {
            return None;
        }
        let request = self.request.borrow_mut().take()?;
        if self.broken.get() {
            return Some(Answer::Lost("it ran out of memory".into()));
        }
        Some(match self.worker.borrow_mut().answer(&request) {
            Ok(reply) => Answer::Done(reply),
            Err(e) => Answer::Refused(e.to_string()),
        })
    }

    fn stop(&self) {
        self.stopped.set(self.stopped.get() + 1);
        self.request.borrow_mut().take();
        *self.worker.borrow_mut() = Default::default();
    }
}

/// One course with a nozzle, a workspace that regenerates in `Beside`, and that worker.
fn beside() -> (SolveApp, VesselPanel, std::rc::Rc<Beside>, egui::Context) {
    let app = app_with(
        &json!({"schema": "triya.vessel/1.0", "id": "D1",
            "elements": [{"id": "E1", "kind": "cylinder", "diameter_mm": 1000, "thickness_mm": 10, "length_mm": 2000}],
            "attachments": [{"id": "N1", "kind": "nozzle", "host": "E1", "axial": {"ref": "host_from", "mm": 500}, "angle_deg": 0,
                "frame": {"type": "radial"}, "nps": "2", "schedule": "STD", "projection": {"from": "od", "mm": 150}}]})
        .to_string(),
    );
    let host = std::rc::Rc::new(Beside::default());
    let mut panel = VesselPanel::default();
    panel.regen.set_background(host.clone());
    (app, panel, host, egui::Context::default())
}

/// Poll until it has ended, however it ended.
fn finish(panel: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context) -> Option<triya_ui::vessel::regen::Finished> {
    for _ in 0..1000 {
        let done = panel.regen.poll(app, ctx);
        if done.is_some() || !panel.regen.busy() {
            return done;
        }
    }
    panic!("the regeneration did not finish");
}

fn rebuilt(done: Option<triya_ui::vessel::regen::Finished>) -> Vec<String> {
    match done {
        Some(triya_ui::vessel::regen::Finished::Done(v)) => {
            let mut ids: Vec<String> = v["rebuilt"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
            ids.sort();
            ids
        }
        Some(triya_ui::vessel::regen::Finished::Failed(e)) => panic!("{e}"),
        Some(triya_ui::vessel::regen::Finished::Stopped) => panic!("stopped"),
        None => panic!("nothing finished"),
    }
}

fn move_n1(panel: &mut VesselPanel, app: &mut SolveApp, by: f64) {
    panel.run(app, edits::Action { id: "vessel.move", params: json!({"ids": "N1", "by": {"axial_mm": by}}) }).unwrap();
}

fn n1_at(app: &SolveApp) -> f64 {
    doc(app).attachments.iter().find(|a| a.id == "N1").unwrap().axial.mm
}

/// In the browser: the window goes on while the worker builds and evaluates nothing itself. An edit
/// made meanwhile neither waits nor stops the worker: the finished vessel comes in under it, the
/// next regeneration builds only the edited parts, and one undo takes the edit back with its solid.
#[test]
fn a_worker_regenerates_beside_the_window_and_keeps_edits_made_meanwhile() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    move_n1(&mut panel, &mut app, 100.0);
    panel.regen.start(&mut app, true, false, true);
    assert!(panel.regen.busy() && !panel.regen.blocking(), "the window takes edits");
    for _ in 0..3 {
        assert!(panel.regen.poll(&mut app, &ctx).is_none());
    }
    assert!(app.session.model.state().bodies.is_empty(), "still building");
    move_n1(&mut panel, &mut app, 100.0);
    let steps = app.session.undo.len();
    host.open.set(true);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    assert_eq!((app.session.model.last_recomputed, host.stopped.get()), (0, 0));
    assert!(!app.session.model.state().bodies.is_empty());
    assert_eq!((n1_at(&app), app.session.undo.len()), (700.0, steps), "the edit is kept, the solid is in its undo step");
    // Its own solid is still owed, and comes in the same step.
    assert!(panel.regen.stale);
    panel.regen.start(&mut app, true, false, true);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    assert_eq!((app.session.model.last_recomputed, app.session.undo.len(), host.started.get()), (0, steps, 2));
    // Nothing is owed now: the vessel in the design is the one that is built.
    panel.regen.start(&mut app, true, false, false);
    assert!(rebuilt(finish(&mut panel, &mut app, &ctx)).is_empty());
}

/// An undo while the worker builds ends its job, and the design stays as the undo left it. A worker
/// that dies leaves the regeneration to the window.
#[test]
fn a_worker_stops_for_an_undo_and_the_window_stands_in_for_a_lost_one() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    move_n1(&mut panel, &mut app, 100.0);
    panel.regen.start(&mut app, true, false, true);
    assert!(panel.regen.poll(&mut app, &ctx).is_none());
    app.run("edit.undo", json!({})).unwrap();
    assert!(matches!(panel.regen.poll(&mut app, &ctx), Some(triya_ui::vessel::regen::Finished::Stopped)));
    assert_eq!((host.stopped.get(), n1_at(&app), app.session.redo.len()), (1, 500.0, 1), "the undo can be redone");
    assert!(!panel.regen.busy());

    host.open.set(true);
    host.broken.set(true);
    panel.regen.start(&mut app, true, false, false);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    assert!(!app.session.model.state().bodies.is_empty());
}

/// The vessel edited while the worker builds by a command run from elsewhere (the ribbon, the
/// command search): kept like the workspace's own edit, and owed its solid. Another part of the
/// design changed: the worker's job ends.
#[test]
fn a_worker_goes_on_when_the_ribbon_edits_the_vessel_and_stops_for_another_change() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    panel.regen.start(&mut app, true, false, false);
    assert!(panel.regen.poll(&mut app, &ctx).is_none());
    app.run("vessel.move", json!({"ids": "N1", "by": {"axial_mm": 100.0}})).unwrap();
    assert!(panel.regen.poll(&mut app, &ctx).is_none() && panel.regen.stale, "still building, and owed");
    host.open.set(true);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    assert_eq!((n1_at(&app), host.stopped.get()), (600.0, 0));
    panel.regen.start(&mut app, true, false, true);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);

    host.open.set(false);
    panel.regen.start(&mut app, true, true, false);
    app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
    assert!(matches!(panel.regen.poll(&mut app, &ctx), Some(triya_ui::vessel::regen::Finished::Stopped)));
    assert_eq!(host.stopped.get(), 1);
}

/// The ribbon's Regenerate Vessel leaves the work to the window; without one (a script) it builds
/// before it returns, as `vessel.regenerate` always does.
#[test]
fn the_ribbons_regenerate_is_left_to_the_window() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    host.open.set(true);
    // The window says it is there each frame, on whatever tab.
    app.ui.tab = "SOLID".into();
    panel.show(&mut app, &ctx);
    let steps = app.session.undo.len();
    let r = app.run("vessel.regenerate.start", json!({})).unwrap();
    assert_eq!((r["started"].as_bool(), app.session.model.state().bodies.len()), (Some(true), 0));
    assert_eq!(app.session.undo.len(), steps, "asking changes nothing");
    panel.show(&mut app, &ctx);
    assert_eq!(host.started.get(), 1);
    assert!(app.run("vessel.regenerate", json!({})).unwrap()["features"].as_array().is_some_and(|f| !f.is_empty()));
}

/// The height of N1's weld bead in the drawn world, when it is drawn (ADR-0009).
fn n1_bead(app: &SolveApp) -> Option<f64> {
    let world = app.session.drawn_world_state().unwrap();
    let b = world.bodies.iter().find(|b| b.name == "Weld bead N1 neck")?.mesh_bounds();
    Some((b.min.z + b.max.z) / 2.0)
}

/// The weld beads follow the vessel the worker built, though the window evaluated nothing: drawn
/// when it comes in, where the nozzle now is, and gone while a moved nozzle is not built yet. The
/// Welds switch turned while the worker builds stays as it was set.
#[test]
fn weld_beads_follow_the_vessel_the_worker_built() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    host.open.set(true);
    assert_eq!(n1_bead(&app), None, "nothing is built");
    panel.regen.start(&mut app, true, false, false);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    let before = n1_bead(&app).expect("a bead round the nozzle the worker built");

    move_n1(&mut panel, &mut app, 100.0);
    assert_eq!(n1_bead(&app), None, "the moved nozzle is not built yet");
    host.open.set(false);
    panel.regen.start(&mut app, true, false, true);
    assert!(panel.regen.poll(&mut app, &ctx).is_none());
    panel.run(&mut app, edits::show_welds(false)).unwrap();
    host.open.set(true);
    assert_eq!(rebuilt(finish(&mut panel, &mut app, &ctx)), ["E1", "N1"]);
    assert_eq!((app.session.model.last_recomputed, host.stopped.get()), (0, 0));
    assert!(!doc(&app).global.show_welds && n1_bead(&app).is_none(), "the switch stays off");

    // Turned on again: the bead is where the nozzle is, and no part is owed.
    panel.run(&mut app, edits::show_welds(true)).unwrap();
    let after = n1_bead(&app).expect("a bead round the moved nozzle");
    assert!((after - before - 100.0).abs() < 1e-6, "from {before} to {after}");
    panel.regen.start(&mut app, true, false, false);
    assert!(rebuilt(finish(&mut panel, &mut app, &ctx)).is_empty());
    assert_eq!(n1_bead(&app), Some(after));
}

/// The README's links: `?sample=<id>&regenerate` opens that sample alone, in the VESSEL workspace,
/// and leaves its solid to the web app's worker. Someone who only looked has nothing to save.
#[test]
fn a_sample_link_opens_the_sample_and_builds_it_beside_the_page() {
    use triya_ui::vessel::link::SampleLink;
    let _one = one_at_a_time();
    let link = SampleLink::parse("?sample=vessel-c&shell&regenerate").unwrap();
    assert_eq!(link, SampleLink { id: "vessel-c".into(), shell: true, regenerate: true, join: false });
    assert_eq!(SampleLink::parse("?vessel=a&join").map(|l| (l.id, l.regenerate, l.join)), Some(("vessel-a".into(), false, true)));
    for solidcrafts in ["", "?sample", "?sample=", "?vessel=z", "?open=https://example.org/a.sc"] {
        assert_eq!(SampleLink::parse(solidcrafts), None, "{solidcrafts}");
    }

    triya_ui::register().unwrap();
    let mut app = SolveApp::new(Session::default(), Services::default());
    let host = std::rc::Rc::new(Beside::default());
    let mut panel = VesselPanel::default();
    panel.regen.set_background(host.clone());
    assert!(link.open(&mut app, &mut panel));
    assert_eq!((app.ui.tab.as_str(), host.started.get()), (triya_vessel::commands::TAB, 1));
    assert_eq!(app.session.model.state().bodies.len(), 0, "the page builds nothing itself");
    assert_eq!(Some(app.session.doc.name.clone()), doc(&app).title);
    assert!(!app.session.is_dirty());

    // On another tab, so that a frame draws no workspace: the vessel is taken in all the same.
    app.ui.tab = "SOLID".into();
    host.open.set(true);
    let ctx = egui::Context::default();
    for _ in 0..1000 {
        panel.show(&mut app, &ctx);
        if !panel.regen.busy() {
            break;
        }
    }
    assert!(!app.session.model.state().bodies.is_empty());
    assert!(!app.session.is_dirty(), "nothing of the person's to save");
    app.run("vessel.set", json!({"global": {"default_material": "SA-240 304"}})).unwrap();
    assert!(app.session.is_dirty());

    let nowhere = SampleLink::parse("?sample=no-such-vessel&regenerate").unwrap();
    assert!(!nowhere.open(&mut app, &mut panel) && app.status.as_ref().is_some_and(|(text, _, error)| *error && text.contains("no-such-vessel")));
}

/// The shell's diameter in an exchanger is the exchanger's: the flanges, the tubesheets and the
/// channel follow, and what was set on single parts stays.
#[test]
fn an_exchangers_shell_diameter_moves_its_flanges_too() {
    triya_ui::register().unwrap();
    let mut app = SolveApp::new(Session::default(), Services::default());
    app.run("hx.new", json!({"designation": "AES 600-4000"})).unwrap();
    app.ui.tab = triya_vessel::commands::TAB.into();
    let mut panel = VesselPanel::default();
    panel.sync(&app);
    let d = doc(&app);
    let heavier = d.element("SH").unwrap().thickness_mm + 4.0;
    panel.run(&mut app, edits::element_field(&d, "SH", &["thickness_mm"], Some(json!(heavier))).unwrap()).unwrap();
    let set = edits::element_field(&doc(&app), "SH", &["diameter_mm"], Some(json!(700.0))).unwrap();
    assert_eq!(set.id, "hx.set");
    panel.regen.stale = false;
    panel.run(&mut app, set).unwrap();
    assert!(panel.regen.stale, "the solid is owed a regeneration");
    let d = doc(&app);
    for id in ["FCH", "TS1", "SF1", "SH", "SF2"] {
        assert_eq!(d.element(id).unwrap().diameter_mm, Some(700.0), "{id}");
    }
    assert_eq!(d.element("SH").unwrap().thickness_mm, heavier, "the shell keeps its own wall");
    // The shell's length is the tubes'.
    let length = |d: &triya_vessel::VesselDoc| match d.element("SH").unwrap().kind {
        triya_vessel::model::ElementKind::Cylinder { length_mm } => length_mm,
        _ => 0.0,
    };
    let was = length(&d);
    panel.run(&mut app, edits::element_field(&d, "SH", &["length_mm"], Some(json!(was + 500.0))).unwrap()).unwrap();
    assert!((length(&doc(&app)) - was - 500.0).abs() < 1e-6);
}

/// An edit that would leave a nozzle no table has is refused with the reason: stored, it kept the
/// whole vessel from regenerating.
#[test]
fn an_edit_that_leaves_a_nozzle_unbuildable_is_refused() {
    let app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    let d = doc(&app);
    let tables = triya_stdlib::TableSet::embedded().unwrap();
    let bad = edits::attachment_field(&d, "N1", &["nps"], Some(json!("77"))).unwrap();
    let why = edits::refusal(&d, &tables, &bad).expect("NPS 77 is refused");
    assert!(why.contains("N1"), "{why}");
    let good = edits::attachment_field(&d, "N1", &["nps"], Some(json!("3"))).unwrap();
    assert_eq!(edits::refusal(&d, &tables, &good), None);
    // Already like that: any edit may be the one that mends it.
    let mut broken = d.clone();
    if let triya_vessel::model::AttachmentKind::Nozzle { nps, .. } = &mut broken.attachments.iter_mut().find(|a| a.id == "N1").unwrap().kind {
        *nps = "77".into();
    }
    let other = edits::attachment_field(&broken, "N1", &["angle_deg"], Some(json!(30.0))).unwrap();
    assert_eq!(edits::refusal(&broken, &tables, &other), None);
}

/// An edit undone before its regeneration ran owes none: it changed nothing, and was one more step
/// to undo.
#[test]
fn an_edit_undone_at_once_owes_no_regeneration() {
    let _one = one_at_a_time();
    let (mut app, mut panel, host, ctx) = beside();
    host.open.set(true);
    panel.regen.start(&mut app, true, false, false);
    assert!(matches!(finish(&mut panel, &mut app, &ctx), Some(triya_ui::vessel::regen::Finished::Done(_))));
    panel.sync(&app);
    let steps = app.session.undo.len();
    move_n1(&mut panel, &mut app, 50.0);
    panel.sync(&app);
    assert!(panel.regen.stale);
    app.run("edit.undo", json!({})).unwrap();
    panel.sync(&app);
    assert!(!panel.regen.stale && app.session.undo.len() == steps && !app.session.redo.is_empty());
    // Done again it owes one again.
    move_n1(&mut panel, &mut app, 50.0);
    panel.sync(&app);
    assert!(panel.regen.stale);
}
