// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! On the 3D view (Plan-2 C.3): the place tool's ghost, handles on the selected nozzle, mark
//! labels, and x-ray. All of it is analytic: the ghost and the handles come from the same
//! `triya_vessel::nozzle` geometry the generator builds from, projected with upstream's
//! camera (`viewport::projection`), so they move at once while the solid regenerates behind.
//!
//! - **Place tool**: the pointer's ray meets the vessel (`triya_vessel::shapes::pick`); a ghost
//!   nozzle shows where a click drops it, snapped to 5° and 10 mm (Shift: 22.5° and 50 mm). The
//!   click runs `vessel.place` (on a head: the ray itself, the nozzle parallel to the axis).
//! - **Handles** on the selected nozzle: the elevation arrow (along the vessel axis), the
//!   azimuth knob (round the shell), the projection arrow (along the nozzle). A drag previews,
//!   the release commits one `vessel.move` / `vessel.set`; with Ctrl held it is a `vessel.copy`.
//! - **Marks**: each attachment's mark beside it.
//! - **X-ray**: the view's hidden-edges style while on (restored when the workspace is left).

use cad_geom::det::DetMath as _;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, vec2};
use serde_json::json;
use solidcraft_engine::kernel::api::Vec3;
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use solidcraft_ui_egui::viewport::Proj;
use triya_stdlib::{FlangeKind, TableSet};
use triya_vessel::eval::{Resolved, Seat, Station};
use triya_vessel::model::{Attachment, AttachmentKind, Frame, VesselDoc};
use triya_vessel::nozzle::{self, NozzleGeom, V3};

use super::edits::{self, Action, fmt_num};
use super::nozzle_panel::CLASSES;
use super::units::snap_to;
use super::workspace::publish;
use super::{VesselPanel, tree};

/// The place tool's state.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceTool {
    /// `nozzle`, `manway`, `saddle`, `lifting_lug`, `clip`.
    pub kind: &'static str,
    /// Where the pointer meets the vessel, snapped (host, axial from the datum, angle).
    pub hover: Option<Spot>,
}

impl PlaceTool {
    pub fn new(kind: &str) -> PlaceTool {
        let kind = super::workspace::PLACE_KINDS.iter().map(|(_, k, _)| *k).find(|k| *k == kind).unwrap_or("nozzle");
        PlaceTool { kind, hover: None }
    }

    /// The attachment kind the command makes.
    pub fn attachment_kind(&self) -> &'static str {
        if self.kind == "manway" { "nozzle" } else { self.kind }
    }
}

/// A spot on the vessel.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub host: String,
    pub host_kind: &'static str,
    /// A nozzle here goes on a head (or an end cover): by its azimuth and distance from the axis.
    pub on_head: bool,
    pub axial_mm: f64,
    pub angle_deg: f64,
    pub radius_mm: f64,
    /// The ray that found it (heads place along it).
    pub ray: (V3, V3),
}

/// What a drag changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragWhat {
    /// An attachment's elevation (mm from the datum).
    Axial,
    /// An attachment's azimuth.
    Angle,
    /// A nozzle's projection.
    Projection,
    /// An element's length (a seam on the strip).
    Length,
    /// A shell nozzle's tilt about the circumferential tangent (degrees; 0 is radial).
    Tilt,
}

/// A drag in progress: the item, what changes, its value now.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub id: String,
    pub what: DragWhat,
    pub start: f64,
    pub value: f64,
    /// Ctrl held: the release copies instead of moving.
    pub copy: bool,
    /// Where the pointer went down (egui forgets it in the frame of the release).
    pub from: Option<Pos2>,
}

impl Drag {
    /// How far the pointer is from where the drag began; `None` once it is gone (a lifted finger).
    pub fn total(&self, ctx: &egui::Context) -> Option<egui::Vec2> {
        Some(ctx.input(|i| i.pointer.interact_pos())? - self.from?)
    }

    /// The command its release runs.
    pub fn commit(&self, doc: &VesselDoc) -> Option<Action> {
        if (self.value - self.start).abs() < 1e-6 {
            return None;
        }
        let delta = self.value - self.start;
        match (self.what, self.copy) {
            (DragWhat::Axial, false) => Some(Action { id: "vessel.move", params: json!({"ids": self.id, "to": {"axial_mm": self.value}}) }),
            (DragWhat::Angle, false) => Some(Action { id: "vessel.move", params: json!({"ids": self.id, "to": {"angle_deg": self.value}}) }),
            (DragWhat::Axial, true) => Some(Action { id: "vessel.copy", params: json!({"ids": self.id, "by": {"axial_mm": delta}}) }),
            (DragWhat::Angle, true) => Some(Action { id: "vessel.copy", params: json!({"ids": self.id, "by": {"angle_deg": delta}}) }),
            (DragWhat::Projection, _) => edits::attachment_field(doc, &self.id, &["projection", "mm"], Some(json!(self.value))),
            (DragWhat::Tilt, _) => {
                let frame = if self.value.abs() < 1e-9 { json!({"type": "radial"}) } else { json!({"type": "tilted", "tilt_deg": self.value}) };
                edits::attachment_field(doc, &self.id, &["frame"], Some(frame))
            }
            (DragWhat::Length, _) => {
                let e = doc.element(&self.id)?;
                let field = match e.kind {
                    triya_vessel::model::ElementKind::Skirt { .. } => "height_mm",
                    _ => "length_mm",
                };
                edits::element_field(doc, &self.id, &[field], Some(json!(self.value)))
            }
        }
    }
}

/// The document as the drag in progress would leave it (for the analytic views), and its stations.
pub fn preview(p: &VesselPanel) -> Option<(VesselDoc, Resolved)> {
    let mut doc = p.doc.clone()?;
    if let Some(d) = &p.drag
        && !d.copy
    {
        apply(&mut doc, p.resolved(), d);
    }
    let r = triya_vessel::eval::resolve(&doc).ok().or_else(|| p.resolved().cloned())?;
    Some((doc, r))
}

