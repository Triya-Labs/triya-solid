// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Plan-2 B.6: the 0.1 → 1.0 migration and the editing commands fuzzed. Each case mutates a
//! reference vessel (a 0.1 document; a third of the cases are retagged 1.0 with random marks,
//! units and an exchanger block), reads it through the library migration, opens it both as a new
//! vessel and as a beta design's metadata (the legacy layout), and runs one to four editing
//! commands with ids from the document and random or hostile values: `vessel.place` (by spot and
//! by ray), `move`, `copy`, `pattern`, `mirror`, `renumber`, `check`, `storage`, `template.new`,
//! then `vessel.inspect`. An `EngineError::Internal` is a panic the engine caught; a library
//! panic is caught here. Both fail the test. `vessel.regenerate` is left out (it drives the
//! kernel; `tests/incremental.rs` covers it).
//!
//! `TRIYA_FUZZ_CASES` overrides the number of cases (default 10 000), `TRIYA_FUZZ_SEED` the seed.
#![allow(clippy::print_stderr)] // progress and measurements go to the test log

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use solidcraft_engine::doc::metadata::Owner;
use solidcraft_engine::{EngineError, Session};
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::panic::{AssertUnwindSafe, catch_unwind};
use triya_vessel::model::{MAX_ID_LEN, MAX_LENGTH_MM, VesselDoc};

fn registered() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
}

fn references() -> Vec<Value> {
    [
        include_str!("reference/vessel-a.json"),
        include_str!("reference/vessel-b.json"),
        include_str!("reference/vessel-c.json"),
        include_str!("reference/every-kind.json"),
        include_str!("reference/d2-column.json"),
        include_str!("reference/d2-drum.json"),
    ]
    .iter()
    .map(|s| serde_json::from_str(s).unwrap())
    .collect()
}

/// SplitMix64: small, seedable, good enough to pick mutations (no dependency).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Half the time a plausible change of a number (which the validator lets through, so it reaches
/// the geometry: odd but legal sizes, angles, positions); otherwise a hostile value.
fn value(rng: &mut Rng, old: &Value) -> Value {
    match old.as_f64() {
        Some(x) if rng.below(2) == 0 => match rng.below(4) {
            0 => json!(rng.unit() * 360.0),
            1 => json!((x * (0.05 + 3.0 * rng.unit())).round()),
            2 => json!(x + (rng.unit() - 0.5) * 2000.0),
            _ => json!(x * (0.9 + 0.2 * rng.unit())),
        },
        _ => hostile(rng, old),
    }
}

/// Degenerate values, and some near the documented caps.
fn hostile(rng: &mut Rng, old: &Value) -> Value {
    let scaled = |f: f64| old.as_f64().map_or(json!(f), |x| json!(x * f));
    match rng.below(24) {
        0 => Value::Null,
        1 => json!(true),
        2 => json!(0),
        3 => json!(-1),
        4 => json!(1e-12),
        5 => json!(1e308),
        6 => json!(-1e308),
        7 => json!(MAX_LENGTH_MM),
        8 => json!(MAX_LENGTH_MM * 1.0001),
        9 => json!(u64::MAX),
        10 => json!(""),
        11 => json!("x".repeat(MAX_ID_LEN + 1)),
        12 => json!("nope"),
        13 => json!([]),
        14 => json!({}),
        15 => json!([1e308, -1e308]),
        16 => scaled(0.0),
        17 => scaled(-1.0),
        18 => scaled(1e-6),
        19 => scaled(1e6),
        20 => scaled(0.5 + rng.unit()),
        21 => scaled(10.0 * rng.unit()),
        22 => json!(rng.unit() * 720.0 - 360.0),
        _ => json!("$ref:0.sketch"),
    }
}

/// Every path in the tree (pointer segments), the root excluded.
fn paths(v: &Value, at: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Object(m) => {
            for (k, c) in m {
                at.push(k.clone());
                out.push(at.clone());
                paths(c, at, out);
                at.pop();
            }
        }
        Value::Array(a) => {
            for (i, c) in a.iter().enumerate() {
                at.push(i.to_string());
                out.push(at.clone());
                paths(c, at, out);
                at.pop();
            }
        }
        _ => {}
    }
}

