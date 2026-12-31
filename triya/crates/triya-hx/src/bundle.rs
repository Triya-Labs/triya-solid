// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The tube bundle (Plan-2 E2): the tube layout, cross baffles and support plates, tie rods and
//! spacers, sealing strips, impingement plates and dummy tubes, at three levels of detail, and the
//! bundle's bill of materials.
//!
//! The layout comes from `triya_shapes::tubesheet` (every hole, its pass and kind); this module
//! adds what an exchanger knows: the lanes under its pass partitions and longitudinal baffle, its
//! U-bend lane, the tie rods and impingement zones its size and nozzles call for, and where along
//! the axis the bundle's plates go. Geometry only: every number not given is a derived default
//! ([`crate::rules`]), not a code check.
//!
//! # Levels of detail (E2.4)
//! - **Envelope** (default): the bundle as one solid cylinder at the OTL (E1's `TB envelope`), the
//!   baffles and support plates as plain plates, the tie rods, the sealing strips and the
//!   impingement plates. A few dozen bodies; instant.
//! - **Outline**: every tube as a solid rod (one tube modelled, copied to each row and patterned
//!   along it), the U-bends, the dummy tubes and the spacers; the outer row's and the tie rods'
//!   holes cut through the tubesheets and plates.
//! - **Full**: every tube hollow, every hole cut. For STEP export and clash checks.
//!
//! Holes belong to the tubesheet or plate they are in and are cut in one go (`drill_body`); equal
//! plates, tie rods and spacers are modelled once and copied. So a later regeneration repeats only
//! what a change touched.
//!
//! Drawings, counts and the BOM always come from the layout, whatever the level.
//!
//! # Coordinates
//! The tubesheet is seen from the front (channel) end: `u` to the right is world −Y, `v` up is
//! world +Z, and the axis is world +X (an exchanger is horizontal, datum at the left tangent line).

use cad_geom::det::DetMath as _;
use std::f64::consts::PI;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use triya_shapes::tubesheet::{self as ts, Arrangement, Edit, HalfPlane, HoleKind, Lane, LaneKind, Zone};
use triya_vessel::bom::Stock;
use triya_vessel::emit::{CommandCall, Seg};
use triya_vessel::eval::Resolved;
use triya_vessel::model::{AttachmentKind, Side, VesselDoc};
use triya_vessel::support::{Part, SupportGeom, body_name, rect};

use crate::compose::{ids, w_dims};
use crate::designation::{Rear, Shell};
use crate::model::Hx;
use crate::rules;

type V3 = [f64; 3];
pub const AXIS: V3 = [1.0, 0.0, 0.0];
/// The tubesheet's `u` (right, seen from the front) and `v` (up) in the world.
pub const U: V3 = [0.0, -1.0, 0.0];
pub const V: V3 = [0.0, 0.0, 1.0];

/// How much of the bundle is built as solids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lod {
    #[default]
    Envelope,
    Outline,
    Full,
}

impl Lod {
    pub fn word(self) -> &'static str {
        match self {
            Lod::Envelope => "envelope",
            Lod::Outline => "outline",
            Lod::Full => "full",
        }
    }
}

/// Tie rods.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TieRodSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImpingementKind {
    /// A plate under the nozzle, the tubes beneath it left out.
    #[default]
    Plate,
    None,
}

/// Impingement plates under shell-side inlet nozzles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImpingementSpec {
    /// Default: a plate, except in a kettle (none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ImpingementKind>,
    /// How far in from the OTL the tubes are left out (default one row).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_mm: Option<f64>,
    /// Plate thickness (default 6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
    /// The nozzles (default: every nozzle on the shell whose service says "inlet").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nozzles: Option<Vec<String>>,
}

/// One edited hole: the position (u, v mm, seen from the front) and what it holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HoleEdit {
    pub at: [f64; 2],
    /// `tube`, `plug`, `removed`, `tie_rod` or `dummy`.
    #[serde(rename = "as")]
    pub kind: String,
}

/// The bundle block: lanes, tie rods, impingement, sealing strips and hole edits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BundleSpec {
    /// Pass-partition lane, tube centre to tube centre (default `rules::pass_lane`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_lane_mm: Option<f64>,
    /// A U-bundle's bend lane (default `rules::u_lane`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub u_lane_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_rods: Option<TieRodSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impingement: Option<ImpingementSpec>,
    /// Pairs of sealing strips in the gap between the bundle and the shell (default: one pair
    /// when that gap is over 30 mm, else none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealing_strips: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<HoleEdit>,
    /// At full detail, drill the baffles and support plates too (default: when the layout has at
    /// most [`PLATE_DRILL_LIMIT`] holes; above that the kernel takes minutes). The tubesheets are
    /// always drilled, and the BOM always nets the plates' holes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_plates: Option<bool>,
}

/// At full detail the plates are drilled by default up to this many tube holes. Only distinct
/// plates are drilled, mostly two a bundle, but the kernel's cut grows with the square of the
/// holes: about 3 s a plate at 500, half a minute at 2,000, over a minute from here.
pub const PLATE_DRILL_LIMIT: u32 = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BaffleKind {
    SingleSegmental,
    DoubleSegmental,
    /// Full plates that hold the tubes and leave the flow along the bundle (kettles, cross flow).
    SupportPlates,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CutOrientation {
    /// The cut edge horizontal: windows top and bottom, the flow up and down.
    #[default]
    Horizontal,
    /// The cut edge vertical: windows at the sides.
    Vertical,
}

/// Cross baffles and support plates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BaffleSpec {
    /// Default: single segmental; support plates in a kettle and a cross-flow shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<BaffleKind>,
    /// The window's height, % of the shell's inside diameter (default 25).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut_pct: Option<f64>,
    /// Default horizontal; vertical beside a longitudinal baffle (F, G, H).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<CutOrientation>,
    /// Central spacing, face to face (the least; the bundle's length decides the count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing_mm: Option<f64>,
    /// From the stationary tubesheet's inner face to the first plate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlet_mm: Option<f64>,
    /// From the last plate to the rear tubesheet, floating tubesheet or U-bend support.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outlet_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
    /// Shell inside diameter less the baffle's outside diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance_mm: Option<f64>,
}

/// A cross plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlateKind {
    Baffle,
    Support,
}

/// One piece of a cross plate: its outline (convex, seen from the front) and the half-planes
/// that cut it from the plate's disc.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub label: String,
    pub cuts: Vec<HalfPlane>,
    pub segs: Vec<Seg>,
    pub area: f64,
}

/// A baffle or support plate.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    /// `B1`, `B2`, … or `S1` (the U-bend support).
    pub mark: String,
    pub kind: PlateKind,
    /// The face toward the front.
    pub z: f64,
    pub thk: f64,
    pub pieces: Vec<Piece>,
}

/// A sealing strip: a flat bar in the gap outside the OTL, from the first plate to the last.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub azimuth_deg: f64,
    pub r_in: f64,
    pub r_out: f64,
    pub thk: f64,
    pub z0: f64,
    pub z1: f64,
}

/// An impingement plate: square, `side` wide, `thk` thick, its outer face `outer` from the axis
/// toward the nozzle at `azimuth_deg`, centred at `z`.
#[derive(Clone, Debug, PartialEq)]
pub struct Impingement {
    pub nozzle: String,
    pub azimuth_deg: f64,
    pub z: f64,
    pub side: f64,
    pub thk: f64,
    pub outer: f64,
}

/// The bundle, resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub lod: Lod,
    pub spec: ts::Spec,
    pub layout: ts::Layout,
    pub od: f64,
    pub wall: f64,
    pub u_bend: bool,
    /// The straight tubes: from the stationary tubesheet's outer face to the far tubesheet's outer
    /// face (or the bends' tangent).
    pub z_tubes: (f64, f64),
    /// Between the inner faces of the tubesheets (or to the bends' tangent): where plates go.
    pub run: (f64, f64),
    pub baffle_kind: BaffleKind,
    pub orientation: CutOrientation,
    pub cut_pct: f64,
    pub baffle_od: f64,
    pub plate_thk: f64,
    pub spacing: f64,
    pub inlet: f64,
    pub outlet: f64,
    pub plates: Vec<Plate>,
    pub tie_rod_d: f64,
    pub strips: Vec<Strip>,
    pub impingement: Vec<Impingement>,
    /// The plates get their holes (outline: the outer row's; full: see [`BundleSpec::drill_plates`]).
    pub drill_plates: bool,
    pub derived: Vec<&'static str>,
    pub warnings: Vec<String>,
}

/// The pass-partition lane positions (`v`, top to bottom) for `hx`'s passes: equal-area bands of
/// the OTL, so each pass holds about as many tubes (the partition plates sit on them).
pub fn pass_lanes(hx: &Hx) -> Vec<f64> {
    if hx.d.rear == Rear::U {
        return if hx.tubes.passes >= 2 { vec![0.0] } else { Vec::new() };
    }
    match lanes(hx, &mut Vec::new()) {
        Ok(l) => l.iter().filter(|l| l.kind == LaneKind::Pass).map(|l| l.at).collect(),
        Err(_) => ts::balanced_lanes(hx.otl, hx.tubes.passes),
    }
}

fn num(derived: &mut Vec<&'static str>, name: &'static str, v: Option<f64>, rule: f64, lo: f64, hi: f64) -> crate::Result<f64> {
    match v {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
        Some(_) => Err(bad(format!("`bundle.{name}` must be {lo:.0} … {hi:.0}"))),
        None => {
            derived.push(name);
            Ok(rule)
        }
    }
}

