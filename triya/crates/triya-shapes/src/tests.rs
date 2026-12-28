// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
use crate::bead::{Section, sweep};
use crate::profile::Seg;
use crate::seam::{GirthSeam, distance_to_circle, nearest};
use crate::solid::{Envelope, Solid, distance, envelope_distance, pairs_within, ring};
use crate::v3::{V3, norm, sub};
use crate::{Revolved, pick};
use cad_geom::det::DetMath as _;

const Z: V3 = [0.0, 0.0, 1.0];

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// A 1000 ID × 10 wall × 2000 long cylinder from z = 0, as the emitter draws it (a rectangle).
fn cylinder() -> Revolved {
    let (ri, ro, z0, z1) = (500.0, 510.0, 0.0, 2000.0);
    Revolved {
        id: "S1".into(),
        segs: vec![Seg::Line([ri, z0], [ro, z0]), Seg::Line([ro, z0], [ro, z1]), Seg::Line([ro, z1], [ri, z1]), Seg::Line([ri, z1], [ri, z0])],
    }
}

/// A 2:1 head on top of it: inside semi-axes 500 × 250, outside 510 × 260, from z = 2000.
fn head() -> Revolved {
    let tl = 2000.0;
    Revolved {
        id: "H1".into(),
        segs: vec![
            Seg::QuarterEllipse { a: [510.0, tl], b: [0.0, tl + 260.0], apex: [510.0, tl + 260.0] },
            Seg::Line([0.0, tl + 260.0], [0.0, tl + 250.0]),
            Seg::QuarterEllipse { a: [0.0, tl + 250.0], b: [500.0, tl], apex: [500.0, tl + 250.0] },
            Seg::Line([500.0, tl], [510.0, tl]),
        ],
    }
}

#[test]
fn a_ray_at_the_shell_hits_its_outside_with_the_right_axial_position_and_normal() {
    let parts = [cylinder(), head()];
    let h = pick([3000.0, 0.0, 1000.0], [-1.0, 0.0, 0.0], Z, &parts).unwrap();
    assert_eq!(h.id, "S1");
    assert!(close(h.radius, 510.0, 1e-9) && close(h.axial, 1000.0, 1e-9), "{h:?}");
    assert!(close(h.t, 2490.0, 1e-9));
    assert!(norm(sub(h.normal, [1.0, 0.0, 0.0])) < 1e-9, "{:?}", h.normal);
    assert!(norm(sub(h.radial.unwrap(), [1.0, 0.0, 0.0])) < 1e-12);
    // Turned 30° about the axis, and from below at an angle.
    let (s, c) = 30f64.to_radians().det_sin_cos();
    let h = pick([3000.0 * c, 3000.0 * s, 1500.0], [-c, -s, -0.1], Z, &parts).unwrap();
    assert!(close(h.radius, 510.0, 1e-7), "{h:?}");
    assert!(close(h.axial, 1500.0 - 0.1 * h.t / (1.0f64 + 0.01).sqrt(), 1e-6), "{h:?}");
}

#[test]
fn rays_hit_a_spheroidal_head_where_the_ellipse_says() {
    let parts = [cylinder(), head()];
    // Down the axis: the crown's outside at TL + 260.
    let h = pick([0.0, 0.0, 9000.0], [0.0, 0.0, -1.0], Z, &parts).unwrap();
    assert_eq!(h.id, "H1");
    assert!(close(h.axial, 2260.0, 1e-7), "{h:?}");
    assert!(norm(sub(h.normal, Z)) < 1e-6, "{:?}", h.normal);
    // Sideways at half the outside depth: ρ = 510 √(1 − ¼).
    let h = pick([-4000.0, 0.0, 2130.0], [1.0, 0.0, 0.0], Z, &parts).unwrap();
    assert_eq!(h.id, "H1");
    assert!(close(h.radius, 510.0 * 0.75f64.sqrt(), 1e-6), "{h:?}");
    // Normal of x²/a² + w²/b² = 1 at that point, ∝ (x/a², w/b²).
    let (x, w) = (510.0 * 0.75f64.sqrt(), 130.0);
    let n = [-(x / 510f64.det_powi(2)), 0.0, w / 260f64.det_powi(2)];
    let l = norm(n);
    assert!(norm(sub(h.normal, [n[0] / l, 0.0, n[2] / l])) < 1e-6, "{:?}", h.normal);
}

