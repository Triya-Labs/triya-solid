// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The Plan-2 B.5 commands: placing and arranging attachments (`vessel.place`, `move`, `copy`,
//! `pattern`, `mirror`, `renumber`), starting from a template (`vessel.template.new`,
//! `template.list`), geometric checks (`vessel.check`) and where the vessel is kept
//! (`vessel.storage`).
//!
//! Every editing command changes only the vessel document, in one undo step, and replies with
//! the document; nothing is built until `vessel.regenerate`, which rebuilds only what changed.
//! Placements are checked when they are made: a nozzle that could not be built where it was put
//! is refused (the same check `vessel.regenerate` makes before it builds anything).

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use solidcraft_engine::params::bad;
use solidcraft_engine::schema::{TypedContract, output_schema_for};
use solidcraft_engine::{CommandSpec, EngineError, Session};

use crate::commands::{TAB, has_vessel, load, store};
use crate::edit::{free_id, make_attachment, prefix, resolved};
use crate::eval::{Resolved, Seat};
use crate::model::{Attachment, AttachmentKind, AxialRef, Frame, VesselDoc};
use crate::schema::*;
use crate::{nozzle, presets, shapes, storage};

/// Most copies one call makes.
pub const MAX_COPIES: u32 = 360;

fn parse<P: DeserializeOwned>(cmd: &str, p: &Value) -> solidcraft_engine::Result<P> {
    let p = if p.is_null() { json!({}) } else { p.clone() };
    serde_json::from_value(p).map_err(|e| bad(cmd, e.to_string()))
}

fn reply<T: serde::Serialize>(r: &T) -> solidcraft_engine::Result<Value> {
    serde_json::to_value(r).map_err(|e| EngineError::Other(e.to_string()))
}

fn finite(cmd: &str, name: &str, x: f64) -> solidcraft_engine::Result<f64> {
    if x.is_finite() && x.abs() <= crate::model::MAX_LENGTH_MM { Ok(x) } else { Err(bad(cmd, format!("`{name}` must be a finite number"))) }
}

fn norm_angle(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    let a = (a * 1e9).round() / 1e9;
    if a >= 360.0 { 0.0 } else { a }
}

/// The datum elevation of an attachment.
fn datum_z(r: &Resolved, a: &Attachment) -> Option<f64> {
    let st = r.station(&a.host)?;
    Some(match a.axial.reference {
        AxialRef::Datum => a.axial.mm,
        AxialRef::HostFrom => st.z_from + a.axial.mm,
    })
}

/// Set an attachment's elevation to `z` (from the datum), in the axial reference it uses.
fn set_datum_z(r: &Resolved, a: &mut Attachment, z: f64) {
    match a.axial.reference {
        AxialRef::Datum => a.axial.mm = z,
        AxialRef::HostFrom => {
            if let Some(st) = r.station(&a.host) {
                a.axial.mm = z - st.z_from;
            }
        }
    }
    a.axial.mm = (a.axial.mm * 1e6).round() / 1e6;
}

/// Refuse a document whose nozzles cannot all be placed (the check `vessel.regenerate` makes).
fn placeable(cmd: &str, s: &Session, doc: &VesselDoc, ids: &[String]) -> solidcraft_engine::Result<()> {
    doc.validate()?;
    let r = resolved(doc)?;
    let tables = presets::tables(s)?;
    for a in doc.attachments.iter().filter(|a| ids.contains(&a.id)) {
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            nozzle::resolve(doc, &r, a, &tables).map_err(|e| bad(cmd, e.to_string()))?;
        }
    }
    Ok(())
}

fn picked_reply(p: &shapes::Picked) -> PickedReply {
    PickedReply {
        host: p.host.clone(),
        kind: p.kind.to_string(),
        axial_mm: p.axial_mm,
        from_host_mm: p.from_host_mm,
        angle_deg: p.angle_deg,
        radius_mm: p.radius_mm,
        point: p.point,
        normal: p.normal,
    }
}

/// The neck of nozzle `id`, for something to go on it.
fn on_neck(s: &Session, doc: &VesselDoc, r: &mut Resolved, id: Option<&str>) -> solidcraft_engine::Result<()> {
    if let Some(id) = id.filter(|id| r.station(id).is_none() && doc.attachment(id).is_some()) {
        r.add_neck(doc, &presets::tables(s)?, id);
    }
    Ok(())
}

fn ray_hit(cmd: &str, doc: &VesselDoc, r: &Resolved, ray: &Ray) -> solidcraft_engine::Result<shapes::Picked> {
    if !ray.origin.iter().chain(&ray.dir).all(|x| x.is_finite()) {
        return Err(bad(cmd, "`ray` must have finite `origin` and `dir`"));
    }
    shapes::pick(doc, r, ray.origin, ray.dir).ok_or_else(|| bad(cmd, "the ray does not meet the vessel"))
}

/// The element holding datum elevation `z` (cylinders first: what attachments sit on).
pub(crate) fn host_at(doc: &VesselDoc, r: &Resolved, z: f64) -> Option<String> {
    let holds = |id: &str| r.station(id).is_some_and(|st| st.z_from - 1e-9 <= z && z <= st.z_to + 1e-9);
    doc.elements
        .iter()
        .filter(|e| e.kind.name() == "cylinder")
        .find(|e| holds(&e.id))
        .or_else(|| doc.elements.iter().find(|e| holds(&e.id)))
        .map(|e| e.id.clone())
}

/// The fields a spot or a ray hit sets on a new attachment of `kind` (fields the caller gave
/// win).
fn spot_fields(cmd: &str, doc: &VesselDoc, r: &Resolved, kind: &str, spot: &Spot) -> solidcraft_engine::Result<serde_json::Map<String, Value>> {
    let mut m = serde_json::Map::new();
    let host = match (&spot.host, spot.axial_mm) {
        (Some(h), _) => Some(h.clone()),
        (None, Some(z)) => Some(host_at(doc, r, finite(cmd, "axial_mm", z)?).ok_or_else(|| bad(cmd, format!("no element at elevation {z} mm")))?),
        (None, None) => None,
    };
    if let Some(h) = &host {
        let st = r.station(h).ok_or_else(|| bad(cmd, format!("no element `{}`", h.chars().take(40).collect::<String>())))?;
        m.insert("host".into(), json!(h));
        let from_host = match (spot.from_host_mm, spot.axial_mm) {
            (Some(f), _) => Some(finite(cmd, "from_host_mm", f)?),
            (None, Some(z)) => Some(finite(cmd, "axial_mm", z)? - st.z_from),
            (None, None) => None,
        };
        if let Some(f) = from_host {
            if kind == "nozzle" && st.takes() == Some(Seat::Head) {
                m.insert("axial".into(), json!({"ref": "host_from", "mm": 0.0}));
            } else {
                m.insert("axial".into(), json!({"ref": "host_from", "mm": (f * 1e3).round() / 1e3}));
            }
        }
    }
    if let Some(a) = spot.angle_deg {
        m.insert("angle_deg".into(), json!(norm_angle(finite(cmd, "angle_deg", a)?)));
    }
    Ok(m)
}

