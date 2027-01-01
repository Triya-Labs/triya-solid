// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A web link that opens a sample: `?sample=<id>` (an id of `vessel.sample.list`;
//! `?vessel=a|b|c` are the reference vessels). `&regenerate` builds it, as the workspace does: in
//! the background, with its nozzles as separate bodies, or cut and joined with `&join`. `&shell`
//! leaves its attachments out. The README's links are of this kind.

use serde_json::{Value, json};
use solidcraft_ui_egui::SolveApp;

use super::VesselPanel;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleLink {
    pub id: String,
    pub shell: bool,
    pub regenerate: bool,
    pub join: bool,
}

impl SampleLink {
    /// The sample a page's query names; none for `?sample` alone, which is SolidCraft's plate.
    pub fn parse(query: &str) -> Option<Self> {
        let value = |key: &str| crate::welcome::url_keys(query).find(|(k, _)| k == key).map(|(_, v)| v);
        let has = |key: &str| value(key).is_some();
        let id = match (value("sample"), value("vessel").as_deref()) {
            (Some(id), _) if !id.is_empty() => id.chars().take(64).collect(),
            (_, Some(v @ ("a" | "b" | "c"))) => format!("vessel-{v}"),
            _ => return None,
        };
        Some(Self { id, shell: has("shell"), regenerate: has("regenerate"), join: has("join") })
    }

    /// Open it in the VESSEL workspace, as a design named after the sample and with nothing to
    /// save. False when there is no such sample (the status bar says so).
    pub fn open(&self, app: &mut SolveApp, vessel: &mut VesselPanel) -> bool {
        const OPEN: &str = "vessel.sample.open";
        let reply = match app.run(OPEN, json!({"id": self.id, "replace": true, "shell": self.shell})) {
            Ok(reply) => reply,
            Err(e) => {
                app.set_status(format!("sample `{}`: {e}", self.id), true);
                return false;
            }
        };
        vessel.show_sample(app, OPEN, &reply);
        if let Some(title) = reply.pointer("/doc/title").and_then(Value::as_str) {
            app.session.doc_mut().name = title.into();
        }
        app.session.mark_saved();
        if self.regenerate {
            vessel.join_nozzles = Some(self.join);
            vessel.only_looked_at = true;
            vessel.regenerate(app, false);
        }
        true
    }
}

impl VesselPanel {
    /// Turn the VESSEL workspace to the sample just opened (`reply` is its command's).
    fn show_sample(&mut self, app: &mut SolveApp, command: &str, reply: &Value) {
        self.synced_revision = None;
        self.after(command, reply);
        app.ui.tab = triya_vessel::commands::TAB.into();
        app.home.open = false;
    }

    /// Open the example picked on the Start page ([`crate::examples`]), if one was.
    pub(super) fn take_example(&mut self, app: &mut SolveApp) {
        let picked = solidcraft_ui_egui::home::own_samples::take(app);
        if let Some(example) = picked.and_then(|i| crate::examples::EXAMPLES.get(i)) {
            self.open_example(app, example);
        }
    }

    /// Open an example as SolidCraft opens a sample: a design of its own, in place of a blank one
    /// or else in a new tab, with nothing to save. Its solid is built as after an edit. False when
    /// it did not open (the status bar says why).
    pub fn open_example(&mut self, app: &mut SolveApp, example: &crate::examples::Example) -> bool {
        let mut design = solidcraft_engine::Session::default();
        let mut opened = None;
        for (command, params) in example.commands() {
            match design.execute(command, &params) {
                Ok(reply) => opened = opened.or(Some((command, reply))),
                Err(e) => {
                    app.set_status(format!("example `{}`: {e}", example.sample), true);
                    return false;
                }
            }
        }
        let Some((command, reply)) = opened else { return false };
        if let Some(title) = reply.pointer("/doc/title").and_then(Value::as_str) {
            design.doc_mut().name = title.into();
        }
        design.undo.clear();
        design.mark_saved();
        if !solidcraft_ui_egui::documents::adopt(app, design) {
            return false;
        }
        self.show_sample(app, command, &reply);
        // A bundle at full detail is there to be seen: x-ray, as its button on the toolbar.
        if super::view3d::xray_on(self) != example.lod.is_some() {
            super::view3d::toggle_xray(self, app);
        }
        self.only_looked_at = true;
        if self.regen.busy() {
            // Another design's is running: this one's starts when that has stopped.
            self.regen.model_changed(app);
        } else {
            self.regenerate(app, false);
        }
        true
    }
}
