// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Weld beads on the 3D vessel, for display only (ADR-0009).
//!
//! Every bead is worked out from the vessel's own geometry, without the kernel: the curve where a
//! neck or a pad meets its host is found on the exact surfaces ([`nozzle::surface`]), a girth or
//! longitudinal seam is a circle or a line on the shells' outside. The result is triangles
//! ([`triya_shapes::bead`]) that the engine's extension slot draws after the bodies. They are not in
//! the timeline, the Browser, weights, the BOM or STEP, and nothing of them is saved but the switch
//! `global.show_welds`.
//!
//! **Sizes are for the picture only** ([`leg`], [`cap`]): a share of the thinner wall that reads
//! well on screen. They are not weld sizes, appear nowhere as numbers and follow no code.
//!
//! What gets a bead:
//! - a nozzle joined into its host: round the neck where it meets the host, or the top of its pad,
//!   and round the outside of each pad;
//! - a girth seam: between two shell elements (a bolted joint has none), between a skirt and its
//!   head, and between the plate rings of an element with a plate layout;
//! - the longitudinal seams of an element with a plate layout.
//!
//! A bead is drawn only where the design holds what the document describes: its parts'
//! fingerprints ([`crate::regen`]) must be those of the last regeneration. After an edit the beads of
//! the changed parts are gone until the vessel is regenerated.

use std::sync::{Arc, Mutex};

use cad_geom::det::DetMath as _;
use serde_json::Value;
use solidcraft_engine::Session;
use solidcraft_engine::cmd::triya_extra::beads::{Bead, PREFIX};
use solidcraft_engine::doc::blob::Blob;
use triya_shapes::bead::{Section, sweep};

use crate::eval::{Drilling, Resolved, Station};
use crate::model::{AttachmentKind, Global, VesselDoc};
use crate::nozzle::{self, NozzleGeom, V3, add, azimuth, cross, dot, mul, norm, perpendiculars, sub, unit, vessel_axis};
use crate::{eval, presets, regen, shapes, storage};

/// How far a bead's face rises, as a share of its width.
const BULGE: f64 = 0.1;
/// How far a bead's root and toes sit inside the metal, as a share of its leg: the parts are drawn
/// with flat facets, and a toe exactly on the surface would show gaps.
const SINK: f64 = 0.04;
/// The same for a cap's toes, as a share of its width: its face leaves the shell at a shallow angle,
/// so a deeper toe would come out along a wavy line on the shell's facets.
const CAP_TOE: f64 = 0.01;

/// The leg a fillet between walls of `t1` and `t2` is drawn with (mm).
fn leg(t1: f64, t2: f64) -> f64 {
    t1.min(t2).clamp(3.0, 20.0)
}

/// The width a butt weld's cap is drawn with on a wall `t` thick (mm).
fn cap(t: f64) -> f64 {
    (1.2 * t + 4.0).clamp(8.0, 40.0)
}

/// Sections round a circle of radius `r` (mm).
fn steps(r: f64) -> usize {
    ((r.max(0.0).sqrt() * 7.0) as usize).clamp(48, 240)
}

/// One joint's bead.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    /// What it joins (`N1 neck`, `N1 pad`, `S1 / H1`, `S1 long 2`).
    pub name: String,
    /// The parts it joins, by id: an element, or a nozzle on its host.
    pub parts: Vec<String>,
    pub sections: Vec<Section>,
    /// A ring, else a run with two ends.
    pub closed: bool,
}

/// Unit gradient of the host surface `off` at `p`.
fn normal(st: &Station, ax: V3, p: V3, off: f64) -> Option<V3> {
    const H: f64 = 1e-3;
    let f = |d: V3| Some((nozzle::surface_at(st, ax, add(p, d), off)? - nozzle::surface_at(st, ax, sub(p, d), off)?) / (2.0 * H));
    unit([f([H, 0.0, 0.0])?, f([0.0, H, 0.0])?, f([0.0, 0.0, H])?])
}

/// `p` moved onto the host surface `off` along its normal.
fn onto(st: &Station, ax: V3, mut p: V3, off: f64) -> Option<V3> {
    for _ in 0..8 {
        let d = nozzle::surface_at(st, ax, p, off)?;
        if d.abs() < 1e-6 {
            break;
        }
        p = sub(p, mul(normal(st, ax, p, off)?, d));
    }
    Some(p)
}

