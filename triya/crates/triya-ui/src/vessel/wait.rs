// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Work that holds the window: making and writing a drawing set. `vessel.ga.generate` and
//! `vessel.ga.export` run on the window's own thread, up to a minute in the browser, and nothing
//! can be drawn meanwhile. So the window first says what it is doing on a card over everything
//! ([`Wait::show`]), and runs the command once that card has certainly reached the screen: it then
//! stays there until the work is done.

use egui::{RichText, vec2};
use serde_json::Value;
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::ui_kit::{Container, Surface};

/// The card is on the screen for this many frames and this long (ms) before the work starts: the
/// first frame may only measure it, and a browser shows a frame after the page has let go of it.
const FRAMES: u8 = 3;
const SHOWN_MS: f64 = 150.0;

/// What the window is about to be held by.
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    /// `vessel.ga.generate`, as the Drawing page runs it; `update`: the design has the set already.
    DrawingSet { update: bool },
    /// `vessel.ga.export` with these parameters (its `path` included).
    ExportDrawing(Value),
}

impl Work {
    fn title(&self) -> &'static str {
        match self {
            Work::DrawingSet { update: false } => "Making the drawing set…",
            Work::DrawingSet { update: true } => "Updating the drawing set…",
            Work::ExportDrawing(_) => "Writing the drawing file…",
        }
    }
}

/// Work waiting for its card to be seen.
#[derive(Debug)]
pub struct Wait {
    pub work: Work,
    /// The session (a design tab's) it was asked for in.
    pub session: u64,
    frames: u8,
    since: f64,
}

impl Wait {
    pub fn new(work: Work, session: u64) -> Wait {
        Wait { work, session, frames: 0, since: solidcraft_ui_egui::now_ms() }
    }

    /// Draw the card; true once it has been on the screen and the work may start.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let t = Tokens::get();
        let frame = Container::popup_frame(&ctx.global_style()).fill(t.panel).inner_margin(egui::Margin::same(20));
        Container::new(ctx, Surface::Window).modal(egui::Id::unique("triya_wait")).frame(frame).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.label(RichText::new(self.work.title()).size(18.0).strong().color(t.text));
            ui.add(egui::Label::new("This can take a minute or more. The window does not respond until it is done.").wrap());
            if cfg!(target_arch = "wasm32") {
                ui.add(
                    egui::Label::new(
                        RichText::new("Keep this tab open. If the browser says the page is not responding, choose Wait.").color(t.text_dim),
                    )
                    .wrap(),
                );
            }
            super::workspace::publish("wait", ui.min_rect());
        });
        ctx.request_repaint();
        let ready = self.frames >= FRAMES && solidcraft_ui_egui::now_ms() - self.since >= SHOWN_MS;
        self.frames = self.frames.saturating_add(1);
        ready
    }
}
