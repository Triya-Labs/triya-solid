// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T6.1 and T6.7: the Drawing page generates the GA sheet through `vessel.ga.generate`
//! and paints it with epaint (views, tables, title block), says when the design changed under
//! it, and its exports run `vessel.ga.export` (upstream's drawing.export since Plan-2 F1) with the
//! picked path.

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::vessel::wait::Work;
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

/// Paint the panel into a 1600 × 1400 screen; the texts painted and the number of shapes.
fn painted(panel: &mut VesselPanel, app: &mut SolveApp) -> (String, usize) {
    let ctx = egui::Context::default();
    let mut text = String::new();
    let mut count = 0;
    for _ in 0..3 {
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1400.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                panel.sync(app);
                panel.contents(app, ui);
            });
        });
        out.textures_delta.clear();
        text.clear();
        count = 0;
        for c in &out.shapes {
            collect(&c.shape, &mut text, &mut count);
        }
    }
    (text, count)
}

fn collect(shape: &egui::Shape, text: &mut String, count: &mut usize) {
    *count += 1;
    match shape {
        egui::Shape::Text(t) => {
            text.push_str(t.galley.text());
            text.push('\n');
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, text, count)),
        _ => {}
    }
}

#[test]
fn the_drawing_page_paints_the_ga_sheet_of_vessel_a() {
    let mut app = app_with(VESSEL_A);
    let mut panel = VesselPanel::default();
    panel.page = Page::Drawing;
    let (text, _) = painted(&mut panel, &mut app);
    assert!(text.contains("Generate") && text.contains("Generate builds the GA sheet"), "{text}");

    triya_ui::vessel::drawing::DrawingPage::generate(&mut panel, &mut app);
    let sheet = panel.drawing.sheet.clone().expect("the command returned the sheet");
    assert_eq!(sheet.views.len(), 3);
    assert!(panel.drawing.summary.starts_with("A1 at 1:30"), "{}", panel.drawing.summary);
    let (text, shapes) = painted(&mut panel, &mut app);
    for want in ["ELEVATION", "SECTION A-A", "PLAN (NOZZLE ORIENTATION)", "NOZZLE SCHEDULE", "DESIGN DATA", "REVISIONS", "V-101-GA-001", "Update"] {
        assert!(text.contains(want), "`{want}` not painted:\n{text}");
    }
    assert!(shapes > 2000, "only {shapes} shapes");
    assert!(!text.contains("the design changed"));

    // The design changes under the sheet: the page says so; Update rebuilds it.
    app.run("vessel.set", json!({"patch": [{"op": "replace", "path": "/title", "value": "Column C-7"}]})).unwrap();
    let (text, _) = painted(&mut panel, &mut app);
    assert!(text.contains("the design changed: Update"), "{text}");
    triya_ui::vessel::drawing::DrawingPage::generate(&mut panel, &mut app);
    let (text, _) = painted(&mut panel, &mut app);
    assert!(text.contains("COLUMN C-7") && !text.contains("the design changed"), "{text}");
}

#[test]
fn the_export_buttons_write_through_drawing_export() {
    let mut app = app_with(VESSEL_A);
    let path = std::env::temp_dir().join(format!("triya-ui-ga-{}.dxf", std::process::id()));
    let p = path.to_string_lossy().to_string();
    // What the DXF button runs once the save dialog answers.
    let mut panel = VesselPanel::default();
    // The GA is an upstream drawing (Plan-2 F1): generated first, exported through drawing.export.
    panel.run(&mut app, triya_ui::vessel::edits::Action { id: "vessel.ga.generate", params: json!({}) }).unwrap();
    let v = panel.run(&mut app, triya_ui::vessel::edits::Action { id: "vessel.ga.export", params: json!({"format": "dxf", "path": p}) }).unwrap();
    assert_eq!(v["format"], json!("dxf"));
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    for layer in ["VISIBLE", "THIN", "TEXT"] {
        assert!(text.contains(&format!("\n{layer}\n")), "{layer}");
    }
}

