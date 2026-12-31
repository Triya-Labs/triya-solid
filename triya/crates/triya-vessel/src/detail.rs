// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Details around nozzles and body flanges (Plan-2 D1.3–D1.5): gaskets, studs and nuts, manway
//! covers with their davit or hinge, internal pipes (straight, an elbow, a perforated sparger,
//! a cap) and vortex breakers. Each is resolved into [`Part`]s exactly as a support is: one body
//! per part, built from upstream commands, its volume computed without the kernel, never joined
//! to the shell (welds and loose parts are what the BOM counts). A nozzle's details form one
//! [`SupportGeom`] with the id `<nozzle>#detail`; a body flange's `<element>#detail`.
//!
//! # Gaskets
//! A gasket lies on the flange face (`s_face` … `s_face + thickness`):
//! - spiral wound: the ASME B16.20 row of the flange's size and class (inner ring, winding,
//!   centering ring) as one stepped ring; without a row, a flat ring of the winding's thickness;
//! - flat: from the bore to the raised face (to just inside the bolts without one), 3.2 mm;
//! - ring joint: the octagonal ring of the ring-groove row, drawn as its hexagonal envelope
//!   (sides at the groove's 23°, widest at the face), half in this flange's groove.
//!
//! A body flange's gasket fills its `gasket_gap_mm` at the face, from the shell's bore to just
//! inside the bolts (spiral wound: the B16.20 row of a B16.5 `flange_ref`).
//!
//! # Bolting
//! Studs (the row's bolt size) through every hole, two heavy hex nuts each (across flats
//! `1.5 d + 3.2`, height `d`, ASME B18.2.2 proportions), the stud standing `max(3, d / 4)` past
//! each nut. A nozzle joint is the flange, the gasket and a mating flange of the same ring (or
//! the manway's cover); a body flange's joint is the flange, its gap and the next element (a
//! mating body flange with its gap, or a bolted cover). The first stud and nut are built at the
//! first hole and patterned about the axis as body copies (`<name> 1` …).
//!
//! # Blind covers
//! `blind_cover` closes any flanged nozzle: the class's blind flange, drilled like the nozzle's,
//! with a gasket (a ring joint on an `rtj` face, else spiral wound) and studs unless the nozzle
//! gives its own.
//!
//! # Manways (D1.5)
//! A manway's cover is a blind disc of the flange's OD (the class's blind row thickness, else
//! the ring's) on the gasket, drilled like the flange. A davit is a post beside the flange
//! (parallel to "up": the vessel axis seen across the nozzle), an arm over the cover's centre
//! and a drop rod to the cover's edge; a hinge two lugs on the flange's side and a pin through
//! them. Handholes and inspection openings are the same parts; their kind is a label.
//!
//! # Internal pipes and vortex breakers
//! An internal pipe carries the neck's pipe on inside the vessel from the neck's inner end:
//! `length_mm` straight, then an elbow (long radius 1.5 D, short 1.0 D, of the nozzle size)
//! turning `down`, `up` (world Z) or along the circumferential tangent, then `leg_mm`; a row of
//! holes along the last straight run (pointing down, a sparger) and a cap plate. A vortex breaker
//! sits inside over the outlet: two crossing plates (`width` × `height`, the second in halves)
//! or a round plate on four bars, from the deepest point of the inside surface under it.

use cad_geom::det::DetMath as _;
use serde_json::json;
use std::f64::consts::PI;
use triya_stdlib::{FlangeKind, TableSet};

use crate::emit::{CommandCall, REF, Seg};
use crate::eval::{Detail, Resolved, Station};
use crate::model::{
    Attachment, AttachmentKind, ElbowTurn, Element, ElementKind, Facing, FlangeStandard, GasketKind, GasketSpec, InternalPipe, Manway, ManwayKind,
    NeckType, Rating, VesselDoc, VortexBreaker, VortexStyle,
};
use crate::nozzle::{NozzleGeom, V3, add, cross, dot, mul, perpendiculars, sub, unit, vessel_axis};
use crate::support::{Part, SupportGeom, area_moment, hole, plate, polygon, rect, rod};
use crate::{Result, VesselError};

/// The id of an attachment's or element's details.
pub fn detail_id(id: &str) -> String {
    format!("{id}#detail")
}

/// Most holes in one sparger (a hostile document cannot make thousands of cuts).
pub const MAX_PERFORATIONS: u32 = 200;

/// Heavy hex nut: across flats and height for stud diameter `d` (ASME B18.2.2 proportions).
pub fn nut_size(d: f64) -> (f64, f64) {
    (1.5 * d + 3.2, d)
}

/// How far a stud stands past its nut.
pub fn stud_protrusion(d: f64) -> f64 {
    (0.25 * d).max(3.0)
}

/// Default gasket thicknesses (mm): spiral-wound winding, flat sheet.
pub const SPIRAL_WOUND_THK: f64 = 4.5;
pub const FLAT_GASKET_THK: f64 = 3.2;

fn invalid(id: &str, msg: impl std::fmt::Display) -> VesselError {
    VesselError::Invalid(format!("`{id}`: {msg}"))
}

fn name(id: &str, part: &str) -> String {
    format!("Vessel {id} {part}")
}