fn apply(doc: &mut VesselDoc, r: Option<&Resolved>, d: &Drag) {
    use triya_vessel::model::ElementKind;
    if d.what == DragWhat::Length {
        if let Some(e) = doc.elements.iter_mut().find(|e| e.id == d.id) {
            match &mut e.kind {
                ElementKind::Cylinder { length_mm, .. } | ElementKind::Cone { length_mm, .. } => *length_mm = d.value,
                ElementKind::Skirt { height_mm, .. } => *height_mm = d.value,
                _ => {}
            }
        }
        return;
    }
    let Some(i) = doc.attachments.iter().position(|a| a.id == d.id) else { return };
    if d.what == DragWhat::Axial {
        // As the release's `vessel.move` does: onto the course it has reached.
        if let Some(r) = r {
            let mut a = doc.attachments[i].clone();
            triya_vessel::place::move_along(doc, r, &mut a, d.value);
            doc.attachments[i] = a;
        }
        return;
    }
    let a = &mut doc.attachments[i];
    match d.what {
        DragWhat::Angle => a.angle_deg = d.value.rem_euclid(360.0),
        DragWhat::Projection => {
            if let AttachmentKind::Nozzle { projection, .. } = &mut a.kind {
                projection.mm = d.value;
            }
        }
        DragWhat::Tilt => {
            a.frame = if d.value.abs() < 1e-9 { Frame::Radial } else { Frame::Tilted { tilt_deg: d.value } };
        }
        DragWhat::Length | DragWhat::Axial => {}
    }
}

/// Whether what `d` drags can be there: a nozzle that has a place at this value (one dragged along
/// the vessel stays on its shell, it does not jump to the middle of a head).
fn fits(p: &VesselPanel, d: &Drag) -> bool {
    let (Some(doc), Some(tables)) = (&p.doc, &p.tables) else { return true };
    let mut doc = doc.clone();
    apply(&mut doc, p.resolved(), d);
    let Ok(r) = triya_vessel::eval::resolve(&doc) else { return false };
    let Some(a) = doc.attachments.iter().find(|a| a.id == d.id) else { return true };
    if !matches!(a.kind, AttachmentKind::Nozzle { .. }) {
        return true;
    }
    let seated = d.what != DragWhat::Axial || r.station(&a.host).and_then(|s| s.takes()) == Some(Seat::Shell);
    seated && nozzle::resolve(&doc, &r, a, tables).is_ok()
}

/// An attachment's elevation from the datum.
pub fn elevation(r: &Resolved, a: &Attachment) -> f64 {
    let from = r.station(&a.host).map_or(0.0, |s| s.z_from);
    match a.axial.reference {
        triya_vessel::model::AxialRef::Datum => a.axial.mm,
        triya_vessel::model::AxialRef::HostFrom => a.axial.mm + from,
    }
}

