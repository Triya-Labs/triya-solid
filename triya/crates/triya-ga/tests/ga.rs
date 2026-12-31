// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 F1 acceptance: the GA of vessels A, B and C is an upstream drawing that opens in the
//! Drawing workspace and exports PDF and DXF through upstream; `vessel.ga.update` keeps the
//! user's edits in one undo step. `TRIYA_GA_OUT=<dir>` also writes each GA's PDF and PNG there
//! (the owner's review copies, `screenshots/phase-f1/`).

#![allow(clippy::print_stderr)] // timings and warnings go to the test log

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::collections::{BTreeMap, BTreeSet};

fn register() {
    let _ = solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS);
    let _ = solidcraft_engine::cmd::triya_extra::register(triya_ga::COMMANDS);
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    let t = std::time::Instant::now();
    let r = s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
    eprintln!("{id}: {:.2} s", t.elapsed().as_secs_f64());
    r
}

fn vessel(which: &str) -> Session {
    vessel_with(which, false)
}

fn vessel_with(which: &str, join_nozzles: bool) -> Session {
    register();
    let path = format!("{}/../triya-vessel/tests/reference/vessel-{which}.json", env!("CARGO_MANIFEST_DIR"));
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut s = Session::default();
    run(&mut s, "vessel.new", json!({ "doc": doc }));
    run(&mut s, "vessel.regenerate", json!({ "join_nozzles": join_nozzles }));
    s
}

fn out_dir() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var("TRIYA_GA_OUT").ok()?);
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn ga_of(which: &str) {
    let mut s = vessel(which);
    // F1's sheets alone (the whole set is `tests/set.rs`'s).
    let g = run(&mut s, "vessel.ga.generate", json!({"sheets": ["orientation"]}));
    eprintln!("vessel {which}: views {} dims {} made {} warnings {:#}", g["drawing_views"], g["dimensions"], g["made"], g["warnings"]);
    let drawing = g["drawing"].as_str().unwrap().to_string();
    assert_eq!(g["drawing_views"].as_array().unwrap().len(), 3, "{g:#}");
    assert!(g["dimensions"].as_u64().unwrap() >= 3, "{g:#}");
    assert!(g["sheets"]["ga"].is_string() && g["sheets"]["orientation"].is_string(), "{g:#}");
    // It opens in the Drawing workspace.
    let open = run(&mut s, "drawing.open", json!({ "drawing": drawing }));
    // The GA, the nozzle orientation and the (unprinted) sheet the section is cut on.
    let names: Vec<&str> = open["sheets"].as_array().unwrap().iter().filter_map(|s| s["name"].as_str()).collect();
    assert_eq!(names, ["GA", "NOZZLE ORIENTATION", "SECTION CUT"]);
    parity(&mut s, which, &g);
    run(&mut s, "drawing.close", json!({}));
    let dir = out_dir().unwrap_or_else(std::env::temp_dir);
    let pdf = dir.join(format!("vessel-{which}-ga.pdf"));
    let e = run(&mut s, "vessel.ga.export", json!({ "path": pdf.to_string_lossy() }));
    assert!(std::fs::metadata(&pdf).unwrap().len() > 10_000, "{e}");
    let dxf = run(&mut s, "vessel.ga.export", json!({ "format": "dxf" }));
    let text = dxf["text"].as_str().unwrap();
    assert!(text.contains("VISIBLE") && text.contains("TEXT"), "DXF layers");
    if out_dir().is_some() {
        let dxf_path = dir.join(format!("vessel-{which}-ga.dxf"));
        std::fs::write(&dxf_path, text).unwrap();
        for sheet in ["ga", "orientation"] {
            let png = dir.join(format!("vessel-{which}-{sheet}.png"));
            run(&mut s, "vessel.ga.export", json!({ "path": png.to_string_lossy(), "sheet": sheet, "dpi": 150 }));
        }
    }
}