/// A ring revolved about a nozzle's axis: `segs` in (radius from the axis, `s`) on the plane
/// through the axis and `x`.
fn axis_ring(body: &str, what: &str, g: &NozzleGeom, x: V3, segs: &[Seg]) -> Part {
    let mut calls = vec![CommandCall {
        id: "sketch.create".into(),
        params: json!({"name": format!("{body} sketch"), "plane": {"origin": g.frame.origin, "x_dir": x, "y_dir": g.frame.dir}}),
    }];
    calls.extend(segs.iter().map(crate::emit::draw));
    calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    calls.push(CommandCall {
        id: "solid.revolve".into(),
        params: json!({"sketch": format!("{REF}0.sketch"), "axis": "y", "angle": "360 deg", "operation": "new", "name": body, "body_name": body}),
    });
    let (_, m) = area_moment(segs);
    Part {
        name: body.into(),
        what: what.into(),
        calls,
        volume: 2.0 * PI * m,
        fallback: None,
        copies: 1,
        stock: crate::bom::Stock::Other,
        copy_of: None,
    }
}

/// A body copied `n` times about an axis (`{origin, dir}`), the original included.
pub fn pattern(part: &mut Part, origin: V3, dir: V3, n: u32) {
    if n > 1 {
        part.calls.push(CommandCall {
            id: "solid.pattern.circular".into(),
            params: json!({"bodies": [part.name], "axis": {"origin": origin, "dir": dir}, "count": n,
                "body_name_template": format!("{} {{i}}", part.name), "name": format!("{} pattern", part.name)}),
        });
        part.copies = n;
    }
}

/// A stud of diameter `d` from `from` along `dir` for `len`.
pub fn stud(body: &str, d: f64, from: V3, dir: V3, len: f64) -> Part {
    let mut p = rod(body, &format!("stud bolt {} x {len:.0}", crate::bom::bolt_size(d)), from, dir, d / 2.0, len);
    p.what = format!("stud bolt {} x {len:.0}", crate::bom::bolt_size(d));
    p.stock = crate::bom::Stock::Stud { dia: d, length: len };
    p
}

/// A heavy hex nut on a stud of diameter `d`: its hexagon (a corner on `x`) less the stud's
/// hole, sketched on the plane at `from` across `dir`, extruded its height along `dir`.
pub(crate) fn nut(body: &str, d: f64, from: V3, dir: V3) -> Part {
    let (af, h) = nut_size(d);
    let (e1, _) = perpendiculars(dir);
    let y = cross(dir, e1);
    let rc = af / 3f64.sqrt();
    let hex: Vec<[f64; 2]> = (0..6).map(|k| f64::from(k) * PI / 3.0).map(|a| [rc * a.det_cos(), rc * a.det_sin()]).collect();
    let mut segs = polygon(&hex);
    let r = d / 2.0;
    let pts: Vec<[f64; 2]> = (0..3).map(|k| f64::from(k) * 2.0 * PI / 3.0).map(|a| [r * a.det_cos(), r * a.det_sin()]).collect();
    for k in 0..3 {
        if let (Some(a), Some(b)) = (pts.get(k), pts.get((k + 1) % 3)) {
            segs.push(Seg::Arc { c: [0.0, 0.0], a: *a, b: *b });
        }
    }
    let mut p = plate(body, &format!("heavy hex nut {}", crate::bom::bolt_size(d)), from, e1, y, &segs, h, false);
    // The hexagon less the hole (the plate helper reads one loop).
    p.volume = (3f64.sqrt() / 2.0 * af * af - PI * r * r) * h;
    p.stock = crate::bom::Stock::Nut { dia: d };
    p
}

/// What a gasket is, resolved: its stepped section from the inside out as (inner radius, outer
/// radius, thickness) bands centred on the same mid-plane, and its BOM text.
#[derive(Clone, Debug, PartialEq)]
pub struct GasketGeom {
    pub bands: Vec<(f64, f64, f64)>,
    /// Thickness at the sealing element (what the joint stacks).
    pub thickness: f64,
    pub what: String,
    /// A ring-joint ring: (pitch diameter, width, height).
    pub ring: Option<(f64, f64, f64)>,
}

/// The gasket on a nozzle's flange.
fn nozzle_gasket(a: &Attachment, g: &NozzleGeom, spec: &GasketSpec, tables: &TableSet, warnings: &mut Vec<String>) -> Result<GasketGeom> {
    let AttachmentKind::Nozzle { nps, flange: Some(fl), .. } = &a.kind else { return Err(invalid(&a.id, "a gasket needs a flange")) };
    let f = g.flange.ok_or_else(|| invalid(&a.id, "a gasket needs a flange"))?;
    let bore = g.neck_id();
    let class = fl.class_key();
    let b16_5 = fl.standard == FlangeStandard::B16_5;
    let inside_bolts = f.bolt_circle - f.bolt_hole - 3.0;
    let flat_od = if f.rf_d > bore && !f.lap { f.rf_d } else { inside_bolts };
    let flat = |thk: f64, what: &str| -> GasketGeom {
        let (id, od) = (spec.id_mm.unwrap_or(bore), spec.od_mm.unwrap_or(flat_od));
        GasketGeom { bands: vec![(id / 2.0, od / 2.0, thk)], thickness: thk, what: format!("{what} gasket {id:.0}/{od:.0} x {thk}"), ring: None }
    };
    Ok(match spec.kind {
        GasketKind::Flat => flat(spec.thickness_mm.unwrap_or(FLAT_GASKET_THK), "flat"),
        GasketKind::SpiralWound => match tables.gasket(nps, &class).filter(|_| b16_5) {
            Some(row) => {
                if !row.verified.is_trusted() {
                    warnings.push(format!("nozzle `{}`: gasket row {} is {:?} in its table", a.id, row.size_key(), row.verified));
                }
                let wt = spec.thickness_mm.or(row.winding_thk).unwrap_or(SPIRAL_WOUND_THK);
                let rt = row.ring_thk.unwrap_or(0.7 * wt).min(wt);
                let (sid, sod) = (spec.id_mm.unwrap_or(row.sealing_id), spec.od_mm.unwrap_or(row.sealing_od));
                let mut bands = Vec::new();
                if let Some(ir) = row.inner_ring_id.filter(|d| *d < sid) {
                    bands.push((ir / 2.0, sid / 2.0, rt));
                }
                bands.push((sid / 2.0, sod / 2.0, wt));
                if row.centering_od > sod {
                    bands.push((sod / 2.0, row.centering_od / 2.0, rt));
                }
                GasketGeom { bands, thickness: wt, what: format!("spiral-wound gasket NPS {nps} Cl {class} (B16.20)"), ring: None }
            }
            None => {
                warnings.push(format!("nozzle `{}`: no B16.20 spiral-wound row for {} {}; drawn as a ring", a.id, fl.size(nps), fl.rating()));
                flat(spec.thickness_mm.unwrap_or(SPIRAL_WOUND_THK), "spiral-wound")
            }
        },
        GasketKind::RingJoint => {
            if fl.facing != Facing::Rtj {
                return Err(invalid(&a.id, "a ring-joint gasket needs an `rtj` facing"));
            }
            let row = tables
                .ring_groove(nps, &class)
                .filter(|_| !matches!(fl.standard, FlangeStandard::En1092_1 | FlangeStandard::Custom))
                .ok_or_else(|| invalid(&a.id, format!("no ring-groove row for {} {}", fl.size(nps), fl.rating())))?;
            let w = row.ring_width.unwrap_or(row.width - 0.8);
            let h = row.ring_height.unwrap_or(2.0 * row.depth);
            GasketGeom {
                bands: Vec::new(),
                thickness: h / 2.0,
                what: format!("octagonal ring {} ({}, B16.20)", row.ring, row.nps),
                ring: Some((row.pitch_d, w, h)),
            }
        }
    })
}

