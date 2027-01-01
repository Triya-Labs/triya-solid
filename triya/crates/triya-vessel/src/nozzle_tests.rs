// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Nozzle frames and the reference volume, without the kernel (T3.3), and the samples' nozzles
//! clear of their shell and coils.

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use triya_shapes::solid::{Envelope, Solid, distance, envelope_distance, ring};
use triya_stdlib::TableSet;

use crate::eval::{self, Profile};
use crate::model::{Attachment, AttachmentKind, AxialRef, Global, Orientation, ProjectionFrom, VesselDoc};
use crate::nozzle::{self, NozzleGeom, V3, add, azimuth, default_projection_mm, dot, mul, norm, perpendiculars, sub, surface_at, vessel_axis};
use crate::samples::{SAMPLES, sample};
use crate::shapes::envelopes;

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn near(a: V3, b: V3) -> bool {
    norm(sub(a, b)) < 1e-9
}

fn global(v: Value) -> Global {
    serde_json::from_value(v).unwrap()
}

#[test]
fn azimuths_follow_the_angle_convention() {
    let g = Global::default();
    assert!(near(azimuth(&g, 0.0), [0.0, 1.0, 0.0]), "0° is plant north (+Y)");
    assert!(near(azimuth(&g, 90.0), [1.0, 0.0, 0.0]), "clockwise looking down: 90° is +X");
    assert!(near(azimuth(&g, 180.0), [0.0, -1.0, 0.0]));
    let ccw = global(json!({"angle_sense": "counterclockwise_from_above"}));
    assert!(near(azimuth(&ccw, 90.0), [-1.0, 0.0, 0.0]));
    let px = global(json!({"angle_zero": "plus_x"}));
    assert!(near(azimuth(&px, 0.0), [1.0, 0.0, 0.0]) && near(azimuth(&px, 90.0), [0.0, -1.0, 0.0]));
    let h = global(json!({"orientation": "horizontal"}));
    assert!(near(azimuth(&h, 0.0), [0.0, 0.0, 1.0]), "horizontal: 0° at the top");
    assert!(near(azimuth(&h, 90.0), [0.0, -1.0, 0.0]), "clockwise looking from the left end: 90° is −Y");
    assert!(near(azimuth(&h, 270.0), [0.0, 1.0, 0.0]));
}

/// A 1600 ID × 12 shell (3000 long) with a 2:1 head on top (sf 40) and on the bottom.
fn doc_with(attachments: Vec<Value>, orientation: &str) -> VesselDoc {
    VesselDoc::from_value(&json!({
        "schema": "triya.vessel/0.1", "id": "T",
        "global": {"orientation": orientation, "datum": if orientation == "horizontal" { "left_tl" } else { "bottom_tl" }},
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1600, "thickness_mm": 12, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12},
            {"id": "H1", "kind": "head", "preset": "asme_fd", "thickness_mm": 12, "straight_flange_mm": 40}
        ],
        "attachments": attachments,
    }))
    .unwrap()
}

fn nozzle_json(id: &str, host: &str, frame: Value, nps: &str, sch: &str, projection: Value) -> Value {
    json!({"id": id, "kind": "nozzle", "host": host, "axial": {"ref": "datum", "mm": 1500}, "angle_deg": 90, "frame": frame,
        "nps": nps, "schedule": sch, "projection": projection})
}

fn resolved(doc: &VesselDoc) -> Vec<NozzleGeom> {
    let r = eval::resolve(doc).unwrap();
    let t = TableSet::embedded().unwrap();
    doc.attachments.iter().map(|a: &Attachment| nozzle::resolve(doc, &r, a, &t).unwrap_or_else(|e| panic!("{}: {e}", a.id))).collect()
}

#[test]
fn cylinder_frames_meet_the_shell_where_the_geometry_says() {
    let (ri, ro) = (800.0f64, 812.0f64);
    let doc = doc_with(
        vec![
            nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "STD", json!({"from": "cl", "mm": 1100})),
            nozzle_json("N2", "S1", json!({"type": "hillside", "offset_mm": 300}), "3", "XS", json!({"from": "od", "mm": 200})),
            nozzle_json("N3", "S1", json!({"type": "tangential"}), "2", "80", json!({"from": "od", "mm": 150})),
            nozzle_json("N4", "S1", json!({"type": "tilted", "tilt_deg": 15}), "2", "XS", json!({"from": "od", "mm": 200})),
        ],
        "vertical",
    );
    let n = resolved(&doc);
    // Radial at 90° (+X), elevation 1500 from the bottom TL.
    let f = n[0].frame;
    assert!(near(f.dir, [1.0, 0.0, 0.0]) && near(f.origin, [0.0, 0.0, 1500.0]));
    assert!(close(f.s_inner, ri, 1e-6) && close(f.s_outer, ro, 1e-6), "{f:?}");
    assert!(close(n[0].s_face, 1100.0, 1e-9) && close(n[0].neck_od, 168.3, 1e-9) && close(n[0].neck_wall, 7.11, 1e-9));
    // Hillside: offset along the tangent (+X × … at 90° is −Y? t = axis × u = Z × X = +Y).
    let f = n[1].frame;
    assert!(near(f.origin, [0.0, 300.0, 1500.0]), "{:?}", f.origin);
    assert!(close(f.s_outer, (ro * ro - 300.0f64.det_powi(2)).sqrt(), 1e-6));
    assert!(close(n[1].s_face, f.s_outer + 200.0, 1e-9));
    // Tangential: the neck's outside flush with the inside surface.
    let e = ri - 60.3 / 2.0;
    let f = n[2].frame;
    assert!(close(dot(f.origin, [0.0, 1.0, 0.0]), e, 1e-9));
    assert!(close(f.s_inner, (ri * ri - e * e).sqrt(), 1e-6) && close(f.s_outer, (ro * ro - e * e).sqrt(), 1e-6));
    // Tilted 15° up: through the outside surface at the elevation.
    let f = n[3].frame;
    let c = 15f64.to_radians();
    assert!(near(f.dir, [c.det_cos(), 0.0, c.det_sin()]));
    assert!(close(f.s_outer, ro / c.det_cos(), 1e-6), "{} vs {}", f.s_outer, ro / c.det_cos());
    assert!(near(f.at(f.s_outer), [ro, 0.0, 1500.0]));
    assert!(close(f.s_inner, ri / c.det_cos(), 1e-6));
}

