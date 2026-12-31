// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The `hx.*` commands (Plan-2 E1): start an exchanger from its designation, change its block,
//! read what it resolved to. They store a vessel document (the vessel engine's `vessel.new` and
//! `vessel.set` run inside them, one undo step); `vessel.regenerate` builds it, the exchanger's
//! own parts coming in through the parts hook ([`crate::parts`]).

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use solidcraft_engine::params::bad;
use solidcraft_engine::schema::{TypedContract, output_schema_for};
use solidcraft_engine::{CommandSpec, EngineError, Session};
use triya_vessel::model::VesselDoc;

use crate::compose::{self, Layout, ids};
use crate::designation::{self, Front, Rear, Shell};
use crate::model::{Hx, HxSpec};
use crate::rules::DERIVED_NOTE;

/// The ribbon tab (the vessel's).
pub const TAB: &str = triya_vessel::commands::TAB;

pub(crate) fn sub(s: &mut Session, id: &str, p: Value) -> solidcraft_engine::Result<Value> {
    let spec = solidcraft_engine::find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.to_string()))?;
    (spec.enabled)(s).map_err(|why| EngineError::Disabled(spec.id.to_string(), why))?;
    let r = (spec.run)(s, &p)?;
    s.refresh();
    Ok(r)
}

pub fn parse<P: DeserializeOwned>(cmd: &str, p: &Value) -> solidcraft_engine::Result<P> {
    let p = if p.is_null() { json!({}) } else { p.clone() };
    serde_json::from_value(p).map_err(|e| bad(cmd, e.to_string()))
}

fn reply<T: Serialize>(r: &T) -> solidcraft_engine::Result<Value> {
    serde_json::to_value(r).map_err(|e| EngineError::Other(e.to_string()))
}

fn has_exchanger(s: &Session) -> std::result::Result<(), String> {
    match triya_vessel::commands::stored_doc(s) {
        Ok(doc) if doc.exchanger.as_ref().is_some_and(|x| x.designation.is_some()) => Ok(()),
        _ => Err("the design has no exchanger (hx.new first)".into()),
    }
}

/// Start an exchanger.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct NewParams {
    /// Front head, shell and rear head letters, optionally with the size: `AES`, `BEU 450-4877`,
    /// `AKT 600/1000-6000`.
    pub designation: String,
    /// `<shell ID>-<tube length>` (mm), or `<port ID>/<kettle ID>-<tube length>` for a kettle.
    #[serde(default)]
    pub size: Option<String>,
    /// Instead of `size`.
    #[serde(default)]
    pub shell_id_mm: Option<f64>,
    #[serde(default)]
    pub tube_length_mm: Option<f64>,
    /// Any other field of the exchanger block (`tubes`, `tubesheet_thk_mm`, `expansion_joint`,
    /// `double_tubesheet`, `stacked`, …).
    #[serde(default)]
    pub fields: Option<Map<String, Value>>,
    /// The equipment tag (default `E-101`).
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// Replace a vessel or exchanger already in the design.
    #[serde(default)]
    pub replace: Option<bool>,
    /// Add the default nozzles and saddles (default true).
    #[serde(default)]
    pub defaults: Option<bool>,
}