fn v3(p: V3) -> Vec3 {
    Vec3 { x: p[0], y: p[1], z: p[2] }
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// A nozzle's outline: the neck from the shell to the face and the flange; past an elbow, the
/// elbow and the run.
fn draw_nozzle(painter: &egui::Painter, proj: &Proj, g: &NozzleGeom, stroke: Stroke) {
    let line = |pts: Vec<V3>| {
        painter.add(egui::Shape::line(pts.into_iter().filter_map(|p| proj.to_screen(v3(p))).collect(), stroke));
    };
    let f = &g.frame;
    let r = g.neck_od / 2.0;
    let rim = |s: f64, r: f64| (0..=48).map(|i| add(f.at(s), g.rim(r, f64::from(i) / 48.0 * std::f64::consts::TAU))).collect::<Vec<V3>>();
    for s in [f.s_outer, g.s_neck_end] {
        line(rim(s, r));
    }
    for k in 0..4 {
        let off = g.rim(r, f64::from(k) * std::f64::consts::FRAC_PI_2);
        line(vec![add(f.at(f.s_outer), off), add(f.at(g.s_neck_end), off)]);
    }
    if let Some(fl) = &g.flange {
        for s in [g.s_face, g.s_face - fl.thickness] {
            line(rim(s, fl.od / 2.0));
        }
    }
    if let Some(b) = &g.bend {
        for wall in triya_drawing::shaped::elbow_walls(g, b) {
            line(wall);
        }
        draw_nozzle(painter, proj, &b.tip, stroke);
    }
}

/// A circle of radius `r` about `c` square to the unit `n`, on the screen.
fn circle(proj: &Proj, c: V3, n: V3, r: f64) -> Vec<Pos2> {
    let (u, v) = nozzle::perpendiculars(n);
    (0..=48)
        .filter_map(|i| {
            let a = i as f64 / 48.0 * std::f64::consts::TAU;
            proj.to_screen(v3(add(c, add(mul(u, r * a.det_cos()), mul(v, r * a.det_sin())))))
        })
        .collect()
}

/// Is `pos` over the bare 3D view (no panel, card or window on it)?
fn over_view(ctx: &egui::Context, view: Rect, pos: Pos2) -> bool {
    view.contains(pos) && ctx.layer_id_at(pos).is_none_or(|l| l.order == egui::Order::Background)
}

/// The spot under the pointer, snapped.
fn spot_at(doc: &VesselDoc, r: &Resolved, ray: (V3, V3), coarse: bool, units: super::units::Units) -> Option<Spot> {
    let hit = triya_vessel::shapes::pick(doc, r, ray.0, ray.1)?;
    let angle_step = if coarse { 22.5 } else { 5.0 };
    let angle = edits::snap(hit.angle_deg.unwrap_or(0.0), angle_step);
    Some(Spot {
        on_head: r.station(&hit.host).and_then(|s| s.takes()) == Some(Seat::Head),
        host: hit.host,
        host_kind: hit.kind,
        axial_mm: snap_to(hit.axial_mm, units.snap_mm(coarse)),
        angle_deg: angle,
        radius_mm: snap_to(hit.radius_mm, units.snap_mm(coarse)),
        ray,
    })
}

/// What the place tool can set, with its label and tip.
pub const PLACE_TYPES: [(&str, &str, &str); 9] = [
    ("wn", "Weld neck", "A pipe neck with a weld neck flange"),
    ("so", "Slip-on", "A pipe neck with a slip-on flange"),
    ("th", "Threaded flange", "A pipe neck screwed into its flange"),
    ("lwn", "Long weld neck", "Neck and flange in one forging"),
    ("studding", "Studding outlet", "A thick ring on the shell, its face drilled and tapped for studs"),
    ("coupling", "Coupling", "A socket-weld half coupling (ASME B16.11)"),
    ("weldolet", "Weldolet", "A weld-on branch outlet (MSS SP-97)"),
    ("weld_end", "Weld end", "No flange: the pipe ends bevelled, to weld the piping to"),
    ("oval", "Elliptical manway", "An elliptical opening with its cover inside"),
];

/// The flange kind of a place type that has a flange.
fn place_flange(kind: &str) -> Option<FlangeKind> {
    match kind {
        "wn" => Some(FlangeKind::Wn),
        "so" => Some(FlangeKind::So),
        "th" => Some(FlangeKind::Th),
        "lwn" => Some(FlangeKind::Lwn),
        "studding" => Some(FlangeKind::Studding),
        _ => None,
    }
}

/// The fitting a place type sets, with the picked rating.
fn place_fitting(p: &VesselPanel) -> Option<serde_json::Value> {
    let mut f = edits::default_fitting(p.place_type)?;
    match p.place_type {
        "coupling" => f["class"] = json!(p.place_coupling),
        _ => f["weight"] = json!(p.place_weight),
    }
    Some(f)
}

/// The standard's name for a flange of size `nps` ([`edits::default_flange`]).
fn place_standard(nps: &str) -> String {
    edits::default_flange(nps, 150)["standard"].as_str().unwrap_or("B16.5").to_string()
}

/// The tables have what the place tool would set in size `nps` (in any flange class).
fn place_has(p: &VesselPanel, tables: &TableSet, nps: &str) -> bool {
    match (place_fitting(p), place_flange(p.place_type)) {
        (Some(f), _) => edits::fitting_in_tables(tables, &f, nps),
        (_, Some(k)) => CLASSES.iter().any(|(c, _)| edits::flange_in_tables(tables, &place_standard(nps), nps, *c, k)),
        _ => true,
    }
}

/// Move the picked size, then the class, to the nearest ones the tables have for the picked type.
pub fn settle_place(p: &mut VesselPanel, tables: &TableSet) {
    if let Some(n) = edits::nearest_size(&edits::sizes(tables), &p.place_nps, |n| place_has(p, tables, n)) {
        p.place_nps = n;
    }
    if let Some(k) = place_flange(p.place_type) {
        let std = place_standard(&p.place_nps);
        let has = |c: u32| edits::flange_in_tables(tables, &std, &p.place_nps, c, k);
        if let Some((c, _)) = CLASSES.iter().filter(|(c, _)| has(*c)).min_by_key(|(c, _)| c.abs_diff(p.place_class)) {
            p.place_class = *c;
        }
    }
}

/// The new attachment's fields for the place tool (the type, size and class picked for nozzles).
pub fn place_fields(p: &VesselPanel, kind: &str) -> serde_json::Value {
    let mut fields = match kind {
        "nozzle" if p.place_type == "oval" => {
            let (long, short, wall) = edits::OVAL_START;
            json!({"nps": "16", "schedule": null, "neck_type": "rolled", "neck_thk_mm": wall, "oval": {"long_mm": long, "short_mm": short},
                "manway": {}, "flange": null})
        }
        "nozzle" => match (place_fitting(p), place_flange(p.place_type)) {
            (Some(f), _) => json!({"nps": p.place_nps, "fitting": f, "attach": "set_on", "flange": null}),
            (_, Some(k)) => {
                let mut v = json!({"nps": p.place_nps, "schedule": "STD", "flange": edits::default_flange(&p.place_nps, p.place_class)});
                v["flange"]["type"] = json!(k);
                if k == FlangeKind::Lwn {
                    v["neck_type"] = json!("lwn");
                }
                v
            }
            _ => json!({"nps": p.place_nps, "schedule": "STD", "flange": null, "weld_prep": edits::default_weld_prep()}),
        },
        "manway" => json!({
            "nps": "20", "schedule": "STD", "manway": {"davit": true},
            "flange": edits::default_flange("20", p.place_class),
        }),
        _ => json!({}),
    };
    let padded = kind == "manway" || (kind == "nozzle" && place_fitting(p).is_none());
    if p.place_pad && padded {
        fields["pad"] = edits::default_pad();
    }
    fields
}

/// The frame a nozzle is placed with: along the vessel's axis on heads and radial on shells, or,
/// when picked in the toolbar, square to the head's or cone's surface.
fn place_frame(p: &VesselPanel, host: Option<&Station>, s: &Spot, radius_mm: f64) -> serde_json::Value {
    match (s.on_head, p.place_normal) {
        (true, true) => json!({"type": "head_radial_at_r", "radius_mm": radius_mm}),
        (true, false) => json!({"type": "parallel_to_axis", "radius_mm": radius_mm}),
        (false, true) if host.is_some_and(|st| st.kind == "cone") => json!({"type": "square_to_wall"}),
        (false, _) => json!({"type": "radial"}),
    }
}

/// The command a click with the place tool runs at `s`.
pub fn place_action(p: &VesselPanel, tool: &PlaceTool, s: &Spot) -> Action {
    let kind = tool.attachment_kind();
    let mut params = json!({"kind": kind, "attachment": place_fields(p, tool.kind)});
    // A manway takes the next free `M` mark (as `vessel.renumber` gives manways).
    if tool.kind == "manway"
        && let Some(doc) = p.doc.as_ref()
    {
        let used = |m: &str| doc.attachments.iter().any(|a| tree::mark(a) == m || a.id == m);
        if let Some(m) = (1..1000).map(|k| format!("M{k}")).find(|m| !used(m)) {
            params["mark"] = json!(m);
        }
    }
    if s.on_head && kind == "nozzle" {
        // On a head, snapped like the shell: the azimuth and the distance from the axis.
        params["at"] = json!({"host": s.host, "angle_deg": s.angle_deg});
        params["attachment"]["axial"] = json!({"ref": "host_from", "mm": 0.0});
        params["attachment"]["frame"] = place_frame(p, None, s, s.radius_mm);
    } else if s.host_kind == "head" {
        params["ray"] = json!({"origin": s.ray.0, "dir": s.ray.1});
    } else {
        params["at"] = json!({"host": s.host, "axial_mm": s.axial_mm, "angle_deg": s.angle_deg});
        if kind == "nozzle" {
            params["attachment"]["frame"] = place_frame(p, p.resolved().and_then(|r| r.station(&s.host)), s, 0.0);
        }
    }
    Action { id: "vessel.place", params }
}

/// The ghost attachment at a spot (a nozzle of the picked size), for drawing.
fn ghost(p: &VesselPanel, doc: &VesselDoc, r: &Resolved, tool: &PlaceTool, s: &Spot) -> Option<NozzleGeom> {
    if tool.attachment_kind() != "nozzle" {
        return None;
    }
    let tables = p.tables.as_deref()?;
    let host = r.station(&s.host)?;
    let mut v = place_fields(p, tool.kind);
    v["id"] = json!("ghost");
    v["kind"] = json!("nozzle");
    v["host"] = json!(s.host);
    v["angle_deg"] = json!(s.angle_deg);
    if s.on_head {
        v["axial"] = json!({"ref": "host_from", "mm": 0.0});
        v["frame"] = place_frame(p, None, s, (s.radius_mm * 10.0).floor() / 10.0);
    } else {
        v["axial"] = json!({"ref": "host_from", "mm": s.axial_mm - host.z_from});
        v["frame"] = place_frame(p, Some(host), s, 0.0);
    }
    let start = v.get("projection").is_none();
    if start {
        v["projection"] = json!({"from": "od", "mm": 0.0});
    }
    let mut a: Attachment = serde_json::from_value(v).ok()?;
    if start {
        // What `vessel.place` gives it.
        let fit = nozzle::start_projection(doc, r, &a, tables);
        if let AttachmentKind::Nozzle { projection, .. } = &mut a.kind {
            *projection = fit;
        }
    }
    nozzle::resolve(doc, r, &a, tables).ok()
}

/// Draw the 3D overlay and run the place tool and the handles.
pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context, view: Rect) {
    let Some(vp) = app.viewport.rect else { return };
    let Some((doc, r)) = preview(p) else { return };
    let mut proj = solidcraft_ui_egui::viewport::projection(app, vp);
    if p.framing > 0 {
        p.framing -= 1;
        frame_in(app, &doc, &r, &proj, view);
        proj = solidcraft_ui_egui::viewport::projection(app, vp);
        ctx.request_repaint();
    }
    let t = Tokens::get();
    // Background order: over the 3D view (drawn earlier in that order), under every window and
    // menu (Middle and up), so the marks never cover About, the welcome card or a dialog.
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::unique("triya_view3d"))).with_clip_rect(view);
    let tables = p.tables.clone();
    // Nozzle geometry for marks and the selected one's outline.
    let geoms: Vec<NozzleGeom> = match tables.as_deref() {
        Some(tb) => doc
            .attachments
            .iter()
            .filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            .filter_map(|a| nozzle::resolve(&doc, &r, a, tb).ok())
            .collect(),
        None => Vec::new(),
    };
    // The selected attachment's outline.
    if let Some(sel) = &p.selected_attachment
        && let Some(g) = geoms.iter().find(|g| &g.id == sel)
    {
        draw_nozzle(&painter, &proj, g, Stroke::new(2.0, t.accent));
    }
    // Marks.
    if !p.no_labels {
        for a in &doc.attachments {
            let at = match geoms.iter().find(|g| g.id == a.id) {
                Some(g) => g.tip().frame.at(g.tip().s_face + 40.0),
                None => match support_point(&doc, &r, a) {
                    Some(p) => p,
                    None => continue,
                },
            };
            if let Some(s) = proj.to_screen(v3(at))
                && view.contains(s)
            {
                let selected = p.selected_attachment.as_deref() == Some(a.id.as_str());
                let col = if selected { t.accent } else { t.text };
                let galley = painter.layout_no_wrap(tree::mark(a).to_string(), FontId::proportional(12.0), col);
                let rect = Align2::LEFT_BOTTOM.anchor_size(s + vec2(4.0, -4.0), galley.size()).expand(2.0);
                painter.rect_filled(rect, 3.0, t.panel.gamma_multiply(0.85));
                painter.galley(rect.min + vec2(2.0, 2.0), galley, col);
                publish(&format!("mark:{}", a.id), rect);
            }
        }
    }
    place_tool(p, app, ctx, &proj, &painter, &doc, &r, view);
    handles(p, ctx, &proj, &painter, &doc, &r, &geoms, view);
}

