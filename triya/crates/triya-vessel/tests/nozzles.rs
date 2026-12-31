// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! T3.3 acceptance: six nozzle configurations, on a cylinder and on both heads, cut and joined
//! by the kernel, each within tolerance of its reference volume (`nozzle::expected_change`).

use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_engine_app as _; // installs the command families when the binary loads
use std::f64::consts::PI;

/// A 1000 ID × 10 shell, 1500 long, between a 2:1 bottom head and an F&D top head.
fn vessel(nozzle: Value) -> Value {
    json!({
        "schema": "triya.vessel/0.1", "id": "T7",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 1500, "thickness_mm": 10},
            {"id": "H1", "kind": "head", "preset": "asme_fd", "thickness_mm": 10, "straight_flange_mm": 40}
        ],
        "attachments": [nozzle],
    })
}

fn regenerate(doc: Value) -> (Session, Value) {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    let r = s.execute("vessel.regenerate", &json!({})).unwrap();
    (s, r)
}

fn volume(s: &Session, body: &str) -> f64 {
    let st = s.model.state();
    let b = st.bodies.iter().find(|b| b.name == body).unwrap_or_else(|| panic!("no body `{body}`"));
    solidcraft_engine::kernel::measure(&b.body).unwrap().volume
}

/// The nozzle was joined, within tolerance, and its flags say so.
fn joined(s: &mut Session, r: &Value) -> f64 {
    let n = &r["nozzles"][0];
    assert_eq!(n["built"], json!("joined"), "{n}\nwarnings: {}", r["warnings"]);
    // `vessel.regenerate` kept it only within `nozzle::tolerance` of the reference.
    let e = n["expected_mm3"].as_f64().unwrap();
    assert!(e > 0.0 && n["measured_mm3"].is_number(), "{n}");
    let inspect = s.execute("vessel.inspect", &json!({})).unwrap();
    assert!(inspect["flags"].as_array().unwrap().iter().all(|f| f["boolean_failed"] == json!(false)), "{}", inspect["flags"]);
    e
}

fn on_shell(id: &str, frame: Value, nps: &str, sch: &str, extra: Value) -> Value {
    let mut n = json!({"id": id, "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": 750}, "angle_deg": 90, "frame": frame,
        "nps": nps, "schedule": sch, "projection": {"from": "od", "mm": 150}});
    if let (Some(o), Some(x)) = (n.as_object_mut(), extra.as_object()) {
        o.extend(x.clone());
    }
    n
}

const SHELL: f64 = PI * (510.0 * 510.0 - 500.0 * 500.0) * 1500.0;

