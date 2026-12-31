// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid shell-and-tube heat exchangers (Plan-2 phase E1).
//!
//! An exchanger is a vessel document: its pressure parts (channel, covers, tubesheets, shell,
//! expansion joint, shell cover) are vessel elements composed from the TEMA-style designation
//! ([`compose`]); the parts that are not bodies of revolution about the axis, or not pressure
//! parts (bundle envelope, pass partitions, floating head, weir, stacked supports) come through
//! the vessel engine's parts hook ([`parts`]); stacked units through its post hook ([`post`]).
//! So `vessel.regenerate`, `vessel.bom`, `vessel.inspect` and the GA sheet handle an exchanger
//! with no exchanger-specific code of their own.
//!
//! Geometry only: every dimension not given comes from [`rules`], "derived defaults, not a code
//! check" (owner decision 2026-12-01: no design calculations).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

#[cfg(test)]
use solidcraft_engine_app as _; // installs the command families when the binary loads

pub mod assembly;
pub mod bundle;
pub mod bundle_cmds;
pub mod commands;
pub mod compose;
pub mod designation;
pub mod model;
pub mod parts;
pub mod post;
pub mod rules;

#[cfg(test)]
mod sample_tests;
#[cfg(test)]
mod tests;

pub use commands::COMMANDS;

/// What went wrong with an exchanger's designation or block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HxError {
    Invalid(String),
}

impl std::fmt::Display for HxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HxError::Invalid(m) => write!(f, "invalid exchanger: {m}"),
        }
    }
}

impl std::error::Error for HxError {}

impl From<HxError> for triya_vessel::VesselError {
    fn from(e: HxError) -> Self {
        match e {
            HxError::Invalid(m) => triya_vessel::VesselError::Invalid(format!("exchanger: {m}")),
        }
    }
}

pub type Result<T> = std::result::Result<T, HxError>;

/// Hook the exchanger into the vessel engine and register the `hx.*` commands. Call once at
/// startup, after `triya_vessel`'s commands (calling it again is harmless).
pub fn register() -> std::result::Result<(), String> {
    triya_vessel::ext::register_parts("triya-hx", parts::hook);
    triya_vessel::ext::register_element("triya-hx", bundle::element_hook);
    triya_vessel::ext::register_post("triya-hx", post::hook);
    triya_vessel::ext::register_bom("triya-hx", bundle::bom_hook);
    solidcraft_engine::cmd::triya_extra::register(COMMANDS)
}
