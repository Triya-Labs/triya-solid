// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T5.3 and T5.4: the attachment page and the plan-view widget. Picking a vessel body in the
//! 3D view selects its element or attachment; adding a nozzle from the panel stores exactly what
//! the same `vessel.attachment.add` from MCP stores; angles snap 22.5° on shells and 5° on heads;
//! the plan view paints every attachment at its angle with the 0° reference.

use serde_json::{Value, json};
use solidcraft_engine::{Sel, Session};
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::vessel::edits;
use triya_ui::vessel::nozzle_parts as parts;
use triya_ui::vessel::{Page, VesselPanel};

const VESSEL_A: &str = include_str!("../../triya-vessel/tests/reference/vessel-a.json");

fn app_with(doc: &str) -> SolveApp {
    triya_ui::register().unwrap();
    let mut app = SolveApp::new(Session::default(), Services::default());
    let doc: Value = serde_json::from_str(doc).unwrap();
    app.run("vessel.new", json!({"doc": doc})).unwrap();
    app.ui.tab = triya_vessel::commands::TAB.into();
    app
}

fn painted(panel: &mut VesselPanel, app: &mut SolveApp) -> String {
    let ctx = egui::Context::default();
    let mut text = String::new();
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

fn doc(s: &Session) -> triya_vessel::VesselDoc {
    triya_vessel::commands::stored_doc(s).unwrap()
}

#[test]
fn the_attachment_page_follows_the_3d_selection() {
    let mut app = app_with(VESSEL_A);
    let mut panel = VesselPanel::default();
    panel.page = Page::Attachments;
    // N1's join failed at the last regenerate: the list says so.
    app.run("vessel.set", json!({"patch": [{"op": "add", "path": "/attachments/0/flags", "value": {"boolean_failed": true}}]})).unwrap();
    // A face of N3's flange picked in the view selects N3; a shell body selects its element.
    app.session.selection = vec![Sel::Body { name: "Vessel N3 flange".into() }];
    let text = painted(&mut panel, &mut app);
    assert_eq!(panel.selected_attachment.as_deref(), Some("N3"));
    for want in ["N1", "N2", "N4", "Nozzle", "separate", "N3 · Nozzle", "Host", "Outside projection", "Inside projection", "snaps to 22.5°"] {
        assert!(text.contains(want), "`{want}` not painted:\n{text}");
    }
    app.session.selection = vec![Sel::Body { name: "Vessel E3".into() }];
    let text = painted(&mut panel, &mut app);
    assert_eq!(panel.selected_element.as_deref(), Some("E3"));
    assert!(text.contains("Add on E3"), "{text}");
    // A vertex of N2's flange (a corner pick) selects N2.
    app.session.selection =
        vec![Sel::Vertex { body: "Vessel N2 flange".into(), point: solidcraft_engine::kernel::api::Vec3 { x: 0.0, y: 0.0, z: 0.0 } }];
    painted(&mut panel, &mut app);
    assert_eq!(panel.selected_attachment.as_deref(), Some("N2"));
    // Following can be switched off.
    panel.no_follow = true;
    app.session.selection = vec![Sel::Body { name: "Vessel E2".into() }];
    painted(&mut panel, &mut app);
    assert_eq!(panel.selected_element.as_deref(), Some("E3"));
    assert!(panel.take_queued().is_empty(), "drawing alone changes nothing");
}

/// The right edge of the farthest text and field in a shape.
fn right_edge(shape: &egui::Shape) -> f32 {
    match shape {
        egui::Shape::Vec(v) => v.iter().map(right_edge).fold(0.0, f32::max),
        egui::Shape::Noop => 0.0,
        // (an empty shape has no edge)
        s => Some(s.visual_bounding_rect().right()).filter(|x| x.is_finite()).unwrap_or(0.0),
    }
}

/// Draw the attachment page `width` wide with `doc`'s nozzle `id` picked, and give the text painted
/// and the right edge of the farthest thing in it.
fn page_at(app: &mut SolveApp, page: Page, id: &str, width: f32) -> (String, f32) {
    let mut panel = VesselPanel::default();
    app.session.selection = vec![Sel::Body { name: format!("Vessel {id} neck") }];
    let ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_fonts(&ctx);
    solidcraft_theme::apply(&ctx);
    let (mut right, mut text) = (0.0_f32, String::new());
    for _ in 0..5 {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 3000.0));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            ui.set_max_width(width);
            panel.sync(app);
            panel.select_attachment(id);
            panel.page = page;
            panel.contents(app, ui);
        });
        out.textures_delta.clear();
        text.clear();
        out.shapes.iter().for_each(|c| collect(&c.shape, &mut text));
        // (the table of attachments above scrolls sideways in its own frame)
        right = out.shapes.iter().map(|c| right_edge(&c.shape).min(c.clip_rect.right())).fold(0.0, f32::max);
    }
    assert_eq!(panel.selected_attachment.as_deref(), Some(id));
    assert!(panel.take_queued().is_empty(), "drawing alone changes nothing");
    (text, right)
}