/// The fields a ray hit sets on a new attachment of `kind`.
fn hit_fields(cmd: &str, r: &Resolved, kind: &str, hit: &shapes::Picked) -> solidcraft_engine::Result<serde_json::Map<String, Value>> {
    let mut m = serde_json::Map::new();
    m.insert("host".into(), json!(hit.host));
    m.insert("angle_deg".into(), json!(hit.angle_deg.map_or(0.0, |a| (a * 1e3).round() / 1e3)));
    let seat = r.station(&hit.host).and_then(|st| st.takes());
    match (kind, seat) {
        ("nozzle", Some(Seat::Shell)) => {
            m.insert("axial".into(), json!({"ref": "host_from", "mm": (hit.from_host_mm * 10.0).round() / 10.0}));
            m.insert("frame".into(), json!({"type": "radial"}));
        }
        ("nozzle", Some(Seat::Head)) => {
            m.insert("axial".into(), json!({"ref": "host_from", "mm": 0.0}));
            m.insert("frame".into(), json!({"type": "parallel_to_axis", "radius_mm": (hit.radius_mm * 10.0).floor() / 10.0}));
        }
        ("nozzle", None) => return Err(bad(cmd, format!("nozzles go on cylinders, cones, heads and end covers (the ray meets a {})", hit.kind))),
        _ => {
            m.insert("axial".into(), json!({"ref": "host_from", "mm": (hit.from_host_mm * 10.0).round() / 10.0}));
        }
    }
    Ok(m)
}

fn place(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.place";
    let prm: PlaceParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let mut r = resolved(&doc)?;
    let given = match &prm.attachment {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(o)) if o.len() <= 64 => o.clone(),
        Some(_) => return Err(bad(CMD, "`attachment` must be an object of at most 64 fields")),
    };
    on_neck(s, &doc, &mut r, given.get("host").and_then(Value::as_str).or(prm.at.as_ref().and_then(|a| a.host.as_deref())))?;
    let kind = given.get("kind").and_then(Value::as_str).or(prm.kind.as_deref()).unwrap_or("nozzle").to_string();
    let (mut fields, picked) = match (&prm.at, &prm.ray) {
        (Some(_), Some(_)) => return Err(bad(CMD, "give `at` or `ray`, not both")),
        (Some(spot), None) => (spot_fields(CMD, &doc, &r, &kind, spot)?, None),
        (None, Some(ray)) => {
            let hit = ray_hit(CMD, &doc, &r, ray)?;
            (hit_fields(CMD, &r, &kind, &hit)?, Some(hit))
        }
        (None, None) => (serde_json::Map::new(), None),
    };
    for (k, v) in given {
        fields.insert(k, v);
    }
    if let Some(m) = &prm.mark {
        fields.insert("mark".into(), json!(m));
    }
    let a = make_attachment(CMD, s, &doc, &r, &kind, Some(&Value::Object(fields)))?;
    let (id, host) = (a.id.clone(), a.host.clone());
    doc.attachments.push(a);
    placeable(CMD, s, &doc, std::slice::from_ref(&id))?;
    store(s, &doc, &generated)?;
    let attachment = doc.attachment(&id).map(serde_json::to_value).transpose().map_err(|e| EngineError::Other(e.to_string()))?.unwrap_or(Value::Null);
    reply(&PlaceReply { doc: doc.to_value()?, id, host, attachment, picked: picked.as_ref().map(picked_reply) })
}

fn ids_of(cmd: &str, doc: &VesselDoc, ids: &Ids) -> solidcraft_engine::Result<Vec<String>> {
    let list = ids.list();
    if list.is_empty() || list.len() > crate::model::MAX_ATTACHMENTS {
        return Err(bad(cmd, format!("`ids` must name 1 … {} attachments", crate::model::MAX_ATTACHMENTS)));
    }
    for id in &list {
        if doc.attachment(id).is_none() {
            return Err(bad(cmd, format!("no attachment `{}`", id.chars().take(40).collect::<String>())));
        }
    }
    Ok(list)
}

/// Move `a` by an offset: along the axis (staying on its host's reference) and about it.
fn offset(cmd: &str, a: &mut Attachment, by: &Offset) -> solidcraft_engine::Result<()> {
    if let Some(d) = by.axial_mm {
        a.axial.mm = ((a.axial.mm + finite(cmd, "by.axial_mm", d)?) * 1e6).round() / 1e6;
    }
    if let Some(d) = by.angle_deg {
        a.angle_deg = norm_angle(a.angle_deg + finite(cmd, "by.angle_deg", d)?);
    }
    Ok(())
}

