// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A nozzle that turns outside the vessel: an elbow and a straight run to its flange or weld end,
//! and where that run crosses the skirt.
//!
//! The projection of such a nozzle is to its corner, where the two centrelines meet, and
//! `run_mm` from there to the end, as a drawing dimensions them. The elbow of centreline radius `R`
//! turning by `θ` starts `R tan(θ/2)` before the corner and ends as far past it. The straight neck
//! up to the elbow is an ordinary nozzle without a flange; the run is one on an axis of its own,
//! `s = 0` at the corner ([`Bend::tip`]). Elbow and run are bodies of their own, as flanges are.

use cad_geom::det::DetMath as _;
use serde_json::json;
use std::f64::consts::PI;
use triya_stdlib::TableSet;

use crate::emit::{CommandCall, REF};
use crate::eval::{Resolved, Station};
use crate::model::{Attachment, AttachmentKind, BendTurn, NeckType, NozzleAttach, Orientation, OutsideElbow, Projection, ProjectionFrom, VesselDoc};
use crate::nozzle::{self, NozzleFrame, NozzleGeom, V3, add, azimuth, cross, dot, mul, norm, sub, unit, vessel_axis};
use crate::support::Part;
use crate::{Result, VesselError};

/// An elbow and the run past it, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct Bend {
    pub angle_deg: f64,
    /// Centreline radius.
    pub radius: f64,
    /// From the corner to either end of the elbow.
    pub tangent: f64,
    /// The corner along the neck's axis.
    pub s_corner: f64,
    /// The unit direction across the neck that it turns toward.
    pub toward: V3,
    pub short_radius: bool,
    /// The run, with the nozzle's flange or weld end: `s` runs from the corner.
    pub tip: NozzleGeom,
}

fn invalid(a: &Attachment, msg: impl std::fmt::Display) -> VesselError {
    VesselError::Invalid(format!("nozzle `{}`: {msg}", a.id))
}

/// The centreline radius of an elbow: its own, or an ASME B16.9 one's by the nominal size (1.5 D
/// long, never under the 38 mm of the smallest; 1.0 D short).
fn radius(a: &Attachment, e: &OutsideElbow) -> f64 {
    let AttachmentKind::Nozzle { nps, neck_type, neck_od_mm, bore_mm, neck_thk_mm, .. } = &a.kind else { return 0.0 };
    let inches = match (neck_type, neck_od_mm, bore_mm) {
        (NeckType::Rolled, Some(od), _) => od / 25.4,
        (NeckType::Rolled, None, Some(b)) => (b + 2.0 * neck_thk_mm.unwrap_or(0.0)) / 25.4,
        _ => nozzle::nominal_inches(nps),
    };
    e.radius_mm.unwrap_or(if e.short_radius { 25.4 * inches.max(1.0) } else { 25.4 * (1.5 * inches).max(1.5) })
}

/// From the corner of the elbow `a` asks for to either end of it (0 without one).
pub(crate) fn start_tangent(a: &Attachment) -> f64 {
    match &a.kind {
        AttachmentKind::Nozzle { outside_elbow: Some(e), .. } => radius(a, e) * (e.angle_deg.to_radians() / 2.0).det_tan(),
        _ => 0.0,
    }
}

/// The run a new elbow gets: as long as the elbow, and 150 mm of pipe.
pub fn start_run(a: &Attachment) -> f64 {
    ((start_tangent(a) + 150.0) / 25.0).ceil() * 25.0
}

/// The unit direction across `dir` the elbow turns toward.
fn toward(doc: &VesselDoc, a: &Attachment, e: &OutsideElbow, dir: V3) -> Result<V3> {
    let ax = vessel_axis(doc.global.orientation);
    let raw = match e.turn {
        BendTurn::Down => [0.0, 0.0, -1.0],
        BendTurn::Up => [0.0, 0.0, 1.0],
        BendTurn::Clockwise => cross(dir, ax),
        BendTurn::Counterclockwise => cross(ax, dir),
        BendTurn::TowardStart => mul(ax, -1.0),
        BendTurn::TowardEnd => ax,
        BendTurn::Azimuth => azimuth(&doc.global, e.azimuth_deg),
    };
    let v = sub(raw, mul(dir, dot(raw, dir)));
    unit(v)
        .filter(|_| norm(v) > 1e-3)
        .ok_or_else(|| invalid(a, "the elbow's turn runs along the nozzle; pick another direction (an azimuth, for a nozzle on the vessel's axis)"))
}