#[test]
fn head_frames_meet_the_head_where_the_geometry_says() {
    let doc = doc_with(
        vec![
            // On the bottom 2:1 head (crown down), normal to it at 400 from the axis.
            json!({"id": "N5", "kind": "nozzle", "host": "H0", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 270,
                "frame": {"type": "head_radial_at_r", "radius_mm": 400}, "nps": "2", "schedule": "XS", "projection": {"from": "od", "mm": 200}}),
            // On the top F&D head, parallel to the axis at 600.
            json!({"id": "M1", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 180,
                "frame": {"type": "parallel_to_axis", "radius_mm": 400}, "nps": "24", "schedule": "STD", "projection": {"from": "cl", "mm": 900}}),
            json!({"id": "N6", "kind": "nozzle", "host": "H0", "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 0,
                "frame": {"type": "parallel_to_axis", "radius_mm": 300}, "nps": "2", "schedule": "XS", "projection": {"from": "od", "mm": 150}}),
        ],
        "vertical",
    );
    let r = eval::resolve(&doc).unwrap();
    let n = resolved(&doc);
    // Bottom head: TL at the datum (z = 0), dish 400 deep downward; outside ellipse 812 × 412.
    let (a, b) = (812.0f64, 412.0f64);
    let f = n[0].frame;
    let p = f.at(0.0);
    assert!(near(p, [-400.0, 0.0, p[2]]), "270° is −X: {p:?}");
    let w = b * (1.0 - (400.0 / a).det_powi(2)).sqrt();
    assert!(close(p[2], -w, 1e-6), "{} vs {}", p[2], -w);
    // The ellipse's outward normal (ρ/a², w/b²), pointing down and out.
    let (nr, nz) = (400.0 / (a * a), w / (b * b));
    let k = nr.det_hypot(nz);
    assert!(norm(sub(f.dir, [-nr / k, 0.0, -nz / k])) < 1e-5, "{:?}", f.dir);
    // The inside surface along the normal: about one wall in (a normal offset is exactly t only
    // for a true offset surface; Triya's outside ellipse is R + t, D/4 + t).
    assert!(f.s_inner < 0.0 && f.s_inner > -14.0, "{}", f.s_inner);
    // Parallel to the axis on the bottom head: straight down at 300 from the axis.
    let f = n[2].frame;
    assert!(near(f.dir, [0.0, 0.0, -1.0]) && near(f.origin, [0.0, 300.0, 0.0]));
    assert!(close(f.s_outer, b * (1.0 - (300.0 / a).det_powi(2)).sqrt(), 1e-6));
    assert!(close(f.s_inner, 400.0 * (1.0 - (300.0f64 / 800.0).det_powi(2)).sqrt(), 1e-6));
    // F&D top head: crown L = 1600, knuckle r = 96; at 400 from the axis we are on the crown.
    let top = r.station("H1").unwrap();
    let tl = top.tl.unwrap();
    let f = n[1].frame;
    assert!(near(f.dir, [0.0, 0.0, 1.0]) && near(f.origin, [0.0, -400.0, tl]), "{f:?}");
    let c = ((1600.0f64 - 96.0).det_powi(2) - (800.0f64 - 96.0).det_powi(2)).sqrt();
    assert!(close(f.s_inner, (1600.0f64.det_powi(2) - 400.0f64.det_powi(2)).sqrt() - c, 1e-6), "{}", f.s_inner);
    assert!(close(f.s_outer, (1612.0f64.det_powi(2) - 400.0f64.det_powi(2)).sqrt() - c, 1e-6));
    assert!(close(n[1].s_face, 900.0, 1e-9), "cl on a head is from its tangent line");
}

#[test]
fn horizontal_vessels_put_0_degrees_on_top() {
    let doc = doc_with(vec![nozzle_json("N1", "S1", json!({"type": "radial"}), "4", "STD", json!({"from": "od", "mm": 150}))], "horizontal");
    let mut doc = doc;
    doc.attachments[0].angle_deg = 0.0;
    let n = resolved(&doc);
    assert!(near(n[0].frame.dir, [0.0, 0.0, 1.0]) && near(n[0].frame.origin, [1500.0, 0.0, 0.0]));
    assert!(doc.global.orientation == Orientation::Horizontal);
}

#[test]
fn nozzles_that_cannot_be_placed_are_errors() {
    let bad = |a: Value| {
        let doc = doc_with(vec![a], "vertical");
        let r = eval::resolve(&doc).unwrap();
        nozzle::resolve(&doc, &r, &doc.attachments[0], &TableSet::embedded().unwrap()).is_err()
    };
    assert!(bad(nozzle_json("N1", "S1", json!({"type": "hillside", "offset_mm": 790}), "6", "STD", json!({"from": "od", "mm": 150}))));
    assert!(bad(nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "STD", json!({"from": "cl", "mm": 700}))), "face inside the shell");
    assert!(bad(nozzle_json("N1", "S1", json!({"type": "radial"}), "7", "STD", json!({"from": "od", "mm": 150}))), "no NPS 7 pipe");
    assert!(bad(nozzle_json("N1", "H0", json!({"type": "radial"}), "2", "STD", json!({"from": "od", "mm": 150}))), "radial on a head");
    assert!(bad(nozzle_json("N1", "S1", json!({"type": "parallel_to_axis", "radius_mm": 200}), "2", "STD", json!({"from": "od", "mm": 150}))));
    let mut off_end = nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "STD", json!({"from": "od", "mm": 150}));
    off_end["axial"]["mm"] = json!(3010);
    assert!(bad(off_end), "runs off the end of its course");
    assert!(
        bad(
            json!({"id": "N1", "kind": "nozzle", "host": "H1", "axial": {"ref": "host_from", "mm": 0}, "frame": {"type": "parallel_to_axis", "radius_mm": 780},
        "nps": "2", "schedule": "XS", "projection": {"from": "od", "mm": 150}})
        ),
        "leaves the dish"
    );
}

