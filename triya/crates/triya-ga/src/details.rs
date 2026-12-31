// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The setting plan and the detail sheets (Plan-2 F2.1, F2.3), drawn by upstream from the
//! regenerated bodies, so what they show is the model:
//!
//! - **Setting plan**: the vessel seen from above, every anchor bolt hole of its saddles
//!   dimensioned between their centres (measured on the model), and for an exchanger with a
//!   removable bundle the space needed to pull it, drawn and dimensioned.
//! - **Nozzle details**: one detail a kind of nozzle (same neck, flange, pad, fitting): a section
//!   through its axis of that nozzle and its host alone (a helper view on the unprinted cut
//!   sheet), and upstream's detail view of it at a large scale on the details sheet; the
//!   projection, flange and pad diameters, what it is, and where the welds go.
//! - **Support details**: one a kind of support (saddle, leg, bracket, lug, chair, ring), its
//!   bodies alone in two views with their overall sizes and bolt holes; a skirt's base ring and
//!   chairs as a detail of a section through the skirt.
//!
//! Weld sizes are the fabrication specification's (the GA's note 4); the details say where the
//! welds are, not their size: no calculations (owner decision 2026-12-01). Upstream's
//! `drawing.weld` is still a placeholder in v0.53.0 (#7259), so a weld is a note with a leader.

use cad_geom::det::DetMath as _;
use std::collections::BTreeMap;

use serde_json::json;
use solidcraft_engine::{EngineError, Session};
use triya_drawing::fmt::{mm, num};
use triya_drawing::model::{Dimension, Label, LabelStyle, P2};
use triya_drawing::plot::{self, scale_text};
use triya_vessel::eval::Detail;
use triya_vessel::nozzle::{NozzleGeom, V3, add, cross, dot, mul, norm, sub};

use crate::compose::{BODY_PREFIX, PICK_TOL, Run, label_hidden, paper_xy};
use crate::frame::ViewFrame;
use crate::paper::PaperPlotter;
use crate::set::Planned;
use crate::sheets::set_sheet;

/// Detail scales tried, largest first (n:1 as 1/n).
const DETAIL_SCALES: [f64; 13] = [1.0, 2.0, 2.5, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0];

/// The A1 detail sheet's grid: 3 × 2 cells above the title block's top.
const COLS: usize = 3;
const ROWS: usize = 2;
const AREA_LO: P2 = P2 { x: 31.0, y: 76.0 };
const AREA_HI: P2 = P2 { x: 820.0, y: 573.0 };
/// Room under a detail for its title and description.
const TEXT_ROOM: f64 = 40.0;

/// Cell `i`'s centre for the view and the top of the text under it.
pub(crate) fn cell(i: usize) -> (P2, f64, P2) {
    let (w, h) = ((AREA_HI.x - AREA_LO.x) / COLS as f64, (AREA_HI.y - AREA_LO.y) / ROWS as f64);
    let (c, r) = (i % COLS, (i / COLS) % ROWS);
    let x = AREA_LO.x + w * (c as f64 + 0.5);
    let top = AREA_HI.y - h * r as f64;
    let view = P2::new(x, top - (h - TEXT_ROOM) / 2.0);
    (view, top - h + TEXT_ROOM, P2::new(w - 16.0, h - TEXT_ROOM - 12.0))
}

/// The largest detail scale at which `size` (model mm) fits `room` (paper mm).
pub(crate) fn fit_scale(size: P2, room: P2) -> f64 {
    DETAIL_SCALES.iter().map(|d| 1.0 / d).find(|s| size.x * s <= room.x && size.y * s <= room.y).unwrap_or(1.0 / 200.0)
}

pub(crate) fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 1e-9 && n.is_finite()).then(|| mul(a, 1.0 / n))
}

/// The bodies of attachment or element `id` (shown or not in the GA).
fn all_bodies_of(run: &Run, id: &str) -> Vec<String> {
    let exact = format!("{BODY_PREFIX}{id}");
    let pre = format!("{exact} ");
    run.bodies.iter().filter(|(n, _)| *n == exact || n.starts_with(&pre)).map(|(n, _)| n.clone()).collect()
}

/// The model points of `bodies`' edges (ends and middles).
fn points_of(run: &Run, bodies: &[String]) -> Vec<V3> {
    run.edges.edges.iter().filter(|e| bodies.contains(&e.body)).flat_map(|e| [e.start, e.end, Some(e.mid)]).flatten().collect()
}

/// The box of points seen in a view's plane: (low, high) in plane coordinates.
fn plane_box(frame: &ViewFrame, pts: &[V3]) -> Option<(P2, P2)> {
    triya_drawing::model::bounds(pts.iter().map(|p| {
        let q = frame.plane(*p);
        P2::new(q[0], q[1])
    }))
}

/// A base view of `bodies` alone on `sheet`, looking along `dir` with `up` up, its middle at
/// `at` (paper mm), hidden lines dashed when `hidden_lines`, kept under `key` in the registry (a
/// view the user deleted stays deleted).
#[allow(clippy::too_many_arguments)]
fn bodies_view(
    s: &mut Session,
    run: &mut Run,
    key: &str,
    sheet: &str,
    bodies: &[String],
    dir: V3,
    up: V3,
    scale: f64,
    at: P2,
    hidden_lines: bool,
) -> solidcraft_engine::Result<Option<ViewFrame>> {
    if let Some(kept) = crate::compose::kept_view(s, run, key) {
        return Ok(kept);
    }
    if run.reg.removed.iter().any(|k| *k == format!("view.{key}")) {
        return Ok(None);
    }
    let mut p = json!({"sheet": sheet, "view": {"direction": dir, "up": up}, "scale": scale_text(scale), "position_mm": paper_xy(at)});
    if hidden_lines {
        p["visual_style"] = json!("visible_hidden");
    }
    run.hide_all_but(bodies, &mut p);
    let made = crate::call(s, "drawing.view.base", p)?;
    let id = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.base gave no view".into()))?;
    label_hidden(s, &id);
    let frame = ViewFrame::read(s, &id)?;
    let frame = crate::compose::moved(s, frame, |_| at)?;
    run.reg.views.insert(key.to_string(), frame.id.clone());
    Ok(Some(frame))
}

/// Analytic annotation of one view: fixed dimensions, labels and texts in paper mm, drawn on the
/// view when done (so they move with it).
pub(crate) struct Notes {
    pub(crate) p: PaperPlotter,
}

impl Notes {
    pub(crate) fn new() -> Notes {
        Notes { p: PaperPlotter::with_full_caps() }
    }

    /// A text (cap height 2.5 mm unless `h`), its middle at `at`.
    pub(crate) fn text(&mut self, at: P2, h: f64, t: &str) {
        let l = Label { at, text: t.to_string(), leader: None, style: LabelStyle::Note, height: h, angle: 0.0 };
        let _ = plot::plot_label(&mut self.p, &l, &|q| q);
    }

    /// A cut face: its closed outline, hatched one way or the other.
    pub(crate) fn cut(&mut self, face: &[P2], rising: bool) {
        use triya_drawing::plot::Plotter;
        let angle = if rising { std::f64::consts::FRAC_PI_4 } else { -std::f64::consts::FRAC_PI_4 };
        self.p.polyline(face, true);
        for (a, b) in triya_drawing::hatch::lines(&[face.to_vec()], angle, 2.5).unwrap_or_default() {
            self.p.line(a, b);
        }
    }

    /// A note at `at` with a leader to `to`.
    pub(crate) fn leader(&mut self, at: P2, to: P2, t: &str) {
        let l = Label { at, text: t.to_string(), leader: Some(to), style: LabelStyle::Note, height: 2.5, angle: 0.0 };
        let _ = plot::plot_label(&mut self.p, &l, &|q| q);
    }

    /// A linear dimension between paper points measured along `dir`, its line through `line_at`.
    pub(crate) fn dim(&mut self, a: P2, b: P2, line_at: P2, dir: P2, text: String) {
        let d = Dimension::linear(a, b, line_at, dir, text, "");
        let _ = plot::plot_dimension(&mut self.p, &d, &|q| q, 1.0);
    }

