// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The workspace's keys (Plan-2 C.4) and the keyboard map (`?`). They act only while the
//! `VESSEL` tab is active, no text field has the keyboard, and the key is not bound to an
//! upstream command in the person's keyboard profile (upstream runs its shortcuts first, so a key
//! it owns keeps meaning what it means everywhere else; the map shows such keys as taken).

use egui::{Key, Modifiers, RichText};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;

use super::edits::Action;
use super::units::snap_to;
use super::{VesselPanel, view3d};

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    PlaceNozzle,
    PlaceManway,
    Regenerate,
    RegenerateAll,
    Xray,
    Marks,
    Map,
    Templates,
    TurnLeft,
    TurnRight,
    Up,
    Down,
    FoldTree,
    FoldInspector,
    FoldStrip,
}

/// One binding.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub key: Key,
    pub mods: Modifiers,
    /// As the map shows it.
    pub keys: &'static str,
    pub what: &'static str,
    pub does: Does,
}

const fn b(key: Key, mods: Modifiers, keys: &'static str, what: &'static str, does: Does) -> Binding {
    Binding { key, mods, keys, what, does }
}

/// Every key of the workspace (Esc is handled before these: it ends the place tool or a drag).
pub const BINDINGS: [Binding; 15] = [
    b(Key::N, Modifiers::NONE, "N", "Place a nozzle (click the shell or a head)", Does::PlaceNozzle),
    b(Key::N, Modifiers::SHIFT, "Shift+N", "Place a manway", Does::PlaceManway),
    b(Key::OpenBracket, Modifiers::NONE, "[", "Turn the selected attachment back 5° (Shift: 22.5°)", Does::TurnLeft),
    b(Key::CloseBracket, Modifiers::NONE, "]", "Turn the selected attachment on 5° (Shift: 22.5°)", Does::TurnRight),
    b(Key::PageUp, Modifiers::NONE, "Page Up", "Move the selected attachment 10 mm along the axis (Shift: 50 mm)", Does::Up),
    b(Key::PageDown, Modifiers::NONE, "Page Down", "Move it back 10 mm (Shift: 50 mm)", Does::Down),
    b(Key::R, Modifiers::ALT, "Alt+R", "Regenerate the solid now", Does::Regenerate),
    b(Key::R, Modifiers::ALT.plus(Modifiers::SHIFT), "Alt+Shift+R", "Regenerate every part", Does::RegenerateAll),
    b(Key::X, Modifiers::ALT, "Alt+X", "X-ray: see through the shell", Does::Xray),
    b(Key::M, Modifiers::ALT, "Alt+M", "Mark labels on the 3D view", Does::Marks),
    b(Key::T, Modifiers::ALT, "Alt+T", "Templates…", Does::Templates),
    b(Key::Num1, Modifiers::ALT, "Alt+1", "Fold the component tree", Does::FoldTree),
    b(Key::Num2, Modifiers::ALT, "Alt+2", "Fold the inspector", Does::FoldInspector),
    b(Key::Num3, Modifiers::ALT, "Alt+3", "Fold the elevation strip", Does::FoldStrip),
    b(Key::Questionmark, Modifiers::NONE, "?", "This map", Does::Map),
];

/// Whether `b` is held exactly (Shift is ignored for `?`, which needs it on most layouts).
fn exact(b: &Binding, m: Modifiers) -> bool {
    if b.key == Key::Questionmark {
        return !m.ctrl && !m.command && !m.alt;
    }
    m.matches_exact(b.mods)
}

/// The upstream commands bound to `b` in the person's profile (it then does not act here).
pub fn taken(app: &SolveApp, b: &Binding) -> Vec<&'static str> {
    let name = solidcraft_ui_egui::keymap::key_name(b.key, b.mods);
    solidcraft_ui_egui::keymap::commands_for(app, &name)
}

/// The bindings pressed this frame.
fn pressed(ctx: &egui::Context) -> Vec<Binding> {
    ctx.input(|i| {
        let mut out = Vec::new();
        for e in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } = e
                && let Some(b) = BINDINGS.iter().find(|b| b.key == *key && exact(b, *modifiers))
            {
                out.push(*b);
            }
        }
        out
    })
}

