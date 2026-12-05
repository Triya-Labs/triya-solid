// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Triya Solid: the product's name, identifiers and its attribution to upstream SolidCraft.
//!
//! Lowest layer of the Triya overlay (no dependencies, L0 standalone in `cargo xtask layers`),
//! so every other overlay crate and both apps name the product from one place.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod mark;

/// The product name shown to people.
pub const APP_NAME: &str = "Triya Solid";
/// Names the product had before (ADR-0008), still read where an older install or design wrote
/// them: the desktop settings folder and the vessel's `triya/meta.json`. Never shown.
pub const LEGACY_APP_NAMES: &[&str] = &["Triya CAD 3D"]; // triya-rename: keep
/// Reverse-DNS application id (desktop entries, the web manifest `id`, metadata keys).
pub const APP_ID: &str = "in.openengtools.triya";
/// The organisation that publishes Triya Solid.
pub const ORG: &str = "Open Engineering Tools";
/// Triya Solid's own version (the `triya-vX.Y.Z` tag it is released as). The crates keep
/// upstream's workspace version, which says which SolidCraft release is underneath.
pub const VERSION: &str = "0.2.0";
/// The product's home page: the Cloudflare site, which opens the app itself (beta UX U1).
pub const HOMEPAGE: &str = "https://triya-solid.openengtools.com/";
/// The product's source repository.
pub const REPO: &str = "https://github.com/Triya-Labs/triya-solid";
/// Where people report a problem or ask for something: the repository's new-issue page (Help ▸
/// Report an Issue… and the title bar's Report a bug open a draft there, `links::PRODUCT` seam).
pub const ISSUES: &str = "https://github.com/Triya-Labs/triya-solid/issues/new";
/// The release notes (the version in the title bar and the Help menu opens them).
pub const RELEASES: &str = "https://github.com/Triya-Labs/triya-solid/releases";
/// The user documentation: the tutorials (Help ▸ Documentation).
pub const DOCS: &str = "https://github.com/Triya-Labs/triya-solid/tree/main/triya/docs/tutorials#readme";
/// The name the MCP server reports in `serverInfo.name` (`triya-cli mcp`).
pub const MCP_SERVER_NAME: &str = "triya-solid";
/// The upstream project Triya Solid is a downstream fork of.
pub const UPSTREAM_NAME: &str = "SolidCraft";
/// The upstream release this overlay was built against.
pub const UPSTREAM_VERSION: &str = "0.55.0";
/// The upstream commit (`v0.55.0`) this overlay was built against.
pub const UPSTREAM_SHA: &str = "021f715";
/// The upstream project's repository.
pub const UPSTREAM_REPO: &str = "https://github.com/tangency-labs/solidcraft";
/// The licence both the upstream code and the overlay carry.
pub const LICENSE: &str = "MIT OR Apache-2.0";

/// The attribution sentence for the About dialog, the web page and the docs.
pub fn about_text() -> String {
    format!(
        "{APP_NAME} is based on {UPSTREAM_NAME} v{UPSTREAM_VERSION} (commit {UPSTREAM_SHA}, {UPSTREAM_REPO}), \
         © {UPSTREAM_NAME} contributors, {LICENSE}. Not affiliated with the {UPSTREAM_NAME} project. \
         {APP_NAME} is published by {ORG} ({HOMEPAGE}). Interface icons: {APP_NAME}'s own, with \
         glyphs from Tabler Icons (© Paweł Kuna, MIT License)."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_version_is_the_workspace_version_underneath() {
        // The crates keep upstream's workspace version, so a merge that moves it must move this too.
        assert_eq!(UPSTREAM_VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn about_text_names_both_products_and_the_licence() {
        let t = about_text();
        assert!(t.starts_with("Triya Solid is based on SolidCraft v0.55.0"));
        assert!(t.contains("© SolidCraft contributors, MIT OR Apache-2.0."));
        assert!(t.contains("Not affiliated with the SolidCraft project."));
        assert!(t.contains(UPSTREAM_SHA));
        assert!(t.contains("Tabler Icons (© Paweł Kuna, MIT License)"), "the icons' MIT notice");
    }

    #[test]
    fn legacy_names_are_not_the_current_name() {
        assert!(!LEGACY_APP_NAMES.contains(&APP_NAME));
        assert!(LEGACY_APP_NAMES.iter().all(|n| !n.is_empty()));
    }

    #[test]
    fn app_id_is_reverse_dns() {
        assert!(APP_ID.split('.').count() >= 2);
        assert!(APP_ID.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_'));
    }
}