    fn draw(self, s: &mut Session, run: &mut Run, frame: &ViewFrame, name: &str) {
        if self.p.out.is_empty() {
            return;
        }
        match self.p.out.draw_on_view(s, frame, name) {
            Ok(made) => run.reg.data.extend(made),
            Err(e) => run.warn(format!("{name}: {e}")),
        }
    }
}

/// A measured dimension between model points `a` and `b` (corners or circle centres of
/// `bodies`) on `frame`, horizontal or vertical on the paper, its line through `line_at`
/// (paper); drawn fixed in `notes` when the model has no such corner or upstream refuses it.
#[allow(clippy::too_many_arguments)]
fn measured(
    s: &mut Session,
    run: &mut Run,
    notes: &mut Notes,
    key: String,
    frame: &ViewFrame,
    a: V3,
    b: V3,
    horizontal: bool,
    line_at: P2,
    bodies: &[String],
) {
    let ends = |p: V3| run.finder.end_at(frame, frame.plane(p), PICK_TOL, bodies);
    let (pa, pb) = (frame.paper(a), frame.paper(b));
    let dir = if horizontal { P2::new(1.0, 0.0) } else { P2::new(0.0, 1.0) };
    let value = if horizontal { (pb.x - pa.x).abs() } else { (pb.y - pa.y).abs() } / frame.scale;
    if value < 0.5 {
        return;
    }
    match (ends(a), ends(b)) {
        (Some(ea), Some(eb)) if norm(sub(ea.at(), eb.at())) > 1e-6 => {
            let p = json!({
                "view": frame.id,
                "kind": {"linear": {"a": ea.pick(), "b": eb.pick(), "direction": if horizontal { "horizontal" } else { "vertical" }}},
                "line_through_mm": paper_xy(line_at),
                "decimals": 0,
            });
            let mut refused = false;
            run.keyed(s, key, "dimension", |s, run| {
                run.draw_once(s, &frame.id);
                let r = crate::call(s, "drawing.dimension.add", p).inspect_err(|_| refused = true)?;
                run.report.dimensions += 1;
                Ok(crate::text(&r, "dimension"))
            });
            if refused {
                notes.dim(pa, pb, line_at, dir, mm(value));
            }
        }
        _ => notes.dim(pa, pb, line_at, dir, mm(value)),
    }
}

// ------------------------------------------------------------------------------------------
// Nozzle details
// ------------------------------------------------------------------------------------------

/// What makes two nozzles the same detail.
fn nozzle_kind(m: &triya_drawing::vessel_views::VesselModel, g: &NozzleGeom) -> String {
    let st = m.r.station(&g.host);
    // (on another nozzle: that one's own size)
    let host = st.map_or(String::new(), |st| match st.neck {
        Some(_) => format!("neck {}/{}", num(st.r_from), num(st.thickness)),
        None => st.kind.to_string(),
    });
    // One that is not square to its wall shares its detail only with one that stands the same way.
    let slant = st
        .and_then(|st| triya_vessel::nozzle::from_square_deg(&m.doc.global, st, g))
        .filter(|d| *d > 0.05)
        .and_then(|_| m.attachment(&g.id))
        .map(|a| format!("{}/{:?}/{:?}", g.host, a.frame, a.lean()));
    let f = g.flange.map(|f| format!("{:?}/{}/{}/{}/{}", f.kind, num(f.od), num(f.thickness), num(f.rf_d), f.lap));
    let pad = g.pad.map(|p| format!("{}/{}", num(p.od), num(p.thickness)));
    let extras = m.attachment(&g.id).map(|a| triya_drawing::tables::nozzle_extras(a, Some(g)));
    format!(
        "{host}|{slant:?}|{}|{}|{}|{:?}|{:?}|{:?}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        num(g.s_face - g.frame.s_outer),
        num(g.neck_od),
        num(g.neck_wall),
        f,
        pad,
        g.attach,
        num(g.inside_projection),
        g.manway,
        g.fitting,
        g.socket.map(|(d, h)| (num(d), num(h))),
        g.lap.map(|(d, h)| (num(d), num(h))),
        g.hub.map(|(a, b)| (num(a - g.frame.s_outer), num(b - a), num(g.pipe_od))),
        extras,
        g.oval.map(|o| num(o.less)),
        g.bend.as_ref().map(|b| {
            let f = b.tip.flange.map(|f| (f.kind, num(f.od), num(f.thickness)));
            (num(b.angle_deg), num(b.radius), num(b.tip.s_face), f)
        })
    )
}

