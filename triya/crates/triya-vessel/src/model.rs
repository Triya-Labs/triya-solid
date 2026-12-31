// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The vessel document: what the user describes, as JSON (`schema: "triya.vessel/1.0"`),
//! field for field as `triya/docs/vessel-schema.md` lays it out.
//!
//! # 1.0 (Plan-2 B.1)
//! Over 0.1, a document gains: a `mark` on every element and attachment (the label drawings and
//! schedules show, `N1`, which `vessel.renumber` rewrites; the `id` stays the stable key that
//! hosts and commands refer to), `units` (the length unit values are *shown* in; the document
//! itself is always millimetres), an `exchanger` block (a TEMA shell-and-tube exchanger's own
//! data, kept as it comes until Phase E1 defines it) and `template` (which template the vessel
//! started from). A 0.1 document reads as 1.0 unchanged apart from its tag
//! ([`VesselDoc::from_value_migrating`]): every 1.0 field is optional.
//!
//! Lengths are millimetres, angles degrees, masses kilograms (the document is for people; the
//! engine's radians are the emitter's business). Every numeric field is hostile until
//! [`VesselDoc::validate`] has passed it: finite, within caps, counts bounded.
//!
//! Elements and attachments are flat JSON objects whose `kind` names the variant
//! (`{"id": "E2", "kind": "cylinder", "length_mm": 3000, "thickness_mm": 12}`); in Rust the
//! kind-specific fields live in [`ElementKind`] / [`AttachmentKind`], flattened into the
//! common struct. Unknown top-level fields are kept as they were ([`VesselDoc::unknown`]), and
//! `extra` is free-form, so a newer document survives a round trip through this version.
//!
//! The JSON schema (`vessel-schema.json` next to `Cargo.toml`) is generated from these types
//! with `schemars`; the test `schema_file_is_current` keeps it in step (`TRIYA_BLESS=1`
//! rewrites it).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use triya_stdlib::{FlangeKind, HeadPreset, RatioBasis, StandardRef};

use crate::{Result, VesselError};

/// The schema tag every document carries.
pub const SCHEMA: &str = "triya.vessel/1.0";
/// The schema of the beta (Phases 2 to 7), read and upgraded to [`SCHEMA`].
pub const SCHEMA_0_1: &str = "triya.vessel/0.1";
/// Largest serialised size of the `exchanger` block.
pub const MAX_EXCHANGER_BYTES: usize = 512 * 1024;
/// Most shell elements one vessel may have.
pub const MAX_ELEMENTS: usize = 200;
/// Most attachments one vessel may have.
pub const MAX_ATTACHMENTS: usize = 500;
/// Longest length (mm) any field may hold: a kilometre-long vessel is a typo.
pub const MAX_LENGTH_MM: f64 = 1.0e6;
/// Longest id, size key or short code.
pub const MAX_ID_LEN: usize = 64;
/// Longest free text (a note, a description, a service).
pub const MAX_TEXT_LEN: usize = 4096;
/// Most notes and revisions.
pub const MAX_NOTES: usize = 200;
/// Largest count in a pattern (legs, ribs, bolts, segments).
pub const MAX_COUNT: u32 = 1000;
/// Longitudinal seams per shell ring (plates per ring).
pub const MAX_LONG_SEAMS: u32 = 12;
/// Pads stacked on a nozzle's first pad.
pub const MAX_PADS: usize = 8;
/// Largest vessel JSON text read.
pub const MAX_JSON_BYTES: usize = 4 << 20;
/// Largest serialised size of `extra` and of the unknown top-level fields together.
pub const MAX_EXTRA_BYTES: usize = 16 * 1024;
/// At most this many contents (`design_data.contents`).
pub const MAX_CONTENTS: usize = 16;

fn default_vessel_id() -> String {
    "V-1".into()
}

/// A whole vessel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VesselDoc {
    /// Always `triya.vessel/1.0` (a `triya.vessel/0.1` document is upgraded when it is read).
    pub schema: String,
    /// The vessel tag (`V-101`); generated parameter names start with it.
    #[serde(default = "default_vessel_id")]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub global: Global,
    /// How lengths are shown (the document is always in millimetres).
    #[serde(default, skip_serializing_if = "Units::is_default")]
    pub units: Units,
    /// The template the vessel was started from (`vessel.template.new`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateOrigin>,
    /// A shell-and-tube exchanger's own data (Phase E1); absent for a plain vessel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchanger: Option<Exchanger>,
    /// The axisymmetric stack, bottom → top (vertical) or left → right (horizontal).
    #[serde(default)]
    pub elements: Vec<Element>,
    /// Nozzles, supports and details placed on elements.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// Drawing and BOM data only (no code calculations in the beta).
    #[serde(default, skip_serializing_if = "DesignData::is_empty")]
    pub design_data: DesignData,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
    /// Free-form, preserved.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, Value>,
    /// Top-level fields this version does not know, kept as they were.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, Value>,
}

// ---------------------------------------------------------------------------------------------
// §1.1 units, template, exchanger (1.0)

/// A display length unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LengthUnit {
    #[default]
    Mm,
    Inch,
}

/// How the vessel's values are shown. Values are stored in millimetres whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Units {
    #[serde(default)]
    pub display: LengthUnit,
}

impl Units {
    pub fn is_default(&self) -> bool {
        *self == Units::default()
    }
}

/// Which template a vessel was started from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateOrigin {
    pub id: String,
    #[serde(default)]
    pub version: u32,
}

/// A TEMA shell-and-tube exchanger's own data. Phase E1 defines its fields; until then the block
/// is kept as it comes (at most [`MAX_EXCHANGER_BYTES`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Exchanger {
    /// The TEMA designation (front head, shell, rear head), e.g. `AES`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designation: Option<String>,
    #[serde(flatten)]
    pub fields: BTreeMap<String, Value>,
}

// ---------------------------------------------------------------------------------------------
// §2 global

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// Axis +Z, stack bottom → top.
    #[default]
    Vertical,
    /// Axis +X, stack left → right.
    Horizontal,
}

/// The 0.0 of every `axial` reference and of the drawing's dimensions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Datum {
    /// The bottom head's tangent line.
    #[default]
    BottomTl,
    /// The bottom head-to-shell seam (the end of its straight flange).
    BottomSeam,
    /// The underside of the skirt's base ring.
    SkirtBase,
    /// Plant grade: the bottom tangent line sits at `plant_elevation_mm`.
    PlantElevation,
    /// A horizontal vessel's left tangent line.
    LeftTl,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiameterBasis {
    #[default]
    Inside,
    Outside,
}

/// What 0° means on the plan view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AngleZero {
    #[default]
    PlantNorth,
    PlusX,
    PlusY,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AngleSense {
    #[default]
    ClockwiseFromAbove,
    CounterclockwiseFromAbove,
}

fn default_material() -> String {
    "SA-516 Gr.70".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Global {
    #[serde(default)]
    pub orientation: Orientation,
    #[serde(default)]
    pub datum: Datum,
    /// Elevation of the datum above plant grade (drawing only).
    #[serde(default)]
    pub plant_elevation_mm: f64,
    /// How `diameter_mm` on elements is read.
    #[serde(default)]
    pub diameter_basis: DiameterBasis,
    #[serde(default)]
    pub angle_zero: AngleZero,
    #[serde(default)]
    pub angle_sense: AngleSense,
    /// The plate the vessel is made of: shells, heads, pads and every part with no better answer.
    #[serde(default = "default_material")]
    pub default_material: String,
    /// What the parts that are not plate are made of; one left out is what usually goes with the
    /// plate (`triya-stdlib/data/materials.json`: SA-106 Gr.B pipe beside SA-516 Gr.70).
    #[serde(default, skip_serializing_if = "is_default")]
    pub materials: FormMaterials,
    /// Drawing note only in the beta.
    #[serde(default)]
    pub corrosion_allowance_mm: f64,
    /// Nozzle projection reference when `projection.from = insulation`; also weighed in the
    /// operating weight (`vessel.weights`).
    #[serde(default)]
    pub insulation_thickness_mm: f64,
    /// The insulation's density for the operating weight (kg/m³; default
    /// [`crate::weights::INSULATION_DENSITY`], mineral wool with its cladding).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation_density_kg_m3: Option<f64>,
    /// Draw weld beads at the nozzle and shell joints of the 3D model (default true). Display only:
    /// no body, weight, BOM line or STEP content, and their drawn size is not a weld size.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show_welds: bool,
}

impl Default for Global {
    fn default() -> Self {
        Global {
            orientation: Orientation::default(),
            datum: Datum::default(),
            plant_elevation_mm: 0.0,
            diameter_basis: DiameterBasis::default(),
            angle_zero: AngleZero::default(),
            angle_sense: AngleSense::default(),
            default_material: default_material(),
            materials: FormMaterials::default(),
            corrosion_allowance_mm: 0.0,
            insulation_thickness_mm: 0.0,
            insulation_density_kg_m3: None,
            show_welds: true,
        }
    }
}

/// The vessel's materials by product form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormMaterials {
    /// Nozzle necks, pipe legs, internal pipes, coils.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipe: Option<String>,
    /// Flanges, forged necks, couplings, body flanges, blind covers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forging: Option<String>,
    /// Elbows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitting: Option<String>,
    /// Studs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bolting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nut: Option<String>,
    /// Heat exchanger tubes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tube: Option<String>,
    /// Saddles, legs, brackets, platforms, ladders, clips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structural: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// §3 elements

/// One element of the axisymmetric stack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Element {
    /// `E1`, `E2`, … (unique across elements and attachments; never renumbered).
    pub id: String,
    /// The label drawings show; the id when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(flatten)]
    pub kind: ElementKind,
    /// Wall (or plate) thickness.
    pub thickness_mm: f64,
    /// On the vessel's `diameter_basis`; inherited from the previous element when omitted
    /// (inheritance stops at a cone, which states both ends).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// How a cylinder or cone is rolled from plates: plate width along the axis, longitudinal
    /// seams per ring and their stagger (Plan-2 D1.1). Without it the element is one ring and
    /// `vessel.check` knows no longitudinal seam on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plates: Option<PlateLayout>,
}

/// A shell element's plate layout (`vessel-schema.md` §3.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlateLayout {
    /// Plate width along the axis (the mill width): the element is rolled as rings this wide
    /// from its start, the last ring taking the rest. Absent: one ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate_width_mm: Option<f64>,
    /// Longitudinal seams per ring (plates per ring), 1 … 12; default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_seams: Option<u32>,
    /// Azimuth of the first ring's first longitudinal seam (default 0°).
    #[serde(default)]
    pub first_seam_deg: f64,
    /// How far each ring's seams turn from the previous ring's (default 180° / seams per ring,
    /// halfway between).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger_deg: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ElementKind {
    /// Cylinder plus base annulus; its top meets the bottom head `top_offset_mm` below the TL.
    Skirt {
        height_mm: f64,
        base_ring: BaseRing,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top_offset_mm: Option<f64>,
        /// A flared (conical) skirt: its diameter at the base, on the vessel's `diameter_basis`
        /// (Plan-2 D2.1). Absent: straight, the top's diameter all the way down.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter_base_mm: Option<f64>,
    },
    Cylinder {
        length_mm: f64,
    },
    /// A formed head: straight flange, knuckle, crown.
    Head {
        preset: HeadPresetId,
        /// Default per preset (≥ 3 t).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        straight_flange_mm: Option<f64>,
        /// Inside crown radius override (required by `custom_torispherical`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crown_radius_mm: Option<f64>,
        /// Inside knuckle radius override (required by `custom_torispherical`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        knuckle_radius_mm: Option<f64>,
        /// Auto from the head's position in the stack when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        orientation: Option<HeadOrientation>,
        /// `ellipsoidal` only: D / (2 h), 1 (a hemisphere) … 4; default 2.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ratio: Option<f64>,
    },
    /// A cone; toriconical when a knuckle is > 0. `diameter_small_mm: 0` closes the vessel (a
    /// conical head: the first or last element). `eccentric` lines one side up instead of the
    /// axis (the elements after it sit on a shifted axis).
    Cone {
        /// Axial length.
        length_mm: f64,
        diameter_small_mm: f64,
        diameter_large_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        knuckle_large_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        knuckle_small_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        eccentric: Option<Eccentric>,
    },
    /// A welded or bolted flat plate (its thickness is the element's `thickness_mm`). A bolted
    /// cover sits on the body flange next to it, out to that flange's OD, drilled to its bolt
    /// circle (Plan-2 D1.2).
    FlatCover {
        #[serde(default)]
        bolted: bool,
    },
    /// A weld-neck body flange, from a table row or explicit dimensions.
    BodyFlange {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flange_ref: Option<FlangeRef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        explicit: Option<FlangeDims>,
        #[serde(default)]
        gasket_gap_mm: f64,
        /// The gasket in the gap toward the next element (a mating flange or a bolted cover);
        /// its thickness is `gasket_gap_mm` (Plan-2 D1.3).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gasket: Option<GasketSpec>,
        /// Studs (and nuts) through this flange and the next element.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bolting: Option<Bolting>,
    },
}

