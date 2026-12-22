// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The tubesheet layout editor (Plan-2 E2.3): the exchanger's tubesheet drawn from the layout
//! engine, seen from the front (channel) end. The outer tube limit, the shell, the pass lanes,
//! the impingement zones and every hole, coloured by pass; tie rods, plugs, dummy tubes and
//! removed positions each in their own mark. Pick a tool and click a hole (or drag a box over
//! several) to plug it, remove it, turn it into a tie rod or a dummy tube, or put a tube back.
//! Each click is one `hx.bundle.set {edits}` (one undo step), the same JSON a script sends; the
//! counts, the counts per pass and the bundle's weight follow at once, because the layout is
//! computed here from the document (`triya_hx::bundle_cmds::layout_reply`), not from solids.
//!
//! The level of detail (envelope, outline, full) is picked here too (`hx.lod`); the panel then
//! regenerates off the window thread.

use cad_geom::det::DetMath as _;
use std::rc::Rc;

use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use serde_json::json;
use solidcraft_theme::Tokens;
use triya_hx::bundle_cmds::{LayoutReply, layout_reply};
use triya_vessel::model::VesselDoc;

use crate::vessel::edits::Action;

/// What a click does to a hole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Plug,
    Remove,
    TieRod,
    Dummy,
    /// Put a tube back (the hole's edit is dropped when that is what the layout gives it).
    Tube,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Plug, Tool::Remove, Tool::TieRod, Tool::Dummy, Tool::Tube];

    /// The `as` of `hx.bundle.set`'s edits.
    pub fn word(self) -> &'static str {
        match self {
            Tool::Plug => "plug",
            Tool::Remove => "removed",
            Tool::TieRod => "tie_rod",
            Tool::Dummy => "dummy",
            Tool::Tube => "tube",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Plug => "Plug",
            Tool::Remove => "Remove",
            Tool::TieRod => "Tie rod",
            Tool::Dummy => "Dummy",
            Tool::Tube => "Tube",
        }
    }
}

/// What the editor asks the panel to do this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub action: Option<Action>,
    /// Regenerate after the action (a new level of detail).
    pub regenerate: bool,
}

/// The editor's own state.
#[derive(Default)]
pub struct BundleEditor {
    pub tool: Tool,
    /// 1 fits the tubesheet in the panel; up to 8.
    pub zoom: f32,
    cache: Option<(u64, Result<Rc<LayoutReply>, String>)>,
    drag_from: Option<Pos2>,
    /// The hole under the pointer last frame.
    pub hovered: Option<String>,
}

/// Whether `doc` holds an exchanger (the editor's page shows only then).
pub fn has_exchanger(doc: &VesselDoc) -> bool {
    doc.exchanger.as_ref().is_some_and(|x| x.designation.is_some())
}

impl BundleEditor {
    /// The layout of `doc`'s exchanger, computed once per design revision.
    pub fn layout(&mut self, doc: &VesselDoc, revision: u64) -> Result<Rc<LayoutReply>, String> {
        if self.cache.as_ref().is_none_or(|(r, _)| *r != revision) {
            let computed = match triya_hx::model::HxSpec::of(doc) {
                None => Err("the design has no exchanger (New Exchanger makes one)".to_string()),
                Some(Err(e)) => Err(e.to_string()),
                Some(Ok((d, spec))) => spec.resolve(d).and_then(|hx| layout_reply(doc, &hx, true)).map(Rc::new).map_err(|e| e.to_string()),
            };
            self.cache = Some((revision, computed));
        }
        match &self.cache {
            Some((_, r)) => r.clone(),
            None => Err(String::new()),
        }
    }

