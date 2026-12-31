// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid pressure-vessel add-on (L4 of the overlay, beside the engine).
//!
//! A vessel is described by a [`model::VesselDoc`] (shell elements stacked along the axis, with
//! attachments placed on them), resolved into axial stations by [`eval::resolve`], turned into a
//! plan of ordinary engine commands by [`emit::plan`], and built by the `vessel.*` commands in
//! [`commands`], which run that plan through the engine's own command path in one undo step.
//! Nozzles are placed by [`nozzle`] and joined into their hosts after the shell, each checked
//! against a reference volume computed without the kernel.
//!
//! # Where the vessel JSON lives
//! Since model 1.0 the document is the design's plugin file `triya/model.json`, with a marker in
//! the metadata under [`commands::METADATA_KEY`] (`in.openengtools.triya.vessel`); the beta kept
//! the document itself in the metadata, which is still read and is the fallback for plain JSON
//! saves. Both are saved with the design file (`.sc`), kept untouched by upstream whether or not
//! Triya is there, take part in undo and need **no design-format change**. See [`storage`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

#[cfg(test)]
use solidcraft_engine_app as _; // installs the command families when the binary loads

pub mod ahead;
pub mod bend;
pub mod bom;
pub mod clear;
pub mod commands;
pub mod datasheet;
pub mod detail;
pub mod edit;
pub mod emit;
pub mod eval;
pub mod ext;
pub mod internals;
pub mod material;
pub mod model;
pub mod mto;
pub mod nozzle;
pub mod outfit;
pub mod oval;
pub mod patch;
pub mod place;
pub mod presets;
pub mod regen;
pub mod samples;
pub mod schema;
pub mod section;
pub mod shapes;
pub mod step;
pub mod storage;
pub mod support;
pub mod weights;
pub mod welds;
pub mod xlsx;

pub use commands::COMMANDS;
pub use emit::{CommandCall, plan};
pub use eval::{Resolved, Station, resolve};
pub use model::VesselDoc;

#[derive(Debug, thiserror::Error)]
pub enum VesselError {
    #[error("not supported yet: {0}")]
    NotSupportedYet(String),
    #[error("invalid vessel: {0}")]
    Invalid(String),
    #[error("{0}")]
    Stdlib(#[from] triya_stdlib::StdlibError),
    #[error("vessel JSON: {0}")]
    Json(String),
}

pub type Result<T> = std::result::Result<T, VesselError>;

impl From<serde_json::Error> for VesselError {
    fn from(e: serde_json::Error) -> Self {
        VesselError::Json(e.to_string())
    }
}

impl From<VesselError> for solidcraft_engine::EngineError {
    fn from(e: VesselError) -> Self {
        solidcraft_engine::EngineError::Other(e.to_string())
    }
}

#[cfg(test)]
mod nozzle_tests;
#[cfg(test)]
mod section_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod weld_tests;
