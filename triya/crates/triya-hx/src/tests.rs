// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Engine tests of the exchanger: hostile input, every designation composes (or is refused
//! with a reason), and the Plan-2 E1 exit check: one reference exchanger per rear head,
//! regenerated, every body within 0.1 % of its closed form.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use cad_geom::det::DetMath as _;
use std::collections::BTreeMap;
use std::f64::consts::PI;

use serde_json::{Value, json};
use solidcraft_engine::{EngineError, Session};
use triya_vessel::emit::Seg;
use triya_vessel::eval::{Detail, Station};

use crate::assembly::{Role, component_name, joint_name};

fn registered() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    crate::register().unwrap();
}

fn run(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd} {p}: {e}"))
}

/// Every `hx.*` command, every key, every hostile value, on a design with nothing, a vessel,
/// an exchanger and an exchanger whose block someone broke: no panic.
#[test]
fn hx_commands_never_panic_on_hostile_params() {
    registered();
    let known: Vec<&str> = solidcraft_engine::command_specs().iter().map(|c| c.id).filter(|id| id.starts_with("hx.")).collect();
    let ours: Vec<&str> = crate::COMMANDS.iter().map(|c| c.id).collect();
    assert_eq!(known, ours, "an hx command outside COMMANDS would escape this test");
    let keys = [
        "designation",
        "size",
        "shell_id_mm",
        "tube_length_mm",
        "fields",
        "id",
        "title",
        "replace",
        "defaults",
        "distance_mm",
        "steps",
        "holes",
        "od_mm",
        "pitch_mm",
        "passes",
        "kind",
        "cut_pct",
        "spacing_mm",
        "edits",
        "clear_edits",
        "tie_rods",
        "impingement",
        "drill_plates",
        "level",
        "regenerate",
    ];
    let hostile = [
        Value::Null,
        json!(true),
        json!(-1),
        json!(0),
        json!(1e308),
        json!(-1e308),
        json!(""),
        json!("nope"),
        json!("AES"),
        json!("AES 600-6000"),
        json!("AKT 600/1000-6000"),
        json!("AKT 1000/600-6000"),
        json!("ZZZ 1-1"),
        json!("AES 1e308-1e308"),
        json!("AES -600--6000"),
        json!("AES 600/-6000"),
        json!("BEU 100-100"),
        json!("x".repeat(70 * 1024)),
        json!([]),
        json!({}),
        json!({"tubes": {"passes": 3, "od_mm": -1, "pitch_mm": 1e308, "layout_deg": 7}}),
        json!({"tubes": {"passes": 4_000_000_000u64}}),
        json!({"stacked": {"units": 4_000_000_000u64, "spacing_mm": -1}}),
        json!({"stacked": {"units": 3}}),
        json!({"expansion_joint": {"kind": "bellows", "convolutions": 1_000_000, "height_mm": 1e9}}),
        json!({"double_tubesheet": {"gap_mm": -5}}),
        json!({"otl_mm": 1e9, "tubesheet_thk_mm": 0, "channel_length_mm": -1, "weir_height_mm": 1e12}),
        json!({"designation": "AES", "components": "yes"}),
        json!({"shell_id_mm": null}),
        json!({"level": "full", "regenerate": false}),
        json!([{"hole": "R1-1", "as": "plug"}, {"at": [1e308, -1e308], "as": "tie_rod"}, {"hole": "R0-0"}]),
        json!([{"at": [0, 0], "as": "nope"}]),
        json!({"kind": "plate", "depth_mm": 1e308, "thickness_mm": -1, "nozzles": ["N1", 5]}),
        json!({"count": 4_000_000_000u64, "diameter_mm": 0}),
        json!({"bundle": {"edits": [{"at": [0, 0], "as": "plug"}]}, "baffles": {"spacing_mm": 1e-9}, "lod": "full", "tubes": {"wall_mm": 1e9}}),
    ];
    let states: Vec<Box<dyn Fn(&mut Session)>> = vec![
        Box::new(|_: &mut Session| {}),
        Box::new(|s: &mut Session| {
            let _ = s.execute("vessel.new", &json!({}));
        }),
        Box::new(|s: &mut Session| {
            let _ = s.execute("hx.new", &json!({"designation": "AES 600-6000"}));
        }),
        Box::new(|s: &mut Session| {
            let _ = s.execute("hx.new", &json!({"designation": "AKT 600/1000-6000", "fields": {"stacked": {"units": 2}}}));
        }),
        Box::new(|s: &mut Session| {
            let _ = s.execute("hx.new", &json!({"designation": "AES 600-6000"}));
            let mut doc = triya_vessel::commands::stored_doc(s).unwrap().to_value().unwrap();
            doc["exchanger"] = json!({"designation": "QQQ", "shell_id_mm": -5, "tube_length_mm": "x"});
            let _ = s.execute("vessel.set", &json!({"doc": doc}));
        }),
    ];
    let mut internal = Vec::new();
    for spec in crate::COMMANDS {
        for v in &hostile {
            for k in keys {
                for (label, p) in [
                    ("keyed", json!({ k: v.clone() })),
                    ("whole", v.clone()),
                    ("with designation", json!({"designation": "AES 600-6000", k: v.clone()})),
                ] {
                    for (state, prepare) in states.iter().enumerate() {
                        let mut s = Session::default();
                        prepare(&mut s);
                        if let Err(EngineError::Internal(id, msg)) = s.execute(spec.id, &p) {
                            internal.push(format!("{id} {label} state {state} {p}: {msg}"));
                        }
                    }
                }
            }
        }
    }
    assert!(internal.is_empty(), "commands panicked:\n{}", internal.join("\n"));
}

/// Every front × shell × rear: `hx.new` composes it, or refuses it with a reason; what it
/// composes resolves in the vessel engine, the exchanger's own parts included.
#[test]
fn every_designation_composes_or_is_refused() {
    registered();
    let mut built = Vec::new();
    let mut refused = Vec::new();
    for f in ['A', 'B', 'C', 'N', 'D'] {
        for sh in ['E', 'F', 'G', 'H', 'J', 'K', 'X'] {
            for r in ['L', 'M', 'N', 'P', 'S', 'T', 'U', 'W'] {
                let size = if sh == 'K' { "600/1000-6000" } else { "600-6000" };
                let text = format!("{f}{sh}{r} {size}");
                let mut s = Session::default();
                match s.execute("hx.new", &json!({"designation": text, "fields": {"tubes": {"passes": 2}}})) {
                    Ok(reply) => {
                        assert!(reply["exchanger"]["note"].as_str().unwrap().contains("not a code check"));
                        let i = s.execute("vessel.inspect", &json!({})).unwrap_or_else(|e| panic!("{text}: vessel.inspect: {e}"));
                        assert!(i["plan_error"].is_null(), "{text}: {}", i["plan_error"]);
                        assert!(i["details_error"].is_null(), "{text}: {}", i["details_error"]);
                        let ids: Vec<&str> = i["details"].as_array().unwrap().iter().filter_map(|g| g["id"].as_str()).collect();
                        assert!(ids.contains(&"TB"), "{text}: no bundle in {ids:?}");
                        built.push(text);
                    }
                    Err(EngineError::BadParams { msg: why, .. } | EngineError::Other(why)) => refused.push(format!("{text}: {why}")),
                    Err(e) => panic!("{text}: {e}"),
                }
            }
        }
    }
    for want in ["AES", "AEL", "BEM", "AEN", "AEP", "AET", "BEU", "AEW", "AKT", "BKU", "AJS", "CFU", "NEN", "DEU", "AXS", "AGS", "AHT"] {
        assert!(built.iter().any(|b| b.starts_with(want)), "{want} must build; refused: {refused:#?}");
    }
    // A kettle's bundle is pulled (T, U); a C front's channel goes with a pulled bundle.
    for no in ["AKL", "AKS", "CEL"] {
        assert!(refused.iter().any(|r| r.starts_with(no)), "{no} must be refused");
    }
    assert!(built.len() > 150, "{} built, refused: {refused:#?}", built.len());
}

