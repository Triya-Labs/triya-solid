// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Input and output schemas of the Plan-2 commands (`vessel.place`, `move`, `copy`, `pattern`,
//! `mirror`, `renumber`, `template.new`, `template.list`, `check`, `storage`): upstream's
//! contract types (`solidcraft_engine::schema`, `docs/book/src/dev/schemas.md`). Each handler
//! reads its parameters by deserialising the same type, so "the contract accepts it" means "the
//! handler accepts it".

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A point or direction `[x, y, z]` in millimetres.
pub type Vec3 = [f64; 3];

/// A pick ray: where it starts and where it points (any length).
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

/// A spot on the vessel by numbers.
#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    /// The element (default: the one holding `axial_mm`, else the kind's default host).
    #[serde(default)]
    pub host: Option<String>,
    /// From the datum (the drawing's elevations).
    #[serde(default)]
    pub axial_mm: Option<f64>,
    /// From the host's start node.
    #[serde(default)]
    pub from_host_mm: Option<f64>,
    /// Azimuth in the vessel's angle convention.
    #[serde(default)]
    pub angle_deg: Option<f64>,
}

/// Add a nozzle, support or detail at a spot or where a ray meets the vessel.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct PlaceParams {
    /// nozzle (default) | saddle | leg | bracket | anchor_chair | stiffening_ring | limpet_coil |
    /// lifting_lug | insulation_ring | clip.
    #[serde(default)]
    pub kind: Option<String>,
    /// Fields laid over the kind's defaults (as `vessel.attachment.add`); they win over the spot.
    #[serde(default)]
    pub attachment: Option<Value>,
    /// Where, by numbers.
    #[serde(default)]
    pub at: Option<Spot>,
    /// Where, by a ray (the first element it meets; a nozzle on a cylinder goes radial there, on
    /// a head parallel to the axis at the hit's radius).
    #[serde(default)]
    pub ray: Option<Ray>,
    /// The label (default: none, the id shows).
    #[serde(default)]
    pub mark: Option<String>,
}

/// What a ray hit.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct PickedReply {
    pub host: String,
    pub kind: String,
    pub axial_mm: f64,
    pub from_host_mm: f64,
    pub angle_deg: Option<f64>,
    pub radius_mm: f64,
    pub point: Vec3,
    pub normal: Vec3,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaceReply {
    /// The whole document after the change.
    pub doc: Value,
    pub id: String,
    pub host: String,
    /// The new attachment as stored.
    pub attachment: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picked: Option<PickedReply>,
}

/// One id or several.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Ids {
    One(String),
    Many(Vec<String>),
}

impl Ids {
    pub fn list(&self) -> Vec<String> {
        match self {
            Ids::One(s) => vec![s.clone()],
            Ids::Many(v) => v.clone(),
        }
    }
}

/// An offset along the axis and about it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct Offset {
    #[serde(default)]
    pub axial_mm: Option<f64>,
    #[serde(default)]
    pub angle_deg: Option<f64>,
}

/// Move attachments: to a spot or a ray hit (one attachment), or by an offset (any number).
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct MoveParams {
    pub ids: Ids,
    #[serde(default)]
    pub to: Option<Spot>,
    #[serde(default)]
    pub ray: Option<Ray>,
    #[serde(default)]
    pub by: Option<Offset>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MoveReply {
    pub doc: Value,
    pub moved: Vec<String>,
}

/// Copy attachments `count` times, each copy offset by `by` from the one before.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct CopyParams {
    pub ids: Ids,
    /// Copies of each (default 1, at most 360).
    #[serde(default)]
    pub count: Option<u32>,
    /// Between consecutive copies (default: none, a copy in place).
    #[serde(default)]
    pub by: Option<Offset>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CopiesReply {
    pub doc: Value,
    /// The new attachments' ids.
    pub ids: Vec<String>,
}

/// A circular (and optionally axial) pattern of one attachment.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct PatternParams {
    pub id: String,
    /// Instances, the original included (2 … 360).
    pub count: u32,
    /// Between instances (default 360 / count).
    #[serde(default)]
    pub angle_step_deg: Option<f64>,
    /// Between instances along the axis (default 0).
    #[serde(default)]
    pub axial_step_mm: Option<f64>,
}

/// The mirror plane: through the axis at an azimuth, or square to the axis at an elevation.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct MirrorPlane {
    /// The plane through the vessel axis at this azimuth (θ → 2φ − θ).
    #[serde(default)]
    pub angle_deg: Option<f64>,
    /// The plane square to the axis at this elevation from the datum (z → 2z₀ − z).
    #[serde(default)]
    pub axial_mm: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct MirrorParams {
    pub ids: Ids,
    pub about: MirrorPlane,
    /// true (default): mirrored copies; false: the attachments themselves move.
    #[serde(default)]
    pub copy: Option<bool>,
}

/// Give attachments sequential marks.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct RenumberParams {
    /// nozzle (default; manways get their own `M` series) | support (saddles, legs, brackets,
    /// chairs, lugs) | detail (rings, coils, clips) | all.
    #[serde(default)]
    pub kind: Option<String>,
    /// Only these (default: every attachment of the kind).
    #[serde(default)]
    pub ids: Option<Ids>,
    /// The mark prefix (default per kind: N, M, S, D).
    #[serde(default)]
    pub prefix: Option<String>,
    /// The first number (default 1).
    #[serde(default)]
    pub start: Option<u32>,
    /// elevation (default: up the axis, then by azimuth) | angle (by azimuth, then elevation) |
    /// current (the document's order).
    #[serde(default)]
    pub order: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RenumberReply {
    pub doc: Value,
    /// New mark by id.
    pub marks: BTreeMap<String, String>,
}