/// The inspector is 394 wide inside its card on a laptop, 304 in a window under 1200 points: a
/// nozzle's rows stay in it, with every control of every part in reach.
#[test]
fn a_nozzles_rows_fit_the_panel() {
    let full = json!([
        {"op": "add", "path": "/attachments/0/pad", "value": {"width_mm": 100, "thickness_mm": 10, "halves": true, "tell_tale_mm": 11}},
        {"op": "add", "path": "/attachments/0/extra_pads", "value": [{"width_mm": 60, "thickness_mm": 10}]},
        {"op": "add", "path": "/attachments/0/manway", "value": {"davit": true}},
        {"op": "add", "path": "/attachments/0/gasket", "value": {"kind": "spiral_wound"}},
        {"op": "add", "path": "/attachments/0/bolting", "value": {"nuts": true}},
        {"op": "add", "path": "/attachments/0/internal",
         "value": {"length_mm": 300, "elbow": {"turn": "down", "leg_mm": 200}, "perforations": {"count": 6, "dia_mm": 10}, "capped": true}},
        {"op": "add", "path": "/attachments/0/vortex_breaker", "value": {"style": "cross"}},
        {"op": "add", "path": "/attachments/0/flange/holes", "value": {"at": "turned", "deg": 7.5}},
    ]);
    let covered = json!([{"op": "add", "path": "/attachments/0/blind_cover", "value": true}]);
    let bevelled = json!([{"op": "remove", "path": "/attachments/0/flange"}, {"op": "add", "path": "/attachments/0/weld_prep", "value": {}}]);
    let coupling = json!([{"op": "remove", "path": "/attachments/0/flange"}, {"op": "add", "path": "/attachments/0/nps", "value": "2"},
        {"op": "add", "path": "/attachments/0/attach", "value": "set_on"},
        {"op": "add", "path": "/attachments/0/projection", "value": {"from": "od", "mm": 40}},
        {"op": "add", "path": "/attachments/0/fitting", "value": {"type": "coupling", "class": 3000}}]);
    let barrel = json!([{"op": "add", "path": "/attachments/0/neck_type", "value": "heavy_barrel"}, {"op": "add", "path": "/attachments/0/neck_od_mm", "value": 400}]);
    let leaning = json!([{"op": "add", "path": "/attachments/0/frame", "value": {"type": "tilted", "tilt_deg": 30}},
        {"op": "add", "path": "/attachments/0/lean", "value": {"side_deg": -20}}]);
    let set = |field: &str, v: Value| json!({"op": "add", "path": format!("/attachments/0/{field}"), "value": v});
    let rolled = json!([
        {"op": "remove", "path": "/attachments/0/schedule"},
        set("neck_type", json!("rolled")), set("neck_od_mm", json!(168.275)), set("neck_thk_mm", json!(12.5)),
        set("pad", json!({"width_mm": 100, "thickness_mm": 10})), set("blind_cover", json!(true)),
        set("materials", json!({"neck": "SA-516 Gr 70N", "flange": "SA-105N", "cover": "SA-266 Gr 2"})),
        set("flange", json!({"standard": "custom", "type": "wn", "facing": "rf", "dims": {"od_mm": 279.4, "bolt_circle_mm": 241.3, "bolt_count": 8,
            "bolt_hole_mm": 22.2, "thickness_mm": 25.4, "hub_od_mm": 192.1, "hub_len_mm": 63.5, "rf_d_mm": 215.9, "rf_h_mm": 1.6, "bolt_dia_mm": 19.05}})),
    ]);
    let hub = json!([
        set("neck_type", json!("hub")),
        set("hub", json!({"thk_mm": 25.4, "height_mm": 60, "bevel_deg": 32.5})),
        set("flange", json!({"standard": "EN1092-1", "class": 100, "type": "wn", "facing": "rf"}))
    ]);
    let studding = json!([
        set("flange", json!({"standard": "B16.5", "class": 1500, "type": "studding", "facing": "rtj"})),
        set("projection", json!({"from": "od", "mm": 150}))
    ]);
    let elbow = json!([
        set("projection", json!({"from": "od", "mm": 1450})),
        set("outside_elbow", json!({"turn": "azimuth", "azimuth_deg": 137.5, "angle_deg": 67.5, "radius_mm": 228.6, "run_mm": 1200.5})),
    ]);
    let oval = json!([
        {"op": "remove", "path": "/attachments/0/schedule"}, {"op": "remove", "path": "/attachments/0/flange"},
        set("neck_type", json!("rolled")), set("neck_thk_mm", json!(12.5)), set("inside_projection_mm", json!(62.5)),
        set("oval", json!({"long_mm": 406.4, "short_mm": 304.8, "cover_thk_mm": 22.5})), set("manway", json!({})),
        set("pad", json!({"width_mm": 100, "thickness_mm": 10})),
    ]);
    let cases: [(&str, serde_json::Value, &[&str]); 11] = [
        ("a leaning nozzle", leaning, &["Tilt", "along", "sideways", "34.3° from square to the wall"]),
        ("an elbow and a run", elbow, &["Elbow outside", "To an angle", "on the vessel", "Own radius", "Run", "Flange"]),
        (
            "an elliptical manway",
            oval,
            &["Elliptical manway", "Opening", "long", "short", "Around the shell", "Cover inside", "thick", "Reinforcing pad"],
        ),
        (
            "rolled plate, a flange of its own size and materials",
            rolled,
            &[
                "Rolled plate neck",
                "Nominal size",
                "wall",
                "Own size",
                "Flange ring",
                "Bolting",
                "Flange hub",
                "Raised face",
                "Materials: 3 of its own",
                "Pad",
                "Cover",
            ],
        ),
        ("a hub", hub, &["Pipe with a hub", "Hub", "height", "taper", "EN 1092-1", "PN 100"]),
        ("a studding outlet", studding, &["Studding outlet", "Cl 1500", "RTJ"]),
        (
            "everything",
            full,
            &[
                "NPS 6",
                "Weld end",
                "Reinforcing pad",
                "davit",
                "hinge",
                "Inside projection",
                "Two halves",
                "Tell-tale hole",
                "Pad 2",
                "Opening",
                "Gasket",
                "Studs",
                "Pipe inside",
                "Elbow",
                "Sparger",
                "Capped end",
                "Vortex breaker",
                "Bolt holes",
                "Turned by an angle",
            ],
        ),
        ("a blind cover", covered, &["Blind cover", "With the cover", "with the cover"]),
        ("a weld end", bevelled, &["none: weld end", "Add flange", "Bevelled end", "land"]),
        ("a coupling", coupling, &["Coupling", "Cl 3000", "Half", "Its body"]),
        ("a heavy barrel", barrel, &["Heavy barrel", "Neck", "bore"]),
    ];
    for (what, patch, wants) in cases {
        let mut app = app_with(VESSEL_A);
        app.run("vessel.set", json!({"patch": patch})).unwrap_or_else(|e| panic!("{what}: {e}"));
        for (page, width) in [(Page::Inspector, 394.0), (Page::Inspector, 304.0), (Page::Attachments, 304.0)] {
            let (text, right) = page_at(&mut app, page, "N1", width);
            for want in wants {
                assert!(text.contains(want), "{what}: `{want}` not painted:\n{text}");
            }
            // Half a point for the stroke of the separators, which are as wide as the panel.
            assert!(right <= width + 0.5, "{what}: a row ends at {right} in {width}");
        }
    }
    // On a head: X and Y, and the level of its nozzles' faces.
    let mut app = app_with(VESSEL_A);
    let d = doc(&app.session);
    let on_head = d.attachments.iter().find(|a| a.frame.on_head()).unwrap().id.clone();
    let (text, right) = page_at(&mut app, Page::Inspector, &on_head, 304.0);
    assert!(text.contains("From centre") && text.contains("X") && text.contains("Y"), "{text}");
    assert!(right <= 304.5, "{on_head}: a row ends at {right}");
}

