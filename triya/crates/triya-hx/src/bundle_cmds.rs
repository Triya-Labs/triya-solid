// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The bundle commands (Plan-2 E2): `hx.layout` reads the tube layout, the baffles and the bundle's
//! bill of materials; `hx.tube.set`, `hx.bundle.set` and `hx.baffles.set` change the block's
//! `tubes`, `bundle` and `baffles` objects (only the keys given; `null` goes back to the derived
//! default); `hx.lod` picks the level of detail and regenerates. Each change runs `hx.set`
//! inside it, so it is one undo step and composes the stack again like any other change.

use cad_geom::det::DetMath as _;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use solidcraft_engine::params::bad;
use solidcraft_engine::{EngineError, Session};
use triya_shapes::tubesheet::{HoleKind, LaneKind};

use crate::bundle::{self, BomLine, Lod};
use crate::commands::{hx_err, parse, sub};
use crate::model::{Hx, HxSpec};
use crate::rules::DERIVED_NOTE;

fn current(s: &Session, cmd: &str) -> solidcraft_engine::Result<(triya_vessel::model::VesselDoc, Hx)> {
    let doc = triya_vessel::commands::stored_doc(s)?;
    let (d, spec) = HxSpec::of(&doc).ok_or_else(|| bad(cmd, "the design has no exchanger (hx.new first)"))?.map_err(|e| hx_err(cmd, e))?;
    let hx = spec.resolve(d).map_err(|e| hx_err(cmd, e))?;
    Ok((doc, hx))
}

fn reply<T: Serialize>(r: &T) -> solidcraft_engine::Result<Value> {
    serde_json::to_value(r).map_err(|e| EngineError::Other(e.to_string()))
}

