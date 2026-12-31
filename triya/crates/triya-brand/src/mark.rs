// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The Triya Solid mark, drawn in code: a vertical pressure vessel with ellipsoidal heads, cut into
//! three pieces (the top head, and the shell split down the middle) on a clay tile. The gaps between
//! the pieces are the letter T. The owner chose it on 2026-12-31 from eight drawings.
//!
//! Original artwork; nothing is traced from another product. The web app's PNG icons
//! (`triya/apps/triya-web/icons/`) are exports of [`rgba`], kept current by
//! `triya-ui`'s `icons_match_the_code_drawn_mark` test, and the desktop window icon is drawn
//! from it at startup. Shapes live in a unit square (x right, y down) and are rasterised with
//! supersampled coverage, so every size comes from the same geometry.

/// Tile colour: the accent of Triya's default theme, Clay (also the loading bar's colour).
pub const CLAY: [u8; 4] = [0xbf, 0x56, 0x34, 0xff];
/// Colour of the top head and the left half of the shell.
pub const CREAM: [u8; 4] = [0xfb, 0xf5, 0xea, 0xff];
/// Colour of the right half of the shell, the side away from the light.
pub const SAND: [u8; 4] = [0xee, 0xb2, 0x94, 0xff];

/// Largest raster [`rgba`] draws (pixels per side).
pub const MAX_SIZE: u32 = 2048;

/// Which tile the mark sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// Rounded tile with transparent corners (favicons, desktop icons, `purpose: "any"`).
    Rounded,
    /// Full-bleed tile with the drawing well inside the central 80 % circle (`purpose: "maskable"`).
    Maskable,
}

/// Axis-aligned rectangle `x0..x1 × y0..y1` with corner radius `r`.
#[derive(Clone, Copy)]
struct Rect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    r: f64,
}

impl Rect {
    fn contains(self, x: f64, y: f64) -> bool {
        if x < self.x0 || x > self.x1 || y < self.y0 || y > self.y1 {
            return false;
        }
        // Inside the rectangle; outside a corner's quarter circle only in that corner's square.
        let cx = x.clamp(self.x0 + self.r, self.x1 - self.r);
        let cy = y.clamp(self.y0 + self.r, self.y1 - self.r);
        (x - cx) * (x - cx) + (y - cy) * (y - cy) <= self.r * self.r
    }
}

// Vessel proportions: shell half-width W, heads HEAD deep, tangent lines at TOP_TL and BOT_TL.
const CX: f64 = 0.5;
const W: f64 = 0.28;
const HEAD: f64 = 0.15;
const TOP_TL: f64 = 0.295;
const BOT_TL: f64 = 0.705;
// The T: its bar is the gap BAR_TOP..BAR_BOT, its stem the gap of half-width STEM below it.
const BAR_TOP: f64 = 0.35;
const BAR_BOT: f64 = 0.455;
const STEM: f64 = 0.055;
/// Corner radius of the pieces.
const CORNER: f64 = 0.02;

/// Whether the point is inside the whole vessel: the shell with its two heads.
fn in_vessel(x: f64, y: f64) -> bool {
    let u = (x - CX) / W;
    let v = (y - y.clamp(TOP_TL, BOT_TL)) / HEAD;
    u * u + v * v <= 1.0 && u.abs() <= 1.0
}

/// The three pieces: each is the part of the vessel inside its rectangle.
fn pieces() -> [(Rect, [u8; 4]); 3] {
    let (left, right) = (CX - W, CX + W);
    [
        (Rect { x0: left, y0: 0.0, x1: right, y1: BAR_TOP, r: CORNER }, CREAM),
        (Rect { x0: left, y0: BAR_BOT, x1: CX - STEM, y1: 1.0, r: CORNER }, CREAM),
        (Rect { x0: CX + STEM, y0: BAR_BOT, x1: right, y1: 1.0, r: CORNER }, SAND),
    ]
}

/// Colour of the mark at a point of the unit square; `None` outside the tile.
fn colour_at(tile: Rect, scale: f64, x: f64, y: f64) -> Option<[u8; 4]> {
    if !tile.contains(x, y) {
        return None;
    }
    // The drawing is scaled about the tile's centre.
    let (x, y) = (0.5 + (x - 0.5) / scale, 0.5 + (y - 0.5) / scale);
    let piece = pieces().into_iter().find(|(r, _)| in_vessel(x, y) && r.contains(x, y));
    Some(piece.map_or(CLAY, |(_, c)| c))
}