/// The layout's lanes: pass lanes (straight tubes: equal-area positions, then evened out tube by
/// tube with [`ts::balance`]), the U-bend lane and a quadrant's vertical lane, a longitudinal
/// baffle's lane (F, G, H; at the centre, sharing a pass lane there).
pub fn lanes(hx: &Hx, derived: &mut Vec<&'static str>) -> crate::Result<Vec<Lane>> {
    let b = hx.bundle.clone().unwrap_or_default();
    let angle = ts::Angle::from_deg(hx.tubes.layout_deg).ok_or_else(|| bad("`tubes.layout_deg` is 30, 45, 60 or 90"))?;
    let od = hx.tubes.od_mm;
    let pass_w = num(derived, "pass_lane_mm", b.pass_lane_mm, rules::pass_lane(od, hx.pp), hx.pitch, 0.5 * hx.otl)?;
    let u_w = num(derived, "u_lane_mm", b.u_lane_mm, rules::u_lane(od, hx.pp), hx.pitch, 0.5 * hx.otl)?;
    let u_bundle = hx.d.rear == Rear::U;
    let quadrant = u_bundle && hx.tubes.passes == 4;
    let mut lanes: Vec<Lane> = Vec::new();
    if u_bundle {
        lanes.push(Lane { kind: LaneKind::UBend, at: 0.0, width: u_w });
        if quadrant {
            lanes.push(Lane { kind: LaneKind::Vertical, at: 0.0, width: pass_w });
        }
    } else {
        lanes.extend(ts::balanced_lanes(hx.otl, hx.tubes.passes).into_iter().map(|at| Lane { kind: LaneKind::Pass, at, width: pass_w }));
    }
    // A longitudinal baffle's lane at the centre (it shares a pass lane at v = 0 when there is one).
    let mut fixed_centre = false;
    if matches!(hx.d.shell, Shell::F | Shell::G | Shell::H) {
        let lb = rules::pass_lane(od, hx.pp);
        match lanes.iter_mut().find(|l| l.kind != LaneKind::Vertical && l.at.abs() < 1e-9) {
            Some(l) => {
                l.width = l.width.max(lb);
                fixed_centre = true;
            }
            None => lanes.push(Lane { kind: LaneKind::Longitudinal, at: 0.0, width: lb }),
        }
    }
    if !u_bundle && hx.tubes.passes > 2 {
        let movable: Vec<bool> = lanes.iter().map(|l| l.kind == LaneKind::Pass && !(fixed_centre && l.at.abs() < 1e-9)).collect();
        let spec = ts::Spec {
            otl: hx.otl,
            od,
            pitch: hx.pitch,
            angle,
            passes: hx.tubes.passes,
            u_bundle: false,
            arrangement: Arrangement::Ribbon,
            lanes: lanes.clone(),
            tie_rods: 0,
            zones: Vec::new(),
            edits: Vec::new(),
        };
        lanes = ts::balance(&spec, &movable);
    }
    Ok(lanes)
}

fn bad(m: impl Into<String>) -> crate::HxError {
    crate::HxError::Invalid(m.into())
}

/// The nozzle's outside diameter from its NPS (the exchanger rules' pipe sizes).
fn nozzle_od(nps: &str) -> Option<f64> {
    rules::NOZZLE_SIZES.iter().find(|(n, _)| *n == nps).map(|(_, od)| *od)
}

/// A world direction's azimuth seen from the front (degrees clockwise from the top).
fn azimuth_of(dir: V3) -> f64 {
    let (u, v) = (-dir[1], dir[2]);
    u.det_atan2(v).to_degrees().rem_euclid(360.0)
}

/// The layout spec for `hx` in `doc` (the impingement zones need its nozzles).
pub fn layout_spec(hx: &Hx, doc: &VesselDoc, derived: &mut Vec<&'static str>, warnings: &mut Vec<String>) -> crate::Result<ts::Spec> {
    let b = hx.bundle.clone().unwrap_or_default();
    let angle = ts::Angle::from_deg(hx.tubes.layout_deg).ok_or_else(|| bad("`tubes.layout_deg` is 30, 45, 60 or 90"))?;
    let od = hx.tubes.od_mm;
    let u_bundle = hx.d.rear == Rear::U;
    let quadrant = u_bundle && hx.tubes.passes == 4;
    let lanes = lanes(hx, derived)?;
    let (n_rule, _) = rules::tie_rods(hx.id, od);
    let tr = b.tie_rods.clone().unwrap_or_default();
    let tie_rods = match tr.count {
        Some(n) if n <= 64 => n,
        Some(_) => return Err(bad("`bundle.tie_rods.count` is at most 64")),
        None => {
            derived.push("tie_rods.count");
            n_rule
        }
    };
    // Impingement zones under the shell-side inlets.
    let imp = b.impingement.clone().unwrap_or_default();
    let kind = imp.kind.unwrap_or(if hx.d.shell == Shell::K { ImpingementKind::None } else { ImpingementKind::Plate });
    let (_, h_row, _) = angle.rows(hx.pitch);
    let depth = num(derived, "impingement.depth_mm", imp.depth_mm, (h_row + 2.0).ceil(), 0.0, 0.5 * hx.otl)?;
    let mut zones = Vec::new();
    if kind == ImpingementKind::Plate {
        for (a, nps) in impingement_nozzles(doc, &imp) {
            let n_od = nozzle_od(&nps).unwrap_or(hx.shell_nozzle.1);
            let dir = triya_vessel::nozzle::azimuth(&doc.global, a.angle_deg);
            zones.push(Zone { azimuth_deg: azimuth_of(dir), depth, half_width: n_od / 2.0 + 25.0 });
        }
    }
    let edits: Vec<Edit> = b
        .edits
        .iter()
        .filter_map(|e| match HoleKind::from_word(&e.kind) {
            Some(k) if e.at.iter().all(|x| x.is_finite()) => Some(Edit { u: e.at[0], v: e.at[1], kind: k }),
            _ => {
                warnings.push(format!("hole edit at {:?}: `{}` is not tube, plug, removed, tie_rod or dummy", e.at, e.kind));
                None
            }
        })
        .collect();
    Ok(ts::Spec {
        otl: hx.otl,
        od,
        pitch: hx.pitch,
        angle,
        passes: hx.tubes.passes,
        u_bundle,
        arrangement: if quadrant { Arrangement::Quadrant } else { Arrangement::Ribbon },
        lanes,
        tie_rods,
        zones,
        edits,
    })
}

