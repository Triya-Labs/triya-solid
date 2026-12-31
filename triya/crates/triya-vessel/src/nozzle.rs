// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Nozzles: where each nozzle's axis is ([`frame`]), what its neck and pad are ([`resolve`]),
//! and the solid it adds to its host, computed without the kernel ([`expected_change`]) so the
//! kernel's result can be checked.
//!
//! # Frames (`vessel-schema.md` §4.1)
//! A nozzle axis is a line `origin + s · dir` (`dir` outward, unit). The azimuth `u` of
//! `angle_deg` follows `global.angle_zero` and `angle_sense`:
//! - vertical vessels (axis +Z): 0° is plant north = +Y (`plus_x`: +X), clockwise looking down,
//!   so 90° is +X;
//! - horizontal vessels (axis +X): 0° is the top (+Z; `plus_y`: +Y; `plus_x` is the axis and
//!   reads as the top), clockwise looking from the left end along +X, so 90° is −Y.
//!
//! `counterclockwise_from_above` turns the other way. `t = axis × u` is the circumferential
//! tangent (toward increasing counter-clockwise angle).
//!
//! On a cylinder the elevation is `axial.mm` from the datum (`ref: datum`) or from the host's
//! start (`ref: host_from`):
//! - `radial`: through the vessel axis along `u`; `s = 0` on the vessel axis.
//! - `hillside`: parallel to `u`, offset `offset_mm` along `t`; `s = 0` in the plane through the
//!   vessel axis.
//! - `tangential`: as hillside, default offset `R_in − neck_OD/2` (the neck's outside flush with
//!   the inside of the shell).
//! - `tilted`: `u` turned about the circumferential tangent through the point where the axis
//!   meets the shell's outside at the elevation (positive tilt points toward +axis); `s = 0`
//!   where the axis crosses the vessel axis.
//! - `square_to_wall`: square to the outside surface at the elevation (on a cylinder: radial).
//!
//! An `offset_mm` below 0 is to the other side.
//!
//! On a head (`axial` is not used; the head is the host):
//! A flat cover that closes an end counts as a head whose tangent line is its inside face, and a
//! cone that closes one takes both kinds of frame.
//! - `parallel_to_axis`: parallel to the vessel axis, outward, at `radius_mm` from it; `s = 0`
//!   in the head's tangent-line plane.
//! - `head_radial_at_r`: normal to the head's outside surface where that surface is
//!   `radius_mm` from the axis; `s = 0` on the outside surface.
//!
//! # Lean
//! `lean` turns any of these about the point where its axis leaves the host's outside, which stays
//! where it is. Its two angles are what the views square to them show: the axis runs along
//! `d + tan(tilt) a + tan(side) t`, with `d` the frame's direction, `a` along the vessel (on a head:
//! away from the vessel's axis, down the dish) and `t` as above. A `tilted` frame's own tilt adds
//! to `tilt_deg`. `s = 0` is then where the axis comes nearest the vessel's (a head: as its frame
//! says).
//!
//! # Projection
//! The flange face is `projection.mm` along the axis from: `cl`, the frame's reference (`s = 0`
//! for the cylinder frames, which is the vessel centreline; the tangent-line plane for both head
//! frames); `od`, where the axis leaves the host's outside surface; `insulation`, that plus
//! `global.insulation_thickness_mm`. Without one a new nozzle gets [`default_projection_mm`].
//!
//! # Neck and pad
//! The neck is the pipe of the B36.10 table (`schedule`, or the table's OD with `neck_thk_mm`), or
//! rolled from plate to its own diameter. A `hub` neck is thicker at the shell and tapers to the
//! pipe; a studding outlet is a thick round pad with the flange's face and tapped holes.
//! `set_in` necks pass through the wall and end flush with the inside surface, or
//! `inside_projection_mm` beyond it (a square cut at that distance from where the axis meets
//! the inside surface, or the wall itself where the host curves away further); `set_on` necks sit on the outside surface over a hole of the neck's
//! bore. Either way the joined solid is the host plus the neck outside it, less the bore; the
//! two differ in the welds, which the drawing shows. A pad is a plate of `thickness_mm` on the
//! host's outside, out to `width_mm` beyond the neck OD, conforming to the host.
//!
//! # A nozzle on a nozzle
//! The host may be another nozzle: its neck (past an elbow, its run) is a straight cylinder about
//! its own axis ([`neck_station`]) and everything above holds with that axis for the vessel's.
//! `axial` runs along the neck from the host's own host (from the elbow, on a run). 0° is up on a
//! neck that is not upright, clockwise looking at its face; on an upright one it is the vessel's
//! own 0° (a horizontal vessel's: toward its right end).
//!
//! # An elbow outside
//! With `outside_elbow` the projection runs to where the two centrelines meet and [`NozzleGeom`]
//! is the straight neck up to the elbow; the elbow, the run and what the run ends in are its
//! [`NozzleGeom::bend`]. [`NozzleGeom::tip`] is the end with the flange, whether there is an elbow
//! or not.
//!
//! # An elliptical neck
//! Its inside is an ellipse and its outside and pads are ellipses the same distance further out on
//! both axes; `neck_od` and every other "radius" is half the long axis ([`NozzleGeom::rim`]).

use cad_geom::det::DetMath as _;
use serde_json::json;
use triya_stdlib::{FlangeKind, TableSet};

use crate::bend::Bend;
use crate::emit::{self, CommandCall};
use crate::eval::{Detail, HeadShape, HeadSide, NeckHost, Profile, Resolved, Seat, Station};
use crate::model::{
    AngleSense, AngleZero, Attachment, AttachmentKind, AxialRef, Facing, Fitting, FlangeStandard, Frame, Global, Lean, LongAxis, NeckType,
    NozzleAttach, NozzleFlange, Orientation, ProjectionFrom, VesselDoc,
};
use crate::{Result, VesselError};

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 1e-12 && n.is_finite()).then(|| mul(a, 1.0 / n))
}

/// The vessel's axis.
pub fn vessel_axis(o: Orientation) -> V3 {
    match o {
        Orientation::Vertical => [0.0, 0.0, 1.0],
        Orientation::Horizontal => [1.0, 0.0, 0.0],
    }
}

/// `v` (perpendicular to the unit `k`) turned by `angle` about `k` (right hand).
fn turn(v: V3, k: V3, angle: f64) -> V3 {
    let (s, c) = angle.det_sin_cos();
    add(mul(v, c), mul(cross(k, v), s))
}

/// The outward radial direction at azimuth `deg` (see the module docs).
pub fn azimuth(g: &Global, deg: f64) -> V3 {
    let th = deg.to_radians();
    let ccw = g.angle_sense == AngleSense::CounterclockwiseFromAbove;
    match g.orientation {
        Orientation::Vertical => {
            let zero = if g.angle_zero == AngleZero::PlusX { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
            // Clockwise seen from above (looking along −Z) is a negative turn about +Z.
            turn(zero, [0.0, 0.0, 1.0], if ccw { th } else { -th })
        }
        Orientation::Horizontal => {
            let zero = if g.angle_zero == AngleZero::PlusY { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
            // Clockwise seen from the left end (looking along +X) is a positive turn about +X.
            turn(zero, [1.0, 0.0, 0.0], if ccw { -th } else { th })
        }
    }
}

/// The axis `host` is about: the vessel's, or a neck's own.
pub fn host_axis(gl: &Global, host: &Station) -> V3 {
    host.neck.map_or_else(|| vessel_axis(gl.orientation), |n| n.axis)
}

/// The outward direction at `deg` from a neck's own zero, clockwise looking at its face.
pub fn neck_azimuth(gl: &Global, n: &NeckHost, deg: f64) -> V3 {
    let th = deg.to_radians();
    turn(n.zero, n.axis, if gl.angle_sense == AngleSense::CounterclockwiseFromAbove { th } else { -th })
}

/// The angle (degrees) of the direction `u` about a neck: the inverse of [`neck_azimuth`].
pub fn neck_angle(gl: &Global, n: &NeckHost, u: V3) -> f64 {
    let th = dot(u, cross(n.axis, n.zero)).det_atan2(dot(u, n.zero)).to_degrees();
    if gl.angle_sense == AngleSense::CounterclockwiseFromAbove { th } else { -th }
}

/// [`azimuth`] on `host`: on a neck, about its own axis.
fn host_azimuth(gl: &Global, host: &Station, deg: f64) -> V3 {
    host.neck.map_or_else(|| azimuth(gl, deg), |n| neck_azimuth(gl, &n, deg))
}

/// The neck of nozzle `g` as the host of another nozzle: its pipe from the outside of the host (or
/// from the elbow) to its flange.
pub fn neck_station(gl: &Global, r: &Resolved, g: &NozzleGeom) -> Option<Station> {
    let host = r.station(&g.host)?;
    let end = g.tip();
    let (from, to) = (end.frame.s_outer, end.flange.map_or(end.s_neck_end, |f| f.back(end.s_face).min(end.s_neck_end)));
    let to = to - end.bevel.as_ref().map_or(0.0, Bevel::depth);
    if !(to > from) {
        return None;
    }
    let axis = end.frame.dir;
    let start = end.frame.at(from);
    let z = dot(start, axis);
    let up = [0.0, 0.0, 1.0];
    let upright = dot(axis, up).abs() > 0.999;
    let zero = match gl.orientation {
        _ if !upright => up,
        Orientation::Vertical => azimuth(gl, 0.0),
        Orientation::Horizontal => [1.0, 0.0, 0.0],
    };
    Some(Station {
        index: host.index,
        id: g.id.clone(),
        kind: "cylinder",
        z_from: z,
        z_to: z + to - from,
        r_from: end.neck_id() / 2.0,
        r_to: end.neck_id() / 2.0,
        thickness: end.neck_wall,
        profile: Profile::Straight,
        diameter_mm: end.neck_id(),
        envelope: false,
        tl: None,
        half_apex_deg: None,
        detail: Detail::None,
        drilling: None,
        axis_offset: sub(start, mul(axis, z)),
        eccentric: None,
        cover: None,
        neck: Some(NeckHost { axis, zero: unit(sub(zero, mul(axis, dot(zero, axis))))?, run: g.bend.is_some() }),
    })
}

/// The size a new nozzle gets on a neck of inside radius `r`: the largest of the usual branch
/// sizes no wider than half the bore, else the smallest.
pub fn branch_nps(r: f64, tables: &TableSet) -> &'static str {
    ["6", "4", "3", "2", "1-1/2", "1", "3/4"].into_iter().find(|n| tables.pipe(n, "80").is_some_and(|p| p.od <= r + 1e-9)).unwrap_or("1/2")
}

/// Where a point is relative to a host's wall surface `off` out from the inside (0: the inside
/// surface, the thickness: the outside): negative inside it, positive outside, about the
/// distance near the surface. `rho` is the distance from the vessel axis, `z` the axial
/// coordinate. `None` for hosts nozzles are not built on.
pub fn surface(st: &Station, rho: f64, z: f64, off: f64) -> Option<f64> {
    match (st.kind, st.profile) {
        ("cylinder", Profile::Straight) => Some(rho - (st.r_from + off)),
        ("head", Profile::Head { side, sf, dish, shape }) => {
            let (dir, tl, rs) = match side {
                HeadSide::CrownAtStart => (-1.0, st.z_to - sf, st.r_to),
                HeadSide::CrownAtEnd => (1.0, st.z_from + sf, st.r_from),
            };
            let w = (z - tl) * dir;
            if w <= 0.0 {
                return Some(rho - (rs + off));
            }
            Some(match shape {
                HeadShape::Ellipsoidal => {
                    let (a, b) = (rs + off, dish + off);
                    ((rho / a).det_hypot(w / b) - 1.0) * a.min(b)
                }
                HeadShape::Torispherical { crown_r: l, knuckle_r: r } => {
                    let c = ((l - r).det_powi(2) - (rs - r).det_powi(2)).max(0.0).sqrt();
                    // In the knuckle when the point is further from the axis, seen from the
                    // crown centre, than the knuckle centre is.
                    if rho * c >= (w + c) * (rs - r) { (rho - (rs - r)).det_hypot(w) - (r + off) } else { rho.det_hypot(w + c) - (l + off) }
                }
            })
        }
        ("cone", Profile::Conical { .. }) => st.cone_surface(rho, z, off),
        ("flat_cover", _) => st.cover.map(|side| match side {
            HeadSide::CrownAtStart => st.z_to - off - z,
            HeadSide::CrownAtEnd => z - st.z_from - off,
        }),
        _ => None,
    }
}

/// The host surface `off` at the point `p` (world coordinates; the host's axis may sit off the
/// vessel's, past an eccentric cone).
pub(crate) fn surface_at(st: &Station, axis: V3, p: V3, off: f64) -> Option<f64> {
    let p = sub(p, st.axis_offset);
    let z = dot(p, axis);
    if st.eccentric.is_some() {
        // Its circles, each about its own centre, as far as `emit::eccentric_within` has them; the wall is measured across the axis, as the
        // cone is lofted.
        let rho = norm(sub(sub(p, st.shift_at(z)), mul(axis, z)));
        let k = (z - st.z_from) / st.length();
        let (k0, k1) = st.eccentric_span(off);
        return Some((rho - (st.r_from + (st.r_to - st.r_from) * k + off)).max((k0 - k).max(k - k1) * st.length()));
    }
    let rho = norm(sub(p, mul(axis, z)));
    surface(st, rho, z, off)
}

/// The first `s` after `s0` (where the point is inside surface `off`) at which the axis line
/// crosses that surface, searching up to `s1`.
pub(crate) fn crossing(st: &Station, axis: V3, o: V3, d: V3, s0: f64, s1: f64, off: f64) -> Option<f64> {
    let f = |s: f64| surface_at(st, axis, add(o, mul(d, s)), off);
    if !(f(s0)? < 0.0) {
        return None;
    }
    let h = (st.thickness / 4.0).clamp(0.05, 2.0);
    let n = ((s1 - s0) / h).ceil();
    if !(n.is_finite() && n > 0.0 && n <= 1e6) {
        return None;
    }
    let mut a = s0;
    for i in 1..=(n as usize) {
        let b = (s0 + h * i as f64).min(s1);
        if f(b)? >= 0.0 {
            let (mut lo, mut hi) = (a, b);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if f(mid)? >= 0.0 { hi = mid } else { lo = mid }
            }
            return Some(0.5 * (lo + hi));
        }
        a = b;
    }
    None
}

/// The projection a nozzle gets when nobody gives one, from the outside of its shell or head to
/// its flange face (`projection.from = od`): 200 mm below NPS 20, 250 mm from NPS 20 up.
pub fn default_projection_mm(nps: &str) -> f64 {
    if nominal_inches(nps) >= 20.0 { 250.0 } else { 200.0 }
}

/// The nominal size `nps` in inches (0 for one that is not a number).
pub fn nominal_inches(nps: &str) -> f64 {
    // `"4"`, `"1/2"`, `"1-1/2"`: the inches, a part that is not a number counting nothing.
    let part = |p: &str| match p.split_once('/') {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?),
        None => p.parse::<f64>().ok(),
    };
    let nps = triya_stdlib::canonical_nps(nps);
    nps.split(['-', ' ']).filter_map(part).sum()
}