#[test]
fn radial_set_in_with_pad() {
    let (mut s, r) = regenerate(vessel(on_shell(
        "N1",
        json!({"type": "radial"}),
        "4",
        "STD",
        json!({"pad": {"width_mm": 40, "thickness_mm": 10}, "projection": {"from": "cl", "mm": 750}}),
    )));
    let e = joined(&mut s, &r);
    // Independently: the shell course's analytic volume plus the nozzle's.
    let v = volume(&s, "Vessel S1");
    assert!((v - (SHELL + e)).abs() < 3e-4 * SHELL + 0.02 * e, "{v:.0} vs {:.0}", SHELL + e);
    let params: Vec<&str> = r["parameters"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(params.contains(&"VT7_N1_neck_od") && params.contains(&"VT7_N1_pad_od"), "{params:?}");
}

#[test]
fn hillside_set_on() {
    let (mut s, r) = regenerate(vessel(on_shell("N2", json!({"type": "hillside", "offset_mm": 200}), "3", "XS", json!({"attach": "set_on"}))));
    let e = joined(&mut s, &r);
    let v = volume(&s, "Vessel S1");
    assert!((v - (SHELL + e)).abs() < 3e-4 * SHELL + 0.02 * e, "{v:.0} vs {:.0}", SHELL + e);
}

#[test]
fn tangential() {
    let (mut s, r) = regenerate(vessel(on_shell("N3", json!({"type": "tangential"}), "2", "80", json!({}))));
    joined(&mut s, &r);
}

#[test]
fn tilted_with_inside_projection() {
    let (mut s, r) = regenerate(vessel(on_shell(
        "N4",
        json!({"type": "tilted", "tilt_deg": 15}),
        "2",
        "XS",
        json!({"inside_projection_mm": 25, "neck_type": "forged"}),
    )));
    joined(&mut s, &r);
}

#[test]
fn normal_to_the_bottom_head() {
    let (mut s, r) = regenerate(vessel(json!({"id": "N5", "kind": "nozzle", "host": "H0", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 270,
        "frame": {"type": "head_radial_at_r", "radius_mm": 250}, "nps": "2", "schedule": "XS", "projection": {"from": "od", "mm": 150}})));
    joined(&mut s, &r);
}

#[test]
fn parallel_to_the_axis_on_the_top_head() {
    let (mut s, r) = regenerate(vessel(json!({"id": "M1", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 180,
        "frame": {"type": "parallel_to_axis", "radius_mm": 250}, "nps": "8", "schedule": "STD", "projection": {"from": "cl", "mm": 500},
        "manway": {"davit": true}})));
    joined(&mut s, &r);
}

/// The names of the weld beads the view draws, and the drawn world.
fn drawn_beads(s: &Session) -> Vec<String> {
    let world = s.drawn_world_state().unwrap();
    let bodies = s.world_state().unwrap().bodies.len();
    world.bodies.iter().skip(bodies).map(|b| b.name.clone()).collect()
}

#[test]
fn weld_beads_are_drawn_on_the_built_joints_and_are_nothing_else() {
    triya_vessel::welds::register();
    let (mut s, r) = regenerate(vessel(on_shell("N1", json!({"type": "radial"}), "4", "STD", json!({"pad": {"width_mm": 40, "thickness_mm": 10}}))));
    joined(&mut s, &r);
    let all = ["Weld bead N1 pad", "Weld bead N1 neck", "Weld bead H0 / S1", "Weld bead S1 / H1"];
    assert_eq!(drawn_beads(&s), all);

    // On the solid the kernel built: every bead's corners lie on or within its host's metal but
    // for the face between the toes, all the way round the neck (x is the nozzle's axis).
    let world = s.drawn_world_state().unwrap();
    let neck = world.bodies.iter().find(|b| b.name == "Weld bead N1 neck").unwrap().mesh_bounds();
    let od = 114.3;
    for (lo, hi) in [(neck.min.y, neck.max.y), (neck.min.z - 790.0, neck.max.z - 790.0)] {
        assert!(lo < -od / 2.0 - 3.0 && hi > od / 2.0 + 3.0 && (lo + hi).abs() < 0.5, "not all round: {lo:.1} … {hi:.1}");
    }
    let shell = world.bodies.iter().find(|b| b.name == "Vessel S1").unwrap().mesh_bounds();
    assert!(neck.max.x < shell.max.x && neck.max.x > 520.0, "{neck:?}");

    // Display only: not a body of the model, a line of the BOM, or a weight.
    let bodies = s.execute("inspect.measure", &json!({"bodies": ["Weld bead N1 neck"]}));
    assert!(bodies.is_err(), "a bead can be measured: {bodies:?}");
    let bom = s.execute("vessel.bom", &json!({})).unwrap();
    assert!(!bom.to_string().contains("Weld bead"), "{bom}");
    assert!(s.model.state().bodies.iter().all(|b| !b.name.contains("Weld")) && s.doc.welds.is_empty());

    // The same world is drawn again, not made again; hiding the shell hides its beads.
    assert!(std::sync::Arc::ptr_eq(&s.drawn_world_state().unwrap(), &world));
    s.execute("browser.visibility", &json!({"items": ["Vessel S1"], "visible": false})).unwrap();
    assert_eq!(drawn_beads(&s), Vec::<String>::new());
    s.execute("browser.show_all", &json!({})).unwrap();
    assert_eq!(drawn_beads(&s), all);

    // The switch.
    s.execute("vessel.set", &json!({"global": {"show_welds": false}})).unwrap();
    assert_eq!(drawn_beads(&s), Vec::<String>::new());
    s.execute("vessel.set", &json!({"global": {"show_welds": true}})).unwrap();
    assert_eq!(drawn_beads(&s), all);

    // An edit not built yet: the beads of what no longer matches wait for the regeneration.
    s.execute("vessel.set", &json!({"patch": [{"op": "replace", "path": "/attachments/0/nps", "value": "6"}]})).unwrap();
    assert_eq!(drawn_beads(&s), all[2..]);
    s.execute("vessel.regenerate", &json!({})).unwrap();
    assert_eq!(drawn_beads(&s), all);
    // A nozzle left as a separate body is not welded in.
    s.execute("vessel.regenerate", &json!({"join_nozzles": false})).unwrap();
    assert_eq!(drawn_beads(&s), all[2..]);

    // They follow the bodies they are on.
    let before = s.drawn_world_state().unwrap().bodies.iter().find(|b| b.name == all[2]).unwrap().mesh_bounds();
    let shells: Vec<String> = s.model.state().bodies.iter().map(|b| b.name.clone()).collect();
    s.execute("component.create", &json!({"name": "Shell", "activate": false})).unwrap();
    s.execute("component.move_bodies", &json!({"bodies": shells, "component": "Shell"})).unwrap();
    assert_eq!(drawn_beads(&s), all[2..]);
    let after = s.drawn_world_state().unwrap().bodies.iter().find(|b| b.name == all[2]).unwrap().mesh_bounds();
    assert!((after.max.z - before.max.z).abs() < 1e-6);
}

/// A vessel with an element of a kind a nozzle can go on, and that element's id.
fn every_host(host: &str) -> (Value, &'static str) {
    let cylinder = |id: &str, len: f64| json!({"id": id, "kind": "cylinder", "length_mm": len, "thickness_mm": 12});
    let head = |preset: &str| json!({"id": "HD", "kind": "head", "preset": preset, "thickness_mm": 12, "straight_flange_mm": 40});
    let mut els = vec![json!({"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 1500, "thickness_mm": 12})];
    match host {
        "S1" => {}
        "CO" => {
            els.push(json!({"id": "CO", "kind": "cone", "length_mm": 900, "diameter_large_mm": 1600, "diameter_small_mm": 900, "thickness_mm": 12, "knuckle_large_mm": 100}));
            els.push(cylinder("S2", 400.0));
        }
        "CB" => {
            els.push(json!({"id": "CO", "kind": "cone", "length_mm": 900, "diameter_large_mm": 1600, "diameter_small_mm": 900, "thickness_mm": 12}));
            els.push(cylinder("S2", 400.0));
        }
        "EC" => {
            els.push(json!({"id": "CO", "kind": "cone", "length_mm": 900, "diameter_large_mm": 1600, "diameter_small_mm": 900, "thickness_mm": 12, "eccentric": {"flat_side_deg": 180}}));
            els.push(cylinder("S2", 400.0));
        }
        "CH" => {
            els.push(json!({"id": "HD", "kind": "cone", "length_mm": 1500, "diameter_large_mm": 1600, "diameter_small_mm": 0, "thickness_mm": 12}))
        }
        "FC" => els.push(json!({"id": "HD", "kind": "flat_cover", "thickness_mm": 60})),
        preset => els.push(head(preset)),
    }
    let on = match host {
        "S1" => "S1",
        "CO" | "CB" | "EC" => "CO",
        _ => "HD",
    };
    (json!({"schema": "triya.vessel/1.0", "id": "T8", "elements": els}), on)
}

/// A frame, and how the nozzle leans from it: `along/sideways` in degrees.
const SHELL_FRAMES: [&str; 9] =
    ["radial", "hillside", "tangential", "tilt+30", "tilt-30", "square", "radial 0/35", "hillside 30/-25", "square -20/20"];
const HEAD_FRAMES: [&str; 8] =
    ["axial 0", "axial 450", "normal 0", "normal 450", "axial 0 45/0", "axial 450 30/0", "axial 300 -30/25", "normal 300 0/40"];

/// One nozzle, added as the panel adds it (its projection left to the default) and regenerated:
/// `"S1, radial, 12, set_in, 0, pad, WN"` = host, frame, NPS, attachment, inside projection, `pad` or
/// `bare`, `WN` or `weld-end`. → what is wrong with it: not joined whole, a warning, or a volume off.
fn try_one(what: &str) -> Option<String> {
    let w: Vec<&str> = what.split(", ").collect();
    let [host, frame, nps, attach, inside, pad, end] = w[..] else { panic!("{what}") };
    let (frame, lean) = frame.rsplit_once(' ').filter(|x| x.1.contains('/')).unwrap_or((frame, "0/0"));
    let (tilt, side) = lean.split_once('/').map(|(t, s)| (t.parse::<f64>().unwrap(), s.parse::<f64>().unwrap())).unwrap();
    let f = match frame {
        "square" => json!({"type": "square_to_wall"}),
        "axial 300" => json!({"type": "parallel_to_axis", "radius_mm": 300}),
        "normal 300" => json!({"type": "head_radial_at_r", "radius_mm": 300}),
        "radial" => json!({"type": "radial"}),
        "hillside" => json!({"type": "hillside", "offset_mm": 300}),
        "tangential" => json!({"type": "tangential"}),
        "tilt+30" => json!({"type": "tilted", "tilt_deg": 30}),
        "tilt-30" => json!({"type": "tilted", "tilt_deg": -30}),
        "axial 0" => json!({"type": "parallel_to_axis", "radius_mm": 0}),
        "axial 450" => json!({"type": "parallel_to_axis", "radius_mm": 450}),
        "normal 0" => json!({"type": "head_radial_at_r", "radius_mm": 0}),
        "normal 450" => json!({"type": "head_radial_at_r", "radius_mm": 450}),
        _ => panic!("{what}"),
    };
    let (doc, on) = every_host(host);
    let at = if frame.starts_with("axial") || frame.starts_with("normal") { 0 } else { 450 };
    let mut a = json!({"id": "N1", "kind": "nozzle", "host": on, "axial": {"ref": "host_from", "mm": at}, "angle_deg": 60, "frame": f,
        "nps": nps, "schedule": "STD", "attach": attach, "inside_projection_mm": inside.parse::<f64>().unwrap()});
    if (tilt, side) != (0.0, 0.0) {
        a["lean"] = json!({"tilt_deg": tilt, "side_deg": side});
    }
    if pad == "pad" {
        a["pad"] = json!({"width_mm": 50, "thickness_mm": 10});
    }
    if end != "WN" {
        a["flange"] = Value::Null;
    }
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": doc})).unwrap();
    s.execute("vessel.attachment.add", &json!({"attachment": a})).unwrap();
    let t = std::time::Instant::now();
    let said = match s.execute("vessel.regenerate", &json!({})) {
        Err(e) => Some(format!("refused: {e}")),
        Ok(r) => {
            let b = &r["nozzles"][0];
            let whole = b["built"] == json!("joined") && b["flange"] == if end == "WN" { json!("built") } else { Value::Null };
            let mm3 = |k: &str| b[k].as_f64().unwrap_or(f64::NAN);
            let off = (mm3("measured_mm3") - mm3("expected_mm3")).abs();
            let warnings = r["warnings"].as_array().unwrap();
            let good = whole && warnings.is_empty() && off <= 5e-3 * mm3("expected_mm3").abs() + 3000.0;
            (!good).then(|| format!("{} off by {off:.0} mm³ of {}, {warnings:?}", b["built"], b["expected_mm3"]))
        }
    };
    println!("{what}: {:.2} s {}", t.elapsed().as_secs_f64(), said.as_deref().unwrap_or("ok"));
    said.map(|x| format!("{what}: {x}"))
}

/// A nozzle on every kind of host, and every frame, size, end, pad and inside projection at least
/// once. (Every combination of them: `sweep_every_combination`.)
#[test]
fn nozzles_join_on_every_host_in_every_frame() {
    let bad: Vec<String> = [
        "S1, tangential, 12, set_in, 5, pad, WN",
        "S1, hillside, 2, set_on, 0, pad, weld-end",
        "CO, radial, 12, set_in, 0, pad, weld-end",
        "CO, tilt+30, 2, set_in, 150, bare, WN",
        "CB, tangential, 2, set_in, 0, bare, weld-end",
        "EC, tilt-30, 12, set_in, 5, bare, weld-end",
        "EC, radial, 2, set_in, 0, pad, WN",
        "ellipsoidal_2_1, axial 450, 24, set_in, 0, bare, WN",
        "ellipsoidal_2_1, normal 0, 24, set_in, 150, pad, weld-end",
        "asme_fd, normal 450, 12, set_in, 5, bare, WN",
        "hemispherical, axial 450, 12, set_on, 0, pad, WN",
        "CH, axial 450, 2, set_in, 5, bare, weld-end",
        "FC, axial 450, 12, set_in, 150, pad, WN",
        // Leaning.
        "S1, radial 0/35, 12, set_in, 0, pad, WN",
        "S1, hillside 30/-25, 2, set_on, 0, bare, weld-end",
        "S1, hillside 30/-25, 12, set_in, 150, pad, WN",
        "CO, square, 12, set_in, 0, pad, WN",
        "CO, square -20/20, 2, set_in, 5, bare, WN",
        "EC, square, 12, set_in, 0, bare, WN",
        "ellipsoidal_2_1, axial 450 30/0, 12, set_in, 0, pad, WN",
        "asme_fd, axial 300 -30/25, 12, set_in, 0, bare, WN",
        "hemispherical, normal 300 0/40, 2, set_on, 0, pad, weld-end",
        "CH, axial 300 20/25, 2, set_in, 150, bare, WN",
        "FC, axial 0 45/0, 12, set_in, 0, pad, WN",
    ]
    .iter()
    .filter_map(|what| try_one(what))
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "every combination, 840 vessels: about 20 minutes on 4 cores (SWEEP_HOSTS=\"S1 EC\" for some hosts, SWEEP_FRAMES=/ for the leaning ones)"]
fn sweep_every_combination() {
    let hosts = std::env::var("SWEEP_HOSTS").unwrap_or("S1 CO CB EC ellipsoidal_2_1 asme_fd hemispherical CH FC".into());
    let some = std::env::var("SWEEP_FRAMES").unwrap_or_default();
    let (mut n, mut bad) = (0, Vec::new());
    for host in hosts.split(' ') {
        let on_shell = matches!(host, "S1" | "CO" | "CB" | "EC");
        for frame in if on_shell { &SHELL_FRAMES[..] } else { &HEAD_FRAMES[..] } {
            if !frame.contains(&some) {
                continue;
            }
            for nps in ["2", "12", "24"] {
                // A 24" neck offset this far leaves the shell; slanted down, it is longer than the cone.
                if nps == "24" && (matches!(*frame, "hillside" | "tangential") || *frame == "tilt-30" && host != "S1") {
                    continue;
                }
                // Leaning, a 24" one leaves most hosts, and these run into the wall inside: they are refused.
                let refused = matches!(
                    (host, *frame, nps),
                    ("CH", "axial 0 45/0" | "axial 300 -30/25", _) | ("CH", "normal 300 0/40", "12") | ("hemispherical", "axial 300 -30/25", "12")
                );
                if refused || nps == "24" && frame.contains('/') {
                    continue;
                }
                for (attach, inside) in [("set_in", 0), ("set_in", 5), ("set_in", 150), ("set_on", 0)] {
                    for pad in ["bare", "pad"] {
                        // The ends take turns, with and without a pad: a flange is a body of its own.
                        let end = if (n / 2 + n) % 2 == 0 { "WN" } else { "weld-end" };
                        n += 1;
                        bad.extend(try_one(&format!("{host}, {frame}, {nps}, {attach}, {inside}, {pad}, {end}")));
                    }
                }
            }
        }
    }
    println!("{} of {n} bad", bad.len());
    assert!(bad.is_empty(), "{} of {n}:\n{}", bad.len(), bad.join("\n"));
}

/// A nozzle moved from the shell to a head and back gets a frame its host takes; a new one whose
/// flange would sink into the shell at the default projection starts longer.
#[test]
fn a_nozzle_fits_the_host_it_is_put_on() {
    solidcraft_engine::cmd::triya_extra::register(triya_vessel::COMMANDS).unwrap();
    let mut s = Session::default();
    s.execute("vessel.new", &json!({"doc": every_host("FC").0})).unwrap();
    let field = |r: &Value, k: &str| r["doc"]["attachments"][0][k].clone();
    let r = s.execute("vessel.place", &json!({"kind": "nozzle", "at": {"host": "S1", "from_host_mm": 700, "angle_deg": 30}})).unwrap();
    assert_eq!(field(&r, "projection"), json!({"from": "od", "mm": 200.0}));
    let r = s.execute("vessel.move", &json!({"ids": "N1", "to": {"host": "HD"}})).unwrap();
    assert_eq!(field(&r, "frame")["type"], "parallel_to_axis");
    let r = s.execute("vessel.move", &json!({"ids": "N1", "to": {"host": "S1", "from_host_mm": 700}})).unwrap();
    assert_eq!(field(&r, "frame")["type"], "radial");
    // A ray onto the cover.
    let r = s.execute("vessel.place", &json!({"kind": "nozzle", "ray": {"origin": [300, 0, 9000], "dir": [0, 0, -1]}})).unwrap();
    assert_eq!((&r["host"], &r["attachment"]["frame"]), (&json!("HD"), &json!({"type": "parallel_to_axis", "radius_mm": 300.0})));
    let steep = json!({"kind": "nozzle", "attachment": {"host": "S1", "nps": "12", "frame": {"type": "tilted", "tilt_deg": 45}}});
    let r = s.execute("vessel.place", &steep).unwrap();
    let mm = r["attachment"]["projection"]["mm"].as_f64().unwrap();
    assert!(mm > 200.0 && mm < 600.0, "{mm}");
}
