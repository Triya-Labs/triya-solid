// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Components and the bundle pull (Plan-2 E1.5).
//!
//! After every regeneration the post hook puts the exchanger's bodies into four components,
//! `<tag> front`, `<tag> shell`, `<tag> rear` and `<tag> bundle` (made once, kept after), and,
//! when the bundle comes out, joins the bundle to the shell with a slider along the axis
//! (`<tag> bundle pull`, 0 … −pull length). The transfers are timeline features the next
//! regeneration deletes and makes again; the components and the joint stay.
//!
//! `hx.pull` checks the pull without changing the design: in a scratch copy it moves the bundle
//! out step by step (on the slider when there is one) and asks `inspect.clearance` whether what
//! comes out with it (the bundle, the floating tubesheet, a C channel) runs into the shell.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::{EngineError, Session};
use triya_vessel::emit::CommandCall;
use triya_vessel::model::VesselDoc;

use crate::compose::ids;
use crate::designation::{Front, Rear};
use crate::model::{Hx, HxSpec};

/// Where a body goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Front,
    Shell,
    Rear,
    Bundle,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Front, Role::Shell, Role::Rear, Role::Bundle];

    fn word(self) -> &'static str {
        match self {
            Role::Front => "front",
            Role::Shell => "shell",
            Role::Rear => "rear",
            Role::Bundle => "bundle",
        }
    }
}

/// The component of `role` in the exchanger tagged `tag`.
pub fn component_name(tag: &str, role: Role) -> String {
    format!("{tag} {}", role.word())
}

/// The bundle's slider joint.
pub fn joint_name(tag: &str) -> String {
    format!("{tag} bundle pull")
}

/// The part id a vessel body name starts with (`Vessel FCF#detail stud` → `FCF`,
/// `Vessel HX-TB envelope` → `TB`), and the rest of the name.
pub(crate) fn split(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("Vessel ")?;
    let (first, tail) = rest.split_once(' ').unwrap_or((rest, ""));
    let first = first.split('#').next().unwrap_or(first);
    Some((first.strip_prefix("HX-").unwrap_or(first), tail))
}

fn element_role(hx: &Hx, id: &str, tail: &str) -> Role {
    match id {
        ids::FRONT_COVER | ids::FRONT_COVER_FLANGE | ids::CHANNEL | ids::BONNET_HEAD | ids::CHANNEL_FLANGE | "PP1" => Role::Front,
        ids::COVER_FLANGE
        | ids::SHELL_COVER
        | ids::SHELL_COVER_HEAD
        | ids::REAR_CHANNEL_FLANGE
        | ids::REAR_CHANNEL
        | ids::REAR_COVER_FLANGE
        | ids::REAR_COVER
        | ids::REAR_BONNET_HEAD
        | "PP2" => Role::Rear,
        ids::TUBESHEET | ids::REAR_TUBESHEET | "TSD" | "TB" | "LB" | "FHP" => Role::Bundle,
        id if crate::bundle::is_bundle_part(id) => Role::Bundle,
        // The packing, gland and lantern ring stay at the shell's rear flange.
        "FH" if matches!(hx.d.rear, Rear::P | Rear::W)
            && (tail.starts_with("packing") || tail.starts_with("gland") || tail.starts_with("lantern")) =>
        {
            Role::Rear
        }
        "FH" => Role::Bundle,
        _ => Role::Shell,
    }
}

/// The side an element's inside is on (Plan-2 G.1): the channels and bonnets the tube side, the
/// shell and its cover the shell side; a tubesheet holds none.
pub fn side(hx: &Hx, id: &str) -> Option<triya_vessel::model::Side> {
    use triya_vessel::model::Side;
    match id {
        ids::COVER_FLANGE | ids::SHELL_COVER | ids::SHELL_COVER_HEAD => Some(Side::Shell),
        _ => match element_role(hx, id, "") {
            Role::Front | Role::Rear => Some(Side::Tube),
            Role::Shell => Some(Side::Shell),
            Role::Bundle => None,
        },
    }
}

/// The component a vessel body goes in (`None`: not a vessel body).
pub fn role(doc: &VesselDoc, hx: &Hx, body: &str) -> Option<Role> {
    let (id, tail) = split(body)?;
    if let Some(a) = doc.attachments.iter().find(|a| a.id == id) {
        return Some(match element_role(hx, &a.host, "") {
            // A nozzle on a tubesheet is the shell's; one on a channel is the channel's.
            Role::Bundle => Role::Shell,
            r => r,
        });
    }
    Some(element_role(hx, id, tail))
}