/// A support's or detail's label point: on the shell at its elevation and angle.
fn support_point(doc: &VesselDoc, r: &Resolved, a: &Attachment) -> Option<V3> {
    let st = r.station(&a.host)?;
    let z = elevation(r, a);
    let axis = nozzle::vessel_axis(doc.global.orientation);
    let u = nozzle::azimuth(&doc.global, a.angle_deg);
    let rad = st.r_from.max(st.r_to) + st.thickness + 60.0;
    Some(add(mul(axis, z), mul(u, rad)))
}

#[allow(clippy::too_many_arguments)]
fn place_tool(
    p: &mut VesselPanel,
    app: &mut SolveApp,
    ctx: &egui::Context,
    proj: &Proj,
    painter: &egui::Painter,
    doc: &VesselDoc,
    r: &Resolved,
    view: Rect,
) {
    let Some(mut tool) = p.place.clone() else { return };
    let t = Tokens::get();
    let (pos, coarse, clicked) =
        ctx.input(|i| (i.pointer.hover_pos(), i.modifiers.shift, i.pointer.primary_clicked() && !i.pointer.is_decidedly_dragging()));
    tool.hover = pos.filter(|q| over_view(ctx, view, *q)).and_then(|q| {
        let (o, d) = proj.ray(q);
        spot_at(doc, r, ([o.x, o.y, o.z], [d.x, d.y, d.z]), coarse, p.units)
    });
    if let Some(s) = &tool.hover {
        match ghost(p, doc, r, &tool, s) {
            Some(g) => draw_nozzle(painter, proj, &g, Stroke::new(2.0, t.accent.gamma_multiply(0.8))),
            None => {
                if let Some(q) = pos {
                    painter.circle_stroke(q, 8.0, Stroke::new(2.0, t.accent));
                }
            }
        }
        if let Some(q) = pos {
            let text = if s.on_head {
                format!("{} · R {}", s.host, p.units.show_with(s.radius_mm))
            } else {
                format!("{} · {} · {}°", s.host, p.units.show_with(s.axial_mm), fmt_num(s.angle_deg))
            };
            painter.text(q + vec2(14.0, 14.0), Align2::LEFT_TOP, text, FontId::proportional(12.0), t.accent);
        }
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        if clicked {
            let a = place_action(p, &tool, s);
            p.queue(Some(a));
        }
    }
    let _ = app;
    if p.place.is_some() {
        p.place = Some(tool);
    }
}

