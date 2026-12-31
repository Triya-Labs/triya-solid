// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! `vessel.ga.generate` / `vessel.ga.update`: the GA sheet of `triya-drawing` (its layout, its
//! rules for dimensions, marks and tables) composed as an upstream drawing (Plan-2 F1.2–F1.4).
//!
//! 1. The analytic sheet is laid out as before (`triya_drawing::ga`): its scale, where each view
//!    and table goes, the title block's texts.
//! 2. Each view becomes an upstream view of the regenerated bodies, moved so that it lands where
//!    the analytic one did: the elevation and the plan as base views, the section as a full
//!    section of the plan through the azimuth with the most nozzles. Limpet coils are left out of
//!    the views (their hidden-line drawing takes minutes) and drawn as a band in a view sketch.
//! 3. Each analytic dimension becomes an upstream dimension between the model corners or circle
//!    centres it measures, so it reads the model; each mark and note a note on its view, with a
//!    leader to the part it names; the views' titles notes under them; the axis a centre line.
//! 4. The tables are drawn on the sheet as a sheet sketch with a note in each cell; the revisions
//!    are the drawing's own revision rows and table; the nozzle orientation (the analytic plan,
//!    with its angles) goes on a second sheet.
//!
//! Everything runs inside the one command, so it is one undo step; what it made is kept in the
//! drawing's [`Registry`], so an update replaces only what Triya made and nobody touched.

use cad_geom::det::DetMath as _;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use solidcraft_engine::doc::metadata::Owner;
use solidcraft_engine::{EngineError, Session};
use triya_drawing::commands::SHEET_KEY;
use triya_drawing::ga::{self, GaOptions};
use triya_drawing::model::{DimKind, Edge, Label, P2, Sheet, Table, TableKind, View, ViewKind, bounds};
use triya_drawing::plot::{self, scale_text};
use triya_drawing::proj::Basis;
use triya_drawing::vessel_views::{self, VesselModel};
use triya_vessel::commands::stored_doc;
use triya_vessel::nozzle::{NozzleGeom, V3, cross, dot, mul, norm, sub};
use triya_vessel::presets;

use crate::frame::{ViewFrame, model_point};
use crate::hx_sheets::{self, HxSet};
use crate::paper::{CAP, PaperPlotter, Strokes};
use crate::refs::{Edges, Finder, edge_near};
use crate::registry::{self, Item, Registry};
use crate::set;
use crate::title_block;

/// Where vessel bodies' names start.
pub(crate) const BODY_PREFIX: &str = "Vessel ";
/// How near (model mm) an analytic point must be to a model corner to be that corner.
pub(crate) const PICK_TOL: f64 = 1.0;
/// How far (mm) a dimension's reading may be from what the rules say it is: less than its text shows.
const READ_TOL: f64 = 0.05;

/// What a run did, for the reply.
#[derive(Debug, Default)]
pub struct Report {
    pub drawing: String,
    pub sheets: Vec<(String, String)>,
    pub views: Vec<Value>,
    pub made: usize,
    pub replaced: usize,
    /// Items the user edited, kept as they are.
    pub kept: usize,
    /// Items the user deleted, not made again.
    pub left_out: usize,
    pub dimensions: usize,
    pub warnings: Vec<String>,
}

/// The vessel's bodies: (name, drawn in the views).
pub(crate) fn vessel_bodies(s: &Session) -> Vec<(String, bool)> {
    s.model.state().bodies.iter().filter(|b| b.name.starts_with(BODY_PREFIX)).map(|b| (b.name.clone(), !b.name.contains(" coil"))).collect()
}

/// The GA drawing the design keeps, if it still has it.
pub fn stored_drawing(s: &Session) -> Option<u64> {
    let id = s.doc.metadata.get(SHEET_KEY)?.get("drawing")?.as_str()?;
    let id = solidcraft_engine::doc::ids::decode(id)?;
    s.doc.drawings.iter().any(|d| d.id == id).then_some(id)
}

/// The printed sheets of the set by their roles' order (`ga`, `orientation`, … `supports`, a
/// role's further sheets `nozzles.2` … after its first).
pub fn set_order(reg: &Registry) -> Vec<String> {
    let mut out = Vec::new();
    for role in set::ROLES {
        if let Some(id) = reg.sheets.get(role) {
            out.push(id.clone());
        }
        let mut more: Vec<(u32, &String)> =
            reg.sheets.iter().filter_map(|(k, id)| Some((k.strip_prefix(role)?.strip_prefix('.')?.parse::<u32>().ok()?, id))).collect();
        more.sort();
        out.extend(more.into_iter().map(|(_, id)| id.clone()));
    }
    out
}

fn keep_in_design(s: &mut Session, opts: &GaOptions, drawing: &str, wanted: Option<&[String]>) -> solidcraft_engine::Result<()> {
    let value = serde_json::to_value(opts).map_err(|e| EngineError::Other(e.to_string()))?;
    let mut next = s.doc.metadata.clone();
    let mut kept = json!({"options": value, "drawing": drawing});
    if let Some(w) = wanted {
        kept["sheets"] = json!(w);
    }
    next.set(Owner::Design, SHEET_KEY, kept).map_err(|e| EngineError::Other(format!("cannot keep the drawing's options: {e}")))?;
    if next != s.doc.metadata {
        s.doc_mut().metadata = next;
    }
    Ok(())
}

/// A view's direction for `drawing.view.base`: looking along −toward, `up` up.
pub(crate) fn view_param(b: &Basis) -> Value {
    let dir = cross(b.up, b.right);
    json!({"direction": dir, "up": b.up})
}

pub(crate) fn paper_xy(p: P2) -> Value {
    json!([(p.x * 1000.0).round() / 1000.0, (p.y * 1000.0).round() / 1000.0])
}

/// The run's state.
pub(crate) struct Run<'a> {
    pub(crate) reg: Registry,
    pub(crate) seen: BTreeSet<String>,
    pub(crate) report: Report,
    pub(crate) m: &'a VesselModel,
    pub(crate) sheet: &'a Sheet,
    pub(crate) edges: Edges,
    pub(crate) finder: Finder,
    pub(crate) bodies: Vec<(String, bool)>,
    /// Where each body is placed: (its occurrence path, its definition's body name). An
    /// exchanger's bodies live in components, which `hide_bodies` names by path.
    pub(crate) places: BTreeMap<String, (Vec<u64>, String)>,
    /// The views [`Run::draw_once`] has drawn.
    drawn: BTreeSet<String>,
}

