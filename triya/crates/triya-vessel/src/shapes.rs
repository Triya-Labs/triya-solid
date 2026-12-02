// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The vessel as `triya-shapes` sees it: the shell profiles for ray picks, girth seams, and the
//! convex envelopes of attachments for clash and clearance checks. Analytic and instant: nothing
//! here runs the engine.

use triya_shapes::seam::GirthSeam;
use triya_shapes::solid::{Envelope, Solid, ring};
use triya_shapes::{Revolved, Seg};

use crate::emit;
use crate::eval::{Resolved, Station};
use crate::model::{AttachmentKind, Global, Orientation, RingSection, VesselDoc};
use crate::nozzle::{self, NozzleGeom, V3, azimuth, dot, vessel_axis};

fn to_shape(s: &emit::Seg) -> Seg {
    match *s {
        emit::Seg::Line(a, b) => Seg::Line(a, b),
        emit::Seg::Arc { c, a, b } => Seg::Arc { c, a, b },
        emit::Seg::QuarterEllipse { a, b, apex } => Seg::QuarterEllipse { a, b, apex },
    }
}

/// Each station's closed profile, as the emitter revolves it. A station whose profile cannot be
/// drawn is left out.
pub fn revolved(r: &Resolved) -> Vec<Revolved> {
    r.stations
        .iter()
        .filter_map(|st| emit::profile(st).ok().map(|segs| Revolved { id: st.id.clone(), segs: segs.iter().map(to_shape).collect() }))
        .collect()
}

/// The azimuth (degrees, in the vessel's angle convention, 0 … 360) of the radial direction `u`.
pub fn angle_deg(g: &Global, u: V3) -> f64 {
    let (e0, e90) = (azimuth(g, 0.0), azimuth(g, 90.0));
    let a = dot(u, e90).atan2(dot(u, e0)).to_degrees();
    let a = if a < 0.0 { a + 360.0 } else { a };
    // Round-off below a micro-degree is noise; 360 reads as 0.
    let a = (a * 1e6).round() / 1e6;
    if a >= 360.0 { 0.0 } else { a }
}

/// Where a ray meets the vessel.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    /// The element hit.
    pub host: String,
    /// Its kind (`cylinder`, `head`, …).
    pub kind: &'static str,
    /// The axial position from the datum (the stations' coordinate), mm.
    pub axial_mm: f64,
    /// The axial position from the host's start node.
    pub from_host_mm: f64,
    /// The azimuth in the vessel's convention; `None` on the axis.
    pub angle_deg: Option<f64>,
    /// Distance from the axis.
    pub radius_mm: f64,
    pub point: V3,
    pub normal: V3,
}

/// The first element the ray `origin + t dir` meets.
pub fn pick(doc: &VesselDoc, r: &Resolved, origin: V3, dir: V3) -> Option<Picked> {
    let parts = revolved(r);
    let hit = triya_shapes::pick(origin, dir, vessel_axis(doc.global.orientation), &parts)?;
    let st = r.station(&hit.id)?;
    Some(Picked {
        host: st.id.clone(),
        kind: st.kind,
        axial_mm: hit.axial,
        from_host_mm: hit.axial - st.z_from,
        angle_deg: hit.radial.map(|u| angle_deg(&doc.global, u)),
        radius_mm: hit.radius,
        point: hit.point,
        normal: hit.normal,
    })
}

fn pressure_part(st: &Station) -> bool {
    matches!(st.kind, "cylinder" | "head" | "cone" | "body_flange" | "flat_cover")
}

/// The girth seams: every joint between two consecutive pressure parts (a skirt's weld is on its
/// head, not a seam of the stack), as a circle at the joint's outside radius.
pub fn seams(r: &Resolved) -> Vec<GirthSeam> {
    r.stations
        .windows(2)
        .filter(|w| pressure_part(&w[0]) && pressure_part(&w[1]))
        .map(|w| GirthSeam {
            z: w[0].z_to,
            r: w[0].r_to.max(w[1].r_from) + w[0].thickness.max(w[1].thickness),
            before: w[0].id.clone(),
            after: w[1].id.clone(),
        })
        .collect()
}

/// At most this many plate rings per element (a narrower plate is refused by the layout, not
/// the model: the element is then one ring and a warning says so).
pub const MAX_PLATE_RINGS: usize = 200;