/// The panel's edits of how a nozzle is made each leave one that resolves, starting from what it was.
#[test]
fn a_nozzles_parts_change_from_what_they_were() {
    let mut app = app_with(VESSEL_A);
    let tables = triya_stdlib::TableSet::embedded().unwrap();
    // The panel's own edit of N1, as a click would make it.
    type Edit<'a> = &'a dyn Fn(&triya_vessel::VesselDoc, &triya_vessel::eval::Resolved) -> Option<edits::Action>;
    let edit = |app: &mut SolveApp, f: Edit<'_>| {
        let d = doc(&app.session);
        let action = f(&d, &triya_vessel::eval::resolve(&d).unwrap()).unwrap();
        VesselPanel::default().run(app, action).unwrap();
        let d = doc(&app.session);
        let r = triya_vessel::eval::resolve(&d).unwrap();
        triya_vessel::nozzle::resolve(&d, &r, d.attachment("N1").unwrap(), &tables).unwrap()
    };
    let hub = edit(&mut app, &|d, r| edits::nozzle_type(d, r, &tables, "N1", "hub"));
    assert!(hub.hub.is_some() && hub.neck_od > hub.pipe_od, "{hub:?}");
    let rolled = edit(&mut app, &|d, r| edits::nozzle_type(d, r, &tables, "N1", "rolled"));
    assert!(rolled.hub.is_none() && (rolled.neck_od - hub.pipe_od).abs() < 0.01, "a rolled neck starts as the pipe it was: {rolled:?}");
    // Its own size: the same flange as the table's, now with every dimension to type.
    let was = rolled.flange.unwrap();
    let own = edit(&mut app, &|d, r| parts::set_standard(d, r, &tables, "N1", "custom")).flange.unwrap();
    assert_eq!(
        (own.od, own.bolt_circle, own.bolt_count, own.thickness, own.hub_od),
        (was.od, was.bolt_circle, was.bolt_count, was.thickness, was.hub_od)
    );
    // Metric, then a studding outlet, which has no neck of its own and stands low on the shell.
    let en = edit(&mut app, &|d, r| parts::set_standard(d, r, &tables, "N1", "EN1092-1"));
    assert!(en.flange.unwrap().od != own.od);
    let outlet = edit(&mut app, &|d, r| parts::set_kind(d, r, &tables, "N1", "studding"));
    assert!(outlet.flange.unwrap().tapped.is_some() && outlet.neck_od == outlet.flange.unwrap().od, "{outlet:?}");
    assert!(outlet.frame.s_outer < outlet.s_face && outlet.s_face - outlet.frame.s_outer < 150.0, "{outlet:?}");
    // And back: a neck again, at a new nozzle's projection.
    let back = edit(&mut app, &|d, r| parts::set_kind(d, r, &tables, "N1", "wn"));
    assert!(back.s_face - back.frame.s_outer >= 200.0 - 1e-6, "{back:?}");
}

