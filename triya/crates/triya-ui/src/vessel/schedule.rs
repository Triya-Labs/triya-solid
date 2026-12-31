// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The nozzle schedule (Plan-2 C.4): every nozzle and manway as one row of a grid, each cell
//! editable (mark, size, rating, elevation, orientation, projections, service), and rows pasted
//! from a spreadsheet: copy the datasheet's nozzle table in Excel (or any sheet), paste it here,
//! and the rows become nozzles in one `vessel.set` patch (one undo step). Rows whose mark is
//! already a nozzle update it. Headers are optional; known ones (`Mark`, `Size`/`NPS`, `Rating`/
//! `Class`, `Elevation`, `Orientation`/`Angle`, `Projection`, `Service`) map their columns, and
//! without them the columns are read in that order.

use egui::RichText;
use serde_json::{Value, json};
use solidcraft_theme::Tokens;
use solidcraft_ui_egui::SolveApp;
use triya_vessel::datasheet::weld_end;
use triya_vessel::eval::{Resolved, Seat, Station};
use triya_vessel::model::{AttachmentKind, FlangeStandard, NozzleAttach, VesselDoc};
use triya_vessel::nozzle::default_projection_mm;

use super::edits::{self, Action, fmt_num};
use super::units::Units;
use super::workspace::{button, publish};
use super::{VesselPanel, tree, view3d};

/// The schedule page's own state.
#[derive(Clone, Debug, Default)]
pub struct Schedule {
    /// The pasted text waiting to become rows.
    pub pasted: String,
    pub show_paste: bool,
    /// A paste taken from the window's input before the app saw it ([`VesselPanel::raw_input_hook`]).
    pub taken: Option<String>,
}

/// A schedule column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Mark,
    Size,
    Class,
    Elevation,
    Angle,
    Projection,
    /// How far the pipe reaches into the vessel.
    Inside,
    Service,
    /// On a head: the distance from the axis.
    Radius,
    Skip,
}

/// The order columns are read in when the paste has no header row.
pub const DEFAULT_COLUMNS: [Col; 7] = [Col::Mark, Col::Size, Col::Class, Col::Elevation, Col::Angle, Col::Projection, Col::Service];

/// What a header cell names.
fn column_of(header: &str) -> Option<Col> {
    let h = header.trim().to_lowercase();
    let h = h.trim_end_matches(['.', ':']);
    let has = |words: &[&str]| words.iter().any(|w| h == *w || h.starts_with(&format!("{w} ")) || h.starts_with(&format!("{w}(")));
    let contains = |words: &[&str]| words.iter().any(|w| h.contains(w));
    Some(if contains(&["size", "nps"]) || has(&["dn", "nb", "dia"]) {
        Col::Size
    } else if contains(&["rating", "class"]) || has(&["cl"]) {
        Col::Class
    } else if contains(&["elev", "height", "level"]) || has(&["el"]) {
        Col::Elevation
    } else if contains(&["orient", "angle", "azimuth"]) || has(&["deg"]) {
        Col::Angle
    } else if contains(&["proj"]) && contains(&["inside", "inward", "internal"]) {
        Col::Inside
    } else if contains(&["proj", "standout", "stand-out", "outstand"]) {
        Col::Projection
    } else if contains(&["service", "description", "duty", "function"]) {
        Col::Service
    } else if contains(&["radius", "offset", "off-centre", "off center", "from cl"]) || has(&["r"]) {
        Col::Radius
    } else if contains(&["mark", "tag", "nozzle", "item"]) || has(&["no", "id"]) {
        Col::Mark
    } else {
        return None;
    })
}

/// One pasted row (lengths in mm).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub mark: String,
    pub size: Option<String>,
    pub class: Option<u32>,
    /// `class` is a PN of EN 1092-1.
    pub pn: bool,
    /// The table says the nozzle has no flange (`BW`, `weld end`).
    pub weld_end: bool,
    pub elevation_mm: Option<f64>,
    pub angle_deg: Option<f64>,
    pub projection_mm: Option<f64>,
    pub inside_mm: Option<f64>,
    pub service: Option<String>,
    pub radius_mm: Option<f64>,
}