impl Run<'_> {
    pub(crate) fn warn(&mut self, w: String) {
        if self.report.warnings.len() < 200 {
            self.report.warnings.push(w);
        }
    }

    /// Make the item `key` unless the user deleted it or edited the one made before (kept);
    /// one made before and untouched is made again.
    pub(crate) fn keyed(
        &mut self,
        s: &mut Session,
        key: String,
        kind: &str,
        make: impl FnOnce(&mut Session, &mut Self) -> solidcraft_engine::Result<Option<String>>,
    ) {
        if !self.seen.insert(key.clone()) || self.reg.removed.contains(&key) {
            if self.reg.removed.contains(&key) {
                self.report.left_out += 1;
            }
            return;
        }
        if let Some(item) = self.reg.items.get(&key).cloned() {
            match registry::record(s, &item.kind, &item.id) {
                None => {
                    self.reg.items.remove(&key);
                    self.reg.removed.push(key);
                    self.report.left_out += 1;
                    return;
                }
                Some(r) if registry::fingerprint(&r) != item.hash => {
                    self.report.kept += 1;
                    return;
                }
                Some(_) => {
                    let _ = registry::delete(s, std::slice::from_ref(&item.id));
                    self.reg.items.remove(&key);
                    self.report.replaced += 1;
                }
            }
        }
        match make(s, self) {
            Ok(Some(id)) => {
                let hash = registry::record(s, kind, &id).map(|r| registry::fingerprint(&r)).unwrap_or_default();
                self.reg.items.insert(key, Item { kind: kind.to_string(), id, hash });
                self.report.made += 1;
            }
            Ok(None) => {}
            Err(e) => self.warn(format!("{key}: {e}")),
        }
    }

    /// Take the untouched items under `prefix` off the drawing before their view is dimensioned:
    /// [`Run::keyed`] makes them again after. Since v0.69 adding a dimension to a view with centre
    /// lines draws the whole view to keep clear of them, once for each dimension. One the user
    /// edited or deleted is left for `keyed` to tell.
    fn lift(&mut self, s: &mut Session, prefix: &str) -> solidcraft_engine::Result<()> {
        let theirs: Vec<(String, String)> = self
            .reg
            .items
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .filter(|(_, i)| registry::record(s, &i.kind, &i.id).is_some_and(|r| registry::fingerprint(&r) == i.hash))
            .map(|(k, i)| (k.clone(), i.id.clone()))
            .collect();
        for (key, _) in &theirs {
            self.reg.items.remove(key);
            self.report.replaced += 1;
        }
        registry::delete(s, &theirs.into_iter().map(|(_, id)| id).collect::<Vec<_>>())
    }

    /// Draws the sheet of `view` before its first dimension is added: each one keeps clear of the
    /// view's lines, and since v0.78 a linear dimension on a view that isn't drawn yet draws all of
    /// it, twice for each dimension (vessel A's set took 57 s instead of 6 s). In a design with
    /// components every edit places the model anew, so before each later dimension the drawn
    /// view is told that it still shows the same, which draws nothing.
    pub(crate) fn draw_once(&mut self, s: &mut Session, view: &str) {
        let Some(id) = solidcraft_engine::doc::ids::decode(view) else { return };
        let Ok(d) = s.drawing("vessel.ga.update").cloned() else { return };
        let Some(v) = d.view(id) else { return };
        if self.drawn.insert(view.to_string()) {
            // Only fills the session's cache: a sheet that can't be drawn says so where it is shown.
            let _ = solidcraft_engine::drawing_scene::as_shown(s, &d, v.sheet);
        } else if !s.doc.occurrences.is_empty() {
            let _ = solidcraft_engine::drawing_scene::standing(s, &d);
        }
    }

    /// The model end an analytic view point is: the corner or circle centre there, else the
    /// same point across the axis (a revolved body's corners are on its seam side only), else a
    /// corner or centre level with it along the measured direction `along` (plane, unit).
    pub(crate) fn end(&self, frame: &ViewFrame, basis: &Basis, p: P2, prefer: &[String], along: [f64; 2]) -> Option<crate::refs::End> {
        let q = model_point(basis, p);
        let axis = self.m.axis();
        let mirrored = sub(mul(axis, 2.0 * dot(q, axis)), q);
        [q, mirrored]
            .into_iter()
            .find_map(|q| self.finder.end_at(frame, frame.plane(q), PICK_TOL, prefer))
            .or_else(|| self.finder.end_along(frame, frame.plane(q), along, PICK_TOL))
    }

    pub(crate) fn visible_bodies(&self) -> Vec<String> {
        self.bodies.iter().filter(|(_, v)| *v).map(|(n, _)| n.clone()).collect()
    }

    /// The bodies of attachment or element `id` that the views draw.
    pub(crate) fn bodies_of(&self, id: &str) -> Vec<String> {
        let exact = format!("{BODY_PREFIX}{id}");
        let pre = format!("{exact} ");
        self.bodies.iter().filter(|(n, v)| *v && (*n == exact || n.starts_with(&pre))).map(|(n, _)| n.clone()).collect()
    }
}

/// A view's role name.
fn role(k: ViewKind) -> &'static str {
    match k {
        ViewKind::Elevation => "elevation",
        ViewKind::Plan => "plan",
        ViewKind::Section => "section",
        ViewKind::Detail => "detail",
    }
}

/// The analytic view's frame.
fn basis_of(m: &VesselModel, k: ViewKind) -> Basis {
    match k {
        ViewKind::Plan => m.plan_basis(),
        ViewKind::Section => {
            let (az, _) = vessel_views::section_azimuth(m);
            m.side_basis(triya_vessel::nozzle::azimuth(&m.doc.global, az))
        }
        _ => m.elevation_basis(),
    }
}

/// How well a view's frame matches an analytic basis (2 = the same, −2 = turned half round).
fn matches(f: &ViewFrame, b: &Basis) -> f64 {
    dot(f.x, b.right) + dot(f.y, b.up)
}

/// The sheets a design asked for (`vessel.ga.generate {sheets}`), kept with its options.
pub fn stored_sheets(s: &Session) -> Option<Vec<String>> {
    let v = s.doc.metadata.get(SHEET_KEY)?.get("sheets")?;
    serde_json::from_value(v.clone()).ok()
}

/// The set's plan, the exchanger's sheets' data, the GA's extra tables and warnings.
pub(crate) fn set_plan(m: &VesselModel, opts: &GaOptions, wanted: Option<&[String]>) -> (Vec<set::Planned>, Option<HxSet>, Vec<Table>, Vec<String>) {
    let mut warnings = Vec::new();
    let hx = match hx_sheets::of(m) {
        Some(Ok(x)) => Some(x),
        Some(Err(e)) => {
            warnings.push(format!("the exchanger's sheets are left out: {e}"));
            None
        }
        None => None,
    };
    let plates = hx.as_ref().is_some_and(|x| !x.b.plates.is_empty());
    let plan = set::plan(m, hx.is_some(), plates, opts.size, wanted);
    let mut extra = Vec::new();
    if plan.len() > 1 {
        let number = ga::title_block(m, 1.0, opts).drawing_number;
        extra.push(set::drawing_list(&number, &plan));
    }
    if let Some(x) = &hx {
        extra.push(hx_sheets::tema_table(x));
    }
    (plan, hx, extra, warnings)
}

