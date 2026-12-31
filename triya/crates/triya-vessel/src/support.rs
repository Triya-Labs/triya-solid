// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Supports and details (Phase 4): saddles, legs, bracket lugs, anchor chairs, rings, coils,
//! lifting lugs and clips, each resolved into [`Part`]s: one body per plate, pipe or ring, with
//! the commands that build it and its volume computed without the kernel.
//!
//! Every part is its own body (`Vessel <attachment> <part>`), placed against the shell and never
//! joined to it: welds are drawn on the sheet (CLAUDE.md §4: no fillets on curved edges), a
//! boolean against a curved shell is what the kernel is slow and fragile at (Phase 3), and one
//! body per plate is what the BOM counts. Parts touch the shell's outside surface (or a wear
//! plate's) but do not overlap it or each other, so measured volumes add up.
//!
//! The commands are upstream's: a plate is a closed profile sketched on an explicit plane and
//! extruded (`solid.extrude`, `direction: symmetric` about the plate's mid-plane or `positive`
//! from its face); a ring or wear plate is a profile through the vessel axis revolved about it
//! (`solid.revolve`, `axis: y`, partial rings `direction: symmetric` about their centre
//! azimuth); a pipe is `solid.cylinder` bored by a second one; a hole is a `solid.cylinder`
//! cut through its plate. Each part's `$ref`s count from its own first call.
//!
//! # Saddles (T4.1)
//! On a horizontal vessel's cylinder, at `axial` along the axis; a saddle always stands under the
//! vessel (−Z): `angle_deg` is not used. `height_mm` runs from the underside of the base plate to
//! the shell's bottom (outside). The saddle's contact radius is the shell's outside radius, plus
//! the wear plate's thickness when there is one, and its horns are at `±contact_angle_deg / 2`
//! from the bottom. Parts:
//! - web: a plate across the vessel (normal = the axis), `web_thk_mm`, from the base plate's top
//!   up to the contact arc, as wide as the horns;
//! - ribs: `rib_count` plates along the axis, evenly from horn to horn (one rib: at the bottom),
//!   `rib_thk_mm`, `width_mm` long, each in two halves either side of the web, up to the contact
//!   arc at the rib face nearer the bottom;
//! - base plate: `len_mm` across, `wid_mm` along the axis, `thk_mm`; anchor bolt holes (bolt
//!   diameter + 6 mm) in a row across, midway between the web and the plate's +axis edge;
//! - wear plate: a sector of a cylinder on the shell (inside radius = the shell's outside
//!   radius), `width_mm` along the axis, `angle_deg` about the bottom.

use cad_geom::det::DetMath as _;
use serde_json::json;
use std::f64::consts::PI;
use triya_stdlib::TableSet;

use crate::emit::{CommandCall, Param, REF, Seg, ident, parameter_prefix};
use crate::eval::{Detail, Profile, Resolved, Station};
use crate::model::{
    Attachment, AttachmentKind, AxialRef, BracingStyle, ChairStyle, ClipPurpose, Hand, LegAttach, LegSection, LugStyle, Orientation, RingSection,
    VesselDoc,
};
use crate::nozzle::{V3, add, azimuth, cross, dot, mul, sub, vessel_axis};
use crate::{Result, VesselError};

/// At most this many bodies per attachment (a hostile document cannot make thousands).
pub const MAX_PARTS: usize = 256;

/// Clearance of an anchor bolt hole over the bolt (mm).
pub const BOLT_CLEARANCE_MM: f64 = 6.0;

/// One body of a support: what it is, the commands that build it, its volume.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// The body's name (`Vessel S1 web`).
    pub name: String,
    /// For the BOM: `web plate 12 thk`.
    pub what: String,
    pub calls: Vec<CommandCall>,
    /// mm³, computed without the kernel.
    pub volume: f64,
    /// A simpler body to build in its place when the kernel fails on this one.
    pub fallback: Option<Box<Part>>,
    /// Bodies the part makes: 1, or a pattern of `copies` (the original `name`, the copies
    /// `name 1` … `name copies−1`), each of `volume`.
    pub copies: u32,
    /// What it is cut from, for the material take-off (`vessel.mto`).
    pub stock: crate::bom::Stock,
    /// The part this one is a moved copy of: its volume is that part's, measured once.
    pub copy_of: Option<String>,
}

/// A support or detail, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct SupportGeom {
    pub id: String,
    pub kind: &'static str,
    pub host: String,
    pub parts: Vec<Part>,
    pub params: Vec<Param>,
    pub warnings: Vec<String>,
    /// A dimension came from a table row not marked verified.
    pub unverified_table: bool,
}

impl SupportGeom {
    pub fn volume(&self) -> f64 {
        self.parts.iter().map(|p| p.volume).sum()
    }
}

pub(crate) fn invalid(a: &Attachment, msg: impl std::fmt::Display) -> VesselError {
    VesselError::Invalid(format!("{} `{}`: {msg}", a.kind.name(), a.id))
}

pub(crate) type P2 = [f64; 2];

/// A closed polygon through `pts`.
pub fn polygon(pts: &[P2]) -> Vec<Seg> {
    (0..pts.len()).filter_map(|i| Some(Seg::Line(*pts.get(i)?, *pts.get((i + 1) % pts.len())?))).collect()
}

/// A rectangle from `a` to `b` (opposite corners).
pub fn rect(a: P2, b: P2) -> Vec<Seg> {
    polygon(&[a, [b[0], a[1]], b, [a[0], b[1]]])
}

/// The loop sampled finely (arcs the short way round, as `emit` draws them).
fn sample(segs: &[Seg]) -> Vec<P2> {
    let mut out = Vec::new();
    for s in segs {
        match *s {
            Seg::Line(a, _) => out.push(a),
            Seg::Arc { c, a, b } => {
                let (t0, t1) = ((a[1] - c[1]).det_atan2(a[0] - c[0]), (b[1] - c[1]).det_atan2(b[0] - c[0]));
                let mut d = t1 - t0;
                while d > PI {
                    d -= 2.0 * PI;
                }
                while d <= -PI {
                    d += 2.0 * PI;
                }
                let r = (a[0] - c[0]).det_hypot(a[1] - c[1]);
                let n = 2048;
                for i in 0..n {
                    let t = t0 + d * f64::from(i) / f64::from(n);
                    out.push([c[0] + r * t.det_cos(), c[1] + r * t.det_sin()]);
                }
            }
            Seg::QuarterEllipse { a, b, apex } => {
                // The rational quadratic with weight √2/2 (an exact quarter ellipse).
                let w = std::f64::consts::FRAC_1_SQRT_2;
                let n = 2048;
                for i in 0..n {
                    let t = f64::from(i) / f64::from(n);
                    let (b0, b1, b2) = ((1.0 - t).det_powi(2), 2.0 * t * (1.0 - t) * w, t * t);
                    let d = b0 + b1 + b2;
                    out.push([(a[0] * b0 + apex[0] * b1 + b[0] * b2) / d, (a[1] * b0 + apex[1] * b1 + b[1] * b2) / d]);
                }
            }
        }
    }
    out
}

/// The loop's area and its first moment about the sketch y axis (`∫ x dA`), both unsigned
/// (the loop may run either way).
pub fn area_moment(segs: &[Seg]) -> (f64, f64) {
    let p = sample(segs);
    let (mut a, mut m) = (0.0, 0.0);
    for i in 0..p.len() {
        let (Some(u), Some(v)) = (p.get(i), p.get((i + 1) % p.len())) else { continue };
        let cr = u[0] * v[1] - v[0] * u[1];
        a += cr;
        m += (u[0] + v[0]) * cr;
    }
    let sign = if a < 0.0 { -1.0 } else { 1.0 };
    (sign * a / 2.0, sign * m / 6.0)
}

pub(crate) fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

/// A plate: `segs` sketched on the plane `(origin, x, y)` and extruded `thk` along `x × y`,
/// about the plane (`symmetric`) or from it.
pub fn plate(name: &str, what: &str, origin: V3, x: V3, y: V3, segs: &[Seg], thk: f64, symmetric: bool) -> Part {
    let mut calls = vec![CommandCall {
        id: "sketch.create".into(),
        params: json!({"name": format!("{name} sketch"), "plane": {"origin": origin, "x_dir": x, "y_dir": y}}),
    }];
    calls.extend(segs.iter().map(crate::emit::draw));
    calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    calls.push(CommandCall {
        id: "solid.extrude".into(),
        params: json!({"sketch": format!("{REF}0.sketch"), "distance": thk, "direction": if symmetric { "symmetric" } else { "positive" },
            "operation": "new", "name": name, "body_name": name}),
    });
    let (a, _) = area_moment(segs);
    Part {
        name: name.into(),
        what: what.into(),
        calls,
        volume: a * thk,
        fallback: None,
        copies: 1,
        stock: crate::bom::Stock::Plate { thk },
        copy_of: None,
    }
}

/// A ring (or a sector of one, `angle_deg` < 360 centred on `radial`): `segs` in (distance from
/// the vessel axis, axial) on the plane through the axis and `radial`, revolved about the axis.
pub fn ring(name: &str, what: &str, axis: V3, radial: V3, segs: &[Seg], angle_deg: f64) -> Part {
    let mut calls = vec![CommandCall {
        id: "sketch.create".into(),
        params: json!({"name": format!("{name} sketch"), "plane": {"origin": [0.0, 0.0, 0.0], "x_dir": radial, "y_dir": axis}}),
    }];
    calls.extend(segs.iter().map(crate::emit::draw));
    calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    let mut p = json!({"sketch": format!("{REF}0.sketch"), "axis": "y", "angle": format!("{angle_deg} deg"), "operation": "new", "name": name,
        "body_name": name});
    if angle_deg < 360.0 {
        p["direction"] = json!("symmetric");
    }
    calls.push(CommandCall { id: "solid.revolve".into(), params: p });
    let (_, m) = area_moment(segs);
    let stock = crate::bom::Stock::of_section(segs);
    Part { name: name.into(), what: what.into(), calls, volume: m * angle_deg.to_radians(), fallback: None, copies: 1, stock, copy_of: None }
}

