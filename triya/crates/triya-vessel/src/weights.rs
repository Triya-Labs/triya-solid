// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Weights and centres of gravity (Plan-2 G.1, `vessel.weights`): mass and geometry only, no
//! calculation of any code (owner decision 2026-12-01).
//!
//! Every BOM line ([`collect`]) carries its weight (the measured body × the material's density)
//! and its centre of gravity (the body's centre of mass as `inspect.measure` reports it; a joined
//! nozzle's neck by its own metal, at the middle of its neck outside the shell, and its host by
//! what the body has besides: the hole is the host's loss;
//! an exchanger's bundle parts from their layout). The cases ([`cases`]) add them up:
//! - **empty**: every part built;
//! - **operating**: empty + the insulation (`global.insulation_thickness_mm` over the outside of
//!   the pressure envelope, at `global.insulation_density_kg_m3`, default
//!   [`INSULATION_DENSITY`]) + the contents (`design_data.contents`, from the bottom up, each up
//!   to its level; an exchanger's per side);
//! - **test**: empty + water (1000 kg/m³) filling the envelope, less the metal inside it
//!   (internals, an exchanger's tubes and plates), plus the tubes' bores;
//! - **lifting**: empty less the parts fitted after erection (fire-proofing, platforms,
//!   ladders, and `design_data.lifting.exclude`; `include` keeps one);
//! - **bundle** (exchangers): what comes out when the bundle is pulled (the whole bundle of a
//!   fixed-tubesheet unit).
//!
//! Each case also has a handbook weight: the same sum with every part's handbook value (its
//! weight from its dimensions alone, `vessel.bom`'s `handbook_kg`) where it has one. Volumes of
//! liquid are integrated over the resolved inside profile (flat covers and tubesheets are solid
//! and hold none); a horizontal vessel's liquid is the circle segments below the level.

use cad_geom::det::DetMath as _;
use std::collections::BTreeMap;
use std::f64::consts::PI;

use serde_json::{Value, json};
use solidcraft_engine::Session;
use triya_stdlib::FlangeKind;

use crate::bom::{self, Item, Stock};
use crate::commands::sub;
use crate::emit::CommandCall;
use crate::eval::{Resolved, Station};
use crate::ext::BomExtra;
use crate::model::{Attachment, AttachmentKind, ElementKind, NeckType, NozzlePart, Orientation, Side, VesselDoc};
use crate::nozzle::{self, NozzleGeom, PadGeom, V3, vessel_axis};
use crate::{presets, support};

/// Mineral wool with its cladding, a typical figure (kg/m³).
pub const INSULATION_DENSITY: f64 = 130.0;
/// Test water (kg/m³).
pub const WATER: f64 = 1000.0;
/// Attachment kinds fitted after erection: left off the lifting weight by default.
pub const FITTED_AFTER_ERECTION: [&str; 3] = ["fireproofing", "platform", "ladder"];
/// Steps per station for the liquid and insulation integrals.
const STEPS: usize = 400;

/// What `vessel.bom` and `vessel.weights` are made from: the items with their weights and
/// centres of gravity, and what a crate above adds.
pub struct Collected {
    pub doc: VesselDoc,
    pub r: Resolved,
    pub items: Vec<Item>,
    pub warnings: Vec<String>,
    pub extra: Vec<BomExtra>,
    pub nozzles: Vec<NozzleGeom>,
}

/// A body as `inspect.measure` reports it: volume and centre of mass.
type Measured = BTreeMap<String, (f64, Option<V3>)>;

fn point(v: Option<&Value>) -> Option<V3> {
    let v = v?;
    let p = match v {
        Value::Array(a) if a.len() == 3 => [a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?],
        Value::Object(o) => [o.get("x")?.as_f64()?, o.get("y")?.as_f64()?, o.get("z")?.as_f64()?],
        _ => return None,
    };
    p.iter().all(|x| x.is_finite()).then_some(p)
}

fn measure_all(s: &mut Session) -> solidcraft_engine::Result<Measured> {
    let all = sub(s, &CommandCall { id: "inspect.measure".into(), params: json!({}) })?;
    let mut out = Measured::new();
    for b in all.get("bodies").and_then(Value::as_array).into_iter().flatten() {
        if let (Some(n), Some(v)) = (b.get("name").and_then(Value::as_str), b.get("volume_mm3").and_then(Value::as_f64))
            && n.starts_with("Vessel ")
        {
            out.insert(n.to_string(), (v, point(b.get("center_of_mass"))));
        }
    }
    Ok(out)
}

/// Volume-weighted mean of `(volume, point)` pairs; `None` when one has no point or the volume is 0.
fn mean(parts: &[(f64, Option<V3>)]) -> Option<V3> {
    let mut v = 0.0;
    let mut m = [0.0; 3];
    for (vol, c) in parts {
        let c = (*c)?;
        v += vol;
        for k in 0..3 {
            m[k] += vol * c[k];
        }
    }
    (v.abs() > 1e-9).then(|| m.map(|x| x / v))
}