/// The nozzle schedule's row of `id` as one line: `4" STD B16.5 CL 150 RF WN`.
fn nozzle_line(m: &triya_drawing::vessel_views::VesselModel, id: &str) -> String {
    let t = triya_drawing::tables::nozzle_schedule(m);
    t.rows
        .iter()
        .find(|r| r.first().is_some_and(|c| c == id))
        .map(|r| [2usize, 3, 4, 5, 6].iter().filter_map(|i| r.get(*i)).filter(|c| *c != "-").cloned().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// The unprinted cut sheet (F1's), for the details' helper views.
fn cut_sheet(s: &mut Session, run: &mut Run) -> solidcraft_engine::Result<String> {
    let have = crate::compose::sheets(s);
    if let Some(id) = run.reg.sheets.get("cut").cloned()
        && have.iter().any(|(i, _)| *i == id)
    {
        return Ok(id);
    }
    let r = crate::call(
        s,
        "drawing.sheet.add",
        json!({"name": "SECTION CUT", "size": {"standard": "a1"}, "orientation": "landscape", "title_block": null, "excluded": {"count": true, "print": true}}),
    )?;
    let id = crate::text(&r, "sheet").ok_or_else(|| EngineError::Other("drawing.sheet.add gave no sheet".into()))?;
    run.reg.sheets.insert("cut".into(), id.clone());
    Ok(id)
}

/// A full section of `bodies` alone through the line from `a` towards `b` (model points; along
/// the vessel axis when they coincide in plan), made at `scale` from a helper plan on the cut
/// sheet and moved to `sheet` at `at`. Kept under `key`, its helper under `cut.<key>`; a section
/// the user deleted stays deleted. (Upstream has no detail of a section view yet, so the section
/// is the detail: its parent shows only the bodies the detail is about.)
#[allow(clippy::too_many_arguments)]
fn section_into(
    s: &mut Session,
    run: &mut Run,
    key: &str,
    bodies: &[String],
    a: V3,
    b: V3,
    scale: f64,
    sheet: &str,
    at: P2,
) -> solidcraft_engine::Result<Option<ViewFrame>> {
    if let Some(kept) = crate::compose::kept_view(s, run, key) {
        return Ok(kept);
    }
    if run.reg.removed.iter().any(|k| *k == format!("view.{key}")) {
        return Ok(None);
    }
    let pk = format!("cut.{key}");
    let old: Vec<String> = run.reg.views.remove(&pk).into_iter().collect();
    crate::registry::delete(s, &old)?;
    let cut = cut_sheet(s, run)?;
    // The cut plane holds the line from `a` towards `b` and the vessel's axis; when `b` lies
    // along the axis from `a`, it holds `a`'s offset from the axis. The helper looks down the
    // axis turned so that the section, seen square to the cut, stands the nozzle on the paper.
    let axis = run.m.axis();
    let off = |v: V3| sub(v, mul(axis, dot(v, axis)));
    let vertical = run.m.vertical();
    let rd = unit(off(sub(b, a))).or_else(|| unit(off(a))).unwrap_or(if vertical { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] });
    let (dir, up) = if vertical { ([0.0, 0.0, -1.0], [-rd[1], rd[0], 0.0]) } else { ([1.0, 0.0, 0.0], rd) };
    let mut p = json!({"sheet": cut, "view": {"direction": dir, "up": up}, "scale": scale_text(scale), "position_mm": [300.0, 300.0]});
    run.hide_all_but(bodies, &mut p);
    let made = crate::call(s, "drawing.view.base", p)?;
    let parent = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.base gave no view".into()))?;
    label_hidden(s, &parent);
    run.reg.views.insert(pk, parent.clone());
    let pf = ViewFrame::read(s, &parent)?;
    let qa = pf.plane(a);
    let pd = pf.paper_dir(rd);
    let d = pd.unit().map_or([1.0, 0.0], |u| [u.x, u.y]);
    let reach = run.m.max_radius() * 2.5 + 500.0;
    let line = [[qa[0] - d[0] * reach, qa[1] - d[1] * reach], [qa[0] + d[0] * reach, qa[1] + d[1] * reach]];
    let r = crate::call(
        s,
        "drawing.view.section",
        json!({"parent": parent, "line": {"kind": "full", "points": line, "arrows": "left"}, "place": {"at": [600.0, 300.0]}}),
    )?;
    let id = crate::text(&r, "view").ok_or_else(|| EngineError::Other("drawing.view.section gave no view".into()))?;
    crate::call(s, "drawing.view.move_to_sheet", json!({"view": id, "sheet": sheet, "position_mm": paper_xy(at), "break_alignment": true}))?;
    label_hidden(s, &id);
    run.reg.views.insert(key.to_string(), id.clone());
    Ok(Some(ViewFrame::read(s, &id)?))
}

/// A detail round the model point `centre` (radius `r`, model mm) at `scale` of a helper view of
/// `bodies` alone (looking along `dir`, `up` up, hidden lines shown) on the cut sheet, moved to
/// `sheet` at `at`; kept under `key`, its helper under `cut.<key>`.
#[allow(clippy::too_many_arguments)]
fn detail_into(
    s: &mut Session,
    run: &mut Run,
    key: &str,
    bodies: &[String],
    (dir, up): (V3, V3),
    centre: V3,
    r: f64,
    scale: f64,
    sheet: &str,
    at: P2,
) -> solidcraft_engine::Result<Option<ViewFrame>> {
    if let Some(kept) = crate::compose::kept_view(s, run, key) {
        let region = run.reg.regions.get(key).copied();
        return Ok(kept.map(|mut f| {
            if let Some(c) = region {
                f.centre = c;
            }
            f
        }));
    }
    if run.reg.removed.iter().any(|k| *k == format!("view.{key}")) {
        return Ok(None);
    }
    let pk = format!("cut.{key}");
    let old: Vec<String> = run.reg.views.remove(&pk).into_iter().collect();
    crate::registry::delete(s, &old)?;
    let cut = cut_sheet(s, run)?;
    let parent_scale = run.sheet.views.first().map_or(scale / 4.0, |v| v.scale);
    let mut p = json!({"sheet": cut, "view": {"direction": dir, "up": up}, "scale": scale_text(parent_scale), "position_mm": [300.0, 300.0], "visual_style": "visible_hidden"});
    run.hide_all_but(bodies, &mut p);
    let made = crate::call(s, "drawing.view.base", p)?;
    let parent = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.base gave no view".into()))?;
    label_hidden(s, &parent);
    run.reg.views.insert(pk, parent.clone());
    let pf = ViewFrame::read(s, &parent)?;
    let c = pf.plane(centre);
    let made = crate::call(
        s,
        "drawing.view.detail",
        json!({"parent": parent, "boundary": {"circle": {"centre": c, "radius": r}}, "scale": scale_text(scale)}),
    )?;
    let id = crate::text(&made, "view").ok_or_else(|| EngineError::Other("drawing.view.detail gave no view".into()))?;
    crate::call(s, "drawing.view.move_to_sheet", json!({"view": id, "sheet": sheet, "position_mm": paper_xy(at), "break_alignment": true}))?;
    label_hidden(s, &id);
    run.reg.views.insert(key.to_string(), id.clone());
    run.reg.regions.insert(key.to_string(), c);
    let mut f = ViewFrame::read(s, &id)?;
    f.centre = c;
    Ok(Some(f))
}

/// The nozzle detail sheets: as many A1 sheets as the kinds of nozzle need, six a sheet.
pub(crate) fn nozzle_details(s: &mut Session, run: &mut Run, p: &Planned) -> solidcraft_engine::Result<()> {
    let m = run.m;
    let mut kinds: Vec<(String, Vec<String>)> = Vec::new();
    for g in &m.nozzles {
        let k = nozzle_kind(m, g);
        match kinds.iter_mut().find(|(x, _)| *x == k) {
            Some((_, ids)) => ids.push(g.id.clone()),
            None => kinds.push((k, vec![g.id.clone()])),
        }
    }
    let per = COLS * ROWS;
    for (i, (_, ids)) in kinds.iter().enumerate() {
        let n = i / per;
        let (role, name) =
            if n == 0 { (p.role.clone(), p.name.clone()) } else { (format!("{}.{}", p.role, n + 1), format!("{} ({})", p.name, n + 1)) };
        let Some(sheet) = set_sheet(s, run, &role, &name, &p.size)? else { continue };
        let Some(g) = ids.first().and_then(|id| m.nozzles.iter().find(|g| g.id == *id)) else { continue };
        let made = if g.bend.is_some() || g.oval.is_some() {
            crate::shaped::detail(s, run, g, ids, &sheet, &role, i % per)
        } else {
            nozzle_detail(s, run, g, ids, &sheet, &role, i % per)
        };
        if let Err(e) = made {
            run.warn(format!("nozzle detail {}: {e}", g.id));
        }
    }
    Ok(())
}

/// Where a detail with no body to show is drawn: as [`section_into`] would stand it, its `middle`
/// at `at`. The view it had when its nozzle was a body of its own goes.
#[allow(clippy::too_many_arguments)]
fn paper_frame(run: &mut Run, s: &mut Session, key: &str, a: V3, along: V3, middle: V3, scale: f64, at: P2) -> solidcraft_engine::Result<ViewFrame> {
    let old: Vec<String> = [key.to_string(), format!("cut.{key}")].iter().filter_map(|k| run.reg.views.remove(k)).collect();
    crate::registry::delete(s, &old)?;
    let axis = run.m.axis();
    let off = |v: V3| sub(v, mul(axis, dot(v, axis)));
    let vertical = run.m.vertical();
    let rd = unit(off(along)).or_else(|| unit(off(a))).unwrap_or(if vertical { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] });
    let (x, y) = if vertical { (rd, axis) } else { (axis, rd) };
    Ok(ViewFrame { id: String::new(), x, y, dir: cross(y, x), centre: [dot(middle, x), dot(middle, y)], scale, at })
}

/// The host's wall in a nozzle's detail: its two faces across the nozzle as far as `across`, broken
/// off there, and its thickness `host_t`; `wall` as in [`joined_section`], shown from `s_lo` out.
/// `along` and `n` are the paper's directions along and across the nozzle.
#[allow(clippy::too_many_arguments)]
pub(crate) fn host_wall(
    notes: &mut Notes,
    g: &NozzleGeom,
    host_t: f64,
    at: &dyn Fn(f64, f64) -> P2,
    wall: &dyn Fn(f64, f64) -> Option<f64>,
    (across, s_lo): (f64, f64),
    along: P2,
    n: P2,
) {
    use triya_drawing::plot::Plotter;
    let f = &g.frame;
    let mut label = at((f.s_inner + f.s_outer) / 2.0, across);
    let (r0, edge) = (g.neck_od / 2.0, across + 10.0);
    // (as far as it stays beside the nozzle)
    let shown = s_lo - 0.6 * across..=g.s_face;
    for side in [-1.0, 1.0] {
        let mut pairs: Vec<(f64, f64, f64)> = (0..=24)
            .map(|k| side * (r0 + (edge - r0) * f64::from(k) / 24.0))
            .map_while(|x| Some((x, wall(x, 0.0)?, wall(x, host_t)?)))
            .take_while(|(_, i, o)| shown.contains(i) && shown.contains(o))
            .collect();
        // (a slanted one no longer than a square one, so that it stays in its cell)
        let pad = g.pads(host_t).last().map_or(0.0, |p| p.0 / 2.0 + 10.0);
        if let Some(q) = pairs.first().copied() {
            pairs.retain(|p| p.0.abs() <= pad || (p.0 - q.0).det_hypot(p.2 - q.2) <= edge - r0 + 1e-6);
        }
        let (Some(first), Some(last)) = (pairs.first(), pairs.last()) else { continue };
        let straight = pairs.iter().all(|p| {
            let k = (p.0 - first.0) / (last.0 - first.0).abs().max(1e-9) * side;
            (first.1 + (last.1 - first.1) * k - p.1).abs() < 0.01 && (first.2 + (last.2 - first.2) * k - p.2).abs() < 0.01
        });
        let drawn: Vec<&(f64, f64, f64)> = if straight { vec![first, last] } else { pairs.iter().collect() };
        notes.p.polyline(&drawn.iter().map(|p| at(p.1, p.0)).collect::<Vec<_>>(), false);
        notes.p.polyline(&drawn.iter().map(|p| at(p.2, p.0)).collect::<Vec<_>>(), false);
        let (a, b) = (at(last.1, last.0), at(last.2, last.0));
        let mid = a.add(b).mul(0.5);
        let w = n.mul(side * 2.0);
        notes.p.polyline(&[a, mid.sub(along.mul(1.5)).add(w), mid.add(along.mul(1.5)).sub(w), b], false);
        if side > 0.0 {
            let q = pairs.iter().rev().find(|p| p.0 <= across).unwrap_or(last);
            label = at((q.1 + q.2) / 2.0, q.0);
        }
    }
    notes.leader(label.add(n.mul(14.0)).sub(along.mul(10.0)), label, &format!("{} {} THK", g.host, num(host_t)));
}

