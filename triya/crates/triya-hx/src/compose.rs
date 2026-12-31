// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! An exchanger as a vessel document: the pressure parts as the vessel engine's own elements,
//! in stack order from the front (Plan-2 E1.2, E1.4), plus default nozzles and saddles.
//!
//! The stack runs along +X from the front head's outer face. Every axisymmetric pressure part
//! is an ordinary element, so the vessel engine builds, measures, weighs and draws it:
//! - channels, shells, kettle shells and shell covers are `cylinder`s; bonnets and shell-cover
//!   ends are 2:1 `head`s; channel covers and the D closure plate are `flat_cover`s;
//! - girth flanges are `body_flange`s with explicit, derived dimensions (`rules::girth_flange`),
//!   each with its flat gasket and studs;
//! - a **tubesheet** is a `flat_cover` in the middle of the stack: `bolted` (out to the flange
//!   next to it and drilled like it: a tubesheet extended as a flange, or clamped between the
//!   channel and shell flanges with the studs through it) or welded (out to the shell's OD);
//! - a kettle's port-to-shell transition is an eccentric `cone` (flat side at the bottom);
//! - an expansion joint is three elements (flanged and flued: two toriconical flues with
//!   knuckles and an outer ring) or V-shaped `cone` pairs (bellows, simplified).
//!
//! What is not axisymmetric or sits inside (bundle, floating head, pass partitions, baffles,
//! weir, lantern ring, intermediate supports) comes from [`crate::parts`].
//!
//! Element ids name the part's role (`FC`, `FCH`, `TS1`, `SH`, …, table in
//! `triya/docs/exchanger-model.md`); [`crate::parts`] finds the stations by them, so they are
//! kept when the exchanger changes (`hx.set` composes again).

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};

use crate::designation::{Front, Rear, Shell};
use crate::model::{Hx, JointKind};
use crate::{HxError, Result};

/// Axial gap at a gasketed girth joint (mm).
pub const GASKET_GAP: f64 = 3.0;
/// Straight flange on the 2:1 heads (mm).
pub const HEAD_SF: f64 = 40.0;
/// Free space past the bundle inside a closed end (mm).
pub const END_ROOM: f64 = 75.0;
/// The W lantern ring's axial width (mm).
pub const LANTERN_GAP: f64 = 60.0;
/// A kettle's port length (at least, mm) and its room past the weir.
pub const KETTLE_PORT: f64 = 300.0;
pub const KETTLE_ROOM: f64 = 400.0;
/// The weir's distance past the bundle.
pub const WEIR_GAP: f64 = 150.0;
/// A P head's skirt inside the shell, and outside the packing.
pub const P_SKIRT_IN: f64 = 100.0;
pub const P_GLAND: f64 = 30.0;
pub const P_SKIRT_OUT: f64 = 150.0;

/// Element ids by role.
pub mod ids {
    pub const FRONT_COVER: &str = "FC";
    pub const FRONT_COVER_FLANGE: &str = "FCF";
    pub const CHANNEL: &str = "FCH";
    pub const BONNET_HEAD: &str = "FBH";
    pub const CHANNEL_FLANGE: &str = "FTF";
    pub const TUBESHEET: &str = "TS1";
    pub const SHELL_FRONT_FLANGE: &str = "SF1";
    pub const SHELL: &str = "SH";
    pub const SHELL_A: &str = "SH1";
    pub const SHELL_B: &str = "SH2";
    pub const KETTLE_CONE: &str = "KC";
    pub const KETTLE_SHELL: &str = "KS";
    pub const KETTLE_HEAD: &str = "KH";
    pub const SHELL_HEAD: &str = "SHH";
    pub const SHELL_REAR_FLANGE: &str = "SF2";
    pub const COVER_FLANGE: &str = "SCF";
    pub const SHELL_COVER: &str = "SC";
    pub const SHELL_COVER_HEAD: &str = "SCH";
    pub const REAR_TUBESHEET: &str = "TS2";
    pub const REAR_CHANNEL_FLANGE: &str = "RTF";
    pub const REAR_CHANNEL: &str = "RCH";
    pub const REAR_COVER_FLANGE: &str = "RCF";
    pub const REAR_COVER: &str = "RC";
    pub const REAR_BONNET_HEAD: &str = "RBH";
    /// The expansion joint's elements are `EJ1`, `EJ2`, ….
    pub const JOINT_PREFIX: &str = "EJ";
}

