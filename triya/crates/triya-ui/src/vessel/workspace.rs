// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The workspace frame (Plan-2 C.1): where the docks go around the 3D view, the toolbar over
//! it (templates, quick add, place tools, supports, units, regenerate status, x-ray, labels),
//! and the right dock's page tabs.
//!
//! ```text
//! ┌ ribbon (upstream) ───────────────────────────────────────────────────────────┐
//! │ tree        │ Templates · + Cylinder + Cone + 2:1 + F&D … │ Place: Nozzle … │
//! │ (left dock) │ mm|in · Auto · Regenerated 0.8 s ✓ · X-ray · Labels         │ view cube
//! │             │                 3D view (ghosts, handles, marks)      │ inspector │
//! │             │ elevation strip ……………………………………………… orientation wheel  │ (right)   │
//! └─────────────┴─────────────────────────────── nav bar (upstream) ───┴───────────┘
//! ```
//!
//! Every button publishes a named handle (`triya:…`) so a script can find it over the control
//! channel (`ui.at {handle}`), as the C.5 walkthrough does.

use egui::{Rect, RichText, pos2, vec2};
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use solidcraft_ui_egui::ui_kit::{Container, Surface};
use triya_vessel::model::{ElementKind, LengthUnit, Orientation};

use super::edits::{self, Action};
use super::{Focus, Page, VesselPanel, checks, gallery, keys, nozzle_picture, strip, tree, view3d, wheel};

const GAP: f32 = 8.0;
/// What upstream's view cube takes of the viewport's top right corner.
const VIEW_CUBE: f32 = 120.0;
/// The toolbar's area.
const TOOLBAR: &str = "triya_vessel_toolbar";

/// The ribbon card's height: upstream's `toolbar::ribbon_height` is crate-private, so this mirrors
/// it from the public constants (the icon-only group is 62 px).
fn ribbon_height(app: &SolveApp) -> f32 {
    use solidcraft_ui_egui::toolbar::{RIBBON_HEIGHT, TAB_ROW_HEIGHT};
    if app.preferences.ribbon_labels { RIBBON_HEIGHT } else { TAB_ROW_HEIGHT + 62.0 + 1.0 }
}

/// Where each part of the workspace goes this frame.
#[derive(Clone, Copy, Debug)]
pub struct Docks {
    pub tree: Option<Rect>,
    pub inspector: Option<Rect>,
    pub strip: Option<Rect>,
    /// The toolbar's top-left corner and the width it may take.
    pub toolbar: Rect,
    /// The part of the viewport left for the 3D view.
    pub view: Rect,
}

/// What upstream's own panels leave of the viewport: they float over it, as the docks do.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub viewport: Rect,
    /// The first free line below the ribbon card.
    pub top: f32,
    /// The last free line: above the History bar when it lies along the bottom.
    pub bottom: f32,
    /// How far the Browser reaches from the left: the tree covers all of it, never a part.
    pub browser: Option<f32>,
}

impl Room {
    fn of(app: &SolveApp, viewport: Rect, container: &Container) -> Room {
        use solidcraft_ui_egui::panel_runtime::egui_rect;
        // In the floating layout the ribbon card lies over the viewport's top; start below it.
        let top = if container.floating() { viewport.top() + 2.0 * container.gap() + ribbon_height(app) } else { viewport.top() + GAP };
        let mut room = Room { viewport, top, bottom: viewport.bottom() - GAP, browser: None };
        let Some(frame) = app.universal_panel_frame() else { return room };
        if container.floating() {
            // (The ribbon drops its labels by itself in a small window.)
            let free = egui_rect(frame.layout.capacity).top();
            if free > viewport.top() && free < viewport.center().y {
                room.top = free;
            }
        }
        for section in &frame.layout.sections {
            let rect = egui_rect(section.outer).intersect(viewport);
            if !rect.is_positive() {
                continue;
            }
            match section.instance.0.as_str() {
                "history" if rect.width() > rect.height() && rect.top() > viewport.center().y => room.bottom = room.bottom.min(rect.top() - GAP),
                "browser" if rect.center().x < viewport.center().x => room.browser = Some(rect.right()),
                _ => {}
            }
        }
        room
    }
}