/// A hole of `dia` through a plate part, along `dir` from `from` over `len` (with 1 mm to spare
/// at both ends).
pub fn hole(part: &mut Part, label: &str, from: V3, dir: V3, len: f64, dia: f64) {
    part.calls.push(CommandCall {
        id: "solid.cylinder".into(),
        params: json!({"radius": dia / 2.0, "height": len + 2.0, "base": add(from, mul(dir, -1.0)), "axis": dir, "operation": "cut",
            "targets": [part.name], "name": format!("{} {label}", part.name)}),
    });
    part.volume -= PI * dia * dia / 4.0 * len;
}

/// A slot `len` long and `dia` wide through a plate part: a stadium sketched on the plane
/// `(at, along, across)` (its centre at `at`, its length along `along`) and cut `depth` along
/// `along × across`. Each half circle is drawn as two quarter arcs.
#[allow(clippy::too_many_arguments)] // a plane, a depth and the slot's two sizes
pub fn slot_hole(part: &mut Part, label: &str, at: V3, along: V3, across: V3, depth: f64, dia: f64, len: f64) {
    let (h, r) = ((len - dia) / 2.0, dia / 2.0);
    let segs = [
        Seg::Line([-h, -r], [h, -r]),
        Seg::Arc { c: [h, 0.0], a: [h, -r], b: [h + r, 0.0] },
        Seg::Arc { c: [h, 0.0], a: [h + r, 0.0], b: [h, r] },
        Seg::Line([h, r], [-h, r]),
        Seg::Arc { c: [-h, 0.0], a: [-h, r], b: [-h - r, 0.0] },
        Seg::Arc { c: [-h, 0.0], a: [-h - r, 0.0], b: [-h, -r] },
    ];
    let first = part.calls.len();
    part.calls.push(CommandCall {
        id: "sketch.create".into(),
        params: json!({"name": format!("{} {label} sketch", part.name), "plane": {"origin": at, "x_dir": along, "y_dir": across}}),
    });
    part.calls.extend(segs.iter().map(crate::emit::draw));
    part.calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    part.calls.push(CommandCall {
        id: "solid.extrude".into(),
        params: json!({"sketch": format!("{REF}{first}.sketch"), "distance": depth, "direction": "positive", "operation": "cut",
            "targets": [part.name], "name": format!("{} {label}", part.name)}),
    });
    // Through the plate (the extra millimetre each side is in the air).
    part.volume -= ((len - dia) * dia + PI * r * r) * (depth - 2.0);
}

/// The axial position of `a` on `host`: from the datum or from the host's start.
pub fn axial_z(a: &Attachment, host: &Station) -> f64 {
    match a.axial.reference {
        AxialRef::Datum => a.axial.mm,
        AxialRef::HostFrom => host.z_from + a.axial.mm,
    }
}

/// The body name of part `part` of attachment `id`.
pub fn body_name(id: &str, part: &str) -> String {
    format!("Vessel {id} {part}")
}

/// Attachment `a` (not a nozzle) of `doc`, against the resolved stack.
pub fn resolve(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet) -> Result<SupportGeom> {
    let host = r.station(&a.host).ok_or_else(|| invalid(a, format!("no element `{}`", a.host)))?;
    let mut g = SupportGeom {
        id: a.id.clone(),
        kind: a.kind.name(),
        host: host.id.clone(),
        parts: Vec::new(),
        params: Vec::new(),
        warnings: Vec::new(),
        unverified_table: false,
    };
    if host.axis_offset != [0.0; 3] {
        return Err(VesselError::NotSupportedYet(format!("a {} on `{}`, past an eccentric cone", a.kind.name(), host.id)));
    }
    match &a.kind {
        AttachmentKind::Saddle { .. } => saddle(doc, r, a, host, &mut g)?,
        AttachmentKind::Leg { .. } => legs(doc, r, a, host, tables, &mut g)?,
        AttachmentKind::Bracket { .. } => bracket(doc, r, a, host, &mut g)?,
        AttachmentKind::AnchorChair { .. } => anchor_chair(doc, a, host, &mut g)?,
        AttachmentKind::StiffeningRing { .. } => stiffening_ring(doc, a, host, &mut g)?,
        AttachmentKind::InsulationRing { .. } => insulation_ring(doc, a, host, &mut g)?,
        AttachmentKind::Clip { .. } => clip(doc, a, host, &mut g)?,
        AttachmentKind::LiftingLug { .. } => lifting_lug(doc, a, host, tables, &mut g)?,
        AttachmentKind::LimpetCoil { .. } => limpet_coil(doc, a, host, tables, &mut g)?,
        AttachmentKind::Jacket { .. } => jacket(doc, a, host, &mut g)?,
        AttachmentKind::SkirtOpening { .. } | AttachmentKind::Fireproofing { .. } => crate::outfit::skirt(doc, r, a, host, &mut g)?,
        AttachmentKind::TrayRing { .. }
        | AttachmentKind::Demister { .. }
        | AttachmentKind::Baffle { .. }
        | AttachmentKind::Weir { .. }
        | AttachmentKind::ImpingementPlate { .. }
        | AttachmentKind::Distributor { .. } => crate::internals::resolve(doc, a, host, tables, &mut g)?,
        AttachmentKind::Nameplate { .. }
        | AttachmentKind::EarthingBoss { .. }
        | AttachmentKind::DavitSocket { .. }
        | AttachmentKind::Platform { .. }
        | AttachmentKind::Ladder { .. } => crate::outfit::outfit(doc, r, a, host, tables, &mut g)?,
        AttachmentKind::Nozzle { .. } => return Err(invalid(a, "nozzles are built by `nozzle`")),
    }
    if g.parts.len() > MAX_PARTS {
        return Err(invalid(a, format!("{} bodies; at most {MAX_PARTS} per attachment", g.parts.len())));
    }
    for p in &g.parts {
        let ok =
            p.volume.is_finite() && p.volume > 0.0 && p.calls.iter().all(|c| !serde_json::to_string(&c.params).unwrap_or_default().contains("null"));
        if !ok {
            return Err(invalid(a, format!("part `{}` is degenerate (check its dimensions)", p.name)));
        }
    }
    Ok(g)
}

