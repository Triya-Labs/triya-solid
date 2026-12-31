// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The exchanger's parts that are not stack elements (Plan-2 E1.3, E1.4), handed to the vessel
//! engine through its parts hook (`triya_vessel::ext`): each is a separate body with its
//! closed-form volume, built, measured, weighed and listed like a vessel's supports.
//!
//! - `TB` the tube bundle at its envelope level: a solid cylinder at the OTL between the
//!   tubesheets (two half prisms either side of a longitudinal baffle's lane in F, G and H
//!   shells), and for U-tubes the bends' envelope, a hemisphere of the OTL's radius (every bend
//!   of a full bundle lies in it). At the outline and full levels, every tube instead, with the
//!   baffles (`BF`), tie rods and spacers (`TR`), sealing strips (`SL`) and impingement plates
//!   (`IP`) of [`crate::bundle`] (Plan-2 E2).
//! - `TSD` the inner plates of a double tubesheet.
//! - `PP1`, `PP2` pass partition plates in the front channel and the rear channel or bonnet:
//!   horizontal plates on the layout's pass lanes (front: the odd lanes, rear: the even ones),
//!   or for a four-pass U-bundle a full horizontal plate and a vertical one above it
//!   (quadrants). In a bonnet a plate follows the 2:1 dish (a half ellipse); in an S or T
//!   floating head (`FHP`, E2) the plates run from the floating tubesheet into its dished cover.
//! - `LB` longitudinal baffles: F (from the stationary tubesheet to half a diameter short of the
//!   bundle's end), G (the middle half), H (the middle half of each half).
//! - `FH` the floating head: the floating tubesheet, then by rear head S (split backing ring in
//!   two halves, gasket, cover flange, 2:1 dished cover, studs), T (cover bolted into the
//!   tubesheet), P (tubesheet with a skirt through packing and a gland, skirt flange, cover) or
//!   W (tubesheet in a lantern ring between two packing rings).
//! - `WR` a kettle's weir: the kettle's circle below the weir height, a plate across the axis.
//! - `SS` stacked units' intermediate supports: a plate between the shells at each saddle.
//!
//! All parts sit against the stack's bodies or each other without overlapping them, so measured
//! volumes add up.

use cad_geom::det::DetMath as _;
use std::f64::consts::PI;

use serde_json::json;
use triya_stdlib::TableSet;
use triya_vessel::emit::{CommandCall, Seg};
use triya_vessel::eval::{Resolved, Station};
use triya_vessel::model::{AttachmentKind, VesselDoc};
use triya_vessel::support::{Part, SupportGeom, axial_z, body_name, rect, ring};
use triya_vessel::{Result, VesselError};

use crate::compose::{GASKET_GAP, P_GLAND, P_SKIRT_OUT, WEIR_GAP, ids, w_dims};
use crate::designation::{Front, Rear, Shell};
use crate::model::{FloatingHead, Hx, HxSpec};

type V3 = [f64; 3];
const AXIS: V3 = [1.0, 0.0, 0.0];
const UP: V3 = [0.0, 0.0, 1.0];
const DOWN: V3 = [0.0, 0.0, -1.0];
const SIDE: V3 = [0.0, 1.0, 0.0];

/// The parts hook (`triya_vessel::ext::register_parts`).
pub fn hook(doc: &VesselDoc, r: &Resolved, _tables: &TableSet) -> Result<(Vec<SupportGeom>, Vec<String>)> {
    let Some(read) = HxSpec::of(doc) else { return Ok((Vec::new(), Vec::new())) };
    let (d, spec) = read.map_err(|e| VesselError::Invalid(e.to_string()))?;
    let hx = spec.resolve(d).map_err(|e| VesselError::Invalid(e.to_string()))?;
    parts(doc, r, &hx)
}

fn missing(id: &str) -> VesselError {
    VesselError::Invalid(format!("exchanger: the stack has no element `{id}` (hx.set composes it again)"))
}

struct Ctx<'a> {
    doc: &'a VesselDoc,
    r: &'a Resolved,
    hx: &'a Hx,
}