fn get_mut<'a>(v: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    path.iter().try_fold(v, |v, seg| match v {
        Value::Object(m) => m.get_mut(seg),
        Value::Array(a) => seg.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
        _ => None,
    })
}

fn pointer(path: &[String]) -> String {
    path.iter().map(|s| format!("/{}", s.replace('~', "~0").replace('/', "~1"))).collect()
}

/// One mutation of `doc` in place; also returns it as an RFC 6902 operation on the original.
fn mutate(rng: &mut Rng, doc: &mut Value) -> Value {
    let mut all = Vec::new();
    paths(doc, &mut Vec::new(), &mut all);
    // Numbers are what reach the geometry: three tries to land on one.
    let mut pick = all.get(rng.below(all.len())).cloned();
    for _ in 0..3 {
        if pick.as_ref().and_then(|p| get_mut(doc, p)).is_some_and(|v| v.is_number()) {
            break;
        }
        pick = all.get(rng.below(all.len())).cloned();
    }
    let Some(path) = pick else { return json!({"op": "test", "path": "", "value": {}}) };
    let Some((last, parent_path)) = path.split_last() else { return json!({"op": "test", "path": "", "value": {}}) };
    let op = rng.below(10);
    let Some(parent) = get_mut(doc, parent_path) else { return json!({"op": "test", "path": "", "value": {}}) };
    match (op, parent) {
        // Remove the key or the item.
        (0, Value::Object(m)) => {
            m.remove(last);
            json!({"op": "remove", "path": pointer(&path)})
        }
        (0, Value::Array(a)) => {
            if let Some(i) = last.parse::<usize>().ok().filter(|i| *i < a.len()) {
                a.remove(i);
            }
            json!({"op": "remove", "path": pointer(&path)})
        }
        // Duplicate an array item (duplicate ids, two hosts with the same name, …).
        (1, Value::Array(a)) => {
            let i = last.parse::<usize>().unwrap_or(0).min(a.len().saturating_sub(1));
            let item = a.get(i).cloned().unwrap_or(Value::Null);
            let at = rng.below(a.len() + 1);
            a.insert(at, item.clone());
            json!({"op": "add", "path": pointer(&[parent_path, &[at.to_string()]].concat()), "value": item})
        }
        // Swap two array items (stack order, attachments before their host).
        (2, Value::Array(a)) if a.len() > 1 => {
            let i = last.parse::<usize>().unwrap_or(0).min(a.len() - 1);
            let j = rng.below(a.len());
            a.swap(i, j);
            json!({"op": "move", "from": pointer(&path), "path": pointer(&[parent_path, &[j.to_string()]].concat())})
        }
        // Add an unknown key next to it.
        (3, Value::Object(m)) => {
            let v = hostile(rng, &Value::Null);
            m.insert("fuzz".into(), v.clone());
            json!({"op": "add", "path": pointer(&[parent_path, &["fuzz".to_string()]].concat()), "value": v})
        }
        // Replace the value (most cases: numbers become degenerate, types change).
        (_, parent) => {
            let slot = match parent {
                Value::Object(m) => m.get_mut(last),
                Value::Array(a) => last.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
                _ => None,
            };
            let Some(slot) = slot else { return json!({"op": "test", "path": "", "value": {}}) };
            let v = value(rng, slot);
            *slot = v.clone();
            json!({"op": "replace", "path": pointer(&path), "value": v})
        }
    }
}