/// Parameters of an attachment: `V<vessel>_<id>_<field>`.
pub(crate) fn push_params(doc: &VesselDoc, a: &Attachment, g: &mut SupportGeom, fields: &[(&str, f64, &'static str, &str)]) {
    let prefix = parameter_prefix(&doc.id);
    let id = ident(&a.id);
    for (field, value, unit, what) in fields {
        if value.is_finite() {
            g.params.push(Param {
                name: format!("{prefix}_{id}_{field}"),
                value: *value,
                unit,
                comment: format!("{} {}: {what}", a.kind.name(), a.id),
            });
        }
    }
}

fn saddle(doc: &VesselDoc, r: &Resolved, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::Saddle {
        width_mm,
        height_mm,
        contact_angle_deg,
        web_thk_mm,
        rib_count,
        rib_thk_mm,
        base_plate,
        wear_plate,
        anchor_bolts,
        sliding,
        slot_mm,
    } = &a.kind
    else {
        return Err(invalid(a, "not a saddle"));
    };
    if r.orientation != Orientation::Horizontal {
        return Err(invalid(a, "saddles carry horizontal vessels (`global.orientation: horizontal`)"));
    }
    if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
        return Err(invalid(a, format!("the host `{}` must be a cylinder (it is a {})", host.id, host.kind)));
    }
    if *rib_count > 64 {
        return Err(invalid(a, "at most 64 ribs"));
    }
    let x0 = axial_z(a, host);
    if !(x0 >= host.z_from && x0 <= host.z_to) {
        return Err(invalid(a, format!("at {x0} mm it is not on its host `{}` ({} … {})", host.id, host.z_from, host.z_to)));
    }
    let ro = host.r_from + host.thickness;
    let wear_t = wear_plate.map_or(0.0, |w| w.thk_mm);
    let rc = ro + wear_t;
    let half = contact_angle_deg.to_radians() / 2.0;
    let (h, zh) = (rc * half.det_sin(), -rc * half.det_cos());
    let z_under = -ro - height_mm;
    let zb = z_under + base_plate.thk_mm;
    if !(zb < -rc - 1.0) {
        return Err(invalid(
            a,
            format!("height {height_mm} mm leaves no room for the web under the vessel (base plate {} thk, wear plate {wear_t})", base_plate.thk_mm),
        ));
    }
    if !(width_mm > web_thk_mm) {
        return Err(invalid(a, format!("width {width_mm} mm must exceed the web's thickness {web_thk_mm}")));
    }
    if 2.0 * h > base_plate.len_mm + 1e-9 {
        g.warnings.push(format!("saddle `{}`: the horns span {:.0} mm, more than the base plate's length {} mm", a.id, 2.0 * h, base_plate.len_mm));
    }
    if wear_plate.is_some_and(|w| w.angle_deg < *contact_angle_deg) {
        g.warnings.push(format!("saddle `{}`: the wear plate's angle is smaller than the contact angle", a.id));
    }
    let (ex, ey, ez) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    // Web: across the vessel at x0, sketch (y, z).
    let web = vec![
        Seg::Line([-h, zb], [h, zb]),
        Seg::Line([h, zb], [h, zh]),
        Seg::Arc { c: [0.0, 0.0], a: [h, zh], b: [0.0, -rc] },
        Seg::Arc { c: [0.0, 0.0], a: [0.0, -rc], b: [-h, zh] },
        Seg::Line([-h, zh], [-h, zb]),
    ];
    g.parts.push(plate(&body_name(&a.id, "web"), &format!("saddle web {web_thk_mm} thk"), [x0, 0.0, 0.0], ey, ez, &web, *web_thk_mm, true));
    // Ribs: along the axis, two halves either side of the web.
    let n = *rib_count;
    let tr = *rib_thk_mm;
    for i in 0..n {
        let y = if n == 1 { 0.0 } else { -(h - tr / 2.0) + f64::from(i) * 2.0 * (h - tr / 2.0) / f64::from(n - 1) };
        let near = (y.abs() - tr / 2.0).max(0.0);
        let top = -(rc * rc - near * near).max(0.0).sqrt();
        if !(top > zb + 1.0) {
            return Err(invalid(a, format!("rib {} has no height (rib thickness {tr} mm against horns at ±{h:.0})", i + 1)));
        }
        for (side, x_in, x_out) in [("a", x0 + web_thk_mm / 2.0, x0 + width_mm / 2.0), ("b", x0 - width_mm / 2.0, x0 - web_thk_mm / 2.0)] {
            g.parts.push(plate(
                &body_name(&a.id, &format!("rib {}{side}", i + 1)),
                &format!("saddle rib {tr} thk"),
                [0.0, y, 0.0],
                ex,
                ez,
                &rect([x_in, zb], [x_out, top]),
                tr,
                true,
            ));
        }
    }
    // Base plate, with the anchor bolt holes.
    let (bl, bw, bt) = (base_plate.len_mm, base_plate.wid_mm, base_plate.thk_mm);
    let mut base = plate(
        &body_name(&a.id, "base plate"),
        &format!("saddle base plate {bt} thk"),
        [0.0, 0.0, z_under],
        ex,
        ey,
        &rect([x0 - bw / 2.0, -bl / 2.0], [x0 + bw / 2.0, bl / 2.0]),
        bt,
        false,
    );
    if let Some(b) = anchor_bolts {
        let d = b.dia_mm + BOLT_CLEARANCE_MM;
        let hx = x0 + (web_thk_mm / 2.0 + bw / 2.0) / 2.0;
        let span = bl / 2.0 - d;
        if b.count > 16 || !(span > 0.0) || bw / 2.0 - web_thk_mm / 2.0 < d {
            return Err(invalid(a, format!("{} anchor bolts of {} mm do not fit the base plate", b.count, b.dia_mm)));
        }
        // The sliding saddle's holes are slots along the axis (Plan-2 D2.3), between the web
        // and the plate's edge.
        let slot = if *sliding { slot_mm.unwrap_or(2.0 * d).max(d) } else { d };
        if *sliding && !(hx - slot / 2.0 > x0 + web_thk_mm / 2.0 && hx + slot / 2.0 < x0 + bw / 2.0) {
            return Err(invalid(a, format!("a {slot} mm slot does not fit between the web and the base plate's edge")));
        }
        for k in 0..b.count {
            let y = if b.count == 1 { 0.0 } else { -span + f64::from(k) * 2.0 * span / f64::from(b.count - 1) };
            if *sliding {
                slot_hole(&mut base, &format!("slot {}", k + 1), [hx, y, z_under - 1.0], ex, ey, bt + 2.0, d, slot);
            } else {
                hole(&mut base, &format!("bolt hole {}", k + 1), [hx, y, z_under], ez, bt, d);
            }
        }
    }
    g.parts.push(base);
    // Wear plate: a sector of a cylinder on the shell, about the bottom.
    if let Some(w) = wear_plate {
        if !(x0 - w.width_mm / 2.0 >= host.z_from - 1e-6 && x0 + w.width_mm / 2.0 <= host.z_to + 1e-6) {
            g.warnings.push(format!("saddle `{}`: the wear plate runs past its host `{}`", a.id, host.id));
        }
        let segs = rect([ro, x0 - w.width_mm / 2.0], [ro + w.thk_mm, x0 + w.width_mm / 2.0]);
        g.parts.push(ring(&body_name(&a.id, "wear plate"), &format!("wear plate {} thk", w.thk_mm), ex, [0.0, 0.0, -1.0], &segs, w.angle_deg));
    }
    let mut fields = vec![
        ("position", x0, "mm", "centre along the axis, from the datum"),
        ("height", *height_mm, "mm", "base underside to the shell's bottom"),
        ("width", *width_mm, "mm", "rib length along the axis"),
        ("contact_angle", *contact_angle_deg, "deg", "contact angle"),
        ("web_thk", *web_thk_mm, "mm", "web thickness"),
        ("rib_count", f64::from(*rib_count), "", "rib count"),
        ("rib_thk", *rib_thk_mm, "mm", "rib thickness"),
        ("base_len", bl, "mm", "base plate length across"),
        ("base_wid", bw, "mm", "base plate width along the axis"),
        ("base_thk", bt, "mm", "base plate thickness"),
    ];
    if *sliding && let Some(b) = anchor_bolts {
        fields.push(("slot", slot_mm.unwrap_or(2.0 * (b.dia_mm + BOLT_CLEARANCE_MM)), "mm", "anchor bolt slot length (sliding saddle)"));
    }
    if let Some(w) = wear_plate {
        fields.extend([
            ("wear_thk", w.thk_mm, "mm", "wear plate thickness"),
            ("wear_width", w.width_mm, "mm", "wear plate width along the axis"),
            ("wear_angle", w.angle_deg, "deg", "wear plate angle"),
        ]);
    }
    push_params(doc, a, g, &fields);
    if !finite(&[x0, ro, rc, h, zh, zb]) {
        return Err(invalid(a, "non-finite geometry"));
    }
    Ok(())
}

/// The tolerance (mm³) on a part's measured volume: the tessellated measure is good to about
/// 1e-4 on these bodies; 0.5 % flags a kernel result that is wrong, not one that is coarse.
pub fn tolerance(expected: f64) -> f64 {
    0.005 * expected.abs() + 1.0
}

/// The local frame of an attachment at azimuth `deg`: the vessel axis, the outward radial and
/// the circumferential tangent (`axis × radial`).
pub(crate) fn frame_at(doc: &VesselDoc, deg: f64) -> (V3, V3, V3) {
    let ax = vessel_axis(doc.global.orientation);
    let u = azimuth(&doc.global, deg);
    (ax, u, cross(ax, u))
}

/// `count` azimuths evenly from `start` (degrees).
pub(crate) fn azimuths(start: f64, count: u32) -> Vec<f64> {
    (0..count).map(|k| start + 360.0 * f64::from(k) / f64::from(count.max(1))).collect()
}

/// The host's outside radius at `z` (heads and cones from their surfaces), `None` off the host.
pub fn outside_radius(st: &Station, z: f64) -> Option<f64> {
    match (st.kind, st.profile) {
        ("cylinder" | "skirt" | "body_flange", Profile::Straight) => Some(st.r_from + st.thickness),
        ("skirt", Profile::Conical { .. }) => Some(st.radius_at(z)? + crate::emit::skirt_wall_across(st)),
        ("cone", Profile::Conical { .. }) => {
            let ri = st.radius_at(z)?;
            let a = st.half_apex_deg.unwrap_or(0.0).to_radians();
            Some(ri + st.thickness / a.det_cos().max(0.1))
        }
        ("head", Profile::Head { .. }) => {
            let r_max = st.r_from.max(st.r_to) + st.thickness;
            let f = |rho: f64| crate::nozzle::surface(st, rho, z, st.thickness);
            // Outside the surface at r_max; inside at the axis when z is within the dish.
            if !(f(0.0)? < 0.0) {
                return None;
            }
            let (mut lo, mut hi) = (0.0, r_max + 1.0);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if f(mid)? < 0.0 { lo = mid } else { hi = mid }
            }
            Some(0.5 * (lo + hi))
        }
        _ => None,
    }
}

/// The largest outside radius of the host over `z0 … z1` (a plate's inner edge there clears it).
pub(crate) fn outside_radius_over(st: &Station, z0: f64, z1: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for i in 0..=32 {
        let z = z0 + (z1 - z0) * f64::from(i) / 32.0;
        if let Some(r) = outside_radius(st, z.clamp(st.z_from, st.z_to)) {
            best = Some(best.map_or(r, |b| b.max(r)));
        }
    }
    best
}

/// `"ISA 100x100x10"`, `"L75x75x8"`, `"75 x 75 x 8"` → (a, b, t) mm.
pub fn angle_size(s: &str) -> Option<(f64, f64, f64)> {
    let nums: Vec<f64> = s
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter(|p| !p.is_empty() && p.chars().any(|c| c.is_ascii_digit()))
        .filter_map(|p| p.parse().ok())
        .collect();
    match nums.as_slice() {
        [a, b, t] if *a > 0.0 && *b > 0.0 && *t > 0.0 && *t < a.min(*b) && a.max(*b) <= 1000.0 => Some((*a, *b, *t)),
        _ => None,
    }
}

/// A solid rod from `from` along `dir` (unit), `len` long.
pub fn rod(name: &str, what: &str, from: V3, dir: V3, radius: f64, len: f64) -> Part {
    Part {
        name: name.into(),
        what: what.into(),
        calls: vec![CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": radius, "height": len, "base": from, "axis": dir, "operation": "new", "name": name, "body_name": name}),
        }],
        volume: PI * radius * radius * len,
        fallback: None,
        copies: 1,
        stock: crate::bom::Stock::Bar { dia: 2.0 * radius, length: len },
        copy_of: None,
    }
}

