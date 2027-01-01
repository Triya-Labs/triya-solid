// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The material library (`data/materials.json`): the names of common ASME Section II materials by
//! product form, what the other parts of a vessel are usually made of when only its plate is
//! named, and the ready sets a person picks from. Names and typical densities only: no strength,
//! no allowable stress, nothing to calculate with.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{Result, StdlibError, Verified};

const MATERIALS_JSON: &str = include_str!("../data/materials.json");

/// The product form a part is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Plate,
    Pipe,
    Tube,
    Forging,
    Fitting,
    Casting,
    Bar,
    Bolting,
    Nut,
    /// Supports and other parts that hold no pressure (picked from the plates and bars).
    Structural,
}

impl Form {
    /// The forms the library lists, in the order a person reads them.
    pub const LISTED: [Form; 9] =
        [Form::Plate, Form::Pipe, Form::Tube, Form::Forging, Form::Fitting, Form::Casting, Form::Bar, Form::Bolting, Form::Nut];
    /// The forms a vessel has a material for beside its plate.
    pub const OTHERS: [Form; 7] = [Form::Pipe, Form::Forging, Form::Fitting, Form::Bolting, Form::Nut, Form::Tube, Form::Structural];

    /// The key the JSON uses.
    pub fn code(self) -> &'static str {
        match self {
            Form::Plate => "plate",
            Form::Pipe => "pipe",
            Form::Tube => "tube",
            Form::Forging => "forging",
            Form::Fitting => "fitting",
            Form::Casting => "casting",
            Form::Bar => "bar",
            Form::Bolting => "bolting",
            Form::Nut => "nut",
            Form::Structural => "structural",
        }
    }
}

/// The names of one specification that share a form, a family and a density.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialRow {
    pub form: Form,
    /// `Carbon steel`, `Stainless steel`, … (rows of a family stand together in each form).
    pub family: String,
    /// `SA-516`.
    pub spec: String,
    #[serde(default)]
    pub note: String,
    /// As they are written on a drawing: `SA-516 Gr.70`.
    pub names: Vec<String>,
    /// Typical; none: steel.
    #[serde(default)]
    pub density_kg_m3: Option<f64>,
    pub source: Vec<String>,
    pub verified: Verified,
}

/// What the parts of other forms are usually made of beside `plates` (whole names, or a
/// specification for all its grades).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Companions {
    pub plates: Vec<String>,
    #[serde(flatten)]
    pub forms: BTreeMap<String, String>,
}

/// A ready choice for a whole vessel; a form it does not name takes the plate's companion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialSet {
    pub name: String,
    pub plate: String,
    #[serde(flatten)]
    pub forms: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub source: String,
    pub note: String,
    pub rows: Vec<MaterialRow>,
    pub companions: Vec<Companions>,
    pub sets: Vec<MaterialSet>,
}

