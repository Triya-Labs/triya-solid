// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! What the GA commands (`triya-ga`'s `vessel.ga.*`) share with this crate: the options a design
//! keeps under [`SHEET_KEY`] and the analytic sheet ([`sheet`]) the GA drawing's layout, rules and
//! tables come from (ADR-0004). Weights come from `vessel.bom`, run as a nested command the way
//! upstream's `selection.delete` runs others.

use serde_json::{Value, json};
use solidcraft_engine::params::bad;
use solidcraft_engine::{EngineError, Session};
use triya_vessel::commands::stored_doc;
use triya_vessel::presets;

use crate::DrawingError;
use crate::ga::{self, GaOptions};
use crate::model::{Sheet, SheetSize, TableKind, TitleBlock, ViewKind};
use crate::vessel_views::VesselModel;

/// The reverse-DNS metadata key the GA sheet's options are kept under.
pub const SHEET_KEY: &str = "in.openengtools.triya.sheet";
/// The largest title block template a design keeps (upstream allows 64 KiB per metadata value).
pub const MAX_TEMPLATE: usize = 48 * 1024;

impl From<DrawingError> for EngineError {
    fn from(e: DrawingError) -> Self {
        match e {
            DrawingError::NotSupportedYet(m) => EngineError::Other(format!("not supported yet: {m}")),
            other => EngineError::Other(other.to_string()),
        }
    }
}

/// The options the design keeps (defaults when there are none or someone broke them).
pub fn stored_options(s: &Session) -> GaOptions {
    s.doc.metadata.get(SHEET_KEY).and_then(|v| v.get("options")).and_then(|o| serde_json::from_value(o.clone()).ok()).unwrap_or_default()
}

fn view_kind(v: &str) -> Option<ViewKind> {
    Some(match v {
        "elevation" => ViewKind::Elevation,
        "plan" => ViewKind::Plan,
        "section" => ViewKind::Section,
        _ => return None,
    })
}

fn table_kind(v: &str) -> Option<TableKind> {
    Some(match v {
        "design_data" => TableKind::DesignData,
        "nozzle_schedule" => TableKind::NozzleSchedule,
        "bom" => TableKind::Bom,
        "notes" => TableKind::Notes,
        "revisions" => TableKind::Revisions,
        _ => return None,
    })
}

/// A list of distinct kinds named by strings (at most 16 entries).
fn kinds<T: PartialEq>(cmd: &str, key: &str, v: &Value, parse: fn(&str) -> Option<T>) -> solidcraft_engine::Result<Vec<T>> {
    let list = v.as_array().ok_or_else(|| bad(cmd, format!("`{key}` is a list of names")))?;
    if list.len() > 16 {
        return Err(bad(cmd, format!("`{key}` has too many entries")));
    }
    let mut out = Vec::new();
    for x in list {
        let k = x.as_str().and_then(parse).ok_or_else(|| bad(cmd, format!("`{key}`: unknown entry {x}")))?;
        if !out.contains(&k) {
            out.push(k);
        }
    }
    Ok(out)
}

/// The scale's denominator: `25`, `"1:25"` or `"25"`.
fn scale_denominator(v: &Value) -> Option<f64> {
    let d = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(t) => {
            let t = t.trim();
            let t = t.strip_prefix("1:").unwrap_or(t);
            t.trim().parse::<f64>().ok()?
        }
        _ => return None,
    };
    (d.is_finite() && (1.0..=1000.0).contains(&d)).then_some(d)
}

/// `p` laid over `base`.
pub fn options_from(cmd: &str, base: GaOptions, p: &Value) -> solidcraft_engine::Result<GaOptions> {
    let mut o = base;
    if p.is_null() {
        return Ok(o);
    }
    if !p.is_object() {
        return Err(bad(cmd, "parameters must be an object"));
    }
    if let Some(v) = p.get("size").filter(|v| !v.is_null()) {
        o.size = v.as_str().and_then(SheetSize::parse).ok_or_else(|| bad(cmd, "`size` is A0, A1, A2, A3 or A4"))?;
    }
    if let Some(v) = p.get("views").filter(|v| !v.is_null()) {
        o.views = kinds(cmd, "views", v, view_kind)?;
        if o.views.is_empty() {
            return Err(bad(cmd, "`views` names at least one of elevation, plan, section"));
        }
    }
    if let Some(v) = p.get("tables").filter(|v| !v.is_null()) {
        o.tables = kinds(cmd, "tables", v, table_kind)?;
    }
    if let Some(v) = p.get("scale") {
        o.scale = match v {
            Value::Null => None,
            v => Some(1.0 / scale_denominator(v).ok_or_else(|| bad(cmd, "`scale` is a denominator from 1 to 1000 (25 or \"1:25\")"))?),
        };
    }
    if let Some(v) = p.get("template").filter(|v| !v.is_null()) {
        let t = v.as_str().ok_or_else(|| bad(cmd, "`template` is SVG text"))?;
        if t.len() > MAX_TEMPLATE {
            return Err(bad(cmd, format!("`template` is larger than {} KiB", MAX_TEMPLATE / 1024)));
        }
        if !t.trim().is_empty() {
            crate::template::Template::parse(t).map_err(|e| bad(cmd, format!("`template`: {e}")))?;
        }
        o.template = t.to_string();
    }
    if let Some(v) = p.get("title_block") {
        o.title_block = match v {
            Value::Null => None,
            v => Some(serde_json::from_value::<TitleBlock>(v.clone()).map_err(|e| bad(cmd, format!("`title_block`: {e}")))?),
        };
    }
    Ok(o)
}

/// The GA sheet of the design's vessel with `opts`, and what to warn about.
pub fn sheet(s: &mut Session, opts: &GaOptions) -> solidcraft_engine::Result<(Sheet, Vec<String>)> {
    sheet_with(s, opts, |_| Vec::new())
}

/// [`sheet`] with the extra tables `extra` makes from the vessel model (`triya-ga`'s drawing list
/// and TEMA data, Plan-2 F2).
pub fn sheet_with(
    s: &mut Session,
    opts: &GaOptions,
    extra: impl FnOnce(&VesselModel) -> Vec<crate::model::Table>,
) -> solidcraft_engine::Result<(Sheet, Vec<String>)> {
    let doc = stored_doc(s)?;
    let tables = presets::tables(s)?;
    let m = VesselModel::new(&doc, tables, presets::private_support_tables(s))?;
    let mut warnings = m.warnings.clone();
    let bom = if opts.tables.contains(&TableKind::Bom) || opts.tables.contains(&TableKind::DesignData) {
        match bom(s) {
            Ok(b) => {
                warnings.extend(b.get("warnings").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string));
                Some(b)
            }
            Err(e) => {
                warnings.push(format!("no BOM on the sheet: {e}"));
                None
            }
        }
    } else {
        None
    };
    let sheet = ga::general_arrangement_with(&m, bom.as_ref(), opts, extra(&m))?;
    Ok((sheet, warnings))
}

/// `vessel.bom`, run inside this command.
fn bom(s: &mut Session) -> solidcraft_engine::Result<Value> {
    let spec = solidcraft_engine::find_command("vessel.bom").ok_or_else(|| EngineError::Other("vessel.bom is not registered".into()))?;
    (spec.enabled)(s).map_err(|e| EngineError::Other(format!("vessel.bom: {e}")))?;
    (spec.run)(s, &json!({}))
}