/// The panel's elbow, skirt opening, nozzle on a nozzle and elliptical manway, as clicks make them.
#[test]
fn elbows_branches_and_elliptical_manways_from_the_panel() {
    let mut app = app_with(VESSEL_A);
    let tables = triya_stdlib::TableSet::embedded().unwrap();
    type Edit<'a> = &'a dyn Fn(&triya_vessel::VesselDoc, &triya_vessel::eval::Resolved) -> Option<edits::Action>;
    let resolved = |d: &triya_vessel::VesselDoc| triya_vessel::eval::resolve_with(d, &tables).unwrap();
    let edit = |app: &mut SolveApp, f: Edit<'_>| {
        let d = doc(&app.session);
        let action = f(&d, &resolved(&d)).unwrap();
        VesselPanel::default().run(app, action).unwrap();
        doc(&app.session)
    };
    let geom = |d: &triya_vessel::VesselDoc, id: &str| triya_vessel::nozzle::resolve(d, &resolved(d), d.attachment(id).unwrap(), &tables).unwrap();
    // The bottom outlet turns, clear of the head, and leaves through the skirt.
    let d = doc(&app.session);
    let bottom = d.attachments.iter().find(|a| a.frame.on_head() && geom(&d, &a.id).frame.dir[2] < -0.9).unwrap().id.clone();
    edit(&mut app, &|d, _| edits::attachment_field(d, &bottom, &["frame"], Some(json!({"type": "parallel_to_axis", "radius_mm": 0.0}))));
    let d = edit(&mut app, &|d, r| edits::outside_elbow(d, r, &tables, &bottom, true));
    let g = geom(&d, &bottom);
    assert!(g.bend.is_some() && g.flange.is_none() && g.tip().flange.is_some(), "{g:?}");
    // (the panel's rows stay in it with the skirt's too)
    let (text, right) = page_at(&mut app, Page::Inspector, &bottom, 304.0);
    assert!(text.contains("Elbow and run") && right <= 304.5, "{right}\n{text}");
    let d = edit(&mut app, &|d, _| edits::attachment_field(d, &bottom, &["outside_elbow", "run_mm"], Some(json!(2500.0))));
    let through = triya_vessel::bend::crossing(&d, &resolved(&d), &geom(&d, &bottom)).expect("the run leaves the skirt");
    let d = edit(&mut app, &|d, _| edits::skirt_opening(d, &through, true));
    assert!(edits::has_skirt_opening(&d, &bottom));
    let (text, right) = page_at(&mut app, Page::Inspector, &bottom, 304.0);
    assert!(text.contains("Opening for the run") && right <= 304.5, "{right}\n{text}");
    // A drain on the run.
    let n = d.attachments.len();
    let d = edit(&mut app, &|d, _| d.attachment(&bottom).filter(|a| edits::carries(d, a)).map(|a| edits::add_on_nozzle(&a.id)));
    let drain = d.attachments.last().unwrap().id.clone();
    assert_eq!((d.attachments.len(), d.attachment(&drain).unwrap().host.as_str()), (n + 1, bottom.as_str()));
    assert!(!edits::carries(&d, d.attachment(&drain).unwrap()));
    // Without the elbow the opening goes and the drain stays; without the nozzle the drain goes too.
    let d = edit(&mut app, &|d, r| edits::outside_elbow(d, r, &tables, &bottom, false));
    assert!(!edits::has_skirt_opening(&d, &bottom) && d.attachment(&drain).is_some());
    let d = edit(&mut app, &|d, _| edits::delete_attachment(d, &bottom));
    assert!(d.attachment(&bottom).is_none() && d.attachment(&drain).is_none());
    // To an elliptical manway, its cover on a flat seat, and back to a pipe with its flange.
    let d = edit(&mut app, &|d, r| edits::nozzle_type(d, r, &tables, "N1", "oval"));
    let g = geom(&d, "N1");
    assert!(g.oval.is_some() && g.inside_projection > 0.0 && g.flange.is_none(), "{g:?}");
    let d = edit(&mut app, &|d, r| edits::nozzle_type(d, r, &tables, "N1", "pipe"));
    let g = geom(&d, "N1");
    assert!(g.oval.is_none() && g.inside_projection == 0.0 && g.flange.is_some(), "{g:?}");
}