/// The shell-side inlet nozzles that get an impingement plate: the ones named, or every nozzle on
/// a shell element whose service mentions an inlet.
fn impingement_nozzles<'a>(doc: &'a VesselDoc, imp: &ImpingementSpec) -> Vec<(&'a triya_vessel::model::Attachment, String)> {
    let shell_hosts = [ids::SHELL, ids::SHELL_A, ids::SHELL_B, ids::KETTLE_SHELL];
    doc.attachments
        .iter()
        .filter_map(|a| match &a.kind {
            AttachmentKind::Nozzle { nps, service, .. } => {
                let named = imp.nozzles.as_ref().map(|n| n.contains(&a.id));
                let auto = shell_hosts.contains(&a.host.as_str()) && service.as_deref().is_some_and(|s| s.to_ascii_lowercase().contains("inlet"));
                named.unwrap_or(auto).then(|| (a, nps.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The layout alone (no stations needed): what `hx.layout` and the tubesheet editor show.
pub fn layout(hx: &Hx, doc: &VesselDoc) -> crate::Result<(ts::Spec, ts::Layout, Vec<&'static str>, Vec<String>)> {
    let (mut derived, mut warnings) = (Vec::new(), Vec::new());
    let spec = layout_spec(hx, doc, &mut derived, &mut warnings)?;
    let l = ts::layout(&spec);
    warnings.extend(l.warnings.iter().cloned());
    for e in &l.unmatched {
        warnings.push(format!("hole edit at ({:.1}, {:.1}) ({}) matches no hole of this layout", e.u, e.v, e.kind.word()));
    }
    Ok((spec, l, derived, warnings))
}

/// The axial run of the bundle: the straight tubes (from, to) and the plates' room (from, to).
pub fn axial(hx: &Hx, r: &Resolved) -> crate::Result<((f64, f64), (f64, f64))> {
    let ts1 = r.station(ids::TUBESHEET).ok_or_else(|| bad("the stack has no stationary tubesheet `TS1`"))?;
    let (z0, zi) = (ts1.z_from, ts1.z_to);
    let mut za = zi;
    let mut zb = match hx.d.rear {
        Rear::L | Rear::M | Rear::N => r.station(ids::REAR_TUBESHEET).ok_or_else(|| bad("the stack has no rear tubesheet `TS2`"))?.z_from,
        Rear::U => z0 + hx.l,
        Rear::S | Rear::T | Rear::P => z0 + hx.l - hx.fts,
        Rear::W => z0 + hx.l - w_dims(hx).1,
    };
    if let Some(gap) = hx.double_gap {
        za = zi + gap + hx.ts;
        if hx.d.rear.fixed() {
            zb -= gap + hx.ts;
        }
    }
    Ok(((z0, z0 + hx.l), (za, zb)))
}

/// The disc pieces of plate `k` (from 0) at axial `z`: windows alternate, a double-segmental
/// baffle alternates centre and wings, a plate where a longitudinal baffle runs is split by it.
fn pieces(b: &Bundle, hx: &Hx, kind: PlateKind, k: usize, lb_here: bool) -> Vec<Piece> {
    let rb = b.baffle_od / 2.0;
    let rs = hx.id / 2.0;
    let cut = b.cut_pct / 100.0 * hx.id;
    let c = rs - cut;
    // In (across, along-the-cross-flow) coordinates the window cut lines are at ±c on the flow
    // axis: v for a horizontal cut, u for a vertical one.
    let vertical = b.orientation == CutOrientation::Vertical;
    let flow = |lo: Option<f64>, hi: Option<f64>| -> Vec<HalfPlane> {
        let mut out = Vec::new();
        if let Some(lo) = lo {
            out.push(if vertical { HalfPlane::right_of(lo) } else { HalfPlane::above(lo) });
        }
        if let Some(hi) = hi {
            out.push(if vertical { HalfPlane::left_of(hi) } else { HalfPlane::below(hi) });
        }
        out
    };
    let mut sets: Vec<(String, Vec<HalfPlane>)> = match (kind, b.baffle_kind) {
        (PlateKind::Support, _) | (_, BaffleKind::SupportPlates) => vec![(String::new(), Vec::new())],
        (_, BaffleKind::SingleSegmental) => {
            // The first baffle's window is away from the inlet (at the bottom, or the left).
            if k.is_multiple_of(2) { vec![(String::new(), flow(Some(-c), None))] } else { vec![(String::new(), flow(None, Some(c)))] }
        }
        (_, BaffleKind::DoubleSegmental) => {
            // Centre baffles keep |flow| ≤ c (windows at both edges); wing baffles keep |flow| ≥
            // c − 5 % of the diameter (a window in the middle), so the two overlap.
            let wing = (c - 0.05 * hx.id).max(0.0);
            if k.is_multiple_of(2) {
                vec![(String::new(), flow(Some(-c), Some(c)))]
            } else {
                vec![
                    (if vertical { "right" } else { "upper" }.into(), flow(Some(wing), None)),
                    (if vertical { "left" } else { "lower" }.into(), flow(None, Some(-wing))),
                ]
            }
        }
        (_, BaffleKind::None) => Vec::new(),
    };
    if lb_here {
        // Clear of the longitudinal baffle (horizontal, through the axis) by 1 mm.
        let g = hx.pp / 2.0 + 1.0;
        let mut split = Vec::new();
        for (label, cuts) in sets {
            for (side, hp) in [("top", HalfPlane::above(g)), ("bottom", HalfPlane::below(-g))] {
                let mut c2 = cuts.clone();
                c2.push(hp);
                split.push((if label.is_empty() { side.to_string() } else { format!("{label} {side}") }, c2));
            }
        }
        sets = split;
    }
    sets.into_iter()
        .filter_map(|(label, cuts)| {
            let segs = ts::clip_disc(rb, &cuts)?;
            let area = ts::loop_area(&segs);
            (area > 1.0).then(|| Piece { label, cuts, segs: segs.iter().map(conv).collect(), area })
        })
        .collect()
}

fn conv(s: &triya_shapes::Seg) -> Seg {
    match *s {
        triya_shapes::Seg::Line(a, b) => Seg::Line(a, b),
        triya_shapes::Seg::Arc { c, a, b } => Seg::Arc { c, a, b },
        triya_shapes::Seg::QuarterEllipse { a, b, apex } => Seg::QuarterEllipse { a, b, apex },
    }
}

/// Where a longitudinal baffle runs along the axis (F, G, H), as E1's parts build it.
pub fn lb_runs(hx: &Hx, za: f64, zb: f64) -> Vec<(f64, f64)> {
    match hx.d.shell {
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
    }
}

/// The whole bundle on the resolved stack.
pub fn resolve(hx: &Hx, doc: &VesselDoc, r: &Resolved) -> crate::Result<Bundle> {
    let (spec, layout, mut derived, mut warnings) = layout(hx, doc)?;
    let ((z0, z1), (za, zb)) = axial(hx, r)?;
    if !(zb - za > 10.0) {
        return Err(bad("the bundle has no length between its tubesheets"));
    }
    let bs = hx.baffles.clone().unwrap_or_default();
    let port = hx.id;
    let baffle_kind = match bs.kind {
        Some(k) => k,
        None => {
            derived.push("baffles.kind");
            if matches!(hx.d.shell, Shell::K | Shell::X) { BaffleKind::SupportPlates } else { BaffleKind::SingleSegmental }
        }
    };
    let orientation = bs.orientation.unwrap_or(if matches!(hx.d.shell, Shell::F | Shell::G | Shell::H) {
        CutOrientation::Vertical
    } else {
        CutOrientation::Horizontal
    });
    let mut num = |name: &'static str, v: Option<f64>, rule: f64, lo: f64, hi: f64| -> crate::Result<f64> {
        match v {
            Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
            Some(_) => Err(bad(format!("`baffles.{name}` must be {lo} … {hi:.0}"))),
            None => {
                derived.push(name);
                Ok(rule)
            }
        }
    };
    let cut_pct = num("cut_pct", bs.cut_pct, 25.0, 10.0, 45.0)?;
    let clearance = num("clearance_mm", bs.clearance_mm, rules::baffle_clearance(port), 0.0, 0.2 * port)?;
    let baffle_od = port - clearance;
    if baffle_od <= hx.otl {
        return Err(bad(format!("the baffles ({baffle_od:.0}) must be larger than the outer tube limit ({:.0})", hx.otl)));
    }
    let thk = num("thickness_mm", bs.thickness_mm, rules::baffle_thk(port), 1.0, 200.0)?;
    let spacing = num("spacing_mm", bs.spacing_mm, rules::baffle_spacing(port), 50.0, 20_000.0)?;
    let end_rule = rules::ceil_to(spacing.max(hx.shell_nozzle.1 + 100.0), 25.0);
    let inlet = num("inlet_mm", bs.inlet_mm, end_rule, 0.0, 50_000.0)?;
    let outlet = num("outlet_mm", bs.outlet_mm, end_rule, 0.0, 50_000.0)?;
    let tie_rod_d = match hx.bundle.as_ref().and_then(|b| b.tie_rods.as_ref()).and_then(|t| t.diameter_mm) {
        Some(d) if d.is_finite() && d >= 3.0 && d < hx.pitch => d,
        Some(_) => return Err(bad("`bundle.tie_rods.diameter_mm` must be at least 3 and less than the pitch")),
        None => {
            derived.push("tie_rods.diameter_mm");
            rules::tie_rods(hx.id, hx.tubes.od_mm).1
        }
    };
    let mut b = Bundle {
        lod: hx.lod,
        spec,
        layout,
        od: hx.tubes.od_mm,
        wall: hx.tube_wall,
        u_bend: hx.d.rear == Rear::U,
        z_tubes: (z0, z1),
        run: (za, zb),
        baffle_kind,
        orientation,
        cut_pct,
        baffle_od,
        plate_thk: thk,
        spacing,
        inlet,
        outlet,
        plates: Vec::new(),
        tie_rod_d,
        strips: Vec::new(),
        impingement: Vec::new(),
        drill_plates: true,
        derived: Vec::new(),
        warnings: Vec::new(),
    };
    if hx.lod == Lod::Full {
        let holes = b.layout.counts.tube_holes + b.layout.counts.dummies;
        b.drill_plates = match hx.bundle.as_ref().and_then(|x| x.drill_plates) {
            Some(d) => d,
            None => {
                derived.push("bundle.drill_plates");
                holes <= PLATE_DRILL_LIMIT
            }
        };
        if !b.drill_plates {
            warnings.push(format!(
                "the baffles and support plates are not drilled ({holes} holes, over {PLATE_DRILL_LIMIT}: over a minute for each kind of plate); `bundle.drill_plates: true` drills them"
            ));
        }
    }
    // Where the plates go: a U-bundle's support plate 50 mm short of the bends, then the
    // baffles from the inlet spacing to the outlet spacing, evenly at no less than `spacing`.
    let mut zs: Vec<(f64, PlateKind)> = Vec::new();
    let mut end = zb;
    if b.u_bend && baffle_kind != BaffleKind::None {
        let zs_u = zb - 50.0 - thk;
        if zs_u > za + thk {
            end = zs_u;
        }
    }
    if baffle_kind != BaffleKind::None {
        let first = za + inlet;
        let last = end - outlet - thk;
        if last >= first {
            let n_gaps = ((last - first) / (spacing + thk)).floor() as u32;
            if n_gaps > 500 {
                return Err(bad("more than 500 baffles: give a larger `baffles.spacing_mm`"));
            }
            let step = if n_gaps == 0 { 0.0 } else { (last - first) / f64::from(n_gaps) };
            for k in 0..=n_gaps {
                zs.push((first + step * f64::from(k), PlateKind::Baffle));
            }
        } else {
            warnings.push(format!("no baffles: the inlet and outlet spacings ({inlet:.0} + {outlet:.0}) leave no room in {:.0} mm", end - za));
        }
        if end < zb {
            zs.push((end, PlateKind::Support));
        }
    }
    let runs = lb_runs(hx, za, zb);
    let kind_for = |k: PlateKind| if baffle_kind == BaffleKind::SupportPlates { PlateKind::Support } else { k };
    let mut n_baffle = 0usize;
    let mut n_support = 0usize;
    for (z, k) in zs {
        let kind = kind_for(k);
        let lb_here = runs.iter().any(|(f, t)| z + thk > *f && z < *t);
        let idx = if kind == PlateKind::Baffle { n_baffle } else { n_support };
        let pcs = pieces(&b, hx, kind, idx, lb_here);
        let mark = match kind {
            PlateKind::Baffle => {
                n_baffle += 1;
                format!("B{n_baffle}")
            }
            PlateKind::Support => {
                n_support += 1;
                format!("S{n_support}")
            }
        };
        b.plates.push(Plate { mark, kind, z, thk, pieces: pcs });
    }
    // Sealing strips: pairs at the sides (horizontal cut) or top and bottom (vertical cut).
    let gap = b.baffle_od / 2.0 - hx.otl / 2.0;
    let pairs = match hx.bundle.as_ref().and_then(|x| x.sealing_strips) {
        Some(n) if n <= 8 => n,
        Some(_) => return Err(bad("`bundle.sealing_strips` is at most 8 pairs")),
        None => {
            derived.push("sealing_strips");
            u32::from(gap > 30.0)
        }
    };
    if pairs > 0 && b.plates.len() >= 2 {
        let r_in = hx.otl / 2.0 + 2.0;
        let r_out = (r_in + 50.0).min(b.baffle_od / 2.0 - 2.0);
        if r_out - r_in < 5.0 {
            warnings.push("no sealing strips: the gap outside the bundle is under 9 mm".into());
        } else if let (Some(first), Some(last)) = (b.plates.first(), b.plates.last()) {
            let base = if orientation == CutOrientation::Horizontal { 90.0 } else { 0.0 };
            for j in 0..pairs {
                let off = (f64::from(j) - f64::from(pairs - 1) / 2.0) * 20.0;
                for a in [base + off, base + 180.0 - off] {
                    b.strips.push(Strip { azimuth_deg: a, r_in, r_out, thk: 10.0, z0: first.z, z1: last.z + last.thk });
                }
            }
        }
    }
    // Impingement plates.
    let imp = hx.bundle.as_ref().and_then(|x| x.impingement.clone()).unwrap_or_default();
    let t_imp = match imp.thickness_mm {
        Some(t) if t.is_finite() && t > 0.0 && t <= 50.0 => t,
        Some(_) => return Err(bad("`bundle.impingement.thickness_mm` must be more than 0 and at most 50")),
        None => 6.0,
    };
    // The zones were made from these nozzles in this order (`layout_spec`); two inlets at one
    // azimuth (an H shell) are two zones, each with its own plate.
    for (zone, (a, nps)) in b.spec.zones.clone().into_iter().zip(impingement_nozzles(doc, &imp)) {
        let Some(host) = r.station(&a.host) else { continue };
        let z = triya_vessel::support::axial_z(a, host);
        let n_od = nozzle_od(&nps).unwrap_or(hx.shell_nozzle.1);
        let mut half = n_od / 2.0 + 25.0;
        let bottom = hx.otl / 2.0 - zone.depth + 2.0;
        let outer = bottom + t_imp;
        let room = (hx.id / 2.0 - 2.0).det_powi(2) - outer * outer;
        if room <= 0.0 {
            warnings.push(format!("impingement plate under {}: no room between the tubes and the shell", a.id));
            continue;
        }
        half = half.min(room.sqrt());
        if half < n_od / 2.0 {
            warnings.push(format!("impingement plate under {}: narrower than the nozzle (deepen `bundle.impingement.depth_mm`)", a.id));
        }
        if z - half < za || z + half > zb {
            warnings.push(format!("impingement plate under {}: runs past the tubesheet", a.id));
        }
        b.impingement.push(Impingement { nozzle: a.id.clone(), azimuth_deg: zone.azimuth_deg, z, side: 2.0 * half, thk: t_imp, outer });
    }
    b.derived = derived;
    b.warnings = warnings;
    Ok(b)
}

/// A point of the tubesheet (u, v) at axial `z`, in the world.
pub fn world(z: f64, u: f64, v: f64) -> V3 {
    [z, u * U[1] + v * V[1], u * U[2] + v * V[2]]
}

fn dir_at(az_deg: f64) -> V3 {
    let t = az_deg.to_radians();
    let (u, v) = (t.det_sin(), t.det_cos());
    [0.0, u * U[1] + v * V[1], u * U[2] + v * V[2]]
}

/// A solid rod along the axis at (u, v) from `z` for `len`.
fn rod_at(name: &str, what: &str, z: f64, u: f64, v: f64, r: f64, len: f64) -> Part {
    triya_vessel::support::rod(name, what, world(z, u, v), AXIS, r, len)
}

/// A tube (hollow when `bore` > 0).
fn tube_at(name: &str, what: &str, z: f64, u: f64, v: f64, r: f64, bore: f64, len: f64) -> Part {
    let mut p = rod_at(name, what, z, u, v, r, len);
    if bore > 0.0 {
        p.calls.push(CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": bore, "height": len + 2.0, "base": world(z - 1.0, u, v), "axis": AXIS, "operation": "cut",
                "targets": [name], "name": format!("{name} bore")}),
        });
        p.volume -= PI * bore * bore * len;
        p.stock = Stock::Pipe { od: 2.0 * r, wall: r - bore, length: len, size: None };
    }
    p
}

/// Copies of `p` along `u`, `n` in all, `w` apart, joined into one body (`p.name`) of `n`
/// pieces: a row is one body, so a bundle of 2,000 tubes is a few dozen bodies. Moving bodies
/// into a component is one feature a body, each holding the model's body list, so thousands of
/// bodies ran out of memory there.
fn along_u(p: &mut Part, n: u32, w: f64) {
    if n > 1 {
        p.calls.push(CommandCall {
            id: "solid.pattern.rectangular".into(),
            params: json!({"bodies": [p.name], "dir1": U, "count1": n, "spacing1": w,
                "body_name_template": format!("{} {{i}}", p.name), "name": format!("{} pattern", p.name)}),
        });
        let copies: Vec<String> = (1..n).map(|i| format!("{} {i}", p.name)).collect();
        p.calls.push(CommandCall {
            id: "solid.combine".into(),
            params: json!({"target": p.name, "tools": copies, "operation": "join", "touching": "one_body",
                "name": format!("{} row", p.name)}),
        });
        p.volume *= f64::from(n);
        p.what = format!("{n} x {}", p.what);
    }
}

/// Rows of tubes (`rows`, the first tube of each at `at`) made from one modelled tube: `tube`, on
/// the bundle's axis, is built before the first row of each group of parts ([`chunked`]), copied to
/// where each row starts, and removed after the group's last. A long tube costs the kernel a tenth
/// of a second or more, its copy a few milliseconds. A row that fails so is built on its own.
fn model_one_tube(rows: &mut [Part], at: &[(f64, f64)], tube: &Part) {
    let max = triya_vessel::support::MAX_PARTS;
    for (rows, at) in rows.chunks_mut(max).zip(at.chunks(max)) {
        let last = rows.len().saturating_sub(1);
        if last == 0 {
            continue;
        }
        for (k, (row, &(u, v))) in rows.iter_mut().zip(at).enumerate() {
            let alone = row.clone();
            let mut calls = if k == 0 { tube.calls.clone() } else { Vec::new() };
            calls.push(CommandCall {
                id: "solid.move".into(),
                params: json!({"bodies": [tube.name], "translate": world(0.0, u, v), "copy": true, "name": row.name, "body_name": row.name}),
            });
            // The rest of the row's own steps: its pattern and join.
            calls.extend(row.calls.drain(..).skip(tube.calls.len()));
            if k == last {
                calls.push(CommandCall {
                    id: "solid.remove".into(),
                    params: json!({"bodies": [tube.name], "name": format!("{} removed", tube.name)}),
                });
            }
            row.calls = calls;
            row.fallback = Some(Box::new(alone));
        }
    }
}

/// `part` made as a copy of `first`, moved by `by`; built on its own when that fails.
fn copied(part: Part, first: &Part, by: V3) -> Part {
    Part {
        calls: vec![CommandCall {
            id: "solid.move".into(),
            params: json!({"bodies": [first.name], "translate": by, "copy": true, "name": part.name, "body_name": part.name}),
        }],
        volume: first.volume,
        copy_of: Some(first.name.clone()),
        fallback: Some(Box::new(part.clone())),
        ..part
    }
}

/// Whether parts `i` and `j` are built together ([`chunked`]): a copy is made from a part of its own
/// group, so a group is kept or rebuilt as a whole.
fn same_group(i: usize, j: usize) -> bool {
    i / triya_vessel::support::MAX_PARTS == j / triya_vessel::support::MAX_PARTS
}

/// Bars and spacers cut to the same size (the same stock) are modelled once: the others become
/// copies moved to their `places` (axial, u, v).
fn copy_equal(parts: &mut [Part], places: &[[f64; 3]]) {
    let mut first: Vec<usize> = Vec::new();
    for i in 0..parts.len().min(places.len()) {
        let like = first.iter().copied().find(|&j| same_group(i, j) && same_stock(&parts[i].stock, &parts[j].stock));
        let Some(j) = like else {
            first.push(i);
            continue;
        };
        let (a, b) = (places[j], places[i]);
        parts[i] = copied(parts[i].clone(), &parts[j], world(b[0] - a[0], b[1] - a[1], b[2] - a[2]));
    }
}

/// The same bar or pipe, its length to a thousandth of a millimetre.
fn same_stock(a: &Stock, b: &Stock) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < 1e-3;
    match (a, b) {
        (Stock::Bar { dia: d, length: l }, Stock::Bar { dia: e, length: m }) => near(*d, *e) && near(*l, *m),
        (Stock::Pipe { od: d, wall: t, length: l, .. }, Stock::Pipe { od: e, wall: w, length: m, .. }) => {
            near(*d, *e) && near(*t, *w) && near(*l, *m)
        }
        _ => false,
    }
}

/// Runs of holes in one row, `w` apart, all passing `keep`: (first hole, count).
pub fn runs(holes: &[ts::Hole], w: f64, keep: impl Fn(&ts::Hole) -> bool) -> Vec<(&ts::Hole, u32)> {
    let mut rows: std::collections::BTreeMap<u32, Vec<&ts::Hole>> = std::collections::BTreeMap::new();
    for h in holes.iter().filter(|h| keep(h)) {
        rows.entry(h.row).or_default().push(h);
    }
    let mut out = Vec::new();
    for (_, mut row) in rows {
        row.sort_by(|a, b| a.u.total_cmp(&b.u));
        let mut i = 0;
        while i < row.len() {
            let first = row[i];
            let mut n = 1u32;
            while let (Some(prev), Some(next)) = (row.get(i + n as usize - 1), row.get(i + n as usize)) {
                if ((next.u - prev.u) - w).abs() < 1e-6 { n += 1 } else { break }
            }
            out.push((first, n));
            i += n as usize;
        }
    }
    out
}

/// Split parts into geoms of at most `MAX_PARTS` each: `base`, `base2`, `base3`, ….
fn chunked(id: &dyn Fn(&str) -> String, base: &str, kind: &'static str, host: &str, parts: Vec<Part>) -> Vec<SupportGeom> {
    let mut out = Vec::new();
    for (k, chunk) in parts.chunks(triya_vessel::support::MAX_PARTS).enumerate() {
        let gid = if k == 0 { id(base) } else { id(&format!("{base}{}", k + 1)) };
        let renamed: Vec<Part> = chunk.to_vec();
        out.push(SupportGeom { id: gid, kind, host: host.into(), parts: renamed, params: Vec::new(), warnings: Vec::new(), unverified_table: false });
    }
    out
}

/// The bundle's parts at its level of detail. `id` gives the part id actually used (an id the
/// document already uses gets an `HX-` prefix); `envelope` is E1's envelope part, used as is at
/// the envelope level.
pub fn parts(b: &Bundle, id: &dyn Fn(&str) -> String, envelope: SupportGeom) -> Vec<SupportGeom> {
    let mut out = Vec::new();
    let host = ids::TUBESHEET;
    let name_in = |base: &str, part: &str| body_name(&id(base), part);
    let (z0, z1) = b.z_tubes;
    let (za, _) = b.run;
    let ro = b.od / 2.0;
    let w = b.layout.hole_pitch;
    let first_plate = b.plates.first().map(|p| p.z);
    let last_plate = b.plates.last().map(|p| p.z + p.thk);
    match b.lod {
        Lod::Envelope => out.push(envelope),
        Lod::Outline | Lod::Full => {
            let bore = if b.lod == Lod::Full { ro - b.wall } else { 0.0 };
            let mut tubes = Vec::new();
            let what = if bore > 0.0 { format!("tube OD {:.2} x {:.2}", b.od, b.wall) } else { format!("tube OD {:.2} (solid at outline)", b.od) };
            let mut at = Vec::new();
            for (h, n) in runs(&b.layout.holes, w, |h| h.kind == HoleKind::Tube) {
                let mut p = tube_at(&name_in("TB", &h.id), &what, z0, h.u, h.v, ro, bore, z1 - z0);
                along_u(&mut p, n, w);
                tubes.push(p);
                at.push((h.u, h.v));
            }
            model_one_tube(&mut tubes, &at, &tube_at(&name_in("TB", "tube"), &what, z0, 0.0, 0.0, ro, bore, z1 - z0));
            if let (Some(f), Some(l)) = (first_plate, last_plate) {
                for (h, n) in runs(&b.layout.holes, w, |h| h.kind == HoleKind::Dummy) {
                    let mut p = rod_at(&name_in("TB", &format!("{} dummy", h.id)), &format!("dummy tube OD {:.2}", b.od), f, h.u, h.v, ro, l - f);
                    along_u(&mut p, n, w);
                    tubes.push(p);
                }
            }
            if b.u_bend {
                // Each upper leg's bend: its section revolved half a turn about the bend lane's axis
                // (the line across the bundle at the bends' tangent), patterned along its row.
                for (h, n) in runs(&b.layout.holes, w, |h| h.kind == HoleKind::Tube && h.v > 0.0) {
                    let name = name_in("TB", &format!("{} bend", h.id));
                    let mut calls = vec![CommandCall {
                        id: "sketch.create".into(),
                        params: json!({"name": format!("{name} sketch"), "plane": {"origin": [z1, 0.0, 0.0], "x_dir": [0.0, 1.0, 0.0], "y_dir": [0.0, 0.0, 1.0]}}),
                    }];
                    // Sketch x is world +Y (= −u), y is +Z (= v).
                    calls.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [-h.u, h.v], "radius": ro}) });
                    if bore > 0.0 {
                        calls.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [-h.u, h.v], "radius": bore}) });
                    }
                    calls.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
                    calls.push(CommandCall {
                        id: "solid.revolve".into(),
                        params: json!({"sketch": format!("{}0.sketch", triya_vessel::emit::REF), "axis": {"origin": [z1, 0.0, 0.0], "dir": [0.0, 1.0, 0.0]},
                            "angle": "180 deg", "operation": "new", "name": name, "body_name": name}),
                    });
                    let area = PI * (ro * ro - bore * bore);
                    let mut p = Part {
                        name: name.clone(),
                        what: format!("U-bend R {:.1}", h.v),
                        calls,
                        volume: area * PI * h.v,
                        copies: 1,
                        ..Part::default()
                    };
                    along_u(&mut p, n, w);
                    tubes.push(p);
                }
            }
            out.extend(chunked(id, "TB", "hx_tubes", host, tubes));
        }
    }
    // Baffles and support plates, with their holes.
    let plates = plate_parts(b, &|label: &str| name_in("BF", label));
    if !plates.is_empty() {
        out.extend(chunked(id, "BF", "hx_baffles", host, plates));
    }
    // Tie rods (from the stationary tubesheet's inner face to 1.5 diameters past the last plate)
    // and, below envelope level, the spacers between the plates.
    let (mut rods, mut places) = (Vec::new(), Vec::new());
    if let Some(l) = last_plate {
        let rr = b.tie_rod_d / 2.0;
        let len = l + 1.5 * b.tie_rod_d - za;
        let faces: Vec<(f64, f64)> = b.plates.iter().map(|p| (p.z, p.z + p.thk)).collect();
        for h in b.layout.holes.iter().filter(|h| h.kind == HoleKind::TieRod) {
            let name = name_in("TR", &format!("{} rod", h.id));
            rods.push(rod_at(&name, &format!("tie rod {:.0} dia x {len:.0}", b.tie_rod_d), za, h.u, h.v, rr, len));
            places.push([za, h.u, h.v]);
            if b.lod != Lod::Envelope {
                let s_out = if b.od > b.tie_rod_d + 3.0 { ro } else { rr + 3.0 };
                let s_in = rr + 0.5;
                let mut from = za;
                for (k, (f, t)) in faces.iter().enumerate() {
                    let len = f - from;
                    if len > 1.0 {
                        let name = name_in("TR", &format!("{} spacer {}", h.id, k + 1));
                        rods.push(tube_at(&name, &format!("spacer {:.1} OD x {len:.0}", 2.0 * s_out), from, h.u, h.v, s_out, s_in, len));
                        places.push([from, h.u, h.v]);
                    }
                    from = *t;
                }
            }
        }
    }
    copy_equal(&mut rods, &places);
    if !rods.is_empty() {
        out.extend(chunked(id, "TR", "hx_tie_rods", host, rods));
    }
    // Sealing strips.
    let strips: Vec<Part> = b
        .strips
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let radial = dir_at(s.azimuth_deg);
            triya_vessel::support::plate(
                &name_in("SL", &format!("strip {}", k + 1)),
                &format!("sealing strip {:.0} x {:.0}", s.r_out - s.r_in, s.thk),
                [0.0, 0.0, 0.0],
                AXIS,
                radial,
                &rect([s.z0, s.r_in], [s.z1, s.r_out]),
                s.thk,
                true,
            )
        })
        .collect();
    if !strips.is_empty() {
        out.extend(chunked(id, "SL", "hx_sealing_strips", host, strips));
    }
    // Impingement plates: square, across the nozzle's direction.
    let imps: Vec<Part> = b
        .impingement
        .iter()
        .map(|ip| {
            let d = dir_at(ip.azimuth_deg);
            let across = dir_at(ip.azimuth_deg + 90.0);
            let a = ip.side / 2.0;
            // Sketched on the plane through the outer face: x along the axis, y across; extruded
            // `thk` along x × y = toward the axis.
            let origin = [0.0, d[1] * ip.outer, d[2] * ip.outer];
            triya_vessel::support::plate(
                &name_in("IP", &ip.nozzle),
                &format!("impingement plate {:.0} x {:.0} x {:.0}", ip.side, ip.side, ip.thk),
                origin,
                AXIS,
                across,
                &rect([ip.z - a, -a], [ip.z + a, a]),
                ip.thk,
                false,
            )
        })
        .collect();
    if !imps.is_empty() {
        out.extend(chunked(id, "IP", "hx_impingement", host, imps));
    }
    out
}