/// One rolled ring of plates of a shell element (Plan-2 D1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct PlateRing {
    pub element: String,
    /// 1 from the element's start.
    pub ring: usize,
    pub z_from: f64,
    pub z_to: f64,
    /// Plates in the ring (its longitudinal seams).
    pub plates: u32,
    /// The longitudinal seams' azimuths (the vessel's angle convention), 0 … 360.
    pub seams_deg: Vec<f64>,
    /// Outside radius at the ring's start and end.
    pub r_from: f64,
    pub r_to: f64,
}

/// A longitudinal seam: the straight weld along a ring at one azimuth, from `a` to `b` on the
/// outside surface (world mm).
#[derive(Clone, Debug, PartialEq)]
pub struct LongSeam {
    pub element: String,
    pub ring: usize,
    pub azimuth_deg: f64,
    pub a: V3,
    pub b: V3,
}

/// The plate layout of every element that states one: its rings, the ring seams between them
/// (girth seams inside the element) and the longitudinal seams. Elements without `plates` are
/// left out (one ring; no longitudinal seam is known, so none is checked).
pub fn plate_layout(doc: &VesselDoc, r: &Resolved) -> (Vec<PlateRing>, Vec<GirthSeam>, Vec<LongSeam>, Vec<String>) {
    let (mut rings, mut girth, mut long, mut warnings) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let ax = vessel_axis(doc.global.orientation);
    for e in &doc.elements {
        let Some(layout) = e.plates else { continue };
        let Some(st) = r.station(&e.id) else { continue };
        let len = st.z_to - st.z_from;
        if !(len > 0.0 && len.is_finite()) {
            continue;
        }
        let r_out = |z: f64| st.r_from + (st.r_to - st.r_from) * (z - st.z_from) / len + st.thickness;
        let off = |z: f64| match st.eccentric {
            Some((side, shift)) => nozzle::add(st.axis_offset, nozzle::mul(side, shift * (z - st.z_from) / len)),
            None => st.axis_offset,
        };
        let mut cuts = vec![st.z_from];
        if let Some(w) = layout.plate_width_mm.filter(|w| *w > 0.0 && w.is_finite()) {
            let n = (len / w).ceil();
            if n as usize > MAX_PLATE_RINGS {
                warnings.push(format!("{}: plates {w} mm wide make more than {MAX_PLATE_RINGS} rings; laid out as one ring", e.id));
            } else {
                let mut z = st.z_from + w;
                while z < st.z_to - 1e-6 {
                    cuts.push(z);
                    z += w;
                }
            }
        }
        cuts.push(st.z_to);
        let n = layout.long_seams.unwrap_or(1).clamp(1, crate::model::MAX_LONG_SEAMS);
        let stagger = layout.stagger_deg.filter(|x| x.is_finite()).unwrap_or(180.0 / f64::from(n));
        let first = if layout.first_seam_deg.is_finite() { layout.first_seam_deg } else { 0.0 };
        for (i, w) in cuts.windows(2).enumerate() {
            let (z0, z1) = (w[0], w[1]);
            let seams_deg: Vec<f64> = (0..n)
                .map(|j| {
                    let a = (first + i as f64 * stagger + f64::from(j) * 360.0 / f64::from(n)).rem_euclid(360.0);
                    (a * 1e9).round() / 1e9 % 360.0
                })
                .collect();
            for &deg in &seams_deg {
                let dir = azimuth(&doc.global, deg);
                let at = |z: f64| nozzle::add(nozzle::add(off(z), nozzle::mul(ax, z)), nozzle::mul(dir, r_out(z)));
                long.push(LongSeam { element: e.id.clone(), ring: i + 1, azimuth_deg: deg, a: at(z0), b: at(z1) });
            }
            if i > 0 {
                girth.push(GirthSeam { z: z0, r: r_out(z0), before: format!("{}/{}", e.id, i), after: format!("{}/{}", e.id, i + 1) });
            }
            rings.push(PlateRing {
                element: e.id.clone(),
                ring: i + 1,
                z_from: z0,
                z_to: z1,
                plates: n,
                seams_deg,
                r_from: r_out(z0),
                r_to: r_out(z1),
            });
        }
    }
    (rings, girth, long, warnings)
}

