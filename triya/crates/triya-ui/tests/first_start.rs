// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A new install starts on Triya's warm light theme (Clay); preferences someone already saved,
//! dark included, load unchanged.

use solidcraft_engine::Session;
use solidcraft_ui_egui::{Services, SolveApp};

fn app() -> SolveApp {
    SolveApp::new(Session::default(), Services::default())
}

#[test]
fn a_new_install_starts_on_clay_with_a_light_view() {
    let mut a = app();
    triya_ui::load_prefs_or_defaults(&mut a, None);
    assert_eq!(a.preferences.theme, triya_ui::DEFAULT_THEME);
    assert_eq!(triya_ui::DEFAULT_THEME, "clay");
    assert!(
        solidcraft_ui_egui::theme_files::find("clay", &a.preferences.custom_themes).is_some_and(|t| !t.base.is_dark()),
        "Clay is a built-in light theme"
    );
    assert_eq!(a.preferences.viewport_theme, solidcraft_ui_egui::theme::ViewportTheme::Theme, "the 3D view follows the theme");
    assert!(!a.preferences.show_donate_button && !a.preferences.show_discord_button, "no SolidCraft community pills");
}

#[test]
fn saved_preferences_keep_their_theme() {
    for theme in ["dark", "light", "system", "gruvbox-dark"] {
        let mut a = app();
        let mut saved = app();
        saved.preferences.theme = theme.into();
        triya_ui::load_prefs_or_defaults(&mut a, Some(saved.prefs()));
        assert_eq!(a.preferences.theme, theme);
        assert!(!a.preferences.show_donate_button && !a.preferences.show_discord_button);
    }
}

/// PLAN-2 A.4: the first frame of a new install paints with Clay's tokens (its app bar colour),
/// in light mode, whatever upstream's own default theme is.
#[test]
fn a_first_start_paints_clay_tokens() {
    solidcraft_look::install_tables();
    let mut a = app();
    triya_ui::load_prefs_or_defaults(&mut a, None);
    assert_eq!(a.preferences.theme_day, triya_ui::DEFAULT_THEME, "the day slot is Clay too");
    let ctx = egui::Context::default();
    for _ in 0..2 {
        // No painter here: drop the frame's texture uploads on purpose.
        // As the shells do: `logic` applies the preferences (theme), then `ui` draws.
        ctx.run_ui(egui::RawInput::default(), |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
        })
        .textures_delta
        .clear();
    }
    let t = solidcraft_theme::Tokens::get();
    assert_eq!(t.app_bar, egui::Color32::from_rgb(0xe6, 0xdf, 0xd3), "Clay's app bar (crates/look/themes/clay.json)");
    assert!(!a.ui.dark, "light mode");
}

/// Beta UX U1/U6: the web app's first visit shows the welcome card over an empty design; Open a
/// sample opens the VESSEL workspace on the gallery's Samples page and the card stays closed on
/// the next visit. With nothing to install, the card has no Install app.
#[test]
fn the_welcome_card_starts_the_vessel_workspace_and_stays_closed() {
    use egui::{Event, PointerButton, Pos2, Rect, pos2, vec2};
    use triya_ui::welcome::{Picked, Prompts};
    triya_ui::register().ok();
    solidcraft_look::install_tables();
    let ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
    let mut a = app();
    triya_ui::load_prefs_or_defaults(&mut a, None);
    // As the shells start: SolidCraft's Start page over its Model tab.
    a.home.show(0);
    assert_eq!(a.ui.tab, "MODEL");
    let mut panel = triya_ui::VesselPanel::default();
    let mut prompts = Prompts::new(None, "");
    assert!(prompts.welcome_open());
    let mut picked = Vec::new();
    let mut text = String::new();
    let empty_design = std::cell::Cell::new(None);
    let cancel = std::cell::Cell::new(None);
    let mut frame = |a: &mut SolveApp, panel: &mut triya_ui::VesselPanel, prompts: &mut Prompts, events: Vec<Event>, text: &mut String| {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
            let ctx = ui.ctx().clone();
            panel.show(a, &ctx);
            picked.extend(prompts.show(a, panel, &ctx));
        });
        out.textures_delta.clear();
        text.clear();
        for clipped in &out.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                if t.galley.text() == "Start with an empty design" {
                    empty_design.set(Some(t.galley.rect.translate(t.pos.to_vec2())));
                }
                if t.galley.text() == "Cancel" {
                    cancel.set(Some(t.galley.rect.translate(t.pos.to_vec2()).center()));
                }
                text.push_str(t.galley.text());
                text.push('\n');
            }
        }
    };
    for _ in 0..3 {
        frame(&mut a, &mut panel, &mut prompts, Vec::new(), &mut text);
    }
    // Beta label (0.69 plan, U5): the card says it is a beta, with what's new, known limits and feedback.
    for want in [
        triya_ui::welcome::WELCOME_TITLE,
        "Open a sample",
        "A heat exchanger",
        "geometry only",
        "\nBeta\n",
        "What's new",
        "Known limits",
        "Send feedback",
    ] {
        assert!(text.contains(want), "{want} in\n{text}");
    }
    assert!(!text.contains(triya_ui::beta::KNOWN_LIMITS[0]), "the lists start folded");
    assert!(!text.contains("Install app"), "no install offer here");
    // The last button keeps its label clear of its border, like the ones above it.
    let label = empty_design.get().expect("the last button's label drawn");
    let button = solidcraft_ui_egui::scenario::rect_of("triya:welcome:close").expect("the last button drawn");
    let inset = ctx.global_style().spacing.button_padding.x - 1.0;
    assert!(label.left() - button.left() >= inset && button.right() - label.right() >= inset, "{label:?} in {button:?}");
    let click = |at: Pos2| {
        [
            Event::PointerMoved(at),
            Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() },
            Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() },
        ]
    };
    let at = solidcraft_ui_egui::scenario::rect_of("triya:welcome:sample").expect("Open a sample drawn").center();
    for e in click(pos2(at.x, at.y)) {
        frame(&mut a, &mut panel, &mut prompts, vec![e], &mut text);
    }
    assert!(!prompts.welcome_open());
    assert_eq!(a.ui.tab, triya_vessel::commands::TAB);
    assert!(panel.gallery.open && panel.gallery.mode == triya_ui::vessel::gallery::Mode::Samples);
    // Cancelled with nothing opened, it goes back to where the card was: the start is SolidCraft's
    // (Start page, Model tab), not an empty Vessel tab.
    for _ in 0..3 {
        frame(&mut a, &mut panel, &mut prompts, Vec::new(), &mut text);
    }
    assert!(text.contains("\nVessel / Exchanger\n"), "the tab's name in\n{text}");
    for e in click(cancel.get().expect("the gallery's Cancel drawn")) {
        frame(&mut a, &mut panel, &mut prompts, vec![e], &mut text);
    }
    assert!(!panel.gallery.open);
    assert_eq!((a.ui.tab.as_str(), a.home.open), ("MODEL", true));
    // A vessel started from it stays on the Vessel / Exchanger tab.
    panel.open_gallery(&mut a, triya_ui::vessel::gallery::Mode::Samples);
    a.session.execute("vessel.sample.open", &serde_json::json!({"id": "vessel-a", "replace": true})).expect("a sample opens");
    panel.gallery.open = false;
    frame(&mut a, &mut panel, &mut prompts, Vec::new(), &mut text);
    assert_eq!((a.ui.tab.as_str(), a.home.open), (triya_vessel::commands::TAB, false));
    assert_eq!(picked, [Picked::Sample]);
    let saved = prompts.take_saved().expect("closing is remembered");
    assert!(!Prompts::new(Some(&saved), "").welcome_open());
}