/// The gasket's section in (radius, `s`) about the nozzle axis, its sealing face at `s0`.
fn gasket_segs(gk: &GasketGeom, s0: f64) -> Vec<Seg> {
    polygon(&gasket_outline(gk, s0))
}

/// The corners of [`gasket_segs`].
pub(crate) fn gasket_outline(gk: &GasketGeom, s0: f64) -> Vec<[f64; 2]> {
    if let Some((p, w, h)) = gk.ring {
        // The hexagonal envelope: widest (w) at the face, its sides at 23° toward both flat ends.
        let c = (h / 2.0) * crate::nozzle::GROOVE_SIDE_DEG.to_radians().det_tan();
        let (r, top, bot) = (p / 2.0, s0 + h / 2.0, s0 - h / 2.0);
        let half = w / 2.0;
        let flat = (half - c).max(0.2 * half);
        return vec![[r - flat, bot], [r + flat, bot], [r + half, s0], [r + flat, top], [r - flat, top], [r - half, s0]];
    }
    // Stepped: each band centred on the winding's mid-plane.
    let mid = s0 + gk.thickness / 2.0;
    let mut lower: Vec<[f64; 2]> = Vec::new();
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for &(r0, r1, t) in &gk.bands {
        lower.push([r0, mid - t / 2.0]);
        lower.push([r1, mid - t / 2.0]);
        upper.push([r0, mid + t / 2.0]);
        upper.push([r1, mid + t / 2.0]);
    }
    upper.reverse();
    let mut pts = lower;
    pts.extend(upper);
    pts.dedup();
    pts
}

/// Bolting of a joint about an axis (`origin`, `dir`): `n` studs on the bolt circle (the first
/// `first_deg` from `x` toward `z`) from `back` (the near ring's back) to `far` (the far side of the joint).
#[allow(clippy::too_many_arguments)]
pub fn bolting(
    id: &str,
    origin: V3,
    dir: V3,
    x: V3,
    z: V3,
    circle: f64,
    n: u32,
    first_deg: f64,
    d: f64,
    back: f64,
    far: f64,
    nuts: bool,
    parts: &mut Vec<Part>,
) {
    let a = first_deg.to_radians();
    let at = |s: f64| add(add(origin, mul(dir, s)), add(mul(x, circle / 2.0 * a.det_cos()), mul(z, circle / 2.0 * a.det_sin())));
    let (_, h) = nut_size(d);
    let prot = stud_protrusion(d);
    let (s0, s1) = if nuts { (back - h - prot, far + h + prot) } else { (back - prot, far + prot) };
    let mut st = stud(&name(id, "stud"), d, at(s0), dir, s1 - s0);
    pattern(&mut st, origin, dir, n);
    parts.push(st);
    if nuts {
        for (label, s) in [("nut", back - h), ("nut far", far)] {
            let mut p = nut(&name(id, label), d, at(s), dir);
            pattern(&mut p, origin, dir, n);
            parts.push(p);
        }
    }
}

/// Studs from the `bottom` of tapped holes to `far`, a nut on the far side of each.
#[allow(clippy::too_many_arguments)]
fn tapped_bolting(
    id: &str,
    origin: V3,
    dir: V3,
    x: V3,
    z: V3,
    circle: f64,
    n: u32,
    first_deg: f64,
    d: f64,
    bottom: f64,
    far: f64,
    nuts: bool,
    parts: &mut Vec<Part>,
) {
    let a = first_deg.to_radians();
    let at = |s: f64| add(add(origin, mul(dir, s)), add(mul(x, circle / 2.0 * a.det_cos()), mul(z, circle / 2.0 * a.det_sin())));
    let end = far + stud_protrusion(d) + if nuts { nut_size(d).1 } else { 0.0 };
    let mut st = stud(&name(id, "stud"), d, at(bottom), dir, end - bottom);
    pattern(&mut st, origin, dir, n);
    parts.push(st);
    if nuts {
        let mut p = nut(&name(id, "nut far"), d, at(far), dir);
        pattern(&mut p, origin, dir, n);
        parts.push(p);
    }
}

