// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The details of nozzles that are no straight pipe: one that turns outside the vessel, and an
//! elliptical manway. Both are drawn from the model's sizes (a section along the neck with the
//! host's wall, as [`crate::details::joined_section`] draws a neck joined to its host): the elbow
//! in the plane it turns in, the ellipse along its long side.

use solidcraft_engine::Session;
use triya_drawing::fmt::{deg, mm, num};
use triya_drawing::model::P2;
use triya_drawing::shaped::elbow_walls;
use triya_vessel::bend::Bend;
use triya_vessel::model::AttachmentKind;
use triya_vessel::nozzle::{NozzleGeom, V3, add, cross, dot, flange_section, mul, wall_beside};

use crate::compose::{BODY_PREFIX, Run};
use crate::details::{Notes, cell, fit_scale, host_wall, joined_section, sheet_texts, title};
use crate::frame::ViewFrame;

/// Room round what a detail shows (model mm).
const MARGIN: f64 = 30.0;

/// The detail of `g`, whose neck turns or is elliptical, in the cell `slot` of `sheet`.
pub(crate) fn detail(
    s: &mut Session,
    run: &mut Run,
    g: &NozzleGeom,
    marks: &[String],
    sheet: &str,
    role: &str,
    slot: usize,
) -> solidcraft_engine::Result<()> {
    // The views it had when the nozzle was a straight one.
    let key = format!("{role}.{}", g.id);
    let old: Vec<String> = [key.clone(), format!("cut.{key}")].iter().filter_map(|k| run.reg.views.remove(k)).collect();
    crate::registry::delete(s, &old)?;

    let f = &g.frame;
    // The plane: the neck's axis, and across it the way the elbow turns or the long side.
    let side: V3 = match (&g.bend, g.oval) {
        (Some(b), _) => b.toward,
        (None, Some(o)) => o.long,
        (None, None) => g.across().0,
    };
    let across = g.pad.map_or(0.0, |p| p.od).max(g.neck_od) / 2.0 + MARGIN;
    // What it shows, as (along the neck, toward `side`).
    let in_plane = |p: V3| {
        let v = add(p, mul(f.origin, -1.0));
        P2::new(dot(v, f.dir), dot(v, side))
    };
    let mut shown = vec![P2::new(g.s_start.min(f.s_inner) - MARGIN, -across), P2::new(g.s_end() + MARGIN, across)];
    if let Some(b) = &g.bend {
        let r = b.tip.flange.map_or(b.tip.neck_od, |f| f.od) / 2.0 + MARGIN;
        let over = cross(b.tip.frame.dir, cross(f.dir, side));
        shown.extend([r, -r].map(|k| in_plane(add(b.tip.frame.at(b.tip.s_face), mul(over, k)))));
    }
    let Some((lo, hi)) = triya_drawing::model::bounds(shown) else { return Ok(()) };
    // On the paper the vessel's axis stays upright or level where it lies in the plane.
    let axis = run.m.axis();
    let vertical = run.m.vertical();
    let level = |v: V3| if vertical { dot(v, axis).abs() < 0.7 } else { dot(v, axis).abs() >= 0.7 };
    let (mut x, mut y) = if level(f.dir) { (f.dir, side) } else { (side, f.dir) };
    let up = if vertical { axis } else { [0.0, 0.0, 1.0] };
    if dot(y, up) < -1e-9 {
        y = mul(y, -1.0);
    }
    if !vertical && dot(x, axis) < -1e-9 {
        x = mul(x, -1.0);
    }
    let (vc, text_top, room) = cell(slot);
    let size = hi.sub(lo);
    let size = if level(f.dir) { size } else { P2::new(size.y, size.x) };
    // (dimensions and notes stand round the section)
    let scale = fit_scale(size, P2::new(room.x - 70.0, room.y - 40.0));
    let mid = lo.add(hi).mul(0.5);
    let middle = add(f.at(mid.x), mul(side, mid.y));
    let frame = ViewFrame { id: String::new(), x, y, dir: cross(y, x), centre: [dot(middle, x), dot(middle, y)], scale, at: vc };

    let mut notes = Notes::new();
    let (Some(along), Some(toward)) = (frame.paper_dir(f.dir).unit(), frame.paper_dir(side).unit()) else { return Ok(()) };
    // Notes go to the side the elbow turns away from.
    let n = toward.mul(-1.0);
    let at = |s_: f64, k: f64| frame.paper(f.at(s_)).add(n.mul(k * frame.scale));
    // Where the wall is beside the nozzle: it slants across one that leans.
    let host = run.m.r.station(&g.host);
    let host_t = host.map_or(f.s_outer - f.s_inner, |st| st.thickness);
    let wall = |k: f64, off: f64| host.and_then(|st| wall_beside(&run.m.doc.global, st, g, mul(side, -k), off));
    host_wall(&mut notes, g, host_t, &at, &wall, (across, g.s_start.min(f.s_inner) - MARGIN), along, n);
    joined_section(&mut notes, g, host_t, &at, &wall);
    let label = |notes: &mut Notes, to: P2, by: P2, text: &str| notes.leader(to.add(by), to, text);
    let neck = at((f.s_outer + g.s_neck_end) / 2.0, g.neck_od / 2.0);
    match (&g.bend, g.oval) {
        (Some(b), _) => bend(&mut notes, g, b, &frame, &at, across, along, n),
        (None, Some(o)) => {
            let ri = g.neck_id() / 2.0;
            notes.dim(
                at(f.s_outer, 0.0),
                at(g.s_face, 0.0),
                at(f.s_outer, across).add(n.mul(6.0)),
                along,
                format!("{} PROJ.", mm(g.s_face - f.s_outer)),
            );
            let has = |part: &str| run.bodies.iter().any(|(b, _)| *b == format!("{BODY_PREFIX}{} {part}", g.id));
            let covered = has("cover");
            let gasket = run.m.attachment(&g.id).and_then(|a| match &a.kind {
                AttachmentKind::Nozzle { gasket, .. } => gasket.as_ref().and_then(|x| x.thickness_mm),
                _ => None,
            });
            let c = triya_vessel::oval::cover_sizes(g, gasket);
            // The opening across its long side, past whatever is on the neck's end.
            let top = g.s_face + if covered { c.yoke[1] + 2.0 * c.stud } else { 0.0 };
            let (a, b_) = (at(top, -ri), at(top, ri));
            let text = format!("{} x {} OPENING", mm(2.0 * ri), mm(2.0 * (ri - o.less)));
            notes.dim(a, b_, a.add(clear(along, n, &text)), n, text);
            if covered {
                let ro = g.neck_od / 2.0;
                let mut rect = |s0: f64, s1: f64, k0: f64, k1: f64, rising: bool| {
                    notes.cut(&[at(s0, k0), at(s1, k0), at(s1, k1), at(s0, k1)], rising);
                };
                for k in [-1.0, 1.0] {
                    rect(c.seat, g.s_start, k * ri, k * ro, false);
                    let (k0, k1) = (k * c.at - c.yoke[0] / 2.0, k * c.at + c.yoke[0] / 2.0);
                    rect(g.s_face, g.s_face + c.yoke[1], k0, k1, false);
                }
                rect(c.seat - o.cover_thk, c.seat, -ro, ro, true);
                for k in [-1.0, 1.0] {
                    use triya_drawing::plot::Plotter;
                    let (k0, k1) = (k * c.at - c.stud / 2.0, k * c.at + c.stud / 2.0);
                    let end = g.s_face + c.yoke[1] + 1.5 * c.stud;
                    notes.p.polyline(&[at(c.seat, k0), at(end, k0), at(end, k1), at(c.seat, k1)], true);
                }
                let plate = at(c.seat - o.cover_thk, -0.7 * ro);
                label(&mut notes, plate, along.mul(-24.0).sub(n.mul(24.0)), &format!("COVER {} THK, GASKET {} THK", num(o.cover_thk), num(c.gasket)));
                let yoke = at(g.s_face + c.yoke[1], -c.at - c.yoke[0] / 2.0);
                label(
                    &mut notes,
                    yoke,
                    along.mul(8.0).sub(n.mul(26.0)),
                    &format!("2 YOKES {} x {}, 2 STUDS DIA {}", num(c.yoke[0]), num(c.yoke[1]), num(c.stud)),
                );
            }
        }
        (None, None) => {}
    }
    label(&mut notes, neck, n.mul(30.0).add(along.mul(if along.y.abs() > 0.7 { 4.0 } else { 26.0 })), &format!("NECK {} THK", num(g.neck_wall)));
    // (the welds are where the wall is beside the neck, not at its crown)
    let on_wall = |k: f64, off: f64| wall(k, host_t + off).unwrap_or(f.s_outer + off);
    let (pad, ro) = (g.pad.map_or(0.0, |p| p.thickness), g.neck_od / 2.0);
    let root = on_wall(-ro, pad);
    // A padded wall that falls away leaves the room outside it.
    let by = if pad > 0.0 && root < f.s_outer { along.mul(14.0).sub(n.mul(26.0)) } else { along.mul(-16.0).sub(n.mul(22.0)) };
    label(&mut notes, at(root, -ro), by, "WELD: NECK TO HOST");
    if let Some(p) = g.pad {
        let edge = at(on_wall(p.od / 2.0, pad), p.od / 2.0);
        label(&mut notes, edge, n.mul(18.0).add(along.mul(10.0)), "WELD: PAD");
    }
    sheet_texts(s, run, notes, sheet);
    title(s, run, g, marks, sheet, frame.scale, P2::new(vc.x, text_top));
    Ok(())
}

