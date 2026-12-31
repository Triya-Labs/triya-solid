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
            text.push_str(if t.galley.elided { " [cut off]\n" } else { "\n" });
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
    assert!(!flat.contains("[cut off]"), "the attribution is read whole: {flat}");
    // The beta label, its two lists (folded) and the feedback link (0.69 plan, U5).
    for want in ["Triya Solid Beta Version", "What's new", "Known limits", "Send feedback", "geometry only"] {
        assert!(flat.contains(want), "{want} in {flat}");
    }
}

/// The two lists open from the published handles and link to the whole text.
#[test]
fn the_beta_lists_unfold_with_a_link_to_the_whole_text() {
    use egui::{Event, PointerButton};
    use triya_ui::beta;
    let ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
    let mut text = String::new();
    let mut frame = |events: Vec<Event>| {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 1000.0)));
        let mut out = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, |ui| beta::notes(ui, "test"));
        out.textures_delta.clear();
        text.clear();
        out.shapes.iter().for_each(|c| collect(&c.shape, &mut text));
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for (handle, lines, more) in [("known_limits", beta::KNOWN_LIMITS, "All limits, with numbers"), ("whats_new", beta::WHATS_NEW, "Release notes")] {
        let folded = frame(Vec::new());
        assert!(!folded.contains(lines[0]), "{handle} starts folded: {folded}");
        let at = solidcraft_ui_egui::scenario::rect_of(&format!("triya:test:{handle}")).expect("a handle").center();
        frame(vec![Event::PointerMoved(at)]);
        for pressed in [true, false] {
            frame(vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        // The fold opens over a few frames.
        let mut open = String::new();
        for _ in 0..60 {
            open = frame(Vec::new());
        }
        for want in lines.iter().copied().chain([more]) {
            assert!(open.contains(want), "{want} in {open}");
        }
    }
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

/// No screen offers SolidCraft's Donate and Discord, nor a switch for its ticket server: not
/// Preferences, the app bar's own editor, the start page or upstream's About.
#[test]
fn no_screen_offers_solidcraft_community_links() {
    use serde_json::json;
    use solidcraft_ui_egui::{links, prefs, scenario};
    triya_ui::register().ok();
    solidcraft_look::install_tables();
    let ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
    let mut app = SolveApp::new(Session::default(), Services::default());
    triya_ui::load_prefs_or_defaults(&mut app, None);
    let draw = |app: &mut SolveApp| {
        let mut text = String::new();
        for _ in 0..4 {
            let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0)));
            let mut out = ctx.run_ui(egui::RawInput { screen_rect, ..Default::default() }, |ui| {
                app.logic(ui.ctx());
                app.ui(ui);
            });
            out.textures_delta.clear();
            text.clear();
            out.shapes.iter().for_each(|c| collect(&c.shape, &mut text));
        }
        text
    };
    let offered = || {
        let all = ["prefs:show_", "appbar:tile:", "home:", "about:", "titlebar:"].iter().flat_map(|p| scenario::handles(p));
        all.map(|(h, _)| h).filter(|h| ["donate", "kofi", "discord"].iter().any(|w| h.contains(w))).collect::<Vec<_>>()
    };

    // The start page, then Preferences ▸ General with the section after the one that is gone.
    app.home.open = true;
    let home = draw(&mut app);
    assert!(home.contains("About Triya Solid"), "the start page's list: {home}");
    app.home.open = false;
    prefs::control(&mut app, &json!({"open": "General"})).unwrap();
    draw(&mut app);
    assert!(scenario::rect_of("prefs:check_now").is_some(), "the page is drawn to its end");
    assert_eq!(offered(), Vec::<String>::new());

    // Security: the choice of where a bug report goes needs a ticket server to choose.
    let choice = "Report a bug opens a public GitHub draft instead";
    prefs::control(&mut app, &json!({"open": "Security"})).unwrap();
    let security = draw(&mut app);
    assert!(security.contains("Check signatures when opening designs") && !security.contains(choice), "{security}");
    app.services.tickets_http = Some(std::sync::Arc::new(|_, _| {}));
    assert!(draw(&mut app).contains(choice), "with a server the choice shows");
    app.services.tickets_http = None;
    prefs::control(&mut app, &json!({"button": "cancel"})).unwrap();

    // Customize the app bar, and upstream's About (Triya's shells never let it open).
    app.start("ui.appBarCustomize");
    draw(&mut app);
    assert!(scenario::rect_of("appbar:tile:report").is_some() && scenario::rect_of("appbar:tile:version").is_some());
    app.toolbar_custom.app_bar_customizing = false;
    app.help.about = true;
    draw(&mut app);
    assert!(scenario::rect_of("about:copy_diagnostics").is_some());
    assert_eq!(offered(), Vec::<String>::new());
    assert!(links::by_id("kofi").is_none() && links::by_id("discord").is_none());

    // Preferences ▸ Plugins (desktop) links to this repository's copy of the guide.
    let guide = triya_brand::PLUGINS.strip_prefix(&format!("{}/blob/main/", triya_brand::REPO)).expect("in Triya's repository");
    assert!(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../..")).join(guide).is_file(), "{guide}");
}