/// The studs of a joint: their diameter, the near ring's back (the bottom of a tapped hole), the
/// far side of the joint, and whether they have nuts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Studs {
    pub d: f64,
    pub back: f64,
    pub far: f64,
    pub nuts: bool,
}

/// What is bolted to a nozzle's flange: the gasket and what it adds to the stack (a ring joint's
/// ring stands half its height proud of the groove), a cover's thickness, the studs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joint {
    pub gasket: Option<GasketGeom>,
    pub gap: f64,
    pub cover: Option<f64>,
    pub studs: Option<Studs>,
}

/// The manway whose cover closes the nozzle, if it has one.
fn covering<'a>(manway: Option<&'a Manway>, g: &NozzleGeom) -> Option<&'a Manway> {
    manway.filter(|m| m.cover && g.flange.is_some_and(|f| f.kind != FlangeKind::Blind))
}

/// What nozzle `a` carries on its flange.
pub fn joint(a: &Attachment, g: &NozzleGeom, tables: &TableSet, warnings: &mut Vec<String>) -> Result<Joint> {
    let id = a.id.as_str();
    let AttachmentKind::Nozzle { nps, flange, manway, gasket, bolting, blind_cover, .. } = &a.kind else { return Ok(Joint::default()) };
    let (Some(fl), Some(f)) = (flange, g.flange) else {
        if *blind_cover {
            warnings.push(format!("nozzle `{id}`: a blind cover needs a flange"));
        }
        return Ok(Joint::default());
    };
    // The cover: a manway's, or the blind bolted to any nozzle. It always sits on a gasket.
    let open = f.kind != FlangeKind::Blind;
    let covered = covering(manway.as_ref(), g).is_some() || (*blind_cover && open);
    if *blind_cover && !open {
        warnings.push(format!("nozzle `{id}`: its flange is a blind already; no second cover"));
    }
    let ring = || fl.facing == Facing::Rtj && fl.standard != FlangeStandard::En1092_1 && tables.ring_groove(nps, &fl.class.to_string()).is_some();
    let spec = gasket.or_else(|| {
        let kind = if ring() { GasketKind::RingJoint } else { GasketKind::SpiralWound };
        covered.then(|| GasketSpec { kind, ..GasketSpec::default() })
    });
    let gasket = spec.map(|sp| nozzle_gasket(a, g, &sp, tables, warnings)).transpose()?;
    let gap = gasket.as_ref().map_or(0.0, |k| k.thickness);
    // (a cover is the blind of the flange's own size)
    let cover = covered.then(|| {
        let blind = tables.flange_in(crate::nozzle::standard_name(fl.standard), nps, &fl.class_key(), FlangeKind::Blind);
        blind.map_or(f.mating_thk, |b| b.thickness)
    });
    let studs = match bolting.or_else(|| (*blind_cover && open).then(crate::model::Bolting::default)) {
        Some(b) => {
            let d = b.stud_dia_mm.unwrap_or(f.bolt_d);
            if !(d < f.mating_hole) || (f.tapped.is_some() && d > f.bolt_hole) {
                return Err(invalid(id, format!("studs of {d} mm do not go in the {} mm holes", f.bolt_hole)));
            }
            let (face, back) = f.ring(g.s_face);
            let far = g.s_face + gap + cover.unwrap_or(f.mating_thk + f.rf_h);
            Some(Studs { d, back: f.tapped.map_or(back, |deep| face - deep), far, nuts: b.nuts })
        }
        None => None,
    };
    Ok(Joint { gasket, gap, cover, studs })
}