#[test]
fn rays_hit_a_torus_knuckle_and_a_spherical_crown() {
    // A knuckle (centre r = 400, z = 0, radius 110) from the equator up 60°, then nothing else.
    let k = Revolved { id: "K".into(), segs: vec![Seg::Arc { c: [400.0, 0.0], a: [510.0, 0.0], b: [400.0 + 110.0 * 0.5, 110.0 * 0.75f64.sqrt()] }] };
    // Horizontal ray at z = 50: ρ = 400 + √(110² − 50²).
    let h = pick([2000.0, 0.0, 50.0], [-1.0, 0.0, 0.0], Z, std::slice::from_ref(&k)).unwrap();
    assert!(close(h.radius, 400.0 + (110f64.det_powi(2) - 2500.0).sqrt(), 1e-7), "{h:?}");
    // Above the arc's end the ray misses the knuckle.
    assert!(pick([2000.0, 0.0, 100.0], [-1.0, 0.0, 0.0], Z, std::slice::from_ref(&k)).is_none());
    // A sphere of radius 500 about the origin (an arc ending on the axis).
    let s = Revolved { id: "C".into(), segs: vec![Seg::Arc { c: [0.0, 0.0], a: [500.0, 0.0], b: [0.0, 500.0] }] };
    let h = pick([100.0, 50.0, 5000.0], [0.0, 0.0, -1.0], Z, &[s]).unwrap();
    assert!(close(norm(h.point), 500.0, 1e-7), "{h:?}");
}

#[test]
fn a_ray_that_misses_or_is_not_finite_gives_nothing() {
    let parts = [cylinder(), head()];
    assert!(pick([3000.0, 0.0, 1000.0], [1.0, 0.0, 0.0], Z, &parts).is_none(), "pointing away");
    assert!(pick([3000.0, 0.0, -10.0], [-1.0, 0.0, 0.0], Z, &parts).is_none(), "below the shell");
    assert!(pick([f64::NAN, 0.0, 0.0], [-1.0, 0.0, 0.0], Z, &parts).is_none());
    assert!(pick([3000.0, 0.0, 1000.0], [0.0, 0.0, 0.0], Z, &parts).is_none());
    assert!(pick([3000.0, 0.0, 1000.0], [-1.0, 0.0, 0.0], [f64::INFINITY, 0.0, 0.0], &parts).is_none());
    let junk = Revolved { id: "J".into(), segs: vec![Seg::Line([f64::NAN, 0.0], [1.0, 1e308]), Seg::Arc { c: [0.0; 2], a: [0.0; 2], b: [0.0; 2] }] };
    assert!(pick([3000.0, 0.0, 1000.0], [-1.0, 0.0, 0.0], Z, &[junk]).is_none());
}

#[test]
fn a_horizontal_vessel_is_picked_about_x() {
    // The same cylinder lying along +X.
    let h = pick([1000.0, 0.0, 4000.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], &[cylinder()]).unwrap();
    assert!(close(h.axial, 1000.0, 1e-9) && close(h.point[2], 510.0, 1e-9), "{h:?}");
}

