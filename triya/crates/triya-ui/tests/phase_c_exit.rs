// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 C.5, the usability run: reference vessel A modelled from a template in the Vessel
//! workspace with at most 25 actions, every action a real pointer or keyboard event on the drawn
//! workspace (found by the handles it publishes, as the control-channel script finds them).
//!
//! An action is one click, one typed value (click into the field, type, Enter) or one paste.
//! Waiting for the solid is not an action. The target is vessel A's shell stack (skirt, 2:1
//! bottom head, two courses, cone, upper course, F&D top head), its anchor chairs, nozzles N1–N5,
//! manway M1 and lifting lugs L1–L2, each where vessel A has it (to the 10 mm and 5° the tools
//! snap to); vessel A's stiffening ring, limpet coil and the nozzles' special frames (hillside,
//! tangential, tilted) are detail added afterwards in the inspector and are not counted.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use serde_json::Value;
use solidcraft_engine::Session;
use solidcraft_ui_egui::scenario::{handle_at, rect_of};
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::vessel::VesselPanel;
use triya_vessel::VesselDoc;

const VESSEL_A: &str = include_str!("../../triya-vessel/tests/reference/vessel-a.json");

/// The workspace in a headless window, driven by events.
struct Run {
    app: Box<SolveApp>,
    window: egui::Vec2,
    panel: VesselPanel,
    ctx: egui::Context,
    time: f64,
    pointer: Pos2,
    modifiers: Modifiers,
    actions: Vec<String>,
}

