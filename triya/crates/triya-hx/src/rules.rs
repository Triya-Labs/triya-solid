// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Derived defaults: the geometric proportions an exchanger starts from when the user gives only
//! its designation and size. **Derived defaults, not a code check**: none of these is a design
//! calculation (owner decision 2026-12-01: no calculations), none comes from a copyrighted
//! table, and every one can be overridden in the `exchanger` block or on the element it made.
//! They are round numbers chosen so that the parts fit together and look like the usual shop
//! practice found in public textbook figures; each rule says what it is.

use triya_vessel::model::FlangeDims;

/// The note every reply that shows these values carries.
pub const DERIVED_NOTE: &str = "derived defaults, not a code check";

/// Up to the next multiple of `step`.
pub fn ceil_to(x: f64, step: f64) -> f64 {
    (x / step).ceil() * step
}

/// Shell (and channel) wall: about 1 % of the diameter plus 4 mm, at least 8 mm.
pub fn shell_thk(id: f64) -> f64 {
    (id / 100.0 + 4.0).round().max(8.0)
}

/// Girth-flange stud size (mm) by shell diameter.
pub fn bolt(id: f64) -> f64 {
    match id {
        x if x <= 450.0 => 20.0,
        x if x <= 800.0 => 24.0,
        x if x <= 1200.0 => 27.0,
        x if x <= 1700.0 => 30.0,
        _ => 36.0,
    }
}

/// A girth (body) flange for a shell of inside diameter `id` and wall `t`: a tapered hub
/// 1.6 t thick (at least t + 6), the bolt circle 1.5 d + 6 outside the hub (spanner room), the
/// rim 1.2 d + 6 outside the bolts, studs about 4 d apart in fours (at least 8), the ring about
/// 4.5 % of the diameter + 25 mm thick. The holes are the stud + 3 mm.
pub fn girth_flange(id: f64, t: f64) -> FlangeDims {
    let d = bolt(id);
    let g1 = (1.6 * t).max(t + 6.0);
    let hub_od = id + 2.0 * g1;
    let bolt_circle = hub_od + 2.0 * (1.5 * d + 6.0);
    let od = bolt_circle + 2.0 * (1.2 * d + 6.0);
    let per_four = (std::f64::consts::PI * bolt_circle / (4.0 * 4.0 * d)).ceil();
    let bolt_count = (4.0 * per_four).clamp(8.0, 400.0) as u32;
    FlangeDims {
        od_mm: od,
        bolt_circle_mm: bolt_circle,
        bolt_count,
        bolt_hole_mm: d + 3.0,
        thickness_mm: ceil_to((0.045 * id + 25.0).max(30.0), 5.0),
        hub_od_mm: hub_od,
        hub_len_mm: ceil_to((2.5 * g1 + 15.0).max(40.0), 5.0),
    }
}

/// Tubesheet thickness: 6 % of the diameter + 20 mm, at least 30, in 5 mm steps.
pub fn tubesheet_thk(id: f64) -> f64 {
    ceil_to((0.06 * id + 20.0).max(30.0), 5.0)
}

/// A bolted flat cover (channel cover, closure plate): 5 % of the diameter + 20 mm, at least 25.
pub fn cover_thk(id: f64) -> f64 {
    ceil_to((0.05 * id + 20.0).max(25.0), 5.0)
}

/// Pass partition plates and longitudinal baffles.
pub fn partition_thk(id: f64) -> f64 {
    match id {
        x if x <= 600.0 => 10.0,
        x if x <= 1500.0 => 12.0,
        _ => 16.0,
    }
}

/// Shell ID less OTL for a fixed tubesheet or a U-bundle (the other rear heads get theirs from
/// their floating-head geometry, `model.rs`).
pub fn otl_clearance_fixed(id: f64) -> f64 {
    if id <= 1000.0 { 12.0 } else { 15.0 }
}

/// A kettle's shell: 1.6 × the port, in 50 mm steps.
pub fn kettle_id(port_id: f64) -> f64 {
    ceil_to(1.6 * port_id, 50.0)
}

/// A flanged-and-flued expansion joint's height (radial): 12 % of the diameter, 75 … 200 mm.
pub fn joint_height(id: f64) -> f64 {
    ceil_to((0.12 * id).clamp(75.0, 200.0), 5.0)
}

/// A bellows convolution's height: 6 % of the diameter, 40 … 100 mm.
pub fn bellows_height(id: f64) -> f64 {
    ceil_to((0.06 * id).clamp(40.0, 100.0), 5.0)
}

/// Tubesheet holes: the tube's OD plus this (mm).
pub const TS_HOLE_CLEARANCE: f64 = 0.2;
/// Baffle and support plate holes: the tube's OD plus this (mm).
pub const BAFFLE_HOLE_CLEARANCE: f64 = 0.8;

