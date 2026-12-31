// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The Triya Solid mark for the egui shells, drawn in code by [`triya_brand::mark`].
//!
//! The web app's PNG icons are exports of the same drawing ([`EXPORTS`]); the
//! `icons_match_the_code_drawn_mark` test fails when they drift, and
//! `TRIYA_WRITE_ICONS=1 cargo test -p triya-ui --test icons` rewrites them.

pub use triya_brand::mark::Variant;

/// Every PNG export of the mark: path under `triya/apps/triya-web/`, pixel size, tile variant.
pub const EXPORTS: &[(&str, u32, Variant)] = &[
    ("icons/32x32/in.openengtools.triya.png", 32, Variant::Rounded),
    ("icons/192x192/in.openengtools.triya.png", 192, Variant::Rounded),
    ("icons/256x256/in.openengtools.triya.png", 256, Variant::Rounded),
    ("icons/512x512/in.openengtools.triya.png", 512, Variant::Rounded),
    ("icons/512x512/in.openengtools.triya-maskable.png", 512, Variant::Maskable),
];

/// The mark as an egui image (`size` pixels square), e.g. for the About dialog; `None` when
/// `size` is 0 or above `triya_brand::mark::MAX_SIZE`.
pub fn mark_image(size: u32) -> Option<egui::ColorImage> {
    let rgba = triya_brand::mark::rgba(size, Variant::Rounded)?;
    let side = usize::try_from(size).ok()?;
    Some(egui::ColorImage::from_rgba_unmultiplied([side, side], &rgba))
}

/// The mark as a window icon for the desktop shell.
pub fn window_icon(size: u32) -> Option<egui::IconData> {
    let rgba = triya_brand::mark::rgba(size, Variant::Rounded)?;
    Some(egui::IconData { rgba, width: size, height: size })
}

/// Paint the mark 20 points high centred on `c` (the app bar's mark, seam `toolbar::BRAND_MARK`).
/// It is drawn at the screen's own pixel size, so its edges stay sharp; the texture is made once per
/// size and kept in the context's memory.
pub fn paint_app_bar_mark(painter: &egui::Painter, c: egui::Pos2) {
    const POINTS: f32 = 20.0;
    let ctx = painter.ctx();
    let scale = ctx.pixels_per_point();
    let pixels = (POINTS * scale).round().clamp(16.0, 256.0) as u32;
    let id = egui::Id::unique(("triya_app_bar_mark", pixels));
    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).or_else(|| {
        let image = mark_image(pixels)?;
        let t = ctx.load_texture("triya-app-bar-mark", image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        Some(t)
    });
    if let Some(t) = texture {
        let size = egui::Vec2::splat(pixels as f32 / scale);
        // The corner sits on a whole pixel, so texels and pixels line up.
        let corner = c - size / 2.0;
        let corner = egui::pos2((corner.x * scale).round() / scale, (corner.y * scale).round() / scale);
        let rect = egui::Rect::from_min_size(corner, size);
        painter.image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
}