impl Docks {
    /// The docks for the free `room` and the height the toolbar takes at its top.
    pub fn layout(room: Room, toolbar_h: f32, p: &VesselPanel) -> Docks {
        let Room { viewport: vp, top, bottom, browser } = room;
        let narrow = vp.width() < 1200.0;
        let (lw, rw) = if narrow { (230.0_f32, 320.0) } else { (280.0, 410.0) };
        let lw = lw.max(browser.map_or(0.0, |x| x - vp.left() - GAP).min(0.3 * vp.width()));
        let tree = (!p.hide_tree).then(|| Rect::from_min_max(pos2(vp.left() + GAP, top), pos2(vp.left() + GAP + lw, bottom)));
        // The inspector starts below upstream's view cube (top right of the viewport).
        let inspector = (!p.hide_inspector).then(|| Rect::from_min_max(pos2(vp.right() - GAP - rw, top + 112.0), pos2(vp.right() - GAP, bottom)));
        let left = tree.map_or(vp.left() + GAP, |r| r.right() + GAP);
        let right = inspector.map_or(vp.right() - VIEW_CUBE, |r| r.left() - GAP);
        // Above the History bar; without one, above upstream's navigation bar (bottom centre).
        let strip_h = if vp.height() < 760.0 { 160.0 } else { 196.0 };
        let strip_bottom = bottom.min(vp.bottom() - 58.0);
        let strip = (!p.hide_strip && right - left > 360.0)
            .then(|| Rect::from_min_max(pos2(left, (strip_bottom - strip_h).max(top + 200.0)), pos2(right, strip_bottom)));
        // As far as upstream's view cube: the inspector starts below it.
        let toolbar = Rect::from_min_max(pos2(left, top), pos2((vp.right() - VIEW_CUBE).max(left + 200.0), top + toolbar_h));
        let view = Rect::from_min_max(pos2(left, toolbar.bottom()), pos2(right.max(left + 1.0), strip.map_or(bottom, |s| s.top())));
        Docks { tree, inspector, strip, toolbar, view }
    }
}

/// A button that publishes its handle `triya:<name>` (for the control channel).
pub fn button(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, tip: &str, name: &str) -> bool {
    let r = ui.button(label).on_hover_text(tip);
    publish(name, r.rect);
    r.clicked()
}

/// A toggle button (selected look while `on`).
pub fn toggle(ui: &mut egui::Ui, on: bool, label: &str, tip: &str, name: &str) -> bool {
    let r = ui.selectable_label(on, label).on_hover_text(tip);
    publish(name, r.rect);
    r.clicked()
}

/// Publish a widget's handle (its centre) and rect under `triya:<name>`.
pub fn publish(name: &str, rect: Rect) {
    let key = format!("triya:{name}");
    solidcraft_ui_egui::scenario::publish_handle(&key, rect.center());
    solidcraft_ui_egui::scenario::publish_rect(&key, rect);
}

/// Draw one dock: a panel card at `rect`, its contents clipped to it.
fn dock(ctx: &egui::Context, container: &Container, id: &str, rect: Rect, add: impl FnOnce(&mut egui::Ui)) {
    let frame = container.frame(ctx, Tokens::get().panel, solidcraft_ui_egui::frame::Side::Left).inner_margin(egui::Margin::same(8));
    container.area(egui::Id::unique(id)).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
        frame.show(ui, |ui| {
            let inner = rect.size() - vec2(16.0, 16.0);
            ui.set_min_size(inner);
            ui.set_max_size(inner);
            add(ui);
        });
    });
    publish(&format!("dock:{id}"), rect);
}