/// The fillet round a rod of radius `r(s)` along the nozzle's axis where it meets the host surface
/// `off`: legs `up` along the rod and `out` along the surface.
fn round_rod(st: &Station, ax: V3, g: &NozzleGeom, r: &dyn Fn(f64) -> f64, off: f64, up: f64, out: f64) -> Option<Vec<Section>> {
    let f = &g.frame;
    let reach = g.s_face.max(f.s_outer) + 2.0 * r(f.s_outer) + 1000.0;
    let n = steps(r(f.s_outer));
    (0..n)
        .map(|i| {
            let th = std::f64::consts::TAU * i as f64 / n as f64;
            let e = unit(g.rim(g.neck_od / 2.0, th))?;
            // (an ellipse's radius goes by the side it is seen from)
            let r = |s: f64| g.reach(r(s), e);
            // Where the rod's line at this angle leaves the surface (a tapered neck's radius follows
            // `s`, so found again at the radius it has there).
            let mut s = f.s_outer;
            for _ in 0..if g.neck_top_od.is_some() || g.hub.is_some() { 6 } else { 1 } {
                s = nozzle::crossing(st, ax, add(f.origin, mul(e, r(s))), f.dir, f.s_cavity, reach, off)?;
            }
            let p = add(f.at(s), mul(e, r(s)));
            let e = g.outward(r(s), e);
            let ns = normal(st, ax, p, off)?;
            // Along the joint; both surfaces touching there, round the rod.
            let along = unit(cross(e, ns)).unwrap_or(cross(f.dir, e));
            let away = |v: V3, from: V3| if dot(v, from) < 0.0 { mul(v, -1.0) } else { v };
            let u = away(cross(e, along), ns);
            let w = away(cross(ns, along), e);
            // The toe on the rod, back on its round.
            let q = sub(add(p, mul(u, up)), f.origin);
            let sq = dot(q, f.dir);
            let side = unit(sub(q, mul(f.dir, sq)))?;
            let a = add(f.at(sq), mul(side, r(sq) - SINK * up));
            let b = sub(onto(st, ax, add(p, mul(w, out)), off)?, mul(ns, SINK * out));
            let bulge = add(e, ns);
            Some(Section {
                a,
                b,
                root: sub(p, mul(bulge, SINK * up.min(out) * 2.0)),
                out: if norm(bulge) > 0.2 { bulge } else { sub(add(a, b), mul(p, 2.0)) },
            })
        })
        .collect()
}

/// The beads of nozzle `g` (as its build adjusted it) on its host.
pub fn of_nozzle(gl: &Global, host: &Station, g: &NozzleGeom) -> Vec<Joint> {
    let ax = nozzle::host_axis(gl, host);
    let mut out = Vec::new();
    let mut put = |name: String, sections: Option<Vec<Section>>| {
        if let Some(sections) = sections {
            out.push(Joint { name, parts: vec![g.id.clone(), host.id.clone()], sections, closed: true });
        }
    };
    let pads = g.pads(host.thickness);
    for (k, (od, under, top)) in pads.iter().enumerate() {
        // A pad under a wider one has no edge to weld.
        if pads.get(k + 1).is_some_and(|next| next.0 >= *od) {
            continue;
        }
        let l = leg(top - under, host.thickness).min(top - under);
        let name = if k == 0 { format!("{} pad", g.id) } else { format!("{} pad {}", g.id, k + 1) };
        put(name, round_rod(host, ax, g, &|_| od / 2.0, *under, l, l));
    }
    let off = pads.last().map_or(host.thickness, |p| p.2);
    let mut l = leg(g.neck_wall, host.thickness);
    if let Some(last) = pads.last() {
        // It stays on the pad.
        l = l.min(0.8 * (last.0 - g.neck_od) / 2.0);
    }
    if l > 0.5 {
        put(format!("{} neck", g.id), round_rod(host, ax, g, &|s| g.neck_r(s), off, l, l));
    }
    out
}