/// A nozzle's details.
fn nozzle_details(doc: &VesselDoc, r: &Resolved, a: &Attachment, g: &NozzleGeom, tables: &TableSet) -> Result<Option<SupportGeom>> {
    let AttachmentKind::Nozzle { manway, internal, vortex_breaker, neck_type, fitting, gasket, .. } = &a.kind else { return Ok(None) };
    let host = r.station(&g.host).ok_or_else(|| invalid(&a.id, "no host"))?;
    let mut out = SupportGeom {
        id: detail_id(&a.id),
        kind: "nozzle_detail",
        host: g.host.clone(),
        parts: Vec::new(),
        params: Vec::new(),
        warnings: Vec::new(),
        unverified_table: false,
    };
    let id = a.id.as_str();
    if g.oval.is_some() {
        if let Some(m) = manway.filter(|m| m.cover) {
            crate::oval::cover(&doc.global, host, id, g, &m, gasket.and_then(|k| k.thickness_mm), &mut out);
        }
        return Ok((!out.parts.is_empty() || !out.warnings.is_empty()).then_some(out));
    }
    // What is inside goes by the neck, the joint by the end the flange is on.
    let neck = g;
    let g = neck.tip();
    let x = flange_x(doc, g);
    let of_manway = covering(manway.as_ref(), g);
    let Joint { gasket: gk, gap, cover: far_thk, studs } = joint(a, g, tables, &mut out.warnings)?;
    if let Some(k) = &gk {
        out.parts.push(axis_ring(&name(id, "gasket"), &k.what, g, x, &gasket_segs(k, g.s_face)));
    }
    // The cover (a blind on the gasket).
    if let (Some(thk), Some(f)) = (far_thk, g.flange) {
        let s0 = g.s_face + gap;
        let body = name(id, "cover");
        let mut p =
            rod(&body, &format!("{} cover OD {} x {thk}", of_manway.map_or("blind", kind_word), f.od), g.frame.at(s0), g.frame.dir, f.od / 2.0, thk);
        let z = cross(g.frame.dir, x);
        let n = f.bolt_count.max(1);
        let ang = f.first_hole_deg.to_radians();
        let first = add(g.frame.at(s0), add(mul(x, f.bolt_circle / 2.0 * ang.det_cos()), mul(z, f.bolt_circle / 2.0 * ang.det_sin())));
        hole(&mut p, "bolt hole", first, g.frame.dir, thk, f.mating_hole);
        if n > 1 {
            p.calls.push(CommandCall {
                id: "solid.pattern.circular".into(),
                params: json!({"features": [format!("{body} bolt hole")], "axis": {"origin": g.frame.origin, "dir": g.frame.dir}, "count": n,
                    "name": format!("{body} bolt holes")}),
            });
            p.volume -= f64::from(n - 1) * PI * f.mating_hole * f.mating_hole / 4.0 * thk;
        }
        out.parts.push(p);
        if let Some(m) = of_manway {
            manway_gear(id, g, up_across(doc, g), m, s0, thk, &mut out.parts);
        }
    }
    if of_manway.is_none()
        && let Some(m) = manway
        && (m.davit || m.hinge)
    {
        out.warnings.push(format!("nozzle `{id}`: a davit or hinge carries a cover: give the manway `cover: true` and a flange"));
    }
    // Studs and nuts through the flange, the gasket and the cover (or a mating flange).
    if let (Some(Studs { d, back, far, nuts }), Some(f)) = (studs, g.flange) {
        let (circle, n) = (f.bolt_circle, f.bolt_count.max(1));
        let across = cross(g.frame.dir, x);
        match f.tapped {
            // Screwed into the tapped holes, a nut on the far side only.
            Some(_) => tapped_bolting(id, g.frame.origin, g.frame.dir, x, across, circle, n, f.first_hole_deg, d, back, far, nuts, &mut out.parts),
            None => bolting(id, g.frame.origin, g.frame.dir, x, across, circle, n, f.first_hole_deg, d, back, far, nuts, &mut out.parts),
        }
    }
    if let Some(ip) = internal {
        if fitting.is_some() || !matches!(neck_type, NeckType::Pipe | NeckType::Rolled | NeckType::Hub) {
            out.warnings.push(format!("nozzle `{id}`: an internal pipe continues a pipe neck; not built on a forged neck or fitting"));
        } else {
            internal_pipe(doc, host, id, neck, ip, &mut out)?;
        }
    }
    if let Some(v) = vortex_breaker {
        vortex(doc, host, id, neck, v, &mut out)?;
    }
    if out.parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(out))
}

fn kind_word(m: &Manway) -> &'static str {
    match m.kind {
        ManwayKind::Manway => "manway",
        ManwayKind::Handhole => "handhole",
        ManwayKind::Inspection => "inspection opening",
    }
}

/// The flange's sketch x (as `nozzle::flange_calls` draws it): along the vessel axis seen across
/// the nozzle, so the first bolt hole is where the flange's is.
fn flange_x(doc: &VesselDoc, g: &NozzleGeom) -> V3 {
    crate::nozzle::flange_x(&doc.global, g)
}

/// "Up" across a nozzle: world +Z seen across its axis, else the flange's x.
fn up_across(doc: &VesselDoc, g: &NozzleGeom) -> V3 {
    let d = g.frame.dir;
    unit(sub([0.0, 0.0, 1.0], mul(d, d[2]))).unwrap_or_else(|| flange_x(doc, g))
}

/// A davit (post, arm, drop rod) or a hinge (two lugs, a pin) for a cover from `s0`, `thk` thick.
/// `w`: up across the nozzle.
fn manway_gear(id: &str, g: &NozzleGeom, w: V3, m: &Manway, s0: f64, thk: f64, parts: &mut Vec<Part>) {
    let Some(f) = g.flange else { return };
    let t = cross(g.frame.dir, w);
    let centre = g.frame.at(s0 + thk / 2.0);
    let ro = f.od / 2.0;
    if m.davit {
        let dd = (0.05 * f.od).clamp(25.0, 75.0);
        let rr = dd / 2.0;
        let w_top = ro + 3.0 * dd;
        let post_at = add(centre, mul(t, ro + dd));
        let w_bot = -0.6 * f.od;
        parts.push(rod(&name(id, "davit post"), &format!("davit post dia {dd:.0}"), add(post_at, mul(w, w_bot)), w, rr, w_top + rr - w_bot));
        parts.push(rod(
            &name(id, "davit arm"),
            &format!("davit arm dia {dd:.0}"),
            add(add(centre, mul(w, w_top)), mul(t, ro + rr)),
            mul(t, -1.0),
            rr,
            ro + rr,
        ));
        let drop_len = w_top - rr - (ro + 5.0);
        if drop_len > 1.0 {
            parts.push(rod(
                &name(id, "davit drop"),
                &format!("davit drop rod dia {:.0}", dd / 2.0),
                add(centre, mul(w, w_top - rr)),
                mul(w, -1.0),
                rr / 2.0,
                drop_len,
            ));
        }
    }
    if m.hinge {
        let pin = (0.04 * f.od).clamp(16.0, 40.0);
        let tl = (0.5 * pin).clamp(10.0, 25.0);
        let (s_lo, s_hi) = (g.s_face - f.thickness, s0 + thk);
        let t0 = ro;
        let t1 = ro + 3.0 * pin;
        let tp = ro + 1.5 * pin;
        let s_pin = 0.5 * (g.s_face + s0);
        for (k, wl) in [-0.25 * f.od, 0.25 * f.od].into_iter().enumerate() {
            let origin = add(g.frame.origin, mul(w, wl));
            let mut lug = plate(
                &name(id, &format!("hinge lug {}", k + 1)),
                &format!("hinge lug {tl:.0} thk"),
                origin,
                g.frame.dir,
                t,
                &rect([s_lo, t0], [s_hi, t1]),
                tl,
                true,
            );
            let pin_at = add(add(g.frame.at(s_pin), mul(t, tp)), mul(w, wl - tl / 2.0));
            hole(&mut lug, "pin hole", pin_at, w, tl, pin);
            parts.push(lug);
        }
        let reach = 0.25 * f.od + tl;
        parts.push(rod(
            &name(id, "hinge pin"),
            &format!("hinge pin dia {pin:.0}"),
            add(add(g.frame.at(s_pin), mul(t, tp)), mul(w, -reach)),
            w,
            pin / 2.0,
            2.0 * reach,
        ));
    }
}