/// Whether the bundle comes out of the shell (a removable rear and a bolted front).
pub fn removable(hx: &Hx) -> bool {
    hx.d.rear.removable() && matches!(hx.d.front, Front::A | Front::B | Front::C)
}

/// Whether a body comes out with the bundle when it is pulled (what is unbolted first stays).
pub fn pulled(doc: &VesselDoc, hx: &Hx, body: &str) -> bool {
    let Some(r) = role(doc, hx, body) else { return false };
    let Some((id, tail)) = split(body) else { return false };
    match r {
        // A C channel is welded to the tubesheet: it comes out too.
        Role::Front => hx.d.front == Front::C,
        Role::Bundle if id == "FH" => match hx.d.rear {
            Rear::T => true,
            // The skirt flange is a split ring (like S's backing ring): it comes off with the
            // cover, since it is wider than the shell's bore.
            Rear::P => tail.starts_with("floating tubesheet") || (tail.starts_with("skirt") && !tail.starts_with("skirt flange")),
            _ => tail.starts_with("floating tubesheet"),
        },
        Role::Bundle => id != ids::REAR_TUBESHEET,
        _ => false,
    }
}

/// The bundle's length (stationary tubesheet face to the floating head's or bends' far end).
pub fn pull_length(hx: &Hx) -> crate::Result<f64> {
    let (_, l) = crate::compose::elements(hx)?;
    Ok(l.head_end - l.z0)
}

/// The most bodies one `component.move_bodies` call takes (the engine refuses more than 1,000).
const MOVE_CHUNK: usize = 1000;

/// The post hook's assembly steps: missing components, the transfers, the slider.
pub fn calls(s: &Session, doc: &VesselDoc, hx: &Hx) -> crate::Result<Vec<CommandCall>> {
    if !hx.components {
        return Ok(Vec::new());
    }
    let tag = doc.id.as_str();
    let mut out = Vec::new();
    let bodies: Vec<String> = s.model.state().bodies.iter().map(|b| b.name.clone()).collect();
    let free = removable(hx);
    for r in Role::ALL {
        let name = component_name(tag, r);
        let mine: Vec<&String> = bodies.iter().filter(|b| role(doc, hx, b) == Some(r)).collect();
        if s.doc.find_component(&name).is_none() {
            out.push(CommandCall {
                id: "component.create".into(),
                params: json!({"name": name, "activate": false, "grounded": !(r == Role::Bundle && free)}),
            });
        }
        // `component.move_bodies` takes at most MOVE_CHUNK bodies a call (a full bundle has more).
        for chunk in mine.chunks(MOVE_CHUNK) {
            out.push(CommandCall { id: "component.move_bodies".into(), params: json!({"bodies": chunk, "component": name}) });
        }
    }
    let joint = joint_name(tag);
    if free && !s.doc.assembly.joints.iter().any(|j| j.name == joint) {
        let len = pull_length(hx)?.ceil();
        out.push(CommandCall {
            id: "joint.create".into(),
            params: json!({
                "type": "slider",
                "a": {"occurrence": component_name(tag, Role::Shell), "axis": "X"},
                "b": {"occurrence": component_name(tag, Role::Bundle), "axis": "X"},
                "limits": [[-len, 0.0]],
                "name": joint,
                "quiet": true,
            }),
        });
        // Its symbol would stand alone at the vessel's origin, off the shell's end; the joint works
        // hidden, and the browser shows it again.
        out.push(CommandCall { id: "browser.visibility".into(), params: json!({"joints": [joint], "visible": false}) });
    }
    Ok(out)
}