impl Ctx<'_> {
    fn st(&self, id: &str) -> Result<&Station> {
        self.r.station(id).ok_or_else(|| missing(id))
    }

    fn has(&self, id: &str) -> bool {
        self.r.station(id).is_some()
    }

    /// A part id not taken by an element or attachment of the document.
    fn pid(&self, base: &str) -> String {
        let taken = |s: &str| self.doc.elements.iter().any(|e| e.id == s) || self.doc.attachments.iter().any(|a| a.id == s);
        if taken(base) { format!("HX-{base}") } else { base.to_string() }
    }

    fn geom(&self, base: &str, kind: &'static str, host: &str) -> SupportGeom {
        SupportGeom {
            id: self.pid(base),
            kind,
            host: host.into(),
            parts: Vec::new(),
            params: Vec::new(),
            warnings: Vec::new(),
            unverified_table: false,
        }
    }
}

/// Every part of the exchanger `hx` on the resolved stack.
pub fn parts(doc: &VesselDoc, r: &Resolved, hx: &Hx) -> Result<(Vec<SupportGeom>, Vec<String>)> {
    let c = Ctx { doc, r, hx };
    let mut out = Vec::new();
    let mut pending = Vec::new();
    let ts1 = c.st(ids::TUBESHEET)?;
    let (z0, zi) = (ts1.z_from, ts1.z_to);
    let rs = hx.id / 2.0;
    let rear = hx.d.rear;
    // Where the bundle runs: from the stationary tubesheet (or its inner plate) to the rear
    // tubesheet, the floating tubesheet or the bends.
    let mut za = zi;
    let mut zb = match rear {
        Rear::L | Rear::M | Rear::N => c.st(ids::REAR_TUBESHEET)?.z_from,
        Rear::U => z0 + hx.l,
        Rear::S | Rear::T | Rear::P => z0 + hx.l - hx.fts,
        Rear::W => z0 + hx.l - w_dims(hx).1,
    };
    // Double tubesheets: an inner plate a gap inside each fixed tubesheet.
    if let Some(gap) = hx.double_gap {
        let mut g = c.geom("TSD", "hx_double_tubesheet", ids::TUBESHEET);
        let r_in = rs - 1.0;
        g.parts.push(disc(&body_name(&g.id, "front inner tubesheet"), "inner tubesheet (double)", r_in, zi + gap, hx.ts));
        za = zi + gap + hx.ts;
        if rear.fixed() {
            g.parts.push(disc(&body_name(&g.id, "rear inner tubesheet"), "inner tubesheet (double)", r_in, zb - gap - hx.ts, hx.ts));
            zb -= gap + hx.ts;
        }
        out.push(g);
    }
    if !(zb - za > 10.0) {
        return Err(VesselError::Invalid("exchanger: the bundle has no length between its tubesheets".into()));
    }
    // The bundle's envelope.
    let ro = hx.otl / 2.0;
    let mut tb = c.geom("TB", "hx_bundle", ids::TUBESHEET);
    let lane = matches!(hx.d.shell, Shell::F | Shell::G | Shell::H);
    if lane {
        let half = hx.pp / 2.0;
        for (label, sign) in [("upper half", 1.0), ("lower half", -1.0)] {
            let segs = segment(ro, half, sign);
            tb.parts.push(triya_vessel::support::plate(
                &body_name(&tb.id, &format!("envelope {label}")),
                &format!("tube bundle envelope, OTL {:.0} ({label})", hx.otl),
                [za, 0.0, 0.0],
                SIDE,
                UP,
                &segs,
                zb - za,
                false,
            ));
        }
    } else {
        tb.parts.push(disc(&body_name(&tb.id, "envelope"), &format!("tube bundle envelope, OTL {:.0}", hx.otl), ro, za, zb - za));
    }
    if rear == Rear::U {
        // Every bend lies in the hemisphere of the OTL's radius about the bends' centre.
        let segs =
            vec![Seg::Line([0.0, zb], [ro, zb]), Seg::Arc { c: [0.0, zb], a: [ro, zb], b: [0.0, zb + ro] }, Seg::Line([0.0, zb + ro], [0.0, zb])];
        tb.parts.push(ring(&body_name(&tb.id, "U-bends"), &format!("U-bend envelope, R {ro:.0}"), AXIS, UP, &segs, 360.0));
    }
    // The bundle's tubes (at its level of detail), baffles, tie rods, strips and impingement
    // plates (Plan-2 E2); at envelope level the tubes are the envelope above.
    let b = crate::bundle::resolve(hx, doc, r).map_err(|e| VesselError::Invalid(e.to_string()))?;
    // The inner tubesheets of a double tubesheet (the only parts so far) get the tubes' holes.
    if let Some(gap) = hx.double_gap {
        for (p, z) in out.iter_mut().flat_map(|g: &mut SupportGeom| &mut g.parts).zip([zi + gap, zb]) {
            crate::bundle::drill_tubesheet(&b, p, z, hx.ts);
        }
    }
    pending.extend(b.warnings.iter().map(|w| format!("{}: {w}", hx.d)));
    out.extend(crate::bundle::parts(&b, &|s: &str| c.pid(s), tb));
    // Pass partitions.
    let (front_plates, rear_plates) = partitions(hx);
    if !front_plates.is_empty() {
        let mut g = c.geom("PP1", "hx_pass_partition", ids::CHANNEL);
        let (zc, dish) = front_end(&c)?;
        for (k, p) in front_plates.iter().enumerate() {
            g.parts.push(partition(&body_name(&g.id, &format!("plate {}", k + 1)), *p, rs, hx.pp, zc, z0, dish, -1.0));
        }
        out.push(g);
    }
    if !rear_plates.is_empty() {
        match rear {
            Rear::L | Rear::N | Rear::M | Rear::W => {
                let from = if rear == Rear::W { z0 + hx.l } else { c.st(ids::REAR_TUBESHEET)?.z_to };
                let (to, dish) = if rear == Rear::M {
                    let h = c.st(ids::REAR_BONNET_HEAD)?;
                    (h.tl.unwrap_or(h.z_from), Some(hx.id / 4.0))
                } else {
                    (c.st(ids::REAR_COVER)?.z_from, None)
                };
                let mut g = c.geom("PP2", "hx_pass_partition", ids::REAR_CHANNEL);
                for (k, p) in rear_plates.iter().enumerate() {
                    g.parts.push(partition(&body_name(&g.id, &format!("plate {}", k + 1)), *p, rs, hx.pp, from, to, dish, 1.0));
                }
                out.push(g);
            }
            // In a floating head: from the floating tubesheet's outer face through the flange's
            // bore into the 2:1 dished cover (Plan-2 E2).
            Rear::S | Rear::T | Rear::P => match hx.fh {
                Some(fh) => {
                    let from = zb + fh.t_ts;
                    let rim = match rear {
                        Rear::P => c.st(ids::SHELL_REAR_FLANGE)?.z_to + P_GLAND + P_SKIRT_OUT + GASKET_GAP + fh.t_flange,
                        _ => from + GASKET_GAP + fh.t_flange,
                    };
                    let mut g = c.geom("FHP", "hx_pass_partition", ids::SHELL);
                    for (k, p) in rear_plates.iter().enumerate() {
                        g.parts.push(partition(
                            &body_name(&g.id, &format!("plate {}", k + 1)),
                            *p,
                            fh.r_dish,
                            hx.pp,
                            from,
                            rim,
                            Some(fh.r_dish / 2.0),
                            1.0,
                        ));
                    }
                    out.push(g);
                }
                None => pending.push(format!("{}: the floating head has no geometry for its pass partitions", hx.d)),
            },
            _ => pending.push(format!("{}: pass partitions in the rear head ({} passes) are not modelled", hx.d, hx.tubes.passes)),
        }
    }
    // Longitudinal baffles.
    let runs: Vec<(f64, f64)> = match hx.d.shell {
        Shell::F => vec![(za, zb - 0.5 * hx.id)],
        Shell::G => {
            let (m, h) = ((za + zb) / 2.0, (zb - za) / 4.0);
            vec![(m - h, m + h)]
        }
        Shell::H => {
            let q = (zb - za) / 4.0;
            vec![(za + q - q / 2.0, za + q + q / 2.0), (za + 3.0 * q - q / 2.0, za + 3.0 * q + q / 2.0)]
        }
        _ => Vec::new(),
    };
    if !runs.is_empty() {
        let mut g = c.geom("LB", "hx_longitudinal_baffle", ids::SHELL);
        let a = (rs * rs - (hx.pp / 2.0).det_powi(2)).sqrt();
        for (k, (from, to)) in runs.iter().enumerate() {
            if !(to - from > 10.0) {
                return Err(VesselError::Invalid("exchanger: the tubes are too short for the longitudinal baffle".into()));
            }
            g.parts.push(triya_vessel::support::plate(
                &body_name(&g.id, &format!("plate {}", k + 1)),
                &format!("longitudinal baffle {:.0} thk", hx.pp),
                [0.0, 0.0, -hx.pp / 2.0],
                AXIS,
                SIDE,
                &rect([*from, -a], [*to, a]),
                hx.pp,
                false,
            ));
        }
        out.push(g);
    }
    // The floating head.
    if let Some(fh) = hx.fh {
        let mut g = floating_head(&c, &fh, zb)?;
        // Its tubesheet is the first part of every kind, from `zb` to the tubes' far end.
        if let Some(p) = g.parts.first_mut() {
            crate::bundle::drill_tubesheet(&b, p, zb, z0 + hx.l - zb);
        }
        out.push(g);
    }
    // A kettle's weir.
    if let (Some(k), Some(w)) = (hx.kettle_id, hx.weir) {
        let ks = c.st(ids::KETTLE_SHELL)?;
        let head_end = match (rear, hx.fh) {
            (Rear::U, _) => z0 + hx.l + ro,
            (_, Some(fh)) => zb + fh.t_ts + GASKET_GAP + fh.t_flange + fh.r_dish / 2.0 + fh.t_dish,
            _ => zb,
        };
        let zw = head_end + WEIR_GAP;
        if !(zw >= ks.z_from && zw + hx.pp <= ks.z_to) {
            return Err(VesselError::Invalid("exchanger: the weir does not fall in the kettle's shell".into()));
        }
        let rk = k / 2.0;
        let lift = ks.axis_offset[2];
        let chord = -(rs) + w;
        let mut g = c.geom("WR", "hx_weir", ids::KETTLE_SHELL);
        g.parts.push(triya_vessel::support::plate(
            &body_name(&g.id, "plate"),
            &format!("weir {:.0} high, {:.0} thk", w, hx.pp),
            [zw, 0.0, 0.0],
            SIDE,
            UP,
            &circle_below(rk, lift, chord),
            hx.pp,
            false,
        ));
        out.push(g);
    }
    // Stacked units: a plate between the shells at each saddle.
    if let Some((units, sp)) = hx.stacked {
        let ro_shell = rs + hx.t;
        let w = 0.4 * ro_shell;
        let mut g = c.geom("SS", "hx_stack_support", ids::SHELL);
        for a in &doc.attachments {
            if !matches!(a.kind, AttachmentKind::Saddle { .. }) {
                continue;
            }
            let Some(host) = r.station(&a.host) else { continue };
            let z = axial_z(a, host);
            for j in 1..units {
                let (low, high) = (f64::from(j - 1) * sp, f64::from(j) * sp);
                let y = (ro_shell * ro_shell - w * w).sqrt();
                let segs = vec![
                    Seg::Line([-w, high - y], [-w, low + y]),
                    Seg::Arc { c: [0.0, low], a: [-w, low + y], b: [w, low + y] },
                    Seg::Line([w, low + y], [w, high - y]),
                    Seg::Arc { c: [0.0, high], a: [w, high - y], b: [-w, high - y] },
                ];
                g.parts.push(triya_vessel::support::plate(
                    &body_name(&g.id, &format!("{} unit {}", a.id, j + 1)),
                    "intermediate support plate 20 thk",
                    [z, 0.0, 0.0],
                    SIDE,
                    UP,
                    &segs,
                    20.0,
                    true,
                ));
            }
        }
        if !g.parts.is_empty() {
            out.push(g);
        }
    }
    for g in &out {
        if g.parts.len() > triya_vessel::support::MAX_PARTS {
            return Err(VesselError::Invalid(format!("exchanger part `{}`: too many bodies", g.id)));
        }
    }
    Ok((out, pending))
}

