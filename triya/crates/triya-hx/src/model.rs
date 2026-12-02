// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The vessel document's `exchanger` block, as Triya reads it (Plan-2 E1), and the exchanger it
//! resolves to with every derived default filled in.
//!
//! The block is the model 1.0 `exchanger` object: `designation` (`AES`) plus the fields of
//! [`HxSpec`] (all millimetres and degrees). Every field but the shell diameter and the tube
//! length is optional; what is left out comes from [`crate::rules`] ("derived defaults, not a
//! code check"). Unknown fields are kept (a newer Triya's block survives a round trip).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use triya_vessel::model::{Exchanger, FlangeDims, VesselDoc};

use crate::designation::{self, Designation, Rear, Shell};
use crate::rules;
use crate::{HxError, Result};

/// Most stacked units.
pub const MAX_UNITS: u32 = 4;

/// The tubes: their size, pitch, layout angle and passes. The layout engine
/// (`triya_shapes::tubesheet`, Plan-2 E2) places every hole from these and the `bundle` block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tubes {
    /// Outside diameter (default 19.05, ¾″).
    #[serde(default = "default_tube_od")]
    pub od_mm: f64,
    /// Default 1.25 × the OD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_mm: Option<f64>,
    /// 30, 45, 60 or 90 (default 30).
    #[serde(default = "default_layout")]
    pub layout_deg: f64,
    /// Tube passes: 1, 2, 4, 6 or 8 (a U-bundle 2 or 4; default 2).
    #[serde(default = "default_passes")]
    pub passes: u32,
    /// Wall (derived default by the OD, `rules::tube_wall`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_mm: Option<f64>,
    /// The tubes' material, for their weight (default: the vessel's default material).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl Default for Tubes {
    fn default() -> Self {
        Tubes { od_mm: default_tube_od(), pitch_mm: None, layout_deg: default_layout(), passes: default_passes(), wall_mm: None, material: None }
    }
}

fn default_tube_od() -> f64 {
    19.05
}
fn default_layout() -> f64 {
    30.0
}
fn default_passes() -> u32 {
    2
}

/// Two tubesheets with a gap at each tubesheet joint (leaks go to the gap, not across).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DoubleTubesheet {
    /// Between the two plates (default 50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    /// Two flued plates and an outer ring, with knuckles (the usual heavy-wall joint).
    #[default]
    FlangedFlued,
    /// Thin convolutions (simplified as V-shaped rings).
    Bellows,
}

/// An expansion joint in a fixed-tubesheet shell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExpansionJoint {
    #[serde(default)]
    pub kind: JointKind,
    /// Radial height above the shell's outside (derived default by diameter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// Bellows only: convolutions (default 4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convolutions: Option<u32>,
    /// Wall (default: the shell's for a flanged-and-flued joint, 2 mm for bellows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
}

/// Identical units stacked one above the other on intermediate supports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stacked {
    /// Units in the stack, this one included (2 … 4).
    pub units: u32,
    /// Axis to axis (default: the largest flange's OD + 300).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing_mm: Option<f64>,
}

/// The `exchanger` block's fields (besides `designation`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HxSpec {
    /// The size as entered (`600-6000`); informative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// Shell inside diameter (a kettle's port).
    pub shell_id_mm: f64,
    /// A kettle's (`K`) larger shell, inside diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kettle_id_mm: Option<f64>,
    /// Nominal straight tube length (outer tubesheet face to outer face, or to the bends' tangent).
    pub tube_length_mm: f64,
    #[serde(default)]
    pub tubes: Tubes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell_thk_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tubesheet_thk_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floating_tubesheet_thk_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_thk_mm: Option<f64>,
    /// Outer tube limit diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otl_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_partition_thk_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_length_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_tubesheet: Option<DoubleTubesheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expansion_joint: Option<ExpansionJoint>,
    /// A kettle's weir, above the kettle's inside bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weir_height_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stacked: Option<Stacked>,
    /// Components for the front head, shell, rear head and bundle, the bundle on a slider joint
    /// (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<bool>,
    /// The tube layout's lanes, tie rods, impingement zone, sealing strips and hole edits (E2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<crate::bundle::BundleSpec>,
    /// Cross baffles and support plates (E2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baffles: Option<crate::bundle::BaffleSpec>,
    /// How much of the bundle is built as solids: `envelope` (default), `outline` or `full` (E2.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lod: Option<crate::bundle::Lod>,
}

/// A floating head's geometry (mm, radii).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatingHead {
    /// Floating tubesheet radius and thickness.
    pub r_ts: f64,
    pub t_ts: f64,
    /// Studs: diameter, hole, bolt-circle radius, count.
    pub d: f64,
    pub hole: f64,
    pub r_bc: f64,
    pub n: u32,
    /// Head-cover flange: outside radius, thickness; the dish's inside radius and wall.
    pub r_flange: f64,
    pub t_flange: f64,
    pub r_dish: f64,
    pub t_dish: f64,
    /// S: split backing ring inside radius and thickness.
    pub r_ring_in: f64,
    pub t_ring: f64,
}