/// The command `does` runs on the selection, if it is a nudge.
pub fn nudge(p: &VesselPanel, does: Does, coarse: bool) -> Option<Action> {
    let doc = p.doc.as_ref()?;
    let id = p.selected_attachment.as_ref()?;
    let a = doc.attachments.iter().find(|a| &a.id == id)?;
    let r = p.resolved()?;
    let deg = if coarse { 22.5 } else { 5.0 };
    let mm = p.units.snap_mm(coarse);
    let (what, to) = match does {
        Does::TurnLeft => ("angle_deg", snap_to(a.angle_deg - deg, deg).rem_euclid(360.0)),
        Does::TurnRight => ("angle_deg", snap_to(a.angle_deg + deg, deg).rem_euclid(360.0)),
        Does::Up => ("axial_mm", view3d::elevation(r, a) + mm),
        Does::Down => ("axial_mm", view3d::elevation(r, a) - mm),
        _ => return None,
    };
    Some(Action { id: "vessel.move", params: serde_json::json!({"ids": id, "to": {what: (to * 1000.0).round() / 1000.0}}) })
}

pub fn handle(p: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if p.drag.take().is_none() && p.place.take().is_none() {
            p.show_keys = false;
        }
        return;
    }
    let coarse = ctx.input(|i| i.modifiers.shift);
    for b in pressed(ctx) {
        if !taken(app, &b).is_empty() {
            continue;
        }
        match b.does {
            Does::PlaceNozzle | Does::PlaceManway if p.doc.is_some() => {
                let kind = if b.does == Does::PlaceNozzle { "nozzle" } else { "manway" };
                p.place = match &p.place {
                    Some(t) if t.kind == kind => None,
                    _ => Some(view3d::PlaceTool::new(kind)),
                };
            }
            Does::Regenerate | Does::RegenerateAll if p.doc.is_some() => p.regenerate(app, b.does == Does::RegenerateAll),
            Does::Xray => view3d::toggle_xray(p, app),
            Does::Marks => p.no_labels = !p.no_labels,
            Does::Map => p.show_keys = !p.show_keys,
            Does::Templates => {
                p.gallery.open = true;
                p.gallery.mode = super::gallery::Mode::Templates;
            }
            Does::FoldTree => p.hide_tree = !p.hide_tree,
            Does::FoldInspector => p.hide_inspector = !p.hide_inspector,
            Does::FoldStrip => p.hide_strip = !p.hide_strip,
            Does::TurnLeft | Does::TurnRight | Does::Up | Does::Down => {
                let a = nudge(p, b.does, coarse);
                p.queue(a);
            }
            _ => {}
        }
    }
}

/// The keyboard map window.
pub fn show_map(p: &mut VesselPanel, app: &SolveApp, ctx: &egui::Context) {
    if !p.show_keys {
        return;
    }
    let t = Tokens::get();
    let closed = solidcraft_ui_egui::ui_kit::Window::new(egui::Id::unique("triya_keys"), "keyboard", "Vessel workspace keys").show_body(ctx, |ui| {
        egui::Grid::new("triya_keys_grid").num_columns(2).spacing(egui::vec2(14.0, 4.0)).show(ui, |ui| {
            ui.label(RichText::new("Esc").strong());
            ui.label("End the place tool or a drag");
            ui.end_row();
            ui.label(RichText::new("Delete").strong());
            ui.label("Delete the selected element or attachment");
            ui.end_row();
            for b in &BINDINGS {
                let taken = taken(app, b);
                ui.label(RichText::new(b.keys).strong());
                if taken.is_empty() {
                    ui.label(b.what);
                } else {
                    ui.label(RichText::new(format!("{} (taken by {} in your keyboard profile)", b.what, taken.join(", "))).color(t.text_dim));
                }
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new("Mouse: drag a seam or nozzle on the elevation strip, a marker on the wheel, a handle on the 3D view. Ctrl while dragging copies; Shift snaps coarser.")
                .color(t.text_dim)
                .size(11.0),
        );
    });
    if closed {
        p.show_keys = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_are_unique() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in &BINDINGS[i + 1..] {
                assert!(!(a.key == b.key && a.mods == b.mods), "{} twice", a.keys);
            }
        }
        assert!(exact(&BINDINGS[0], Modifiers::NONE) && !exact(&BINDINGS[0], Modifiers::SHIFT));
        let q = BINDINGS.iter().find(|b| b.does == Does::Map).unwrap();
        assert!(exact(q, Modifiers::SHIFT), "? needs Shift on most layouts");
    }
}
