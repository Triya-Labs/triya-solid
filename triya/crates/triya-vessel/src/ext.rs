// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Extension hooks: how a crate above this one (`triya-hx`, Plan-2 E1) adds parts to a vessel
//! without this crate knowing it (a dependency the other way would be a Cargo cycle).
//!
//! - A **parts hook** returns more [`SupportGeom`]s for a document: separate bodies with their
//!   closed-form volumes (an exchanger's tubesheets, bundle and floating head). They join the
//!   supports and details everywhere those go (`vessel.regenerate` builds and measures them,
//!   `vessel.bom` and `vessel.inspect` list them), with the same incremental fingerprints.
//! - An **element hook** returns commands run right after a shell element is built (an exchanger's
//!   tubesheets are drilled). They belong to the element: they run again only when they or the
//!   element change. Tried on a copy, so a failure is a warning and the element stays as it was.
//! - A **post hook** returns commands run after everything else in `vessel.regenerate` (an
//!   exchanger's stacked units copy the built bodies). What they make is deleted at the start of
//!   the next regeneration and made again; a failure is a warning, never an error.
//! - A **BOM hook** weighs parts a crate above builds at a changing level of detail (an
//!   exchanger's tubes, from their layout, whatever is built): its lines go into `vessel.bom`, and
//!   the parts it names are not weighed from their bodies.
//!
//! Hooks are registered once at startup by the app (`triya_hx::register`), by name: a second
//! registration under the same name replaces the first, so registering twice is harmless.

use std::sync::RwLock;

use solidcraft_engine::Session;
use triya_stdlib::TableSet;

use crate::Result;
use crate::emit::CommandCall;
use crate::eval::{Resolved, Station};
use crate::model::VesselDoc;
use crate::support::SupportGeom;

/// More parts for `doc` (none when it is not the hook's kind of document) and warnings for
/// parts not built yet.
pub type PartsHook = fn(&VesselDoc, &Resolved, &TableSet) -> Result<(Vec<SupportGeom>, Vec<String>)>;

/// Commands to run once the shell element at a station is built (none for most).
pub type ElementHook = fn(&VesselDoc, &Resolved, &Station) -> Result<Vec<CommandCall>>;

/// Commands to run once everything is built (`s` as it then is).
pub type PostHook = fn(&Session, &VesselDoc, &Resolved) -> Result<Vec<CommandCall>>;

/// BOM lines weighed by a crate above, and which part ids (`TB`, `HX-BF2`) they replace; for an
/// exchanger also what its weights need (Plan-2 G.1).
pub struct BomExtra {
    pub items: Vec<crate::bom::Item>,
    pub replaces: fn(&str) -> bool,
    /// Which BOM lines come out with the bundle (the `bundle` weight case); `None`: no bundle.
    pub bundle: Option<Box<dyn Fn(&crate::bom::Item) -> bool>>,
    /// The side an envelope station's inside is on (`None`: it holds no liquid).
    pub side_of: Option<Box<dyn Fn(&str) -> Option<crate::model::Side>>>,
    /// Liquid volumes the stations do not show, by side: (side, mm³, axial centre) — the tubes'
    /// bores (+, tube side), the bundle's metal in the shell (−, shell side).
    pub side_volumes: Vec<(crate::model::Side, f64, f64)>,
}

/// The BOM lines for `doc` (`None` when it is not the hook's kind of document).
pub type BomHook = fn(&VesselDoc, &Resolved) -> Option<BomExtra>;

static PARTS: RwLock<Vec<(&'static str, PartsHook)>> = RwLock::new(Vec::new());
static BOM: RwLock<Vec<(&'static str, BomHook)>> = RwLock::new(Vec::new());
static ELEMENT: RwLock<Vec<(&'static str, ElementHook)>> = RwLock::new(Vec::new());
static POST: RwLock<Vec<(&'static str, PostHook)>> = RwLock::new(Vec::new());

fn put<T: Copy>(list: &RwLock<Vec<(&'static str, T)>>, name: &'static str, hook: T) {
    let mut l = match list.write() {
        Ok(l) => l,
        Err(poisoned) => poisoned.into_inner(),
    };
    match l.iter_mut().find(|(n, _)| *n == name) {
        Some(slot) => slot.1 = hook,
        None => l.push((name, hook)),
    }
}

fn all<T: Copy>(list: &RwLock<Vec<(&'static str, T)>>) -> Vec<T> {
    match list.read() {
        Ok(l) => l.iter().map(|(_, h)| *h).collect(),
        Err(poisoned) => poisoned.into_inner().iter().map(|(_, h)| *h).collect(),
    }
}

/// Register (or replace) the parts hook `name`.
pub fn register_parts(name: &'static str, hook: PartsHook) {
    put(&PARTS, name, hook);
}

/// Register (or replace) the element hook `name`.
pub fn register_element(name: &'static str, hook: ElementHook) {
    put(&ELEMENT, name, hook);
}

/// Register (or replace) the post hook `name`.
pub fn register_post(name: &'static str, hook: PostHook) {
    put(&POST, name, hook);
}

/// Register (or replace) the BOM hook `name`.
pub fn register_bom(name: &'static str, hook: BomHook) {
    put(&BOM, name, hook);
}

/// Every registered BOM hook's lines for `doc`.
pub(crate) fn bom(doc: &VesselDoc, r: &Resolved) -> Vec<BomExtra> {
    all(&BOM).into_iter().filter_map(|hook| hook(doc, r)).collect()
}

/// Every registered hook's parts for `doc`.
pub(crate) fn parts(doc: &VesselDoc, r: &Resolved, tables: &TableSet) -> Result<(Vec<SupportGeom>, Vec<String>)> {
    let (mut out, mut pending) = (Vec::new(), Vec::new());
    for hook in all(&PARTS) {
        let (g, p) = hook(doc, r, tables)?;
        out.extend(g);
        pending.extend(p);
    }
    Ok((out, pending))
}

/// Every registered element hook's commands for the element at `st`.
pub(crate) fn element(doc: &VesselDoc, r: &Resolved, st: &Station) -> Result<Vec<CommandCall>> {
    let mut out = Vec::new();
    for hook in all(&ELEMENT) {
        out.extend(hook(doc, r, st)?);
    }
    Ok(out)
}

/// Every registered post hook's commands, each hook's list on its own (a failing hook costs
/// only its own commands).
pub(crate) fn post(s: &Session, doc: &VesselDoc, r: &Resolved) -> Vec<Result<Vec<CommandCall>>> {
    all(&POST).into_iter().map(|hook| hook(s, doc, r)).collect()
}