/// A size as typed: `6"`, `6 in`, `NPS 6`, `1-1/2`, `DN150` (DN goes to its NPS).
pub fn size_of(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['"', '″']).trim();
    let lower = t.to_lowercase();
    let t = lower.trim_start_matches("nps").trim_end_matches("in").trim_end_matches("inch").trim();
    if let Some(dn) = t.strip_prefix("dn") {
        let dn: f64 = dn.trim().parse().ok()?;
        let table = [
            (15.0, "1/2"),
            (20.0, "3/4"),
            (25.0, "1"),
            (32.0, "1-1/4"),
            (40.0, "1-1/2"),
            (50.0, "2"),
            (65.0, "2-1/2"),
            (80.0, "3"),
            (90.0, "3-1/2"),
            (100.0, "4"),
            (125.0, "5"),
            (150.0, "6"),
        ];
        if let Some((_, nps)) = table.iter().find(|(d, _)| (*d - dn).abs() < 0.5) {
            return Some((*nps).into());
        }
        return (dn >= 200.0).then(|| fmt_num((dn / 25.0).round()));
    }
    let t = t.replace(' ', "-");
    let ok = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '/' | '-' | '.'));
    ok.then(|| t.trim_end_matches(".0").to_string())
}

/// A rating as typed: `150`, `Cl 300`, `#600`, `300#`, `CL.150`.
pub fn class_of(text: &str) -> Option<u32> {
    if text.trim().to_lowercase().starts_with("pn") {
        return None;
    }
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|c| [150, 300, 400, 600, 900, 1500, 2500].contains(c))
}

/// An EN 1092-1 rating as typed: `PN16`, `pn 40`.
pub fn pn_of(text: &str) -> Option<u32> {
    let t = text.trim().to_lowercase();
    t.strip_prefix("pn")?.trim().parse().ok().filter(|c| [6, 10, 16, 25, 40, 63, 100].contains(c))
}

/// An angle as typed: `90`, `90°`, `90 deg`.
fn angle_of(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches("deg").trim_end_matches('°').trim();
    edits::parse_mm(t).filter(|a| a.is_finite())
}

/// Spreadsheet text (tab-separated; commas or semicolons when there are no tabs) as rows.
pub fn parse(text: &str, units: Units) -> Result<Vec<Row>, String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Err("nothing to paste".into());
    }
    let sep = if text.contains('\t') {
        '\t'
    } else if text.contains(';') {
        ';'
    } else {
        ','
    };
    let split = |l: &str| l.split(sep).map(|c| c.trim().trim_matches('"').trim().to_string()).collect::<Vec<_>>();
    let first = split(lines[0]);
    let named: Vec<Option<Col>> = first.iter().map(|c| column_of(c)).collect();
    // A header row: at least two cells name columns and none of them is a size or a number.
    let header = named.iter().filter(|c| c.is_some()).count() >= 2;
    let columns: Vec<Col> =
        if header { named.iter().map(|c| c.unwrap_or(Col::Skip)).collect() } else { DEFAULT_COLUMNS.iter().copied().take(first.len()).collect() };
    let mut rows = Vec::new();
    for (n, line) in lines.iter().enumerate().skip(usize::from(header)) {
        let cells = split(line);
        let mut row = Row::default();
        for (col, cell) in columns.iter().zip(cells.iter()) {
            if cell.is_empty() {
                continue;
            }
            let bad = |what: &str| format!("row {}: `{cell}` is not {what}", n + 1);
            match col {
                Col::Mark => row.mark = cell.clone(),
                Col::Size => row.size = Some(size_of(cell).ok_or_else(|| bad("a size"))?),
                Col::Class if weld_end(cell) => row.weld_end = true,
                Col::Class => {
                    row.pn = pn_of(cell).is_some();
                    row.class = Some(pn_of(cell).or_else(|| class_of(cell)).ok_or_else(|| bad("a flange class"))?);
                }
                Col::Elevation => row.elevation_mm = Some(units.parse(cell).ok_or_else(|| bad("a length"))?),
                Col::Angle => row.angle_deg = Some(angle_of(cell).ok_or_else(|| bad("an angle"))?.rem_euclid(360.0)),
                Col::Projection => row.projection_mm = Some(units.parse(cell).ok_or_else(|| bad("a length"))?),
                Col::Inside => row.inside_mm = Some(units.parse(cell).ok_or_else(|| bad("a length"))?),
                Col::Service => row.service = Some(cell.clone()),
                Col::Radius => row.radius_mm = Some(units.parse(cell).ok_or_else(|| bad("a length"))?.abs()),
                Col::Skip => {}
            }
        }
        if row.mark.is_empty() && row.size.is_none() {
            continue;
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err("no rows with a mark or a size".into());
    }
    Ok(rows)
}