/// A solid disc about the axis: radius `r`, from `z` for `len`.
fn disc(name: &str, what: &str, r: f64, z: f64, len: f64) -> Part {
    ring(name, what, AXIS, UP, &rect([0.0, z], [r, z + len]), 360.0)
}

/// An annulus about the axis.
fn annulus(name: &str, what: &str, r0: f64, r1: f64, z: f64, len: f64) -> Part {
    ring(name, what, AXIS, UP, &rect([r0, z], [r1, z + len]), 360.0)
}

/// The circle of radius `r` beyond the chord `half` from its centre, on the `sign` side (a
/// circular segment), in the plane's (lateral, up) coordinates.
fn segment(r: f64, half: f64, sign: f64) -> Vec<Seg> {
    let w = (r * r - half * half).max(0.0).sqrt();
    let (a, b) = ([w, sign * half], [-w, sign * half]);
    vec![Seg::Line(b, a), Seg::Arc { c: [0.0, 0.0], a, b }]
}

/// The part of the circle (radius `r`, centre `(0, lift)`) below the line `up = chord`.
fn circle_below(r: f64, lift: f64, chord: f64) -> Vec<Seg> {
    let dy = chord - lift;
    let w = (r * r - dy * dy).max(0.0).sqrt();
    let (p1, p2) = ([-w, chord], [w, chord]);
    let c = [0.0, lift];
    if dy <= 0.0 {
        vec![Seg::Line(p1, p2), Seg::Arc { c, a: p2, b: p1 }]
    } else {
        let bottom = [0.0, lift - r];
        vec![Seg::Line(p1, p2), Seg::Arc { c, a: p2, b: bottom }, Seg::Arc { c, a: bottom, b: p1 }]
    }
}

