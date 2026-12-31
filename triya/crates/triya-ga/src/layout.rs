// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Laying out a sheet of the set that Triya draws from the analytic model (Plan-2 F2: the
//! tubesheet layout, the baffles, the bundle): its tables stacked above the title block from the
//! right, its views in rows in what is left, all at the largest standard scale that fits.
//!
//! Paper coordinates are millimetres from the sheet's lower-left corner, as upstream's sheet
//! sketches take them; the OET title block sits in the bottom-right corner of the border.

use triya_drawing::ga::extent;
use triya_drawing::model::{P2, Sheet, SheetSize, Table, View, bounds};

use crate::title_block;

/// Standard scales (1:n), largest first: the GA's, with 1:1 to 1:2.5 for the detail sheets.
pub const SCALES: [f64; 24] = [
    1.0, 2.0, 2.5, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 750.0, 1000.0,
    2000.0,
];

/// The border's distance from the paper's edges (upstream's ISO 5457 frame): left, others.
pub const LEFT: f64 = 25.0;
pub const EDGE: f64 = 15.0;
/// Room a view's title and scale take under it.
pub const TITLE_ROOM: f64 = 22.0;
/// Between views, and between tables.
pub const GAP: f64 = 16.0;
pub const TABLE_GAP: f64 = 5.0;
/// The title block's top edge above the paper's bottom edge.
pub const BLOCK_TOP: f64 = 10.0 + title_block::SIZE[1];

/// Stack `tables` in columns from the right, the first just above the title block and the others
/// from the border's bottom, clear of the title block; returns the
/// left edge of what they take (the title block's left edge when there are none).
pub fn place_tables(tables: &mut [Table], w: f64, h: f64) -> f64 {
    let top = h - EDGE;
    let right = w - EDGE;
    let block_left = w - 10.0 - title_block::SIZE[0];
    let mut cols: Vec<Vec<(usize, f64)>> = vec![Vec::new()];
    let mut y = BLOCK_TOP + TABLE_GAP + 4.0;
    for (i, t) in tables.iter().enumerate() {
        let th = t.height();
        if y + th > top && cols.last().is_some_and(|c| !c.is_empty()) {
            cols.push(Vec::new());
            y = EDGE + 4.0;
        }
        if let Some(c) = cols.last_mut() {
            c.push((i, y));
        }
        y += th + TABLE_GAP;
    }
    let mut col_right = right;
    let mut left = block_left;
    for (n, c) in cols.iter().enumerate() {
        if n > 0 {
            col_right = col_right.min(block_left - GAP);
        }
        let cw = c.iter().filter_map(|(i, _)| tables.get(*i)).map(Table::width).fold(0.0, f64::max);
        if cw <= 0.0 {
            continue;
        }
        for (i, y) in c {
            if let Some(t) = tables.get_mut(*i) {
                t.at = P2::new(col_right - t.width(), y + t.height());
            }
        }
        left = left.min(col_right - cw);
        col_right -= cw + GAP;
    }
    left
}

/// A view's size on paper with its title room: (width, height, extent low corner, high corner).
fn size_of(v: &View) -> Option<(f64, f64, P2, P2)> {
    let (lo, hi) = extent(v)?;
    Some((hi.x - lo.x, hi.y - lo.y + TITLE_ROOM, lo, hi))
}