/// One profile segment as points from its start to its end (arcs and quarter ellipses finely).
fn points(seg: &Seg) -> Vec<[f64; 2]> {
    const N: usize = 4096;
    match *seg {
        Seg::Line(a, b) => vec![a, b],
        Seg::Arc { c, a, b } => {
            let t0 = (a[1] - c[1]).det_atan2(a[0] - c[0]);
            let mut d = (b[1] - c[1]).det_atan2(b[0] - c[0]) - t0;
            while d > PI {
                d -= 2.0 * PI;
            }
            while d <= -PI {
                d += 2.0 * PI;
            }
            let r = (a[0] - c[0]).det_hypot(a[1] - c[1]);
            (0..=N).map(|i| t0 + d * i as f64 / N as f64).map(|t| [c[0] + r * t.det_cos(), c[1] + r * t.det_sin()]).collect()
        }
        Seg::QuarterEllipse { a, b, apex } => {
            let w = std::f64::consts::FRAC_1_SQRT_2;
            (0..=N)
                .map(|i| {
                    let t = i as f64 / N as f64;
                    let (b0, b1, b2) = ((1.0 - t).det_powi(2), 2.0 * t * (1.0 - t) * w, t * t);
                    let d = b0 + b1 + b2;
                    [(a[0] * b0 + apex[0] * b1 + b[0] * b2) / d, (a[1] * b0 + apex[1] * b1 + b[1] * b2) / d]
                })
                .collect()
        }
    }
}

/// Pappus: the volume a closed profile (segments in any direction, end to end) sweeps about the
/// axis. The segments are chained by their ends, each turned round where it runs backwards.
fn revolved(segs: &[Seg]) -> f64 {
    let close = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).det_hypot(p[1] - q[1]) < 1e-6;
    let mut loop_pts: Vec<[f64; 2]> = Vec::new();
    for seg in segs {
        let mut p = points(seg);
        if let Some(&end) = loop_pts.last()
            && !close(p[0], end)
        {
            p.reverse();
            assert!(close(p[0], end), "the profile is not closed end to end: {segs:?}");
        }
        loop_pts.extend(p);
    }
    let (mut a, mut m) = (0.0, 0.0);
    for i in 0..loop_pts.len() {
        let (u, v) = (loop_pts[i], loop_pts[(i + 1) % loop_pts.len()]);
        let cr = u[0] * v[1] - v[0] * u[1];
        a += cr;
        m += (u[0] + v[0]) * cr;
    }
    2.0 * PI * (m / 6.0).abs() * if a == 0.0 { 0.0 } else { 1.0 }
}

/// The closed-form volume of a revolved station: Pappus on its profile, less its bolt holes.
fn station_volume(st: &Station) -> f64 {
    let mut v = revolved(&triya_vessel::emit::profile(st).unwrap());
    if let Detail::Flange(g) = st.detail {
        v -= f64::from(g.bolt_count) * PI * g.bolt_hole * g.bolt_hole / 4.0 * g.thickness;
    }
    if let Some(d) = st.drilling {
        v -= f64::from(d.bolt_count) * PI * d.bolt_hole * d.bolt_hole / 4.0 * st.thickness;
    }
    v
}

/// Regenerate the design in `s` and compare every body with its closed form (each part, a
/// pattern's copies, each station), except the bodies `cut` names (the holes the post hook cuts
/// change them after their build: the caller checks those). Returns the document, the measured
/// bodies, the closed forms and the time.
fn regenerate_and_measure(
    s: &mut Session,
    designation: &str,
    cut: &dyn Fn(&str) -> bool,
) -> (triya_vessel::model::VesselDoc, BTreeMap<String, f64>, BTreeMap<String, f64>, f64) {
    let started = std::time::Instant::now();
    let reply = run(s, "vessel.regenerate", json!({}));
    let secs = started.elapsed().as_secs_f64();
    let warnings: Vec<&str> = reply["warnings"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let bad: Vec<&&str> = warnings
        .iter()
        .filter(|w| {
            w.contains("measures")
                || w.contains("not built")
                || w.contains("failed")
                || w.contains("after the build")
                || w.contains("without its holes")
        })
        .collect();
    assert!(bad.is_empty(), "{designation}: {bad:#?}");
    let doc = triya_vessel::commands::stored_doc(s).unwrap();
    let r = triya_vessel::eval::resolve(&doc).unwrap();
    let mut expected: BTreeMap<String, f64> = BTreeMap::new();
    for st in r.stations.iter().filter(|st| st.eccentric.is_none() && st.axis_offset == [0.0; 3]) {
        expected.insert(format!("Vessel {}", st.id), station_volume(st));
    }
    for g in reply["supports"].as_array().unwrap() {
        assert_eq!(g["built"], json!("built"), "{designation}: {g}");
    }
    // Each part's closed form, a pattern's copies (`<name> 1` …) each the same.
    let inspect = run(s, "vessel.inspect", json!({}));
    for g in inspect["supports"].as_array().unwrap().iter().chain(inspect["details"].as_array().unwrap()) {
        for p in g["parts"].as_array().unwrap() {
            let name = p["name"].as_str().unwrap();
            let v = p["volume_mm3"].as_f64().unwrap();
            expected.insert(name.to_string(), v);
            for i in 1..p["copies"].as_u64().unwrap_or(1) {
                expected.insert(format!("{name} {i}"), v);
            }
        }
    }
    let m = run(s, "inspect.measure", json!({}));
    let measured: BTreeMap<String, f64> =
        m["bodies"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap().to_string(), b["volume_mm3"].as_f64().unwrap())).collect();
    let mut off = Vec::new();
    let (mut te, mut tm) = (0.0, 0.0);
    for (name, e) in expected.iter().filter(|(n, _)| !cut(n)) {
        match measured.get(name) {
            Some(v) => {
                te += e;
                tm += v;
                if (v - e).abs() > 1e-3 * e + 1.0 {
                    off.push(format!("{name}: measured {v:.0}, closed form {e:.0} ({:+.3} %)", 100.0 * (v - e) / e));
                }
            }
            None => off.push(format!("{name}: not built")),
        }
    }
    for name in measured.keys().filter(|n| n.starts_with("Vessel ") && !expected.contains_key(*n)) {
        off.push(format!("{name}: no closed form"));
    }
    assert!(off.is_empty(), "{designation}: {off:#?}");
    assert!((tm - te).abs() <= 1e-3 * te, "{designation}: total {tm:.0} vs {te:.0}");
    eprintln!("{designation}: {} bodies, {:.0} cm³, regenerated in {secs:.1} s", expected.len(), te / 1e3);
    (doc, measured, expected, secs)
}