/// Where elevation `z` is: a shell course (cylinder or cone) there, else the head at that end.
fn host_at(r: &Resolved, z: f64) -> Option<(String, bool)> {
    let shell = |s: &Station| s.takes() == Some(Seat::Shell);
    let head = |s: &Station| s.takes() == Some(Seat::Head);
    if let Some(s) = r.stations.iter().find(|s| shell(s) && s.z_from - 1e-6 <= z && z <= s.z_to + 1e-6) {
        return Some((s.id.clone(), false));
    }
    if let Some(s) = r.stations.iter().find(|s| head(s) && s.z_from - 1e-6 <= z && z <= s.z_to + 1e-6) {
        return Some((s.id.clone(), true));
    }
    let heads: Vec<_> = r.stations.iter().filter(|s| head(s)).collect();
    let lo = r.stations.iter().filter(|s| shell(s)).map(|s| s.z_from).fold(f64::INFINITY, f64::min);
    let end = if z < lo { heads.first() } else { heads.last() };
    end.map(|s| (s.id.clone(), true))
}

/// The flange a rating asks for: a class of ASME, or a PN of EN 1092-1.
fn new_flange(nps: &str, rating: u32, pn: bool) -> Value {
    let mut f = edits::default_flange(nps, rating);
    if pn {
        f["standard"] = json!("EN1092-1");
    }
    f
}