/// Holes on one lattice: `cols` columns `w` apart from `u`, a row at each of `rows` (bottom up), and
/// the cells without a hole (`skip`, numbered from 1, up each column, then along the columns).
#[derive(Clone, Debug, PartialEq)]
struct Grid {
    u: f64,
    rows: Vec<f64>,
    cols: u32,
    skip: Vec<u32>,
}

impl Grid {
    fn cells(&self) -> u32 {
        self.cols * self.rows.len() as u32
    }
}

/// The most cells one pattern is given (SolidCraft refuses more than 10,000 instances).
const GRID_CELLS: u32 = 8_000;

/// Holes as few grids: staggered rows make two (each other row half a hole pitch along), so a
/// bundle's thousands of holes are a pattern or two instead of one a row.
fn grids(holes: &[(f64, f64)], w: f64) -> Vec<Grid> {
    use std::collections::BTreeMap;
    const PHASE: f64 = 1e6;
    let mut phases: BTreeMap<i64, BTreeMap<i64, Vec<(f64, f64)>>> = BTreeMap::new();
    for &(u, v) in holes {
        let phase = ((u / w).rem_euclid(1.0) * PHASE).round() as i64 % PHASE as i64;
        phases.entry(phase).or_default().entry((v * 1e4).round() as i64).or_default().push((u, v));
    }
    let mut out = Vec::new();
    for rows in phases.into_values() {
        let rows: Vec<Vec<(f64, f64)>> = rows.into_values().collect();
        let us = || rows.iter().flatten().map(|h| h.0);
        let (lo, hi) = (us().fold(f64::INFINITY, f64::min), us().fold(f64::NEG_INFINITY, f64::max));
        let col = |u: f64| ((u - lo) / w).round() as u32;
        let cols = col(hi) + 1;
        for band in rows.chunks((GRID_CELLS / cols).max(1) as usize) {
            let n = band.len() as u32;
            let full: std::collections::BTreeSet<u32> =
                band.iter().zip(0u32..).flat_map(|(row, j)| row.iter().map(move |h| col(h.0) * n + j + 1)).collect();
            out.push(Grid {
                u: lo,
                rows: band.iter().filter_map(|r| r.first().map(|h| h.1)).collect(),
                cols,
                skip: (1..=cols * n).filter(|i| !full.contains(i)).collect(),
            });
        }
    }
    out
}