/// The cut faces of a nozzle joined to its host, and of its pads, hatched: `at(s, side)` is the
/// paper point `s` along the nozzle and `side` across it, `wall(side, off)` where the host's
/// surface `off` out from its inside (`t` thick) is there.
pub(crate) fn joined_section(notes: &mut Notes, g: &NozzleGeom, t: f64, at: &dyn Fn(f64, f64) -> P2, wall: &dyn Fn(f64, f64) -> Option<f64>) {
    use triya_vessel::model::NozzleAttach;
    let (ri, end) = (g.neck_id() / 2.0, g.s_neck_end);
    for side in [-1.0, 1.0] {
        // Its inner end follows the wall, or is cut square past it.
        let start = |r: f64| {
            match g.attach {
                NozzleAttach::SetOn => wall(side * r, t),
                NozzleAttach::SetIn => wall(side * r, 0.0).map(|s| if g.inside_projection > 0.0 { s.min(g.s_start) } else { s }),
            }
            .unwrap_or(g.s_start)
        };
        // The outside of the neck from its inner end out, then back along the bore.
        let s0 = start(g.neck_od / 2.0);
        let mut neck: Vec<[f64; 2]> = g.neck_frusta(s0).iter().flat_map(|(a, b, r0, r1)| [[*a, *r0], [*b, *r1]]).collect();
        neck.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-9);
        if let Some((d, depth)) = g.socket {
            neck.extend([[end, d / 2.0], [end - depth, d / 2.0], [end - depth, ri]]);
        } else {
            neck.push([end, ri]);
        }
        neck.push([start(ri), ri]);
        let mut faces = vec![neck];
        for (od, under, top) in g.pads(t) {
            let (r0, r1) = (g.neck_od / 2.0, od / 2.0);
            let line = |off: f64| -> Vec<[f64; 2]> {
                (0..=8).map(|k| r0 + (r1 - r0) * f64::from(k) / 8.0).filter_map(|r| wall(side * r, off).map(|s| [s, r])).collect()
            };
            faces.push(line(under).into_iter().chain(line(top).into_iter().rev()).collect());
        }
        for (i, face) in faces.iter().enumerate() {
            // (neighbours are hatched across each other)
            notes.cut(&face.iter().map(|p| at(p[0], side * p[1])).collect::<Vec<P2>>(), i % 2 == 0);
        }
    }
}