fn json_word<T: serde::Serialize>(x: &T) -> String {
    serde_json::to_value(x).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// A nozzle flange's take-off line: `NPS 6 Cl 150 WN RF B16.5`, `DN 100 PN 16 WN RF EN 1092-1`,
/// `NPS 24 custom SO RF OD 800 x 40`.
pub fn flange_spec(nps: &str, f: &crate::model::NozzleFlange) -> String {
    let kind = if f.kind == FlangeKind::Studding { "STUDDING OUTLET".to_string() } else { f.kind.code().to_uppercase() };
    let tail = match f.dims {
        Some(d) => format!("OD {} x {}", d.od_mm, d.thickness_mm),
        None => nozzle::standard_name(f.standard).to_string(),
    };
    format!("{} {} {kind} {} {tail}", f.size(nps), f.rating(), json_word(&f.facing).to_uppercase()).trim().to_string()
}

fn element_stock(e: &crate::model::Element, st: &Station) -> Stock {
    match &e.kind {
        ElementKind::Head { preset, .. } => Stock::Head {
            spec: format!(
                "{} head ID {:.0} x {} thk, SF {:.0}",
                json_word(preset).replace('_', " "),
                2.0 * st.r_from.max(st.r_to),
                st.thickness,
                match st.profile {
                    crate::eval::Profile::Head { sf, .. } => sf,
                    _ => 0.0,
                }
            ),
        },
        ElementKind::BodyFlange { .. } => match st.detail {
            crate::eval::Detail::Flange(f) => {
                Stock::Flange { spec: format!("body flange ID {:.0}, OD {:.0} x {:.0}, {} bolts", 2.0 * st.r_from, f.od, f.thickness, f.bolt_count) }
            }
            _ => Stock::Other,
        },
        _ => Stock::Plate { thk: st.thickness },
    }
}

/// A measured body less the `shares` of what is joined to it.
fn less(m: Option<(f64, Option<V3>)>, shares: Option<&Vec<(f64, Option<V3>)>>) -> Option<(f64, Option<V3>)> {
    let (v, c) = m?;
    let Some(shares) = shares else { return Some((v, c)) };
    let mut parts = vec![(v, c)];
    parts.extend(shares.iter().map(|(v, c)| (-v, *c)));
    Some((parts.iter().map(|p| p.0).sum(), mean(&parts)))
}

/// The BOM's items with their weights and centres of gravity (regenerate first: a part not built
/// has no measured weight and no centre).
pub fn collect(s: &mut Session) -> solidcraft_engine::Result<Collected> {
    let (mut doc, _) = crate::commands::load(s)?;
    let tables = presets::tables(s)?;
    presets::apply(&mut doc, &tables, presets::private_support_tables(s))?;
    let r = crate::eval::resolve_with(&doc, &tables)?;
    let measured = measure_all(s)?;
    let mut warnings = Vec::new();
    if measured.is_empty() {
        warnings.push("nothing is built: regenerate the vessel first (weights are handbook values only)".to_string());
    }
    let mut used: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let material_of = |m: &Option<String>| m.clone().unwrap_or_else(|| doc.global.default_material.clone());
    let mut items: Vec<Item> = Vec::new();
    // Nozzles first: a joined one's share comes off its host's measured volume (and its moment
    // off the host's).
    let mut joined: BTreeMap<String, Vec<(f64, Option<V3>)>> = BTreeMap::new();
    let mut nozzle_items = Vec::new();
    let mut nozzles = Vec::new();
    // (a nozzle on a nozzle before that one, whose body carries its share)
    let mut in_turn: Vec<&Attachment> = doc.attachments.iter().collect();
    in_turn.sort_by_key(|a| doc.parent_nozzle(a).is_none());
    for a in in_turn {
        let AttachmentKind::Nozzle { nps, schedule, neck_type, flange: fl, .. } = &a.kind else { continue };
        let part = |p: NozzlePart| {
            let material = a.part_material(p).map_or_else(|| doc.global.default_material.clone(), str::to_string);
            let density = bom::density(&material);
            (material, density)
        };
        let g = match nozzle::resolve(&doc, &r, a, &tables) {
            Ok(g) => g,
            Err(e) => {
                warnings.push(format!("nozzle `{}`: {e}", a.id));
                continue;
            }
        };
        let end = g.tip();
        let studding = g.flange.filter(|f| f.kind == FlangeKind::Studding);
        let separate = nozzle::body_name(&g.id, "neck (separate)");
        let host_body = nozzle::body_of_host(&doc, &r, &g.host, &|name| measured.contains_key(name));
        let what = match (&g.fitting, g.hub) {
            _ if studding.is_some() => format!("studding outlet {} OD {} bore {:.1}", g.id, g.neck_od, g.neck_id()),
            (None, Some(_)) => {
                format!(
                    "nozzle {} hub neck {} × {}, pipe {} × {:.2}",
                    g.id,
                    bom::round2(g.neck_od),
                    g.neck_wall,
                    g.pipe_od,
                    (g.pipe_od - g.neck_id()) / 2.0
                )
            }
            _ => match g.oval {
                Some(o) => format!(
                    "nozzle {} elliptical neck {} × {} inside, {} thk",
                    g.id,
                    bom::round2(g.neck_id()),
                    bom::round2(g.neck_id() - 2.0 * o.less),
                    g.neck_wall
                ),
                None => format!("nozzle {} neck {} × {}", g.id, g.neck_od, g.neck_wall),
            },
        };
        let mut rule = "pipe table: π/4·(OD²−ID²)·length";
        // A joined share sits at the middle of the neck outside the shell.
        let share_at = g.frame.at((g.frame.s_outer + g.s_neck_end) / 2.0);
        let apart = measured.contains_key(&separate);
        // What each pad adds to the host, innermost first: (volume, closed form, plate). A nozzle
        // kept apart is drawn without its pads; they weigh the same.
        let mut bare = NozzleGeom { pad: None, extra_pads: Vec::new(), ..g.clone() };
        let of = |g: &NozzleGeom| r.station(&g.host).and_then(|host| nozzle::expected_change(&doc.global, host, g, 64));
        let plates: Vec<PadGeom> = g.pad.iter().chain(&g.extra_pads).copied().collect();
        let built = apart || measured.contains_key(&host_body);
        let mut below = if built && !plates.is_empty() { of(&bare) } else { None };
        let mut pads: Vec<(Option<f64>, f64, PadGeom)> = Vec::new();
        for (k, p) in plates.iter().enumerate() {
            if k == 0 {
                bare.pad = Some(*p);
            } else {
                bare.extra_pads.push(*p);
            }
            let with = if built { of(&bare) } else { None };
            let flat = (g.area(p.od / 2.0) - g.area(g.neck_od / 2.0)).max(0.0) * p.thickness;
            pads.push((with.zip(below).map(|(w, b)| w - b), flat, *p));
            below = with;
        }
        let (mut body, mut basis, mut volume, mut handbook, mut cog) = if let Some((v, c)) = measured.get(&separate) {
            used.insert(separate.clone());
            let own = less(Some((*v, *c)), joined.get(&separate));
            (Some(separate), "measured", own.map(|m| m.0), Some(g.neck_volume(nozzle::separate_from(&g))), own.and_then(|m| m.1))
        } else if built {
            // The neck's own metal, as when it stands apart: the hole it needs is the host's loss.
            let neck = g.neck_volume(nozzle::separate_from(&g));
            let v = neck + pads.iter().filter_map(|p| p.0).sum::<f64>();
            joined.entry(host_body.clone()).or_default().push((v, Some(share_at)));
            (Some(host_body), "computed", Some(neck), None, Some(share_at))
        } else {
            (None, "not built", None, Some(g.neck_volume(g.frame.s_outer)), None)
        };
        // A studding outlet is one piece: its body and its tapped ring.
        let ring = studding.map(|f| (bom::flange_volume(&f, g.neck_id()), nozzle::body_name(&g.id, "flange")));
        if let Some((hb, name)) = &ring {
            let m = measured.get(name).copied();
            if let Some((v, c)) = m {
                used.insert(name.clone());
                cog = mean(&[(volume.unwrap_or(0.0), cog), (v, c)]);
                volume = Some(volume.unwrap_or(0.0) + v);
                body = body.or_else(|| Some(name.clone()));
            } else {
                basis = "not built";
            }
            handbook = handbook.map(|h| h + hb);
            rule = "flange table: body and ring − tapped holes";
        }
        let size = match schedule {
            Some(sch) if g.hub.is_none() => format!("NPS {nps} sch {sch}"),
            _ if *neck_type == NeckType::Rolled => String::new(),
            _ => format!("NPS {nps} {:.2} wall", g.neck_wall),
        };
        let stock = match fl {
            Some(fl) if studding.is_some() => Stock::Flange { spec: flange_spec(nps, fl) },
            // Cut and rolled from plate; a hub neck is a forging, weighed as itself.
            _ if *neck_type == NeckType::Rolled => Stock::Plate { thk: g.neck_wall },
            _ if g.hub.is_some() => Stock::Other,
            _ => Stock::Pipe { od: g.neck_od, wall: g.neck_wall, length: (g.s_neck_end - g.s_start).max(0.0), size: Some(size) },
        };
        let (material, density) = part(NozzlePart::Neck);
        nozzle_items.push(Item {
            id: g.id.clone(),
            body: body.clone(),
            description: what,
            material,
            qty: 1,
            basis,
            volume_mm3: volume,
            handbook_mm3: handbook,
            handbook_rule: Some(rule.into()),
            density,
            cog,
            kind: "nozzle".into(),
            stock,
        });
        let (material, density) = part(NozzlePart::Pad);
        for (v, closed, p) in pads {
            nozzle_items.push(Item {
                id: g.id.clone(),
                body: v.and(body.clone()).filter(|_| !apart),
                description: format!(
                    "nozzle {} pad OD {} × {}{}",
                    g.id,
                    bom::round2(p.od),
                    p.thickness,
                    if p.halves { ", in two halves" } else { "" }
                ),
                material: material.clone(),
                qty: if p.halves { 2 } else { 1 },
                basis: if v.is_some() { "computed" } else { "not built" },
                volume_mm3: v,
                // (a pad joined to a round host is more than its flat ring)
                handbook_mm3: if v.is_some() { None } else { Some(closed) },
                handbook_rule: Some("flat ring: π/4·(OD²−ID²)·t".into()),
                density,
                cog: v.map(|_| g.frame.at(g.frame.s_outer)),
                kind: "nozzle".into(),
                stock: Stock::Plate { thk: p.thickness },
            });
        }
        // The elbow and the run past it.
        for p in crate::bend::parts(&doc.global, &g) {
            let m = less(measured.get(&p.name).copied(), joined.get(&p.name));
            if m.is_some() {
                used.insert(p.name.clone());
            }
            let (material, density) = part(NozzlePart::Neck);
            nozzle_items.push(Item {
                id: g.id.clone(),
                body: m.map(|_| p.name.clone()),
                description: format!("nozzle {} {}", g.id, p.what),
                material,
                qty: 1,
                basis: if m.is_some() { "measured" } else { "not built" },
                volume_mm3: m.map(|m| m.0),
                handbook_mm3: Some(p.volume),
                handbook_rule: Some("closed form".into()),
                density,
                cog: m.and_then(|m| m.1),
                kind: "nozzle".into(),
                stock: match p.stock {
                    Stock::Pipe { length, .. } if *neck_type != NeckType::Rolled => Stock::Pipe {
                        od: g.pipe_od,
                        wall: (g.pipe_od - g.neck_id()) / 2.0,
                        length,
                        size: schedule.as_ref().map(|sch| format!("NPS {nps} sch {sch}")),
                    },
                    Stock::Pipe { wall, .. } => Stock::Plate { thk: wall },
                    other => other,
                },
            });
        }
        if let Some(f) = end.flange.as_ref().filter(|_| studding.is_none()) {
            let name = nozzle::body_name(&g.id, "flange");
            let m = measured.get(&name).copied();
            if m.is_some() {
                used.insert(name.clone());
            }
            let (material, density) = part(NozzlePart::Flange);
            nozzle_items.push(Item {
                id: g.id.clone(),
                body: m.map(|_| name),
                description: format!("flange {} OD {}", f.kind.code(), f.od),
                material,
                qty: 1,
                basis: if m.is_some() { "measured" } else { "not built" },
                volume_mm3: m.map(|m| m.0),
                handbook_mm3: Some(bom::flange_volume(f, end.neck_id())),
                handbook_rule: Some("flange table: ring − holes + RF + hub".into()),
                density,
                cog: m.and_then(|m| m.1),
                kind: "nozzle".into(),
                stock: fl.as_ref().map_or(Stock::Other, |fl| Stock::Flange { spec: flange_spec(nps, fl) }),
            });
        }
        nozzles.push(g);
    }
    let place = |id: &str| doc.attachments.iter().position(|a| a.id == id);
    nozzle_items.sort_by_key(|i| place(&i.id));
    nozzles.sort_by_key(|g| place(&g.id));
    for e in &doc.elements {
        let Some(st) = r.station(&e.id) else { continue };
        let material = material_of(&e.material);
        let density = bom::density(&material);
        let name = format!("Vessel {}", e.id);
        let shares = joined.get(&name).cloned().unwrap_or_default();
        let share: f64 = shares.iter().map(|x| x.0).sum();
        let m = measured.get(&name).copied();
        let v = m.map(|(v, _)| v - share);
        // The host's centre less its nozzles' shares.
        let cog = m.and_then(|(vh, ch)| {
            let mut parts = vec![(vh, ch)];
            parts.extend(shares.iter().map(|(v, c)| (-v, *c)));
            mean(&parts)
        });
        if v.is_some() {
            used.insert(name.clone());
        }
        let holes = crate::outfit::skirt_hole_volume(&doc, &r, st);
        let hb = bom::handbook_volume(e, st).map(|(v, rule)| if holes > 0.0 { (v - holes, "π·D·L·t + base ring − openings") } else { (v, rule) });
        items.push(Item {
            id: e.id.clone(),
            body: v.map(|_| name),
            description: e.description.clone().unwrap_or_else(|| format!("{} {} thk", e.kind.name(), e.thickness_mm)),
            material,
            qty: 1,
            basis: match v {
                None => "not built",
                Some(_) if share > 0.0 => "measured less nozzles",
                Some(_) => "measured",
            },
            volume_mm3: v,
            handbook_mm3: hb.map(|h| h.0),
            handbook_rule: hb.map(|h| h.1.to_string()),
            density,
            cog,
            kind: e.kind.name().into(),
            stock: element_stock(e, st),
        });
    }
    items.extend(nozzle_items);
    for a in doc.attachments.iter().filter(|a| !matches!(a.kind, AttachmentKind::Nozzle { .. })) {
        let material = material_of(&a.material);
        let density = bom::density(&material);
        let g = match support::resolve(&doc, &r, a, &tables) {
            Ok(g) => g,
            Err(e) => {
                warnings.push(format!("attachment `{}`: {e}", a.id));
                continue;
            }
        };
        for p in &g.parts {
            let m = measured.get(&p.name).copied();
            if m.is_some() {
                used.insert(p.name.clone());
            }
            // Fire-proofing is concrete and a demister pad wire mesh, whatever the vessel is.
            let (material, density) = match bom::part_material(&p.what) {
                Some(mat) => (mat.to_string(), bom::density(mat)),
                None => (material.clone(), density),
            };
            items.push(Item {
                id: g.id.clone(),
                body: m.map(|_| p.name.clone()),
                description: p.what.clone(),
                material,
                qty: 1,
                basis: if m.is_some() { "measured" } else { "not built" },
                volume_mm3: m.map(|m| m.0),
                handbook_mm3: Some(p.volume),
                handbook_rule: Some("closed form".into()),
                density,
                cog: m.and_then(|m| m.1),
                kind: a.kind.name().into(),
                stock: p.stock.clone(),
            });
        }
    }
    // Parts a crate above weighs itself (an exchanger's bundle, from its layout).
    let extra = crate::ext::bom(&doc, &r);
    let replaced = |id: &str| extra.iter().any(|x| (x.replaces)(id));
    // Details: gaskets, studs and nuts (a pattern's copies are one line), covers, internals.
    match crate::detail::resolve_all(&doc, &r, &tables, &nozzles) {
        Ok((details, _)) => {
            for g in details.iter().filter(|g| !replaced(&g.id)) {
                let owner = g.id.trim_end_matches("#detail");
                let (material, kind) = doc
                    .attachments
                    .iter()
                    .find(|a| a.id == owner)
                    .map(|a| (material_of(&a.material), a.kind.name()))
                    .or_else(|| doc.elements.iter().find(|e| e.id == owner).map(|e| (material_of(&e.material), e.kind.name())))
                    .unwrap_or_else(|| (doc.global.default_material.clone(), "body"));
                for p in &g.parts {
                    let names: Vec<String> = std::iter::once(p.name.clone()).chain((1..p.copies).map(|i| format!("{} {i}", p.name))).collect();
                    let found: Vec<(f64, Option<V3>)> = names.iter().filter_map(|n| measured.get(n).copied()).collect();
                    for n in &names {
                        used.insert(n.clone());
                    }
                    // Studs and nuts are carbon or alloy steel bolting whatever the vessel is.
                    let bolting = matches!(p.stock, Stock::Stud { .. } | Stock::Nut { .. }) || p.name.contains(" stud") || p.name.contains(" nut");
                    let cover = p.name.ends_with(" cover").then(|| doc.attachments.iter().find(|a| a.id == owner)).flatten();
                    let material = match cover.and_then(|a| a.part_material(NozzlePart::Cover)) {
                        _ if bolting => "bolting steel".to_string(),
                        Some(m) => m.to_string(),
                        None => material.clone(),
                    };
                    let density = bom::density(&material);
                    let all = found.len() == names.len();
                    let stock = if p.name.ends_with(" gasket") { Stock::Gasket } else { p.stock.clone() };
                    items.push(Item {
                        id: owner.to_string(),
                        body: found.first().map(|_| p.name.clone()),
                        description: p.what.clone(),
                        material,
                        qty: p.copies.max(1),
                        basis: if all {
                            "measured"
                        } else if found.is_empty() {
                            "not built"
                        } else {
                            "measured (some copies missing)"
                        },
                        volume_mm3: (!found.is_empty()).then(|| found.iter().map(|f| f.0).sum()),
                        handbook_mm3: Some(p.volume * f64::from(p.copies.max(1))),
                        handbook_rule: Some("closed form".into()),
                        density,
                        cog: if found.is_empty() { None } else { mean(&found) },
                        kind: kind.into(),
                        stock,
                    });
                }
            }
        }
        Err(e) => warnings.push(format!("details: {e}")),
    }
    for x in extra.iter() {
        items.extend(x.items.iter().cloned());
    }
    // Anything else the vessel built (a fallback body) still weighs.
    let default_density = bom::density(&doc.global.default_material);
    for (name, (v, c)) in &measured {
        let part = name.trim_start_matches("Vessel ").split([' ', '#']).next().unwrap_or("");
        if !used.contains(name) && !replaced(part) {
            if doc.elements.iter().any(|e| format!("Vessel {}", e.id) == *name) {
                continue;
            }
            let id = name.trim_start_matches("Vessel ").split(' ').next().unwrap_or("").to_string();
            let kind = doc.attachments.iter().find(|a| a.id == id).map_or("body", |a| a.kind.name());
            items.push(Item {
                id,
                body: Some(name.clone()),
                description: name.trim_start_matches("Vessel ").to_string(),
                material: doc.global.default_material.clone(),
                qty: 1,
                basis: "measured",
                volume_mm3: Some(*v),
                handbook_mm3: None,
                handbook_rule: None,
                density: default_density,
                cog: *c,
                kind: kind.into(),
                stock: Stock::Other,
            });
        }
    }
    Ok(Collected { doc, r, items, warnings, extra, nozzles })
}

// ---------------------------------------------------------------------------------------------
// Sums

/// Mass and moment.
#[derive(Clone, Copy, Debug, Default)]
struct Acc {
    kg: f64,
    handbook_kg: f64,
    /// Mass with a known centre and its moment.
    placed: f64,
    moment: [f64; 3],
}

impl Acc {
    fn add(&mut self, kg: f64, handbook_kg: f64, at: Option<V3>) {
        if !(kg.is_finite() && handbook_kg.is_finite()) {
            return;
        }
        self.kg += kg;
        self.handbook_kg += handbook_kg;
        if let Some(c) = at {
            self.placed += kg;
            for (m, x) in self.moment.iter_mut().zip(c) {
                *m += kg * x;
            }
        }
    }

    fn cog(&self) -> Option<V3> {
        (self.placed.abs() > 1e-9).then(|| self.moment.map(|m| m / self.placed))
    }
}

/// One weight case.
#[derive(Clone, Debug)]
pub struct Case {
    pub name: &'static str,
    pub weight_kg: f64,
    pub handbook_kg: f64,
    pub cog: Option<V3>,
    /// Weight whose centre is unknown (parts not built): left out of the centre.
    pub unplaced_kg: f64,
    /// What it is made of: (label, kg).
    pub parts: Vec<(String, f64)>,
    /// Attachment ids it leaves out (lifting).
    pub left_off: Vec<String>,
}

/// A liquid in the vessel.
#[derive(Clone, Debug)]
pub struct Liquid {
    pub name: String,
    pub side: Option<Side>,
    pub level_mm: Option<f64>,
    pub volume_mm3: f64,
    pub kg: f64,
    pub cog: Option<V3>,
}

/// Every case, with the liquids and the insulation behind them.
#[derive(Clone, Debug, Default)]
pub struct Weights {
    pub cases: Vec<Case>,
    /// Test water (mm³).
    pub water_mm3: f64,
    pub contents: Vec<Liquid>,
    /// (outside area mm², volume mm³, kg, density, centre).
    pub insulation: Option<(f64, f64, f64, f64, Option<V3>)>,
    pub warnings: Vec<String>,
}

impl Weights {
    pub fn case(&self, name: &str) -> Option<&Case> {
        self.cases.iter().find(|c| c.name == name)
    }
}

fn on_axis(o: Orientation, z: f64) -> V3 {
    let a = vessel_axis(o);
    a.map(|x| x * z)
}

/// The stations whose inside holds liquid: the pressure envelope less flat covers and
/// tubesheets (solid plates).
fn wetted(s: &Station) -> bool {
    s.envelope && s.kind != "flat_cover" && s.length() > 0.0
}

/// Liquid in `stations` below `level` (a vertical vessel: up to axial `level`; horizontal: up to
/// height `level` above the axis; `None`: full) → (volume mm³, centre).
fn liquid_below<'a>(r: &Resolved, stations: impl Iterator<Item = &'a Station>, level: Option<f64>) -> (f64, Option<V3>) {
    let vertical = r.orientation == Orientation::Vertical;
    let (mut vol, mut mz, mut my) = (0.0, 0.0, 0.0);
    for s in stations {
        // A vertical vessel's level cuts the station: integrate up to it (a step inside the
        // range would cost Simpson's rule its accuracy).
        let top = match (vertical, level) {
            (true, Some(l)) => l.min(s.z_from + s.length()),
            _ => s.z_from + s.length(),
        };
        if top <= s.z_from {
            continue;
        }
        let h = (top - s.z_from) / STEPS as f64;
        // Simpson's rule on the slice area and its moments.
        for i in 0..=STEPS {
            let z = s.z_from + h * i as f64;
            let w = if i == 0 || i == STEPS {
                1.0
            } else if i % 2 == 1 {
                4.0
            } else {
                2.0
            } * h
                / 3.0;
            let rr = s.radius_at(z).unwrap_or(0.0).max(0.0);
            let (a, y) = if vertical { (PI * rr * rr, 0.0) } else { segment_below(rr, level.unwrap_or(f64::INFINITY)) };
            vol += w * a;
            mz += w * a * z;
            my += w * a * y;
        }
    }
    if vol <= 0.0 {
        return (0.0, None);
    }
    let (z, y) = (mz / vol, my / vol);
    let mut c = on_axis(r.orientation, z);
    if !vertical {
        // Horizontal vessels lie along +X; up is +Z.
        c[2] += y;
    }
    (vol, Some(c))
}

