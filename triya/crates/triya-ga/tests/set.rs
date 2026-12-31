// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 F2 acceptance: the whole drawing set of one vessel (A) and one exchanger (AES) is made
//! by `vessel.ga.generate` as one upstream drawing, sheets numbered in order with a drawing list,
//! and exported as one PDF, a page a sheet. The exchanger's sheets say what its layout says (tube
//! count, passes, plates), its setting plan has the pull space, and an update keeps the set.
//! `TRIYA_GA_OUT=<dir>` also writes every sheet as a PNG and the set as a PDF (the owner's
//! review copies, `screenshots/phase-f2/`).

#![allow(clippy::print_stderr, clippy::unwrap_used, clippy::expect_used, clippy::panic)] // a test

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::collections::BTreeSet;

fn register() {
    let _ = solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS);
    let _ = solidcraft_engine::cmd::triya_extra::register(triya_ga::COMMANDS);
    let _ = triya_hx::register();
}

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    let t = std::time::Instant::now();
    let r = s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
    eprintln!("{id}: {:.2} s", t.elapsed().as_secs_f64());
    r
}

fn out_dir() -> Option<std::path::PathBuf> {
    let d = std::path::PathBuf::from(std::env::var("TRIYA_GA_OUT").ok()?);
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// The words on one sheet: its notes and its dimensions' texts.
fn texts_on(s: &mut Session, sheet: &str) -> BTreeSet<String> {
    let mut have = BTreeSet::new();
    let scene = run(s, "drawing.scene", json!({ "sheet": sheet }));
    for n in scene["notes"].as_array().into_iter().flatten() {
        let t = run(s, "drawing.note.inspect", json!({"note": n["note"]}));
        for line in t["text"].as_str().unwrap().lines() {
            have.insert(line.trim().to_string());
        }
    }
    for d in scene["dimensions"].as_array().into_iter().flatten() {
        let t = run(s, "drawing.dimension.inspect", json!({"dimension": d["dimension"]}));
        have.insert(t["text"].as_str().unwrap().trim().to_string());
    }
    have
}

fn views_on(s: &mut Session, sheet: &str) -> usize {
    run(s, "drawing.scene", json!({ "sheet": sheet }))["views"].as_array().map_or(0, Vec::len)
}

/// Pages in a PDF: its `/Type /Page` objects.
fn pages(pdf: &[u8]) -> usize {
    let text = String::from_utf8_lossy(pdf);
    text.matches("/Type /Page").count() - text.matches("/Type /Pages").count()
}

/// Generate the set, check the order, the drawing list and the PDF; returns the sheets by name.
fn set_of(s: &mut Session, label: &str, expect: &[&str]) -> Vec<(String, String)> {
    let g = run(s, "vessel.ga.generate", json!({}));
    eprintln!("{label}: made {} warnings {:#}", g["made"], g["warnings"]);
    let drawing = g["drawing"].as_str().unwrap().to_string();
    let open = run(s, "drawing.open", json!({ "drawing": drawing }));
    let sheets: Vec<(String, String)> =
        open["sheets"].as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap().to_string(), x["name"].as_str().unwrap().to_string())).collect();
    let names: Vec<&str> = sheets.iter().map(|(_, n)| n.as_str()).collect();
    let mut want: Vec<&str> = expect.to_vec();
    want.push("SECTION CUT");
    assert_eq!(names, want, "{label}: the set's sheets in order");
    // The drawing list on the GA names every printed sheet with its number.
    let ga = texts_on(s, &sheets[0].0);
    assert!(ga.contains("DRAWING LIST"), "{label}: {ga:?}");
    let n = expect.len();
    for (i, name) in expect.iter().enumerate() {
        assert!(ga.contains(&format!("{} OF {n}", i + 1)), "{label}: sheet {} in the list", i + 1);
        assert!(ga.contains(*name), "{label}: {name} in the drawing list");
    }
    // Every sheet but the GA has something on it.
    for (id, name) in sheets.iter().take(n).skip(1) {
        let t = texts_on(s, id);
        assert!(!t.is_empty(), "{label}: {name} is empty");
    }
    run(s, "drawing.close", json!({}));
    let dir = out_dir().unwrap_or_else(std::env::temp_dir);
    let pdf = dir.join(format!("{label}-set.pdf"));
    run(s, "vessel.ga.export", json!({ "path": pdf.to_string_lossy() }));
    let bytes = std::fs::read(&pdf).unwrap();
    assert_eq!(pages(&bytes), n, "{label}: one PDF page a sheet");
    if out_dir().is_some() {
        for (i, (id, name)) in sheets.iter().take(n).enumerate() {
            let slug: String = name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let png = dir.join(format!("{label}-{}-{slug}.png", i + 1));
            run(s, "vessel.ga.export", json!({ "path": png.to_string_lossy(), "sheet": id, "dpi": 150 }));
        }
    }
    sheets
}

