// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Weld beads worked out from the document alone (ADR-0009): every joint of every sample, without
//! the kernel. `tests/nozzles.rs` holds them against built bodies.

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use triya_shapes::bead::sweep;
use triya_stdlib::TableSet;

use crate::eval::{self, Resolved};
use crate::model::{AttachmentKind, VesselDoc};
use crate::nozzle::{self, NozzleGeom, dot, host_axis, mul, norm, sub, surface_at};
use crate::samples::{SAMPLES, sample};
use crate::welds::{Joint, of_nozzle, of_shell};

/// Every nozzle as the build would leave it.
fn nozzles(doc: &VesselDoc, r: &Resolved, tables: &TableSet) -> Vec<NozzleGeom> {
    doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. })).map(|a| nozzle::resolve(doc, r, a, tables).unwrap()).collect()
}

/// The bead goes all the way round the nozzle's axis: no gap over 15° between its sections.
fn all_round(j: &Joint, g: &NozzleGeom) {
    let (e1, e2) = nozzle::perpendiculars(g.frame.dir);
    let mut at: Vec<f64> = j
        .sections
        .iter()
        .map(|s| {
            let q = sub(s.a, g.frame.origin);
            dot(q, e2).det_atan2(dot(q, e1)).to_degrees()
        })
        .collect();
    at.sort_by(f64::total_cmp);
    let wrap = at.first().unwrap() + 360.0 - at.last().unwrap();
    let widest = at.windows(2).map(|w| w[1] - w[0]).fold(wrap, f64::max);
    assert!(j.closed && widest < 15.0, "{}: a gap of {widest:.1}°", j.name);
}

#[test]
fn every_nozzle_of_every_sample_has_a_bead_all_round_on_both_parts() {
    let tables = TableSet::embedded().unwrap();
    let mut seen = 0;
    for (id, _) in SAMPLES {
        let doc = sample(id).unwrap().unwrap();
        let r = eval::resolve_with(&doc, &tables).unwrap();
        for g in nozzles(&doc, &r, &tables) {
            let host = r.station(&g.host).unwrap();
            let ax = host_axis(&doc.global, host);
            let beads = of_nozzle(&doc.global, host, &g);
            assert_eq!(beads.len(), 1 + usize::from(g.pad.is_some()) + g.extra_pads.len(), "{id} {}: {:?}", g.id, beads.iter().map(|j| &j.name));
            for j in &beads {
                let what = format!("{id} {}", j.name);
                all_round(j, &g);
                let m = sweep(&j.sections, true, 0.1).unwrap_or_else(|| panic!("{what}: no mesh"));
                assert!(m.is_closed() && m.volume() > 0.0, "{what}: {} mm³", m.volume());
                let neck = j.name.ends_with("neck");
                let off = if neck { host.thickness + g.pads_thickness() } else { host.thickness };
                for s in &j.sections {
                    // One toe on the neck's (or the pad's) round, the other on the surface it sits
                    // on, each at most a millimetre inside the metal and neither far from the joint.
                    let q = sub(s.a, g.frame.origin);
                    let along = dot(q, g.frame.dir);
                    let radial = sub(q, mul(g.frame.dir, along));
                    let rho = norm(radial);
                    let round = if neck { g.neck_r(along) } else { g.pad.unwrap().od / 2.0 };
                    // (an elliptical neck and its pad reach less far on the short side)
                    let round = g.reach(round, mul(radial, 1.0 / rho));
                    assert!((-1.0..1e-6).contains(&(rho - round)), "{what}: the toe is {rho:.3} from the axis, the metal ends at {round:.3}");
                    let depth = surface_at(host, ax, s.b, off).unwrap();
                    assert!((-1.0..1e-3).contains(&depth), "{what}: the toe is {depth:.3} off the surface");
                    assert!(norm(sub(s.a, s.root)) < 45.0 && norm(sub(s.b, s.root)) < 45.0, "{what}: a toe far from the joint");
                }
                seen += 1;
            }
        }
    }
    assert!(seen > 60, "only {seen} beads");
}

