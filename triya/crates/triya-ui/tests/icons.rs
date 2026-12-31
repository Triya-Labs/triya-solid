// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! PLAN T1.1: the web app's icons are exports of the code-drawn mark, and the manifest and page
//! list exactly those files. `TRIYA_WRITE_ICONS=1` rewrites the PNGs from the code.

use std::path::PathBuf;
use triya_ui::icons::{EXPORTS, Variant};

fn web() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/triya-web")
}

fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!((info.color_type, info.bit_depth), (png::ColorType::Rgba, png::BitDepth::Eight));
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn encode(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(rgba).unwrap();
    }
    out
}

#[test]
fn icons_match_the_code_drawn_mark() {
    let write = std::env::var_os("TRIYA_WRITE_ICONS").is_some();
    for &(path, size, variant) in EXPORTS {
        let rgba = triya_brand::mark::rgba(size, variant).unwrap();
        let file = web().join(path);
        if write {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, encode(size, &rgba)).unwrap();
        }
        let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{path}: {e} (TRIYA_WRITE_ICONS=1 writes it)"));
        let (w, h, pixels) = decode(&bytes);
        assert_eq!((w, h), (size, size), "{path}");
        assert!(pixels == rgba, "{path} differs from triya_brand::mark (TRIYA_WRITE_ICONS=1 rewrites it)");
    }
}