/// The `vessel.set` patch that makes `rows` nozzles: new marks are added, known ones updated.
pub fn paste_action(doc: &VesselDoc, r: &Resolved, rows: &[Row]) -> Result<Action, String> {
    let mut ops = Vec::new();
    let mut taken: Vec<String> = doc.elements.iter().map(|e| e.id.clone()).chain(doc.attachments.iter().map(|a| a.id.clone())).collect();
    for row in rows {
        let known = doc
            .attachments
            .iter()
            .position(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }) && !row.mark.is_empty() && tree::mark(a).eq_ignore_ascii_case(&row.mark));
        if let Some(i) = known {
            let a = &doc.attachments[i];
            let at = |field: &[&str]| {
                let j = i.to_string();
                let mut segs = vec!["attachments", j.as_str()];
                segs.extend_from_slice(field);
                edits::pointer(&segs)
            };
            let mut set = |field: &[&str], v: Value| ops.push(json!({"op": "add", "path": at(field), "value": v}));
            if let Some(nps) = &row.size {
                set(&["nps"], json!(nps));
                if let Some(mm) = edits::projection_for_size(a, nps) {
                    set(&["projection", "mm"], json!(mm));
                }
            }
            if let (Some(c), AttachmentKind::Nozzle { flange, nps, fitting: None, .. }) = (row.class, &a.kind) {
                match flange {
                    // A PN goes with EN 1092-1, a class with ASME.
                    Some(f) if row.pn != (f.standard == FlangeStandard::En1092_1) => {
                        set(&["flange"], new_flange(row.size.as_deref().unwrap_or(nps), c, row.pn));
                    }
                    Some(_) => set(&["flange", "class"], json!(c)),
                    None => set(&["flange"], new_flange(row.size.as_deref().unwrap_or(nps), c, row.pn)),
                }
            }
            let on_head = r.station(&a.host).and_then(Station::takes) == Some(Seat::Head);
            match row.elevation_mm.and_then(|z| host_at(r, z).map(|h| (z, h))) {
                // Onto (or along) the shell: radial there, unless it already has a shell frame.
                Some((z, (host, false))) => {
                    set(&["host"], json!(host));
                    set(&["axial"], json!({"ref": "datum", "mm": z}));
                    if on_head {
                        set(&["frame"], json!({"type": "radial"}));
                    }
                }
                // Onto a head: parallel to the axis at the given radius (or where it is).
                Some((_, (host, true))) if host != a.host || !on_head || row.radius_mm.is_some() => {
                    set(&["host"], json!(host));
                    set(&["axial"], json!({"ref": "host_from", "mm": 0.0}));
                    set(&["frame"], json!({"type": "parallel_to_axis", "radius_mm": row.radius_mm.unwrap_or(0.0)}));
                }
                _ => {
                    if let (Some(rad), true) = (row.radius_mm, on_head) {
                        set(&["frame"], json!({"type": "parallel_to_axis", "radius_mm": rad}));
                    }
                }
            }
            if let Some(ang) = row.angle_deg {
                set(&["angle_deg"], json!(ang));
            }
            if let Some(p) = row.projection_mm {
                set(&["projection", "mm"], json!(p));
            }
            if let Some(p) = row.inside_mm {
                set(&["inside_projection_mm"], json!(p));
            }
            if let Some(s) = &row.service {
                set(&["service"], json!(s));
            }
            if row.weld_end {
                ops.extend(edits::weld_end_ops(a, &i.to_string()));
            } else if row.class.is_some() && matches!(a.kind, AttachmentKind::Nozzle { weld_prep: Some(_), .. }) {
                // (its end has a flange now)
                ops.push(json!({"op": "remove", "path": at(&["weld_prep"])}));
            }
            continue;
        }
        let z =
            row.elevation_mm.ok_or_else(|| format!("{}: a new nozzle needs an elevation", if row.mark.is_empty() { "a row" } else { &row.mark }))?;
        let (host, on_head) = host_at(r, z).ok_or("the vessel has no shell or head to put it on")?;
        let id = if !row.mark.is_empty()
            && !taken.iter().any(|t| t.eq_ignore_ascii_case(&row.mark))
            && row.mark.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            row.mark.clone()
        } else {
            (1..10_000).map(|k| format!("N{k}")).find(|id| !taken.contains(id)).ok_or("no free id")?
        };
        taken.push(id.clone());
        let nps = row.size.clone().unwrap_or_else(|| "2".into());
        let mut a = json!({
            "id": id, "kind": "nozzle", "host": host, "angle_deg": row.angle_deg.unwrap_or(0.0),
            "nps": nps, "schedule": "STD",
            "flange": if row.weld_end { Value::Null } else { new_flange(&nps, row.class.unwrap_or(150), row.pn) },
            "projection": {"from": "od", "mm": row.projection_mm.unwrap_or_else(|| default_projection_mm(&nps))},
        });
        if row.weld_end {
            a["weld_prep"] = edits::default_weld_prep();
        }
        if on_head {
            a["axial"] = json!({"ref": "host_from", "mm": 0.0});
            a["frame"] = json!({"type": "parallel_to_axis", "radius_mm": row.radius_mm.unwrap_or(0.0)});
        } else {
            a["axial"] = json!({"ref": "datum", "mm": z});
        }
        if let Some(p) = row.inside_mm {
            a["inside_projection_mm"] = json!(p);
        }
        if !row.mark.is_empty() {
            a["mark"] = json!(row.mark);
        }
        if let Some(s) = &row.service {
            a["service"] = json!(s);
        }
        ops.push(json!({"op": "add", "path": "/attachments/-", "value": a}));
    }
    Ok(Action::set(ops))
}