/// One of the place tool's lists: (value, label, tip) rows; the pick when it changes.
fn dropdown(ui: &mut egui::Ui, name: &str, shown: &str, width: f32, current: &str, rows: &[(String, String, &str)]) -> Option<String> {
    let mut pick = None;
    let r = egui::ComboBox::from_id_salt(("triya_place", name)).selected_text(shown).width(width).height(super::attach::LIST_H).show_ui(ui, |ui| {
        for (value, label, tip) in rows {
            let mut r = ui.selectable_label(value == current, label);
            publish(&format!("place:{name}:{value}"), r.rect);
            if !tip.is_empty() {
                r = r.on_hover_text(*tip);
            }
            if r.clicked() && value != current {
                pick = Some(value.clone());
            }
        }
    });
    publish(&format!("place:{name}"), r.response.rect);
    pick
}

/// The type, size and class pickers and hints while the place tool runs.
pub fn place_options(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    let Some(tool) = p.place.clone() else { return };
    let name = super::workspace::PLACE_KINDS.iter().find(|(_, k, _)| *k == tool.kind).map_or("Nozzle", |(l, _, _)| *l);
    ui.label(RichText::new(format!("Placing: {name}")).strong());
    if p.pipe_sizes.is_empty() {
        p.pipe_sizes = super::attach::pipe_sizes(app);
    }
    let Some(tables) = p.tables.clone() else { return };
    let before = (p.place_type, p.place_nps.clone(), p.place_class, p.place_coupling, p.place_weight);
    if tool.kind == "nozzle" {
        let label = PLACE_TYPES.iter().find(|(k, ..)| *k == p.place_type).map_or("", |(_, l, _)| *l);
        let types: Vec<(String, String, &str)> = PLACE_TYPES.iter().map(|(k, l, tip)| (k.to_string(), l.to_string(), *tip)).collect();
        if let Some(k) = dropdown(ui, "type", label, 108.0, p.place_type, &types)
            && let Some((k, ..)) = PLACE_TYPES.iter().find(|(x, ..)| *x == k)
        {
            p.place_type = k;
        }
        let sizes: Vec<(String, String, &str)> =
            p.pipe_sizes.iter().filter(|(n, _)| place_has(p, &tables, n)).map(|(n, _)| (n.clone(), format!("NPS {n}"), "")).collect();
        // (an elliptical manway starts at its own size)
        if p.place_type != "oval"
            && let Some(n) = dropdown(ui, "nps", &format!("NPS {}", p.place_nps), 80.0, &p.place_nps, &sizes)
        {
            p.place_nps = n;
        }
    }
    if matches!(tool.kind, "nozzle" | "manway") {
        let (nps, flange) = if tool.kind == "manway" { ("20", Some(FlangeKind::Wn)) } else { (p.place_nps.as_str(), place_flange(p.place_type)) };
        let rating = |c: u32| (c.to_string(), format!("Cl {c}"), "");
        if let Some(k) = flange {
            let std = place_standard(nps);
            let classes: Vec<_> =
                CLASSES.iter().filter(|(c, _)| edits::flange_in_tables(&tables, &std, nps, *c, k)).map(|(c, _)| rating(*c)).collect();
            if let Some(c) = dropdown(ui, "class", &format!("Cl {}", p.place_class), 76.0, &p.place_class.to_string(), &classes) {
                p.place_class = c.parse().unwrap_or(150);
            }
        } else if p.place_type == "coupling" {
            let classes = [rating(3000), rating(6000)];
            if let Some(c) = dropdown(ui, "class", &format!("Cl {}", p.place_coupling), 76.0, &p.place_coupling.to_string(), &classes) {
                p.place_coupling = c.parse().unwrap_or(3000);
            }
        } else if p.place_type == "weldolet" {
            let weights = ["STD", "XS"].map(|w| (w.to_string(), w.to_string(), ""));
            if let Some(w) = dropdown(ui, "class", p.place_weight, 76.0, p.place_weight, &weights) {
                p.place_weight = if w == "XS" { "XS" } else { "STD" };
            }
        }
        if (p.place_type, p.place_nps.clone(), p.place_class, p.place_coupling, p.place_weight) != before && tool.kind == "nozzle" {
            settle_place(p, &tables);
        }
        let padded = tool.kind == "manway" || place_fitting(p).is_none();
        if padded && super::workspace::toggle(ui, p.place_pad, "Pad", "With a reinforcing pad (its size can be changed afterwards)", "place:pad") {
            p.place_pad = !p.place_pad;
        }
        let tip = "On heads and cones: square to the surface, instead of along the vessel's axis (heads) or level (cones)";
        if super::workspace::toggle(ui, p.place_normal, "Square to surface", tip, "place:normal") {
            p.place_normal = !p.place_normal;
        }
    }
    ui.label(RichText::new("Click the vessel · Shift: 22.5° / 50 mm steps · Esc stops").color(t.text_dim).size(11.0));
    if super::workspace::button(ui, "Done", "Stop placing (Esc)", "place:done") {
        p.place = None;
    }
}