/// Start a vessel from a template.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct TemplateNewParams {
    /// A template id from `vessel.template.list`.
    pub template: String,
    /// The vessel's tag (default the template's).
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// The shell's diameter (on the template's basis); every element follows.
    #[serde(default)]
    pub diameter_mm: Option<f64>,
    /// Tangent line to tangent line: the cylinders stretch in proportion.
    #[serde(default)]
    pub length_mm: Option<f64>,
    /// Replace a vessel the design already has (default false: refused).
    #[serde(default)]
    pub replace: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TemplateNewReply {
    pub doc: Value,
    pub template: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct TemplateListParams {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TemplateInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    pub orientation: String,
    pub diameter_mm: f64,
    pub length_mm: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TemplateListReply {
    pub templates: Vec<TemplateInfo>,
}

/// Open a sample from the library.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct SampleOpenParams {
    /// A sample id from `vessel.sample.list`.
    pub id: String,
    /// Replace a vessel the design already has (default false: refused).
    #[serde(default)]
    pub replace: Option<bool>,
    /// Open it without its attachments.
    #[serde(default)]
    pub shell: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SampleOpenReply {
    pub doc: Value,
    pub sample: String,
    /// `vessel` or `exchanger`.
    pub kind: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct SampleListParams {}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct SampleInfo {
    pub id: String,
    pub title: String,
    pub description: String,
    /// `vessel` or `exchanger`.
    pub kind: String,
    /// The equipment tag.
    pub tag: String,
    pub orientation: String,
    pub diameter_mm: f64,
    /// Tangent line to tangent line, or the overall length when one end is a cover.
    pub length_mm: f64,
    pub attachments: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SampleListReply {
    pub samples: Vec<SampleInfo>,
}

/// Geometric checks (no design calculations).
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct CheckParams {
    /// Report attachments closer than this (default 0: only those that touch or overlap).
    #[serde(default)]
    pub clearance_mm: Option<f64>,
    /// Report nozzle openings closer than this to a girth seam (default 50).
    #[serde(default)]
    pub seam_clearance_mm: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PairReply {
    pub a: String,
    pub b: String,
    pub distance_mm: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SeamReply {
    pub z_mm: f64,
    pub r_mm: f64,
    pub between: [String; 2],
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SeamNearReply {
    /// The nozzle.
    pub id: String,
    /// The seam's two elements.
    pub seam: [String; 2],
    pub z_mm: f64,
    /// From the edge of the nozzle's footprint (pad, else neck) to the seam.
    pub distance_mm: f64,
    /// A longitudinal seam's azimuth (then `seam` is `[<element>/<ring>, "longitudinal <deg>°"]`
    /// and `z_mm` the seam's point nearest the nozzle).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub azimuth_deg: Option<f64>,
}

/// A nozzle's outer end against an element of the vessel.
#[derive(Debug, Serialize, JsonSchema)]
pub struct EndNearReply {
    /// The nozzle.
    pub id: String,
    /// flange | bolts | cover | weld_end.
    pub part: String,
    pub element: String,
    /// The gap; 0: they touch.
    pub distance_mm: f64,
    /// The `projection.mm` (in whole 5 mm) that stands it clear; absent when none does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projection_mm: Option<f64>,
    /// The finding in words.
    pub text: String,
}

/// One rolled ring of a shell element's plate layout (Plan-2 D1.1).
#[derive(Debug, Serialize, JsonSchema)]
pub struct PlateRingReply {
    pub element: String,
    /// 1 from the element's start.
    pub ring: usize,
    pub z_from_mm: f64,
    pub z_to_mm: f64,
    /// Plates in the ring.
    pub plates: u32,
    /// Azimuths of the ring's longitudinal seams.
    pub long_seams_deg: Vec<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProblemReply {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CheckReply {
    /// Nothing clashes, nothing is too close and every attachment could be placed.
    pub ok: bool,
    pub clashes: Vec<PairReply>,
    pub near: Vec<PairReply>,
    /// Girth seams: between elements, and between the plate rings of an element with a plate
    /// layout (`between` is then `[<element>/<ring>, <element>/<ring + 1>]`).
    pub seams: Vec<SeamReply>,
    /// The plate rings of elements with a plate layout.
    pub plate_rings: Vec<PlateRingReply>,
    /// Nozzles whose footprint comes closer than `seam_clearance_mm` to a girth or longitudinal
    /// seam.
    pub seam_near: Vec<SeamNearReply>,
    /// Nozzles whose flange, bolts, cover or weld end touches an element of the vessel, or comes
    /// closer to it than `clearance_mm`.
    pub ends_near: Vec<EndNearReply>,
    /// Attachments that cannot be placed.
    pub errors: Vec<ProblemReply>,
    /// Attachments with no envelope yet (checked from Phase D2).
    pub not_checked: Vec<String>,
    pub warnings: Vec<String>,
    pub clearance_mm: f64,
    pub seam_clearance_mm: f64,
}

/// Where the vessel is kept in the design.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct StorageParams {
    /// plugin_data (default: the design's plugin file `triya/model.json`, saved in `.sc`
    /// containers, no size cap) | metadata (fits plain JSON saves, at most 240 KiB).
    #[serde(default)]
    pub to: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StorageReply {
    pub store: String,
    /// The schema the stored vessel was upgraded from, if it was.
    pub migrated_from: Option<String>,
    pub schema: String,
    /// Size of the stored model JSON.
    pub bytes: usize,
}