fn move_(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.move";
    let prm: MoveParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let mut r = resolved(&doc)?;
    on_neck(s, &doc, &mut r, prm.to.as_ref().and_then(|t| t.host.as_deref()))?;
    let ids = ids_of(CMD, &doc, &prm.ids)?;
    let targets = [prm.to.is_some(), prm.ray.is_some(), prm.by.is_some()].iter().filter(|x| **x).count();
    if targets != 1 {
        return Err(bad(CMD, "give one of `to`, `ray` or `by`"));
    }
    if (prm.to.is_some() || prm.ray.is_some()) && ids.len() != 1 {
        return Err(bad(CMD, "`to` and `ray` move one attachment; `by` moves several"));
    }
    let shell = doc_shell(&doc);
    for id in &ids {
        let kind = doc.attachment(id).map_or("nozzle", |a| a.kind.name());
        let fields = match (&prm.to, &prm.ray) {
            (Some(spot), _) => {
                // A position along the host with no host named: the host it is on now.
                let mut spot = spot.clone();
                if spot.host.is_none() && spot.axial_mm.is_none() {
                    spot.host = doc.attachment(id).map(|a| a.host.clone());
                }
                Some(spot_fields(CMD, &shell, &r, kind, &spot)?)
            }
            (_, Some(ray)) => Some(hit_fields(CMD, &r, kind, &ray_hit(CMD, &shell, &r, ray)?)?),
            _ => None,
        };
        let Some(a) = doc.attachments.iter_mut().find(|a| &a.id == id) else { continue };
        if let Some(by) = &prm.by {
            offset(CMD, a, by)?;
        }
        if let Some(f) = fields {
            let mut v = serde_json::to_value(&*a).map_err(|e| EngineError::Other(e.to_string()))?;
            if let Some(o) = v.as_object_mut() {
                for (k, x) in f {
                    o.insert(k, x);
                }
            }
            let was = a.axial.reference;
            *a = serde_json::from_value(v).map_err(|e| bad(CMD, e.to_string()))?;
            // (`from_host_mm` asks for the host's start)
            if prm.to.as_ref().is_none_or(|t| t.from_host_mm.is_none()) {
                keep_reference(&r, a, was);
            }
        }
        suit_frame(&r, a);
    }
    placeable(CMD, s, &doc, &ids)?;
    store(s, &doc, &generated)?;
    reply(&MoveReply { doc: doc.to_value()?, moved: ids })
}

/// `a` at datum elevation `z`, on the element there: what `vessel.move {to: {axial_mm}}` does to it
/// (for a view that previews the move). Nothing changes where the vessel has no element.
pub fn move_along(doc: &VesselDoc, r: &Resolved, a: &mut Attachment, z: f64) {
    let Some(host) = host_at(doc, r, z) else { return };
    let Some(st) = r.station(&host) else { return };
    let on_head = a.kind.name() == "nozzle" && st.takes() == Some(Seat::Head);
    let was = a.axial.reference;
    a.axial.reference = AxialRef::HostFrom;
    a.axial.mm = if on_head { 0.0 } else { ((z - st.z_from) * 1e3).round() / 1e3 };
    a.host = host;
    keep_reference(r, a, was);
    suit_frame(r, a);
}

/// An attachment moved to a place on a shell keeps measuring its elevation from the datum, if it did.
fn keep_reference(r: &Resolved, a: &mut Attachment, was: AxialRef) {
    if was == AxialRef::Datum
        && a.axial.reference == AxialRef::HostFrom
        && let Some(st) = r.station(&a.host).filter(|st| st.takes() != Some(Seat::Head))
    {
        a.axial.reference = AxialRef::Datum;
        a.axial.mm = ((st.z_from + a.axial.mm) * 1e3).round() / 1e3;
    }
}

/// A nozzle moved from a shell to a head, or back, takes the frame its new host starts with.
fn suit_frame(r: &Resolved, a: &mut Attachment) {
    if matches!(a.kind, AttachmentKind::Nozzle { .. })
        && let Some(host) = r.station(&a.host)
        && !nozzle::frame_fits(host, &a.frame)
    {
        a.frame = nozzle::seat_frame(host, 0.0);
        // (what it leaned from is gone)
        if let AttachmentKind::Nozzle { lean, .. } = &mut a.kind {
            *lean = None;
        }
    }
}

/// The document without its attachments (for spot and ray lookups, which only need elements).
fn doc_shell(doc: &VesselDoc) -> VesselDoc {
    VesselDoc { attachments: Vec::new(), ..doc.clone() }
}

/// A copy of `a` with a fresh id (its kind's prefix), no mark and clear flags.
fn duplicate(doc: &VesselDoc, a: &Attachment) -> Attachment {
    let mut c = a.clone();
    c.id = free_id(doc, prefix(a.kind.name()));
    c.mark = None;
    c.flags = Default::default();
    c
}

fn add_copies(cmd: &str, doc: &mut VesselDoc, ids: &[String], count: u32, by: &Offset) -> solidcraft_engine::Result<Vec<String>> {
    if !(1..=MAX_COPIES).contains(&count) {
        return Err(bad(cmd, format!("`count` must be 1 … {MAX_COPIES}")));
    }
    if doc.attachments.len() + ids.len() * count as usize > crate::model::MAX_ATTACHMENTS {
        return Err(bad(cmd, format!("at most {} attachments", crate::model::MAX_ATTACHMENTS)));
    }
    let mut made = Vec::new();
    for id in ids {
        let Some(src) = doc.attachment(id).cloned() else { continue };
        // One whose host is copied too comes with it.
        if ids.contains(&src.host) {
            continue;
        }
        let on_it = carried(doc, id);
        let mut prev = src;
        for _ in 0..count {
            let mut c = duplicate(doc, &prev);
            offset(cmd, &mut c, by)?;
            made.push(c.id.clone());
            doc.attachments.push(c.clone());
            for child in &on_it {
                let mut n = duplicate(doc, child);
                n.host = c.id.clone();
                made.push(n.id.clone());
                doc.attachments.push(n);
            }
            if doc.attachments.len() > crate::model::MAX_ATTACHMENTS {
                return Err(bad(cmd, format!("at most {} attachments", crate::model::MAX_ATTACHMENTS)));
            }
            prev = c;
        }
    }
    Ok(made)
}

/// The nozzles that sit on the nozzle `id`.
fn carried(doc: &VesselDoc, id: &str) -> Vec<Attachment> {
    doc.attachments.iter().filter(|a| doc.parent_nozzle(a).is_some_and(|p| p.id == id)).cloned().collect()
}

/// A nozzle on a nozzle after both were mirrored: `now` its host's neck, `was` the one before.
fn mirror_carried(g: &crate::model::Global, r: &Resolved, plane: &MirrorPlane, a: &mut Attachment, was: &str, now: &Resolved) {
    let (Some(old), Some(new)) = (r.station(was).and_then(|s| s.neck), now.station(&a.host).and_then(|s| s.neck)) else { return };
    let ax = nozzle::vessel_axis(g.orientation);
    let across = match plane.angle_deg {
        // The plane through the axis at that azimuth: mirrored along what is square to both.
        Some(phi) => nozzle::cross(ax, nozzle::azimuth(g, phi)),
        None => ax,
    };
    let flip = |v: nozzle::V3| nozzle::sub(v, nozzle::mul(across, 2.0 * nozzle::dot(v, across)));
    let u = flip(nozzle::neck_azimuth(g, &old, a.angle_deg));
    a.angle_deg = norm_angle(nozzle::neck_angle(g, &new, u));
    a.frame = match a.frame {
        Frame::Hillside { offset_mm } => Frame::Hillside { offset_mm: -offset_mm },
        Frame::Tangential { offset_mm } => Frame::Tangential { offset_mm: offset_mm.map(|o| -o) },
        f => f,
    };
    // (along the neck it leans as before)
    if let AttachmentKind::Nozzle { lean: Some(l), .. } = &mut a.kind {
        l.side_deg = -l.side_deg;
    }
}