/// The outside radius of an element about its own axis at `z`, a hair past its ends included.
fn outside(st: &Station, z: f64) -> Option<f64> {
    match st.kind {
        "body_flange" => Some(st.r_from + st.thickness),
        "skirt" => {
            let k = ((z - st.z_from) / st.length()).clamp(0.0, 1.0);
            Some(st.r_from + (st.r_to - st.r_from) * k + crate::emit::skirt_wall_across(st))
        }
        _ => {
            let mut r = st.r_from.max(st.r_to) + st.thickness;
            for _ in 0..60 {
                let d = nozzle::surface(st, r, z, st.thickness)?;
                r -= d;
                if d.abs() < 1e-6 {
                    break;
                }
            }
            (r.is_finite() && r > 0.0).then_some(r)
        }
    }
}

/// Whether two neighbours in the stack are welded: not a bolted pair of flanges, a cover, or a
/// flange's ring side.
fn welded(a: &Station, b: &Station) -> bool {
    let end = |st: &Station, start: bool| match (st.kind, st.detail) {
        ("body_flange", eval::Detail::Flange(f)) => f.hub_at_start == start,
        ("cylinder" | "head" | "cone", _) => true,
        _ => false,
    };
    let bolted = |st: &Station| matches!(st.drilling, Some(Drilling { .. }));
    // (an exchanger's tubesheet stands in a gap of the stack)
    let touch = (a.z_to - b.z_from).abs() < 1e-3;
    touch && end(a, false) && end(b, true) && !bolted(a) && !bolted(b)
}

/// The runs of a joint that no nozzle covers: `sections` broken where a point lies inside a
/// nozzle's neck or pad. The whole ring when none does.
fn runs(sections: Vec<Section>, closed: bool, nozzles: &[NozzleGeom]) -> Vec<(Vec<Section>, bool)> {
    let covered = |s: &Section| {
        nozzles.iter().any(|g| {
            let q = sub(s.root, g.frame.origin);
            let along = dot(q, g.frame.dir);
            {
                let across = sub(q, mul(g.frame.dir, along));
                along > g.frame.s_cavity && norm(across) < unit(across).map_or(0.0, |v| g.reach(g.footprint_r(), v)) + 2.0
            }
        })
    };
    let free: Vec<bool> = sections.iter().map(|s| !covered(s)).collect();
    if free.iter().all(|f| *f) {
        return vec![(sections, closed)];
    }
    let n = sections.len();
    // A ring starts just after a covered point, so no run spans the end of the list.
    let first = if closed { free.iter().position(|f| !f).unwrap_or(0) } else { 0 };
    let (mut out, mut run) = (Vec::new(), Vec::new());
    for i in (0..n).map(|i| (first + i) % n) {
        match (free.get(i), sections.get(i)) {
            (Some(true), Some(s)) => run.push(*s),
            _ => out.push(std::mem::take(&mut run)),
        }
    }
    out.push(run);
    out.into_iter().filter(|r| r.len() >= 2).map(|r| (r, false)).collect()
}

/// A cap round the shell at `z`, centred on `c`, `w` wide, between the outside radii `r0` (at
/// `z − w/2`) and `r1` (at `z + w/2`).
fn girth(ax: V3, c: V3, z: f64, w: f64, r0: f64, r1: f64) -> Vec<Section> {
    let (e1, e2) = perpendiculars(ax);
    let n = steps(r0.max(r1));
    (0..n)
        .map(|i| {
            let th = std::f64::consts::TAU * i as f64 / n as f64;
            let e = add(mul(e1, th.det_cos()), mul(e2, th.det_sin()));
            let at = |z: f64, r: f64| add(add(c, mul(ax, z)), mul(e, r));
            let toe = CAP_TOE * w;
            Section { a: at(z - w / 2.0, r0 - toe), b: at(z + w / 2.0, r1 - toe), root: at(z, r0.min(r1) - 4.0 * SINK * w), out: e }
        })
        .collect()
}

