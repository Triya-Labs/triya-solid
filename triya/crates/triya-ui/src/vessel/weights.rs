// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The Weights page (Plan-2 G.1): `vessel.weights` case by case (empty, operating, test,
//! lifting, an exchanger's bundle) with each case's centre of gravity, the contents and the
//! insulation, plus the take-off and datasheet exports. Mass and geometry only: no code
//! calculations (Plan-2 answers).

use egui::RichText;
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;

use super::VesselPanel;
use super::edits::Action;
use super::workspace::button;

/// Run `vessel.weights` and keep the reply against the design's revision.
pub fn refresh(p: &mut VesselPanel, app: &mut SolveApp) {
    if let Some(v) = p.run(app, Action { id: "vessel.weights", params: json!({}) }) {
        p.weights = Some((app.session.revision, v));
    }
}

/// `x` with `places` decimals.
fn fmt_num(x: f64, places: usize) -> String {
    let s = format!("{x:.places$}");
    if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { s.trim_start_matches('-').to_string() } else { s }
}

fn num(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_f64).map_or_else(|| "–".into(), |x| fmt_num(x, 1))
}

fn offset(v: &Value) -> String {
    match v.get("cog_offset_mm").and_then(Value::as_array) {
        Some(a) if a.len() == 2 => format!("{}, {}", num_at(&a[0]), num_at(&a[1])),
        _ => "–".into(),
    }
}

fn num_at(v: &Value) -> String {
    v.as_f64().map_or_else(|| "–".into(), |x| fmt_num(x, 0))
}

fn case_label(name: &str) -> &str {
    match name {
        "empty" => "Empty",
        "operating" => "Operating",
        "test" => "Test (water)",
        "lifting" => "Lifting",
        "bundle" => "Bundle pull",
        other => other,
    }
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    if p.doc.is_none() {
        ui.label("The design has no vessel.");
        return;
    }
    let stale = p.weights.as_ref().is_some_and(|(rev, _)| *rev != app.session.revision);
    ui.horizontal_wrapped(|ui| {
        let label = if p.weights.is_some() { "Weigh again" } else { "Weigh" };
        if button(ui, label, "vessel.weights: every case from the built bodies (regenerate first)", "weights:run") {
            refresh(p, app);
        }
        if stale {
            ui.label(RichText::new("The design changed since").color(t.warning).size(11.0));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Export");
        if button(ui, "Take-off (Excel)…", "vessel.mto.export: plates, heads, pipe, flanges, bolting, gaskets", "weights:mto_xlsx") {
            p.export_mto(app, "xlsx");
        }
        if button(ui, "Take-off (CSV)…", "vessel.mto.export as CSV", "weights:mto_csv") {
            p.export_mto(app, "csv");
        }
        if button(ui, "Datasheet…", "vessel.datasheet.export: the whole vessel as a sheet (CSV)", "weights:datasheet") {
            p.export_datasheet(app, "csv");
        }
        if button(ui, "STEP per component…", "vessel.export.step: one STEP file a component", "weights:step") {
            p.export_step(app);
        }
    });
    ui.label(RichText::new("From the measured bodies and the materials' densities. No code calculations.").color(t.text_dim).size(11.0));
    let Some((_, v)) = p.weights.clone() else {
        ui.label(RichText::new("Weigh lists each case once the vessel is built.").color(t.text_dim));
        return;
    };
    ui.separator();
    egui::ScrollArea::vertical().id_salt("triya_weights").show(ui, |ui| {
        egui::Grid::new("triya_weight_cases").striped(true).num_columns(5).show(ui, |ui| {
            for h in ["Case", "kg", "Handbook kg", "CoG from datum, mm", "CoG across, mm"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for c in v.get("cases").and_then(Value::as_array).into_iter().flatten() {
                let name = c.get("case").and_then(Value::as_str).unwrap_or("");
                ui.label(case_label(name));
                ui.label(num(c, "weight_kg"));
                let delta = c.get("delta_pct").and_then(Value::as_f64);
                let hb = num(c, "handbook_kg");
                ui.label(match delta {
                    Some(d) => format!("{hb} ({}{} %)", if d >= 0.0 { "+" } else { "" }, fmt_num(d, 1)),
                    None => hb,
                });
                ui.label(num(c, "cog_axial_mm"));
                ui.label(offset(c));
                ui.end_row();
            }
        });
        let water = v.get("water_m3").and_then(Value::as_f64).unwrap_or(0.0);
        ui.label(format!("Test water {} m³", fmt_num(water, 3)));
        if let Some(ins) = v.get("insulation").filter(|i| !i.is_null()) {
            ui.label(format!("Insulation {} kg over {} m²", num(ins, "kg"), num(ins, "area_m2")));
        }
        let contents = v.get("contents").and_then(Value::as_array).cloned().unwrap_or_default();
        if !contents.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Contents").strong());
            for l in &contents {
                let name = l.get("name").and_then(Value::as_str).unwrap_or("liquid");
                ui.label(format!("{name}: {} kg, {} m³, centre {} mm from the datum", num(l, "kg"), num(l, "volume_m3"), num(l, "cog_axial_mm")));
            }
        }
        for w in v.get("warnings").and_then(Value::as_array).into_iter().flatten() {
            ui.label(RichText::new(w.as_str().unwrap_or("")).color(t.warning).size(11.0));
        }
    });
}