/// An eccentric cone: the side at `flat_side_deg` stays straight, so the axis of everything after
/// the cone moves by the difference of the radii toward (narrowing) or away from (widening) it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Eccentric {
    /// Azimuth of the straight side (the vessel's angle convention).
    pub flat_side_deg: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GasketKind {
    /// Winding with centering and inner rings (ASME B16.20 rows when the flange has a table row).
    #[default]
    SpiralWound,
    /// A flat ring cut to the raised face (or to the bolts).
    Flat,
    /// An octagonal ring in the flange's groove (RTJ facing).
    RingJoint,
}

/// A gasket. Diameters default from the gasket table (spiral wound on a B16.5 row), the
/// ring-groove table (ring joint) or the flange (flat: the raised face, else inside the bolts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GasketSpec {
    #[serde(default)]
    pub kind: GasketKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub od_mm: Option<f64>,
    /// Default: a body flange's `gasket_gap_mm`; a nozzle's 3.2 mm (flat), 4.5 mm (spiral wound).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mm: Option<f64>,
}

/// Stud bolts (and two heavy hex nuts each) through a flanged joint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Bolting {
    /// Default: the table row's bolt size, else the bolt hole less 3 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stud_dia_mm: Option<f64>,
    #[serde(default = "yes")]
    pub nuts: bool,
}

impl Default for Bolting {
    fn default() -> Self {
        Bolting { stud_dia_mm: None, nuts: true }
    }
}

impl ElementKind {
    /// The `kind` string as the JSON writes it.
    pub fn name(&self) -> &'static str {
        match self {
            ElementKind::Skirt { .. } => "skirt",
            ElementKind::Cylinder { .. } => "cylinder",
            ElementKind::Head { .. } => "head",
            ElementKind::Cone { .. } => "cone",
            ElementKind::FlatCover { .. } => "flat_cover",
            ElementKind::BodyFlange { .. } => "body_flange",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BaseRing {
    pub od_mm: f64,
    pub id_mm: f64,
    pub thickness_mm: f64,
}

/// Head presets (`vessel-schema.md` §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeadPresetId {
    /// Torispherical, L = D, r = 0.06 D (min 3 t).
    AsmeFd,
    /// True semi-ellipse, a = D/2, b = D/4.
    #[serde(rename = "ellipsoidal_2_1")]
    Ellipsoidal21,
    /// Torispherical L = 0.9 D, r = 0.17 D (ASME UG-32 approximation of the 2:1 head).
    #[serde(rename = "ellipsoidal_2_1_ug32_approx")]
    Ellipsoidal21Ug32Approx,
    /// DIN 28011: L = Da, r = 0.1 Da.
    KloepperDin28011,
    /// DIN 28013: L = 0.8 Da, r = 0.154 Da.
    KorbbogenDin28013,
    /// L = 0.8 D, r = 0.1 D.
    #[serde(rename = "torispherical_80_10")]
    Torispherical8010,
    /// Sphere R = D/2.
    Hemispherical,
    /// Explicit `crown_radius_mm` and `knuckle_radius_mm`.
    CustomTorispherical,
    /// A true semi-ellipse of any `ratio` (D / 2h, default 2).
    Ellipsoidal,
}

impl HeadPresetId {
    pub const ALL: [HeadPresetId; 9] = [
        HeadPresetId::AsmeFd,
        HeadPresetId::Ellipsoidal21,
        HeadPresetId::Ellipsoidal21Ug32Approx,
        HeadPresetId::KloepperDin28011,
        HeadPresetId::KorbbogenDin28013,
        HeadPresetId::Torispherical8010,
        HeadPresetId::Hemispherical,
        HeadPresetId::CustomTorispherical,
        HeadPresetId::Ellipsoidal,
    ];

    /// The preset's geometry before overrides; `custom_torispherical` has none of its own.
    pub fn geometry(self) -> Option<HeadPreset> {
        let tori = |crown_ratio, knuckle_ratio, basis| Some(HeadPreset::Torispherical { crown_ratio, knuckle_ratio, basis });
        match self {
            HeadPresetId::AsmeFd => Some(HeadPreset::ASME_FD),
            HeadPresetId::Ellipsoidal21 => Some(HeadPreset::ELLIPSOIDAL_2_1),
            HeadPresetId::Ellipsoidal21Ug32Approx => tori(0.9, 0.17, RatioBasis::Inside),
            HeadPresetId::KloepperDin28011 => Some(HeadPreset::KLOPPER),
            HeadPresetId::KorbbogenDin28013 => Some(HeadPreset::KORBBOGEN),
            HeadPresetId::Torispherical8010 => tori(0.8, 0.1, RatioBasis::Inside),
            HeadPresetId::Hemispherical => Some(HeadPreset::Hemispherical),
            HeadPresetId::CustomTorispherical | HeadPresetId::Ellipsoidal => None,
        }
    }

    /// The straight flange when the document gives none: DIN 28011 asks h1 ≥ 3.5 s, DIN 28013
    /// and common ASME practice h1 ≥ 3 t.
    pub fn default_straight_flange(self, t: f64) -> f64 {
        match self {
            HeadPresetId::KloepperDin28011 => 3.5 * t,
            _ => 3.0 * t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeadOrientation {
    /// The crown points toward +axis (a top or right head).
    Up,
    /// The crown points toward −axis (a bottom or left head).
    Down,
}

/// A pressure rating as tables write it: `150` or `"PN16"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Rating {
    Class(u32),
    Named(String),
}

/// A flange looked up in a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlangeRef {
    /// `B16.5`, `B16.47A`, `EN 1092-1`, …
    pub standard: String,
    /// `"24"` or `"DN600"`.
    pub nps_or_dn: String,
    pub class: Rating,
    #[serde(rename = "type")]
    pub kind: FlangeKind,
}

/// A flange given by its dimensions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlangeDims {
    pub od_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_count: u32,
    pub bolt_hole_mm: f64,
    pub thickness_mm: f64,
    pub hub_od_mm: f64,
    pub hub_len_mm: f64,
}

// ---------------------------------------------------------------------------------------------
// §4 attachments

/// One nozzle, support or detail.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// `N1`, `M1`, `L1`, … (unique across elements and attachments; never renumbered).
    pub id: String,
    /// The label drawings and schedules show (`vessel.renumber` writes it); the id when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(flatten)]
    pub kind: AttachmentKind,
    /// The element it sits on (`Element::id`).
    pub host: String,
    pub axial: Axial,
    /// Azimuth per `global.angle_zero` / `angle_sense`.
    #[serde(default)]
    pub angle_deg: f64,
    #[serde(default)]
    pub frame: Frame,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_ref: Option<StandardRef>,
    /// Keys into a `TableSet` row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Set by the generator.
    #[serde(default, skip_serializing_if = "Flags::is_clear")]
    pub flags: Flags,
}

/// Where along the axis an attachment sits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Axial {
    #[serde(rename = "ref")]
    pub reference: AxialRef,
    pub mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AxialRef {
    /// From the datum: the elevation stays put when elements are re-stacked.
    Datum,
    /// From the host element's start node: it moves with the host.
    HostFrom,
}

/// How an attachment's axis sits relative to the vessel (`vessel-schema.md` §4.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Frame {
    /// Through the vessel axis, perpendicular to it.
    #[default]
    Radial,
    /// Square to the shell's or cone's outside surface at the elevation (on a cylinder: radial).
    SquareToWall,
    /// Parallel to a radial, offset sideways (a negative offset: to the other side).
    Hillside { offset_mm: f64 },
    /// Offset so the neck OD is flush with the shell (default offset R − neck r).
    Tangential {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset_mm: Option<f64>,
    },
    /// A radial rotated about the circumferential tangent.
    Tilted { tilt_deg: f64 },
    /// On a head: parallel to the vessel axis at `radius_mm`.
    ParallelToAxis { radius_mm: f64 },
    /// On a head: normal to the head surface at `radius_mm`.
    HeadRadialAtR { radius_mm: f64 },
}

impl Frame {
    /// A head's frame: placed by its distance from the vessel axis, its elevation not used.
    pub fn on_head(&self) -> bool {
        matches!(self, Frame::ParallelToAxis { .. } | Frame::HeadRadialAtR { .. })
    }
}

/// How a nozzle leans from the direction its frame gives it, about the point where its axis
/// leaves the host's outside: each angle is what the view square to it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Lean {
    /// On a shell, along the vessel, positive toward its end; on a head, away from the vessel's
    /// axis (negative: over it).
    #[serde(default, skip_serializing_if = "is_default")]
    pub tilt_deg: f64,
    /// Sideways, round the vessel, positive to the side a positive `offset_mm` is on.
    #[serde(default, skip_serializing_if = "is_default")]
    pub side_deg: f64,
}

/// The most a nozzle may lean either way from its frame's direction.
pub const MAX_LEAN_DEG: f64 = 80.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Flags {
    /// The nozzle's cut/join failed in the kernel; it is kept as a separate body.
    #[serde(default)]
    pub boolean_failed: bool,
    /// A dimension came from a table row not marked verified.
    #[serde(default)]
    pub unverified_table: bool,
}

impl Flags {
    pub fn is_clear(&self) -> bool {
        *self == Flags::default()
    }
}

