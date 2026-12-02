// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The templates gallery and new-vessel wizard (Plan-2 C.4): the templates `vessel.template.list`
//! names, each as a card with a true-shape thumbnail, then the four things a datasheet starts
//! with (tag, title, diameter, tangent-to-tangent length). Create runs one
//! `vessel.template.new {replace: true}`; the workspace then selects the main course.

use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::model::{DiameterBasis, Orientation};

use super::VesselPanel;
use super::edits::Action;
use super::strip::sample;
use super::workspace::publish;

/// One template, as the gallery shows it.
#[derive(Clone, Debug)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub description: String,
    pub vertical: bool,
    pub inside: bool,
    pub diameter_mm: f64,
    pub length_mm: f64,
    /// The profile, `(axial, radius)` polylines, and its extent.
    lines: Vec<Vec<[f64; 2]>>,
    z: (f64, f64),
    r_max: f64,
}

/// The gallery's state.
#[derive(Clone, Debug, Default)]
pub struct Gallery {
    pub open: bool,
    /// The template picked (a `vessel.template.list` id).
    pub choice: Option<String>,
    pub tag: String,
    pub title: String,
    pub diameter: String,
    pub length: String,
    cards: Vec<Card>,
    error: Option<String>,
}

/// The shipped templates as cards (from the same documents `vessel.template.new` starts from).
pub fn cards() -> Vec<Card> {
    let mut out = Vec::new();
    for (id, _) in triya_vessel::place::TEMPLATES {
        let Some(Ok(doc)) = triya_vessel::place::template(id) else { continue };
        let Ok(r) = triya_vessel::eval::resolve(&doc) else { continue };
        let lines: Vec<Vec<[f64; 2]>> = triya_vessel::shapes::revolved(&r).iter().flat_map(|p| p.segs.iter().map(sample)).collect();
        let r_max = r.stations.iter().map(|s| s.r_from.max(s.r_to) + s.thickness).fold(1.0, f64::max);
        out.push(Card {
            id: id.to_string(),
            title: doc.title.clone().unwrap_or_else(|| id.to_string()),
            description: doc.notes.first().cloned().unwrap_or_default(),
            vertical: doc.global.orientation == Orientation::Vertical,
            inside: doc.global.diameter_basis == DiameterBasis::Inside,
            diameter_mm: doc.elements.iter().find_map(|e| e.diameter_mm).unwrap_or(0.0),
            length_mm: r.tl_to_tl().unwrap_or(0.0),
            lines,
            z: (r.z_min, r.z_max),
            r_max,
        });
    }
    out
}

/// Draw a card's thumbnail into `rect`: standing up for a vertical vessel.
fn thumbnail(painter: &egui::Painter, c: &Card, rect: Rect, ink: egui::Color32) {
    let len = (c.z.1 - c.z.0).max(1.0);
    let (along, across) = if c.vertical { (rect.height() - 8.0, rect.width() - 8.0) } else { (rect.width() - 8.0, rect.height() - 8.0) };
    let s = (along / len as f32).min(across / (2.0 * c.r_max as f32));
    let centre = rect.center();
    let mid = (c.z.0 + c.z.1) / 2.0;
    let at = |q: [f64; 2], sign: f64| -> Pos2 {
        let a = (q[0] - mid) as f32 * s;
        let r = (sign * q[1]) as f32 * s;
        if c.vertical { pos2(centre.x + r, centre.y - a) } else { pos2(centre.x + a, centre.y - r) }
    };
    for line in &c.lines {
        for sign in [1.0, -1.0] {
            painter.add(egui::Shape::line(line.iter().map(|q| at(*q, sign)).collect(), Stroke::new(1.2, ink)));
        }
    }
}

