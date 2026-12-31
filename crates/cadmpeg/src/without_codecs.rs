// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Modified by Triya Solid: the build without cadmpeg's codecs (feature `without-codecs`), Triya's
//! web app. The codecs and the neutral model they share are a large part of the browser's download,
//! and read and write formats a vessel designer seldom has: FreeCAD, Rhino, OpenUSD and Creo. Every entry
//! of this crate asks [`CODECS`] first, so without them nothing reaches a codec and the linker leaves
//! them all out. STEP and IGES are untouched: SolidCraft reads and writes those itself, and cadmpeg
//! is only the alternative a preference or `writer: cadmpeg` asks for.

use crate::{ExchangeError, ExportNeeds, Meshes};

/// Whether this build holds cadmpeg's codecs. Without them `crates/io` offers none of the formats
/// that need them.
pub const CODECS: bool = !cfg!(feature = "without-codecs");

/// What an export reads of a model when nothing will be written.
pub(crate) const NEEDS: ExportNeeds = ExportNeeds { products: false, meshes: Meshes::OnRequest };

/// Whether `name` is a file SolidCraft's own readers and writers take too.
fn own_too(name: &str) -> bool {
    let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default();
    ["step", "stp", "igs", "iges"].iter().any(|own| ext.eq_ignore_ascii_case(own))
}

/// Why the file `name` is not read, with what to do instead.
pub(crate) fn unread(name: &str) -> ExchangeError {
    ExchangeError::Unreadable(if own_too(name) {
        format!("{name}: the cadmpeg reader is in the desktop app only; turn off \"Import with cadmpeg\" in Preferences and open the file again")
    } else {
        format!("{name}: FreeCAD, Rhino, OpenUSD and Creo files open in the desktop app only; save the part as STEP and open that here")
    })
}

/// Why the file `name` is not written, with what to do instead.
pub(crate) fn unwritten(name: &str) -> ExchangeError {
    ExchangeError::Unwritable(if own_too(name) {
        format!("{name}: the cadmpeg writer is in the desktop app only; export with SolidCraft's own writer")
    } else {
        format!("{name}: OpenUSD and Rhino files are written by the desktop app only; export STEP or GLB here")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_left_out_says_what_to_do_instead() {
        const { assert!(CODECS, "every build but the web app's has the codecs") };
        assert!(unread("pump.FCStd").to_string().contains("save the part as STEP"));
        assert!(unread("pump.prt.3").to_string().contains("Creo files open in the desktop app"));
        assert!(unread("pump.STP").to_string().contains("Import with cadmpeg"));
        assert!(unwritten("pump.usdz").to_string().contains("STEP or GLB"));
        assert!(unwritten("pump.igs").to_string().contains("own writer"));
    }
}