/// Every word the drawing shows, as upstream reads it: its notes (tables, labels, marks and the
/// fixed dimensions' texts are notes), its dimensions' texts, its title blocks' cells and labels, and
/// its revision rows. Upstream writes text as outlines in every export, so the records are read.
fn shown_texts(s: &mut Session, g: &Value) -> BTreeSet<String> {
    let mut have = BTreeSet::new();
    let mut add = |text: &str| {
        for line in text.lines() {
            have.insert(line.trim().to_string());
        }
    };
    for sheet in ["ga", "orientation"] {
        let scene = run(s, "drawing.scene", json!({"sheet": g["sheets"][sheet]}));
        for n in scene["notes"].as_array().unwrap() {
            add(run(s, "drawing.note.inspect", json!({"note": n["note"]}))["text"].as_str().unwrap());
        }
        for d in scene["dimensions"].as_array().unwrap() {
            add(run(s, "drawing.dimension.inspect", json!({"dimension": d["dimension"]}))["text"].as_str().unwrap());
        }
    }
    let d = run(s, "drawing.inspect", json!({}));
    for sheet in d["sheets"].as_array().unwrap() {
        for cell in sheet["title_block_cells"].as_array().into_iter().flatten() {
            add(cell["text"].as_str().unwrap());
        }
    }
    for cell in triya_ga::title_block::oet_block("A1")["cells"].as_array().unwrap() {
        add(cell["label"]["text"].as_str().unwrap_or(""));
    }
    for row in d["revisions"]["rows"].as_array().unwrap() {
        for key in ["revision", "description", "designer", "checker", "date"] {
            add(row[key].as_str().unwrap());
        }
    }
    have
}

/// The first number in `text`, with what is around it.
fn number_in(text: &str) -> Option<(&str, f64, &str)> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let len = text[start..].find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len() - start);
    Some((&text[..start], text[start..start + len].parse().ok()?, &text[start + len..]))
}

