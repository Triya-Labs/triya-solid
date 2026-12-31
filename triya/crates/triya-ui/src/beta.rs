// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! What the app says about being a beta (plan for 0.69, U5): the label beside the product's name,
//! what's new, the known limits and where to send feedback. The welcome card and About draw the
//! same pieces, so the words are written once, here, and read offline.
//!
//! These are the short lists. The whole text is `triya/docs/releases/v<version>.md` and
//! `triya/docs/limitations.md`: change them together.

use egui::RichText;
use solidcraft_theme::Tokens;

use crate::vessel::workspace::publish;

/// What is new in this release, one short line each.
pub const WHATS_NEW: &[&str] = &[
    "The first public release: pressure vessels and TEMA shell-and-tube exchangers from a few numbers.",
    "Drawing sets from the same model: general arrangement, nozzle orientation, tubesheet layout and details, as PDF, DXF, SVG or PNG.",
    "Weights with centres of gravity, material take-off and datasheets for Excel, and a STEP file for each component.",
    "Vessel and exchanger examples on the Start page: eleven sample vessels, eight sample exchangers and eight templates in all.",
];
/// What a new user is likely to run into, one short line each.
pub const KNOWN_LIMITS: &[&str] = &[
    "In the browser a large vessel with joined nozzles takes about 20 seconds to regenerate. You can go on working meanwhile.",
    "A drawing set holds the browser tab while it is made: about 10 seconds for a vessel, 35 for an exchanger.",
    "The first visit downloads about 54 MB. Later visits start from the copy in your browser, also offline.",
    "In Firefox and Safari a saved design stays in the browser: use Download design in the File menu to keep a file.",
    "Weld beads in the 3D view are for display only: they are not weld sizes, and not in weights, the parts list or STEP.",
    "The Checks page compares attachments with each other and with weld seams, not with the shell itself.",
    "Some flange and fitting rows come from one public source and are marked so. Check them against the standard.",
    "Dimensions in a DXF file are lines and text, not dimension objects.",
    "The Vessel workspace is in English only.",
];
/// What Triya does not do, on purpose.
pub const GEOMETRY_ONLY: &str = "Triya models geometry only: it does no code calculation (thickness, MAWP, reinforcement, wind or seismic). \
                                 Check designs with your own calculation tools.";

/// The release's label ("Beta") beside the product's name; nothing for a finished release.
pub fn label(ui: &mut egui::Ui) {
    let Some(stage) = triya_brand::stage() else { return };
    let t = Tokens::get();
    egui::Frame::new().stroke(egui::Stroke::new(1.0, t.accent)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(stage).color(t.accent).size(12.0).strong());
    });
}

/// What's new and the known limits, folded, each ending with a link to its whole text. `place`
/// names the window for the handles the scripts and tests click (`<place>:whats_new`, …).
pub fn notes(ui: &mut egui::Ui, place: &str) {
    let folds = [
        ("whats_new", "What's new", WHATS_NEW, "Release notes", triya_brand::RELEASES),
        ("known_limits", "Known limits", KNOWN_LIMITS, "All limits, with numbers", triya_brand::LIMITATIONS),
    ];
    for (id, title, lines, more, url) in folds {
        let fold = egui::CollapsingHeader::new(title).id_salt((place, id)).show(ui, |ui| {
            for line in lines {
                ui.horizontal_top(|ui| {
                    ui.label("•");
                    ui.add(egui::Label::new(*line).wrap());
                });
            }
            ui.hyperlink_to(more, url);
        });
        publish(&format!("{place}:{id}"), fold.header_response.rect);
    }
}

/// The link that opens a new issue in Triya's tracker.
pub fn feedback(ui: &mut egui::Ui, place: &str) {
    let r = ui.hyperlink_to("Send feedback or report a problem", triya_brand::ISSUES);
    publish(&format!("{place}:issues"), r.rect);
}