/// An elbow's turn mirrored with its nozzle.
fn mirror_turn(o: crate::model::Orientation, e: &mut crate::model::OutsideElbow, plane: &MirrorPlane) {
    use crate::model::BendTurn as T;
    let vertical = o == crate::model::Orientation::Vertical;
    match plane.angle_deg {
        Some(phi) => {
            e.turn = match e.turn {
                T::Clockwise => T::Counterclockwise,
                T::Counterclockwise => T::Clockwise,
                t => t,
            };
            e.azimuth_deg = norm_angle(2.0 * phi - e.azimuth_deg);
        }
        None => {
            e.turn = match e.turn {
                T::Down if vertical => T::Up,
                T::Up if vertical => T::Down,
                T::TowardStart => T::TowardEnd,
                T::TowardEnd => T::TowardStart,
                t => t,
            };
        }
    }
}

fn copy(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.copy";
    let prm: CopyParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let ids = ids_of(CMD, &doc, &prm.ids)?;
    let made = add_copies(CMD, &mut doc, &ids, prm.count.unwrap_or(1), &prm.by.unwrap_or_default())?;
    placeable(CMD, s, &doc, &made)?;
    store(s, &doc, &generated)?;
    reply(&CopiesReply { doc: doc.to_value()?, ids: made })
}

fn pattern(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.pattern";
    let prm: PatternParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let ids = ids_of(CMD, &doc, &Ids::One(prm.id.clone()))?;
    if !(2..=MAX_COPIES).contains(&prm.count) {
        return Err(bad(CMD, format!("`count` must be 2 … {MAX_COPIES} (the original included)")));
    }
    let step = match prm.angle_step_deg {
        Some(a) => finite(CMD, "angle_step_deg", a)?,
        None => 360.0 / f64::from(prm.count),
    };
    let by = Offset { angle_deg: Some(step), axial_mm: prm.axial_step_mm.map(|z| finite(CMD, "axial_step_mm", z)).transpose()? };
    let made = add_copies(CMD, &mut doc, &ids, prm.count - 1, &by)?;
    placeable(CMD, s, &doc, &made)?;
    store(s, &doc, &generated)?;
    reply(&CopiesReply { doc: doc.to_value()?, ids: made })
}

/// How far to the side a tangential nozzle without an offset of its own is.
fn own_offset(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &triya_stdlib::TableSet) -> Option<f64> {
    let mut a = a.clone();
    if let AttachmentKind::Nozzle { lean, .. } = &mut a.kind {
        *lean = None;
    }
    let g = nozzle::resolve(doc, r, &a, tables).ok()?;
    let t = nozzle::cross(nozzle::vessel_axis(doc.global.orientation), nozzle::azimuth(&doc.global, a.angle_deg));
    let from = r.station(&a.host).map_or([0.0; 3], |st| st.axis_offset);
    Some((nozzle::dot(nozzle::sub(g.frame.origin, from), t) * 1e3).floor() / 1e3)
}

/// `a` mirrored in `plane` (its host found again when the mirror crosses into another element).
fn mirrored(
    cmd: &str,
    doc: &VesselDoc,
    r: &Resolved,
    tables: &triya_stdlib::TableSet,
    a: &Attachment,
    plane: &MirrorPlane,
) -> solidcraft_engine::Result<Attachment> {
    let mut m = a.clone();
    match (plane.angle_deg, plane.axial_mm) {
        (Some(phi), None) => {
            let phi = finite(cmd, "about.angle_deg", phi)?;
            m.angle_deg = norm_angle(2.0 * phi - a.angle_deg);
            // Sideways offsets change side.
            m.frame = match a.frame {
                Frame::Hillside { offset_mm } => Frame::Hillside { offset_mm: -offset_mm },
                Frame::Tangential { offset_mm } => {
                    // (one flush with the shell by itself is on the one side only: its offset is written out)
                    Frame::Tangential { offset_mm: offset_mm.or_else(|| own_offset(doc, r, a, tables)).map(|o| -o) }
                }
                f => f,
            };
            if let AttachmentKind::Nozzle { lean: Some(l), .. } = &mut m.kind {
                l.side_deg = -l.side_deg;
            }
        }
        (None, Some(z0)) => {
            let z0 = finite(cmd, "about.axial_mm", z0)?;
            let host = r.station(&a.host).ok_or_else(|| bad(cmd, format!("attachment `{}` has no host", a.id)))?;
            if host.takes() == Some(Seat::Head) {
                // On the head at the other end: the same spot on that head.
                let mid = 0.5 * (host.z_from + host.z_to);
                let other = 2.0 * z0 - mid;
                let target = doc
                    .elements
                    .iter()
                    .filter(|e| e.kind.name() == host.kind)
                    .find(|e| r.station(&e.id).is_some_and(|st| st.z_from - 1e-6 <= other && other <= st.z_to + 1e-6))
                    .ok_or_else(|| bad(cmd, format!("no {} mirrors `{}`'s host at {other:.0} mm", host.kind, a.id)))?;
                m.host = target.id.clone();
            } else {
                let z = datum_z(r, a).ok_or_else(|| bad(cmd, format!("attachment `{}` has no host", a.id)))?;
                let z2 = 2.0 * z0 - z;
                m.host = host_at(doc, r, z2).ok_or_else(|| bad(cmd, format!("nothing at elevation {z2:.0} mm to mirror `{}` onto", a.id)))?;
                set_datum_z(r, &mut m, z2);
                if let Frame::Tilted { tilt_deg } = a.frame {
                    m.frame = Frame::Tilted { tilt_deg: -tilt_deg };
                }
                if let AttachmentKind::Nozzle { lean: Some(l), .. } = &mut m.kind {
                    l.tilt_deg = -l.tilt_deg;
                }
                suit_frame(r, &mut m);
            }
        }
        _ => return Err(bad(cmd, "`about` takes `angle_deg` or `axial_mm`")),
    }
    Ok(m)
}