/// A leg's section about its own axis.
enum Sec {
    Pipe {
        od: f64,
        wall: f64,
    },
    Angle {
        a: f64,
        b: f64,
        t: f64,
    },
    /// An outline from upstream's section library (Plan-2 D2.2): in (radial, tangential) about the
    /// section's bounding-box centre, `depth` deep radially and `width` wide.
    Outline {
        segs: Vec<Seg>,
        depth: f64,
        width: f64,
        what: String,
    },
}

impl Sec {
    /// Half the section's size across, for clearances (bracing ends).
    fn half_size(&self) -> f64 {
        match self {
            Sec::Pipe { od, .. } => od / 2.0,
            Sec::Angle { a, b, .. } => a.max(*b) / std::f64::consts::SQRT_2,
            Sec::Outline { depth, width, .. } => depth.det_hypot(*width) / 2.0,
        }
    }
}

/// A structural section's outline (Plan-2 D2.2) from upstream's built-in profiles: its root
/// radii and tapers as published, the bounding box centred on the origin, in (x, y) of the
/// profile, or (y, x) when `swap`; its x and y extents (after the swap).
pub fn section_outline(profile: &solidcraft_doc::frame::Profile, swap: bool) -> std::result::Result<(Vec<Seg>, f64, f64), String> {
    use solidcraft_engine::kernel::api::Seg2;
    let region = profile.region().map_err(|e| e.to_string())?;
    if !region.holes.is_empty() {
        return Err("hollow sections are not legs here (use a pipe leg)".into());
    }
    let sec = solidcraft_doc::frame::section(&region);
    let p = |x: f64, y: f64| if swap { [y, x] } else { [x, y] };
    let mut out = Vec::new();
    for seg in &region.outer.segs {
        match *seg {
            Seg2::Line { a, b } => out.push(Seg::Line(p(a.x, a.y), p(b.x, b.y))),
            Seg2::Arc { center, radius, start, sweep } => {
                // Pieces under 120°, so each runs the short way round as `emit` draws it.
                let n = (sweep.abs() / (PI / 2.0)).ceil().max(1.0);
                for i in 0..n as u32 {
                    let (t0, t1) = (start + sweep * f64::from(i) / n, start + sweep * f64::from(i + 1) / n);
                    out.push(Seg::Arc {
                        c: p(center.x, center.y),
                        a: p(center.x + radius * t0.det_cos(), center.y + radius * t0.det_sin()),
                        b: p(center.x + radius * t1.det_cos(), center.y + radius * t1.det_sin()),
                    });
                }
            }
            _ => return Err("the section has a curve the leg cannot draw".into()),
        }
    }
    let (w, h) = if swap { (sec.height, sec.width) } else { (sec.width, sec.height) };
    Ok((out, w, h))
}

fn legs(doc: &VesselDoc, r: &Resolved, a: &Attachment, host: &Station, tables: &TableSet, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::Leg { count, section, length_mm, attach, base_plate, start_angle_deg, pad, bracing } = &a.kind else {
        return Err(invalid(a, "not a leg"));
    };
    if r.orientation != Orientation::Vertical {
        return Err(invalid(a, "legs carry vertical vessels"));
    }
    if *count > 64 {
        return Err(invalid(a, "at most 64 legs"));
    }
    let start = if *start_angle_deg != 0.0 { *start_angle_deg } else { a.angle_deg };
    let sec = match section {
        LegSection::Pipe { nps, schedule } => {
            let row = tables.pipe(nps, schedule).ok_or_else(|| invalid(a, format!("no pipe NPS {nps} schedule {schedule} in the tables")))?;
            if !row.verified.is_trusted() {
                g.unverified_table = true;
            }
            Sec::Pipe { od: row.od, wall: row.wall }
        }
        LegSection::Angle { size } => {
            let (aa, bb, t) =
                angle_size(size).ok_or_else(|| invalid(a, format!("cannot read the angle size `{size}` (write it as `ISA 100x100x10`)")))?;
            Sec::Angle { a: aa, b: bb, t }
        }
        LegSection::Channel { size } => {
            // Upstream's standard channels (BS 4-1 RSC and PFC): the web on the shell, the
            // flanges standing out.
            // A channel outside upstream's tables (an ISMC, a UPN) is reported, not refused: the
            // rest of the vessel still builds.
            let std = solidcraft_doc::frame::sizes::find(size).ok_or_else(|| {
                VesselError::NotSupportedYet(format!(
                    "channel `{}` is not one of upstream's standard sizes (such as `PFC 200x90x30`, `RSC 203x89`)",
                    size.chars().take(40).collect::<String>()
                ))
            })?;
            if !matches!(std.profile, solidcraft_doc::frame::Profile::Channel { .. }) {
                return Err(invalid(a, format!("`{}` is not a channel", std.name)));
            }
            let (segs, depth, width) = section_outline(&std.profile, false).map_err(|e| invalid(a, e))?;
            Sec::Outline { segs, depth, width, what: format!("leg channel {}", std.name) }
        }
        LegSection::Beam { height_mm, width_mm, web_mm, flange_mm, root_radius_mm } => {
            let profile = solidcraft_doc::frame::Profile::IBeam {
                height: *height_mm,
                width: *width_mm,
                web: *web_mm,
                flange: *flange_mm,
                root_radius: *root_radius_mm,
            };
            // A flange on the shell: the profile's height runs out from the vessel.
            let (segs, depth, width) = section_outline(&profile, true).map_err(|e| invalid(a, e))?;
            Sec::Outline { segs, depth, width, what: format!("leg H beam {height_mm}x{width_mm}x{web_mm}x{flange_mm}") }
        }
    };
    let ri = host.r_from.max(host.r_to);
    let shell_ro = ri + host.thickness;
    let top_shell = axial_z(a, host);
    // A pad between each leg and the shell (Plan-2 D2.2): from the leg's top down its length.
    let pad_t = match pad {
        Some(p) => {
            if *attach == LegAttach::Head {
                return Err(invalid(a, "a leg pad is for legs on the shell"));
            }
            if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
                return Err(invalid(a, format!("a leg pad needs a cylinder as the host (`{}` is a {})", host.id, host.kind)));
            }
            if !(top_shell - p.length_mm >= host.z_from - 1e-6 && top_shell <= host.z_to + 1e-6) {
                return Err(invalid(a, format!("the pad ({:.0} … {top_shell:.0}) runs off its host `{}`", top_shell - p.length_mm, host.id)));
            }
            if !((p.width_mm / shell_ro).to_degrees() < 180.0) {
                return Err(invalid(a, "the pad wraps half the shell"));
            }
            p.thk_mm
        }
        None => 0.0,
    };
    let ro = shell_ro + pad_t;
    let mut centres: Vec<V3> = Vec::new();
    let mut leg_top = top_shell;
    for (k, deg) in azimuths(start, *count).into_iter().enumerate() {
        let (ax, u, t) = frame_at(doc, deg);
        let n = k + 1;
        // Where the leg's axis is (distance from the vessel axis) and its top.
        let (rho, top, what) = match (&sec, attach) {
            (Sec::Pipe { od, .. }, LegAttach::Shell) => (ro + od / 2.0, top_shell, format!("leg pipe OD {od}")),
            (Sec::Angle { a: aa, b: bb, .. }, LegAttach::Shell) => (ro, top_shell, format!("leg angle {aa}x{bb}")),
            (Sec::Outline { depth, what, .. }, LegAttach::Shell) => (ro + depth / 2.0, top_shell, what.clone()),
            (s, LegAttach::Head) => {
                if host.kind != "head" {
                    return Err(invalid(a, "`attach: head` needs a head as the host"));
                }
                let (half_w, centre) = match s {
                    Sec::Pipe { od, .. } => (od / 2.0, ri - od / 2.0),
                    Sec::Angle { a: aa, b: bb, .. } => (aa.max(*bb) / std::f64::consts::SQRT_2, ri - aa.max(*bb) / std::f64::consts::SQRT_2),
                    Sec::Outline { depth, width, .. } => (depth.det_hypot(*width) / 2.0, ri - depth / 2.0),
                };
                if !(centre - half_w > 0.0) {
                    return Err(invalid(a, "the leg is wider than the head"));
                }
                // Under the head: the top is square at the lowest point of the head's outside
                // under the leg's footprint (its inner edge).
                let top = head_surface_z(host, centre - half_w).ok_or_else(|| invalid(a, "cannot find the head's outside under the leg"))?;
                let what = match s {
                    Sec::Pipe { od, .. } => format!("leg pipe OD {od}"),
                    Sec::Angle { a: aa, b: bb, .. } => format!("leg angle {aa}x{bb}"),
                    Sec::Outline { what, .. } => what.clone(),
                };
                (centre, top, what)
            }
        };
        leg_top = top;
        let bottom = top - length_mm;
        let name = body_name(&a.id, &format!("leg {n}"));
        if let Some(p) = pad {
            g.parts.push(ring(
                &body_name(&a.id, &format!("leg {n} pad")),
                &format!("leg pad {} thk", p.thk_mm),
                ax,
                u,
                &rect([shell_ro, top - p.length_mm], [shell_ro + p.thk_mm, top]),
                (p.width_mm / shell_ro).to_degrees(),
            ));
        }
        let base_centre = match &sec {
            Sec::Pipe { od, wall } => {
                let mut leg = rod(&name, &format!("{what} × {wall}"), add(mul(ax, bottom), mul(u, rho)), ax, od / 2.0, *length_mm);
                leg.calls.push(CommandCall {
                    id: "solid.cylinder".into(),
                    params: json!({"radius": od / 2.0 - wall, "height": length_mm + 2.0, "base": add(mul(ax, bottom - 1.0), mul(u, rho)), "axis": ax,
                        "operation": "cut", "targets": [name], "name": format!("{name} bore")}),
                });
                leg.volume -= PI * (od / 2.0 - wall).det_powi(2) * length_mm;
                leg.stock = crate::bom::Stock::Pipe { od: *od, wall: *wall, length: *length_mm, size: None };
                g.parts.push(leg);
                mul(u, rho)
            }
            Sec::Angle { a: aa, b: bb, t: tt } => {
                // Heel toward the vessel, flanges at ±45° from the radial, outward.
                let s2 = std::f64::consts::FRAC_1_SQRT_2;
                let d1 = mul(add(u, t), s2);
                let d2 = mul(sub(u, t), s2);
                let heel = mul(u, rho);
                let p = |x: f64, y: f64| -> P2 {
                    let w = add(heel, add(mul(d1, x), mul(d2, y)));
                    [w[0], w[1]]
                };
                let pts = [p(0.0, 0.0), p(*aa, 0.0), p(*aa, *tt), p(*tt, *tt), p(*tt, *bb), p(0.0, *bb)];
                let mut leg =
                    plate(&name, &format!("{what}x{tt}"), [0.0, 0.0, bottom], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &polygon(&pts), *length_mm, false);
                leg.stock = crate::bom::Stock::Section { name: format!("angle {aa}x{bb}x{tt}"), length: *length_mm };
                g.parts.push(leg);
                add(heel, add(mul(d1, aa / 2.0), mul(d2, bb / 2.0)))
            }
            Sec::Outline { segs, .. } => {
                // In (radial, tangential) about the leg's axis, extruded up its length.
                let mut leg = plate(&name, &what, add(mul(ax, bottom), mul(u, rho)), u, t, segs, *length_mm, false);
                leg.stock = crate::bom::Stock::Section { name: what.trim_start_matches("leg ").to_string(), length: *length_mm };
                g.parts.push(leg);
                mul(u, rho)
            }
        };
        centres.push(base_centre);
        if let Some(bp) = base_plate {
            let c = base_centre;
            let corner = |x: f64, y: f64| -> P2 {
                let w = add(c, add(mul(u, x), mul(t, y)));
                [w[0], w[1]]
            };
            let (l, w) = (bp.len_mm / 2.0, bp.wid_mm / 2.0);
            let pts = [corner(-l, -w), corner(l, -w), corner(l, w), corner(-l, w)];
            g.parts.push(plate(
                &body_name(&a.id, &format!("leg {n} base plate")),
                &format!("leg base plate {} thk", bp.thk_mm),
                [0.0, 0.0, bottom - bp.thk_mm],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                &polygon(&pts),
                bp.thk_mm,
                false,
            ));
        }
        if k == 0 {
            push_params(
                doc,
                a,
                g,
                &[
                    ("count", f64::from(*count), "", "leg count"),
                    ("start_angle", start, "deg", "azimuth of the first leg"),
                    ("length", *length_mm, "mm", "leg length"),
                    ("top", top, "mm", "top of the legs from the datum"),
                    ("radius", rho, "mm", "leg axis from the vessel axis"),
                ],
            );
        }
    }
    if let Some(b) = bracing {
        bracing_rods(doc, a, b, &centres, leg_top, *length_mm, sec.half_size(), g)?;
    }
    if *attach == LegAttach::Head {
        // A top moulded to the head (the pipe cut by the crown's sphere) builds, but takes the
        // kernel about 70 s a leg (vessel C, 19 Oct): the beta keeps square tops.
        g.warnings.push(format!("leg `{}`: the tops are square under the head (a head-moulded top is drawn on the sheet)", a.id));
    }
    Ok(())
}

