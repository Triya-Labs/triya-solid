// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T1.2: Help ▸ About shows Triya's window with the attribution sentence, not upstream's.

use solidcraft_engine::Session;
use solidcraft_ui_egui::{Services, SolveApp};
use triya_ui::about::{About, TITLE};

/// Every piece of text one frame painted.
fn painted_text(ctx: &egui::Context, mut frame: impl FnMut(&egui::Context)) -> String {
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| frame(ui.ctx()));
    // No painter here to upload the mark's texture to.
    out.textures_delta.clear();
    let mut text = String::new();
    for clipped in &out.shapes {
        collect(&clipped.shape, &mut text);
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

#[test]
fn help_about_opens_the_triya_window_with_the_attribution_sentence() {
    let mut app = SolveApp::new(Session::default(), Services::default());
    let mut about = About::default();
    let ctx = egui::Context::default();
    // Upstream's windows name their own font families (v0.22 `ui_kit`).
    solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
    // Help ▸ About (what upstream's menu item and the control channel's `ui.help about` do).
    app.help.about = true;
    about.intercept(&mut app);
    assert!(!app.help.about, "upstream's About must not open");
    assert!(about.is_open());
    // Windows lay themselves out on the first frame and paint on the next.
    let mut text = String::new();
    for _ in 0..3 {
        text = painted_text(&ctx, |ctx| about.show(&mut app, ctx));
    }
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(TITLE), "{flat}");
    assert!(flat.contains(&format!("Version {}", triya_brand::VERSION)), "{flat}");
    assert!(flat.contains("Not affiliated with the SolidCraft project."), "{flat}");
    assert!(flat.contains(&triya_brand::about_text().split_whitespace().collect::<Vec<_>>().join(" ")), "{flat}");
    assert!(!flat.contains("About SolidCraft"), "{flat}");
}

#[test]
fn diagnostics_lead_with_triya() {
    let app = SolveApp::new(Session::default(), Services::default());
    let d = About::diagnostics(&app);
    assert!(d.starts_with(&format!("Triya Solid {} (upstream SolidCraft v{}", triya_brand::VERSION, triya_brand::UPSTREAM_VERSION)), "{d}");
}

/// Opened links, in order, from one frame's output.
fn opened(out: &egui::FullOutput) -> Vec<String> {
    out.platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect()
}

/// Beta UX U5: feedback, docs, the version and its release notes are Triya's, and SolidCraft's
/// Ko-fi and Discord links are listed nowhere (seam `links::PRODUCT`).
#[test]
fn feedback_and_links_go_to_triya() {
    use solidcraft_ui_egui::{help, issue_report, links, update};
    triya_ui::register().ok();
    let mut app = SolveApp::new(Session::default(), Services::default());
    // Even with the title bar switches on (an older saved preference), no community pill shows.
    app.preferences.show_donate_button = true;
    app.preferences.show_discord_button = true;
    assert!(links::shown().is_empty());
    assert_eq!(links::title_bar(&app).count(), 0);
    assert_eq!(update::current_version(), triya_brand::VERSION);
    assert_eq!(update::release_notes_url(update::current_version(), true), triya_brand::RELEASES);
    let (url, _) = issue_report::draft_url("Nozzle N1 fails", "body");
    assert!(url.starts_with(&format!("{}?title=", triya_brand::ISSUES)), "{url}");
    assert!(triya_brand::ISSUES.starts_with("https://github.com/Triya-Labs/triya-solid/"));
    let d = help::diagnostics(&app);
    assert!(d.starts_with(&format!("{} {} on SolidCraft ", triya_brand::APP_NAME, triya_brand::VERSION)), "{d}");
    // Help ▸ Documentation and the version row open Triya's pages.
    let ctx = egui::Context::default();
    for (item, want) in [("docs", triya_brand::DOCS), ("version", triya_brand::RELEASES)] {
        ctx.begin_pass(egui::RawInput::default());
        help::run(&mut app, &ctx, item);
        let mut out = ctx.end_pass();
        out.textures_delta.clear();
        assert_eq!(opened(&out), [want.to_string()], "{item}");
    }
}