fn mirror(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.mirror";
    let prm: MirrorParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let r = resolved(&doc)?;
    let ids = ids_of(CMD, &doc, &prm.ids)?;
    let copy = prm.copy.unwrap_or(true);
    let tables = presets::tables(s)?;
    let mut out = Vec::new();
    for id in &ids {
        let Some(a) = doc.attachment(id).cloned() else { continue };
        if ids.contains(&a.host) {
            continue;
        }
        if doc.parent_nozzle(&a).is_some() {
            return Err(bad(CMD, format!("`{id}` sits on the nozzle `{}`: mirror that one, and it comes along", a.host)));
        }
        let on_it = carried(&doc, id);
        let mut m = mirrored(CMD, &doc, &r, &tables, &a, &prm.about)?;
        if let AttachmentKind::Nozzle { outside_elbow: Some(e), .. } = &mut m.kind {
            mirror_turn(doc.global.orientation, e, &prm.about);
        }
        let host = if copy { None } else { Some(id.clone()) };
        if copy {
            if doc.attachments.len() >= crate::model::MAX_ATTACHMENTS {
                return Err(bad(CMD, format!("at most {} attachments", crate::model::MAX_ATTACHMENTS)));
            }
            let fresh = duplicate(&doc, &a);
            m.id = fresh.id;
            m.mark = None;
            m.flags = Default::default();
            out.push(m.id.clone());
            doc.attachments.push(m);
        } else if let Some(slot) = doc.attachments.iter_mut().find(|x| &x.id == id) {
            *slot = m;
            out.push(id.clone());
        }
        let host = host.or_else(|| out.last().cloned()).unwrap_or_default();
        let mut children = Vec::new();
        for mut c in on_it {
            if copy {
                c = duplicate(&doc, &c);
                c.host = host.clone();
                doc.attachments.push(c.clone());
            }
            children.push(c.id);
        }
        if !children.is_empty() {
            let now = resolved(&doc)?;
            let g = doc.global.clone();
            for c in doc.attachments.iter_mut().filter(|c| children.contains(&c.id)) {
                mirror_carried(&g, &r, &prm.about, c, id, &now);
            }
            out.extend(children);
        }
    }
    placeable(CMD, s, &doc, &out)?;
    store(s, &doc, &generated)?;
    reply(&CopiesReply { doc: doc.to_value()?, ids: out })
}

/// Which renumber family an attachment belongs to.
fn family(a: &Attachment) -> &'static str {
    match &a.kind {
        AttachmentKind::Nozzle { manway: Some(_), .. } => "manway",
        AttachmentKind::Nozzle { .. } => "nozzle",
        AttachmentKind::Saddle { .. }
        | AttachmentKind::Leg { .. }
        | AttachmentKind::Bracket { .. }
        | AttachmentKind::AnchorChair { .. }
        | AttachmentKind::LiftingLug { .. } => "support",
        _ => "detail",
    }
}

fn renumber(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.renumber";
    let prm: RenumberParams = parse(CMD, p)?;
    let (mut doc, generated) = load(s)?;
    let r = resolved(&doc)?;
    let kind = prm.kind.as_deref().unwrap_or("nozzle");
    let families: &[&str] = match kind {
        "nozzle" => &["nozzle", "manway"],
        "support" => &["support"],
        "detail" => &["detail"],
        "all" => &["nozzle", "manway", "support", "detail"],
        _ => return Err(bad(CMD, "`kind` is nozzle, support, detail or all")),
    };
    let only = match &prm.ids {
        Some(ids) => Some(ids_of(CMD, &doc, ids)?),
        None => None,
    };
    if let Some(pfx) = &prm.prefix
        && (pfx.is_empty() || pfx.len() > 16 || pfx.chars().any(char::is_control))
    {
        return Err(bad(CMD, "`prefix` must be 1 … 16 characters"));
    }
    let start = prm.start.unwrap_or(1);
    if start > 100_000 {
        return Err(bad(CMD, "`start` must be at most 100000"));
    }
    let order = prm.order.as_deref().unwrap_or("elevation");
    if !matches!(order, "elevation" | "angle" | "current") {
        return Err(bad(CMD, "`order` is elevation, angle or current"));
    }
    let mut marks: BTreeMap<String, String> = BTreeMap::new();
    for fam in families {
        let pfx = match (&prm.prefix, *fam) {
            (Some(p), "nozzle") | (Some(p), "support") | (Some(p), "detail") => p.clone(),
            (_, "manway") => "M".to_string(),
            (_, "nozzle") => "N".to_string(),
            (_, "support") => "S".to_string(),
            _ => "D".to_string(),
        };
        let mut chosen: Vec<(usize, f64, f64)> = doc
            .attachments
            .iter()
            .enumerate()
            .filter(|(_, a)| family(a) == *fam && only.as_ref().is_none_or(|o| o.contains(&a.id)))
            .map(|(i, a)| (i, datum_z(&r, a).unwrap_or(0.0), norm_angle(a.angle_deg)))
            .collect();
        match order {
            "elevation" => chosen.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)).then(a.0.cmp(&b.0))),
            "angle" => chosen.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)).then(a.0.cmp(&b.0))),
            _ => {}
        }
        let chosen_ids: Vec<usize> = chosen.iter().map(|c| c.0).collect();
        // Marks other attachments keep are skipped, so marks stay unique.
        let taken: Vec<String> =
            doc.attachments.iter().enumerate().filter(|(i, _)| !chosen_ids.contains(i)).filter_map(|(_, a)| a.mark.clone()).collect();
        let mut n = start;
        for i in chosen_ids {
            let mut m = format!("{pfx}{n}");
            while taken.contains(&m) || marks.values().any(|x| x == &m) {
                n += 1;
                m = format!("{pfx}{n}");
            }
            n += 1;
            if let Some(a) = doc.attachments.get_mut(i) {
                a.mark = Some(m.clone());
                marks.insert(a.id.clone(), m);
            }
        }
    }
    store(s, &doc, &generated)?;
    reply(&RenumberReply { doc: doc.to_value()?, marks })
}

// ---------------------------------------------------------------------------------------------
// templates