/// Round-bar bracing between neighbouring legs (Plan-2 D2.2): in each bay one diagonal
/// (`single`) or two (`x`, passing each other a bar's width apart), from `top_mm` below the legs'
/// tops to `bottom_mm` above their feet, each end stopping short of the leg.
#[allow(clippy::too_many_arguments)] // the legs as laid out, and the bracing's own fields
fn bracing_rods(
    doc: &VesselDoc,
    a: &Attachment,
    b: &crate::model::Bracing,
    centres: &[V3],
    top: f64,
    length: f64,
    half_leg: f64,
    g: &mut SupportGeom,
) -> Result<()> {
    let ax = vessel_axis(doc.global.orientation);
    let n = centres.len();
    if n < 2 {
        return Err(invalid(a, "bracing needs two legs or more"));
    }
    let r = b.rod_dia_mm / 2.0;
    let zt = top - b.top_mm.unwrap_or(0.15 * length);
    let zb = top - length + b.bottom_mm.unwrap_or(0.15 * length);
    if !(zt > zb + b.rod_dia_mm) {
        return Err(invalid(a, "the bracing's top is not above its bottom"));
    }
    let bays = if n == 2 { 1 } else { n };
    for i in 0..bays {
        let (Some(ci), Some(cj)) = (centres.get(i), centres.get((i + 1) % n)) else { continue };
        let mid = mul(add(*ci, *cj), 0.5);
        let out = crate::nozzle::unit(mid).unwrap_or([0.0, 0.0, 0.0]);
        let diagonals: Vec<(V3, V3, f64)> = match b.style {
            BracingStyle::Single => vec![(add(*ci, mul(ax, zt)), add(*cj, mul(ax, zb)), 0.0)],
            BracingStyle::X => {
                vec![(add(*ci, mul(ax, zt)), add(*cj, mul(ax, zb)), r + 0.5), (add(*ci, mul(ax, zb)), add(*cj, mul(ax, zt)), -(r + 0.5))]
            }
        };
        for (k, (p, q, off)) in diagonals.into_iter().enumerate() {
            let (p, q) = (add(p, mul(out, off)), add(q, mul(out, off)));
            let d = sub(q, p);
            let flat = sub(d, mul(ax, dot(d, ax)));
            let h = dot(flat, flat).sqrt();
            let s = (half_leg + r) / h;
            if !(h > 0.0 && 2.0 * s < 1.0) {
                return Err(invalid(a, "the legs are too close together for bracing"));
            }
            let len = dot(d, d).sqrt() * (1.0 - 2.0 * s);
            let dir = crate::nozzle::unit(d).ok_or_else(|| invalid(a, "degenerate bracing"))?;
            g.parts.push(rod(
                &body_name(&a.id, &format!("brace {}{}", i + 1, ['a', 'b'][k % 2])),
                &format!("bracing rod dia {}", b.rod_dia_mm),
                add(p, mul(d, s)),
                dir,
                r,
                len,
            ));
        }
    }
    Ok(())
}

/// The axial position of a head's outside surface at `rho` from the axis.
fn head_surface_z(st: &Station, rho: f64) -> Option<f64> {
    let Profile::Head { side, sf, dish, .. } = st.profile else { return None };
    let (dir, tl) = match side {
        crate::eval::HeadSide::CrownAtStart => (-1.0, st.z_to - sf),
        crate::eval::HeadSide::CrownAtEnd => (1.0, st.z_from + sf),
    };
    let f = |w: f64| crate::nozzle::surface(st, rho, tl + dir * w, st.thickness);
    // Inside the surface at w = 0 (the tangent line), outside beyond the crown.
    let (mut lo, mut hi) = (0.0, dish + st.thickness + 1.0);
    if !(f(lo)? < 0.0 && f(hi)? >= 0.0) {
        return None;
    }
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if f(mid)? < 0.0 { lo = mid } else { hi = mid }
    }
    Some(tl + dir * 0.5 * (lo + hi))
}

/// A vertical plate in the plane of the vessel axis and the radial `u`, offset `tau` along the
/// tangent `t`: `pts` in (distance along `u`, axial).
pub(crate) fn radial_plate(name: &str, what: &str, ax: V3, u: V3, t: V3, tau: f64, pts: &[P2], thk: f64) -> Part {
    plate(name, what, mul(t, tau), u, ax, &polygon(pts), thk, true)
}

/// A plate square to the vessel axis at `z` (its underside), `pts` in (along `u`, along `t`).
pub(crate) fn cross_plate(name: &str, what: &str, ax: V3, u: V3, t: V3, z: f64, pts: &[P2], thk: f64) -> Part {
    plate(name, what, mul(ax, z), u, t, &polygon(pts), thk, false)
}

