// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid drawings: a 2D sheet model of a vessel's GA (views of edges, dimensions, tables, a
//! title block, revisions) and the [`Plotter`] trait it is drawn through. `triya-ga` composes the
//! GA as an upstream drawing from this model (Plan-2 F1), and upstream writes it out; the egui
//! preview in `triya-ui` plots it too. No UI toolkit here: this crate stays buildable for wasm32.
//!
//! Lengths are millimetres on the sheet; angles in radians.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

#[cfg(test)]
use solidcraft_engine_app as _; // installs the command families when the binary loads

pub mod commands;
pub mod dims;
pub mod fmt;
pub mod ga;
pub mod hatch;
pub mod model;
pub mod parts;
pub mod plot;
pub mod proj;
pub mod shaped;
pub mod tables;
pub mod template;
pub mod vessel_views;

pub use model::{Dimension, Edge, Revision, Sheet, Table, TitleBlock, View};
pub use plot::{Plotter, plot_sheet};

/// A weight rounded to 0.1 kg.
pub fn bom_round(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

#[derive(Debug, thiserror::Error)]
pub enum DrawingError {
    #[error("not supported yet: {0}")]
    NotSupportedYet(String),
    #[error("invalid drawing: {0}")]
    Invalid(String),
    #[error("{0}")]
    Vessel(#[from] triya_vessel::VesselError),
}

pub type Result<T> = std::result::Result<T, DrawingError>;
