// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The Vessel workspace (Plan-2 phase C): what the Triya app shells draw over SolveApp's
//! viewport while the `VESSEL` tab is active. A native upstream workspace would need a new
//! `ViewKind` (a format change) or about 20 seam lines (Plan-2 A.8, decision T5), so the
//! workspace is a set of docked panels around the 3D view:
//!
//! - a toolbar over the view: templates, quick add, place tools, supports, units, regenerate
//!   status, x-ray and labels ([`workspace`]);
//! - the component tree on the left ([`tree`]);
//! - the inspector on the right, with the live checks, the nozzle schedule, the drawing and the
//!   JSON as further pages ([`inspector`], [`checks`], [`schedule`], [`drawing`]);
//! - the elevation strip and the orientation wheel along the bottom ([`strip`], [`wheel`]);
//! - ghosts, handles and mark labels drawn on the 3D view ([`view3d`]).
//!
//! It reads the vessel document from the design and acts only through `app.run("vessel.*", …)`
//! ([`edits::Action`]); every change to the document is a `vessel.*` command, the same JSON a
//! script or MCP client sends. The strip, the wheel and the 3D ghosts are analytic and update
//! at once; the solid follows by an incremental `vessel.regenerate` off the window thread
//! ([`regen`]).

mod attach;
pub mod checks;
pub mod drawing;
pub mod edits;
pub mod gallery;
pub mod inspector;
pub mod keys;
mod labels;
pub mod link;
mod materials;
mod nozzle_panel;
pub mod nozzle_parts;
pub mod nozzle_picture;
pub mod nozzle_shapes;
pub mod plan;
pub mod regen;
pub mod schedule;
mod stack;
pub mod strip;
pub mod tree;
pub mod units;
pub mod view3d;
pub mod wait;
pub mod weights;
pub mod wheel;
pub mod workspace;

pub use attach::owner_of;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use egui::RichText;
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::eval::Resolved;
use triya_vessel::model::VesselDoc;

use edits::Action;
use units::Units;

/// The right-hand dock's pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    /// The selected vessel, element or attachment.
    #[default]
    Inspector,
    /// Live geometry checks (`vessel.check`).
    Checks,
    /// The nozzle schedule grid, with paste from a spreadsheet.
    Schedule,
    /// The elements as one table (the Phase 5 stack editor).
    Stack,
    /// The attachments as one table (the Phase 5 attachment page).
    Attachments,
    /// The orientation widget at full size.
    Plan,
    /// An exchanger's tube bundle: the tubesheet editor (Plan-2 E2.3).
    Bundle,
    /// Weights and centres of gravity, case by case (Plan-2 G.1).
    Weights,
    Drawing,
    Json,
}

/// What the inspector shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// The vessel's own settings.
    #[default]
    Vessel,
    /// `selected_element`.
    Element,
    /// `selected_attachment`.
    Attachment,
}

type SavePick = Pin<Box<dyn Future<Output = Option<String>>>>;