fn bracket(doc: &VesselDoc, r: &Resolved, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::Bracket { count, gusset, top_plate, bottom_plate, bolt_holes, pad } = &a.kind else {
        return Err(invalid(a, "not a bracket"));
    };
    if r.orientation != Orientation::Vertical {
        return Err(invalid(a, "bracket supports carry vertical vessels"));
    }
    if *count > 64 {
        return Err(invalid(a, "at most 64 brackets"));
    }
    let z_top = axial_z(a, host);
    let z_under = z_top - top_plate.thk_mm;
    let z_toe = z_under - gusset.height_mm;
    let bw = bottom_plate.map_or(0.0, |b| b.wid_mm);
    let z_low = z_toe - bottom_plate.map_or(0.0, |b| b.thk_mm);
    let shell_ro = outside_radius_over(host, z_low, z_top).ok_or_else(|| invalid(a, format!("not on its host `{}` at {z_top} mm", host.id)))?;
    // A pad behind each bracket (Plan-2 D2.3): a curved plate on a cylinder, the bracket on it.
    let pad_geom = match pad {
        Some(p) => {
            if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
                return Err(invalid(a, format!("a bracket pad needs a cylinder as the host (`{}` is a {})", host.id, host.kind)));
            }
            let m = p.margin_mm.unwrap_or(25.0);
            let (z0, z1) = (z_low - m, z_top + m);
            if !(z0 >= host.z_from - 1e-6 && z1 <= host.z_to + 1e-6) {
                return Err(invalid(a, format!("the pad ({z0:.0} … {z1:.0}) runs off its host `{}`", host.id)));
            }
            let ang = ((top_plate.wid_mm + 2.0 * m) / shell_ro).to_degrees();
            if !(ang < 180.0) {
                return Err(invalid(a, "the pad wraps half the shell"));
            }
            Some((p.thk_mm, z0, z1, ang))
        }
        None => None,
    };
    let ro = shell_ro + pad_geom.map_or(0.0, |p| p.0);
    if gusset.width_mm > top_plate.len_mm + 1e-9 || bw > gusset.width_mm + 1e-9 {
        return Err(invalid(a, "the gussets must fit under the top plate, the bottom plate under the gussets"));
    }
    if !(top_plate.wid_mm > 2.0 * gusset.thk_mm) {
        return Err(invalid(a, "the top plate is narrower than its two gussets"));
    }
    let tau = top_plate.wid_mm / 2.0 - gusset.thk_mm / 2.0;
    for (k, deg) in azimuths(a.angle_deg, *count).into_iter().enumerate() {
        let (ax, u, t) = frame_at(doc, deg);
        let n = k + 1;
        if let Some((pt, z0, z1, ang)) = pad_geom {
            g.parts.push(ring(
                &body_name(&a.id, &format!("{n} pad")),
                &format!("bracket pad {pt} thk"),
                ax,
                u,
                &rect([shell_ro, z0], [shell_ro + pt, z1]),
                ang,
            ));
        }
        let mut gp = vec![[ro, z_under], [ro + gusset.width_mm, z_under], [ro + bw, z_toe], [ro, z_toe]];
        gp.dedup();
        for (side, off) in [("a", tau), ("b", -tau)] {
            g.parts.push(radial_plate(
                &body_name(&a.id, &format!("{n} gusset {side}")),
                &format!("bracket gusset {} thk", gusset.thk_mm),
                ax,
                u,
                t,
                off,
                &gp,
                gusset.thk_mm,
            ));
        }
        let (l, w) = (top_plate.len_mm, top_plate.wid_mm / 2.0);
        let mut top = cross_plate(
            &body_name(&a.id, &format!("{n} top plate")),
            &format!("bracket top plate {} thk", top_plate.thk_mm),
            ax,
            u,
            t,
            z_under,
            &[[ro, -w], [ro + l, -w], [ro + l, w], [ro, w]],
            top_plate.thk_mm,
        );
        if let Some(h) = bolt_holes {
            let gap = top_plate.wid_mm - 2.0 * gusset.thk_mm;
            let outboard = l - gusset.width_mm >= h.dia_mm + 10.0;
            let rho = if outboard { ro + (gusset.width_mm + l) / 2.0 } else { ro + l / 2.0 };
            let span = if outboard { top_plate.wid_mm / 2.0 - h.dia_mm } else { gap / 2.0 - h.dia_mm };
            if h.count > 8 || !(span >= 0.0) || (h.count > 1 && !(2.0 * span / f64::from(h.count - 1) > h.dia_mm)) {
                return Err(invalid(a, format!("{} bolt holes of {} mm do not fit the top plate", h.count, h.dia_mm)));
            }
            for j in 0..h.count {
                let y = if h.count == 1 { 0.0 } else { -span + f64::from(j) * 2.0 * span / f64::from(h.count - 1) };
                hole(&mut top, &format!("bolt hole {}", j + 1), add(mul(ax, z_under), add(mul(u, rho), mul(t, y))), ax, top_plate.thk_mm, h.dia_mm);
            }
        }
        g.parts.push(top);
        if let Some(b) = bottom_plate {
            let w = b.len_mm / 2.0;
            g.parts.push(cross_plate(
                &body_name(&a.id, &format!("{n} bottom plate")),
                &format!("bracket bottom plate {} thk", b.thk_mm),
                ax,
                u,
                t,
                z_toe - b.thk_mm,
                &[[ro, -w], [ro + b.wid_mm, -w], [ro + b.wid_mm, w], [ro, w]],
                b.thk_mm,
            ));
        }
    }
    push_params(
        doc,
        a,
        g,
        &[
            ("count", f64::from(*count), "", "bracket count"),
            ("top", z_top, "mm", "top of the top plate from the datum"),
            ("gusset_height", gusset.height_mm, "mm", "gusset height"),
            ("gusset_width", gusset.width_mm, "mm", "gusset width"),
            ("gusset_thk", gusset.thk_mm, "mm", "gusset thickness"),
            ("top_len", top_plate.len_mm, "mm", "top plate radial length"),
            ("top_wid", top_plate.wid_mm, "mm", "top plate width"),
            ("top_thk", top_plate.thk_mm, "mm", "top plate thickness"),
        ],
    );
    Ok(())
}

fn anchor_chair(doc: &VesselDoc, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::AnchorChair { count, height_mm, width_mm, gusset_thk_mm, top_plate_thk_mm, bolt_dia_mm, style } = &a.kind else {
        return Err(invalid(a, "not an anchor chair"));
    };
    let Detail::BaseRing { od, thickness: ring_t, .. } = host.detail else {
        return Err(invalid(a, format!("the host `{}` must be a skirt with its base ring", host.id)));
    };
    if host.kind != "skirt" {
        return Err(invalid(a, format!("the host `{}` must be a skirt", host.id)));
    }
    if *count > 64 {
        return Err(invalid(a, "at most 64 chairs"));
    }
    let rs = host.r_from + host.thickness;
    let r_out = od / 2.0;
    if !(r_out > rs + 1.0) {
        return Err(invalid(a, "the base ring does not stand out from the skirt"));
    }
    let z_ring = host.z_from + ring_t;
    let z_top = z_ring + height_mm;
    let z_plate = z_top - top_plate_thk_mm;
    if !(z_plate > z_ring) {
        return Err(invalid(a, "the chair is lower than its top plate is thick"));
    }
    let hole_d = bolt_dia_mm + BOLT_CLEARANCE_MM;
    let tau = width_mm / 2.0 - gusset_thk_mm / 2.0;
    if !(tau - gusset_thk_mm / 2.0 > hole_d / 2.0) || !(r_out - rs > hole_d) {
        return Err(invalid(a, format!("a {bolt_dia_mm} mm bolt does not fit between the gussets and the skirt")));
    }
    let rho_b = (rs + r_out) / 2.0;
    // A continuous top ring over every chair (a double base ring, Plan-2 D2.1): one annulus with a
    // hole over each bolt.
    let mut top_ring = (*style == ChairStyle::Ring).then(|| {
        let (ax, u, _) = frame_at(doc, a.angle_deg);
        ring(
            &body_name(&a.id, "top ring"),
            &format!("anchor top ring {top_plate_thk_mm} thk, OD {:.0}", 2.0 * r_out),
            ax,
            u,
            &rect([rs, z_plate], [r_out, z_plate + top_plate_thk_mm]),
            360.0,
        )
    });
    for (k, deg) in azimuths(a.angle_deg, *count).into_iter().enumerate() {
        let (ax, u, t) = frame_at(doc, deg);
        let n = k + 1;
        let gp = [[rs, z_ring], [r_out, z_ring], [r_out, z_plate], [rs, z_plate]];
        for (side, off) in [("a", tau), ("b", -tau)] {
            g.parts.push(radial_plate(
                &body_name(&a.id, &format!("{n} gusset {side}")),
                &format!("anchor chair gusset {gusset_thk_mm} thk"),
                ax,
                u,
                t,
                off,
                &gp,
                *gusset_thk_mm,
            ));
        }
        if let Some(tr) = top_ring.as_mut() {
            hole(tr, &format!("bolt hole {n}"), add(mul(ax, z_plate), mul(u, rho_b)), ax, *top_plate_thk_mm, hole_d);
            continue;
        }
        let w = width_mm / 2.0;
        let mut top = cross_plate(
            &body_name(&a.id, &format!("{n} top plate")),
            &format!("anchor chair top plate {top_plate_thk_mm} thk"),
            ax,
            u,
            t,
            z_plate,
            &[[rs, -w], [r_out, -w], [r_out, w], [rs, w]],
            *top_plate_thk_mm,
        );
        hole(&mut top, "bolt hole", add(mul(ax, z_plate), mul(u, rho_b)), ax, *top_plate_thk_mm, hole_d);
        g.parts.push(top);
    }
    if let Some(tr) = top_ring {
        g.parts.push(tr);
    }
    push_params(
        doc,
        a,
        g,
        &[
            ("count", f64::from(*count), "", "chair count"),
            ("height", *height_mm, "mm", "base ring top to the chair top"),
            ("width", *width_mm, "mm", "chair width"),
            ("bolt_circle", 2.0 * rho_b, "mm", "anchor bolt circle diameter"),
            ("bolt_dia", *bolt_dia_mm, "mm", "anchor bolt diameter"),
        ],
    );
    Ok(())
}