/// The W floating tubesheet: the lantern gap and the plate's thickness (it projects 30 mm into
/// the flange bores on both sides).
pub fn w_dims(hx: &Hx) -> (f64, f64) {
    (LANTERN_GAP, hx.fts.max(LANTERN_GAP + 60.0))
}

/// Where things are along the stack (mm from its front).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The stationary tubesheet's outer (channel-side) face.
    pub z0: f64,
    /// The shell's first and last axial position (the cylinders, joint included).
    pub shell_from: f64,
    pub shell_to: f64,
    /// The floating tubesheet's front face (P, S, T, W) or the bends' tangent (U).
    pub bundle_end: f64,
    /// The far end of the floating head (P, S, T) or of the bends (U).
    pub head_end: f64,
}

struct Stack {
    els: Vec<Value>,
    z: f64,
}

impl Stack {
    fn push(&mut self, v: Value, len: f64) {
        self.els.push(v);
        self.z += len;
    }
}

fn flange_len(f: &triya_vessel::model::FlangeDims, gap: f64) -> f64 {
    f.hub_len_mm + f.thickness_mm + gap
}

fn flange(id: &str, d: f64, t: f64, dims: &triya_vessel::model::FlangeDims, gap: f64, gasket: bool, bolts: bool, what: &str) -> Value {
    let mut v = json!({"id": id, "kind": "body_flange", "diameter_mm": d, "thickness_mm": t, "explicit": dims, "gasket_gap_mm": gap,
        "description": what});
    if gasket {
        v["gasket"] = json!({"kind": "flat"});
    }
    if bolts {
        v["bolting"] = json!({});
    }
    v
}

fn cylinder(id: &str, d: f64, t: f64, len: f64, what: &str) -> Value {
    json!({"id": id, "kind": "cylinder", "diameter_mm": d, "thickness_mm": t, "length_mm": len, "description": what})
}

fn head(id: &str, d: f64, t: f64, what: &str) -> Value {
    json!({"id": id, "kind": "head", "preset": "ellipsoidal_2_1", "diameter_mm": d, "thickness_mm": t, "straight_flange_mm": HEAD_SF,
        "description": what})
}

fn head_len(d: f64) -> f64 {
    HEAD_SF + d / 4.0
}

fn plate(id: &str, d: f64, t: f64, bolted: bool, what: &str) -> Value {
    json!({"id": id, "kind": "flat_cover", "bolted": bolted, "diameter_mm": d, "thickness_mm": t, "description": what})
}

/// A flanged-and-flued flue's axial length for a radial rise `h` with knuckles `k` (inside
/// radii) at a half-apex angle of 75°: the straight line tangent to both knuckles.
pub fn flue_length(h: f64, k: f64) -> f64 {
    let a = 75f64.to_radians();
    ((h - 2.0 * k) * a.det_cos() + 2.0 * k) / a.det_sin()
}

/// The knuckle radius of a flanged-and-flued joint of height `h` and wall `t`.
pub fn flue_knuckle(h: f64, t: f64) -> f64 {
    (3.0 * t).min((h - 10.0) / 2.0)
}