/// Generate or update the GA drawing. `fresh`: start a new drawing even if the design has one.
/// `wanted`: the roles of the set to draw (all that apply when `None`).
pub fn run(s: &mut Session, opts: &GaOptions, fresh: bool, wanted: Option<Vec<String>>) -> solidcraft_engine::Result<(Report, Sheet)> {
    let doc = stored_doc(s)?;
    let tables = presets::tables(s)?;
    let m = VesselModel::new(&doc, tables, presets::private_support_tables(s))?;
    let (plan, hx, extra, plan_warnings) = set_plan(&m, opts, wanted.as_deref());
    let (sheet, mut warnings) = triya_drawing::commands::sheet_with(s, opts, |_| extra)?;
    warnings.extend(plan_warnings);
    if vessel_bodies(s).is_empty() {
        crate::call(s, "vessel.regenerate", json!({}))?;
    }
    let mut bodies = vessel_bodies(s);
    // An exchanger's tubes past the envelope (thousands of bodies at full detail) stay out of the
    // GA's views: the tubesheet and bundle sheets draw them from the layout.
    if let Some(x) = &hx
        && x.hx.lod != triya_hx::bundle::Lod::Envelope
    {
        for (n, shown) in &mut bodies {
            if n.strip_prefix(BODY_PREFIX).is_some_and(|id| id.starts_with("TB ") || id.starts_with("TR ") || id.starts_with("SL ")) {
                *shown = false;
            }
        }
    }
    if bodies.is_empty() {
        return Err(EngineError::Other("the vessel has no bodies to draw: regenerate it first (vessel.regenerate)".into()));
    }
    let names: Vec<String> = bodies.iter().map(|(n, _)| n.clone()).collect();
    let edges = Edges::read(s, &names);
    let finder = Finder::new(&edges);
    let existing = if fresh { None } else { stored_drawing(s) };
    // Composed on a copy, accepted whole: the sheet sketches' Finish keeps undo steps of its
    // own, which must not leak into the design's history (one undo step for the command).
    let mut copy = s.scratch();
    copy.model_focus = false;
    // Headless: a sheet sketch made by a command belongs to no view. In the app the host's view
    // context asks for an open Sheet view of the sheet each sketch is made on, and the GA makes
    // sketches on sheets nobody has open (the orientation, the section's helper sheet).
    copy.view_context = solidcraft_engine::ViewContext::default();
    let set = SetInput { plan: &plan, hx: hx.as_ref(), wanted: wanted.as_deref() };
    let mut report = compose(&mut copy, opts, &m, &sheet, existing, bodies, edges, finder, &set)?;
    copy.open_drawing = s.open_drawing.filter(|id| copy.doc.drawings.iter().any(|d| d.id == *id));
    copy.model_focus = s.model_focus;
    copy.view_context = s.view_context.clone();
    copy.undo.clear();
    copy.redo.clear();
    s.accept_computed(copy)?;
    report.warnings.splice(0..0, warnings);
    Ok((report, sheet))
}

/// The drawing set a run makes (Plan-2 F2).
pub(crate) struct SetInput<'a> {
    pub(crate) plan: &'a [set::Planned],
    pub(crate) hx: Option<&'a HxSet>,
    pub(crate) wanted: Option<&'a [String]>,
}

#[allow(clippy::too_many_arguments)]
fn compose(
    s: &mut Session,
    opts: &GaOptions,
    m: &VesselModel,
    sheet: &Sheet,
    existing: Option<u64>,
    bodies: Vec<(String, bool)>,
    edges: Edges,
    finder: Finder,
    set: &SetInput,
) -> solidcraft_engine::Result<Report> {
    let size = sheet.size.name();
    let drawing = match existing {
        Some(id) => {
            s.open_drawing = Some(id);
            solidcraft_engine::doc::ids::encode(id)
        }
        None => {
            let r = crate::call(
                s,
                "drawing.create",
                json!({
                    "name": format!("{} GA", m.doc.id),
                    "first_sheet_name": "GA",
                    "first_sheet_paper": {"size": {"standard": size.to_ascii_lowercase()}, "orientation": "landscape"},
                    "projection": "first",
                }),
            )?;
            crate::text(&r, "id").ok_or_else(|| EngineError::Other("drawing.create gave no id".into()))?
        }
    };
    let reg = if existing.is_some() { Registry::load(s) } else { Registry::default() };
    let mut run = Run {
        reg,
        seen: BTreeSet::new(),
        report: Report { drawing: drawing.clone(), ..Default::default() },
        m,
        sheet,
        edges,
        finder,
        bodies,
        places: places_of(s),
        drawn: BTreeSet::new(),
    };
    run.reg.vessel = m.doc.id.clone();
    // Last run's data goes: it is drawn again from the vessel.
    let old: Vec<String> = run.reg.data.drain(..).map(|(_, id)| id).collect();
    registry::delete(s, &old)?;

    let ga_sheet = ensure_sheet(s, &mut run, "ga", size, "GA")?;
    properties(s, &mut run, sheet)?;
    let mut frames: Vec<(ViewKind, ViewFrame, Basis)> = Vec::new();
    for k in [ViewKind::Elevation, ViewKind::Plan, ViewKind::Section] {
        let Some(av) = sheet.views.iter().find(|v| v.kind == k) else { continue };
        let basis = basis_of(m, k);
        let frame = match k {
            ViewKind::Section => section_view(s, &mut run, &ga_sheet, size, av, &basis)?,
            _ => base_view(s, &mut run, &ga_sheet, av, &basis)?,
        };
        let Some(frame) = frame else { continue };
        run.report.views.push(json!({"name": role(k), "view": frame.id, "scale": scale_text(frame.scale)}));
        frames.push((k, frame, basis));
    }
    for (k, frame, basis) in &frames {
        let Some(av) = sheet.views.iter().find(|v| v.kind == *k) else { continue };
        annotate(s, &mut run, *k, av, frame, basis);
        if *k == ViewKind::Elevation {
            coil_bands(s, &mut run, frame, basis)?;
        }
    }
    tables(s, &mut run, &ga_sheet)?;
    revisions(s, &mut run, &ga_sheet)?;
    if set.plan.iter().any(|p| p.role == "orientation") {
        orientation(s, &mut run, size)?;
    }
    crate::sheets::compose_set(s, &mut run, set)?;
    // Items the rules no longer make (a nozzle taken off the vessel): gone unless edited.
    let stale: Vec<(String, Item)> = run.reg.items.iter().filter(|(k, _)| !run.seen.contains(*k)).map(|(k, i)| (k.clone(), i.clone())).collect();
    for (k, item) in stale {
        if registry::record(s, &item.kind, &item.id).is_some_and(|r| registry::fingerprint(&r) == item.hash) {
            registry::delete(s, std::slice::from_ref(&item.id))?;
        }
        run.reg.items.remove(&k);
    }
    run.reg.removed.retain(|k| run.seen.contains(k) || k.starts_with("view.") || k.starts_with("sheet."));
    // The set in its order, then the unprinted cut sheet, then the user's own.
    let have: Vec<String> = sheets(s).into_iter().map(|(id, _)| id).collect();
    let mut order: Vec<String> = set_order(&run.reg).into_iter().filter(|id| have.contains(id)).collect();
    if let Some(cut) = run.reg.sheets.get("cut").filter(|id| have.contains(id)) {
        order.push(cut.clone());
    }
    order.extend(have.iter().filter(|id| !order.contains(id)).cloned().collect::<Vec<_>>());
    if order != have {
        crate::call(s, "drawing.sheet.reorder", json!({ "sheets": order }))?;
    }
    run.reg.save(s)?;
    keep_in_design(s, &GaOptions { ..opts.clone() }, &drawing, set.wanted)?;
    run.report.sheets = run.reg.sheets.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(run.report)
}