/// A circle of radius `r` about the axis, cut by the horizontal line `h` above the axis: the area
/// below the line and its centroid's height.
fn segment_below(r: f64, h: f64) -> (f64, f64) {
    if r <= 0.0 || h <= -r {
        return (0.0, 0.0);
    }
    if h >= r {
        return (PI * r * r, 0.0);
    }
    let c = (r * r - h * h).max(0.0).sqrt();
    let a = r * r * (-h / r).det_acos() + h * c;
    if a <= 0.0 {
        return (0.0, 0.0);
    }
    (a, -2.0 / 3.0 * c * c * c / a)
}

/// The insulation over the pressure envelope: (outside area mm², volume mm³, centre).
fn insulation(r: &Resolved, thk: f64) -> (f64, f64, Option<V3>) {
    let (mut area, mut vol, mut mz) = (0.0, 0.0, 0.0);
    for s in r.stations.iter().filter(|s| s.envelope && s.length() > 0.0) {
        let h = s.length() / STEPS as f64;
        let ro = |z: f64| s.radius_at(z).unwrap_or(0.0).max(0.0) + s.thickness;
        let mut prev = (s.z_from, ro(s.z_from));
        for i in 1..=STEPS {
            let z = s.z_from + h * i as f64;
            let cur = (z, ro(z));
            // A frustum's side, and the shell of insulation on it.
            let slant = (cur.0 - prev.0).det_hypot(cur.1 - prev.1);
            let r_mid = (cur.1 + prev.1) / 2.0;
            let da = 2.0 * PI * r_mid * slant;
            let dv = 2.0 * PI * (r_mid + thk / 2.0) * slant * thk;
            area += da;
            vol += dv;
            mz += dv * (cur.0 + prev.0) / 2.0;
            prev = cur;
        }
    }
    let c = (vol > 0.0).then(|| on_axis(r.orientation, mz / vol));
    (area, vol, c)
}