/// The girth and longitudinal seams, broken where one of `nozzles` covers them.
pub fn of_shell(doc: &VesselDoc, r: &Resolved, nozzles: &[NozzleGeom]) -> Vec<Joint> {
    let ax = vessel_axis(doc.global.orientation);
    let mut out = Vec::new();
    let mut put = |name: String, parts: Vec<String>, sections: Vec<Section>, closed: bool| {
        for (k, (sections, closed)) in runs(sections, closed, nozzles).into_iter().enumerate() {
            let name = if k == 0 { name.clone() } else { format!("{name} ({})", k + 1) };
            out.push(Joint { name, parts: parts.clone(), sections, closed });
        }
    };
    // Between elements, and the skirt under its head.
    for w in r.stations.windows(2) {
        let [a, b] = w else { continue };
        let skirt = a.kind == "skirt" && b.kind == "head";
        if !(skirt || welded(a, b)) {
            continue;
        }
        let z = if skirt { a.z_to } else { b.z_from };
        let wide = cap(a.thickness.min(b.thickness));
        let (Some(r0), Some(r1)) = (outside(a, z - wide / 2.0), outside(b, z + wide / 2.0)) else { continue };
        if (r0 - r1).abs() > 3.0 * wide {
            continue;
        }
        put(format!("{} / {}", a.id, b.id), vec![a.id.clone(), b.id.clone()], girth(ax, b.axis_offset, z, wide, r0, r1), true);
    }
    // The plate rings' seams.
    let (rings, _, long, _) = shapes::plate_layout(doc, r);
    let offset = |st: &Station, z: f64| match st.eccentric {
        Some((side, shift)) => add(st.axis_offset, mul(side, shift * (z - st.z_from) / st.length())),
        None => st.axis_offset,
    };
    for ring in rings.iter().filter(|p| p.ring > 1) {
        let Some(st) = r.station(&ring.element) else { continue };
        let (z, wide) = (ring.z_from, cap(st.thickness));
        let (Some(r0), Some(r1)) = (outside(st, z - wide / 2.0), outside(st, z + wide / 2.0)) else { continue };
        put(format!("{} ring {}", ring.element, ring.ring), vec![ring.element.clone()], girth(ax, offset(st, z), z, wide, r0, r1), true);
    }
    for (k, seam) in long.iter().enumerate() {
        let Some(st) = r.station(&seam.element) else { continue };
        let u = azimuth(&doc.global, seam.azimuth_deg);
        let t = cross(ax, u);
        let wide = cap(st.thickness);
        let (z0, z1) = (dot(seam.a, ax), dot(seam.b, ax));
        let n = (((z1 - z0).abs() / 25.0).ceil() as usize).clamp(2, 400);
        let sections: Option<Vec<Section>> = (0..=n)
            .map(|i| {
                let z = z0 + (z1 - z0) * i as f64 / n as f64;
                let rad = outside(st, z)?;
                let c = add(offset(st, z), mul(ax, z));
                let half = wide / 2.0;
                // The toes on the round of the shell.
                let at = |x: f64| add(c, add(mul(u, (rad * rad - x * x).max(0.0).sqrt() - CAP_TOE * wide), mul(t, x)));
                Some(Section { a: at(-half), b: at(half), root: add(c, mul(u, rad - 4.0 * SINK * wide)), out: u })
            })
            .collect();
        if let Some(sections) = sections {
            put(format!("{} long {}", seam.element, k + 1), vec![seam.element.clone()], sections, false);
        }
    }
    out
}