/// A pass partition plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plate {
    /// Horizontal, centred `y` above the axis (across the whole channel).
    Horizontal(f64),
    /// Vertical in the upper half (above a centre horizontal plate).
    VerticalUpper,
}

/// The front and rear channels' plates for the tube passes.
pub fn partitions(hx: &Hx) -> (Vec<Plate>, Vec<Plate>) {
    let n = hx.tubes.passes;
    let r = hx.id / 2.0;
    if hx.d.rear == Rear::U && n == 4 {
        return (vec![Plate::Horizontal(0.0), Plate::VerticalUpper], Vec::new());
    }
    let _ = r;
    // On the layout's pass lanes (equal-area bands of the OTL, Plan-2 E2.1), top to bottom.
    let lanes = crate::bundle::pass_lanes(hx);
    let at = |k: u32| Plate::Horizontal(lanes.get(k as usize - 1).copied().unwrap_or(0.0));
    let front = (1..n).filter(|k| k % 2 == 1).map(at).collect();
    let rear = (1..n).filter(|k| k % 2 == 0).map(at).collect();
    (front, rear)
}

/// Where the front channel's plates end toward the front, and the bonnet dish's depth.
fn front_end(c: &Ctx) -> Result<(f64, Option<f64>)> {
    match c.hx.d.front {
        Front::B => {
            let h = c.st(ids::BONNET_HEAD)?;
            Ok((h.tl.unwrap_or(h.z_to), Some(c.hx.id / 4.0)))
        }
        _ => Ok((c.st(ids::FRONT_COVER)?.z_to, None)),
    }
}