/// A nozzle's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NozzleFrame {
    /// The point `s = 0` (the `cl` projection reference) and the outward unit direction.
    pub origin: V3,
    pub dir: V3,
    /// Where the axis leaves the host's inside and outside surfaces.
    pub s_inner: f64,
    pub s_outer: f64,
    /// A point on the axis inside the vessel.
    pub s_cavity: f64,
}

impl NozzleFrame {
    pub fn at(&self, s: f64) -> V3 {
        add(self.origin, mul(self.dir, s))
    }
}

fn invalid(a: &Attachment, msg: impl std::fmt::Display) -> VesselError {
    VesselError::Invalid(format!("nozzle `{}`: {msg}", a.id))
}

/// A head's tangent-line position and the outward axial direction (+1/−1 along the axis).
fn head_tl(st: &Station) -> Option<(f64, f64, f64)> {
    match st.profile {
        Profile::Head { side: HeadSide::CrownAtStart, sf, .. } => Some((st.z_to - sf, -1.0, st.r_to)),
        Profile::Head { side: HeadSide::CrownAtEnd, sf, .. } => Some((st.z_from + sf, 1.0, st.r_from)),
        // A conical head: its large end, toward the apex.
        Profile::Conical { .. } if st.closes() => {
            if st.r_from <= 0.0 {
                Some((st.z_to, -1.0, st.r_to))
            } else {
                Some((st.z_from, 1.0, st.r_from))
            }
        }
        // A flat cover: its inside face.
        Profile::Straight => st.cover.map(|side| match side {
            HeadSide::CrownAtStart => (st.z_to, -1.0, st.r_from),
            HeadSide::CrownAtEnd => (st.z_from, 1.0, st.r_from),
        }),
        _ => None,
    }
}

/// Whether a nozzle on `host` can have the frame `f`. A cone that closes a stack takes both kinds.
pub fn frame_fits(host: &Station, f: &Frame) -> bool {
    if f.on_head() { host.takes() == Some(Seat::Head) } else { matches!(host.kind, "cylinder" | "cone") }
}

/// The frame a nozzle gets on `host` when nobody gives one: radial on a shell, parallel to the
/// axis on a head, `radius_mm` from it.
pub fn seat_frame(host: &Station, radius_mm: f64) -> Frame {
    if host.takes() == Some(Seat::Head) { Frame::ParallelToAxis { radius_mm } } else { Frame::Radial }
}

/// The outward normal of the host's outside surface at `p` (world, on it), from its slope along
/// each of `dirs` (unit and square to each other).
fn wall_normal<const N: usize>(host: &Station, ax: V3, p: V3, dirs: [V3; N]) -> Option<V3> {
    let h = 1e-4 * (host.r_from.max(host.r_to) + host.thickness);
    let mut n = [0.0; 3];
    for d in dirs {
        let at = |k: f64| surface_at(host, ax, add(p, mul(d, k)), host.thickness);
        n = add(n, mul(d, (at(h)? - at(-h)?) / (2.0 * h)));
    }
    unit(n)
}

/// How far back along `dir` from `p` (on the host's outside) the line is inside the vessel.
fn back_inside(host: &Station, ax: V3, p: V3, dir: V3) -> Option<f64> {
    let step = (host.thickness / 4.0).max(0.05);
    let mut s = 0.0;
    while s > -2.0 * (host.r_from.max(host.r_to) + host.thickness) {
        s -= step;
        if surface_at(host, ax, add(p, mul(dir, s)), 0.0).is_some_and(|v| v < 0.0) {
            return Some(s - step);
        }
    }
    None
}

/// The point of the line through `p` along `d` nearest the axis `ax` through `centre`.
fn nearest_to_axis(p: V3, d: V3, centre: V3, ax: V3) -> Option<V3> {
    let across = sub(d, mul(ax, dot(d, ax)));
    let k = dot(across, across);
    (k > 1e-9).then(|| sub(p, mul(d, dot(sub(p, centre), across) / k)))
}

/// The axis of nozzle `a` on `host`, for a neck of outside diameter `neck_od`.
pub fn frame(g: &Global, a: &Attachment, host: &Station, neck_od: f64) -> Result<NozzleFrame> {
    let ax = host_axis(g, host);
    let u = host_azimuth(g, host, a.angle_deg);
    let t = cross(ax, u);
    let lean = Some(a.lean()).filter(|l| l.side_deg != 0.0 || l.tilt_deg != 0.0 && !matches!(a.frame, Frame::Tilted { .. }));
    let lean = lean.or_else(|| Some(a.lean()).filter(|l| matches!(a.frame, Frame::Tilted { tilt_deg } if tilt_deg != l.tilt_deg)));
    let cyl_like = matches!(host.kind, "cylinder" | "cone");
    let head_like = host.kind == "head" || host.closes() || host.cover.is_some();
    let cyl_frame = !a.frame.on_head();
    let kind = match (cyl_frame, cyl_like, head_like) {
        (true, true, _) => "cylinder",
        (false, _, true) => "head",
        (true, false, true) => return Err(invalid(a, "on a head, use `parallel_to_axis` or `head_radial_at_r`")),
        (false, true, false) => return Err(invalid(a, "`parallel_to_axis` and `head_radial_at_r` are for nozzles on heads")),
        _ => return Err(VesselError::NotSupportedYet(format!("nozzle `{}` on a {} (`{}`)", a.id, host.kind, host.id))),
    };
    let mut ro = host.r_from + host.thickness;
    // A point of the vessel's axis at the nozzle's place, and what the axis is square to there.
    let mut centre = [0.0; 3];
    let (origin, dir, s_cavity) = match (kind, a.frame) {
        ("cylinder", f) => {
            let z = match a.axial.reference {
                AxialRef::Datum => a.axial.mm,
                AxialRef::HostFrom => host.z_from + a.axial.mm,
            };
            // A cone's radius at the elevation (its wall measured square to the cone).
            let ri = host.radius_at(z).ok_or_else(|| invalid(a, format!("at {z:.1} mm it is not on its host `{}`", host.id)))?;
            let slope = host.half_apex_deg.filter(|_| host.eccentric.is_none());
            ro = ri + host.thickness / slope.map_or(1.0, |d| d.to_radians().det_cos());
            let on_axis = add(mul(ax, z), host.shift_at(z));
            centre = on_axis;
            match f {
                Frame::Radial => (on_axis, u, 0.0),
                Frame::SquareToWall if host.kind == "cylinder" => (on_axis, u, 0.0),
                Frame::SquareToWall => {
                    let p = add(on_axis, mul(u, ro));
                    let d = wall_normal(host, ax, add(p, host.axis_offset), [u, t, ax])
                        .ok_or_else(|| invalid(a, "the wall has no one direction there"))?;
                    let o = nearest_to_axis(p, d, on_axis, ax).ok_or_else(|| invalid(a, "the wall is square to the vessel's axis there"))?;
                    (o, d, 0.0)
                }
                Frame::Hillside { offset_mm } | Frame::Tangential { offset_mm: Some(offset_mm) } => {
                    if offset_mm.abs() + neck_od / 2.0 > ri + 1e-9 {
                        return Err(invalid(
                            a,
                            format!("the offset {offset_mm} mm puts the neck (OD {neck_od}) outside the shell's inside radius {ri}"),
                        ));
                    }
                    (add(on_axis, mul(t, offset_mm)), u, 0.0)
                }
                Frame::Tangential { offset_mm: None } => (add(on_axis, mul(t, ri - neck_od / 2.0)), u, 0.0),
                // (leaning sideways too: the whole lean is made below, from the radial)
                Frame::Tilted { .. } if lean.is_some() => (on_axis, u, 0.0),
                Frame::Tilted { tilt_deg } => {
                    let (s, c) = tilt_deg.to_radians().det_sin_cos();
                    let d = add(mul(u, c), mul(ax, s));
                    // Through the shell's outside at the elevation; s = 0 on the vessel axis.
                    (sub(add(on_axis, mul(u, ro)), mul(d, ro / c)), d, 0.0)
                }
                Frame::ParallelToAxis { .. } | Frame::HeadRadialAtR { .. } => {
                    return Err(invalid(a, "`parallel_to_axis` and `head_radial_at_r` are for nozzles on heads"));
                }
            }
        }
        ("head", f) => {
            let (tl, out, rs) = head_tl(host).ok_or_else(|| invalid(a, "the host head is not resolved"))?;
            let ax_out = mul(ax, out);
            match f {
                Frame::ParallelToAxis { radius_mm } => {
                    if radius_mm + neck_od / 2.0 > rs {
                        return Err(invalid(a, format!("at radius {radius_mm} mm the neck (OD {neck_od}) leaves the head (inside radius {rs})")));
                    }
                    // (a flat cover's inside face is at the tangent line itself)
                    (add(mul(ax, tl), mul(u, radius_mm)), ax_out, if host.cover.is_some() { -host.thickness } else { 0.0 })
                }
                Frame::HeadRadialAtR { radius_mm } => {
                    if radius_mm >= rs {
                        return Err(invalid(a, format!("radius {radius_mm} mm is not on the dish (inside radius {rs})")));
                    }
                    // Where the outside surface is `radius_mm` from the axis, and its normal.
                    let start = add(mul(ax, tl), mul(u, radius_mm));
                    let w = crossing(host, ax, start, ax_out, 0.0, 4.0 * (rs + host.thickness), host.thickness)
                        .ok_or_else(|| invalid(a, "cannot find the head's outside surface"))?;
                    let p = add(start, mul(ax_out, w));
                    let n = wall_normal(host, ax, p, [u, ax_out]).ok_or_else(|| invalid(a, "the head's surface normal is undefined there"))?;
                    // Back inside: along −n until inside the inside surface (within the radius).
                    let s_cav = back_inside(host, ax, p, n).ok_or_else(|| invalid(a, "the normal does not enter the vessel"))?;
                    (p, n, s_cav)
                }
                _ => return Err(invalid(a, "on a head, use `parallel_to_axis` or `head_radial_at_r`")),
            }
        }
        (kind, _) => return Err(VesselError::NotSupportedYet(format!("nozzle `{}` on a {kind} (`{}`)", a.id, host.id))),
    };
    let mut origin = add(origin, host.axis_offset);
    let (mut dir, mut s_cavity) = (dir, s_cavity);
    if let Some(l) = lean {
        let reach = 4.0 * (ro + host.thickness) + host.length() + 1000.0;
        let s = crossing(host, ax, origin, dir, s_cavity, s_cavity + reach, host.thickness)
            .ok_or_else(|| invalid(a, "the axis does not meet the host's outside surface"))?;
        let p = add(origin, mul(dir, s));
        // Along the vessel, or away from its axis down a head's dish.
        let out = head_tl(host).map_or(1.0, |h| h.1);
        let along = if kind == "head" { mul(cross(t, dir), out) } else { cross(dir, t) };
        let along = unit(along).ok_or_else(|| invalid(a, "its frame has no direction to lean in there"))?;
        if l.tilt_deg.abs() >= 89.0 {
            return Err(invalid(a, format!("it leans {:.0}° in all; the most is 89°", l.tilt_deg)));
        }
        let lean = |deg: f64| deg.to_radians().det_tan();
        dir = unit(add(dir, add(mul(along, lean(l.tilt_deg)), mul(t, lean(l.side_deg))))).ok_or_else(|| invalid(a, "it has no direction"))?;
        origin = match a.frame {
            Frame::ParallelToAxis { .. } => {
                let (tl, ..) = head_tl(host).ok_or_else(|| invalid(a, "the host head is not resolved"))?;
                let down = dot(dir, ax);
                sub(p, mul(dir, (dot(p, ax) - tl) / down))
            }
            Frame::HeadRadialAtR { .. } => p,
            _ => nearest_to_axis(p, dir, add(centre, host.axis_offset), ax).ok_or_else(|| invalid(a, "it runs along the vessel's axis"))?,
        };
        s_cavity = dot(sub(p, origin), dir)
            + back_inside(host, ax, p, dir).ok_or_else(|| invalid(a, "leaning this far it does not reach the inside of the vessel; lean it less"))?;
    }
    let reach = 4.0 * (ro + host.thickness) + host.length() + 1000.0;
    let s_inner = crossing(host, ax, origin, dir, s_cavity, s_cavity + reach, 0.0)
        .ok_or_else(|| invalid(a, "the axis does not meet the host's inside surface"))?;
    let s_outer = crossing(host, ax, origin, dir, s_cavity, s_cavity + reach, host.thickness)
        .ok_or_else(|| invalid(a, "the axis does not meet the host's outside surface"))?;
    Ok(NozzleFrame { origin, dir, s_inner, s_outer, s_cavity })
}

/// The gap between the halves of a split pad (where their butt weld goes).
pub const PAD_GAP_MM: f64 = 3.0;

/// The tell-tale hole a pad gets when nobody gives its size: the tapping hole of an NPS 1/4
/// thread (7/16 in), the largest a pad's vent hole is usually tapped for.
pub const TELL_TALE_MM: f64 = 11.0;

/// A nozzle's reinforcing pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadGeom {
    pub od: f64,
    pub thickness: f64,
    /// In two halves, parted across the vessel's axis by [`PAD_GAP_MM`].
    pub halves: bool,
    /// Its tell-tale hole's diameter, on the vessel's axis seen across the nozzle, halfway across
    /// what shows of the pad: one toward the vessel's start, and one opposite in a split pad.
    pub tell_tale: Option<f64>,
}

impl PadGeom {
    /// A pad on a neck of outside diameter `od`.
    fn of(od: f64) -> impl Fn(&crate::model::Pad) -> PadGeom {
        move |p| PadGeom { od: od + 2.0 * p.width_mm, thickness: p.thickness_mm, halves: p.halves, tell_tale: p.tell_tale_mm }
    }
}

/// The weld bevel on a nozzle's plain end: its outline from the root face out, as (radius,
/// depth below the end).
#[derive(Clone, Debug, PartialEq)]
pub struct Bevel {
    pub angle_deg: f64,
    pub land: f64,
    pub outline: Vec<[f64; 2]>,
}

/// ASME B16.25's compound bevel: on a wall over 22 mm the groove closes in to 10° from 19 mm out
/// of the bore. Every angle is from the plane of the end.
const COMPOUND_BEVEL_WALL: f64 = 22.0;
const COMPOUND_BEVEL_AT: f64 = 19.0;
const COMPOUND_BEVEL_DEG: f64 = 10.0;

impl Bevel {
    /// On a pipe of outside radius `ro` and bore radius `ri`; `None` when the wall is too thin.
    pub fn new(w: &crate::model::WeldPrep, ri: f64, ro: f64) -> Option<Bevel> {
        if !(ro - ri > w.land_mm + 0.5) {
            return None;
        }
        let mut last = [ri + w.land_mm, 0.0];
        let mut outline = vec![last];
        let mut to = |r: f64, deg: f64| {
            last = [r, last[1] + (r - last[0]) * deg.to_radians().det_tan()];
            outline.push(last);
        };
        if ro - ri > COMPOUND_BEVEL_WALL && w.land_mm < COMPOUND_BEVEL_AT && w.angle_deg > COMPOUND_BEVEL_DEG {
            to(ri + COMPOUND_BEVEL_AT, w.angle_deg);
            to(ro, COMPOUND_BEVEL_DEG);
        } else {
            to(ro, w.angle_deg);
        }
        Some(Bevel { angle_deg: w.angle_deg, land: w.land_mm, outline })
    }

