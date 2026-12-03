// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Engine tests of the exchanger: hostile input, every designation composes (or is refused
//! with a reason), and the Plan-2 E1 exit check: one reference exchanger per rear head,
//! regenerated, every body within 0.1 % of its closed form.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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
    let keys = ["designation", "size", "shell_id_mm", "tube_length_mm", "fields", "id", "title", "replace", "defaults", "distance_mm", "steps"];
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
            let t0 = (a[1] - c[1]).atan2(a[0] - c[0]);
            let mut d = (b[1] - c[1]).atan2(b[0] - c[0]) - t0;
            while d > PI {
                d -= 2.0 * PI;
            }
            while d <= -PI {
                d += 2.0 * PI;
            }
            let r = (a[0] - c[0]).hypot(a[1] - c[1]);
            (0..=N).map(|i| t0 + d * i as f64 / N as f64).map(|t| [c[0] + r * t.cos(), c[1] + r * t.sin()]).collect()
        }
        Seg::QuarterEllipse { a, b, apex } => {
            let w = std::f64::consts::FRAC_1_SQRT_2;
            (0..=N)
                .map(|i| {
                    let t = i as f64 / N as f64;
                    let (b0, b1, b2) = ((1.0 - t).powi(2), 2.0 * t * (1.0 - t) * w, t * t);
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
    let close = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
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

/// The exit check for one designation (no nozzles or saddles: their volumes are the vessel
/// engine's own tests).
fn exit_check(designation: &str) {
    registered();
    let mut s = Session::default();
    run(&mut s, "hx.new", json!({"designation": format!("{designation} 500-3000"), "defaults": false}));
    let started = std::time::Instant::now();
    let reply = run(&mut s, "vessel.regenerate", json!({}));
    let secs = started.elapsed().as_secs_f64();
    let warnings: Vec<&str> = reply["warnings"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let bad: Vec<&&str> = warnings
        .iter()
        .filter(|w| w.contains("measures") || w.contains("not built") || w.contains("failed") || w.contains("after the build"))
        .collect();
    assert!(bad.is_empty(), "{designation}: {bad:#?}");
    let doc = triya_vessel::commands::stored_doc(&s).unwrap();
    let r = triya_vessel::eval::resolve(&doc).unwrap();
    let mut expected: BTreeMap<String, f64> = BTreeMap::new();
    for st in r.stations.iter().filter(|st| st.eccentric.is_none() && st.axis_offset == [0.0; 3]) {
        expected.insert(format!("Vessel {}", st.id), station_volume(st));
    }
    for g in reply["supports"].as_array().unwrap() {
        assert_eq!(g["built"], json!("built"), "{designation}: {g}");
    }
    // Each part's closed form, a pattern's copies (`<name> 1` …) each the same.
    let inspect = run(&mut s, "vessel.inspect", json!({}));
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
    let m = run(&mut s, "inspect.measure", json!({}));
    let measured: BTreeMap<String, f64> =
        m["bodies"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap().to_string(), b["volume_mm3"].as_f64().unwrap())).collect();
    let mut off = Vec::new();
    let (mut te, mut tm) = (0.0, 0.0);
    for (name, e) in &expected {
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
            if w.contains("measures") || w.contains("not built") || w.contains("failed") || w.contains("after the build") {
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