/// Draw the workspace.
pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context) {
    let vp = app.viewport.rect.unwrap_or_else(|| ctx.content_rect());
    let container = Container::new(ctx, Surface::Panel);
    // As tall as it was last frame: its groups take a second and a third row where they must.
    let toolbar_h = ctx.memory(|m| m.area_rect(egui::Id::unique(TOOLBAR))).map_or(70.0, |r| r.height());
    let docks = Docks::layout(Room::of(app, vp, &container), toolbar_h, p);
    keys::handle(p, app, ctx);
    publish("view", docks.view);
    // For scripts: the solid has caught up with the model.
    if p.doc.is_some() && !p.regen.busy() && !p.regen.stale && p.queued.is_empty() {
        publish("idle", docks.toolbar);
    }
    // The inspector first: a click in the tree or the view that selects something else then
    // reaches the field being typed in (it gives up the keyboard and commits) before the
    // selection changes what the inspector shows.
    if let Some(r) = docks.inspector {
        dock(ctx, &container, "triya_inspector", r, |ui| {
            // (a nozzle's section picture stays in sight under its fields)
            let h = ui.available_height();
            let rows = h - nozzle_picture::room(p, ui, h);
            egui::ScrollArea::vertical()
                .id_salt("triya_inspector_scroll")
                .auto_shrink([false, false])
                .max_height(rows)
                .show(ui, |ui| p.contents(app, ui));
            nozzle_picture::show(p, ui, h);
        });
    }
    view3d::show(p, app, ctx, docks.view);
    toolbar(p, app, ctx, &container, docks.toolbar);
    if let Some(r) = docks.tree {
        dock(ctx, &container, "triya_tree", r, |ui| tree::show(p, app, ui));
    }
    if let Some(r) = docks.strip {
        dock(ctx, &container, "triya_strip", r, |ui| {
            ui.horizontal_top(|ui| {
                let height = r.height() - 16.0;
                let wheel_w = height.min(220.0);
                // The separator takes its own width and a gap on either side.
                let strip_w = (ui.available_width() - wheel_w - 6.0 - 2.0 * ui.spacing().item_spacing.x).max(120.0);
                // Each lays its contents out downwards, not along this row.
                let down = egui::Layout::top_down(egui::Align::Min);
                ui.allocate_ui_with_layout(vec2(strip_w, height), down, |ui| strip::show(p, app, ui));
                ui.separator();
                ui.allocate_ui_with_layout(vec2(wheel_w, height), down, |ui| wheel::show(p, app, ui));
            });
        });
    }
    view3d::end_drag(p, ctx);
    gallery::show(p, app, ctx);
    keys::show_map(p, app, ctx);
    checks::refresh(p, app);
}

/// The toolbar over the view: start, quick add, place, supports; then units and status.
fn toolbar(p: &mut VesselPanel, app: &mut SolveApp, ctx: &egui::Context, container: &Container, at: Rect) {
    let t = Tokens::get();
    let frame = container.frame(ctx, t.panel, solidcraft_ui_egui::frame::Side::Left).inner_margin(egui::Margin::symmetric(8, 4));
    container.area(egui::Id::unique(TOOLBAR)).fixed_pos(at.min).constrain(false).show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.set_max_width(at.width() - 16.0);
            // A button that no longer fits moves to the next row whole (never one letter a line).
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if button(ui, "Templates…", "Start a vessel from a template (replaces the current one)", "templates") {
                    p.gallery.open = true;
                    p.gallery.mode = super::gallery::Mode::Templates;
                }
                if button(ui, "Exchanger…", "Start a TEMA shell-and-tube exchanger from its designation (replaces the current vessel)", "exchanger")
                {
                    p.gallery.open = true;
                    p.gallery.mode = super::gallery::Mode::Exchanger;
                }
                if button(ui, "Samples…", "Open a finished sample vessel or exchanger (replaces the current one)", "samples") {
                    p.gallery.open = true;
                    p.gallery.mode = super::gallery::Mode::Samples;
                }
                let has = p.doc.is_some();
                whole(ui, "quick_add", |ui| {
                    ui.separator();
                    ui.label(RichText::new("Quick add").color(t.text_dim).size(11.0));
                    ui.add_enabled_ui(has, |ui| quick_add(p, app, ui));
                });
                whole(ui, "place", |ui| {
                    ui.separator();
                    ui.label(RichText::new("Place").color(t.text_dim).size(11.0));
                    ui.add_enabled_ui(has, |ui| place_buttons(p, ui));
                    ui.add_enabled_ui(has, |ui| supports_menu(p, ui));
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if p.place.is_some() {
                    view3d::place_options(p, app, ui);
                } else {
                    status(p, app, ui);
                }
            });
        });
    });
}

