// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The web app's first-visit welcome card and its two small notices (beta UX U1 and U6).
//!
//! - **Welcome** (U1): the site opens the app itself, so what the old landing page said comes
//!   once, as a card over an empty design: what Triya does, a start from a template, an exchanger
//!   or a sample, the tutorials, Install app, and the geometry-only note. Closed once, it stays
//!   closed ([`Prompts::saved`]); a launch that already opens something (`?sample=`, `?open=`, an
//!   embed, `?welcome=0`) skips it.
//! - **Install** (U6): while the browser offers to install the app (`solidcraft_ui_egui::install`),
//!   a notice in the corner from the second visit on; Not now hides it for 30 days.
//! - **Update** (U6): the shell sees a newer build deployed and kept by the service worker
//!   ([`Prompts::set_update_ready`]) and the notice offers Reload. A design with unsaved changes
//!   still gets the browser's own "leave the page?" question.
//!
//! The shell keeps [`Prompts::saved`] (a short JSON) wherever it keeps settings and passes it back
//! to [`Prompts::new`]; everything here only draws and reports.

use egui::{Align2, RichText, vec2};
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use solidcraft_ui_egui::ui_kit::{self, Container, Surface};

use crate::vessel::VesselPanel;
use crate::vessel::gallery::Mode;
use crate::vessel::workspace::publish;

/// How long Not now hides the install notice.
pub const INSTALL_LATER_MS: f64 = 30.0 * 24.0 * 3600.0 * 1000.0;
/// The welcome card's title.
pub const WELCOME_TITLE: &str = "Welcome to Triya Solid";

/// The welcome card, the install notice and the update notice.
#[derive(Default)]
pub struct Prompts {
    welcome: bool,
    /// The welcome card was closed (on an earlier visit, or in this one).
    welcomed: bool,
    /// It was closed on an earlier visit: the install notice waits for a visit after the card's.
    returning: bool,
    /// Not now on the install notice, at this time (ms since the Unix epoch).
    install_later_at: Option<f64>,
    /// The install notice was closed in this visit.
    install_closed: bool,
    update_ready: bool,
    update_later: bool,
    /// What the shell does for Reload (the browser reloads the page).
    reload: Option<Box<dyn Fn()>>,
    /// Something [`Prompts::saved`] holds changed since the shell last took it.
    dirty: bool,
    mark: Option<egui::TextureHandle>,
}

/// What a click on the welcome card or a notice asked for (the shell needs none of them: they are
/// run here; returned for tests and logs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Template,
    Exchanger,
    Sample,
    Install,
    Reload,
    Closed,
}

impl Prompts {
    /// The state the shell kept (`None` on a first visit); `launch` is the page's query string.
    pub fn new(saved: Option<&str>, launch: &str) -> Self {
        let saved: Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
        let welcomed = saved.get("welcomed").and_then(Value::as_bool).unwrap_or(false);
        let install_later_at = saved.get("install_later_at").and_then(Value::as_f64);
        Self { welcome: !welcomed && !skips_welcome(launch), welcomed, returning: welcomed, install_later_at, ..Self::default() }
    }

    /// What the shell keeps between visits.
    pub fn saved(&self) -> String {
        json!({"welcomed": self.welcomed, "install_later_at": self.install_later_at}).to_string()
    }

    /// [`Prompts::saved`] when it changed since the last call (the shell then stores it).
    pub fn take_saved(&mut self) -> Option<String> {
        std::mem::take(&mut self.dirty).then(|| self.saved())
    }

    /// The welcome card is open.
    pub fn welcome_open(&self) -> bool {
        self.welcome
    }

    /// Close the welcome card for good (also what its close button does).
    pub fn close_welcome(&mut self) {
        self.welcome = false;
        if !self.welcomed {
            self.welcomed = true;
            self.dirty = true;
        }
    }

    /// The shell's Reload (the update notice shows only with one).
    pub fn set_reload(&mut self, reload: Box<dyn Fn()>) {
        self.reload = Some(reload);
    }

    /// A newer build is deployed and ready to start.
    pub fn set_update_ready(&mut self, ready: bool) {
        self.update_ready = ready;
    }

    /// The update notice is showing.
    pub fn update_shown(&self) -> bool {
        self.update_ready && !self.update_later && self.reload.is_some()
    }

    /// The install notice is showing for this offer state at `now_ms`.
    pub fn install_shown(&self, offered: bool, now_ms: f64) -> bool {
        offered
            && self.returning
            && !self.welcome
            && !self.install_closed
            && !self.update_shown()
            && self.install_later_at.is_none_or(|at| now_ms - at >= INSTALL_LATER_MS || now_ms < at)
    }