fn nozzle_detail(
    s: &mut Session,
    run: &mut Run,
    g: &NozzleGeom,
    marks: &[String],
    sheet: &str,
    role: &str,
    slot: usize,
) -> solidcraft_engine::Result<()> {
    let m = run.m;
    let f = &g.frame;
    // The nozzle's own bodies (neck, pad, flange, fitting): the host's wall is drawn across
    // them, a short piece of it, so the section stays the size of the nozzle.
    // A neck that is joined to its host is no body of its own: its section is drawn from the same
    // sizes instead, with its pads.
    let bodies = all_bodies_of(run, &g.id);
    let neck = format!("{BODY_PREFIX}{} neck", g.id);
    let joined = !bodies.iter().any(|b| b.starts_with(&neck));
    // What the detail shows: from inside the host's wall to the flange face, the flange and pad
    // across.
    let s_lo = g.s_start.min(f.s_inner) - 30.0;
    let covered = m.attachment(&g.id).is_some_and(|a| match &a.kind {
        triya_vessel::model::AttachmentKind::Nozzle { blind_cover, manway, .. } => *blind_cover || manway.is_some_and(|w| w.cover),
        _ => false,
    });
    // (a blind cover and its studs stand about two flanges past the face)
    let s_hi = g.s_face + 30.0 + if covered { g.flange.map_or(0.0, |fl| 2.0 * fl.thickness) } else { 0.0 };
    let across = g.flange.map_or(g.neck_od, |fl| fl.od).max(g.pad.map_or(0.0, |p| p.od)).max(g.neck_od) / 2.0 + 30.0;
    let (vc, text_top, room) = cell(slot);
    let reach = (2.0 * across + 40.0).max(s_hi - s_lo);
    let scale = fit_scale(P2::new(reach, reach), P2::new(room.x.min(room.y), room.x.min(room.y)));
    let key = format!("{role}.{}", g.id);
    let middle = f.at((s_lo + s_hi) / 2.0);
    let frame = if bodies.is_empty() {
        paper_frame(run, s, &key, f.at(f.s_outer), f.dir, middle, scale, vc)?
    } else {
        let fresh = !run.reg.views.contains_key(&key);
        let Some(mut frame) = section_into(s, run, &key, &bodies, f.at(f.s_outer), f.at(g.s_face), scale, sheet, vc)? else { return Ok(()) };
        if fresh && joined {
            // The view shows the flange alone: it moves so that the whole nozzle is in the middle.
            let to = vc.sub(frame.rel(middle));
            crate::call(s, "drawing.view.move", json!({"view": frame.id, "to_mm": paper_xy(to)}))?;
            frame.at = to;
        }
        frame
    };
    let mut notes = Notes::new();
    // The axis and the paper's across direction.
    let pd = frame.paper_dir(f.dir);
    let Some(along) = pd.unit() else {
        run.warn(format!("nozzle detail {}: the section sees the nozzle end on", g.id));
        return Ok(());
    };
    let n = along.perp();
    let at = |s_: f64, side: f64| frame.paper(f.at(s_)).add(n.mul(side * frame.scale));
    let host = m.r.station(&g.host);
    let host_t = host.map_or(f.s_outer - f.s_inner, |st| st.thickness);
    // Where the wall is beside the nozzle: it slants across one that leans.
    let e = add(mul(frame.x, n.x), mul(frame.y, n.y));
    let wall = |side: f64, off: f64| host.and_then(|st| triya_vessel::nozzle::wall_beside(&m.doc.global, st, g, mul(e, side), off));
    let outside = |side: f64, off: f64| wall(side, off).unwrap_or(f.s_outer + off - host_t);
    // How far a note reaches from its middle along `d`, on the paper.
    let reaches = |t: &str, d: P2| (d.x.abs() * triya_drawing::plot::text_width(t, 2.5) * 1.25 + d.y.abs() * 2.5) / 2.0;
    let half = |t: &str| reaches(t, along);
    host_wall(&mut notes, g, host_t, &at, &wall, (across, s_lo), along, n);
    if joined {
        joined_section(&mut notes, g, host_t, &at, &wall);
    }
    // Projection: the host's outside to the face, beside the flange.
    let side = across;
    let line = at(f.s_outer, side).add(n.mul(6.0));
    notes.dim(at(f.s_outer, 0.0), at(g.s_face, 0.0), line, along, format!("{} PROJ.", mm(g.s_face - f.s_outer)));
    // The flange's diameter across its face, the pad's across its top.
    if let Some(fl) = g.flange {
        let a = at(g.s_face, -fl.od / 2.0);
        let b = at(g.s_face, fl.od / 2.0);
        let text = format!("{} FLANGE OD", mm(fl.od));
        // Level text ends at an upright line on its left: past a face to the right of the
        // nozzle, the line goes out by the text's width so the text clears the flange.
        // (and the cover with its studs)
        let cover = if covered { 2.0 * fl.thickness * frame.scale } else { 0.0 };
        let wide = triya_drawing::plot::text_width(&text, 3.5) * 1.2 + 2.0;
        let push = match along.x {
            x if x > 0.3 && n.y.abs() > 0.7 => wide + cover,
            // (a line nearer level: less of the text is between it and the face)
            x if x > 0.3 => wide * x + 3.0 + cover,
            _ => cover,
        };
        notes.dim(a, b, a.add(along.mul(8.0 + push)), n, text);
    }
    if let Some(pad) = g.pad {
        let r = pad.od / 2.0;
        let a = at(outside(-r, host_t + pad.thickness), -r);
        let b = at(outside(r, host_t + pad.thickness), r);
        notes.dim(a, b, at(f.s_outer, 0.0).sub(along.mul(8.0)), n, format!("{} PAD OD", mm(pad.od)));
    }
    // Where the welds are, and the neck.
    let studding = g.flange.is_some_and(|f| f.kind.code() == "studding");
    let neck_at = g.hub.map_or((f.s_outer + g.s_neck_end) / 2.0, |h| (f.s_outer + h.0) / 2.0);
    let neck = at(neck_at, g.neck_od / 2.0);
    let what = match (studding, g.hub) {
        (true, _) => format!("STUDDING OUTLET, BORE {}", num(g.neck_id())),
        (_, Some(_)) => format!("HUB OD {} x {}", num(g.neck_od), num(g.neck_wall)),
        _ => format!("NECK OD {} x {}", num(g.neck_od), num(g.neck_wall)),
    };
    // Under the projection's line and clear of the host's wall; an outlet as wide as its flange
    // has no room there, so its note stands past the face.
    let (room, tall) = ((across - g.neck_od / 2.0) * frame.scale + 6.0, reaches(&what, n));
    // (the wall reaches further out here beside a nozzle that leans)
    let up = (room - tall - 3.5).min(30.0);
    let rise = [up - tall, up + tall].map(|y| outside(g.neck_od / 2.0 + y / frame.scale, host_t)).into_iter().fold(f.s_outer, f64::max);
    let past =
        if studding { (g.s_face - neck_at) * frame.scale + half(&what) + 4.0 } else { (half(&what) + 2.0 - (neck_at - rise) * frame.scale).max(4.0) };
    // (a level note beside an upright nozzle may be too wide for that: it stands past the line,
    // off the middle, where the projection is written)
    let (up, past) = if 2.0 * tall + 5.0 > room { (room + tall + 3.0, past - 16.0) } else { (up, past) };
    notes.leader(neck.add(n.mul(up)).add(along.mul(past)), neck, &what);
    if let Some((_, s1)) = g.hub.filter(|h| h.1 < g.s_neck_end - 1.0) {
        let pipe = at((s1 + g.s_neck_end) / 2.0, g.pipe_od / 2.0);
        notes.leader(
            pipe.add(n.mul(26.0)).add(along.mul(4.0)),
            pipe,
            &format!("PIPE OD {} x {}", num(g.pipe_od), num((g.pipe_od - g.neck_id()) / 2.0)),
        );
    }
    let root = at(outside(-g.neck_od / 2.0, host_t), -g.neck_od / 2.0);
    // Beside the wall, and under the pad's diameter where there is a pad.
    let weld = "WELD: NECK TO HOST";
    let down = g.pad.map_or(22.0, |p| ((p.od - g.neck_od) / 2.0 * frame.scale + 6.0).max(22.0));
    // (behind the wall where the note is: it slants away from a nozzle that leans)
    let y = g.neck_od / 2.0 + down / frame.scale;
    let behind = [-1.0, 1.0].iter().filter_map(|k| wall(-(y + k * reaches(weld, n) / frame.scale), 0.0)).fold(f.s_inner, f64::min);
    notes.leader(at(behind, -y).sub(along.mul(half(weld) + 3.0)), root, weld);
    // The lowest of the flange and the pad: the notes under the nozzle stand below it.
    let low = g.flange.map_or(0.0, |fl| fl.od).max(g.pad.map_or(0.0, |p| p.od)) / 2.0;
    if let Some(pad) = g.pad {
        let edge = at(outside(-pad.od / 2.0, host_t + pad.thickness), -pad.od / 2.0);
        let down = ((low - pad.od / 2.0) * frame.scale + 11.0).max(18.0);
        notes.leader(edge.sub(n.mul(down)).add(along.mul(10.0)), edge, "WELD: PAD");
    }
    if g.flange.is_some_and(|f| !f.integral) && g.s_neck_end < g.s_face {
        let joint = at(g.s_neck_end, -g.pipe_od / 2.0);
        let text = if g.flange.is_some_and(|f| f.kind.code() == "th") { "THREADED" } else { "WELD: NECK TO FLANGE" };
        let down = (low - g.pipe_od / 2.0) * frame.scale + 5.0;
        notes.leader(joint.sub(n.mul(down)).sub(along.mul(4.0)), joint, text);
    }
    if let Some(b) = &g.bevel {
        let edge = at(g.s_neck_end - b.depth() / 2.0, -(g.neck_r(g.s_neck_end - b.depth() / 2.0)));
        notes.leader(
            edge.sub(n.mul(16.0)).add(along.mul(8.0)),
            edge,
            &format!("BEVEL {}, {} LAND", triya_drawing::fmt::deg(b.angle_deg), num(b.land)),
        );
    }
    if frame.id.is_empty() {
        sheet_texts(s, run, notes, sheet);
    } else {
        notes.draw(s, run, &frame, &format!("Detail {}", g.id));
    }
    title(s, run, g, marks, sheet, frame.scale, P2::new(vc.x, text_top));
    Ok(())
}

/// The title of a nozzle's detail and what it is, under the cell's view (`under`: the middle of its
/// top).
pub(crate) fn title(s: &mut Session, run: &mut Run, g: &NozzleGeom, marks: &[String], sheet: &str, scale: f64, under: P2) {
    let m = run.m;
    let (x, text_top) = (under.x, under.y);
    let mut t = Notes::new();
    let title = if marks.len() > 1 { format!("DETAIL {} ({})", g.id, marks.join(", ")) } else { format!("DETAIL {}", g.id) };
    t.text(P2::new(x, text_top - 4.0), 5.0, &title);
    t.text(P2::new(x, text_top - 11.0), 3.5, &format!("SCALE {}", scale_text(scale)));
    t.text(P2::new(x, text_top - 18.0), 2.5, &nozzle_line(m, &g.id));
    let mut what: Vec<String> = Vec::new();
    if let Some(p) = g.pad {
        what.push(format!("PAD {} OD x {} THK", mm(p.od), num(p.thickness)));
    }
    if let Some(d) = m
        .attachment(&g.id)
        .filter(|a| a.lean() != Default::default())
        .and_then(|a| m.r.station(&a.host))
        .and_then(|st| triya_vessel::nozzle::from_square_deg(&m.doc.global, st, g))
    {
        what.push(format!("{} FROM SQUARE TO THE WALL", triya_drawing::fmt::deg((d * 10.0).round() / 10.0)));
    }
    if let Some(fit) = &g.fitting {
        what.push(fit.to_ascii_uppercase());
    } else if g.tip().flange.is_none() && g.oval.is_none() {
        what.push("WELD END, NO FLANGE".into());
    }
    if g.inside_projection > 0.0 {
        what.push(format!("INSIDE PROJECTION {}", mm(g.inside_projection)));
    }
    // (the bevel is noted on the view)
    let extras = m.attachment(&g.id).map(|a| triya_drawing::tables::nozzle_extras(a, Some(g))).unwrap_or_default();
    what.extend(extras.into_iter().filter(|x| !x.starts_with("BEVEL")));
    for (i, line) in what.chunks(4).enumerate() {
        t.text(P2::new(x, text_top - 23.5 - 5.0 * i as f64), 2.5, &line.join(", "));
    }
    sheet_texts(s, run, t, sheet);
}

/// Texts in paper mm on the sheet itself.
pub(crate) fn sheet_texts(s: &mut Session, run: &mut Run, t: Notes, sheet: &str) {
    if t.p.out.is_empty() {
        return;
    }
    match t.p.out.draw(s, sheet, "Detail titles", sheet) {
        Ok(made) => run.reg.data.extend(made),
        Err(e) => run.warn(format!("detail titles: {e}")),
    }
}