/// A run of toolbar items that moves to the next row whole when it does not fit in what is left
/// of this one (its width is remembered from the frame before), so a narrow window never stacks
/// the buttons of one group one under the other.
pub(super) fn whole(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::unique(("triya_toolbar_group", name));
    let need = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    // (`available_width` is the whole row's in a wrapping layout.)
    let left = ui.available_size_before_wrap().x;
    let row_start = left >= ui.max_rect().width() - 1.0;
    if need > left && !row_start {
        ui.end_row();
    }
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        add(ui);
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, r.response.rect.width()));
}

/// The element the quick-add buttons insert after: the selected one, but never past a closing
/// head at the top (a new course goes below it).
fn insert_after(p: &VesselPanel) -> Option<String> {
    let doc = p.doc.as_ref()?;
    let sel = p.selected_element.as_ref()?;
    let i = doc.elements.iter().position(|e| &e.id == sel)?;
    let last = i + 1 == doc.elements.len();
    let closes = matches!(doc.elements.get(i).map(|e| &e.kind), Some(ElementKind::Head { .. } | ElementKind::FlatCover { .. }));
    if last && closes && i > 0 { doc.elements.get(i - 1).map(|e| e.id.clone()) } else { Some(sel.clone()) }
}

/// The selected element, when it is a head.
fn selected_head(p: &VesselPanel) -> Option<String> {
    let doc = p.doc.as_ref()?;
    let id = p.selected_element.as_ref()?;
    matches!(doc.element(id)?.kind, ElementKind::Head { .. }).then(|| id.clone())
}

/// The quick-add action for `what` (`cylinder`, `cone`, `head:<preset>`, `flange_pair`, `skirt`).
pub fn quick_add_action(p: &VesselPanel, what: &str) -> Option<Action> {
    let doc = p.doc.as_ref()?;
    let after = insert_after(p);
    let with_after = |mut params: Value| {
        if let Some(a) = &after {
            params["after"] = json!(a);
        }
        params
    };
    match what {
        "cylinder" => Some(Action { id: "vessel.element.add", params: with_after(json!({"kind": "cylinder"})) }),
        "cone" => {
            // An expanding or reducing cone is one typed diameter away; start from the
            // command's default (half the diameter at its far end).
            Some(Action { id: "vessel.element.add", params: with_after(json!({"kind": "cone"})) })
        }
        "skirt" => {
            if doc.elements.iter().any(|e| matches!(e.kind, ElementKind::Skirt { .. })) {
                return None;
            }
            Some(Action { id: "vessel.element.add", params: json!({"kind": "skirt", "index": 0}) })
        }
        "flange_pair" => {
            let at = after.clone().or_else(|| doc.elements.last().map(|e| e.id.clone()))?;
            if solidcraft_engine::find_command("vessel.flange_pair.insert").is_some() {
                return Some(Action { id: "vessel.flange_pair.insert", params: json!({"after": at}) });
            }
            let i = doc.elements.iter().position(|e| e.id == at)?;
            let d = p.resolved().and_then(|r| r.station(&at)).map_or(1000.0, |s| s.diameter_mm);
            let nps = (d / 25.4).round();
            let standard = if nps >= 26.0 { "B16.47A" } else { "B16.5" };
            let t = doc.elements.get(i).map_or(10.0, |e| e.thickness_mm);
            let ids = free_ids(doc, 2);
            let ops: Vec<Value> = ids
                .iter()
                .enumerate()
                .map(|(k, id)| {
                    json!({"op": "add", "path": edits::pointer(&["elements", &(i + 1 + k).to_string()]), "value": {
                        "id": id, "kind": "body_flange", "thickness_mm": t,
                        "flange_ref": {"standard": standard, "nps_or_dn": edits::fmt_num(nps), "class": 150, "type": "wn"}
                    }})
                })
                .collect();
            Some(Action { id: "vessel.set", params: json!({"patch": ops}) })
        }
        h if h.starts_with("head:") => {
            let preset = h.trim_start_matches("head:");
            // A selected head changes its type; otherwise a head closes the open end.
            if let Some(id) = selected_head(p) {
                return edits::element_field(doc, &id, &["preset"], Some(json!(preset)));
            }
            Some(Action { id: "vessel.element.add", params: json!({"kind": "head", "element": {"kind": "head", "preset": preset}}) })
        }
        _ => None,
    }
}