/// `a` with an elbow: the neck up to it, and the run past it as its `bend`.
pub(crate) fn resolve(doc: &VesselDoc, r: &Resolved, a: &Attachment, e: &OutsideElbow, tables: &TableSet) -> Result<NozzleGeom> {
    let radius = radius(a, e);
    let tangent = radius * (e.angle_deg.to_radians() / 2.0).det_tan();
    let mut stub = a.clone();
    let AttachmentKind::Nozzle { flange, gasket, bolting, blind_cover, weld_prep, outside_elbow, projection, .. } = &mut stub.kind else {
        return Err(invalid(a, "not a nozzle"));
    };
    (*flange, *gasket, *bolting, *blind_cover, *weld_prep, *outside_elbow) = (None, None, None, false, None, None);
    projection.mm -= tangent;
    let mut g = nozzle::resolve_at(doc, r, &stub, tables, None).map_err(|err| {
        // With room enough it stands: then it is the elbow that has none.
        let mut far = stub.clone();
        if let AttachmentKind::Nozzle { projection, .. } = &mut far.kind {
            *projection = Projection { from: ProjectionFrom::Od, mm: 1.0e5 };
        }
        match nozzle::resolve_at(doc, r, &far, tables, None) {
            Ok(g) => {
                let least = g.hub.map_or(g.pads_thickness(), |h| h.1 - g.frame.s_outer) + tangent + 1.0;
                invalid(a, format!("no room for the elbow; from the shell to the elbow's centre it needs at least {:.0} mm", least.ceil()))
            }
            Err(_) => err,
        }
    })?;
    if !(radius > g.pipe_od / 2.0 + 1.0) {
        return Err(invalid(a, format!("an elbow of radius {radius:.0} mm is too tight for a pipe of OD {}", g.pipe_od)));
    }
    let dir = g.frame.dir;
    let v = toward(doc, a, e, dir)?;
    let (s, c) = e.angle_deg.to_radians().det_sin_cos();
    let out = unit(add(mul(dir, c), mul(v, s))).ok_or_else(|| invalid(a, "the elbow has no direction"))?;
    let s_corner = g.s_face + tangent;
    let mut run = a.clone();
    if let AttachmentKind::Nozzle { neck_type, hub, pad, extra_pads, outside_elbow, inside_projection_mm, attach, internal, vortex_breaker, .. } =
        &mut run.kind
    {
        if *neck_type == NeckType::Hub {
            *neck_type = NeckType::Pipe;
        }
        (*hub, *pad, *outside_elbow, *inside_projection_mm, *attach) = (None, None, None, 0.0, NozzleAttach::SetOn);
        (*internal, *vortex_breaker) = (None, None);
        extra_pads.clear();
    }
    let frame = NozzleFrame { origin: g.frame.at(s_corner), dir: out, s_inner: tangent, s_outer: tangent, s_cavity: tangent };
    let mut tip = nozzle::resolve_at(doc, r, &run, tables, Some((frame, e.run_mm)))?;
    for w in std::mem::take(&mut tip.warnings) {
        if !g.warnings.contains(&w) {
            g.warnings.push(w);
        }
    }
    g.unverified_table |= tip.unverified_table;
    if touches(doc, r, &tip) {
        g.warnings
            .push(format!("nozzle `{}`: the run or its flange touches the vessel; make the projection longer or turn the elbow another way", a.id));
    }
    g.bend = Some(Box::new(Bend { angle_deg: e.angle_deg, radius, tangent, s_corner, toward: v, short_radius: e.short_radius, tip }));
    if let Some(c) = crossing(doc, r, &g)
        && !doc.attachments.iter().any(|x| matches!(&x.kind, AttachmentKind::SkirtOpening { nozzle: Some(n), .. } if *n == a.id))
    {
        g.warnings.push(format!("nozzle `{}`: its run crosses the skirt `{}` {:.0} mm up; give it an opening", a.id, c.skirt, c.z - c.base));
    }
    Ok(g)
}

/// Whether the run or its flange reaches into the shell.
pub(crate) fn touches(doc: &VesselDoc, r: &Resolved, tip: &NozzleGeom) -> bool {
    let ax = vessel_axis(doc.global.orientation);
    let mut discs = vec![(tip.frame.s_outer, tip.pipe_od), (0.5 * (tip.frame.s_outer + tip.s_face), tip.pipe_od), (tip.s_face, tip.pipe_od)];
    if let Some(f) = tip.flange {
        let (face, back) = f.ring(tip.s_face);
        discs.extend([(face, f.od), (back, f.od)]);
    }
    discs.into_iter().any(|(s, d)| {
        (0..16).any(|k| {
            let p = add(tip.frame.at(s), tip.rim(d / 2.0, 2.0 * PI * f64::from(k) / 16.0));
            let z = dot(p, ax);
            r.stations
                .iter()
                .filter(|st| (st.z_from..=st.z_to).contains(&z))
                .any(|st| nozzle::surface_at(st, ax, p, st.thickness).is_some_and(|v| v < 0.0))
        })
    })
}

/// Where a run crosses the skirt.
#[derive(Clone, Debug, PartialEq)]
pub struct Crossing {
    pub nozzle: String,
    pub skirt: String,
    /// The skirt's base.
    pub base: f64,
    /// Its centre's height there, and its direction.
    pub z: f64,
    pub dir: V3,
    /// How far the run passes the skirt's axis, along `axis × dir`.
    pub offset: f64,
    /// The largest thing that has to pass: the pipe.
    pub od: f64,
}