impl Run {
    fn new() -> Run {
        triya_ui::register().unwrap();
        let ctx = egui::Context::default();
        solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
        let mut r = Run {
            app: Box::new(SolveApp::new(Session::default(), Services::default())),
            window: vec2(1600.0, 1000.0),
            panel: VesselPanel::default(),
            ctx,
            time: 0.0,
            pointer: pos2(800.0, 500.0),
            modifiers: Modifiers::NONE,
            actions: Vec::new(),
        };
        r.frames(3);
        r
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.window)),
            time: Some(self.time),
            events: [vec![Event::ModifiersChanged(self.modifiers)], events].concat(),
            ..Default::default()
        };
        // As the shells do: the panel sees the raw input before the app.
        self.panel.raw_input_hook(&self.app, &self.ctx, &mut raw);
        let (app, panel) = (&mut self.app, &mut self.panel);
        let mut out = self.ctx.run_ui(raw, |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
            let ctx = ui.ctx().clone();
            panel.show(app, &ctx);
        });
        out.textures_delta.clear();
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(Vec::new());
        }
    }

    /// Frames until the solid has caught up with the model (the person waits too).
    fn settle(&mut self) {
        let t0 = std::time::Instant::now();
        loop {
            self.frames(2);
            if !self.panel.regen.busy() && !self.panel.regen.stale {
                break;
            }
            assert!(t0.elapsed().as_secs() < 900, "the regeneration did not finish");
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        self.frames(2);
    }

    fn handle(&self, name: &str) -> Pos2 {
        let key = format!("triya:{name}");
        handle_at(&key).or_else(|| rect_of(&key).map(|r| r.center())).unwrap_or_else(|| panic!("no handle `{key}` drawn"))
    }

    fn press(&mut self, at: Pos2, button: PointerButton) {
        self.pointer = at;
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Event::PointerButton { pos: at, button, pressed: true, modifiers: self.modifiers }]);
        self.frame(vec![Event::PointerButton { pos: at, button, pressed: false, modifiers: self.modifiers }]);
        self.frames(2);
    }

    /// One action: a click at `at`.
    fn click_at(&mut self, at: Pos2, what: &str) {
        self.actions.push(what.to_string());
        self.press(at, PointerButton::Primary);
    }

    /// One action: a click on the widget published as `triya:<name>`.
    fn click(&mut self, name: &str, what: &str) {
        let at = self.handle(name);
        self.click_at(at, what);
    }

    /// Two actions: right-click `name`, then the menu row published as `triya:menu:<row>`.
    fn menu(&mut self, name: &str, row: &str, what: &str) {
        let at = self.handle(name);
        self.actions.push(format!("{what} (open the menu)"));
        self.press(at, PointerButton::Secondary);
        let row_at = self.handle(&format!("menu:{row}"));
        self.click_at(row_at, what);
    }

    /// One action: type `text` into the field published as `triya:field:<key>`, then Enter.
    fn type_in(&mut self, key: &str, text: &str, what: &str) {
        let at = rect_of(&format!("triya:field:{key}")).unwrap_or_else(|| panic!("no field `{key}`")).center();
        self.actions.push(what.to_string());
        self.press(at, PointerButton::Primary);
        // Select what is there, then type over it.
        self.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        self.frame(vec![Event::Text(text.into())]);
        self.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        self.frames(3);
    }

    /// One action: paste `text` (Ctrl+V with nothing focused).
    fn paste(&mut self, text: &str, what: &str) {
        self.actions.push(what.to_string());
        self.frame(vec![Event::Paste(text.into())]);
        self.frames(3);
    }

    fn doc(&self) -> VesselDoc {
        triya_vessel::commands::stored_doc(&self.app.session).unwrap()
    }

    /// Where on the screen the 3D view shows the vessel's surface at element `host`, `along` mm
    /// from its start (heads: at `radius` from the axis), at azimuth `angle`: the pixel whose pick
    /// lands nearest, searched around the point's projection.
    fn on_surface(&self, host: &str, along: Option<f64>, radius: Option<f64>, angle: f64) -> Pos2 {
        let doc = self.doc();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let vp = self.app.viewport.rect.unwrap();
        let proj = solidcraft_ui_egui::viewport::projection(&self.app, vp);
        let st = r.station(host).unwrap().clone();
        let dir = triya_vessel::nozzle::azimuth(&doc.global, angle);
        let z = along.map_or((st.z_from + st.z_to) / 2.0, |a| st.z_from + a);
        let rad = radius.unwrap_or(st.r_from.max(st.r_to) + st.thickness);
        let guess = proj
            .to_screen(solidcraft_engine::kernel::api::Vec3 { x: dir[0] * rad, y: dir[1] * rad, z })
            .unwrap_or_else(|| panic!("{host}: off the view"));
        let mut best = (f64::INFINITY, guess);
        for dy in -100..=100 {
            for dx in -100..=100 {
                let p = guess + vec2(2.0 * dx as f32, 2.0 * dy as f32);
                let (o, d) = proj.ray(p);
                let Some(hit) = triya_vessel::shapes::pick(&doc, &r, [o.x, o.y, o.z], [d.x, d.y, d.z]) else { continue };
                if hit.host != host {
                    continue;
                }
                let da = hit.angle_deg.map_or(180.0, |a| ((a - angle + 540.0).rem_euclid(360.0) - 180.0).abs());
                let err = match (along, radius) {
                    (Some(a), _) => (hit.from_host_mm - a).abs() + da * 10.0,
                    (_, Some(rr)) => (hit.radius_mm - rr).abs() + da * rr.to_radians(),
                    _ => da,
                };
                if err < best.0 {
                    best = (err, p);
                }
            }
        }
        assert!(best.0 < 60.0, "{host}: nothing on the view within reach ({} at {:?}; guess {guess:?}, view {vp:?})", best.0, best.1);
        best.1
    }
}

/// Where an attachment sits: (host, elevation from the datum or its radius on a head, angle).
fn spot(doc: &VesselDoc, id: &str) -> (String, f64, f64) {
    let a = doc.attachments.iter().find(|a| a.mark.as_deref().unwrap_or(&a.id) == id).unwrap_or_else(|| panic!("no {id}"));
    let r = triya_vessel::eval::resolve(doc).unwrap();
    let host_kind = r.station(&a.host).map(|s| s.kind).unwrap_or("?");
    let where_ = if host_kind == "head" {
        match a.frame {
            triya_vessel::model::Frame::ParallelToAxis { radius_mm } | triya_vessel::model::Frame::HeadRadialAtR { radius_mm } => radius_mm,
            _ => 0.0,
        }
    } else {
        let from = r.station(&a.host).unwrap().z_from;
        match a.axial.reference {
            triya_vessel::model::AxialRef::Datum => a.axial.mm,
            triya_vessel::model::AxialRef::HostFrom => from + a.axial.mm,
        }
    };
    (host_kind.to_string(), where_, a.angle_deg)
}