fn vessel(which: &str) -> Session {
    register();
    let path = format!("{}/../triya-vessel/tests/reference/vessel-{which}.json", env!("CARGO_MANIFEST_DIR"));
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut s = Session::default();
    run(&mut s, "vessel.new", json!({ "doc": doc }));
    run(&mut s, "vessel.regenerate", json!({"join_nozzles": false}));
    s
}

#[test]
fn the_set_of_vessel_a_is_one_drawing_and_one_pdf() {
    let mut s = vessel("a");
    let sheets = set_of(&mut s, "vessel-a", &["GA", "NOZZLE ORIENTATION", "NOZZLE DETAILS", "SUPPORT DETAILS"]);
    let drawing = s.doc.metadata.get(triya_drawing::commands::SHEET_KEY).unwrap()["drawing"].clone();
    run(&mut s, "drawing.open", json!({ "drawing": drawing }));
    // A detail for every kind of nozzle, a skirt detail and the lifting lugs' and chairs'.
    assert!(views_on(&mut s, &sheets[2].0) >= 3, "nozzle details");
    let t = texts_on(&mut s, &sheets[2].0);
    assert!(t.iter().any(|x| x.starts_with("DETAIL N1")), "{t:?}");
    assert!(t.iter().any(|x| x.ends_with("PROJ.")), "{t:?}");
    let t = texts_on(&mut s, &sheets[3].0);
    assert!(t.contains("DETAIL SKIRT BASE"), "{t:?}");
    assert!(t.iter().any(|x| x.contains("LIFTING LUG")), "{t:?}");
}

/// Nozzles joined to the vessel are no bodies of their own: their details draw the pipe, its bevel
/// and its pad all the same, a weld end and a coupling (which have no flange to show) among them.
#[test]
fn joined_nozzles_have_whole_details() {
    register();
    let noz = |id: &str, at: f64, extra: Value| {
        let mut v = json!({"id": id, "kind": "nozzle", "host": "C1", "axial": {"ref": "host_from", "mm": at}, "angle_deg": 0,
            "frame": {"type": "radial"}, "nps": "6", "schedule": "40", "projection": {"from": "od", "mm": 200}});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v
    };
    let doc = json!({"schema": "triya.vessel/1.0", "id": "V-1", "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "C1", "kind": "cylinder", "length_mm": 2000, "thickness_mm": 10},
            {"id": "H1", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40}],
        "attachments": [
            noz("N1", 400.0, json!({"flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf"}, "blind_cover": true})),
            noz("N2", 1000.0, json!({"weld_prep": {}, "pad": {"width_mm": 80, "thickness_mm": 10, "halves": true, "tell_tale_mm": 11}})),
            noz("N3", 1500.0, json!({"nps": "2", "attach": "set_on", "projection": {"from": "od", "mm": 42}, "fitting": {"type": "coupling", "class": 3000}})),
            // It leans both ways: its wall slants across it.
            noz("N4", 1000.0, json!({"angle_deg": 180, "lean": {"tilt_deg": 35, "side_deg": 20}, "pad": {"width_mm": 60, "thickness_mm": 10},
                "projection": {"from": "od", "mm": 350}})),
            // The same nozzle standing straight is a detail of its own.
            noz("N5", 1000.0, json!({"angle_deg": 90, "pad": {"width_mm": 60, "thickness_mm": 10}, "projection": {"from": "od", "mm": 350}}))]});
    let mut s = Session::default();
    run(&mut s, "vessel.new", json!({ "doc": doc }));
    run(&mut s, "vessel.regenerate", json!({}));
    let g = run(&mut s, "vessel.ga.generate", json!({}));
    let warnings = g["warnings"].to_string();
    assert!(!warnings.contains("nozzle detail"), "{warnings}");
    run(&mut s, "drawing.open", json!({ "drawing": g["drawing"] }));
    let sheet = g["sheets"]["nozzles"].as_str().unwrap().to_string();
    let have = texts_on(&mut s, &sheet);
    for want in [
        "DETAIL N1",
        "BLIND COVER",
        "DETAIL N2",
        "BEVEL 37.5°, 1.6 LAND",
        "WELD END, NO FLANGE, PAD IN 2 HALVES, TELL-TALE HOLE DIA 11",
        "DETAIL N3",
        "DETAIL N4",
        "DETAIL N5",
        "38.3° FROM SQUARE TO THE WALL",
    ] {
        assert!(have.iter().any(|t| t.contains(want)), "no `{want}` in {have:#?}");
    }
    // The flange's view stands so that the whole nozzle is within its cell, not only its flange.
    assert_eq!(views_on(&mut s, &sheet), 1, "the flanged nozzle's; the others are drawn from their sizes");
    if let Some(dir) = out_dir() {
        run(&mut s, "vessel.ga.export", json!({"path": dir.join("joined-nozzles.png").to_string_lossy(), "sheet": "nozzles", "dpi": 110}));
    }
}