/// `n` element ids not used yet (`E<k>`).
fn free_ids(doc: &triya_vessel::VesselDoc, n: usize) -> Vec<String> {
    let used = |id: &str| doc.element(id).is_some() || doc.attachments.iter().any(|a| a.id == id);
    (0..1000).map(|k| format!("E{k}")).filter(|id| !used(id)).take(n).collect()
}

fn quick_add(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let _ = app;
    let head = selected_head(p).is_some();
    let items: [(&str, &str, &str); 6] = [
        ("+ Cylinder", "cylinder", "A course after the selected element: its diameter, wall and material"),
        ("+ Cone", "cone", "A cone after the selected element; type its far-end diameter in the inspector"),
        (
            "+ 2:1 Head",
            "head:ellipsoidal_2_1",
            if head { "Make the selected head a 2:1 ellipsoidal head" } else { "A 2:1 head closing the open end" },
        ),
        ("+ F&D Head", "head:asme_fd", if head { "Make the selected head an F&D head" } else { "An F&D head closing the open end" }),
        ("+ Flange pair", "flange_pair", "A pair of body flanges after the selected element"),
        ("+ Skirt", "skirt", "A skirt under the bottom head"),
    ];
    for (label, what, tip) in items {
        if button(ui, label, tip, &format!("quick:{what}")) {
            match quick_add_action(p, what) {
                Some(a) => p.queue(Some(a)),
                None => p.error = Some(format!("{} can't be added here", label.trim_start_matches("+ "))),
            }
        }
    }
}

/// The place tools: a kind of attachment dropped where the vessel is clicked.
pub const PLACE_KINDS: [(&str, &str, &str); 5] = [
    ("Nozzle", "nozzle", "Click the shell or a head to drop a nozzle (the size below)"),
    ("Manway", "manway", "Click the shell or a head to drop a 20 in manway with a davit"),
    ("Saddle", "saddle", "Click a horizontal vessel's shell to drop a saddle"),
    ("Lug", "lifting_lug", "Click the shell to drop a lifting lug"),
    ("Clip", "clip", "Click the shell to drop a clip"),
];

fn place_buttons(p: &mut VesselPanel, ui: &mut egui::Ui) {
    for (label, kind, tip) in PLACE_KINDS {
        let on = p.place.as_ref().is_some_and(|t| t.kind == kind);
        if toggle(ui, on, label, tip, &format!("place:{kind}")) {
            p.place = if on { None } else { Some(view3d::PlaceTool::new(kind)) };
        }
    }
}

fn supports_menu(p: &mut VesselPanel, ui: &mut egui::Ui) {
    let r = ui.menu_button("Supports ▾", |ui| {
        let horizontal = p.doc.as_ref().is_some_and(|d| d.global.orientation == Orientation::Horizontal);
        let skirt = p.doc.as_ref().is_some_and(|d| d.elements.iter().any(|e| matches!(e.kind, ElementKind::Skirt { .. })));
        let items: [(&str, &str, bool); 4] = [
            ("Saddles (pair)", "saddle", horizontal),
            ("Anchor chairs ×8", "anchor_chair", skirt),
            ("Legs ×4", "leg", !horizontal),
            ("Brackets ×4", "bracket", !horizontal),
        ];
        for (label, kind, fits) in items {
            let r = ui.add_enabled(fits, egui::Button::new(label));
            publish(&format!("support:{kind}"), r.rect);
            if r.clicked() {
                p.queue(Some(Action { id: "vessel.support.add", params: json!({"kind": kind}) }));
                ui.close();
            }
        }
    });
    publish("supports", r.response.rect);
}