    /// How far down the pipe it reaches.
    pub fn depth(&self) -> f64 {
        self.outline.last().map_or(0.0, |p| p[1])
    }

    /// The outside radius `below` the end.
    pub fn radius(&self, below: f64) -> Option<f64> {
        self.outline.windows(2).find_map(|w| {
            let (a, b) = (w.first()?, w.get(1)?);
            (below >= a[1] && below < b[1]).then(|| a[0] + (b[0] - a[0]) * (below - a[1]) / (b[1] - a[1]))
        })
    }
}

/// A nozzle's flange, from its table row (mm). `s_face` is the gasket face: the top of the
/// raised face (RF, RTJ: the RTJ groove is not modelled in the beta) or the flat face (FF).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NozzleFlangeGeom {
    pub kind: FlangeKind,
    pub od: f64,
    pub bolt_circle: f64,
    pub bolt_count: u32,
    pub bolt_hole: f64,
    /// Ring thickness without the raised face.
    pub thickness: f64,
    pub hub_od: f64,
    /// The hub's diameter at the weld end (WN), else the neck OD.
    pub hub_weld_d: f64,
    /// From the hub's back to the ring face (without the raised face).
    pub length_through_hub: f64,
    pub rf_d: f64,
    pub rf_h: f64,
    /// Bore of a slip-on, lap-joint or socket-weld flange (the weld neck's is the neck's bore).
    pub bore: f64,
    /// Forged with its neck (long weld neck, heavy barrel): the ring only, the neck runs to its back.
    pub integral: bool,
    /// A lap-joint flange behind its stub end's lap: no raised face (`rf_h` is the lap's thickness).
    pub lap: bool,
    /// An RTJ groove in the face: pitch diameter, depth, width at the face.
    pub groove: Option<(f64, f64, f64)>,
    /// Stud diameter: the row's bolt size, else the hole less 3 mm.
    pub bolt_d: f64,
    /// A studding outlet's holes: tapped (`bolt_hole` is the stud's diameter) and this deep from
    /// the ring's face, not through it.
    pub tapped: Option<f64>,
    /// The mating flange's holes and ring thickness (this flange's own, but for a studding outlet).
    pub mating_hole: f64,
    pub mating_thk: f64,
    /// The first hole's angle about the axis from the centreline (180°/n: they straddle it).
    pub first_hole_deg: f64,
}

impl NozzleFlangeGeom {
    /// The ring's face and back.
    pub fn ring(&self, s_face: f64) -> (f64, f64) {
        let face = s_face - self.rf_h;
        (face, face - self.thickness)
    }

    /// The back of the hub (the weld end of a weld neck); the ring's back for a blind.
    pub fn back(&self, s_face: f64) -> f64 {
        let (face, back) = self.ring(s_face);
        match self.kind {
            FlangeKind::Blind => back,
            _ => face - self.length_through_hub.max(self.thickness),
        }
    }
}

/// A nozzle, resolved (all mm along its axis).
#[derive(Clone, Debug, PartialEq)]
pub struct NozzleGeom {
    pub id: String,
    /// The host element.
    pub host: String,
    pub frame: NozzleFrame,
    /// The neck at the shell. Its bore runs through to the face.
    pub neck_od: f64,
    pub neck_wall: f64,
    /// The pipe's outside diameter: the neck's, but for a hub, an outlet and a studding outlet.
    pub pipe_od: f64,
    /// A reinforcing hub: where its straight part ends and where its taper reaches the pipe.
    pub hub: Option<(f64, f64)>,
    /// Where the neck starts (its inner end; for a flush `set_in` neck, where the axis meets
    /// the inside surface) and the flange face.
    pub s_start: f64,
    pub s_face: f64,
    /// Where the neck pipe ends: the weld end of a weld-neck flange, inside a slip-on, the back
    /// of a blind; the face without a flange.
    pub s_neck_end: f64,
    pub flange: Option<NozzleFlangeGeom>,
    pub attach: NozzleAttach,
    pub inside_projection: f64,
    pub pad: Option<PadGeom>,
    pub manway: bool,
    /// A manway with a davit (its cover hangs from it, Plan-2 D1.5).
    pub davit: bool,
    /// The neck's outside diameter at the face when it tapers (a branch outlet: `neck_od` at the
    /// host's outside, this at the face).
    pub neck_top_od: Option<f64>,
    /// A socket counterbored into the face: diameter and depth (a socket-weld coupling).
    pub socket: Option<(f64, f64)>,
    /// A stub end's lap at the face: diameter and thickness (a lap-joint flange sits behind it).
    pub lap: Option<(f64, f64)>,
    /// The weld preparation of a plain end.
    pub bevel: Option<Bevel>,
    /// Pads stacked on `pad` (each `od` and `thickness`).
    pub extra_pads: Vec<PadGeom>,
    /// A forged fitting in place of the pipe neck: `coupling 3000 full`, `outlet STD`.
    pub fitting: Option<String>,
    /// The neck came from a table row not marked verified.
    pub unverified_table: bool,
    pub warnings: Vec<String>,
    /// The elbow past this neck, and the run it turns into.
    pub bend: Option<Box<Bend>>,
    /// An elliptical neck.
    pub oval: Option<OvalGeom>,
}

/// An elliptical neck's shape: every curve about its axis is an ellipse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OvalGeom {
    /// The unit direction of the long axis, across the nozzle.
    pub long: V3,
    /// How much shorter the short half axis is than the long one, for every curve.
    pub less: f64,
    /// The inside cover's plate.
    pub cover_thk: f64,
}

impl NozzleGeom {
    /// The inside diameter (an elliptical neck's along its long axis).
    pub fn neck_id(&self) -> f64 {
        self.neck_od - 2.0 * self.neck_wall
    }

    /// The end the flange is on, along its own axis: this neck, or the run past the elbow.
    pub fn tip(&self) -> &NozzleGeom {
        self.bend.as_ref().map_or(self, |b| &b.tip)
    }

    /// Two unit directions across the nozzle: an elliptical one's long and short axes.
    pub fn across(&self) -> (V3, V3) {
        match self.oval {
            Some(o) => (o.long, cross(self.frame.dir, o.long)),
            None => perpendiculars(self.frame.dir),
        }
    }

    /// The point at `th` on the curve of radius `r` about the axis (an ellipse of that long half
    /// axis), from the axis.
    pub fn rim(&self, r: f64, th: f64) -> V3 {
        let (e1, e2) = self.across();
        let (s, c) = th.det_sin_cos();
        let k = self.reach_at(r, th);
        add(mul(e1, k * c), mul(e2, k * s))
    }

    /// How far the curve of radius `r` is from the axis at the angle `th` from the long axis.
    fn reach_at(&self, r: f64, th: f64) -> f64 {
        match self.oval {
            Some(o) if r > o.less => {
                let b = r - o.less;
                let (s, c) = th.det_sin_cos();
                r * b / (b * c).det_hypot(r * s)
            }
            Some(_) => 0.0,
            None => r,
        }
    }

    /// How far the curve of radius `r` is from the axis along the unit direction `v`.
    pub fn reach(&self, r: f64, v: V3) -> f64 {
        let (e1, e2) = self.across();
        self.reach_at(r, dot(v, e2).det_atan2(dot(v, e1)))
    }

    /// The unit normal, outward, of the curve that is `reach` from the axis along `e`.
    pub fn outward(&self, reach: f64, e: V3) -> V3 {
        let Some(o) = self.oval else { return e };
        let (e1, e2) = self.across();
        let (x, y) = (reach * dot(e, e1), reach * dot(e, e2));
        // The half axes of the ellipse of this family through the point, by halving.
        let (mut lo, mut hi) = (o.less + 1e-6, reach + 2.0 * o.less + 1.0);
        for _ in 0..60 {
            let a = 0.5 * (lo + hi);
            if (x / a).det_powi(2) + (y / (a - o.less)).det_powi(2) > 1.0 { lo = a } else { hi = a }
        }
        let (a, b) = (hi, hi - o.less);
        unit(add(mul(e1, x / (a * a)), mul(e2, y / (b * b)))).unwrap_or(e)
    }

    /// The area inside the curve of radius `r`.
    pub fn area(&self, r: f64) -> f64 {
        std::f64::consts::PI * r * (r - self.oval.map_or(0.0, |o| o.less)).max(0.0)
    }

    /// The largest radius about the axis the nozzle touches the host within.
    pub fn footprint_r(&self) -> f64 {
        self.pad.map_or(self.neck_od / 2.0, |p| p.od / 2.0)
    }

    /// The neck's outside radius at `s` (a tapered outlet runs from `neck_od` at the host's
    /// outside to `neck_top_od` at the face, straight on beyond both; a hub is `neck_od` as far
    /// as its taper and the pipe after it; a bevelled end narrows).
    pub fn neck_r(&self, s: f64) -> f64 {
        self.bevel.as_ref().and_then(|b| b.radius(self.s_neck_end - s)).unwrap_or_else(|| self.square_r(s))
    }

    /// [`Self::neck_r`] before the end is bevelled.
    fn square_r(&self, s: f64) -> f64 {
        if let Some((s0, s1)) = self.hub {
            let k = if s1 > s0 { ((s - s0) / (s1 - s0)).clamp(0.0, 1.0) } else { f64::from(u8::from(s > s0)) };
            return (self.neck_od + (self.pipe_od - self.neck_od) * k) / 2.0;
        }
        match self.neck_top_od {
            Some(top) if self.s_face > self.frame.s_outer => {
                let k = (s - self.frame.s_outer) / (self.s_face - self.frame.s_outer);
                (self.neck_od + (top - self.neck_od) * k) / 2.0
            }
            _ => self.neck_od / 2.0,
        }
    }

    /// The bore's radius at `s` (a socket counterbore near the face).
    pub fn bore_r(&self, s: f64) -> f64 {
        match self.socket {
            Some((d, depth)) if s >= self.s_face - depth => d / 2.0,
            _ => self.neck_id() / 2.0,
        }
    }

    /// The neck from `from` to its end as frusta: (start, end, outside radius at each).
    pub fn neck_frusta(&self, from: f64) -> Vec<(f64, f64, f64, f64)> {
        let to = self.s_neck_end;
        let mut at = vec![from, to];
        let bevel = self.bevel.iter().flat_map(|b| b.outline.iter().map(|p| to - p[1]));
        at.extend(self.hub.iter().flat_map(|h| [h.0, h.1]).chain(bevel).filter(|s| *s > from + 1e-6 && *s < to - 1e-6));
        at.sort_by(f64::total_cmp);
        at.windows(2).filter_map(|w| Some((*w.first()?, *w.get(1)?))).map(|(a, b)| (a, b, self.neck_r(a), self.neck_r(b))).collect()
    }

    /// The neck's metal from `from` to its end.
    pub fn neck_volume(&self, from: f64) -> f64 {
        let to = self.s_neck_end;
        if self.oval.is_some() {
            return ((self.area(self.neck_od / 2.0) - self.area(self.neck_id() / 2.0)) * (to - from)).max(0.0);
        }
        let outside: f64 = self.neck_frusta(from).iter().map(|(a, b, r0, r1)| (b - a) * (r0 * r0 + r0 * r1 + r1 * r1) / 3.0).sum();
        let r = self.neck_id() / 2.0;
        std::f64::consts::PI * (outside - r * r * (to - from)).max(0.0)
    }

    /// Where the nozzle's own metal ends: the face with a lap, else the neck's end.
    pub fn s_end(&self) -> f64 {
        if self.lap.is_some() { self.s_face } else { self.s_neck_end }
    }

    /// Every pad, innermost first: (outside diameter, its underside and its top as offsets from
    /// the host's inside surface).
    pub fn pads(&self, host_t: f64) -> Vec<(f64, f64, f64)> {
        let mut out = Vec::new();
        let mut base = host_t;
        for p in self.pad.iter().chain(self.extra_pads.iter()) {
            out.push((p.od, base, base + p.thickness));
            base += p.thickness;
        }
        out
    }

    /// All the pads' thickness.
    pub fn pads_thickness(&self) -> f64 {
        self.pad.iter().chain(self.extra_pads.iter()).map(|p| p.thickness).sum()
    }
}

/// Nozzle `a` of `doc` against its resolved host, with pipe rows from `tables`.
pub fn resolve(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet) -> Result<NozzleGeom> {
    match &a.kind {
        AttachmentKind::Nozzle { outside_elbow: Some(e), .. } => crate::bend::resolve(doc, r, a, e, tables),
        _ => resolve_at(doc, r, a, tables, None),
    }
}