/// How far a drill sticks out of the plate at each end, so that no two faces coincide.
const DRILL_OVER: f64 = 5.0;

/// One body holding a drill of diameter `dia` at each of `holes`, from `from` to `to` along the
/// axis, and the bodies made on the way that are not part of it. A plate is cut by it in one go: a
/// cut costs a check of the whole plate, and SolidCraft cuts a longer list of tools in groups of 32,
/// each group paying for the holes before it (2,000 holes, one plate: see `PROGRESS.md`,
/// Measurements). One cylinder is modelled a grid; the rest are copies.
fn drill_body(out: &mut Vec<CommandCall>, name: &str, holes: &[(f64, f64)], w: f64, dia: f64, from: f64, to: f64) -> (Vec<String>, Vec<String>) {
    let (mut members, mut spare) = (Vec::new(), Vec::new());
    for (k, g) in grids(holes, w).iter().enumerate() {
        let Some(&v0) = g.rows.first() else { continue };
        let seed = if k == 0 { name.to_string() } else { format!("{name} {}", (b'a' + (k % 26) as u8) as char) };
        out.push(CommandCall {
            id: "solid.cylinder".into(),
            params: json!({"radius": dia / 2.0, "height": to - from, "base": world(from, g.u, v0), "axis": AXIS, "operation": "new",
                "name": seed, "body_name": seed}),
        });
        // The first cell is the cylinder itself, which a pattern cannot skip.
        if g.skip.first() == Some(&1) {
            spare.push(seed.clone())
        } else {
            members.push(seed.clone())
        }
        if g.cells() < 2 {
            continue;
        }
        let gaps: Vec<f64> = g.rows.windows(2).map(|r| r[1] - r[0]).collect();
        let mut p = json!({"bodies": [seed], "dir1": U, "count1": g.cols, "spacing1": w, "body_name_template": format!("{seed} {{i}}"),
            "skip": g.skip.iter().filter(|i| **i > 1).collect::<Vec<_>>(), "name": format!("{seed} pattern")});
        if !gaps.is_empty() {
            p["dir2"] = json!(V);
            p["count2"] = json!(g.rows.len());
            p["distance2"] = json!("count_list");
            p["spacing_list2"] = json!(gaps);
        }
        out.push(CommandCall { id: "solid.pattern.rectangular".into(), params: p });
        members.extend((2..=g.cells()).filter(|i| g.skip.binary_search(i).is_err()).map(|i| format!("{seed} {}", i - 1)));
    }
    (members, spare)
}