/// The drawing's sheets: (id, name, size_mm).
pub(crate) fn sheets(s: &mut Session) -> Vec<(String, String)> {
    crate::call(s, "drawing.inspect", json!({}))
        .ok()
        .and_then(|r| r.get("sheets").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| Some((crate::text(v, "id")?, crate::text(v, "name").unwrap_or_default())))
        .collect()
}

/// The sheet of `role`: the first sheet for the GA, else one added; its paper and the OET
/// title block set when it is made or its paper changed.
pub(crate) fn ensure_sheet(s: &mut Session, run: &mut Run, role: &str, size: &str, name: &str) -> solidcraft_engine::Result<String> {
    let have = sheets(s);
    let size_key = format!("sheet.{role}.size");
    if let Some(id) = run.reg.sheets.get(role).cloned()
        && have.iter().any(|(i, _)| *i == id)
    {
        let was = run.reg.items.get(&size_key).map(|i| i.id.clone());
        if was.as_deref() != Some(size) {
            crate::call(
                s,
                "drawing.sheet.set",
                json!({"sheet": id, "size": {"standard": size.to_ascii_lowercase()}, "orientation": "landscape", "title_block": title_block::oet_block(size)}),
            )?;
        }
        run.reg.items.insert(size_key.clone(), Item { kind: "paper".into(), id: size.into(), hash: String::new() });
        run.seen.insert(size_key);
        return Ok(id);
    }
    let id = if role == "ga" && run.reg.sheets.is_empty() {
        have.first().map(|(i, _)| i.clone()).ok_or_else(|| EngineError::Other("the new drawing has no sheet".into()))?
    } else {
        let r =
            crate::call(s, "drawing.sheet.add", json!({"name": name, "size": {"standard": size.to_ascii_lowercase()}, "orientation": "landscape"}))?;
        crate::text(&r, "sheet").ok_or_else(|| EngineError::Other("drawing.sheet.add gave no sheet".into()))?
    };
    crate::call(s, "drawing.sheet.set", json!({"sheet": id, "name": name, "title_block": title_block::oet_block(size)}))?;
    run.reg.sheets.insert(role.into(), id.clone());
    run.reg.items.insert(size_key.clone(), Item { kind: "paper".into(), id: size.into(), hash: String::new() });
    run.seen.insert(size_key);
    Ok(id)
}

/// The drawing's properties from the title block's texts: each one Triya set and the user has
/// not changed since is set again.
fn properties(s: &mut Session, run: &mut Run, sheet: &Sheet) -> solidcraft_engine::Result<()> {
    let tb = &sheet.title_block;
    let want = [
        ("project", tb.project.clone()),
        ("part_number", tb.drawing_number.clone()),
        ("organization", tb.organization.clone()),
        (title_block::TITLE_PROPERTY, tb.title.clone()),
    ];
    let now = crate::call(s, "drawing.properties", json!({}))?;
    let mut values = serde_json::Map::new();
    for (k, v) in want {
        let key = format!("property.{k}");
        run.seen.insert(key.clone());
        let current = now.pointer(&format!("/metadata/{k}")).and_then(Value::as_str).unwrap_or("").to_string();
        let ours = run.reg.items.get(&key).map(|i| i.id.clone());
        if current.is_empty() || ours.as_deref() == Some(current.as_str()) {
            if current != v && !v.is_empty() {
                values.insert(k.into(), json!(v));
            }
            run.reg.items.insert(key, Item { kind: "property".into(), id: v, hash: String::new() });
        } else {
            run.report.kept += 1;
        }
    }
    if !values.is_empty() {
        crate::call(s, "drawing.properties.set", json!({"values": values}))?;
    }
    Ok(())
}

/// The analytic view's middle on the sheet (where the upstream view's middle goes).
fn place_of(frame: &ViewFrame, av: &View, basis: &Basis) -> P2 {
    frame.place_like(basis, av.origin, av.scale)
}

/// Read view `role`'s frame, or `None` (and the role left out from now on) when the user deleted it.
pub(crate) fn kept_view(s: &mut Session, run: &mut Run, role: &str) -> Option<Option<ViewFrame>> {
    let id = run.reg.views.get(role)?.clone();
    match ViewFrame::read(s, &id) {
        Ok(f) => Some(Some(f)),
        Err(_) => {
            run.reg.views.remove(role);
            run.reg.removed.push(format!("view.{role}"));
            Some(None)
        }
    }
}

pub(crate) fn hidden(run: &Run) -> Vec<Value> {
    run.bodies.iter().filter(|(_, v)| !*v).map(|(n, _)| run.hidden_body(n)).collect()
}

/// Every placed body by its state name: (occurrence path, definition name).
fn places_of(s: &Session) -> BTreeMap<String, (Vec<u64>, String)> {
    s.doc.body_frames_with_source(&s.model.state()).into_iter().map(|(name, body, _, path, _)| (name, (path, body))).collect()
}

impl Run<'_> {
    /// Body `name` as `hide_bodies` takes it.
    pub(crate) fn hidden_body(&self, name: &str) -> Value {
        match self.places.get(name) {
            Some((path, body)) => json!({"path": path, "body": body}),
            None => json!({"path": [], "body": name}),
        }
    }

    /// The view parameters that leave every vessel body but `keep` out: the occurrences that
    /// hold none of `keep` whole (`hide`), the others' bodies one by one (`hide_bodies`).
    pub(crate) fn hide_all_but(&self, keep: &[String], p: &mut Value) {
        let kept: Vec<&[u64]> = keep.iter().filter_map(|k| self.places.get(k)).map(|(path, _)| path.as_slice()).collect();
        let mut occurrences: BTreeSet<Vec<u64>> = BTreeSet::new();
        let mut bodies = Vec::new();
        for (n, _) in self.bodies.iter().filter(|(n, _)| !keep.contains(n)) {
            match self.places.get(n) {
                Some((path, _)) if !path.is_empty() && !kept.iter().any(|k| k.starts_with(path)) => {
                    // The top occurrence holding none of `keep`.
                    let top = (1..=path.len()).map(|i| &path[..i]).find(|pre| !kept.iter().any(|k| k.starts_with(pre))).unwrap_or(path);
                    occurrences.insert(top.to_vec());
                }
                _ => bodies.push(self.hidden_body(n)),
            }
        }
        if !occurrences.is_empty() {
            p["hide"] = json!(occurrences);
        }
        if !bodies.is_empty() {
            p["hide_bodies"] = json!(bodies);
        }
    }
}