/// The templates shipped with Triya: the four plain shapes in `triya-vessel/templates/`, then
/// the Plan-2 §5 starting points that are also samples (`samples.rs`); `vessel.template.new`
/// records which one a vessel started from.
pub const TEMPLATES: [(&str, &str); 8] = [
    ("vertical-skirt", include_str!("../templates/vertical-skirt.json")),
    ("vertical-legs", include_str!("../templates/vertical-legs.json")),
    ("horizontal-saddles", include_str!("../templates/horizontal-saddles.json")),
    ("column", include_str!("../templates/column.json")),
    ("jacketed-reactor", include_str!("../samples/jacketed-reactor.json")),
    ("knock-out-drum", include_str!("../samples/knock-out-drum.json")),
    ("air-receiver", include_str!("../samples/air-receiver.json")),
    ("storage-on-lugs", include_str!("../samples/storage-on-lugs.json")),
];

/// A template's document.
pub fn template(id: &str) -> Option<crate::Result<VesselDoc>> {
    TEMPLATES.iter().find(|(t, _)| *t == id).map(|(_, text)| VesselDoc::from_json(text))
}

fn template_info(id: &str, doc: &VesselDoc) -> TemplateInfo {
    let r = resolved(doc).ok();
    let d = doc.elements.iter().find_map(|e| e.diameter_mm).unwrap_or(0.0);
    TemplateInfo {
        id: id.to_string(),
        title: doc.title.clone().unwrap_or_default(),
        description: doc.notes.first().cloned().unwrap_or_default(),
        orientation: format!("{:?}", doc.global.orientation).to_lowercase(),
        diameter_mm: d,
        length_mm: r.and_then(|r| r.tl_to_tl()).unwrap_or(0.0),
    }
}

fn template_list(_s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let _: TemplateListParams = parse("vessel.template.list", p)?;
    let mut templates = Vec::new();
    for (id, _) in TEMPLATES {
        if let Some(Ok(doc)) = template(id) {
            templates.push(template_info(id, &doc));
        }
    }
    reply(&TemplateListReply { templates })
}

/// `doc` resized: every given diameter scaled to `d` (on the same basis), and the cylinders'
/// lengths scaled so the tangent-to-tangent length is `l`. Attachments measured from the datum
/// on a cylinder move with the stretch; those measured from their host keep their offset.
fn resize(cmd: &str, doc: &mut VesselDoc, d: Option<f64>, l: Option<f64>) -> solidcraft_engine::Result<()> {
    if let Some(d) = d {
        let d = finite(cmd, "diameter_mm", d)?;
        if d <= 0.0 {
            return Err(bad(cmd, "`diameter_mm` must be positive"));
        }
        let first = doc.elements.iter().find_map(|e| e.diameter_mm).ok_or_else(|| bad(cmd, "the template gives no diameter"))?;
        let k = d / first;
        for e in &mut doc.elements {
            if let Some(x) = e.diameter_mm.as_mut() {
                *x *= k;
            }
            if let crate::model::ElementKind::Skirt { base_ring: b, .. } = &mut e.kind {
                b.od_mm *= k;
                b.id_mm *= k;
            }
        }
    }
    if let Some(l) = l {
        let l = finite(cmd, "length_mm", l)?;
        let r = resolved(doc)?;
        let now = r.tl_to_tl().ok_or_else(|| bad(cmd, "the template has no tangent lines"))?;
        let cyl: f64 = doc
            .elements
            .iter()
            .filter_map(|e| if let crate::model::ElementKind::Cylinder { length_mm } = e.kind { Some(length_mm) } else { None })
            .sum();
        let target = cyl + (l - now);
        if !(cyl > 0.0 && target > 0.0) {
            return Err(bad(cmd, format!("`length_mm` {l} is shorter than the heads leave room for")));
        }
        let k = target / cyl;
        for e in &mut doc.elements {
            if let crate::model::ElementKind::Cylinder { length_mm } = &mut e.kind {
                *length_mm = (*length_mm * k * 10.0).round() / 10.0;
            }
        }
        for a in &mut doc.attachments {
            // From the datum, or along a cylinder: positions stretch with the length.
            if a.axial.reference == AxialRef::Datum || doc.elements.iter().any(|e| e.id == a.host && e.kind.name() == "cylinder") {
                a.axial.mm = (a.axial.mm * k * 10.0).round() / 10.0;
            }
        }
    }
    Ok(())
}

fn template_new(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.template.new";
    let prm: TemplateNewParams = parse(CMD, p)?;
    if storage::has_vessel(s) && prm.replace != Some(true) {
        return Err(bad(CMD, "the design already has a vessel (replace: true starts over)"));
    }
    let mut doc = template(&prm.template)
        .ok_or_else(|| bad(CMD, format!("no template `{}` (vessel.template.list)", prm.template.chars().take(40).collect::<String>())))??;
    if let Some(id) = &prm.id {
        doc.id = id.clone();
    }
    if let Some(t) = &prm.title {
        doc.title = Some(t.clone());
    }
    if doc.template.is_none() {
        doc.template = Some(crate::model::TemplateOrigin { id: prm.template.clone(), version: 1 });
    }
    resize(CMD, &mut doc, prm.diameter_mm, prm.length_mm)?;
    doc.validate()?;
    let all: Vec<String> = doc.attachments.iter().map(|a| a.id.clone()).collect();
    placeable(CMD, s, &doc, &all)?;
    crate::commands::clear_generated(s)?;
    store(s, &doc, &storage::Generated::default())?;
    reply(&TemplateNewReply { doc: doc.to_value()?, template: prm.template })
}

// ---------------------------------------------------------------------------------------------
// check