/// A pass partition plate in a channel of inside radius `r` from `zc` to `zt` (`zc` the end
/// toward a bonnet's dish, of depth `dish`, which runs `dir` along the axis from `zc`).
#[allow(clippy::too_many_arguments)]
fn partition(name: &str, p: Plate, r: f64, t: f64, za: f64, zt: f64, dish: Option<f64>, dir: f64) -> Part {
    let (zc, zf) = if dir < 0.0 { (za, zt) } else { (zt, za) };
    match p {
        Plate::Horizontal(y) => {
            let y_out = y.abs() + t / 2.0;
            let a = (r * r - y_out * y_out).max(0.0).sqrt();
            let mut segs = vec![Seg::Line([zc, -a], [zf, -a]), Seg::Line([zf, -a], [zf, a]), Seg::Line([zf, a], [zc, a])];
            match dish {
                // The plate follows the 2:1 dish: a half ellipse of semi-axes a (across) and
                // h·a/r (along) at the plate's outer face.
                Some(h) => {
                    let b = h * a / r;
                    let e = zc + dir * b;
                    segs.push(Seg::QuarterEllipse { a: [zc, a], b: [e, 0.0], apex: [e, a] });
                    segs.push(Seg::QuarterEllipse { a: [e, 0.0], b: [zc, -a], apex: [e, -a] });
                }
                None => segs.push(Seg::Line([zc, a], [zc, -a])),
            }
            let what = format!("pass partition plate {t:.0} thk");
            triya_vessel::support::plate(name, &what, [0.0, 0.0, y - t / 2.0], AXIS, SIDE, &segs, t, false)
        }
        Plate::VerticalUpper => {
            let top = (r * r - (t / 2.0) * (t / 2.0)).max(0.0).sqrt();
            let (lo, hi) = (zc.min(zf), zc.max(zf));
            let segs = rect([lo, t / 2.0], [hi, top]);
            let what = format!("pass partition plate {t:.0} thk");
            triya_vessel::support::plate(name, &what, [0.0, 0.0, 0.0], AXIS, UP, &segs, t, true)
        }
    }
}