pub fn show(p: &mut VesselPanel, app: &mut SolveApp, ui: &mut egui::Ui) {
    let _ = app;
    let t = Tokens::get();
    let Some(doc) = p.doc.clone() else {
        ui.label("The design has no vessel.");
        return;
    };
    let Some(r) = p.resolved().cloned() else { return };
    let units = p.units;
    // A paste with nothing focused lands in the paste box: taken from the window's input before
    // upstream's clipboard shortcuts (v0.55) consume it, or still in this pass's events.
    let taken = p.schedule.taken.take();
    if let Some(text) = taken.or_else(|| {
        (!ui.ctx().egui_wants_keyboard_input())
            .then(|| ui.ctx().input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(s) = e { Some(s.clone()) } else { None })))
            .flatten()
    }) {
        p.schedule.pasted = text;
        p.schedule.show_paste = true;
    }
    ui.horizontal_wrapped(|ui| {
        if button(ui, "Paste from a spreadsheet…", "Copy the nozzle table in Excel and paste it here (Ctrl+V)", "schedule:paste") {
            p.schedule.show_paste = !p.schedule.show_paste;
        }
        if button(ui, "Renumber", "vessel.renumber: N1, N2, … by elevation (manways M1, …)", "schedule:renumber") {
            p.queue(Some(Action { id: "vessel.renumber", params: json!({}) }));
        }
    });
    if p.schedule.show_paste {
        paste_box(p, ui, &doc, &r);
        ui.separator();
    }
    let nozzles: Vec<_> = doc.attachments.iter().filter(|a| matches!(a.kind, AttachmentKind::Nozzle { .. })).cloned().collect();
    if nozzles.is_empty() {
        ui.label(RichText::new("No nozzles yet: place them on the view (N) or paste the datasheet's table.").color(t.text_dim));
        return;
    }
    let mut nozzles = nozzles;
    nozzles.sort_by(|a, b| view3d::elevation(&r, a).total_cmp(&view3d::elevation(&r, b)));
    egui::ScrollArea::horizontal().id_salt("triya_schedule_h").show(ui, |ui| {
        egui::Grid::new("triya_schedule").striped(true).num_columns(9).spacing(egui::vec2(6.0, 3.0)).show(ui, |ui| {
            for h in [
                "Mark",
                "Size",
                "Class",
                &format!("Elev. ({})", units.suffix()),
                "Angle°",
                &format!("Proj. ({})", units.suffix()),
                &format!("Inside ({})", units.suffix()),
                "Service",
                "On",
            ] {
                ui.label(RichText::new(h).strong().size(11.0));
            }
            ui.end_row();
            for a in &nozzles {
                row(p, ui, &doc, &r, a);
                ui.end_row();
            }
        });
    });
}