fn stiffening_ring(doc: &VesselDoc, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::StiffeningRing { section, inside } = &a.kind else { return Err(invalid(a, "not a ring")) };
    if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
        return Err(invalid(a, format!("the host `{}` must be a cylinder", host.id)));
    }
    let z0 = axial_z(a, host);
    let (ri, ro) = (host.r_from, host.r_from + host.thickness);
    // In (outward from the shell surface, axial): `s` = 0 on the surface it sits on.
    let (pts, what, height, along) = match section {
        RingSection::Bar { height_mm, thk_mm } => (
            vec![[0.0, z0 - thk_mm / 2.0], [*height_mm, z0 - thk_mm / 2.0], [*height_mm, z0 + thk_mm / 2.0], [0.0, z0 + thk_mm / 2.0]],
            format!("stiffening ring bar {height_mm}x{thk_mm}"),
            *height_mm,
            *thk_mm,
        ),
        RingSection::Tee { web_height_mm: wh, web_thk_mm: tw, flange_width_mm: fw, flange_thk_mm: tf } => (
            vec![
                [0.0, z0 - tw / 2.0],
                [*wh, z0 - tw / 2.0],
                [*wh, z0 - fw / 2.0],
                [wh + tf, z0 - fw / 2.0],
                [wh + tf, z0 + fw / 2.0],
                [*wh, z0 + fw / 2.0],
                [*wh, z0 + tw / 2.0],
                [0.0, z0 + tw / 2.0],
            ],
            format!("ring girder tee web {wh}x{tw}, flange {fw}x{tf}"),
            wh + tf,
            *fw,
        ),
        RingSection::Angle { size } => {
            let (aa, bb, t) =
                angle_size(size).ok_or_else(|| invalid(a, format!("cannot read the angle size `{size}` (write it as `ISA 75x75x8`)")))?;
            // One flange on the shell (`aa` along the axis), the other standing out (`bb`).
            let z1 = z0 - aa / 2.0;
            (
                vec![[0.0, z1], [bb, z1], [bb, z1 + t], [t, z1 + t], [t, z1 + aa], [0.0, z1 + aa]],
                format!("stiffening ring angle {aa}x{bb}x{t}"),
                bb,
                aa,
            )
        }
    };
    if !(z0 - along / 2.0 >= host.z_from - 1e-6 && z0 + along / 2.0 <= host.z_to + 1e-6) {
        return Err(invalid(a, format!("at {z0} mm it is not on its host `{}`", host.id)));
    }
    if *inside && !(height < ri) {
        return Err(invalid(a, "the ring fills the vessel"));
    }
    let segs = polygon(&pts.iter().map(|p| if *inside { [ri - p[0], p[1]] } else { [ro + p[0], p[1]] }).collect::<Vec<_>>());
    let (ax, u, _) = frame_at(doc, 0.0);
    g.parts.push(ring(&body_name(&a.id, "ring"), &what, ax, u, &segs, 360.0));
    push_params(doc, a, g, &[("position", z0, "mm", "ring centre from the datum"), ("height", height, "mm", "ring height off the shell")]);
    Ok(())
}

fn insulation_ring(doc: &VesselDoc, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::InsulationRing { width_mm, thk_mm, segments } = &a.kind else { return Err(invalid(a, "not an insulation ring")) };
    let z0 = axial_z(a, host);
    let ro = outside_radius_over(host, z0 - thk_mm / 2.0, z0 + thk_mm / 2.0).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
    let segs = rect([ro, z0 - thk_mm / 2.0], [ro + width_mm, z0 + thk_mm / 2.0]);
    let (ax, u, _) = frame_at(doc, 0.0);
    g.parts.push(ring(
        &body_name(&a.id, "ring"),
        &format!("insulation support ring {width_mm}x{thk_mm} in {segments} segments"),
        ax,
        u,
        &segs,
        360.0,
    ));
    push_params(
        doc,
        a,
        g,
        &[("position", z0, "mm", "ring from the datum"), ("width", *width_mm, "mm", "ring width"), ("thk", *thk_mm, "mm", "ring thickness")],
    );
    Ok(())
}

fn clip(doc: &VesselDoc, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::Clip { plate: p, count, purpose } = &a.kind else { return Err(invalid(a, "not a clip")) };
    if *count > 64 {
        return Err(invalid(a, "at most 64 clips"));
    }
    let z0 = axial_z(a, host);
    let ro =
        outside_radius_over(host, z0 - p.len_mm / 2.0, z0 + p.len_mm / 2.0).ok_or_else(|| invalid(a, format!("not on its host `{}`", host.id)))?;
    for (k, deg) in azimuths(a.angle_deg, *count).into_iter().enumerate() {
        let (ax, u, t) = frame_at(doc, deg);
        let pts = [[ro, z0 - p.len_mm / 2.0], [ro + p.wid_mm, z0 - p.len_mm / 2.0], [ro + p.wid_mm, z0 + p.len_mm / 2.0], [ro, z0 + p.len_mm / 2.0]];
        g.parts.push(radial_plate(
            &body_name(&a.id, &format!("clip {}", k + 1)),
            &format!("{} clip {} thk", purpose_name(*purpose), p.thk_mm),
            ax,
            u,
            t,
            0.0,
            &pts,
            p.thk_mm,
        ));
    }
    push_params(doc, a, g, &[("position", z0, "mm", "clip centre from the datum"), ("count", f64::from(*count), "", "clip count")]);
    Ok(())
}

fn purpose_name(p: ClipPurpose) -> &'static str {
    match p {
        ClipPurpose::Ladder => "ladder",
        ClipPurpose::Platform => "platform",
        ClipPurpose::PipeSupport => "pipe support",
        ClipPurpose::Earthing => "earthing",
        ClipPurpose::Nameplate => "nameplate",
    }
}

fn lifting_lug(doc: &VesselDoc, a: &Attachment, host: &Station, tables: &TableSet, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::LiftingLug { style, plate: lp, hole_dia_mm, pad, trunnion_pipe } = &a.kind else {
        return Err(invalid(a, "not a lifting lug"));
    };
    let z0 = axial_z(a, host);
    let (ax, u, t) = frame_at(doc, a.angle_deg);
    let reach = lp.len_mm.max(pad.map_or(0.0, |p| p.width_mm)) / 2.0;
    let ro = outside_radius_over(host, z0 - reach, z0 + reach).ok_or_else(|| invalid(a, format!("not on its host `{}` at {z0} mm", host.id)))?;
    let mut base = ro;
    if let Some(p) = pad {
        if host.kind != "cylinder" {
            g.warnings.push(format!("lifting lug `{}`: the pad is not built on a {} (drawn on the sheet)", a.id, host.kind));
        } else {
            // A square pad, `width_mm` along the axis and around the shell.
            let ang = (p.width_mm / ro).to_degrees();
            if !(ang < 180.0) {
                return Err(invalid(a, "the pad wraps half the shell"));
            }
            let segs = rect([ro, z0 - p.width_mm / 2.0], [ro + p.thickness_mm, z0 + p.width_mm / 2.0]);
            g.parts.push(ring(&body_name(&a.id, "pad"), &format!("lifting lug pad {} thk", p.thickness_mm), ax, u, &segs, ang));
            base = ro + p.thickness_mm;
            if p.width_mm < lp.len_mm.max(lp.thk_mm) {
                g.warnings.push(format!("lifting lug `{}`: the pad is smaller than the lug", a.id));
            }
        }
    }
    let name = body_name(&a.id, "lug");
    let hole_r = hole_dia_mm / 2.0;
    let hole_at = base + lp.height_mm - hole_dia_mm;
    if !(hole_at - hole_r > base) && !matches!(style, LugStyle::Trunnion) {
        return Err(invalid(a, format!("a {hole_dia_mm} mm hole does not fit a lug {} mm high", lp.height_mm)));
    }
    match style {
        LugStyle::Longitudinal | LugStyle::Tailing => {
            if *style == LugStyle::Tailing {
                g.warnings.push(format!("lifting lug `{}`: a tailing lug is built as a longitudinal plate in the beta", a.id));
            }
            let pts = [
                [base, z0 - lp.len_mm / 2.0],
                [base + lp.height_mm, z0 - lp.len_mm / 2.0],
                [base + lp.height_mm, z0 + lp.len_mm / 2.0],
                [base, z0 + lp.len_mm / 2.0],
            ];
            let mut lug = radial_plate(&name, &format!("lifting lug {} thk", lp.thk_mm), ax, u, t, 0.0, &pts, lp.thk_mm);
            hole(&mut lug, "hole", add(add(mul(ax, z0), mul(u, hole_at)), mul(t, -lp.thk_mm / 2.0)), t, lp.thk_mm, *hole_dia_mm);
            g.parts.push(lug);
        }
        LugStyle::Circumferential => {
            let w = lp.len_mm / 2.0;
            let mut lug = plate(
                &name,
                &format!("lifting lug {} thk", lp.thk_mm),
                mul(ax, z0),
                u,
                t,
                &polygon(&[[base, -w], [base + lp.height_mm, -w], [base + lp.height_mm, w], [base, w]]),
                lp.thk_mm,
                true,
            );
            hole(&mut lug, "hole", add(mul(ax, z0 - lp.thk_mm / 2.0), mul(u, hole_at)), ax, lp.thk_mm, *hole_dia_mm);
            g.parts.push(lug);
        }
        LugStyle::Trunnion => {
            // A round stub `len_mm` across, `height_mm` out, with an end plate `thk_mm` thick and
            // `2 × thk_mm` wider (the sling stop); `hole_dia_mm` is not used.
            let stub = lp.height_mm - lp.thk_mm;
            if !(stub > 0.0) {
                return Err(invalid(a, "the trunnion is shorter than its end plate"));
            }
            // A pipe trunnion (Plan-2 D2.3): hollow, its OD and wall from the tables.
            let od = match trunnion_pipe {
                Some(p) => {
                    let row = tables
                        .pipe(&p.nps, &p.schedule)
                        .ok_or_else(|| invalid(a, format!("no pipe NPS {} schedule {} in the tables", p.nps, p.schedule)))?;
                    if !row.verified.is_trusted() {
                        g.unverified_table = true;
                    }
                    g.parts.push(crate::detail::pipe(
                        &name,
                        &format!("trunnion pipe {} x {}", row.od, row.wall),
                        add(mul(ax, z0), mul(u, base)),
                        u,
                        row.od,
                        row.od - 2.0 * row.wall,
                        stub,
                    ));
                    row.od
                }
                None => {
                    g.parts.push(rod(&name, &format!("trunnion OD {}", lp.len_mm), add(mul(ax, z0), mul(u, base)), u, lp.len_mm / 2.0, stub));
                    lp.len_mm
                }
            };
            g.parts.push(rod(
                &body_name(&a.id, "end plate"),
                &format!("trunnion end plate {} thk", lp.thk_mm),
                add(mul(ax, z0), mul(u, base + stub)),
                u,
                od / 2.0 + lp.thk_mm,
                lp.thk_mm,
            ));
        }
    }
    push_params(
        doc,
        a,
        g,
        &[
            ("position", z0, "mm", "lug centre from the datum"),
            ("azimuth", a.angle_deg, "deg", "azimuth"),
            ("len", lp.len_mm, "mm", "lug length"),
            ("height", lp.height_mm, "mm", "lug height off the shell"),
            ("thk", lp.thk_mm, "mm", "lug thickness"),
            ("hole", *hole_dia_mm, "mm", "hole diameter"),
        ],
    );
    Ok(())
}

