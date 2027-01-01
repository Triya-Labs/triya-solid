// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Material fields: a field as wide as its panel to type any name in, with a list of the common
//! materials by product form beside it (`triya_stdlib::material`), and the vessel's materials on
//! its page: ready sets, the plate, and one row for every other form.

use egui::RichText;
use egui::containers::menu::{MenuButton, MenuConfig};
use serde_json::{Map, Value, json};
use solidcraft_theme::Tokens;
use triya_stdlib::Verified;
use triya_vessel::VesselDoc;
use triya_vessel::material::{self, Form, Library};

use super::workspace::publish;
use super::{Action, VesselPanel, edits};

/// The list's button, beside its field.
const BUTTON_W: f32 = 26.0;
/// The width and the height of the open list.
const LIST: egui::Vec2 = egui::vec2(330.0, 300.0);

/// What the open list shows: which field opened it, the form it is on, the search typed.
#[derive(Clone, Debug, Default)]
pub(super) struct Picker {
    key: String,
    form: Option<Form>,
    search: String,
}

fn form_name(f: Form) -> &'static str {
    match f {
        Form::Plate => "Plate",
        Form::Pipe => "Pipe",
        Form::Tube => "Tube",
        Form::Forging => "Forging, flange",
        Form::Fitting => "Fitting",
        Form::Casting => "Casting",
        Form::Bar => "Bar",
        Form::Bolting => "Bolts",
        Form::Nut => "Nuts",
        Form::Structural => "Structural",
    }
}

/// Whether every word of `search` is in the name, its form, its family or its note (`316l pipe`).
/// Dashes and dots may be left out.
fn found(search: &str, texts: &[&str]) -> bool {
    let plain = |s: &str| s.to_lowercase().replace(['-', '.', ' '], "");
    let all: Vec<String> = texts.iter().map(|t| plain(t)).collect();
    search.split_whitespace().all(|w| all.iter().any(|t| t.contains(&plain(w))))
}

/// The list: the forms, a search over all of them, and the names by family. The name clicked;
/// `Some("")` for the automatic one.
fn list(ui: &mut egui::Ui, picker: &mut Picker, current: &str, usual: &str) -> Option<String> {
    let t = Tokens::get();
    let lib = Library::get();
    let mut out = None;
    ui.set_width(LIST.x);
    let r = ui.add(egui::TextEdit::singleline(&mut picker.search).hint_text("Search all: 316L, C276, bolts").desired_width(LIST.x - 12.0));
    publish("material:search", r.rect);
    let searching = !picker.search.trim().is_empty();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for f in Form::LISTED {
            let r = ui.selectable_label(!searching && picker.form == Some(f), form_name(f));
            publish(&format!("material:form:{}", f.code()), r.rect);
            if r.clicked() {
                picker.form = Some(f);
                picker.search.clear();
            }
        }
    });
    ui.separator();
    if !usual.is_empty() {
        let r = ui.selectable_label(current.is_empty(), format!("Automatic: {usual}"));
        publish("material:automatic", r.rect);
        if r.on_hover_text("Leave the field empty: the material that goes with the rest of the vessel").clicked() {
            out = Some(String::new());
        }
    }
    // (one height whatever is found: a list that opened upwards must not move under the pointer)
    egui::ScrollArea::vertical().max_height(LIST.y).auto_shrink([false, false]).id_salt("triya_material_list").show(ui, |ui| {
        let mut heading = (None, "");
        let mut any = false;
        for (i, row) in lib.rows.iter().enumerate() {
            let show = |n: &str| found(&picker.search, &[n, &row.family, &row.note, form_name(row.form)]);
            let names: Vec<&String> = row.names.iter().filter(|n| if searching { show(n) } else { picker.form == Some(row.form) }).collect();
            if names.is_empty() {
                continue;
            }
            any = true;
            if heading != (Some(row.form), row.family.as_str()) {
                heading = (Some(row.form), row.family.as_str());
                ui.add_space(4.0);
                let text = if searching { format!("{} · {}", form_name(row.form), row.family) } else { row.family.clone() };
                ui.label(RichText::new(text).color(t.text_dim).size(11.0));
            }
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                    for n in names {
                        let r = ui.add(egui::Button::selectable(current == n.as_str(), n.as_str()).wrap_mode(egui::TextWrapMode::Extend));
                        publish(&format!("material:pick:{n}"), r.rect);
                        if r.on_hover_text(about(row)).clicked() {
                            out = Some(n.clone());
                        }
                    }
                });
            });
        }
        if !any {
            ui.label(RichText::new("Not in the list. Type the name in the field itself: any name is kept.").color(t.text_dim));
        }
    });
    ui.separator();
    ui.label(RichText::new("Names only: check the grade and its limits in your code edition.").color(t.text_dim).size(11.0));
    out
}