#[test]
fn gjk_gives_exact_gaps() {
    let s1 = Solid::Sphere { c: [0.0; 3], r: 3.0 };
    let s2 = Solid::Sphere { c: [10.0, 0.0, 0.0], r: 4.0 };
    assert!(close(distance(&s1, &s2), 3.0, 1e-9));
    // Parallel cylinders 100 apart, radii 20 and 30.
    let c1 = Solid::Cylinder { a: [0.0; 3], b: [0.0, 0.0, 500.0], r: 20.0 };
    let c2 = Solid::Cylinder { a: [100.0, 0.0, 100.0], b: [100.0, 0.0, 400.0], r: 30.0 };
    assert!(close(distance(&c1, &c2), 50.0, 1e-6), "{}", distance(&c1, &c2));
    // Crossed: one along X at z = 600, radius 40; the first ends at z = 500.
    let c3 = Solid::Cylinder { a: [-300.0, 0.0, 600.0], b: [300.0, 0.0, 600.0], r: 40.0 };
    assert!(close(distance(&c1, &c3), 60.0, 1e-6), "{}", distance(&c1, &c3));
    // End to end along one axis.
    let c4 = Solid::Cylinder { a: [0.0, 0.0, 512.5], b: [0.0, 0.0, 900.0], r: 5.0 };
    assert!(close(distance(&c1, &c4), 12.5, 1e-6));
    // Overlapping and touching.
    let c5 = Solid::Cylinder { a: [30.0, 0.0, 0.0], b: [30.0, 0.0, 500.0], r: 15.0 };
    assert_eq!(distance(&c1, &c5), 0.0);
    let touching = Solid::Sphere { c: [7.0, 0.0, 0.0], r: 4.0 };
    assert!(distance(&s1, &touching) < 1e-9);
    // A box face to a sphere; a turned box.
    let b = Solid::oriented_box([0.0; 3], [1.0, 1.0, 0.0], [0.0, 0.0, 1.0], [10.0, 5.0, 2.0]).unwrap();
    let p = Solid::Sphere { c: [30.0 / 2f64.sqrt(), 30.0 / 2f64.sqrt(), 0.0], r: 1.0 };
    assert!(close(distance(&b, &p), 19.0, 1e-6), "{}", distance(&b, &p));
    let inside = Solid::Sphere { c: [1.0, 1.0, 0.0], r: 0.5 };
    assert_eq!(distance(&b, &inside), 0.0);
    // Not finite.
    assert_eq!(distance(&Solid::Sphere { c: [f64::NAN; 3], r: 1.0 }, &s1), f64::INFINITY);
}

#[test]
fn ring_sectors_cover_the_ring_and_envelopes_pair_up() {
    let r = ring(Z, 990.0, 1010.0, 510.0, 600.0, 36);
    assert_eq!(r.len(), 36);
    // Points of the ring, at many angles, lie in the union.
    for i in 0..100 {
        let th = i as f64 * 0.0731;
        for rho in [510.0, 555.0, 600.0] {
            let p = Solid::Sphere { c: [rho * th.det_cos(), rho * th.det_sin(), 1000.0], r: 0.0 };
            assert!(r.iter().any(|s| distance(s, &p) < 1e-6), "θ {th}, ρ {rho}");
        }
    }
    let ring_env = Envelope { id: "R1".into(), solids: r };
    // A radial nozzle through the ring's elevation clashes; one 200 below clears by ~180.
    let through = Envelope { id: "N1".into(), solids: vec![Solid::Cylinder { a: [510.0, 0.0, 1000.0], b: [800.0, 0.0, 1000.0], r: 57.15 }] };
    let below = Envelope { id: "N2".into(), solids: vec![Solid::Cylinder { a: [0.0, 510.0, 800.0], b: [0.0, 800.0, 800.0], r: 57.15 }] };
    assert_eq!(envelope_distance(&ring_env, &through), 0.0);
    let gap = envelope_distance(&ring_env, &below);
    assert!(gap > 130.0 && gap < 142.9, "{gap}");
    let pairs = pairs_within(&[ring_env.clone(), through.clone(), below.clone()], 0.0);
    assert_eq!(pairs.len(), 1);
    assert_eq!((pairs[0].a.as_str(), pairs[0].b.as_str()), ("R1", "N1"));
    let near = pairs_within(&[ring_env, through, below], 150.0);
    assert_eq!(near.len(), 2, "{near:?}");
}