/// The Vessel workspace's own state (the type keeps its Phase 5 name: the shells hold one).
pub struct VesselPanel {
    pub page: Page,
    pub focus: Focus,
    /// The document and its stations as of `synced_revision`.
    doc: Option<VesselDoc>,
    resolved: Option<Result<Resolved, String>>,
    synced_revision: Option<u64>,
    /// The element selected (also the host the next attachment goes on).
    pub selected_element: Option<String>,
    /// The attachment selected.
    pub selected_attachment: Option<String>,
    /// The body the 3D selection named last frame (the workspace follows changes).
    last_selection: Option<String>,
    /// Don't follow the 3D selection / don't snap angles (both on by default).
    pub no_follow: bool,
    pub no_snap: bool,
    /// NPS sizes and their schedules, from the pipe tables.
    pipe_sizes: Vec<(String, Vec<String>)>,
    /// Text being typed into a field, by field key (committed on Enter or when focus leaves).
    editing: HashMap<String, String>,
    /// The field that has the keyboard: its typing survives a reload (a regeneration that
    /// finishes while someone types must not wipe what they typed).
    typing: Option<String>,
    /// The open list of a material field.
    materials: materials::Picker,
    /// The JSON page's text.
    text: String,
    error: Option<String>,
    note: Option<String>,
    pub regen: regen::Regen,
    /// Regenerate joins nozzles into their hosts (`join_nozzles`); unset: yes.
    pub join_nozzles: Option<bool>,
    /// Regenerate by itself after each change (on by default).
    pub no_auto_regen: bool,
    /// A file dialog in flight: the command to run, its other parameters, and the parameter the
    /// picked path goes in (`path`, or `dir` for a folder).
    save_pick: Option<(SavePick, &'static str, Value, &'static str)>,
    /// Work about to hold the window, while its card is put on the screen ([`wait`]).
    pub waiting: Option<wait::Wait>,
    /// The Weights page's last `vessel.weights` (Plan-2 G.1), until the model changes.
    pub weights: Option<(u64, Value)>,
    /// The Drawing page.
    pub drawing: drawing::DrawingPage,
    /// The Bundle page (exchangers only).
    pub bundle: crate::bundle::BundleEditor,
    /// The Bundle page asked for a regeneration once its commands have run.
    regen_after_flush: bool,
    /// Commands queued by the widgets this frame, run after drawing.
    queued: Vec<Action>,
    show_about: bool,
    /// Lengths are shown in the vessel's display unit.
    pub units: Units,
    /// The place tool, while it runs.
    pub place: Option<view3d::PlaceTool>,
    /// The size the place tool gives new nozzles.
    pub place_nps: String,
    pub place_class: u32,
    /// What the place tool sets: one of [`view3d::PLACE_TYPES`].
    pub place_type: &'static str,
    /// The class of the couplings and the weight of the weldolets it sets.
    pub place_coupling: u32,
    pub place_weight: &'static str,
    /// The place tool gives nozzles a reinforcing pad.
    pub place_pad: bool,
    /// The place tool sets nozzles on heads and cones square to the surface.
    pub place_normal: bool,
    /// A drag in progress on the strip, the wheel or a 3D handle (its preview value).
    pub drag: Option<view3d::Drag>,
    /// The view's visual style before x-ray turned it to hidden edges.
    xray_from: Option<u8>,
    /// Mark labels on the 3D view (on by default).
    pub no_labels: bool,
    /// The docks a person folded away.
    pub hide_tree: bool,
    pub hide_inspector: bool,
    pub hide_strip: bool,
    /// The nozzle's section picture is open, in a short and in a tall inspector (unset: in a tall
    /// one), and the
    /// cut picked for a nozzle in place of the one it starts with.
    pub section_open: [Option<bool>; 2],
    pub section_cut: Option<(String, triya_vessel::section::Cut)>,
    pub gallery: gallery::Gallery,
    /// Where [`VesselPanel::open_gallery`] came from (the ribbon tab, and whether the Start page
    /// was showing): closing the gallery without starting anything goes back there.
    gallery_from: Option<(String, bool)>,
    pub schedule: schedule::Schedule,
    pub checks: checks::Checks,
    pub show_keys: bool,
    /// The storage migration note was shown once.
    migration_noted: bool,
    /// The `VESSEL` tab was active last frame.
    was_active: bool,
    /// The standards tables (shipped and private) as of the last sync.
    pub tables: Option<std::rc::Rc<triya_stdlib::TableSet>>,
    /// The design has a private flange table (searched first).
    pub private_flanges: bool,
    /// The preset row each support or detail takes, by attachment id.
    pub applied: HashMap<String, inspector::Source>,
    /// Where the vessel is stored: (`plugin_data` | `metadata`, a beta layout, upgraded from).
    pub storage: Option<(String, bool, Option<&'static str>)>,
    /// A plain `.json` save was refused for the vessel's plugin file (the workspace offers to
    /// keep the vessel in metadata instead).
    pub json_refused: bool,
    /// A new vessel was started: frame it once its solid is there.
    fit_pending: bool,
    /// Opened by a link ([`link::SampleLink`]): its first solid is not a change to save.
    only_looked_at: bool,
    /// The vessel's overall length and diameter when the view last framed it.
    framed: Option<(f64, f64)>,
    /// Frames left in which the view is brought to frame the vessel ([`view3d::FRAMING`]).
    framing: u8,
    /// The design revision last seen: a message about another one is out of date.
    seen_revision: u64,
    /// Delete was pressed on the selected part ([`Self::raw_input_hook`]).
    delete_asked: bool,
}

impl Default for VesselPanel {
    fn default() -> Self {
        VesselPanel {
            page: Page::default(),
            focus: Focus::default(),
            doc: None,
            resolved: None,
            synced_revision: None,
            selected_element: None,
            selected_attachment: None,
            last_selection: None,
            no_follow: false,
            no_snap: false,
            pipe_sizes: Vec::new(),
            editing: HashMap::new(),
            typing: None,
            materials: materials::Picker::default(),
            text: String::new(),
            error: None,
            note: None,
            regen: regen::Regen::default(),
            join_nozzles: None,
            no_auto_regen: false,
            save_pick: None,
            waiting: None,
            weights: None,
            drawing: drawing::DrawingPage::default(),
            bundle: crate::bundle::BundleEditor::default(),
            regen_after_flush: false,
            queued: Vec::new(),
            show_about: false,
            units: Units::default(),
            place: None,
            place_nps: "6".into(),
            place_class: 150,
            place_type: "wn",
            place_coupling: 3000,
            place_weight: "STD",
            place_pad: false,
            place_normal: false,
            drag: None,
            xray_from: None,
            no_labels: false,
            hide_tree: false,
            hide_inspector: false,
            hide_strip: false,
            section_open: [None; 2],
            section_cut: None,
            gallery: gallery::Gallery::default(),
            gallery_from: None,
            schedule: schedule::Schedule::default(),
            checks: checks::Checks::default(),
            show_keys: false,
            migration_noted: false,
            was_active: false,
            tables: None,
            private_flanges: false,
            applied: HashMap::new(),
            storage: None,
            json_refused: false,
            fit_pending: false,
            only_looked_at: false,
            framed: None,
            framing: 0,
            seen_revision: 0,
            delete_asked: false,
        }
    }
}

impl VesselPanel {
    /// The vessel document the design holds now, if any.
    pub fn doc(&self) -> Option<&VesselDoc> {
        self.doc.as_ref()
    }

