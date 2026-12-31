// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid general-arrangement drawings as **upstream drawings** (Plan-2 phase F1, decision
//! O3). The rules of `triya-drawing` (layout, dimensions in rows, marks, notes, tables) are
//! composed into a drawing of the design with upstream's own `drawing.*` commands, so the GA opens
//! in the Drawing workspace, its views are upstream's exact hidden-line views of the regenerated
//! bodies, its dimensions measure the model by name, and the user can keep editing it by hand.
//!
//! - [`compose`]: `vessel.ga.generate` / `vessel.ga.update` (one undo step; hand edits kept).
//! - [`refs`]: points of the analytic vessel → upstream edge and corner picks on its bodies.
//! - [`frame`]: where a model point lands on a view's paper.
//! - [`title_block`]: the OET title block as an upstream title-block definition.
//! - [`registry`]: what Triya generated, kept in the drawing's properties.
//! - [`commands`]: the `vessel.ga.*` command specs.
//!
//! Geometry is reached only through commands (ADR-0003): no kernel, no truck, no solidcore.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

#[cfg(test)]
use solidcraft_engine_app as _; // installs the command families when the binary loads

pub mod commands;
pub mod compose;
pub mod details;
pub mod frame;
pub mod hx_sheets;
pub mod layout;
pub mod paper;
pub mod refs;
pub mod registry;
pub mod set;
mod shaped;
pub mod sheets;
pub mod title_block;

pub use commands::COMMANDS;

use serde_json::Value;
use solidcraft_engine::{EngineError, Session};

/// Run another command's body inside the command running now (which owns the undo step), the
/// way upstream's `selection.delete` runs others: refused as the command itself would be.
pub fn call(s: &mut Session, id: &str, params: Value) -> solidcraft_engine::Result<Value> {
    let spec = solidcraft_engine::find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
    spec.allowed(s).map_err(|why| EngineError::Disabled(spec.id.to_string(), why))?;
    (spec.run)(s, &params)
}

/// A string field of a reply.
pub fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}