// ------------------------------------------------------------------------------------------
// Support details
// ------------------------------------------------------------------------------------------

/// The support's two views: (key suffix, direction, up, title).
fn support_views(run: &Run, pts: &[V3]) -> [(&'static str, V3, V3, &'static str); 2] {
    let axis = run.m.axis();
    if !run.m.vertical() {
        // A horizontal vessel's saddle: from its end and from above.
        return [("end", [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], "END VIEW"), ("plan", [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], "PLAN")];
    }
    // Round a vertical vessel: from outside, square to the support's azimuth, and from the side.
    let n = pts.len().max(1) as f64;
    let c = pts.iter().fold([0.0; 3], |a, p| add(a, *p));
    let c = mul(c, 1.0 / n);
    let radial = unit(sub(c, mul(axis, dot(c, axis)))).unwrap_or([1.0, 0.0, 0.0]);
    let tangent = cross(axis, radial);
    [("front", mul(radial, -1.0), axis, "FRONT VIEW"), ("side", mul(tangent, -1.0), axis, "SIDE VIEW")]
}

/// The bolt holes of `bodies` seen in `frame`: small circles, one a centre on the paper.
fn holes_in(run: &Run, frame: &ViewFrame, bodies: &[String]) -> Vec<(V3, f64)> {
    let mut out: Vec<(V3, f64)> = Vec::new();
    for (c, r, e) in run.edges.circles() {
        if !bodies.contains(&e.body) || r > 40.0 {
            continue;
        }
        // A hole is two circles, one on each face of its plate: one hole.
        let q = frame.plane(c);
        if !out.iter().any(|(o, ro)| {
            let p = frame.plane(*o);
            (p[0] - q[0]).det_hypot(p[1] - q[1]) < 1.0 || ((ro - r).abs() < 0.5 && norm(sub(*o, c)) < (4.0 * r).max(30.0))
        }) {
            out.push((c, r));
        }
    }
    out
}

/// What makes two supports the same detail: their kind and what each body is.
fn support_kind(g: &triya_vessel::support::SupportGeom) -> String {
    let parts: Vec<&str> = g.parts.iter().map(|p| p.what.as_str()).collect();
    format!("{}|{}", g.kind, parts.join(";"))
}

pub(crate) fn support_details(s: &mut Session, run: &mut Run, p: &Planned) -> solidcraft_engine::Result<()> {
    let m = run.m;
    let mut kinds: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let skirt = m.r.stations.iter().any(|st| st.kind == "skirt");
    for g in m.supports.iter().filter(|g| crate::set::DETAILED.contains(&g.kind) && !(skirt && g.kind == "anchor_chair")) {
        let k = support_kind(g);
        if !kinds.contains_key(&k) {
            order.push(k.clone());
        }
        kinds.entry(k).or_default().push(g.id.clone());
    }
    let per = COLS * ROWS;
    let mut slot = 0usize;
    let sheet_for = |s: &mut Session, run: &mut Run, slot: usize| -> solidcraft_engine::Result<Option<(String, String)>> {
        let n = slot / per;
        let (role, name) =
            if n == 0 { (p.role.clone(), p.name.clone()) } else { (format!("{}.{}", p.role, n + 1), format!("{} ({})", p.name, n + 1)) };
        Ok(set_sheet(s, run, &role, &name, &p.size)?.map(|id| (id, role)))
    };
    // The skirt first: its base ring and chairs.
    if let Some(st) = m.r.stations.iter().find(|st| st.kind == "skirt") {
        if let Some((sheet, role)) = sheet_for(s, run, slot)?
            && let Err(e) = skirt_detail(s, run, st.id.clone(), &sheet, &role, slot % per)
        {
            run.warn(format!("skirt detail: {e}"));
        }
        slot += 1;
    }
    for k in order {
        let Some(ids) = kinds.get(&k) else { continue };
        let Some(g) = ids.first().and_then(|id| m.supports.iter().find(|g| g.id == *id)) else { continue };
        if let Some((sheet, role)) = sheet_for(s, run, slot)?
            && let Err(e) = support_detail(s, run, g, ids, &sheet, &role, slot % per)
        {
            run.warn(format!("support detail {}: {e}", g.id));
        }
        slot += 1;
    }
    Ok(())
}

fn kind_word(kind: &str) -> String {
    kind.replace('_', " ").to_ascii_uppercase()
}