fn seams(id: &str) -> Vec<Joint> {
    let tables = TableSet::embedded().unwrap();
    let doc = sample(id).unwrap().unwrap();
    let r = eval::resolve_with(&doc, &tables).unwrap();
    of_shell(&doc, &r, &nozzles(&doc, &r, &tables))
}

#[test]
fn shell_seams_are_welded_and_bolted_joints_are_not() {
    for (id, _) in SAMPLES {
        for j in seams(id) {
            let m = sweep(&j.sections, j.closed, 0.1).unwrap_or_else(|| panic!("{id} {}: no mesh", j.name));
            assert!(m.is_closed() && m.volume() > 0.0, "{id} {}", j.name);
        }
    }
    let doc = sample("vessel-a").unwrap().unwrap();
    let r = eval::resolve(&doc).unwrap();
    let a = seams("vessel-a");
    // Vessel A: its skirt and every shell element are welded to the next.
    assert_eq!(a.iter().filter(|j| j.name.contains(" / ")).count(), r.stations.len() - 1, "{:?}", a.iter().map(|j| &j.name).collect::<Vec<_>>());
    // A pair of body flanges and a bolted cover are bolted, not welded.
    let f = sample("filter-bolted-cover").unwrap().unwrap();
    let r = eval::resolve(&f).unwrap();
    let kind = |id: &str| r.station(id).unwrap().kind;
    for j in seams("filter-bolted-cover") {
        assert!(!j.parts.iter().all(|p| matches!(kind(p), "body_flange" | "flat_cover")), "{}", j.name);
    }
}

/// A 1000 ID × 10 shell of two plate rings, one longitudinal seam each, and a nozzle on the first
/// ring's seam.
fn plated(nozzle_angle: f64) -> VesselDoc {
    VesselDoc::from_value(&json!({
        "schema": "triya.vessel/1.0", "id": "P",
        "elements": [
            {"id": "H0", "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": 1000, "thickness_mm": 10, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 10, "plates": {"plate_width_mm": 1500, "first_seam_deg": 0}},
            {"id": "H1", "kind": "head", "preset": "asme_fd", "thickness_mm": 10, "straight_flange_mm": 40}
        ],
        "attachments": [{"id": "N1", "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": 700}, "angle_deg": nozzle_angle,
            "frame": {"type": "radial"}, "nps": "6", "schedule": "STD", "projection": {"from": "od", "mm": 150}}],
    }))
    .unwrap()
}

#[test]
fn plate_seams_stop_at_a_nozzle() {
    let tables = TableSet::embedded().unwrap();
    let names = |angle: f64| -> Vec<String> {
        let doc = plated(angle);
        let r = eval::resolve(&doc).unwrap();
        let all = of_shell(&doc, &r, &nozzles(&doc, &r, &tables));
        all.into_iter().map(|j| j.name).collect()
    };
    assert_eq!(names(90.0), ["H0 / S1", "S1 / H1", "S1 ring 2", "S1 long 1", "S1 long 2"]);
    // On the seam: the seam is in two runs, either side of the nozzle.
    assert_eq!(names(0.0), ["H0 / S1", "S1 / H1", "S1 ring 2", "S1 long 1", "S1 long 1 (2)", "S1 long 2"]);
}

#[test]
fn the_switch_is_saved_only_when_off() {
    let mut doc = plated(90.0);
    assert!(doc.global.show_welds, "on by default");
    let global = |d: &VesselDoc| d.to_value().unwrap()["global"].clone();
    assert_eq!(global(&doc)["show_welds"], Value::Null, "a design with the default reads as before");
    doc.global.show_welds = false;
    assert_eq!(global(&doc)["show_welds"], json!(false));
    assert!(!VesselDoc::from_value(&doc.to_value().unwrap()).unwrap().global.show_welds);
}
