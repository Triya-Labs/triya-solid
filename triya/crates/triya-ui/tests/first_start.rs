// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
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