/// The first bolt's position on a circle of radius `r` at axial `z` (half a pitch from +Y,
/// toward +Z), and the azimuth step.
fn bolt_at(r: f64, n: u32, z: f64, k: u32) -> V3 {
    let step = 2.0 * PI / f64::from(n.max(1));
    let a = step * (f64::from(k) + 0.5);
    [z, r * a.det_cos(), r * a.det_sin()]
}

/// `n` holes of diameter `hole` on radius `rb` through `part` (axial `z` … `z + len`): one cut,
/// patterned about the axis.
fn drill(part: &mut Part, rb: f64, n: u32, hole: f64, z: f64, len: f64) {
    let cut = format!("{} holes", part.name);
    part.calls.push(CommandCall {
        id: "solid.cylinder".into(),
        params: json!({"radius": hole / 2.0, "height": len + 2.0, "base": bolt_at(rb, n, z - 1.0, 0), "axis": AXIS, "operation": "cut",
            "targets": [part.name], "name": cut}),
    });
    if n > 1 {
        part.calls.push(CommandCall {
            id: "solid.pattern.circular".into(),
            params: json!({"features": [cut], "axis": "X", "count": n, "name": format!("{} pattern", part.name)}),
        });
    }
    part.volume -= f64::from(n) * PI * hole * hole / 4.0 * len;
}

/// The 2:1 dished cover: inside radius `r`, wall `t`, from its rim at `z` toward +axis.
fn dish(name: &str, r: f64, t: f64, z: f64) -> Part {
    let h = r / 2.0;
    let segs = vec![
        Seg::Line([r, z], [r + t, z]),
        Seg::QuarterEllipse { a: [r + t, z], b: [0.0, z + h + t], apex: [r + t, z + h + t] },
        Seg::Line([0.0, z + h + t], [0.0, z + h]),
        Seg::QuarterEllipse { a: [0.0, z + h], b: [r, z], apex: [r, z + h] },
    ];
    ring(name, &format!("floating head cover, 2:1 dish, ID {:.0} x {t:.0}", 2.0 * r), AXIS, UP, &segs, 360.0)
}

/// Studs round the floating head: `n` of diameter `d` on radius `rb` from `z0` to `z1` (one stud
/// diameter past each end), patterned.
fn studs(name: &str, fh: &FloatingHead, z0: f64, z1: f64) -> Part {
    let (s0, s1) = (z0 - fh.d, z1 + fh.d);
    let mut p = triya_vessel::detail::stud(name, fh.d, bolt_at(fh.r_bc, fh.n, s0, 0), AXIS, s1 - s0);
    triya_vessel::detail::pattern(&mut p, [0.0; 3], AXIS, fh.n);
    p
}