/// Retag as 1.0 and add the 1.0 fields, some of them hostile.
fn upgrade_fields(rng: &mut Rng, doc: &mut Value) {
    doc["schema"] = json!("triya.vessel/1.0");
    for list in ["elements", "attachments"] {
        if let Some(items) = doc.get_mut(list).and_then(Value::as_array_mut) {
            let n = items.len();
            for (i, item) in items.iter_mut().enumerate() {
                if let Some(m) = item.as_object_mut()
                    && rng.below(2) == 0
                {
                    let mark = match rng.below(4) {
                        0 => json!(format!("M{}", rng.below(n.max(1)))),
                        1 => hostile(rng, &Value::Null),
                        _ => json!(format!("{list}{i}")),
                    };
                    m.insert("mark".into(), mark);
                }
            }
        }
    }
    if rng.below(2) == 0 {
        doc["units"] = match rng.below(3) {
            0 => json!({"display": "inch"}),
            1 => json!({"display": "mm"}),
            _ => hostile(rng, &Value::Null),
        };
    }
    if rng.below(2) == 0 {
        doc["exchanger"] = match rng.below(3) {
            0 => json!({"designation": "BEM", "shell_id_mm": 600}),
            1 => json!({"designation": hostile(rng, &Value::Null), "tubes": [1, 2, 3]}),
            _ => hostile(rng, &Value::Null),
        };
    }
    if rng.below(4) == 0 {
        doc["template"] = json!({"id": hostile(rng, &Value::Null), "version": 1});
    }
    if rng.below(2) == 0 {
        d1_fields(rng, doc);
    }
}