/// The joints of the stored vessel that the design holds as built, with their beads.
fn joints(s: &Session) -> crate::Result<Vec<(Joint, Vec<String>)>> {
    let loaded = storage::load(s).map_err(|e| crate::VesselError::Invalid(e.to_string()))?;
    if !loaded.doc.global.show_welds || loaded.generated.parts.is_empty() {
        return Ok(Vec::new());
    }
    let mut doc = loaded.doc;
    let tables = presets::tables(s)?;
    presets::apply(&mut doc, &tables, presets::private_support_tables(s))?;
    let r = eval::resolve_with(&doc, &tables)?;
    let built = |id: &str, fp: u64| loaded.generated.parts.get(id).filter(|p| p.fp == fp);
    // The elements as built, each with its fingerprint.
    let mut shells = std::collections::BTreeMap::new();
    for st in &r.stations {
        let fp = regen::element(&doc, &r, st)?.fp;
        if built(&st.id, fp).is_some() {
            shells.insert(st.id.clone(), fp);
        }
    }
    let mut out = Vec::new();
    let mut joined = Vec::new();
    // A nozzle on a nozzle after that one, whose build its own hangs on.
    let mut nozzles: Vec<&crate::model::Attachment> = doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. })).collect();
    nozzles.sort_by_key(|a| doc.parent_nozzle(a).is_some());
    let mut hosts = shells.clone();
    let mut apart = std::collections::BTreeSet::new();
    for a in nozzles {
        let (Ok(g), Some(host)) = (nozzle::resolve(&doc, &r, a, &tables), r.station(&a.host)) else { continue };
        let Some(host_fp) = hosts.get(&g.host) else { continue };
        let fp = regen::nozzle(&g, true, *host_fp);
        let how = built(&g.id, fp).and_then(|p| p.report.get("built")).and_then(Value::as_str);
        hosts.insert(g.id.clone(), fp);
        if how != Some("joined") {
            apart.insert(nozzle::body_name(&g.id, "neck (separate)"));
            continue;
        }
        let into = nozzle::body_of_host(&doc, &r, &g.host, &|name| apart.contains(name));
        out.extend(of_nozzle(&doc.global, host, &g).into_iter().map(|j| (j, vec![into.clone()])));
        if host.neck.is_none() {
            joined.push(g);
        }
    }
    let seams = of_shell(&doc, &r, &joined).into_iter().filter(|j| j.parts.iter().all(|p| shells.contains_key(p)));
    out.extend(seams.map(|j| {
        let hosts = j.parts.iter().map(|p| format!("Vessel {p}")).collect();
        (j, hosts)
    }));
    Ok(out)
}

/// What the beads are worked out from: the model and what was built (the plugin files, or the
/// metadata of a design that keeps them there) and the design's own tables.
#[derive(Clone, PartialEq)]
struct Inputs {
    model: Option<Blob>,
    regen: Option<Blob>,
    metadata: Vec<Option<Value>>,
}

impl Inputs {
    fn of(s: &Session) -> Inputs {
        let file = |k: &str| s.doc.plugin_data.get(k).cloned();
        let model = file(storage::MODEL_KEY);
        let mut metadata = vec![s.doc.metadata.get(presets::TABLES_KEY).cloned(), s.doc.metadata.get(storage::METADATA_KEY).cloned()];
        if model.is_none() {
            metadata.extend((1..=storage::MAX_CHUNKS).map(|n| s.doc.metadata.get(&storage::chunk_key(n)).cloned()));
        }
        Inputs { model, regen: file(storage::REGEN_KEY), metadata }
    }

    /// The same, told by the shared bytes' address first: this is asked several times a frame.
    fn same(&self, other: &Inputs) -> bool {
        let blob = |a: &Option<Blob>, b: &Option<Blob>| match (a, b) {
            (Some(a), Some(b)) => std::ptr::eq(a.as_bytes(), b.as_bytes()) || a == b,
            (None, None) => true,
            _ => false,
        };
        blob(&self.model, &other.model) && blob(&self.regen, &other.regen) && self.metadata == other.metadata
    }
}

/// The last few designs' beads, newest last.
static KEPT: Mutex<Vec<(Inputs, Arc<Vec<Bead>>)>> = Mutex::new(Vec::new());
const DESIGNS: usize = 4;

/// The beads of the design's vessel: the source `triya_extra::beads` draws from. Worked out once for
/// a model and what was built from it.
pub fn beads(s: &Session) -> Arc<Vec<Bead>> {
    if !storage::has_vessel(s) {
        return Arc::default();
    }
    let now = Inputs::of(s);
    let kept = || KEPT.lock().ok()?.iter().find(|(i, _)| i.same(&now)).map(|(_, b)| b.clone());
    if let Some(b) = kept() {
        return b;
    }
    let made: Vec<Bead> = joints(s)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(j, hosts)| {
            let m = sweep(&j.sections, j.closed, BULGE)?;
            let sides = m.sides();
            Some(Bead { name: format!("{PREFIX}{}", j.name), hosts, positions: m.positions, triangles: m.triangles, sides, normals: m.normals })
        })
        .collect();
    let made = Arc::new(made);
    if let Ok(mut kept) = KEPT.lock() {
        if kept.len() >= DESIGNS {
            kept.remove(0);
        }
        kept.push((now, made.clone()));
    }
    made
}

/// Draw them: registers [`beads`] with the engine's slot (the apps do it at startup).
pub fn register() {
    solidcraft_engine::cmd::triya_extra::beads::register(beads);
}