    /// Draw whatever is showing; after `app.ui` and the Vessel panel.
    pub fn show(&mut self, app: &mut SolveApp, vessel: &mut VesselPanel, ctx: &egui::Context) -> Option<Picked> {
        let mut picked = None;
        if self.welcome {
            picked = self.welcome_card(app, vessel, ctx);
        }
        if picked.is_none() && self.update_shown() {
            picked = self.update_notice(ctx);
        }
        let offer = solidcraft_ui_egui::install::offered(app);
        if picked.is_none() && self.install_shown(offer.is_some(), solidcraft_ui_egui::now_ms()) {
            picked = self.install_notice(app, ctx);
        }
        picked
    }

    fn welcome_card(&mut self, app: &mut SolveApp, vessel: &mut VesselPanel, ctx: &egui::Context) -> Option<Picked> {
        let t = Tokens::get();
        let mark = self
            .mark
            .get_or_insert_with(|| {
                let image = crate::icons::mark_image(128).unwrap_or_else(|| egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT));
                ctx.load_texture("triya_welcome_mark", image, egui::TextureOptions::LINEAR)
            })
            .clone();
        let offer = solidcraft_ui_egui::install::offered(app);
        let mut picked = None;
        let closed = ui_kit::Window::new(egui::Id::unique("triya_welcome"), "help", WELCOME_TITLE).cards(1.6).show_body(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&mark).fit_to_exact_size(vec2(48.0, 48.0)));
                ui.vertical(|ui| {
                    ui.label(RichText::new(triya_brand::APP_NAME).size(20.0).strong());
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Parametric 3D CAD for pressure vessels and shell-and-tube heat exchangers, with general-arrangement \
                                 drawings. Free and open source.",
                            )
                            .color(t.text_dim),
                        )
                        .wrap(),
                    );
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Start").strong());
            let starts = [
                (
                    Picked::Template,
                    Mode::Templates,
                    "A vessel from a template",
                    "Pick a vertical or horizontal vessel, set its diameter, edit every part",
                    "welcome:template",
                ),
                (Picked::Exchanger, Mode::Exchanger, "A heat exchanger", "Type a TEMA designation such as AES 600-4000", "welcome:exchanger"),
                (Picked::Sample, Mode::Samples, "Open a sample", "A finished vessel, column, reactor or exchanger to look around", "welcome:sample"),
            ];
            for (what, mode, label, tip, name) in starts {
                ui.horizontal(|ui| {
                    let r = ui_kit::button(ui, label, ui_kit::Button::Normal);
                    publish(name, r.rect);
                    if r.clicked() {
                        vessel.open_gallery(app, mode);
                        picked = Some(what);
                    }
                    ui.add(egui::Label::new(RichText::new(tip).color(t.text_dim).size(11.5)).wrap());
                });
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let r = ui.hyperlink_to("Tutorials", triya_brand::DOCS);
                publish("welcome:tutorials", r.rect);
                ui.label(RichText::new("·").color(t.text_dim));
                let r = ui.hyperlink_to("Report a problem or ask for a feature", triya_brand::ISSUES);
                publish("welcome:issues", r.rect);
            });
            if let Some(offer) = offer {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let r =
                        ui_kit::button(ui, "Install app", ui_kit::Button::Primary).on_hover_text("Its own window and launcher icon; starts offline");
                    publish("welcome:install", r.rect);
                    if r.clicked() {
                        solidcraft_ui_egui::install::start(app, offer);
                        picked = Some(Picked::Install);
                    }
                    ui.add(egui::Label::new(RichText::new("Its own window, and it starts offline.").color(t.text_dim)).wrap());
                });
            }
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Triya models geometry only: it does no code calculation (thickness, MAWP, reinforcement, wind or seismic). \
                         Check designs with your own calculation tools.",
                    )
                    .color(t.text_dim)
                    .size(11.5),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            let r = ui_kit::button(ui, "Start with an empty design", ui_kit::Button::Ghost);
            publish("welcome:close", r.rect);
            if r.clicked() {
                picked = Some(Picked::Closed);
            }
        });
        if closed && picked.is_none() {
            picked = Some(Picked::Closed);
        }
        if picked.is_some_and(|p| p != Picked::Install) {
            self.close_welcome();
        }
        picked
    }

    /// A small card at the viewport's bottom right, with one action and a dismiss.
    fn corner(ctx: &egui::Context, id: &str, text: &str, action: &str, dismiss: &str) -> (bool, bool) {
        let t = Tokens::get();
        let screen = ctx.content_rect();
        let at = egui::pos2(screen.right() - 16.0, screen.bottom() - 64.0);
        let (mut act, mut later) = (false, false);
        Container::new(ctx, Surface::Toast).area(egui::Id::unique(id)).order(egui::Order::Foreground).pivot(Align2::RIGHT_BOTTOM).fixed_pos(at).show(
            ctx,
            |ui| {
                let frame = Container::popup_frame(ui.style()).fill(t.panel);
                Container::show_backing(ui, frame, |ui| {
                    ui.set_max_width(360.0);
                    ui.add(egui::Label::new(RichText::new(text).color(t.text)).wrap());
                    ui.horizontal(|ui| {
                        let r = ui_kit::button(ui, action, ui_kit::Button::Primary);
                        publish(&format!("{id}:action"), r.rect);
                        act = r.clicked();
                        let r = ui_kit::button(ui, dismiss, ui_kit::Button::Ghost);
                        publish(&format!("{id}:later"), r.rect);
                        later = r.clicked();
                    });
                });
            },
        );
        (act, later)
    }

    fn update_notice(&mut self, ctx: &egui::Context) -> Option<Picked> {
        let (reload, later) = Self::corner(ctx, "update", "A new version of Triya Solid is ready.", "Reload", "Later");
        if later {
            self.update_later = true;
        }
        if reload && let Some(reload) = &self.reload {
            reload();
            return Some(Picked::Reload);
        }
        None
    }

    fn install_notice(&mut self, app: &mut SolveApp, ctx: &egui::Context) -> Option<Picked> {
        let (install, later) = Self::corner(
            ctx,
            "install",
            "Install Triya Solid as an app: its own window and launcher icon, and it starts offline.",
            "Install",
            "Not now",
        );
        if later {
            self.install_closed = true;
            self.install_later_at = Some(solidcraft_ui_egui::now_ms());
            self.dirty = true;
        }
        if install && let Some(offer) = solidcraft_ui_egui::install::offered(app) {
            self.install_closed = true;
            solidcraft_ui_egui::install::start(app, offer);
            return Some(Picked::Install);
        }
        None
    }
}