fn floating_head(c: &Ctx, fh: &FloatingHead, zf: f64) -> Result<SupportGeom> {
    let hx = c.hx;
    let mut g = c.geom("FH", "hx_floating_head", ids::SHELL);
    let name = |p: &str| body_name(&g.id, p);
    let mut parts = Vec::new();
    match hx.d.rear {
        Rear::S => {
            parts.push(disc(
                &name("floating tubesheet"),
                &format!("floating tubesheet OD {:.0} x {:.0}", 2.0 * fh.r_ts, fh.t_ts),
                fh.r_ts,
                zf,
                fh.t_ts,
            ));
            // The split backing ring: two halves, top and bottom, each with half the holes.
            for (label, radial, k0) in [("backing ring top", UP, 0), ("backing ring bottom", DOWN, fh.n / 2)] {
                let mut p = ring(
                    &name(label),
                    &format!("split backing ring half, {:.0}/{:.0} x {:.0}", 2.0 * fh.r_ring_in, 2.0 * fh.r_flange, fh.t_ring),
                    AXIS,
                    radial,
                    &rect([fh.r_ring_in, zf - fh.t_ring], [fh.r_flange, zf]),
                    180.0,
                );
                for k in k0..k0 + fh.n / 2 {
                    let at = bolt_at(fh.r_bc, fh.n, zf - fh.t_ring - 1.0, k);
                    p.calls.push(CommandCall {
                        id: "solid.cylinder".into(),
                        params: json!({"radius": fh.hole / 2.0, "height": fh.t_ring + 2.0, "base": at, "axis": AXIS, "operation": "cut",
                            "targets": [p.name], "name": format!("{} hole {}", p.name, k + 1)}),
                    });
                    p.volume -= PI * fh.hole * fh.hole / 4.0 * fh.t_ring;
                }
                parts.push(p);
            }
            let zg = zf + fh.t_ts;
            parts.push(annulus(&name("gasket"), "floating head gasket, flat", fh.r_dish, fh.r_ts - 5.0, zg, GASKET_GAP));
            let zfl = zg + GASKET_GAP;
            let mut fl = annulus(
                &name("cover flange"),
                &format!("floating head flange, OD {:.0} x {:.0}", 2.0 * fh.r_flange, fh.t_flange),
                fh.r_dish,
                fh.r_flange,
                zfl,
                fh.t_flange,
            );
            drill(&mut fl, fh.r_bc, fh.n, fh.hole, zfl, fh.t_flange);
            parts.push(fl);
            let zd = zfl + fh.t_flange;
            parts.push(dish(&name("cover"), fh.r_dish, fh.t_dish, zd));
            parts.push(studs(&name("stud"), fh, zf - fh.t_ring, zd));
        }
        Rear::T => {
            let mut ts =
                disc(&name("floating tubesheet"), &format!("floating tubesheet OD {:.0} x {:.0}", 2.0 * fh.r_ts, fh.t_ts), fh.r_ts, zf, fh.t_ts);
            drill(&mut ts, fh.r_bc, fh.n, fh.hole, zf, fh.t_ts);
            parts.push(ts);
            let zg = zf + fh.t_ts;
            parts.push(annulus(&name("gasket"), "floating head gasket, flat", fh.r_dish, fh.r_bc - fh.hole / 2.0 - 2.0, zg, GASKET_GAP));
            let zfl = zg + GASKET_GAP;
            let mut fl = annulus(
                &name("cover flange"),
                &format!("floating head flange, OD {:.0} x {:.0}", 2.0 * fh.r_flange, fh.t_flange),
                fh.r_dish,
                fh.r_flange,
                zfl,
                fh.t_flange,
            );
            drill(&mut fl, fh.r_bc, fh.n, fh.hole, zfl, fh.t_flange);
            parts.push(fl);
            let zd = zfl + fh.t_flange;
            parts.push(dish(&name("cover"), fh.r_dish, fh.t_dish, zd));
            parts.push(studs(&name("stud"), fh, zf, zd));
        }
        Rear::P => {
            let sf = c.st(ids::SHELL_REAR_FLANGE)?;
            let face = sf.z_to;
            let ring_t = hx.girth.thickness_mm;
            let skirt_end = face + P_GLAND + P_SKIRT_OUT;
            parts.push(disc(
                &name("floating tubesheet"),
                &format!("floating tubesheet OD {:.0} x {:.0}", 2.0 * fh.r_ts, fh.t_ts),
                fh.r_ts,
                zf,
                fh.t_ts,
            ));
            parts.push(annulus(
                &name("skirt"),
                &format!("floating tubesheet skirt OD {:.0} x {:.0}", 2.0 * fh.r_ts, fh.t_dish),
                fh.r_ts - fh.t_dish,
                fh.r_ts,
                zf + fh.t_ts,
                skirt_end - zf - fh.t_ts,
            ));
            parts.push(annulus(&name("packing"), "packing rings", fh.r_ts, hx.id / 2.0, face - ring_t, ring_t));
            let gland_out = hx.girth.bolt_circle_mm / 2.0 - hx.girth.bolt_hole_mm / 2.0 - 3.0;
            parts.push(annulus(&name("gland"), "packing gland follower", fh.r_ts, gland_out, face, P_GLAND));
            let mut sk = annulus(
                &name("skirt flange"),
                &format!("skirt flange (split ring) OD {:.0} x {:.0}", 2.0 * fh.r_flange, fh.t_flange),
                fh.r_ts,
                fh.r_flange,
                skirt_end - fh.t_flange,
                fh.t_flange,
            );
            drill(&mut sk, fh.r_bc, fh.n, fh.hole, skirt_end - fh.t_flange, fh.t_flange);
            parts.push(sk);
            parts.push(annulus(&name("gasket"), "floating head gasket, flat", fh.r_dish, fh.r_bc - fh.hole / 2.0 - 2.0, skirt_end, GASKET_GAP));
            let zfl = skirt_end + GASKET_GAP;
            let mut fl = annulus(
                &name("cover flange"),
                &format!("floating head flange, OD {:.0} x {:.0}", 2.0 * fh.r_flange, fh.t_flange),
                fh.r_dish,
                fh.r_flange,
                zfl,
                fh.t_flange,
            );
            drill(&mut fl, fh.r_bc, fh.n, fh.hole, zfl, fh.t_flange);
            parts.push(fl);
            let zd = zfl + fh.t_flange;
            parts.push(dish(&name("cover"), fh.r_dish, fh.t_dish, zd));
            parts.push(studs(&name("stud"), fh, skirt_end - fh.t_flange, zd));
        }
        Rear::W => {
            let (gw, tw) = w_dims(hx);
            let sf = c.st(ids::SHELL_REAR_FLANGE)?;
            let gs = sf.z_to - gw;
            let r_out = hx.girth.bolt_circle_mm / 2.0 - hx.girth.bolt_hole_mm / 2.0 - 3.0;
            parts.push(disc(&name("floating tubesheet"), &format!("floating tubesheet OD {:.0} x {tw:.0}", 2.0 * fh.r_ts), fh.r_ts, zf, tw));
            parts.push(annulus(&name("packing front"), "packing ring", fh.r_ts, r_out, gs, gw / 4.0));
            parts.push(annulus(&name("lantern ring"), "lantern ring", fh.r_ts, r_out, gs + gw / 4.0, gw / 2.0));
            parts.push(annulus(&name("packing rear"), "packing ring", fh.r_ts, r_out, gs + 3.0 * gw / 4.0, gw / 4.0));
        }
        _ => {}
    }
    if !c.has(ids::SHELL) {
        g.host = ids::TUBESHEET.into();
    }
    g.parts = parts;
    Ok(g)
}

