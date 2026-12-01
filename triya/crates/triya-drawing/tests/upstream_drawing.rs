// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! PLAN-2 A.8 spike for phase F1 (decision O3: the GA becomes an upstream drawing): every upstream
//! drawing command the GA composer will call exists in the registry and runs, three that F1 wanted
//! are still planned placeholders in v0.53.0 (F1 works around them), and upstream's drawing path
//! works end to end on a regenerated vessel shell (create with standard views, export PDF and DXF).

use serde_json::json;
use solidcraft_engine::Session;

/// The commands F1 composes the GA from (PLAN-2 §8).
const F1_COMMANDS: &[&str] = &[
    "drawing.create",
    "drawing.template.apply",
    "drawing.properties.set",
    "drawing.view.base",
    "drawing.view.projected",
    "drawing.view.section",
    "drawing.view.detail",
    "drawing.dimension.add",
    "drawing.balloon.add",
    "drawing.note.add",
    "drawing.table.add",
    "drawing.revision.add",
    "drawing.sketch.create",
    "drawing.export",
];

/// Planned (not runnable) in v0.53.0, with upstream's issue: F1 draws chains as single
/// `drawing.dimension.add` runs, the parts list / BOM as a `drawing.table.add`, and weld marks as
/// notes. When this test fails, upstream has landed one: move it to `F1_COMMANDS` and use it.
const PLANNED_IN_0_53: &[(&str, &str)] = &[("drawing.dimension.chain", "4896"), ("drawing.weld", "7259"), ("drawing.parts_list", "3874")];

#[test]
fn the_planned_ones_are_still_placeholders() {
    for (id, issue) in PLANNED_IN_0_53 {
        let spec = solidcraft_engine::find_command(id).unwrap_or_else(|| panic!("{id} is gone"));
        assert_eq!(spec.planned, Some(*issue), "{id}: upstream changed it, revisit F1's workaround");
    }
}

#[test]
fn every_drawing_command_the_ga_needs_exists_and_works() {
    let mut missing = Vec::new();
    for id in F1_COMMANDS {
        match solidcraft_engine::find_command(id) {
            Some(spec) if spec.planned.is_none() => {}
            Some(_) => missing.push(format!("{id} (planned)")),
            None => missing.push(format!("{id} (missing)")),
        }
    }
    assert!(missing.is_empty(), "upstream drawing commands F1 needs: {missing:?}");
}

#[test]
fn a_vessel_shell_draws_and_exports_through_upstream() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let script: serde_json::Value = serde_json::from_str(include_str!("../../triya-vessel/examples/cylinder.json")).unwrap();
    let mut s = Session::default();
    for step in script["commands"].as_array().unwrap() {
        s.execute(step["command"].as_str().unwrap(), &step["params"]).unwrap();
    }
    let drawing = s.execute("drawing.create", &json!({"standard_views": true})).unwrap();
    let sheet = drawing["sheets"][0]["id"].clone();
    assert!(!sheet.is_null(), "{drawing}");
    let dir = std::env::temp_dir().join(format!("triya-upstream-drawing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = dir.join("cylinder.pdf");
    s.execute("drawing.export", &json!({"sheet": sheet, "format": "pdf", "path": pdf.to_string_lossy()})).unwrap();
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"), "a PDF");
    let dxf = s.execute("drawing.export", &json!({"sheet": sheet, "format": "dxf"})).unwrap();
    assert!(dxf.to_string().contains("SECTION"), "DXF text in the reply");
    let _ = std::fs::remove_dir_all(&dir);
}
