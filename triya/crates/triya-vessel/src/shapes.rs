// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The vessel as `triya-shapes` sees it: the shell profiles for ray picks, girth seams, and the
//! convex envelopes of attachments for clash and clearance checks. Analytic and instant: nothing
//! here runs the engine.

use cad_geom::det::DetMath as _;
use triya_shapes::seam::GirthSeam;
use triya_shapes::solid::{Envelope, Solid, ring};
use triya_shapes::{Revolved, Seg};

use serde_json::Value;
use triya_stdlib::TableSet;

use crate::emit;
use crate::eval::{Resolved, Station};
use crate::model::{AttachmentKind, Global, Orientation, RingSection, VesselDoc};
use crate::nozzle::{self, NozzleGeom, V3, azimuth, dot, vessel_axis};
use crate::support;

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
    let a = dot(u, e90).det_atan2(dot(u, e0)).to_degrees();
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
    let mut solids = match g.hub {
        // The hub to the end of its taper, then the pipe.
        Some((_, s1)) if s1 < g.s_neck_end => {
            vec![cylinder(g, g.frame.s_outer, s1, g.neck_od / 2.0), cylinder(g, s1, g.s_neck_end, g.pipe_od / 2.0)]
        }
        _ => vec![cylinder(g, g.frame.s_outer, g.s_neck_end.max(g.frame.s_outer), g.neck_od / 2.0)],
    };
    solids.extend(end_flange(g));
    if let Some(b) = &g.bend {
        // The elbow in short straight pieces, each as long as the outside of the turn needs.
        let start = g.frame.at(b.s_corner - b.tangent);
        let at = |deg: f64| {
            let (s, c) = deg.to_radians().det_sin_cos();
            nozzle::add(start, nozzle::add(nozzle::mul(g.frame.dir, b.radius * s), nozzle::mul(b.toward, b.radius * (1.0 - c))))
        };
        let n = (b.angle_deg / 10.0).ceil().max(1.0);
        for k in 0..n as u32 {
            solids.push(Solid::Cylinder { a: at(b.angle_deg * f64::from(k) / n), b: at(b.angle_deg * f64::from(k + 1) / n), r: g.pipe_od / 2.0 });
        }
        if b.tip.s_neck_end > b.tangent {
            solids.push(cylinder(&b.tip, b.tangent, b.tip.s_neck_end, b.tip.neck_od / 2.0));
        }
    }
    if let Some(p) = g.pad {
        solids.push(cylinder(g, g.frame.s_outer, g.frame.s_outer + p.thickness, p.od / 2.0));
    }
    Envelope { id: g.id.clone(), solids }
}

/// The flange on a nozzle's end.
fn end_flange(g: &NozzleGeom) -> Option<Solid> {
    let g = g.tip();
    g.flange.map(|fl| cylinder(g, fl.back(g.s_face), g.s_face, fl.od / 2.0))
}

/// The pairs that touch by design: a nozzle and the one it sits on, a run and the opening it
/// leaves through.
pub fn belong(doc: &VesselDoc, a: &str, b: &str) -> bool {
    let of = |x: &str, y: &str| {
        doc.attachment(x).is_some_and(|x| match &x.kind {
            AttachmentKind::Nozzle { .. } => x.host == y,
            AttachmentKind::SkirtOpening { nozzle, .. } => nozzle.as_deref() == Some(y),
            _ => false,
        })
    };
    of(a, b) || of(b, a)
}

/// The flanges of a nozzle and of the one it sits on, which must stand clear of each other
/// although their necks meet: (its id, the other's id, the distance).
pub fn flanges_near(nozzles: &[NozzleGeom], within: f64) -> Vec<triya_shapes::Pair> {
    let mut out = Vec::new();
    for g in nozzles {
        let Some(p) = nozzles.iter().find(|p| p.id == g.host) else { continue };
        if let (Some(a), Some(b)) = (end_flange(g), end_flange(p)) {
            let pair = [Envelope { id: g.id.clone(), solids: vec![a] }, Envelope { id: p.id.clone(), solids: vec![b] }];
            out.extend(triya_shapes::pairs_within(&pair, within));
        }
    }
    out
}

/// The first two numbers in a size like `L75x75x8`.
fn two_numbers(s: &str) -> Option<(f64, f64)> {
    let nums: Vec<f64> = s.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect();
    match nums.as_slice() {
        [a, b, ..] => Some((*a, *b)),
        _ => None,
    }
}

