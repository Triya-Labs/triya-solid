// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Skirt openings and fire-proofing (Plan-2 D2.1) and the outfit (D2.5): nameplates, earthing
//! bosses, davit sockets, platforms and ladders. Like the supports ([`crate::support`]) every
//! part is a body of its own, placed against the shell and never joined to it, its volume in
//! closed form. The one exception is a skirt opening's hole, which the skirt's own plan cuts
//! ([`skirt_cuts`]), so moving an opening rebuilds the skirt.
//!
//! - skirt opening: a sleeve (`diameter_mm` inside, `sleeve_thk_mm` wall) square to the axis at
//!   `axial` (its centre) and `angle_deg`, `count` of them evenly round; from where its outside
//!   meets the skirt's inside (less `inside_mm`) to `projection_mm` past the skirt's outside;
//! - fire-proofing: concrete `thickness_mm` thick on the skirt's outside and/or inside, from
//!   `axial` (at least the base ring's top) up `height_mm`;
//! - nameplate: the plate (`len_mm` along the axis, `wid_mm` across) `standoff_mm` off the shell
//!   on two flat bars at its edges;
//! - earthing boss: a round bar `dia_mm` × `length_mm` square to the shell, `count` evenly round;
//! - davit socket: a pipe parallel to the axis, its bottom (closed by a plate) at `axial`, its
//!   axis `standoff_mm` off the shell, held by two clips;
//! - platform (vertical vessels): a deck `width_mm` wide, `gap_mm` off the shell, over
//!   `sweep_deg` centred on `angle_deg`, its top at `axial`; a toe plate and a handrail (posts
//!   and two rails) on its outer edge;
//! - ladder (vertical vessels): two side rails `width_mm` apart (centres), `standoff_mm` off the
//!   shell, from `axial` up `height_mm`, rungs every `rung_spacing_mm`, brackets to the shell.

use cad_geom::det::DetMath as _;
use std::f64::consts::PI;

use serde_json::json;
use triya_stdlib::TableSet;

use crate::emit::{CommandCall, Seg};
use crate::eval::{Detail, Resolved, Station};
use crate::model::{Attachment, AttachmentKind, OpeningPurpose, Orientation, RingBar, VesselDoc};
use crate::nozzle::{add, azimuth, mul};
use crate::support::{
    SupportGeom, axial_z, azimuths, body_name, frame_at, invalid, outside_radius, outside_radius_over, plate, polygon, push_params, radial_plate,
    rect, ring, rod,
};
use crate::{Result, VesselError};

/// At most this many openings, bosses in one attachment.
pub const MAX_COUNT: u32 = 16;
/// At most this many ladder rungs.
pub const MAX_RUNGS: u32 = 200;
/// Handrail: post and rail radius, height of the top and mid rails, post spacing, toe plate.
const RAIL_R: f64 = 21.0;
const TOP_RAIL: f64 = 1000.0;
const MID_RAIL: f64 = 500.0;
const POST_SPACING: f64 = 1500.0;
const TOE_H: f64 = 100.0;
const TOE_T: f64 = 10.0;

/// One opening through a skirt: its radial, centre height, hole radius and the sleeve's run.
struct Opening {
    u: [f64; 3],
    z: f64,
    /// How far its axis passes the skirt's, across `u`.
    offset: [f64; 3],
    r_hole: f64,
    /// The sleeve's inner end and the skirt's inside where the hole's outside meets it.
    rho_in: f64,
    rho_wall: f64,
    /// The skirt's outside (most, over the hole).
    ro: f64,
}

fn purpose_label(p: OpeningPurpose) -> &'static str {
    match p {
        OpeningPurpose::Access => "access opening",
        OpeningPurpose::Vent => "vent",
        OpeningPurpose::PipeSleeve => "pipe sleeve",
    }
}

/// The base ring's top (the skirt's start when it has none).
fn base_top(st: &Station) -> f64 {
    match st.detail {
        Detail::BaseRing { thickness, .. } => st.z_from + thickness,
        _ => st.z_from,
    }
}