/// The exchanger, resolved: designation, every dimension, and which were derived.
#[derive(Clone, Debug, PartialEq)]
pub struct Hx {
    pub d: Designation,
    pub id: f64,
    pub t: f64,
    pub kettle_id: Option<f64>,
    pub l: f64,
    pub tubes: Tubes,
    pub pitch: f64,
    pub tube_wall: f64,
    pub ts: f64,
    pub fts: f64,
    pub cover: f64,
    pub otl: f64,
    pub pp: f64,
    pub channel_len: f64,
    pub double_gap: Option<f64>,
    pub joint: Option<(JointKind, f64, u32, f64)>,
    pub weir: Option<f64>,
    pub stacked: Option<(u32, f64)>,
    /// Put the built bodies in components (front, shell, rear, bundle) with the bundle on a
    /// slider joint (E1.5).
    pub components: bool,
    /// The girth flanges of the shell and channels.
    pub girth: FlangeDims,
    /// The shell cover's (an S head's larger cover; else the shell's).
    pub cover_girth: FlangeDims,
    pub cover_id: f64,
    pub fh: Option<FloatingHead>,
    /// Tube-side and shell-side nozzle sizes (NPS, OD).
    pub tube_nozzle: (&'static str, f64),
    pub shell_nozzle: (&'static str, f64),
    /// Fields that came from [`rules`].
    pub derived: Vec<&'static str>,
    /// The bundle's layout block, baffles and level of detail (E2; resolved by [`crate::bundle`]).
    pub bundle: Option<crate::bundle::BundleSpec>,
    pub baffles: Option<crate::bundle::BaffleSpec>,
    pub lod: crate::bundle::Lod,
}

fn positive(name: &str, v: f64, max: f64) -> Result<f64> {
    if v.is_finite() && v > 0.0 && v <= max { Ok(v) } else { Err(HxError::Invalid(format!("`{name}` must be more than 0 and at most {max}"))) }
}

impl HxSpec {
    /// The block's fields, read.
    pub fn from_exchanger(x: &Exchanger) -> Result<(Designation, HxSpec)> {
        let text = x.designation.as_deref().ok_or_else(|| HxError::Invalid("the exchanger block has no `designation`".into()))?;
        let (d, size) = designation::parse(text)?;
        let mut fields = serde_json::Map::new();
        for (k, v) in &x.fields {
            fields.insert(k.clone(), v.clone());
        }
        // A size in the designation fills what the fields leave out.
        if let Some(s) = size {
            fields.entry("shell_id_mm").or_insert(Value::from(s.shell_id));
            fields.entry("tube_length_mm").or_insert(Value::from(s.tube_length));
            if let Some(k) = s.kettle_id {
                fields.entry("kettle_id_mm").or_insert(Value::from(k));
            }
        }
        let spec: HxSpec = serde_json::from_value(Value::Object(fields)).map_err(|e| HxError::Invalid(format!("exchanger block: {e}")))?;
        Ok((d, spec))
    }

    /// The vessel document's exchanger, when it has one that reads.
    pub fn of(doc: &VesselDoc) -> Option<Result<(Designation, HxSpec)>> {
        let x = doc.exchanger.as_ref()?;
        x.designation.as_ref()?;
        Some(Self::from_exchanger(x))
    }

    /// Resolve every dimension.
    pub fn resolve(&self, d: Designation) -> Result<Hx> {
        let mut derived = Vec::new();
        let id = positive("shell_id_mm", self.shell_id_mm, 10_000.0)?;
        if id < 100.0 {
            return Err(HxError::Invalid("`shell_id_mm` must be at least 100".into()));
        }
        let l = positive("tube_length_mm", self.tube_length_mm, 50_000.0)?;
        d.check(self.tubes.passes)?;
        let tod = positive("tubes.od_mm", self.tubes.od_mm, 0.2 * id)?;
        let tube_wall = match self.tubes.wall_mm {
            Some(w) if w.is_finite() && w > 0.0 && w < tod / 2.0 => w,
            Some(_) => return Err(HxError::Invalid("`tubes.wall_mm` must be more than 0 and less than half the tube OD".into())),
            None => {
                derived.push("tubes.wall_mm");
                rules::tube_wall(tod)
            }
        };
        let mut take = |name: &'static str, given: Option<f64>, rule: f64, max: f64| -> Result<f64> {
            match given {
                Some(v) => positive(name, v, max),
                None => {
                    derived.push(name);
                    Ok(rule)
                }
            }
        };
        let t = take("shell_thk_mm", self.shell_thk_mm, rules::shell_thk(id), 0.2 * id)?;
        let ts = take("tubesheet_thk_mm", self.tubesheet_thk_mm, rules::tubesheet_thk(id), 0.5 * id)?;
        let fts = take("floating_tubesheet_thk_mm", self.floating_tubesheet_thk_mm, ts, 0.5 * id)?;
        let cover = take("cover_thk_mm", self.cover_thk_mm, rules::cover_thk(id), 0.5 * id)?;
        let pp = take("pass_partition_thk_mm", self.pass_partition_thk_mm, rules::partition_thk(id), 0.1 * id)?;
        let pitch = match self.tubes.pitch_mm {
            Some(p) if p.is_finite() && p > tod && p <= 4.0 * tod => p,
            Some(_) => return Err(HxError::Invalid("`tubes.pitch_mm` must be more than the tube OD and at most 4 ODs".into())),
            None => 1.25 * tod,
        };
        if ![30.0, 45.0, 60.0, 90.0].contains(&self.tubes.layout_deg) {
            return Err(HxError::Invalid("`tubes.layout_deg` is 30, 45, 60 or 90".into()));
        }
        let girth = rules::girth_flange(id, t);
        let tube_nozzle = rules::nozzle(id, 0.2);
        let shell_nozzle = rules::nozzle(id, 0.25);
        let channel_rule = ceil_to5((0.5 * id).max(300.0).max(tube_nozzle.1 + 250.0));
        let channel_len = take("channel_length_mm", self.channel_length_mm, channel_rule, 20.0 * id)?;
        if channel_len < tube_nozzle.1 + 100.0 {
            return Err(HxError::Invalid(format!("`channel_length_mm` must leave room for the {}″ tube-side nozzles", tube_nozzle.0)));
        }
        // The floating head (rear P, S, T, W) and the OTL that follows from it.
        let r_ts = id / 2.0 - 3.0;
        let (fh, otl_rule, cover_id, cover_girth) = match d.rear {
            Rear::S => {
                let dd = (rules::bolt(id) - 4.0).max(16.0);
                let hole = dd + 3.0;
                let r_bc = r_ts + 2.0 + hole / 2.0 + 2.0;
                let r_flange = r_bc + 1.2 * dd + 6.0;
                let r_ring_in = r_ts - 10.0;
                let otl = 2.0 * (r_ring_in - 12.0);
                let fh = FloatingHead {
                    r_ts,
                    t_ts: fts,
                    d: dd,
                    hole,
                    r_bc,
                    n: bolt_count(r_bc, dd),
                    r_flange,
                    t_flange: ceil_to5(0.8 * fts),
                    r_dish: otl / 2.0 + 15.0,
                    t_dish: t,
                    r_ring_in,
                    t_ring: fts,
                };
                let cover_id = rules::ceil_to(2.0 * (r_flange + 25.0), 10.0);
                (Some(fh), otl, cover_id, rules::girth_flange(cover_id, t))
            }
            Rear::T => {
                let dd = (rules::bolt(id) - 4.0).max(16.0);
                let hole = dd + 3.0;
                let r_bc = r_ts - (hole / 2.0 + 8.0);
                let r_dish = r_bc - (hole / 2.0 + 12.0);
                let fh = FloatingHead {
                    r_ts,
                    t_ts: fts,
                    d: dd,
                    hole,
                    r_bc,
                    n: bolt_count(r_bc, dd),
                    r_flange: r_ts,
                    t_flange: ceil_to5(0.8 * fts),
                    r_dish,
                    t_dish: t,
                    r_ring_in: 0.0,
                    t_ring: 0.0,
                };
                (Some(fh), 2.0 * (r_dish - 6.0), id, girth.clone())
            }
            Rear::P => {
                // The floating tubesheet's skirt runs through the packing at the shell's end.
                let r_skirt = id / 2.0 - 12.0;
                let dd = (rules::bolt(id) - 4.0).max(16.0);
                let hole = dd + 3.0;
                let r_bc = r_skirt + 2.0 + hole / 2.0 + 2.0;
                let fh = FloatingHead {
                    r_ts: r_skirt,
                    t_ts: fts,
                    d: dd,
                    hole,
                    r_bc,
                    n: bolt_count(r_bc, dd),
                    r_flange: r_bc + 1.2 * dd + 6.0,
                    t_flange: ceil_to5(0.8 * fts),
                    r_dish: r_skirt - t,
                    t_dish: t,
                    r_ring_in: 0.0,
                    t_ring: 0.0,
                };
                (Some(fh), 2.0 * (r_skirt - t - 6.0), id, girth.clone())
            }
            Rear::W => {
                let fh = FloatingHead {
                    r_ts,
                    t_ts: fts,
                    d: 0.0,
                    hole: 0.0,
                    r_bc: 0.0,
                    n: 0,
                    r_flange: 0.0,
                    t_flange: 0.0,
                    r_dish: 0.0,
                    t_dish: 0.0,
                    r_ring_in: 0.0,
                    t_ring: 0.0,
                };
                (Some(fh), 2.0 * (r_ts - 12.0), id, girth.clone())
            }
            _ => (None, id - rules::otl_clearance_fixed(id), id, girth.clone()),
        };
        let otl = take("otl_mm", self.otl_mm, otl_rule, otl_rule)?;
        if otl < 0.3 * id {
            return Err(HxError::Invalid(format!("the outer tube limit {otl:.0} leaves too little bundle in a {id:.0} shell")));
        }
        let kettle_id = match d.shell {
            Shell::K => Some(take("kettle_id_mm", self.kettle_id_mm, rules::kettle_id(id), 5.0 * id)?),
            _ => None,
        };
        if kettle_id.is_some_and(|k| k < id + 100.0) {
            return Err(HxError::Invalid("a kettle's shell must be at least 100 mm wider than its port".into()));
        }
        let weir = match kettle_id {
            Some(k) => {
                let rule = id / 2.0 + otl / 2.0 + 50.0;
                let w = take("weir_height_mm", self.weir_height_mm, rule, k)?;
                Some(w.min(k - 50.0))
            }
            None => None,
        };
        let double_gap = match &self.double_tubesheet {
            Some(dt) => Some(take("double_tubesheet.gap_mm", dt.gap_mm, 50.0, 1000.0)?),
            None => None,
        };
        let joint = match &self.expansion_joint {
            Some(_) if !d.rear.fixed() => {
                return Err(HxError::Invalid(format!("{d}: an expansion joint is for a fixed-tubesheet shell (rear L, M or N)")));
            }
            Some(ej) => {
                let (h_rule, t_rule) = match ej.kind {
                    JointKind::FlangedFlued => (rules::joint_height(id), t),
                    JointKind::Bellows => (rules::bellows_height(id), 2.0),
                };
                let h = take("expansion_joint.height_mm", ej.height_mm, h_rule, 0.5 * id)?;
                let tj = take("expansion_joint.thickness_mm", ej.thickness_mm, t_rule, 0.2 * id)?;
                let n = ej.convolutions.unwrap_or(4);
                if !(1..=12).contains(&n) {
                    return Err(HxError::Invalid("`expansion_joint.convolutions` must be 1 … 12".into()));
                }
                if ej.kind == JointKind::FlangedFlued && h < 3.0 * tj + 20.0 {
                    return Err(HxError::Invalid("a flanged-and-flued joint must be at least 3 walls + 20 mm high".into()));
                }
                Some((ej.kind, h, n, tj))
            }
            None => None,
        };
        let stacked = match &self.stacked {
            Some(s) if !(2..=MAX_UNITS).contains(&s.units) => {
                return Err(HxError::Invalid(format!("`stacked.units` must be 2 … {MAX_UNITS}")));
            }
            Some(s) => {
                let biggest = girth.od_mm.max(cover_girth.od_mm).max(kettle_id.unwrap_or(0.0) + 2.0 * t);
                let rule = rules::ceil_to(biggest + 300.0, 50.0);
                let sp = take("stacked.spacing_mm", s.spacing_mm, rule, 20_000.0)?;
                if sp < biggest + 50.0 {
                    return Err(HxError::Invalid(format!("`stacked.spacing_mm` must clear the largest flange ({biggest:.0} mm + 50)")));
                }
                Some((s.units, sp))
            }
            None => None,
        };
        Ok(Hx {
            d,
            id,
            t,
            kettle_id,
            l,
            tubes: self.tubes.clone(),
            pitch,
            tube_wall,
            ts,
            fts,
            cover,
            otl,
            pp,
            channel_len,
            double_gap,
            joint,
            weir,
            stacked,
            components: self.components.unwrap_or(true),
            girth,
            cover_girth,
            cover_id,
            fh,
            tube_nozzle,
            shell_nozzle,
            derived,
            bundle: self.bundle.clone(),
            baffles: self.baffles.clone(),
            lod: self.lod.unwrap_or_default(),
        })
    }
}

fn ceil_to5(x: f64) -> f64 {
    rules::ceil_to(x, 5.0)
}

/// Studs about 4 diameters apart round a circle of radius `r`, in fours, at least 8.
fn bolt_count(r: f64, d: f64) -> u32 {
    let per_four = (2.0 * std::f64::consts::PI * r / (16.0 * d)).ceil();
    (4.0 * per_four).clamp(8.0, 400.0) as u32
}