    /// The last error a command or a field gave, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Re-read the design's vessel when the design changed under the workspace.
    pub fn sync(&mut self, app: &SolveApp) {
        if self.synced_revision == Some(app.session.revision) {
            return;
        }
        self.synced_revision = Some(app.session.revision);
        self.regen.design_changed(app);
        if self.seen_revision != app.session.revision {
            // The design moved on (an undo, another command): what was refused before is history.
            self.seen_revision = app.session.revision;
            self.error = None;
            self.regen.failed = false;
        }
        let has = app.session.doc.metadata.get(triya_vessel::commands::METADATA_KEY).is_some();
        let loaded = if has { triya_vessel::storage::load(&app.session).ok() } else { None };
        self.storage = loaded.as_ref().map(|l| (l.store.name().to_string(), l.legacy, l.migrated_from));
        if !self.migration_noted
            && let Some(from) = loaded.as_ref().and_then(|l| l.migrated_from)
        {
            self.migration_noted = true;
            self.note = Some(format!("This vessel was made as {from}; it is read as model 1.0 and saved that way from the next change."));
        }
        self.doc = loaded.map(|l| l.doc);
        let private = triya_vessel::presets::private_support_tables(&app.session);
        self.private_flanges = app.session.doc.metadata.get(triya_vessel::presets::TABLES_KEY).and_then(|v| v.get("flanges")).is_some();
        self.tables = triya_vessel::presets::tables(&app.session).ok().map(std::rc::Rc::new);
        self.applied = match (&self.doc, &self.tables) {
            (Some(d), Some(t)) => inspector::applied(d, t, private),
            _ => HashMap::new(),
        };
        self.resolved = self.doc.as_ref().map(|d| triya_vessel::eval::resolve(d).map_err(|e| e.to_string()));
        self.units = Units(self.doc.as_ref().map(|d| d.units.display).unwrap_or_default());
        self.text = match &self.doc {
            Some(d) => d.to_value().ok().and_then(|v| serde_json::to_string_pretty(&v).ok()).unwrap_or_default(),
            None => "(no vessel: Templates or New Vessel start one)".into(),
        };
        if let (Some(d), Some(sel)) = (&self.doc, &self.selected_element)
            && d.element(sel).is_none()
        {
            self.selected_element = None;
        }
        if let (Some(d), Some(sel)) = (&self.doc, &self.selected_attachment)
            && !d.attachments.iter().any(|a| &a.id == sel)
        {
            self.selected_attachment = None;
        }
        self.focus = match self.focus {
            Focus::Attachment if self.selected_attachment.is_none() => {
                if self.selected_element.is_some() {
                    Focus::Element
                } else {
                    Focus::Vessel
                }
            }
            Focus::Element if self.selected_element.is_none() => Focus::Vessel,
            f => f,
        };
        if self.doc.is_none() {
            self.place = None;
        }
        self.checks.stale = true;
        let typing = self.typing.clone();
        self.editing.retain(|k, _| typing.as_deref() == Some(k.as_str()));
    }

    /// The stations, when the document resolves.
    pub fn resolved(&self) -> Option<&Resolved> {
        self.resolved.as_ref().and_then(|r| r.as_ref().ok())
    }

    /// Select an element: the inspector shows it and the next attachment goes on it.
    pub fn select_element(&mut self, id: &str) {
        self.selected_element = Some(id.to_string());
        self.selected_attachment = None;
        self.focus = Focus::Element;
        if self.page != Page::Inspector && !matches!(self.page, Page::Checks | Page::Schedule) {
            self.page = Page::Inspector;
        }
    }

    /// Select an attachment (and its host).
    pub fn select_attachment(&mut self, id: &str) {
        let host = self.doc.as_ref().and_then(|d| d.attachments.iter().find(|a| a.id == id)).map(|a| a.host.clone());
        self.selected_attachment = Some(id.to_string());
        if host.is_some() {
            self.selected_element = host;
        }
        self.focus = Focus::Attachment;
        if self.page != Page::Inspector && !matches!(self.page, Page::Checks | Page::Schedule) {
            self.page = Page::Inspector;
        }
    }

    /// Select the vessel itself.
    pub fn select_vessel(&mut self) {
        self.selected_attachment = None;
        self.selected_element = None;
        self.focus = Focus::Vessel;
    }

    /// Queue a command for the end of this frame.
    pub fn queue(&mut self, a: Option<Action>) {
        if let Some(a) = a {
            self.queued.push(a);
        }
    }

    /// Run one command now and read the design back on the next frame.
    pub fn run(&mut self, app: &mut SolveApp, a: Action) -> Option<Value> {
        // (A regeneration under way was given the vessel as it was before: one is owed.)
        let changes = edits::changes_model(a.id) && (self.regen.busy() || !edits::display_only(&a));
        let r = app.run(a.id, a.params);

        self.synced_revision = None;
        match r {
            Ok(v) => {
                self.error = None;
                if changes {
                    self.regen.model_changed(app);
                }
                Some(v)
            }
            Err(e) => {
                self.fail(app, e);
                None
            }
        }
    }

    /// Say why something did not happen, until the design changes.
    fn fail(&mut self, app: &SolveApp, why: String) {
        self.seen_revision = app.session.revision;
        self.error = Some(why);
    }

    /// The commands the widgets queued this frame (for tests); running them is [`Self::flush`].
    pub fn take_queued(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.queued)
    }

