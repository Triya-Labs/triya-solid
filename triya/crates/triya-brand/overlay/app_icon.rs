// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Application mark for builds with `solidcraft-viewport/overlay-icons` (seam: PATCHES.md): the
//! Triya CAD 3D mark (`triya_brand::mark`) in place of upstream's brand-licensed drawing,
//! with the same API, so the CLI's `icon` command and every other caller get Triya's mark and
//! the brand-licensed `app_icon.rs` is never compiled into a Triya build.
//!
//! `solidcraft-viewport` is a shared crate, which `cargo xtask layers` forbids from depending on a
//! Triya crate, so the mark's source (dependency-free) is compiled here as a submodule.

/// The Triya CAD 3D mark (`triya/crates/triya-brand/src/mark.rs`).
#[doc(hidden)]
#[path = "../src/mark.rs"]
pub mod mark;

/// The mark as straight RGBA bytes, row by row from the top: the rounded tile Triya's desktop
/// and web icons use.
///
/// Returns an error unless `size` is in `1..=2048`; the image is `size` pixels square.
pub fn rgba(size: usize) -> Result<Vec<u8>, String> {
    let side = u32::try_from(size).map_err(|_| "icon size must be 1..=2048".to_string())?;
    if !(1..=mark::MAX_SIZE).contains(&side) {
        return Err("icon size must be 1..=2048".into());
    }
    mark::rgba(side, mark::Variant::Rounded).ok_or_else(|| "icon size must be 1..=2048".to_string())
}