/// The distance from `p` to the segment `a`–`b`, and the segment point's position along the
/// vessel axis.
pub fn distance_to_long_seam(p: V3, seam: &LongSeam, axis: V3) -> (f64, f64) {
    let ab = nozzle::sub(seam.b, seam.a);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 { (dot(nozzle::sub(p, seam.a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let q = nozzle::add(seam.a, nozzle::mul(ab, t));
    let d = nozzle::norm(nozzle::sub(p, q));
    (if d.is_finite() { d } else { f64::INFINITY }, dot(q, axis))
}

fn cylinder(g: &NozzleGeom, s0: f64, s1: f64, r: f64) -> Solid {
    Solid::Cylinder { a: g.frame.at(s0), b: g.frame.at(s1), r }
}

/// A nozzle's envelope: its neck from the host's outside to the neck end, its flange, its pad.
pub fn nozzle_envelope(g: &NozzleGeom) -> Envelope {
    let mut solids = vec![cylinder(g, g.frame.s_outer, g.s_neck_end.max(g.frame.s_outer), g.neck_od / 2.0)];
    if let Some(fl) = g.flange {
        solids.push(cylinder(g, fl.back(g.s_face), g.s_face, fl.od / 2.0));
    }
    if let Some(p) = g.pad {
        solids.push(cylinder(g, g.frame.s_outer, g.frame.s_outer + p.thickness, p.od / 2.0));
    }
    Envelope { id: g.id.clone(), solids }
}

/// The first two numbers in a size like `L75x75x8`.
fn two_numbers(s: &str) -> Option<(f64, f64)> {
    let nums: Vec<f64> = s.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect();
    match nums.as_slice() {
        [a, b, ..] => Some((*a, *b)),
        _ => None,
    }
}

/// Envelopes of every attachment that has one in this version (nozzles, rings, saddles), and the
/// ids of those that do not yet (Phase D2 adds them).
pub fn envelopes(doc: &VesselDoc, r: &Resolved, nozzles: &[NozzleGeom]) -> (Vec<Envelope>, Vec<String>) {
    let ax = vessel_axis(doc.global.orientation);
    let mut out: Vec<Envelope> = nozzles.iter().map(nozzle_envelope).collect();
    let mut skipped = Vec::new();
    for a in &doc.attachments {
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            continue;
        }
        let Some(host) = r.station(&a.host) else {
            skipped.push(a.id.clone());
            continue;
        };
        let z = match a.axial.reference {
            crate::model::AxialRef::Datum => a.axial.mm,
            crate::model::AxialRef::HostFrom => host.z_from + a.axial.mm,
        };
        let ro = host.radius_at(z).unwrap_or(host.r_from) + host.thickness;
        let ri = host.radius_at(z).unwrap_or(host.r_from);
        let solids = match &a.kind {
            AttachmentKind::StiffeningRing { section, inside } => {
                let (depth, width) = match section {
                    RingSection::Bar { height_mm, thk_mm } => Some((*height_mm, *thk_mm)),
                    RingSection::Angle { size } => two_numbers(size),
                }
                .unwrap_or((0.0, 0.0));
                if depth > 0.0 && width > 0.0 {
                    if *inside {
                        ring(ax, z - width / 2.0, z + width / 2.0, ri - depth, ri, 72)
                    } else {
                        ring(ax, z - width / 2.0, z + width / 2.0, ro, ro + depth, 72)
                    }
                } else {
                    Vec::new()
                }
            }
            AttachmentKind::InsulationRing { width_mm, thk_mm, .. } => {
                let r_in = ro;
                ring(ax, z - thk_mm / 2.0, z + thk_mm / 2.0, r_in, r_in + width_mm, 72)
            }
            AttachmentKind::Saddle { width_mm, height_mm, contact_angle_deg, base_plate, .. }
                if doc.global.orientation == Orientation::Horizontal =>
            {
                let top = -ro * (contact_angle_deg.to_radians() / 2.0).cos();
                let bottom = -ro - height_mm;
                let half_axial = width_mm.max(base_plate.wid_mm) / 2.0;
                let half_lateral = base_plate.len_mm.max(2.0 * ro * (contact_angle_deg.to_radians() / 2.0).sin()) / 2.0;
                Solid::oriented_box(
                    [z, 0.0, 0.5 * (top + bottom)],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [half_axial, half_lateral, 0.5 * (top - bottom).abs()],
                )
                .into_iter()
                .collect()
            }
            _ => Vec::new(),
        };
        if solids.is_empty() {
            skipped.push(a.id.clone());
        } else {
            out.push(Envelope { id: a.id.clone(), solids });
        }
    }
    (out, skipped)
}

/// The footprint radius of a nozzle on its host (pad, else neck).
pub fn footprint(g: &NozzleGeom) -> f64 {
    g.pad.map_or(g.neck_od / 2.0, |p| p.od / 2.0)
}

/// Where the nozzle's axis leaves the host's outside surface.
pub fn opening(g: &NozzleGeom) -> V3 {
    g.frame.at(g.frame.s_outer)
}

pub use nozzle::vessel_axis as axis;