// The nozzle carries most of the document's fields (Plan-2 D1); a document holds at most a few
// hundred attachments, read once per edit, so boxing it would only complicate every match.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentKind {
    Nozzle {
        /// `"4"`, `"1/2"`, `"24"`.
        nps: String,
        /// `"STD"`, `"XS"`, `"80"`; or give `neck_thk_mm`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        schedule: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        neck_thk_mm: Option<f64>,
        #[serde(default)]
        neck_type: NeckType,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flange: Option<NozzleFlange>,
        projection: Projection,
        /// How it leans from its `frame`'s direction (absent: not at all).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lean: Option<Lean>,
        #[serde(default)]
        inside_projection_mm: f64,
        #[serde(default)]
        attach: NozzleAttach,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pad: Option<Pad>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        manway: Option<Manway>,
        /// Text for the nozzle schedule.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        service: Option<String>,
        /// A forged neck's outside diameter (`heavy_barrel`; `lwn` defaults to the flange row's hub),
        /// or a `rolled` neck's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        neck_od_mm: Option<f64>,
        /// A forged neck's bore (default: the schedule's pipe bore), or a `rolled` neck's inside
        /// diameter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bore_mm: Option<f64>,
        /// A forged fitting instead of a pipe neck and flange: a coupling or a branch outlet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fitting: Option<Fitting>,
        /// Further pads stacked on `pad`, each no wider than the one under it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        extra_pads: Vec<Pad>,
        /// The pipe carried on inside the vessel: straight, an elbow, a perforated sparger.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        internal: Option<InternalPipe>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vortex_breaker: Option<VortexBreaker>,
        /// The gasket on the flange face.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gasket: Option<GasketSpec>,
        /// Studs and nuts through the flange (and a mating flange of the same thickness).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bolting: Option<Bolting>,
        /// The material of each part, where it is not the attachment's `material`.
        #[serde(default, skip_serializing_if = "is_default")]
        materials: NozzleMaterials,
        /// The reinforcing hub of a `hub` neck.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hub: Option<NeckHub>,
        /// A blind flange on the nozzle's flange, with its gasket and studs (`gasket` and
        /// `bolting` change them). A manway has its own (`manway.cover`).
        #[serde(default, skip_serializing_if = "is_false")]
        blind_cover: bool,
        /// The bevel on the end of a nozzle without a flange (absent: cut square).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weld_prep: Option<WeldPrep>,
        /// The nozzle turns outside the vessel: an elbow and a straight run to the flange or weld
        /// end. `projection` is then to where the two centrelines meet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outside_elbow: Option<OutsideElbow>,
        /// An elliptical neck (a manway), `neck_type: rolled`; its cover seats on the neck's inner
        /// end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        oval: Option<Oval>,
    },
    /// A horizontal vessel's saddle; the host is a cylinder.
    Saddle {
        width_mm: f64,
        /// Base to the vessel's bottom.
        height_mm: f64,
        #[serde(default = "default_contact_angle")]
        contact_angle_deg: f64,
        web_thk_mm: f64,
        rib_count: u32,
        rib_thk_mm: f64,
        base_plate: Plate,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wear_plate: Option<WearPlate>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor_bolts: Option<AnchorBolts>,
        /// The sliding saddle: its anchor bolt holes are slots along the axis (Plan-2 D2.3).
        #[serde(default, skip_serializing_if = "is_false")]
        sliding: bool,
        /// A slot's length along the axis; default twice the hole.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot_mm: Option<f64>,
    },
    /// A pattern of legs.
    Leg {
        count: u32,
        section: LegSection,
        length_mm: f64,
        #[serde(default)]
        attach: LegAttach,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        base_plate: Option<Plate>,
        #[serde(default)]
        start_angle_deg: f64,
        /// A pad between each leg and the shell (legs on the shell).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pad: Option<LegPad>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bracing: Option<Bracing>,
    },
    /// A pattern of bracket (lug) supports.
    Bracket {
        count: u32,
        gusset: Gusset,
        top_plate: Plate,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bottom_plate: Option<Plate>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bolt_holes: Option<BoltHoles>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pad: Option<BracketPad>,
    },
    /// Anchor-bolt chairs around a skirt.
    AnchorChair {
        count: u32,
        height_mm: f64,
        width_mm: f64,
        gusset_thk_mm: f64,
        top_plate_thk_mm: f64,
        bolt_dia_mm: f64,
        /// `ring`: one continuous top ring over every chair (Plan-2 D2.1).
        #[serde(default, skip_serializing_if = "is_default")]
        style: ChairStyle,
    },
    StiffeningRing {
        section: RingSection,
        #[serde(default)]
        inside: bool,
    },
    /// A half-pipe coil wound on the shell; give `turns` or `end_axial_mm`.
    LimpetCoil {
        pipe_nps: String,
        schedule: String,
        pitch_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turns: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end_axial_mm: Option<f64>,
        #[serde(default)]
        start_angle_deg: f64,
        #[serde(default)]
        hand: Hand,
        #[serde(default = "yes")]
        half_pipe: bool,
    },
    LiftingLug {
        style: LugStyle,
        plate: LugPlate,
        hole_dia_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pad: Option<Pad>,
        /// A trunnion made of pipe (hollow), its OD and wall from the tables (Plan-2 D2.3);
        /// absent: a solid round `plate.len_mm` across.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trunnion_pipe: Option<PipeSize>,
    },
    InsulationRing {
        width_mm: f64,
        thk_mm: f64,
        segments: u32,
    },
    Clip {
        plate: Plate,
        count: u32,
        purpose: ClipPurpose,
    },
    /// A conventional jacket on a cylinder: a shell `gap_mm` outside the host from `axial` for
    /// `length_mm`, closed at both ends by flat closure rings (Plan-2 D1.6).
    Jacket {
        gap_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
        /// Default: the jacket's thickness.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        closure_thk_mm: Option<f64>,
    },
    /// An opening through a skirt with its sleeve (Plan-2 D2.1): an access opening, a vent or a
    /// pipe sleeve, `axial` at its centre, `count` of them evenly round from `angle_deg`. The hole
    /// is cut in the skirt to the sleeve's outside; the sleeve is its own body.
    SkirtOpening {
        purpose: OpeningPurpose,
        /// The sleeve's bore (the clear opening).
        diameter_mm: f64,
        /// Default 10 mm (access), 6 mm (vent, pipe sleeve).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sleeve_thk_mm: Option<f64>,
        /// How far the sleeve stands out of the skirt's outside; default 100 mm (access, pipe
        /// sleeve), 50 mm (vent).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        projection_mm: Option<f64>,
        /// How far it stands into the skirt.
        #[serde(default)]
        inside_mm: f64,
        #[serde(default = "one")]
        count: u32,
        /// The nozzle whose elbow's run leaves through it: the opening then stands where the run
        /// crosses the skirt (`axial` and `angle_deg` are not used).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nozzle: Option<String>,
    },
    /// Fire-proofing on a skirt (Plan-2 D2.1): concrete `thickness_mm` thick from `axial` for
    /// `height_mm`, outside and (or) inside, standing on the base ring.
    Fireproofing {
        thickness_mm: f64,
        height_mm: f64,
        #[serde(default = "yes")]
        outside: bool,
        #[serde(default = "yes")]
        inside: bool,
    },
    /// Tray support rings inside a cylinder (Plan-2 D2.4): `count` rings `spacing_mm` apart
    /// upward from `axial` (each ring's top), each `width_mm` in from the shell and `thk_mm`
    /// thick; with a downcomer's bolting bars at the chord toward `angle_deg`.
    TrayRing {
        width_mm: f64,
        thk_mm: f64,
        #[serde(default = "one")]
        count: u32,
        #[serde(default)]
        spacing_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        downcomer: Option<Downcomer>,
    },
    /// A wire-mesh demister pad across a cylinder (Plan-2 D2.4), its underside at `axial`, on a
    /// support ring, between optional grids.
    Demister {
        thickness_mm: f64,
        /// Gap between the pad and the shell; default 5 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clearance_mm: Option<f64>,
        /// Default 50 × 10.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        support_ring: Option<RingBar>,
        /// Top and bottom grids as plates of this equivalent thickness (0: none).
        #[serde(default)]
        grid_thk_mm: f64,
    },
    /// A segmental baffle square to the axis (Plan-2 D2.4): the shell's circle less a window
    /// `cut_mm` high at `angle_deg`, centred on `axial`.
    Baffle {
        cut_mm: f64,
        thk_mm: f64,
        /// Gap to the shell; default 3 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clearance_mm: Option<f64>,
    },
    /// A weir square to the axis (Plan-2 D2.4): the segment of the shell's circle `height_mm`
    /// high from the shell at `angle_deg` (a horizontal drum: 180°, the bottom), centred on
    /// `axial`.
    Weir {
        height_mm: f64,
        thk_mm: f64,
    },
    /// An impingement plate inside the shell in front of an inlet (Plan-2 D2.4): a flat plate
    /// `width_mm` across by `length_mm` along the axis, `gap_mm` in from the shell at
    /// `angle_deg`, on two bars to the shell.
    ImpingementPlate {
        width_mm: f64,
        length_mm: f64,
        thk_mm: f64,
        gap_mm: f64,
        /// Default: the plate's thickness.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bar_thk_mm: Option<f64>,
    },
    /// An inlet distributor (Plan-2 D2.4): a pipe header across the vessel at `axial`, along the
    /// diameter through `angle_deg`, capped, with holes along its underside.
    Distributor {
        nps: String,
        schedule: String,
        /// Default: the inside diameter less 100 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        length_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        perforations: Option<Perforations>,
        #[serde(default = "yes")]
        capped: bool,
    },
    /// A nameplate on its bracket (Plan-2 D2.5): two stand-off plates and the plate
    /// (`len_mm` along the axis, `wid_mm` across), `standoff_mm` off the shell at `angle_deg`.
    Nameplate {
        plate: Plate,
        #[serde(default = "default_standoff")]
        standoff_mm: f64,
        /// Default 6 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bracket_thk_mm: Option<f64>,
    },
    /// Earthing bosses (Plan-2 D2.5): round bars standing out of the shell, `count` of them
    /// evenly round from `angle_deg`.
    EarthingBoss {
        dia_mm: f64,
        length_mm: f64,
        #[serde(default = "one")]
        count: u32,
    },
    /// A davit socket (Plan-2 D2.5): a pipe parallel to the axis, `standoff_mm` off the shell at
    /// `angle_deg`, from `axial` (its bottom) up `length_mm`, closed at the bottom and held by
    /// two clips.
    DavitSocket {
        nps: String,
        schedule: String,
        length_mm: f64,
        standoff_mm: f64,
        /// Default 12 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        clip_thk_mm: Option<f64>,
    },
    /// A circular platform round a vertical vessel (Plan-2 D2.5, stretch goal): a deck
    /// `width_mm` wide `gap_mm` off the shell, over `sweep_deg` centred on `angle_deg`, its top
    /// at `axial`; a toe plate, posts and two rails at its outer edge.
    Platform {
        width_mm: f64,
        sweep_deg: f64,
        #[serde(default = "default_platform_gap")]
        gap_mm: f64,
        /// Default 8 mm (a chequer plate).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deck_thk_mm: Option<f64>,
        #[serde(default = "yes")]
        handrail: bool,
    },
    /// A ladder up a vertical vessel (Plan-2 D2.5, stretch goal): two flat-bar rails
    /// `width_mm` apart (centres), `standoff_mm` off the shell at `angle_deg`, from `axial` up
    /// `height_mm`, with round rungs.
    Ladder {
        height_mm: f64,
        #[serde(default = "default_ladder_width")]
        width_mm: f64,
        #[serde(default = "default_ladder_standoff")]
        standoff_mm: f64,
        /// Default 20 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rung_dia_mm: Option<f64>,
        /// Default 300 mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rung_spacing_mm: Option<f64>,
        /// Default 65 × 12 flat bar.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rail: Option<RingBar>,
    },
}

/// What a skirt opening is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OpeningPurpose {
    Access,
    Vent,
    PipeSleeve,
}

/// A downcomer's bolting bars: two flat bars on the shell where the downcomer's chord meets it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Downcomer {
    /// From the vessel axis to the chord, toward the attachment's `angle_deg`.
    pub chord_mm: f64,
    /// The bars' height, down from the ring's underside.
    pub height_mm: f64,
    /// How far each bar stands in from the shell.
    pub width_mm: f64,
    pub thk_mm: f64,
}

/// A flat bar: `width_mm` by `thk_mm`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RingBar {
    pub width_mm: f64,
    pub thk_mm: f64,
}

/// A pipe size from the tables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PipeSize {
    pub nps: String,
    pub schedule: String,
}

/// How anchor chairs are made (Plan-2 D2.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChairStyle {
    /// A top plate per chair.
    #[default]
    Chairs,
    /// One continuous top ring over every chair (a double base ring).
    Ring,
}

/// A pad behind each bracket (Plan-2 D2.3): a curved plate on the shell `margin_mm` (default
/// 25) bigger than the bracket all round.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BracketPad {
    pub thk_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_mm: Option<f64>,
}

/// A pad between a leg and the shell (Plan-2 D2.2): `width_mm` round the shell, `length_mm`
/// along the axis (centred on the leg's top end), `thk_mm` thick.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LegPad {
    pub width_mm: f64,
    pub length_mm: f64,
    pub thk_mm: f64,
}

/// Round-bar bracing between neighbouring legs (Plan-2 D2.2).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Bracing {
    #[serde(default)]
    pub style: BracingStyle,
    pub rod_dia_mm: f64,
    /// Below the legs' tops to the bracing's upper ends; default 15 % of the leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_mm: Option<f64>,
    /// Above the legs' feet to the bracing's lower ends; default 15 % of the leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BracingStyle {
    /// Two crossing bars per bay.
    #[default]
    X,
    /// One diagonal per bay.
    Single,
}

impl AttachmentKind {
    /// The `kind` string as the JSON writes it.
    pub fn name(&self) -> &'static str {
        match self {
            AttachmentKind::Nozzle { .. } => "nozzle",
            AttachmentKind::Saddle { .. } => "saddle",
            AttachmentKind::Leg { .. } => "leg",
            AttachmentKind::Bracket { .. } => "bracket",
            AttachmentKind::AnchorChair { .. } => "anchor_chair",
            AttachmentKind::StiffeningRing { .. } => "stiffening_ring",
            AttachmentKind::LimpetCoil { .. } => "limpet_coil",
            AttachmentKind::LiftingLug { .. } => "lifting_lug",
            AttachmentKind::InsulationRing { .. } => "insulation_ring",
            AttachmentKind::Clip { .. } => "clip",
            AttachmentKind::Jacket { .. } => "jacket",
            AttachmentKind::SkirtOpening { .. } => "skirt_opening",
            AttachmentKind::Fireproofing { .. } => "fireproofing",
            AttachmentKind::TrayRing { .. } => "tray_ring",
            AttachmentKind::Demister { .. } => "demister",
            AttachmentKind::Baffle { .. } => "baffle",
            AttachmentKind::Weir { .. } => "weir",
            AttachmentKind::ImpingementPlate { .. } => "impingement_plate",
            AttachmentKind::Distributor { .. } => "distributor",
            AttachmentKind::Nameplate { .. } => "nameplate",
            AttachmentKind::EarthingBoss { .. } => "earthing_boss",
            AttachmentKind::DavitSocket { .. } => "davit_socket",
            AttachmentKind::Platform { .. } => "platform",
            AttachmentKind::Ladder { .. } => "ladder",
        }
    }

    /// Inside the vessel (Plan-2 D2.4): drawn dashed behind the shell.
    pub fn is_internal(&self) -> bool {
        matches!(
            self,
            AttachmentKind::TrayRing { .. }
                | AttachmentKind::Demister { .. }
                | AttachmentKind::Baffle { .. }
                | AttachmentKind::Weir { .. }
                | AttachmentKind::ImpingementPlate { .. }
                | AttachmentKind::Distributor { .. }
        )
    }
}

fn default_contact_angle() -> f64 {
    120.0
}

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn one() -> u32 {
    1
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

fn default_standoff() -> f64 {
    50.0
}

fn default_platform_gap() -> f64 {
    150.0
}

fn default_ladder_width() -> f64 {
    450.0
}

fn default_ladder_standoff() -> f64 {
    200.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NeckType {
    #[default]
    Pipe,
    /// Long weld neck: neck and flange one forging, the neck's OD the flange row's hub.
    Lwn,
    Forged,
    /// A forged heavy-wall neck of `neck_od_mm` and `bore_mm`.
    HeavyBarrel,
    /// Rolled from plate `neck_thk_mm` thick to `neck_od_mm` or `bore_mm`; `nps` is then only its
    /// nominal size (and the table size of its flange).
    Rolled,
    /// Pipe with a thick reinforcing hub at the shell (`hub`), tapering to the pipe.
    Hub,
}

/// A nozzle's materials part by part; a part without one has the attachment's `material` (or what
/// goes with it in the part's form), else the vessel's material of that form.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleMaterials {
    /// The neck, or the coupling or outlet in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neck: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flange: Option<String>,
    /// Every pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pad: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

/// A part of a nozzle that has its own material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NozzlePart {
    Neck,
    Flange,
    Pad,
    Cover,
}

/// The reinforcing hub of a `hub` neck: the neck is `thk_mm` thick through the wall and
/// `height_mm` beyond the host's outside, then tapers to the pipe. The bore stays the pipe's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NeckHub {
    /// Total wall at the shell.
    pub thk_mm: f64,
    /// The straight part, from where the nozzle's axis leaves the host's outside.
    pub height_mm: f64,
    /// The taper's angle to the nozzle's axis.
    #[serde(default = "default_hub_bevel")]
    pub bevel_deg: f64,
}