/// The mark as straight-alpha RGBA8, `size × size` pixels, rows top to bottom; `None` when
/// `size` is 0 or above [`MAX_SIZE`].
pub fn rgba(size: u32, variant: Variant) -> Option<Vec<u8>> {
    if size == 0 || size > MAX_SIZE {
        return None;
    }
    let (corner, scale) = match variant {
        Variant::Rounded => (0.22, 1.0),
        Variant::Maskable => (0.0, 0.9),
    };
    let tile = Rect { x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0, r: corner };
    // Small icons need more samples per pixel for clean edges.
    let n: u32 = if size <= 64 { 8 } else { 4 };
    let side = f64::from(size);
    let mut out = Vec::with_capacity((size as usize).saturating_mul(size as usize).saturating_mul(4));
    for py in 0..size {
        for px in 0..size {
            // Straight alpha: the colour is the mean of the samples inside the tile, the alpha their share.
            let (mut sum, mut hits) = ([0.0f64; 3], 0u32);
            for sy in 0..n {
                for sx in 0..n {
                    let x = (f64::from(px) + (f64::from(sx) + 0.5) / f64::from(n)) / side;
                    let y = (f64::from(py) + (f64::from(sy) + 0.5) / f64::from(n)) / side;
                    if let Some(colour) = colour_at(tile, scale, x, y) {
                        hits += 1;
                        for (s, c) in sum.iter_mut().zip(colour) {
                            *s += f64::from(c);
                        }
                    }
                }
            }
            for s in sum {
                out.push((s / f64::from(hits.max(1))).round().clamp(0.0, 255.0) as u8);
            }
            out.push((f64::from(hits) / f64::from(n * n) * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(img: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn sizes_outside_the_range_draw_nothing() {
        assert!(rgba(0, Variant::Rounded).is_none());
        assert!(rgba(MAX_SIZE + 1, Variant::Maskable).is_none());
        assert_eq!(rgba(16, Variant::Rounded).map(|v| v.len()), Some(16 * 16 * 4));
    }

    #[test]
    fn rounded_tile_has_transparent_corners_and_maskable_is_full_bleed() {
        let r = rgba(64, Variant::Rounded).unwrap_or_default();
        let m = rgba(64, Variant::Maskable).unwrap_or_default();
        assert_eq!(px(&r, 64, 0, 0)[3], 0);
        assert_eq!(px(&m, 64, 0, 0), CLAY);
        assert_eq!(px(&r, 64, 32, 2), CLAY);
    }

    #[test]
    fn the_gaps_between_the_three_pieces_are_a_t() {
        let img = rgba(500, Variant::Rounded).unwrap_or_default();
        // Top head, left and right halves of the shell.
        assert_eq!(px(&img, 500, 250, 120), CREAM);
        assert_eq!(px(&img, 500, 170, 300), CREAM);
        assert_eq!(px(&img, 500, 330, 300), SAND);
        // The T's bar crosses the vessel's full width and its stem runs down to the bottom head.
        for x in [115, 250, 385] {
            assert_eq!(px(&img, 500, x, 201), CLAY, "bar at x = {x}");
        }
        for y in [240, 330, 420] {
            assert_eq!(px(&img, 500, 250, y), CLAY, "stem at y = {y}");
        }
    }

    #[test]
    fn the_t_still_shows_at_16_pixels() {
        let img = rgba(16, Variant::Rounded).unwrap_or_default();
        let green = |x, y| i32::from(px(&img, 16, x, y)[1]);
        // The stem (columns 7 and 8) and the bar (row 6) are darker than the pieces beside them.
        assert!(green(5, 10) - green(7, 10) > 40 && green(10, 10) - green(8, 10) > 40);
        assert!(green(6, 4) - green(6, 6) > 60);
    }

    #[test]
    fn the_maskable_drawing_stays_in_the_safe_circle() {
        let img = rgba(200, Variant::Maskable).unwrap_or_default();
        for y in 0..200u32 {
            for x in 0..200u32 {
                let (dx, dy) = (f64::from(x) + 0.5 - 100.0, f64::from(y) + 0.5 - 100.0);
                if dx * dx + dy * dy > 80.0 * 80.0 {
                    assert_eq!(px(&img, 200, x, y), CLAY, "({x}, {y})");
                }
            }
        }
    }
}
