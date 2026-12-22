// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Internals (Plan-2 D2.4): tray support rings with a downcomer's bolting bars, a demister pad on
//! its support ring between grids, segmental baffles, weirs, impingement plates and inlet
//! distributor headers. Like the supports ([`crate::support`]) every part is a body of its own,
//! placed against the shell's inside or clear of it and never joined to it, its volume in closed
//! form; the drawings show them dashed behind the shell.
//!
//! All of them sit in a cylinder, at `axial` (the datum or the host's start) and `angle_deg`:
//! - tray rings: `count` rings `spacing_mm` apart upward, `axial` at the first ring's top; each
//!   `width_mm` in from the shell. A `downcomer` adds two flat bars under each ring where the
//!   downcomer's chord (`chord_mm` from the axis toward `angle_deg`) meets the shell, standing in
//!   `width_mm` and down `height_mm`;
//! - demister: the pad (`thickness_mm`, its underside at `axial`, `clearance_mm` off the shell),
//!   grids `grid_thk_mm` thick above and below it, the support ring under the lower grid;
//! - baffle: a plate square to the axis, centred on `axial`: the shell's circle (less
//!   `clearance_mm`) without the window, the segment `cut_mm` deep from the shell at `angle_deg`;
//! - weir: the segment `height_mm` deep from the shell at `angle_deg`, square to the axis;
//! - impingement plate: `width_mm` across by `length_mm` along the axis, its back `gap_mm` in from
//!   the shell at `angle_deg`, on two bars to the shell at its edges;
//! - distributor: a pipe header along the diameter through `angle_deg` at `axial`, its ends
//!   capped, holes along its underside.

use cad_geom::det::DetMath as _;
use std::f64::consts::PI;

use serde_json::json;
use triya_stdlib::TableSet;

use crate::Result;
use crate::emit::{CommandCall, Seg};
use crate::eval::{Profile, Station};
use crate::model::{Attachment, AttachmentKind, RingBar, VesselDoc};
use crate::nozzle::{add, mul, sub, unit};
use crate::support::{SupportGeom, axial_z, body_name, frame_at, invalid, plate, push_params, radial_plate, rect, ring, rod};

/// At most this many tray rings in one attachment.
pub const MAX_TRAYS: u32 = 200;

/// The part of the disc of radius `rr` about the origin on one side of the chord `x = s`: away
/// from +x (`x ≤ s`, a baffle) or toward it (`x ≥ s`, a weir). The arc is drawn in pieces under
/// 90°, so each runs the short way round as `emit` draws it.
pub fn disc_segment(rr: f64, s: f64, toward: bool) -> Vec<Seg> {
    let w = (rr * rr - s * s).max(0.0).sqrt();
    let th = w.det_atan2(s);
    // From one end of the chord round the kept side to the other.
    let (t0, sweep) = if toward { (-th, 2.0 * th) } else { (th, 2.0 * PI - 2.0 * th) };
    let n = (sweep / (PI / 2.0)).ceil().max(1.0);
    let at = |t: f64| [rr * t.det_cos(), rr * t.det_sin()];
    let mut segs: Vec<Seg> =
        (0..n as u32).map(|i| Seg::Arc { c: [0.0, 0.0], a: at(t0 + sweep * f64::from(i) / n), b: at(t0 + sweep * f64::from(i + 1) / n) }).collect();
    segs.push(Seg::Line(at(t0 + sweep), at(t0)));
    segs
}

/// The area of the segment of a disc of radius `rr` beyond the chord at `s` from the centre.
pub fn segment_area(rr: f64, s: f64) -> f64 {
    let s = s.clamp(-rr, rr);
    rr * rr * (s / rr).det_acos() - s * (rr * rr - s * s).sqrt()
}