/// The `vessel.template.new` call the wizard's fields give (`None`, with why, when a field is
/// not a length).
pub fn create_action(g: &Gallery, units: super::units::Units) -> Result<Action, String> {
    let template = g.choice.clone().ok_or("pick a template")?;
    let mut params = json!({"template": template, "replace": true});
    if !g.tag.trim().is_empty() {
        params["id"] = json!(g.tag.trim());
    }
    if !g.title.trim().is_empty() {
        params["title"] = json!(g.title.trim());
    }
    for (key, text, what) in [("diameter_mm", &g.diameter, "the diameter"), ("length_mm", &g.length, "the length")] {
        if text.trim().is_empty() {
            continue;
        }
        let v = units.parse(text).ok_or_else(|| format!("{what} `{}` is not a length", text.trim()))?;
        params[key] = Value::from(v);
    }
    Ok(Action { id: "vessel.template.new", params })
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context) {
    let _ = app;
    if !p.gallery.open {
        return;
    }
    if p.gallery.cards.is_empty() {
        p.gallery.cards = cards();
    }
    if p.gallery.choice.is_none() {
        p.gallery.choice = p.gallery.cards.first().map(|c| c.id.clone());
    }
    let t = Tokens::get();
    let units = p.units;
    let replaces = p.doc.is_some();
    let mut g = std::mem::take(&mut p.gallery);
    let window = solidcraft_ui_egui::ui_kit::Window::new(egui::Id::unique("triya_gallery"), "library", "New vessel from a template")
        .actions("Create", "Cancel", None);
    let (closed, action) = window.show(ctx, g.choice.is_some(), |ui| {
        ui.label(RichText::new("Pick a starting shape, then give the datasheet's main sizes. Everything stays editable.").color(t.text_dim));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for c in &g.cards {
                let picked = g.choice.as_deref() == Some(c.id.as_str());
                let (rect, resp) = ui.allocate_exact_size(vec2(150.0, 170.0), Sense::click());
                publish(&format!("gallery:{}", c.id), rect);
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 6.0, if picked { t.accent.gamma_multiply(0.14) } else { t.panel });
                painter.rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(if picked { 2.0 } else { 1.0 }, if picked { t.accent } else { t.text_dim }),
                    egui::StrokeKind::Inside,
                );
                thumbnail(&painter, c, Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(134.0, 110.0)), t.text);
                painter.text(rect.left_bottom() + vec2(8.0, -34.0), Align2::LEFT_TOP, &c.title, FontId::proportional(11.5), t.text);
                let sizes = format!("Ø{} × {} TL–TL", units.show(c.diameter_mm), units.show_with(c.length_mm));
                painter.text(rect.left_bottom() + vec2(8.0, -17.0), Align2::LEFT_TOP, sizes, FontId::proportional(10.0), t.text_dim);
                let resp = resp.on_hover_text(if c.description.is_empty() { c.title.as_str() } else { c.description.as_str() });
                if resp.clicked() {
                    g.choice = Some(c.id.clone());
                }
            }
        });
        ui.add_space(6.0);
        let card = g.cards.iter().find(|c| Some(&c.id) == g.choice.as_ref()).cloned();
        egui::Grid::new("triya_gallery_fields").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, label: &str, text: &mut String, hint: String, key: &str| {
                ui.label(label);
                let r = ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(200.0));
                publish(&format!("gallery:{key}"), r.rect);
                ui.end_row();
            };
            row(ui, "Tag", &mut g.tag, "V-101".into(), "tag");
            row(ui, "Title", &mut g.title, card.as_ref().map_or_else(String::new, |c| c.title.clone()), "title");
            let basis = if card.as_ref().is_some_and(|c| c.inside) { "Inside diameter" } else { "Outside diameter" };
            row(ui, basis, &mut g.diameter, card.as_ref().map_or_else(String::new, |c| units.show(c.diameter_mm)), "diameter");
            row(ui, "Length TL–TL", &mut g.length, card.as_ref().map_or_else(String::new, |c| units.show(c.length_mm)), "length");
        });
        ui.label(RichText::new(format!("Lengths in {}; empty fields keep the template's.", units.suffix())).color(t.text_dim).size(11.0));
        if replaces {
            ui.label(RichText::new("Create replaces the vessel in this design (Undo brings it back).").color(t.warning));
        }
        if let Some(e) = &g.error {
            ui.label(RichText::new(e).color(t.error));
        }
    });
    match action {
        solidcraft_ui_egui::ui_kit::Action::Ok => match create_action(&g, units) {
            Ok(a) => {
                p.queue(Some(a));
                g.open = false;
                g.error = None;
            }
            Err(e) => g.error = Some(e),
        },
        solidcraft_ui_egui::ui_kit::Action::Cancel => g.open = false,
        _ => {}
    }
    if closed {
        g.open = false;
    }
    p.gallery = g;
}

#[cfg(test)]
mod tests {
    use super::*;
    use triya_vessel::model::LengthUnit;

    #[test]
    fn every_template_has_a_card_and_a_shape() {
        let cards = cards();
        assert_eq!(cards.len(), triya_vessel::place::TEMPLATES.len());
        for c in &cards {
            assert!(!c.lines.is_empty() && c.diameter_mm > 0.0 && c.length_mm > 0.0, "{c:?}");
        }
        assert!(cards.iter().any(|c| !c.vertical), "a horizontal one");
    }

    #[test]
    fn the_wizard_reads_lengths_in_the_display_unit() {
        let g = Gallery { choice: Some("vertical-skirt".into()), tag: " V-7 ".into(), diameter: "60".into(), ..Gallery::default() };
        let a = create_action(&g, super::super::units::Units(LengthUnit::Inch)).unwrap();
        assert_eq!(a.id, "vessel.template.new");
        assert_eq!(a.params["id"], "V-7");
        assert!((a.params["diameter_mm"].as_f64().unwrap() - 1524.0).abs() < 1e-9);
        assert!(a.params.get("length_mm").is_none());
        let bad = Gallery { length: "long".into(), ..g };
        assert!(create_action(&bad, super::super::units::Units(LengthUnit::Mm)).is_err());
    }
}