/// The weight cases of what [`collect`] found.
pub fn cases(c: &Collected) -> Weights {
    let (doc, r) = (&c.doc, &c.r);
    let mut w = Weights::default();
    let kg_of = |it: &Item| it.weight_kg();
    let hb_of = |it: &Item| it.handbook_kg().or_else(|| it.weight_kg());
    // Empty: every part weighed from its body.
    let mut empty = Acc::default();
    let mut unplaced = 0.0;
    for it in &c.items {
        if let Some(kg) = kg_of(it) {
            empty.add(kg, hb_of(it).unwrap_or(kg), it.cog);
            if it.cog.is_none() {
                unplaced += kg;
            }
        }
    }
    let not_built = c.items.iter().filter(|it| it.weight_kg().is_none()).count();
    if not_built > 0 {
        w.warnings.push(format!("{not_built} BOM lines are not built and weigh nothing here (regenerate the vessel)"));
    }
    if unplaced > 0.0 {
        w.warnings.push(format!("{unplaced:.1} kg has no measured centre and is left out of the centres of gravity"));
    }
    let side_of = |s: &Station| -> Option<Side> { c.extra.iter().find_map(|x| x.side_of.as_ref()).map_or(Some(Side::Shell), |f| f(&s.id)) };
    let side_volumes: Vec<(Side, f64, f64)> = c.extra.iter().flat_map(|x| x.side_volumes.iter().copied()).collect();
    let exchanger = c.extra.iter().any(|x| x.side_of.is_some());
    // Metal inside the vessel that displaces liquid: internals (their measured or handbook volume).
    let internals: Vec<(f64, Option<V3>)> = c
        .items
        .iter()
        .filter(|it| doc.attachments.iter().any(|a| a.id == it.id && a.kind.is_internal()))
        .filter_map(|it| Some((it.volume_mm3.or(it.handbook_mm3)?, it.cog)))
        .collect();
    let axial = |p: V3| -> f64 { nozzle::dot(p, vessel_axis(r.orientation)) };
    // Test: the whole inside full of water.
    let (inside, inside_at) = liquid_below(r, r.stations.iter().filter(|s| wetted(s)), None);
    let mut water = vec![(inside, inside_at)];
    for (_, v, z) in &side_volumes {
        water.push((*v, Some(on_axis(r.orientation, *z))));
    }
    for (v, at) in &internals {
        water.push((-v, *at));
    }
    let water_vol: f64 = water.iter().map(|x| x.0).sum::<f64>().max(0.0);
    w.water_mm3 = water_vol;
    let water_kg = water_vol * 1e-9 * WATER;
    let mut test = empty;
    test.add(water_kg, water_kg, mean(&water));
    // Operating: insulation and contents.
    let mut operating = empty;
    let mut op_parts = vec![("metal".to_string(), empty.kg)];
    let t_ins = doc.global.insulation_thickness_mm;
    if t_ins > 0.0 {
        let rho = doc.global.insulation_density_kg_m3.unwrap_or(INSULATION_DENSITY);
        let (area, vol, at) = insulation(r, t_ins);
        let kg = vol * 1e-9 * rho;
        operating.add(kg, kg, at);
        op_parts.push(("insulation".into(), kg));
        w.insulation = Some((area, vol, kg, rho, at));
    }
    // Contents, grouped by side; each fills from the one below to its own level.
    let mut groups: BTreeMap<u8, Vec<&crate::model::Contents>> = BTreeMap::new();
    for k in &doc.design_data.contents {
        let key = match (exchanger, k.side) {
            (true, Some(Side::Shell)) => 1,
            (true, Some(Side::Tube)) => 2,
            _ => 0,
        };
        groups.entry(key).or_default().push(k);
    }
    if !exchanger && doc.design_data.contents.iter().any(|k| k.side.is_some()) {
        w.warnings.push("contents: `side` is for exchangers; on this vessel each fills the whole inside".into());
    }
    // A horizontal vessel's level is read from the inside bottom of its largest shell.
    let r_max = r.stations.iter().filter(|s| wetted(s)).map(|s| s.r_from.max(s.r_to)).fold(0.0, f64::max);
    let to_level = |l: Option<f64>| -> Option<f64> { l.map(|l| if r.orientation == Orientation::Vertical { l } else { l - r_max }) };
    for (key, mut list) in groups {
        list.sort_by(|a, b| a.level_mm.unwrap_or(f64::INFINITY).total_cmp(&b.level_mm.unwrap_or(f64::INFINITY)));
        let side = match key {
            1 => Some(Side::Shell),
            2 => Some(Side::Tube),
            _ => None,
        };
        let in_group = |s: &&Station| wetted(s) && (side.is_none() || side_of(s) == side);
        let full = liquid_below(r, r.stations.iter().filter(in_group), None).0;
        let extra: Vec<(f64, f64)> = side_volumes.iter().filter(|(sd, _, _)| side.is_none() || Some(*sd) == side).map(|(_, v, z)| (*v, *z)).collect();
        // Liquid below a level: the stations' part, the side's extra volumes in proportion,
        // less the internals below it.
        let below = |level: Option<f64>| -> (f64, Option<V3>) {
            let (v, at) = liquid_below(r, r.stations.iter().filter(in_group), to_level(level));
            let frac = if full > 0.0 { v / full } else { 0.0 };
            let mut parts = vec![(v, at)];
            parts.extend(extra.iter().map(|(ev, z)| (ev * frac, Some(on_axis(r.orientation, *z)))));
            if side != Some(Side::Tube) {
                for (iv, at) in &internals {
                    let under = match (level, at) {
                        (None, _) => true,
                        (Some(l), Some(p)) if r.orientation == Orientation::Vertical => axial(*p) <= l,
                        (Some(l), Some(p)) => p[2] <= l - r_max,
                        _ => false,
                    };
                    if under {
                        parts.push((-iv, *at));
                    }
                }
            }
            let vol = parts.iter().map(|x| x.0).sum::<f64>().max(0.0);
            (vol, mean(&parts))
        };
        let mut prev: Option<(f64, Option<V3>)> = None;
        for k in list {
            let (v, at) = below(k.level_mm);
            let (v0, at0) = prev.unwrap_or((0.0, None));
            let vol = (v - v0).max(0.0);
            let cog = if v0 > 0.0 { mean(&[(v, at), (-v0, at0)]) } else { at };
            let kg = vol * 1e-9 * k.density_kg_m3;
            operating.add(kg, kg, cog);
            let name = k.name.clone().unwrap_or_else(|| "contents".into());
            op_parts.push((name.clone(), kg));
            w.contents.push(Liquid { name, side: k.side.filter(|_| exchanger), level_mm: k.level_mm, volume_mm3: vol, kg, cog });
            prev = Some((v, at));
        }
    }
    // Lifting: less what is fitted after erection.
    let lifting_cfg = doc.design_data.lifting.clone().unwrap_or_default();
    let left_off = |it: &Item| -> bool {
        let id = it.id.as_str();
        if lifting_cfg.include.iter().any(|x| x == id) {
            return false;
        }
        lifting_cfg.exclude.iter().any(|x| x == id) || FITTED_AFTER_ERECTION.contains(&it.kind.as_str())
    };
    let mut lifting = Acc::default();
    let mut lifted_off: Vec<String> = Vec::new();
    for it in &c.items {
        let Some(kg) = kg_of(it) else { continue };
        if left_off(it) {
            if !lifted_off.contains(&it.id) {
                lifted_off.push(it.id.clone());
            }
            continue;
        }
        lifting.add(kg, hb_of(it).unwrap_or(kg), it.cog);
    }
    let case = |name: &'static str, a: &Acc, parts: Vec<(String, f64)>, left: Vec<String>| Case {
        name,
        weight_kg: a.kg,
        handbook_kg: a.handbook_kg,
        cog: a.cog(),
        unplaced_kg: a.kg - a.placed,
        parts,
        left_off: left,
    };
    w.cases.push(case("empty", &empty, vec![("metal".into(), empty.kg)], Vec::new()));
    w.cases.push(case("operating", &operating, op_parts, Vec::new()));
    w.cases.push(case("test", &test, vec![("metal".into(), empty.kg), ("water".into(), water_kg)], Vec::new()));
    w.cases.push(case("lifting", &lifting, vec![("metal".into(), lifting.kg)], lifted_off));
    // Bundle: what a crate above says comes out with it.
    if let Some(is_bundle) = c.extra.iter().find_map(|x| x.bundle.as_ref()) {
        let mut b = Acc::default();
        for it in c.items.iter().filter(|it| is_bundle(it)) {
            if let Some(kg) = kg_of(it) {
                b.add(kg, hb_of(it).unwrap_or(kg), it.cog);
            }
        }
        w.cases.push(case("bundle", &b, vec![("metal".into(), b.kg)], Vec::new()));
    }
    w
}