/// Lay `patch` over the block's object `key` (a `null` value removes that key) and store it with
/// `hx.set`.
fn merge(s: &mut Session, cmd: &str, key: &str, patch: Map<String, Value>) -> solidcraft_engine::Result<Value> {
    let doc = triya_vessel::commands::stored_doc(s)?;
    let x = doc.exchanger.clone().ok_or_else(|| bad(cmd, "the design has no exchanger (hx.new first)"))?;
    let mut obj = match x.fields.get(key) {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    for (k, v) in patch {
        if v.is_null() {
            obj.remove(&k);
        } else {
            obj.insert(k, v);
        }
    }
    let value = if obj.is_empty() { Value::Null } else { Value::Object(obj) };
    // The bundle and baffle settings do not change the stack: check them against it first, so
    // a refused value leaves the design as it was.
    if key == "bundle" || key == "baffles" {
        let mut trial = doc.clone();
        if let Some(x) = trial.exchanger.as_mut() {
            if value.is_null() {
                x.fields.remove(key);
            } else {
                x.fields.insert(key.to_string(), value.clone());
            }
        }
        if let Some(read) = HxSpec::of(&trial) {
            let hx = read.and_then(|(d, sp)| sp.resolve(d)).map_err(|e| bad(cmd, e.to_string()))?;
            let r = triya_vessel::eval::resolve(&trial).map_err(|e| bad(cmd, e.to_string()))?;
            bundle::resolve(&hx, &trial, &r).map_err(|e| bad(cmd, e.to_string()))?;
        }
    }
    sub(s, "hx.set", json!({"fields": {key: value}})).map_err(|e| match e {
        EngineError::BadParams { msg, .. } => bad(cmd, msg),
        other => other,
    })
}

/// The given keys of a params struct, as a patch (absent keys are not in it; `null` is kept).
fn keys_of(p: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut m = Map::new();
    if let Some(o) = p.as_object() {
        for k in keys {
            if let Some(v) = o.get(*k) {
                m.insert((*k).to_string(), v.clone());
            }
        }
    }
    m
}

// ---- hx.layout ----------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct LayoutParams {
    /// List every hole (default true; false for the counts only).
    #[serde(default)]
    pub holes: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HoleReply {
    pub id: String,
    pub u: f64,
    pub v: f64,
    /// tube, plug, removed, tie_rod or dummy.
    pub kind: String,
    pub pass: u32,
    pub outer: bool,
    pub edited: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LaneReply {
    /// pass, u_bend, longitudinal or vertical.
    pub kind: String,
    /// v of a horizontal lane, u of a vertical one (mm).
    pub at_mm: f64,
    /// Tube centre to tube centre across it.
    pub width_mm: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CountsReply {
    /// Straight tubes, or U-tubes.
    pub tubes: u32,
    /// Tubesheet holes with a tube (a U-bundle: two per U-tube).
    pub tube_holes: u32,
    pub plugged: u32,
    pub removed: u32,
    pub tie_rods: u32,
    pub dummies: u32,
    /// Tube holes per pass, pass 1 first.
    pub per_pass: Vec<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlateReply {
    pub mark: String,
    /// baffle or support.
    pub kind: String,
    /// The face toward the front, from the datum (mm).
    pub at_mm: f64,
    pub pieces: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BafflesReply {
    pub kind: String,
    pub orientation: String,
    pub cut_pct: f64,
    pub od_mm: f64,
    pub thickness_mm: f64,
    pub spacing_mm: f64,
    pub inlet_mm: f64,
    pub outlet_mm: f64,
    pub plates: Vec<PlateReply>,
    /// Whether the plates get their holes at this level of detail.
    pub drilled: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LayoutReply {
    pub designation: String,
    pub lod: String,
    pub otl_mm: f64,
    pub shell_id_mm: f64,
    pub tube_od_mm: f64,
    pub tube_wall_mm: f64,
    pub pitch_mm: f64,
    pub layout_deg: f64,
    pub passes: u32,
    pub u_bundle: bool,
    /// Rows apart and holes in a row apart.
    pub row_pitch_mm: f64,
    pub hole_pitch_mm: f64,
    pub lanes: Vec<LaneReply>,
    pub counts: CountsReply,
    pub tie_rod_mm: f64,
    /// The impingement zones: [azimuth deg, depth mm, half width mm].
    pub zones: Vec<[f64; 3]>,
    pub baffles: Option<BafflesReply>,
    /// The bundle's bill of materials, from the layout (whatever the level of detail).
    pub bom: Vec<BomLine>,
    pub bundle_weight_kg: f64,
    pub holes: Vec<HoleReply>,
    pub derived: Vec<String>,
    pub note: String,
    pub warnings: Vec<String>,
}

fn lane_word(k: LaneKind) -> &'static str {
    match k {
        LaneKind::Pass => "pass",
        LaneKind::UBend => "u_bend",
        LaneKind::Longitudinal => "longitudinal",
        LaneKind::Vertical => "vertical",
    }
}

/// The layout reply for the exchanger in `doc` (the tubesheet editor calls this directly).
pub fn layout_reply(doc: &triya_vessel::model::VesselDoc, hx: &Hx, with_holes: bool) -> crate::Result<LayoutReply> {
    let (spec, l, mut derived, mut warnings) = bundle::layout(hx, doc)?;
    // The plates and the BOM need the stack's stations; a stack that does not resolve still shows
    // its layout.
    let (baffles, bom, tie_rod) =
        match triya_vessel::eval::resolve(doc).map_err(|e| e.to_string()).and_then(|r| bundle::resolve(hx, doc, &r).map_err(|e| e.to_string())) {
            Ok(b) => {
                derived = b.derived.clone();
                warnings = b.warnings.clone();
                let bom = bundle::bom(&b, hx, doc);
                let br = BafflesReply {
                    kind: serde_json::to_value(b.baffle_kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(),
                    orientation: serde_json::to_value(b.orientation).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(),
                    cut_pct: b.cut_pct,
                    od_mm: b.baffle_od,
                    thickness_mm: b.plate_thk,
                    spacing_mm: b.spacing,
                    inlet_mm: b.inlet,
                    outlet_mm: b.outlet,
                    drilled: b.lod != Lod::Envelope && b.drill_plates,
                    plates: b
                        .plates
                        .iter()
                        .map(|p| PlateReply {
                            mark: p.mark.clone(),
                            kind: match p.kind {
                                bundle::PlateKind::Baffle => "baffle".into(),
                                bundle::PlateKind::Support => "support".into(),
                            },
                            at_mm: p.z,
                            pieces: p.pieces.len(),
                        })
                        .collect(),
                };
                (Some(br), bom, b.tie_rod_d)
            }
            Err(e) => {
                warnings.push(format!("baffles and BOM: {e}"));
                (None, Vec::new(), crate::rules::tie_rods(hx.id, hx.tubes.od_mm).1)
            }
        };
    let c = &l.counts;
    Ok(LayoutReply {
        designation: hx.d.to_string(),
        lod: hx.lod.word().into(),
        otl_mm: hx.otl,
        shell_id_mm: hx.id,
        tube_od_mm: hx.tubes.od_mm,
        tube_wall_mm: hx.tube_wall,
        pitch_mm: hx.pitch,
        layout_deg: hx.tubes.layout_deg,
        passes: hx.tubes.passes,
        u_bundle: spec.u_bundle,
        row_pitch_mm: l.row_pitch,
        hole_pitch_mm: l.hole_pitch,
        lanes: l.lanes.iter().map(|x| LaneReply { kind: lane_word(x.kind).into(), at_mm: x.at, width_mm: x.width }).collect(),
        counts: CountsReply {
            tubes: c.tubes,
            tube_holes: c.tube_holes,
            plugged: c.plugged,
            removed: c.removed,
            tie_rods: c.tie_rods,
            dummies: c.dummies,
            per_pass: c.per_pass.clone(),
        },
        tie_rod_mm: tie_rod,
        zones: spec.zones.iter().map(|z| [z.azimuth_deg, z.depth, z.half_width]).collect(),
        baffles,
        bundle_weight_kg: (bom.iter().map(|b| b.weight_kg).sum::<f64>() * 100.0).round() / 100.0,
        bom,
        holes: if with_holes {
            l.holes
                .iter()
                .map(|h| HoleReply { id: h.id.clone(), u: h.u, v: h.v, kind: h.kind.word().into(), pass: h.pass, outer: h.outer, edited: h.edited })
                .collect()
        } else {
            Vec::new()
        },
        derived: derived.iter().map(|s| (*s).to_string()).collect(),
        note: DERIVED_NOTE.into(),
        warnings,
    })
}

pub(crate) fn layout(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.layout";
    let prm: LayoutParams = parse(CMD, p)?;
    let (doc, hx) = current(s, CMD)?;
    reply(&layout_reply(&doc, &hx, prm.holes.unwrap_or(true)).map_err(|e| hx_err(CMD, e))?)
}

// ---- hx.tube.set --------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct TubeParams {
    #[serde(default)]
    pub od_mm: Option<Value>,
    #[serde(default)]
    pub wall_mm: Option<Value>,
    #[serde(default)]
    pub pitch_mm: Option<Value>,
    /// 30, 45, 60 or 90.
    #[serde(default)]
    pub layout_deg: Option<Value>,
    #[serde(default)]
    pub passes: Option<Value>,
    #[serde(default)]
    pub material: Option<Value>,
}

pub(crate) fn tube_set(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.tube.set";
    let _: TubeParams = parse(CMD, p)?;
    let patch = keys_of(p, &["od_mm", "wall_mm", "pitch_mm", "layout_deg", "passes", "material"]);
    if patch.is_empty() {
        return Err(bad(CMD, "give at least one of od_mm, wall_mm, pitch_mm, layout_deg, passes, material"));
    }
    merge(s, CMD, "tubes", patch)
}

// ---- hx.baffles.set -----------------------------------------------------------------------

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct BafflesParams {
    /// single_segmental, double_segmental, support_plates or none.
    #[serde(default)]
    pub kind: Option<Value>,
    #[serde(default)]
    pub cut_pct: Option<Value>,
    /// horizontal or vertical.
    #[serde(default)]
    pub orientation: Option<Value>,
    #[serde(default)]
    pub spacing_mm: Option<Value>,
    #[serde(default)]
    pub inlet_mm: Option<Value>,
    #[serde(default)]
    pub outlet_mm: Option<Value>,
    #[serde(default)]
    pub thickness_mm: Option<Value>,
    #[serde(default)]
    pub clearance_mm: Option<Value>,
}

pub(crate) fn baffles_set(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.baffles.set";
    let _: BafflesParams = parse(CMD, p)?;
    let patch = keys_of(p, &["kind", "cut_pct", "orientation", "spacing_mm", "inlet_mm", "outlet_mm", "thickness_mm", "clearance_mm"]);
    if patch.is_empty() {
        return Err(bad(CMD, "give at least one baffle field"));
    }
    merge(s, CMD, "baffles", patch)
}

// ---- hx.bundle.set ------------------------------------------------------------------------

/// One hole to change: by its id in the current layout (`R3-5`) or its position (u, v mm).
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct HoleChange {
    #[serde(default)]
    pub hole: Option<String>,
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    /// tube, plug, removed, tie_rod or dummy.
    #[serde(rename = "as")]
    pub kind: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct BundleParams {
    #[serde(default)]
    pub pass_lane_mm: Option<Value>,
    #[serde(default)]
    pub u_lane_mm: Option<Value>,
    /// {count?, diameter_mm?}
    #[serde(default)]
    pub tie_rods: Option<Value>,
    /// {kind?: plate|none, depth_mm?, thickness_mm?, nozzles?}
    #[serde(default)]
    pub impingement: Option<Value>,
    /// Pairs.
    #[serde(default)]
    pub sealing_strips: Option<Value>,
    /// Drill the baffles and support plates at full detail (default: up to 3,000 holes).
    #[serde(default)]
    pub drill_plates: Option<Value>,
    /// Holes to change; a hole set back to what the layout gives it loses its edit.
    #[serde(default)]
    pub edits: Option<Vec<HoleChange>>,
    /// Drop every hole edit first.
    #[serde(default)]
    pub clear_edits: Option<bool>,
}

pub(crate) fn bundle_set(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.bundle.set";
    let prm: BundleParams = parse(CMD, p)?;
    let mut patch = keys_of(p, &["pass_lane_mm", "u_lane_mm", "tie_rods", "impingement", "sealing_strips", "drill_plates"]);
    if prm.edits.is_some() || prm.clear_edits == Some(true) {
        let (doc, hx) = current(s, CMD)?;
        let mut edits: Vec<bundle::HoleEdit> = if prm.clear_edits == Some(true) { Vec::new() } else { hx.bundle.clone().unwrap_or_default().edits };
        // The layout as it is now (hole ids) and as the rules give it (what "back to default" is).
        let (_, now, _, _) = bundle::layout(&hx, &doc).map_err(|e| hx_err(CMD, e))?;
        let mut plain = hx.clone();
        if let Some(b) = plain.bundle.as_mut() {
            b.edits.clear();
        }
        let (_, base, _, _) = bundle::layout(&plain, &doc).map_err(|e| hx_err(CMD, e))?;
        let reach = hx.pitch / 3.0;
        if prm.edits.as_ref().is_some_and(|e| e.len() > 20_000) {
            return Err(bad(CMD, "at most 20 000 hole changes at once"));
        }
        for ch in prm.edits.unwrap_or_default() {
            let kind =
                HoleKind::from_word(&ch.kind).ok_or_else(|| bad(CMD, format!("`as` is tube, plug, removed, tie_rod or dummy, not `{}`", ch.kind)))?;
            let at = match (&ch.hole, ch.at) {
                (Some(id), _) => {
                    now.holes.iter().find(|h| &h.id == id).map(|h| [h.u, h.v]).ok_or_else(|| bad(CMD, format!("no hole `{id}` in the layout")))?
                }
                (None, Some(at)) if at.iter().all(|x| x.is_finite()) => at,
                _ => return Err(bad(CMD, "each change needs `hole` (an id such as R3-5) or `at` [u, v]")),
            };
            // The hole it lands on, and what the layout gives that hole without edits.
            let near = |holes: &[triya_shapes::tubesheet::Hole]| {
                holes
                    .iter()
                    .filter(|h| (h.u - at[0]).det_hypot(h.v - at[1]) <= reach)
                    .min_by(|a, b| (a.u - at[0]).det_hypot(a.v - at[1]).total_cmp(&(b.u - at[0]).det_hypot(b.v - at[1])))
                    .map(|h| (h.u, h.v, h.kind))
            };
            let Some((u, v, _)) = near(&now.holes) else {
                return Err(bad(CMD, format!("no hole at ({:.1}, {:.1})", at[0], at[1])));
            };
            let default = near(&base.holes).map(|(_, _, k)| k);
            let mirror = hx.d.rear == crate::designation::Rear::U;
            edits.retain(|e| {
                let same = (e.at[0] - u).det_hypot(e.at[1] - v) <= reach;
                let twin = mirror && (e.at[0] - u).det_hypot(e.at[1] + v) <= reach;
                !(same || twin)
            });
            if default != Some(kind) {
                edits.push(bundle::HoleEdit { at: [u, v], kind: kind.word().into() });
            }
        }
        patch.insert(
            "edits".into(),
            if edits.is_empty() { Value::Null } else { serde_json::to_value(&edits).map_err(|e| EngineError::Other(e.to_string()))? },
        );
    }
    if patch.is_empty() {
        return Err(bad(CMD, "give at least one bundle field or `edits`"));
    }
    merge(s, CMD, "bundle", patch)
}

// ---- hx.lod -------------------------------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct LodParams {
    pub level: Lod,
    /// Regenerate at once (default true; only the bundle's parts are rebuilt).
    #[serde(default)]
    pub regenerate: Option<bool>,
    /// Passed to `vessel.regenerate` (default true).
    #[serde(default)]
    pub join_nozzles: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LodReply {
    pub level: Lod,
    /// `vessel.regenerate`'s reply, when it ran.
    pub regenerate: Option<Value>,
}

pub(crate) fn lod(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.lod";
    let prm: LodParams = parse(CMD, p)?;
    let (_, hx) = current(s, CMD)?;
    if hx.lod != prm.level {
        sub(s, "hx.set", json!({"fields": {"lod": prm.level}}))?;
    }
    let regen = if prm.regenerate.unwrap_or(true) {
        let mut rp = json!({});
        if let Some(j) = prm.join_nozzles {
            rp["join_nozzles"] = json!(j);
        }
        Some(sub(s, "vessel.regenerate", rp)?)
    } else {
        None
    };
    reply(&LodReply { level: prm.level, regenerate: regen })
}