fn base_view(s: &mut Session, run: &mut Run, sheet: &str, av: &View, basis: &Basis) -> solidcraft_engine::Result<Option<ViewFrame>> {
    let r = role(av.kind);
    if let Some(kept) = kept_view(s, run, r) {
        return Ok(kept);
    }
    if run.reg.removed.contains(&format!("view.{r}")) {
        return Ok(None);
    }
    let mut p = json!({"sheet": sheet, "view": view_param(basis), "scale": scale_text(av.scale), "position_mm": paper_xy(av.origin)});
    let hide = hidden(run);
    if !hide.is_empty() {
        p["hide_bodies"] = json!(hide);
    }
    let made = crate::call(s, "drawing.view.base", p)?;
    let id = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.base gave no view".into()))?;
    let frame = ViewFrame::read(s, &id)?;
    if matches(&frame, basis) < 1.9 {
        run.warn(format!("the {r} view looks another way than the analytic one: its dimensions may be left out"));
    }
    let frame = moved(s, frame, place_of_frame(av, basis))?;
    label_hidden(s, &frame.id);
    run.reg.views.insert(r.into(), frame.id.clone());
    Ok(Some(frame))
}

/// A closure-free form of [`place_of`] for a frame read later.
fn place_of_frame<'a>(av: &'a View, basis: &'a Basis) -> impl Fn(&ViewFrame) -> P2 + 'a {
    move |f| place_of(f, av, basis)
}

/// The view moved so that `target` says where its middle goes; its frame after.
pub(crate) fn moved(s: &mut Session, frame: ViewFrame, target: impl Fn(&ViewFrame) -> P2) -> solidcraft_engine::Result<ViewFrame> {
    let to = target(&frame);
    if to.dist(frame.at) < 1e-3 {
        return Ok(frame);
    }
    crate::call(s, "drawing.view.move", json!({"view": frame.id, "to_mm": paper_xy(to)}))?;
    ViewFrame::read(s, &frame.id)
}

/// Upstream's own label off: the views' titles are Triya's notes.
pub(crate) fn label_hidden(s: &mut Session, view: &str) {
    let _ = crate::call(s, "drawing.view.edit", json!({"view": view, "set": {"label": {"shown": false}}}));
}

/// The sheet the section is cut on: not printed and not counted. A section unfolds from its
/// parent, so it stands upright only when its cut runs across the parent's paper; the GA's plan
/// keeps Plant North up, so the cut is made on a plan of its own turned to the section's
/// azimuth, and the section moved onto the GA sheet.
fn cut_sheet(s: &mut Session, run: &mut Run, size: &str) -> solidcraft_engine::Result<String> {
    let have = sheets(s);
    if let Some(id) = run.reg.sheets.get("cut").cloned()
        && have.iter().any(|(i, _)| *i == id)
    {
        return Ok(id);
    }
    let r = crate::call(
        s,
        "drawing.sheet.add",
        json!({"name": "SECTION CUT", "size": {"standard": size.to_ascii_lowercase()}, "orientation": "landscape", "title_block": null, "excluded": {"count": true, "print": true}}),
    )?;
    let id = crate::text(&r, "sheet").ok_or_else(|| EngineError::Other("drawing.sheet.add gave no sheet".into()))?;
    run.reg.sheets.insert("cut".into(), id.clone());
    Ok(id)
}

fn section_view(s: &mut Session, run: &mut Run, sheet: &str, size: &str, av: &View, basis: &Basis) -> solidcraft_engine::Result<Option<ViewFrame>> {
    if let Some(kept) = kept_view(s, run, "section") {
        return Ok(kept);
    }
    if run.reg.removed.iter().any(|k| k == "view.section") {
        return Ok(None);
    }
    // The cut plane holds the axis and `u`; the helper plan has `u` across its paper.
    let vertical = run.m.vertical();
    let u = if vertical { basis.right } else { basis.up };
    let helper =
        if vertical { json!({"direction": [0.0, 0.0, -1.0], "up": [-u[1], u[0], 0.0]}) } else { json!({"direction": [1.0, 0.0, 0.0], "up": u}) };
    let cut = cut_sheet(s, run, size)?;
    let old: Vec<String> = run.reg.views.remove("cut").into_iter().collect();
    registry::delete(s, &old)?;
    let mut p = json!({"sheet": cut, "view": helper, "scale": scale_text(av.scale), "position_mm": [200.0, 200.0]});
    let hide = hidden(run);
    if !hide.is_empty() {
        p["hide_bodies"] = json!(hide);
    }
    let made = crate::call(s, "drawing.view.base", p)?;
    let parent = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.base gave no view".into()))?;
    label_hidden(s, &parent);
    run.reg.views.insert("cut".into(), parent.clone());
    let pf = ViewFrame::read(s, &parent)?;
    let d = [dot(u, pf.x), dot(u, pf.y)];
    let len = d[0].det_hypot(d[1]);
    if len < 1e-6 {
        run.warn("the section's azimuth is end-on in its cut view: no section".into());
        return Ok(None);
    }
    let reach = run.m.max_radius() * 1.25 + 200.0;
    let (dx, dy) = (d[0] / len * reach, d[1] / len * reach);
    let mut best: Option<(f64, ViewFrame)> = None;
    for arrows in ["left", "right"] {
        let r = crate::call(
            s,
            "drawing.view.section",
            json!({"parent": parent, "line": {"kind": "full", "points": [[-dx, -dy], [dx, dy]], "arrows": arrows}, "place": {"at": [600.0, 300.0]}}),
        )?;
        let id = crate::text(&r, "view").ok_or_else(|| EngineError::Other("drawing.view.section gave no view".into()))?;
        let f = ViewFrame::read(s, &id)?;
        let score = matches(&f, basis);
        match &best {
            Some((b, _)) if *b >= score => {
                registry::delete(s, &[id])?;
            }
            _ => {
                if let Some((_, old)) = best.take() {
                    registry::delete(s, &[old.id])?;
                }
                best = Some((score, f));
            }
        }
        if score > 1.9 {
            break;
        }
    }
    let Some((score, frame)) = best else { return Ok(None) };
    if score < 1.9 {
        run.warn("the section looks another way than the analytic one: its dimensions may be left out".into());
    }
    let to = place_of(&frame, av, basis);
    crate::call(s, "drawing.view.move_to_sheet", json!({"view": frame.id, "sheet": sheet, "position_mm": paper_xy(to), "break_alignment": true}))?;
    let frame = ViewFrame::read(s, &frame.id)?;
    let _ = crate::call(s, "drawing.view.edit", json!({"view": frame.id, "set": {"label": {"letter": "A", "shown": false}}}));
    run.reg.views.insert("section".into(), frame.id.clone());
    Ok(Some(frame))
}