use egui::RichText;

/// One handle: a knob the pointer can drag without turning the view.
fn knob(ctx: &egui::Context, name: &str, at: Pos2, colour: Color32) -> egui::Response {
    let id = egui::Id::unique(("triya_handle", name));
    let size = 18.0;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(at - vec2(size / 2.0, size / 2.0))
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::drag());
            let hot = resp.hovered() || resp.dragged();
            ui.painter().circle(rect.center(), if hot { 8.0 } else { 6.5 }, colour, Stroke::new(1.5, Color32::WHITE));
            publish(&format!("handle:{name}"), rect);
            resp.on_hover_cursor(egui::CursorIcon::Grab)
        })
        .inner
}

/// Screen pixels per mm along `dir` at world point `at`, and the screen direction.
fn screen_axis(proj: &Proj, at: V3, dir: V3) -> Option<(f32, egui::Vec2)> {
    let a = proj.to_screen(v3(at))?;
    let b = proj.to_screen(v3(add(at, mul(dir, 100.0))))?;
    let d = b - a;
    let len = d.length();
    (len > 1e-3).then(|| (len / 100.0, d / len))
}

/// Screen pixels per mm at `at` across the line of sight. A nozzle that points at the viewer shows a
/// small part of it: a few pixels would drag its face a metre.
fn full_scale(proj: &Proj, at: V3) -> f32 {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].iter().filter_map(|d| screen_axis(proj, at, *d)).map(|(p, _)| p).fold(0.0, f32::max)
}

#[allow(clippy::too_many_arguments)]
fn handles(
    p: &mut VesselPanel,
    ctx: &egui::Context,
    proj: &Proj,
    painter: &egui::Painter,
    doc: &VesselDoc,
    r: &Resolved,
    geoms: &[NozzleGeom],
    view: Rect,
) {
    if p.place.is_some() {
        return;
    }
    let t = Tokens::get();
    let Some(sel) = p.selected_attachment.clone() else { return };
    let Some(a) = doc.attachments.iter().find(|a| a.id == sel) else { return };
    let Some(g) = geoms.iter().find(|g| g.id == sel) else { return };
    let on_head = matches!(a.frame, Frame::ParallelToAxis { .. } | Frame::HeadRadialAtR { .. });
    let axis = nozzle::vessel_axis(doc.global.orientation);
    let base = g.frame.at(g.frame.s_outer);
    let (ctrl, coarse) = ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift));
    let lstep = p.units.snap_mm(coarse);
    let astep = if coarse { 22.5 } else { 5.0 };
    let pointer = ctx.pointer_interact_pos();
    // Elevation arrow: along the vessel axis, beside the nozzle's root.
    // (a nozzle on another nozzle is placed along and about that one: by its fields)
    let child = doc.parent_nozzle(a).is_some();
    if !on_head
        && !child
        && let Some((ppmm, dir)) = screen_axis(proj, base, axis)
    {
        let side = proj.to_screen(v3(add(base, mul(g.frame.dir, g.neck_od))));
        if let Some(at) = side.filter(|s| view.contains(*s)) {
            painter.arrow(at, dir * 36.0, Stroke::new(2.0, t.accent));
            painter.arrow(at, -dir * 36.0, Stroke::new(2.0, t.accent));
            // At the arrow's tip: its middle is where a radial nozzle's azimuth knob is.
            let resp = knob(ctx, "elevation", at - dir * 36.0, t.accent);
            let z = elevation(r, a);
            drag(p, &resp, &sel, DragWhat::Axial, z, ctrl, |start, d| snap_to(start + f64::from(d.dot(dir)) / f64::from(ppmm), lstep));
        }
    }
    // Azimuth knob: on a ring round the shell at the nozzle's elevation.
    if let Some(st) = r.station(&a.host).filter(|_| !child) {
        let rr = st.r_from.max(st.r_to) + st.thickness + g.neck_od;
        let z = nozzle::dot(base, axis);
        let ring_c = mul(axis, z);
        painter.add(egui::Shape::dashed_line(&circle(proj, ring_c, axis, rr), Stroke::new(1.0, t.accent.gamma_multiply(0.6)), 6.0, 4.0));
        let u = nozzle::azimuth(&doc.global, a.angle_deg);
        if let Some(at) = proj.to_screen(v3(add(ring_c, mul(u, rr)))).filter(|s| view.contains(*s)) {
            let resp = knob(ctx, "azimuth", at, t.accent);
            if (resp.dragged() || resp.drag_stopped())
                && let Some(q) = pointer
            {
                // The ring point nearest the pointer.
                let mut best = (f32::INFINITY, a.angle_deg);
                for i in 0..720 {
                    let ang = i as f64 * 0.5;
                    if let Some(s) = proj.to_screen(v3(add(ring_c, mul(nozzle::azimuth(&doc.global, ang), rr)))) {
                        let d = (s - q).length();
                        if d < best.0 {
                            best = (d, ang);
                        }
                    }
                }
                let value = edits::snap(best.1, astep);
                drag_to(p, &resp, &sel, DragWhat::Angle, a.angle_deg, Some(value), ctrl);
            } else {
                drag_to(p, &resp, &sel, DragWhat::Angle, a.angle_deg, None, ctrl);
            }
        }
    }
    // Projection arrow: along the nozzle at its face.
    if let AttachmentKind::Nozzle { projection, .. } = &a.kind
        && let end = g.bend.as_ref().map_or(g.s_face, |b| b.s_corner)
        && let Some((ppmm, dir)) = screen_axis(proj, g.frame.at(end), g.frame.dir)
        && ppmm > 0.35 * full_scale(proj, base)
        && let Some(at) = proj.to_screen(v3(g.frame.at(end + 30.0))).filter(|s| view.contains(*s))
    {
        painter.arrow(at, dir * 30.0, Stroke::new(2.0, t.warning));
        // (at the arrow's tip, clear of the azimuth knob near a short nozzle's face)
        let resp = knob(ctx, "projection", at + dir * 30.0, t.warning);
        drag(p, &resp, &sel, DragWhat::Projection, projection.mm, false, |start, d| {
            snap_to(start + f64::from(d.dot(dir)) / f64::from(ppmm), lstep).max(0.0)
        });
    }
    // Tilt knob: beside the face, along the vessel axis; dragging along the axis tilts the nozzle
    // about the circumferential tangent (radial and tilted shell nozzles).
    let tilt = match a.frame {
        _ if child => None,
        Frame::Radial => Some(0.0),
        Frame::Tilted { tilt_deg } => Some(tilt_deg),
        _ => None,
    };
    if let (Some(tilt), AttachmentKind::Nozzle { .. }) = (tilt, &a.kind)
        && let Some((_, dir)) = screen_axis(proj, g.frame.at(g.s_face), axis)
        && let Some(face) = proj.to_screen(v3(g.frame.at(g.s_face)))
    {
        let at = face + dir * 44.0;
        if view.contains(at) {
            painter.line_segment([face, at], Stroke::new(1.0, t.accent.gamma_multiply(0.6)));
            let resp = knob(ctx, "tilt", at, t.accent);
            let tstep = if coarse { 15.0 } else { 5.0 };
            drag(p, &resp, &sel, DragWhat::Tilt, tilt, false, |start, d| snap_to(start + f64::from(d.dot(dir)) * 0.5, tstep).clamp(-85.0, 85.0));
        }
    }
    if let Some(d) = &p.drag
        && let Some(q) = pointer
    {
        let text = match d.what {
            DragWhat::Angle => format!("{}°", fmt_num(d.value)),
            DragWhat::Tilt => format!("tilt {}°", fmt_num(d.value)),
            _ => p.units.show_with(d.value),
        };
        let text = if d.copy { format!("Copy to {text}") } else { text };
        painter.text(q + vec2(16.0, -16.0), Align2::LEFT_BOTTOM, text, FontId::proportional(13.0), t.accent);
    }
}