#[test]
fn vessel_a_from_a_template_in_25_actions() {
    let mut run = Run::new();
    // Joined nozzles off for the quicker look (a checkbox on the workspace's status row; not
    // counted: it changes how long the waits are, not what is modelled).
    run.panel.join_nozzles = Some(false);

    // 1. The VESSEL tab.
    let tab = handle_at(&format!("tab:{}", triya_vessel::commands::TAB))
        .unwrap_or_else(|| panic!("no VESSEL tab among {:?}", solidcraft_ui_egui::scenario::handles("tab:")));
    run.click_at(tab, "VESSEL tab");
    assert_eq!(run.app.ui.tab, triya_vessel::commands::TAB);
    // 2–4. Templates…, the diameter, Create (the first template, a vertical drum on a skirt, is
    // picked already).
    run.click("templates", "Templates…");
    run.frames(2);
    let d = rect_of("triya:gallery:diameter").expect("the wizard's diameter").center();
    run.actions.push("diameter 1600".into());
    run.press(d, PointerButton::Primary);
    run.frame(vec![Event::Text("1600".into())]);
    run.frames(2);
    let ok = handle_at("dialog:ok").expect("Create");
    run.click_at(ok, "Create");
    run.settle();
    let doc = run.doc();
    let shell = run.panel.selected_element.clone().expect("the main course is selected");
    assert_eq!(doc.element(&shell).unwrap().kind.name(), "cylinder");

    // 5–6. A second course on it, 2500 long.
    run.click("quick:cylinder", "+ Cylinder");
    let c2 = run.panel.selected_element.clone().unwrap();
    run.type_in(&format!("{c2}/length_mm"), "2500", "course length 2500");
    // 7–8. The cone, its upper end 2200 (it starts 800 long from 1600).
    run.click("quick:cone", "+ Cone");
    let cone = run.panel.selected_element.clone().unwrap();
    run.type_in(&format!("{cone}/cone_hi"), "2200", "cone upper end 2200");
    // 9–10. The upper course, 2000 long.
    run.click("quick:cylinder", "+ Cylinder");
    let c3 = run.panel.selected_element.clone().unwrap();
    run.type_in(&format!("{c3}/length_mm"), "2000", "upper course length 2000");
    // 11–12. The top head becomes an F&D head.
    let top = run.doc().elements.last().unwrap().id.clone();
    run.click(&format!("tree:{top}"), "select the top head");
    run.click("quick:head:asme_fd", "+ F&D Head");
    // 13–14. The skirt 2500 high.
    let skirt = run.doc().elements.first().unwrap().id.clone();
    run.click(&format!("tree:{skirt}"), "select the skirt");
    run.type_in(&format!("{skirt}/height_mm"), "2500", "skirt height 2500");
    run.settle();

    // 15–16. The manway on the top head, 600 off the axis at 180°.
    run.click("place:manway", "Place Manway");
    let at = run.on_surface(&top, None, Some(600.0), 180.0);
    run.click_at(at, "click the top head");
    run.settle();
    // 17–18. A lifting lug on the upper course, 1000 up at 90°.
    run.click("place:lifting_lug", "Place Lug");
    let at = run.on_surface(&c3, Some(1000.0), None, 90.0);
    run.click_at(at, "click the upper course");
    // 19–20. Its mirror image at 270° (the tree's context menu).
    let lug = run.panel.selected_attachment.clone().unwrap_or_else(|| {
        panic!(
            "no lug selected: {:?}; tool {:?}; attachments {:?}",
            run.panel.error(),
            run.panel.place.as_ref().map(|t| t.kind),
            run.doc().attachments.iter().map(|a| (&a.id, &a.mark)).collect::<Vec<_>>()
        )
    });
    run.menu(&format!("tree:{lug}"), "mirror", "Mirror");
    run.settle();

    // 21–23. The datasheet's nozzle table, pasted from a spreadsheet: N1–N3 update the
    // template's three nozzles, N4 and N5 are new, M1 takes vessel A's 24 in.
    run.click("page:schedule", "Schedule page");
    let table = "Nozzle\tSize\tRating\tElevation\tOrientation\tRadius\tService\n\
                 N1\t6\t150\t600\t0\t\tInlet\n\
                 N2\t3\t300\t4500\t90\t\tVapour out\n\
                 N3\t2\t150\t3840\t135\t\tLevel\n\
                 N4\t2\t300\t2200\t225\t\tTemperature\n\
                 N5\t2\t150\t-400\t270\t400\tDrain\n\
                 M1\t24\t150\t\t\t\tManway\n";
    run.paste(table, "paste the nozzle table");
    run.click("schedule:apply", "Add to the vessel");
    run.settle();
    assert!(run.panel.error().is_none(), "{:?}", run.panel.error());

    // The result against vessel A.
    let got = run.doc();
    let want = triya_vessel::VesselDoc::from_json(VESSEL_A).unwrap();
    let (rg, rw) = (triya_vessel::eval::resolve(&got).unwrap(), triya_vessel::eval::resolve(&want).unwrap());
    let kinds = |r: &triya_vessel::Resolved| r.stations.iter().map(|s| s.kind).collect::<Vec<_>>();
    assert_eq!(kinds(&rg), kinds(&rw), "the stack");
    // Where each element starts, where each course ends, and the diameters. A head's own length
    // is its straight flange and depth, detail typed later in the inspector (the template's
    // straight flange is 40, vessel A's top head has 50).
    for (g, w) in rg.stations.iter().zip(&rw.stations) {
        let end = |s: &triya_vessel::Station| if s.kind == "head" { s.z_from } else { s.z_to };
        for (a, b, what) in [(g.z_from, w.z_from, "start"), (end(g), end(w), "end"), (g.diameter_mm, w.diameter_mm, "diameter")] {
            assert!((a - b).abs() < 1.0, "{} {what}: {a} (vessel A {b})", w.id);
        }
    }
    assert_eq!(got.elements.last().map(super_preset), want.elements.last().map(super_preset), "the top head's type");
    for id in ["N1", "N2", "N3", "N4", "N5", "M1"] {
        let (gk, gw, ga) = spot(&got, id);
        let (wk, ww, wa) = spot(&want, id);
        assert_eq!(gk, wk, "{id}: on a {gk}, vessel A's on a {wk}");
        assert!((gw - ww).abs() <= 25.0 && (ga - wa).abs() < 1e-6, "{id}: {gw} at {ga}° (vessel A: {ww} at {wa}°)");
        let size = |d: &VesselDoc| match &d.attachments.iter().find(|a| a.mark.as_deref().unwrap_or(&a.id) == id).unwrap().kind {
            triya_vessel::model::AttachmentKind::Nozzle { nps, flange, .. } => (nps.clone(), flange.as_ref().map(|f| f.class)),
            _ => panic!("{id} is not a nozzle"),
        };
        assert_eq!(size(&got), size(&want), "{id}: size and class");
    }
    let lugs: Vec<_> = got.attachments.iter().filter(|a| a.kind.name() == "lifting_lug").map(|a| (a.host.clone(), a.angle_deg)).collect();
    assert_eq!(lugs.iter().map(|l| l.1).collect::<Vec<_>>(), [90.0, 270.0], "{lugs:?}");
    let chairs: Vec<_> = got.attachments.iter().filter(|a| a.kind.name() == "anchor_chair").collect();
    assert_eq!(chairs.len(), 1);
    // The solid is there and current.
    assert!(!run.app.session.model.state().bodies.is_empty());
    assert!(!run.panel.regen.stale);

    println!("C.5: {} actions", run.actions.len());
    for (k, a) in run.actions.iter().enumerate() {
        println!("  {:>2}. {a}", k + 1);
    }
    assert!(run.actions.len() <= 25, "{} actions: {:?}", run.actions.len(), run.actions);
}