/// A tube's wall by its outside diameter: about a tenth of the OD, in round steps (1.65 mm up to
/// 16 mm tubes, 2.11 mm up to 25.4 mm, 2.77 mm above).
pub fn tube_wall(od: f64) -> f64 {
    match od {
        x if x <= 16.0 => 1.65,
        x if x <= 25.4 => 2.11,
        _ => 2.77,
    }
}

/// Pass-partition lane width between the tube centres either side: the tube, the plate and 4 mm a
/// side for the groove's edge, in whole millimetres.
pub fn pass_lane(od: f64, partition: f64) -> f64 {
    (od + partition + 8.0).ceil()
}

/// A U-bundle's bend lane: the innermost bend's diameter, three tube ODs (a bend radius of 1.5
/// ODs), at least a pass lane.
pub fn u_lane(od: f64, partition: f64) -> f64 {
    (3.0 * od).max(pass_lane(od, partition)).ceil()
}

/// Tie rods by shell diameter: how many and their diameter (never more than the tube, as they sit
/// in tube holes).
pub fn tie_rods(id: f64, tube_od: f64) -> (u32, f64) {
    let n = match id {
        x if x < 400.0 => 4,
        x if x < 700.0 => 6,
        x if x < 1000.0 => 8,
        x if x < 1500.0 => 10,
        _ => 12,
    };
    let d: f64 = match id {
        x if x < 400.0 => 10.0,
        x if x < 900.0 => 12.0,
        _ => 16.0,
    };
    (n, d.min((tube_od - 1.0).floor()).max(6.0))
}

/// Cross baffles: diametral clearance to the shell, thickness and spacing (0.4 × the diameter in
/// 25 mm steps, at least 150 mm).
pub fn baffle_clearance(id: f64) -> f64 {
    match id {
        x if x <= 600.0 => 3.0,
        x if x <= 1000.0 => 5.0,
        x if x <= 1500.0 => 6.0,
        _ => 8.0,
    }
}

pub fn baffle_thk(id: f64) -> f64 {
    match id {
        x if x <= 600.0 => 6.0,
        x if x <= 1000.0 => 8.0,
        x if x <= 1500.0 => 10.0,
        _ => 12.0,
    }
}

pub fn baffle_spacing(id: f64) -> f64 {
    ceil_to((0.4 * id).max(150.0), 25.0)
}

/// Pipe sizes nozzles are picked from (NPS, outside diameter mm; ASME B36.10 ODs).
pub const NOZZLE_SIZES: [(&str, f64); 12] = [
    ("2", 60.3),
    ("3", 88.9),
    ("4", 114.3),
    ("6", 168.3),
    ("8", 219.1),
    ("10", 273.0),
    ("12", 323.8),
    ("14", 355.6),
    ("16", 406.4),
    ("18", 457.0),
    ("20", 508.0),
    ("24", 610.0),
];

/// The nozzle size nearest `fraction` of the diameter (shell side 0.25, tube side 0.2), never
/// over half the diameter.
pub fn nozzle(id: f64, fraction: f64) -> (&'static str, f64) {
    let target = fraction * id;
    let mut best = NOZZLE_SIZES[0];
    for s in NOZZLE_SIZES {
        if s.1 <= 0.5 * id && (s.1 - target).abs() < (best.1 - target).abs() {
            best = s;
        }
    }
    best
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn girth_flanges_fit_their_shell() {
        for id in [150.0, 300.0, 450.0, 600.0, 800.0, 1000.0, 1250.0, 1500.0, 2000.0, 3000.0] {
            let t = shell_thk(id);
            let f = girth_flange(id, t);
            assert!(f.hub_od_mm >= id + 2.0 * t, "{id}");
            assert!(f.bolt_circle_mm / 2.0 - f.bolt_hole_mm / 2.0 > f.hub_od_mm / 2.0, "{id}");
            assert!(f.bolt_circle_mm / 2.0 + f.bolt_hole_mm / 2.0 < f.od_mm / 2.0, "{id}");
            assert_eq!(f.bolt_count % 4, 0);
            let pitch = std::f64::consts::PI * f.bolt_circle_mm / f64::from(f.bolt_count);
            assert!(pitch >= 2.5 * bolt(id) && pitch <= 4.0 * bolt(id) + 1e-9, "{id}: pitch {pitch}");
        }
        assert_eq!(nozzle(600.0, 0.25).0, "6");
        assert_eq!(nozzle(150.0, 0.25).0, "2");
        assert_eq!(nozzle(3000.0, 0.25).0, "24");
    }
}