/// `plate` cut by one body with every drill (`members`, joined), which is then removed with the
/// `spare` bodies.
fn cut_once(out: &mut Vec<CommandCall>, plate: &str, (members, spare): (Vec<String>, Vec<String>)) {
    let Some((tool, rest)) = members.split_first() else { return };
    if !rest.is_empty() {
        out.push(CommandCall {
            id: "solid.combine".into(),
            params: json!({"target": tool, "tools": rest, "operation": "join", "touching": "one_body", "name": format!("{plate} drills")}),
        });
    }
    let gone: Vec<&String> = std::iter::once(tool).chain(&spare).collect();
    out.push(CommandCall {
        id: "solid.combine".into(),
        params: json!({"target": plate, "tools": [tool], "operation": "cut", "keep_tools": true, "name": format!("{plate} holes")}),
    });
    out.push(CommandCall { id: "solid.remove".into(), params: json!({"bodies": gone, "name": format!("{plate} drills removed")}) });
}

/// A hole of a baffle or support plate: where it is and its radius (`None`: no hole there).
fn plate_hole(b: &Bundle, h: &ts::Hole) -> Option<f64> {
    match h.kind {
        HoleKind::Tube | HoleKind::Dummy => Some((b.od + rules::BAFFLE_HOLE_CLEARANCE) / 2.0),
        HoleKind::TieRod => Some((b.tie_rod_d + 2.0) / 2.0),
        _ => None,
    }
}

/// The baffles and support plates, `name` giving each piece's body name. At outline and full level
/// they have their holes (outline: the outer row's and the tie rods'). A bundle has few distinct
/// plates (single segmental baffles alternate between two), so each is drawn and drilled once and
/// the plates like it are copies moved along the axis. A plate the kernel cannot drill, and one
/// whose copy fails, is built plain.
fn plate_parts(b: &Bundle, name: &dyn Fn(&str) -> String) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    // Each distinct piece: its place in `parts`, its shape and its axial position.
    let mut made: Vec<(usize, &Piece, f64, f64)> = Vec::new();
    for pl in &b.plates {
        for pc in &pl.pieces {
            let label = if pc.label.is_empty() { pl.mark.clone() } else { format!("{} {}", pl.mark, pc.label) };
            let body = name(&label);
            let what = match pl.kind {
                PlateKind::Baffle => format!("baffle {:.0} OD x {:.0} thk, cut {:.0} %", b.baffle_od, pl.thk, b.cut_pct),
                PlateKind::Support => format!("support plate {:.0} OD x {:.0} thk", b.baffle_od, pl.thk),
            };
            // Sketched in (u, v) on the plate's mid-plane: x = u (world −Y), y = v (world +Z).
            let plain = triya_vessel::support::plate(&body, &what, [pl.z + pl.thk / 2.0, 0.0, 0.0], U, V, &pc.segs, pl.thk, true);
            let like = made
                .iter()
                .find(|(k, p, thk, _)| same_group(*k, parts.len()) && p.cuts == pc.cuts && p.segs == pc.segs && (thk - pl.thk).abs() < 1e-9);
            let part = if let Some((k, _, _, z)) = like {
                copied(plain, &parts[*k], [pl.z - z, 0.0, 0.0])
            } else {
                made.push((parts.len(), pc, pl.thk, pl.z));
                drilled(b, pl, pc, plain)
            };
            parts.push(part);
        }
    }
    parts
}

/// The plate piece `plain` with its holes, the piece without them its fallback.
fn drilled(b: &Bundle, pl: &Plate, pc: &Piece, plain: Part) -> Part {
    if b.lod == Lod::Envelope || !b.drill_plates {
        return plain;
    }
    let mut part = Part { fallback: Some(Box::new(plain.clone())), ..plain };
    // Tube and tie-rod holes, by radius: a drill body has one diameter.
    let mut sizes: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for h in b.layout.holes.iter().filter(|h| b.lod == Lod::Full || h.outer || h.kind == HoleKind::TieRod) {
        let Some(r) = plate_hole(b, h) else { continue };
        let area = hole_area_in(&pc.cuts, h.u, h.v, r);
        if area <= 0.0 {
            continue;
        }
        part.volume -= area * pl.thk;
        match sizes.iter_mut().find(|s| s.0 == r) {
            Some(s) => s.1.push((h.u, h.v)),
            None => sizes.push((r, vec![(h.u, h.v)])),
        }
    }
    let (mut members, mut spare) = (Vec::new(), Vec::new());
    for (k, (r, holes)) in sizes.iter().enumerate() {
        let name = format!("{} drill {}", part.name, k + 1);
        let (m, s) = drill_body(&mut part.calls, &name, holes, b.layout.hole_pitch, 2.0 * r, pl.z - DRILL_OVER, pl.z + pl.thk + DRILL_OVER);
        members.extend(m);
        spare.extend(s);
    }
    cut_once(&mut part.calls, &part.name, (members, spare));
    part
}