/// Elbows with their runs, nozzles on nozzles and elliptical manways: each has its detail, its row
/// in the nozzle schedule and its place on the general arrangement.
#[test]
fn elbows_branches_and_elliptical_manways_are_drawn() {
    register();
    let mut s = Session::default();
    let doc: Value = serde_json::from_str(include_str!("../../triya-vessel/tests/reference/nozzle-shapes.json")).unwrap();
    run(&mut s, "vessel.new", json!({ "doc": doc }));
    run(&mut s, "vessel.regenerate", json!({}));
    let g = run(&mut s, "vessel.ga.generate", json!({"sheets": ["ga", "orientation", "nozzles"]}));
    let warnings = g["warnings"].to_string();
    assert!(!warnings.contains("nozzle detail"), "{warnings}");
    run(&mut s, "drawing.open", json!({ "drawing": g["drawing"] }));
    if let Some(dir) = out_dir() {
        for key in g["sheets"].as_object().unwrap().keys().filter(|k| *k != "cut") {
            let path = dir.join(format!("shapes-{key}.png"));
            run(&mut s, "vessel.ga.export", json!({"path": path.to_string_lossy(), "sheet": key, "dpi": 110}));
        }
    }
    let mut have = BTreeSet::new();
    for id in g["sheets"].as_object().unwrap().values() {
        have.extend(texts_on(&mut s, id.as_str().unwrap()));
    }
    for want in ["DETAIL N1", "ELBOW", "RUN", "DETAIL N1A", "DETAIL N4A", "ALONG N1", "DETAIL M1", "ELLIPTICAL", "406 x 305", "DETAIL M3"] {
        assert!(have.iter().any(|t| t.contains(want)), "no `{want}` in {have:#?}");
    }
}

