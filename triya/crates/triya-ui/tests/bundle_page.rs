// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Plan-2 E2.3: the Vessel panel's Bundle page shows an exchanger's tube layout (counts per pass,
//! baffles, the level of detail) and paints every hole; its edits are `hx.bundle.set` and its
//! level switch is `hx.lod`, the same commands a script sends.

use serde_json::json;
use solidcraft_engine::Session;
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::vessel::{Page, VesselPanel};

fn app() -> SolveApp {
    triya_ui::register().unwrap();
    let mut app = SolveApp::new(Session::default(), Services::default());
    app.run("hx.new", json!({"designation": "AES 600-6000"})).unwrap();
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
fn the_bundle_page_paints_the_layout_and_edits_through_commands() {
    let mut app = app();
    let mut panel = VesselPanel::default();
    panel.page = Page::Bundle;
    let layout = app.run("hx.layout", json!({})).unwrap();
    let tubes = layout["counts"]["tubes"].as_u64().unwrap();
    let holes = layout["holes"].as_array().unwrap().len();
    let (text, shapes) = painted(&mut panel, &mut app);
    for want in ["Bundle", "AES", &format!("{tubes} tubes"), "per pass", "Envelope", "Outline", "Full", "Plug", "Tie rod", "single segmental"] {
        assert!(text.contains(want), "`{want}` not painted:\n{text}");
    }
    assert!(shapes > holes, "{shapes} shapes for {holes} holes");

    // A click's edit is hx.bundle.set: plug two holes, the counts follow.
    let ids: Vec<String> = layout["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["kind"] == json!("tube"))
        .take(2)
        .map(|h| h["id"].as_str().unwrap().to_string())
        .collect();
    panel.bundle.tool = triya_ui::bundle::Tool::Plug;
    let a = panel.bundle.edit(&ids);
    assert_eq!(a.id, "hx.bundle.set");
    panel.run(&mut app, a).unwrap();
    let (text, _) = painted(&mut panel, &mut app);
    assert!(text.contains(&format!("{} tubes", tubes - 2)) && text.contains("plugged 2"), "{text}");
    assert!(text.contains("Clear edits"));

    // The level switch: hx.lod without regenerating (the panel then regenerates off the thread).
    let level = triya_ui::vessel::edits::Action { id: "hx.lod", params: json!({"level": "outline", "regenerate": false}) };
    panel.run(&mut app, level).unwrap();
    assert_eq!(app.run("hx.layout", json!({"holes": false})).unwrap()["lod"], json!("outline"));

    // A plain vessel has no Bundle page.
    let mut plain = SolveApp::new(Session::default(), Services::default());
    plain.run("vessel.new", json!({})).unwrap();
    plain.ui.tab = triya_vessel::commands::TAB.into();
    let mut panel = VesselPanel::default();
    let (text, _) = painted(&mut panel, &mut plain);
    assert!(!text.contains("Bundle"), "{text}");
}