/// The holes of the tubesheet body `sheet`, `z` to `z + thk` along the axis, and the volume they
/// take: every tube and plug hole at full level, the outer row's at outline level, none in the
/// envelope.
pub fn tubesheet_holes(b: &Bundle, sheet: &str, z: f64, thk: f64) -> (Vec<CommandCall>, f64) {
    let mut out = Vec::new();
    if b.lod == Lod::Envelope {
        return (out, 0.0);
    }
    let holes: Vec<(f64, f64)> =
        b.layout.holes.iter().filter(|h| h.kind.in_tubesheet() && (b.lod == Lod::Full || h.outer)).map(|h| (h.u, h.v)).collect();
    let dia = b.od + rules::TS_HOLE_CLEARANCE;
    let drills = drill_body(&mut out, &format!("{sheet} drill"), &holes, b.layout.hole_pitch, dia, z - DRILL_OVER, z + thk + DRILL_OVER);
    cut_once(&mut out, sheet, drills);
    (out, PI / 4.0 * dia * dia * thk * holes.len() as f64)
}

/// `part`, a tubesheet that is no element of the stack (a floating one, a double tubesheet's inner
/// plate), with its holes; without them when the kernel cannot cut them.
pub fn drill_tubesheet(b: &Bundle, part: &mut Part, z: f64, thk: f64) {
    let (calls, volume) = tubesheet_holes(b, &part.name, z, thk);
    if !calls.is_empty() {
        part.fallback = Some(Box::new(part.clone()));
        part.calls.extend(calls);
        part.volume -= volume;
    }
}

/// The element hook (`triya_vessel::ext::register_element`): the holes of the tubesheets in the
/// stack, part of the element, so they are cut again only when the layout or the tubesheet changes.
pub fn element_hook(doc: &VesselDoc, r: &Resolved, st: &triya_vessel::eval::Station) -> triya_vessel::Result<Vec<CommandCall>> {
    if st.id != ids::TUBESHEET && st.id != ids::REAR_TUBESHEET {
        return Ok(Vec::new());
    }
    let Some(read) = crate::model::HxSpec::of(doc) else { return Ok(Vec::new()) };
    let (d, spec) = read?;
    let hx = spec.resolve(d)?;
    if hx.lod == Lod::Envelope {
        return Ok(Vec::new());
    }
    let b = resolve(&hx, doc, r)?;
    Ok(tubesheet_holes(&b, &format!("Vessel {}", st.id), st.z_from, st.z_to - st.z_from).0)
}

/// The area of a hole of radius `r` at (u, v) that lies in a convex piece (exact for a hole
/// crossing one cut line; the piece's disc edge is never reached by a tube).
pub fn hole_area_in(cuts: &[HalfPlane], u: f64, v: f64, r: f64) -> f64 {
    let mut a = PI * r * r;
    for c in cuts {
        // Signed distance of the centre inside the half-plane.
        let d = c.n[0] * u + c.n[1] * v - c.d;
        if d >= r {
            continue;
        }
        if d <= -r {
            return 0.0;
        }
        // The cap beyond the line, at distance d from the centre (d may be negative).
        let cap = |d: f64| r * r * (d / r).clamp(-1.0, 1.0).det_acos() - d * (r * r - d * d).max(0.0).sqrt();
        a -= cap(d);
    }
    a.max(0.0)
}

/// What the bundle weighs and holds, from the layout (whatever the level of detail).
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct BomLine {
    pub part: String,
    pub description: String,
    pub qty: u32,
    /// Each, mm (tubes: straight length; U-tubes: developed length, legs and bend).
    pub length_mm: Option<f64>,
    pub volume_mm3: f64,
    pub weight_kg: f64,
    pub material: String,
    /// Where its mass is centred (model mm; Plan-2 G.1).
    pub cog: V3,
    /// What it is cut from (the material take-off, Plan-2 G.2; not in the bundle's reply).
    #[serde(skip)]
    #[schemars(skip)]
    pub stock: Stock,
}

/// A tube's take-off size.
fn tube_size(b: &Bundle) -> String {
    format!("tube OD {:.2} x {:.2}", b.od, b.wall)
}

/// The mean (u, v) of the holes `pick` chooses ((0, 0) for none).
fn hole_mean(b: &Bundle, pick: impl Fn(&ts::Hole) -> bool) -> (f64, f64) {
    let (mut n, mut u, mut v) = (0.0, 0.0, 0.0);
    for h in b.layout.holes.iter().filter(|h| pick(h)) {
        n += 1.0;
        u += h.u;
        v += h.v;
    }
    if n > 0.0 { (u / n, v / n) } else { (0.0, 0.0) }
}

fn kg(v: f64, material: &str) -> f64 {
    triya_vessel::bom::kg(v, triya_vessel::bom::density(material))
}

/// The bundle's bill of materials: tubes, tie rods, spacers, baffles and support plates (net of
/// their holes), sealing strips, impingement plates, dummy tubes.
pub fn bom(b: &Bundle, hx: &Hx, doc: &VesselDoc) -> Vec<BomLine> {
    let mat = doc.global.default_material.clone();
    let tube_mat = hx.tubes.material.clone().unwrap_or_else(|| mat.clone());
    let (z0, z1) = b.z_tubes;
    let ro = b.od / 2.0;
    let ri = (ro - b.wall).max(0.0);
    let ring = PI * (ro * ro - ri * ri);
    let mut out = Vec::new();
    let c = &b.layout.counts;
    let straight = z1 - z0;
    if c.tube_holes > 0 {
        if b.u_bend {
            // Each U-tube: two legs and a bend of radius = its upper leg's height.
            let mut total_len = 0.0;
            // The legs' centre and each bend's (a half circle's centroid, 2R/π past the tangent).
            let mut moment = 0.0;
            for h in b.layout.holes.iter().filter(|h| h.kind == HoleKind::Tube && h.v > 0.0) {
                total_len += 2.0 * straight + PI * h.v;
                moment += 2.0 * straight * (z0 + z1) / 2.0 + PI * h.v * (z1 + 2.0 * h.v / PI);
            }
            let z_mid = if total_len > 0.0 { moment / total_len } else { (z0 + z1) / 2.0 };
            let n = c.tubes.max(1);
            out.push(BomLine {
                part: "TB".into(),
                description: format!("U-tube OD {:.2} x {:.2}, legs {straight:.0}, bends R {:.0} … {:.0}", b.od, b.wall, min_v(b), max_v(b)),
                qty: c.tubes,
                length_mm: Some(total_len / f64::from(n)),
                volume_mm3: ring * total_len,
                weight_kg: kg(ring * total_len, &tube_mat),
                material: tube_mat.clone(),
                cog: world(z_mid, 0.0, 0.0),
                stock: Stock::Pipe { od: b.od, wall: b.wall, length: total_len / f64::from(n), size: Some(tube_size(b)) },
            });
        } else {
            let v = ring * straight * f64::from(c.tubes);
            out.push(BomLine {
                part: "TB".into(),
                description: format!("tube OD {:.2} x {:.2} x {straight:.0}", b.od, b.wall),
                qty: c.tubes,
                length_mm: Some(straight),
                volume_mm3: v,
                weight_kg: kg(v, &tube_mat),
                material: tube_mat.clone(),
                cog: {
                    let (u, w) = hole_mean(b, |h| h.kind == HoleKind::Tube);
                    world((z0 + z1) / 2.0, u, w)
                },
                stock: Stock::Pipe { od: b.od, wall: b.wall, length: straight, size: Some(tube_size(b)) },
            });
        }
    }
    let span = match (b.plates.first(), b.plates.last()) {
        (Some(f), Some(l)) => Some((f.z, l.z + l.thk)),
        _ => None,
    };
    if c.dummies > 0
        && let Some((f, l)) = span
    {
        let v = PI * ro * ro * (l - f) * f64::from(c.dummies);
        out.push(BomLine {
            part: "TB".into(),
            description: format!("dummy tube OD {:.2} (solid bar) x {:.0}", b.od, l - f),
            qty: c.dummies,
            length_mm: Some(l - f),
            volume_mm3: v,
            weight_kg: kg(v, &mat),
            material: mat.clone(),
            cog: {
                let (u, w) = hole_mean(b, |h| h.kind == HoleKind::Dummy);
                world((f + l) / 2.0, u, w)
            },
            stock: Stock::Bar { dia: b.od, length: l - f },
        });
    }
    if c.tie_rods > 0
        && let Some((_, l)) = span
    {
        let rr = b.tie_rod_d / 2.0;
        let len = l + 1.5 * b.tie_rod_d - b.run.0;
        let v = PI * rr * rr * len * f64::from(c.tie_rods);
        out.push(BomLine {
            part: "TR".into(),
            description: format!("tie rod {:.0} dia x {len:.0}", b.tie_rod_d),
            qty: c.tie_rods,
            length_mm: Some(len),
            volume_mm3: v,
            weight_kg: kg(v, &mat),
            material: mat.clone(),
            cog: {
                let (u, w) = hole_mean(b, |h| h.kind == HoleKind::TieRod);
                world(b.run.0 + len / 2.0, u, w)
            },
            stock: Stock::Bar { dia: b.tie_rod_d, length: len },
        });
        // Spacers: every gap from the tubesheet to the last plate, on every tie rod.
        let s_out = if b.od > b.tie_rod_d + 3.0 { ro } else { rr + 3.0 };
        let s_in = rr + 0.5;
        let mut total = 0.0;
        let mut from = b.run.0;
        let mut pieces = 0u32;
        for p in &b.plates {
            if p.z - from > 1.0 {
                total += p.z - from;
                pieces += 1;
            }
            from = p.z + p.thk;
        }
        if pieces > 0 {
            let v = PI * (s_out * s_out - s_in * s_in) * total * f64::from(c.tie_rods);
            out.push(BomLine {
                part: "TR".into(),
                description: format!("spacer {:.1} OD x {:.1} ID, {pieces} a rod, {total:.0} mm a rod", 2.0 * s_out, 2.0 * s_in),
                qty: pieces * c.tie_rods,
                length_mm: Some(total / f64::from(pieces)),
                volume_mm3: v,
                weight_kg: kg(v, &mat),
                material: mat.clone(),
                cog: {
                    let (u, w) = hole_mean(b, |h| h.kind == HoleKind::TieRod);
                    world((b.run.0 + from) / 2.0, u, w)
                },
                stock: Stock::Pipe { od: 2.0 * s_out, wall: s_out - s_in, length: total / f64::from(pieces), size: None },
            });
        }
    }
    // Plates, net of their holes.
    let bf = (b.od + rules::BAFFLE_HOLE_CLEARANCE) / 2.0;
    let tr = (b.tie_rod_d + 2.0) / 2.0;
    for kind in [PlateKind::Baffle, PlateKind::Support] {
        let mine: Vec<&Plate> = b.plates.iter().filter(|p| p.kind == kind).collect();
        if mine.is_empty() {
            continue;
        }
        let mut v = 0.0;
        let mut moment = 0.0;
        for p in &mine {
            let before = v;
            for pc in &p.pieces {
                let mut a = pc.area;
                for h in &b.layout.holes {
                    let r = match h.kind {
                        HoleKind::Tube | HoleKind::Dummy => bf,
                        HoleKind::TieRod => tr,
                        _ => continue,
                    };
                    a -= hole_area_in(&pc.cuts, h.u, h.v, r);
                }
                v += a * p.thk;
            }
            moment += (v - before) * (p.z + p.thk / 2.0);
        }
        let (word, mark) = match kind {
            PlateKind::Baffle => (format!("{:?} baffle", b.baffle_kind).replace("Segmental", " segmental").to_lowercase(), "BF"),
            PlateKind::Support => ("support plate".to_string(), "BF"),
        };
        out.push(BomLine {
            part: mark.into(),
            description: format!("{word} {:.0} OD x {:.0} thk", b.baffle_od, b.plate_thk),
            qty: mine.len() as u32,
            length_mm: None,
            volume_mm3: v,
            weight_kg: kg(v, &mat),
            material: mat.clone(),
            cog: world(if v > 0.0 { moment / v } else { 0.0 }, 0.0, 0.0),
            stock: Stock::Plate { thk: b.plate_thk },
        });
    }
    if !b.strips.is_empty() {
        let v: f64 = b.strips.iter().map(|s| (s.r_out - s.r_in) * s.thk * (s.z1 - s.z0)).sum();
        let s0 = &b.strips[0];
        out.push(BomLine {
            part: "SL".into(),
            description: format!("sealing strip {:.0} x {:.0} x {:.0}", s0.r_out - s0.r_in, s0.thk, s0.z1 - s0.z0),
            qty: b.strips.len() as u32,
            length_mm: Some(s0.z1 - s0.z0),
            volume_mm3: v,
            weight_kg: kg(v, &mat),
            material: mat.clone(),
            cog: world((s0.z0 + s0.z1) / 2.0, 0.0, 0.0),
            stock: Stock::Plate { thk: s0.thk },
        });
    }
    for ip in &b.impingement {
        let v = ip.side * ip.side * ip.thk;
        out.push(BomLine {
            part: "IP".into(),
            description: format!("impingement plate {:.0} x {:.0} x {:.0} under {}", ip.side, ip.side, ip.thk, ip.nozzle),
            qty: 1,
            length_mm: None,
            volume_mm3: v,
            weight_kg: kg(v, &mat),
            material: mat.clone(),
            cog: world(ip.z, 0.0, 0.0),
            stock: Stock::Plate { thk: ip.thk },
        });
    }
    out
}