fn super_preset(e: &triya_vessel::model::Element) -> String {
    serde_json::to_value(e).ok().and_then(|v| v.get("preset").and_then(Value::as_str).map(str::to_string)).unwrap_or_default()
}

/// A value typed into the inspector is applied when the person clicks another element instead
/// of pressing Enter, even when the press and release come in one frame (as the control channel
/// sends them): the field gives up the keyboard before the selection changes what it shows.
#[test]
fn a_typed_value_is_kept_when_another_element_is_clicked() {
    let mut run = Run::new();
    run.panel.no_auto_regen = true;
    run.app.run("vessel.template.new", serde_json::json!({"template": "vertical-skirt", "replace": true})).unwrap();
    run.app.ui.tab = triya_vessel::commands::TAB.to_string();
    run.frames(3);
    run.click("tree:E2", "select the course");
    let at = rect_of("triya:field:E2/length_mm").expect("the length field").center();
    run.press(at, PointerButton::Primary);
    run.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    run.frame(vec![Event::Text("2600".into())]);
    // No Enter: a click on the bottom head's row, pressed and released in one frame.
    let row = run.handle("tree:E1");
    run.frame(vec![Event::PointerMoved(row)]);
    run.frame(vec![
        Event::PointerButton { pos: row, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos: row, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ]);
    run.frames(3);
    assert_eq!(run.panel.selected_element.as_deref(), Some("E1"));
    let doc = run.doc();
    let length = doc.element("E2").and_then(|e| match e.kind {
        triya_vessel::model::ElementKind::Cylinder { length_mm } => Some(length_mm),
        _ => None,
    });
    assert_eq!(length, Some(2600.0), "the typed length was applied");
}

/// Escape in a field drops what was typed: the vessel stays as it was, the field shows its own
/// value again, and the part stays selected.
#[test]
fn escape_drops_what_was_typed_in_a_field() {
    let mut run = workspace("vessel-a", 1600.0, 1000.0);
    run.panel.no_auto_regen = true;
    run.click("tree:E2", "select the course");
    let (was, revision) = (serde_json::to_value(run.doc()).unwrap(), run.app.session.revision);
    // A number field and a text field.
    for (field, typed) in [("field:E2/length_mm", "2600"), ("field:E2/material", "SA-240 316L")] {
        let at = rect_of(&format!("triya:{field}")).expect("the field").center();
        run.press(at, PointerButton::Primary);
        run.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
        run.frame(vec![Event::Text(typed.into())]);
        run.frame(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        run.frames(3);
        assert!(serde_json::to_value(run.doc()).unwrap() == was, "{field}: `{typed}` was applied");
        assert_eq!(run.app.session.revision, revision, "{field}: no undo step");
        assert_eq!(run.panel.selected_element.as_deref(), Some("E2"));
        // Left again without typing, nothing of it comes back.
        run.press(at, PointerButton::Primary);
        run.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        run.frames(3);
        assert!(serde_json::to_value(run.doc()).unwrap() == was, "{field}: `{typed}` came back");
    }
}

/// An automatic regeneration waits while a button is held or a field has the keyboard (in the
/// browser one that starts between a press and its release turned a click into a long press, so
/// a field clicked right after a quick add never got the keyboard), and runs once the person is
/// done.
#[test]
fn an_automatic_regeneration_waits_while_a_field_is_typed_in() {
    let mut run = Run::new();
    run.app.run("vessel.template.new", serde_json::json!({"template": "vertical-skirt", "replace": true})).unwrap();
    run.app.ui.tab = triya_vessel::commands::TAB.to_string();
    run.settle();
    run.click("quick:cylinder", "+ Cylinder");
    assert!(run.panel.regen.stale, "the quick add owes a regeneration");
    // A press held past the pause: nothing starts.
    let field = rect_of("triya:field:E4/length_mm").expect("the new course's length field").center();
    run.pointer = field;
    run.frame(vec![Event::PointerMoved(field)]);
    run.frame(vec![Event::PointerButton { pos: field, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    run.frames(3);
    assert!(!run.panel.regen.busy(), "a regeneration started under a held button");
    run.frame(vec![Event::PointerButton { pos: field, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    run.frames(2);
    // The field has the keyboard: still nothing.
    assert!(run.ctx.text_edit_focused(), "the click gave the field the keyboard");
    std::thread::sleep(std::time::Duration::from_millis(500));
    run.frames(3);
    assert!(!run.panel.regen.busy() && run.panel.regen.stale, "a regeneration started while the field had the keyboard");
    run.frame(vec![Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    run.frame(vec![Event::Text("2500".into())]);
    run.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    run.settle();
    let length = run.doc().element("E4").and_then(|e| match e.kind {
        triya_vessel::model::ElementKind::Cylinder { length_mm } => Some(length_mm),
        _ => None,
    });
    assert_eq!(length, Some(2500.0));
    assert!(!run.panel.regen.stale, "the regeneration ran once the field was left");
}

/// The docks keep to their places in a 1440 px wide window with everything open: the strip ends
/// where the inspector starts, its drawing is under the heading and as wide as the strip (it was a
/// narrow box beside the heading, and the strip ran over the inspector), and the toolbar wraps its
/// groups instead of covering the view cube.
#[test]
fn the_docks_keep_to_their_places_at_1440() {
    let mut run = Run::new();
    run.panel.no_auto_regen = true;
    run.window = vec2(1440.0, 900.0);
    run.app.run("vessel.sample.open", serde_json::json!({"id": "vessel-a", "replace": true})).unwrap();
    run.app.ui.tab = triya_vessel::commands::TAB.to_string();
    run.frames(6);
    let area = |name: &str| run.ctx.memory(|m| m.area_rect(egui::Id::unique(name))).unwrap_or_else(|| panic!("no area {name}"));
    let (strip, inspector, toolbar) = (area("triya_strip"), area("triya_inspector"), area("triya_vessel_toolbar"));
    assert!(strip.right() <= inspector.left(), "{strip:?} {inspector:?}");
    let drawing = rect_of("triya:strip").unwrap();
    let wheel = rect_of("triya:wheel").unwrap();
    assert!(drawing.width() > 0.6 * strip.width() && drawing.top() > strip.top() + 20.0, "{drawing:?} in {strip:?}");
    assert!(drawing.right() < wheel.left() && wheel.right() < strip.right() && drawing.bottom() < strip.bottom(), "{drawing:?} {wheel:?} {strip:?}");
    assert!(toolbar.right() <= 1440.0 - 110.0 && toolbar.bottom() < inspector.top(), "{toolbar:?} {inspector:?}");
    assert!(rect_of("triya:view").unwrap().top() >= toolbar.bottom());
}

/// The vessel workspace in a `w` by `h` window, showing `sample`, nothing regenerated.
fn workspace(sample: &str, w: f32, h: f32) -> Run {
    let mut run = Run::new();
    run.panel.no_auto_regen = true;
    run.window = vec2(w, h);
    run.app.run("vessel.sample.open", serde_json::json!({"id": sample, "replace": true})).unwrap();
    run.app.ui.tab = triya_vessel::commands::TAB.to_string();
    run.frames(8);
    run
}

/// In a laptop's window the docks end above the History bar and below the ribbon, and the tree
/// covers the Browser behind it.
#[test]
fn the_docks_leave_the_history_bar_free_on_a_laptop() {
    for (w, h) in [(1440.0, 900.0), (1536.0, 730.0), (1280.0, 585.0)] {
        let mut run = workspace("vessel-a", w, h);
        let frame = run.app.universal_panel_frame().expect("upstream's panels are laid out");
        let of = |id: &str| {
            let s = frame.layout.sections.iter().find(|s| s.instance.0 == id);
            s.map(|s| solidcraft_ui_egui::panel_runtime::egui_rect(s.outer))
        };
        let history = of("history").expect("the History bar");
        let area = |name: &str| run.ctx.memory(|m| m.area_rect(egui::Id::unique(name))).unwrap_or_else(|| panic!("no area {name}"));
        for dock in ["triya_tree", "triya_inspector", "triya_strip"] {
            let r = area(dock);
            assert!(r.bottom() <= history.top() + 0.5, "{w}x{h}: {dock} {r:?} over the History bar {history:?}");
            assert!(r.height() > 60.0, "{w}x{h}: {dock} {r:?}");
        }
        if let Some(browser) = of("browser") {
            assert!(area("triya_tree").right() >= browser.right() - 0.5, "{w}x{h}: the Browser {browser:?} shows beside the tree");
        }
        // A nozzle's section picture under its fields, open and folded, makes the dock no taller.
        run.click("tree:N1", "select N1");
        for _ in 0..2 {
            run.frames(3);
            let r = run.ctx.memory(|m| m.area_rect(egui::Id::unique("triya_inspector"))).expect("the inspector");
            assert!(r.bottom() <= history.top() + 0.5, "{w}x{h}: with the section picture {r:?} over the History bar {history:?}");
            run.click("section:fold", "fold or open the picture");
        }
    }
}

/// Press on `from`, drag to `to` and let go, a frame each as the mouse does it.
fn drag(run: &mut Run, from: Pos2, to: Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    run.frame(vec![Event::PointerMoved(from)]);
    run.frame(vec![button(from, true)]);
    for k in [0.3_f32, 0.7, 1.0] {
        run.frame(vec![Event::PointerMoved(from + (to - from) * k)]);
    }
    run.frames(2);
    run.frame(vec![button(to, false)]);
    run.frames(3);
}

/// A nozzle and a seam dragged on the elevation strip stay where they are let go (the release
/// frame has no press position any more, and both jumped back), in one undo step each.
#[test]
fn a_drag_on_the_strip_is_kept() {
    let mut run = workspace("vessel-a", 1600.0, 1000.0);
    let level = |run: &Run, id: &str| spot(&run.doc(), id).1;
    let (was, undo) = (level(&run, "N1"), run.app.session.undo.len());
    let at = run.handle("strip:nozzle:N1");
    drag(&mut run, at, at + vec2(-40.0, 0.0));
    let now = level(&run, "N1");
    assert!((now - was).abs() > 20.0, "N1 stayed at {was} (now {now})");
    assert_eq!(run.app.session.undo.len(), undo + 1, "one undo step");

    let length = |run: &Run| match run.doc().element("E2").map(|e| e.kind.clone()) {
        Some(triya_vessel::model::ElementKind::Cylinder { length_mm }) => length_mm,
        _ => 0.0,
    };
    let was = length(&run);
    let at = run.handle("strip:seam:E2");
    drag(&mut run, at, at + vec2(30.0, 0.0));
    assert!((length(&run) - was).abs() > 20.0, "E2 stayed {was} long");
}

/// Marks at one angle or height stand beside each other on the wheel and on the strip, inside
/// the drawing, and a click on a mark selects its part (of two markers at one angle only the
/// upper one's grip can be reached).
#[test]
fn marks_that_share_a_place_can_all_be_read_and_clicked() {
    for (w, h) in [(1600.0, 1000.0), (1280.0, 585.0)] {
        let mut run = workspace("vessel-a", w, h);
        for drawing in ["wheel", "strip"] {
            let within = rect_of(&format!("triya:{drawing}")).expect("the drawing").expand(0.5);
            let marks: Vec<(String, Rect)> =
                run.doc().attachments.iter().filter_map(|a| Some((a.id.clone(), rect_of(&format!("triya:{drawing}:mark:{}", a.id))?))).collect();
            assert!(marks.len() >= 6, "{w}x{h}: {drawing} {marks:?}");
            for (i, (a, ra)) in marks.iter().enumerate() {
                assert!(within.contains_rect(*ra), "{w}x{h}: {a} {ra:?} leaves the {drawing} {within:?}");
                for (b, rb) in &marks[i + 1..] {
                    assert!(!ra.shrink(0.1).intersects(rb.shrink(0.1)), "{w}x{h}: {a} {ra:?} over {b} {rb:?} on the {drawing}");
                }
            }
        }
        // N5 and the lug L2 are both at 270 degrees.
        for id in ["N5", "L2", "N5"] {
            run.click(&format!("wheel:mark:{id}"), "a mark on the wheel");
            run.frames(2);
            assert_eq!(run.panel.selected_attachment.as_deref(), Some(id), "{w}x{h}");
        }
    }
}

/// On a laptop's window every material field shows a long name whole, and the list beside it gives
/// the vessel, a nozzle's flange and its automatic choice back, each with a click.
#[test]
fn a_material_is_picked_from_the_list_on_a_laptop() {
    let mut run = workspace("vessel-a", 1280.0, 720.0);
    run.panel.no_auto_regen = true;
    run.click("tree:vessel", "the vessel's page");
    let field = |key: &str| rect_of(&format!("triya:field:{key}")).unwrap_or_else(|| panic!("no field {key}"));
    // "SA-387 Gr.11 Cl.2" is some 125 points wide.
    for key in ["global/material", "global/materials/pipe", "global/materials/forging", "global/materials/bolting"] {
        assert!(field(key).width() >= 150.0, "{key}: {:?}", field(key));
    }
    run.click("material:list:global/material", "the list of plates");
    run.click("material:pick:SA-516 Gr.60", "SA-516 Gr.60");
    assert_eq!(run.doc().global.default_material, "SA-516 Gr.60");
    // A search goes over every form.
    run.click("material:list:global/materials/forging", "the list of forgings");
    run.click("material:search", "the search");
    run.frame(vec![Event::Text("350 lf2".into())]);
    run.frames(2);
    run.click("material:pick:SA-350 LF2", "SA-350 LF2");
    assert_eq!(run.doc().global.materials.forging.as_deref(), Some("SA-350 LF2"));

    run.click("tree:N1", "nozzle N1");
    let n1 = |run: &Run| run.doc().attachments.iter().find(|a| a.id == "N1").cloned().unwrap();
    assert!(field("N1/materials/flange").width() >= 150.0, "{:?}", field("N1/materials/flange"));
    let flange = |run: &Run| triya_vessel::material::of_nozzle(&run.doc().global, &n1(run), triya_vessel::model::NozzlePart::Flange);
    assert_eq!(flange(&run), "SA-350 LF2", "as the vessel");
    // Down the panel to the nozzle's parts.
    for _ in 0..40 {
        let at = field("N1/materials/flange").center();
        if at.y < 560.0 {
            break;
        }
        run.frame(vec![Event::PointerMoved(egui::pos2(at.x, 420.0))]);
        run.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -60.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }]);
        run.frames(12);
    }
    run.click("material:list:N1/materials/flange", "the list for the flange");
    run.click("material:search", "the search");
    run.frame(vec![Event::Text("f316l".into())]);
    run.frames(2);
    run.click("material:pick:SA-182 F316L", "SA-182 F316L");
    assert_eq!(flange(&run), "SA-182 F316L");
    run.click("material:list:N1/materials/flange", "the list for the flange");
    run.click("material:automatic", "automatic");
    assert_eq!(flange(&run), "SA-350 LF2");
}

/// Delete takes away the part selected in the workspace, and leaves a text field's keys alone.
#[test]
fn delete_takes_away_the_selected_part() {
    let mut run = workspace("vessel-a", 1600.0, 1000.0);
    let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    let has = |run: &Run, id: &str| run.doc().attachments.iter().any(|a| a.id == id);
    run.click("tree:N2", "select N2");
    run.frame(vec![key(Key::Delete)]);
    run.frames(2);
    assert!(!has(&run, "N2") && has(&run, "N1"));
    run.app.run("edit.undo", serde_json::json!({})).unwrap();
    run.frames(2);
    assert!(has(&run, "N2"), "one undo brings it back");
    // In a field the key is the field's.
    run.click("tree:E2", "select E2");
    let field = rect_of("triya:field:E2/length_mm").unwrap().center();
    run.press(field, PointerButton::Primary);
    run.frame(vec![key(Key::Delete)]);
    run.frames(2);
    assert!(run.doc().element("E2").is_some());
}

/// The ribbon's buttons do something in the window: *Change Datum* opens the vessel's settings,
/// *Add Nozzle* adds one to the selected element where there is room for it.
#[test]
fn the_ribbons_buttons_are_answered_by_the_window() {
    let mut run = workspace("vessel-a", 1600.0, 1000.0);
    run.click("tree:E2", "select E2");
    run.app.run("vessel.datum.start", serde_json::json!({})).unwrap();
    run.frames(2);
    assert!(run.panel.selected_element.is_none() || run.panel.page == triya_ui::vessel::Page::Inspector);
    run.click("tree:E3", "select E3");
    let before = run.doc().attachments.len();
    for _ in 0..2 {
        run.app.run("vessel.attachment.add.start", serde_json::json!({})).unwrap();
        run.frames(3);
        run.click("tree:E3", "select E3 again");
    }
    let doc = run.doc();
    assert_eq!(doc.attachments.len(), before + 2);
    let (a, b) = (&doc.attachments[before], &doc.attachments[before + 1]);
    assert_eq!((a.host.as_str(), b.host.as_str()), ("E3", "E3"), "on the selected element");
    assert!(a.angle_deg != b.angle_deg || a.axial.mm != b.axial.mm, "one inside the other: {a:?} {b:?}");
}
