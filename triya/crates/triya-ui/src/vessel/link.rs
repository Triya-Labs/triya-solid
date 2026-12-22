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
        vessel.synced_revision = None;
        vessel.after(OPEN, &reply);
        if let Some(title) = reply.pointer("/doc/title").and_then(Value::as_str) {
            app.session.doc_mut().name = title.into();
        }
        app.session.mark_saved();
        app.ui.tab = triya_vessel::commands::TAB.into();
        app.home.open = false;
        if self.regenerate {
            vessel.join_nozzles = Some(self.join);
            vessel.only_looked_at = true;
            vessel.regenerate(app, false);
        }
        true
    }
}