/// What an exchanger resolved to.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Summary {
    pub designation: String,
    pub front: String,
    pub shell: String,
    pub rear: String,
    pub shell_id_mm: f64,
    pub kettle_id_mm: Option<f64>,
    pub tube_length_mm: f64,
    pub shell_thk_mm: f64,
    pub otl_mm: f64,
    pub tubesheet_thk_mm: f64,
    pub floating_tubesheet_thk_mm: Option<f64>,
    pub cover_thk_mm: f64,
    pub pass_partition_thk_mm: f64,
    pub channel_length_mm: f64,
    pub tube_passes: u32,
    pub tube_od_mm: f64,
    pub tube_pitch_mm: f64,
    pub girth_flange: Value,
    pub shell_cover_id_mm: f64,
    /// The fields taken from the derived rules.
    pub derived: Vec<String>,
    /// "derived defaults, not a code check".
    pub note: String,
    /// Along the axis from the front: the stationary tubesheet's outer face, the shell, the
    /// bundle's end (floating tubesheet's front face, bends' tangent, rear tubesheet) and the
    /// floating head's or bends' far end.
    pub layout: LayoutReply,
    /// Pulling the bundle: whether it comes out, its length and the free space it needs in
    /// front of the exchanger.
    pub pull: PullReply,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LayoutReply {
    pub tubesheet_face_mm: f64,
    pub shell_from_mm: f64,
    pub shell_to_mm: f64,
    pub bundle_end_mm: f64,
    pub head_end_mm: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PullReply {
    pub removable: bool,
    pub bundle_length_mm: f64,
    /// The bundle's length plus 10 %: the clear space to plan in front of the channel.
    pub pull_space_mm: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NewReply {
    pub doc: Value,
    pub exchanger: Summary,
}

fn front_word(f: Front) -> &'static str {
    match f {
        Front::A => "channel and removable cover",
        Front::B => "bonnet",
        Front::C => "channel welded to the tubesheet, removable cover",
        Front::N => "channel welded to the tubesheet and shell, removable cover",
        Front::D => "high-pressure closure (simplified)",
    }
}

fn shell_word(s: Shell) -> &'static str {
    match s {
        Shell::E => "one-pass shell",
        Shell::F => "two-pass shell, longitudinal baffle",
        Shell::G => "split flow",
        Shell::H => "double split flow",
        Shell::J => "divided flow",
        Shell::K => "kettle",
        Shell::X => "cross flow",
    }
}

fn rear_word(r: Rear) -> &'static str {
    match r {
        Rear::L => "fixed tubesheet, channel and cover",
        Rear::M => "fixed tubesheet, bonnet",
        Rear::N => "fixed tubesheet, welded channel and cover",
        Rear::P => "outside packed floating head",
        Rear::S => "floating head with split backing ring",
        Rear::T => "pull-through floating head",
        Rear::U => "U-tube bundle",
        Rear::W => "externally sealed floating tubesheet",
    }
}

/// What `hx` resolves to, laid out.
pub fn summary(hx: &Hx) -> solidcraft_engine::Result<Summary> {
    let (_, layout) = compose::elements(hx).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(summarise(hx, &layout))
}

fn summarise(hx: &Hx, l: &Layout) -> Summary {
    let removable = hx.d.rear.removable() && matches!(hx.d.front, Front::A | Front::B | Front::C);
    let bundle_length = l.head_end - l.z0;
    Summary {
        designation: hx.d.to_string(),
        front: format!("{:?}: {}", hx.d.front, front_word(hx.d.front)),
        shell: format!("{:?}: {}", hx.d.shell, shell_word(hx.d.shell)),
        rear: format!("{:?}: {}", hx.d.rear, rear_word(hx.d.rear)),
        shell_id_mm: hx.id,
        kettle_id_mm: hx.kettle_id,
        tube_length_mm: hx.l,
        shell_thk_mm: hx.t,
        otl_mm: hx.otl,
        tubesheet_thk_mm: hx.ts,
        floating_tubesheet_thk_mm: hx.fh.map(|f| f.t_ts),
        cover_thk_mm: hx.cover,
        pass_partition_thk_mm: hx.pp,
        channel_length_mm: hx.channel_len,
        tube_passes: hx.tubes.passes,
        tube_od_mm: hx.tubes.od_mm,
        tube_pitch_mm: hx.pitch,
        girth_flange: serde_json::to_value(&hx.girth).unwrap_or(Value::Null),
        shell_cover_id_mm: hx.cover_id,
        derived: hx.derived.iter().map(|s| (*s).to_string()).collect(),
        note: DERIVED_NOTE.into(),
        layout: LayoutReply {
            tubesheet_face_mm: l.z0,
            shell_from_mm: l.shell_from,
            shell_to_mm: l.shell_to,
            bundle_end_mm: l.bundle_end,
            head_end_mm: l.head_end,
        },
        pull: PullReply { removable, bundle_length_mm: bundle_length, pull_space_mm: (bundle_length * 1.1).ceil() },
    }
}

pub(crate) fn hx_err(cmd: &str, e: impl std::fmt::Display) -> EngineError {
    bad(cmd, e.to_string())
}