/// An attachment's elevation from the datum.
fn z_of(d: &triya_vessel::VesselDoc, id: &str) -> f64 {
    let a = d.attachments.iter().find(|a| a.id == id).unwrap();
    match a.axial.reference {
        triya_vessel::model::AxialRef::Datum => a.axial.mm,
        triya_vessel::model::AxialRef::HostFrom => a.axial.mm + triya_vessel::eval::resolve(d).unwrap().station(&a.host).unwrap().z_from,
    }
}

#[test]
fn a_nozzle_added_from_the_panel_equals_one_added_over_mcp() {
    let mut app = app_with(VESSEL_A);
    let mut panel = VesselPanel::default();
    let a = edits::add_attachment("nozzle", Some("E3"));
    assert_eq!((a.id, &a.params), ("vessel.attachment.add", &json!({"attachment": {"kind": "nozzle", "host": "E3"}})));
    let r = panel.run(&mut app, a).unwrap();
    // The same JSON from an MCP client's engine.execute.
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": serde_json::from_str::<Value>(VESSEL_A).unwrap()})).unwrap();
    let r2 = s.execute("vessel.attachment.add", &json!({"attachment": {"kind": "nozzle", "host": "E3"}})).unwrap();
    assert_eq!(r, r2);
    assert_eq!(doc(&app.session), doc(&s));
    // Then edit it from the panel: angle (snapped on a shell), axial reference, flange class.
    let id = r["id"].as_str().unwrap().to_string();
    let d = doc(&app.session);
    let step = edits::snap_step(&d, "E3");
    assert_eq!(step, 22.5);
    let a = edits::attachment_field(&d, &id, &["angle_deg"], Some(json!(edits::snap(50.0, step)))).unwrap();
    assert_eq!(a.id, "vessel.set");
    panel.run(&mut app, a).unwrap();
    let d = doc(&app.session);
    let r = triya_vessel::eval::resolve(&d).unwrap();
    let before = z_of(&d, &id);
    panel.run(&mut app, edits::axial_ref(&d, &r, &id, triya_vessel::model::AxialRef::Datum).unwrap()).unwrap();
    let d = doc(&app.session);
    let n = d.attachments.iter().find(|a| a.id == id).unwrap();
    assert_eq!(n.angle_deg, 45.0);
    assert_eq!(n.axial.reference, triya_vessel::model::AxialRef::Datum);
    assert!((z_of(&d, &id) - before).abs() < 1e-6, "the nozzle stays where it is");
    panel.run(&mut app, edits::attachment_field(&d, &id, &["flange", "class"], Some(json!(300))).unwrap()).unwrap();
    let after = doc(&app.session).to_value().unwrap();
    let n = after["attachments"].as_array().unwrap().iter().find(|a| a["id"] == id.as_str()).unwrap();
    assert_eq!(n["flange"]["class"], 300);
    // On a head the step is 5°.
    assert_eq!(edits::snap_step(&d, "E1"), 5.0);
    assert_eq!(edits::snap(47.4, 5.0), 45.0);
    assert_eq!(edits::snap(359.0, 22.5), 0.0);
}