/// The expansion joint's elements and their total length.
fn joint(hx: &Hx) -> (Vec<Value>, f64) {
    let Some((kind, h, n, tj)) = hx.joint else { return (Vec::new(), 0.0) };
    let (d, big) = (hx.id, hx.id + 2.0 * h);
    let mut out = Vec::new();
    let mut len = 0.0;
    let mut k = 0;
    let mut next = || {
        k += 1;
        format!("{}{k}", ids::JOINT_PREFIX)
    };
    match kind {
        JointKind::FlangedFlued => {
            let kn = flue_knuckle(h, tj);
            let a = rules_round(flue_length(h, kn));
            let w = h.max(100.0);
            for (i, v) in [
                json!({"kind": "cone", "length_mm": a, "diameter_small_mm": d, "diameter_large_mm": big, "knuckle_large_mm": kn,
                    "knuckle_small_mm": kn, "thickness_mm": tj, "description": "expansion joint flue"}),
                json!({"kind": "cylinder", "diameter_mm": big, "length_mm": w, "thickness_mm": tj, "description": "expansion joint outer ring"}),
                json!({"kind": "cone", "length_mm": a, "diameter_small_mm": d, "diameter_large_mm": big, "knuckle_large_mm": kn,
                    "knuckle_small_mm": kn, "thickness_mm": tj, "description": "expansion joint flue"}),
            ]
            .into_iter()
            .enumerate()
            {
                let mut v = v;
                v["id"] = json!(next());
                len += if i == 1 { w } else { a };
                out.push(v);
            }
        }
        JointKind::Bellows => {
            let q = rules_round((0.4 * h).max(6.0 * tj));
            for _ in 0..n {
                for _ in 0..2 {
                    let mut v = json!({"kind": "cone", "length_mm": q, "diameter_small_mm": d, "diameter_large_mm": big, "thickness_mm": tj,
                        "description": "bellows convolution"});
                    v["id"] = json!(next());
                    len += q;
                    out.push(v);
                }
            }
        }
    }
    (out, len)
}