/// A pipe body (OD, ID) from `from` along `dir` for `len`, bored.
pub(crate) fn pipe(body: &str, what: &str, from: V3, dir: V3, od: f64, id: f64, len: f64) -> Part {
    let mut p = rod(body, what, from, dir, od / 2.0, len);
    p.calls.push(CommandCall {
        id: "solid.cylinder".into(),
        params: json!({"radius": id / 2.0, "height": len + 2.0, "base": sub(from, dir), "axis": dir, "operation": "cut", "targets": [body],
            "name": format!("{body} bore")}),
    });
    p.volume = PI / 4.0 * (od * od - id * id) * len;
    p.stock = crate::bom::Stock::Pipe { od, wall: (od - id) / 2.0, length: len, size: None };
    p
}

/// The axis an elbow's annulus at `p` (travelling `d`, turning toward `v`, bend radius `r`) is
/// revolved about: through the bend's centre, square to both (its sense makes a positive turn
/// carry the section on along `d`).
pub fn elbow_axis(p: V3, d: V3, v: V3, r: f64) -> (V3, V3) {
    (add(p, mul(v, r)), cross(d, v))
}

fn internal_pipe(doc: &VesselDoc, host: &Station, id: &str, g: &NozzleGeom, ip: &InternalPipe, out: &mut SupportGeom) -> Result<()> {
    let (od, idd) = (g.pipe_od, g.neck_id());
    let d_in = mul(g.frame.dir, -1.0);
    // From the deepest point of the inside surface under the neck (or the inside projection's end).
    let start = if g.inside_projection > 0.0 {
        g.s_start
    } else {
        crate::nozzle::inside_range(&doc.global, host, g, od / 2.0).map_or(g.s_start, |(lo, _)| lo.min(g.s_start))
    };
    let l = ip.length_mm;
    let p0 = g.frame.at(start);
    out.parts.push(pipe(&name(id, "internal pipe"), &format!("internal pipe {od} x {:.2}, {l:.0} long", (od - idd) / 2.0), p0, d_in, od, idd, l));
    let p1 = add(p0, mul(d_in, l));
    // The last straight run: its start, direction and length (for the holes and the cap).
    let mut run = (p0, d_in, l);
    if let Some(e) = ip.elbow {
        let raw = match e.turn {
            ElbowTurn::Down => [0.0, 0.0, -1.0],
            ElbowTurn::Up => [0.0, 0.0, 1.0],
            ElbowTurn::Clockwise | ElbowTurn::Counterclockwise => {
                let tc = cross(vessel_axis(doc.global.orientation), g.frame.dir);
                if e.turn == ElbowTurn::Clockwise { mul(tc, -1.0) } else { tc }
            }
        };
        let v = unit(sub(raw, mul(d_in, dot(raw, d_in)))).ok_or_else(|| invalid(id, "the elbow's turn runs along the pipe; pick another"))?;
        let nps_in = od / 25.4;
        let rb = if e.short_radius { 1.0 } else { 1.5 } * (nps_in.round().max(0.5)) * 25.4;
        let rb = rb.max(od / 2.0 + 1.0);
        let (c, axis) = elbow_axis(p1, d_in, v, rb);
        let body = name(id, "elbow");
        let a = cross(d_in, v);
        let mut calls = vec![CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": format!("{body} section"), "plane": {"origin": p1, "x_dir": v, "y_dir": a}}),
        }];
        calls.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [0.0, 0.0], "radius": od / 2.0}) });
        calls.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [0.0, 0.0], "radius": idd / 2.0}) });
        calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
        calls.push(CommandCall {
            id: "solid.revolve".into(),
            params: json!({"sketch": format!("{REF}0.sketch"), "axis": {"origin": c, "dir": axis}, "angle": "90 deg", "operation": "new",
                "name": body, "body_name": body}),
        });
        out.parts.push(Part {
            name: body.clone(),
            what: format!("90° elbow {} radius, {od}", if e.short_radius { "short" } else { "long" }),
            calls,
            volume: PI / 2.0 * rb * PI / 4.0 * (od * od - idd * idd),
            fallback: None,
            copies: 1,
            stock: crate::bom::Stock::Other,
            copy_of: None,
        });
        let p2 = add(p1, add(mul(v, rb), mul(d_in, rb)));
        run = (p2, v, e.leg_mm);
        if e.leg_mm > 0.0 {
            out.parts.push(pipe(&name(id, "leg"), &format!("internal pipe leg {od}, {:.0} long", e.leg_mm), p2, v, od, idd, e.leg_mm));
        }
    }
    let (q0, qd, ql) = run;
    if let Some(h) = ip.perforations {
        if h.count > MAX_PERFORATIONS {
            return Err(invalid(id, format!("at most {MAX_PERFORATIONS} perforations")));
        }
        if !(ql > 0.0 && h.dia_mm < 0.8 * od) {
            return Err(invalid(id, "perforations need a straight run and holes narrower than the pipe"));
        }
        let target = if run.0 == p0 { name(id, "internal pipe") } else { name(id, "leg") };
        let spacing = ql / f64::from(h.count + 1);
        let down = unit(sub([0.0, 0.0, -1.0], mul(qd, -qd[2]))).unwrap_or_else(|| perpendiculars(qd).0);
        let first = add(q0, mul(qd, spacing));
        let label = format!("{target} hole");
        let wall = (od - idd) / 2.0;
        if let Some(p) = out.parts.iter_mut().find(|p| p.name == target) {
            p.calls.push(CommandCall {
                id: "solid.cylinder".into(),
                params: json!({"radius": h.dia_mm / 2.0, "height": od / 2.0 + 2.0, "base": first, "axis": down, "operation": "cut",
                    "targets": [target], "name": label}),
            });
            if h.count > 1 {
                p.calls.push(CommandCall {
                    id: "solid.pattern.rectangular".into(),
                    params: json!({"features": [label], "dir1": qd, "count1": h.count, "spacing1": spacing, "name": format!("{target} holes")}),
                });
            }
            // Through one wall: about the hole's area times the wall (the curvature's share is
            // within the part tolerance for holes well under the pipe's size).
            p.volume -= f64::from(h.count) * PI / 4.0 * h.dia_mm * h.dia_mm * wall;
            p.what = format!("{} with {} holes dia {}", p.what, h.count, h.dia_mm);
        }
    }
    if ip.capped {
        let t = ((od - idd) / 2.0).max(6.0);
        let end = add(q0, mul(qd, ql));
        out.parts.push(rod(&name(id, "cap"), &format!("end cap plate dia {od} x {t:.0}"), end, qd, od / 2.0, t));
    }
    Ok(())
}