/// Plan-2 F1.5: the GA says everything the retired Triya 0.1 writer's golden sheet said
/// (`tests/parity/`, its texts). What may differ, and why:
/// - weights (the numbers with decimals or in kg): the bodies are measured on solidcore since v0.53.0, so a
///   BOM row may move by up to 3 % (the 2:1 heads most) or 0.05 kg; whole millimetres must match;
/// - a nozzle's pad is a line of its own since 2026-12-31 (it can have its own material): the
///   golden of vessel A says so;
/// - the BOM title: the goldens were made without a regenerate, so they say the weights are
///   handbook values; a GA is made from the regenerated vessel;
/// - the sheet count: the nozzle orientation is its own sheet now (`1 OF 2`);
/// - `REVISIONS` and `BY`: upstream's revision table has no title row and heads its columns itself.
fn parity(s: &mut Session, which: &str, g: &Value) {
    let have = shown_texts(s, g);
    let path = format!("{}/tests/parity/vessel_{which}_ga.json", env!("CARGO_MANIFEST_DIR"));
    let golden: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let close = |want: &str| {
        let Some((before, w, after)) = number_in(want) else { return false };
        // Weights are the numbers with decimals or in kg; dimensions are whole millimetres and must match.
        let tolerance = if want.contains('.') || after.ends_with("kg") { (0.03 * w.abs()).max(0.05) } else { 0.0 };
        have.iter().filter_map(|h| number_in(h)).any(|(b, v, a)| b == before && a == after && (v - w).abs() <= tolerance)
    };
    let allowed = ["BILL OF MATERIALS (WEIGHTS: HANDBOOK VALUES WHERE NOT REGENERATED)", "1 OF 1", "REVISIONS", "BY"];
    let missing: Vec<&str> = golden["texts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|t| !have.contains(*t) && !allowed.contains(t) && !close(t))
        .collect();
    let nearest: Vec<(&str, f64)> = missing
        .iter()
        .filter_map(|m| number_in(m).map(|(_, w, _)| (*m, w)))
        .map(|(m, w)| {
            (
                m,
                have.iter()
                    .filter_map(|h| number_in(h))
                    .map(|(_, v, _)| v)
                    .fold(f64::NAN, |a: f64, v| if a.is_nan() || (v - w).abs() < (a - w).abs() { v } else { a }),
            )
        })
        .collect();
    assert!(missing.is_empty(), "vessel {which}: the GA leaves out {missing:?} (nearest {nearest:?})");
    for t in ["BILL OF MATERIALS", "1 OF 2"] {
        assert!(have.contains(t), "vessel {which}: {t}");
    }
}

#[test]
fn ga_of_vessel_a_is_an_upstream_drawing_and_exports_pdf_and_dxf() {
    ga_of("a");
}

/// The items `vessel.ga.generate` made, from the drawing's registry.
fn registry(s: &mut Session) -> triya_ga::registry::Registry {
    triya_ga::registry::Registry::load(s)
}

/// The GA's dimensions: those measured on the model by what they are of, and every text, the fixed
/// ones' too (the reply lists them).
fn dimensions(s: &mut Session, g: &Value) -> (BTreeMap<String, String>, Vec<String>) {
    let items = registry(s).items.into_iter().filter(|(_, i)| i.kind == "dimension");
    let measured: BTreeMap<String, String> =
        items.map(|(k, i)| (k, run(s, "drawing.dimension.inspect", json!({"dimension": i.id}))["text"].as_str().unwrap().to_string())).collect();
    let mut texts: Vec<String> = measured.values().cloned().collect();
    for w in g["warnings"].as_array().unwrap().iter().filter_map(Value::as_str) {
        if let Some((_, fixed)) = w.split_once("drawn fixed (no model corner to measure): ") {
            texts.extend(fixed.split(", ").map(str::to_string));
        }
    }
    texts.sort();
    (measured, texts)
}

/// Joined nozzles (the workspace's default) are part of their shell: a neck ends there in the saddle
/// where the two meet, which is no circle, and a nozzle on a head's axis cuts the head's crown away.
/// The GA has every dimension it has with separate nozzles, and they read the same.
fn joined_like_separate(which: &str) -> BTreeMap<String, String> {
    let [separate, joined] = [false, true].map(|join| {
        let mut s = vessel_with(which, join);
        let g = run(&mut s, "vessel.ga.generate", json!({"sheets": ["orientation"]}));
        let warnings = g["warnings"].as_array().unwrap().iter().filter_map(Value::as_str);
        let refused: Vec<&str> = warnings.filter(|w| w.starts_with("dim.")).collect();
        assert!(refused.is_empty(), "vessel {which}, joined {join}: dimensions upstream refused: {refused:#?}");
        run(&mut s, "drawing.open", json!({"drawing": g["drawing"]}));
        dimensions(&mut s, &g)
    });
    assert_eq!(joined.1, separate.1, "vessel {which}");
    // Two on vessel A, N2's and N5's: a slanted nozzle's is along it, not its height on the paper. One
    // on vessel B, N4's: square to the head, so measured from the head's surface (not the TL).
    let from_od = joined.1.iter().filter(|t| t.ends_with("FROM OD")).collect::<Vec<_>>();
    let want: &[&str] = match which {
        "a" => &["200 FROM OD", "200 FROM OD"],
        "b" => &["3400 FROM OD"],
        _ => &[],
    };
    assert_eq!(from_od, want);
    joined.0
}

#[test]
fn joined_nozzles_keep_every_dimension_of_vessel_a() {
    let measured = joined_like_separate("a");
    assert_eq!(measured.get("dim.elevation.N1.axial.mm").map(String::as_str), Some("600"), "measured, not fixed: {measured:#?}");
}

#[test]
fn joined_nozzles_keep_every_dimension_of_vessel_b() {
    joined_like_separate("b");
}

#[test]
fn joined_nozzles_keep_every_dimension_of_vessel_c() {
    joined_like_separate("c");
}

fn drawing_of(s: &Session) -> String {
    s.doc.metadata.get(triya_drawing::commands::SHEET_KEY).and_then(|v| v["drawing"].as_str()).unwrap().to_string()
}

#[test]
fn update_keeps_hand_edits_and_is_one_undo_step() {
    let mut s = vessel("a");
    let g = run(&mut s, "vessel.ga.generate", json!({"sheets": ["orientation"]}));
    let drawing = drawing_of(&s);
    // The update is the drawing's: it runs with the GA open in the Drawing workspace.
    assert!(s.execute("vessel.ga.update", &json!({})).is_err(), "refused with no drawing open");
    run(&mut s, "drawing.open", json!({ "drawing": drawing }));
    // Right after generating, an update finds nothing the user did: everything is made again.
    let u = run(&mut s, "vessel.ga.update", json!({}));
    assert_eq!(u["kept"], 0, "nothing was edited: {u:#}");
    assert_eq!(u["left_out"], 0, "{u:#}");
    assert_eq!(u["made"], g["made"], "{u:#}");
    // The user edits a dimension, deletes a note and adds one of their own.
    let reg = registry(&mut s);
    let dim = reg.items.iter().find(|(_, i)| i.kind == "dimension").map(|(k, i)| (k.clone(), i.id.clone())).unwrap();
    let note = reg.items.iter().find(|(k, i)| i.kind == "note" && k.starts_with("note.")).map(|(k, i)| (k.clone(), i.id.clone())).unwrap();
    run(&mut s, "drawing.dimension.edit", json!({"dimension": dim.1, "set": {"offset_mm": 33.0}}));
    run(&mut s, "drawing.note.delete", json!({"note": note.1}));
    let sheet = reg.sheets["ga"].clone();
    let mine = run(&mut s, "drawing.note.add", json!({"anchor": {"sheet": sheet}, "at": [100, 100], "content": "MY NOTE"}))["note"]
        .as_str()
        .unwrap()
        .to_string();
    let before = s.doc.drawings.clone();
    let u = run(&mut s, "vessel.ga.update", json!({}));
    assert!(u["kept"].as_u64().unwrap() >= 1, "the edited dimension is kept: {u:#}");
    assert!(u["left_out"].as_u64().unwrap() >= 1, "the deleted note is not made again: {u:#}");
    let reg = registry(&mut s);
    assert_eq!(reg.items.get(&dim.0).map(|i| i.id.clone()), Some(dim.1.clone()), "the edited dimension is the same one");
    assert!(reg.removed.contains(&note.0) && !reg.items.contains_key(&note.0));
    let d = run(&mut s, "drawing.dimension.inspect", json!({"dimension": dim.1}));
    assert_eq!(d["record"]["offset_mm"], 33.0, "{d}");
    assert_eq!(run(&mut s, "drawing.note.inspect", json!({"note": mine}))["record"]["content"], json!([{"text": "MY NOTE"}]));
    // One undo step of the drawing takes the whole update back.
    let after = s.doc.drawings.clone();
    run(&mut s, "edit.undo", json!({}));
    assert!(s.doc.drawings == before, "one undo step restores the drawing as it was before the update");
    run(&mut s, "edit.redo", json!({}));
    assert!(s.doc.drawings == after);
}

fn deep(n: usize) -> Value {
    (0..n).fold(json!(1), |v, _| json!([v]))
}

#[test]
fn ga_commands_never_panic_on_hostile_params() {
    register();
    let doc: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/../triya-vessel/tests/reference/vessel-a.json", env!("CARGO_MANIFEST_DIR"))).unwrap(),
    )
    .unwrap();
    let hostile = [
        json!(null),
        json!([]),
        json!("x"),
        json!({"size": 5}),
        json!({"size": "A9"}),
        json!({"views": "elevation"}),
        json!({"views": [1, 2]}),
        json!({"tables": [null]}),
        json!({"scale": -1}),
        json!({"scale": "1:0"}),
        json!({"scale": f64::MAX}),
        json!({"fresh": "yes"}),
        json!({"open": 1}),
        json!({"format": "exe"}),
        json!({"format": "pdf"}),
        json!({"path": ""}),
        json!({"sheet": "nowhere", "format": "svg"}),
        json!({"title_block": {"title": 5}}),
        json!({"dpi": -5, "format": "png", "path": "/nonexistent/dir/x.png"}),
        json!({"x": deep(200)}),
    ];
    for spec in triya_ga::COMMANDS {
        let mut s = Session::default();
        // Without a vessel every command is refused.
        assert!(s.execute(spec.id, &json!({})).is_err(), "{}", spec.id);
        s.execute("vessel.new", &json!({ "doc": doc })).unwrap();
        // A valid set of options composes a whole drawing (seconds), so the composing commands
        // get only the malformed ones; preview and export (refused without a drawing) get all.
        let composes = matches!(spec.id, "vessel.ga.generate.start" | "vessel.ga.generate" | "vessel.ga.update");
        for p in hostile.iter().filter(|p| {
            !composes
                || triya_drawing::commands::options_from("t", Default::default(), p).is_err()
                || p.get("fresh").is_some_and(|f| !f.is_boolean())
                || p.get("open").is_some_and(|f| !f.is_boolean())
        }) {
            let _ = s.execute(spec.id, p);
        }
    }
}

#[test]
fn ga_of_vessel_b_horizontal_on_saddles() {
    ga_of("b");
}

#[test]
fn ga_of_vessel_c_with_a_limpet_coil() {
    ga_of("c");
}

/// Planned (not runnable) in v0.53.0, with upstream's issue: the GA draws chains as single
/// dimensions, the BOM as a table sketch with notes, and weld marks as notes. When this fails,
/// upstream has landed one: use it in `compose` and drop it from this list (from A.8's spike).
const PLANNED_IN_0_53: &[(&str, &str)] = &[("drawing.dimension.chain", "4896"), ("drawing.weld", "7259"), ("drawing.parts_list", "3874")];

#[test]
fn the_planned_upstream_commands_are_still_placeholders() {
    for (id, issue) in PLANNED_IN_0_53 {
        let spec = solidcraft_engine::find_command(id).unwrap_or_else(|| panic!("{id} is gone"));
        assert_eq!(spec.planned, Some(*issue), "{id}: upstream changed it, revisit the GA's workaround");
    }
}
