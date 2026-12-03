// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The Open Engineering Tools title block (`triya-drawing/templates/oet-title-block.svg`, the
//! beta's) as an upstream title-block definition (Plan-2 F1.1): the same 180 × 56 mm grid, each
//! value a live field of the drawing, its newest revision or its sheet, so editing a drawing
//! property or a revision row in the Drawing workspace changes the block, and nothing is typed
//! into it. The size cell is the one fixed text (the paper the block is made for).
//!
//! | row (from the top) | cells |
//! |---|---|
//! | 12 mm | organisation · project |
//! | 16 mm | title |
//! | 12 mm | drawing no. · projection · rev · size |
//! | 16 mm | drawn · checked · date · scale · sheet |

use serde_json::{Value, json};

/// The block's width and height (mm).
pub const SIZE: [f64; 2] = [180.0, 56.0];

/// The drawing property the title cell reads (`drawing.properties`' description).
pub const TITLE_PROPERTY: &str = "description";

fn field(source: &str, key: &str) -> Value {
    json!({"field": {"source": source, "key": key, "format": {"decimals": null, "unit": null}}})
}

fn text_cell(name: &str, svg: [f64; 4], label: Option<&str>, cap: f64, content: Vec<Value>) -> Value {
    json!({
        "name": name,
        "rect_mm": rect(svg),
        "label": label.map(|t| json!({"text": t, "cap_mm": 2.0})),
        "kind": {"text": {"content": content, "cap_mm": cap, "align": "left", "fit": {"max_chars": null, "wide_max_chars": null, "wrap": false}}},
    })
}

/// A rectangle given as the SVG template had it (x0, y0 from the block's top-left, y down, then
/// x1, y1) in upstream's frame (from the block's lower-right corner, y up).
fn rect(svg: [f64; 4]) -> [f64; 4] {
    let [x0, y0, x1, y1] = svg;
    [x0 - SIZE[0], SIZE[1] - y1, x1 - SIZE[0], SIZE[1] - y0]
}

/// The OET block for a sheet of paper `size` (`A0` … `A4`).
pub fn oet_block(size: &str) -> Value {
    let cells = vec![
        text_cell("organization", [0.0, 0.0, 110.0, 12.0], None, 5.0, vec![field("drawing", "organization")]),
        text_cell("project", [110.0, 0.0, 180.0, 12.0], Some("PROJECT"), 3.0, vec![field("drawing", "project")]),
        text_cell("title", [0.0, 12.0, 180.0, 28.0], Some("TITLE"), 5.0, vec![field("drawing", &format!("properties.{TITLE_PROPERTY}"))]),
        text_cell("drawing_number", [0.0, 28.0, 95.0, 40.0], Some("DRAWING NO."), 3.5, vec![field("drawing", "number")]),
        json!({"name": "projection", "rect_mm": rect([95.0, 28.0, 120.0, 40.0]), "label": {"text": "PROJ.", "cap_mm": 2.0}, "kind": "projection_symbol"}),
        text_cell("revision", [120.0, 28.0, 145.0, 40.0], Some("REV"), 3.5, vec![field("revision", "revision")]),
        text_cell("size", [145.0, 28.0, 180.0, 40.0], Some("SIZE"), 3.5, vec![json!({"text": size})]),
        text_cell("drawn_by", [0.0, 40.0, 36.0, 56.0], Some("DRAWN"), 3.0, vec![field("revision", "designer")]),
        text_cell("checked_by", [36.0, 40.0, 72.0, 56.0], Some("CHECKED"), 3.0, vec![field("revision", "checker")]),
        text_cell("date", [72.0, 40.0, 108.0, 56.0], Some("DATE"), 3.0, vec![field("revision", "date")]),
        text_cell("scale", [108.0, 40.0, 144.0, 56.0], Some("SCALE"), 3.0, vec![field("sheet", "scale")]),
        text_cell(
            "sheet",
            [144.0, 40.0, 180.0, 56.0],
            Some("SHEET"),
            3.0,
            vec![field("sheet", "number"), json!({"text": " OF "}), field("sheet", "count")],
        ),
    ];
    json!({"size_mm": SIZE, "outline_line_mm": 0.7, "cell_line_mm": 0.35, "cells": cells})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_keeps_the_beta_grid_in_upstreams_frame() {
        let b = oet_block("A1");
        let cells = b["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 12);
        // The organisation row is the top 12 mm, left 110 mm.
        assert_eq!(cells[0]["rect_mm"], json!([-180.0, 44.0, -70.0, 56.0]));
        // The sheet cell is the bottom-right corner.
        assert_eq!(cells[11]["rect_mm"], json!([-36.0, 0.0, 0.0, 16.0]));
        for c in cells {
            let r: Vec<f64> = c["rect_mm"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert!(r[0] >= -180.0 && r[0] < r[2] && r[2] <= 0.0 && r[1] >= 0.0 && r[1] < r[3] && r[3] <= 56.0, "{c}");
        }
        assert_eq!(cells[6]["kind"]["text"]["content"][0]["text"], json!("A1"));
    }
}