    /// The page: counts, level of detail, tools and the canvas.
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &VesselDoc, revision: u64) -> Output {
        let t = Tokens::get();
        let mut out = Output::default();
        if self.zoom < 1.0 {
            self.zoom = 1.0;
        }
        let l = match self.layout(doc, revision) {
            Ok(l) => l,
            Err(e) => {
                ui.label(egui::RichText::new(e).color(t.warning));
                return out;
            }
        };
        let c = &l.counts;
        ui.label(egui::RichText::new(format!(
            "{}  ·  OTL {:.0}  ·  tubes {:.2} on {:.2} pitch, {:.0}°  ·  {} pass{}",
            l.designation,
            l.otl_mm,
            l.tube_od_mm,
            l.pitch_mm,
            l.layout_deg,
            l.passes,
            if l.passes == 1 { "" } else { "es" }
        )));
        let per_pass: Vec<String> = c.per_pass.iter().enumerate().map(|(i, n)| format!("{}: {n}", i + 1)).collect();
        ui.label(
            egui::RichText::new(format!(
                "{} {}  ·  holes {}  ·  per pass {}  ·  tie rods {}  ·  plugged {}  ·  dummies {}  ·  removed {}  ·  bundle {:.0} kg",
                c.tubes,
                if l.u_bundle { "U-tubes" } else { "tubes" },
                c.tube_holes,
                per_pass.join(", "),
                c.tie_rods,
                c.plugged,
                c.dummies,
                c.removed,
                l.bundle_weight_kg
            ))
            .strong(),
        );
        if let Some(b) = &l.baffles {
            ui.label(egui::RichText::new(format!(
                "{} {}: {} plates, cut {:.0} %, spacing {:.0} (inlet {:.0}, outlet {:.0}), {:.0} thk",
                b.kind.replace('_', " "),
                b.orientation,
                b.plates.len(),
                b.cut_pct,
                b.spacing_mm,
                b.inlet_mm,
                b.outlet_mm,
                b.thickness_mm
            )));
        }
        ui.label(egui::RichText::new(format!("Rule values are {}.", l.note)).color(t.text_dim).size(11.0));
        ui.horizontal_wrapped(|ui| {
            ui.label("Detail");
            for (level, label, tip) in [
                ("envelope", "Envelope", "The bundle as one cylinder at the OTL, plain plates, tie rods: instant"),
                ("outline", "Outline", "Every tube as a rod, the outer row's holes cut: for reviews"),
                ("full", "Full", "Every tube hollow, every hole cut: for STEP export and clash checks (slow)"),
            ] {
                if ui.selectable_label(l.lod == level, label).on_hover_text(tip).clicked() && l.lod != level {
                    out.action = Some(Action { id: "hx.lod", params: json!({"level": level, "regenerate": false}) });
                    out.regenerate = true;
                }
            }
            ui.separator();
            ui.label("Click to");
            for tool in Tool::ALL {
                ui.selectable_value(&mut self.tool, tool, tool.label());
            }
            ui.separator();
            ui.add(egui::Slider::new(&mut self.zoom, 1.0..=8.0).text("zoom").logarithmic(true));
        });
        if (c.plugged + c.dummies + c.removed > 0 || l.holes.iter().any(|h| h.edited))
            && ui.small_button("Clear edits").on_hover_text("hx.bundle.set {clear_edits: true}: every hole back to the layout's own").clicked()
        {
            out.action = Some(Action { id: "hx.bundle.set", params: json!({"clear_edits": true}) });
        }
        // Fit the panel's width and what is left of its height (the hint line below needs ~40).
        let side = (ui.available_width() - 4.0).min(ui.available_height() - 40.0).clamp(240.0, 900.0);
        let size = side * self.zoom;
        egui::ScrollArea::both().max_height(side).max_width(side).id_salt("triya_tubesheet").show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
            if let Some(a) = self.canvas(ui, rect, &resp, &l) {
                out.action = Some(a);
            }
        });
        if let Some(id) = &self.hovered
            && let Some(h) = l.holes.iter().find(|h| &h.id == id)
        {
            ui.label(
                egui::RichText::new(format!("{}  ({:.1}, {:.1})  {} , pass {}", h.id, h.u, h.v, h.kind.replace('_', " "), h.pass)).color(t.text_dim),
            );
        } else {
            ui.label(egui::RichText::new("Seen from the channel end. Click a hole, or drag a box over several.").color(t.text_dim).size(11.0));
        }
        for w in &l.warnings {
            ui.label(egui::RichText::new(w).color(t.warning).size(11.0));
        }
        out
    }

    /// Paint the tubesheet into `rect` and turn a click or a box into an edit.
    fn canvas(&mut self, ui: &egui::Ui, rect: Rect, resp: &egui::Response, l: &LayoutReply) -> Option<Action> {
        let t = Tokens::get();
        let painter = ui.painter_at(rect);
        let c = rect.center();
        let r_shell = (l.shell_id_mm / 2.0).max(l.otl_mm / 2.0).max(1.0);
        let scale = (rect.width() * 0.47) / r_shell as f32;
        let to_screen = |u: f64, v: f64| -> Pos2 { c + vec2(u as f32, -(v as f32)) * scale };
        let to_model = |p: Pos2| -> (f64, f64) { (f64::from((p.x - c.x) / scale), f64::from(-(p.y - c.y) / scale)) };
        painter.rect_filled(rect, 0.0, t.panel);
        // The shell and the outer tube limit.
        painter.circle_stroke(c, (l.shell_id_mm / 2.0) as f32 * scale, Stroke::new(2.0, t.text));
        if let Some(b) = &l.baffles {
            painter.circle_stroke(c, (b.od_mm / 2.0) as f32 * scale, Stroke::new(1.0, t.text_dim));
        }
        dashed_circle(&painter, c, (l.otl_mm / 2.0) as f32 * scale, Stroke::new(1.0, t.accent));
        // Lanes as light bands.
        for lane in &l.lanes {
            let half = (lane.width_mm / 2.0) as f32 * scale;
            let reach = (l.otl_mm / 2.0) as f32 * scale;
            let band = if lane.kind == "vertical" {
                let x = to_screen(lane.at_mm, 0.0).x;
                Rect::from_min_max(Pos2::new(x - half, c.y - reach), Pos2::new(x + half, c.y + reach))
            } else {
                let y = to_screen(0.0, lane.at_mm).y;
                Rect::from_min_max(Pos2::new(c.x - reach, y - half), Pos2::new(c.x + reach, y + half))
            };
            painter.rect_filled(band, 0.0, t.accent_soft.gamma_multiply(0.5));
            painter.line_segment(
                if lane.kind == "vertical" { [band.center_top(), band.center_bottom()] } else { [band.left_center(), band.right_center()] },
                Stroke::new(1.0, t.text_dim),
            );
        }
        // Impingement zones: a mark on the OTL at the nozzle's azimuth.
        for z in &l.zones {
            let a = z[0].to_radians();
            let (du, dv) = (a.det_sin(), a.det_cos());
            let outer = l.otl_mm / 2.0;
            let inner = outer - z[1];
            let (pu, pv) = (-dv, du);
            let corners = [
                to_screen(outer * du + z[2] * pu, outer * dv + z[2] * pv),
                to_screen(outer * du - z[2] * pu, outer * dv - z[2] * pv),
                to_screen(inner * du - z[2] * pu, inner * dv - z[2] * pv),
                to_screen(inner * du + z[2] * pu, inner * dv + z[2] * pv),
            ];
            painter.add(egui::Shape::convex_polygon(corners.to_vec(), t.warning.gamma_multiply(0.25), Stroke::new(1.0, t.warning)));
        }
        // The holes.
        let r = ((l.tube_od_mm / 2.0) as f32 * scale).max(1.5);
        let palette = t.library_highlights;
        let pointer = resp.hover_pos();
        let mut hovered: Option<(f32, String)> = None;
        for h in &l.holes {
            let p = to_screen(h.u, h.v);
            if !rect.expand(r).contains(p) {
                continue;
            }
            let pass_col = palette[(h.pass.saturating_sub(1) as usize) % palette.len()];
            match h.kind.as_str() {
                "tube" => {
                    painter.circle(p, r, pass_col.gamma_multiply(0.35), Stroke::new(1.0, pass_col));
                }
                "tie_rod" => {
                    painter.circle_filled(p, r, t.error);
                }
                "plug" => {
                    painter.circle_filled(p, r, t.text_dim);
                    let d = r * 0.7;
                    painter.line_segment([p + vec2(-d, -d), p + vec2(d, d)], Stroke::new(1.0, t.panel));
                    painter.line_segment([p + vec2(-d, d), p + vec2(d, -d)], Stroke::new(1.0, t.panel));
                }
                "dummy" => {
                    painter.circle_filled(p, r, t.text);
                }
                _ => {
                    painter.circle_stroke(p, r * 0.6, Stroke::new(1.0, t.text_dim.gamma_multiply(0.5)));
                }
            }
            if h.edited {
                painter.circle_stroke(p, r + 1.5, Stroke::new(1.0, t.accent));
            }
            if let Some(m) = pointer {
                let d = m.distance(p);
                if d <= r.max(4.0) && hovered.as_ref().is_none_or(|(b, _)| d < *b) {
                    hovered = Some((d, h.id.clone()));
                }
            }
        }
        if let Some((_, id)) = &hovered
            && let Some(h) = l.holes.iter().find(|h| &h.id == id)
        {
            painter.circle_stroke(to_screen(h.u, h.v), r + 2.5, Stroke::new(2.0, t.accent));
        }
        self.hovered = hovered.map(|(_, id)| id);
        // The pass numbers at the centre of each pass's holes.
        for pass in 1..=l.counts.per_pass.len() as u32 {
            let mine: Vec<&_> = l.holes.iter().filter(|h| h.pass == pass && h.kind == "tube").collect();
            if mine.is_empty() {
                continue;
            }
            let n = mine.len() as f64;
            let (u, v) = (mine.iter().map(|h| h.u).sum::<f64>() / n, mine.iter().map(|h| h.v).sum::<f64>() / n);
            painter.text(to_screen(u, v), egui::Align2::CENTER_CENTER, format!("{pass}"), egui::FontId::proportional(18.0), t.text);
        }
        painter.text(
            rect.left_top() + vec2(6.0, 4.0),
            egui::Align2::LEFT_TOP,
            "seen from the channel end",
            egui::FontId::proportional(10.0),
            t.text_dim,
        );
        // A box drag applies the tool to every hole in it; a click to the hole under the pointer.
        if resp.drag_started() {
            self.drag_from = resp.interact_pointer_pos();
        }
        if let (Some(a), Some(b)) = (self.drag_from, resp.interact_pointer_pos())
            && resp.dragged()
        {
            painter.rect_stroke(Rect::from_two_pos(a, b), 0.0, Stroke::new(1.0, t.accent), egui::StrokeKind::Middle);
        }
        if resp.drag_stopped()
            && let (Some(a), Some(b)) = (self.drag_from.take(), resp.interact_pointer_pos())
        {
            let (u0, v0) = to_model(a);
            let (u1, v1) = to_model(b);
            return self.edit_box((u0.min(u1), v0.min(v1)), (u0.max(u1), v0.max(v1)), l);
        }
        if resp.clicked()
            && let Some(id) = &self.hovered
        {
            return Some(self.edit(std::slice::from_ref(id)));
        }
        None
    }

    /// `hx.bundle.set` for holes by id.
    pub fn edit(&self, ids: &[String]) -> Action {
        let edits: Vec<serde_json::Value> = ids.iter().map(|id| json!({"hole": id, "as": self.tool.word()})).collect();
        Action { id: "hx.bundle.set", params: json!({ "edits": edits }) }
    }

    /// `hx.bundle.set` for every hole whose centre is in the box (u, v mm).
    pub fn edit_box(&self, lo: (f64, f64), hi: (f64, f64), l: &LayoutReply) -> Option<Action> {
        let ids: Vec<String> = l.holes.iter().filter(|h| h.u >= lo.0 && h.u <= hi.0 && h.v >= lo.1 && h.v <= hi.1).map(|h| h.id.clone()).collect();
        (!ids.is_empty()).then(|| self.edit(&ids))
    }
}

fn dashed_circle(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke) {
    let n = 96;
    for i in (0..n).step_by(2) {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        painter.line_segment([c + Vec2::angled(a0) * r, c + Vec2::angled(a1) * r], stroke);
    }
}

/// The colour a pass is drawn in (for the tests and the legend).
pub fn pass_colour(pass: u32) -> Color32 {
    let p = Tokens::get().library_highlights;
    p[(pass.saturating_sub(1) as usize) % p.len()]
}