fn min_v(b: &Bundle) -> f64 {
    b.layout.holes.iter().filter(|h| h.kind == HoleKind::Tube && h.v > 0.0).map(|h| h.v).fold(f64::INFINITY, f64::min)
}

fn max_v(b: &Bundle) -> f64 {
    b.layout.holes.iter().filter(|h| h.kind == HoleKind::Tube && h.v > 0.0).map(|h| h.v).fold(0.0, f64::max)
}

/// The ids of the parts this module makes (the vessel BOM weighs them from [`bom`] instead of their
/// bodies, which change with the level of detail).
pub const PART_IDS: [&str; 5] = ["TB", "BF", "TR", "SL", "IP"];

/// Whether a part id (`TB`, `TB2`, `HX-BF`) is one of the bundle's.
pub fn is_bundle_part(id: &str) -> bool {
    let id = id.strip_prefix("HX-").unwrap_or(id);
    PART_IDS.iter().any(|p| id.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit())))
}

/// The vessel BOM hook (`triya_vessel::ext::register_bom`): the bundle's lines from its layout;
/// the bundle's bodies (which change with the level of detail) are not weighed. For the weights
/// (Plan-2 G.1) it also says which lines come out with the bundle, which side each station's
/// inside is on, and the liquid the stations do not show: the tubes' bores on the tube side, the
/// tubes' and plates' metal off the shell side.
pub fn bom_hook(doc: &VesselDoc, r: &Resolved) -> Option<triya_vessel::ext::BomExtra> {
    let (d, spec) = crate::model::HxSpec::of(doc)?.ok()?;
    let hx = spec.resolve(d).ok()?;
    let b = resolve(&hx, doc, r).ok()?;
    let lines = bom(&b, &hx, doc);
    let mut side_volumes = Vec::new();
    let axial = |c: V3| c[0];
    for l in &lines {
        let z = axial(l.cog);
        match (&l.stock, l.part.as_str()) {
            // A tube: its bore holds tube-side liquid, its outside displaces shell-side liquid.
            (Stock::Pipe { od, wall, length, .. }, "TB") => {
                let n = f64::from(l.qty);
                let bore = (od - 2.0 * wall).max(0.0);
                side_volumes.push((Side::Tube, PI / 4.0 * bore * bore * length * n, z));
                side_volumes.push((Side::Shell, -PI / 4.0 * od * od * length * n, z));
            }
            _ => side_volumes.push((Side::Shell, -l.volume_mm3, z)),
        }
    }
    let items = lines
        .into_iter()
        .map(|l| triya_vessel::bom::Item {
            id: l.part,
            body: None,
            description: l.description,
            density: triya_vessel::bom::density(&l.material),
            material: l.material,
            qty: l.qty,
            basis: "tube layout",
            volume_mm3: Some(l.volume_mm3),
            handbook_mm3: Some(l.volume_mm3),
            handbook_rule: Some("closed form from the tube layout".into()),
            cog: Some(l.cog),
            kind: "bundle".into(),
            stock: l.stock,
        })
        .collect();
    let (doc_b, hx_b, hx_s) = (doc.clone(), hx.clone(), hx.clone());
    let removable = crate::assembly::removable(&hx);
    Some(triya_vessel::ext::BomExtra {
        items,
        replaces: is_bundle_part,
        // A removable bundle: what comes out when it is pulled; a fixed one: the bundle's parts.
        bundle: Some(Box::new(move |it: &triya_vessel::bom::Item| match it.body.as_deref() {
            None => is_bundle_part(&it.id),
            Some(body) if removable => crate::assembly::pulled(&doc_b, &hx_b, body),
            Some(body) => crate::assembly::role(&doc_b, &hx_b, body) == Some(crate::assembly::Role::Bundle),
        })),
        side_of: Some(Box::new(move |id: &str| crate::assembly::side(&hx_s, id))),
        side_volumes,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    /// The holes the grids stand for, in order.
    fn holes_of(grids: &[Grid], w: f64) -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        for g in grids {
            let n = g.rows.len() as u32;
            for i in (1..=g.cells()).filter(|i| !g.skip.contains(i)) {
                let (c, r) = ((i - 1) / n, (i - 1) % n);
                out.push((((g.u + f64::from(c) * w) * 1e3).round() as i64, (g.rows[r as usize] * 1e3).round() as i64));
            }
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn grids_hold_every_hole_once() {
        // A staggered lattice in a circle, a pass lane across it: two grids.
        let (w, h) = (31.75, 27.5);
        let mut holes: Vec<(f64, f64)> = Vec::new();
        for j in -20i32..=20 {
            for i in -20i32..=20 {
                let u = (f64::from(i) + 0.5 * f64::from(j.rem_euclid(2))) * w;
                let v = f64::from(j) * h + if j > 0 { 17.3 } else { 0.0 };
                if u * u + v * v < 500.0 * 500.0 && (i, j) != (3, 4) {
                    holes.push((u, v));
                }
            }
        }
        let g = grids(&holes, w);
        assert_eq!(g.len(), 2, "{g:?}");
        let mut want: Vec<(i64, i64)> = holes.iter().map(|h| ((h.0 * 1e3).round() as i64, (h.1 * 1e3).round() as i64)).collect();
        want.sort_unstable();
        assert_eq!(holes_of(&g, w), want);
        // No pattern is asked for more instances than SolidCraft takes.
        let many: Vec<(f64, f64)> = (0..200).flat_map(|i| (0..150).map(move |j| (f64::from(i) * w, f64::from(j) * w))).collect();
        let g = grids(&many, w);
        assert!(g.len() > 1 && g.iter().all(|g| g.cells() <= GRID_CELLS));
        assert_eq!(holes_of(&g, w).len(), many.len());
        assert!(grids(&[], w).is_empty());
    }
}