/// Plan-2 D1 fields, plausible or hostile, on some elements and attachments.
fn d1_fields(rng: &mut Rng, doc: &mut Value) {
    let element: [Value; 6] = [
        json!({"plates": {"plate_width_mm": 1500, "long_seams": 2, "first_seam_deg": 30}}),
        json!({"plates": {"plate_width_mm": 0, "long_seams": 4_000_000_000u64, "stagger_deg": 1e308}}),
        json!({"ratio": 3}),
        json!({"eccentric": {"flat_side_deg": 90}}),
        json!({"gasket": {"kind": "spiral_wound"}, "bolting": {"nuts": 2}, "gasket_gap_mm": 4.5}),
        json!({"preset": "ellipsoidal", "ratio": -1}),
    ];
    let nozzle: [Value; 24] = [
        json!({"fitting": {"type": "coupling", "class": 3000}, "flange": null}),
        json!({"fitting": {"type": "outlet", "weight": "STD"}, "flange": null}),
        json!({"neck_type": "lwn"}),
        json!({"neck_type": "heavy_barrel", "neck_od_mm": 160, "bore_mm": 90}),
        json!({"extra_pads": [{"width_mm": 50, "thickness_mm": 10}, {"width_mm": 1e308, "thickness_mm": -1}]}),
        json!({"internal": {"length_mm": 400, "elbow": {"turn": "down", "leg_mm": 600}, "perforations": {"count": 10, "dia_mm": 10}, "capped": true}}),
        json!({"vortex_breaker": {}}),
        json!({"gasket": {"kind": "ring_joint"}, "bolting": {}}),
        json!({"manway": {"davit": true, "hinge": true}}),
        json!({"internal": {"length_mm": 1e308, "perforations": {"count": 4_000_000_000u64, "dia_mm": 0}}}),
        json!({"materials": {"neck": "SA-106 B", "flange": "SA-105", "pad": "", "cover": "SA-516 70"}}),
        json!({"neck_type": "rolled", "neck_od_mm": 220, "neck_thk_mm": 12}),
        json!({"neck_type": "rolled", "bore_mm": 1e308, "neck_thk_mm": 1e308}),
        json!({"neck_type": "hub", "hub": {"thk_mm": 30, "height_mm": 40}}),
        json!({"neck_type": "hub", "hub": {"thk_mm": 1e308, "height_mm": 0, "bevel_deg": 90}}),
        json!({"flange": {"standard": "B16.5", "class": 150, "type": "studding", "facing": "rf"}}),
        json!({"flange": {"standard": "EN1092-1", "class": 16, "type": "th", "facing": "rf"}}),
        json!({"flange": {"standard": "custom", "type": "so", "facing": "rf",
            "dims": {"od_mm": 400, "bolt_circle_mm": 340, "bolt_count": 4_000_000_000u64, "bolt_hole_mm": 1e-9, "thickness_mm": 25}}}),
        json!({"outside_elbow": {"turn": "down", "run_mm": 600}, "projection": {"from": "od", "mm": 700}}),
        json!({"outside_elbow": {"turn": "azimuth", "azimuth_deg": 1e308, "angle_deg": 5, "radius_mm": 1e308, "run_mm": 1e-300}}),
        json!({"neck_type": "rolled", "neck_thk_mm": 12, "oval": {"long_mm": 406, "short_mm": 305}, "manway": {}, "flange": null, "inside_projection_mm": 60}),
        json!({"neck_type": "rolled", "neck_thk_mm": 1e308, "oval": {"long_mm": 1e308, "short_mm": 1e-300}, "flange": null}),
        json!({"host": "N1", "axial": {"ref": "host_from", "mm": 100}, "frame": {"type": "radial"}, "angle_deg": 180}),
        json!({"host": "N1", "axial": {"ref": "host_from", "mm": -1e308}, "frame": {"type": "tilted", "tilt_deg": 89.9}}),
    ];
    // Each field goes on the kind it belongs to, mostly valid: the editing commands still need
    // documents `vessel.new` accepts.
    let fits = |kind: &str, add: &Value| match add.as_object().and_then(|o| o.keys().next()).map(String::as_str) {
        Some("plates") => matches!(kind, "cylinder" | "cone" | "skirt"),
        Some("ratio" | "preset") => kind == "head",
        Some("eccentric") => kind == "cone",
        Some("gasket") if add.get("bolting").is_some() && add.get("gasket_gap_mm").is_some() => kind == "body_flange",
        _ => kind == "nozzle",
    };
    for (list, extra) in [("elements", &element[..]), ("attachments", &nozzle[..])] {
        if let Some(items) = doc.get_mut(list).and_then(Value::as_array_mut) {
            for item in items.iter_mut() {
                if rng.below(4) != 0 {
                    continue;
                }
                let add = if rng.below(12) == 0 { json!({"fitting": hostile(rng, &Value::Null)}) } else { extra[rng.below(extra.len())].clone() };
                let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
                if rng.below(8) != 0 && !fits(kind, &add) {
                    continue;
                }
                if let (Some(m), Some(a)) = (item.as_object_mut(), add.as_object()) {
                    for (k, v) in a {
                        m.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }
    if rng.below(3) == 0
        && let Some(items) = doc.get_mut("attachments").and_then(Value::as_array_mut)
    {
        let host = doc_first_cylinder(items);
        items.push(json!({"id": "JX", "kind": "jacket", "host": host, "axial": {"ref": "host_from", "mm": 100}, "gap_mm": 50, "thickness_mm": 8, "length_mm": 500}));
    }
}

fn doc_first_cylinder(items: &[Value]) -> Value {
    items.first().and_then(|a| a.get("host")).cloned().unwrap_or(json!("S1"))
}

fn ids(doc: &Value, list: &str) -> Vec<String> {
    doc.get(list)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|i| i.get("id").and_then(Value::as_str).map(str::to_string)).collect())
        .unwrap_or_default()
}

fn one_of(rng: &mut Rng, items: &[String]) -> Value {
    items.get(rng.below(items.len())).map_or(json!("nope"), |s| json!(s))
}

/// A plausible-or-hostile number.
fn num(rng: &mut Rng, typical: f64) -> Value {
    if rng.below(4) == 0 { hostile(rng, &json!(typical)) } else { json!((rng.unit() - 0.2) * typical) }
}

/// One editing command with parameters drawn from the document.
fn command(rng: &mut Rng, doc: &Value) -> (&'static str, Value) {
    let el = ids(doc, "elements");
    let at = ids(doc, "attachments");
    let both: Vec<String> = el.iter().chain(&at).cloned().collect();
    let spot = |rng: &mut Rng| json!({"host": one_of(rng, &el), "axial_mm": num(rng, 3000.0), "angle_deg": num(rng, 400.0)});
    let ray = |rng: &mut Rng| {
        let a = rng.unit() * std::f64::consts::TAU;
        json!({"origin": [5000.0 * a.det_cos(), 5000.0 * a.det_sin(), num(rng, 8000.0)], "dir": [-a.det_cos(), -a.det_sin(), num(rng, 0.2)]})
    };
    let some_ids = |rng: &mut Rng| if rng.below(3) == 0 { json!([one_of(rng, &both), one_of(rng, &at)]) } else { one_of(rng, &at) };
    match rng.below(12) {
        0 => ("vessel.place", json!({"kind": (["nozzle", "manway", "nameplate", "lifting_lug", "x"][rng.below(5)]), "at": spot(rng)})),
        1 => ("vessel.place", json!({"kind": "nozzle", "ray": ray(rng), "mark": hostile(rng, &Value::Null)})),
        2 => ("vessel.move", json!({"ids": some_ids(rng), "by": {"axial_mm": num(rng, 500.0), "angle_deg": num(rng, 90.0)}})),
        3 => ("vessel.move", json!({"ids": one_of(rng, &at), "to": spot(rng)})),
        4 => ("vessel.move", json!({"ids": one_of(rng, &at), "ray": ray(rng)})),
        5 => ("vessel.copy", json!({"ids": some_ids(rng), "count": num(rng, 5.0), "by": {"axial_mm": num(rng, 300.0), "angle_deg": num(rng, 45.0)}})),
        6 => (
            "vessel.pattern",
            json!({"id": one_of(rng, &at), "count": num(rng, 12.0), "angle_step_deg": num(rng, 60.0), "axial_step_mm": num(rng, 100.0)}),
        ),
        7 => (
            "vessel.mirror",
            json!({"ids": some_ids(rng), "about": {"angle_deg": num(rng, 180.0), "axial_mm": num(rng, 3000.0)}, "copy": rng.below(2) == 0}),
        ),
        8 => (
            "vessel.renumber",
            json!({"kind": (["nozzle", "manway", "support", "detail", "x"][rng.below(5)]), "prefix": (["N".to_string(), String::new(), "x".repeat(MAX_ID_LEN)][rng.below(3)].clone()), "start": num(rng, 10.0), "order": (["elevation", "angle", "current", "x"][rng.below(4)])}),
        ),
        10 => (
            "vessel.flange_pair.insert",
            if rng.below(4) == 0 {
                json!({"host": one_of(rng, &el), "at_mm": num(rng, 2000.0), "flange": {"explicit": {"od_mm": num(rng, 1300.0), "bolt_circle_mm": num(rng, 1200.0),
                    "bolt_count": num(rng, 32.0), "bolt_hole_mm": num(rng, 33.0), "thickness_mm": num(rng, 60.0)}, "gasket_gap_mm": num(rng, 3.0),
                    "gasket": {"kind": "flat"}, "bolting": {}}})
            } else {
                // Sized from the host so it fits: a ring 150 mm wide over the shell's outside.
                let host = one_of(rng, &el);
                let d = doc["elements"]
                    .as_array()
                    .and_then(|e| e.iter().find(|x| x["id"] == host))
                    .and_then(|x| x["diameter_mm"].as_f64())
                    .unwrap_or(1600.0);
                let t = 40.0;
                json!({"host": host, "at_mm": 1000.0 + 500.0 * rng.unit(), "flange": {"explicit": {"od_mm": d + 2.0 * t + 300.0,
                    "bolt_circle_mm": d + 2.0 * t + 200.0, "bolt_count": 24, "bolt_hole_mm": 33, "thickness_mm": 60, "hub_od_mm": d + 2.0 * t + 120.0,
                    "hub_len_mm": 80}, "gasket_gap_mm": 3, "gasket": {"kind": "flat"}, "bolting": {}}})
            },
        ),
        9 => ("vessel.check", json!({"clearance_mm": num(rng, 50.0), "seam_clearance_mm": num(rng, 100.0)})),
        _ => ("vessel.storage", json!({"to": (["metadata", "plugin_data", "x"][rng.below(3)])})),
    }
}

#[derive(Default)]
struct Tally {
    cases: usize,
    migrated: usize,
    accepted: usize,
    legacy_opened: usize,
    edits_applied: usize,
    panics: Vec<String>,
}

impl Tally {
    fn check(&mut self, case: usize, what: &str, r: &Result<Value, EngineError>) -> bool {
        match r {
            Err(EngineError::Internal(id, msg)) => {
                self.panics.push(format!("case {case} {what}: {id}: {msg}"));
                false
            }
            Err(_) => false,
            Ok(_) => true,
        }
    }
}

/// The library migration (what `vessel.storage`, the panels and the drawing read through).
fn library(doc: &Value) -> Result<bool, String> {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok((d, _)) = VesselDoc::from_value_migrating(doc) else { return false };
        d.validate().is_ok() && d.to_value().is_ok()
    }))
    .map_err(|e| e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())
}