/// Check the bundle pull.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
#[serde(deny_unknown_fields)]
pub struct PullParams {
    /// How far to pull (mm, default the bundle's whole length).
    #[serde(default)]
    pub distance_mm: Option<f64>,
    /// Positions checked along the way (default 4, at most 20).
    #[serde(default)]
    pub steps: Option<u32>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PullHit {
    pub a: String,
    pub b: String,
    pub volume_mm3: f64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PullStep {
    pub pull_mm: f64,
    /// How far the first body that comes out moved, measured (its centre of mass along −X).
    pub moved_mm: Option<f64>,
    pub hits: Vec<PullHit>,
}

/// A body's centre of mass along the axis.
fn centre_x(s: &mut Session, body: &str) -> Option<f64> {
    let r = crate::commands::sub(s, "inspect.measure", json!({"bodies": [body]})).ok()?;
    r.get("bodies")?.as_array()?.first()?.get("center_of_mass")?.get(0)?.as_f64()
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PullReply {
    /// Nothing that comes out runs into the shell at any position checked.
    pub clear: bool,
    /// The slider joint was used (else the bodies were moved).
    pub on_joint: bool,
    pub bundle_length_mm: f64,
    /// What comes out, and what it was checked against.
    pub moving: Vec<String>,
    pub against: Vec<String>,
    pub steps: Vec<PullStep>,
    /// The front head (and a floating head's cover) are taken off first.
    pub note: String,
}

/// Most pull positions.
pub const MAX_STEPS: u32 = 20;

pub(crate) fn pull(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "hx.pull";
    let prm: PullParams = crate::commands::parse(CMD, p)?;
    let doc = triya_vessel::commands::stored_doc(s)?;
    let (d, spec) = HxSpec::of(&doc)
        .ok_or_else(|| solidcraft_engine::params::bad(CMD, "the design has no exchanger"))?
        .map_err(|e| crate::commands::hx_err(CMD, e))?;
    let hx = spec.resolve(d).map_err(|e| crate::commands::hx_err(CMD, e))?;
    if !removable(&hx) {
        return Err(solidcraft_engine::params::bad(CMD, format!("{}: the bundle does not come out (a fixed tubesheet or a welded front)", hx.d)));
    }
    let len = pull_length(&hx).map_err(|e| crate::commands::hx_err(CMD, e))?;
    let distance = match prm.distance_mm {
        None => len,
        Some(x) if x.is_finite() && x > 0.0 && x <= 4.0 * len => x,
        Some(_) => return Err(solidcraft_engine::params::bad(CMD, "`distance_mm` must be more than 0 and at most 4 bundle lengths")),
    };
    let n = prm.steps.unwrap_or(4);
    if n == 0 || n > MAX_STEPS {
        return Err(solidcraft_engine::params::bad(CMD, format!("`steps` must be 1 … {MAX_STEPS}")));
    }
    let names: Vec<String> = s.model.state().bodies.iter().map(|b| b.name.clone()).collect();
    let moving: Vec<String> = names.iter().filter(|b| pulled(&doc, &hx, b)).cloned().collect();
    let against: Vec<String> = names.iter().filter(|b| role(&doc, &hx, b) == Some(Role::Shell)).cloned().collect();
    if moving.is_empty() || against.is_empty() {
        return Err(solidcraft_engine::params::bad(CMD, "nothing is built: run vessel.regenerate first"));
    }
    let joint = joint_name(&doc.id);
    let on_joint = s.doc.assembly.joints.iter().any(|j| j.name == joint);
    let mut steps = Vec::new();
    let mut moved = 0.0;
    let mut scratch = s.scratch();
    let probe = moving.iter().find(|b| b.contains(" TB ") || b.ends_with(" TB")).or(moving.first()).cloned().unwrap_or_default();
    let x0 = centre_x(&mut scratch, &probe);
    for k in 1..=n {
        let at = distance * f64::from(k) / f64::from(n);
        if on_joint {
            crate::commands::sub(&mut scratch, "joint.drive", json!({"joint": joint, "value": -at, "quiet": true}))?;
        } else {
            crate::commands::sub(&mut scratch, "solid.move", json!({"bodies": moving, "translate": [moved - at, 0.0, 0.0]}))?;
            moved = at;
        }
        let r = crate::commands::sub(&mut scratch, "inspect.clearance", json!({"bodies": moving, "against": against}))?;
        let hits = r
            .get("overlaps")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|o| PullHit {
                a: o.get("a").and_then(Value::as_str).unwrap_or_default().to_string(),
                b: o.get("b").and_then(Value::as_str).unwrap_or_default().to_string(),
                volume_mm3: o.get("volume_mm3").and_then(Value::as_f64).unwrap_or(0.0),
            })
            .collect();
        let moved_mm = x0.zip(centre_x(&mut scratch, &probe)).map(|(a, b)| a - b);
        steps.push(PullStep { pull_mm: at, moved_mm, hits });
    }
    let reply = PullReply {
        clear: steps.iter().all(|st| st.hits.is_empty()),
        on_joint,
        bundle_length_mm: len,
        moving,
        against,
        steps,
        note: "checked in a copy: the design is unchanged. The front head (and a floating head's cover, backing ring or skirt flange) come off first"
            .into(),
    };
    serde_json::to_value(reply).map_err(|e| EngineError::Other(e.to_string()))
}