fn rules_round(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// The stack, front to rear, and where things are.
pub fn elements(hx: &Hx) -> Result<(Vec<Value>, Layout)> {
    let (id, t, g) = (hx.id, hx.t, &hx.girth);
    let gl = flange_len(g, GASKET_GAP);
    let mut s = Stack { els: Vec::new(), z: 0.0 };
    let front = hx.d.front;
    let rear = hx.d.rear;
    // Front head.
    match front {
        Front::A | Front::C | Front::N => {
            s.push(plate(ids::FRONT_COVER, id, hx.cover, true, "channel cover"), hx.cover);
            s.push(flange(ids::FRONT_COVER_FLANGE, id, t, g, GASKET_GAP, true, true, "channel cover flange"), gl);
            s.push(cylinder(ids::CHANNEL, id, t, hx.channel_len, "channel"), hx.channel_len);
        }
        Front::B => {
            s.push(head(ids::BONNET_HEAD, id, t, "bonnet head"), head_len(id));
            s.push(cylinder(ids::CHANNEL, id, t, hx.channel_len, "bonnet"), hx.channel_len);
        }
        Front::D => {
            s.push(plate(ids::FRONT_COVER, id, 1.5 * hx.cover, false, "closure plate"), 1.5 * hx.cover);
            s.push(cylinder(ids::CHANNEL, id, 2.0 * t, hx.channel_len, "forged barrel"), hx.channel_len);
        }
    }
    if matches!(front, Front::A | Front::B) {
        s.push(flange(ids::CHANNEL_FLANGE, id, t, g, GASKET_GAP, true, true, "channel flange"), gl);
    }
    // The stationary tubesheet: bolted (extended as a flange or clamped) unless welded (N, D).
    let z0 = s.z;
    let bolted = matches!(front, Front::A | Front::B | Front::C);
    s.push(plate(ids::TUBESHEET, id, hx.ts, bolted, "stationary tubesheet"), hx.ts);
    if bolted && rear.removable() {
        s.push(flange(ids::SHELL_FRONT_FLANGE, id, t, g, GASKET_GAP, true, false, "shell flange"), gl);
    }
    let shell_from = s.z;
    let otl_r = hx.otl / 2.0;
    // Where the shell cylinders end, and the bundle.
    let cover_g = &hx.cover_girth;
    let mut layout = Layout { z0, shell_from, ..Layout::default() };
    let shell_to = match (rear, hx.fh) {
        (Rear::L | Rear::M | Rear::N, _) => {
            layout.bundle_end = z0 + hx.l - hx.ts;
            layout.head_end = layout.bundle_end;
            z0 + hx.l - hx.ts
        }
        (Rear::U, _) => {
            layout.bundle_end = z0 + hx.l;
            layout.head_end = z0 + hx.l + otl_r;
            z0 + hx.l + otl_r + END_ROOM
        }
        (Rear::S, Some(fh)) => {
            let zf = z0 + hx.l - fh.t_ts;
            layout.bundle_end = zf;
            layout.head_end = zf + fh.t_ts + GASKET_GAP + fh.t_flange + fh.r_dish / 2.0 + fh.t_dish;
            zf - fh.t_ring - 20.0 - fh.d - flange_len(cover_g, GASKET_GAP)
        }
        (Rear::T, Some(fh)) => {
            let zf = z0 + hx.l - fh.t_ts;
            layout.bundle_end = zf;
            layout.head_end = zf + fh.t_ts + GASKET_GAP + fh.t_flange + fh.r_dish / 2.0 + fh.t_dish;
            zf - 60.0 - gl
        }
        (Rear::P, Some(fh)) => {
            let zf = z0 + hx.l - fh.t_ts;
            layout.bundle_end = zf;
            let face = zf + fh.t_ts + P_SKIRT_IN;
            let skirt_end = face + P_GLAND + P_SKIRT_OUT;
            layout.head_end = skirt_end + GASKET_GAP + fh.t_flange + fh.r_dish / 2.0 + fh.t_dish;
            face - g.hub_len_mm - g.thickness_mm
        }
        (Rear::W, Some(_)) => {
            let (gw, tw) = w_dims(hx);
            layout.bundle_end = z0 + hx.l - tw;
            layout.head_end = z0 + hx.l;
            let centre = z0 + hx.l - tw / 2.0;
            centre - gw / 2.0 - g.hub_len_mm - g.thickness_mm
        }
        _ => return Err(HxError::Invalid(format!("{}: no floating head resolved", hx.d))),
    };
    // The shell: one cylinder, two around an expansion joint, or a kettle's port, cone and shell.
    match hx.d.shell {
        Shell::K => {
            let k = hx.kettle_id.unwrap_or(id);
            let port = KETTLE_PORT.max(0.3 * id);
            s.push(cylinder(ids::SHELL, id, t, port, "kettle port"), port);
            let cone = k - id;
            s.push(
                json!({"id": ids::KETTLE_CONE, "kind": "cone", "length_mm": cone, "diameter_small_mm": id, "diameter_large_mm": k, "thickness_mm": t,
                "eccentric": {"flat_side_deg": 180.0}, "description": "kettle cone"}),
                cone,
            );
            let end = layout.head_end + WEIR_GAP + hx.pp + KETTLE_ROOM;
            let len = end - s.z;
            if len < 100.0 {
                return Err(HxError::Invalid("the kettle's shell would be shorter than its port and cone; lengthen the tubes".into()));
            }
            s.push(cylinder(ids::KETTLE_SHELL, k, t, len, "kettle shell"), len);
            s.push(head(ids::KETTLE_HEAD, k, t, "kettle head"), head_len(k));
            layout.shell_to = s.z;
            return Ok((s.els, layout));
        }
        _ => {
            let (joint_els, joint_len) = joint(hx);
            let total = shell_to - shell_from;
            if total - joint_len < 200.0 {
                return Err(HxError::Invalid(format!("{}: the tubes ({} mm) are too short for the front and rear heads", hx.d, hx.l)));
            }
            if joint_els.is_empty() {
                s.push(cylinder(ids::SHELL, id, t, total, "shell"), total);
            } else {
                let a = rules_round((total - joint_len) / 2.0);
                let b = total - joint_len - a;
                s.push(cylinder(ids::SHELL_A, id, t, a, "shell"), a);
                for v in joint_els {
                    s.els.push(v);
                }
                s.z += joint_len;
                s.push(cylinder(ids::SHELL_B, id, t, b, "shell"), b);
            }
        }
    }
    layout.shell_to = s.z;
    // Rear head.
    match rear {
        Rear::L | Rear::M => {
            s.push(plate(ids::REAR_TUBESHEET, id, hx.ts, true, "rear tubesheet"), hx.ts);
            s.push(flange(ids::REAR_CHANNEL_FLANGE, id, t, g, GASKET_GAP, true, true, "rear channel flange"), gl);
            if rear == Rear::L {
                s.push(cylinder(ids::REAR_CHANNEL, id, t, hx.channel_len, "rear channel"), hx.channel_len);
                s.push(flange(ids::REAR_COVER_FLANGE, id, t, g, GASKET_GAP, true, true, "rear cover flange"), gl);
                s.push(plate(ids::REAR_COVER, id, hx.cover, true, "rear channel cover"), hx.cover);
            } else {
                s.push(cylinder(ids::REAR_CHANNEL, id, t, hx.channel_len, "rear bonnet"), hx.channel_len);
                s.push(head(ids::REAR_BONNET_HEAD, id, t, "rear bonnet head"), head_len(id));
            }
        }
        Rear::N => {
            s.push(plate(ids::REAR_TUBESHEET, id, hx.ts, false, "rear tubesheet"), hx.ts);
            s.push(cylinder(ids::REAR_CHANNEL, id, t, hx.channel_len, "rear channel"), hx.channel_len);
            s.push(flange(ids::REAR_COVER_FLANGE, id, t, g, GASKET_GAP, true, true, "rear cover flange"), gl);
            s.push(plate(ids::REAR_COVER, id, hx.cover, true, "rear channel cover"), hx.cover);
        }
        Rear::U => {
            s.push(head(ids::SHELL_HEAD, id, t, "shell head"), head_len(id));
        }
        Rear::S | Rear::T => {
            let (cg, cid) = if rear == Rear::S { (cover_g, hx.cover_id) } else { (g, id) };
            s.push(flange(ids::SHELL_REAR_FLANGE, id, t, cg, GASKET_GAP, true, true, "shell rear flange"), flange_len(cg, GASKET_GAP));
            s.push(flange(ids::COVER_FLANGE, cid, t, cg, 0.0, false, false, "shell cover flange"), flange_len(cg, 0.0));
            let len = (layout.head_end + END_ROOM - s.z).max(100.0);
            s.push(cylinder(ids::SHELL_COVER, cid, t, len, "shell cover"), len);
            s.push(head(ids::SHELL_COVER_HEAD, cid, t, "shell cover head"), head_len(cid));
        }
        Rear::P => {
            s.push(flange(ids::SHELL_REAR_FLANGE, id, t, g, 0.0, false, false, "packing box flange"), flange_len(g, 0.0));
        }
        Rear::W => {
            let (gw, _) = w_dims(hx);
            s.push(flange(ids::SHELL_REAR_FLANGE, id, t, g, gw, false, true, "shell rear flange (lantern ring joint)"), flange_len(g, gw));
            s.push(flange(ids::REAR_CHANNEL_FLANGE, id, t, g, 0.0, false, false, "rear channel flange"), flange_len(g, 0.0));
            s.push(cylinder(ids::REAR_CHANNEL, id, t, hx.channel_len, "rear channel"), hx.channel_len);
            s.push(flange(ids::REAR_COVER_FLANGE, id, t, g, GASKET_GAP, true, true, "rear cover flange"), gl);
            s.push(plate(ids::REAR_COVER, id, hx.cover, true, "rear channel cover"), hx.cover);
        }
    }
    Ok((s.els, layout))
}

/// The shell pieces nozzles and saddles go on, with their lengths: `SH`, or `SH1` and `SH2`.
fn shell_hosts(els: &[Value]) -> Vec<(String, f64)> {
    els.iter()
        .filter(|e| matches!(e["id"].as_str(), Some(ids::SHELL | ids::SHELL_A | ids::SHELL_B | ids::KETTLE_SHELL)))
        .filter_map(|e| Some((e["id"].as_str()?.to_string(), e["length_mm"].as_f64()?)))
        .collect()
}

/// A spot `frac` of the way along the shell (joint left out), as (host, from the host's start).
fn on_shell(hosts: &[(String, f64)], frac: f64) -> Option<(String, f64)> {
    let plain: Vec<&(String, f64)> = hosts.iter().filter(|(h, _)| h != ids::KETTLE_SHELL).collect();
    let total: f64 = plain.iter().map(|(_, l)| l).sum();
    let mut at = frac.clamp(0.0, 1.0) * total;
    for (h, l) in &plain {
        if at <= *l {
            return Some((h.clone(), at));
        }
        at -= l;
    }
    plain.last().map(|(h, l)| (h.clone(), *l))
}

fn nozzle(id: &str, host: &str, at: f64, angle: f64, size: (&str, f64), clear: f64, service: &str) -> Value {
    let projection = triya_vessel::nozzle::default_projection_mm(size.0).max(clear);
    json!({"id": id, "mark": id, "kind": "nozzle", "host": host, "axial": {"ref": "host_from", "mm": (at * 10.0).round() / 10.0}, "angle_deg": angle,
        "nps": size.0, "schedule": "STD", "flange": {"standard": "B16.5", "class": 150, "type": "wn", "facing": "rf"},
        "projection": {"from": "od", "mm": projection}, "service": service})
}

/// Default nozzles (tube side on the channels, shell side by shell type) and saddles.
pub fn attachments(hx: &Hx, els: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    // A nozzle projects as the default for its size, or further where the girth flanges stand
    // out so far that its own flange would come beside them.
    let reach = crate::rules::ceil_to((hx.girth.od_mm - hx.id - 2.0 * hx.t) / 2.0 + 100.0, 5.0);
    let tn = hx.tube_nozzle;
    let sn = hx.shell_nozzle;
    let mid_channel = hx.channel_len / 2.0;
    let (t_in, t_out) = match (hx.d.rear, hx.tubes.passes) {
        (Rear::U, 4) => (45.0, 315.0),
        _ => (0.0, 180.0),
    };
    out.push(nozzle("N1", ids::CHANNEL, mid_channel, t_in, tn, reach, "Tube side inlet"));
    let rear_channel = els.iter().any(|e| e["id"] == ids::REAR_CHANNEL);
    if hx.tubes.passes % 2 == 1 && rear_channel {
        out.push(nozzle("N2", ids::REAR_CHANNEL, mid_channel, 180.0, tn, reach, "Tube side outlet"));
    } else {
        out.push(nozzle("N2", ids::CHANNEL, mid_channel, t_out, tn, reach, "Tube side outlet"));
    }
    let hosts = shell_hosts(els);
    let total: f64 = hosts.iter().filter(|(h, _)| h != ids::KETTLE_SHELL).map(|(_, l)| l).sum();
    // Ends: a nozzle's half width plus 150 mm from the shell's ends.
    let edge = if total > 0.0 { ((sn.1 / 2.0 + 150.0) / total).min(0.45) } else { 0.1 };
    let mut shell = |n: &str, frac: f64, angle: f64, service: &str| {
        if let Some((h, at)) = on_shell(&hosts, frac) {
            out.push(nozzle(n, &h, at, angle, sn, reach, service));
        }
    };
    match hx.d.shell {
        Shell::E => {
            shell("N3", edge, 0.0, "Shell side inlet");
            shell("N4", 1.0 - edge, 180.0, "Shell side outlet");
        }
        Shell::F => {
            shell("N3", edge, 0.0, "Shell side inlet");
            shell("N4", edge, 180.0, "Shell side outlet");
        }
        Shell::G | Shell::X => {
            shell("N3", 0.5, 0.0, "Shell side inlet");
            shell("N4", 0.5, 180.0, "Shell side outlet");
        }
        Shell::H => {
            shell("N3", 0.25, 0.0, "Shell side inlet");
            shell("N4", 0.75, 0.0, "Shell side inlet");
            shell("N5", 0.25, 180.0, "Shell side outlet");
            shell("N6", 0.75, 180.0, "Shell side outlet");
        }
        Shell::J => {
            shell("N3", 0.5, 0.0, "Shell side inlet");
            shell("N4", edge, 180.0, "Shell side outlet");
            shell("N5", 1.0 - edge, 180.0, "Shell side outlet");
        }
        Shell::K => {
            if let Some((_, len)) = hosts.iter().find(|(h, _)| h == ids::KETTLE_SHELL) {
                let room = sn.1 / 2.0 + 150.0;
                out.push(nozzle("N3", ids::KETTLE_SHELL, room, 180.0, sn, reach, "Shell side liquid inlet"));
                out.push(nozzle("N4", ids::KETTLE_SHELL, len / 2.0, 0.0, sn, reach, "Shell side vapour outlet"));
                out.push(nozzle("N5", ids::KETTLE_SHELL, len - room, 180.0, rules_small(sn), reach, "Shell side liquid outlet"));
            }
        }
    }
    // Saddles: the front one fixed, the rear one sliding, on the shell under its 20 % and 80 %
    // points (a kettle: under its port and its shell; the vessel engine does not build
    // supports past an eccentric cone yet, see PROGRESS "Deferred").
    let od = hx.id + 2.0 * hx.t;
    let width = if hx.id < 1000.0 { 150.0 } else { 200.0 };
    let height = ((hx.girth.od_mm.max(hx.cover_girth.od_mm) - od) / 2.0 + 150.0).ceil();
    let saddle = |sid: &str, host: &str, at: f64, what: &str| {
        json!({"id": sid, "mark": sid, "kind": "saddle", "host": host, "axial": {"ref": "host_from", "mm": (at * 10.0).round() / 10.0},
            "angle_deg": 180.0, "width_mm": width, "height_mm": height, "contact_angle_deg": 120.0, "web_thk_mm": 12.0,
            "rib_count": if hx.id < 800.0 { 2 } else { 4 }, "rib_thk_mm": 10.0,
            "base_plate": {"len_mm": (0.9 * od).ceil(), "wid_mm": width, "thk_mm": 16.0},
            "wear_plate": {"thk_mm": hx.t, "width_mm": width + 100.0, "angle_deg": 132.0}, "anchor_bolts": {"count": 2, "dia_mm": 24.0},
            "description": what})
    };
    if hx.d.shell == Shell::K {
        if let Some((_, len)) = hosts.iter().find(|(h, _)| h == ids::SHELL) {
            out.push(saddle("S1", ids::SHELL, len / 2.0, "fixed saddle"));
        }
    } else {
        for (sid, frac, what) in [("S1", 0.2, "fixed saddle"), ("S2", 0.8, "sliding saddle")] {
            if let Some((h, at)) = on_shell(&hosts, frac) {
                out.push(saddle(sid, &h, at, what));
            }
        }
    }
    out
}

/// The next smaller nozzle size.
fn rules_small(s: (&'static str, f64)) -> (&'static str, f64) {
    let sizes = crate::rules::NOZZLE_SIZES;
    let i = sizes.iter().position(|x| x.0 == s.0).unwrap_or(0);
    sizes.get(i.saturating_sub(1)).copied().unwrap_or(s)
}

/// The whole vessel document for an exchanger, with its block.
pub fn document(hx: &Hx, block: Value, vessel_id: &str, title: Option<&str>) -> Result<Value> {
    let (els, _) = elements(hx)?;
    let atts = attachments(hx, &els);
    let mut doc = json!({
        "schema": triya_vessel::model::SCHEMA,
        "id": vessel_id,
        "global": {"orientation": "horizontal", "datum": "left_tl", "diameter_basis": "inside", "angle_zero": "plant_north",
            "angle_sense": "clockwise_from_above"},
        "exchanger": block,
        "elements": els,
        "attachments": atts,
    });
    if let Some(t) = title {
        doc["title"] = json!(t);
    }
    Ok(doc)
}