fn default_hub_bevel() -> f64 {
    30.0
}

/// Which way an elbow outside the vessel turns its run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BendTurn {
    #[default]
    Down,
    Up,
    /// Around the vessel, clockwise or counter-clockwise seen from above (from the left end,
    /// horizontal vessels).
    Clockwise,
    Counterclockwise,
    /// Along the vessel's axis toward its start (the bottom or left end) or its end.
    TowardStart,
    TowardEnd,
    /// Toward the azimuth `azimuth_deg`: for nozzles along the vessel's axis.
    Azimuth,
}

/// An elbow and a straight run outside the vessel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutsideElbow {
    #[serde(default)]
    pub turn: BendTurn,
    /// For `turn: azimuth`, on the vessel's own angles.
    #[serde(default, skip_serializing_if = "is_default")]
    pub azimuth_deg: f64,
    /// How far the elbow turns.
    #[serde(default = "right_angle", skip_serializing_if = "is_right_angle")]
    pub angle_deg: f64,
    /// Short radius (1.0 D) instead of long radius (1.5 D, ASME B16.9).
    #[serde(default, skip_serializing_if = "is_false")]
    pub short_radius: bool,
    /// A bend of its own centreline radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_mm: Option<f64>,
    /// From where the two centrelines meet to the flange face or weld end.
    pub run_mm: f64,
}

fn right_angle() -> f64 {
    90.0
}

fn is_right_angle(deg: &f64) -> bool {
    *deg == 90.0
}

/// Which way an elliptical neck's long side lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LongAxis {
    /// Around the vessel: the short side along the axis.
    #[default]
    Around,
    /// Along the vessel's axis (on a head: toward the axis).
    Along,
}

/// An elliptical neck, by its inside (clear) opening.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Oval {
    pub long_mm: f64,
    pub short_mm: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub long_axis: LongAxis,
    /// The inside cover's plate; default 20 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_thk_mm: Option<f64>,
}

/// A forged fitting on the shell in place of a pipe neck and flange.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Fitting {
    /// An ASME B16.11 socket-weld (or threaded) coupling, class 3000 or 6000.
    Coupling {
        class: u32,
        #[serde(default)]
        full: bool,
    },
    /// A weld-on branch outlet (MSS SP-97 weldolet), `STD` or `XS`.
    Outlet {
        #[serde(default = "std_weight")]
        weight: String,
    },
}

fn std_weight() -> String {
    "STD".into()
}

/// Where an internal pipe's elbow turns its leg.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ElbowTurn {
    Down,
    Up,
    /// Along the circumferential tangent, clockwise or counter-clockwise seen from above (from the
    /// left end, horizontal vessels).
    Clockwise,
    Counterclockwise,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Elbow {
    pub turn: ElbowTurn,
    /// Leg after the elbow.
    #[serde(default)]
    pub leg_mm: f64,
    /// Short radius (1.0 D) instead of long radius (1.5 D, ASME B16.9).
    #[serde(default)]
    pub short_radius: bool,
}

/// A row of holes along the last straight run of an internal pipe (a sparger).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Perforations {
    pub count: u32,
    pub dia_mm: f64,
}

/// The nozzle's pipe carried on inside the vessel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InternalPipe {
    /// Straight length from the inside surface along the nozzle's axis.
    pub length_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elbow: Option<Elbow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perforations: Option<Perforations>,
    /// A plate closes the far end.
    #[serde(default)]
    pub capped: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VortexStyle {
    /// Two plates crossing on the nozzle's axis.
    #[default]
    Cross,
    /// A round plate over the outlet on four bars.
    Plate,
}

/// A vortex breaker over an outlet, inside the vessel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VortexBreaker {
    #[serde(default)]
    pub style: VortexStyle,
    /// Plate width (cross) or diameter (plate); default twice the neck OD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    /// Height above the inside surface; default half the neck OD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// Default 6 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thk_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FlangeStandard {
    #[serde(rename = "B16.5")]
    B16_5,
    #[serde(rename = "B16.47A")]
    B16_47A,
    #[serde(rename = "B16.47B")]
    B16_47B,
    /// EN 1092-1; `class` is the PN number.
    #[serde(rename = "EN1092-1", alias = "EN 1092-1")]
    En1092_1,
    /// No table: the flange's own `dims`.
    #[serde(rename = "custom")]
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    #[default]
    Rf,
    Ff,
    Rtj,
}

/// Where a nozzle flange's bolt holes are about its axis, from the plane through the nozzle and
/// the vessel's axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum HolePosition {
    /// Two holes either side of each centreline (the usual position).
    #[default]
    Straddle,
    /// A hole on the centreline.
    OnCentreline,
    /// Turned from the straddling position by `deg` (counter-clockwise, looking at the flange
    /// face).
    Turned { deg: f64 },
}

impl HolePosition {
    /// The first hole's angle (degrees) from the centreline, for `n` holes.
    pub fn first_deg(&self, n: u32) -> f64 {
        let half = 180.0 / f64::from(n.max(1));
        match self {
            HolePosition::Straddle => half,
            HolePosition::OnCentreline => 0.0,
            HolePosition::Turned { deg } => half + deg,
        }
    }
}

/// The weld preparation on a nozzle's plain end: a V bevel at `angle_deg` from the plane of the
/// end, down to a root face `land_mm` wide at the bore (ASME B16.25: 37.5°, 1.6 mm).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldPrep {
    #[serde(default = "bevel_angle")]
    pub angle_deg: f64,
    #[serde(default = "bevel_land")]
    pub land_mm: f64,
}

fn bevel_angle() -> f64 {
    37.5
}

fn bevel_land() -> f64 {
    1.6
}

impl Default for WeldPrep {
    fn default() -> Self {
        WeldPrep { angle_deg: bevel_angle(), land_mm: bevel_land() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlange {
    pub standard: FlangeStandard,
    /// 150, 300, 600, 900, 1500, 2500; the PN number (6 … 100) for `EN1092-1`; 0 when a `custom`
    /// flange has none.
    #[serde(default)]
    pub class: u32,
    #[serde(rename = "type")]
    pub kind: FlangeKind,
    #[serde(default)]
    pub facing: Facing,
    /// The bolt holes' position about the nozzle's axis (default: straddling the centrelines).
    #[serde(default, skip_serializing_if = "is_default")]
    pub holes: HolePosition,
    /// A `custom` flange's dimensions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dims: Option<NozzleFlangeDims>,
}

impl NozzleFlange {
    /// The class as the tables write it: `150`, `PN16`.
    pub fn class_key(&self) -> String {
        if self.standard == FlangeStandard::En1092_1 { format!("PN{}", self.class) } else { self.class.to_string() }
    }

    /// The rating as people write it: `Cl 150`, `PN 16`, `custom`.
    pub fn rating(&self) -> String {
        match self.standard {
            FlangeStandard::En1092_1 => format!("PN {}", self.class),
            FlangeStandard::Custom if self.class == 0 => "custom".into(),
            _ => format!("Cl {}", self.class),
        }
    }

    /// The nominal size in the standard's own terms: `NPS 4`, `DN 100`.
    pub fn size(&self, nps: &str) -> String {
        match triya_stdlib::dn_of_nps(nps).filter(|_| self.standard == FlangeStandard::En1092_1) {
            Some(dn) => format!("DN {dn}"),
            None => format!("NPS {}", nps.trim()),
        }
    }
}

/// A nozzle flange given by its dimensions (`flange.standard: custom`). A flange without a hub is
/// a plate ring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlangeDims {
    pub od_mm: f64,
    pub bolt_circle_mm: f64,
    pub bolt_count: u32,
    pub bolt_hole_mm: f64,
    /// The ring, without the raised face.
    pub thickness_mm: f64,
    /// The hub's diameter where it meets the ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_od_mm: Option<f64>,
    /// The hub's length behind the ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_len_mm: Option<f64>,
    /// Raised-face diameter and height; without them the face is flat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rf_d_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rf_h_mm: Option<f64>,
    /// Bore of a slip-on, lap-joint or socket-weld flange; default the neck's OD plus 1.6 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bore_mm: Option<f64>,
    /// Stud diameter; default the hole less 3 mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bolt_dia_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionFrom {
    /// The vessel centreline.
    Cl,
    /// The shell's outside surface.
    Od,
    /// The insulation's outside surface (`global.insulation_thickness_mm`).
    Insulation,
}

/// Where the flange face is: `mm` from `from`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Projection {
    pub from: ProjectionFrom,
    pub mm: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NozzleAttach {
    #[default]
    SetIn,
    SetOn,
}

/// A reinforcing pad around a nozzle or under a lug.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pad {
    /// Beyond the neck (or lug) all round.
    pub width_mm: f64,
    pub thickness_mm: f64,
    /// A nozzle's pad in two halves, parted across the vessel's axis.
    #[serde(default, skip_serializing_if = "is_false")]
    pub halves: bool,
    /// The diameter of a nozzle pad's tell-tale hole (one in each half).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tell_tale_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ManwayKind {
    #[default]
    Manway,
    Handhole,
    Inspection,
}

/// A manway, handhole or inspection opening: its nozzle carries a blind cover on the flange
/// (unless the flange is the blind itself), held by a davit or a hinge (Plan-2 D1.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Manway {
    #[serde(default)]
    pub davit: bool,
    #[serde(default)]
    pub hinge: bool,
    /// A blind cover on the flange (default yes).
    #[serde(default = "yes")]
    pub cover: bool,
    #[serde(default)]
    pub kind: ManwayKind,
}

impl Default for Manway {
    fn default() -> Self {
        Manway { davit: false, hinge: false, cover: true, kind: ManwayKind::Manway }
    }
}