/// Put `views` in rows (left to right, top down) in the area `lo..hi`; false when they don't fit.
pub fn place_rows(views: &mut [View], lo: P2, hi: P2) -> bool {
    let sizes: Vec<Option<(f64, f64, P2, P2)>> = views.iter().map(size_of).collect();
    let width = hi.x - lo.x;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
    let mut x = 0.0;
    for (i, s) in sizes.iter().enumerate() {
        let Some((w, _, _, _)) = s else { continue };
        if *w > width {
            return false;
        }
        if x > 0.0 && x + w > width {
            rows.push(Vec::new());
            x = 0.0;
        }
        if let Some(r) = rows.last_mut() {
            r.push(i);
        }
        x += w + GAP;
    }
    let row_h: Vec<f64> = rows.iter().map(|r| r.iter().filter_map(|i| sizes.get(*i).copied().flatten()).map(|s| s.1).fold(0.0, f64::max)).collect();
    let total: f64 = row_h.iter().sum::<f64>() + GAP * rows.len().saturating_sub(1) as f64;
    if total > hi.y - lo.y {
        return false;
    }
    let mut top = hi.y - (hi.y - lo.y - total) / 2.0;
    for (r, rh) in rows.iter().zip(&row_h) {
        let rw: f64 = r.iter().filter_map(|i| sizes.get(*i).copied().flatten()).map(|s| s.0).sum::<f64>() + GAP * r.len().saturating_sub(1) as f64;
        let mut x = lo.x + (width - rw) / 2.0;
        for i in r {
            if let (Some(v), Some(Some((w, _, elo, ehi)))) = (views.get_mut(*i), sizes.get(*i)) {
                // Top-aligned in its row.
                v.origin = P2::new(x - elo.x, top - ehi.y);
                x += w + GAP;
            }
        }
        top -= rh + GAP;
    }
    true
}

/// A sheet of `size` with `tables` and the views `make(scale)` draws at the largest standard scale
/// (from `from`, 1:n) at which they fit; `None` when they don't fit at 1:2000.
pub fn lay_out(size: SheetSize, from: f64, make: &mut dyn FnMut(f64) -> Vec<View>, mut tables: Vec<Table>) -> Option<Sheet> {
    let (w, h) = size.mm();
    let left = place_tables(&mut tables, w, h);
    // The views go left of the tables (or of the title block), and also above the title block
    // when there are no tables there.
    let lo = P2::new(LEFT + 6.0, EDGE + 6.0);
    let hi = P2::new(left - GAP, h - EDGE - 6.0);
    if hi.x - lo.x < 60.0 {
        return None;
    }
    for d in SCALES.iter().filter(|d| **d >= from) {
        let mut views = make(1.0 / d);
        if place_rows(&mut views, P2::new(lo.x, lo.y + TITLE_ROOM), hi) {
            let mut sheet = Sheet::new(size);
            sheet.views = views;
            sheet.tables = tables;
            return Some(sheet);
        }
    }
    None
}

/// Where a sheet's views and tables reach on paper (for tests: nothing past the border).
pub fn reach(sheet: &Sheet) -> Option<(P2, P2)> {
    let mut pts: Vec<P2> = Vec::new();
    for v in &sheet.views {
        if let Some((lo, hi)) = extent(v) {
            pts.push(v.origin.add(lo));
            pts.push(v.origin.add(hi));
        }
    }
    for t in &sheet.tables {
        pts.push(t.at);
        pts.push(P2::new(t.at.x + t.width(), t.at.y - t.height()));
    }
    bounds(pts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use triya_drawing::model::{Edge, Layer, TableKind};

    #[test]
    fn views_go_in_rows_left_of_the_tables_at_the_largest_scale_that_fits() {
        let mut make = |s: f64| {
            (0..3)
                .map(|i| {
                    let mut v = View::new(&format!("v{i}"), P2::default(), s);
                    v.edge(Edge::Circle { center: P2::default(), radius: 500.0 }, Layer::Visible);
                    v
                })
                .collect::<Vec<_>>()
        };
        let mut t = Table::new(TableKind::Other, "DATA", &["ITEM", "VALUE"], &[40.0, 40.0]);
        t.rows = vec![vec!["A".into(), "1".into()]; 10];
        let sheet = lay_out(SheetSize::A1, 1.0, &mut make, vec![t]).unwrap();
        // Three 1 m circles on A1 beside an 80 mm table: 1:5 (200 mm each) fits in one row.
        assert!((sheet.views[0].scale - 0.2).abs() < 1e-12, "{}", sheet.views[0].scale);
        let (lo, hi) = reach(&sheet).unwrap();
        assert!(lo.x >= LEFT && lo.y >= EDGE && hi.x <= 841.0 - EDGE && hi.y <= 594.0 - EDGE, "{lo:?} {hi:?}");
        // The table sits on the title block, at the right.
        assert!((sheet.tables[0].at.x + 80.0 - (841.0 - EDGE)).abs() < 1e-9);
    }
}