/// Units, regenerate status and the view switches.
fn status(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    if p.json_refused {
        ui.label(RichText::new("A plain .json save can't hold the vessel's file.").color(t.warning));
        if button(ui, "Keep the vessel in metadata", "vessel.storage {to: metadata}: then save as .json again (or save as .sc)", "keep_in_metadata") {
            p.keep_in_metadata(app);
        }
        if ui.small_button("✕").clicked() {
            p.json_refused = false;
        }
        ui.separator();
    }
    if let Some(doc) = p.doc.clone() {
        let unit = doc.units.display;
        for (u, label) in [(LengthUnit::Mm, "mm"), (LengthUnit::Inch, "in")] {
            if toggle(ui, unit == u, label, "Show lengths in this unit (the model stays in mm)", &format!("units:{label}")) && unit != u {
                p.queue(Some(Action { id: "vessel.set", params: json!({"patch": [{"op": "add", "path": "/units", "value": {"display": u}}]}) }));
            }
        }
        ui.separator();
        let mut auto = !p.no_auto_regen;
        let r = ui.checkbox(&mut auto, "Auto").on_hover_text("Regenerate the solid by itself after each change (incremental, off the window thread)");
        publish("auto_regen", r.rect);
        p.no_auto_regen = !auto;
        if p.regen.busy() {
            p.regen.show(ui);
        } else if p.regen.stale {
            ui.label(RichText::new("Changed").color(t.warning));
        } else if p.regen.failed {
            ui.label(RichText::new("Not regenerated").color(t.error)).on_hover_text(p.error.clone().unwrap_or_default());
        } else if p.regen.last_s > 0.0 {
            ui.label(RichText::new(format!("Regenerated {:.1} s ✓", p.regen.last_s)).color(t.text_dim));
        }
        if button(ui, "Regenerate", "vessel.regenerate now (R; Shift+R rebuilds every part)", "regenerate") {
            let full = ui.input(|i| i.modifiers.shift);
            p.regenerate(app, full);
        }
        let mut join = p.join_nozzles.unwrap_or(true);
        if ui.checkbox(&mut join, "Join nozzles").on_hover_text("Join each nozzle into its shell; off: separate bodies, a quicker look").changed() {
            p.join_nozzles = Some(join);
            p.regen.model_changed(app);
        }
        ui.separator();
    }
    let xray = view3d::xray_on(p);
    if toggle(ui, xray, "X-ray", "See through the shell: hidden edges drawn (X)", "xray") {
        view3d::toggle_xray(p, app);
    }
    if toggle(ui, !p.no_labels, "Marks", "Mark labels on the 3D view (M)", "labels") {
        p.no_labels = !p.no_labels;
    }
    if let Some(on) = p.doc.as_ref().map(|d| d.global.show_welds)
        && toggle(ui, on, "Welds", "Weld beads at the nozzle and shell joints: display only, not weld sizes, not in weights, BOM or STEP", "welds")
    {
        p.queue(Some(edits::show_welds(!on)));
    }
    if toggle(ui, p.show_keys, "Keys", "The keyboard map (?)", "keys") {
        p.show_keys = !p.show_keys;
    }
    if p.doc.is_some() {
        let r = ui.menu_button("Export ▾", |ui| {
            let items: [(&str, &str); 7] = [
                ("BOM (CSV)…", "bom"),
                ("Material take-off (Excel)…", "mto_xlsx"),
                ("Material take-off (CSV)…", "mto_csv"),
                ("Datasheet (CSV)…", "ds_csv"),
                ("Datasheet (Excel)…", "ds_xlsx"),
                ("STEP per component…", "step"),
                ("Import datasheet…", "ds_import"),
            ];
            for (label, what) in items {
                let r = ui.button(label);
                publish(&format!("export:{what}"), r.rect);
                if r.clicked() {
                    match what {
                        "bom" => p.export_bom(app),
                        "mto_xlsx" => p.export_mto(app, "xlsx"),
                        "mto_csv" => p.export_mto(app, "csv"),
                        "ds_csv" => p.export_datasheet(app, "csv"),
                        "ds_xlsx" => p.export_datasheet(app, "xlsx"),
                        "step" => p.export_step(app),
                        _ => p.import_datasheet(app),
                    }
                    ui.close();
                }
            }
        });
        publish("export_bom", r.response.rect);
    }
    if p.doc.is_none() {
        ui.label(RichText::new("No vessel yet: Templates… starts one, Samples… opens a finished one.").color(t.text_dim));
    }
}