/// Where `g`'s run leaves the skirt, if it does.
pub fn crossing(doc: &VesselDoc, r: &Resolved, g: &NozzleGeom) -> Option<Crossing> {
    let b = g.bend.as_ref()?;
    let st = r.stations.iter().find(|s| s.kind == "skirt")?;
    let ax = vessel_axis(doc.global.orientation);
    // Distance outside the skirt's mid wall.
    let out = |s: f64| -> Option<(f64, f64)> {
        let p = b.tip.frame.at(s);
        let z = dot(p, ax);
        Some((norm(sub(p, mul(ax, z))) - st.radius_at(z)? - st.thickness / 2.0, z))
    };
    let (mut lo, mut hi) = (b.tip.frame.s_outer, b.tip.s_face);
    if !(out(lo)?.0 < 0.0 && out(hi)?.0 > 0.0) {
        return None;
    }
    for _ in 0..50 {
        let m = 0.5 * (lo + hi);
        if out(m)?.0 < 0.0 { lo = m } else { hi = m }
    }
    let p = b.tip.frame.at(hi);
    let dir = b.tip.frame.dir;
    Some(Crossing {
        nozzle: g.id.clone(),
        skirt: st.id.clone(),
        base: st.z_from,
        z: dot(p, ax),
        dir,
        offset: dot(p, cross(ax, dir)),
        od: b.tip.pipe_od,
    })
}

/// The elbow's body.
fn elbow(g: &NozzleGeom, b: &Bend) -> Part {
    let name = nozzle::body_name(&g.id, "elbow outside");
    let (od, id) = (g.pipe_od, g.neck_id());
    let start = g.frame.at(b.s_corner - b.tangent);
    let (centre, axis) = crate::detail::elbow_axis(start, g.frame.dir, b.toward, b.radius);
    let call = |id: &str, params| CommandCall { id: id.into(), params };
    let kind = if b.short_radius { "short radius" } else { "radius" };
    let calls = vec![
        call(
            "sketch.create",
            json!({"name": format!("{name} section"), "plane": {"origin": start, "x_dir": b.toward, "y_dir": cross(g.frame.dir, b.toward)}}),
        ),
        call("sketch.circle.center", json!({"center": [0.0, 0.0], "radius": od / 2.0})),
        call("sketch.circle.center", json!({"center": [0.0, 0.0], "radius": id / 2.0})),
        call("sketch.finish", json!({})),
        call(
            "solid.revolve",
            json!({"sketch": format!("{REF}0.sketch"), "axis": {"origin": centre, "dir": axis}, "angle": format!("{} deg", b.angle_deg),
                "operation": "new", "name": name, "body_name": name}),
        ),
    ];
    Part {
        what: format!("{}° elbow OD {od} x {:.2}, {kind} {:.0}", b.angle_deg, (od - id) / 2.0, b.radius),
        name,
        calls,
        volume: b.angle_deg.to_radians() * b.radius * PI / 4.0 * (od * od - id * id),
        fallback: None,
        copies: 1,
        stock: crate::bom::Stock::Other,
        copy_of: None,
    }
}

/// The name of the run's body.
pub fn run_name(id: &str) -> String {
    nozzle::body_name(id, "run")
}

/// The bodies past the neck: the elbow and, where the flange is not welded straight to it, the run.
pub fn parts(gl: &crate::model::Global, g: &NozzleGeom) -> Vec<Part> {
    let Some(b) = &g.bend else { return Vec::new() };
    let mut out = vec![elbow(g, b)];
    let from = b.tip.frame.s_outer;
    let len = b.tip.s_neck_end - from;
    if len > 0.5 {
        let (od, id) = (b.tip.pipe_od, b.tip.neck_id());
        let mut p = crate::detail::pipe(
            &run_name(&g.id),
            &format!("run OD {od} x {:.2}, {len:.0} long", (od - id) / 2.0),
            b.tip.frame.at(from),
            b.tip.frame.dir,
            od,
            id,
            len,
        );
        p.calls = nozzle::run_calls(gl, &b.tip, &p.name);
        p.volume = b.tip.neck_volume(from) + b.tip.lap.map_or(0.0, |(d, t)| (b.tip.area(d / 2.0) - b.tip.area(id / 2.0)) * t);
        out.push(p);
    }
    out
}

/// The host's own station for a nozzle on a run (a cylinder about the run), if it has one.
pub fn on_run(host: &Station) -> bool {
    host.neck.is_some_and(|n| n.run)
}

/// The elbow's turn a nozzle starts with: away along the vessel for one on its axis, down for the
/// others.
pub fn default_turn(o: Orientation, dir: V3) -> BendTurn {
    match (dir[2].abs() > 0.99, o) {
        (false, _) => BendTurn::Down,
        (true, Orientation::Vertical) => BendTurn::Azimuth,
        (true, Orientation::Horizontal) => BendTurn::TowardEnd,
    }
}