/// A launch that already opens something, or asks for no welcome (`?welcome=0`, the recording
/// scripts), skips the welcome card.
pub fn skips_welcome(launch: &str) -> bool {
    url_keys(launch).any(|(k, v)| matches!(k.as_str(), "open" | "embed" | "sample" | "vessel") || (k == "welcome" && v == "0"))
}

fn url_keys(query: &str) -> impl Iterator<Item = (String, String)> + '_ {
    query.trim_start_matches('?').split('&').filter(|kv| !kv.is_empty()).map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k.to_owned(), v.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_visit_welcomes_and_a_closed_card_stays_closed() {
        let mut p = Prompts::new(None, "");
        assert!(p.welcome_open());
        assert!(p.take_saved().is_none());
        p.close_welcome();
        let saved = p.take_saved();
        assert!(saved.is_some());
        assert!(p.take_saved().is_none(), "taken once");
        let again = Prompts::new(saved.as_deref(), "");
        assert!(!again.welcome_open());
    }

    #[test]
    fn launches_that_open_something_skip_the_welcome() {
        for q in ["?sample=vessel-a&regenerate", "?open=x.sc", "?embed&open=x", "?vessel=a", "?welcome=0"] {
            assert!(skips_welcome(q), "{q}");
            assert!(!Prompts::new(None, q).welcome_open(), "{q}");
        }
        for q in ["", "?", "?welcome=1", "?lang=de"] {
            assert!(!skips_welcome(q), "{q}");
        }
    }

    #[test]
    fn the_install_notice_waits_for_a_second_visit_and_not_now_lasts_30_days() {
        let mut first = Prompts::new(None, "");
        assert!(!first.install_shown(true, 0.0), "the welcome card has Install app itself");
        first.close_welcome();
        assert!(!first.install_shown(true, 0.0), "not right after the card either");
        let mut p = Prompts::new(Some(r#"{"welcomed":true}"#), "");
        assert!(p.install_shown(true, 1.0));
        assert!(!p.install_shown(false, 1.0), "nothing offered: nothing shown");
        p.install_later_at = Some(1_000.0);
        let saved = p.saved();
        let p = Prompts::new(Some(&saved), "");
        assert!(!p.install_shown(true, 1_000.0 + INSTALL_LATER_MS - 1.0));
        assert!(p.install_shown(true, 1_000.0 + INSTALL_LATER_MS));
    }

    #[test]
    fn the_update_notice_needs_a_reload_and_goes_first() {
        let mut p = Prompts::new(Some(r#"{"welcomed":true}"#), "");
        p.set_update_ready(true);
        assert!(!p.update_shown(), "no Reload without the shell's");
        p.set_reload(Box::new(|| {}));
        assert!(p.update_shown());
        assert!(!p.install_shown(true, 1.0), "one notice at a time");
        p.update_later = true;
        assert!(!p.update_shown());
        assert!(p.install_shown(true, 1.0));
    }
}