fn support_detail(
    s: &mut Session,
    run: &mut Run,
    g: &triya_vessel::support::SupportGeom,
    marks: &[String],
    sheet: &str,
    role: &str,
    slot: usize,
) -> solidcraft_engine::Result<()> {
    let bodies = all_bodies_of(run, &g.id);
    let pts = points_of(run, &bodies);
    if pts.is_empty() {
        return Err(EngineError::Other("no bodies".into()));
    }
    let (vc, text_top, room) = cell(slot);
    let views = support_views(run, &pts);
    // Both views side by side in the cell, at one scale.
    let half = P2::new(room.x / 2.0 - 4.0, room.y - 16.0);
    let mut size = P2::new(0.0, 0.0);
    for (_, dir, up, _) in &views {
        let right = cross(*up, mul(*dir, -1.0));
        let (mut lo, mut hi) = (P2::new(f64::MAX, f64::MAX), P2::new(f64::MIN, f64::MIN));
        for p in &pts {
            let q = P2::new(dot(*p, right), dot(*p, *up));
            lo = P2::new(lo.x.min(q.x), lo.y.min(q.y));
            hi = P2::new(hi.x.max(q.x), hi.y.max(q.y));
        }
        size = P2::new(size.x.max(hi.x - lo.x), size.y.max(hi.y - lo.y));
    }
    let scale = fit_scale(size, half);
    for (i, (suffix, dir, up, title)) in views.iter().enumerate() {
        let at = P2::new(vc.x + (if i == 0 { -1.0 } else { 1.0 }) * room.x / 4.0, vc.y + 4.0);
        let key = format!("{role}.{}.{suffix}", g.id);
        let Some(frame) = bodies_view(s, run, &key, sheet, &bodies, *dir, *up, scale, at, true)? else { continue };
        let mut notes = Notes::new();
        if let Some((lo, _)) = plane_box(&frame, &pts) {
            // Overall sizes from the extreme corners.
            let below = frame.at.y + (lo.y - frame.centre[1]) * frame.scale - 8.0;
            let left = frame.at.x + (lo.x - frame.centre[0]) * frame.scale - 8.0;
            let ext = |v: &[V3], f: &dyn Fn(&[f64; 2]) -> f64, best: bool| {
                v.iter().copied().max_by(|a, b| {
                    let (x, y) = (f(&frame.plane(*a)), f(&frame.plane(*b)));
                    if best { x.total_cmp(&y) } else { y.total_cmp(&x) }
                })
            };
            let xs = |q: &[f64; 2]| q[0];
            let ys = |q: &[f64; 2]| q[1];
            let corners: Vec<V3> = run.finder_corners(&bodies);
            if let (Some(a), Some(b)) = (ext(&corners, &xs, false), ext(&corners, &xs, true)) {
                measured(s, run, &mut notes, format!("dim.{key}.width"), &frame, a, b, true, P2::new(frame.at.x, below), &bodies);
            }
            if let (Some(a), Some(b)) = (ext(&corners, &ys, false), ext(&corners, &ys, true)) {
                measured(s, run, &mut notes, format!("dim.{key}.height"), &frame, a, b, false, P2::new(left, frame.at.y), &bodies);
            }
        }
        // Bolt holes in the plan (or the view that looks down): spacing across both ways.
        let mut hole_note = None;
        if *suffix == "plan" || (run.m.vertical() && dot(*dir, run.m.axis()).abs() > 0.9) {
            let holes = holes_in(run, &frame, &bodies);
            if holes.len() >= 2 {
                let xs: Vec<f64> = holes.iter().map(|(c, _)| frame.plane(*c)[0]).collect();
                let ys: Vec<f64> = holes.iter().map(|(c, _)| frame.plane(*c)[1]).collect();
                let pick = |v: &[f64], max: bool| {
                    v.iter().enumerate().max_by(|a, b| if max { a.1.total_cmp(b.1) } else { b.1.total_cmp(a.1) }).map(|(i, _)| holes[i].0)
                };
                let top = frame.at.y + (ys.iter().copied().fold(f64::MIN, f64::max) - frame.centre[1]) * frame.scale + 10.0;
                let right = frame.at.x + (xs.iter().copied().fold(f64::MIN, f64::max) - frame.centre[0]) * frame.scale + 10.0;
                if let (Some(a), Some(b)) = (pick(&xs, false), pick(&xs, true)) {
                    measured(s, run, &mut notes, format!("dim.{key}.holes.x"), &frame, a, b, true, P2::new(frame.at.x, top), &bodies);
                }
                if let (Some(a), Some(b)) = (pick(&ys, false), pick(&ys, true)) {
                    measured(s, run, &mut notes, format!("dim.{key}.holes.y"), &frame, a, b, false, P2::new(right, frame.at.y), &bodies);
                }
                let r = holes.iter().map(|(_, r)| *r).fold(0.0, f64::max);
                hole_note = Some(format!("{} HOLES DIA {}", holes.len(), num(2.0 * r)));
            }
        }
        // The view's own title under it.
        if let Some((lo, _)) = plane_box(&frame, &pts) {
            let y = frame.at.y + (lo.y - frame.centre[1]) * frame.scale - 16.0;
            notes.text(P2::new(frame.at.x, y), 3.5, title);
            if let Some(h) = &hole_note {
                notes.text(P2::new(frame.at.x, y - 5.5), 2.5, h);
            }
        }
        notes.draw(s, run, &frame, &format!("Detail {} {suffix}", g.id));
    }
    let mut t = Notes::new();
    let title = format!("DETAIL {} - {}", marks.join(", "), kind_word(g.kind));
    t.text(P2::new(vc.x, text_top - 4.0), 5.0, &title);
    t.text(P2::new(vc.x, text_top - 11.0), 3.5, &format!("SCALE {}", scale_text(scale)));
    let parts: Vec<String> = g.parts.iter().map(|p| p.what.to_ascii_uppercase()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let mut line = String::new();
    let mut y = text_top - 18.0;
    for w in parts {
        if line.len() + w.len() > 70 {
            t.text(P2::new(vc.x, y), 2.5, &line);
            y -= 5.0;
            line.clear();
        }
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(&w);
    }
    if !line.is_empty() {
        t.text(P2::new(vc.x, y), 2.5, &line);
    }
    sheet_texts(s, run, t, sheet);
    Ok(())
}

fn skirt_detail(s: &mut Session, run: &mut Run, skirt: String, sheet: &str, role: &str, slot: usize) -> solidcraft_engine::Result<()> {
    let m = run.m;
    let Some(st) = m.r.station(&skirt) else { return Ok(()) };
    let axis = m.axis();
    let mut bodies = all_bodies_of(run, &skirt);
    let chairs: Vec<&triya_vessel::support::SupportGeom> = m.supports.iter().filter(|g| g.kind == "anchor_chair").collect();
    for g in &chairs {
        bodies.extend(all_bodies_of(run, &g.id));
    }
    // The base ring: at the skirt's bottom (z_from), the ring's outside.
    let (ring_od, ring_id, ring_t) = match st.detail {
        Detail::BaseRing { id, od, thickness } => (od, id, thickness),
        _ => (2.0 * (st.r_from + st.thickness), 2.0 * st.r_from, 0.0),
    };
    // Through a chair, else across the X axis.
    let chair_pts = chairs.first().map(|g| points_of(run, &all_bodies_of(run, &g.id))).unwrap_or_default();
    let toward = if chair_pts.is_empty() {
        [1.0, 0.0, 0.0]
    } else {
        let c = mul(chair_pts.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / chair_pts.len() as f64);
        unit(sub(c, mul(axis, dot(c, axis)))).unwrap_or([1.0, 0.0, 0.0])
    };
    let z0 = st.z_from;
    let reach_r = ring_od / 2.0;
    // The region: the ring and the chair, from inside the skirt to the ring's outside.
    let chair_top = chair_pts.iter().map(|p| dot(*p, axis)).fold(z0 + ring_t + 150.0, f64::max);
    let r_in = ring_id / 2.0 - 40.0;
    let r_out = reach_r + 40.0;
    let mid_r = (r_in + r_out) / 2.0;
    let mid_z = (z0 - 40.0 + chair_top + 40.0) / 2.0;
    let half = ((r_out - r_in) / 2.0).det_hypot((chair_top + 80.0 - z0) / 2.0);
    let (vc, text_top, room) = cell(slot);
    let scale = fit_scale(P2::new(2.0 * half, 2.0 * half), P2::new(room.x.min(room.y), room.x.min(room.y)));
    let key = format!("{role}.skirt");
    let centre = add(mul(axis, mid_z), mul(toward, mid_r));
    // Seen square to the plane through the axis and the chair, the base ring's edge to one side.
    let look = cross(axis, toward);
    let Some(frame) = detail_into(s, run, &key, &bodies, (look, axis), centre, half, scale, sheet, vc)? else { return Ok(()) };
    let mut notes = Notes::new();
    let p = |r: f64, z: f64| frame.paper(add(mul(axis, z), mul(toward, r)));
    let side = frame.paper_dir(toward).x.signum();
    let out = if side == 0.0 { 1.0 } else { side };
    // The ring: its width and thickness.
    if ring_t > 0.0 {
        let (a, b) = (p(ring_id / 2.0, z0), p(ring_od / 2.0, z0));
        notes.dim(a, b, a.sub(P2::new(0.0, 10.0)), P2::new(1.0, 0.0), format!("{} RING WIDTH", mm((ring_od - ring_id) / 2.0)));
        let (c, d) = (p(ring_od / 2.0, z0), p(ring_od / 2.0, z0 + ring_t));
        notes.dim(c, d, c.add(P2::new(10.0 * out, 0.0)), P2::new(0.0, 1.0), num(ring_t));
        notes.leader(b.add(P2::new(18.0 * out, -14.0)), b, &format!("BASE RING OD {} x ID {} x {} THK", mm(ring_od), mm(ring_id), num(ring_t)));
    }
    let wall = p(st.r_from + st.thickness, z0 + ring_t + 60.0);
    notes.leader(wall.add(P2::new(-30.0 * out, 20.0)), wall, &format!("SKIRT {} THK", num(st.thickness)));
    let weld = p(st.r_from + st.thickness, z0 + ring_t);
    notes.leader(weld.add(P2::new(24.0 * out, 26.0)), weld, "WELD: SKIRT TO BASE RING");
    notes.draw(s, run, &frame, "Detail skirt");
    let mut t = Notes::new();
    t.text(P2::new(vc.x, text_top - 4.0), 5.0, "DETAIL SKIRT BASE");
    t.text(P2::new(vc.x, text_top - 11.0), 3.5, &format!("SCALE {}", scale_text(frame.scale)));
    if let Some(g) = chairs.first() {
        let marks: Vec<&str> = chairs.iter().map(|g| g.id.as_str()).collect();
        let parts: Vec<String> = g.parts.iter().map(|p| p.what.to_ascii_uppercase()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        t.text(P2::new(vc.x, text_top - 18.0), 2.5, &format!("ANCHOR CHAIRS {}", marks.join(", ")));
        t.text(P2::new(vc.x, text_top - 23.5), 2.5, &parts.join(", "));
    }
    sheet_texts(s, run, t, sheet);
    Ok(())
}

// ------------------------------------------------------------------------------------------
// Setting plan
// ------------------------------------------------------------------------------------------

pub(crate) fn setting_plan(s: &mut Session, run: &mut Run, p: &Planned, hx: Option<&crate::hx_sheets::HxSet>) -> solidcraft_engine::Result<()> {
    let Some(sheet) = set_sheet(s, run, &p.role, &p.name, &p.size)? else { return Ok(()) };
    let bodies = run.visible_bodies();
    let pts = points_of(run, &bodies);
    let Some((lo, hi)) = triya_drawing::model::bounds(pts.iter().map(|q| P2::new(q[0], q[1]))) else {
        return Err(EngineError::Other("no bodies".into()));
    };
    // A removable bundle is pulled out through the front: the space it needs ahead of the
    // stationary tubesheet's face, as long as the bundle.
    let pull = hx.and_then(|x| {
        if !triya_hx::assembly::removable(&x.hx) {
            return None;
        }
        let l = triya_hx::assembly::pull_length(&x.hx).ok()?;
        Some((x.b.z_tubes.0 - l, x.b.z_tubes.0, x.b.baffle_od / 2.0, l))
    });
    let x0 = pull.map_or(lo.x, |(a, ..)| a.min(lo.x));
    let width = hi.x - x0;
    let height = (hi.y - lo.y).max(pull.map_or(0.0, |(.., r, _)| 2.0 * r));
    let room = P2::new(AREA_HI.x - AREA_LO.x - 120.0, AREA_HI.y - AREA_LO.y - 120.0);
    let scale = crate::layout::SCALES
        .iter()
        .filter(|d| **d >= 5.0)
        .map(|d| 1.0 / d)
        .find(|sc| width * sc <= room.x && height * sc <= room.y)
        .unwrap_or(1.0 / 2000.0);
    // The bodies' middle goes where the whole (with the pull space) is centred.
    let mid = P2::new((AREA_LO.x + AREA_HI.x) / 2.0, (AREA_LO.y + AREA_HI.y) / 2.0 + 10.0);
    let at = P2::new(mid.x + ((lo.x + hi.x) / 2.0 - (x0 + hi.x) / 2.0) * scale, mid.y);
    // The saddles in a view of their own laid over the vessel's: their base plates and bolt
    // holes, under the shell seen from above, stay in sight.
    let saddles: Vec<String> = run.m.supports.iter().filter(|g| g.kind == "saddle").map(|g| g.id.clone()).collect();
    let saddle_bodies: Vec<String> = saddles.iter().flat_map(|id| all_bodies_of(run, id)).collect();
    let rest: Vec<String> = bodies.iter().filter(|b| !saddle_bodies.contains(b)).cloned().collect();
    let Some(frame) = bodies_view(s, run, "setting.plan", &sheet, &rest, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], scale, at, false)? else { return Ok(()) };
    let under = match saddle_bodies.is_empty() {
        true => None,
        false => {
            let made = bodies_view(s, run, "setting.saddles", &sheet, &saddle_bodies, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], scale, at, true)?;
            match made {
                Some(f) => {
                    let probe = [lo.x, lo.y, 0.0];
                    let shift = frame.paper(probe).sub(f.paper(probe));
                    Some(crate::compose::moved(s, f, |g| g.at.add(shift))?)
                }
                None => None,
            }
        }
    };
    let holes_frame = under.as_ref().unwrap_or(&frame);
    let mut notes = Notes::new();
    let paper = |x: f64, y: f64| frame.paper([x, y, 0.0]);
    let top = paper(0.0, hi.y).y + 12.0;
    let bottom = paper(0.0, lo.y).y - 12.0;
    // Overall, end to end: from a corner of the model there, or the crown of a head (which is no
    // corner: one edge ends there alone) on the axis.
    let corners = run.finder_corners(&bodies);
    let end = |x: f64| corners.iter().copied().find(|c| (c[0] - x).abs() < 1e-3).unwrap_or([x, 0.0, 0.0]);
    let (front, back) = (end(lo.x), end(hi.x));
    measured(s, run, &mut notes, "dim.setting.overall".into(), &frame, front, back, true, P2::new(frame.at.x, top + 12.0), &bodies);
    // The saddles' anchor bolt holes: across each saddle, and saddle to saddle.
    let mut firsts: Vec<(String, V3)> = Vec::new();
    for (i, id) in saddles.iter().enumerate() {
        let sb = all_bodies_of(run, id);
        let mut holes = holes_in(run, holes_frame, &sb);
        holes.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.0[1].total_cmp(&b.0[1])));
        let Some(&(first, r)) = holes.first() else { continue };
        firsts.push((id.clone(), first));
        let ys: Vec<V3> = holes.iter().map(|h| h.0).collect();
        let ymin = ys.iter().copied().min_by(|a, b| a[1].total_cmp(&b[1]));
        let ymax = ys.iter().copied().max_by(|a, b| a[1].total_cmp(&b[1]));
        if let (Some(a), Some(b)) = (ymin, ymax) {
            let right = paper(a[0].max(b[0]), 0.0).x + 14.0 + 10.0 * i as f64;
            measured(s, run, &mut notes, format!("dim.setting.{id}.across"), holes_frame, a, b, false, P2::new(right, frame.at.y), &sb);
        }
        let xmin = ys.iter().copied().min_by(|a, b| a[0].total_cmp(&b[0]));
        let xmax = ys.iter().copied().max_by(|a, b| a[0].total_cmp(&b[0]));
        if let (Some(a), Some(b)) = (xmin, xmax)
            && (a[0] - b[0]).abs() > 1.0
        {
            measured(s, run, &mut notes, format!("dim.setting.{id}.along"), holes_frame, a, b, true, P2::new(frame.at.x, bottom), &sb);
        }
        let fp = frame.paper(first);
        notes.leader(fp.add(P2::new(-18.0, -26.0)), fp, &format!("{id}: {} HOLES DIA {}", holes.len(), num(2.0 * r)));
    }
    // Saddle to saddle, from the front end to the first.
    for w in firsts.windows(2) {
        let (a, b) = (w[0].1, w[1].1);
        let mut both = all_bodies_of(run, &w[0].0);
        both.extend(all_bodies_of(run, &w[1].0));
        measured(
            s,
            run,
            &mut notes,
            format!("dim.setting.{}-{}", w[0].0, w[1].0),
            holes_frame,
            a,
            b,
            true,
            P2::new(frame.at.x, bottom - 12.0),
            &both,
        );
    }
    if let Some((_, first)) = firsts.first() {
        measured(s, run, &mut notes, "dim.setting.front".into(), &frame, front, *first, true, P2::new(frame.at.x, bottom - 12.0), &bodies);
    }
    // The pull space, dashed, and how far it reaches past the front end.
    if let Some((a, b, r, l)) = pull {
        p_rect(&mut notes.p, paper(a, -r), paper(b, r));
        let y = paper(0.0, -r).y - 8.0;
        notes.dim(paper(a, 0.0), paper(b, 0.0), P2::new(0.0, paper(0.0, r).y + 8.0), P2::new(1.0, 0.0), format!("TUBE BUNDLE {}", mm(l)));
        if a < lo.x - 1.0 {
            notes.dim(paper(a, 0.0), paper(lo.x, 0.0), P2::new(0.0, y), P2::new(1.0, 0.0), format!("PULL SPACE {}", mm(lo.x - a)));
        }
        notes.text(paper((a + b) / 2.0, 0.0).add(P2::new(0.0, 0.0)), 3.5, "BUNDLE PULL SPACE");
    }
    let title_y = bottom - 34.0;
    notes.text(P2::new(frame.at.x, title_y), 5.0, "SETTING PLAN");
    notes.text(P2::new(frame.at.x, title_y - 7.0), 3.5, &format!("SCALE {}", scale_text(frame.scale)));
    notes.text(P2::new(frame.at.x, title_y - 13.0), 2.5, "ANCHOR BOLT HOLES MEASURED FROM THE MODEL; BOLTS, GROUT AND FOUNDATION BY OTHERS");
    crate::call(s, "drawing.sheet.set", json!({"sheet": sheet, "title_block_overrides": {"scale": scale_text(frame.scale)}}))?;
    notes.draw(s, run, &frame, "Setting plan");
    Ok(())
}

/// A dashed rectangle between paper corners `a` and `b`.
fn p_rect(p: &mut PaperPlotter, a: P2, b: P2) {
    use triya_drawing::plot::Plotter;
    p.set_line_style(triya_drawing::model::LineStyle::Phantom);
    p.polyline(&[a, P2::new(b.x, a.y), b, P2::new(a.x, b.y)], true);
    p.set_line_style(triya_drawing::model::LineStyle::Continuous);
}

impl Run<'_> {
    /// The corners of `bodies`' edges (where two or more of one body's edges end).
    pub(crate) fn finder_corners(&self, bodies: &[String]) -> Vec<V3> {
        self.edges.corners().into_iter().filter(|c| bodies.contains(&c.body)).map(|c| c.at).collect()
    }
}