/// The internal `a` in its host cylinder.
pub(crate) fn resolve(doc: &VesselDoc, a: &Attachment, host: &Station, tables: &TableSet, g: &mut SupportGeom) -> Result<()> {
    if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
        return Err(invalid(a, format!("internals go in a cylinder (`{}` is a {})", host.id, host.kind)));
    }
    let ri = host.r_from;
    let z = axial_z(a, host);
    let on = |z0: f64, z1: f64| z0 >= host.z_from - 1e-6 && z1 <= host.z_to + 1e-6;
    let (ax, u, t) = frame_at(doc, a.angle_deg);
    match &a.kind {
        AttachmentKind::TrayRing { width_mm: w, thk_mm: th, count, spacing_mm, downcomer } => {
            if *count > MAX_TRAYS {
                return Err(invalid(a, format!("at most {MAX_TRAYS} tray rings")));
            }
            if !(*w < ri) {
                return Err(invalid(a, "the ring is wider than the vessel's radius"));
            }
            let top = z + f64::from(count.saturating_sub(1)) * spacing_mm;
            let below = th + downcomer.map_or(0.0, |d| d.height_mm);
            if !on(z - below, top) {
                return Err(invalid(a, format!("the rings ({:.0} … {top:.0}) run off their host `{}`", z - below, host.id)));
            }
            // The bars stand where the downcomer's chord meets the shell, square to it.
            let bars = match downcomer {
                Some(d) => {
                    if !(d.chord_mm + d.width_mm < ri && d.thk_mm < ri) {
                        return Err(invalid(a, "the downcomer's chord and bars do not fit in the vessel"));
                    }
                    let phi = (d.chord_mm / ri).det_acos().to_degrees();
                    vec![(a.angle_deg - phi, 'a'), (a.angle_deg + phi, 'b')]
                }
                None => Vec::new(),
            };
            for k in 0..*count {
                let zt = z + f64::from(k) * spacing_mm;
                let n = k + 1;
                g.parts.push(ring(
                    &body_name(&a.id, &format!("ring {n}")),
                    &format!("tray support ring {w}x{th}"),
                    ax,
                    u,
                    &rect([ri - w, zt - th], [ri, zt]),
                    360.0,
                ));
                if let Some(d) = downcomer {
                    // The bar's outer edge on the shell's inside, both faces clear of it.
                    let rf = (ri * ri - (d.thk_mm / 2.0).det_powi(2)).sqrt();
                    let (z0, z1) = (zt - th - d.height_mm, zt - th);
                    for (deg, side) in &bars {
                        let (bax, bu, bt) = frame_at(doc, *deg);
                        g.parts.push(radial_plate(
                            &body_name(&a.id, &format!("ring {n} bar {side}")),
                            &format!("downcomer bar {}x{}", d.width_mm, d.thk_mm),
                            bax,
                            bu,
                            bt,
                            0.0,
                            &[[rf - d.width_mm, z0], [rf, z0], [rf, z1], [rf - d.width_mm, z1]],
                            d.thk_mm,
                        ));
                    }
                }
            }
            push_params(
                doc,
                a,
                g,
                &[
                    ("position", z, "mm", "top of the first ring from the datum"),
                    ("count", f64::from(*count), "", "rings"),
                    ("spacing", *spacing_mm, "mm", "ring spacing"),
                    ("width", *w, "mm", "ring width"),
                ],
            );
        }
        AttachmentKind::Demister { thickness_mm: tp, clearance_mm, support_ring, grid_thk_mm: gt } => {
            let rp = ri - clearance_mm.unwrap_or(5.0);
            let sr = support_ring.unwrap_or(RingBar { width_mm: 50.0, thk_mm: 10.0 });
            if !(rp > 0.0 && sr.width_mm < ri) {
                return Err(invalid(a, "the pad or its support ring does not fit the vessel"));
            }
            let zb = z - gt;
            if !on(zb - sr.thk_mm, z + tp + gt) {
                return Err(invalid(a, format!("the demister ({:.0} … {:.0}) runs off its host `{}`", zb - sr.thk_mm, z + tp + gt, host.id)));
            }
            g.parts.push(rod(&body_name(&a.id, "pad"), &format!("demister pad dia {:.0} x {tp} (wire mesh)", 2.0 * rp), mul(ax, z), ax, rp, *tp));
            if *gt > 0.0 {
                g.parts.push(rod(&body_name(&a.id, "grid bottom"), &format!("demister grid {gt} thk"), mul(ax, zb), ax, rp, *gt));
                g.parts.push(rod(&body_name(&a.id, "grid top"), &format!("demister grid {gt} thk"), mul(ax, z + tp), ax, rp, *gt));
            }
            g.parts.push(ring(
                &body_name(&a.id, "support ring"),
                &format!("demister support ring {}x{}", sr.width_mm, sr.thk_mm),
                ax,
                u,
                &rect([ri - sr.width_mm, zb - sr.thk_mm], [ri, zb]),
                360.0,
            ));
            push_params(doc, a, g, &[("position", z, "mm", "pad underside from the datum"), ("thickness", *tp, "mm", "pad thickness")]);
        }
        AttachmentKind::Baffle { cut_mm, thk_mm: th, clearance_mm } => {
            let rr = ri - clearance_mm.unwrap_or(3.0);
            let s = ri - cut_mm;
            if !(rr > 0.0 && s > -rr && s < rr) {
                return Err(invalid(a, format!("a {cut_mm} mm window does not cut a {:.0} mm baffle", 2.0 * rr)));
            }
            if !on(z - th / 2.0, z + th / 2.0) {
                return Err(invalid(a, format!("at {z} mm it is not in its host `{}`", host.id)));
            }
            let cut_pct = 100.0 * cut_mm / (2.0 * ri);
            g.parts.push(plate(
                &body_name(&a.id, "plate"),
                &format!("baffle {th} thk, {cut_pct:.0} % cut"),
                mul(ax, z),
                u,
                t,
                &disc_segment(rr, s, false),
                *th,
                true,
            ));
            push_params(doc, a, g, &[("position", z, "mm", "baffle from the datum"), ("cut", *cut_mm, "mm", "window depth from the shell")]);
        }
        AttachmentKind::Weir { height_mm, thk_mm: th } => {
            let s = ri - height_mm;
            if !(s > -ri && s < ri) {
                return Err(invalid(a, format!("a {height_mm} mm weir does not fit a {:.0} mm vessel", 2.0 * ri)));
            }
            if !on(z - th / 2.0, z + th / 2.0) {
                return Err(invalid(a, format!("at {z} mm it is not in its host `{}`", host.id)));
            }
            g.parts.push(plate(
                &body_name(&a.id, "plate"),
                &format!("weir {height_mm} high, {th} thk"),
                mul(ax, z),
                u,
                t,
                &disc_segment(ri, s, true),
                *th,
                true,
            ));
            push_params(doc, a, g, &[("position", z, "mm", "weir from the datum"), ("height", *height_mm, "mm", "weir height")]);
        }
        AttachmentKind::ImpingementPlate { width_mm: w, length_mm: l, thk_mm: th, gap_mm, bar_thk_mm } => {
            let back = ri - gap_mm;
            if !(back - th > 0.0 && back.det_hypot(w / 2.0) < ri) {
                return Err(invalid(a, "the plate's corners reach the shell: make it narrower or move it further in"));
            }
            if !on(z - l / 2.0, z + l / 2.0) {
                return Err(invalid(a, format!("the plate runs off its host `{}`", host.id)));
            }
            g.parts.push(plate(
                &body_name(&a.id, "plate"),
                &format!("impingement plate {w}x{l}x{th}"),
                add(mul(ax, z), mul(u, back - th)),
                t,
                ax,
                &rect([-w / 2.0, -l / 2.0], [w / 2.0, l / 2.0]),
                *th,
                false,
            ));
            let bt = bar_thk_mm.unwrap_or(*th);
            let tau = w / 2.0 - bt / 2.0;
            if !(tau > 0.0) {
                return Err(invalid(a, "the bars are wider than the plate"));
            }
            // Each bar from the plate's back to the shell's inside at its outer face.
            let shell = (ri * ri - (tau + bt / 2.0).det_powi(2)).max(0.0).sqrt();
            if !(shell > back + 1.0) {
                return Err(invalid(a, "no room for the bars between the plate and the shell"));
            }
            for (side, off) in [('a', tau), ('b', -tau)] {
                g.parts.push(radial_plate(
                    &body_name(&a.id, &format!("bar {side}")),
                    &format!("impingement plate bar {:.0}x{bt}", shell - back),
                    ax,
                    u,
                    t,
                    off,
                    &[[back, z - l / 2.0], [shell, z - l / 2.0], [shell, z + l / 2.0], [back, z + l / 2.0]],
                    bt,
                ));
            }
            push_params(doc, a, g, &[("position", z, "mm", "plate centre from the datum"), ("gap", *gap_mm, "mm", "shell to the plate")]);
        }
        AttachmentKind::Distributor { nps, schedule, length_mm, perforations, capped } => {
            let row = tables.pipe(nps, schedule).ok_or_else(|| invalid(a, format!("no pipe NPS {nps} schedule {schedule} in the tables")))?;
            if !row.verified.is_trusted() {
                g.unverified_table = true;
            }
            let (od, wall) = (row.od, row.wall);
            let len = length_mm.unwrap_or(2.0 * ri - 100.0);
            let tc = if *capped { wall.max(6.0) } else { 0.0 };
            if !(len > 0.0 && (len / 2.0 + tc).det_hypot(od / 2.0) < ri) {
                return Err(invalid(a, "the header does not fit across the vessel"));
            }
            if !on(z - od / 2.0, z + od / 2.0) {
                return Err(invalid(a, format!("the header runs off its host `{}`", host.id)));
            }
            let name = body_name(&a.id, "header");
            let from = sub(mul(ax, z), mul(u, len / 2.0));
            let mut p = crate::detail::pipe(&name, &format!("distributor header {od} x {wall}, {len:.0} long"), from, u, od, od - 2.0 * wall, len);
            if let Some(h) = perforations {
                if h.count > crate::detail::MAX_PERFORATIONS {
                    return Err(invalid(a, format!("at most {} perforations", crate::detail::MAX_PERFORATIONS)));
                }
                if !(h.dia_mm < 0.8 * od) {
                    return Err(invalid(a, "the holes must be narrower than the pipe"));
                }
                // Along the underside (world down, square to the header).
                let down = unit(sub([0.0, 0.0, -1.0], mul(u, -u[2]))).unwrap_or(mul(ax, -1.0));
                let spacing = len / f64::from(h.count + 1);
                let label = format!("{name} hole");
                p.calls.push(CommandCall {
                    id: "solid.cylinder".into(),
                    params: json!({"radius": h.dia_mm / 2.0, "height": od / 2.0 + 2.0, "base": add(from, mul(u, spacing)), "axis": down,
                        "operation": "cut", "targets": [name], "name": label}),
                });
                if h.count > 1 {
                    p.calls.push(CommandCall {
                        id: "solid.pattern.rectangular".into(),
                        params: json!({"features": [label], "dir1": u, "count1": h.count, "spacing1": spacing, "name": format!("{name} holes")}),
                    });
                }
                // Through one wall: about the hole's area times the wall (as the D1 sparger).
                p.volume -= f64::from(h.count) * PI / 4.0 * h.dia_mm * h.dia_mm * wall;
                p.what = format!("{} with {} holes dia {}", p.what, h.count, h.dia_mm);
            }
            g.parts.push(p);
            if *capped {
                g.parts.push(rod(&body_name(&a.id, "cap a"), &format!("end cap plate dia {od} x {tc:.0}"), sub(from, mul(u, tc)), u, od / 2.0, tc));
                g.parts.push(rod(&body_name(&a.id, "cap b"), &format!("end cap plate dia {od} x {tc:.0}"), add(from, mul(u, len)), u, od / 2.0, tc));
            }
            push_params(doc, a, g, &[("position", z, "mm", "header from the datum"), ("length", len, "mm", "header length")]);
        }
        _ => return Err(invalid(a, "not an internal")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_have_the_area_of_their_closed_form() {
        for (rr, s, toward) in [(800.0, 400.0, false), (800.0, -300.0, false), (800.0, 500.0, true), (800.0, -200.0, true), (500.0, 499.0, true)] {
            let (area, _) = crate::support::area_moment(&disc_segment(rr, s, toward));
            let expect = if toward { segment_area(rr, s) } else { PI * rr * rr - segment_area(rr, s) };
            assert!((area - expect).abs() < 1e-5 * expect.max(1.0), "{rr} {s} {toward}: {area} vs {expect}");
        }
    }
}