/// The first number in `text` that reads `value` (within its last digit), as (start, end, decimals).
fn number_in(text: &str, value: f64) -> Option<(usize, usize, usize)> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) {
                i += 1;
            }
            let t = &text[start..i];
            let decimals = t.split_once('.').map_or(0, |(_, f)| f.len());
            if let Ok(x) = t.parse::<f64>() {
                let tol = 0.5 * 10f64.det_powi(-(decimals as i32)) + 1e-6;
                if (x - value.abs()).abs() <= tol.max(1e-4 * value.abs()) {
                    return Some((start, i, decimals));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Dimensions, marks, notes, the title and centre lines of one view.
fn annotate(s: &mut Session, run: &mut Run, k: ViewKind, av: &View, frame: &ViewFrame, basis: &Basis) {
    let r = role(k);
    if let Err(e) = run.lift(s, &format!("centre.{r}")) {
        run.warn(format!("{r}: centre lines: {e}"));
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut unique = |base: String| {
        let mut key = base.clone();
        let mut n = 2;
        while !used.insert(key.clone()) {
            key = format!("{base}#{n}");
            n += 1;
        }
        key
    };
    // Dimensions (the angles of the plan are on the orientation sheet). One the model has no
    // point for (a lug's or a ring's middle, a head's crown), or that upstream refuses, is drawn
    // as the analytic sheet drew it, on the view, fixed.
    let mut fixed: Vec<&triya_drawing::model::Dimension> = Vec::new();
    for d in &av.dimensions {
        let DimKind::Linear { a, b, line_at, dir } = &d.kind else { continue };
        let key = unique(format!("dim.{r}.{}", if d.source.is_empty() { &d.text } else { &d.source }));
        let prefer = run.visible_bodies();
        let pd = frame.paper_dir(model_point(basis, *dir));
        let Some(along) = pd.unit().map(|u| [u.x, u.y]) else { continue };
        let (Some(ea), Some(eb)) = (run.end(frame, basis, *a, &prefer, along), run.end(frame, basis, *b, &prefer, along)) else {
            fixed.push(d);
            continue;
        };
        // An end within PICK_TOL that isn't the point itself (a nozzle on a head's axis cuts the
        // crown away) would read a millimetre off.
        let value = (b.sub(*a).x * dir.x + b.sub(*a).y * dir.y).abs();
        let (pa, pb) = (frame.plane(ea.at()), frame.plane(eb.at()));
        let reads = ((pb[0] - pa[0]) * along[0] + (pb[1] - pa[1]) * along[1]).abs();
        if reads < 1e-6 || (reads - value).abs() > READ_TOL {
            fixed.push(d);
            continue;
        }
        let direction = match along {
            [_, y] if y.abs() < 1e-6 => json!("horizontal"),
            [x, _] if x.abs() < 1e-6 => json!("vertical"),
            _ => json!({ "along": along }),
        };
        let (text, decimals) = match number_in(&d.text, value) {
            Some((i, j, dec)) => {
                let t = format!("{}{{value}}{}", &d.text[..i], &d.text[j..]);
                (if t == "{value}" { None } else { Some(t) }, dec)
            }
            None => (Some(d.text.clone()), 0),
        };
        let mut p = json!({
            "view": frame.id,
            "kind": {"linear": {"a": ea.pick(), "b": eb.pick(), "direction": direction}},
            "line_through_mm": paper_xy(frame.paper(model_point(basis, *line_at))),
            "decimals": decimals,
        });
        if let Some(t) = text {
            p["override_text"] = json!(t);
        }
        let mut refused = false;
        run.keyed(s, key, "dimension", |s, run| {
            run.draw_once(s, &frame.id);
            let r = crate::call(s, "drawing.dimension.add", p).inspect_err(|_| refused = true)?;
            run.report.dimensions += 1;
            let id = crate::text(&r, "dimension");
            // A number between its own lines stands clear of its neighbours': where only the arrows
            // have no room (SolidCraft then puts the number outside too), it is centred again.
            if let (Some(id), Some(to)) = (&id, centred_text(&r, along, value * frame.scale)) {
                let _ = crate::call(s, "drawing.dimension.edit", json!({"dimension": id, "set": {"text_to_mm": to}}));
            }
            Ok(id)
        });
        if refused {
            fixed.push(d);
        }
    }
    if !fixed.is_empty() {
        // Their text as tall as upstream's dimensions' (the 0.1 sheet's 3.5 mm).
        let mut p = PaperPlotter::with_full_caps();
        let map = |q: P2| frame.paper(model_point(basis, q));
        for d in &fixed {
            if plot::plot_dimension(&mut p, d, &map, frame.scale).is_err() {
                continue;
            }
        }
        let texts: Vec<&str> = fixed.iter().map(|d| d.text.as_str()).collect();
        run.warn(format!("{r}: {} drawn fixed (no model corner to measure): {}", texts.len(), texts.join(", ")));
        match p.out.draw_on_view(s, frame, "Fixed dimensions") {
            Ok(made) => run.reg.data.extend(made),
            Err(e) => run.warn(format!("{r}: fixed dimensions: {e}")),
        }
    }
    // Marks and notes.
    for l in &av.labels {
        let key = unique(format!("note.{r}.{}", l.text));
        let p = note_params(run, frame, basis, l);
        run.keyed(s, key, "note", |s, _| Ok(crate::text(&crate::call(s, "drawing.note.add", p)?, "note")));
    }
    // The title and scale under the view, where the analytic sheet had them.
    if !av.title.is_empty()
        && let Some((lo, hi)) = bounds(
            av.edges
                .iter()
                .flat_map(|e| e.edge.sample(16))
                .chain(av.labels.iter().map(|l| l.at))
                .chain(av.dimensions.iter().filter_map(|d| match &d.kind {
                    DimKind::Linear { line_at, .. } => Some(*line_at),
                    _ => None,
                }))
                .map(|p| av.to_sheet(p)),
        )
    {
        let cx = (lo.x + hi.x) / 2.0;
        let rel = |p: P2| paper_xy(p.sub(frame.at));
        let title = json!({"anchor": {"view": frame.id}, "at": rel(P2::new(cx, lo.y - 9.0 + 2.5 * CAP)), "content": av.title, "cap_mm": 5.0 * CAP, "align": "centre"});
        run.keyed(s, format!("title.{r}"), "note", |s, _| Ok(crate::text(&crate::call(s, "drawing.note.add", title)?, "note")));
        let sc = json!({"anchor": {"view": frame.id}, "at": rel(P2::new(cx, lo.y - 15.0 + 1.75 * CAP)), "content": format!("SCALE {}", scale_text(frame.scale)), "cap_mm": 3.5 * CAP, "align": "centre"});
        run.keyed(s, format!("scale.{r}"), "note", |s, _| Ok(crate::text(&crate::call(s, "drawing.note.add", sc)?, "note")));
    }
    centre_lines(s, run, k, frame);
}

/// Where the text of a dimension `length` mm long on paper goes to stand between its extension
/// lines, from what `drawing.dimension.add` answers (its layout in paper mm): its box moved along
/// the dimension's direction to the middle of its lines. `None` when it stands there already or is
/// longer than the dimension.
fn centred_text(added: &Value, along: [f64; 2], length: f64) -> Option<[f64; 2]> {
    let points = |v: &Value| -> Vec<[f64; 2]> {
        v.as_array().into_iter().flatten().filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])).collect()
    };
    let on = |p: &[f64; 2]| p[0] * along[0] + p[1] * along[1];
    let span = |ps: &mut dyn Iterator<Item = f64>| ps.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    let layout = added.get("layout")?;
    let text = points(layout.get("text_boxes")?.get(0)?);
    let (t0, t1) = span(&mut text.iter().map(on));
    let lines: Vec<f64> = layout.get("extension_lines")?.as_array()?.iter().filter_map(|l| points(l).first().map(on)).collect();
    let (l0, l1) = span(&mut lines.into_iter());
    if !(t0.is_finite() && l0.is_finite()) || (l1 - l0 - length).abs() > 0.5 || t1 - t0 > length + 1.0 {
        return None;
    }
    let by = (l0 + l1 - t0 - t1) / 2.0;
    let n = text.len() as f64;
    let centre = [text.iter().map(|p| p[0]).sum::<f64>() / n, text.iter().map(|p| p[1]).sum::<f64>() / n];
    (by.abs() > 0.5).then(|| [centre[0] + by * along[0], centre[1] + by * along[1]])
}