/// The Start page's vessel and exchanger examples: each has a picture its card can show and opens
/// one of the library's samples.
#[test]
fn every_example_has_a_picture_and_opens() {
    triya_ui::register().ok();
    let (cards, examples) = (triya_ui::examples::cards(), triya_ui::examples::EXAMPLES);
    assert_eq!(cards.len(), examples.len());
    let mut exchangers = 0;
    for (card, example) in cards.iter().zip(examples) {
        let id = example.sample;
        solidcraft_ui_egui::home::own_samples::check_picture(card.picture).unwrap_or_else(|e| panic!("{id}: {e}"));
        let mut s = Session::default();
        for (command, params) in example.commands() {
            s.execute(command, &params).unwrap_or_else(|e| panic!("{id}: {command}: {e}"));
        }
        let doc = triya_vessel::commands::stored_doc(&s).expect("a vessel in the design");
        exchangers += usize::from(doc.exchanger.is_some());
    }
    assert_eq!((examples.len(), exchangers), (6, 3), "as many vessels as exchangers");
}

/// A click on an example's card opens it on the Vessel / Exchanger tab, as a design with nothing
/// to save, and starts building its solid.
#[test]
fn an_example_on_the_start_page_opens_ready_built() {
    use egui::{Event, PointerButton, Pos2, Rect, vec2};
    triya_ui::register().ok();
    solidcraft_look::install_tables();
    let ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_bundled_fonts(&ctx);
    let mut a = app();
    triya_ui::load_prefs_or_defaults(&mut a, None);
    a.home.show(0);
    let mut panel = triya_ui::VesselPanel::default();
    let mut text = String::new();
    let mut frame = |a: &mut SolveApp, panel: &mut triya_ui::VesselPanel, events: Vec<Event>, text: &mut String| {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
            let ctx = ui.ctx().clone();
            panel.show(a, &ctx);
        });
        out.textures_delta.clear();
        text.clear();
        for clipped in &out.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                text.push_str(t.galley.text());
                text.push('\n');
            }
        }
    };
    for _ in 0..3 {
        frame(&mut a, &mut panel, Vec::new(), &mut text);
    }
    assert!(text.contains(triya_ui::examples::TITLE), "the section's heading in\n{text}");
    let index = triya_ui::examples::EXAMPLES.iter().position(|e| e.sample == "vessel-b").expect("the drum is an example");
    let at = solidcraft_ui_egui::scenario::rect_of(&format!("home:own_sample:{index}")).expect("its card drawn").center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    for e in [Event::PointerMoved(at), button(true), button(false)] {
        frame(&mut a, &mut panel, vec![e], &mut text);
    }
    frame(&mut a, &mut panel, Vec::new(), &mut text);
    assert_eq!((a.ui.tab.as_str(), a.home.open), (triya_vessel::commands::TAB, false));
    let doc = triya_vessel::commands::stored_doc(&a.session).expect("the example's document");
    assert_eq!(Some(&a.session.doc.name), doc.title.as_ref());
    assert!(!a.session.is_dirty(), "nothing to save in an example only looked at");
    assert!(panel.regen.busy(), "its solid is being built");
}