#[test]
fn fuzzed_migration_and_editing_never_panic() {
    registered();
    let cases = std::env::var("TRIYA_FUZZ_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000usize);
    let seed = std::env::var("TRIYA_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0xB6_F022_u64);
    let refs = references();
    let mut rng = Rng(seed);
    let mut t = Tally::default();
    let started = std::time::Instant::now();
    for case in 0..cases {
        t.cases += 1;
        let mut doc = refs.get(case % refs.len()).cloned().unwrap_or(Value::Null);
        if rng.below(3) == 0 {
            upgrade_fields(&mut rng, &mut doc);
        }
        for _ in 0..rng.below(3) {
            mutate(&mut rng, &mut doc);
        }
        match library(&doc) {
            Err(msg) => t.panics.push(format!("case {case} library: {msg}")),
            Ok(true) => t.migrated += 1,
            Ok(false) => {}
        }

        // A beta design: the document in the metadata, as 0.1 kept it.
        let mut legacy = Session::default();
        let mut m = legacy.doc.metadata.clone();
        if m.set(Owner::Design, triya_vessel::commands::METADATA_KEY, json!({"doc": doc})).is_ok() {
            legacy.doc_mut().metadata = m;
            let r = legacy.execute("vessel.inspect", &json!({}));
            if t.check(case, "legacy vessel.inspect", &r) {
                t.legacy_opened += 1;
            }
            let (id, p) = command(&mut rng, &doc);
            let r = legacy.execute(id, &p);
            t.check(case, &format!("legacy {id} {p}"), &r);
        }

        let mut s = Session::default();
        let new = s.execute("vessel.new", &json!({"doc": doc}));
        if !t.check(case, "vessel.new", &new) {
            continue;
        }
        t.accepted += 1;
        for _ in 0..1 + rng.below(4) {
            let (id, p) = command(&mut rng, &doc);
            let r = s.execute(id, &p);
            if t.check(case, &format!("{id} {p}"), &r) {
                t.edits_applied += 1;
            }
        }
        if rng.below(8) == 0 {
            let r = s.execute("vessel.template.new", &json!({"template": (["vertical-skirt", "column", "x"][rng.below(3)]), "diameter_mm": num(&mut rng, 2000.0), "length_mm": num(&mut rng, 8000.0), "replace": true}));
            t.check(case, "vessel.template.new", &r);
        }
        let r = s.execute("vessel.inspect", &json!({}));
        t.check(case, "vessel.inspect", &r);
    }
    eprintln!(
        "fuzz: {} cases in {:.1} s (seed {seed}): {} migrated, {} legacy designs opened, {} accepted by vessel.new, {} edits applied, {} panics",
        t.cases,
        started.elapsed().as_secs_f64(),
        t.migrated,
        t.legacy_opened,
        t.accepted,
        t.edits_applied,
        t.panics.len()
    );
    assert!(t.panics.is_empty(), "{} panics:\n{}", t.panics.len(), t.panics.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
    if cases >= 1000 {
        assert!(t.accepted * 5 >= cases, "only {} of {cases} vessels were accepted", t.accepted);
        assert!(t.edits_applied * 5 >= cases, "only {} edits applied in {cases} cases", t.edits_applied);
    }
}