/// The hover text of a row's names.
fn about(row: &triya_stdlib::material::MaterialRow) -> String {
    let mut s = format!("{} · {}", form_name(row.form), row.family);
    if !row.note.is_empty() {
        s.push_str(&format!("\n{}", row.note));
    }
    s.push_str(&format!("\n{:.0} kg/m³", row.density_kg_m3.unwrap_or(7850.0)));
    if row.verified != Verified::TwoSource {
        s.push_str("\nName from one public source");
    }
    s
}

impl VesselPanel {
    /// A material: a field that fills the line and, at its end, the list of common names, opened on
    /// `form`. `usual` is what an empty field stands for. The new text once it is typed or picked.
    pub(super) fn material_field(&mut self, ui: &mut egui::Ui, key: &str, current: &str, usual: &str, form: Form) -> Option<String> {
        let mut out = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - BUTTON_W - 14.0).clamp(80.0, 340.0);
            out = self.text_field(ui, key, current, usual, width);
            let config = MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            let mut picker = std::mem::take(&mut self.materials);
            let (r, _) = MenuButton::from_button(egui::Button::new("▾").min_size(egui::vec2(BUTTON_W, 0.0))).config(config).ui(ui, |ui| {
                if picker.key != key {
                    picker =
                        Picker { key: key.to_string(), form: Some(if form == Form::Structural { Form::Plate } else { form }), search: String::new() };
                }
                // A scroll area of its own takes the search field's wish to be in view; left to the
                // panel's, that scrolled the panel, and the list with it, under the pointer.
                let shown = egui::ScrollArea::both().id_salt("triya_material_popup").show(ui, |ui| list(ui, &mut picker, current, usual));
                if let Some(m) = shown.inner {
                    if m != current {
                        out = Some(m);
                    }
                    picker = Picker::default();
                    ui.close();
                }
            });
            publish(&format!("material:list:{key}"), r.rect);
            self.materials = picker;
            r.on_hover_text("Common materials for plate, pipe, tube, forgings, bolts and more");
        });
        // (what was typed before the list opened gives way to what was picked)
        if out.is_some() {
            self.editing.remove(key);
        }
        out.map(|m| m.trim().to_string()).filter(|m| m != current)
    }
}

/// `global.materials` with `form` changed; `None` or an empty name leaves it to the plate.
fn with_form(doc: &VesselDoc, form: Form, name: &str) -> Option<Action> {
    let mut all = serde_json::to_value(&doc.global.materials).ok()?;
    let o = all.as_object_mut()?;
    if name.is_empty() {
        o.remove(form.code());
    } else {
        o.insert(form.code().into(), json!(name));
    }
    Some(edits::global_field("materials", all))
}

/// The ready set `name` as one change: its plate, and what it names beside it.
pub fn apply_set(name: &str) -> Option<Action> {
    let set = Library::get().sets.iter().find(|s| s.name == name)?;
    let forms: Map<String, Value> = set.forms.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    Some(Action {
        id: "vessel.set",
        params: json!({"patch": [
            {"op": "add", "path": "/global/default_material", "value": set.plate},
            {"op": "add", "path": "/global/materials", "value": forms},
        ]}),
    })
}

/// The set the vessel is on, if it is one.
fn current_set(doc: &VesselDoc) -> Option<&'static str> {
    let now = serde_json::to_value(&doc.global.materials).ok()?;
    let is = |s: &&triya_stdlib::material::MaterialSet| s.plate == doc.global.default_material && json!(s.forms) == now;
    Library::get().sets.iter().find(is).map(|s| s.name.as_str())
}