/// The bundle's slider is made hidden, its mark standing alone off the shell's end; the same when
/// the web app's worker built the exchanger.
#[test]
fn the_bundles_slider_is_made_hidden() {
    use triya_vessel::ahead;
    const REGENERATE: &str = "vessel.regenerate";
    registered();
    solidcraft_engine::io::set_evaluation_source("triya-hx tests");
    let mut page = Session::default();
    run(&mut page, "hx.new", json!({"designation": "AES 300-1500", "defaults": false}));
    let mut here = page.scratch();
    run(&mut here, REGENERATE, json!({}));
    let request = ahead::request(&page, REGENERATE, &json!({}), false).unwrap();
    let reply = ahead::Worker::default().answer(&request).unwrap();
    ahead::read(&reply).unwrap().offer(&mut page, REGENERATE, &json!({}));
    run(&mut page, REGENERATE, json!({}));
    assert!(ahead::withdraw(&mut page), "the worker's result was taken");
    for s in [&here, &page] {
        let j = s.doc.assembly.joints.iter().find(|j| j.name == joint_name("E-101")).unwrap();
        assert!(!s.joint_visible(j.id));
    }
}

/// The exit check for one designation (no nozzles or saddles: their volumes are the vessel
/// engine's own tests).
fn exit_check(designation: &str) {
    registered();
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": format!("{designation} 500-3000"), "defaults": false}));
    let (doc, measured, _, _) = regenerate_and_measure(&mut s, designation, &|_| false);
    // E1.5: the components and, when the bundle comes out, its slider.
    for role in Role::ALL {
        assert!(s.doc.find_component(&component_name(&doc.id, role)).is_some(), "{designation}: no {role:?} component");
    }
    let removable = crate::assembly::removable(&crate::model::HxSpec::of(&doc).unwrap().map(|(d, sp)| sp.resolve(d).unwrap()).unwrap());
    let joints = s.doc.assembly.joints.iter().filter(|j| j.name == joint_name(&doc.id)).count();
    assert_eq!(joints, usize::from(removable), "{designation}: the bundle's slider");
    if removable {
        let p = run(&mut s, "hx.pull", json!({"steps": 2}));
        assert_eq!(p["on_joint"], json!(true), "{designation}: {p}");
        assert_eq!(p["clear"], json!(true), "{designation}: {p:#}");
        let last = p["steps"].as_array().unwrap().last().unwrap();
        let (want, got) = (last["pull_mm"].as_f64().unwrap(), last["moved_mm"].as_f64().unwrap());
        assert!((want - got).abs() < 0.5, "{designation}: the bundle moved {got} mm, {want} asked");
        // A regeneration after it keeps the components and the one slider.
        run(&mut s, "vessel.regenerate", json!({}));
        let again = s.doc.assembly.joints.iter().filter(|j| j.name == joint_name(&doc.id)).count();
        assert_eq!(again, 1, "{designation}: one slider after a second regeneration");
        let m = run(&mut s, "inspect.measure", json!({}));
        assert_eq!(m["bodies"].as_array().unwrap().len(), measured.len(), "{designation}: the same bodies after a second regeneration");
    }
}

macro_rules! exit_tests {
    ($($name:ident: $d:literal,)*) => {$(
        #[test]
        #[ignore = "Plan-2 E1 exit check: its own job runs it (Triya CI, `Phase E1 exit`)"]
        fn $name() {
            exit_check($d);
        }
    )*};
}

exit_tests! {
    exit_ael: "AEL",
    exit_bem: "BEM",
    exit_aen: "AEN",
    exit_aep: "AEP",
    exit_aes: "AES",
    exit_aet: "AET",
    exit_beu: "BEU",
    exit_aew: "AEW",
}