/// Follow a handle's drag: the value is `f(start, total drag)`; the release commits.
pub(super) fn drag(
    p: &mut VesselPanel,
    resp: &egui::Response,
    id: &str,
    what: DragWhat,
    current: f64,
    copy: bool,
    f: impl Fn(f64, egui::Vec2) -> f64,
) {
    if resp.drag_started() {
        begin(p, resp, id, what, current, copy);
    }
    let value = p.drag.as_ref().filter(|d| d.id == id && d.what == what).and_then(|d| Some(f(d.start, d.total(&resp.ctx)?)));
    drag_to(p, resp, id, what, current, value, copy);
}

fn begin(p: &mut VesselPanel, resp: &egui::Response, id: &str, what: DragWhat, current: f64, copy: bool) {
    let from = resp.ctx.input(|i| i.pointer.press_origin());
    p.drag = Some(Drag { id: id.to_string(), what, start: current, value: current, copy, from });
}

/// Follow a drag whose value the pointer gives (`None`: no pointer now, the last value holds).
fn drag_to(p: &mut VesselPanel, resp: &egui::Response, id: &str, what: DragWhat, current: f64, value: Option<f64>, copy: bool) {
    if resp.drag_started() && p.drag.as_ref().is_none_or(|d| d.id != id || d.what != what) {
        begin(p, resp, id, what, current, copy);
    }
    if (resp.dragged() || resp.drag_stopped())
        && let Some(old) = p.drag.clone().filter(|d| d.id == id && d.what == what)
    {
        let next = Drag { value: value.unwrap_or(old.value), copy, ..old.clone() };
        // Past what the vessel has room for, it stops at the last place that fits.
        p.drag = Some(if next.value == old.value || fits(p, &next) { next } else { Drag { copy, ..old } });
    }
    if resp.drag_stopped() && p.drag.as_ref().is_some_and(|d| d.id == id && d.what == what) {
        release(p);
    }
}

/// The drag is over: run its command.
fn release(p: &mut VesselPanel) {
    if let (Some(d), Some(doc)) = (p.drag.take(), p.doc.clone()) {
        p.queue(d.commit(&doc));
    }
}

/// Call once the workspace is drawn: ends a drag whose handle was not there to see the release (it
/// left the view, or its nozzle could not be drawn at that value).
pub(super) fn end_drag(p: &mut VesselPanel, ctx: &egui::Context) {
    if p.drag.is_some() && !ctx.input(|i| i.pointer.any_down()) {
        release(p);
    }
}

/// The share of the free part of the view a framed vessel takes (its nozzles and marks stand out of
/// the box it is measured by).
const FRAME_SHARE: f32 = 0.8;
/// Frames a framing goes on for: upstream fits a design's first bodies to its own panels a frame or
/// two after they arrive, and a perspective view needs a second pass.
pub const FRAMING: u8 = 6;