/// [`resolve`] without its elbow; `run`: the axis and the length of a run past one, which stands
/// on no host.
pub(crate) fn resolve_at(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet, run: Option<(NozzleFrame, f64)>) -> Result<NozzleGeom> {
    let AttachmentKind::Nozzle {
        nps,
        schedule,
        neck_thk_mm,
        projection,
        inside_projection_mm,
        attach,
        pad,
        manway,
        flange,
        neck_type,
        neck_od_mm,
        bore_mm,
        fitting,
        extra_pads,
        hub,
        weld_prep,
        oval,
        ..
    } = &a.kind
    else {
        return Err(VesselError::Invalid(format!("attachment `{}` is not a nozzle", a.id)));
    };
    let host = r.station(&a.host).ok_or_else(|| invalid(a, format!("no element `{}`", a.host)))?;
    let mut warnings = Vec::new();
    let mut unverified_table = false;
    let canonical = triya_stdlib::canonical_nps(nps);
    let rolled = *neck_type == NeckType::Rolled;
    let (pipe_od, pipe_wall) = match (schedule, neck_thk_mm) {
        (_, Some(t)) if rolled => match (neck_od_mm, oval.map(|o| o.long_mm).or(*bore_mm)) {
            (Some(od), _) => (*od, *t),
            (None, Some(b)) => (b + 2.0 * t, *t),
            (None, None) => return Err(invalid(a, "a rolled neck needs `neck_od_mm` or `bore_mm`")),
        },
        _ if rolled => return Err(invalid(a, "a rolled neck needs `neck_thk_mm`")),
        (_, Some(t)) => {
            let row = tables.pipe_rows().find(|p| p.nps == canonical).ok_or_else(|| invalid(a, format!("no pipe NPS {nps} in the tables")))?;
            (row.od, *t)
        }
        (Some(sch), None) => {
            let row = tables.pipe(nps, sch).ok_or_else(|| invalid(a, format!("no pipe NPS {nps} schedule {sch} in the tables")))?;
            if !row.verified.is_trusted() {
                unverified_table = true;
                warnings.push(format!("nozzle `{}`: pipe row {} is {:?} in its table", a.id, row.size_key(), row.verified));
            }
            (row.od, row.wall)
        }
        (None, None) => {
            let weight = match fitting {
                Some(Fitting::Outlet { weight }) => weight.as_str(),
                _ => "STD",
            };
            let row = tables.pipe(nps, weight).ok_or_else(|| invalid(a, format!("give `schedule` or `neck_thk_mm` (no NPS {nps} {weight} pipe)")))?;
            if fitting.is_none() {
                warnings.push(format!("nozzle `{}`: no schedule given; STD wall {} mm", a.id, row.wall));
            }
            (row.od, row.wall)
        }
    };
    if !(pipe_wall > 0.0 && 2.0 * pipe_wall < pipe_od) {
        return Err(invalid(a, format!("neck wall {pipe_wall} mm does not fit OD {pipe_od}")));
    }
    let pipe_bore = bore_mm.unwrap_or(pipe_od - 2.0 * pipe_wall);
    if !(pipe_bore > 0.0 && pipe_bore < pipe_od) {
        return Err(invalid(a, format!("the bore {pipe_bore} mm leaves no wall in a neck of OD {pipe_od}")));
    }
    // What the flange is on: the pipe, whatever stands round it at the shell.
    let tube_wall = (pipe_od - pipe_bore) / 2.0;
    // A studding outlet's body is as wide as its face, so its flange comes first.
    let studding = match flange.as_ref().filter(|f| f.kind == FlangeKind::Studding) {
        Some(f) => Some(nozzle_flange(a, tables, nps, f, pipe_od, tube_wall, &mut warnings, &mut unverified_table)?),
        None => None,
    };
    let integral = matches!(neck_type, NeckType::Lwn | NeckType::HeavyBarrel) || flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Lwn);
    // The neck: pipe, a forged neck (its OD the WN row's hub, or `neck_od_mm`), or a fitting.
    let mut neck_top_od = None;
    let mut socket = None;
    let mut fitting_name = None;
    let mut fitting_height = None;
    let (od, wall) = match fitting {
        _ if studding.is_some() => {
            let od = studding.map_or(pipe_od, |f| f.od);
            (od, (od - pipe_bore) / 2.0)
        }
        None if *neck_type == NeckType::Hub => {
            let h = hub.ok_or_else(|| invalid(a, "a hub neck needs `hub`"))?;
            if !(h.thk_mm > tube_wall) {
                return Err(invalid(a, format!("the hub ({} mm thick) must be thicker than the pipe ({tube_wall:.2} mm)", h.thk_mm)));
            }
            (pipe_bore + 2.0 * h.thk_mm, h.thk_mm)
        }
        Some(Fitting::Coupling { class, full }) => {
            let row = tables
                .coupling(nps, &class.to_string())
                .ok_or_else(|| invalid(a, format!("no B16.11 class {class} coupling NPS {nps} in the tables")))?;
            if !row.verified.is_trusted() {
                unverified_table = true;
                warnings.push(format!("nozzle `{}`: coupling row {} is {:?} in its table", a.id, row.size_key(), row.verified));
            }
            socket = Some((row.socket_bore, row.socket_depth));
            fitting_name = Some(format!("coupling {class} {}", if *full { "full" } else { "half" }));
            fitting_height = Some(if *full { row.full_length() } else { row.half_length() });
            (row.od(), (row.od() - row.bore) / 2.0)
        }
        Some(Fitting::Outlet { weight }) => {
            let row = tables.outlet(nps, weight).ok_or_else(|| invalid(a, format!("no MSS SP-97 {weight} outlet NPS {nps} in the tables")))?;
            if !row.verified.is_trusted() {
                unverified_table = true;
                warnings.push(format!("nozzle `{}`: outlet row {} is {:?} in its table", a.id, row.size_key(), row.verified));
            }
            if !(row.base_d > pipe_od) {
                return Err(invalid(a, format!("outlet row {} has a base {} no wider than the pipe {pipe_od}", row.size_key(), row.base_d)));
            }
            neck_top_od = Some(pipe_od);
            fitting_name = Some(format!("outlet {weight}"));
            fitting_height = Some(row.height);
            (row.base_d, (row.base_d - pipe_bore) / 2.0)
        }
        None if integral => {
            let hub = match (neck_od_mm, flange) {
                (Some(d), _) => *d,
                (None, Some(f)) if f.standard == FlangeStandard::Custom => f
                    .dims
                    .and_then(|d| d.hub_od_mm)
                    .ok_or_else(|| invalid(a, "a forged neck on a custom flange needs `neck_od_mm` or `flange.dims.hub_od_mm`"))?,
                (None, Some(f)) => {
                    let row = tables.flange_in(standard_name(f.standard), nps, &f.class_key(), FlangeKind::Wn).ok_or_else(|| {
                        invalid(a, format!("no WN flange row {nps}/{} for the forged neck's OD (give `neck_od_mm`)", f.class_key()))
                    })?;
                    row.hub_od
                }
                (None, None) => return Err(invalid(a, "a forged neck needs `neck_od_mm` (or a flange whose WN hub sets it)")),
            };
            (hub, (hub - pipe_bore) / 2.0)
        }
        None => match bore_mm {
            Some(b) => (pipe_od, (pipe_od - b) / 2.0),
            None => (pipe_od, pipe_wall),
        },
    };
    if !(wall > 0.0 && 2.0 * wall < od) {
        return Err(invalid(a, format!("the bore leaves no wall in a neck of OD {od}")));
    }
    if let Some((b, _)) = socket
        && !(b < od)
    {
        return Err(invalid(a, "the coupling's socket is wider than its body"));
    }
    let f = match run {
        Some((f, _)) => f,
        None => frame(&doc.global, a, host, od)?,
    };
    if let Some(n) = host.neck.filter(|_| run.is_none()) {
        let what = if n.run { "run" } else { "neck" };
        if od > 2.0 * host.r_from + 1e-6 {
            return Err(invalid(a, format!("its neck (OD {od}) is wider than the bore of the {what} it sits on ({:.1})", 2.0 * host.r_from)));
        }
        let widest = 2.0 * (host.r_from + host.thickness);
        if pad.as_ref().is_some_and(|p| od + 2.0 * p.width_mm > widest) {
            return Err(invalid(a, format!("its pad is wider than the {what} it sits on (OD {widest:.1})")));
        }
    }
    let mut s_face = match projection.from {
        _ if run.is_some() => run.map_or(0.0, |r| r.1),
        ProjectionFrom::Cl => projection.mm,
        ProjectionFrom::Od => f.s_outer + projection.mm,
        ProjectionFrom::Insulation => f.s_outer + doc.global.insulation_thickness_mm + projection.mm,
    };
    if let (Some(Fitting::Outlet { .. }), Some(h)) = (fitting, fitting_height) {
        // An outlet's height is its table's: the face is that far off the host's outside.
        if (s_face - (f.s_outer + h)).abs() > 1.0 {
            warnings.push(format!("nozzle `{}`: the outlet's face is its table height {h} mm off the shell; the projection is not used", a.id));
        }
        s_face = f.s_outer + h;
    }
    let pads: Vec<PadGeom> = pad.iter().chain(extra_pads.iter()).map(PadGeom::of(od)).collect();
    let pad = pads.first().copied();
    let extra: Vec<PadGeom> = pads.iter().skip(1).copied().collect();
    let pads_t: f64 = pads.iter().map(|p| p.thickness).sum();
    let clear = f.s_outer + pads_t;
    if run.is_some() && !(s_face > clear) {
        return Err(invalid(a, format!("the run ({s_face:.0} mm from the elbow's centre) ends inside the elbow ({clear:.0}); lengthen it")));
    }
    if run.is_none() && !(s_face > clear + 1.0) {
        return Err(invalid(
            a,
            format!(
                "the flange face ({s_face:.1} mm along the axis) is not outside the shell{} ({clear:.1})",
                if pad.is_some() { " and pad" } else { "" }
            ),
        ));
    }
    // A hub and a studding outlet are wider at the shell than the pipe the flange is on.
    let (tube_od, tube_wall) = if neck_type == &NeckType::Hub || studding.is_some() { (pipe_od, tube_wall) } else { (od, wall) };
    let mut flange = match flange {
        _ if studding.is_some() => studding,
        Some(fl) => Some(nozzle_flange(a, tables, nps, fl, tube_od, tube_wall, &mut warnings, &mut unverified_table)?),
        None => None,
    };
    let mut lap = None;
    if let Some(fl) = flange.as_mut().filter(|f| f.kind != FlangeKind::Studding) {
        if integral {
            // The ring only: the forged neck runs to its back.
            fl.integral = true;
            fl.hub_od = od;
            fl.hub_weld_d = od;
            fl.length_through_hub = fl.thickness;
            if !(od / 2.0 < fl.bolt_circle / 2.0 - fl.bolt_hole / 2.0) {
                return Err(invalid(a, format!("the forged neck (OD {od}) reaches the bolt holes")));
            }
        }
        if fl.kind == FlangeKind::Lj {
            // The stub end's lap (its OD the raised face's, as thick as the pipe) carries the
            // gasket; the flange sits loose behind it.
            let d = if fl.rf_d > tube_od { fl.rf_d } else { (tube_od + fl.bolt_circle - fl.bolt_hole) / 2.0 };
            lap = Some((d, tube_wall));
            fl.lap = true;
            fl.rf_h = tube_wall;
            fl.rf_d = 0.0;
        }
    }
    if *neck_type == NeckType::Forged {
        warnings.push(format!("nozzle `{}`: forged neck modelled as pipe of the same OD and wall", a.id));
    }
    if let (Some(Fitting::Coupling { .. }), Some(h)) = (fitting, fitting_height) {
        let from = if *attach == NozzleAttach::SetOn { f.s_outer } else { f.s_inner };
        if ((s_face - from) - h).abs() > 2.0 {
            warnings.push(format!(
                "nozzle `{}`: the coupling is {:.1} mm long here, its table length is {h} mm (check the projection)",
                a.id,
                s_face - from
            ));
        }
    }
    let s_neck_end = match flange {
        None => s_face,
        Some(fl) if fl.integral => fl.ring(s_face).1,
        Some(fl) => match fl.kind {
            FlangeKind::Wn | FlangeKind::Lwn | FlangeKind::Blind | FlangeKind::Studding => fl.back(s_face),
            // The stub runs to the lap's back.
            FlangeKind::Lj => s_face - tube_wall,
            // The pipe stops one wall short of the ring face inside a slip-on (fillet weld).
            FlangeKind::So | FlangeKind::Sw | FlangeKind::Th => fl.ring(s_face).0 - tube_wall,
        },
    };
    if let Some(fl) = flange.filter(|_| run.is_some())
        && !(fl.back(s_face).min(s_neck_end) >= clear - 1e-6)
    {
        let least = s_face + clear - fl.back(s_face).min(s_neck_end);
        return Err(invalid(
            a,
            format!("the {} flange on the run does not clear the elbow; make the run at least {:.0} mm", fl.kind.code(), least.ceil()),
        ));
    }
    if let Some(fl) = flange.filter(|_| run.is_none())
        && !(fl.back(s_face) > clear + 1.0)
    {
        return Err(invalid(
            a,
            format!(
                "the {} flange's back ({:.1} mm along the axis) is not outside the shell ({clear:.1}); lengthen the projection",
                fl.kind.code(),
                fl.back(s_face)
            ),
        ));
    }
    let mut bevel = None;
    if let Some(w) = weld_prep.as_ref().filter(|_| flange.is_none() && fitting.is_none()) {
        bevel = Bevel::new(w, tube_od / 2.0 - tube_wall, tube_od / 2.0).filter(|b| b.depth() < s_face - clear);
        if bevel.is_none() {
            warnings.push(format!("nozzle `{}`: no room for a {}° weld bevel on a {tube_wall:.1} mm wall; its end is square", a.id, w.angle_deg));
        }
    }
    let s_start = match attach {
        NozzleAttach::SetIn => f.s_inner - inside_projection_mm,
        NozzleAttach::SetOn if *inside_projection_mm > 0.0 => return Err(invalid(a, "a set-on neck has no inside projection")),
        NozzleAttach::SetOn => f.s_outer,
    };
    let hub = match hub.filter(|_| *neck_type == NeckType::Hub) {
        Some(h) => {
            let s0 = f.s_outer + h.height_mm;
            let s1 = s0 + (od - tube_od) / 2.0 / h.bevel_deg.to_radians().det_tan();
            let end = flange.map_or(s_neck_end - bevel.as_ref().map_or(0.0, Bevel::depth), |fl| fl.back(s_face).min(s_neck_end));
            if !(s1 <= end + 1e-6) {
                return Err(invalid(
                    a,
                    format!(
                        "the hub and its taper end {:.1} mm off the shell, past the neck's end ({:.1}); lengthen the projection",
                        s1 - f.s_outer,
                        end - f.s_outer
                    ),
                ));
            }
            Some((s0, s1))
        }
        None => None,
    };
    let mut g = NozzleGeom {
        id: a.id.clone(),
        host: host.id.clone(),
        frame: f,
        neck_od: od,
        neck_wall: wall,
        pipe_od: if fitting.is_some() { pipe_od } else { tube_od },
        hub,
        s_start,
        s_face,
        s_neck_end,
        flange,
        attach: *attach,
        inside_projection: *inside_projection_mm,
        pad,
        manway: manway.is_some(),
        davit: manway.is_some_and(|m| m.davit),
        neck_top_od,
        socket,
        lap,
        bevel,
        extra_pads: extra,
        fitting: fitting_name,
        unverified_table,
        warnings,
        bend: None,
        oval: oval.map(|o| {
            // Around the vessel, or across that: along its axis (on a head: toward it).
            let ax = host_axis(&doc.global, host);
            let along = unit(sub(ax, mul(f.dir, dot(ax, f.dir))))
                .filter(|_| dot(ax, f.dir).abs() < 0.999)
                .unwrap_or_else(|| host_azimuth(&doc.global, host, a.angle_deg));
            let long = if o.long_axis == LongAxis::Along { along } else { cross(f.dir, along) };
            OvalGeom { long, less: (o.long_mm - o.short_mm) / 2.0, cover_thk: o.cover_thk_mm.unwrap_or(crate::oval::COVER_THK_MM) }
        }),
    };
    if run.is_some() {
        return Ok(g);
    }
    g.frame.s_cavity = settle_cavity(&doc.global, host, &g);
    if a.lean() != Lean::default() && !opens_inside(&doc.global, host, &g) {
        return Err(invalid(a, format!("leaning this way its neck (OD {od}) runs into the wall of `{}` inside; lean it less or move it", host.id)));
    }
    footprint_on_host(&doc.global, a, host, &g)?;
    if let Some(t) = crate::clear::touches(doc, r, a, &g, 0.0).filter(|_| fitting.is_none()) {
        g.warnings.push(format!("nozzle `{}`: {}", a.id, t.text(&t.element)));
    }
    Ok(g)
}

/// The standard as the tables name it.
pub fn standard_name(s: FlangeStandard) -> &'static str {
    match s {
        FlangeStandard::B16_5 => "B16.5",
        FlangeStandard::B16_47A => "B16.47A",
        FlangeStandard::B16_47B => "B16.47B",
        FlangeStandard::En1092_1 => "EN 1092-1",
        FlangeStandard::Custom => "custom",
    }
}

