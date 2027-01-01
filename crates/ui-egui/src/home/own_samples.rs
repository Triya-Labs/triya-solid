// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
// Modified by Triya Solid: new file (PATCHES.md), the product's own examples on the start page.
//! The product's own examples on the start page, above SolidCraft's samples. The app shell sets
//! [`OWN_SAMPLES`] once; a card picked is left for the shell to open ([`take`]), since what it
//! opens is a crate above this one. Without them the page is SolidCraft's.

use std::sync::OnceLock;

use super::{FileAction, HomeState, checked_thumbnail, install, texture};
use crate::{SolveApp, start_page};

/// One example: its card's name, line and picture (a 512 x 384 PNG, as `assets/samples`).
pub struct OwnSample {
    pub title: &'static str,
    pub about: &'static str,
    pub picture: &'static [u8],
}

/// The section's heading and its examples.
pub struct OwnSamples {
    pub title: &'static str,
    pub samples: &'static [OwnSample],
}

pub static OWN_SAMPLES: OnceLock<OwnSamples> = OnceLock::new();

/// The example picked on the page since the last call (an index into [`OwnSamples::samples`]).
pub fn take(app: &mut SolveApp) -> Option<usize> {
    app.home.own_picked.take()
}

fn key(index: usize) -> String {
    format!("own_sample:{index}")
}

/// Whether a picture can be shown on a card, or why not (for the shell's own tests).
pub fn check_picture(png: &[u8]) -> Result<(), String> {
    checked_thumbnail(png.to_vec()).map(|_| ())
}

/// Decode the next card's picture, one a frame: the page shows before them.
pub(super) fn load_picture(home: &mut HomeState, ctx: &egui::Context) {
    let Some(own) = OWN_SAMPLES.get() else { return };
    let next = own.samples.iter().enumerate().find(|(i, _)| !home.thumbs.contains_key(&key(*i)));
    if let Some((i, sample)) = next {
        let picture = checked_thumbnail(sample.picture.to_vec())
            .map_err(|why| log::warn!("Start page: the picture of example {i} ({}) is not shown: {why}", sample.title))
            .ok();
        install(home, ctx, &key(i), picture);
        ctx.request_repaint();
    }
}

pub(super) fn cards(app: &SolveApp) -> Option<start_page::OwnSamples<'_, FileAction>> {
    let own = OWN_SAMPLES.get()?;
    let samples = own
        .samples
        .iter()
        .enumerate()
        .map(|(index, sample)| start_page::Sample {
            title: sample.title.into(),
            description: sample.about.into(),
            icon: start_page::Icon::Kit("box"),
            thumbnail: texture(app.home.thumbs.get(&key(index)).and_then(Option::as_ref)),
            chosen: FileAction::OwnSample(index),
        })
        .collect();
    Some(start_page::OwnSamples { title: own.title.into(), samples })
}