fn new(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.new";
    let prm: NewParams = parse(CMD, p)?;
    let (d, size) = designation::parse(&prm.designation).map_err(|e| hx_err(CMD, e))?;
    let mut block = prm.fields.unwrap_or_default();
    for k in ["designation", "size", "shell_id_mm", "tube_length_mm"] {
        block.remove(k);
    }
    let size = match (&prm.size, size) {
        (Some(text), _) => Some(designation::parse_size(text).map_err(|e| hx_err(CMD, e))?),
        (None, s) => s,
    };
    let size_text = prm.size.clone().or_else(|| prm.designation.trim().get(3..).map(|r| r.trim().to_string()).filter(|r| !r.is_empty()));
    if let Some(sz) = size {
        block.insert("shell_id_mm".into(), json!(sz.shell_id));
        block.insert("tube_length_mm".into(), json!(sz.tube_length));
        if let Some(k) = sz.kettle_id {
            block.insert("kettle_id_mm".into(), json!(k));
        }
    }
    if let Some(v) = prm.shell_id_mm {
        block.insert("shell_id_mm".into(), json!(v));
    }
    if let Some(v) = prm.tube_length_mm {
        block.insert("tube_length_mm".into(), json!(v));
    }
    if !block.contains_key("shell_id_mm") || !block.contains_key("tube_length_mm") {
        return Err(bad(CMD, "give the size: `AES 600-6000`, size: \"600-6000\", or shell_id_mm and tube_length_mm"));
    }
    if let Some(t) = size_text {
        block.insert("size".into(), json!(t));
    }
    block.insert("designation".into(), json!(d.to_string()));
    let block = Value::Object(block);
    let x: triya_vessel::model::Exchanger = serde_json::from_value(block.clone()).map_err(|e| hx_err(CMD, e))?;
    let (d, spec) = HxSpec::from_exchanger(&x).map_err(|e| hx_err(CMD, e))?;
    let hx = spec.resolve(d).map_err(|e| hx_err(CMD, e))?;
    let tag = prm.id.unwrap_or_else(|| "E-101".into());
    let mut doc = compose::document(&hx, block, &tag, prm.title.as_deref()).map_err(|e| hx_err(CMD, e))?;
    if prm.defaults == Some(false) {
        doc["attachments"] = json!([]);
    }
    let r = sub(s, "vessel.new", json!({"doc": doc, "replace": prm.replace.unwrap_or(false)}))?;
    reply(&NewReply { doc: r.get("doc").cloned().unwrap_or(Value::Null), exchanger: summary(&hx)? })
}