fn check(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.check";
    let prm: CheckParams = parse(CMD, p)?;
    let clearance = match prm.clearance_mm {
        Some(c) if c.is_finite() && (0.0..=1e5).contains(&c) => c,
        None => 0.0,
        Some(_) => return Err(bad(CMD, "`clearance_mm` must be 0 … 100000")),
    };
    let seam_clearance = match prm.seam_clearance_mm {
        Some(c) if c.is_finite() && (0.0..=1e5).contains(&c) => c,
        None => 50.0,
        Some(_) => return Err(bad(CMD, "`seam_clearance_mm` must be 0 … 100000")),
    };
    let (mut doc, _) = load(s)?;
    let tables = presets::tables(s)?;
    let (_, mut warnings) = presets::apply(&mut doc, &tables, presets::private_support_tables(s))?;
    let r = crate::eval::resolve_with(&doc, &tables)?;
    warnings.extend(r.warnings.iter().cloned());
    let mut errors = Vec::new();
    let mut nozzles = Vec::new();
    for a in &doc.attachments {
        if matches!(a.kind, AttachmentKind::Nozzle { .. }) {
            match nozzle::resolve(&doc, &r, a, &tables) {
                Ok(g) => nozzles.push(g),
                Err(e) => errors.push(ProblemReply { id: a.id.clone(), error: e.to_string() }),
            }
        }
    }
    let (envelopes, mut not_checked) = shapes::envelopes(&doc, &r, &nozzles, &tables);
    not_checked.retain(|id| !errors.iter().any(|e| &e.id == id));
    let mut pairs = triya_shapes::pairs_within(&envelopes, clearance);
    pairs.retain(|p| !shapes::belong(&doc, &p.a, &p.b));
    pairs.extend(shapes::flanges_near(&nozzles, clearance));
    let (clashes, near): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|p| p.distance <= 1e-6);
    let to_reply = |v: Vec<triya_shapes::Pair>| v.into_iter().map(|p| PairReply { a: p.a, b: p.b, distance_mm: p.distance }).collect::<Vec<_>>();
    let mut seams = shapes::seams(&r);
    let (rings, ring_seams, long_seams, layout_warnings) = shapes::plate_layout(&doc, &r);
    warnings.extend(layout_warnings);
    seams.extend(ring_seams);
    seams.sort_by(|a, b| a.z.total_cmp(&b.z));
    let axis = shapes::axis(doc.global.orientation);
    let ends_near: Vec<EndNearReply> = nozzles
        .iter()
        .filter_map(|g| {
            let t = crate::clear::touches(&doc, &r, doc.attachment(&g.id)?, g, clearance)?;
            Some(EndNearReply {
                id: g.id.clone(),
                part: t.part.code().into(),
                distance_mm: t.distance_mm,
                projection_mm: t.projection_mm,
                text: t.text(&t.element),
                element: t.element,
            })
        })
        .collect();
    let mut seam_near = Vec::new();
    // (a nozzle on a nozzle is on no plate)
    for g in nozzles.iter().filter(|g| doc.element(&g.host).is_some()) {
        for seam in &seams {
            let d = triya_shapes::seam::distance_to_circle(shapes::opening(g), axis, seam.z, seam.r) - shapes::footprint(g);
            if d < seam_clearance {
                seam_near.push(SeamNearReply {
                    id: g.id.clone(),
                    seam: [seam.before.clone(), seam.after.clone()],
                    z_mm: seam.z,
                    distance_mm: d,
                    azimuth_deg: None,
                });
            }
        }
        for seam in &long_seams {
            let (d, z) = shapes::distance_to_long_seam(shapes::opening(g), seam, axis);
            let d = d - shapes::footprint(g);
            if d < seam_clearance {
                seam_near.push(SeamNearReply {
                    id: g.id.clone(),
                    seam: [format!("{}/{}", seam.element, seam.ring), format!("longitudinal {}°", seam.azimuth_deg)],
                    z_mm: z,
                    distance_mm: d,
                    azimuth_deg: Some(seam.azimuth_deg),
                });
            }
        }
    }
    let clashes = to_reply(clashes);
    let near = to_reply(near);
    let ok = clashes.is_empty() && near.is_empty() && seam_near.is_empty() && ends_near.is_empty() && errors.is_empty();
    reply(&CheckReply {
        ok,
        clashes,
        near,
        seams: seams.iter().map(|s| SeamReply { z_mm: s.z, r_mm: s.r, between: [s.before.clone(), s.after.clone()] }).collect(),
        plate_rings: rings
            .iter()
            .map(|p| PlateRingReply {
                element: p.element.clone(),
                ring: p.ring,
                z_from_mm: p.z_from,
                z_to_mm: p.z_to,
                plates: p.plates,
                long_seams_deg: p.seams_deg.clone(),
            })
            .collect(),
        seam_near,
        ends_near,
        errors,
        not_checked,
        warnings,
        clearance_mm: clearance,
        seam_clearance_mm: seam_clearance,
    })
}

// ---------------------------------------------------------------------------------------------
// storage

fn storage_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    const CMD: &str = "vessel.storage";
    let prm: StorageParams = parse(CMD, p)?;
    let to = match prm.to.as_deref() {
        None => storage::Store::PluginData,
        Some(t) => storage::Store::parse(t).ok_or_else(|| bad(CMD, "`to` is plugin_data or metadata"))?,
    };
    let loaded = storage::load(s)?;
    storage::store_in(s, &loaded.doc, &loaded.generated, to)?;
    let bytes = serde_json::to_string(&loaded.doc.to_value()?).map_or(0, |t| t.len());
    reply(&StorageReply {
        store: to.name().into(),
        migrated_from: loaded.migrated_from.map(str::to_string),
        schema: crate::model::SCHEMA.into(),
        bytes,
    })
}

// ---------------------------------------------------------------------------------------------
// specs

/// `vessel.place` as its spec runs it (parameters checked), for the ribbon's button.
pub(crate) fn place_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    solidcraft_engine::schema::run_checked_as(s, p, "vessel.place", place)
}

const PLACE: TypedContract<PlaceParams> = TypedContract::new();
const MOVE: TypedContract<MoveParams> = TypedContract::new();
const COPY: TypedContract<CopyParams> = TypedContract::new();
const PATTERN: TypedContract<PatternParams> = TypedContract::new();
const MIRROR: TypedContract<MirrorParams> = TypedContract::new();
const RENUMBER: TypedContract<RenumberParams> = TypedContract::new();
const TEMPLATE_NEW: TypedContract<TemplateNewParams> = TypedContract::new();
const TEMPLATE_LIST: TypedContract<TemplateListParams> = TypedContract::new();
const CHECK: TypedContract<CheckParams> = TypedContract::new();
const STORAGE: TypedContract<StorageParams> = TypedContract::new();

pub(crate) mod specs {
    use super::*;

