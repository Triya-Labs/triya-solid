// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The post hook (Plan-2 E1.4, E1.5, E2.4): the bundle's holes at outline and full level
//! ([`crate::bundle::hole_calls`]), components and the bundle's slider ([`crate::assembly`]),
//! then stacked units. Once the vessel engine has built the bottom unit,
//! every one of its bodies except the saddles and the intermediate supports is copied straight up
//! by the stack spacing, once per further unit (`solid.move` with `copy`). The copies are
//! made again on every regeneration (the engine deletes what a post hook made before).

use serde_json::json;
use solidcraft_engine::Session;
use triya_vessel::emit::CommandCall;
use triya_vessel::eval::Resolved;
use triya_vessel::model::VesselDoc;
use triya_vessel::{Result, VesselError};

use crate::model::HxSpec;
use crate::parts::not_stacked;

/// The steps after the build (none for a document that is not an exchanger).
pub fn hook(s: &Session, doc: &VesselDoc, r: &Resolved) -> Result<Vec<CommandCall>> {
    let Some(read) = HxSpec::of(doc) else { return Ok(Vec::new()) };
    let (d, spec) = read.map_err(|e| VesselError::Invalid(e.to_string()))?;
    let hx = spec.resolve(d).map_err(|e| VesselError::Invalid(e.to_string()))?;
    let _ = r;
    // The components list the bodies as they are now (the bottom unit); they are moved in after
    // the copies are made, so the copies stay in the design itself.
    let assembly = crate::assembly::calls(s, doc, &hx)?;
    let mut out = Vec::new();
    let Some((units, spacing)) = hx.stacked else { return Ok(assembly) };
    let skip = not_stacked(doc);
    let bodies: Vec<String> = s
        .model
        .state()
        .bodies
        .iter()
        .map(|b| b.name.clone())
        .filter(|n| n.starts_with("Vessel ") && !skip.iter().any(|p| n.starts_with(p.as_str())))
        .collect();
    if !bodies.is_empty() {
        out.extend((1..units).map(|j| CommandCall {
            id: "solid.move".into(),
            params: json!({"bodies": bodies, "translate": [0.0, 0.0, f64::from(j) * spacing], "copy": true}),
        }));
    }
    out.extend(assembly);
    Ok(out)
}

/// The holes hook, registered before [`hook`] so the holes are cut before stacked units are
/// copied, and on its own so a failed cut costs only the holes (a warning), never the components:
/// the bundle's holes at outline and full level (Plan-2 E2.4) through the tubesheets (stack
/// elements, built after the parts) and the plates.
pub fn holes_hook(s: &Session, doc: &VesselDoc, r: &Resolved) -> Result<Vec<CommandCall>> {
    let Some(read) = HxSpec::of(doc) else { return Ok(Vec::new()) };
    let (d, spec) = read.map_err(|e| VesselError::Invalid(e.to_string()))?;
    let hx = spec.resolve(d).map_err(|e| VesselError::Invalid(e.to_string()))?;
    if hx.lod == crate::bundle::Lod::Envelope {
        return Ok(Vec::new());
    }
    let hx = &hx;
    let b = crate::bundle::resolve(hx, doc, r).map_err(|e| VesselError::Invalid(e.to_string()))?;
    let (mut sheets, mut plates) = (Vec::new(), Vec::new());
    for body in &s.model.state().bodies {
        let Some((id, tail)) = crate::assembly::split(&body.name) else { continue };
        match id {
            crate::compose::ids::TUBESHEET | crate::compose::ids::REAR_TUBESHEET | "TSD" => sheets.push(body.name.clone()),
            "FH" if tail.starts_with("floating tubesheet") => sheets.push(body.name.clone()),
            id if id.trim_start_matches("HX-").starts_with("BF") && crate::bundle::is_bundle_part(id) => plates.push(body.name.clone()),
            _ => {}
        }
    }
    Ok(crate::bundle::hole_calls(&b, &sheets, &plates))
}