/// The vessel's materials: a ready set, the plate, and the other forms.
pub(super) fn vessel(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc) {
    let line = |ui: &mut egui::Ui, label: &str, tip: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
        ui.horizontal(|ui| {
            super::stack::row_label(ui, label).on_hover_text(tip);
            add(ui);
        });
    };
    line(ui, "Materials", "A ready set names the plate; pipe, flanges, fittings and bolts follow it", &mut |ui| {
        let now = current_set(doc);
        let r = egui::ComboBox::from_id_salt("triya_material_set")
            .selected_text(now.unwrap_or("Own choice"))
            .width((ui.available_width() - 14.0).clamp(80.0, 340.0))
            .height(360.0)
            .show_ui(ui, |ui| {
                for s in &Library::get().sets {
                    let r = ui.selectable_label(now == Some(s.name.as_str()), format!("{}  ·  {}", s.name, s.plate));
                    publish(&format!("material:set:{}", s.name), r.rect);
                    if r.clicked() {
                        p.queue(apply_set(&s.name));
                    }
                }
            });
        publish("material:sets", r.response.rect);
    });
    line(ui, "Plate", "Shells, heads, skirt, pads and every part with no material of its own", &mut |ui| {
        if let Some(m) = p.material_field(ui, "global/material", &doc.global.default_material, "", Form::Plate).filter(|m| !m.is_empty()) {
            p.queue(Some(edits::global_field("default_material", json!(m))));
        }
    });
    // An exchanger's tubes may have theirs from its tube data.
    let tubes = match triya_hx::model::HxSpec::of(doc) {
        Some(Ok((_, spec))) => Some(spec.tubes.material.clone()),
        _ => None,
    };
    let r = egui::CollapsingHeader::new("Pipe, flanges, bolts and other parts").id_salt("triya_vessel_materials").default_open(true).show_unindented(
        ui,
        |ui| {
            for (form, label, tip) in [
                (Form::Pipe, "Pipe", "Nozzle necks, pipe legs, internal pipes and coils"),
                (Form::Forging, "Flanges", "Flanges, blind covers, forged necks and couplings"),
                (Form::Fitting, "Elbows", "Elbows outside and inside the vessel"),
                (Form::Bolting, "Bolts", "Studs of every flanged joint"),
                (Form::Nut, "Nuts", "Nuts of every flanged joint"),
                (Form::Tube, "Tubes", "The exchanger's tubes and spacers"),
                (Form::Structural, "Supports", "Saddles, legs, brackets, clips, platforms and ladders"),
            ] {
                if form == Form::Tube && tubes.is_none() {
                    continue;
                }
                let own = tubes.clone().flatten().filter(|_| form == Form::Tube);
                let now = own.clone().or_else(|| doc.global.materials.get(form).clone()).unwrap_or_default();
                line(ui, label, tip, &mut |ui| {
                    if let Some(m) =
                        p.material_field(ui, &format!("global/materials/{}", form.code()), &now, &material::usual(&doc.global, form), form)
                    {
                        let hx = || Action { id: "hx.tube.set", params: json!({"material": if m.is_empty() { Value::Null } else { json!(m) }}) };
                        p.queue(if own.is_some() { Some(hx()) } else { with_form(doc, form, &m) });
                    }
                });
            }
        },
    );
    publish("material:others", r.header_response.rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_finds_names_however_they_are_typed() {
        let lib = Library::get();
        let hits = |s: &str| -> Vec<&str> {
            let of = |r: &'static triya_stdlib::material::MaterialRow| {
                r.names.iter().filter(move |n| found(s, &[n, &r.family, &r.note, form_name(r.form)])).map(String::as_str)
            };
            lib.rows.iter().flat_map(of).collect()
        };
        assert!(hits("516 70").contains(&"SA-516 Gr.70"));
        assert!(hits("sa516gr70").contains(&"SA-516 Gr.70"));
        assert!(hits("316l pipe").iter().all(|n| n.contains("316L")) && hits("316l pipe").contains(&"SA-312 TP316L"));
        assert!(hits("c-276").iter().any(|n| n.contains("N10276")));
        assert!(hits("bolts").contains(&"SA-193 Gr.B7"));
        assert!(hits("no such steel").is_empty());
    }

    #[test]
    fn a_ready_set_is_one_change_and_the_vessel_is_then_on_it() {
        for s in &Library::get().sets {
            let a = apply_set(&s.name).unwrap();
            let mut doc = triya_vessel::samples::sample("vessel-a").unwrap().unwrap();
            doc.global.default_material = a.params["patch"][0]["value"].as_str().unwrap().into();
            doc.global.materials = serde_json::from_value(a.params["patch"][1]["value"].clone()).unwrap();
            assert_eq!(current_set(&doc), Some(s.name.as_str()));
            assert!(doc.validate().is_ok());
        }
        assert!(apply_set("no such set").is_none());
    }
}