fn limpet_coil(doc: &VesselDoc, a: &Attachment, host: &Station, tables: &TableSet, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::LimpetCoil { pipe_nps, schedule, pitch_mm, turns, end_axial_mm, start_angle_deg, hand, half_pipe } = &a.kind else {
        return Err(invalid(a, "not a coil"));
    };
    if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
        return Err(invalid(a, format!("the host `{}` must be a cylinder", host.id)));
    }
    let row = tables.pipe(pipe_nps, schedule).ok_or_else(|| invalid(a, format!("no pipe NPS {pipe_nps} schedule {schedule} in the tables")))?;
    if !row.verified.is_trusted() {
        g.unverified_table = true;
    }
    let (od, wall) = (row.od, row.wall);
    let z0 = axial_z(a, host);
    let n = match (turns, end_axial_mm) {
        (Some(n), _) => *n,
        (None, Some(z1)) => (z1 - z0) / pitch_mm,
        _ => return Err(invalid(a, "give `turns` or `end_axial_mm`")),
    };
    if !(n > 0.0 && n <= 200.0) {
        return Err(invalid(a, format!("{n:.2} turns (at most 200)")));
    }
    if !(*pitch_mm > od) {
        return Err(invalid(a, format!("the pitch {pitch_mm} mm must exceed the pipe's OD {od}")));
    }
    let z1 = z0 + n * pitch_mm;
    if !(z0 - od / 2.0 >= host.z_from - 1e-6 && z1 + od / 2.0 <= host.z_to + 1e-6) {
        return Err(invalid(a, format!("the coil ({z0:.0} … {z1:.0}) runs off its host `{}`", host.id)));
    }
    let ro = host.r_from + host.thickness;
    let r_o = od / 2.0;
    if !(wall > 0.0 && wall < r_o) {
        return Err(invalid(a, format!("the pipe's wall {wall} mm does not fit its OD {od}")));
    }
    // A half pipe sits with its centreline on the shell's outside; a whole pipe touches it.
    let rc = if *half_pipe { ro } else { ro + r_o };
    let ax = vessel_axis(doc.global.orientation);
    let name = body_name(&a.id, "coil");
    let coil = |label: &str, size: f64, op: &str| {
        let mut p = json!({"diameter": 2.0 * rc, "revolutions": n, "pitch": pitch_mm, "section": "circular", "section_size": size,
            "section_position": "center", "base": mul(ax, z0), "axis": ax, "start_angle": format!("{start_angle_deg} deg"),
            "clockwise": *hand == Hand::Lh, "operation": op, "name": label});
        if op == "new" {
            p["body_name"] = json!(name);
        } else {
            p["targets"] = json!([name]);
        }
        CommandCall { id: "solid.coil".into(), params: p }
    };
    let length_at = |r: f64| n * (2.0 * PI * r).det_hypot(*pitch_mm);
    let what = format!("limpet coil NPS {pipe_nps} sch {schedule}{}", if *half_pipe { " half pipe" } else { "" });
    // A whole pipe is the solid rod along its centreline: a hollow section has a hole, which a
    // coil cannot sweep, and cutting the bore along a helix takes the kernel tens of minutes.
    let solid = Part {
        name: name.clone(),
        what: format!("{what} (solid)"),
        calls: vec![coil(&name, od, "new")],
        volume: PI * r_o * r_o * length_at(rc),
        fallback: None,
        copies: 1,
        stock: crate::bom::Stock::Pipe { od, wall, length: length_at(rc), size: Some(format!("NPS {pipe_nps} sch {schedule}")) },
        copy_of: None,
    };
    if *half_pipe {
        // The half pipe itself (Plan-2 D1.6): its half-annulus section, sketched on the plane
        // through the axis at the start angle and swept along the helix. A screw motion keeps
        // volume as a revolution does: V = 2π · turns · (the section's moment about the axis).
        let r_i = r_o - wall;
        let (c, s) = (ro, z0);
        let segs = vec![
            Seg::Line([c, s - r_o], [c, s - r_i]),
            Seg::Arc { c: [c, s], a: [c, s - r_i], b: [c + r_i, s] },
            Seg::Arc { c: [c, s], a: [c + r_i, s], b: [c, s + r_i] },
            Seg::Line([c, s + r_i], [c, s + r_o]),
            Seg::Arc { c: [c, s], a: [c, s + r_o], b: [c + r_o, s] },
            Seg::Arc { c: [c, s], a: [c + r_o, s], b: [c, s - r_o] },
        ];
        let (_, moment) = area_moment(&segs);
        let (ax, u0, _) = frame_at(doc, *start_angle_deg);
        let mut calls = vec![CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": format!("{name} section"), "plane": {"origin": [0.0, 0.0, 0.0], "x_dir": u0, "y_dir": ax}}),
        }];
        calls.extend(segs.iter().map(crate::emit::draw));
        calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
        calls.push(CommandCall {
            id: "solid.coil".into(),
            params: json!({"sketch": format!("{REF}0.sketch"), "revolutions": n, "pitch": pitch_mm, "base": mul(ax, 0.0), "axis": ax,
                "clockwise": *hand == Hand::Lh, "operation": "new", "name": name, "body_name": name}),
        });
        // Split lengthwise, a metre of pipe makes two of half pipe.
        let stock = crate::bom::Stock::Pipe { od, wall, length: length_at(rc) / 2.0, size: Some(format!("NPS {pipe_nps} sch {schedule}")) };
        g.parts.push(Part {
            name: name.clone(),
            what,
            calls,
            volume: 2.0 * PI * n * moment,
            fallback: Some(Box::new(solid)),
            copies: 1,
            stock,
            copy_of: None,
        });
    } else {
        g.warnings.push(format!("`{}`: a whole-pipe coil is modelled as a solid {od} mm rod along its centreline (bore not cut)", a.id));
        g.parts.push(solid);
    }
    push_params(
        doc,
        a,
        g,
        &[
            ("start", z0, "mm", "coil start from the datum"),
            ("pitch", *pitch_mm, "mm", "pitch"),
            ("turns", n, "", "turns"),
            ("coil_d", 2.0 * rc, "mm", "coil centreline diameter"),
            ("length", length_at(rc), "mm", "developed length along the centreline"),
        ],
    );
    Ok(())
}

/// A conventional jacket (Plan-2 D1.6): a shell `gap_mm` outside the host from `axial` for
/// `length_mm`, and a flat closure ring in the gap at each end; three rings, none overlapping.
fn jacket(doc: &VesselDoc, a: &Attachment, host: &Station, g: &mut SupportGeom) -> Result<()> {
    let AttachmentKind::Jacket { gap_mm, thickness_mm, length_mm, closure_thk_mm } = &a.kind else { return Err(invalid(a, "not a jacket")) };
    if !(host.kind == "cylinder" && host.profile == Profile::Straight) {
        return Err(invalid(a, format!("the host `{}` must be a cylinder", host.id)));
    }
    let z0 = axial_z(a, host);
    let z1 = z0 + length_mm;
    if !(z0 >= host.z_from - 1e-6 && z1 <= host.z_to + 1e-6) {
        return Err(invalid(a, format!("the jacket ({z0:.0} … {z1:.0}) runs off its host `{}`", host.id)));
    }
    let tc = closure_thk_mm.unwrap_or(*thickness_mm);
    if !(2.0 * tc < *length_mm) {
        return Err(invalid(a, "the closure rings are thicker than the jacket is long"));
    }
    let ro = host.r_from + host.thickness;
    let rj = ro + gap_mm;
    let (ax, u, _) = frame_at(doc, 0.0);
    g.parts.push(ring(
        &body_name(&a.id, "shell"),
        &format!("jacket shell {thickness_mm} thk"),
        ax,
        u,
        &rect([rj, z0], [rj + thickness_mm, z1]),
        360.0,
    ));
    g.parts.push(ring(&body_name(&a.id, "closure 1"), &format!("jacket closure ring {tc} thk"), ax, u, &rect([ro, z0], [rj, z0 + tc]), 360.0));
    g.parts.push(ring(&body_name(&a.id, "closure 2"), &format!("jacket closure ring {tc} thk"), ax, u, &rect([ro, z1 - tc], [rj, z1]), 360.0));
    push_params(
        doc,
        a,
        g,
        &[
            ("start", z0, "mm", "jacket start from the datum"),
            ("length", *length_mm, "mm", "jacket length"),
            ("id", 2.0 * rj, "mm", "jacket inside diameter"),
            ("thk", *thickness_mm, "mm", "jacket thickness"),
        ],
    );
    Ok(())
}