/// Body-name prefixes that are not copied into stacked units (their saddles: the units above
/// sit on intermediate supports instead).
pub fn not_stacked(doc: &VesselDoc) -> Vec<String> {
    let mut out: Vec<String> =
        doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Saddle { .. })).map(|a| format!("Vessel {} ", a.id)).collect();
    out.push("Vessel SS ".into());
    out.push("Vessel HX-SS ".into());
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use triya_vessel::support::polygon;

    #[test]
    fn segments_and_partitions() {
        let (a, _) = triya_vessel::support::area_moment(&segment(100.0, 5.0, 1.0));
        let exact = 100.0f64 * 100.0 * (5.0f64 / 100.0).det_acos() - 5.0 * (100.0f64 * 100.0 - 25.0).sqrt();
        assert!((a - exact).abs() / exact < 1e-5, "{a} {exact}");
        let (a, _) = triya_vessel::support::area_moment(&circle_below(500.0, 200.0, 0.0));
        // Below a chord 200 under the centre: the minor segment of height 300.
        let d: f64 = 200.0;
        let exact = 500.0f64 * 500.0 * (d / 500.0).det_acos() - d * (500.0f64 * 500.0 - d * d).sqrt();
        assert!((a - exact).abs() / exact < 1e-5, "{a} {exact}");
        let (a, _) = triya_vessel::support::area_moment(&circle_below(500.0, -200.0, 0.0));
        let exact = PI * 500.0 * 500.0 - exact;
        assert!((a - exact).abs() / exact < 1e-5, "{a} {exact}");
        let _ = polygon(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    }
}