/// Frame the whole vessel in the middle of `view`, the part of the viewport the docks leave free
/// (upstream's fit knows its own panels only, and put the vessel behind the elevation strip).
fn frame_in(app: &mut SolveApp, doc: &VesselDoc, r: &Resolved, proj: &Proj, view: Rect) {
    let rad = r.stations.iter().map(|s| s.r_from.max(s.r_to) + s.thickness).fold(0.0, f64::max);
    let axis = nozzle::vessel_axis(doc.global.orientation);
    let (u, v) = nozzle::perpendiculars(axis);
    let middle = mul(axis, (r.z_min + r.z_max) / 2.0);
    let corners = [r.z_min, r.z_max]
        .into_iter()
        .flat_map(|z| [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(a, b)| add(mul(axis, z), add(mul(u, a * rad), mul(v, b * rad)))));
    let mut seen = Rect::NOTHING;
    for c in corners {
        let Some(at) = proj.to_screen(v3(c)) else { return };
        seen.extend_with(at);
    }
    let (right, up, _) = proj.cam.basis();
    let (right, up) = ([right.x, right.y, right.z], [up.x, up.y, up.z]);
    let (Some((ppmm, _)), Some(at)) = (screen_axis(proj, middle, right), proj.to_screen(v3(middle))) else { return };
    let centre = proj.rect.center();
    if !(seen.is_finite() && seen.is_positive() && view.is_positive() && ppmm > 0.0) {
        return;
    }
    let k = f64::from((view.width() / seen.width()).min(view.height() / seen.height()) * FRAME_SHARE);
    // The box's middle on the screen is a little off the vessel's own.
    let off = seen.center() - at;
    let want = view.center() - centre - off * k as f32;
    let per_px = 1.0 / (f64::from(ppmm) * k);
    let target = add(middle, add(mul(right, -f64::from(want.x) * per_px), mul(up, f64::from(want.y) * per_px)));
    let distance = app.cam.distance / k;
    if target.iter().all(|x| x.is_finite()) && distance.is_finite() && distance > 0.0 {
        app.cam_anim = None;
        app.cam.target = v3(target);
        app.cam.distance = distance;
    }
}

/// X-ray is on (the view shows hidden edges because the workspace asked it to).
pub fn xray_on(p: &VesselPanel) -> bool {
    p.xray_from.is_some()
}

/// Turn x-ray on (hidden edges through the shell) or back to the style it replaced.
pub fn toggle_xray(p: &mut VesselPanel, app: &mut SolveApp) {
    match p.xray_from.take() {
        Some(old) => app.ui.visual_style = old,
        None => {
            p.xray_from = Some(app.ui.visual_style);
            app.ui.visual_style = 3;
        }
    }
}

/// Leaving the workspace: the place tool stops, x-ray goes off, a drag is dropped.
pub fn leave(p: &mut VesselPanel, app: &mut SolveApp) {
    p.place = None;
    p.drag = None;
    if let Some(old) = p.xray_from.take() {
        app.ui.visual_style = old;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_commits_one_command() {
        let doc = VesselDoc::from_json(include_str!("../../../triya-vessel/tests/reference/vessel-a.json")).unwrap();
        let d = Drag { id: "N1".into(), what: DragWhat::Angle, start: 0.0, value: 135.0, copy: false, from: None };
        assert_eq!(d.commit(&doc).unwrap().params, json!({"ids": "N1", "to": {"angle_deg": 135.0}}));
        let d = Drag { copy: true, ..d };
        assert_eq!(d.commit(&doc).unwrap(), Action { id: "vessel.copy", params: json!({"ids": "N1", "by": {"angle_deg": 135.0}}) });
        let d = Drag { id: "E2".into(), what: DragWhat::Length, start: 3000.0, value: 3200.0, copy: false, from: None };
        assert_eq!(d.commit(&doc).unwrap().params["patch"][0]["path"], "/elements/2/length_mm");
        let d = Drag { id: "N1".into(), what: DragWhat::Axial, start: 600.0, value: 600.0, copy: false, from: None };
        assert!(d.commit(&doc).is_none(), "no move, no command");
        let d = Drag { id: "N1".into(), what: DragWhat::Tilt, start: 0.0, value: 15.0, copy: false, from: None };
        assert_eq!(d.commit(&doc).unwrap().params["patch"][0]["value"], json!({"type": "tilted", "tilt_deg": 15.0}));
        let d = Drag { id: "N4".into(), what: DragWhat::Tilt, start: 15.0, value: 0.0, copy: false, from: None };
        assert_eq!(d.commit(&doc).unwrap().params["patch"][0]["value"], json!({"type": "radial"}));
    }

    /// Every type, in every size and class the place tool offers, places a nozzle that resolves
    /// without a warning and joins no table it does not have.
    #[test]
    fn the_place_tool_offers_only_what_it_can_place() {
        let doc = VesselDoc::from_json(include_str!("../../../triya-vessel/tests/reference/vessel-a.json")).unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let tables = TableSet::embedded().unwrap();
        let host = r.stations.iter().find(|s| s.kind == "cylinder").unwrap();
        let spot = Spot {
            on_head: false,
            host: host.id.clone(),
            host_kind: "cylinder",
            axial_mm: (host.z_from + host.z_to) / 2.0,
            angle_deg: 20.0,
            radius_mm: 800.0,
            ray: ([0.0; 3], [1.0, 0.0, 0.0]),
        };
        let mut p = VesselPanel { tables: Some(std::rc::Rc::new(tables.clone())), ..VesselPanel::default() };
        let tool = PlaceTool::new("nozzle");
        let mut placed = 0;
        for (kind, ..) in PLACE_TYPES {
            p.place_type = kind;
            for nps in ["1", "3", "8", "24", "30"] {
                for class in [150, 900, 2500] {
                    (p.place_nps, p.place_class) = (nps.into(), class);
                    settle_place(&mut p, &tables);
                    assert!(place_has(&p, &tables, &p.place_nps), "{kind} {nps} {class}");
                    let g = ghost(&p, &doc, &r, &tool, &spot).unwrap_or_else(|| panic!("{kind} NPS {} Cl {}", p.place_nps, p.place_class));
                    assert_eq!(g.flange.is_some(), place_flange(kind).is_some());
                    assert_eq!(g.bevel.is_some(), kind == "weld_end", "{kind}");
                    placed += 1;
                }
            }
        }
        assert_eq!(placed, 135);
        // The command a click runs carries the picked type.
        (p.place_type, p.place_nps) = ("lwn", "4".into());
        settle_place(&mut p, &tables);
        let a = place_action(&p, &tool, &spot);
        assert_eq!((&a.params["attachment"]["neck_type"], &a.params["attachment"]["flange"]["type"]), (&json!("lwn"), &json!("lwn")));
    }
}
