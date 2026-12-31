// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The section picture against the sizes it is drawn from, and for every kind of nozzle on every
//! kind of host.

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use triya_stdlib::TableSet;

use crate::eval;
use crate::model::VesselDoc;
use crate::nozzle::{self, host_axis};
use crate::section::{Cut, NozzleSection, P2, Piece, best_cut, cut_area, nozzle_section};

/// A 1600 ID × 12 shell with an F&D head, a cone and a flat cover, and nozzle `n` on it.
fn doc(orientation: &str, n: &Value) -> VesselDoc {
    let mut a = json!({"id": "N1", "kind": "nozzle", "host": "S1", "axial": {"ref": "host_from", "mm": 1500}, "angle_deg": 90,
        "frame": {"type": "radial"}, "nps": "6", "schedule": "STD", "projection": {"from": "od", "mm": 200},
        "flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf"}});
    for (k, v) in n.as_object().unwrap() {
        if v.is_null() {
            a.as_object_mut().unwrap().remove(k);
        } else {
            a[k] = v.clone();
        }
    }
    VesselDoc::from_value(&json!({
        "schema": "triya.vessel/1.0", "id": "T",
        "global": {"orientation": orientation, "datum": if orientation == "horizontal" { "left_tl" } else { "bottom_tl" }, "insulation_thickness_mm": 50},
        "elements": [
            {"id": "H0", "kind": "head", "preset": "asme_fd", "diameter_mm": 1600, "thickness_mm": 12, "straight_flange_mm": 40},
            {"id": "S1", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12},
            {"id": "C1", "kind": "cone", "length_mm": 800, "thickness_mm": 14, "diameter_large_mm": 1600, "diameter_small_mm": 900},
            {"id": "S2", "kind": "cylinder", "length_mm": 600, "thickness_mm": 12},
            {"id": "F1", "kind": "flat_cover", "thickness_mm": 40}
        ],
        "attachments": [a],
    }))
    .unwrap()
}

fn sections(d: &VesselDoc) -> Result<Vec<(nozzle::NozzleGeom, NozzleSection)>, crate::VesselError> {
    sections_of(d, &d.attachments[0].id)
}

fn sections_of(d: &VesselDoc, id: &str) -> Result<Vec<(nozzle::NozzleGeom, NozzleSection)>, crate::VesselError> {
    let tables = TableSet::embedded().unwrap();
    let r = eval::resolve(d)?;
    let a = d.attachment(id).unwrap();
    let g = nozzle::resolve(d, &r, a, &tables)?;
    let host = r.station(&g.host).unwrap();
    let first = best_cut(host_axis(&d.global, host), host, &g);
    let other = if first == Cut::Along { Cut::Across } else { Cut::Along };
    [first, other].into_iter().map(|c| nozzle_section(d, &r, a, &g, &tables, c).map(|s| (g.clone(), s))).collect()
}

fn of(s: &NozzleSection, piece: Piece) -> Vec<&Vec<P2>> {
    s.areas.iter().filter(|a| a.piece == piece).map(|a| &a.outline).collect()
}