    /// Run what the widgets queued, and follow what each made.
    pub fn flush(&mut self, app: &mut SolveApp) {
        for a in self.take_queued() {
            let id = a.id;
            if let Some(why) = self.doc.as_ref().and_then(|d| edits::refusal(d, self.tables.as_deref()?, &a)) {
                self.fail(app, why);
                break;
            }
            let Some(v) = self.run(app, a) else { break };
            self.after(id, &v);
            if id == "vessel.inspect" {
                app.session.echo(serde_json::to_string(&v).unwrap_or_default());
            }
        }
        if std::mem::take(&mut self.regen_after_flush) && self.doc.is_some() && !self.regen.busy() {
            self.regen.start(app, self.join_nozzles.unwrap_or(true), false, false);
        }
    }

    /// The Bundle page: the tubesheet editor; a change of detail level regenerates.
    fn bundle_page(&mut self, app: &SolveApp, ui: &mut egui::Ui) {
        let Some(doc) = self.doc.clone() else { return };
        let out = self.bundle.show(ui, &doc, app.session.revision);
        self.regen_after_flush |= out.regenerate;
        self.queue(out.action);
    }

    /// Select what a command made.
    fn after(&mut self, id: &str, v: &Value) {
        let added = v.get("id").and_then(Value::as_str).map(str::to_string);
        let first_new = v.get("ids").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).map(str::to_string);
        // The reply's document is the one stored: select from it (the next frame re-reads it).
        if let Some((d, _)) = v.get("doc").and_then(|d| VesselDoc::from_value_migrating(d).ok()) {
            self.doc = Some(d);
        }
        match id {
            "vessel.element.add" => {
                if let Some(e) = added {
                    self.select_element(&e);
                }
            }
            "vessel.attachment.add" | "vessel.support.add" | "vessel.place" => {
                if let Some(a) = added {
                    self.select_attachment(&a);
                }
            }
            "vessel.copy" | "vessel.mirror" => {
                if let Some(a) = first_new {
                    self.select_attachment(&a);
                }
            }
            "vessel.template.new" | "vessel.new" | "vessel.sample.open" | "hx.new" => {
                self.fit_pending = true;
                // The main course: the first cylinder (the place most edits start from).
                let first_cyl = self.doc.as_ref().and_then(|d| {
                    d.elements.iter().find(|e| matches!(e.kind, triya_vessel::model::ElementKind::Cylinder { .. })).map(|e| e.id.clone())
                });
                match first_cyl {
                    Some(e) => self.select_element(&e),
                    None => self.select_vessel(),
                }
                self.page = Page::Inspector;
            }
            _ => {}
        }
    }

    /// A numeric field committed on Enter or when focus leaves: `Some(None)` clears it (empty
    /// text), `Some(Some(x))` sets it. Not a length: shown and read as typed (angles, counts).
    fn num_field(&mut self, ui: &mut egui::Ui, key: &str, current: Option<f64>, hint: &str, width: f32) -> Option<Option<f64>> {
        self.field(ui, key, current, hint, width, false)
    }

    /// A length field: shown and read in the display unit, given in millimetres.
    fn len_field(&mut self, ui: &mut egui::Ui, key: &str, current_mm: Option<f64>, hint: &str, width: f32) -> Option<Option<f64>> {
        self.field(ui, key, current_mm, hint, width, true)
    }

    fn field(&mut self, ui: &mut egui::Ui, key: &str, current: Option<f64>, hint: &str, width: f32, length: bool) -> Option<Option<f64>> {
        let units = self.units;
        let shown = current.map(|x| if length { units.show(x) } else { edits::fmt_num(x) }).unwrap_or_default();
        let mut text = self.editing.get(key).cloned().unwrap_or_else(|| shown.clone());
        // A stable id: the field keeps the keyboard when a reload shifts the layout around it.
        let edit = egui::TextEdit::singleline(&mut text).id(egui::Id::unique(("triya_field", key))).hint_text(hint).desired_width(width);
        let r = ui.add(edit);
        workspace::publish(&format!("field:{key}"), r.rect);
        self.note_typing(key, &r);
        if r.changed() {
            self.editing.insert(key.to_string(), text.clone());
        }
        if self.left(key, &r) {
            let typed = self.editing.remove(key)?;
            if typed.trim() == shown {
                return None;
            }
            if typed.trim().is_empty() {
                return Some(None);
            }
            let parsed = if length { units.parse(&typed) } else { edits::parse_mm(&typed) };
            match parsed {
                Some(x) => return Some(Some(x)),
                None => self.error = Some(format!("`{}` is not a number", typed.trim())),
            }
        }
        None
    }

    /// The field gave up the keyboard with typing in it: it lost focus this frame, or it lost it
    /// in a frame it was not drawn in (egui then drops the focus quietly), so the typed text is
    /// committed rather than left showing but never applied.
    fn left(&self, key: &str, r: &egui::Response) -> bool {
        r.lost_focus() || (self.editing.contains_key(key) && !r.ctx.memory(|m| m.has_focus(r.id)))
    }

    /// Remember which field has the keyboard (see `typing`).
    fn note_typing(&mut self, key: &str, r: &egui::Response) {
        // The widget focus itself (`Response::has_focus` is also false while the window is not
        // the active one, as under a bare X server, though the field still takes the typing).
        if r.ctx.memory(|m| m.has_focus(r.id)) {
            // For scripts: which field has the keyboard.
            workspace::publish(&format!("typing:{key}"), r.rect);
            self.typing = Some(key.to_string());
        } else if r.lost_focus() || self.typing.as_deref() == Some(key) {
            self.typing = None;
        }
    }

    /// A text field committed on Enter or when focus leaves.
    fn text_field(&mut self, ui: &mut egui::Ui, key: &str, current: &str, hint: &str, width: f32) -> Option<String> {
        let mut text = self.editing.get(key).cloned().unwrap_or_else(|| current.to_string());
        // A stable id: the field keeps the keyboard when a reload shifts the layout around it.
        let edit = egui::TextEdit::singleline(&mut text).id(egui::Id::unique(("triya_field", key))).hint_text(hint).desired_width(width);
        let r = ui.add(edit);
        workspace::publish(&format!("field:{key}"), r.rect);
        self.note_typing(key, &r);
        if r.changed() {
            self.editing.insert(key.to_string(), text.clone());
        }
        if self.left(key, &r) {
            let typed = self.editing.remove(key)?;
            if typed != current {
                return Some(typed);
            }
        }
        None
    }

    /// Ask where to save `name`, then run `command {path, ...params}`.
    fn save_as(&mut self, app: &mut SolveApp, name: &str, ext: &str, command: &'static str, params: Value) {
        match app.services.pick_save.as_ref() {
            Some(pick) => self.save_pick = Some((pick(name, &[ext]), command, params, "path")),
            None => self.error = Some(format!("this app has no save dialog: run {command} with a path")),
        }
    }

    /// The file name a vessel export starts from (`V-101-mto.xlsx`).
    fn export_name(&self, what: &str, ext: &str) -> String {
        let name = self.doc.as_ref().map_or("vessel".into(), |d| d.id.clone());
        format!("{name}-{what}.{ext}")
    }

    /// Ask where to save the BOM, then run `vessel.bom.export {path}`.
    fn export_bom(&mut self, app: &mut SolveApp) {
        let name = self.export_name("bom", "csv");
        self.save_as(app, &name, "csv", "vessel.bom.export", json!({}));
    }

    /// Ask where to save the material take-off, then run `vessel.mto.export` (Plan-2 G.2).
    pub fn export_mto(&mut self, app: &mut SolveApp, format: &str) {
        let name = self.export_name("mto", format);
        let ext = if format == "xlsx" { "xlsx" } else { "csv" };
        self.save_as(app, &name, ext, "vessel.mto.export", json!({"format": format}));
    }

    /// Ask where to save the datasheet, then run `vessel.datasheet.export` (Plan-2 G.3).
    pub fn export_datasheet(&mut self, app: &mut SolveApp, format: &str) {
        let name = self.export_name("datasheet", format);
        self.save_as(app, &name, format, "vessel.datasheet.export", json!({"format": format}));
    }

    /// Ask for a datasheet (CSV, tab-separated or JSON) and run `vessel.datasheet.import {path}`.
    pub fn import_datasheet(&mut self, app: &mut SolveApp) {
        match app.services.pick_open.as_ref() {
            Some(pick) => {
                self.save_pick = Some((
                    pick(&[solidcraft_ui_egui::OpenFilter {
                        label: "Datasheet".into(),
                        extensions: ["csv", "tsv", "txt", "json"].map(String::from).to_vec(),
                    }]),
                    "vessel.datasheet.import",
                    json!({}),
                    "path",
                ))
            }
            None => self.error = Some("this app has no open dialog: paste the sheet into vessel.datasheet.import {text}".into()),
        }
    }

    /// One STEP file a component: ask for a folder, or in the browser download each file.
    pub fn export_step(&mut self, app: &mut SolveApp) {
        match app.services.pick_folder.as_ref() {
            Some(pick) => self.save_pick = Some((pick("Folder for the STEP files"), "vessel.export.step", json!({}), "dir")),
            None => {
                if let Some(v) = self.run(app, Action { id: "vessel.export.step", params: json!({"dir": "/downloads"}) }) {
                    let n = v.get("files").and_then(Value::as_array).map_or(0, Vec::len);
                    self.note = Some(format!("{n} STEP files"));
                }
            }
        }
    }

    fn poll_save(&mut self, app: &mut SolveApp, ctx: &egui::Context) {
        let Some((f, _, _, _)) = self.save_pick.as_mut() else { return };
        let mut cx = Context::from_waker(Waker::noop());
        match f.as_mut().poll(&mut cx) {
            Poll::Pending => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            Poll::Ready(path) => {
                let Some((_, id, mut params, key)) = self.save_pick.take() else { return };
                if let Some(path) = path {
                    params[key] = json!(path);
                    if id == "vessel.ga.export" {
                        self.hold(app, wait::Work::ExportDrawing(params));
                        return;
                    }
                    if let Some(v) = self.run(app, Action { id, params }) {
                        self.note = Some(match id {
                            "vessel.datasheet.import" => format!("Read {path}: {} changed, {} added", count(&v, "changed"), count(&v, "added")),
                            "vessel.export.step" => format!("{} STEP files in {path}", count(&v, "files")),
                            _ => format!("Written to {path}"),
                        });
                    }
                }
            }
        }
    }

    /// Say what is about to hold the window, then do it ([`wait`]). Asked again meanwhile, it is
    /// done once.
    pub fn hold(&mut self, app: &SolveApp, work: wait::Work) {
        if self.waiting.is_none() {
            self.waiting = Some(wait::Wait::new(work, app.session.uid));
        }
    }

    /// Call once a frame: the card of the work asked for, then the work.
    fn take_waiting(&mut self, app: &mut SolveApp, ctx: &egui::Context) {
        // The ribbon's Generate GA Drawing leaves it to this window.
        triya_ga::commands::window::attach();
        if triya_ga::commands::window::take() {
            self.hold(app, drawing::DrawingPage::work(app));
        }
        if !self.waiting.as_mut().is_some_and(|w| w.show(ctx)) {
            return;
        }
        let Some(wait::Wait { work, session, .. }) = self.waiting.take() else { return };
        if session != app.session.uid {
            return;
        }
        let started = solidcraft_ui_egui::now_ms();
        let done = match work {
            wait::Work::DrawingSet { .. } => {
                drawing::DrawingPage::generate(self, app).then(|| "Drawing set ready: the Drawing workspace shows every sheet".to_string())
            }
            wait::Work::ExportDrawing(params) => {
                let path = params["path"].as_str().unwrap_or_default().to_string();
                self.run(app, Action { id: "vessel.ga.export", params }).map(|_| format!("Written to {path}"))
            }
        };
        match done {
            Some(text) => {
                let text = format!("{text} ({:.1} s)", (solidcraft_ui_egui::now_ms() - started) / 1000.0);
                app.set_status(text.clone(), false);
                self.note = Some(text);
            }
            None => {
                if let Some(e) = &self.error {
                    app.set_status(e.clone(), true);
                }
            }
        }
    }

    /// Frame the vessel after it was started, or when its size changed by more than a fifth
    /// since the view last framed it (a stack edit grew it out of the view).
    fn frame_if_grown(&mut self) {
        let Some(r) = self.resolved() else { return };
        let size = (r.z_max - r.z_min, r.stations.iter().map(|s| 2.0 * (s.r_from.max(s.r_to) + s.thickness)).fold(0.0, f64::max));
        let changed = |a: f64, b: f64| (a - b).abs() > 0.2 * b.max(1.0);
        let grown = self.framed.is_none_or(|(l, d)| changed(size.0, l) || changed(size.1, d));
        if std::mem::take(&mut self.fit_pending) || grown {
            self.framed = Some(size);
            self.framing = view3d::FRAMING;
        }
    }

    /// Start a regeneration now (the Regenerate button, `R`).
    pub fn regenerate(&mut self, app: &mut SolveApp, full: bool) {
        self.regen.start(app, self.join_nozzles.unwrap_or(true), full, false);
    }

    fn take_regen(&mut self, app: &mut SolveApp, ctx: &egui::Context) {
        // The ribbon's Regenerate Vessel leaves it to this window.
        triya_vessel::commands::window::attach();
        if let Some(full) = triya_vessel::commands::window::take() {
            self.regenerate(app, full);
        }
        if !self.no_auto_regen && self.doc.is_some() && self.regen.due(app, ctx) {
            self.regen.start(app, self.join_nozzles.unwrap_or(true), false, true);
        }
        let unchanged = self.only_looked_at && !app.session.is_dirty();
        if let Some(done) = self.regen.poll(app, ctx) {
            self.synced_revision = None;
            if std::mem::take(&mut self.only_looked_at) && unchanged && matches!(done, regen::Finished::Done(_)) {
                app.session.mark_saved();
            }
            match done {
                regen::Finished::Done(v) => {
                    let w = v.get("warnings").and_then(Value::as_array).map_or(0, Vec::len);
                    let rebuilt = v.get("rebuilt").and_then(Value::as_array).map_or(0, Vec::len);
                    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
                    let msg = format!(
                        "Regenerated in {:.1} s · {} rebuilt · {}",
                        self.regen.last_s,
                        plural(rebuilt, "part", "parts"),
                        plural(w, "warning", "warnings")
                    );
                    app.set_status(msg.clone(), false);
                    self.note = Some(msg);
                    self.frame_if_grown();
                    self.error = None;
                }
                regen::Finished::Failed(e) => self.fail(app, e),
                regen::Finished::Stopped => self.note = Some("The design changed, so the regeneration was stopped.".into()),
            }
        }
    }

    /// The part Delete takes away: the vessel part picked in the 3D view, else the one selected in
    /// the workspace. Nothing while something else is picked in the view (a sketch, another body).
    fn to_delete(&self, app: &SolveApp) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let has = |id: &str| doc.element(id).is_some() || doc.attachments.iter().any(|a| a.id == id);
        if !app.session.selection.is_empty() {
            return attach::selected_body(app).and_then(|b| owner_of(&b).map(str::to_string)).filter(|id| has(id));
        }
        match self.focus {
            Focus::Attachment => self.selected_attachment.clone(),
            Focus::Element => self.selected_element.clone(),
            Focus::Vessel => None,
        }
        .filter(|id| has(id))
    }

    fn take_delete(&mut self, app: &mut SolveApp) {
        if !std::mem::take(&mut self.delete_asked) || self.place.is_some() {
            return;
        }
        let (Some(id), Some(doc)) = (self.to_delete(app), self.doc.clone()) else { return };
        let action = if doc.element(&id).is_some() {
            if doc.elements.len() < 2 {
                self.fail(app, format!("{id} is the vessel's only element"));
                return;
            }
            edits::delete_element(&doc, self.resolved(), &id)
        } else {
            edits::delete_attachment_by_id(Some(&doc), &id)
        };
        if action.is_some() {
            app.session.selection.clear();
            app.set_status(format!("{id} deleted (Undo brings it back)"), false);
        }
        self.queue(action);
    }

    /// Do what a ribbon button left to this window ([`triya_vessel::commands::window::Ask`]).
    fn take_asked(&mut self, app: &mut SolveApp) {
        use triya_vessel::commands::window::{self, Ask};
        while let Some(ask) = window::take_ask() {
            if self.doc.is_none() {
                continue;
            }
            match ask {
                Ask::ExportBom => self.export_bom(app),
                Ask::ExportMto => self.export_mto(app, "xlsx"),
                Ask::ExportDatasheet => self.export_datasheet(app, "xlsx"),
                Ask::ExportStep => self.export_step(app),
                Ask::ExportDrawing => drawing::export_as(self, app, "pdf"),
                Ask::Place => self.place = Some(view3d::PlaceTool::new("nozzle")),
                Ask::Weights => self.open_page(Page::Weights),
                Ask::Datum => {
                    self.select_vessel();
                    self.open_page(Page::Inspector);
                    self.note = Some("Pick the datum below: every elevation is measured from it.".into());
                }
                Ask::AddAttachment => {
                    // (a skirt or a tubesheet takes no nozzle: the command picks a shell then)
                    let takes = |id: &String| self.resolved().and_then(|r| r.station(id)).is_some_and(|st| st.takes().is_some());
                    let host = self.selected_element.clone().filter(takes);
                    self.queue(Some(edits::add_attachment("nozzle", host.as_deref())));
                }
            }
        }
    }

    fn open_page(&mut self, page: Page) {
        self.page = page;
        self.hide_inspector = false;
    }

    /// Call from the shell's `raw_input_hook`, before the app's: Escape in a field drops what was
    /// typed there (egui takes the keyboard from the field, which otherwise applies its text, see
    /// [`Self::left`]); Delete on a part selected here
    /// deletes that part (upstream's Delete Face would cut into the generated solid, which the next
    /// regeneration puts back); and while the Schedule page is open and no text field has the
    /// keyboard, a paste (Ctrl+V) is the nozzle table for the paste box.
    /// Since v0.55 upstream's clipboard shortcuts take every such paste for the design's own
    /// clipboard (`edit_clipboard::handle`), so the panel takes it out of the input first.
    pub fn raw_input_hook(&mut self, app: &SolveApp, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if raw.events.iter().any(is_escape)
            && let Some(field) = &self.typing
        {
            self.editing.remove(field);
        }
        let active = app.ui.tab == triya_vessel::commands::TAB && !app.home.open && self.doc.is_some();
        if !active || ctx.egui_wants_keyboard_input() {
            return;
        }
        if self.to_delete(app).is_some() && raw.events.iter().any(is_delete) {
            raw.events.retain(|e| !is_delete(e));
            self.delete_asked = true;
        }
        if self.page != Page::Schedule {
            return;
        }
        let Some(text) = raw.events.iter().find_map(|e| if let egui::Event::Paste(s) = e { Some(s.clone()) } else { None }) else {
            return;
        };
        // Ctrl+V sent as a key press beside the paste would paste upstream's clipboard too.
        raw.events.retain(|e| match e {
            egui::Event::Paste(_) => false,
            egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } => !(modifiers.command && !modifiers.alt),
            _ => true,
        });
        self.schedule.taken = Some(text);
    }

    /// Draw the workspace (only while the `VESSEL` tab is active) and run what it queued.
    pub fn show(&mut self, app: &mut SolveApp, ctx: &egui::Context) {
        self.watch_status(app);
        self.take_example(app);
        self.take_regen(app, ctx);
        self.poll_save(app, ctx);
        self.take_waiting(app, ctx);
        let active = app.ui.tab == triya_vessel::commands::TAB && !app.home.open;
        if !active {
            if self.was_active {
                view3d::leave(self, app);
            }
            self.was_active = false;
            self.gallery_from = None;
            return;
        }
        self.was_active = true;
        self.sync(app);
        self.take_delete(app);
        self.take_asked(app);
        workspace::show(self, app, ctx);
        let started = !self.queued.is_empty();
        self.flush(app);
        if !self.gallery.open
            && let Some((tab, home)) = self.gallery_from.take()
            && !started
            && !triya_vessel::storage::has_vessel(&app.session)
        {
            app.ui.tab = tab;
            if home {
                app.home.show(app.session.revision);
            }
        }
    }

    /// Reword what upstream says about the vessel's storage: on opening, upstream reads the
    /// `triya/` plugin files as a plugin's that is not installed ("Install the plugin to edit
    /// it"), which is wrong here; and a plain `.json` save it refuses for them can be met by
    /// keeping the vessel in metadata (`vessel.storage {to: "metadata"}`).
    fn watch_status(&mut self, app: &mut SolveApp) {
        let Some((text, _, error)) = app.status.clone() else { return };
        if !error && is_triya_plugin_notice(&text) {
            app.set_status("This design has a vessel: the Vessel / Exchanger tab edits it (its data is kept in the design's triya files).", false);
            return;
        }
        if error && app.status_save_sc && text.contains("plugin") && self.storage.as_ref().is_some_and(|s| s.0 == "plugin_data") {
            self.json_refused = true;
        }
    }

    /// Show the VESSEL workspace with the gallery open on `mode` (the welcome card's starts).
    /// Cancelled, it goes back to what was showing: the app starts on SolidCraft's Start page and
    /// Model tab, and only a vessel leaves it on this one.
    pub fn open_gallery(&mut self, app: &mut SolveApp, mode: gallery::Mode) {
        self.gallery_from = Some((app.ui.tab.clone(), app.home.open));
        app.ui.tab = triya_vessel::commands::TAB.into();
        app.home.open = false;
        self.gallery.open = true;
        self.gallery.mode = mode;
    }

    /// Keep the vessel in the design's metadata, so a plain `.json` save takes it.
    pub fn keep_in_metadata(&mut self, app: &mut SolveApp) {
        if self.run(app, Action { id: "vessel.storage", params: json!({"to": "metadata"}) }).is_some() {
            self.json_refused = false;
            self.note = Some("The vessel is kept in the design's metadata now: save as .json again.".into());
            app.set_status("Vessel kept in metadata: a plain .json save takes it now", false);
        }
    }

    /// The right dock's contents (also drawn by the tests into a bare `Ui`).
    pub fn contents(&mut self, app: &mut SolveApp, ui: &mut egui::Ui) {
        let t = Tokens::get();
        attach::follow_selection(self, app);
        workspace::page_tabs(self, ui);
        self.messages(ui);
        if let Some(Err(e)) = &self.resolved {
            ui.label(RichText::new(e).color(t.warning));
        }
        ui.separator();
        let busy = self.regen.blocking();
        ui.add_enabled_ui(!busy, |ui| match self.page {
            Page::Inspector => inspector::show(self, app, ui),
            Page::Checks => checks::show(self, app, ui),
            Page::Schedule => schedule::show(self, app, ui),
            Page::Stack => stack::show(self, ui),
            Page::Attachments => attach::show(self, app, ui),
            Page::Plan => plan::show(self, ui),
            Page::Bundle => self.bundle_page(app, ui),
            Page::Weights => weights::show(self, app, ui),
            Page::Drawing => drawing::show(self, app, ui),
            Page::Json => self.json_page(ui),
        });
    }

    /// The last error or note.
    fn messages(&self, ui: &mut egui::Ui) {
        let t = Tokens::get();
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).color(t.error));
        } else if let Some(n) = &self.note {
            ui.label(RichText::new(n).color(t.text_dim).size(11.0));
        }
    }

    fn json_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Apply").on_hover_text("vessel.set: store the JSON below as the vessel").clicked() {
                match serde_json::from_str::<Value>(&self.text) {
                    Ok(doc) => self.queue(Some(Action { id: "vessel.set", params: json!({"doc": doc}) })),
                    Err(e) => self.error = Some(format!("JSON: {e}")),
                }
            }
            if ui.button("Inspect").on_hover_text("vessel.inspect: stations and the command plan, to the log").clicked() {
                self.queue(Some(Action { id: "vessel.inspect", params: json!({}) }));
            }
        });
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut self.text).code_editor().desired_width(f32::INFINITY).desired_rows(18));
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(triya_brand::APP_NAME).strong());
            if ui.small_button("About").clicked() {
                self.show_about = !self.show_about;
            }
        });
        if self.show_about {
            ui.label(RichText::new(crate::about_text()).color(Tokens::get().text_dim).size(11.0));
        }
    }
}