/// A label as a note on its view; with a leader, anchored to the part it names.
pub(crate) fn note_params(run: &Run, frame: &ViewFrame, basis: &Basis, l: &Label) -> Value {
    let at = paper_xy(frame.rel(model_point(basis, l.at)));
    let cap = if l.height.is_finite() && l.height > 0.5 { (l.height * CAP).min(100.0) } else { 3.5 * CAP };
    let mut anchor = json!({"view": frame.id});
    if let Some(leader) = l.leader {
        let id = l.text.split([' ', ',']).next().unwrap_or("");
        let mut bodies = run.bodies_of(id);
        if bodies.is_empty()
            && let Some(a) = run.m.attachment(id)
        {
            bodies = run.bodies_of(&a.host);
        }
        if bodies.is_empty() {
            bodies = run.visible_bodies();
        }
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let q = frame.plane(model_point(basis, leader));
        if let Some(e) = edge_near(&run.edges, frame, q, &refs) {
            anchor = json!({"edge": {"view": frame.id, "edge": e.pick()}});
        }
    }
    json!({"anchor": anchor, "at": at, "content": l.text, "cap_mm": cap, "align": "centre"})
}

/// The vessel's axis as a centre line (side views) or a centre mark (plan); each nozzle's axis
/// as a centre line where the view sees it side on.
fn centre_lines(s: &mut Session, run: &mut Run, k: ViewKind, frame: &ViewFrame) {
    let axis = run.m.axis();
    let on_axis = |c: V3| norm(sub(c, mul(axis, dot(c, axis)))) < 1e-3;
    let circles: Vec<(V3, f64, crate::refs::BodyEdge)> = run.edges.circles().into_iter().map(|(c, r, e)| (c, r, e.clone())).collect();
    let shell: Vec<&(V3, f64, crate::refs::BodyEdge)> = circles
        .iter()
        .filter(|(c, _, e)| {
            on_axis(*c)
                && run.bodies.iter().any(|(n, v)| *v && *n == e.body)
                && e.body.strip_prefix(BODY_PREFIX).is_some_and(|id| run.m.r.station(id).is_some())
        })
        .collect();
    match k {
        ViewKind::Plan => {
            if let Some((_, _, e)) = shell.iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
                let p = json!({"view": frame.id, "edge": e.pick(), "overshoot_mm": 5.0});
                run.keyed(s, "centre.plan".into(), "centre_mark", |s, _| Ok(crate::text(&crate::call(s, "drawing.center_mark.add", p)?, "mark")));
            }
        }
        _ => {
            let lo = shell.iter().min_by(|a, b| dot(a.0, axis).total_cmp(&dot(b.0, axis)));
            let hi = shell.iter().max_by(|a, b| dot(a.0, axis).total_cmp(&dot(b.0, axis)));
            if let (Some(lo), Some(hi)) = (lo, hi)
                && dot(sub(hi.0, lo.0), axis) > 1.0
            {
                let p = json!({"view": frame.id, "a": {"centre": lo.2.pick()}, "b": {"centre": hi.2.pick()}, "overshoot_mm": 8.0});
                run.keyed(s, format!("centre.{}", role(k)), "centre_line", |s, _| {
                    Ok(crate::text(&crate::call(s, "drawing.center_line.add", p)?, "line"))
                });
            }
            // (past an elbow, the run has its own)
            let nozzles: Vec<(NozzleGeom, &str)> =
                run.m.nozzles.iter().flat_map(|g| std::iter::once((g.clone(), "")).chain(g.bend.as_ref().map(|b| (b.tip.clone(), ".run")))).collect();
            for (g, part) in &nozzles {
                let side_on = frame.paper_dir(g.frame.dir).len() > 0.5;
                if !side_on {
                    continue;
                }
                let mine = run.bodies_of(&g.id);
                let along = |c: V3| dot(sub(c, g.frame.origin), g.frame.dir);
                let on_nozzle = |c: V3| {
                    let off = sub(c, g.frame.origin);
                    norm(sub(off, mul(g.frame.dir, dot(off, g.frame.dir)))) < 1e-3
                };
                let ends: Vec<&(V3, f64, crate::refs::BodyEdge)> =
                    circles.iter().filter(|(c, _, e)| mine.contains(&e.body) && on_nozzle(*c)).collect();
                let lo = ends.iter().min_by(|a, b| along(a.0).total_cmp(&along(b.0)));
                let hi = ends.iter().max_by(|a, b| along(a.0).total_cmp(&along(b.0)));
                if let (Some(lo), Some(hi)) = (lo, hi)
                    && along(hi.0) - along(lo.0) > 1.0
                {
                    let p = json!({"view": frame.id, "a": {"centre": lo.2.pick()}, "b": {"centre": hi.2.pick()}, "overshoot_mm": 4.0});
                    run.keyed(s, format!("centre.{}.{}{part}", role(k), g.id), "centre_line", |s, _| {
                        Ok(crate::text(&crate::call(s, "drawing.center_line.add", p)?, "line"))
                    });
                }
            }
        }
    }
}