/// The nozzle's flange from its table row.
#[allow(clippy::too_many_arguments)]
fn nozzle_flange(
    a: &Attachment,
    tables: &TableSet,
    nps: &str,
    f: &NozzleFlange,
    neck_od: f64,
    wall: f64,
    warnings: &mut Vec<String>,
    unverified: &mut bool,
) -> Result<NozzleFlangeGeom> {
    if f.standard == FlangeStandard::Custom {
        return custom_flange(a, f, neck_od, wall, warnings);
    }
    let standard = standard_name(f.standard);
    let class = f.class_key();
    // Long weld necks are not in the tables: the WN row's ring and drilling; the neck is forged
    // with the ring (its OD the WN hub's). A studding outlet has the WN row's face.
    let kind = if matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding) { FlangeKind::Wn } else { f.kind };
    let row = tables
        .flange_in(standard, nps, &class, kind)
        .ok_or_else(|| invalid(a, format!("no {standard} flange row {nps}/{class}/{} in the loaded tables", kind.code())))?;
    if !row.verified.is_trusted() {
        *unverified = true;
        warnings.push(format!("nozzle `{}`: flange row {} is {:?} in its table", a.id, row.size_key(), row.verified));
    }
    let bolt_hole = row.bolt_hole_mm().ok_or_else(|| invalid(a, format!("cannot read the bolt size `{}`", row.bolt_size)))?;
    let rf_h = match f.facing {
        Facing::Ff => 0.0,
        // (NPS 22 rows have no raised-face diameter)
        Facing::Rf if row.raised_face_d <= 0.0 && kind != FlangeKind::Lj => {
            warnings.push(format!("nozzle `{}`: flange row {} has no raised-face diameter; the face is drawn flat", a.id, row.size_key()));
            0.0
        }
        Facing::Rf | Facing::Rtj => row.raised_face_h,
    };
    // The ring-joint groove (ASME B16.5 Table 5, `fittings` rows): a trapezoid of 23° sides cut
    // into the face at the ring's pitch diameter.
    let groove = if f.facing == Facing::Rtj {
        match tables.ring_groove(nps, &class).filter(|_| f.standard != FlangeStandard::En1092_1) {
            Some(g) => {
                if !g.verified.is_trusted() {
                    *unverified = true;
                    warnings.push(format!("nozzle `{}`: ring groove row {} is {:?} in its table", a.id, g.size_key(), g.verified));
                }
                Some((g.pitch_d, g.depth, g.width, g.raised_d))
            }
            None => {
                warnings.push(format!(
                    "nozzle `{}`: no ring-groove row for {} {}; the face is drawn without its groove",
                    a.id,
                    f.size(nps),
                    f.rating()
                ));
                None
            }
        }
    } else {
        None
    };
    // An RTJ face is raised to K (the ring-groove row's), else to just past the groove (3 mm).
    let rtj_rf_d = groove.map(|(p, _, w, k)| k.unwrap_or((p + w + 6.0).max(row.raised_face_d)));
    let groove = groove.map(|(p, d, w, _)| (p, d, w));
    let mut g = NozzleFlangeGeom {
        kind: f.kind,
        od: row.od,
        bolt_circle: row.bolt_circle,
        bolt_count: row.bolt_count,
        bolt_hole,
        thickness: row.thickness,
        hub_od: row.hub_od,
        hub_weld_d: row.hub_weld_d.unwrap_or(neck_od),
        length_through_hub: row.length_through_hub,
        rf_d: if rf_h > 0.0 { rtj_rf_d.unwrap_or(row.raised_face_d) } else { 0.0 },
        rf_h,
        // (a threaded flange's bore is the pipe's thread)
        bore: if kind == FlangeKind::Th { neck_od } else { row.bore.unwrap_or(neck_od + 1.6) },
        integral: false,
        lap: false,
        groove,
        bolt_d: row.bolt_diameter_mm().unwrap_or((bolt_hole - 3.0).max(0.5 * bolt_hole)),
        tapped: None,
        mating_hole: bolt_hole,
        mating_thk: row.thickness,
        first_hole_deg: f.holes.first_deg(row.bolt_count),
    };
    if kind == FlangeKind::Wn && !matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding) {
        if matches!(a.kind, AttachmentKind::Nozzle { neck_type: NeckType::Rolled, .. }) {
            // The weld end is turned to the neck it goes on, as far as the hub is wide enough.
            if neck_od <= g.hub_od {
                g.hub_weld_d = neck_od;
            }
        } else if (g.hub_weld_d - neck_od).abs() > 1.0 && f.standard == FlangeStandard::En1092_1 {
            warnings.push(format!(
                "nozzle `{}`: the {} flange's weld end is OD {} (ISO pipe), the neck's pipe is OD {neck_od}; for ISO pipe make the neck `rolled` with that OD",
                a.id,
                f.size(nps),
                g.hub_weld_d
            ));
        }
    }
    check_flange(a, g, neck_od, wall, &format!("flange row {}", row.size_key()))
}

/// A flange from its own dimensions.
fn custom_flange(a: &Attachment, f: &NozzleFlange, neck_od: f64, wall: f64, warnings: &mut Vec<String>) -> Result<NozzleFlangeGeom> {
    let d = f.dims.as_ref().ok_or_else(|| invalid(a, "a custom flange needs its `flange.dims`"))?;
    if f.facing == Facing::Rtj {
        warnings.push(format!("nozzle `{}`: a custom flange has no ring-groove dimensions; the face is drawn without its groove", a.id));
    }
    let (rf_d, rf_h) = match (d.rf_d_mm, d.rf_h_mm) {
        (Some(rd), Some(rh)) if f.facing != Facing::Ff => (rd, rh),
        _ => (0.0, 0.0),
    };
    // No hub: a plate ring (a weld neck's is its weld end carried on by nothing).
    let hub = d.hub_od_mm.zip(d.hub_len_mm).filter(|_| f.kind != FlangeKind::Blind);
    if hub.is_none() && f.kind == FlangeKind::Wn {
        return Err(invalid(a, "a custom weld-neck flange needs `hub_od_mm` and `hub_len_mm`"));
    }
    let g = NozzleFlangeGeom {
        kind: f.kind,
        od: d.od_mm,
        bolt_circle: d.bolt_circle_mm,
        bolt_count: d.bolt_count,
        bolt_hole: d.bolt_hole_mm,
        thickness: d.thickness_mm,
        hub_od: hub.map_or(0.0, |h| h.0),
        hub_weld_d: neck_od,
        length_through_hub: d.thickness_mm + hub.map_or(0.0, |h| h.1),
        rf_d,
        rf_h,
        bore: if f.kind == FlangeKind::Th { neck_od } else { d.bore_mm.unwrap_or(neck_od + 1.6) },
        integral: false,
        lap: false,
        groove: None,
        bolt_d: d.bolt_dia_mm.unwrap_or((d.bolt_hole_mm - 3.0).max(0.5 * d.bolt_hole_mm)),
        tapped: None,
        mating_hole: d.bolt_hole_mm,
        mating_thk: d.thickness_mm,
        first_hole_deg: f.holes.first_deg(d.bolt_count),
    };
    check_flange(a, g, neck_od, wall, "the custom flange")
}

/// A flange that fits together and goes on a neck of `neck_od` and `wall`; a studding outlet's
/// made into its tapped ring.
fn check_flange(a: &Attachment, mut g: NozzleFlangeGeom, neck_od: f64, wall: f64, what: &str) -> Result<NozzleFlangeGeom> {
    let bore = match g.kind {
        FlangeKind::Blind => 0.0,
        FlangeKind::Wn | FlangeKind::Lwn | FlangeKind::Studding => neck_od - 2.0 * wall,
        _ => g.bore,
    };
    // Its hub (a studding outlet's or a long weld neck's is not used) and its raised face.
    let hub = g.length_through_hub > g.thickness && !matches!(g.kind, FlangeKind::Blind | FlangeKind::Lwn | FlangeKind::Studding);
    let inside_holes = g.bolt_circle / 2.0 - g.bolt_hole / 2.0;
    let fits = g.thickness > 0.0
        && g.bolt_count > 0
        && g.bolt_circle / 2.0 + g.bolt_hole / 2.0 < g.od / 2.0
        && bore / 2.0 < inside_holes
        && (!hub || (g.hub_od / 2.0 < inside_holes && g.hub_od > bore))
        && (g.rf_h == 0.0 || g.rf_d == 0.0 || (g.rf_d / 2.0 < inside_holes && g.rf_d > bore))
        && (g.kind == FlangeKind::Blind || g.hub_weld_d / 2.0 > neck_od / 2.0 - wall)
        && g.groove.is_none_or(|(p, d, w)| p / 2.0 - w / 2.0 > neck_od / 2.0 - wall && p / 2.0 + w / 2.0 < inside_holes && d < g.thickness);
    let forged = matches!(a.kind, AttachmentKind::Nozzle { neck_type: NeckType::Lwn | NeckType::HeavyBarrel, .. });
    let goes_on = forged || matches!(g.kind, FlangeKind::Blind | FlangeKind::Wn | FlangeKind::Lwn | FlangeKind::Studding) || g.bore >= neck_od - 1e-6;
    if !fits || !goes_on {
        return Err(invalid(a, format!("{what} does not fit a neck of OD {neck_od}")));
    }
    if g.kind == FlangeKind::Studding {
        // Tapped 1.5 diameters deep, with half a diameter of metal behind.
        let deep = 1.5 * g.bolt_d;
        g.tapped = Some(deep);
        g.bolt_hole = g.bolt_d;
        g.thickness = (deep + 0.5 * g.bolt_d).ceil();
        g.length_through_hub = g.thickness;
        (g.hub_od, g.hub_weld_d) = (g.od, g.od);
        g.integral = true;
    }
    Ok(g)
}

/// Where the line `o + s·dir` leaves the host's surface `off`, from `from` inside it (`from` where
/// it is outside already): by halving, as what is inside a wall has no hollows.
fn leaves(host: &Station, ax: V3, o: V3, dir: V3, from: f64, off: f64) -> Option<f64> {
    let outside = |s: f64| surface_at(host, ax, add(o, mul(dir, s)), off).map(|v| v >= 0.0);
    if outside(from)? {
        return Some(from);
    }
    let mut hi = from + 4.0 * (host.r_from.max(host.r_to) + host.thickness) + host.length() + 1000.0;
    let mut lo = from;
    if !outside(hi)? {
        return None;
    }
    for _ in 0..40 {
        let m = 0.5 * (lo + hi);
        if outside(m)? { hi = m } else { lo = m }
    }
    Some(hi)
}

/// Where the host's surface `off` (0: its inside, its thickness: its outside) is along the nozzle on
/// the line `beside` its axis; `None` where that line passes the vessel by.
pub fn wall_beside(gl: &Global, host: &Station, g: &NozzleGeom, beside: V3, off: f64) -> Option<f64> {
    let ax = host_axis(gl, host);
    let o = add(g.frame.origin, beside);
    let inside = |s: f64| surface_at(host, ax, add(o, mul(g.frame.dir, s)), off).is_some_and(|v| v < 0.0);
    let reach = 6.0 * norm(beside) + 2.0 * (host.thickness + off);
    // From well outside in, to the first point behind the surface.
    let (top, step) = (g.frame.s_outer + reach, reach / 128.0);
    let k = (1..=256).find(|k| inside(top - step * f64::from(*k)))?;
    let (mut lo, mut hi) = (top - step * f64::from(k), top - step * f64::from(k - 1));
    for _ in 0..40 {
        let m = 0.5 * (lo + hi);
        if inside(m) { lo = m } else { hi = m }
    }
    Some(hi)
}

/// How far a coupling or outlet stands out from the host for its length to be its table row's.
fn fitting_projection(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet) -> Option<f64> {
    let AttachmentKind::Nozzle { nps, fitting: Some(f), attach, .. } = &a.kind else { return None };
    let round = |mm: f64| (mm * 10.0).round() / 10.0;
    match f {
        Fitting::Outlet { weight } => tables.outlet(nps, weight).map(|row| round(row.height)),
        Fitting::Coupling { class, full } => {
            let row = tables.coupling(nps, &class.to_string())?;
            let length = if *full { row.full_length() } else { row.half_length() };
            // A set-in one starts at the inside of the wall.
            let wall = match attach {
                NozzleAttach::SetOn => 0.0,
                NozzleAttach::SetIn => frame(&doc.global, a, r.station(&a.host)?, row.od()).map(|f| f.s_outer - f.s_inner).ok()?,
            };
            Some(round(length - wall)).filter(|mm| *mm > 1.0)
        }
    }
}

/// The projection a new nozzle gets: [`default_projection_mm`] from the host's outside (a rolled
/// neck's by its own diameter), longer (in steps of 25 mm) only where its flange would not stand
/// clear of the host at that. A studding outlet is only as high as its tapped holes need, in steps
/// of 5 mm. A coupling or outlet stands as far out as its table row is long.
pub fn start_projection(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet) -> crate::model::Projection {
    if let Some(mm) = fitting_projection(doc, r, a, tables) {
        return crate::model::Projection { from: ProjectionFrom::Od, mm };
    }
    let mut step = 25.0;
    let base = match &a.kind {
        AttachmentKind::Nozzle { flange: Some(f), pad, extra_pads, .. } if f.kind == FlangeKind::Studding => {
            step = 5.0;
            pad.iter().chain(extra_pads).map(|p| p.thickness_mm).sum::<f64>() + step
        }
        AttachmentKind::Nozzle { neck_type: NeckType::Rolled, neck_od_mm, neck_thk_mm, bore_mm, .. } => {
            let od = neck_od_mm.unwrap_or(bore_mm.unwrap_or(0.0) + 2.0 * neck_thk_mm.unwrap_or(0.0));
            // (NPS 20 is OD 508)
            if od >= 508.0 { 250.0 } else { 200.0 }
        }
        AttachmentKind::Nozzle { nps, .. } => default_projection_mm(nps),
        _ => 0.0,
    };
    // (with an elbow it is to the corner of the centre lines, past the straight neck)
    let base = ((base + crate::bend::start_tangent(a)) / 5.0).ceil() * 5.0;
    let mut a = a.clone();
    let mut mm = base;
    for _ in 0..40 {
        let tried = crate::model::Projection { from: ProjectionFrom::Od, mm };
        if let AttachmentKind::Nozzle { projection, .. } = &mut a.kind {
            *projection = tried;
        }
        let short = match resolve(doc, r, &a, tables) {
            Ok(g) if g.bend.as_ref().is_some_and(|b| crate::bend::touches(doc, r, &b.tip)) => 1.0,
            Ok(g) => match crate::clear::touches(doc, r, &a, &g, 0.0) {
                None => return tried,
                // (no projection clears it: what is in its way is the user's to move)
                Some(t) => match t.longer_mm {
                    Some(mm) => mm,
                    None => break,
                },
            },
            _ => 1.0,
        };
        mm += (short / step).ceil() * step;
    }
    crate::model::Projection { from: ProjectionFrom::Od, mm: base }
}

