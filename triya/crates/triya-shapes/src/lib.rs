// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid analytic geometry (L1 of the overlay): no engine, no kernel, no tables.
//!
//! What the vessel workspace needs to answer *instantly*, before any solid exists:
//! - [`pick`]: where a ray (a mouse ray in the 3D view) first meets a vessel whose shell is a set
//!   of surfaces of revolution about one axis, as the part it hit, the axial position, the
//!   radius, the radial direction and the surface normal ([`profile`] holds the profile pieces:
//!   lines, circular arcs and quarter ellipses, the same pieces the vessel's emitter revolves);
//! - [`solid`]: convex envelopes (cylinders, boxes, spheres) of attachments, the exact distance
//!   between two of them (GJK on their support functions) and every pair of [`solid::Envelope`]s
//!   that clashes or comes closer than a clearance;
//! - [`seam`]: girth seams as circles about the axis and the distance from a point to one;
//! - [`bead`]: a weld bead as a closed triangle mesh, a cross-section swept along a joint, for
//!   drawing only;
//! - [`tubesheet`]: a shell-and-tube bundle's tube layout (holes, passes, lanes, tie rods) and
//!   the convex plates cut from a disc (baffles, support plates).
//!
//! Units are whatever the caller uses (Triya: millimetres); angles are radians. Every function
//! is total: non-finite input gives `None`, an empty result or `f64::INFINITY`, never a panic.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod bead;
pub mod pick;
pub mod profile;
pub mod seam;
pub mod solid;
pub mod tubesheet;
pub mod v3;

pub use pick::{Hit, Revolved, pick};
pub use profile::Seg;
pub use solid::{Envelope, Pair, Solid, distance, pairs_within};
pub use v3::V3;

#[cfg(test)]
mod tests;