#[test]
fn seams_are_circles() {
    assert!(close(distance_to_circle([510.0, 0.0, 1100.0], Z, 1000.0, 510.0), 100.0, 1e-12));
    assert!(close(distance_to_circle([0.0, 600.0, 1000.0], Z, 1000.0, 510.0), 90.0, 1e-12));
    let seams = vec![
        GirthSeam { z: 0.0, r: 510.0, before: "H0".into(), after: "S1".into() },
        GirthSeam { z: 2000.0, r: 510.0, before: "S1".into(), after: "H1".into() },
    ];
    let (s, d) = nearest([510.0, 0.0, 1800.0], Z, &seams).unwrap();
    assert_eq!(s.after, "H1");
    assert!(close(d, 200.0, 1e-9));
    assert!(nearest([f64::NAN; 3], Z, &seams).is_none());
}

/// A fillet bead round a tube of radius `r` on a flat plate, legs 6.
fn ring_fillet(r: f64, n: usize) -> Vec<Section> {
    (0..n)
        .map(|i| {
            let (s, c) = (std::f64::consts::TAU * i as f64 / n as f64).det_sin_cos();
            let at = |rho: f64, z: f64| [rho * c, rho * s, z];
            Section { a: at(r, 6.0), b: at(r + 6.0, 0.0), root: at(r, 0.0), out: [c, s, 1.0] }
        })
        .collect()
}

#[test]
fn a_ring_bead_is_a_closed_mesh_of_the_right_volume() {
    let m = sweep(&ring_fillet(50.0, 180), true, 0.0).unwrap();
    assert!(m.is_closed());
    assert_eq!(m.sides().len() * 2, m.triangles.len() * 3, "every side once");
    // Pappus: the triangle's area (18) round its centroid, 2 from the tube.
    let exact = 18.0 * std::f64::consts::TAU * 52.0;
    assert!((m.volume() / exact - 1.0).abs() < 1e-3, "{} {exact}", m.volume());
    // A bulge adds two thirds of its height across the face.
    let b = sweep(&ring_fillet(50.0, 180), true, 0.1).unwrap();
    assert!(b.is_closed() && b.volume() > m.volume() * 1.2, "{} {}", b.volume(), m.volume());
    // Every shading normal is a unit vector on the outer side of its triangle.
    for (t, n) in b.triangles.iter().zip(&b.normals) {
        let [p, q, r] = t.map(|i| b.positions[i as usize]);
        let flat = crate::v3::cross(sub(q, p), sub(r, p));
        for n in n {
            assert!((norm(*n) - 1.0).abs() < 1e-9);
            assert!(crate::v3::dot(*n, flat) > 0.0, "{n:?} on {p:?} {q:?} {r:?}");
        }
    }
}

#[test]
fn a_run_has_two_ends_and_either_direction_gives_the_same_bead() {
    let mut half: Vec<Section> = ring_fillet(50.0, 180).into_iter().take(91).collect();
    let m = sweep(&half, false, 0.1).unwrap();
    assert!(m.is_closed() && m.volume() > 0.0);
    half.reverse();
    let back = sweep(&half, false, 0.1).unwrap();
    assert!(back.is_closed() && (back.volume() - m.volume()).abs() < 1e-6);
}

#[test]
fn a_bead_that_cannot_be_drawn_is_none() {
    let ring = ring_fillet(50.0, 12);
    assert!(sweep(&ring[..2], true, 0.1).is_none() && sweep(&ring[..1], false, 0.1).is_none());
    assert!(sweep(&ring, true, f64::NAN).is_none());
    let mut bad = ring.clone();
    bad[3].a = [f64::INFINITY; 3];
    assert!(sweep(&bad, true, 0.1).is_none());
    bad[3] = Section { a: [1.0; 3], b: [1.0; 3], root: [0.0; 3], out: [0.0, 0.0, 1.0] };
    assert!(sweep(&bad, true, 0.1).is_none());
}