/// The least inside radius of a skirt over `z0 … z1`.
fn inside_radius_under(st: &Station, z0: f64, z1: f64) -> Option<f64> {
    (0..=32).filter_map(|i| st.radius_at((z0 + (z1 - z0) * f64::from(i) / 32.0).clamp(st.z_from, st.z_to))).reduce(f64::min)
}

fn openings(doc: &VesselDoc, r: &Resolved, a: &Attachment, st: &Station) -> Result<Vec<Opening>> {
    let AttachmentKind::SkirtOpening { diameter_mm: d, sleeve_thk_mm, inside_mm, count, purpose, nozzle, .. } = &a.kind else {
        return Err(invalid(a, "not a skirt opening"));
    };
    if st.kind != "skirt" {
        return Err(invalid(a, format!("openings go through a skirt (`{}` is a {})", st.id, st.kind)));
    }
    if *count > MAX_COUNT {
        return Err(invalid(a, format!("at most {MAX_COUNT} openings")));
    }
    let ts = sleeve_thk_mm.unwrap_or(if *purpose == OpeningPurpose::Access { 10.0 } else { 6.0 });
    let rh = d / 2.0 + ts;
    // On the run of a nozzle's elbow, or where it says itself.
    let run = match nozzle {
        Some(n) => Some(
            r.crossings
                .iter()
                .find(|c| c.nozzle == *n && c.skirt == st.id)
                .ok_or_else(|| invalid(a, format!("the run of `{n}` does not cross the skirt `{}`", st.id)))?,
        ),
        None => None,
    };
    let ax = crate::nozzle::vessel_axis(doc.global.orientation);
    if let Some(c) = run {
        if crate::nozzle::dot(c.dir, ax).abs() > 1e-6 {
            return Err(invalid(a, format!("the run of `{}` does not leave square to the skirt; an opening cannot follow it", c.nozzle)));
        }
        if *count > 1 {
            return Err(invalid(a, "an opening on a nozzle's run is one opening"));
        }
        if !(*d > c.od) {
            return Err(invalid(a, format!("the opening ({d} mm) is no wider than the pipe of `{}` (OD {})", c.nozzle, c.od)));
        }
    }
    let y = run.map_or(0.0, |c| c.offset);
    let z = run.map_or_else(|| axial_z(a, st), |c| c.z);
    if !(z - rh > base_top(st) && z + rh < st.z_to) {
        return Err(invalid(a, format!("a {:.0} mm hole at {z:.0} mm does not fit between the base ring and the skirt's top", 2.0 * rh)));
    }
    let ri = inside_radius_under(st, z - rh, z + rh).ok_or_else(|| invalid(a, "not on the skirt"))?;
    let ro = outside_radius_over(st, z - rh, z + rh).ok_or_else(|| invalid(a, "not on the skirt"))?;
    if !(rh < 0.5 * ri) {
        return Err(invalid(a, "the hole is too large for the skirt"));
    }
    if f64::from(*count) * 2.0 * rh > 0.8 * 2.0 * PI * ri {
        return Err(invalid(a, "the openings overlap round the skirt"));
    }
    if !(y.abs() + rh < 0.8 * ri) {
        return Err(invalid(a, "the opening runs too far beside the skirt's axis"));
    }
    let rho_wall = (ri * ri - (y.abs() + rh).det_powi(2)).sqrt();
    let rho_in = rho_wall - inside_mm;
    if !(rho_in > 0.0) {
        return Err(invalid(a, "the sleeve reaches the axis"));
    }
    if let Some(c) = run {
        let offset = mul(crate::nozzle::cross(ax, c.dir), y);
        return Ok(vec![Opening { u: c.dir, z, offset, r_hole: rh, rho_in, rho_wall, ro }]);
    }
    Ok(azimuths(a.angle_deg, *count)
        .into_iter()
        .map(|deg| Opening { u: azimuth(&doc.global, deg), z, offset: [0.0; 3], r_hole: rh, rho_in, rho_wall, ro })
        .collect())
}