#[test]
fn the_set_of_an_exchanger_has_its_layout_plates_bundle_and_pull_space() {
    register();
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": "AES 600-4000"}));
    run(&mut s, "vessel.regenerate", json!({"join_nozzles": false}));
    let layout = run(&mut s, "hx.layout", json!({}));
    let sheets = set_of(
        &mut s,
        "aes-600-4000",
        &[
            "GA",
            "NOZZLE ORIENTATION",
            "SETTING PLAN",
            "TUBESHEET LAYOUT",
            "BAFFLES AND SUPPORT PLATES",
            "TUBE BUNDLE",
            "NOZZLE DETAILS",
            "SUPPORT DETAILS",
        ],
    );
    let drawing = s.doc.metadata.get(triya_drawing::commands::SHEET_KEY).unwrap()["drawing"].clone();
    run(&mut s, "drawing.open", json!({ "drawing": drawing }));
    let id = |name: &str| sheets.iter().find(|(_, n)| n == name).unwrap().0.clone();
    // The GA's TEMA data and the layout's counts are the layout engine's.
    let ga = texts_on(&mut s, &id("GA"));
    assert!(ga.contains("TEMA DATA") && ga.contains("AES 600-4000"), "{ga:?}");
    let tubes = layout["counts"]["tubes"].as_u64().unwrap().to_string();
    let ts = texts_on(&mut s, &id("TUBESHEET LAYOUT"));
    assert!(ts.contains(&tubes), "the tube count {tubes} on the tubesheet sheet: {ts:?}");
    assert!(ts.contains("PASS 1") && ts.contains("PASS 2"), "{ts:?}");
    let plates = layout["baffles"]["plates"].as_array().unwrap();
    let pl = texts_on(&mut s, &id("BAFFLES AND SUPPORT PLATES"));
    for p in plates {
        assert!(pl.contains(p["mark"].as_str().unwrap()), "plate {} in the schedule", p["mark"]);
    }
    let bu = texts_on(&mut s, &id("TUBE BUNDLE"));
    assert!(bu.contains("BUNDLE PARTS LIST") && bu.iter().any(|t| t.starts_with("TUBE LENGTH")), "{bu:?}");
    let sp = texts_on(&mut s, &id("SETTING PLAN"));
    assert!(sp.contains("BUNDLE PULL SPACE") && sp.iter().any(|t| t.starts_with("TUBE BUNDLE ")), "{sp:?}");
    // An update keeps the set: the same sheets, nothing the user did, nothing left out.
    let u = run(&mut s, "vessel.ga.update", json!({}));
    assert_eq!(u["left_out"], 0, "{u:#}");
    let after: Vec<String> =
        run(&mut s, "drawing.inspect", json!({}))["sheets"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(after, sheets.iter().map(|(i, _)| i.clone()).collect::<Vec<_>>(), "the update keeps the sheets");
    // Leaving a sheet out of the set deletes Triya's sheet.
    run(&mut s, "vessel.ga.update", json!({"sheets": ["orientation", "tubesheet"]}));
    let names: Vec<String> =
        run(&mut s, "drawing.inspect", json!({}))["sheets"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["GA", "NOZZLE ORIENTATION", "TUBESHEET LAYOUT", "SECTION CUT"]);
}

/// The setting plan is dimensioned from end to end of the vessel: a head's crown is where one edge
/// ends alone, which is no corner, and the overall once ran from the knuckle, 123 mm short.
#[test]
fn the_setting_plan_measures_from_the_heads_crown() {
    let mut s = vessel("b");
    let measured = run(&mut s, "inspect.measure", json!({}));
    let ends = |end: &str| measured["bodies"].as_array().unwrap().iter().map(|b| b["bbox"][end][0].as_f64().unwrap()).collect::<Vec<_>>();
    let front = ends("min").into_iter().fold(f64::INFINITY, f64::min);
    let back = ends("max").into_iter().fold(f64::NEG_INFINITY, f64::max);
    let g = run(&mut s, "vessel.ga.generate", json!({"sheets": ["setting"]}));
    run(&mut s, "drawing.open", json!({"drawing": g["drawing"]}));
    let t = texts_on(&mut s, g["sheets"]["setting"].as_str().unwrap());
    let overall = format!("{:.0}", back - front);
    assert_eq!(overall, "8883", "the head's depth, 5000 TL to TL, and N4 3400 from the other crown");
    assert!(t.contains(&overall), "{t:?}");
    // S1's web is at 1000 from the tangent line; its bolts are midway from the web's side (6) to
    // the base plate's edge (100).
    let first = format!("{:.0}", 1053.0 - front);
    assert!(t.contains(&first) && t.contains("3000"), "from the front end to the first saddle ({first}), and on to the second: {t:?}");
}

/// The analytic exchanger sheets fit their paper for the reference sizes (no drawing needed).
#[test]
fn exchanger_sheets_fit_a1_from_small_to_large_shells() {
    register();
    for d in ["BEM 300-1500", "AES 600-4000", "BEU 500-3000", "AEL 1300-6000", "AFS 500-3000", "AKT 400/700-3000"] {
        let mut s = Session::default();
        run(&mut s, "hx.new", json!({ "designation": d }));
        let doc = triya_vessel::commands::stored_doc(&s).unwrap();
        let m = triya_drawing::vessel_views::VesselModel::embedded(&doc).unwrap();
        let x = triya_ga::hx_sheets::of(&m).unwrap().unwrap();
        for role in ["tubesheet", "baffles", "bundle"] {
            let sheet = triya_ga::sheets::exchanger_layout(&m, role, &x).unwrap_or_else(|| panic!("{d} {role} does not fit"));
            let (lo, hi) = triya_ga::layout::reach(&sheet).unwrap();
            assert!(lo.x >= 20.0 && lo.y >= 10.0 && hi.x <= 831.0 && hi.y <= 584.0, "{d} {role}: {lo:?} {hi:?}");
            eprintln!("{d} {role}: scale 1:{}", 1.0 / sheet.views[0].scale);
        }
        let ts = triya_ga::hx_sheets::tema_table(&x);
        assert!(
            ts.rows.iter().any(|r| r[1] == x.b.layout.counts.tubes.to_string() || r[1].starts_with(&format!("{} U-TUBES", x.b.layout.counts.tubes)))
        );
    }
}