fn vortex(doc: &VesselDoc, host: &Station, id: &str, g: &NozzleGeom, v: &VortexBreaker, out: &mut SupportGeom) -> Result<()> {
    let wd = v.width_mm.unwrap_or(2.0 * g.pipe_od);
    let ht = v.height_mm.unwrap_or(0.5 * g.pipe_od);
    let tk = v.thk_mm.unwrap_or(6.0);
    if !(tk < wd / 2.0) {
        return Err(invalid(id, "the vortex breaker's plates are thicker than half its width"));
    }
    let (lo, _) = crate::nozzle::inside_range(&doc.global, host, g, wd / 2.0)
        .ok_or_else(|| invalid(id, "the vortex breaker does not fit inside the vessel over the outlet"))?;
    let (e1, e2) = perpendiculars(g.frame.dir);
    let o = g.frame.origin;
    let d = g.frame.dir;
    match v.style {
        VortexStyle::Cross => {
            out.parts.push(plate(
                &name(id, "vortex plate 1"),
                &format!("vortex breaker plate {wd:.0}x{ht:.0}x{tk}"),
                o,
                e1,
                d,
                &rect([-wd / 2.0, lo - ht], [wd / 2.0, lo]),
                tk,
                true,
            ));
            for (k, (a, b)) in [(tk / 2.0, wd / 2.0), (-wd / 2.0, -tk / 2.0)].into_iter().enumerate() {
                out.parts.push(plate(
                    &name(id, &format!("vortex plate 2{}", ['a', 'b'][k])),
                    &format!("vortex breaker half plate {:.0}x{ht:.0}x{tk}", b - a),
                    o,
                    e2,
                    d,
                    &rect([a, lo - ht], [b, lo]),
                    tk,
                    true,
                ));
            }
        }
        VortexStyle::Plate => {
            out.parts.push(rod(
                &name(id, "vortex plate"),
                &format!("vortex breaker plate dia {wd:.0} x {tk}"),
                g.frame.at(lo - ht - tk),
                d,
                wd / 2.0,
                tk,
            ));
            let bar = (2.0 * tk).max(12.0);
            for (k, e) in [e1, e2, mul(e1, -1.0), mul(e2, -1.0)].into_iter().enumerate() {
                out.parts.push(rod(
                    &name(id, &format!("vortex bar {}", k + 1)),
                    &format!("vortex breaker bar dia {bar:.0}"),
                    add(g.frame.at(lo - ht), mul(e, 0.35 * wd)),
                    d,
                    bar / 2.0,
                    ht,
                ));
            }
        }
    }
    Ok(())
}