/// How far `away` from what it measures a dimension along `dir` stands: a text on an upright one is
/// left of its line, so on the right side it needs room there.
fn clear(away: P2, dir: P2, text: &str) -> P2 {
    let beside = if dir.y.abs() > 0.9 && away.x > 0.0 { triya_drawing::plot::text_width(text, 3.5) } else { 0.0 };
    away.mul(8.0 + beside)
}

/// The elbow, the run and its flange with their sizes. `at(s, k)` is the paper point `s` along the
/// neck and `k` away from the turn (`n`).
#[allow(clippy::too_many_arguments)]
fn bend(notes: &mut Notes, g: &NozzleGeom, b: &Bend, frame: &ViewFrame, at: &dyn Fn(f64, f64) -> P2, across: f64, along: P2, n: P2) {
    use triya_drawing::plot::Plotter;
    let tip = &b.tip;
    for wall in elbow_walls(g, b) {
        notes.cut(&wall.iter().map(|p| frame.paper(*p)).collect::<Vec<P2>>(), false);
    }
    let Some(out) = frame.paper_dir(tip.frame.dir).unit() else { return };
    // Hatched across the run, also where it slopes as the hatching does; the flange the other way.
    let rising = out.x * out.y <= 1e-6;
    // Across the run, away from the vessel.
    let over = if out.perp().x * along.x + out.perp().y * along.y < 0.0 { out.perp().mul(-1.0) } else { out.perp() };
    let run_at = |s_: f64, k: f64| frame.paper(tip.frame.at(s_)).add(over.mul(k * frame.scale));
    if tip.s_neck_end - tip.frame.s_outer > 0.5 {
        let (r, ri) = (tip.neck_od / 2.0, tip.neck_id() / 2.0);
        for k in [-1.0, 1.0] {
            let mut wall: Vec<P2> =
                tip.neck_frusta(tip.frame.s_outer).iter().flat_map(|(a, e, r0, r1)| [run_at(*a, k * r0), run_at(*e, k * r1)]).collect();
            if wall.is_empty() {
                wall = vec![run_at(tip.frame.s_outer, k * r), run_at(tip.s_neck_end, k * r)];
            }
            wall.extend([run_at(tip.s_neck_end, k * ri), run_at(tip.frame.s_outer, k * ri)]);
            notes.cut(&wall, rising);
        }
    }
    if let Some(section) = flange_section(tip) {
        for k in [-1.0, 1.0] {
            notes.cut(&section.iter().map(|p| run_at(p[1], k * p[0])).collect::<Vec<P2>>(), !rising);
        }
    }
    // The centre lines, to the corner and on.
    let corner = at(b.s_corner, 0.0);
    notes.p.line(at(g.s_start, 0.0), corner);
    notes.p.line(corner, run_at(tip.s_face, 0.0).add(out.mul(4.0)));
    let f = &g.frame;
    notes.dim(at(f.s_outer, 0.0), corner, at(f.s_outer, across).add(n.mul(6.0)), along, format!("{} PROJ.", mm(b.s_corner - f.s_outer)));
    let r = tip.flange.map_or(tip.neck_od, |f| f.od) / 2.0;
    let text = format!("{} RUN", mm(tip.s_face));
    notes.dim(corner, run_at(tip.s_face, 0.0), run_at(tip.s_face, r).add(clear(over, out, &text)), out, text);
    if let Some(fl) = tip.flange {
        let (a, e) = (run_at(tip.s_face, -fl.od / 2.0), run_at(tip.s_face, fl.od / 2.0));
        let text = format!("{} FLANGE OD", mm(fl.od));
        notes.dim(a, e, a.add(clear(out, over, &text)), over, text);
    }
    // The inside of the elbow, half way round, its note between the neck and the run.
    let half = (b.angle_deg.to_radians() / 2.0, b.radius - g.pipe_od / 2.0);
    let (sn, cs) = {
        use cad_geom::det::DetMath as _;
        half.0.det_sin_cos()
    };
    let back = at(b.s_corner - b.tangent + half.1 * sn, half.1 * cs - b.radius);
    let kind = if b.short_radius { "SHORT RADIUS " } else { "" };
    let text = format!("{} {kind}ELBOW, R {}", deg(b.angle_deg), num(b.radius));
    let away = n.add(along).mul(-1.0);
    let step = P2::new(away.x.signum() * (triya_drawing::plot::text_width(&text, 2.5) / 2.0 + 6.0), away.y.signum() * 28.0);
    notes.leader(back.add(step), back, &text);
}