fn v3(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

fn p2(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// Boxes (sectors of a ring for a revolve) and cylinders that hold a support part, read from the
/// commands that build it (Plan-2 D2: every support kind gets an envelope). Cuts are ignored, so
/// the envelope holds the part before its holes.
pub fn part_bounds(p: &support::Part) -> Vec<Solid> {
    let mut out = Vec::new();
    let mut plane: Option<(V3, V3, V3)> = None;
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for c in &p.calls {
        let q = &c.params;
        let new = q.get("operation").and_then(Value::as_str) == Some("new");
        match c.id.as_str() {
            "sketch.create" => {
                let pl = q.get("plane");
                plane = pl.and_then(|pl| Some((v3(pl.get("origin")?)?, v3(pl.get("x_dir")?)?, v3(pl.get("y_dir")?)?)));
                pts.clear();
            }
            "sketch.line" => pts.extend(q.get("points").and_then(Value::as_array).into_iter().flatten().filter_map(p2)),
            "sketch.ellipse" => {
                let a = q.get("major").and_then(p2).map_or(0.0, |m| m[0].det_hypot(m[1]));
                let b = q.get("minor_radius").and_then(Value::as_f64).unwrap_or(a);
                pts.extend([[-a, -b], [a, b]]);
            }
            "sketch.rectangle.two_point" => pts.extend(["p0", "p1"].iter().filter_map(|k| p2(q.get(*k)?))),
            "sketch.conic" => pts.extend(["start", "end", "apex"].iter().filter_map(|k| p2(q.get(*k)?))),
            "sketch.arc.center_point" => {
                if let (Some(c), Some(a)) = (q.get("center").and_then(p2), q.get("start").and_then(p2)) {
                    let r = (a[0] - c[0]).det_hypot(a[1] - c[1]);
                    pts.extend([[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]]);
                }
            }
            "solid.cylinder" if new => {
                if let (Some(b), Some(ax), Some(h), Some(r)) = (
                    q.get("base").and_then(v3),
                    q.get("axis").and_then(v3),
                    q.get("height").and_then(Value::as_f64),
                    q.get("radius").and_then(Value::as_f64),
                ) {
                    out.push(Solid::Cylinder { a: b, b: nozzle::add(b, nozzle::mul(ax, h)), r });
                }
            }
            "solid.extrude" if new => {
                let (Some((o, x, y)), Some(d)) = (plane, q.get("distance").and_then(Value::as_f64)) else { continue };
                let Some(((x0, x1), (y0, y1))) = bbox(&pts) else { continue };
                let n = nozzle::cross(x, y);
                let cn = if q.get("direction").and_then(Value::as_str) == Some("symmetric") { 0.0 } else { d / 2.0 };
                let c =
                    nozzle::add(nozzle::add(o, nozzle::mul(x, (x0 + x1) / 2.0)), nozzle::add(nozzle::mul(y, (y0 + y1) / 2.0), nozzle::mul(n, cn)));
                out.extend(Solid::oriented_box(c, x, y, [(x1 - x0) / 2.0, (y1 - y0) / 2.0, d.abs() / 2.0]));
            }
            "solid.revolve" if new => {
                let Some((o, x, y)) = plane else { continue };
                let Some(((r0, r1), (z0, z1))) = bbox(&pts) else { continue };
                let angle =
                    q.get("angle").and_then(Value::as_str).and_then(|a| a.trim_end_matches("deg").trim().parse::<f64>().ok()).unwrap_or(360.0);
                out.extend(sector(o, y, x, r0.max(0.0), r1, z0, z1, angle.clamp(1.0, 360.0)));
            }
            _ => {}
        }
    }
    out
}

fn bbox(pts: &[[f64; 2]]) -> Option<((f64, f64), (f64, f64))> {
    let first = pts.first()?;
    let mut b = ((first[0], first[0]), (first[1], first[1]));
    for p in pts {
        b = ((b.0.0.min(p[0]), b.0.1.max(p[0])), (b.1.0.min(p[1]), b.1.1.max(p[1])));
    }
    (b.0.0.is_finite() && b.0.1.is_finite() && b.1.0.is_finite() && b.1.1.is_finite()).then_some(b)
}

/// Boxes that hold the sector `r0 … r1`, `z0 … z1` of a ring about `axis` (through `o`), `angle`
/// degrees centred on `radial` (as `triya_shapes::solid::ring`, over the sector only).
#[allow(clippy::too_many_arguments)] // a frame and the sector's four bounds
fn sector(o: V3, axis: V3, radial: V3, r0: f64, r1: f64, z0: f64, z1: f64, angle: f64) -> Vec<Solid> {
    let t = nozzle::cross(axis, radial);
    let n = (angle / 5.0).ceil().clamp(8.0, 72.0);
    let step = angle.to_radians() / n;
    let half = step / 2.0;
    let inner = r0 * half.det_cos();
    (0..n as u32)
        .filter_map(|i| {
            let th = -angle.to_radians() / 2.0 + step * (f64::from(i) + 0.5);
            let u = nozzle::add(nozzle::mul(radial, th.det_cos()), nozzle::mul(t, th.det_sin()));
            let c = nozzle::add(o, nozzle::add(nozzle::mul(u, (inner + r1) / 2.0), nozzle::mul(axis, (z0 + z1) / 2.0)));
            Solid::oriented_box(c, u, axis, [(r1 - inner) / 2.0, (z1 - z0).abs() / 2.0, r1 * half.det_tan()])
        })
        .collect()
}

/// Envelopes of every attachment (nozzles, rings and saddles from their dimensions, every other
/// support, detail and internal from the parts it builds), and the ids of those without one.
pub fn envelopes(doc: &VesselDoc, r: &Resolved, nozzles: &[NozzleGeom], tables: &TableSet) -> (Vec<Envelope>, Vec<String>) {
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
            AttachmentKind::StiffeningRing { section, inside } if !matches!(section, RingSection::Tee { .. }) => {
                let (depth, width) = match section {
                    RingSection::Bar { height_mm, thk_mm } => Some((*height_mm, *thk_mm)),
                    RingSection::Angle { size } => two_numbers(size),
                    RingSection::Tee { .. } => None,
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
                let top = -ro * (contact_angle_deg.to_radians() / 2.0).det_cos();
                let bottom = -ro - height_mm;
                let half_axial = width_mm.max(base_plate.wid_mm) / 2.0;
                let half_lateral = base_plate.len_mm.max(2.0 * ro * (contact_angle_deg.to_radians() / 2.0).det_sin()) / 2.0;
                Solid::oriented_box(
                    [z, 0.0, 0.5 * (top + bottom)],
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [half_axial, half_lateral, 0.5 * (top - bottom).abs()],
                )
                .into_iter()
                .collect()
            }
            _ => support::resolve(doc, r, a, tables).map(|g| g.parts.iter().flat_map(part_bounds).collect()).unwrap_or_default(),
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