fn row(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, r: &Resolved, a: &triya_vessel::model::Attachment) {
    let AttachmentKind::Nozzle { nps, flange, projection, inside_projection_mm, attach, service, fitting, .. } = &a.kind else { return };
    let key = |c: &str| format!("sched:{}:{c}", a.id);
    let selected = p.selected_attachment.as_deref() == Some(a.id.as_str());
    if let Some(m) = p.text_field(ui, &key("mark"), tree::mark(a), "mark", 44.0) {
        let v = (!m.trim().is_empty()).then(|| json!(m.trim()));
        let act = edits::attachment_field(doc, &a.id, &["mark"], v);
        p.queue(act);
    }
    if let Some(n) = p.text_field(ui, &key("nps"), nps, "NPS", 40.0) {
        match size_of(&n) {
            Some(n) => {
                // A coupling's or outlet's length is its size's.
                let act = match (fitting, p.tables.clone()) {
                    (Some(_), Some(tables)) => edits::nozzle_change(doc, r, &tables, &a.id, |m| {
                        m.insert("nps".into(), json!(n));
                    }),
                    _ => edits::nozzle_size(doc, &a.id, &n),
                };
                p.queue(act);
            }
            None => p.error = Some(format!("`{}` is not a size", n.trim())),
        }
    }
    match flange {
        Some(f) => {
            if let Some(Some(c)) = p.num_field(ui, &key("class"), Some(f64::from(f.class)), "150", 40.0) {
                p.queue(edits::attachment_field(doc, &a.id, &["flange", "class"], Some(json!(c.round() as u32))));
            }
        }
        None if fitting.is_some() => {
            ui.label("—");
        }
        None => {
            if ui.small_button("Weld end").on_hover_text("No flange. Click to give it a class 150 flange").clicked() {
                p.queue(edits::add_flange(doc, &a.id, edits::default_flange(nps, 150)));
            }
        }
    }
    if doc.parent_nozzle(a).is_some() {
        // On another nozzle: how far along it.
        if let Some(Some(z)) = p.len_field(ui, &key("elev"), Some(a.axial.mm), "", 60.0) {
            p.queue(edits::attachment_field(doc, &a.id, &["axial", "mm"], Some(json!(z))));
        }
    } else if let Some(Some(z)) = p.len_field(ui, &key("elev"), Some(view3d::elevation(r, a)), "", 60.0) {
        p.queue(Some(Action { id: "vessel.move", params: json!({"ids": a.id, "to": {"axial_mm": z}}) }));
    }
    if let Some(Some(ang)) = p.num_field(ui, &key("angle"), Some(a.angle_deg), "0", 44.0) {
        p.queue(Some(Action { id: "vessel.move", params: json!({"ids": a.id, "to": {"angle_deg": ang.rem_euclid(360.0)}}) }));
    }
    if let Some(Some(pr)) = p.len_field(ui, &key("proj"), Some(projection.mm), "", 52.0) {
        p.queue(edits::attachment_field(doc, &a.id, &["projection", "mm"], Some(json!(pr))));
    }
    if *attach == NozzleAttach::SetOn {
        ui.label("—").on_hover_text("A set-on pipe stops at the outside of the wall");
    } else if let Some(Some(x)) = p.len_field(ui, &key("inside"), Some(*inside_projection_mm), "0", 52.0) {
        p.queue(edits::attachment_field(doc, &a.id, &["inside_projection_mm"], Some(json!(x))));
    }
    if let Some(s) = p.text_field(ui, &key("service"), service.as_deref().unwrap_or(""), "service", 90.0) {
        let v = (!s.trim().is_empty()).then(|| json!(s.trim()));
        p.queue(edits::attachment_field(doc, &a.id, &["service"], v));
    }
    let host = doc.element(&a.host).and_then(|e| e.mark.clone()).unwrap_or_else(|| a.host.clone());
    let r = ui.selectable_label(selected, host).on_hover_text("Select this nozzle");
    publish(&format!("schedule:{}", a.id), r.rect);
    if r.clicked() {
        p.select_attachment(&a.id);
        p.page = super::Page::Schedule;
    }
}