fn cog_json(r: &Resolved, c: Option<V3>) -> Value {
    let Some(c) = c else { return json!({"cog_mm": null}) };
    let axis = vessel_axis(r.orientation);
    let (axial, offset) = match r.orientation {
        Orientation::Vertical => (c[2], [c[0], c[1]]),
        Orientation::Horizontal => (nozzle::dot(c, axis), [c[1], c[2]]),
    };
    json!({"cog_mm": c.map(bom::round2), "cog_axial_mm": bom::round2(axial), "cog_offset_mm": offset.map(bom::round2)})
}

/// `vessel.weights`.
pub(crate) fn weights_cmd(s: &mut Session, p: &Value) -> solidcraft_engine::Result<Value> {
    let cmd = "vessel.weights";
    if let Some(v) = p.get("items")
        && !v.is_boolean()
    {
        return Err(solidcraft_engine::params::bad(cmd, "`items` is true or false"));
    }
    let with_items = p.get("items").and_then(Value::as_bool).unwrap_or(false);
    let c = collect(s)?;
    let w = cases(&c);
    let r = &c.r;
    let cases: Vec<Value> = w
        .cases
        .iter()
        .map(|k| {
            let mut v = json!({
                "case": k.name, "weight_kg": bom::round2(k.weight_kg), "handbook_kg": bom::round2(k.handbook_kg),
                "delta_pct": if k.handbook_kg > 0.0 { json!(bom::round2((k.weight_kg / k.handbook_kg - 1.0) * 100.0)) } else { Value::Null },
                "unplaced_kg": bom::round2(k.unplaced_kg),
                "parts": k.parts.iter().map(|(n, kg)| json!({"what": n, "kg": bom::round2(*kg)})).collect::<Vec<_>>(),
            });
            if let (Some(o), Value::Object(cg)) = (v.as_object_mut(), cog_json(r, k.cog)) {
                o.extend(cg);
            }
            if !k.left_off.is_empty() {
                v["left_off"] = json!(k.left_off);
            }
            v
        })
        .collect();
    let contents: Vec<Value> = w
        .contents
        .iter()
        .map(|l| {
            let mut v = json!({"name": l.name, "side": l.side, "level_mm": l.level_mm, "volume_m3": (l.volume_mm3 * 1e-9 * 1e4).round() / 1e4,
                "kg": bom::round2(l.kg)});
            if let (Some(o), Value::Object(cg)) = (v.as_object_mut(), cog_json(r, l.cog)) {
                o.extend(cg);
            }
            v
        })
        .collect();
    let insulation = w.insulation.map_or(Value::Null, |(area, vol, kg, rho, at)| {
        let mut v = json!({"thickness_mm": c.doc.global.insulation_thickness_mm, "density_kg_m3": rho, "area_m2": bom::round2(area * 1e-6),
            "volume_m3": (vol * 1e-9 * 1e4).round() / 1e4, "kg": bom::round2(kg)});
        if let (Some(o), Value::Object(cg)) = (v.as_object_mut(), cog_json(r, at)) {
            o.extend(cg);
        }
        v
    });
    let mut warnings = c.warnings.clone();
    warnings.extend(w.warnings.clone());
    let mut out = json!({
        "cases": cases,
        "water_m3": (w.water_mm3 * 1e-9 * 1e4).round() / 1e4,
        "contents": contents,
        "insulation": insulation,
        "datum": "axial positions from the vessel's datum, as the drawing's elevations",
        "warnings": warnings,
    });
    if with_items {
        out["items"] = json!(c.items.iter().enumerate().map(|(i, it)| it.to_json(i + 1)).collect::<Vec<_>>());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_segments() {
        let (a, y) = segment_below(1.0, 0.0);
        assert!((a - PI / 2.0).abs() < 1e-12);
        assert!((y + 4.0 / (3.0 * PI)).abs() < 1e-12, "{y}");
        assert_eq!(segment_below(1.0, 2.0), (PI, 0.0));
        assert_eq!(segment_below(1.0, -1.0), (0.0, 0.0));
        let (a, _) = segment_below(2.0, 1.0);
        let full = PI * 4.0;
        let (b, _) = segment_below(2.0, -1.0);
        assert!((a + b - full).abs() < 1e-9);
    }

    #[test]
    fn means() {
        assert_eq!(mean(&[(1.0, Some([0.0, 0.0, 0.0])), (1.0, Some([2.0, 0.0, 0.0]))]), Some([1.0, 0.0, 0.0]));
        assert_eq!(mean(&[(1.0, None)]), None);
        assert_eq!(point(Some(&json!([1, 2, 3]))), Some([1.0, 2.0, 3.0]));
        assert_eq!(point(Some(&json!({"x": 1, "y": 2, "z": 3}))), Some([1.0, 2.0, 3.0]));
        assert_eq!(point(Some(&json!("x"))), None);
    }
}
