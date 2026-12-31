// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The live checks page (Plan-2 C.4): `vessel.check` after every change (it reads no solid and
//! takes milliseconds), listed as clashes, near misses, openings too close to a weld seam and
//! attachments that cannot be placed. Click an entry to select what it names; the wheel and the
//! tree ring the same ids. Geometry only: Triya never calculates strength (Plan-2 answers).

use egui::RichText;
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;

use super::VesselPanel;
use super::edits::fmt_num;
use super::workspace::{button, publish};

/// The last `vessel.check` and what it is asked to find.
#[derive(Clone, Debug)]
pub struct Checks {
    /// The design changed since the last check.
    pub stale: bool,
    /// The last reply (`None` before the first, or when the check failed).
    pub reply: Option<Value>,
    pub error: Option<String>,
    /// Two parts nearer than this are listed (0: only touching ones).
    pub clearance_mm: f64,
    /// An opening nearer a seam than this is listed.
    pub seam_clearance_mm: f64,
}

impl Default for Checks {
    fn default() -> Self {
        Checks { stale: true, reply: None, error: None, clearance_mm: 25.0, seam_clearance_mm: 50.0 }
    }
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("?")
}

fn f(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

impl Checks {
    /// How many findings the last check has (the page tab shows it).
    pub fn count(&self) -> usize {
        let Some(v) = &self.reply else { return 0 };
        ["clashes", "near", "ends_near", "seam_near", "errors"].iter().map(|k| list(v, k).count()).sum()
    }

    /// The ids the last check named in a clash or a near miss.
    pub fn involves(&self, id: &str) -> bool {
        let Some(v) = &self.reply else { return false };
        list(v, "clashes").chain(list(v, "near")).any(|p| s(p, "a") == id || s(p, "b") == id)
            || ["seam_near", "ends_near", "errors"].iter().flat_map(|k| list(v, k)).any(|p| s(p, "id") == id)
    }
}

/// Run `vessel.check` when the design changed (not during a drag: the preview is not stored).
pub fn refresh(p: &mut VesselPanel, app: &mut SolveApp) {
    if !p.checks.stale || p.drag.is_some() || p.regen.blocking() {
        return;
    }
    p.checks.stale = false;
    if p.doc.is_none() {
        p.checks.reply = None;
        return;
    }
    let before = app.session.revision;
    let params = json!({"clearance_mm": p.checks.clearance_mm, "seam_clearance_mm": p.checks.seam_clearance_mm});
    match app.session.execute("vessel.check", &params) {
        Ok(v) => {
            p.checks.reply = Some(v);
            p.checks.error = None;
        }
        Err(e) => {
            p.checks.reply = None;
            p.checks.error = Some(e.to_string());
        }
    }
    // A read-only command: if it still moved the revision, don't re-read (and re-check) for it.
    if p.synced_revision == Some(before) {
        p.synced_revision = Some(app.session.revision);
    }
}

/// The ids an entry names: a pair's two, or one.
fn ids(v: &Value) -> Vec<String> {
    ["a", "b", "id"].iter().filter_map(|k| v.get(*k).and_then(Value::as_str)).map(str::to_string).collect()
}

fn select(p: &mut VesselPanel, id: &str) {
    let is_attachment = p.doc.as_ref().is_some_and(|d| d.attachments.iter().any(|a| a.id == id));
    if is_attachment {
        p.select_attachment(id);
    } else if p.doc.as_ref().is_some_and(|d| d.element(id).is_some()) {
        p.select_element(id);
    }
}

/// An attachment's display mark, else the id as given.
fn mark(p: &VesselPanel, id: &str) -> String {
    p.doc.as_ref().and_then(|d| d.attachments.iter().find(|a| a.id == id)).map_or_else(|| id.to_string(), |a| super::tree::mark(a).to_string())
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    if p.doc.is_none() {
        ui.label("The design has no vessel.");
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Clearance");
        if let Some(Some(v)) = p.len_field(ui, "checks:clearance", Some(p.checks.clearance_mm), "25", 60.0) {
            p.checks.clearance_mm = v.max(0.0);
            p.checks.stale = true;
        }
        ui.label("seam");
        if let Some(Some(v)) = p.len_field(ui, "checks:seam", Some(p.checks.seam_clearance_mm), "50", 60.0) {
            p.checks.seam_clearance_mm = v.max(0.0);
            p.checks.stale = true;
        }
        if button(ui, "Check now", "vessel.check: clashes, clearances and seams, from the model (no solid needed)", "checks:run") {
            p.checks.stale = true;
            refresh(p, app);
        }
    });
    ui.label(
        RichText::new("Geometry checks only: parts touching, too close, a flange or its bolts at the shell, or an opening near a weld seam. No strength calculations.")
            .color(t.text_dim)
            .size(11.0),
    );
    if let Some(e) = &p.checks.error {
        ui.label(RichText::new(e).color(t.error));
        return;
    }
    let Some(v) = p.checks.reply.clone() else {
        ui.label(RichText::new("Not checked yet.").color(t.text_dim));
        return;
    };
    let units = p.units;
    let mut rows: Vec<(egui::Color32, String, Vec<String>)> = Vec::new();
    for c in list(&v, "clashes") {
        rows.push((t.error, format!("{} and {} touch", mark(p, s(c, "a")), mark(p, s(c, "b"))), ids(c)));
    }
    for c in list(&v, "near") {
        let text = format!("{} and {} are {} apart", mark(p, s(c, "a")), mark(p, s(c, "b")), units.show_with(f(c, "distance_mm").max(0.0)));
        rows.push((t.warning, text, ids(c)));
    }
    for c in list(&v, "ends_near") {
        let col = if f(c, "distance_mm") > 0.0 { t.warning } else { t.error };
        rows.push((col, format!("{}: {}", mark(p, s(c, "id")), s(c, "text")), ids(c)));
    }
    for c in list(&v, "seam_near") {
        let seam =
            c.get("seam").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("/")).unwrap_or_default();
        let text = format!("{} is {} from the {seam} seam", mark(p, s(c, "id")), units.show_with(f(c, "distance_mm")));
        rows.push((t.warning, text, ids(c)));
    }
    for c in list(&v, "errors") {
        rows.push((t.error, format!("{} can't be placed: {}", mark(p, s(c, "id")), s(c, "error")), ids(c)));
    }
    if rows.is_empty() {
        ui.label(RichText::new("✓ Nothing touches, nothing is too close.").color(t.form_success));
    }
    for (k, (col, text, ids)) in rows.into_iter().enumerate() {
        let r = ui.selectable_label(false, RichText::new(text).color(col));
        publish(&format!("checks:row:{k}"), r.rect);
        if r.clicked()
            && let Some(id) = ids.first()
        {
            select(p, id);
        }
    }
    let seams = list(&v, "seams").count();
    let not_checked: Vec<&str> = list(&v, "not_checked").filter_map(Value::as_str).collect();
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!(
            "{seams} circumferential seams · clearance {} · seam clearance {}",
            fmt_num(v.get("clearance_mm").and_then(Value::as_f64).unwrap_or(0.0)),
            fmt_num(v.get("seam_clearance_mm").and_then(Value::as_f64).unwrap_or(0.0))
        ))
        .color(t.text_dim)
        .size(11.0),
    );
    if !not_checked.is_empty() {
        ui.label(RichText::new(format!("Not checked yet (no envelope): {}", not_checked.join(", "))).color(t.text_dim).size(11.0));
    }
    for w in list(&v, "warnings").filter_map(Value::as_str) {
        ui.label(RichText::new(w).color(t.warning).size(11.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_ids_come_from_the_reply() {
        let c = Checks {
            reply: Some(json!({
                "clashes": [{"a": "N1", "b": "N2", "distance_mm": 0.0}],
                "near": [], "seam_near": [{"id": "N3", "seam": ["E1", "E2"], "z_mm": 0.0, "distance_mm": 12.0}],
                "errors": [], "seams": [], "not_checked": []
            })),
            ..Checks::default()
        };
        assert_eq!(c.count(), 2);
        assert!(c.involves("N1") && c.involves("N2") && c.involves("N3"));
        assert!(!c.involves("N4"));
        assert_eq!(Checks::default().count(), 0);
    }
}