/// Change the exchanger.
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct SetParams {
    /// New letters (and size).
    #[serde(default)]
    pub designation: Option<String>,
    /// Fields laid over the block (`null` removes one, back to its derived default).
    #[serde(default)]
    pub fields: Option<Map<String, Value>>,
    /// Add the default nozzles and saddles that are missing (default false).
    #[serde(default)]
    pub defaults: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SetReply {
    pub doc: Value,
    pub exchanger: Summary,
    /// Attachments dropped because their element is gone.
    pub dropped: Vec<String>,
}

/// Compose `doc`'s stack again from its block: elements by role are replaced, attachments kept
/// where their host still is.
pub fn recompose(doc: &VesselDoc, defaults: bool) -> crate::Result<(Value, Hx, Vec<String>)> {
    let (d, spec) = HxSpec::of(doc).ok_or_else(|| crate::HxError::Invalid("no exchanger block".into()))??;
    let hx = spec.resolve(d)?;
    let mut v = doc.to_value().map_err(|e| crate::HxError::Invalid(e.to_string()))?;
    let (els, _) = compose::elements(&hx)?;
    let ids: Vec<String> = els.iter().filter_map(|e| e["id"].as_str().map(str::to_string)).collect();
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    for a in v["attachments"].as_array().cloned().unwrap_or_default() {
        let host = a["host"].as_str().unwrap_or_default();
        if ids.iter().any(|i| i == host) {
            kept.push(a);
        } else if let Some(id) = a["id"].as_str() {
            dropped.push(id.to_string());
        }
    }
    if defaults {
        for a in compose::attachments(&hx, &els) {
            if !kept.iter().any(|k| k["id"] == a["id"]) {
                kept.push(a);
            }
        }
    }
    v["elements"] = Value::Array(els);
    v["attachments"] = Value::Array(kept);
    v["global"]["orientation"] = json!("horizontal");
    v["global"]["datum"] = json!("left_tl");
    Ok((v, hx, dropped))
}

/// The exchanger's own fields that give element `id` the size `value` in `field` (`diameter_mm`,
/// `length_mm` or `thickness_mm`), for `hx.set`: the shell, its flanges, the tubesheets, the
/// channel and the bundle all follow from them, so a size changed on the one element alone would
/// leave a shell that no longer fits its flanges. `None` where the element's size is its own.
pub fn size_fields(doc: &VesselDoc, id: &str, field: &str, value: f64) -> Option<serde_json::Map<String, Value>> {
    let (d, spec) = HxSpec::of(doc)?.ok()?;
    let hx = spec.resolve(d).ok()?;
    let e = doc.element(id)?;
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let mut out = serde_json::Map::new();
    let mut put = |k: &str, v: f64| {
        out.insert(k.to_string(), json!(v));
    };
    use triya_vessel::model::ElementKind;
    match (field, id) {
        ("diameter_mm", ids::KETTLE_SHELL | ids::KETTLE_HEAD) => put("kettle_id_mm", value),
        // The larger cover over an S head follows the shell.
        ("diameter_mm", ids::COVER_FLANGE | ids::SHELL_COVER | ids::SHELL_COVER_HEAD) if !same(hx.cover_id, hx.id) => {
            put("shell_id_mm", hx.id + value - hx.cover_id);
        }
        ("diameter_mm", _) if e.diameter_mm.is_some_and(|d| same(d, hx.id)) => put("shell_id_mm", value),
        ("length_mm", ids::SHELL | ids::SHELL_A | ids::SHELL_B | ids::KETTLE_SHELL) => {
            // (a kettle's port length is not the tubes')
            let ElementKind::Cylinder { length_mm, .. } = &e.kind else { return None };
            if id == ids::SHELL && hx.kettle_id.is_some() {
                return None;
            }
            put("tube_length_mm", spec.tube_length_mm + value - length_mm);
        }
        ("length_mm", ids::CHANNEL | ids::REAR_CHANNEL) => put("channel_length_mm", value),
        ("thickness_mm", ids::TUBESHEET | ids::REAR_TUBESHEET) => put("tubesheet_thk_mm", value),
        ("thickness_mm", ids::FRONT_COVER | ids::REAR_COVER) => {
            let of_cover = if e.thickness_mm > 0.0 && hx.cover > 0.0 { e.thickness_mm / hx.cover } else { 1.0 };
            put("cover_thk_mm", value / of_cover);
        }
        _ => return None,
    }
    if spec.size.is_some() && (out.contains_key("shell_id_mm") || out.contains_key("tube_length_mm") || out.contains_key("kettle_id_mm")) {
        // The size as entered says the same (it is what the title block and the lists show).
        let now = |k: &str, old: f64| out.get(k).and_then(Value::as_f64).unwrap_or(old);
        let n = |x: f64| format!("{}", (x * 10.0).round() / 10.0);
        let bore = match hx.kettle_id {
            Some(k) => format!("{}/{}", n(now("shell_id_mm", hx.id)), n(now("kettle_id_mm", k))),
            None => n(now("shell_id_mm", hx.id)),
        };
        let size = format!("{bore}-{}", n(now("tube_length_mm", spec.tube_length_mm)));
        out.insert("size".into(), json!(size));
    }
    Some(out)
}

/// What the user set on single elements of the old stack (a heavier wall, a material, a mark, a
/// head's shape, …), laid over the new one: composing again replaces the elements. A field the new
/// composition itself changed is the composition's, but a wall that only follows from the new
/// diameter by the rules gives way to the user's.
fn carry_over(old: &VesselDoc, new: &mut Value) {
    const OWN: [&str; 6] = ["thickness_mm", "material", "mark", "description", "preset", "straight_flange_mm"];
    let composed = HxSpec::of(old).and_then(|x| x.ok()).and_then(|(d, spec)| compose::elements(&spec.resolve(d).ok()?).ok());
    let Some((composed, _)) = composed else { return };
    // Read and written, so that both have the model's defaults filled in.
    let full = |v: &Value| serde_json::from_value::<triya_vessel::model::Element>(v.clone()).ok().and_then(|e| serde_json::to_value(e).ok());
    let walls = |x: Option<&Value>| ["shell_thk_mm", "tubesheet_thk_mm", "cover_thk_mm"].map(|k| x.and_then(|x| x.get(k)).cloned());
    let was_block = old.exchanger.as_ref().and_then(|x| serde_json::to_value(x).ok());
    let same_walls = walls(was_block.as_ref()) == walls(new.get("exchanger"));
    let Some(els) = new["elements"].as_array_mut() else { return };
    for e in els {
        let Some(id) = e["id"].as_str() else { continue };
        let was = old.element(id).and_then(|x| serde_json::to_value(x).ok());
        let from = composed.iter().find(|c| c["id"] == id).and_then(full);
        let (Some(was), Some(from), Some(now)) = (was, from, full(e)) else { continue };
        if was["kind"] != now["kind"] {
            continue;
        }
        for k in OWN {
            if was.get(k) != from.get(k)
                && (from.get(k) == now.get(k) || (k == "thickness_mm" && same_walls))
                && let Some(v) = was.get(k)
            {
                e[k] = v.clone();
            }
        }
    }
}

fn set(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.set";
    let prm: SetParams = parse(CMD, p)?;
    let before = triya_vessel::commands::stored_doc(s)?;
    let mut doc = before.clone();
    let x = doc.exchanger.get_or_insert_with(Default::default);
    if let Some(text) = &prm.designation {
        let (d, size) = designation::parse(text).map_err(|e| hx_err(CMD, e))?;
        x.designation = Some(d.to_string());
        if let Some(sz) = size {
            x.fields.insert("shell_id_mm".into(), json!(sz.shell_id));
            x.fields.insert("tube_length_mm".into(), json!(sz.tube_length));
            match sz.kettle_id {
                Some(k) => x.fields.insert("kettle_id_mm".into(), json!(k)),
                None => x.fields.remove("kettle_id_mm"),
            };
            x.fields.insert("size".into(), json!(text.trim().get(3..).unwrap_or_default().trim()));
        }
    }
    for (k, v) in prm.fields.unwrap_or_default() {
        if k == "designation" {
            return Err(bad(CMD, "change the letters with `designation`"));
        }
        if v.is_null() {
            x.fields.remove(&k);
        } else {
            x.fields.insert(k, v);
        }
    }
    let (mut v, hx, dropped) = recompose(&doc, prm.defaults.unwrap_or(false)).map_err(|e| hx_err(CMD, e))?;
    carry_over(&before, &mut v);
    let r = sub(s, "vessel.set", json!({"doc": v}))?;
    reply(&SetReply { doc: r.get("doc").cloned().unwrap_or(Value::Null), exchanger: summary(&hx)?, dropped })
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct InspectParams {}

fn inspect(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.inspect";
    let _: InspectParams = parse(CMD, p)?;
    let doc = triya_vessel::commands::stored_doc(s)?;
    let (d, spec) = HxSpec::of(&doc).ok_or_else(|| bad(CMD, "the design has no exchanger"))?.map_err(|e| hx_err(CMD, e))?;
    let hx = spec.resolve(d).map_err(|e| hx_err(CMD, e))?;
    reply(&summary(&hx)?)
}

/// The designations this modeller builds, with what each letter means.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct TypesParams {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TypesReply {
    pub front: Vec<(String, String)>,
    pub shell: Vec<(String, String)>,
    pub rear: Vec<(String, String)>,
    pub note: String,
}

fn types(_s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let _: TypesParams = parse("hx.types", p)?;
    let f = [Front::A, Front::B, Front::C, Front::N, Front::D].map(|x| (format!("{x:?}"), front_word(x).to_string()));
    let sh = [Shell::E, Shell::F, Shell::G, Shell::H, Shell::J, Shell::K, Shell::X].map(|x| (format!("{x:?}"), shell_word(x).to_string()));
    let r = [Rear::L, Rear::M, Rear::N, Rear::P, Rear::S, Rear::T, Rear::U, Rear::W].map(|x| (format!("{x:?}"), rear_word(x).to_string()));
    reply(&TypesReply {
        front: f.to_vec(),
        shell: sh.to_vec(),
        rear: r.to_vec(),
        note: "Sizes are <shell ID>-<tube length> in mm (a kettle: <port ID>/<kettle ID>-<tube length>). Modelling only: \
               dimensions not given are derived defaults, not a code check"
            .into(),
    })
}

const NEW: TypedContract<NewParams> = TypedContract::new();
const SET: TypedContract<SetParams> = TypedContract::new();
const INSPECT: TypedContract<InspectParams> = TypedContract::new();
const TYPES: TypedContract<TypesParams> = TypedContract::new();
const PULL: TypedContract<crate::assembly::PullParams> = TypedContract::new();
const LAYOUT: TypedContract<crate::bundle_cmds::LayoutParams> = TypedContract::new();
const TUBE: TypedContract<crate::bundle_cmds::TubeParams> = TypedContract::new();
const BAFFLES: TypedContract<crate::bundle_cmds::BafflesParams> = TypedContract::new();
const BUNDLE: TypedContract<crate::bundle_cmds::BundleParams> = TypedContract::new();
const LOD: TypedContract<crate::bundle_cmds::LodParams> = TypedContract::new();

/// The exchanger commands (registered by the app with `triya_hx::register`).
pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("hx.new", "New Exchanger", solidcraft_engine::checked!("hx.new", new))
        .at(TAB, "CREATE")
        .icon("hx_new")
        .doc_only()
        .contract(&NEW)
        .output(output_schema_for::<NewReply>)
        .params(
            "designation: TEMA letters (front A|B|C|N|D, shell E|F|G|H|J|K|X, rear L|M|N|P|S|T|U|W) with an optional size, e.g. \
             \"AES 600-6000\", \"BEU 450-4877\", \"AKT 600/1000-6000\"; size?: \"<shell ID>-<tube length>\" mm; shell_id_mm?, \
             tube_length_mm?; fields?: more of the exchanger block (tubes {od_mm, pitch_mm, layout_deg, passes}, tubesheet_thk_mm, \
             otl_mm, channel_length_mm, double_tubesheet {gap_mm}, expansion_joint {kind: flanged_flued|bellows, height_mm, \
             convolutions}, weir_height_mm, stacked {units, spacing_mm}, …); id?: tag (default E-101); title?; replace?: bool; \
             defaults?: bool (default true: nozzles and saddles) → doc, exchanger: {designation, every dimension, derived: [fields \
             from the rules], note: \"derived defaults, not a code check\", layout, pull}. vessel.regenerate builds it",
        ),
    CommandSpec::new("hx.set", "Change Exchanger", solidcraft_engine::checked!("hx.set", set))
        .at(TAB, "MODIFY")
        .icon("hx_change")
        .enabled(has_exchanger)
        .doc_only()
        .contract(&SET)
        .output(output_schema_for::<SetReply>)
        .params(
            "designation?: new letters (and size); fields?: {field: value | null} laid over the exchanger block (null: back to the derived \
             default); defaults?: bool (add the default nozzles and saddles that are missing) → doc, exchanger, dropped: [attachments whose \
             element is gone]. The stack is composed again; other attachments stay",
        ),
    CommandSpec::new("hx.inspect", "Inspect Exchanger", solidcraft_engine::checked!("hx.inspect", inspect))
        .at(TAB, "INSPECT")
        .icon("hx_inspect")
        .noundo()
        .enabled(has_exchanger)
        .doc_only()
        .contract(&INSPECT)
        .output(output_schema_for::<Summary>)
        .params("→ designation, front, shell, rear (in words), every dimension, derived: [fields], note, layout, pull: {removable, bundle_length_mm, pull_space_mm}"),
    CommandSpec::new("hx.pull", "Check Bundle Pull", solidcraft_engine::checked!("hx.pull", crate::assembly::pull))
        .at(TAB, "INSPECT")
        .icon("hx_pull")
        .noundo()
        .enabled(has_exchanger)
        .contract(&PULL)
        .output(output_schema_for::<crate::assembly::PullReply>)
        .params(
            "distance_mm?: how far (default the bundle's length); steps?: positions checked (default 4, at most 20) → clear, on_joint (moved on \
             the `<tag> bundle pull` slider, else the bodies), bundle_length_mm, moving, against, steps: [{pull_mm, hits: [{a, b, volume_mm3}]}], note. \
             Pulls the bundle out of the shell in a copy and checks it with inspect.clearance; the design does not change. Run vessel.regenerate first",
        ),
    CommandSpec::new("hx.layout", "Tube Layout", solidcraft_engine::checked!("hx.layout", crate::bundle_cmds::layout))
        .at(TAB, "INSPECT")
        .icon("hx_layout")
        .noundo()
        .enabled(has_exchanger)
        .doc_only()
        .contract(&LAYOUT)
        .output(output_schema_for::<crate::bundle_cmds::LayoutReply>)
        .params(
            "holes?: bool (default true: every hole) → the tube layout seen from the front (u right, v up, mm): otl_mm, tube_od_mm, pitch_mm, \
             layout_deg, passes, row_pitch_mm, hole_pitch_mm, lanes: [{kind: pass|u_bend|longitudinal|vertical, at_mm, width_mm}], counts: {tubes, \
             tube_holes, plugged, removed, tie_rods, dummies, per_pass}, zones: [[azimuth, depth, half width]], baffles: {kind, orientation, cut_pct, \
             od_mm, thickness_mm, spacing_mm, inlet_mm, outlet_mm, plates: [{mark, kind, at_mm, pieces}]}, bom: [{part, description, qty, length_mm, \
             volume_mm3, weight_kg, material}], bundle_weight_kg, holes: [{id: R<row>-<col>, u, v, kind: tube|plug|removed|tie_rod|dummy, pass, outer, \
             edited}], derived, note, warnings. Counts and the BOM come from the layout whatever the level of detail",
        ),
    CommandSpec::new("hx.tube.set", "Tubes", solidcraft_engine::checked!("hx.tube.set", crate::bundle_cmds::tube_set))
        .at(TAB, "MODIFY")
        .icon("hx_tubes")
        .enabled(has_exchanger)
        .doc_only()
        .contract(&TUBE)
        .output(output_schema_for::<SetReply>)
        .params(
            "od_mm?, wall_mm?, pitch_mm?, layout_deg?: 30|45|60|90, passes?: 1|2|4|6|8, material?: each a value or null (back to the derived \
             default) → as hx.set. Only the keys given change",
        ),
    CommandSpec::new("hx.bundle.set", "Tube Bundle", solidcraft_engine::checked!("hx.bundle.set", crate::bundle_cmds::bundle_set))
        .at(TAB, "MODIFY")
        .icon("hx_bundle")
        .enabled(has_exchanger)
        .doc_only()
        .contract(&BUNDLE)
        .output(output_schema_for::<SetReply>)
        .params(
            "pass_lane_mm?, u_lane_mm?, tie_rods?: {count?, diameter_mm?}, impingement?: {kind?: plate|none, depth_mm?, thickness_mm?, nozzles?: \
             [ids]}, sealing_strips?: pairs (each a value or null: the derived default); edits?: [{hole: \"R3-5\" | at: [u, v], as: \
             tube|plug|removed|tie_rod|dummy}] (a U-tube's two legs change together; a hole set back to what the layout gives it loses its \
             edit); clear_edits?: bool → as hx.set",
        ),
    CommandSpec::new("hx.baffles.set", "Baffles", solidcraft_engine::checked!("hx.baffles.set", crate::bundle_cmds::baffles_set))
        .at(TAB, "MODIFY")
        .icon("hx_baffles")
        .enabled(has_exchanger)
        .doc_only()
        .contract(&BAFFLES)
        .output(output_schema_for::<SetReply>)
        .params(
            "kind?: single_segmental|double_segmental|support_plates|none, cut_pct?: 10…45 (% of the shell ID), orientation?: horizontal|vertical, \
             spacing_mm?, inlet_mm?, outlet_mm?, thickness_mm?, clearance_mm? (diametral): each a value or null (the derived default) → as hx.set",
        ),
    CommandSpec::new("hx.lod", "Bundle Detail", solidcraft_engine::checked!("hx.lod", crate::bundle_cmds::lod))
        .at(TAB, "MODIFY")
        .icon("hx_detail")
        .enabled(has_exchanger)
        .contract(&LOD)
        .output(output_schema_for::<crate::bundle_cmds::LodReply>)
        .params(
            "level: envelope (the bundle as a cylinder at the OTL, plates, tie rods) | outline (every tube as a rod, the outer row's holes) | full \
             (every tube hollow, every hole); regenerate?: bool (default true: only the bundle's parts are rebuilt); join_nozzles?: bool → level, \
             regenerate: vessel.regenerate's reply",
        ),
    CommandSpec::new("hx.types", "Exchanger Types", solidcraft_engine::checked!("hx.types", types))
        .at(TAB, "CREATE")
        .icon("hx_types")
        .noundo()
        .doc_only()
        .contract(&TYPES)
        .output(output_schema_for::<TypesReply>)
        .params("→ front, shell, rear: [[letter, what it builds]], note"),
];