    pub const PLACE_SPEC: CommandSpec = CommandSpec::new("vessel.place", "Place by Data", place_cmd)
        .icon("vessel_place")
        .enabled(has_vessel)
        .doc_only()
        .contract(&PLACE)
        .output(output_schema_for::<PlaceReply>)
        .params(
            "kind?: nozzle (default) | saddle | leg | bracket | anchor_chair | stiffening_ring | limpet_coil | lifting_lug | insulation_ring | clip; \
             at?: {host?, axial_mm? (from the datum) | from_host_mm?, angle_deg?} | ray?: {origin: [x,y,z], dir: [x,y,z]} (the first element it \
             meets: a nozzle on a cylinder goes radial there, on a head parallel to the axis at the hit's radius); attachment?: fields laid over \
             the defaults (they win); mark? → doc, id, host, attachment, picked?: {host, kind, axial_mm, from_host_mm, angle_deg, radius_mm, \
             point, normal}. A nozzle that cannot be built there is refused",
        );
    pub const MOVE_SPEC: CommandSpec = CommandSpec::new("vessel.move", "Move", solidcraft_engine::checked!("vessel.move", move_))
        .at(TAB, "MODIFY")
        .icon("vessel_move")
        .enabled(has_vessel)
        .doc_only()
        .contract(&MOVE)
        .output(output_schema_for::<MoveReply>)
        .params(
            "ids: id | [ids]; one of to: {host?, axial_mm? | from_host_mm?, angle_deg?} or ray: {origin, dir} (one attachment), or by: {axial_mm?, \
             angle_deg?} (any number; along its own axial reference) → doc, moved",
        );
    pub const COPY_SPEC: CommandSpec = CommandSpec::new("vessel.copy", "Copy", solidcraft_engine::checked!("vessel.copy", copy))
        .at(TAB, "MODIFY")
        .icon("vessel_copy")
        .enabled(has_vessel)
        .doc_only()
        .contract(&COPY)
        .output(output_schema_for::<CopiesReply>)
        .params("ids: id | [ids]; count?: copies of each (default 1, ≤ 360); by?: {axial_mm?, angle_deg?} between consecutive copies → doc, ids (new; no marks)");
    pub const PATTERN_SPEC: CommandSpec = CommandSpec::new("vessel.pattern", "Pattern", solidcraft_engine::checked!("vessel.pattern", pattern))
        .at(TAB, "MODIFY")
        .icon("vessel_pattern")
        .enabled(has_vessel)
        .doc_only()
        .contract(&PATTERN)
        .output(output_schema_for::<CopiesReply>)
        .params("id; count: instances with the original (2 … 360); angle_step_deg? (default 360/count); axial_step_mm? (default 0) → doc, ids (new)");
    pub const MIRROR_SPEC: CommandSpec = CommandSpec::new("vessel.mirror", "Mirror", solidcraft_engine::checked!("vessel.mirror", mirror))
        .at(TAB, "MODIFY")
        .icon("vessel_mirror")
        .enabled(has_vessel)
        .doc_only()
        .contract(&MIRROR)
        .output(output_schema_for::<CopiesReply>)
        .params(
            "ids: id | [ids]; about: {angle_deg: the plane through the axis at that azimuth} | {axial_mm: the plane square to the axis at that \
             elevation (attachments cross to the element there; a head's go to the head at the other end)}; copy?: bool (default true) → doc, ids",
        );
    pub const RENUMBER_SPEC: CommandSpec = CommandSpec::new("vessel.renumber", "Renumber", solidcraft_engine::checked!("vessel.renumber", renumber))
        .at(TAB, "MODIFY")
        .icon("vessel_renumber")
        .enabled(has_vessel)
        .doc_only()
        .contract(&RENUMBER)
        .output(output_schema_for::<RenumberReply>)
        .params(
            "kind?: nozzle (default; manways get M1, M2, …) | support | detail | all; ids?: only these; prefix?; start? (default 1); order?: \
             elevation (default) | angle | current → doc, marks: {id: mark}. Ids never change; marks other attachments keep are skipped",
        );
    pub const TEMPLATE_NEW_SPEC: CommandSpec =
        CommandSpec::new("vessel.template.new", "New Vessel from Template", solidcraft_engine::checked!("vessel.template.new", template_new))
            .at(TAB, "CREATE")
            .icon("vessel_template_new")
            .doc_only()
            .contract(&TEMPLATE_NEW)
            .output(output_schema_for::<TemplateNewReply>)
            .params(
                "template: vertical-skirt | vertical-legs | horizontal-saddles | column | jacketed-reactor | knock-out-drum | air-receiver | \
                 storage-on-lugs (vessel.template.list); id?; title?; diameter_mm? (every \
                 diameter scales); length_mm? (tangent to tangent: the cylinders stretch); replace?: bool → doc, template",
            );
    pub const TEMPLATE_LIST_SPEC: CommandSpec =
        CommandSpec::new("vessel.template.list", "Vessel Templates", solidcraft_engine::checked!("vessel.template.list", template_list))
            .at(TAB, "CREATE")
            .icon("vessel_template_list")
            .noundo()
            .doc_only()
            .contract(&TEMPLATE_LIST)
            .output(output_schema_for::<TemplateListReply>)
            .params("→ templates: [{id, title, description, orientation, diameter_mm, length_mm}]");
    pub const CHECK_SPEC: CommandSpec = CommandSpec::new("vessel.check", "Check Vessel", solidcraft_engine::checked!("vessel.check", check))
        .at(TAB, "INSPECT")
        .icon("vessel_check")
        .noundo()
        .enabled(has_vessel)
        .doc_only()
        .contract(&CHECK)
        .output(output_schema_for::<CheckReply>)
        .params(
            "clearance_mm? (default 0: clashes only); seam_clearance_mm? (default 50) → ok, clashes: [{a, b, distance_mm}], near, seams: [{z_mm, \
             r_mm, between}] (between elements, and between the plate rings of an element with `plates`), plate_rings: [{element, ring, \
             z_from_mm, z_to_mm, plates, long_seams_deg}], seam_near: [{id, seam, z_mm, distance_mm, azimuth_deg?}] (girth and \
             longitudinal seams), ends_near: [{id, part: flange|bolts|cover|weld_end, element, distance_mm (0: they touch), projection_mm? (what \
             clears it), text}], errors: [{id, error}], not_checked: [ids], warnings. Geometry only, \
             from the analytic envelopes (nozzles, rings, saddles): no design calculations",
        );
    pub const STORAGE_SPEC: CommandSpec =
        CommandSpec::new("vessel.storage", "Vessel Storage", solidcraft_engine::checked!("vessel.storage", storage_cmd))
            .at(TAB, "MODIFY")
            .icon("vessel_storage")
            .enabled(has_vessel)
            .doc_only()
            .contract(&STORAGE)
            .output(output_schema_for::<StorageReply>)
            .params(
                "to?: plugin_data (default: the design's plugin file triya/model.json, kept in .sc containers, no size cap) | metadata (for a plain \
             JSON save; at most 240 KiB) → store, migrated_from, schema, bytes. Also rewrites a beta (0.1) vessel as 1.0",
            );
}
