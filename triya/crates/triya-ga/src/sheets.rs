// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The set's sheets after the GA and the nozzle orientation (Plan-2 F2): the setting plan, the
//! exchanger's tubesheet layout, baffles and bundle, and the nozzle and support details.
//!
//! Each sheet is made once and found again by its role in the drawing's registry, like F1's. A
//! sheet the user deleted is not made again; a sheet the set no longer has (the user left it out
//! of `sheets`, or the design no longer needs it) is deleted. What Triya draws from the analytic
//! model (the tubesheet, plates and bundle sheets) is data, drawn again by every update; the
//! views of the setting plan and the details are kept where the user puts them, like the GA's.
//! A sheet that fails is left out with a warning: it never fails the GA.

use serde_json::json;
use solidcraft_engine::Session;
use triya_drawing::model::{Sheet, SheetSize};
use triya_drawing::plot::{self, scale_text};

use crate::compose::{Run, SetInput, ensure_sheet, sheets};
use crate::hx_sheets::{self, HxSet};
use crate::layout;
use crate::paper::PaperPlotter;
use crate::set::{self, Planned};

/// Make or update every sheet of the plan after the GA and the orientation.
pub(crate) fn compose_set(s: &mut Session, run: &mut Run, set: &SetInput) -> solidcraft_engine::Result<()> {
    drop_unplanned(s, run, set.plan)?;
    for p in set.plan {
        let done = match p.role.as_str() {
            "setting" => crate::details::setting_plan(s, run, p, set.hx),
            "tubesheet" | "baffles" | "bundle" => match set.hx {
                Some(x) => exchanger_sheet(s, run, p, x),
                None => Ok(()),
            },
            "nozzles" => crate::details::nozzle_details(s, run, p),
            "supports" => crate::details::support_details(s, run, p),
            _ => Ok(()),
        };
        if let Err(e) = done {
            run.warn(format!("{}: {e}", p.name));
        }
    }
    Ok(())
}

/// The roles of Triya's sheets the plan no longer has, and their sheets deleted with what is on
/// them.
fn drop_unplanned(s: &mut Session, run: &mut Run, plan: &[Planned]) -> solidcraft_engine::Result<()> {
    let keep = |key: &str| {
        let base = key.split('.').next().unwrap_or(key);
        matches!(base, "ga" | "cut" | "orientation") || !set::ROLES.contains(&base) || plan.iter().any(|p| p.role == base)
    };
    let gone: Vec<(String, String)> = run.reg.sheets.iter().filter(|(k, _)| !keep(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    let have: Vec<String> = sheets(s).into_iter().map(|(id, _)| id).collect();
    for (key, id) in gone {
        if have.contains(&id) {
            crate::call(s, "drawing.sheet.delete", json!({"sheet": id, "contents": "delete"}))?;
        }
        run.reg.sheets.remove(&key);
        // Its views went with it.
        run.reg.views.retain(|k, _| !k.starts_with(&format!("{key}.")));
    }
    Ok(())
}

/// The sheet of `role` (made when the set first has it), or `None` when the user deleted it.
pub(crate) fn set_sheet(s: &mut Session, run: &mut Run, role: &str, name: &str, size: &str) -> solidcraft_engine::Result<Option<String>> {
    let removed = format!("sheet.{role}");
    if run.reg.removed.contains(&removed) {
        run.report.left_out += 1;
        return Ok(None);
    }
    if let Some(id) = run.reg.sheets.get(role).cloned()
        && !sheets(s).iter().any(|(i, _)| *i == id)
    {
        run.reg.sheets.remove(role);
        run.reg.removed.push(removed);
        run.report.left_out += 1;
        return Ok(None);
    }
    ensure_sheet(s, run, role, size, name).map(Some)
}

/// Plot an analytic sheet's views and tables onto upstream sheet `id`, its scale cell set to the
/// first view's scale.
pub(crate) fn draw_analytic(s: &mut Session, run: &mut Run, id: &str, name: &str, sheet: &Sheet) -> solidcraft_engine::Result<()> {
    if let Some(v) = sheet.views.first() {
        crate::call(s, "drawing.sheet.set", json!({"sheet": id, "title_block_overrides": {"scale": scale_text(v.scale)}}))?;
    }
    let mut p = PaperPlotter::new();
    for v in &sheet.views {
        plot::plot_view(&mut p, v)?;
    }
    for t in &sheet.tables {
        plot::plot_table(&mut p, t)?;
    }
    let made = p.out.draw(s, id, name, id)?;
    run.reg.data.extend(made);
    Ok(())
}

/// The analytic sheet of an exchanger role: the tubesheet layout, the plates or the bundle.
pub fn exchanger_layout(m: &triya_drawing::vessel_views::VesselModel, role: &str, x: &HxSet) -> Option<Sheet> {
    match role {
        "tubesheet" => layout::lay_out(SheetSize::A1, 1.0, &mut |sc| vec![hx_sheets::tubesheet_view(x, sc)], vec![hx_sheets::layout_table(x)]),
        "baffles" => {
            let types = hx_sheets::plate_types(&x.b);
            let mut make =
                |sc: f64| types.iter().enumerate().filter_map(|(n, (marks, p, k))| hx_sheets::plate_view(x, marks, *p, *k, sc, n)).collect();
            layout::lay_out(SheetSize::A1, 1.0, &mut make, vec![hx_sheets::plate_schedule(x)])
        }
        "bundle" => layout::lay_out(SheetSize::A1, 1.0, &mut |sc| vec![hx_sheets::bundle_view(m, x, sc)], vec![hx_sheets::bundle_bom_table(x)]),
        _ => None,
    }
}

fn exchanger_sheet(s: &mut Session, run: &mut Run, p: &Planned, x: &HxSet) -> solidcraft_engine::Result<()> {
    let Some(sheet) = exchanger_layout(run.m, &p.role, x) else {
        run.warn(format!("{}: does not fit an A1 sheet at 1:2000", p.name));
        return Ok(());
    };
    let Some(id) = set_sheet(s, run, &p.role, &p.name, &p.size)? else { return Ok(()) };
    draw_analytic(s, run, &id, &p.name, &sheet)
}