#[test]
fn the_reference_volume_of_a_radial_nozzle_matches_the_hand_quadrature() {
    // 6" STD (168.3 × 7.11) set in a 1600 × 12 shell, face 1100 from the centreline; the same
    // integral computed separately: neck outside the shell minus the bore through the wall.
    let doc = doc_with(vec![nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "STD", json!({"from": "cl", "mm": 1100}))], "vertical");
    let r = eval::resolve(&doc).unwrap();
    let n = resolved(&doc);
    let v = nozzle::expected_change(&doc.global, r.station("S1").unwrap(), &n[0], 300).unwrap();
    let (a, b) = (84.15f64, 77.04f64);
    let m = 1200;
    let h = 2.0 * a / m as f64;
    let mut exact = 0.0;
    for i in 0..m {
        for j in 0..m {
            let (y, z) = (-a + (i as f64 + 0.5) * h, -a + (j as f64 + 0.5) * h);
            let rr = y * y + z * z;
            if rr > a * a {
                continue;
            }
            let (xo, xi) = ((812.0f64 * 812.0 - y * y).sqrt(), (800.0f64 * 800.0 - y * y).sqrt());
            exact += if rr < b * b { -(xo - xi) } else { 1100.0 - xo } * h * h;
        }
    }
    assert!((v - exact).abs() < 2e-3 * exact.abs(), "{v:.0} vs {exact:.0}");
}

#[test]
fn a_pad_adds_its_conforming_plate() {
    let mut a = nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "STD", json!({"from": "cl", "mm": 1100}));
    let plain = doc_with(vec![a.clone()], "vertical");
    a["pad"] = json!({"width_mm": 50, "thickness_mm": 12});
    let padded = doc_with(vec![a], "vertical");
    let r = eval::resolve(&plain).unwrap();
    let host = r.station("S1").unwrap();
    let v0 = nozzle::expected_change(&plain.global, host, &resolved(&plain)[0], 300).unwrap();
    let v1 = nozzle::expected_change(&padded.global, host, &resolved(&padded)[0], 300).unwrap();
    // The pad: the band 812 … 824 inside the 268.3 circle, less the neck's 168.3 circle.
    let ring = |rad: f64| {
        let m = 1200;
        let h = 2.0 * rad / m as f64;
        let mut s = 0.0;
        for i in 0..m {
            for j in 0..m {
                let (y, z) = (-rad + (i as f64 + 0.5) * h, -rad + (j as f64 + 0.5) * h);
                if y * y + z * z <= rad * rad {
                    s += ((824.0f64 * 824.0 - y * y).sqrt() - (812.0f64 * 812.0 - y * y).sqrt()) * h * h;
                }
            }
        }
        s
    };
    let pad = ring(134.15) - ring(84.15);
    assert!(((v1 - v0) - pad).abs() < 3e-3 * pad, "{:.0} vs {pad:.0}", v1 - v0);
}

