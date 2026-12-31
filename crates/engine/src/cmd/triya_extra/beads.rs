// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Modified by Triya Solid: weld beads a crate *above* the engine draws, beside the beads of the
//! design's own welds (`Session::with_weld_beads`).
//!
//! The overlay knows its vessel's joints exactly and works their beads out as plain triangles in
//! milliseconds; a weld made with `weld.create` would be solved again each time the design opens, in
//! place in the browser. Its source returns those triangles; this module makes display bodies of
//! them and adds them to the world the view (and `view.snapshot`) draws. Like upstream's beads they
//! are in no model state: not in the Browser, mass properties, the parts list or an export.
//!
//! A bead goes where its host body stands (a component's placement, a Move) and is drawn while every
//! host is shown. Nothing here fails: a bead whose triangles make no body is left out.

use std::sync::{Arc, Mutex, RwLock, Weak};

use solidcraft_doc::{ModelBody, ModelState, apply_point, apply_vector};
use solidcraft_kernel::api::record::Vec3;

use crate::Session;

/// What every bead's name starts with ([`is_bead`]).
pub const PREFIX: &str = "Weld bead ";

/// One bead, in the coordinates its hosts are built in (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Bead {
    /// [`PREFIX`] and what it joins.
    pub name: String,
    /// The bodies it joins, by the names they were built under: it follows the first and is drawn
    /// while all of them are shown.
    pub hosts: Vec<String>,
    pub positions: Vec<[f64; 3]>,
    /// Corners into `positions`, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The sides between those triangles, corners into `positions`: all marked as inside a face, so
    /// that none is drawn (from further away the two dark lines along a bead's toes hid the bead
    /// between them).
    pub sides: Vec<[u32; 2]>,
    /// A shading normal for each corner of each triangle.
    pub normals: Vec<[[f64; 3]; 3]>,
}

/// The beads of a design (none when it is not the source's kind of design). Asked several times a
/// frame, so it returns the same list while nothing it reads changed.
pub type Source = fn(&Session) -> Arc<Vec<Bead>>;

static SOURCE: RwLock<Option<Source>> = RwLock::new(None);

/// Worlds kept with their beads: the few the open designs' views draw in turn.
const KEPT: usize = 4;

/// A world with its beads added.
struct Shown {
    world: Weak<ModelState>,
    beads: Arc<Vec<Bead>>,
    /// Which beads are drawn, by index.
    live: Vec<usize>,
    /// Every bead of `beads` on this world, by its index.
    bodies: Vec<(usize, ModelBody)>,
    shown: Arc<ModelState>,
}

static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());

/// Set the source of beads (an app does it once, at startup).
pub fn register(source: Source) {
    if let Ok(mut slot) = SOURCE.write() {
        *slot = Some(source);
    }
}

/// Whether body `name` of the drawn world is one of these beads: drawn, never picked.
pub fn is_bead(s: &Session, name: &str) -> bool {
    name.starts_with(PREFIX) && s.model.state().body(name).is_none()
}

/// `world` with the source's beads added after its bodies.
pub(crate) fn add(s: &Session, world: Arc<ModelState>) -> Arc<ModelState> {
    let Some(source) = SOURCE.read().ok().and_then(|slot| *slot) else { return world };
    let beads = source(s);
    let Ok(mut held) = SHOWN.lock() else { return world };
    held.retain(|h| h.world.strong_count() > 0);
    if beads.is_empty() {
        return world;
    }
    let same = |h: &Shown| Arc::ptr_eq(&h.beads, &beads) && h.world.upgrade().is_some_and(|w| Arc::ptr_eq(&w, &world));
    let live = drawn(s, &world, &beads);
    let at = held.iter().position(same);
    if let Some(h) = at.and_then(|i| held.get(i)).filter(|h| h.live == live) {
        return h.shown.clone();
    }
    // Only what is hidden changed: the same bodies, chosen again.
    let bodies = match at {
        Some(i) => held.remove(i).bodies,
        None => beads.iter().enumerate().flat_map(|(i, b)| on(&world, b).into_iter().map(move |body| (i, body))).collect(),
    };
    let mut st = (*world).clone();
    st.bodies.extend(bodies.iter().filter(|(i, _)| live.binary_search(i).is_ok()).map(|(_, b)| b.clone()));
    let shown = Arc::new(st);
    if held.len() >= KEPT {
        held.remove(0);
    }
    held.push(Shown { world: Arc::downgrade(&world), beads, live, bodies, shown: shown.clone() });
    shown
}

/// The beads all of whose hosts are shown.
fn drawn(s: &Session, world: &ModelState, beads: &[Bead]) -> Vec<usize> {
    let shown: std::collections::HashSet<&str> = world.bodies.iter().filter(|b| s.body_visible(&b.name)).map(ModelBody::definition_name).collect();
    (0..beads.len()).filter(|i| beads.get(*i).is_some_and(|b| b.hosts.iter().all(|h| shown.contains(h.as_str())))).collect()
}

/// The colour a nozzle weld bead is shown in (sRGB, 0-1): a dark bronze, apart from the parts' grey
/// and from the blue SolidCraft shows its own welds in since v0.78.0.
const BEAD_COLOR: [f32; 3] = [0.70, 0.45, 0.22];

/// `bead` on each placement of its first host in `world`.
fn on(world: &ModelState, bead: &Bead) -> Vec<ModelBody> {
    let Bead { name, hosts, positions, triangles, sides, normals } = bead;
    let Some(first) = hosts.first() else { return Vec::new() };
    let v = |p: &[f64; 3]| Vec3::new(p[0], p[1], p[2]);
    world
        .bodies
        .iter()
        .filter(|b| b.definition_name() == first.as_str())
        .enumerate()
        .filter_map(|(n, host)| {
            let m = host.support_frame();
            let positions: Vec<Vec3> = positions.iter().map(|p| apply_point(&m, v(p))).collect();
            let normals: Vec<[Vec3; 3]> = normals.iter().map(|t| t.each_ref().map(|n| apply_vector(&m, v(n)))).collect();
            let body = solidcraft_kernel::mesh_body_with_fan_diagonals(&positions, triangles, &normals, sides).ok()?;
            let name = if n == 0 { name.clone() } else { format!("{name} ({})", n + 1) };
            // No timeline feature has this id, as none has a weld's.
            Some(ModelBody::new(name, body.with_color(Some(BEAD_COLOR)), u64::MAX))
        })
        .collect()
}