/// A rectangular plate: length, width, thickness.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Plate {
    pub len_mm: f64,
    pub wid_mm: f64,
    pub thk_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WearPlate {
    pub thk_mm: f64,
    pub width_mm: f64,
    pub angle_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AnchorBolts {
    pub count: u32,
    pub dia_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LegSection {
    Pipe {
        nps: String,
        schedule: String,
    },
    /// Angle designation as written (`"ISA 75x75x8"`).
    Angle {
        size: String,
    },
    /// A channel from upstream's standard sizes (`PFC 200x90x30`, `RSC 203x89`), web on the
    /// shell, opening outward (Plan-2 D2.2).
    Channel {
        size: String,
    },
    /// An H beam (parallel flanges) by its dimensions, a flange on the shell (Plan-2 D2.2).
    Beam {
        height_mm: f64,
        width_mm: f64,
        web_mm: f64,
        flange_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        root_radius_mm: Option<f64>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LegAttach {
    Head,
    #[default]
    Shell,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Gusset {
    pub height_mm: f64,
    pub width_mm: f64,
    pub thk_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoltHoles {
    pub count: u32,
    pub dia_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RingSection {
    Bar {
        height_mm: f64,
        thk_mm: f64,
    },
    Angle {
        size: String,
    },
    /// A tee: the web standing off the shell, the flange across its end (a ring girder,
    /// Plan-2 D2.3).
    Tee {
        web_height_mm: f64,
        web_thk_mm: f64,
        flange_width_mm: f64,
        flange_thk_mm: f64,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    #[default]
    Rh,
    Lh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LugStyle {
    Longitudinal,
    Circumferential,
    Trunnion,
    Tailing,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LugPlate {
    pub len_mm: f64,
    pub height_mm: f64,
    pub thk_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClipPurpose {
    Ladder,
    Platform,
    PipeSupport,
    Earthing,
    Nameplate,
}

// ---------------------------------------------------------------------------------------------
// §5 design data, notes, revisions

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Pressure {
    pub kpa: f64,
    pub at_c: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Nameplate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
}

/// Drawing and BOM data only: Triya does no code calculations in the beta.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignData {
    /// `"ASME VIII-1 2025"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mawp_int: Option<Pressure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mawp_ext: Option<Pressure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_temp_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mdmt_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hydrotest_kpa: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pwht: Option<bool>,
    /// `"Spot"`, `"Full"`, `"None"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint_eff: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seismic_code: Option<String>,
    /// Computed values fill the weights when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity_m3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nameplate: Option<Nameplate>,
    /// What the vessel holds in operation, from the bottom up (Plan-2 G.1): each fills from the
    /// one below to its own level. Mass only (`vessel.weights`), no calculation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contents: Vec<Contents>,
    /// Which parts the lifting (erection) weight leaves out or keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifting: Option<Lifting>,
}

/// An exchanger's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Around the tubes, inside the shell.
    Shell,
    /// Inside the tubes and the channels.
    Tube,
}

/// One liquid (or packed solid) the vessel holds in operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Contents {
    /// `"Water"`, `"Crude"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// kg/m³.
    pub density_kg_m3: f64,
    /// The surface: a vertical vessel's from the datum (the drawing's elevations); a horizontal
    /// vessel's above the inside bottom of its largest shell. Absent: full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_mm: Option<f64>,
    /// An exchanger's side it fills (absent: the whole vessel; on a plain vessel it is ignored).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
}

/// The lifting weight's parts: by default every part except fire-proofing, platforms and
/// ladders (fitted after erection).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Lifting {
    /// Attachment ids left off as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// Attachment ids kept although their kind is left off by default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
}

impl DesignData {
    pub fn is_empty(&self) -> bool {
        *self == DesignData::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Revision {
    #[serde(default)]
    pub rev: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub desc: String,
}

// ---------------------------------------------------------------------------------------------
// Validation

fn invalid(at: &str, msg: impl std::fmt::Display) -> VesselError {
    VesselError::Invalid(format!("{at}: {msg}"))
}

/// A length: finite, > 0, ≤ [`MAX_LENGTH_MM`].
fn positive(at: &str, name: &str, x: f64) -> Result<()> {
    if x.is_finite() && x > 0.0 && x <= MAX_LENGTH_MM {
        Ok(())
    } else {
        Err(invalid(at, format!("`{name}` must be a finite length in mm, > 0 and ≤ {MAX_LENGTH_MM} (got {x})")))
    }
}

/// A length that may be zero: finite, 0 … [`MAX_LENGTH_MM`].
fn non_negative(at: &str, name: &str, x: f64) -> Result<()> {
    if x.is_finite() && (0.0..=MAX_LENGTH_MM).contains(&x) {
        Ok(())
    } else {
        Err(invalid(at, format!("`{name}` must be a finite length in mm, 0 … {MAX_LENGTH_MM} (got {x})")))
    }
}

fn opt_positive(at: &str, name: &str, x: Option<f64>) -> Result<()> {
    x.map_or(Ok(()), |x| positive(at, name, x))
}

fn opt_non_negative(at: &str, name: &str, x: Option<f64>) -> Result<()> {
    x.map_or(Ok(()), |x| non_negative(at, name, x))
}

/// A finite number within `lo ..= hi` (angles, temperatures, pressures).
fn within(at: &str, name: &str, x: f64, lo: f64, hi: f64) -> Result<()> {
    if x.is_finite() && x >= lo && x <= hi { Ok(()) } else { Err(invalid(at, format!("`{name}` must be {lo} … {hi} (got {x})"))) }
}

fn count(at: &str, name: &str, n: u32) -> Result<()> {
    if (1..=MAX_COUNT).contains(&n) { Ok(()) } else { Err(invalid(at, format!("`{name}` must be 1 … {MAX_COUNT} (got {n})"))) }
}

/// A flange's class or PN, up to class 2500.
fn rating(at: &str, class: u32) -> Result<()> {
    if (1..=2500).contains(&class) { Ok(()) } else { Err(invalid(at, format!("`flange.class` must be 1 … 2500 (got {class})"))) }
}

fn ident(at: &str, name: &str, s: &str) -> Result<()> {
    if s.is_empty() || s.len() > MAX_ID_LEN || s.chars().any(char::is_control) {
        return Err(invalid(at, format!("`{name}` must be 1 … {MAX_ID_LEN} characters without control characters")));
    }
    Ok(())
}

/// Free text: at most `max` bytes. Newlines and tabs are allowed, other control characters not.
fn text(at: &str, name: &str, s: &str, max: usize) -> Result<()> {
    if s.len() > max || s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(invalid(at, format!("`{name}` must be at most {max} bytes without control characters")));
    }
    Ok(())
}

fn opt_text(at: &str, name: &str, s: &Option<String>, max: usize) -> Result<()> {
    s.as_deref().map_or(Ok(()), |s| text(at, name, s, max))
}

fn plate(at: &str, name: &str, p: &Plate) -> Result<()> {
    positive(at, &format!("{name}.len_mm"), p.len_mm)?;
    positive(at, &format!("{name}.wid_mm"), p.wid_mm)?;
    positive(at, &format!("{name}.thk_mm"), p.thk_mm)
}

fn gasket_spec(at: &str, g: &GasketSpec) -> Result<()> {
    opt_positive(at, "gasket.id_mm", g.id_mm)?;
    opt_positive(at, "gasket.od_mm", g.od_mm)?;
    opt_positive(at, "gasket.thickness_mm", g.thickness_mm)?;
    if let (Some(i), Some(o)) = (g.id_mm, g.od_mm)
        && i >= o
    {
        return Err(invalid(at, "the gasket's `id_mm` must be smaller than its `od_mm`"));
    }
    Ok(())
}

fn pad(at: &str, p: &Pad) -> Result<()> {
    positive(at, "pad.width_mm", p.width_mm)?;
    opt_positive(at, "pad.tell_tale_mm", p.tell_tale_mm)?;
    if p.tell_tale_mm.is_some_and(|d| d >= p.width_mm) {
        return Err(invalid(at, "`pad.tell_tale_mm` must be smaller than the pad's width"));
    }
    if p.halves && p.width_mm <= crate::nozzle::PAD_GAP_MM {
        return Err(invalid(at, "the pad is too narrow to part in two halves"));
    }
    positive(at, "pad.thickness_mm", p.thickness_mm)
}

fn pressure(at: &str, name: &str, p: &Option<Pressure>) -> Result<()> {
    if let Some(p) = p {
        within(at, &format!("{name}.kpa"), p.kpa, -1.0e3, 1.0e6)?;
        within(at, &format!("{name}.at_c"), p.at_c, -273.15, 2000.0)?;
    }
    Ok(())
}

impl VesselDoc {
    /// A new, empty vessel with the default globals.
    pub fn new(title: Option<String>) -> VesselDoc {
        VesselDoc {
            schema: SCHEMA.into(),
            id: default_vessel_id(),
            title,
            global: Global::default(),
            units: Units::default(),
            template: None,
            exchanger: None,
            elements: Vec::new(),
            attachments: Vec::new(),
            design_data: DesignData::default(),
            notes: Vec::new(),
            revisions: Vec::new(),
            extra: serde_json::Map::new(),
            unknown: BTreeMap::new(),
        }
    }

    /// A single cylinder (inside diameter `d`, wall `t`, length `l`): the smallest useful vessel.
    pub fn cylinder(id: &str, d: f64, t: f64, l: f64) -> VesselDoc {
        let mut doc = VesselDoc::new(None);
        doc.elements.push(Element {
            id: id.into(),
            mark: None,
            kind: ElementKind::Cylinder { length_mm: l },
            thickness_mm: t,
            diameter_mm: Some(d),
            material: None,
            description: None,
            plates: None,
        });
        doc
    }

    pub fn from_json(text: &str) -> Result<VesselDoc> {
        if text.len() > MAX_JSON_BYTES {
            return Err(VesselError::Json(format!("vessel JSON is larger than {} MiB", MAX_JSON_BYTES >> 20)));
        }
        let v: Value = serde_json::from_str(text)?;
        VesselDoc::from_value(&v)
    }

    /// Read a document (1.0, or 0.1 upgraded to 1.0) and validate it.
    pub fn from_value(v: &serde_json::Value) -> Result<VesselDoc> {
        VesselDoc::from_value_migrating(v).map(|(d, _)| d)
    }

    /// As [`VesselDoc::from_value`], also saying which older schema the document was upgraded
    /// from. 0.1 → 1.0 changes only the tag: every field 1.0 adds is optional, and nothing 0.1
    /// had changed meaning. A newer or unknown schema is refused (its fields could mean
    /// something this version would silently drop).
    pub fn from_value_migrating(v: &serde_json::Value) -> Result<(VesselDoc, Option<&'static str>)> {
        let schema = v.get("schema").and_then(Value::as_str).unwrap_or_default();
        let from = match schema {
            SCHEMA => None,
            SCHEMA_0_1 => Some(SCHEMA_0_1),
            s if s.starts_with("triya.vessel/") => {
                return Err(VesselError::Invalid(format!(
                    "`{}` was made by a newer Triya (this one reads {SCHEMA_0_1} and {SCHEMA})",
                    s.chars().take(40).collect::<String>()
                )));
            }
            s => {
                return Err(VesselError::Invalid(format!("schema must be `{SCHEMA}` (got `{}`)", s.chars().take(40).collect::<String>())));
            }
        };
        let mut doc = VesselDoc::from_value_unchecked(v)?;
        if from.is_some() {
            doc.schema = SCHEMA.into();
        }
        doc.validate()?;
        Ok((doc, from))
    }

    fn from_value_unchecked(v: &serde_json::Value) -> Result<VesselDoc> {
        // Refuse oversized lists before copying them into the model.
        let len = |key: &str| v.get(key).and_then(serde_json::Value::as_array).map_or(0, Vec::len);
        if len("elements") > MAX_ELEMENTS {
            return Err(VesselError::Invalid(format!("at most {MAX_ELEMENTS} elements (got {})", len("elements"))));
        }
        if len("attachments") > MAX_ATTACHMENTS {
            return Err(VesselError::Invalid(format!("at most {MAX_ATTACHMENTS} attachments (got {})", len("attachments"))));
        }
        Ok(serde_json::from_value(v.clone())?)
    }

    pub fn to_value(&self) -> Result<serde_json::Value> {
        Ok(serde_json::to_value(self)?)
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    pub fn attachment(&self, id: &str) -> Option<&Attachment> {
        self.attachments.iter().find(|a| a.id == id)
    }

    /// The label an attachment or element shows: its mark, else its id.
    pub fn mark_of<'a>(&'a self, id: &'a str) -> &'a str {
        self.attachments
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.mark.as_deref())
            .or_else(|| self.elements.iter().find(|e| e.id == id).and_then(|e| e.mark.as_deref()))
            .unwrap_or(id)
    }

    /// The JSON schema of the document (what `vessel-schema.json` holds).
    pub fn json_schema() -> Value {
        serde_json::to_value(schemars::schema_for!(VesselDoc)).unwrap_or(Value::Null)
    }

    /// Everything a resolver or emitter may assume: the schema, bounded counts and texts, unique
    /// ids, finite lengths, attachments on existing hosts.
    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA {
            return Err(VesselError::Invalid(format!("schema must be `{SCHEMA}` (got `{}`)", self.schema.chars().take(40).collect::<String>())));
        }
        ident("vessel", "id", &self.id)?;
        opt_text("vessel", "title", &self.title, 256)?;
        if self.elements.len() > MAX_ELEMENTS {
            return Err(VesselError::Invalid(format!("at most {MAX_ELEMENTS} elements (got {})", self.elements.len())));
        }
        if self.attachments.len() > MAX_ATTACHMENTS {
            return Err(VesselError::Invalid(format!("at most {MAX_ATTACHMENTS} attachments (got {})", self.attachments.len())));
        }
        if self.notes.len() > MAX_NOTES || self.revisions.len() > MAX_NOTES {
            return Err(VesselError::Invalid(format!("at most {MAX_NOTES} notes and {MAX_NOTES} revisions")));
        }
        for n in &self.notes {
            text("notes", "note", n, MAX_TEXT_LEN)?;
        }
        for r in &self.revisions {
            for (name, s) in [("rev", &r.rev), ("date", &r.date), ("by", &r.by)] {
                text("revisions", name, s, MAX_ID_LEN)?;
            }
            text("revisions", "desc", &r.desc, MAX_TEXT_LEN)?;
        }
        let extra_bytes =
            serde_json::to_string(&self.extra).map_or(usize::MAX, |s| s.len()) + serde_json::to_string(&self.unknown).map_or(usize::MAX, |s| s.len());
        if extra_bytes > MAX_EXTRA_BYTES {
            return Err(VesselError::Invalid(format!("`extra` and unknown fields together must be at most {MAX_EXTRA_BYTES} bytes")));
        }
        self.global.validate()?;
        self.design_data.validate()?;
        if let Some(t) = &self.template {
            ident("template", "id", &t.id)?;
        }
        if let Some(x) = &self.exchanger {
            if let Some(d) = &x.designation {
                ident("exchanger", "designation", d)?;
            }
            if serde_json::to_string(x).map_or(usize::MAX, |s| s.len()) > MAX_EXCHANGER_BYTES {
                return Err(VesselError::Invalid(format!("the `exchanger` block must be at most {} KiB", MAX_EXCHANGER_BYTES / 1024)));
            }
        }
        // Marks are labels: unique among the elements, and among the attachments.
        let mut marks: Vec<(&str, bool)> = Vec::new();
        for (m, attachment) in self
            .elements
            .iter()
            .filter_map(|e| e.mark.as_deref().map(|m| (m, false)))
            .chain(self.attachments.iter().filter_map(|a| a.mark.as_deref().map(|m| (m, true))))
        {
            ident("vessel", "mark", m)?;
            if marks.contains(&(m, attachment)) {
                return Err(VesselError::Invalid(format!("mark `{m}` is used twice")));
            }
            marks.push((m, attachment));
        }
        let mut ids: Vec<&str> = Vec::with_capacity(self.elements.len() + self.attachments.len());
        for e in &self.elements {
            e.validate()?;
            if ids.contains(&e.id.as_str()) {
                return Err(VesselError::Invalid(format!("id `{}` is used twice", e.id)));
            }
            ids.push(&e.id);
        }
        for a in &self.attachments {
            a.validate()?;
            if ids.contains(&a.id.as_str()) {
                return Err(VesselError::Invalid(format!("id `{}` is used twice", a.id)));
            }
            ids.push(&a.id);
            if self.element(&a.host).is_none() {
                self.on_nozzle(a)?;
            }
            if let AttachmentKind::SkirtOpening { nozzle: Some(n), .. } = &a.kind {
                match self.attachment(n).map(|x| &x.kind) {
                    Some(AttachmentKind::Nozzle { outside_elbow: Some(_), .. }) => {}
                    _ => return Err(invalid(&format!("attachment `{}`", a.id), format!("`nozzle: {n}` is not a nozzle with an `outside_elbow`"))),
                }
            }
        }
        Ok(())
    }
}

impl VesselDoc {
    /// The nozzle that `a` sits on, when its host is a nozzle.
    pub fn parent_nozzle(&self, a: &Attachment) -> Option<&Attachment> {
        if self.element(&a.host).is_some() {
            return None;
        }
        self.attachment(&a.host).filter(|p| matches!(p.kind, AttachmentKind::Nozzle { .. }))
    }

    /// Whether `a`, whose host is no element, can sit on the nozzle it names.
    pub fn on_nozzle(&self, a: &Attachment) -> Result<()> {
        let at = format!("attachment `{}`", a.id);
        let Some(p) = self.parent_nozzle(a) else {
            return Err(VesselError::Invalid(format!("attachment `{}` sits on unknown element `{}`", a.id, a.host)));
        };
        if !matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            return Err(invalid(&at, format!("only a nozzle can sit on the nozzle `{}`", p.id)));
        }
        if p.id == a.id || self.element(&p.host).is_none() {
            return Err(invalid(&at, format!("`{}` sits on a nozzle itself: a nozzle's own branches carry no further nozzles", p.id)));
        }
        if a.axial.reference != AxialRef::HostFrom {
            return Err(invalid(&at, "a nozzle on a nozzle is placed from its host: `axial.ref` must be `host_from`"));
        }
        if a.frame.on_head() {
            return Err(invalid(&at, "a nozzle on a nozzle is `radial`, `hillside`, `tangential` or `tilted`"));
        }
        if let AttachmentKind::Nozzle { fitting, flange, neck_type, oval, .. } = &p.kind
            && (fitting.is_some() || oval.is_some() || *neck_type == NeckType::Hub || flange.as_ref().is_some_and(|f| f.kind == FlangeKind::Studding))
        {
            return Err(invalid(&at, format!("`{}` has no round pipe neck to sit on", p.id)));
        }
        Ok(())
    }
}

impl Global {
    pub fn validate(&self) -> Result<()> {
        let at = "global";
        within(at, "plant_elevation_mm", self.plant_elevation_mm, -MAX_LENGTH_MM, MAX_LENGTH_MM)?;
        non_negative(at, "corrosion_allowance_mm", self.corrosion_allowance_mm)?;
        non_negative(at, "insulation_thickness_mm", self.insulation_thickness_mm)?;
        if let Some(d) = self.insulation_density_kg_m3 {
            within(at, "insulation_density_kg_m3", d, 0.0, 25_000.0)?;
        }
        text(at, "default_material", &self.default_material, 256)?;
        for form in triya_stdlib::material::Form::OTHERS {
            opt_text(at, &format!("materials.{}", form.code()), self.materials.get(form), 256)?;
        }
        let horizontal_datum = self.datum == Datum::LeftTl;
        if horizontal_datum != (self.orientation == Orientation::Horizontal) {
            return Err(invalid(at, "datum `left_tl` is for horizontal vessels, and a horizontal vessel's datum is `left_tl`"));
        }
        Ok(())
    }
}

impl DesignData {
    pub fn validate(&self) -> Result<()> {
        let at = "design_data";
        for (name, s) in [("code", &self.code), ("rt", &self.rt), ("wind_code", &self.wind_code), ("seismic_code", &self.seismic_code)] {
            opt_text(at, name, s, 256)?;
        }
        pressure(at, "mawp_int", &self.mawp_int)?;
        pressure(at, "mawp_ext", &self.mawp_ext)?;
        for (name, x) in [("design_temp_c", self.design_temp_c), ("mdmt_c", self.mdmt_c)] {
            if let Some(x) = x {
                within(at, name, x, -273.15, 2000.0)?;
            }
        }
        if let Some(x) = self.hydrotest_kpa {
            within(at, "hydrotest_kpa", x, 0.0, 1.0e6)?;
        }
        if let Some(x) = self.joint_eff {
            within(at, "joint_eff", x, 0.0, 1.0)?;
        }
        for (name, x) in [
            ("empty_weight_kg", self.empty_weight_kg),
            ("operating_weight_kg", self.operating_weight_kg),
            ("test_weight_kg", self.test_weight_kg),
            ("capacity_m3", self.capacity_m3),
        ] {
            if let Some(x) = x {
                within(at, name, x, 0.0, 1.0e9)?;
            }
        }
        if self.contents.len() > MAX_CONTENTS {
            return Err(invalid(at, format!("at most {MAX_CONTENTS} contents (got {})", self.contents.len())));
        }
        for c in &self.contents {
            opt_text(at, "contents.name", &c.name, 256)?;
            within(at, "contents.density_kg_m3", c.density_kg_m3, 0.0, 25_000.0)?;
            if let Some(l) = c.level_mm {
                within(at, "contents.level_mm", l, -MAX_LENGTH_MM, MAX_LENGTH_MM)?;
            }
        }
        if let Some(l) = &self.lifting {
            if l.exclude.len() + l.include.len() > MAX_ATTACHMENTS {
                return Err(invalid(at, format!("lifting: at most {MAX_ATTACHMENTS} ids")));
            }
            for id in l.exclude.iter().chain(&l.include) {
                text(at, "lifting id", id, MAX_ID_LEN)?;
            }
        }
        if let Some(n) = &self.nameplate {
            opt_text(at, "nameplate.serial", &n.serial, MAX_ID_LEN)?;
            if let Some(y) = n.year
                && !(1900..=2200).contains(&y)
            {
                return Err(invalid(at, format!("`nameplate.year` must be 1900 … 2200 (got {y})")));
            }
        }
        Ok(())
    }
}

impl Element {
    pub fn validate(&self) -> Result<()> {
        ident("element", "id", &self.id)?;
        let at = format!("element `{}`", self.id);
        let at = at.as_str();
        positive(at, "thickness_mm", self.thickness_mm)?;
        opt_positive(at, "diameter_mm", self.diameter_mm)?;
        opt_text(at, "material", &self.material, 256)?;
        opt_text(at, "description", &self.description, MAX_TEXT_LEN)?;
        if let Some(p) = &self.plates {
            if !matches!(self.kind, ElementKind::Cylinder { .. } | ElementKind::Cone { .. } | ElementKind::Skirt { .. }) {
                return Err(invalid(at, "`plates` applies to cylinders, cones and skirts"));
            }
            opt_positive(at, "plates.plate_width_mm", p.plate_width_mm)?;
            if let Some(n) = p.long_seams
                && !(1..=MAX_LONG_SEAMS).contains(&n)
            {
                return Err(invalid(at, format!("`plates.long_seams` must be 1 … {MAX_LONG_SEAMS} (got {n})")));
            }
            within(at, "plates.first_seam_deg", p.first_seam_deg, -3600.0, 3600.0)?;
            if let Some(a) = p.stagger_deg {
                within(at, "plates.stagger_deg", a, -3600.0, 3600.0)?;
            }
        }
        match &self.kind {
            ElementKind::Skirt { height_mm, base_ring, top_offset_mm, diameter_base_mm } => {
                positive(at, "height_mm", *height_mm)?;
                opt_positive(at, "diameter_base_mm", *diameter_base_mm)?;
                positive(at, "base_ring.od_mm", base_ring.od_mm)?;
                non_negative(at, "base_ring.id_mm", base_ring.id_mm)?;
                positive(at, "base_ring.thickness_mm", base_ring.thickness_mm)?;
                if base_ring.id_mm >= base_ring.od_mm {
                    return Err(invalid(at, "the base ring's `id_mm` must be smaller than its `od_mm`"));
                }
                opt_non_negative(at, "top_offset_mm", *top_offset_mm)
            }
            ElementKind::Cylinder { length_mm } => positive(at, "length_mm", *length_mm),
            ElementKind::Head { preset, straight_flange_mm, crown_radius_mm, knuckle_radius_mm, ratio, .. } => {
                opt_non_negative(at, "straight_flange_mm", *straight_flange_mm)?;
                if let Some(r) = ratio {
                    if *preset != HeadPresetId::Ellipsoidal {
                        return Err(invalid(at, "`ratio` applies to `ellipsoidal` heads only"));
                    }
                    within(at, "ratio", *r, 1.0, 4.0)?;
                }
                opt_positive(at, "crown_radius_mm", *crown_radius_mm)?;
                opt_positive(at, "knuckle_radius_mm", *knuckle_radius_mm)?;
                let torispherical = !matches!(preset, HeadPresetId::Ellipsoidal21 | HeadPresetId::Hemispherical | HeadPresetId::Ellipsoidal);
                if !torispherical && (crown_radius_mm.is_some() || knuckle_radius_mm.is_some()) {
                    return Err(invalid(at, "crown and knuckle radii apply to torispherical heads only"));
                }
                if *preset == HeadPresetId::CustomTorispherical && (crown_radius_mm.is_none() || knuckle_radius_mm.is_none()) {
                    return Err(invalid(at, "`custom_torispherical` needs `crown_radius_mm` and `knuckle_radius_mm`"));
                }
                Ok(())
            }
            ElementKind::Cone { length_mm, diameter_small_mm, diameter_large_mm, knuckle_large_mm, knuckle_small_mm, eccentric } => {
                positive(at, "length_mm", *length_mm)?;
                // 0 closes the vessel: a conical head (eval checks it is an end of the stack).
                non_negative(at, "diameter_small_mm", *diameter_small_mm)?;
                if let Some(e) = eccentric {
                    within(at, "eccentric.flat_side_deg", e.flat_side_deg, -3600.0, 3600.0)?;
                    if *diameter_small_mm <= 0.0 {
                        return Err(invalid(at, "a conical head (`diameter_small_mm: 0`) cannot be eccentric"));
                    }
                }
                positive(at, "diameter_large_mm", *diameter_large_mm)?;
                if diameter_small_mm > diameter_large_mm {
                    return Err(invalid(at, "`diameter_small_mm` must not exceed `diameter_large_mm`"));
                }
                if self.diameter_mm.is_some() {
                    return Err(invalid(at, "a cone states both ends (`diameter_small_mm`, `diameter_large_mm`), not `diameter_mm`"));
                }
                opt_non_negative(at, "knuckle_large_mm", *knuckle_large_mm)?;
                opt_non_negative(at, "knuckle_small_mm", *knuckle_small_mm)
            }
            ElementKind::FlatCover { .. } => Ok(()),
            ElementKind::BodyFlange { flange_ref, explicit, gasket_gap_mm, gasket, bolting } => {
                non_negative(at, "gasket_gap_mm", *gasket_gap_mm)?;
                if let Some(g) = gasket {
                    gasket_spec(at, g)?;
                    if *gasket_gap_mm <= 0.0 && g.thickness_mm.is_none() {
                        return Err(invalid(at, "a gasket needs a `gasket_gap_mm` (its thickness) > 0"));
                    }
                }
                if let Some(b) = bolting {
                    opt_positive(at, "bolting.stud_dia_mm", b.stud_dia_mm)?;
                }
                match (flange_ref, explicit) {
                    (Some(_), Some(_)) | (None, None) => Err(invalid(at, "a body flange takes `flange_ref` or `explicit`, exactly one")),
                    (Some(r), None) => {
                        text(at, "flange_ref.standard", &r.standard, MAX_ID_LEN)?;
                        ident(at, "flange_ref.nps_or_dn", &r.nps_or_dn)?;
                        match &r.class {
                            Rating::Class(c) => count(at, "flange_ref.class", *c),
                            Rating::Named(s) => ident(at, "flange_ref.class", s),
                        }
                    }
                    (None, Some(f)) => {
                        positive(at, "explicit.od_mm", f.od_mm)?;
                        positive(at, "explicit.bolt_circle_mm", f.bolt_circle_mm)?;
                        count(at, "explicit.bolt_count", f.bolt_count)?;
                        positive(at, "explicit.bolt_hole_mm", f.bolt_hole_mm)?;
                        positive(at, "explicit.thickness_mm", f.thickness_mm)?;
                        positive(at, "explicit.hub_od_mm", f.hub_od_mm)?;
                        non_negative(at, "explicit.hub_len_mm", f.hub_len_mm)?;
                        if !(f.hub_od_mm < f.bolt_circle_mm - f.bolt_hole_mm && f.bolt_circle_mm + f.bolt_hole_mm < f.od_mm) {
                            return Err(invalid(at, "the bolt holes must lie between the hub and the flange's outside"));
                        }
                        Ok(())
                    }
                }
            }
        }
    }
}

fn nozzle_flange(at: &str, f: &NozzleFlange) -> Result<()> {
    if f.standard != FlangeStandard::Custom {
        if f.dims.is_some() {
            return Err(invalid(at, "`flange.dims` are for `flange.standard: custom`"));
        }
        return rating(at, f.class);
    }
    if f.class != 0 {
        rating(at, f.class)?;
    }
    let d = f.dims.as_ref().ok_or_else(|| invalid(at, "a `custom` flange needs its `flange.dims`"))?;
    positive(at, "flange.dims.od_mm", d.od_mm)?;
    positive(at, "flange.dims.bolt_circle_mm", d.bolt_circle_mm)?;
    count(at, "flange.dims.bolt_count", d.bolt_count)?;
    positive(at, "flange.dims.bolt_hole_mm", d.bolt_hole_mm)?;
    positive(at, "flange.dims.thickness_mm", d.thickness_mm)?;
    opt_positive(at, "flange.dims.hub_od_mm", d.hub_od_mm)?;
    opt_positive(at, "flange.dims.hub_len_mm", d.hub_len_mm)?;
    opt_positive(at, "flange.dims.rf_d_mm", d.rf_d_mm)?;
    opt_positive(at, "flange.dims.rf_h_mm", d.rf_h_mm)?;
    opt_positive(at, "flange.dims.bore_mm", d.bore_mm)?;
    opt_positive(at, "flange.dims.bolt_dia_mm", d.bolt_dia_mm)
}

impl Attachment {
    /// How a nozzle leans, a `tilted` frame's own tilt included (degrees along, sideways).
    pub fn lean(&self) -> Lean {
        let mut l = match &self.kind {
            AttachmentKind::Nozzle { lean, .. } => lean.unwrap_or_default(),
            _ => Lean::default(),
        };
        if let Frame::Tilted { tilt_deg } = self.frame {
            l.tilt_deg += tilt_deg;
        }
        l
    }

    /// The material written on a nozzle's part itself (`materials`); a neck forged with its flange
    /// has the flange's. What a part is made of in the end: [`crate::material::of_nozzle`].
    pub fn own_part_material(&self, part: NozzlePart) -> Option<&str> {
        let own = match &self.kind {
            AttachmentKind::Nozzle { materials: m, flange, neck_type, .. } => {
                let forged = matches!(neck_type, NeckType::Lwn | NeckType::HeavyBarrel)
                    || flange.as_ref().is_some_and(|f| matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding));
                match part {
                    NozzlePart::Neck if forged => m.neck.as_ref().or(m.flange.as_ref()),
                    NozzlePart::Flange if forged => m.flange.as_ref().or(m.neck.as_ref()),
                    NozzlePart::Neck => m.neck.as_ref(),
                    NozzlePart::Flange => m.flange.as_ref(),
                    NozzlePart::Pad => m.pad.as_ref(),
                    NozzlePart::Cover => m.cover.as_ref(),
                }
            }
            _ => None,
        };
        own.map(String::as_str)
    }

    pub fn validate(&self) -> Result<()> {
        ident("attachment", "id", &self.id)?;
        let at = format!("attachment `{}`", self.id);
        let at = at.as_str();
        ident(at, "host", &self.host)?;
        within(at, "angle_deg", self.angle_deg, -3600.0, 3600.0)?;
        within(at, "axial.mm", self.axial.mm, -MAX_LENGTH_MM, MAX_LENGTH_MM)?;
        if let Some(k) = &self.size_key {
            ident(at, "size_key", k)?;
        }
        if let Some(r) = &self.standard_ref {
            for (name, s) in [("standard_ref.org", &r.org), ("standard_ref.number", &r.number), ("standard_ref.rev", &r.rev)] {
                text(at, name, s, MAX_ID_LEN)?;
            }
        }
        opt_text(at, "material", &self.material, 256)?;
        opt_text(at, "description", &self.description, MAX_TEXT_LEN)?;
        match self.frame {
            Frame::Radial | Frame::SquareToWall => {}
            Frame::Hillside { offset_mm } => within(at, "frame.offset_mm", offset_mm, -MAX_LENGTH_MM, MAX_LENGTH_MM)?,
            Frame::Tangential { offset_mm } => within(at, "frame.offset_mm", offset_mm.unwrap_or(0.0), -MAX_LENGTH_MM, MAX_LENGTH_MM)?,
            Frame::Tilted { tilt_deg } => within(at, "frame.tilt_deg", tilt_deg, -89.0, 89.0)?,
            Frame::ParallelToAxis { radius_mm } | Frame::HeadRadialAtR { radius_mm } => non_negative(at, "frame.radius_mm", radius_mm)?,
        }
        match &self.kind {
            AttachmentKind::Nozzle {
                nps,
                schedule,
                neck_thk_mm,
                neck_type,
                flange,
                projection,
                inside_projection_mm,
                pad: p,
                service,
                neck_od_mm,
                bore_mm,
                fitting,
                extra_pads,
                internal,
                vortex_breaker,
                gasket,
                bolting,
                manway,
                materials,
                hub,
                blind_cover,
                weld_prep,
                outside_elbow,
                oval,
                lean,
                ..
            } => {
                if let Some(l) = lean {
                    within(at, "lean.tilt_deg", l.tilt_deg, -MAX_LEAN_DEG, MAX_LEAN_DEG)?;
                    within(at, "lean.side_deg", l.side_deg, -MAX_LEAN_DEG, MAX_LEAN_DEG)?;
                }
                ident(at, "nps", nps)?;
                opt_positive(at, "neck_od_mm", *neck_od_mm)?;
                opt_positive(at, "bore_mm", *bore_mm)?;
                if let (Some(od), Some(b)) = (neck_od_mm, bore_mm)
                    && b >= od
                {
                    return Err(invalid(at, "`bore_mm` must be smaller than `neck_od_mm`"));
                }
                if *neck_type == NeckType::HeavyBarrel && neck_od_mm.is_none() {
                    return Err(invalid(at, "a `heavy_barrel` neck needs `neck_od_mm`"));
                }
                for (name, m) in [
                    ("materials.neck", &materials.neck),
                    ("materials.flange", &materials.flange),
                    ("materials.pad", &materials.pad),
                    ("materials.cover", &materials.cover),
                ] {
                    opt_text(at, name, m, 256)?;
                }
                if let Some(e) = outside_elbow {
                    if *neck_type != NeckType::Pipe && *neck_type != NeckType::Rolled && *neck_type != NeckType::Hub {
                        return Err(invalid(at, "an `outside_elbow` continues a pipe neck, not a forged one"));
                    }
                    if fitting.is_some()
                        || manway.is_some()
                        || flange.as_ref().is_some_and(|f| matches!(f.kind, FlangeKind::Lwn | FlangeKind::Studding))
                    {
                        return Err(invalid(at, "an `outside_elbow` needs a pipe neck: no `fitting`, `manway`, long weld neck or studding outlet"));
                    }
                    within(at, "outside_elbow.azimuth_deg", e.azimuth_deg, -3600.0, 3600.0)?;
                    within(at, "outside_elbow.angle_deg", e.angle_deg, 5.0, 180.0)?;
                    if e.angle_deg > 120.0 {
                        return Err(invalid(at, "an `outside_elbow` turns 5 to 120 degrees"));
                    }
                    opt_positive(at, "outside_elbow.radius_mm", e.radius_mm)?;
                    positive(at, "outside_elbow.run_mm", e.run_mm)?;
                }
                if let Some(o) = oval {
                    if *neck_type != NeckType::Rolled || neck_od_mm.is_some() || bore_mm.is_some() || neck_thk_mm.is_none() {
                        return Err(invalid(at, "an `oval` neck is `neck_type: rolled` with `neck_thk_mm`, its size given by `oval` alone"));
                    }
                    if flange.is_some()
                        || fitting.is_some()
                        || internal.is_some()
                        || vortex_breaker.is_some()
                        || weld_prep.is_some()
                        || outside_elbow.is_some()
                    {
                        return Err(invalid(at, "an `oval` neck has no flange, fitting, elbow, weld preparation or internals"));
                    }
                    positive(at, "oval.long_mm", o.long_mm)?;
                    positive(at, "oval.short_mm", o.short_mm)?;
                    if !(o.short_mm < o.long_mm && o.short_mm >= 0.25 * o.long_mm) {
                        return Err(invalid(at, "`oval.short_mm` must be less than `oval.long_mm`, and at least a quarter of it"));
                    }
                    opt_positive(at, "oval.cover_thk_mm", o.cover_thk_mm)?;
                }
                if *neck_type == NeckType::Rolled && oval.is_none() {
                    if neck_thk_mm.is_none() || neck_od_mm.is_some() == bore_mm.is_some() {
                        return Err(invalid(at, "a `rolled` neck needs `neck_thk_mm` and either `neck_od_mm` or `bore_mm`"));
                    }
                    if let (Some(od), Some(t)) = (neck_od_mm, neck_thk_mm)
                        && 2.0 * t >= *od
                    {
                        return Err(invalid(at, "`neck_thk_mm` leaves no bore in a neck of `neck_od_mm`"));
                    }
                }
                match hub {
                    Some(h) => {
                        if *neck_type != NeckType::Hub {
                            return Err(invalid(at, "`hub` is for `neck_type: hub`"));
                        }
                        positive(at, "hub.thk_mm", h.thk_mm)?;
                        positive(at, "hub.height_mm", h.height_mm)?;
                        within(at, "hub.bevel_deg", h.bevel_deg, 5.0, 85.0)?;
                    }
                    None if *neck_type == NeckType::Hub => return Err(invalid(at, "a `hub` neck needs `hub`: its `thk_mm` and `height_mm`")),
                    None => {}
                }
                if let Some(f) = fitting {
                    if flange.is_some() || manway.is_some() || *neck_type != NeckType::Pipe {
                        return Err(invalid(at, "a coupling or outlet replaces the neck and flange: no `flange`, `manway` or `neck_type`"));
                    }
                    match f {
                        Fitting::Coupling { class, .. } => {
                            if !matches!(class, 3000 | 6000) {
                                return Err(invalid(at, format!("a coupling's `class` is 3000 or 6000 (got {class})")));
                            }
                        }
                        Fitting::Outlet { weight } => ident(at, "fitting.weight", weight)?,
                    }
                }
                if extra_pads.len() > MAX_PADS {
                    return Err(invalid(at, format!("at most {MAX_PADS} `extra_pads`")));
                }
                if !extra_pads.is_empty() && p.is_none() {
                    return Err(invalid(at, "`extra_pads` stack on `pad`: give `pad` first"));
                }
                let mut below = p.map_or(f64::INFINITY, |p| p.width_mm);
                for e in extra_pads {
                    pad(at, e)?;
                    if e.width_mm > below {
                        return Err(invalid(at, "each of `extra_pads` must be no wider than the pad under it"));
                    }
                    below = e.width_mm;
                }
                if let Some(i) = internal {
                    positive(at, "internal.length_mm", i.length_mm)?;
                    if let Some(e) = i.elbow {
                        non_negative(at, "internal.elbow.leg_mm", e.leg_mm)?;
                    }
                    if let Some(h) = i.perforations {
                        count(at, "internal.perforations.count", h.count)?;
                        positive(at, "internal.perforations.dia_mm", h.dia_mm)?;
                    }
                }
                if let Some(v) = vortex_breaker {
                    opt_positive(at, "vortex_breaker.width_mm", v.width_mm)?;
                    opt_positive(at, "vortex_breaker.height_mm", v.height_mm)?;
                    opt_positive(at, "vortex_breaker.thk_mm", v.thk_mm)?;
                }
                if (gasket.is_some() || bolting.is_some()) && flange.is_none() {
                    return Err(invalid(at, "a gasket or bolting needs a `flange`"));
                }
                if *blind_cover && flange.is_none() {
                    return Err(invalid(at, "a `blind_cover` needs a `flange`"));
                }
                if let Some(w) = weld_prep {
                    if flange.is_some() || fitting.is_some() {
                        return Err(invalid(at, "a `weld_prep` is on a nozzle that ends without a `flange` or `fitting`"));
                    }
                    within(at, "weld_prep.angle_deg", w.angle_deg, 1.0, 75.0)?;
                    non_negative(at, "weld_prep.land_mm", w.land_mm)?;
                }
                if let Some(HolePosition::Turned { deg }) = flange.as_ref().map(|f| f.holes) {
                    within(at, "flange.holes.deg", deg, -360.0, 360.0)?;
                }
                if let Some(g) = gasket {
                    gasket_spec(at, g)?;
                }
                if let Some(b) = bolting {
                    opt_positive(at, "bolting.stud_dia_mm", b.stud_dia_mm)?;
                }
                if let Some(m) = manway
                    && m.davit
                    && m.hinge
                {
                    return Err(invalid(at, "a manway cover hangs on a davit or a hinge, not both"));
                }
                if let Some(s) = schedule {
                    ident(at, "schedule", s)?;
                }
                opt_positive(at, "neck_thk_mm", *neck_thk_mm)?;
                if let Some(f) = flange {
                    nozzle_flange(at, f)?;
                    if f.kind == FlangeKind::Lwn && matches!(neck_type, NeckType::Rolled | NeckType::Hub) {
                        return Err(invalid(at, "a long weld neck has its own neck: leave `neck_type` out"));
                    }
                    if f.kind == FlangeKind::Studding && *neck_type != NeckType::Pipe {
                        return Err(invalid(at, "a studding outlet has no neck: leave `neck_type` out"));
                    }
                }
                within(at, "projection.mm", projection.mm, -MAX_LENGTH_MM, MAX_LENGTH_MM)?;
                non_negative(at, "inside_projection_mm", *inside_projection_mm)?;
                if let Some(p) = p {
                    pad(at, p)?;
                }
                opt_text(at, "service", service, 256)
            }
            AttachmentKind::Saddle {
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
            } => {
                positive(at, "width_mm", *width_mm)?;
                opt_positive(at, "slot_mm", *slot_mm)?;
                if *sliding && anchor_bolts.is_none() {
                    return Err(invalid(at, "a sliding saddle's slots are its anchor bolt holes: give `anchor_bolts`"));
                }
                positive(at, "height_mm", *height_mm)?;
                within(at, "contact_angle_deg", *contact_angle_deg, 1.0, 180.0)?;
                positive(at, "web_thk_mm", *web_thk_mm)?;
                if *rib_count > MAX_COUNT {
                    return Err(invalid(at, format!("`rib_count` must be 0 … {MAX_COUNT}")));
                }
                positive(at, "rib_thk_mm", *rib_thk_mm)?;
                plate(at, "base_plate", base_plate)?;
                if let Some(w) = wear_plate {
                    positive(at, "wear_plate.thk_mm", w.thk_mm)?;
                    positive(at, "wear_plate.width_mm", w.width_mm)?;
                    within(at, "wear_plate.angle_deg", w.angle_deg, 1.0, 360.0)?;
                }
                if let Some(b) = anchor_bolts {
                    count(at, "anchor_bolts.count", b.count)?;
                    positive(at, "anchor_bolts.dia_mm", b.dia_mm)?;
                }
                Ok(())
            }
            AttachmentKind::Leg { count: n, section, length_mm, base_plate, start_angle_deg, pad: lp, bracing, .. } => {
                count(at, "count", *n)?;
                match section {
                    LegSection::Pipe { nps, schedule } => {
                        ident(at, "section.pipe.nps", nps)?;
                        ident(at, "section.pipe.schedule", schedule)?;
                    }
                    LegSection::Angle { size } | LegSection::Channel { size } => text(at, "section.size", size, MAX_ID_LEN)?,
                    LegSection::Beam { height_mm, width_mm, web_mm, flange_mm, root_radius_mm } => {
                        for (name, x) in [
                            ("section.beam.height_mm", *height_mm),
                            ("section.beam.width_mm", *width_mm),
                            ("section.beam.web_mm", *web_mm),
                            ("section.beam.flange_mm", *flange_mm),
                        ] {
                            positive(at, name, x)?;
                        }
                        opt_non_negative(at, "section.beam.root_radius_mm", *root_radius_mm)?;
                    }
                }
                if let Some(p) = lp {
                    positive(at, "pad.width_mm", p.width_mm)?;
                    positive(at, "pad.length_mm", p.length_mm)?;
                    positive(at, "pad.thk_mm", p.thk_mm)?;
                }
                if let Some(b) = bracing {
                    positive(at, "bracing.rod_dia_mm", b.rod_dia_mm)?;
                    opt_non_negative(at, "bracing.top_mm", b.top_mm)?;
                    opt_non_negative(at, "bracing.bottom_mm", b.bottom_mm)?;
                }
                positive(at, "length_mm", *length_mm)?;
                if let Some(b) = base_plate {
                    plate(at, "base_plate", b)?;
                }
                within(at, "start_angle_deg", *start_angle_deg, -3600.0, 3600.0)
            }
            AttachmentKind::Bracket { count: n, gusset, top_plate, bottom_plate, bolt_holes, pad: bp } => {
                count(at, "count", *n)?;
                if let Some(p) = bp {
                    positive(at, "pad.thk_mm", p.thk_mm)?;
                    opt_non_negative(at, "pad.margin_mm", p.margin_mm)?;
                }
                positive(at, "gusset.height_mm", gusset.height_mm)?;
                positive(at, "gusset.width_mm", gusset.width_mm)?;
                positive(at, "gusset.thk_mm", gusset.thk_mm)?;
                plate(at, "top_plate", top_plate)?;
                if let Some(b) = bottom_plate {
                    plate(at, "bottom_plate", b)?;
                }
                if let Some(h) = bolt_holes {
                    count(at, "bolt_holes.count", h.count)?;
                    positive(at, "bolt_holes.dia_mm", h.dia_mm)?;
                }
                Ok(())
            }
            AttachmentKind::AnchorChair { count: n, height_mm, width_mm, gusset_thk_mm, top_plate_thk_mm, bolt_dia_mm, .. } => {
                count(at, "count", *n)?;
                for (name, x) in [
                    ("height_mm", *height_mm),
                    ("width_mm", *width_mm),
                    ("gusset_thk_mm", *gusset_thk_mm),
                    ("top_plate_thk_mm", *top_plate_thk_mm),
                    ("bolt_dia_mm", *bolt_dia_mm),
                ] {
                    positive(at, name, x)?;
                }
                Ok(())
            }
            AttachmentKind::StiffeningRing { section, .. } => match section {
                RingSection::Bar { height_mm, thk_mm } => {
                    positive(at, "section.bar.height_mm", *height_mm)?;
                    positive(at, "section.bar.thk_mm", *thk_mm)
                }
                RingSection::Angle { size } => ident(at, "section.angle.size", size),
                RingSection::Tee { web_height_mm, web_thk_mm, flange_width_mm, flange_thk_mm } => {
                    positive(at, "section.tee.web_height_mm", *web_height_mm)?;
                    positive(at, "section.tee.web_thk_mm", *web_thk_mm)?;
                    positive(at, "section.tee.flange_width_mm", *flange_width_mm)?;
                    positive(at, "section.tee.flange_thk_mm", *flange_thk_mm)?;
                    if web_thk_mm > flange_width_mm {
                        return Err(invalid(at, "a tee's flange must be at least as wide as its web is thick"));
                    }
                    Ok(())
                }
            },
            AttachmentKind::LimpetCoil { pipe_nps, schedule, pitch_mm, turns, end_axial_mm, start_angle_deg, .. } => {
                ident(at, "pipe_nps", pipe_nps)?;
                ident(at, "schedule", schedule)?;
                positive(at, "pitch_mm", *pitch_mm)?;
                match (turns, end_axial_mm) {
                    (Some(t), None) => within(at, "turns", *t, 0.01, 10_000.0)?,
                    (None, Some(z)) => within(at, "end_axial_mm", *z, -MAX_LENGTH_MM, MAX_LENGTH_MM)?,
                    _ => return Err(invalid(at, "a limpet coil takes `turns` or `end_axial_mm`, exactly one")),
                }
                within(at, "start_angle_deg", *start_angle_deg, -3600.0, 3600.0)
            }
            AttachmentKind::LiftingLug { plate: lp, hole_dia_mm, pad: p, trunnion_pipe, style } => {
                if let Some(t) = trunnion_pipe {
                    if *style != LugStyle::Trunnion {
                        return Err(invalid(at, "`trunnion_pipe` is for `style: trunnion`"));
                    }
                    ident(at, "trunnion_pipe.nps", &t.nps)?;
                    ident(at, "trunnion_pipe.schedule", &t.schedule)?;
                }
                positive(at, "plate.len_mm", lp.len_mm)?;
                positive(at, "plate.height_mm", lp.height_mm)?;
                positive(at, "plate.thk_mm", lp.thk_mm)?;
                positive(at, "hole_dia_mm", *hole_dia_mm)?;
                if let Some(p) = p {
                    if p.halves || p.tell_tale_mm.is_some() {
                        return Err(invalid(at, "`halves` and `tell_tale_mm` are for a nozzle's pad"));
                    }
                    pad(at, p)?;
                }
                Ok(())
            }
            AttachmentKind::InsulationRing { width_mm, thk_mm, segments } => {
                positive(at, "width_mm", *width_mm)?;
                positive(at, "thk_mm", *thk_mm)?;
                count(at, "segments", *segments)
            }
            AttachmentKind::Clip { plate: p, count: n, .. } => {
                plate(at, "plate", p)?;
                count(at, "count", *n)
            }
            AttachmentKind::Jacket { gap_mm, thickness_mm, length_mm, closure_thk_mm } => {
                positive(at, "gap_mm", *gap_mm)?;
                positive(at, "thickness_mm", *thickness_mm)?;
                positive(at, "length_mm", *length_mm)?;
                opt_positive(at, "closure_thk_mm", *closure_thk_mm)
            }
            AttachmentKind::SkirtOpening { diameter_mm, sleeve_thk_mm, projection_mm, inside_mm, count: n, .. } => {
                positive(at, "diameter_mm", *diameter_mm)?;
                opt_positive(at, "sleeve_thk_mm", *sleeve_thk_mm)?;
                opt_non_negative(at, "projection_mm", *projection_mm)?;
                non_negative(at, "inside_mm", *inside_mm)?;
                count(at, "count", *n)
            }
            AttachmentKind::Fireproofing { thickness_mm, height_mm, outside, inside } => {
                positive(at, "thickness_mm", *thickness_mm)?;
                positive(at, "height_mm", *height_mm)?;
                if !outside && !inside {
                    return Err(invalid(at, "fire-proofing goes `outside`, `inside` or both"));
                }
                Ok(())
            }
            AttachmentKind::TrayRing { width_mm, thk_mm, count: n, spacing_mm, downcomer } => {
                positive(at, "width_mm", *width_mm)?;
                positive(at, "thk_mm", *thk_mm)?;
                count(at, "count", *n)?;
                non_negative(at, "spacing_mm", *spacing_mm)?;
                if *n > 1 && *spacing_mm <= *thk_mm {
                    return Err(invalid(at, "several tray rings need a `spacing_mm` larger than a ring is thick"));
                }
                if let Some(d) = downcomer {
                    non_negative(at, "downcomer.chord_mm", d.chord_mm)?;
                    positive(at, "downcomer.height_mm", d.height_mm)?;
                    positive(at, "downcomer.width_mm", d.width_mm)?;
                    positive(at, "downcomer.thk_mm", d.thk_mm)?;
                }
                Ok(())
            }
            AttachmentKind::Demister { thickness_mm, clearance_mm, support_ring, grid_thk_mm } => {
                positive(at, "thickness_mm", *thickness_mm)?;
                opt_non_negative(at, "clearance_mm", *clearance_mm)?;
                if let Some(r) = support_ring {
                    positive(at, "support_ring.width_mm", r.width_mm)?;
                    positive(at, "support_ring.thk_mm", r.thk_mm)?;
                }
                non_negative(at, "grid_thk_mm", *grid_thk_mm)
            }
            AttachmentKind::Baffle { cut_mm, thk_mm, clearance_mm } => {
                positive(at, "cut_mm", *cut_mm)?;
                positive(at, "thk_mm", *thk_mm)?;
                opt_non_negative(at, "clearance_mm", *clearance_mm)
            }
            AttachmentKind::Weir { height_mm, thk_mm } => {
                positive(at, "height_mm", *height_mm)?;
                positive(at, "thk_mm", *thk_mm)
            }
            AttachmentKind::ImpingementPlate { width_mm, length_mm, thk_mm, gap_mm, bar_thk_mm } => {
                positive(at, "width_mm", *width_mm)?;
                positive(at, "length_mm", *length_mm)?;
                positive(at, "thk_mm", *thk_mm)?;
                positive(at, "gap_mm", *gap_mm)?;
                opt_positive(at, "bar_thk_mm", *bar_thk_mm)
            }
            AttachmentKind::Distributor { nps, schedule, length_mm, perforations, .. } => {
                ident(at, "nps", nps)?;
                ident(at, "schedule", schedule)?;
                opt_positive(at, "length_mm", *length_mm)?;
                if let Some(h) = perforations {
                    count(at, "perforations.count", h.count)?;
                    positive(at, "perforations.dia_mm", h.dia_mm)?;
                }
                Ok(())
            }
            AttachmentKind::Nameplate { plate: p, standoff_mm, bracket_thk_mm } => {
                plate(at, "plate", p)?;
                positive(at, "standoff_mm", *standoff_mm)?;
                opt_positive(at, "bracket_thk_mm", *bracket_thk_mm)
            }
            AttachmentKind::EarthingBoss { dia_mm, length_mm, count: n } => {
                positive(at, "dia_mm", *dia_mm)?;
                positive(at, "length_mm", *length_mm)?;
                count(at, "count", *n)
            }
            AttachmentKind::DavitSocket { nps, schedule, length_mm, standoff_mm, clip_thk_mm } => {
                ident(at, "nps", nps)?;
                ident(at, "schedule", schedule)?;
                positive(at, "length_mm", *length_mm)?;
                non_negative(at, "standoff_mm", *standoff_mm)?;
                opt_positive(at, "clip_thk_mm", *clip_thk_mm)
            }
            AttachmentKind::Platform { width_mm, sweep_deg, gap_mm, deck_thk_mm, .. } => {
                positive(at, "width_mm", *width_mm)?;
                within(at, "sweep_deg", *sweep_deg, 1.0, 360.0)?;
                non_negative(at, "gap_mm", *gap_mm)?;
                opt_positive(at, "deck_thk_mm", *deck_thk_mm)
            }
            AttachmentKind::Ladder { height_mm, width_mm, standoff_mm, rung_dia_mm, rung_spacing_mm, rail } => {
                positive(at, "height_mm", *height_mm)?;
                positive(at, "width_mm", *width_mm)?;
                non_negative(at, "standoff_mm", *standoff_mm)?;
                opt_positive(at, "rung_dia_mm", *rung_dia_mm)?;
                opt_positive(at, "rung_spacing_mm", *rung_spacing_mm)?;
                if let Some(r) = rail {
                    positive(at, "rail.width_mm", r.width_mm)?;
                    positive(at, "rail.thk_mm", r.thk_mm)?;
                }
                Ok(())
            }
        }
    }
}