fn is_delete(e: &egui::Event) -> bool {
    matches!(e, egui::Event::Key { key: egui::Key::Delete, pressed: true, modifiers, .. } if modifiers.is_none())
}

/// Escape as egui reads it to take the keyboard from a field: pressed alone.
fn is_escape(e: &egui::Event) -> bool {
    matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, modifiers, .. } if !modifiers.any())
}

/// Upstream's note that the design holds the data of a plugin that is not installed, for the
/// vessel's own files (`triya/meta.json` names them [`triya_brand::APP_NAME`] or, in designs saved
/// before the rename, one of [`triya_brand::LEGACY_APP_NAMES`]; else `triya`).
/// How many entries `key` lists in a command's result.
fn count(v: &Value, key: &str) -> usize {
    v.get(key).and_then(Value::as_array).map_or(0, Vec::len)
}

pub fn is_triya_plugin_notice(text: &str) -> bool {
    [triya_brand::APP_NAME, triya_vessel::storage::PLUGIN_ID].iter().chain(triya_brand::LEGACY_APP_NAMES).any(|name| notice_names(text, name))
}

fn notice_names(text: &str, name: &str) -> bool {
    let plain = solidcraft_ui_text::format("plugin_data.missing_unversioned", &[("name", name), ("version", "")]);
    let versioned = solidcraft_ui_text::format("plugin_data.missing", &[("name", name), ("version", "\u{1}")]);
    let head = versioned.split('\u{1}').next().unwrap_or_default();
    text == plain || (!head.is_empty() && text.starts_with(head))
}