/// The Tilt row's two fields lean any nozzle, and picking a direction starts from it again.
#[test]
fn the_tilt_row_leans_a_nozzle_on_every_host() {
    use triya_vessel::model::{AttachmentKind, Frame, Lean};
    let mut app = app_with(VESSEL_A);
    let mut panel = VesselPanel::default();
    let lean_of = |d: &triya_vessel::VesselDoc, id: &str| {
        let a = d.attachment(id).unwrap();
        let AttachmentKind::Nozzle { lean, .. } = &a.kind else { panic!("{id}") };
        (a.frame, *lean, a.lean())
    };
    // On the shell a straight nozzle becomes a tilted one, which the 3D handle turns too.
    let d = doc(&app.session);
    let to = Lean { tilt_deg: 20.0, side_deg: 10.0 };
    panel.run(&mut app, edits::set_lean(&d, "N1", to).unwrap()).unwrap();
    let d = doc(&app.session);
    assert_eq!(lean_of(&d, "N1"), (Frame::Tilted { tilt_deg: 20.0 }, Some(Lean { tilt_deg: 0.0, side_deg: 10.0 }), to));
    assert!(edits::set_lean(&d, "N1", to).is_none(), "nothing to change");
    panel.run(&mut app, edits::set_lean(&d, "N1", Lean::default()).unwrap()).unwrap();
    assert_eq!(lean_of(&doc(&app.session), "N1"), (Frame::Radial, None, Lean::default()));
    // On a head the frame stays and both angles are the lean's.
    let on_head = d.attachments.iter().find(|a| a.frame.on_head()).unwrap();
    let (id, frame) = (on_head.id.clone(), on_head.frame);
    let to = Lean { tilt_deg: 15.0, side_deg: 0.0 };
    panel.run(&mut app, edits::set_lean(&d, &id, to).unwrap()).unwrap();
    let d = doc(&app.session);
    assert_eq!(lean_of(&d, &id), (frame, Some(to), to));
    // Another direction starts straight.
    panel.run(&mut app, edits::set_frame(&d, &id, json!({"type": "head_radial_at_r", "radius_mm": 100})).unwrap()).unwrap();
    assert_eq!(lean_of(&doc(&app.session), &id), (Frame::HeadRadialAtR { radius_mm: 100.0 }, None, Lean::default()));
}

#[test]
fn the_plan_view_paints_every_attachment_at_its_angle() {
    let mut app = app_with(VESSEL_A);
    let mut panel = VesselPanel::default();
    panel.page = Page::Plan;
    panel.selected_attachment = Some("N2".into());
    let text = painted(&mut panel, &mut app);
    for want in ["0°", "90°", "180°", "270°", "0° = N (+Y)", "N1", "N2", "N3", "N4", "N5", "M1", "L1", "AC1", "Click the ring to turn N2"] {
        assert!(text.contains(want), "`{want}` not painted:\n{text}");
    }
    // 0° at +X instead: a vessel setting, through vessel.set.
    let d = doc(&app.session);
    let a = edits::global_field("angle_zero", json!("plus_x"));
    assert_eq!(a.id, "vessel.set");
    panel.run(&mut app, a).unwrap();
    assert_ne!(doc(&app.session).global.angle_zero, d.global.angle_zero);
    assert!(painted(&mut panel, &mut app).contains("0° = +X"));
    assert!(panel.take_queued().is_empty());
}