/// Every nozzle flange of a sample stands clear of its shell or head, with room to draw a
/// stud out of its back, and a limpet coil passes every other attachment on its shell. (Sample
/// vessel A's tangential N3 had its flange 16 mm in the shell, and its coil ran through N1.)
#[test]
fn the_samples_flanges_clear_the_shell_and_the_coils_clear_the_nozzles() {
    let tables = TableSet::embedded().unwrap();
    let (mut flanges, mut coils) = (0, 0);
    let mut wrong = Vec::new();
    for (id, _) in SAMPLES {
        let doc = sample(id).unwrap().unwrap();
        let r = eval::resolve_with(&doc, &tables).unwrap();
        let ax = vessel_axis(doc.global.orientation);
        let is_nozzle = |a: &&Attachment| matches!(a.kind, AttachmentKind::Nozzle { .. });
        let nozzles: Vec<NozzleGeom> = doc.attachments.iter().filter(is_nozzle).map(|a| nozzle::resolve(&doc, &r, a, &tables).unwrap()).collect();
        for g in &nozzles {
            let host = r.station(&g.host).unwrap();
            let Some(fl) = g.flange else { continue };
            let back = g.frame.at(fl.ring(g.s_face).1);
            let gap = if host.profile == Profile::Straight {
                let shell = Solid::Cylinder {
                    a: add(host.axis_offset, mul(ax, host.z_from)),
                    b: add(host.axis_offset, mul(ax, host.z_to)),
                    r: host.r_from + host.thickness,
                };
                distance(&shell, &Solid::Cylinder { a: back, b: g.frame.at(g.s_face), r: fl.od / 2.0 })
            } else {
                // On a head: the back's edge, all round.
                let (e1, e2) = perpendiculars(g.frame.dir);
                let edge = |k: u32| {
                    let th = f64::from(k).to_radians();
                    let p = add(back, add(mul(e1, fl.od / 2.0 * th.det_cos()), mul(e2, fl.od / 2.0 * th.det_sin())));
                    surface_at(host, ax, p, host.thickness).unwrap()
                };
                (0..360).step_by(5).map(edge).fold(f64::INFINITY, f64::min)
            };
            if gap < 40.0 {
                wrong.push(format!("{id} {}: its flange is {gap:.1} mm from the shell", g.id));
            }
            flanges += 1;
        }
        for a in &doc.attachments {
            let AttachmentKind::LimpetCoil { pipe_nps, schedule, pitch_mm, turns: Some(turns), .. } = &a.kind else { continue };
            let host = r.station(&a.host).unwrap();
            let z0 = a.axial.mm + if a.axial.reference == AxialRef::HostFrom { host.z_from } else { 0.0 };
            let (ro, pipe) = (host.r_from + host.thickness, tables.pipe(pipe_nps, schedule).unwrap().od / 2.0);
            // The band the turns lie in: no attachment stands between two turns.
            let band = Envelope { id: a.id.clone(), solids: ring(ax, z0 - pipe, z0 + turns * pitch_mm + pipe, ro, ro + pipe, 72) };
            for e in envelopes(&doc, &r, &nozzles, &tables).0.iter().filter(|e| e.id != a.id) {
                let gap = envelope_distance(&band, e);
                if gap < 10.0 {
                    wrong.push(format!("{id} {}: its coil is {gap:.1} mm from {}", a.id, e.id));
                }
            }
            coils += 1;
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(flanges > 20 && coils > 0, "{flanges} flanges, {coils} coils");
}

/// Shubham's rule: 200 mm below NPS 20, 250 mm from NPS 20 up, from the outside of the shell.
#[test]
fn the_default_projection_follows_the_size() {
    for (nps, mm) in
        [("1/2", 200.0), ("1-1/2", 200.0), ("2 1/2", 200.0), ("18", 200.0), ("20", 250.0), ("24", 250.0), ("48", 250.0), ("", 200.0), ("x/0", 200.0)]
    {
        assert_eq!(default_projection_mm(nps), mm, "NPS {nps}");
    }
}

/// Every template and sample shows it, measured from the outside of the shell or head (or from
/// the insulation); an exchanger's nozzles may stand further out, past its girth flanges.
#[test]
fn templates_and_samples_have_the_default_projection() {
    let mut seen = 0;
    let templates = crate::place::TEMPLATES.iter().map(|(id, text)| (*id, *text));
    for (id, text) in templates.chain(SAMPLES) {
        let doc = VesselDoc::from_json(text).unwrap();
        for a in &doc.attachments {
            let AttachmentKind::Nozzle { nps, projection, .. } = &a.kind else { continue };
            seen += 1;
            assert_ne!(projection.from, ProjectionFrom::Cl, "{id} {}", a.id);
            let want = match (id, a.id.as_str()) {
                // Tangential: at 200 its flange would stand against the shell.
                ("vessel-a", "N3") => 300.0,
                // The agitator's: its flange clears the manhole's beside it.
                ("jacketed-reactor", "N1") => 300.0,
                // To the corner of its elbow: one clears the head and has a branch, one the pad.
                ("nozzles", "N1") => 450.0,
                ("nozzles", "N6") => 500.0,
                // Tangential, as vessel A's N3.
                ("nozzles", "N4") => 300.0,
                // No neck to stand out with: a studding outlet, half couplings, an elliptical
                // manway's ring.
                ("nozzles", "N5") => 90.0,
                ("nozzles", "N10" | "N11") => 42.0,
                ("nozzles", "M2") => 150.0,
                _ => default_projection_mm(nps),
            };
            assert!(projection.mm == want || doc.exchanger.is_some() && projection.mm > want, "{id} {}: {} mm", a.id, projection.mm);
        }
    }
    assert!(seen > 60, "{seen}");
}

#[test]
fn a_weld_bevel_follows_b16_25() {
    let prep = crate::model::WeldPrep::default();
    // 6 in Sch 40: 7.11 wall, a plain 37.5° V down to a 1.6 land.
    let b = crate::nozzle::Bevel::new(&prep, 77.03, 84.14).unwrap();
    assert!(close(b.depth(), (7.11 - 1.6) * 37.5f64.to_radians().det_tan(), 1e-9), "{b:?}");
    assert!(close(b.radius(0.0).unwrap(), 78.63, 1e-9));
    assert_eq!(b.radius(b.depth() + 0.1), None);
    // A 30 wall: 37.5° to 19 from the bore, then 10°.
    let b = crate::nozzle::Bevel::new(&prep, 80.0, 110.0).unwrap();
    assert_eq!(b.outline.len(), 3);
    assert!(close(b.depth(), 17.4 * 37.5f64.to_radians().det_tan() + 11.0 * 10f64.to_radians().det_tan(), 1e-9), "{b:?}");
    assert!(crate::nozzle::Bevel::new(&prep, 80.0, 82.0).is_none());
}

#[test]
fn the_bolt_holes_are_where_the_flange_says() {
    // A radial nozzle at 90°: east, its flange seen from the east. The vessel's axis is up.
    let first = |holes: Value| {
        let mut n = nozzle_json("N1", "S1", json!({"type": "radial"}), "4", "STD", json!({"from": "od", "mm": 200}));
        n["flange"] = json!({"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf", "holes": holes});
        let doc = doc_with(vec![n], "vertical");
        let g = resolved(&doc).remove(0);
        let calls = crate::nozzle::flange_calls(&doc.global, &g, crate::nozzle::BoltHoles::Each);
        let bases: Vec<V3> =
            calls.iter().filter(|c| c.id == "solid.cylinder").map(|c| serde_json::from_value(c.params["base"].clone()).unwrap()).collect();
        assert_eq!(bases.len(), 8);
        let up = bases[0][2] - g.frame.origin[2];
        let left = g.frame.origin[1] - bases[0][1];
        // From straight up, counter-clockwise seen from outside: to the left, south.
        (left.det_atan2(up).to_degrees(), up.det_hypot(left))
    };
    for (holes, deg) in [(json!({"at": "straddle"}), 22.5), (json!({"at": "on_centreline"}), 0.0), (json!({"at": "turned", "deg": -10}), 12.5)] {
        let (a, r) = first(holes.clone());
        assert!(close(a, deg, 1e-6), "{holes}: {a}");
        assert!(close(r, 190.5 / 2.0, 1e-6));
    }
}

#[test]
fn what_a_nozzle_cannot_have_is_an_error() {
    let with = |extra: Value| {
        let mut n = nozzle_json("N1", "S1", json!({"type": "radial"}), "4", "STD", json!({"from": "od", "mm": 200}));
        for (k, v) in extra.as_object().unwrap() {
            n[k] = v.clone();
        }
        let a: crate::model::Attachment = serde_json::from_value(n).unwrap();
        a.validate()
    };
    let flange = json!({"standard": "B16.5", "class": 150, "type": "wn"});
    assert!(with(json!({"flange": flange, "blind_cover": true})).is_ok());
    assert!(with(json!({"weld_prep": {}})).is_ok());
    // What a nozzle can have comes back as it was written.
    let n = json!({"flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf", "holes": {"at": "turned", "deg": 5.0}},
        "blind_cover": true, "pad": {"width_mm": 60.0, "thickness_mm": 10.0, "halves": true, "tell_tale_mm": 11.0}});
    let mut a = nozzle_json("N1", "S1", json!({"type": "radial"}), "4", "STD", json!({"from": "od", "mm": 200}));
    for (k, v) in n.as_object().unwrap() {
        a[k] = v.clone();
    }
    let back = serde_json::to_value(serde_json::from_value::<crate::model::Attachment>(a).unwrap()).unwrap();
    for (k, v) in n.as_object().unwrap() {
        assert_eq!(back[k], *v);
    }
    for bad in [
        json!({"blind_cover": true}),
        json!({"flange": flange, "weld_prep": {}}),
        json!({"weld_prep": {"angle_deg": 90}}),
        json!({"weld_prep": {"land_mm": -1}}),
        json!({"pad": {"width_mm": 10, "thickness_mm": 10, "tell_tale_mm": 11}}),
        json!({"pad": {"width_mm": 2, "thickness_mm": 10, "halves": true}}),
    ] {
        assert!(with(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn a_fitting_starts_at_its_tables_length() {
    let tables = triya_stdlib::TableSet::embedded().unwrap();
    let start = |fitting: Value, attach: &str| {
        let mut n = nozzle_json("N1", "S1", json!({"type": "radial"}), "1", "STD", json!({"from": "od", "mm": 0}));
        n["fitting"] = fitting;
        n["attach"] = json!(attach);
        let doc = doc_with(vec![n], "vertical");
        let r = crate::eval::resolve(&doc).unwrap();
        crate::nozzle::start_projection(&doc, &r, &doc.attachments[0], &tables).mm
    };
    let row = tables.coupling("1", "3000").unwrap();
    assert!(close(start(json!({"type": "coupling", "class": 3000}), "set_on"), row.half_length(), 0.051));
    assert!(start(json!({"type": "coupling", "class": 3000, "full": true}), "set_in") < row.full_length());
    assert!(close(start(json!({"type": "outlet"}), "set_on"), tables.outlet("1", "STD").unwrap().height, 0.051));
}

/// A nozzle that turns outside: the corner where its projection says, the elbow of its radius
/// between neck and run, the run's end `run_mm` on.
#[test]
fn an_elbow_outside_turns_at_its_corner() {
    let mut n = nozzle_json("N1", "S1", json!({"type": "radial"}), "6", "40", json!({"from": "od", "mm": 500}));
    n["outside_elbow"] = json!({"turn": "down", "run_mm": 700});
    let mut m = n.clone();
    (m["id"], m["angle_deg"]) = (json!("N2"), json!(200));
    m["outside_elbow"] = json!({"turn": "clockwise", "angle_deg": 45, "short_radius": true, "run_mm": 400});
    let doc = doc_with(vec![n, m], "vertical");
    let g = resolved(&doc);
    let b = g[0].bend.as_ref().unwrap();
    // 90° is +X; long radius: 1.5 × 6 in, a right angle's tangent is the radius.
    assert!(close(b.radius, 228.6, 1e-9) && close(b.tangent, 228.6, 1e-9), "{b:?}");
    assert!(near(g[0].frame.at(b.s_corner), [812.0 + 500.0, 0.0, 1500.0]), "{b:?}");
    assert!(close(g[0].s_neck_end, b.s_corner - b.tangent, 1e-9) && g[0].flange.is_none());
    assert!(norm(sub(b.tip.frame.at(b.tip.s_face), [1312.0, 0.0, 800.0])) < 1e-6, "{:?}", b.tip.frame);
    let walls = [g[0].pipe_od, g[0].neck_id()];
    let parts = crate::bend::parts(&doc.global, &g[0]);
    let elbow = std::f64::consts::FRAC_PI_2 * 228.6 * std::f64::consts::PI / 4.0 * (walls[0] * walls[0] - walls[1] * walls[1]);
    assert!(close(parts[0].volume, elbow, 1e-6 * elbow) && parts.len() == 2, "{parts:?}");
    // 45° clockwise from 200°, seen from above.
    let b = g[1].bend.as_ref().unwrap();
    assert!(close(b.radius, 152.4, 1e-9) && close(b.tangent, 152.4 * (std::f64::consts::FRAC_PI_4 / 2.0).det_tan(), 1e-9));
    assert!(norm(sub(b.tip.frame.dir, azimuth(&doc.global, 245.0))) < 1e-9, "{:?}", b.tip.frame.dir);
}

/// A nozzle on a nozzle stands on that one's pipe, about its own axis; on an elbow's run, along it.
#[test]
fn a_nozzle_stands_on_a_nozzle() {
    let child = |id: &str, host: &str, mm: f64, angle: f64| {
        json!({"id": id, "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": mm}, "angle_deg": angle, "frame": {"type": "radial"},
            "nps": "2", "schedule": "80", "projection": {"from": "od", "mm": 100}})
    };
    let mut bent = nozzle_json("N2", "S1", json!({"type": "radial"}), "6", "40", json!({"from": "od", "mm": 500}));
    (bent["angle_deg"], bent["outside_elbow"]) = (json!(0), json!({"turn": "down", "run_mm": 700}));
    let doc = doc_with(
        vec![
            nozzle_json("N1", "S1", json!({"type": "radial"}), "12", "STD", json!({"from": "od", "mm": 400})),
            child("V1", "N1", 200.0, 0.0),
            child("D1", "N1", 200.0, 180.0),
            bent,
            child("T1", "N2", 100.0, 0.0),
        ],
        "vertical",
    );
    let g = resolved(&doc);
    let ro = g[0].neck_od / 2.0;
    // Up and down off a level 12 in neck, 200 from the shell.
    assert!(norm(sub(g[1].frame.at(g[1].s_face), [812.0 + 200.0, 0.0, 1500.0 + ro + 100.0])) < 1e-6, "{:?}", g[1].frame);
    assert!(norm(sub(g[2].frame.at(g[2].s_face), [812.0 + 200.0, 0.0, 1500.0 - ro - 100.0])) < 1e-6, "{:?}", g[2].frame);
    // Off the upright run at 0° (plant north), 100 below the elbow's end.
    let at = g[4].frame.at(g[4].s_face);
    assert!(norm(sub(at, [0.0, 812.0 + 500.0 + g[3].neck_od / 2.0 + 100.0, 1500.0 - 228.6 - 100.0])) < 1e-6, "{at:?}");
    // Not two deep, and nothing but a nozzle.
    for (id, host) in [("X", "V1"), ("X", "X")] {
        let mut v = doc.to_value().unwrap();
        v["attachments"].as_array_mut().unwrap().push(child(id, host, 10.0, 0.0));
        assert!(VesselDoc::from_value(&v).is_err(), "{id} on {host}");
    }
}

/// An elliptical neck through a nearly flat wall adds its ring outside and takes its opening out.
#[test]
fn an_elliptical_neck_measures_as_its_ellipses() {
    let doc = VesselDoc::from_value(&json!({
        "schema": "triya.vessel/0.1", "id": "T",
        "elements": [{"id": "S1", "kind": "cylinder", "length_mm": 3000, "diameter_mm": 60000, "thickness_mm": 12}],
        "attachments": [{"id": "M1", "kind": "nozzle", "host": "S1", "axial": {"ref": "datum", "mm": 1500}, "angle_deg": 90, "frame": {"type": "radial"},
            "nps": "16", "neck_type": "rolled", "neck_thk_mm": 12, "oval": {"long_mm": 406, "short_mm": 305}, "projection": {"from": "od", "mm": 150}}]
    }))
    .unwrap();
    let g = &resolved(&doc)[0];
    // The long side lies round the shell, the same wall all the way.
    assert!(close(dot(g.oval.unwrap().long, [0.0, 1.0, 0.0]).abs(), 1.0, 1e-9));
    assert!(close(g.neck_id(), 406.0, 1e-9) && close(g.neck_od, 430.0, 1e-9));
    let (opening, outside) = (std::f64::consts::PI * 203.0 * 152.5, std::f64::consts::PI * 215.0 * 164.5);
    let r = eval::resolve(&doc).unwrap();
    let dv = nozzle::expected_change(&doc.global, r.station("S1").unwrap(), g, 64).unwrap();
    // The shell falls away under the neck by y²/D: the ring reaches down to it.
    let fall = |a: f64, b: f64| std::f64::consts::PI * a * a * a * b / 4.0 / 60024.0;
    let want = (outside - opening) * 150.0 + fall(215.0, 164.5) - fall(203.0, 152.5) - opening * 12.0;
    assert!(close(dv, want, 1e-4 * want.abs()), "{dv} {want}");
}

fn leaning(mut n: Value, tilt: f64, side: f64) -> Value {
    n["lean"] = json!({"tilt_deg": tilt, "side_deg": side});
    n
}

/// The angle `d` shows from `from` toward `to`, seen square to both.
fn seen(d: V3, from: V3, to: V3) -> f64 {
    dot(d, to).det_atan2(dot(d, from)).to_degrees()
}

#[test]
fn a_nozzle_leans_by_the_angles_its_views_show_about_where_it_leaves_the_shell() {
    let on = |frame: Value| nozzle_json("N1", "S1", frame, "3", "XS", json!({"from": "od", "mm": 400}));
    // At 90° on a vertical vessel: out is +X, the offset's side +Y, the vessel's end up.
    let (out, side, up) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    for (frame, offset) in [
        (json!({"type": "radial"}), 0.0),
        (json!({"type": "square_to_wall"}), 0.0),
        (json!({"type": "hillside", "offset_mm": 300}), 300.0),
        (json!({"type": "hillside", "offset_mm": -300}), -300.0),
    ] {
        for (tilt, turn) in [(30.0, 0.0), (0.0, 25.0), (-40.0, 20.0), (35.0, -20.0)] {
            let doc = doc_with(vec![leaning(on(frame.clone()), tilt, turn)], "vertical");
            let g = resolved(&doc).remove(0);
            let f = g.frame;
            assert!(close(norm(f.dir), 1.0, 1e-12));
            assert!(close(seen(f.dir, out, up), tilt, 1e-9) && close(seen(f.dir, out, side), turn, 1e-9), "{frame} {tilt}/{turn}: {:?}", f.dir);
            // It turns about where the frame's own axis leaves the shell, which stays.
            let x = (812.0f64.det_powi(2) - offset * offset).sqrt();
            let p = f.at(f.s_outer);
            assert!(norm(sub(p, [x, offset, 1500.0])) < 1e-6, "{frame} {tilt}/{turn}: {p:?}");
            assert!(close(g.s_face - f.s_outer, 400.0, 1e-9));
            // `s = 0` is where it is nearest the vessel's axis.
            let d = |s: f64| f.at(s)[0].det_hypot(f.at(s)[1]);
            assert!(d(0.0) <= d(1.0) && d(0.0) <= d(-1.0), "{frame} {tilt}/{turn}");
        }
    }
    // Along the vessel only, it is the tilted nozzle; a tilted one's own tilt adds up.
    let tilted = resolved(&doc_with(vec![on(json!({"type": "tilted", "tilt_deg": 30}))], "horizontal")).remove(0).frame;
    for n in [leaning(on(json!({"type": "radial"})), 30.0, 0.0), leaning(on(json!({"type": "tilted", "tilt_deg": 10})), 20.0, 0.0)] {
        let f = resolved(&doc_with(vec![n], "horizontal")).remove(0).frame;
        assert!(norm(sub(f.dir, tilted.dir)) < 1e-12 && norm(sub(f.origin, tilted.origin)) < 1e-6, "{f:?} {tilted:?}");
        assert!(close(f.s_inner, tilted.s_inner, 1e-6) && close(f.s_outer, tilted.s_outer, 1e-6));
    }
}

#[test]
fn a_head_nozzle_leans_away_from_the_axis_and_sideways() {
    let on = |host: &str, kind: &str| {
        json!({"id": "N1", "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": 0}, "angle_deg": 90,
            "frame": {"type": kind, "radius_mm": 300}, "nps": "3", "schedule": "XS", "projection": {"from": "od", "mm": 300}})
    };
    for (host, up) in [("H0", [0.0, 0.0, -1.0]), ("H1", [0.0, 0.0, 1.0])] {
        for kind in ["parallel_to_axis", "head_radial_at_r"] {
            let straight = resolved(&doc_with(vec![on(host, kind)], "vertical")).remove(0).frame;
            let lean = |t: f64, s: f64| resolved(&doc_with(vec![leaning(on(host, kind), t, s)], "vertical")).remove(0).frame;
            // 90° is +X: away from the axis.
            let base = seen(straight.dir, up, [1.0, 0.0, 0.0]);
            assert_eq!(kind == "parallel_to_axis", base.abs() < 1e-9);
            for t in [35.0, -25.0] {
                let f = lean(t, 0.0);
                assert!(close(seen(f.dir, up, [1.0, 0.0, 0.0]), base + t, 1e-9) && f.dir[1].abs() < 1e-12, "{host} {kind} {t}: {:?}", f.dir);
                assert!(norm(sub(f.at(f.s_outer), straight.at(straight.s_outer))) < 1e-6);
            }
            let f = lean(0.0, 30.0);
            assert!(close(seen(f.dir, straight.dir, [0.0, 1.0, 0.0]), 30.0, 1e-9), "{:?}", f.dir);
        }
    }
}

#[test]
fn square_to_the_wall_of_a_cone_follows_the_cone() {
    let vessel = |cone: Value| {
        VesselDoc::from_value(&json!({"schema": "triya.vessel/1.0", "id": "T", "elements": [
            {"id": "S1", "kind": "cylinder", "diameter_mm": 1600, "length_mm": 1500, "thickness_mm": 12}, cone,
            {"id": "S2", "kind": "cylinder", "length_mm": 400, "thickness_mm": 12}],
            "attachments": [{"id": "N1", "kind": "nozzle", "host": "CO", "axial": {"ref": "host_from", "mm": 450}, "angle_deg": 60,
                "frame": {"type": "square_to_wall"}, "nps": "4", "schedule": "STD", "projection": {"from": "od", "mm": 200}}]}))
        .unwrap()
    };
    let cone = |more: Value| {
        let mut c = json!({"id": "CO", "kind": "cone", "length_mm": 900, "diameter_large_mm": 1600, "diameter_small_mm": 900, "thickness_mm": 12});
        c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        c
    };
    for (what, more) in [("concentric", json!({})), ("eccentric", json!({"eccentric": {"flat_side_deg": 180}}))] {
        let doc = vessel(cone(more));
        let g = resolved(&doc).remove(0);
        let r = eval::resolve(&doc).unwrap();
        let host = r.station("CO").unwrap();
        let off = nozzle::from_square_deg(&doc.global, host, &g).unwrap();
        assert!(off < 0.01, "{what}: {off}° from square");
        if what == "concentric" {
            let up = seen(g.frame.dir, azimuth(&doc.global, 60.0), [0.0, 0.0, 1.0]);
            assert!(close(up, host.wall_tilt_deg(), 1e-4) && close(up, (350.0f64 / 900.0).det_atan().to_degrees(), 1e-4), "{up}");
        }
    }
}

#[test]
fn a_nozzle_that_leans_out_of_its_wall_is_refused_in_words() {
    let why = |n: Value| {
        let doc = doc_with(vec![n], "vertical");
        let r = eval::resolve(&doc).unwrap();
        nozzle::resolve(&doc, &r, &doc.attachments[0], &TableSet::embedded().unwrap()).unwrap_err().to_string()
    };
    let on = |frame: Value, nps: &str| nozzle_json("N1", "S1", frame, nps, "STD", json!({"from": "od", "mm": 900}));
    // Off to the side, and leaning back over the way it came: past the wall's own slope.
    let e = why(leaning(on(json!({"type": "hillside", "offset_mm": 700}), "3"), 0.0, -75.0));
    assert!(e.contains("lean it less"), "{e}");
    let e = why(leaning(on(json!({"type": "tilted", "tilt_deg": 60}), "3"), 40.0, 0.0));
    assert!(e.contains("the most is 89"), "{e}");
    let v = json!({"schema": "triya.vessel/1.0", "id": "T", "elements": [], "attachments": [leaning(on(json!({"type": "radial"}), "3"), 0.0, 81.0)]});
    assert!(VesselDoc::from_value(&v).unwrap_err().to_string().contains("lean.side_deg"));
    // A nozzle that leans no way says nothing of it.
    let doc = doc_with(vec![on(json!({"type": "radial"}), "3")], "vertical");
    assert!(!doc.to_value().unwrap().to_string().contains("lean"));
}

/// The check of a nozzle's end against the shell, beside the distance between the two solids.
#[test]
fn a_flange_or_its_bolts_at_the_shell_are_found_with_the_projection_that_clears_them() {
    let tables = TableSet::embedded().unwrap();
    let look_at = |flange: &str, frame: Value, mm: f64, clearance: f64| {
        let mut n = nozzle_json("N1", "S1", frame, "4", "STD", json!({"from": "od", "mm": mm}));
        n["flange"] = json!({"standard": "B16.5", "class": 150, "type": flange, "facing": "rf"});
        let doc = doc_with(vec![n], "vertical");
        let r = eval::resolve(&doc).unwrap();
        let g = nozzle::resolve(&doc, &r, &doc.attachments[0], &tables).unwrap();
        let shell = Solid::Cylinder { a: [0.0, 0.0, 0.0], b: [0.0, 0.0, 3000.0], r: 812.0 };
        let f = g.flange.unwrap();
        let (_, back) = f.ring(g.s_face);
        let ring = distance(&shell, &Solid::Cylinder { a: g.frame.at(back), b: g.frame.at(g.s_face), r: f.od / 2.0 });
        (crate::clear::touches(&doc, &r, &doc.attachments[0], &g, clearance), ring, g)
    };
    let look = |frame: Value, mm: f64, clearance: f64| look_at("wn", frame, mm, clearance);
    let tangential = || json!({"type": "tangential"});
    // Short: the flange's rim is in the shell, though its centre is well outside.
    let (t, ring, g) = look(tangential(), 160.0, 0.0);
    let t = t.expect("it touches");
    assert!(ring < 1e-6 && t.distance_mm == 0.0 && t.element == "S1", "{t:?}");
    assert!(g.warnings.iter().any(|w| w.contains("clears it")), "{:?}", g.warnings);
    let clears = t.projection_mm.unwrap();
    assert!(clears % 5.0 == 0.0 && clears > 160.0);
    assert!(look(tangential(), clears, 0.0).0.is_none(), "{clears} does not clear it");
    assert!(look(tangential(), clears - 6.0, 0.0).0.is_some(), "{clears} is more than it needs");
    // A slip-on close in: its ring is clear and the nuts behind it are not.
    let (t, ring, _) = look_at("so", json!({"type": "radial"}), 40.0, 0.0);
    assert!(ring > 3.0 && t.as_ref().is_some_and(|t| t.part == crate::clear::End::Bolts), "{ring}: {t:?}");
    assert!(t.unwrap().text("S1").starts_with("its flange bolts touch S1; a projection of"));
    // The gap itself, where the ring is what is nearest (its bolts are behind it: nearer).
    let (t, ring, _) = look(json!({"type": "radial"}), 200.0, 500.0);
    let t = t.unwrap();
    assert!(t.distance_mm > 0.0 && t.distance_mm < ring && ring - t.distance_mm < 90.0, "{t:?} {ring}");
    assert!(look(json!({"type": "radial"}), 200.0, 25.0).0.is_none());
}

/// A flange can be clear of its own shell and stand against the body flange beside it.
#[test]
fn the_check_looks_at_every_element_and_says_when_no_length_helps() {
    let tables = TableSet::embedded().unwrap();
    let look = |frame: Value, host: &str, mm: f64, z: f64| {
        let doc = VesselDoc::from_value(&json!({"schema": "triya.vessel/1.0", "id": "T", "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 600, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 600, "thickness_mm": 10},
            {"id": "F1", "kind": "body_flange", "thickness_mm": 10, "explicit": {"od_mm": 900, "thickness_mm": 60, "bolt_circle_mm": 850, "bolt_count": 24, "bolt_hole_mm": 26,
                "hub_od_mm": 660, "hub_len_mm": 20}},
            {"id": "S2", "kind": "cylinder", "length_mm": 1000, "thickness_mm": 10}],
            "attachments": [{"id": "N1", "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": z}, "angle_deg": 0, "frame": frame,
                "nps": "4", "schedule": "STD", "projection": {"from": "od", "mm": mm},
                "flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf"}}]}));
        let doc = doc.unwrap();
        let r = eval::resolve(&doc).unwrap();
        let g = nozzle::resolve(&doc, &r, &doc.attachments[0], &tables).unwrap();
        crate::clear::touches(&doc, &r, &doc.attachments[0], &g, 0.0)
    };
    // 100 below the ring's hub, the flange (OD 230) is level with the ring (OD 900): it must clear its rim.
    let t = look(json!({"type": "radial"}), "S1", 120.0, 520.0).expect("it touches the ring");
    assert_eq!(t.element, "F1");
    assert!(look(json!({"type": "radial"}), "S1", t.projection_mm.unwrap(), 520.0).is_none(), "{t:?}");
    assert!(look(json!({"type": "radial"}), "S1", 120.0, 300.0).is_none());
}