/// Limpet coils as bands beside the shell (their bodies are left out of the views).
fn coil_bands(s: &mut Session, run: &mut Run, frame: &ViewFrame, basis: &Basis) -> solidcraft_engine::Result<()> {
    let mut scratch = View::new("coil", P2::default(), frame.scale);
    for g in &run.m.supports {
        vessel_views::coil_band(run.m, &mut scratch, g, frame.scale);
    }
    let mut strokes = Strokes::default();
    for e in &scratch.edges {
        if let Edge::Polyline { points, closed } = &e.edge {
            let mut pts: Vec<P2> = points.iter().map(|p| frame.plane(model_point(basis, *p))).map(|q| P2::new(q[0], q[1])).collect();
            if *closed && let Some(f) = pts.first().copied() {
                pts.push(f);
            }
            strokes.polylines.push(pts);
        }
    }
    if strokes.polylines.is_empty() {
        return Ok(());
    }
    let sheet = run.reg.sheets.get("ga").cloned().unwrap_or_default();
    let made = strokes.draw(s, &frame.id, "Limpet coil", &sheet)?;
    run.reg.data.extend(made);
    Ok(())
}

/// The analytic tables (all but the revisions, which are the drawing's own) on the sheet.
fn tables(s: &mut Session, run: &mut Run, sheet: &str) -> solidcraft_engine::Result<()> {
    let mut p = PaperPlotter::new();
    for t in run.sheet.tables.iter().filter(|t| t.kind != TableKind::Revisions) {
        plot::plot_table(&mut p, t)?;
    }
    if p.out.is_empty() {
        return Ok(());
    }
    let made = p.out.draw(s, sheet, "Tables", sheet)?;
    run.reg.data.extend(made);
    Ok(())
}

/// The vessel's revisions as the drawing's revision rows (one made for each the drawing lacks;
/// rows edited or added by hand stay) and its revision table where the analytic one was.
fn revisions(s: &mut Session, run: &mut Run, sheet: &str) -> solidcraft_engine::Result<()> {
    let rows: Vec<Value> =
        crate::call(s, "drawing.inspect", json!({}))?.pointer("/revisions/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let checker = run.sheet.title_block.checked_by.clone();
    for r in &run.m.doc.revisions.clone() {
        let key = format!("revision.{}", r.rev);
        run.seen.insert(key.clone());
        if run.reg.removed.contains(&key) {
            continue;
        }
        if let Some(item) = run.reg.items.get(&key) {
            if !rows.iter().any(|row| crate::text(row, "row").as_deref() == Some(item.id.as_str())) {
                run.reg.items.remove(&key);
                run.reg.removed.push(key);
            }
            continue;
        }
        if rows.iter().any(|row| crate::text(row, "revision").as_deref() == Some(r.rev.as_str())) {
            continue;
        }
        let made = crate::call(
            s,
            "drawing.revision.add",
            json!({"set": {"revision": r.rev, "description": r.desc.to_ascii_uppercase(), "designer": r.by, "checker": checker, "date": r.date}}),
        )?;
        if let Some(id) = crate::text(&made, "row") {
            run.reg.items.insert(key, Item { kind: "revision".into(), id, hash: String::new() });
        }
    }
    if !run.sheet.tables.iter().any(|t| t.kind == TableKind::Revisions) {
        return Ok(());
    }
    // Right above the title block, its right edge on the border's, where the analytic one was.
    let p = json!({"sheet": sheet, "kind": "revision", "set": {"place": {"anchor": {"corner": "bottom_right", "offset_mm": [0.0, title_block::SIZE[1] + 4.0]}}}});
    run.keyed(s, "table.revisions".into(), "table", |s, _| Ok(crate::text(&crate::call(s, "drawing.table.add", p)?, "table")));
    Ok(())
}

/// The nozzle orientation (the analytic plan with its angles and marks) on a sheet of its own.
fn orientation(s: &mut Session, run: &mut Run, _size: &str) -> solidcraft_engine::Result<()> {
    if run.m.nozzles.is_empty() || run.reg.removed.iter().any(|k| k == "sheet.orientation") {
        return Ok(());
    }
    if let Some(id) = run.reg.sheets.get("orientation").cloned()
        && !sheets(s).iter().any(|(i, _)| *i == id)
    {
        run.reg.sheets.remove("orientation");
        run.reg.removed.push("sheet.orientation".into());
        return Ok(());
    }
    let paper = "A3";
    let sheet = ensure_sheet(s, run, "orientation", paper, "NOZZLE ORIENTATION")?;
    let (w, h) = (420.0, 297.0);
    // Above the title block, inside the border.
    let area = (P2::new(25.0, 10.0 + title_block::SIZE[1] + 22.0), P2::new(w - 15.0, h - 15.0));
    let mut chosen: Option<View> = None;
    for d in ga::SCALES {
        let scale = 1.0 / d;
        let mut v = vessel_views::plan(run.m, scale)?;
        triya_drawing::dims::plan(run.m, &mut v);
        let Some((lo, hi)) = ga::extent(&v) else { continue };
        if hi.x - lo.x <= area.1.x - area.0.x && hi.y - lo.y <= area.1.y - area.0.y {
            let c = P2::new((area.0.x + area.1.x) / 2.0, (area.0.y + area.1.y) / 2.0);
            v.origin = c.sub(P2::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0));
            v.title = "NOZZLE ORIENTATION".into();
            chosen = Some(v);
            break;
        }
    }
    let Some(v) = chosen else {
        run.warn("the nozzle orientation does not fit an A3 sheet at 1:1000".into());
        return Ok(());
    };
    // The sheet has no view to read its scale from: its scale cell says the diagram's.
    crate::call(s, "drawing.sheet.set", json!({"sheet": sheet, "title_block_overrides": {"scale": scale_text(v.scale)}}))?;
    let mut p = PaperPlotter::new();
    plot::plot_view(&mut p, &v)?;
    let made = p.out.draw(s, &sheet, "Nozzle orientation", &sheet)?;
    run.reg.data.extend(made);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimension_texts_keep_their_words_round_the_value() {
        assert_eq!(number_in("2500", 2500.0), Some((0, 4, 0)));
        assert_eq!(number_in("TL-TL 9000", 9000.2), Some((6, 10, 0)));
        assert_eq!(number_in("N1 ELEV 1250.5", 1250.5), Some((8, 14, 1)));
        assert_eq!(number_in("2X 300", 600.0), None);
        let b = Basis::new([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(view_param(&b), json!({"direction": [0.0, 1.0, 0.0], "up": [0.0, 0.0, 1.0]}));
    }
}