/// A name without what people write differently: `SA-516 Gr. 70`, `A516 Grade 70` and `SA516-70`
/// are all `516|70`. The specification's letter is kept apart (A and B numbers overlap).
fn key(name: &str) -> Option<(char, String, String)> {
    let up = name.trim().to_ascii_uppercase();
    let rest = up.strip_prefix("ASME").or_else(|| up.strip_prefix("ASTM")).unwrap_or(&up).trim_start();
    let rest = rest.strip_prefix('S').unwrap_or(rest);
    let letter = rest.chars().next().filter(|c| matches!(c, 'A' | 'B'))?;
    let rest = rest[1..].trim_start_matches([' ', '-', '.']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 2 || digits.len() > 4 {
        return None;
    }
    let mut grade = String::new();
    for word in rest[digits.len()..].split(|c: char| c.is_whitespace() || matches!(c, '-' | '.' | ',' | '(' | ')')) {
        let word = ["GRADE", "GR", "TYPE", "CLASS", "CL", "UNS"].iter().find_map(|w| word.strip_prefix(w)).unwrap_or(word);
        grade.push_str(word);
        if !word.is_empty() {
            grade.push(' ');
        }
    }
    Some((letter, digits, grade.trim_end().to_string()))
}

impl Library {
    /// The shipped library (an empty one if the file could not be read, which a test rules out).
    pub fn get() -> &'static Library {
        static LIB: OnceLock<Library> = OnceLock::new();
        LIB.get_or_init(|| Library::parse(MATERIALS_JSON).unwrap_or_default())
    }

    /// A library from its JSON text, its rows and its references checked.
    pub fn parse(text: &str) -> Result<Library> {
        let bad = |msg: String| StdlibError::Table { table: "materials".into(), msg };
        let lib: Library = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        for r in &lib.rows {
            if r.names.is_empty() || r.names.iter().any(|n| !n.starts_with(&r.spec)) {
                return Err(bad(format!("{}: its names must start with the specification", r.spec)));
            }
            if r.density_kg_m3.is_some_and(|d| !(1000.0..=25_000.0).contains(&d)) {
                return Err(bad(format!("{}: a density out of range", r.spec)));
            }
            if r.source.iter().all(|s| s.trim().is_empty()) || !matches!(r.verified, Verified::TwoSource | Verified::SingleSource) {
                return Err(bad(format!("{}: no source", r.spec)));
            }
        }
        let known = |form: Form, name: &str| {
            let ok = |f: Form| lib.rows.iter().any(|r| r.form == f && r.names.iter().any(|n| n == name));
            if form == Form::Structural { ok(Form::Plate) || ok(Form::Bar) } else { ok(form) }
        };
        let maps = lib.companions.iter().map(|c| &c.forms).chain(lib.sets.iter().map(|s| &s.forms));
        for (form, name) in maps.flatten() {
            let f = Form::OTHERS.into_iter().find(|f| f.code() == form).ok_or_else(|| bad(format!("`{form}` is no form")))?;
            if !known(f, name) {
                return Err(bad(format!("`{name}` is not in the list as {form}")));
            }
        }
        if let Some(s) = lib.sets.iter().find(|s| !known(Form::Plate, &s.plate)) {
            return Err(bad(format!("`{}` is not in the list as plate", s.plate)));
        }
        Ok(lib)
    }

    /// The row that has `name`, however its grade is written.
    pub fn row(&self, name: &str) -> Option<&MaterialRow> {
        let exact = self.rows.iter().find(|r| r.names.iter().any(|n| n.eq_ignore_ascii_case(name.trim())));
        exact.or_else(|| {
            let k = key(name)?;
            self.rows.iter().find(|r| r.names.iter().any(|n| key(n).as_ref() == Some(&k)))
        })
    }

    /// Whether `name` is listed in `form`.
    pub fn is_in(&self, name: &str, form: Form) -> bool {
        let Some(k) = key(name) else { return false };
        let ok = |f: Form| self.rows.iter().any(|r| r.form == f && r.names.iter().any(|n| key(n).as_ref() == Some(&k)));
        if form == Form::Structural { ok(Form::Plate) || ok(Form::Bar) } else { ok(form) }
    }

    /// The material of `form` that usually goes with `name`, itself of any form: the fitting
    /// beside `SA-106 Gr.B` is `SA-234 WPB`.
    pub fn beside(&self, name: &str, form: Form) -> Option<&str> {
        if let Some(c) = self.companion(name, form) {
            return Some(c);
        }
        let k = key(name)?;
        let hit = self.companions.iter().find(|c| c.forms.values().any(|v| key(v).as_ref() == Some(&k)))?;
        if form == Form::Plate {
            // (an entry may stand for all grades of its plates: then none is the one)
            return hit.plates.first().filter(|p| self.is_in(p, Form::Plate)).map(String::as_str);
        }
        hit.forms.get(form.code()).map(String::as_str)
    }

    /// What a part of `form` is usually made of on a vessel of `plate`; `None` where the plate is
    /// not in the library or nothing usual goes with it.
    pub fn companion(&self, plate: &str, form: Form) -> Option<&str> {
        let (letter, spec, grade) = key(plate)?;
        // The longest entry wins: `SA-240 304L` before a whole specification.
        let hit = self
            .companions
            .iter()
            .flat_map(|c| c.plates.iter().filter_map(move |p| Some((c, key(p)?))))
            .filter(|(_, (l, s, g))| *l == letter && *s == spec && (g.is_empty() || *g == grade || grade.starts_with(&format!("{g} "))))
            .max_by_key(|(_, (_, _, g))| g.len())?;
        hit.0.forms.get(form.code()).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        Library::parse(MATERIALS_JSON).unwrap()
    }

    #[test]
    fn the_shipped_library_reads_and_covers_every_form() {
        let lib = lib();
        assert_eq!(&lib, Library::get());
        for f in Form::LISTED {
            assert!(lib.rows.iter().filter(|r| r.form == f).count() >= 4, "{f:?}");
        }
        for name in ["SA-516 Gr.70", "SA-106 Gr.B", "SA-105", "SA-240 316L", "SA-179", "SA-193 Gr.B7", "SA-194 Gr.2H", "SB-265 Gr.2", "SA-182 F316L"]
        {
            assert!(lib.row(name).is_some(), "{name}");
        }
        // No name stands twice in one form.
        for f in Form::LISTED {
            let mut names: Vec<&str> = lib.rows.iter().filter(|r| r.form == f).flat_map(|r| r.names.iter().map(String::as_str)).collect();
            let all = names.len();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), all, "{f:?}");
        }
    }

    #[test]
    fn a_name_is_found_however_it_is_written() {
        let lib = lib();
        for n in ["SA-516 Gr.70", "SA516 Gr 70", "sa-516 grade 70", "A516-70", "SA-516 70", "ASME SA-516 Gr. 70"] {
            assert_eq!(lib.row(n).map(|r| r.spec.as_str()), Some("SA-516"), "{n}");
            assert_eq!(lib.companion(n, Form::Forging), Some("SA-105"), "{n}");
        }
        assert_eq!(lib.companion("SA-240 Type 316L", Form::Pipe), Some("SA-312 TP316L"));
        assert_eq!(lib.companion("SA-240 304", Form::Pipe), Some("SA-312 TP304"));
        assert_eq!(lib.companion("SA-387 Gr.11 Cl.1", Form::Tube), Some("SA-213 T11"));
        assert_eq!(lib.companion("SA-240 UNS S32205", Form::Forging), Some("SA-182 F60"));
        assert_eq!(lib.companion("SB-265 Gr.2", Form::Tube), Some("SB-338 Gr.2"));
        assert_eq!(lib.beside("SA-106 B", Form::Fitting), Some("SA-234 WPB"));
        assert_eq!(lib.beside("SA-182 F316L", Form::Pipe), Some("SA-312 TP316L"));
        assert_eq!(lib.beside("SA-312 TP316L", Form::Plate), Some("SA-240 316L"));
        assert_eq!(lib.beside("SA-105", Form::Plate), None);
        assert!(lib.is_in("SA-106 Grade B", Form::Pipe) && !lib.is_in("SA-106 Grade B", Form::Forging));
        for n in ["", "S", "é", "SA-", "SA-5", "P265GH", "mild steel", "SA-99999999999 X", "ＳＡ-516"] {
            assert_eq!(lib.companion(n, Form::Pipe), None, "{n}");
            assert!(lib.row(n).is_none(), "{n}");
        }
    }

    #[test]
    fn a_wrong_library_is_refused() {
        let good = r#"{"source":"s","note":"","rows":[{"form":"plate","family":"F","spec":"SA-36","names":["SA-36"],"source":["x"],"verified":"single-source"}],"companions":[],"sets":[]}"#;
        assert!(Library::parse(good).is_ok());
        for (a, b) in [
            (r#""names":["SA-36"]"#, r#""names":[]"#),
            (r#""names":["SA-36"]"#, r#""names":["X"]"#),
            (r#""source":["x"]"#, r#""source":[]"#),
            (r#""companions":[]"#, r#""companions":[{"plates":["SA-36"],"pipe":"SA-106 Gr.B"}]"#),
            (r#""sets":[]"#, r#""sets":[{"name":"n","plate":"SA-1"}]"#),
        ] {
            assert!(Library::parse(&good.replace(a, b)).is_err(), "{b}");
        }
    }
}
