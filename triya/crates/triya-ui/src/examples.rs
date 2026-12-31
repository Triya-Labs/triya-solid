// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The vessel and exchanger examples on the Start page, in a section of their own above
//! SolidCraft's samples (seam `home::own_samples`): a new user sees there what Triya adds. Each is
//! one of the sample library's documents (`vessel.sample.list`); its card opens it as a design of
//! its own in the VESSEL workspace and builds the solid ([`VesselPanel::open_example`]).
//!
//! The pictures (`triya-ui/examples/<sample>.png`, 512 x 384) are drawn by the app's own renderer:
//! `triya/ci/example-pictures.sh` (the exchangers with a see-through shell).

use serde_json::{Value, json};
use solidcraft_ui_egui::home::own_samples::{OWN_SAMPLES, OwnSample, OwnSamples};

/// The section's heading.
pub const TITLE: &str = "Pressure vessels and heat exchangers";

/// One example: the sample it opens, and its card.
pub struct Example {
    pub sample: &'static str,
    /// The bundle's level of detail (`hx.lod`), where it is not the sample's; it opens in x-ray.
    pub lod: Option<&'static str>,
}

macro_rules! examples {
    ($($sample:literal, $lod:expr, $title:literal, $about:literal;)*) => {
        /// The examples, in the order of their cards.
        pub const EXAMPLES: &[Example] = &[$(Example { sample: $sample, lod: $lod }),*];
        static CARDS: &[OwnSample] = &[$(OwnSample {
            title: $title,
            about: $about,
            picture: include_bytes!(concat!("../examples/", $sample, ".png")),
        }),*];
    };
}

examples! {
    "column", None, "Column on a skirt", "Trays, demister, platform, ladder and fire-proofing";
    "nozzles", None, "Every kind of nozzle", "Leaning, turned under the skirt, nozzle on nozzle, manways";
    "vessel-b", None, "Horizontal drum on saddles", "Fixed and sliding saddle, manway and lifting trunnions";
    "hx-aes", Some("full"), "AES floating-head exchanger", "TEMA exchanger with every tube, baffle and tie rod";
    "hx-beu", Some("full"), "BEU U-tube exchanger", "A U-tube bundle that pulls out of its shell";
    "hx-akt", Some("full"), "AKT kettle reboiler", "Kettle shell, pull-through bundle and weir";
}

/// The cards, as the Start page has them.
pub fn cards() -> &'static [OwnSample] {
    CARDS
}

/// Put the examples on the Start page (once; `triya_ui::register`).
pub fn install() {
    let _ = OWN_SAMPLES.set(OwnSamples { title: TITLE, samples: CARDS });
}

impl Example {
    /// The commands that make its document, in order.
    pub fn commands(&self) -> Vec<(&'static str, Value)> {
        let mut out = vec![("vessel.sample.open", json!({"id": self.sample}))];
        if let Some(level) = self.lod {
            out.push(("hx.lod", json!({"level": level, "regenerate": false})));
        }
        out
    }
}