/// The right dock's page tabs.
pub fn page_tabs(p: &mut VesselPanel, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let title = match (p.focus, &p.selected_element, &p.selected_attachment) {
            (Focus::Attachment, _, Some(a)) => {
                let mark = p.doc.as_ref().and_then(|d| d.attachments.iter().find(|x| &x.id == a)).and_then(|x| x.mark.clone());
                mark.unwrap_or_else(|| a.clone())
            }
            (Focus::Element, Some(e), _) => e.clone(),
            _ => p.doc.as_ref().map_or("Vessel", super::tree::design_kind).into(),
        };
        let n = p.checks.count();
        let checks = if n > 0 { format!("Checks ({n})") } else { "Checks".into() };
        let tabs: [(Page, String, &str); 5] = [
            (Page::Inspector, title, "inspector"),
            (Page::Checks, checks, "checks"),
            (Page::Schedule, "Schedule".into(), "schedule"),
            (Page::Drawing, "Drawing".into(), "drawing"),
            (Page::Json, "JSON".into(), "json"),
        ];
        // An exchanger's tubesheet editor (Plan-2 E2.3) joins after the schedule.
        let bundle = p.doc.as_ref().is_some_and(crate::bundle::has_exchanger);
        for (page, label, name) in tabs {
            if toggle(ui, p.page == page, &label, "", &format!("page:{name}")) {
                p.page = page;
            }
            if bundle && page == Page::Schedule && toggle(ui, p.page == Page::Bundle, "Bundle", "", "page:bundle") {
                p.page = Page::Bundle;
            }
        }
        let more = matches!(p.page, Page::Stack | Page::Attachments | Page::Plan | Page::Weights);
        let r = ui.menu_button(if more { "Tables ▾ •" } else { "Tables ▾" }, |ui| {
            for (page, label, name) in [
                (Page::Stack, "Elements table", "stack"),
                (Page::Attachments, "Attachments table", "attachments"),
                (Page::Plan, "Orientation (large)", "plan"),
                (Page::Weights, "Weights and CoG", "weights"),
            ] {
                let r = ui.selectable_label(p.page == page, label);
                publish(&format!("tables:{name}"), r.rect);
                if r.clicked() {
                    p.page = page;
                    ui.close();
                }
            }
        });
        publish("tables", r.response.rect);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docks_leave_the_view_in_the_middle() {
        let p = VesselPanel::default();
        let vp = Rect::from_min_size(pos2(0.0, 160.0), vec2(1600.0, 790.0));
        let room = Room { viewport: vp, top: 168.0, bottom: 900.0, browser: Some(270.0) };
        let d = Docks::layout(room, 70.0, &p);
        let (tree, insp, strip) = (d.tree.unwrap(), d.inspector.unwrap(), d.strip.unwrap());
        assert!(tree.right() < strip.left() && strip.right() < insp.left(), "{tree:?} {strip:?} {insp:?}");
        assert!(d.view.width() > 700.0 && d.view.height() > 300.0, "{:?}", d.view);
        assert!(strip.bottom() < vp.bottom() - 40.0, "clear of the navigation bar");
        assert!([tree, insp, strip].iter().all(|r| r.bottom() <= 900.0), "above the History bar");
        // A small window: the tree still covers the Browser behind it.
        let small = Room { viewport: Rect::from_min_size(pos2(0.0, 34.0), vec2(1100.0, 560.0)), top: 141.0, bottom: 526.0, browser: Some(257.0) };
        assert!(Docks::layout(small, 70.0, &p).tree.unwrap().right() >= 257.0);
        let p = VesselPanel { hide_tree: true, hide_inspector: true, hide_strip: true, ..VesselPanel::default() };
        let d = Docks::layout(room, 70.0, &p);
        assert!(d.tree.is_none() && d.inspector.is_none() && d.strip.is_none());
    }
}