/// The cuts the skirt `st`'s plan ends with: one cylinder per opening through its wall.
pub fn skirt_cuts(doc: &VesselDoc, r: &Resolved, st: &Station) -> Vec<CommandCall> {
    let ax = crate::nozzle::vessel_axis(doc.global.orientation);
    let mut out = Vec::new();
    for a in doc.attachments.iter().filter(|a| a.host == st.id && matches!(a.kind, AttachmentKind::SkirtOpening { .. })) {
        let Ok(holes) = openings(doc, r, a, st) else { continue };
        for (k, o) in holes.iter().enumerate() {
            let from = o.rho_wall - 1.0;
            out.push(CommandCall {
                id: "solid.cylinder".into(),
                params: json!({"radius": o.r_hole, "height": o.ro + 2.0 - from, "base": add(o.offset, add(mul(ax, o.z), mul(o.u, from))), "axis": o.u,
                    "operation": "cut", "targets": [format!("Vessel {}", st.id)], "name": format!("Vessel {} opening {} {}", st.id, a.id, k + 1)}),
            });
        }
    }
    out
}

/// The metal the openings take out of the skirt `st` (mm³): a cylinder of radius `r` through a
/// wall from `ri` to `ro` (square to it), exact for a straight skirt.
pub fn skirt_hole_volume(doc: &VesselDoc, r: &Resolved, st: &Station) -> f64 {
    let mut v = 0.0;
    for a in doc.attachments.iter().filter(|a| a.host == st.id && matches!(a.kind, AttachmentKind::SkirtOpening { .. })) {
        let Ok(holes) = openings(doc, r, a, st) else { continue };
        for o in &holes {
            let (Some(ri), Some(ro)) = (st.radius_at(o.z), outside_radius(st, o.z)) else { continue };
            v += hole_through_wall(o.r_hole, ri, ro, crate::nozzle::norm(o.offset));
        }
    }
    v
}