/// The nozzle (pad included) must go through its host's wall only within the host's own axial
/// extent. What is inside the vessel (an inside projection) may reach past it.
fn footprint_on_host(gl: &Global, a: &Attachment, host: &Station, g: &NozzleGeom) -> Result<()> {
    let ax = host_axis(gl, host);
    let r = g.footprint_r();
    // How far the wall's outside reaches past either end: a head's apex by its thickness, a
    // conical head's by where its outside sides meet.
    let mut reach = host.thickness;
    if let Some(d) = host.half_apex_deg.filter(|_| host.closes()) {
        reach /= d.to_radians().det_sin().max(1e-3);
    }
    for k in 0..16 {
        let th = std::f64::consts::TAU * f64::from(k) / 16.0;
        let o = add(g.frame.origin, g.rim(r, th));
        for off in [0.0, host.thickness] {
            let s = leaves(host, ax, o, g.frame.dir, g.frame.s_cavity, off).ok_or_else(|| invalid(a, format!("it misses its host `{}`", host.id)))?;
            let p = sub(add(o, mul(g.frame.dir, s)), host.axis_offset);
            let z = dot(p, ax);
            if host.cover.is_some() && norm(sub(p, mul(ax, z))) > host.r_from + 1e-6 {
                return Err(invalid(a, format!("it leaves its flat cover `{}` within the wall (inside radius {})", host.id, host.r_from)));
            }
            if z < host.z_from - reach - 1e-6 || z > host.z_to + reach + 1e-6 {
                return Err(invalid(
                    a,
                    format!(
                        "it reaches z = {z:.1}, outside its host `{}` ({:.1} … {:.1}); put it on the element it sits on",
                        host.id, host.z_from, host.z_to
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Two unit vectors perpendicular to `d` and to each other.
pub fn perpendiculars(d: V3) -> (V3, V3) {
    let helper = if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let e1 = unit(cross(d, helper)).unwrap_or([0.0, 0.0, 1.0]);
    (e1, cross(d, e1))
}

/// The volume (mm³) the built nozzle adds to its host: neck and pad outside the host's metal,
/// less the bore through the wall, by quadrature over the nozzle's cross-section (an `n × n`
/// grid over the footprint, each line split where any surface crosses it). The reference value
/// [`crate::validate`] compares the kernel's result with.
pub fn expected_change(gl: &Global, host: &Station, g: &NozzleGeom, n: usize) -> Option<f64> {
    let ax = host_axis(gl, host);
    let (e1, e2) = g.across();
    let r_foot = g.footprint_r();
    let (r_od, r_id) = (g.neck_od / 2.0, g.neck_id() / 2.0);
    let t = host.thickness;
    let pads = g.pads(t);
    // To the nozzle's end, or to where its pad climbs past that (on a wall it meets at a slant).
    let top = pads.last().map_or(Some(f64::NEG_INFINITY), |p| crossing_range(gl, host, g, r_foot, p.2).map(|c| c.1))?;
    let (lo, hi) = (g.frame.s_cavity, g.s_end().max(top));
    let n = n.clamp(8, 2000);
    let step = (t / 6.0).clamp(0.02, 1.0);
    let samples = ((hi - lo) / step).ceil();
    if !(samples.is_finite() && samples > 0.0 && samples < 1e6) {
        return None;
    }
    let samples = samples as usize;
    // A polar grid whose rings break exactly at the bore, the neck and the pad, so the only
    // error left is that of a smooth integrand.
    let mut breaks = vec![0.0, r_id, r_od, r_foot];
    breaks.extend(g.neck_top_od.map(|d| d / 2.0));
    breaks.extend(g.hub.map(|_| g.pipe_od / 2.0));
    breaks.extend(g.socket.map(|(d, _)| d / 2.0));
    breaks.extend(g.lap.map(|(d, _)| d / 2.0));
    breaks.extend(pads.iter().map(|p| p.0 / 2.0));
    breaks.retain(|r| r.is_finite() && *r >= 0.0);
    breaks.sort_by(f64::total_cmp);
    breaks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let per_ring = (n / 4).max(2);
    let mut cells = Vec::with_capacity(per_ring * 3 * n);
    for w in breaks.windows(2) {
        let (Some(&b0), Some(&b1)) = (w.first(), w.get(1)) else { continue };
        for j in 0..n {
            let th = std::f64::consts::TAU * (j as f64 + 0.5) / n as f64;
            // (an elliptical neck's rings are ellipses, further out one way than the other)
            let (r0, r1) = (g.reach_at(b0, th), g.reach_at(b1, th));
            let dr = (r1 - r0) / per_ring as f64;
            for i in 0..per_ring {
                let rr = r0 + (i as f64 + 0.5) * dr;
                // The curve through the middle of the cell, for asking what it is inside of.
                let on = 0.5 * (b0 + b1);
                let on = if g.oval.is_some() { on } else { rr };
                cells.push((on, rr * th.det_cos(), rr * th.det_sin(), rr * dr * std::f64::consts::TAU / n as f64));
            }
        }
    }
    let mut total = 0.0;
    for (rr, x, y, area) in cells {
        {
            let o = add(g.frame.origin, add(mul(e1, x), mul(e2, y)));
            // Host metal; the built solid (host, pad, neck, less the bore).
            // A conical head's metal is cut off square at its end, short of where its sides meet.
            let there = |p: V3| !host.closes() || (host.z_from..=host.z_to).contains(&dot(p, ax));
            let host_at = |s: f64| -> Option<bool> {
                let p = add(o, mul(g.frame.dir, s));
                Some(there(p) && surface_at(host, ax, p, 0.0)? >= 0.0 && surface_at(host, ax, p, t)? < 0.0)
            };
            let built_at = |s: f64| -> Option<bool> {
                let p = add(o, mul(g.frame.dir, s));
                let (inner, outer) = (surface_at(host, ax, p, 0.0)?, surface_at(host, ax, p, t)?);
                let metal = there(p) && inner >= 0.0 && outer < 0.0;
                let pad = outer >= 0.0 && pads.iter().any(|&(od, _, top)| rr <= od / 2.0 && surface_at(host, ax, p, top).is_some_and(|v| v < 0.0));
                // The neck: from its start (a set-in neck fills the wall; inside the vessel only
                // as far as its inside projection) to the face.
                let neck =
                    rr <= g.neck_r(s) && s <= g.s_neck_end && (outer >= 0.0 || (s >= g.s_start && (inner >= 0.0 || g.inside_projection > 0.0)));
                let lap = g.lap.is_some_and(|(d, th)| rr <= d / 2.0 && s >= g.s_face - th && s <= g.s_face);
                // The bore is cut from inside the vessel (`s_cavity`) to the nozzle's end.
                let bore = rr <= g.bore_r(s) && s <= g.s_end();
                Some((metal || pad || neck || lap) && !bore)
            };
            let len = |f: &dyn Fn(f64) -> Option<bool>| -> Option<f64> {
                let mut sum = 0.0;
                let (mut a, mut prev) = (lo, f(lo)?);
                for k in 1..=samples {
                    let b = (lo + step * k as f64).min(hi);
                    let cur = f(b)?;
                    if cur == prev {
                        if cur {
                            sum += b - a;
                        }
                    } else {
                        // One change within [a, b] (the step is a fraction of the wall).
                        let (mut l, mut h) = (a, b);
                        for _ in 0..40 {
                            let m = 0.5 * (l + h);
                            if f(m)? == prev { l = m } else { h = m }
                        }
                        let x = 0.5 * (l + h);
                        sum += if prev { x - a } else { b - x };
                    }
                    (a, prev) = (b, cur);
                }
                Some(sum)
            };
            total += (len(&built_at)? - len(&host_at)?) * area;
        }
    }
    Some(total - pad_cuts_volume(gl, host, g)?)
}

/// The tell-tale holes of pad `k` (counted up from the host): their diameter, their distance from
/// the nozzle's axis along `x`, and how many.
pub(crate) fn tell_tales(g: &NozzleGeom, pads: &[&PadGeom], k: usize, x: V3) -> Option<(f64, f64, usize)> {
    let p = pads.get(k)?;
    let d = p.tell_tale?;
    // On what the pad above leaves of it, where that is wide enough.
    let above = pads.get(k + 1).map_or(g.neck_od, |n| n.od);
    let inner = if p.od - above > 2.0 * d + 4.0 { above } else { g.neck_od };
    let mid = (g.reach(inner / 2.0, x) + g.reach(p.od / 2.0, x)) / 2.0;
    Some((d, mid, if p.halves { 2 } else { 1 }))
}

/// What the gaps and tell-tale holes take out of the pads.
fn pad_cuts_volume(gl: &Global, host: &Station, g: &NozzleGeom) -> Option<f64> {
    let ax = host_axis(gl, host);
    let x = flange_x(gl, g);
    let z = cross(g.frame.dir, x);
    let pads: Vec<&PadGeom> = g.pad.iter().chain(g.extra_pads.iter()).collect();
    let mut total = 0.0;
    for (k, (od, under, top)) in g.pads(host.thickness).into_iter().enumerate() {
        // The pad's depth along the nozzle at `v` from its axis.
        let depth = |v: V3| -> Option<f64> {
            let o = add(g.frame.origin, v);
            let at = |off: f64| leaves(host, ax, o, g.frame.dir, g.frame.s_cavity, off);
            Some(at(top)? - at(under)?)
        };
        if pads.get(k).is_some_and(|p| p.halves) {
            let (r0, n) = (g.reach(g.neck_od / 2.0, z), 24);
            let dr = (g.reach(od / 2.0, z) - r0) / f64::from(n);
            for i in 0..n {
                let rr = r0 + (f64::from(i) + 0.5) * dr;
                total += (depth(mul(z, rr))? + depth(mul(z, -rr))?) * dr * PAD_GAP_MM;
            }
        }
        if let Some((d, rr, n)) = tell_tales(g, &pads, k, x) {
            for side in [-1.0, 1.0].into_iter().take(n) {
                total += depth(mul(x, side * rr))? * std::f64::consts::PI / 4.0 * d * d;
            }
        }
    }
    Some(total)
}

/// The commands (numbered from `first`) that part pad `k`, still a body of its own from `s0` to
/// `end` along the nozzle, in halves and drill its tell-tale holes. The gap stops inside the
/// neck's wall: what holds the halves together until the neck is through them is bored out.
fn pad_cuts(gl: &Global, g: &NozzleGeom, k: usize, label: &str, s0: f64, end: f64, first: usize) -> Vec<CommandCall> {
    let pads: Vec<&PadGeom> = g.pad.iter().chain(g.extra_pads.iter()).collect();
    let Some(p) = pads.get(k) else { return Vec::new() };
    let body = body_name(&g.id, label);
    let x = flange_x(gl, g);
    let z = cross(g.frame.dir, x);
    let mut out = Vec::new();
    if p.halves {
        let (r0, r1, h) = (g.reach((g.neck_od - g.neck_wall) / 2.0, z), g.reach(p.od / 2.0, z) + 2.0, PAD_GAP_MM / 2.0);
        for (side, name) in [(1.0, "gap 1"), (-1.0, "gap 2")] {
            let at = first + out.len();
            let name = body_name(&g.id, &format!("{label} {name}"));
            out.push(CommandCall {
                id: "sketch.create".into(),
                params: json!({"name": format!("{name} sketch"), "plane": {"origin": g.frame.at(s0 - 1.0), "x_dir": x, "y_dir": z}}),
            });
            let pts = [[-h, side * r0], [h, side * r0], [h, side * r1], [-h, side * r1]];
            for (i, a) in pts.iter().enumerate() {
                out.push(CommandCall { id: "sketch.line".into(), params: json!({"points": [a, pts[(i + 1) % 4]]}) });
            }
            out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
            out.push(CommandCall {
                id: "solid.extrude".into(),
                params: json!({"sketch": format!("{}{at}.sketch", crate::emit::REF), "distance": end - s0 + 2.0, "direction": "positive",
                    "operation": "cut", "targets": [body], "name": name}),
            });
        }
    }
    if let Some((d, rr, n)) = tell_tales(g, &pads, k, x) {
        for (side, name) in [(-1.0, "tell-tale hole"), (1.0, "tell-tale hole 2")].into_iter().take(n) {
            out.push(CommandCall {
                id: "solid.cylinder".into(),
                params: json!({"radius": d / 2.0, "height": end - s0 + 2.0, "base": add(g.frame.at(s0 - 1.0), mul(x, side * rr)), "axis": g.frame.dir,
                    "operation": "cut", "name": body_name(&g.id, &format!("{label} {name}")), "targets": [body]}),
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The plan

/// Lines parallel to the axis through the footprint of radius `r`: the centre and three rings.
fn footprint_lines(g: &NozzleGeom, r: f64) -> Vec<V3> {
    let mut out = vec![g.frame.origin];
    for k in [0.5, 0.85, 1.0] {
        for j in 0..32 {
            let th = std::f64::consts::TAU * f64::from(j) / 32.0;
            out.push(add(g.frame.origin, mul(g.rim(r, th), k)));
        }
    }
    out
}

/// Whether the whole footprint of radius `r` is inside the vessel at `s`.
fn clear_inside(host: &Station, ax: V3, g: &NozzleGeom, r: f64, s: f64) -> bool {
    footprint_lines(g, r).iter().all(|o| surface_at(host, ax, add(*o, mul(g.frame.dir, s)), 0.0).is_some_and(|v| v < 0.0))
}

/// How far nozzle `g`'s axis is from square to its host's outside, where it leaves it (degrees).
pub fn from_square_deg(gl: &Global, host: &Station, g: &NozzleGeom) -> Option<f64> {
    let ax = host_axis(gl, host);
    let (e1, e2) = perpendiculars(g.frame.dir);
    let n = wall_normal(host, ax, g.frame.at(g.frame.s_outer), [g.frame.dir, e1, e2])?;
    Some(norm(cross(n, g.frame.dir)).det_atan2(dot(n, g.frame.dir)).to_degrees())
}

/// Whether the whole neck opens into the vessel: at some depth all of it is inside (one flush with
/// the inside, as a tangential nozzle's is, counts).
fn opens_inside(gl: &Global, host: &Station, g: &NozzleGeom) -> bool {
    let ax = host_axis(gl, host);
    let r = g.neck_od / 2.0;
    let lines = footprint_lines(g, r);
    let step = host.thickness.max(r / 8.0);
    let deepest = g.frame.s_inner - 4.0 * (host.r_from.max(host.r_to) + r);
    let mut s = g.frame.s_inner;
    while s > deepest && step > 0.0 {
        s -= step;
        if lines.iter().all(|o| surface_at(host, ax, add(*o, mul(g.frame.dir, s)), 0.0).is_some_and(|v| v < 1e-3)) {
            return true;
        }
    }
    false
}

/// The point on the axis everything is cut from: the frame's own, or, where that is too close to
/// the wall for the nozzle's width or its inside projection, the first one further in that has the
/// whole footprint inside the vessel. A tangential neck touches the wall at any depth: the
/// frame's own stays.
fn settle_cavity(gl: &Global, host: &Station, g: &NozzleGeom) -> f64 {
    let ax = host_axis(gl, host);
    let r = g.pads(host.thickness).iter().map(|p| p.0).fold(g.neck_od, f64::max) / 2.0;
    let own = g.frame.s_cavity;
    let start = g.s_start.min(g.frame.s_inner) - 1.0;
    if own <= start && clear_inside(host, ax, g, r, own) {
        return own;
    }
    let step = host.thickness.max(r / 8.0);
    let deepest = start - 4.0 * (host.r_from.max(host.r_to) + r);
    let mut s = start;
    while s > deepest && step > 0.0 {
        s -= step;
        if clear_inside(host, ax, g, r, s) {
            return s;
        }
    }
    own.min(start)
}

/// The range of `s` at which the lines through the footprint of radius `r` meet surface `off`; a
/// line that is outside it from the start (beside a tangential nozzle) counts from there.
fn crossing_range(gl: &Global, host: &Station, g: &NozzleGeom, r: f64, off: f64) -> Option<(f64, f64)> {
    let ax = host_axis(gl, host);
    let reach = 4.0 * (host.r_from.max(host.r_to) + host.thickness) + 1000.0;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for o in footprint_lines(g, r) {
        let from = g.frame.s_cavity;
        let s = if surface_at(host, ax, add(o, mul(g.frame.dir, from)), off)? < 0.0 {
            crossing(host, ax, o, g.frame.dir, from, from + reach, off)?
        } else {
            from
        };
        lo = lo.min(s);
        hi = hi.max(s);
    }
    Some((lo, hi))
}

/// The range of `s` at which lines through the footprint of radius `r` meet the host's inside
/// surface (the deepest, the highest): where something inside the vessel can start.
pub fn inside_range(gl: &Global, host: &Station, g: &NozzleGeom, r: f64) -> Option<(f64, f64)> {
    crossing_range(gl, host, g, r, 0.0)
}

/// A plane across the axis that lies within the wall over the whole footprint of radius `r`
/// (a rod starting there needs no trim to end flush with the inside), if there is one.
fn plane_in_wall(gl: &Global, host: &Station, g: &NozzleGeom, r: f64) -> Option<f64> {
    let (_, inner_max) = crossing_range(gl, host, g, r, 0.0)?;
    let (outer_min, _) = crossing_range(gl, host, g, r, host.thickness)?;
    let margin = (0.05 * host.thickness).max(0.05);
    (inner_max + margin < outer_min - margin).then_some(0.5 * (inner_max + outer_min))
}

/// The body names a nozzle's plan uses.
pub fn body_name(id: &str, part: &str) -> String {
    format!("Vessel {id} {part}")
}

/// A rod of the nozzle's own cross-section about its axis (its commands numbered from `first`): a
/// cylinder, or an ellipse extruded.
#[allow(clippy::too_many_arguments)]
fn rod(
    name: &str,
    body: Option<&str>,
    g: &NozzleGeom,
    radius: f64,
    from: f64,
    to: f64,
    operation: &str,
    targets: &[&str],
    first: usize,
) -> Vec<CommandCall> {
    let mut out = Vec::new();
    let mut p = match g.oval {
        None => json!({"radius": radius, "height": to - from, "base": g.frame.at(from), "axis": g.frame.dir, "operation": operation, "name": name}),
        Some(o) => {
            let (e1, e2) = g.across();
            out.extend(crate::oval::ellipse(&format!("{name} sketch"), g.frame.at(from), e1, e2, radius, radius - o.less));
            json!({"sketch": format!("{}{first}.sketch", crate::emit::REF), "distance": to - from, "direction": "positive", "operation": operation, "name": name})
        }
    };
    if let Some(b) = body {
        p["body_name"] = json!(b);
    }
    if !targets.is_empty() {
        p["targets"] = json!(targets);
    }
    out.push(CommandCall { id: if g.oval.is_some() { "solid.extrude" } else { "solid.cylinder" }.into(), params: p });
    out
}

/// The commands (numbered from `first`) that cut from body `target`, or keep of it (`operation`
/// `cut` or `intersect`), everything on the vessel's inside of the host's wall surface `off` out
/// from its inside: a cylinder about the vessel axis over the whole vessel, the crown's sphere
/// where nozzle `g` stands on the crown alone, else the head's or cone's own profile revolved.
/// An eccentric cone's is lofted, as the cone is.
#[allow(clippy::too_many_arguments)]
fn within(
    gl: &Global,
    r: &Resolved,
    host: &Station,
    g: &NozzleGeom,
    off: f64,
    target: &str,
    operation: &str,
    name: &str,
    first: usize,
) -> Result<Vec<CommandCall>> {
    let ax = host_axis(gl, host);
    match (host.kind, host.profile) {
        ("cylinder", _) => {
            let (z0, z1) = if host.neck.is_some() { (host.z_from - 1000.0, host.z_to + 1000.0) } else { (r.z_min - 1000.0, r.z_max + 1000.0) };
            return Ok(vec![CommandCall {
                id: "solid.cylinder".into(),
                params: json!({"radius": host.r_from + off, "height": z1 - z0, "base": add(host.axis_offset, mul(ax, z0)), "axis": ax, "operation": operation, "targets": [target], "name": name}),
            }]);
        }
        ("head", Profile::Head { shape: HeadShape::Torispherical { crown_r: l, knuckle_r: kr }, .. }) => {
            let (tl, out, rs) = head_tl(host).ok_or_else(|| VesselError::Invalid(format!("nozzle `{}`: the head is not resolved", g.id)))?;
            let c = ((l - kr).det_powi(2) - (rs - kr).det_powi(2)).max(0.0).sqrt();
            // Only when the whole footprint meets the crown: radially within the knuckle line.
            let crown = footprint_lines(g, g.footprint_r()).iter().all(|o| {
                let s = crossing(host, ax, *o, g.frame.dir, g.frame.s_cavity, g.frame.s_cavity + 4.0 * (rs + l), 0.0);
                s.is_some_and(|s| {
                    let p = sub(add(*o, mul(g.frame.dir, s)), host.axis_offset);
                    let z = dot(p, ax);
                    let rho = norm(sub(p, mul(ax, z)));
                    rho * c < ((z - tl) * out + c) * (rs - kr)
                })
            });
            if crown {
                return Ok(vec![CommandCall {
                    id: "solid.sphere".into(),
                    params: json!({"radius": l + off, "center": add(host.axis_offset, mul(ax, tl - out * c)), "operation": operation, "targets": [target], "name": name}),
                }]);
            }
        }
        _ => {}
    }
    let how = json!({"operation": operation, "targets": [target]});
    if host.eccentric.is_some() {
        return Ok(emit::eccentric_within(host, gl.orientation, off, first, name, how));
    }
    let beyond = 2.0 * host.r_from.max(host.r_to) + 1000.0;
    let segs = emit::within_profile(host, off, beyond)?
        .ok_or_else(|| VesselError::NotSupportedYet(format!("nozzle `{}`: trimming to a {} (`{}`)", g.id, host.kind, host.id)))?;
    Ok(emit::revolved(host, gl.orientation, &segs, first, name, how))
}

/// The commands that build nozzle `g` into its host body: the pads, the neck joined, the bore
/// cut from inside the vessel to the face. The neck ends flush with the inside
/// surface all round; with an inside projection it is cut square that far beyond where its axis
/// meets the surface, and never ends short of the surface where the host curves away from it.
pub fn plan(gl: &Global, r: &Resolved, host: &Station, g: &NozzleGeom) -> Result<Vec<CommandCall>> {
    plan_into(gl, r, host, g, &format!("Vessel {}", host.id))
}

/// The body a nozzle on `host` is joined into: an element's own; for a nozzle, the run past its
/// elbow, its own neck when that is a body apart (`there` says which bodies exist), else the
/// element it is joined into.
pub fn body_of_host(doc: &VesselDoc, r: &Resolved, host: &str, there: &dyn Fn(&str) -> bool) -> String {
    let Some(neck) = r.necks.iter().find(|n| n.id == host) else { return format!("Vessel {host}") };
    if crate::bend::on_run(neck) {
        return crate::bend::run_name(host);
    }
    let apart = body_name(host, "neck (separate)");
    match doc.attachment(host) {
        Some(p) if !there(&apart) => format!("Vessel {}", p.host),
        _ => apart,
    }
}

/// [`plan`] with the body `hb` for its host's (a nozzle's neck is part of the shell it is joined
/// to, or a body of its own).
pub fn plan_into(gl: &Global, r: &Resolved, host: &Station, g: &NozzleGeom, hb: &str) -> Result<Vec<CommandCall>> {
    let id = g.id.clone();
    let mut out = Vec::new();
    let ax = host_axis(gl, host);
    let off = host.axis_offset;
    for (k, (od, _, top_off)) in g.pads(host.thickness).into_iter().enumerate() {
        let rp = od / 2.0;
        let label = if k == 0 { "pad".to_string() } else { format!("pad {}", k + 1) };
        let pad_body = body_name(&id, &label);
        let trim_body = body_name(&id, &format!("{label} trim"));
        let (_, top) = crossing_range(gl, host, g, rp, top_off)
            .ok_or_else(|| VesselError::Invalid(format!("nozzle `{id}`: the {label} does not fit its host")))?;
        // (square to a flat cover its rod is the pad)
        let flat = host.cover.is_some() && dot(g.frame.dir, ax).abs() > 1.0 - 1e-12;
        let end = if flat { top } else { top + 1.0 };
        let s0 = match plane_in_wall(gl, host, g, rp) {
            Some(s0) => {
                out.extend(rod(&pad_body, Some(&pad_body), g, rp, s0, end, "new", &[], out.len()));
                s0
            }
            None => {
                out.extend(rod(&pad_body, Some(&pad_body), g, rp, g.frame.s_cavity, end, "new", &[], out.len()));
                let trim = body_name(&id, &format!("{label} inner trim"));
                out.extend(within(gl, r, host, g, host.thickness / 2.0, &pad_body, "cut", &trim, out.len())?);
                g.frame.s_cavity
            }
        };
        let join = CommandCall {
            id: "solid.combine".into(),
            params: json!({"target": hb, "tools": [pad_body], "operation": "join", "name": body_name(&id, &format!("{label} join"))}),
        };
        if flat {
            out.extend(pad_cuts(gl, g, k, &label, s0, end, out.len()));
            out.push(join);
            continue;
        }
        if host.kind != "cylinder" {
            // Its outside follows the head or cone: what lies within the pad's top surface stays.
            let shape = body_name(&id, &format!("{label} shape"));
            out.extend(within(gl, r, host, g, top_off, &pad_body, "intersect", &shape, out.len())?);
            out.extend(pad_cuts(gl, g, k, &label, s0, end, out.len()));
            out.push(join);
            continue;
        }
        // The outside of the pad: everything beyond the host's inside + this pad's top goes. The
        // trim tube only spans the pad rod (with 10 mm to spare): a tube as long as the course
        // made the kernel's cut fail, slowly, on a 3 m course (vessel A, 18 Oct).
        let ends = [g.frame.at(s0), g.frame.at(top + 1.0)].map(|p| sub(p, off));
        let spread = rp * (1.0 - dot(g.frame.dir, ax).det_powi(2)).max(0.0).sqrt();
        let zs = ends.map(|p| dot(p, ax));
        let z0 = zs[0].min(zs[1]) - spread - 10.0;
        let z1 = zs[0].max(zs[1]) + spread + 10.0;
        let reach = ends.iter().map(|p| norm(sub(*p, mul(ax, dot(*p, ax))))).fold(0.0, f64::max) + rp + 10.0;
        let r_out = host.r_from + top_off;
        out.push(CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": reach.max(r_out + 10.0), "height": z1 - z0, "base": add(off, mul(ax, z0)), "axis": ax, "operation": "new",
                "name": trim_body, "body_name": trim_body}),
        });
        out.push(CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": r_out, "height": z1 - z0 + 2.0, "base": add(off, mul(ax, z0 - 1.0)), "axis": ax, "operation": "cut",
                "targets": [trim_body], "name": body_name(&id, &format!("{label} trim bore"))}),
        });
        out.push(CommandCall {
            id: "solid.combine".into(),
            params: json!({"target": pad_body, "tools": [trim_body], "operation": "cut", "name": body_name(&id, &format!("{label} shape"))}),
        });
        out.extend(pad_cuts(gl, g, k, &label, s0, end, out.len()));
        out.push(join);
    }
    let r_od = g.neck_od / 2.0;
    let projects = g.inside_projection > 0.0;
    let square = if projects {
        let (deepest, _) =
            crossing_range(gl, host, g, r_od, 0.0).ok_or_else(|| VesselError::Invalid(format!("nozzle `{id}`: the neck misses its host")))?;
        (g.s_start <= deepest + 1e-6).then_some(g.s_start)
    } else {
        plane_in_wall(gl, host, g, r_od)
    };
    let neck = body_name(&id, "neck");
    if let Some(from) = square {
        out.extend(neck_rod(gl, &neck, None, g, from, g.s_neck_end, "join", &[hb], out.len()));
    } else {
        // No square cut ends where the neck should: it is cut to the wall's own shape, or, with an
        // inside projection, only as far as the square cut leaves it short of the wall.
        let mid = host.thickness / 2.0;
        out.extend(neck_rod(gl, &neck, Some(&neck), g, g.frame.s_cavity, g.s_neck_end, "new", &[], out.len()));
        let trim = body_name(&id, "neck trim");
        if projects {
            let tool = body_name(&id, "neck end");
            out.extend(rod(&tool, Some(&tool), g, r_od + 10.0, g.frame.s_cavity - 1.0, g.s_start, "new", &[], out.len()));
            out.extend(within(gl, r, host, g, mid, &tool, "intersect", &body_name(&id, "neck end trim"), out.len())?);
            out.push(CommandCall { id: "solid.combine".into(), params: json!({"target": neck, "tools": [tool], "operation": "cut", "name": trim}) });
        } else {
            out.extend(within(gl, r, host, g, mid, &neck, "cut", &trim, out.len())?);
        }
        out.push(CommandCall {
            id: "solid.combine".into(),
            params: json!({"target": hb, "tools": [neck], "operation": "join", "name": body_name(&id, "neck join")}),
        });
    }
    out.extend(ends(g, hb, None, g.frame.s_cavity, out.len()));
    Ok(out)
}

/// A neck rod (its commands numbered from `first`): a cylinder, the frustum of a tapered outlet, or
/// a hub neck's own section revolved.
#[allow(clippy::too_many_arguments)]
fn neck_rod(
    gl: &Global,
    name: &str,
    body: Option<&str>,
    g: &NozzleGeom,
    from: f64,
    to: f64,
    operation: &str,
    targets: &[&str],
    first: usize,
) -> Vec<CommandCall> {
    if let Some((s0, s1)) = g.hub.filter(|h| h.1 > from && h.0 < to) {
        let (r0, r1) = (g.neck_od / 2.0, g.pipe_od / 2.0);
        let mut pts = vec![[0.0, from]];
        if s0 > from {
            pts.push([r0, from]);
            pts.push([r0, s0]);
        } else {
            pts.push([g.square_r(from), from]);
        }
        pts.push([r1, s1.min(to)]);
        if s1 < to - 1e-6 {
            pts.push([r1, to]);
        }
        pts.push([0.0, to]);
        let mut out = vec![CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": format!("{name} section"), "plane": {"origin": g.frame.origin, "x_dir": flange_x(gl, g), "y_dir": g.frame.dir}}),
        }];
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            out.push(CommandCall { id: "sketch.line".into(), params: json!({"points": [a, b]}) });
        }
        out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
        let mut p =
            json!({"sketch": format!("{}{first}.sketch", crate::emit::REF), "axis": "y", "angle": "360 deg", "operation": operation, "name": name});
        if let Some(b) = body {
            p["body_name"] = json!(b);
        }
        if !targets.is_empty() {
            p["targets"] = json!(targets);
        }
        out.push(CommandCall { id: "solid.revolve".into(), params: p });
        return out;
    }
    if g.neck_top_od.is_none() {
        return rod(name, body, g, g.neck_od / 2.0, from, to, operation, targets, first);
    }
    let mut p = json!({"radius": g.neck_r(from), "top_radius": g.neck_r(to), "height": to - from, "base": g.frame.at(from), "axis": g.frame.dir,
        "operation": operation, "name": name});
    if let Some(b) = body {
        p["body_name"] = json!(b);
    }
    if !targets.is_empty() {
        p["targets"] = json!(targets);
    }
    vec![CommandCall { id: "solid.cone".into(), params: p }]
}

/// The nozzle's outer end on body `target`: a stub end's lap joined, the bore cut from `from`
/// through to the face, a socket counterbored, a weld bevel turned. Numbered from `first`;
/// `suffix` tells the separate body's names apart.
fn ends(g: &NozzleGeom, target: &str, suffix: Option<&str>, from: f64, first: usize) -> Vec<CommandCall> {
    let name = |part: &str| body_name(&g.id, &suffix.map_or(part.to_string(), |x| format!("{part} {x}")));
    let mut out = Vec::new();
    if let Some((d, th)) = g.lap {
        out.extend(rod(&name("lap"), None, g, d / 2.0, g.s_face - th, g.s_face, "join", &[target], first));
    }
    out.extend(rod(&name("bore"), None, g, g.neck_id() / 2.0, from, g.s_end() + 1.0, "cut", &[target], first + out.len()));
    if let Some((d, depth)) = g.socket {
        out.extend(rod(&name("socket"), None, g, d / 2.0, g.s_face - depth, g.s_face + 1.0, "cut", &[target], first + out.len()));
    }
    if let Some(b) = &g.bevel {
        // What is outside the bevel, a millimetre past the pipe's end and its outside.
        let mut pts: Vec<[f64; 2]> = b.outline.iter().map(|p| [p[0], g.s_neck_end - p[1]]).collect();
        if let [.., a, z] = b.outline[..] {
            let ro = z[0] + 1.0;
            pts.pop();
            pts.push([ro, g.s_neck_end - (z[1] + (z[1] - a[1]) / (z[0] - a[0]))]);
            pts.push([ro, g.s_neck_end + 1.0]);
            pts.push([b.outline[0][0], g.s_neck_end + 1.0]);
        }
        let at = first + out.len();
        out.push(CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": name("weld bevel section"), "plane": {"origin": g.frame.origin, "x_dir": perpendiculars(g.frame.dir).0, "y_dir": g.frame.dir}}),
        });
        for (i, a) in pts.iter().enumerate() {
            out.push(CommandCall { id: "sketch.line".into(), params: json!({"points": [a, pts[(i + 1) % pts.len()]]}) });
        }
        out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
        out.push(CommandCall {
            id: "solid.revolve".into(),
            params: json!({"sketch": format!("{}{at}.sketch", crate::emit::REF), "axis": "y", "angle": "360 deg", "operation": "cut", "targets": [target],
                "name": name("weld bevel")}),
        });
    }
    out
}

/// The fallback (T3.5): the neck as its own body, square from where it meets the host to the
/// face, bored through, with no boolean against the host.
pub fn plan_separate(gl: &Global, g: &NozzleGeom) -> Vec<CommandCall> {
    let body = body_name(&g.id, "neck (separate)");
    let from = separate_from(g);
    let mut out = neck_rod(gl, &body, Some(&body), g, from, g.s_neck_end, "new", &[], 0);
    out.extend(ends(g, &body, Some("(separate)"), from - 1.0, out.len()));
    out
}

/// The run past an elbow as the body `body`, its end made as any nozzle's.
pub(crate) fn run_calls(gl: &Global, tip: &NozzleGeom, body: &str) -> Vec<CommandCall> {
    let from = tip.frame.s_outer;
    let mut out = neck_rod(gl, body, Some(body), tip, from, tip.s_neck_end, "new", &[], 0);
    out.extend(ends(tip, body, Some("(run)"), from - 1.0, out.len()));
    out
}

/// Where the separate neck of [`plan_separate`] starts along the axis.
pub fn separate_from(g: &NozzleGeom) -> f64 {
    match g.attach {
        NozzleAttach::SetIn if g.inside_projection > 0.0 => g.s_start,
        _ => g.frame.s_outer,
    }
}

/// The flange's half-section in (radius from the nozzle axis, `s`), closed.
pub fn flange_section(g: &NozzleGeom) -> Option<Vec<[f64; 2]>> {
    let f = g.flange?;
    let (face, back) = f.ring(g.s_face);
    let hub_back = f.back(g.s_face);
    let mut pts = match f.kind {
        FlangeKind::Blind => vec![[0.0, back], [f.od / 2.0, back], [f.od / 2.0, face]],
        _ if f.integral => vec![[g.neck_id() / 2.0, back], [f.od / 2.0, back], [f.od / 2.0, face]],
        FlangeKind::Wn | FlangeKind::Lwn => {
            let rb = g.neck_id() / 2.0;
            vec![[rb, hub_back], [f.hub_weld_d / 2.0, hub_back], [f.hub_od / 2.0, back], [f.od / 2.0, back], [f.od / 2.0, face]]
        }
        FlangeKind::So | FlangeKind::Lj | FlangeKind::Sw | FlangeKind::Th | FlangeKind::Studding => {
            let rb = f.bore / 2.0;
            let mut v = vec![[rb, hub_back]];
            if hub_back < back - 1e-9 {
                v.push([f.hub_od / 2.0, hub_back]);
                v.push([f.hub_od / 2.0, back]);
            } else {
                v.push([f.od / 2.0, back]);
            }
            v.push([f.od / 2.0, back]);
            v.push([f.od / 2.0, face]);
            v
        }
    };
    if f.rf_h > 0.0 && !f.lap {
        pts.push([f.rf_d / 2.0, face]);
        pts.push([f.rf_d / 2.0, g.s_face]);
    }
    let inner = match f.kind {
        FlangeKind::Blind => 0.0,
        _ if f.integral => g.neck_id() / 2.0,
        FlangeKind::Wn | FlangeKind::Lwn => g.neck_id() / 2.0,
        _ => f.bore / 2.0,
    };
    pts.push([inner, if f.lap { face } else { g.s_face }]);
    pts.dedup();
    Some(pts)
}

/// Side angle of a ring-joint groove (ASME B16.5: 23°).
pub const GROOVE_SIDE_DEG: f64 = 23.0;

/// An RTJ groove's section (radius from the nozzle axis, `s`): a trapezoid at the pitch radius,
/// `width` at the face, its sides at 23°, `depth` deep.
pub fn groove_section(g: &NozzleGeom) -> Option<Vec<[f64; 2]>> {
    let (p, depth, width) = g.flange?.groove?;
    let (rp, f) = (p / 2.0, g.s_face);
    let bottom = (width - 2.0 * depth * GROOVE_SIDE_DEG.to_radians().det_tan()).max(0.2 * width);
    Some(vec![[rp - width / 2.0, f + 0.5], [rp + width / 2.0, f + 0.5], [rp + bottom / 2.0, f - depth], [rp - bottom / 2.0, f - depth]])
}

/// The groove's volume (Pappus: the trapezoid is symmetric about the pitch radius), measured
/// from the face.
pub fn groove_volume(g: &NozzleGeom) -> f64 {
    match g.flange.and_then(|f| f.groove) {
        Some((p, depth, width)) => {
            let bottom = (width - 2.0 * depth * GROOVE_SIDE_DEG.to_radians().det_tan()).max(0.2 * width);
            std::f64::consts::PI * p * (width + bottom) / 2.0 * depth
        }
        None => 0.0,
    }
}

/// The plane the flange is sketched on: through the nozzle axis, its x along the vessel axis
/// seen across the nozzle (so the bolt holes straddle the principal centrelines), or any
/// perpendicular when the nozzle runs along the vessel axis.
pub(crate) fn flange_x(gl: &Global, g: &NozzleGeom) -> V3 {
    let ax = vessel_axis(gl.orientation);
    let d = g.frame.dir;
    unit(sub(ax, mul(d, dot(ax, d)))).unwrap_or_else(|| g.across().0)
}

/// How [`flange_calls`] makes the bolt holes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoltHoles {
    /// One hole cut through the ring and patterned (the first choice: one feature to edit).
    Pattern,
    /// Each hole its own cut (when the kernel fails on the patterned cut).
    Each,
    /// The plain ring (when every cut failed; the drawing still shows the holes).
    None,
}

/// The flange as its own body: its section revolved about the nozzle axis, then its bolt holes
/// (the first at `first_hole_deg`) as `holes` says. Run on its own: its
/// `$ref`s count from its first call.
pub fn flange_calls(gl: &Global, g: &NozzleGeom, holes: BoltHoles) -> Vec<CommandCall> {
    let g = g.tip();
    let (Some(f), Some(pts)) = (g.flange, flange_section(g)) else { return Vec::new() };
    let x = flange_x(gl, g);
    let y = g.frame.dir;
    let body = body_name(&g.id, "flange");
    let mut out = vec![CommandCall {
        id: "sketch.create".into(),
        params: json!({"name": body_name(&g.id, "flange section"), "plane": {"origin": g.frame.origin, "x_dir": x, "y_dir": y}}),
    }];
    for i in 0..pts.len() {
        if let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
            out.push(CommandCall { id: "sketch.line".into(), params: json!({"points": [a, b]}) });
        }
    }
    out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    out.push(CommandCall {
        id: "solid.revolve".into(),
        params: json!({"sketch": format!("{}0.sketch", crate::emit::REF), "axis": "y", "angle": "360 deg", "operation": "new", "name": body, "body_name": body}),
    });
    if let Some(pts) = groove_section(g) {
        let at = out.len();
        out.push(CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": body_name(&g.id, "ring groove section"), "plane": {"origin": g.frame.origin, "x_dir": x, "y_dir": y}}),
        });
        for i in 0..pts.len() {
            if let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
                out.push(CommandCall { id: "sketch.line".into(), params: json!({"points": [a, b]}) });
            }
        }
        out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
        out.push(CommandCall {
            id: "solid.revolve".into(),
            params: json!({"sketch": format!("{}{at}.sketch", crate::emit::REF), "axis": "y", "angle": "360 deg", "operation": "cut", "targets": [body],
                "name": body_name(&g.id, "ring groove")}),
        });
    }
    let (face, back) = f.ring(g.s_face);
    // Through the ring, or tapped into it.
    let bottom = f.tapped.map_or(back - 1.0, |deep| face - deep);
    let n = f.bolt_count.max(1);
    let z = cross(y, x);
    let hole = |k: u32, name: String| {
        let a = f.first_hole_deg.to_radians() + std::f64::consts::TAU * f64::from(k) / f64::from(n);
        let off = add(mul(x, f.bolt_circle / 2.0 * a.det_cos()), mul(z, f.bolt_circle / 2.0 * a.det_sin()));
        CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": f.bolt_hole / 2.0, "height": face + 1.0 - bottom, "base": add(g.frame.at(bottom), off), "axis": y,
                "operation": "cut", "targets": [body], "name": name}),
        }
    };
    match holes {
        BoltHoles::Pattern => {
            let first = body_name(&g.id, "bolt hole");
            out.push(hole(0, first.clone()));
            if n > 1 {
                out.push(CommandCall {
                    id: "solid.pattern.circular".into(),
                    params: json!({"features": [first], "axis": {"origin": g.frame.origin, "dir": y}, "count": n, "name": body_name(&g.id, "bolt holes")}),
                });
            }
        }
        BoltHoles::Each => out.extend((0..n).map(|k| hole(k, body_name(&g.id, &format!("bolt hole {}", k + 1))))),
        BoltHoles::None => {}
    }
    out
}