/// A body flange's gasket and bolting.
fn flange_details(doc: &VesselDoc, r: &Resolved, i: usize, e: &Element, tables: &TableSet) -> Result<Option<SupportGeom>> {
    let ElementKind::BodyFlange { gasket, bolting: bolts, flange_ref, .. } = &e.kind else { return Ok(None) };
    if gasket.is_none() && bolts.is_none() {
        return Ok(None);
    }
    let st = r.station(&e.id).ok_or_else(|| invalid(&e.id, "not resolved"))?;
    let Detail::Flange(fg) = st.detail else { return Ok(None) };
    if st.axis_offset != [0.0; 3] {
        return Err(VesselError::NotSupportedYet(format!("body flange `{}` details past an eccentric cone", e.id)));
    }
    let mut out = SupportGeom {
        id: detail_id(&e.id),
        kind: "flange_detail",
        host: e.id.clone(),
        parts: Vec::new(),
        params: Vec::new(),
        warnings: Vec::new(),
        unverified_table: false,
    };
    let ax = vessel_axis(doc.global.orientation);
    // Sketch x as the flange's bolt holes are drilled (`emit::bolt_holes`).
    let x = match doc.global.orientation {
        crate::model::Orientation::Vertical => [1.0, 0.0, 0.0],
        crate::model::Orientation::Horizontal => [0.0, 1.0, 0.0],
    };
    let toward = if fg.hub_at_start { 1.0 } else { -1.0 };
    let face = if fg.hub_at_start { st.z_from + fg.hub_len + fg.thickness } else { st.z_to - fg.hub_len - fg.thickness };
    let back = face - toward * fg.thickness;
    if let Some(sp) = gasket {
        let thk = sp.thickness_mm.unwrap_or(fg.gap);
        if !(thk > 0.0 && thk <= fg.gap + 1e-9) {
            return Err(invalid(&e.id, format!("the gasket ({thk} mm) must fit the flange's gap ({} mm)", fg.gap)));
        }
        let inside_bolts = fg.bolt_circle - fg.bolt_hole - 3.0;
        let (mut id, mut od) = (2.0 * st.r_from, inside_bolts);
        let mut what = format!("body flange gasket {:?}", sp.kind).to_lowercase();
        if sp.kind == GasketKind::SpiralWound
            && let Some(fr) = flange_ref.as_ref().filter(|f| f.standard.eq_ignore_ascii_case("B16.5"))
        {
            let class = match &fr.class {
                Rating::Class(c) => c.to_string(),
                Rating::Named(s) => s.clone(),
            };
            if let Some(row) = tables.gasket(&fr.nps_or_dn, &class) {
                (id, od) = (row.sealing_id, row.sealing_od);
                what = format!("spiral-wound gasket NPS {} Cl {class} (B16.20)", fr.nps_or_dn);
            }
        }
        let (id, od) = (sp.id_mm.unwrap_or(id), sp.od_mm.unwrap_or(od));
        if !(id < od && od / 2.0 < fg.bolt_circle / 2.0 - fg.bolt_hole / 2.0) {
            return Err(invalid(&e.id, format!("the gasket {id:.0}/{od:.0} must lie inside the bolts")));
        }
        let (z0, z1) = if fg.hub_at_start { (face, face + thk) } else { (face - thk, face) };
        let u = x;
        out.parts.push(crate::support::ring(
            &name(&e.id, "gasket"),
            &format!("{what} {id:.0}/{od:.0} x {thk}"),
            ax,
            u,
            &rect([id / 2.0, z0], [od / 2.0, z1]),
            360.0,
        ));
    }
    if let Some(b) = bolts {
        let d = b.stud_dia_mm.unwrap_or(fg.bolt_d);
        if !(d < fg.bolt_hole) {
            return Err(invalid(&e.id, format!("studs of {d} mm do not pass the {} mm holes", fg.bolt_hole)));
        }
        // The far side, beyond the face: the mating flange (its gap and ring) or a bolted cover.
        let mate = if fg.hub_at_start { Some(i + 1) } else { i.checked_sub(1) };
        let next = mate.and_then(|j| r.stations.iter().find(|s| s.index == j));
        let beyond = match next {
            // A drilled plate clamped between two flanges (an exchanger's stationary tubesheet,
            // Plan-2 E1): the studs pass the plate and the flange facing back on its far side.
            Some(n) if n.drilling.is_some() => {
                let far_side = if fg.hub_at_start { n.index.checked_add(1) } else { n.index.checked_sub(1) };
                match far_side.and_then(|j| r.stations.iter().find(|s| s.index == j)).map(|s| s.detail) {
                    Some(Detail::Flange(m)) if fg.hub_at_start && !m.hub_at_start => n.thickness + m.gap + m.thickness,
                    _ => n.thickness,
                }
            }
            Some(Station { detail: Detail::Flange(m), .. }) => m.gap + m.thickness,
            _ => return Err(invalid(&e.id, "studs need a mating body flange or a bolted cover next to this flange")),
        };
        let far = face + toward * (fg.gap + beyond);
        // In the flange's own terms: `s` along `dir` from the axis origin.
        let dir = mul(ax, toward);
        let (s_back, s_far) = (back * toward, far * toward);
        // The holes are at 180°/n from the sketch x toward its y (`emit::bolt_holes`).
        let y = match doc.global.orientation {
            crate::model::Orientation::Vertical => [0.0, 1.0, 0.0],
            crate::model::Orientation::Horizontal => [0.0, 0.0, 1.0],
        };
        let n = fg.bolt_count.max(1);
        bolting(&e.id, [0.0; 3], dir, x, y, fg.bolt_circle, n, 180.0 / f64::from(n), d, s_back, s_far, b.nuts, &mut out.parts);
    }
    Ok(Some(out))
}

/// Every nozzle's and body flange's details, resolved. A detail that cannot be resolved is an
/// error in the document; one not built yet a warning.
pub fn resolve_all(doc: &VesselDoc, r: &Resolved, tables: &TableSet, nozzles: &[NozzleGeom]) -> Result<(Vec<SupportGeom>, Vec<String>)> {
    let mut out = Vec::new();
    let mut pending = Vec::new();
    for g in nozzles {
        let Some(a) = doc.attachments.iter().find(|a| a.id == g.id) else { continue };
        if let Some(d) = nozzle_details(doc, r, a, g, tables)? {
            out.push(d);
        }
    }
    for (k, e) in doc.elements.iter().enumerate() {
        match flange_details(doc, r, k, e, tables) {
            Ok(Some(d)) => out.push(d),
            Ok(None) => {}
            Err(VesselError::NotSupportedYet(w)) => pending.push(format!("{w}: not built yet")),
            Err(e) => return Err(e),
        }
    }
    // Parts of crates above this one (an exchanger's tubesheets and bundle, Plan-2 E1).
    let (more, more_pending) = crate::ext::parts(doc, r, tables)?;
    out.extend(more);
    pending.extend(more_pending);
    for g in &out {
        if g.parts.len() > crate::support::MAX_PARTS {
            return Err(invalid(&g.id, format!("{} bodies; at most {}", g.parts.len(), crate::support::MAX_PARTS)));
        }
        for p in &g.parts {
            if !(p.volume.is_finite() && p.volume > 0.0) {
                return Err(invalid(&g.id, format!("part `{}` is degenerate (check its dimensions)", p.name)));
            }
        }
    }
    Ok((out, pending))
}