/// `∫ 2√(r²−y²)·(√(ro²−(y+c)²) − √(ri²−(y+c)²)) dy` over `−r … r`, with `y = r sin θ` (Simpson);
/// `c` is how far the hole's axis passes the wall's.
pub fn hole_through_wall(r: f64, ri: f64, ro: f64, c: f64) -> f64 {
    let f = |th: f64| {
        let y = r * th.det_sin() + c;
        2.0 * r * r * th.det_cos().det_powi(2) * ((ro * ro - y * y).max(0.0).sqrt() - (ri * ri - y * y).max(0.0).sqrt())
    };
    let n = 256;
    let h = PI / f64::from(n);
    let mut s = f(-PI / 2.0) + f(PI / 2.0);
    for i in 1..n {
        s += f(-PI / 2.0 + h * f64::from(i)) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    s * h / 3.0
}

/// Skirt openings and fire-proofing.
pub(crate) fn skirt(doc: &VesselDoc, r: &Resolved, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    match &a.kind {
        AttachmentKind::SkirtOpening { diameter_mm: d, projection_mm, purpose, count, .. } => {
            let holes = openings(doc, r, a, host)?;
            let proj = projection_mm.unwrap_or(if *purpose == OpeningPurpose::Vent { 50.0 } else { 100.0 });
            for (k, o) in holes.iter().enumerate() {
                let len = o.ro + proj - o.rho_in;
                let od = 2.0 * o.r_hole;
                let name = if *count > 1 { body_name(&a.id, &format!("sleeve {}", k + 1)) } else { body_name(&a.id, "sleeve") };
                let ax = crate::nozzle::vessel_axis(doc.global.orientation);
                g.parts.push(crate::detail::pipe(
                    &name,
                    &format!("{} sleeve {od:.0} x {:.0}, {len:.0} long", purpose_label(*purpose), (od - d) / 2.0),
                    add(o.offset, add(mul(ax, o.z), mul(o.u, o.rho_in))),
                    o.u,
                    od,
                    *d,
                    len,
                ));
            }
            let z = holes.first().map_or(0.0, |o| o.z);
            push_params(doc, a, g, &[("position", z, "mm", "opening centre from the datum"), ("dia", *d, "mm", "opening inside diameter")]);
        }
        AttachmentKind::Fireproofing { thickness_mm: t, height_mm: h, outside, inside } => {
            if host.kind != "skirt" {
                return Err(invalid(a, format!("fire-proofing goes on a skirt (`{}` is a {})", host.id, host.kind)));
            }
            let z0 = axial_z(a, host).max(base_top(host));
            let z1 = z0 + h;
            if !(z1 <= host.z_to + 1e-6) {
                return Err(invalid(a, format!("{h} mm from {z0:.0} runs past the skirt's top ({:.0})", host.z_to)));
            }
            let (ax, u, _) = frame_at(doc, 0.0);
            let at = |z: f64| -> Result<(f64, f64)> {
                Ok((
                    host.radius_at(z).ok_or_else(|| invalid(a, "not on the skirt"))?,
                    outside_radius(host, z).ok_or_else(|| invalid(a, "not on the skirt"))?,
                ))
            };
            let ((ri0, ro0), (ri1, ro1)) = (at(z0)?, at(z1)?);
            if *outside {
                g.parts.push(ring(
                    &body_name(&a.id, "outside"),
                    &format!("fire-proofing {t} thk outside, {h} high (concrete)"),
                    ax,
                    u,
                    &polygon(&[[ro0, z0], [ro0 + t, z0], [ro1 + t, z1], [ro1, z1]]),
                    360.0,
                ));
            }
            if *inside {
                if !(ri0.min(ri1) - t > 0.0) {
                    return Err(invalid(a, "the inside fire-proofing fills the skirt"));
                }
                g.parts.push(ring(
                    &body_name(&a.id, "inside"),
                    &format!("fire-proofing {t} thk inside, {h} high (concrete)"),
                    ax,
                    u,
                    &polygon(&[[ri0 - t, z0], [ri0, z0], [ri1, z1], [ri1 - t, z1]]),
                    360.0,
                ));
            }
            push_params(doc, a, g, &[("from", z0, "mm", "fire-proofing from the datum"), ("height", *h, "mm", "fire-proofing height")]);
        }
        _ => return Err(invalid(a, "not a skirt opening or fire-proofing")),
    }
    Ok(())
}

/// The vessel's largest outside radius over `z0 … z1` (any element there).
fn outside_over_stack(r: &Resolved, z0: f64, z1: f64) -> Option<f64> {
    r.stations
        .iter()
        .filter(|s| s.axis_offset == [0.0; 3] && s.z_to >= z0 && s.z_from <= z1)
        .filter_map(|s| outside_radius_over(s, z0.max(s.z_from), z1.min(s.z_to)))
        .reduce(f64::max)
}

/// A circle of radius `r` about `c` as four quarter arcs.
fn circle(c: [f64; 2], r: f64) -> Vec<Seg> {
    let p = |k: u32| {
        let t = f64::from(k) * PI / 2.0;
        [c[0] + r * t.det_cos(), c[1] + r * t.det_sin()]
    };
    (0..4).map(|k| Seg::Arc { c, a: p(k), b: p(k + 1) }).collect()
}

/// Nameplates, earthing bosses, davit sockets, platforms and ladders.
pub(crate) fn outfit(doc: &VesselDoc, r: &Resolved, a: &Attachment, host: &Station, tables: &TableSet, g: &mut SupportGeom) -> Result<()> {
    let z = axial_z(a, host);
    let on_host = |z0: f64, z1: f64| z0 >= host.z_from - 1e-6 && z1 <= host.z_to + 1e-6;
    let (ax, u, t) = frame_at(doc, a.angle_deg);
    let vertical = doc.global.orientation == Orientation::Vertical;
    match &a.kind {
        AttachmentKind::Nameplate { plate: p, standoff_mm: s, bracket_thk_mm } => {
            let bt = bracket_thk_mm.unwrap_or(6.0);
            let (z0, z1) = (z - p.len_mm / 2.0, z + p.len_mm / 2.0);
            if !on_host(z0, z1) {
                return Err(invalid(a, format!("the plate runs off its host `{}`", host.id)));
            }
            let ro = outside_radius_over(host, z0, z1).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
            let tau = p.wid_mm / 2.0 - bt / 2.0;
            if !(tau > bt / 2.0 && tau < 0.5 * ro) {
                return Err(invalid(a, "the plate is too narrow for its brackets or too wide for the shell"));
            }
            let x0 = (ro * ro - (tau - bt / 2.0).det_powi(2)).sqrt();
            let xp = ro + s;
            if !(xp > x0 + 1.0) {
                return Err(invalid(a, "the standoff leaves no room for the brackets"));
            }
            g.parts.push(plate(
                &body_name(&a.id, "plate"),
                &format!("nameplate {}x{}x{}", p.len_mm, p.wid_mm, p.thk_mm),
                add(mul(ax, z), mul(u, xp)),
                t,
                ax,
                &rect([-p.wid_mm / 2.0, -p.len_mm / 2.0], [p.wid_mm / 2.0, p.len_mm / 2.0]),
                p.thk_mm,
                false,
            ));
            for (side, off) in [('a', tau), ('b', -tau)] {
                g.parts.push(radial_plate(
                    &body_name(&a.id, &format!("bracket {side}")),
                    &format!("nameplate bracket {:.0}x{}x{bt}", xp - x0, p.len_mm),
                    ax,
                    u,
                    t,
                    off,
                    &[[x0, z0], [xp, z0], [xp, z1], [x0, z1]],
                    bt,
                ));
            }
            push_params(doc, a, g, &[("position", z, "mm", "nameplate centre from the datum"), ("standoff", *s, "mm", "shell to the plate")]);
        }
        AttachmentKind::EarthingBoss { dia_mm: d, length_mm: l, count } => {
            if *count > MAX_COUNT {
                return Err(invalid(a, format!("at most {MAX_COUNT} bosses")));
            }
            if !on_host(z - d / 2.0, z + d / 2.0) {
                return Err(invalid(a, format!("at {z:.0} mm it is not on its host `{}`", host.id)));
            }
            let ro = outside_radius_over(host, z - d / 2.0, z + d / 2.0).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
            for (k, deg) in azimuths(a.angle_deg, *count).into_iter().enumerate() {
                let du = azimuth(&doc.global, deg);
                let name = if *count > 1 { body_name(&a.id, &format!("boss {}", k + 1)) } else { body_name(&a.id, "boss") };
                g.parts.push(rod(&name, &format!("earthing boss dia {d} x {l}"), add(mul(ax, z), mul(du, ro)), du, d / 2.0, *l));
            }
            push_params(doc, a, g, &[("position", z, "mm", "boss from the datum"), ("count", f64::from(*count), "", "bosses")]);
        }
        AttachmentKind::DavitSocket { nps, schedule, length_mm: l, standoff_mm: s, clip_thk_mm } => {
            let row = tables.pipe(nps, schedule).ok_or_else(|| invalid(a, format!("no pipe NPS {nps} schedule {schedule} in the tables")))?;
            if !row.verified.is_trusted() {
                g.unverified_table = true;
            }
            let (od, wall) = (row.od, row.wall);
            let tc = clip_thk_mm.unwrap_or(12.0);
            if !on_host(z - tc, z + l) {
                return Err(invalid(a, format!("the socket ({:.0} … {:.0}) runs off its host `{}`", z - tc, z + l, host.id)));
            }
            let ro = outside_radius_over(host, z - tc, z + l).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
            let rc = ro + s;
            let rp = rc - od / 2.0;
            if !(rp > ro + 10.0) {
                return Err(invalid(a, format!("a {od} mm socket {s} mm off the shell touches it: stand it off at least {:.0}", od / 2.0 + 10.0)));
            }
            let c = mul(u, rc);
            g.parts.push(crate::detail::pipe(
                &body_name(&a.id, "socket"),
                &format!("davit socket {od} x {wall}, {l} long"),
                add(c, mul(ax, z)),
                ax,
                od,
                od - 2.0 * wall,
                *l,
            ));
            g.parts.push(rod(
                &body_name(&a.id, "bottom plate"),
                &format!("davit socket bottom plate dia {od} x {tc}"),
                add(c, mul(ax, z - tc)),
                ax,
                od / 2.0,
                tc,
            ));
            let hc = (l / 3.0).min(100.0);
            for (side, (c0, c1)) in [('a', (z, z + hc)), ('b', (z + l - hc, z + l))] {
                g.parts.push(radial_plate(
                    &body_name(&a.id, &format!("clip {side}")),
                    &format!("davit socket clip {:.0}x{hc:.0}x{tc}", rp - ro),
                    ax,
                    u,
                    t,
                    0.0,
                    &[[ro, c0], [rp, c0], [rp, c1], [ro, c1]],
                    tc,
                ));
            }
            push_params(doc, a, g, &[("position", z, "mm", "socket bottom from the datum"), ("standoff", *s, "mm", "shell to the socket's axis")]);
        }
        AttachmentKind::Platform { width_mm: w, sweep_deg, gap_mm, deck_thk_mm, handrail } => {
            if !vertical {
                return Err(VesselError::NotSupportedYet("platforms on a horizontal vessel".into()));
            }
            let tk = deck_thk_mm.unwrap_or(8.0);
            if !on_host(z - tk, z) {
                return Err(invalid(a, format!("the deck at {z:.0} mm is not beside its host `{}`", host.id)));
            }
            if !(*w >= 150.0) {
                return Err(invalid(a, "a platform is at least 150 mm wide"));
            }
            let ro = outside_radius_over(host, z - tk, z).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
            let (r0, r1) = (ro + gap_mm, ro + gap_mm + w);
            let sweep = sweep_deg.min(360.0);
            g.parts.push(ring(
                &body_name(&a.id, "deck"),
                &format!("platform deck plate {tk} thk, {w} wide"),
                ax,
                u,
                &rect([r0, z - tk], [r1, z]),
                sweep,
            ));
            g.parts.push(ring(
                &body_name(&a.id, "toe plate"),
                &format!("platform toe plate {TOE_H}x{TOE_T}"),
                ax,
                u,
                &rect([r1 - TOE_T, z], [r1, z + TOE_H]),
                sweep,
            ));
            if *handrail {
                let rpost = r1 - TOE_T - RAIL_R - 5.0;
                let full = sweep >= 360.0;
                // End posts stand in from the deck's ends by their own radius and a little.
                let inset = if full { 0.0 } else { ((RAIL_R + 10.0) / rpost).to_degrees() };
                let span = sweep - 2.0 * inset;
                if !(span > 0.0) {
                    return Err(invalid(a, "the platform is too short for a handrail"));
                }
                let arc = span.to_radians() * rpost;
                let gaps = (arc / POST_SPACING).ceil().max(if full { 4.0 } else { 1.0 });
                if gaps > 64.0 {
                    return Err(invalid(a, "more than 64 handrail posts"));
                }
                let gaps = gaps as u32;
                let posts = if full { gaps } else { gaps + 1 };
                let first = if full { a.angle_deg } else { a.angle_deg - span / 2.0 };
                for k in 0..posts {
                    let deg = first + span * f64::from(k) / f64::from(gaps);
                    let du = azimuth(&doc.global, deg);
                    g.parts.push(rod(
                        &body_name(&a.id, &format!("post {}", k + 1)),
                        &format!("handrail post dia {:.0}", 2.0 * RAIL_R),
                        add(mul(ax, z), mul(du, rpost)),
                        ax,
                        RAIL_R,
                        TOP_RAIL - RAIL_R,
                    ));
                }
                let rails = if full { 360.0 } else { span };
                g.parts.push(ring(
                    &body_name(&a.id, "top rail"),
                    &format!("handrail top rail dia {:.0}", 2.0 * RAIL_R),
                    ax,
                    u,
                    &circle([rpost, z + TOP_RAIL], RAIL_R),
                    rails,
                ));
                // The mid rail runs inside the posts, against them.
                g.parts.push(ring(
                    &body_name(&a.id, "mid rail"),
                    &format!("handrail mid rail dia {:.0}", 2.0 * RAIL_R),
                    ax,
                    u,
                    &circle([rpost - 2.0 * RAIL_R, z + MID_RAIL], RAIL_R),
                    rails,
                ));
            }
            push_params(
                doc,
                a,
                g,
                &[("elevation", z, "mm", "deck top from the datum"), ("width", *w, "mm", "deck width"), ("sweep", sweep, "deg", "platform sweep")],
            );
        }
        AttachmentKind::Ladder { height_mm: h, width_mm: w, standoff_mm: s, rung_dia_mm, rung_spacing_mm, rail } => {
            if !vertical {
                return Err(VesselError::NotSupportedYet("ladders on a horizontal vessel".into()));
            }
            let rl = rail.unwrap_or(RingBar { width_mm: 65.0, thk_mm: 12.0 });
            let (rr, sp) = (rung_dia_mm.unwrap_or(20.0) / 2.0, rung_spacing_mm.unwrap_or(300.0));
            let z1 = z + h;
            let ro = outside_over_stack(r, z, z1).ok_or_else(|| invalid(a, "no shell beside the ladder"))?;
            let rc = ro + s;
            let inner = rc - rl.width_mm / 2.0;
            let tau = w / 2.0;
            if !(tau - rl.thk_mm / 2.0 > rr && tau < 0.4 * ro) {
                return Err(invalid(a, "the ladder is too narrow for its rungs or too wide for the shell"));
            }
            if !(inner > ro + 10.0) {
                return Err(invalid(a, format!("a {s} mm standoff puts the rails against the shell: at least {:.0}", rl.width_mm / 2.0 + 10.0)));
            }
            let rungs = ((h - 1.0) / sp).floor();
            if !(rungs >= 1.0 && rungs <= f64::from(MAX_RUNGS)) {
                return Err(invalid(a, format!("between 1 and {MAX_RUNGS} rungs ({h} mm at {sp} mm)")));
            }
            for (side, off) in [('a', tau), ('b', -tau)] {
                g.parts.push(radial_plate(
                    &body_name(&a.id, &format!("rail {side}")),
                    &format!("ladder side rail {}x{}, {h} long", rl.width_mm, rl.thk_mm),
                    ax,
                    u,
                    t,
                    off,
                    &[[inner, z], [rc + rl.width_mm / 2.0, z], [rc + rl.width_mm / 2.0, z1], [inner, z1]],
                    rl.thk_mm,
                ));
            }
            let len = w - rl.thk_mm;
            for k in 1..=rungs as u32 {
                let zk = z + sp * f64::from(k);
                g.parts.push(rod(
                    &body_name(&a.id, &format!("rung {k}")),
                    &format!("ladder rung dia {:.0} x {len:.0}", 2.0 * rr),
                    add(add(mul(ax, zk), mul(u, rc)), mul(t, -len / 2.0)),
                    t,
                    rr,
                    len,
                ));
            }
            // Brackets to the shell: one pair near the foot, then every 2500 mm.
            let hb = 100.0;
            let mut zb = z + (h / 2.0).min(300.0) - hb / 2.0;
            let mut row = 1;
            while zb + hb <= z1 && row <= 24 {
                let rs = outside_over_stack(r, zb, zb + hb).unwrap_or(ro);
                let x0 = (rs * rs - (tau - rl.thk_mm / 2.0).det_powi(2)).max(0.0).sqrt();
                if inner > x0 + 1.0 {
                    for (side, off) in [('a', tau), ('b', -tau)] {
                        g.parts.push(radial_plate(
                            &body_name(&a.id, &format!("bracket {row}{side}")),
                            &format!("ladder bracket {:.0}x{hb:.0}x{}", inner - x0, rl.thk_mm),
                            ax,
                            u,
                            t,
                            off,
                            &[[x0, zb], [inner, zb], [inner, zb + hb], [x0, zb + hb]],
                            rl.thk_mm,
                        ));
                    }
                }
                zb += 2500.0;
                row += 1;
            }
            push_params(
                doc,
                a,
                g,
                &[
                    ("from", z, "mm", "ladder foot from the datum"),
                    ("height", *h, "mm", "ladder height"),
                    ("standoff", *s, "mm", "shell to the rails"),
                ],
            );
        }
        _ => return Err(invalid(a, "not an outfit item")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_through_a_thin_wall_is_its_area_times_the_wall() {
        // Thin wall far from the axis: π r² t.
        let v = hole_through_wall(50.0, 10_000.0, 10_010.0, 0.0);
        assert!((v - PI * 2500.0 * 10.0).abs() < 1e-3 * v, "{v}");
        // A large hole in a small shell: off the centre line the wall is crossed obliquely, so
        // a little more than π r² t.
        let v = hole_through_wall(250.0, 800.0, 830.0, 0.0);
        assert!(v > PI * 250.0 * 250.0 * 30.0 && v < 1.02 * PI * 250.0 * 250.0 * 30.0, "{v}");
    }
}