/// The tolerance (mm³) on the measured change of the host's volume: 2 % of the expected change
/// plus the measuring error of a large body (its tessellated volume is good to about 3e-4).
pub fn tolerance(expected: f64, host_volume: f64) -> f64 {
    0.02 * expected.abs() + 3e-4 * host_volume.abs() + 1.0
}

/// A nozzle's dimensions as user parameters `V<vessel>_<nozzle>_<field>` (mm, degrees).
pub fn parameters(vessel_id: &str, gl: &Global, a: &Attachment, g: &NozzleGeom) -> Vec<crate::emit::Param> {
    let prefix = crate::emit::parameter_prefix(vessel_id);
    let id = crate::emit::ident(&g.id);
    let ax = vessel_axis(gl.orientation);
    let mut out = Vec::new();
    let mut push = |field: &str, value: f64, unit: &'static str, what: &str| {
        if value.is_finite() {
            out.push(crate::emit::Param { name: format!("{prefix}_{id}_{field}"), value, unit, comment: format!("nozzle {}: {what}", g.id) });
        }
    };
    push("neck_od", g.neck_od, "mm", "neck outside diameter");
    push("neck_wall", g.neck_wall, "mm", "neck wall");
    if let Some((s0, s1)) = g.hub {
        push("hub_height", s0 - g.frame.s_outer, "mm", "hub, straight part from the host's outside");
        push("hub_taper", s1 - s0, "mm", "hub taper length");
        push("pipe_od", g.pipe_od, "mm", "pipe outside diameter past the hub");
    }
    if let AttachmentKind::Nozzle { projection, .. } = &a.kind {
        push("projection", projection.mm, "mm", "flange face from the projection reference");
    }
    push("elevation", dot(g.frame.at(g.frame.s_outer), ax), "mm", "where the axis meets the host's outside, from the datum");
    push("azimuth", a.angle_deg, "deg", "azimuth");
    if let AttachmentKind::Nozzle { oval: Some(o), .. } = &a.kind {
        push("oval_long", o.long_mm, "mm", "inside, long axis");
        push("oval_short", o.short_mm, "mm", "inside, short axis");
    }
    if let Some(b) = &g.bend {
        push("elbow_angle", b.angle_deg, "deg", "elbow outside");
        push("elbow_radius", b.radius, "mm", "elbow centreline radius");
        push("run", b.tip.s_face, "mm", "from where the centrelines meet to the end of the run");
    }
    if let Some(p) = g.pad {
        push("pad_od", p.od, "mm", "pad outside diameter");
        push("pad_thk", p.thickness, "mm", "pad thickness");
    }
    if let Some(f) = g.tip().flange {
        push("flange_od", f.od, "mm", "flange outside diameter");
        push("bolt_circle", f.bolt_circle, "mm", "bolt circle diameter");
        push("bolt_count", f64::from(f.bolt_count), "", "bolt count");
        push("bolt_hole", f.bolt_hole, "mm", "bolt hole diameter");
        push("flange_thk", f.thickness, "mm", "flange ring thickness");
    }
    out
}