fn paste_box(p: &mut VesselPanel, ui: &mut egui::Ui, doc: &VesselDoc, r: &Resolved) {
    let t = Tokens::get();
    ui.label(
        RichText::new("Paste the rows (with or without their header). Columns: Mark, Size, Class, Elevation, Orientation, Projection, Service (and Radius, for a nozzle on a head).")
            .color(t.text_dim)
            .size(11.0),
    );
    let resp = ui.add(
        egui::TextEdit::multiline(&mut p.schedule.pasted)
            .desired_rows(4)
            .desired_width(f32::INFINITY)
            .code_editor()
            .hint_text("N1\t6\t150\t2500\t90\t200\tInlet"),
    );
    publish("schedule:paste_box", resp.rect);
    let parsed = parse(&p.schedule.pasted, p.units);
    match &parsed {
        Ok(rows) => {
            let known = rows
                .iter()
                .filter(|row| doc.attachments.iter().any(|a| !row.mark.is_empty() && tree::mark(a).eq_ignore_ascii_case(&row.mark)))
                .count();
            ui.label(RichText::new(format!("{} rows: {} new, {} to update", rows.len(), rows.len() - known, known)).color(t.text_dim).size(11.0));
        }
        Err(e) if !p.schedule.pasted.trim().is_empty() => {
            ui.label(RichText::new(e).color(t.warning).size(11.0));
        }
        Err(_) => {}
    }
    ui.horizontal(|ui| {
        let ok = parsed.is_ok();
        let r2 = ui.add_enabled(ok, egui::Button::new("Add to the vessel"));
        publish("schedule:apply", r2.rect);
        if r2.clicked()
            && let Ok(rows) = &parsed
        {
            match paste_action(doc, r, rows) {
                // A row the tables have no nozzle for keeps the whole paste out, and in the box to mend.
                Ok(a) if let Some(why) = p.tables.as_deref().and_then(|t| edits::refusal(doc, t, &a)) => p.error = Some(why),
                Ok(a) => {
                    p.queue(Some(a));
                    p.schedule.pasted.clear();
                    p.schedule.show_paste = false;
                }
                Err(e) => p.error = Some(e),
            }
        }
        if ui.button("Cancel").clicked() {
            p.schedule.pasted.clear();
            p.schedule.show_paste = false;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use triya_vessel::model::LengthUnit;

    #[test]
    fn sizes_and_classes_read_as_datasheets_write_them() {
        assert_eq!(size_of("6\"").as_deref(), Some("6"));
        assert_eq!(size_of("NPS 1 1/2").as_deref(), Some("1-1/2"));
        assert_eq!(size_of("DN150").as_deref(), Some("6"));
        assert_eq!(size_of("DN 600").as_deref(), Some("24"));
        assert_eq!(size_of("big"), None);
        assert_eq!(class_of("Cl 300"), Some(300));
        assert_eq!(class_of("600#"), Some(600));
        assert_eq!(class_of("123"), None);
        assert_eq!((class_of("PN 150"), pn_of("PN 16"), pn_of("pn40"), pn_of("16")), (None, Some(16), Some(40), None));
    }

    #[test]
    fn a_pasted_table_maps_its_header() {
        let text = "Nozzle\tService\tSize\tRating\tElevation\tOrientation\n N1 \tInlet\t6\"\t300#\t2500\t90°\nN5\tDrain\t2\t150\t-200\t180\n";
        let rows = parse(text, Units(LengthUnit::Mm)).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            Row {
                mark: "N1".into(),
                size: Some("6".into()),
                class: Some(300),
                pn: false,
                weld_end: false,
                elevation_mm: Some(2500.0),
                angle_deg: Some(90.0),
                projection_mm: None,
                inside_mm: None,
                service: Some("Inlet".into()),
                radius_mm: None,
            }
        );
        // No header: the default column order; inches.
        let rows = parse("N7,4,150,100,45,8", Units(LengthUnit::Inch)).unwrap();
        assert!((rows[0].elevation_mm.unwrap() - 2540.0).abs() < 1e-9);
        assert!((rows[0].projection_mm.unwrap() - 203.2).abs() < 1e-9);
        assert!(parse("N1\tsix", Units(LengthUnit::Mm)).is_err());
    }

    #[test]
    fn pasted_rows_become_nozzles_in_one_patch() {
        let doc = triya_vessel::place::template("vertical-skirt").unwrap().unwrap();
        let r = triya_vessel::eval::resolve(&doc).unwrap();
        let tl = r.tl_to_tl().unwrap();
        let rows =
            parse(&format!("Mark\tSize\tElevation\tOrientation\nN1\t8\t\t45\nN9\t3\t1200\t135\nN10\t2\t{}\t0\n", tl + 300.0), Units(LengthUnit::Mm))
                .unwrap();
        let a = paste_action(&doc, &r, &rows).unwrap();
        assert_eq!(a.id, "vessel.set");
        let ops = a.params["patch"].as_array().unwrap();
        // N1 known: size and angle; N9 and N10 added.
        assert_eq!(ops.iter().filter(|o| o["path"] == "/attachments/-").count(), 2);
        let mut v = doc.to_value().unwrap();
        v = triya_vessel::patch::apply(&v, &a.params["patch"]).unwrap();
        let out = VesselDoc::from_value_migrating(&v).unwrap().0;
        out.validate().unwrap();
        let n9 = out.attachments.iter().find(|a| a.id == "N9").unwrap();
        assert_eq!(n9.host, "E2");
        let n10 = out.attachments.iter().find(|a| a.id == "N10").unwrap();
        assert_eq!(n10.host, "E3", "above the top TL: the top head");
        let n1 = out.attachments.iter().find(|a| a.id == "N1").unwrap();
        assert!(matches!(&n1.kind, AttachmentKind::Nozzle { nps, .. } if nps == "8"));
        assert_eq!(n1.angle_deg, 45.0);
    }
}