fn span(outlines: &[&Vec<P2>], k: usize) -> (f64, f64) {
    outlines.iter().flat_map(|o| o.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn a_flush_nozzle_on_a_shell_is_cut_at_its_own_sizes() {
    let d = doc("vertical", &json!({"pad": {"width_mm": 100, "thickness_mm": 10}}));
    let [(g, round), (_, straight)] = <[_; 2]>::try_from(sections(&d).unwrap()).unwrap();
    assert!((round.cut, straight.cut) == (Cut::Across, Cut::Along) && round.both);
    // Along the shell its wall is straight: 12 mm on both sides of the hole.
    let wall = of(&straight, Piece::Shell);
    assert_eq!(wall.len(), 2);
    let (s0, s1) = span(&wall, 1);
    assert!(close(s0, 800.0, 1e-6) && close(s1, 812.0, 1e-6), "{s0} {s1}");
    let (x0, x1) = span(&wall, 0);
    assert!(close(x0, -x1, 1e-6) && x1 > g.pad.unwrap().od / 2.0, "{x0} {x1}");
    assert!(close(cut_area(&straight, Piece::Shell), 2.0 * 12.0 * (x1 - 168.3 / 2.0), 1e-3));
    // The pad: 100 × 10 on both sides.
    assert!(close(cut_area(&straight, Piece::Pad), 2.0 * 100.0 * 10.0, 1e-3), "{}", cut_area(&straight, Piece::Pad));
    // The neck: from the inside of the wall to the flange's hub.
    assert!(close(cut_area(&straight, Piece::Neck), 2.0 * 7.11 * (g.s_neck_end - 800.0), 1e-3));
    assert_eq!(span(&of(&straight, Piece::Flange), 1).1, 812.0 + 200.0);
    // Across it the wall is round: its points lie on the two circles, and the neck's end follows it.
    for o in of(&round, Piece::Shell) {
        for p in o {
            let r = p[0].det_hypot(p[1]);
            assert!(close(r, 800.0, 0.02) || close(r, 812.0, 0.02) || close(p[0].abs(), span(&of(&round, Piece::Shell), 0).1, 1e-3), "{p:?} {r}");
        }
    }
    let foot = span(&of(&round, Piece::Neck), 1).0;
    assert!(close(foot, (800.0f64.det_powi(2) - 84.15f64.det_powi(2)).sqrt(), 1e-6), "{foot}");
    let top = of(&round, Piece::Pad).iter().flat_map(|o| o.iter()).map(|p| p[0].det_hypot(p[1])).fold(0.0, f64::max);
    assert!(close(top, 822.0, 1e-6), "the pad's top is 10 mm off the shell: {top}");
}

#[test]
fn the_inside_projection_a_weld_end_and_a_set_on_neck_end_where_they_are_typed() {
    let inside = doc("vertical", &json!({"inside_projection_mm": 80}));
    let s = &sections(&inside).unwrap()[0].1;
    assert_eq!(span(&of(s, Piece::Neck), 1).0, 720.0, "80 mm in from where the axis meets the wall");
    let bevelled = doc("vertical", &json!({"flange": null, "weld_prep": {}}));
    let (g, s) = &sections(&bevelled).unwrap()[0];
    assert!(of(s, Piece::Flange).is_empty());
    let neck = of(s, Piece::Neck);
    assert_eq!(span(&neck, 1).1, 1012.0);
    // At its very end only the land is left of the wall.
    let land: Vec<f64> = neck[1].iter().filter(|p| p[1] == 1012.0).map(|p| p[0]).collect();
    assert!(land.contains(&(g.neck_id() / 2.0)) && land.contains(&(g.neck_id() / 2.0 + 1.6)) && land.len() == 2, "{land:?}");
    let on = doc("vertical", &json!({"attach": "set_on"}));
    let s = &sections(&on).unwrap()[1].1;
    assert!(close(span(&of(s, Piece::Neck), 1).0, 812.0, 1e-6));
    // The shell's hole is the neck's bore.
    let hole = of(s, Piece::Shell).iter().flat_map(|o| o.iter()).map(|p| p[0].abs()).fold(f64::INFINITY, f64::min);
    assert!(close(hole, 154.08 / 2.0, 1e-9), "{hole}");
}

#[test]
fn what_is_bolted_on_stands_where_the_solids_do() {
    let d = doc("vertical", &json!({"blind_cover": true}));
    let (g, s) = &sections(&d).unwrap()[0];
    let f = g.flange.unwrap();
    // The ring is parted by its bolt holes; the cover sits on the gasket.
    assert_eq!(of(s, Piece::Flange).len(), 4);
    let (c0, c1) = span(&of(s, Piece::Cover), 1);
    let (g0, g1) = span(&of(s, Piece::Gasket), 1);
    assert!(g0 == g.s_face && close(g1, c0, 1e-9) && c1 > c0, "{g0} {g1} {c0} {c1}");
    let (b0, b1) = span(&of(s, Piece::Bolting), 1);
    assert!(b0 < f.ring(g.s_face).1 && b1 > c1);
    assert_eq!(s.hi[1], b1);
}

#[test]
fn a_tell_tale_hole_shows_on_the_vessels_axis_only() {
    let pad = |halves: bool| json!({"pad": {"width_mm": 100, "thickness_mm": 10, "tell_tale_mm": 11, "halves": halves}});
    for (halves, holes) in [(false, 1), (true, 2)] {
        let both = sections(&doc("vertical", &pad(halves))).unwrap();
        assert_eq!(of(&both[0].1, Piece::Pad).len(), 2, "across the axis");
        assert_eq!(of(&both[1].1, Piece::Pad).len(), 2 + holes, "along it");
        assert!(close(cut_area(&both[1].1, Piece::Pad), 2000.0 - 110.0 * holes as f64, 1e-3));
    }
}

#[test]
fn a_nozzle_near_a_seam_shows_the_next_elements_wall() {
    // 150 mm under the cone: the section along the vessel goes on into it.
    let d = doc("vertical", &json!({"axial": {"ref": "host_from", "mm": 2850}, "nps": "4"}));
    let s = &sections(&d).unwrap()[1].1;
    assert_eq!(of(s, Piece::Shell).len(), 3, "the course on both sides, and the cone");
    let (_, x1) = span(&of(s, Piece::Shell), 0);
    assert!(x1 > 150.0);
}

/// The vessel of the shapes the geometry trials build.
fn shapes() -> VesselDoc {
    VesselDoc::from_value(&serde_json::from_str(include_str!("../tests/reference/nozzle-shapes.json")).unwrap()).unwrap()
}

#[test]
fn an_elbow_is_cut_in_the_plane_it_turns_in() {
    let d = shapes();
    // N3: 45° up and a 300 run, short enough to be drawn whole.
    let [(g, s), (_, other)] = <[_; 2]>::try_from(sections_of(&d, "N3").unwrap()).unwrap();
    let b = g.bend.as_ref().unwrap();
    assert_eq!((s.cut, other.cut), (Cut::Along, Cut::Across));
    let wide = 2.0 * g.neck_wall;
    let tube = wide * (g.s_neck_end - g.frame.s_inner) + wide * b.radius * b.angle_deg.to_radians() + wide * (b.tip.s_neck_end - b.tangent);
    // (a chord's worth less for the elbow's arcs)
    assert!(close(cut_area(&s, Piece::Neck), tube, 0.002 * tube), "{} {tube}", cut_area(&s, Piece::Neck));
    assert_eq!((of(&s, Piece::Flange).len(), s.run.len()), (4, 2));
    let (from, to) = (s.run[0], s.run[1]);
    assert_eq!(from, [0.0, b.s_corner]);
    let half = 300.0 / 2.0f64.sqrt();
    assert!(close(to[0], -half, 1e-6) && close(to[1], b.s_corner + half, 1e-6), "{to:?}");
    // The flange's face is square to the run at its end.
    let far = of(&s, Piece::Flange).iter().flat_map(|o| o.iter()).map(|p| (p[1] - to[1] - (p[0] - to[0])) / 2.0f64.sqrt()).fold(f64::MIN, f64::max);
    assert!(close(far, 0.0, 1e-6), "{far}");
    // Cut the other way the neck ends in a break, with nothing past the elbow.
    assert!(other.hi[1] == b.s_corner, "the corner, where the projection is to, is in the picture");
    assert!(other.run.is_empty() && of(&other, Piece::Flange).is_empty());
    assert!(other.breaks.iter().any(|b| b[0][1] == g.s_neck_end && b[1][1] == g.s_neck_end));

    // N1: 1100 out through the skirt, drawn shorter between two breaks on either side.
    let (g, s) = &sections_of(&d, "N1").unwrap()[0];
    let b = g.bend.as_ref().unwrap();
    assert!(-s.run[1][0] < 0.8 * b.tip.s_face && close(s.run[1][1], b.s_corner, 1e-6), "{:?}", s.run);
    let square = s.breaks.iter().filter(|b| close(b[0][0], b[1][0], 1e-6) && b[0][0] < -g.neck_od).count();
    assert_eq!(square, 4, "{:?}", s.breaks);
}

#[test]
fn a_nozzle_on_a_nozzle_stands_on_that_ones_pipe() {
    let d = shapes();
    for (id, od, id_mm) in [("N1A", 168.3, 154.08), ("N4A", 610.0, 590.94)] {
        let [(g, round), (_, straight)] = <[_; 2]>::try_from(sections_of(&d, id).unwrap()).unwrap();
        assert_eq!((round.cut, straight.cut), (Cut::Across, Cut::Along), "{id}");
        for p in of(&round, Piece::Shell).iter().flat_map(|o| o.iter()) {
            let r = p[0].det_hypot(p[1]);
            assert!(r > id_mm / 2.0 - 0.05 && r < od / 2.0 + 0.05, "{id}: {p:?} {r}");
        }
        let (s0, s1) = span(&of(&straight, Piece::Shell), 1);
        assert!(close(s0, id_mm / 2.0, 0.05) && close(s1, od / 2.0, 0.05), "{id}: {s0} {s1}");
        assert!(close(g.frame.s_outer, od / 2.0, 0.05));
    }
}

#[test]
fn an_elliptical_manway_is_as_wide_as_it_is_in_the_plane() {
    let d = shapes();
    let [(g, long), (_, short)] = <[_; 2]>::try_from(sections_of(&d, "M1").unwrap()).unwrap();
    for (s, wide, bars) in [(&long, 406.0, 2), (&short, 305.0, 0)] {
        let bore = of(s, Piece::Neck).iter().flat_map(|o| o.iter()).map(|p| p[0].abs()).fold(f64::INFINITY, f64::min);
        assert!(close(2.0 * bore, wide, 1e-6), "{bore} {wide}");
        assert!(close(s.seen.neck_od, wide + 24.0, 1e-6) && close(s.seen.pad.unwrap().od, wide + 24.0 + 160.0, 1e-6));
        // The cover inside is as large as the neck's outside, on its gasket on the neck's end.
        let covers = of(s, Piece::Cover);
        assert_eq!(covers.len(), 1 + bars);
        assert!(close(span(&covers[..1], 0).1, wide / 2.0 + 12.0, 1e-6) && s.lo[1] < g.s_start);
        assert_eq!(span(&of(s, Piece::Gasket), 1).1, g.s_start);
        assert_eq!(of(s, Piece::Bolting).len(), 2 * bars);
    }
    // Its long side along the shell, set on, without a cover.
    let (_, s) = &sections_of(&d, "M2").unwrap()[1];
    assert!(s.cut == Cut::Along && close(s.seen.neck_id(), 500.0, 1e-6) && of(s, Piece::Cover).is_empty());
}

/// Every kind of nozzle on every kind of host, both ways up: whatever resolves can be drawn, and
/// every outline is a face of some size.
#[test]
fn every_nozzle_that_resolves_has_a_section() {
    let hosts = [
        json!({}),
        json!({"frame": {"type": "hillside", "offset_mm": 350}}),
        json!({"frame": {"type": "tangential"}}),
        json!({"frame": {"type": "tilted", "tilt_deg": 35}}),
        json!({"host": "C1", "axial": {"ref": "host_from", "mm": 400}}),
        json!({"host": "C1", "axial": {"ref": "host_from", "mm": 300}, "frame": {"type": "hillside", "offset_mm": 200}}),
        json!({"host": "H0", "frame": {"type": "parallel_to_axis", "radius_mm": 0}}),
        json!({"host": "H0", "frame": {"type": "parallel_to_axis", "radius_mm": 450}}),
        json!({"host": "H0", "frame": {"type": "head_radial_at_r", "radius_mm": 500}}),
        json!({"host": "F1", "frame": {"type": "parallel_to_axis", "radius_mm": 100}}),
        json!({"lean": {"tilt_deg": 25, "side_deg": -30}}),
        json!({"frame": {"type": "hillside", "offset_mm": -300}, "lean": {"side_deg": 30}}),
        json!({"host": "C1", "axial": {"ref": "host_from", "mm": 400}, "frame": {"type": "square_to_wall"}}),
        json!({"host": "H0", "frame": {"type": "head_radial_at_r", "radius_mm": 300}, "lean": {"tilt_deg": 20, "side_deg": 15}}),
        json!({"host": "F1", "frame": {"type": "parallel_to_axis", "radius_mm": 0}, "lean": {"tilt_deg": 20}}),
    ];
    let wn = |x: &str, class: u32, facing: &str| json!({"standard": "B16.5", "class": class, "type": x, "facing": facing});
    let kinds = [
        json!({}),
        json!({"pad": {"width_mm": 80, "thickness_mm": 12, "tell_tale_mm": 11}, "extra_pads": [{"width_mm": 50, "thickness_mm": 12}]}),
        json!({"flange": wn("so", 150, "rf"), "attach": "set_on"}),
        json!({"flange": wn("lj", 150, "rf"), "inside_projection_mm": 60}),
        json!({"flange": wn("sw", 150, "ff"), "nps": "2"}),
        json!({"flange": wn("blind", 300, "rf")}),
        json!({"flange": wn("wn", 600, "rtj"), "blind_cover": true}),
        json!({"flange": wn("th", 150, "rf"), "nps": "2"}),
        json!({"flange": wn("studding", 300, "rf"), "bolting": {"nuts": true}, "projection": {"from": "od", "mm": 80}}),
        json!({"neck_type": "lwn", "flange": wn("lwn", 300, "rf"), "gasket": {"kind": "flat"}, "bolting": {"nuts": true}}),
        json!({"neck_type": "hub", "hub": {"thk_mm": 25, "height_mm": 40, "bevel_deg": 30}}),
        json!({"flange": null, "weld_prep": {}, "projection": {"from": "insulation", "mm": 200}}),
        json!({"flange": null, "nps": "2", "schedule": null, "fitting": {"type": "coupling", "class": 3000}, "projection": {"from": "od", "mm": 40}}),
        json!({"flange": null, "nps": "2", "schedule": null, "attach": "set_on", "fitting": {"type": "outlet", "weight": "STD"}}),
        json!({"internal": {"length_mm": 600, "elbow": {"turn": "down", "leg_mm": 200}}}),
        json!({"nps": "24", "manway": {"davit": true}, "projection": {"from": "od", "mm": 450}}),
        json!({"projection": {"from": "od", "mm": 700}, "outside_elbow": {"turn": "clockwise", "run_mm": 900}, "blind_cover": true}),
        json!({"projection": {"from": "od", "mm": 700}, "outside_elbow": {"turn": "toward_end", "angle_deg": 45, "short_radius": true, "run_mm": 300},
            "flange": null, "weld_prep": {}, "pad": {"width_mm": 80, "thickness_mm": 12}}),
        json!({"projection": {"from": "od", "mm": 700}, "outside_elbow": {"turn": "azimuth", "azimuth_deg": 40, "run_mm": 500}}),
        json!({"nps": "16", "schedule": null, "neck_type": "rolled", "neck_thk_mm": 12, "flange": null, "oval": {"long_mm": 406, "short_mm": 305},
            "manway": {}, "inside_projection_mm": 150, "projection": {"from": "od", "mm": 300}, "pad": {"width_mm": 80, "thickness_mm": 12}}),
        json!({"nps": "16", "schedule": null, "neck_type": "rolled", "neck_thk_mm": 12, "flange": null, "attach": "set_on",
            "oval": {"long_mm": 500, "short_mm": 300, "long_axis": "along"}, "projection": {"from": "od", "mm": 300}}),
    ];
    let mut drawn = 0;
    let mut refused = Vec::new();
    for orientation in ["vertical", "horizontal"] {
        for (h, host) in hosts.iter().enumerate() {
            for (k, kind) in kinds.iter().enumerate() {
                let mut n = host.clone();
                n.as_object_mut().unwrap().extend(kind.as_object().unwrap().clone());
                let d = doc(orientation, &n);
                let r = eval::resolve(&d).unwrap();
                if let Err(e) = nozzle::resolve(&d, &r, &d.attachments[0], &TableSet::embedded().unwrap()) {
                    refused.push(format!("{orientation} host {h} kind {k}: {e}"));
                    continue;
                }
                let both = sections(&d).unwrap_or_else(|e| panic!("{orientation} host {h} kind {k}: {e}"));
                for (g, s) in both {
                    drawn += 1;
                    let what = format!("{orientation} host {h} kind {k} {:?}", s.cut);
                    for a in &s.areas {
                        assert!(a.outline.len() >= 3, "{what}: {a:?}");
                        let (w, l) = (span(&[&a.outline], 0), span(&[&a.outline], 1));
                        assert!(w.1 - w.0 > 0.1 && l.1 - l.0 > 0.1, "{what}: {a:?}");
                    }
                    for piece in [Piece::Shell, Piece::Neck] {
                        assert!(cut_area(&s, piece) > 1.0, "{what}: no {piece:?}");
                    }
                    // The wall is there on both sides, past the pipe.
                    let wall = span(&of(&s, Piece::Shell), 0);
                    let half = s.seen.neck_od / 2.0;
                    assert!(wall.0 < -half && wall.1 > half, "{what}: {wall:?}");
                    assert!(s.hi[1] >= g.s_face - 1e-6 && s.lo[1] < g.frame.s_inner + 1e-6, "{what}");
                }
            }
        }
    }
    eprintln!("{drawn} drawn; refused:\n{}", refused.join("\n"));
    assert!(drawn > 450, "{drawn} sections drawn");
}