#[test]
fn manifest_lists_every_export_with_its_purpose() {
    let text = std::fs::read_to_string(web().join("manifest.webmanifest")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(manifest["name"], triya_brand::APP_NAME);
    assert_eq!(manifest["id"], triya_brand::APP_ID);
    let icons = manifest["icons"].as_array().unwrap();
    assert_eq!(icons.len(), EXPORTS.len());
    for &(path, size, variant) in EXPORTS {
        let icon = icons.iter().find(|i| i["src"] == path).unwrap_or_else(|| panic!("manifest misses {path}"));
        assert_eq!(icon["sizes"], format!("{size}x{size}"));
        assert_eq!(icon["type"], "image/png");
        let purpose = if variant == Variant::Maskable { "maskable" } else { "any" };
        assert_eq!(icon["purpose"], purpose, "{path}");
    }
    // Chrome's install criteria: a 192 px and a 512 px icon, standalone display, start_url.
    assert!(EXPORTS.iter().any(|e| e.1 == 192) && EXPORTS.iter().any(|e| e.1 == 512));
    assert_eq!(manifest["display"], "standalone");
    assert!(manifest["start_url"].is_string() && manifest["short_name"].is_string());
}

#[test]
fn page_links_the_manifest_icons_and_triya_binary() {
    let html = std::fs::read_to_string(web().join("index.html")).unwrap();
    assert!(html.contains("<title>Triya Solid</title>"));
    assert!(html.contains(r#"data-bin="triya-web""#));
    assert!(html.contains(r#"<link rel="manifest" href="manifest.webmanifest">"#));
    assert!(html.contains(r#"href="icons/32x32/in.openengtools.triya.png""#));
    assert!(html.contains(r#"<link data-trunk rel="copy-dir" href="icons" />"#));
    // og:image must be a file the site actually serves.
    let og = html.split(r#"property="og:image" content=""#).nth(1).and_then(|s| s.split('"').next()).unwrap();
    // The app is the site root (beta UX U1).
    let served = og.strip_prefix(triya_brand::HOMEPAGE).unwrap_or_else(|| panic!("og:image {og} is not on {}", triya_brand::HOMEPAGE));
    assert!(web().join(served).is_file(), "og:image {og} names no file in triya-web");
    assert!(!html.contains("SolidCraft_") && !html.to_lowercase().contains("solidcraft.png"));
}

#[test]
fn egui_images_come_from_the_same_drawing() {
    let img = triya_ui::icons::mark_image(48).unwrap();
    assert_eq!(img.resolution(), [48, 48]);
    assert!(triya_ui::icons::window_icon(0).is_none());
    assert_eq!(triya_ui::icons::window_icon(64).unwrap().rgba.len(), 64 * 64 * 4);
}

// ---- Interface icons: Triya's own masters, never the brand-licensed ones (triya/icons/README.md) ----

fn triya_icons() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../icons/svg")
}

/// With `overlay-icons` (enabled by this crate) the look compiles `triya/icons/svg`: every master it
/// draws is byte-for-byte the Triya file, and every Triya file is compiled in.
#[test]
fn the_look_compiles_triyas_icon_masters() {
    let mut files = 0;
    for fam in ["model", "flat", "workspace", "small"] {
        for entry in std::fs::read_dir(triya_icons().join(fam)).unwrap() {
            let path = entry.unwrap().path();
            files += usize::from(path.extension().is_some_and(|e| e == "svg"));
        }
    }
    assert_eq!(solidcraft_look::icons::MASTERS.len(), files, "every Triya master is compiled, nothing else");
    for (id, fam, src) in solidcraft_look::icons::MASTERS {
        let want = std::fs::read_to_string(triya_icons().join(fam).join(format!("{id}.svg"))).unwrap_or_else(|e| panic!("{fam}/{id}: {e}"));
        assert_eq!(*src, want, "{fam}/{id} is not Triya's master");
    }
}

/// Every icon id, alias and semantic accent upstream names resolves to a Triya master that parses
/// and draws something at the toolbar's sizes in both themes.
#[test]
fn every_icon_id_draws_in_both_themes() {
    use solidcraft_ui_egui::icon_svg::{Look, doc_for, render, resolve};
    for (id, _, _) in solidcraft_look::icons::MASTERS {
        let r = resolve(id);
        // The placeholder master is the one id that resolves as the placeholder.
        assert!(!r.placeholder || *id == "placeholder", "{id}");
        for dark in [false, true] {
            let look = Look { dark, accent: r.accent, vision: solidcraft_theme::ColorVision::Off, palette: None };
            for px in [16, 24, 64] {
                let doc = doc_for(r.master, px).unwrap_or_else(|| panic!("{id}: no document"));
                let pm = render(doc, look, px).unwrap_or_else(|| panic!("{id}: render failed"));
                let inked = pm.pixels().iter().filter(|p| p.alpha() > 64).count();
                assert!(inked > (px * px / 64) as usize, "{id} at {px}px (dark {dark}) is nearly blank: {inked} pixels");
            }
        }
    }
    for (alias, master, _) in solidcraft_look::icons::ALIASES {
        assert!(!resolve(alias).placeholder, "{alias} -> {master}");
    }
}

/// Every command on the Vessel tab has its own drawing: a master that no other command there uses
/// and that is one of Triya's own (`triya/icons/tools/vessel_icons.py`), never the placeholder.
#[test]
fn every_vessel_tab_command_has_its_own_icon() {
    let mut used = std::collections::BTreeMap::new();
    let commands = triya_vessel::COMMANDS.iter().chain(triya_hx::COMMANDS).chain(triya_ga::COMMANDS);
    for spec in commands.filter(|c| c.tab == triya_vessel::commands::TAB) {
        let id = spec.icon;
        assert!(id.starts_with("vessel_") || id.starts_with("hx_"), "{}: icon `{id}` is not a Vessel tab icon", spec.id);
        assert!(triya_icons().join("model").join(format!("{id}.svg")).is_file(), "{}: no master `{id}`", spec.id);
        assert!(!solidcraft_ui_egui::icon_svg::resolve(id).placeholder, "{}: `{id}` is the placeholder", spec.id);
        if let Some(other) = used.insert(id, spec.id) {
            panic!("{} and {other} both draw `{id}`", spec.id);
        }
    }
    assert!(used.len() > 35, "the Vessel tab's commands are registered: {}", used.len());
}

/// The CLI's `icon` command and every other `app_icon` caller draw the Triya mark: upstream's
/// brand-licensed drawing is not compiled into a Triya build.
#[test]
fn the_viewport_app_icon_is_the_triya_mark() {
    for size in [16, 64, 256] {
        let ours = triya_brand::mark::rgba(u32::try_from(size).unwrap(), Variant::Rounded).unwrap();
        assert_eq!(solidcraft_viewport::app_icon::rgba(size).unwrap(), ours, "{size}px");
    }
    assert!(solidcraft_viewport::app_icon::rgba(0).is_err());
    assert!(solidcraft_viewport::app_icon::rgba(4096).is_err());
}
