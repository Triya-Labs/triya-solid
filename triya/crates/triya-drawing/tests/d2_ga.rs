// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 D2 exit: every new support, internal and outfit kind appears on the GA. The D2 fixtures
//! (a column and a horizontal drum) are drawn: every attachment is marked in the elevation or the
//! plan, the internals are dashed (hidden lines), and the positioned kinds are dimensioned from
//! the datum.

use solidcraft_engine_app as _; // installs the command families when the binary loads
use triya_drawing::dims;
use triya_drawing::model::{Edge, Layer, View};
use triya_drawing::vessel_views::{self, VesselModel};
use triya_vessel::VesselDoc;

fn model(text: &str) -> VesselModel {
    let doc = VesselDoc::from_json(text).unwrap();
    let m = VesselModel::embedded(&doc).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    m
}

fn marks(v: &View) -> Vec<String> {
    v.labels.iter().flat_map(|l| l.text.split(", ").map(str::to_string)).collect()
}

/// The bounding box of an edge's points (lines and polylines; others ignored).
fn points(e: &Edge) -> Vec<[f64; 2]> {
    match e {
        Edge::Line { a, b } => vec![[a.x, a.y], [b.x, b.y]],
        Edge::Polyline { points, .. } => points.iter().map(|p| [p.x, p.y]).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn every_d2_kind_is_marked_on_the_column_elevation() {
    let m = model(include_str!("../../triya-vessel/tests/reference/d2-column.json"));
    let mut v = vessel_views::elevation(&m, 1.0 / 25.0).unwrap();
    // A support behind the shell is marked in the plan, not the elevation.
    let mut labels = marks(&v);
    labels.extend(marks(&vessel_views::plan(&m, 1.0 / 25.0).unwrap()));
    for a in m.doc.attachments.iter().filter(|a| !matches!(a.kind.name(), "fireproofing" | "stiffening_ring")) {
        assert!(labels.iter().any(|t| t == &a.id), "{} ({}) is not marked: {labels:?}", a.id, a.kind.name());
    }
    // Rings round the shell are not marked (as the stiffening rings before D2): their outlines
    // are drawn, the fire-proofing 50 outside the 810 skirt, the tee girder's flange to 920.
    let xs: Vec<f64> = v.edges.iter().filter(|e| e.layer == Layer::Visible).flat_map(|e| points(&e.edge)).map(|p| p[0].abs()).collect();
    for r in [860.0, 920.0] {
        assert!(xs.iter().any(|x| (x - r).abs() < 0.5), "nothing drawn at {r} from the axis");
    }
    // The internals sit inside the shell, so their edges are hidden lines; the outfit outside
    // it is visible.
    let ri = 800.0;
    let hidden_inside = v.edges.iter().filter(|e| e.layer == Layer::Hidden).flat_map(|e| points(&e.edge)).filter(|p| p[0].abs() < ri - 0.5).count();
    assert!(hidden_inside > 20, "only {hidden_inside} hidden points inside the shell");
    // Tray rings, the demister and the platform are dimensioned from the datum.
    dims::elevation(&m, &mut v);
    let text: Vec<String> = v.dimensions.iter().map(|d| format!("{d:?}")).collect();
    for id in ["TR1", "DM1", "PF1", "SO1", "NP1", "DV1"] {
        assert!(text.iter().any(|t| t.contains(&format!("{id}.axial.mm"))), "{id} has no axial dimension");
    }
}

#[test]
fn the_drum_shows_its_baffle_weir_and_sliding_saddle() {
    let m = model(include_str!("../../triya-vessel/tests/reference/d2-drum.json"));
    let v = vessel_views::elevation(&m, 1.0 / 20.0).unwrap();
    let p = vessel_views::plan(&m, 1.0 / 20.0).unwrap();
    let mut labels = marks(&v);
    labels.extend(marks(&p));
    for id in ["S1", "S2", "BF1", "WR1", "IP1", "NP1", "EB1"] {
        assert!(labels.iter().any(|t| t == id), "{id} is not marked: {labels:?}");
    }
    // The baffle and weir are inside: hidden lines in the elevation.
    assert!(v.edges.iter().any(|e| e.layer == Layer::Hidden));
}

/// An exchanger's GA on A1: its long parts list stands beside the title block and the revisions, a
/// list too long for the sheet says what is left out, and no number of the row of elements is wider
/// than what it measures (flange, tubesheet and flange were printed over each other).
#[test]
fn an_exchangers_ga_prints_nothing_over_the_title_block_or_itself() {
    use triya_drawing::ga::{GaOptions, REVISION_WIDTH, general_arrangement};
    use triya_drawing::model::{DimKind, TEXT_H, TableKind, ViewKind};
    use triya_drawing::plot::{text_width, title_block_rect};
    let m = model(include_str!("../../triya-vessel/samples/hx-aes.json"));
    for n in [49, 119] {
        let items: Vec<_> = (0..n)
            .map(|i| serde_json::json!({"id": format!("P{i}"), "description": format!("part {i} of the exchanger"), "material": "SA-516 Gr.70", "qty": 1, "weight_kg": 1.0 + i as f64}))
            .collect();
        let sheet = general_arrangement(&m, Some(&serde_json::json!({ "items": items })), &GaOptions::default()).unwrap();
        let (w, h) = sheet.size.mm();
        let (block, _, _) = title_block_rect(&sheet).unwrap();
        let bom = sheet.tables.iter().find(|t| t.kind == TableKind::Bom).unwrap();
        let clear = block.x.min(w - 10.0 - REVISION_WIDTH);
        assert!(bom.at.x + bom.width() <= clear || bom.at.y - bom.height() >= block.y, "{n}: {:?} over the title block", bom.at);
        assert!(bom.at.y <= h && bom.at.y - bom.height() >= 0.0, "{n}: {:?} {}", bom.at, bom.height());
        let cut = bom.rows.iter().any(|r| r.iter().any(|c| c.contains("MORE ITEMS")));
        assert_eq!(cut, n > 100, "{n} items: {} rows", bom.rows.len());
        assert!(bom.rows.last().unwrap().iter().any(|c| c.starts_with("TOTAL")));

        let v = sheet.views.iter().find(|v| v.kind == ViewKind::Elevation).unwrap();
        let row = v.dimensions.iter().filter(|d| d.source.contains("FCH.length_mm")).find_map(|d| match d.kind {
            DimKind::Linear { line_at, .. } => Some(line_at.y),
            _ => None,
        });
        for d in &v.dimensions {
            if let DimKind::Linear { a, b, line_at, .. } = d.kind
                && Some(line_at.y) == row
            {
                let length = (b.x - a.x).abs() * v.scale;
                assert!(text_width(&d.text, TEXT_H) <= length, "{} on {length:.1} mm ({})", d.text, d.source);
            }
        }
        // The parts of the girth joints go by their marks, clear of each other.
        for (i, a) in v.labels.iter().enumerate() {
            for b in v.labels.iter().skip(i + 1) {
                let w = (text_width(&a.text, a.height) + text_width(&b.text, b.height)) / 2.0;
                let (dx, dy) = ((a.at.x - b.at.x).abs() * v.scale, (a.at.y - b.at.y).abs() * v.scale);
                assert!(dx >= w || dy >= a.height.max(b.height), "`{}` over `{}`", a.text, b.text);
            }
        }
        assert!(v.labels.iter().any(|l| l.text == "TS1") && !v.labels.iter().any(|l| l.text.contains("FLAT COVER")));
        assert!(!sheet.title_block.title.contains("VESSEL"), "{}", sheet.title_block.title);
    }
}

/// A small sheet has no room for table columns beside the title block: they stand above it, and
/// the vessel is still drawn, with nothing over the block.
#[test]
fn a_vessel_still_fits_a_small_sheet() {
    use triya_drawing::ga::{GaOptions, REVISION_WIDTH, general_arrangement};
    use triya_drawing::model::{SheetSize, TableKind};
    use triya_drawing::plot::title_block_rect;
    let script: serde_json::Value = serde_json::from_str(include_str!("../../triya-vessel/examples/vessel-a-shell.json")).unwrap();
    let m = model(&script["commands"][0]["params"]["doc"].to_string());
    let sheet = general_arrangement(&m, None, &GaOptions { size: SheetSize::A3, ..Default::default() }).unwrap();
    assert!(sheet.views.iter().all(|v| v.scale >= 1.0 / 1000.0) && !sheet.views.is_empty());
    let (w, h) = sheet.size.mm();
    let (block, _, _) = title_block_rect(&sheet).unwrap();
    let revisions = sheet.tables.iter().find(|t| t.kind == TableKind::Revisions).map_or(block.y, |t| t.at.y);
    for t in sheet.tables.iter().filter(|t| t.kind != TableKind::Revisions) {
        let beside = t.at.x + t.width() <= block.x.min(w - 10.0 - REVISION_WIDTH);
        assert!(beside || t.at.y - t.height() >= revisions, "{:?} over the title block", t.kind);
        assert!(t.at.x >= 0.0 && t.at.y <= h, "{:?} at {:?}", t.kind, t.at);
    }
}