/// One frame of the window: the workspace drawn, and what it painted.
fn window_frame(ctx: &egui::Context, panel: &mut VesselPanel, app: &mut SolveApp, events: Vec<egui::Event>) -> String {
    let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0)));
    let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| panel.show(app, ui.ctx()));
    out.textures_delta.clear();
    let (mut text, mut count) = (String::new(), 0);
    out.shapes.iter().for_each(|c| collect(&c.shape, &mut text, &mut count));
    text
}

fn sets(app: &SolveApp) -> usize {
    app.session.doc.drawings.len()
}

/// Frames until the work asked for is done: every one before that shows `card`, more than one of
/// them, so it is on the screen when the work takes the window.
fn says_so_first(ctx: &egui::Context, panel: &mut VesselPanel, app: &mut SolveApp, card: &str, done: impl Fn(&SolveApp) -> bool) {
    let mut shown = 0;
    while !done(app) {
        assert!(shown < 200, "never done: {:?}", panel.error());
        // (egui measures a new card in its first frame.)
        let text = window_frame(ctx, panel, app, Vec::new());
        assert!(text.contains(card) || shown == 0, "{text}");
        shown += 1;
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    assert!(shown > 3, "the card was on the screen before the work: {shown} frames");
    assert!(panel.waiting.is_none());
    window_frame(ctx, panel, app, Vec::new());
    assert!(!window_frame(ctx, panel, app, Vec::new()).contains(card), "gone when it is done");
}

/// Making and writing a drawing set holds the window: it says so first, whether the ribbon or the
/// Drawing page asked, and says when it is done.
#[test]
fn the_window_says_that_it_is_making_a_drawing_set_before_it_does() {
    let mut app = app_with(include_str!("../../triya-vessel/tests/reference/vessel-c.json"));
    app.run("vessel.regenerate", json!({"join_nozzles": false})).unwrap();
    let mut panel = VesselPanel::default();
    (panel.page, panel.no_auto_regen) = (Page::Drawing, true);
    let ctx = egui::Context::default();
    window_frame(&ctx, &mut panel, &mut app, Vec::new());

    // The ribbon's button.
    let steps = app.session.undo.len();
    assert_eq!(app.run("vessel.ga.generate.start", json!({})).unwrap(), json!({"started": true}));
    assert_eq!((sets(&app), app.session.undo.len()), (0, steps), "asking changes nothing");
    says_so_first(&ctx, &mut panel, &mut app, "Making the drawing set…", |app| sets(app) == 1);
    assert_eq!(app.session.undo.len(), steps + 1, "one undo step");
    let (status, _, error) = app.status.clone().unwrap();
    assert!(status.starts_with("Drawing set ready") && !error, "{status}");
    assert!(panel.drawing.sheet.is_some(), "the Drawing page shows it too");

    // The page's own button, now Update.
    window_frame(&ctx, &mut panel, &mut app, Vec::new());
    let pos = solidcraft_ui_egui::scenario::rect_of("triya:drawing:generate").expect("the button is drawn").center();
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    window_frame(&ctx, &mut panel, &mut app, vec![egui::Event::PointerMoved(pos)]);
    window_frame(&ctx, &mut panel, &mut app, vec![button(true)]);
    window_frame(&ctx, &mut panel, &mut app, vec![button(false)]);
    assert_eq!(panel.waiting.as_ref().map(|w| &w.work), Some(&Work::DrawingSet { update: true }));
    let before = app.session.revision;
    says_so_first(&ctx, &mut panel, &mut app, "Updating the drawing set…", |app| app.session.revision != before);
    assert_eq!(sets(&app), 1);

    // Its export, once the save dialog has answered.
    let path = std::env::temp_dir().join(format!("triya-ui-wait-{}.svg", std::process::id()));
    panel.hold(&app, Work::ExportDrawing(json!({"format": "svg", "path": path.to_string_lossy()})));
    says_so_first(&ctx, &mut panel, &mut app, "Writing the drawing file…", |_| path.exists());
    assert!(app.status.as_ref().is_some_and(|(text, _, error)| text.starts_with("Written to ") && !error));
    let _ = std::fs::remove_file(&path);
}
