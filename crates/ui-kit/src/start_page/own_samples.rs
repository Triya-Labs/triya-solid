// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
// Modified by Triya Solid: new file (PATCHES.md), the product's own examples on the start page.
//! The product's own examples: a titled grid of picture cards above the page's samples.

use super::{FileView, Label, Sample, publish};
use solidcraft_theme::Tokens;

/// The section: its heading and its cards (`{id}:own_sample:N`).
pub struct OwnSamples<'a, A> {
    pub title: Label<'a>,
    pub samples: Vec<Sample<'a, A>>,
}

pub(super) fn show<A>(ui: &mut egui::Ui, id: &str, own: Option<OwnSamples<'_, A>>, chosen: &mut Option<A>) {
    let Some(OwnSamples { title, samples }) = own else { return };
    let t = Tokens::get();
    let grid = format!("{id}:own_sample");
    FileView::section(ui, &title, t.space_10, |ui| {
        let cards: Vec<_> = samples
            .iter()
            .map(|s| crate::SampleCard { title: &s.title, description: &s.description, icon: s.icon, thumbnail: s.thumbnail })
            .collect();
        let responses = FileView::sample_grid(ui, &grid, &cards);
        for ((index, response), sample) in responses.into_iter().enumerate().zip(samples) {
            publish(&format!("{grid}:{index}"), &response);
            if response.clicked() {
                *chosen = Some(sample.chosen);
            }
        }
    });
    ui.add_space(t.file_section_gap);
}