/// The rest of E1.2–E1.4 built whole: nozzles and saddles (joined), a kettle with its weir, both
/// kinds of expansion joint, a double tubesheet, the other shells, stacked units. Every part
/// built, none off its closed form by more than the vessel engine's own tolerance.
#[test]
#[ignore = "Plan-2 E1 exit check: its own job runs it (Triya CI, `Phase E1 exit`)"]
fn exit_variants() {
    registered();
    let cases = [
        ("AES 500-3000", json!({})),
        ("AKT 400/700-3000", json!({})),
        ("AKU 400/700-3000", json!({"weir_height_mm": 500})),
        ("BEM 500-3000", json!({"expansion_joint": {"kind": "flanged_flued"}})),
        ("AEL 500-3000", json!({"expansion_joint": {"kind": "bellows", "convolutions": 3}, "double_tubesheet": {"gap_mm": 40}})),
        ("AFS 500-3000", json!({})),
        ("BGU 500-3000", json!({})),
        ("AHT 500-3000", json!({"tubes": {"passes": 4}})),
        ("AJW 500-3000", json!({})),
        ("AXS 500-3000", json!({})),
        ("CFU 500-3000", json!({})),
        ("NEN 500-3000", json!({"tubes": {"passes": 1}})),
        ("DEU 500-3000", json!({})),
        ("BEU 500-3000", json!({"tubes": {"passes": 4}, "stacked": {"units": 2}})),
    ];
    let mut failed = Vec::new();
    for (d, fields) in cases {
        let mut s = Session::default();
        run(&mut s, "hx.new", json!({"designation": d, "fields": fields}));
        let started = std::time::Instant::now();
        let reply = run(&mut s, "vessel.regenerate", json!({}));
        let secs = started.elapsed().as_secs_f64();
        for w in reply["warnings"].as_array().unwrap().iter().filter_map(Value::as_str) {
            if w.contains("measures")
                || w.contains("not built")
                || w.contains("failed")
                || w.contains("after the build")
                || w.contains("without its holes")
            {
                failed.push(format!("{d}: {w}"));
            }
        }
        for g in reply["supports"].as_array().unwrap() {
            if g["built"] != json!("built") {
                failed.push(format!("{d}: {g}"));
            }
        }
        for n in reply["nozzles"].as_array().unwrap() {
            if n["built"] != json!("joined") {
                failed.push(format!("{d}: nozzle {n}"));
            }
        }
        let bodies = s.model.state().bodies.len();
        eprintln!("{d} {fields}: {bodies} bodies, regenerated in {secs:.1} s");
        if d.starts_with("BEU") {
            let tops = s.model.state().bodies.iter().filter(|b| b.name.starts_with("Vessel FCH")).count();
            assert_eq!(tops, 2, "two units of the channel");
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Not a check: writes each reference exchanger's display meshes as OBJ files into
/// `$TRIYA_HX_DUMP` (for pictures of what E1 builds).
#[test]
#[ignore = "writes files for pictures; run by hand"]
fn dump_meshes() {
    let Ok(dir) = std::env::var("TRIYA_HX_DUMP") else { return };
    registered();
    for (d, fields) in [
        ("AES 600-4000", json!({})),
        ("BEU 500-3000", json!({"tubes": {"passes": 4}})),
        ("AKT 400/700-3000", json!({})),
        ("AEL 500-3000", json!({"expansion_joint": {"kind": "flanged_flued"}})),
        ("AEP 500-3000", json!({})),
        ("AEW 500-3000", json!({})),
        ("AET 500-3000", json!({})),
        ("BEM 500-3000", json!({"stacked": {"units": 2}})),
    ] {
        let mut s = Session::default();
        run(&mut s, "hx.new", json!({"designation": d, "fields": fields}));
        run(&mut s, "vessel.regenerate", json!({}));
        let mut out = String::new();
        let mut base = 1u32;
        for b in &s.model.state().bodies {
            let m = b.mesh();
            out.push_str(&format!("o {}\n", b.name));
            for p in &m.positions {
                out.push_str(&format!("v {} {} {}\n", p.x, p.y, p.z));
            }
            for t in &m.triangles {
                out.push_str(&format!("f {} {} {}\n", t[0] + base, t[1] + base, t[2] + base));
            }
            base += m.positions.len() as u32;
        }
        std::fs::write(format!("{dir}/{}.obj", d.replace([' ', '/'], "_")), out).unwrap();
    }
}

// ---- Plan-2 E2: tube bundles ------------------------------------------------------------------

/// A one-pass layout counted by brute force: every lattice point of the four centrings (rows on
/// or between the axis, holes on or between the vertical) whose tube fits the OTL; the best of
/// the four. Independent of `triya_shapes::tubesheet` (no bands, no lanes, no sorting).
fn brute_count(otl: f64, od: f64, pitch: f64, angle_deg: f64) -> usize {
    let (w, h, stagger) = match angle_deg as u32 {
        30 => (pitch, pitch * 3f64.sqrt() / 2.0, true),
        60 => (pitch * 3f64.sqrt(), pitch / 2.0, true),
        45 => (pitch * 2f64.sqrt(), pitch / 2f64.sqrt(), true),
        _ => (pitch, pitch, false),
    };
    let r = (otl - od) / 2.0 + 1e-9;
    let n = (r / h.min(w)) as i64 + 3;
    let mut best = 0;
    for v0 in [0.0, h / 2.0] {
        for u0 in [0.0, w / 2.0] {
            let mut c = 0;
            for j in -n..=n {
                let shift = if stagger && j.rem_euclid(2) == 1 { w / 2.0 } else { 0.0 };
                for i in -n..=n {
                    let (u, v) = (i as f64 * w + u0 + shift, j as f64 * h + v0);
                    if u.det_hypot(v) <= r {
                        c += 1;
                    }
                }
            }
            best = best.max(c);
        }
    }
    best
}

fn hx_session(designation: &str) -> Session {
    registered();
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": designation, "defaults": false}));
    s
}

/// E2.1 exit: the tube counts of the reference exchangers. One-pass layouts match the brute
/// count; with lanes, every hole stays inside the OTL and out of every lane, the passes are
/// balanced, the counts add up, and the tie rods are the rule's.
#[test]
fn bundle_layouts_match_the_hand_counts() {
    for (d, angle) in [("BEM 300-1500", 30.0), ("BEM 600-3000", 90.0), ("AEL 800-4000", 45.0), ("AEL 1000-6000", 60.0)] {
        let mut s = hx_session(d);
        run(&mut s, "hx.tube.set", json!({"passes": 1, "layout_deg": angle}));
        let l = run(&mut s, "hx.layout", json!({}));
        let (otl, od, pitch) = (l["otl_mm"].as_f64().unwrap(), l["tube_od_mm"].as_f64().unwrap(), l["pitch_mm"].as_f64().unwrap());
        let c = &l["counts"];
        let all = c["tube_holes"].as_u64().unwrap() + c["tie_rods"].as_u64().unwrap();
        assert_eq!(all as usize, brute_count(otl, od, pitch, angle), "{d} {angle}°: {c}");
        assert_eq!(l["holes"].as_array().unwrap().len() as u64, all, "{d}");
        let (n, _) = crate::rules::tie_rods(l["shell_id_mm"].as_f64().unwrap(), od);
        assert_eq!(c["tie_rods"].as_u64().unwrap(), u64::from(n), "{d}: tie rods");
        eprintln!("{d} {angle}° 1 pass: {all} holes, {} tubes", c["tubes"]);
    }
    for (d, passes) in [("AES 600-6000", 2), ("AES 600-6000", 4), ("AES 800-6000", 6), ("BEU 600-6000", 2), ("BEU 600-6000", 4), ("AEW 500-3000", 2)]
    {
        let mut s = hx_session(d);
        run(&mut s, "hx.tube.set", json!({"passes": passes}));
        let l = run(&mut s, "hx.layout", json!({}));
        let (otl, od) = (l["otl_mm"].as_f64().unwrap(), l["tube_od_mm"].as_f64().unwrap());
        let c = &l["counts"];
        let per: Vec<u64> = c["per_pass"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
        assert_eq!(per.len(), passes as usize, "{d} {passes}: {c}");
        assert_eq!(per.iter().sum::<u64>(), c["tube_holes"].as_u64().unwrap(), "{d} {passes}");
        // Balanced to within a row: a pass lane moves a whole row of tubes from one pass to the next.
        let mut rows: BTreeMap<i64, u64> = BTreeMap::new();
        for h in l["holes"].as_array().unwrap() {
            *rows.entry((h["v"].as_f64().unwrap() * 1e3).round() as i64).or_default() += 1;
        }
        let row = rows.values().copied().max().unwrap();
        let (lo, hi) = (per.iter().min().copied().unwrap(), per.iter().max().copied().unwrap());
        assert!(lo > 0 && hi - lo <= row, "{d} {passes} passes unbalanced: {per:?} (a row holds {row}) {}", l["lanes"]);
        let u_bundle = l["u_bundle"].as_bool().unwrap();
        if u_bundle {
            assert_eq!(c["tube_holes"].as_u64().unwrap(), 2 * c["tubes"].as_u64().unwrap(), "{d}: two holes a U-tube");
        }
        let lanes = l["lanes"].as_array().unwrap();
        for h in l["holes"].as_array().unwrap() {
            let (u, v) = (h["u"].as_f64().unwrap(), h["v"].as_f64().unwrap());
            assert!(u.det_hypot(v) <= (otl - od) / 2.0 + 1e-6, "{d}: {h} outside the OTL");
            for lane in lanes {
                let (at, w) = (lane["at_mm"].as_f64().unwrap(), lane["width_mm"].as_f64().unwrap());
                let x = if lane["kind"] == json!("vertical") { u } else { v };
                assert!((x - at).abs() >= w / 2.0 - 1e-6, "{d} {passes}: {h} in the lane {lane}");
            }
        }
        eprintln!("{d} {passes} passes: {per:?}, {} tubes", c["tubes"]);
    }
}

/// E2.3's commands: plug, remove, tie rod and dummy a hole; a U-bundle's mirror follows; clearing
/// the edits brings the rule's layout back; tube, baffle and level changes show in the layout.
#[test]
fn bundle_edits_and_settings() {
    let mut s = hx_session("AES 600-6000");
    let before = run(&mut s, "hx.layout", json!({}));
    let tubes = before["counts"]["tubes"].as_u64().unwrap();
    let ids: Vec<String> =
        before["holes"].as_array().unwrap().iter().filter(|h| h["kind"] == json!("tube")).map(|h| h["id"].as_str().unwrap().to_string()).collect();
    run(
        &mut s,
        "hx.bundle.set",
        json!({"edits": [{"hole": ids[0], "as": "plug"}, {"hole": ids[1], "as": "removed"}, {"hole": ids[2], "as": "dummy"}]}),
    );
    let l = run(&mut s, "hx.layout", json!({}));
    let c = &l["counts"];
    assert_eq!((c["plugged"].as_u64(), c["removed"].as_u64(), c["dummies"].as_u64()), (Some(1), Some(1), Some(1)), "{c}");
    assert_eq!(c["tubes"].as_u64().unwrap(), tubes - 3);
    assert!(l["holes"].as_array().unwrap().iter().any(|h| h["id"] == json!(ids[0]) && h["edited"] == json!(true)));
    // Back to the rule's kind drops the edit.
    run(&mut s, "hx.bundle.set", json!({"edits": [{"hole": ids[0], "as": "tube"}]}));
    assert_eq!(run(&mut s, "hx.layout", json!({}))["counts"]["plugged"], json!(0));
    run(&mut s, "hx.bundle.set", json!({"clear_edits": true}));
    assert_eq!(run(&mut s, "hx.layout", json!({}))["counts"]["tubes"].as_u64(), Some(tubes));
    // A hole that does not exist is refused with its id.
    let e = s.execute("hx.bundle.set", &json!({"edits": [{"hole": "R999-1", "as": "plug"}]})).unwrap_err().to_string();
    assert!(e.contains("R999-1"), "{e}");
    // Tubes and baffles.
    run(&mut s, "hx.tube.set", json!({"od_mm": 25.4, "pitch_mm": 31.75, "layout_deg": 90}));
    let l = run(&mut s, "hx.layout", json!({}));
    assert_eq!((l["tube_od_mm"].as_f64(), l["layout_deg"].as_f64()), (Some(25.4), Some(90.0)));
    assert!(l["counts"]["tubes"].as_u64().unwrap() < tubes);
    let n0 = l["baffles"]["plates"].as_array().unwrap().len();
    run(&mut s, "hx.baffles.set", json!({"spacing_mm": 600, "kind": "double_segmental"}));
    let l = run(&mut s, "hx.layout", json!({}));
    let plates = l["baffles"]["plates"].as_array().unwrap();
    assert!(plates.len() < n0, "{n0} → {}", plates.len());
    assert!(plates.iter().all(|p| p["pieces"].as_u64().unwrap() >= 1));
    assert!(plates.iter().any(|p| p["pieces"].as_u64().unwrap() == 2), "a double-segmental wing pair");
    assert!(s.execute("hx.baffles.set", &json!({"cut_pct": 80})).is_err());
    // The level of detail, without regenerating.
    let started = std::time::Instant::now();
    run(&mut s, "hx.lod", json!({"level": "full", "regenerate": false}));
    assert!(started.elapsed().as_millis() < 500, "the level switch took {:?}", started.elapsed());
    assert_eq!(run(&mut s, "hx.layout", json!({"holes": false}))["lod"], json!("full"));
    // A U-bundle: a plugged U-tube plugs both its legs.
    let mut s = hx_session("BEU 600-6000");
    let l = run(&mut s, "hx.layout", json!({}));
    let tubes = l["counts"]["tubes"].as_u64().unwrap();
    let top = l["holes"].as_array().unwrap().iter().find(|h| h["kind"] == json!("tube") && h["v"].as_f64().unwrap() > 0.0).unwrap()["id"].clone();
    run(&mut s, "hx.bundle.set", json!({"edits": [{"hole": top, "as": "plug"}]}));
    let c = run(&mut s, "hx.layout", json!({}))["counts"].clone();
    assert_eq!((c["plugged"].as_u64(), c["tubes"].as_u64()), (Some(2), Some(tubes - 1)), "{c}");
}

/// E2.5: the vessel BOM weighs the bundle from its layout at every level, the same weight.
#[test]
fn bundle_bom_follows_the_layout() {
    let mut s = hx_session("AES 600-6000");
    let mut weights = Vec::new();
    for level in ["envelope", "outline", "full"] {
        run(&mut s, "hx.lod", json!({"level": level, "regenerate": false}));
        let bom = run(&mut s, "vessel.bom", json!({}));
        let items = bom["items"].as_array().unwrap();
        let tb: Vec<&Value> = items.iter().filter(|i| i["id"] == json!("TB")).collect();
        assert!(!tb.is_empty(), "{level}: no tube line in {bom:#}");
        assert!(tb.iter().all(|i| i["basis"] == json!("tube layout")), "{level}: {tb:?}");
        let l = run(&mut s, "hx.layout", json!({"holes": false}));
        assert_eq!(tb[0]["qty"].as_u64(), l["counts"]["tubes"].as_u64(), "{level}");
        assert!(items.iter().any(|i| i["id"] == json!("BF")), "{level}: no baffle line");
        assert!(items.iter().any(|i| i["id"] == json!("TR")), "{level}: no tie rod line");
        weights.push(l["bundle_weight_kg"].as_f64().unwrap());
    }
    assert!(weights[0] > 0.0 && weights.iter().all(|w| (w - weights[0]).abs() < 1e-6), "{weights:?}");
}

/// Regenerate at `level` and check every body: parts and stations by their closed forms; the
/// tubesheets less their holes; the plates against the BOM's net volume.
fn lod_check(designation: &str, level: &str, fields: Value) -> (usize, f64) {
    let mut s = hx_session(designation);
    if !fields.as_object().is_some_and(serde_json::Map::is_empty) {
        run(&mut s, "hx.set", json!({"fields": fields}));
    }
    run(&mut s, "hx.lod", json!({"level": level, "regenerate": false}));
    let full = level == "full";
    let drilled = run(&mut s, "hx.layout", json!({"holes": false}))["baffles"]["drilled"] == json!(true);
    let sheets = |n: &str| n == "Vessel TS1" || n == "Vessel TS2";
    let plate = |n: &str| n.starts_with("Vessel BF") || n.starts_with("Vessel HX-BF");
    // The stack's tubesheets are drilled as elements (checked below); every other part, each plate
    // and the inner and floating tubesheets with their holes, measures its own closed form.
    let cut = |n: &str| level != "envelope" && sheets(n);
    let (doc, measured, expected, secs) = regenerate_and_measure(&mut s, designation, &cut);
    if level == "envelope" {
        return (measured.len(), secs);
    }
    let l = run(&mut s, "hx.layout", json!({}));
    let r = triya_vessel::eval::resolve(&doc).unwrap();
    // Tubesheet holes: at full level every tube and plug hole, at outline the outer row's.
    let holes = l["holes"].as_array().unwrap();
    let in_ts = |h: &&Value| (h["kind"] == json!("tube") || h["kind"] == json!("plug")) && (full || h["outer"] == json!(true));
    let n_ts = holes.iter().filter(in_ts).count() as f64;
    let r_ts = (l["tube_od_mm"].as_f64().unwrap() + crate::rules::TS_HOLE_CLEARANCE) / 2.0;
    for st in r.stations.iter().filter(|st| sheets(&format!("Vessel {}", st.id))) {
        let name = format!("Vessel {}", st.id);
        let want = expected[&name] - n_ts * PI * r_ts * r_ts * (st.z_to - st.z_from);
        let got = measured[&name];
        assert!((got - want).abs() <= 1e-3 * want + 1.0, "{designation} {level}: {name} measured {got:.0}, {want:.0} with {n_ts} holes");
    }
    if full && drilled {
        let net: f64 = l["bom"].as_array().unwrap().iter().filter(|b| b["part"] == json!("BF")).map(|b| b["volume_mm3"].as_f64().unwrap()).sum();
        let got: f64 = measured.iter().filter(|(n, _)| plate(n)).map(|(_, v)| v).sum();
        assert!((got - net).abs() <= 1e-3 * net + 1.0, "{designation}: plates measure {got:.0}, the BOM's net {net:.0}");
    }
    if full {
        // The tubes: the BOM's volume (straight lengths and bends) is what was built.
        let bom_tubes: f64 =
            l["bom"].as_array().unwrap().iter().filter(|b| b["part"] == json!("TB")).map(|b| b["volume_mm3"].as_f64().unwrap()).sum();
        let built: f64 = measured.iter().filter(|(n, _)| n.starts_with("Vessel TB") || n.starts_with("Vessel HX-TB")).map(|(_, v)| v).sum();
        assert!((built - bom_tubes).abs() <= 1e-3 * bom_tubes, "{designation}: tubes measure {built:.0}, the BOM's {bom_tubes:.0}");
    }
    (measured.len(), secs)
}

/// E2.4: every level of detail builds and measures, tubesheet holes and plates included, on a
/// straight and a U bundle.
#[test]
fn bundle_levels_build_and_measure() {
    for d in ["BEM 300-1500", "BEU 300-1500"] {
        for level in ["envelope", "outline", "full"] {
            let (n, secs) = lod_check(d, level, json!({}));
            eprintln!("{d} {level}: {n} bodies in {secs:.1} s");
        }
    }
}

/// Every kind of plate and lattice drills right: rotated and staggered lattices (whose drills' boxes
/// overlap), double-segmental and support plates, a longitudinal baffle's split plates, edited holes;
/// and the tubesheets that are no stack elements: a double tubesheet's inner plates, a floating one.
/// Each plate, drilled or copied, measures its closed form ([`lod_check`]).
#[test]
fn every_plate_and_lattice_is_drilled() {
    for (d, fields) in [
        ("BEM 200-1000", json!({"tubes": {"layout_deg": 45, "passes": 2}, "baffles": {"kind": "double_segmental", "cut_pct": 30}})),
        ("BEM 200-1000", json!({"tubes": {"layout_deg": 60, "passes": 1}, "baffles": {"orientation": "vertical"}})),
        ("BFU 250-1000", json!({"tubes": {"layout_deg": 90, "passes": 2}})),
        (
            "BEM 200-1000",
            json!({"tubes": {"passes": 1}, "bundle": {"edits": [{"at": [0.0, 0.0], "as": "removed"}]}, "baffles": {"kind": "support_plates"}}),
        ),
        ("BEM 200-1000", json!({"double_tubesheet": {"gap_mm": 40}})),
        ("AES 300-1000", json!({})),
        ("AEW 300-1000", json!({})),
    ] {
        let (n, secs) = lod_check(d, "full", fields.clone());
        eprintln!("{d} {fields}: {n} bodies in {secs:.1} s");
    }
}

/// Fast by construction: holes are drawn, not cut; each distinct plate is made once and the plates
/// like it are copies; one tube, one tie rod and one spacer a length are modelled.
#[test]
fn a_bundle_models_each_distinct_part_once() {
    let mut s = hx_session("BEM 300-1500");
    run(&mut s, "hx.lod", json!({"level": "full", "regenerate": false}));
    let reply = run(&mut s, "vessel.regenerate", json!({}));
    let steps = reply["steps"].as_array().unwrap();
    let named = |cmd: &str, part: &str| {
        steps.iter().filter(|st| st["command"] == json!(cmd) && st["params"]["name"].as_str().is_some_and(|n| n.contains(part))).collect::<Vec<_>>()
    };
    let plates = s.model.state().bodies.iter().filter(|b| b.name.starts_with("Vessel BF ")).count();
    assert!(plates > 4, "{plates} plates");
    // Two alternating windows: two plates drawn with their holes, the rest copies.
    let drawn = named("solid.extrude", " BF ").iter().filter(|e| e["params"]["operation"] == json!("new")).count();
    assert_eq!((drawn, named("solid.move", " BF ").len()), (2, plates - 2));
    // Only the holes across a baffle's cut edge are cut, together; every other hole is drawn.
    let cut: Vec<&str> = steps
        .iter()
        .filter(|st| st["params"]["operation"] == json!("cut"))
        .filter_map(|st| st["params"]["name"].as_str())
        .filter(|n| n.contains(" BF ") || n.contains(" TS"))
        .collect();
    assert_eq!(cut.iter().filter(|n| n.contains(" BF ") && n.ends_with(" edge holes")).count(), 2, "{cut:?}");
    assert_eq!(cut.iter().filter(|n| n.ends_with(" bore")).count(), 2, "the two tubesheets' cores: {cut:?}");
    assert!(cut.len() <= 6, "a cut each and the flanges' bolt holes: {cut:?}");
    let made = |part: &str| named("solid.cylinder", part).len();
    assert_eq!((made(" TB tube"), made(" TB R"), made(" rod")), (2, 0, 1), "one tube and its bore, one tie rod");
    // Nothing made on the way stays behind.
    let left: Vec<String> = s
        .model
        .state()
        .bodies
        .iter()
        .map(|b| b.name.clone())
        .filter(|n| n.contains(" core") || n.contains("holes") || n.ends_with(" TB tube"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // The holes are part of their tubesheets and plates: a change elsewhere cuts none of them again.
    let saddle = json!({"id": "S9", "kind": "saddle", "host": "SH", "axial": {"ref": "host_from", "mm": 600}, "width_mm": 100, "height_mm": 400,
        "contact_angle_deg": 120, "web_thk_mm": 12, "rib_count": 2, "rib_thk_mm": 10, "base_plate": {"len_mm": 300, "wid_mm": 100, "thk_mm": 16}});
    run(&mut s, "vessel.set", json!({"attachment": saddle}));
    let again = run(&mut s, "vessel.regenerate", json!({}));
    assert!(again["rebuilt"].as_array().unwrap().contains(&json!("S9")), "the saddle is built: {}", again["rebuilt"]);
    let drilled: Vec<&Value> = again["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|st| st["params"]["name"].as_str().is_some_and(|n| n.contains(" core") || n.contains(" edge holes")))
        .collect();
    assert!(drilled.is_empty(), "{drilled:#?}");
}

/// Plan-2 E2 exit: a full bundle of 2,000 tubes or more builds and every body measures.
#[test]
#[ignore = "Plan-2 E2 exit check: its own job runs it (Triya CI, `Phase E2 exit`)"]
fn bundle_full_detail_2000_tubes() {
    let d = "AEL 1300-6000";
    let mut s = hx_session(d);
    run(&mut s, "hx.tube.set", json!({"passes": 2}));
    let l = run(&mut s, "hx.layout", json!({"holes": false}));
    let tubes = l["counts"]["tubes"].as_u64().unwrap();
    assert!(tubes >= 2000, "{d}: {tubes} tubes");
    let (n, secs) = lod_check(d, "full", json!({"tubes": {"passes": 2}}));
    eprintln!("{d} full: {tubes} tubes, {n} bodies, regenerated in {secs:.1} s");
}

/// A bundle of over 1,000 tubes goes into its component: each row of tubes is one body (moving
/// thousands of bodies into a component ran out of memory), the outline here.
#[test]
#[ignore = "Plan-2 E2 exit check, about 4 min: its own job runs it (Triya CI, `Phase E2 exit`)"]
fn a_bundle_of_over_1000_tubes_goes_into_its_component() {
    let mut s = hx_session("AEL 1300-6000");
    let tubes = run(&mut s, "hx.layout", json!({"holes": false}))["counts"]["tubes"].as_u64().unwrap();
    assert!(tubes > 1000, "{tubes} tubes");
    run(&mut s, "hx.lod", json!({"level": "outline", "regenerate": false}));
    let reply = run(&mut s, "vessel.regenerate", json!({}));
    let warnings: Vec<&str> = reply["warnings"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(!warnings.iter().any(|w| w.contains("after the build") || w.contains("without its holes") || w.contains("measures")), "{warnings:#?}");
    let bodies = s.model.state().bodies.iter().filter(|b| b.name.starts_with("Vessel TB")).count();
    assert!(bodies < 200, "{bodies} tube bodies for {tubes} tubes");
}

/// The bundle's slider keeps the bundle where it was built when the assembly solves (the app
/// solves joints at once; a flipped slider turned the bundle end for end there).
#[test]
fn the_bundle_stays_in_place_when_its_slider_solves() {
    let mut s = hx_session("AES 300-1500");
    run(&mut s, "vessel.regenerate", json!({}));
    let doc = triya_vessel::commands::stored_doc(&s).unwrap();
    let bbox = |s: &mut Session, b: &str| {
        let m = run(s, "inspect.measure", json!({"bodies": [b]}));
        let bb = &m["bodies"][0]["bbox"];
        (bb["min"][0].as_f64().unwrap(), bb["max"][0].as_f64().unwrap(), bb["min"][2].as_f64().unwrap(), bb["max"][2].as_f64().unwrap())
    };
    let before = (bbox(&mut s, "Vessel TS1"), bbox(&mut s, "Vessel BF B1"));
    run(&mut s, "joint.drive", json!({"joint": joint_name(&doc.id), "value": 0, "quiet": true}));
    let after = (bbox(&mut s, "Vessel TS1"), bbox(&mut s, "Vessel BF B1"));
    let near = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01 && (a.2 - b.2).abs() < 0.01 && (a.3 - b.3).abs() < 0.01
    };
    assert!(near(before.0, after.0) && near(before.1, after.1), "moved: {before:?} → {after:?}");
    run(&mut s, "joint.drive", json!({"joint": joint_name(&doc.id), "value": -100, "quiet": true}));
    let pulled = bbox(&mut s, "Vessel TS1");
    assert!((pulled.0 - (before.0).0 + 100.0).abs() < 0.01, "pulled 100 mm: {pulled:?} from {:?}", before.0);
}

/// A change after the first regeneration: a nozzle turned, then another level of detail. The
/// transfers into the components are made again and not left behind (they stayed in the history,
/// split the exchanger's folder and stopped every later regeneration).
#[test]
fn an_exchanger_changes_after_its_first_regeneration() {
    registered();
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": "AES 300-1500"}));
    let check = |s: &mut Session, what: &str| {
        let r = run(s, "vessel.regenerate", json!({"join_nozzles": false}));
        let warnings = r["warnings"].to_string();
        assert!(!warnings.contains("after the build") && !warnings.contains("history folder"), "{what}: {warnings}");
        let built: Vec<u64> = r["features"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
        assert_eq!(s.doc.features.len(), built.len(), "{what}: a feature of no regeneration in the history");
        assert_eq!(s.doc.timeline_groups.len(), 1, "{what}: one folder");
        assert_eq!(s.doc.timeline_groups[0].features.len(), built.len(), "{what}: every feature in the folder");
        assert!(s.doc.features.iter().all(|f| s.model.result(f.id).is_none_or(|x| x.error.is_none())), "{what}: a feature failed");
        let doc = triya_vessel::commands::stored_doc(s).unwrap();
        for role in Role::ALL {
            assert!(s.doc.find_component(&component_name(&doc.id, role)).is_some(), "{what}: {role:?}");
        }
        let root = s.model.state().bodies.iter().filter(|b| s.doc.model_body_component(b) == 0).map(|b| b.name.clone()).collect::<Vec<_>>();
        assert!(root.is_empty(), "{what}: outside the components: {root:?}");
        assert_eq!(s.doc.assembly.joints.iter().filter(|j| j.name == joint_name(&doc.id)).count(), 1, "{what}: one slider");
        built.len()
    };
    let first = check(&mut s, "first");
    run(&mut s, "vessel.move", json!({"ids": "N1", "by": {"angle_deg": 10}}));
    assert_eq!(check(&mut s, "nozzle turned"), first, "as many features as before");
    run(&mut s, "hx.lod", json!({"level": "outline", "regenerate": false}));
    assert!(check(&mut s, "outline") > first);
    // A new vessel in its place leaves nothing of it behind.
    run(&mut s, "hx.new", json!({"designation": "BEM 300-1500", "defaults": false, "replace": true}));
    assert!(s.doc.features.is_empty() && s.model.state().bodies.is_empty(), "{} features left", s.doc.features.len());
}

/// Plan-2 G.1: an exchanger's weight cases agree with the handbook column within 2 %, the bundle
/// has its own case, and the liquid splits into the tube side and the shell side, which add up to
/// the test water.
#[test]
fn exchanger_weights_and_sides() {
    for d in ["BEM 400-3000", "AES 500-3000"] {
        let mut s = hx_session(d);
        run(&mut s, "vessel.regenerate", json!({"join_nozzles": false}));
        // An exchanger's document may have no design data yet: add the whole object.
        let patch = json!([{"op": "add", "path": "/design_data", "value": {"contents": [
            {"name": "cooling water", "density_kg_m3": 1000, "side": "tube"},
            {"name": "oil", "density_kg_m3": 500, "side": "shell"},
        ]}}]);
        run(&mut s, "vessel.set", json!({"patch": patch}));
        let w = run(&mut s, "vessel.weights", json!({}));
        let case = |n: &str| w["cases"].as_array().unwrap().iter().find(|c| c["case"] == n).cloned().unwrap_or_else(|| panic!("{d}: no {n}: {w:#}"));
        for c in w["cases"].as_array().unwrap() {
            eprintln!("{d} {:<10} {:>9} kg handbook {:>9} cog {}", c["case"].as_str().unwrap(), c["weight_kg"], c["handbook_kg"], c["cog_mm"]);
            assert!(c["delta_pct"].as_f64().unwrap().abs() < 2.0, "{d}: {c}");
        }
        let (empty, bundle) = (case("empty")["weight_kg"].as_f64().unwrap(), case("bundle")["weight_kg"].as_f64().unwrap());
        assert!(bundle > 0.0 && bundle < empty, "{d}: {bundle} of {empty}");
        // The bundle's centre is inside the shell's length.
        let bx = case("bundle")["cog_mm"][0].as_f64().unwrap();
        let ex = case("empty")["cog_mm"][0].as_f64().unwrap();
        assert!(bx > 0.0 && (bx - ex).abs() < 3000.0, "{d}: bundle at {bx}, empty at {ex}");
        let contents = w["contents"].as_array().unwrap();
        let side = |n: &str| contents.iter().find(|c| c["side"] == n).unwrap_or_else(|| panic!("{d}: {w:#}"))["kg"].as_f64().unwrap();
        let (tube, shell) = (side("tube") / 1000.0, side("shell") / 500.0);
        let water = w["water_m3"].as_f64().unwrap();
        assert!(tube > 0.0 && shell > 0.0, "{d}: {w:#}");
        assert!(((tube + shell) / water - 1.0).abs() < 0.005, "{d}: tube {tube} + shell {shell} vs water {water}");
        // The tube side holds at least the tubes' bores.
        let l = run(&mut s, "hx.layout", json!({"holes": false}));
        let n = l["counts"]["tubes"].as_f64().unwrap();
        let bom = run(&mut s, "vessel.bom", json!({}));
        let tb = bom["items"].as_array().unwrap().iter().find(|i| i["id"] == "TB").unwrap().clone();
        assert!(tb["kind"] == "bundle", "{tb}");
        assert!(tube * 1e9 > n * 100.0, "{d}: {tube} m³ for {n} tubes");
    }
}

/// Where a regeneration's time goes: seconds by command and the slowest steps, for the exchangers in
/// `TRIYA_TIMING` (`designation[/passes[/level]]`, separated by commas).
#[test]
#[ignore = "a measurement, not a check: run it by hand with an optimised build"]
fn bundle_timing() {
    let wanted = std::env::var("TRIYA_TIMING").unwrap_or_else(|_| "BEM 300-1500".into());
    for case in wanted.split(',') {
        let mut parts = case.split('/');
        let d = parts.next().unwrap_or_default().trim();
        let mut s = hx_session(d);
        if let Some(p) = parts.next().and_then(|p| p.parse::<u32>().ok()) {
            run(&mut s, "hx.tube.set", json!({"passes": p}));
        }
        run(&mut s, "hx.lod", json!({"level": parts.next().unwrap_or("full"), "regenerate": false}));
        run(&mut s, "hx.bundle.set", json!({"drill_plates": true}));
        let l = run(&mut s, "hx.layout", json!({"holes": false}));
        let started = std::time::Instant::now();
        let reply = run(&mut s, "vessel.regenerate", json!({}));
        let total = started.elapsed().as_secs_f64();
        let mut by: BTreeMap<String, (u32, f64)> = BTreeMap::new();
        let mut slow = Vec::new();
        for st in reply["steps"].as_array().unwrap() {
            let ms = st["ms"].as_f64().unwrap();
            let e = by.entry(st["command"].as_str().unwrap().to_string()).or_default();
            *e = (e.0 + 1, e.1 + ms / 1e3);
            slow.push((ms, format!("{} {}", st["command"], st["params"]["name"])));
        }
        let stepped: f64 = by.values().map(|x| x.1).sum();
        eprintln!(
            "{case}: {} tubes, {} plates, {total:.1} s, {stepped:.1} s of it in steps",
            l["counts"]["tubes"],
            l["baffles"]["plates"].as_array().unwrap().len()
        );
        let mut rows: Vec<_> = by.into_iter().collect();
        rows.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        for (c, (n, secs)) in rows {
            eprintln!("  {c}: {n} in {secs:.2} s");
        }
        slow.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (ms, what) in slow.iter().take(12) {
            eprintln!("    {:.2} s {what}", ms / 1e3);
        }
        eprintln!("  warnings: {}", reply["warnings"]);
        // Again, nothing changed: what a change elsewhere on the exchanger costs the bundle.
        let started = std::time::Instant::now();
        let reply = run(&mut s, "vessel.regenerate", json!({}));
        eprintln!("  design {} KB", s.doc.to_json().len() / 1024);
        eprintln!("  again: {:.1} s, rebuilt {}", started.elapsed().as_secs_f64(), reply["rebuilt"]);
    }
}
