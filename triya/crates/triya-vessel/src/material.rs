// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! What each part of the vessel is made of, for the bill of materials, the take-off, the weights
//! and the panels' hints: the material written on the part, else the vessel's material of the
//! part's product form (`global.materials`), else what usually goes with the vessel's plate
//! (`triya_stdlib::material`). A plate the library does not know (`P265GH`) stands for every form
//! but bolting, as before the library. Names only: nothing here says a material is allowed.

pub use triya_stdlib::material::{Form, Library};

use crate::bom::Stock;
use crate::model::{Attachment, AttachmentKind, Element, ElementKind, FormMaterials, Global, NeckType, NozzlePart};
use crate::support::Part;

/// Studs and nuts of a plate the library does not know.
pub const BOLTING: &str = "bolting steel";

impl FormMaterials {
    /// The field of `form` (none for the forms a vessel has no field for).
    pub fn get(&self, form: Form) -> &Option<String> {
        match form {
            Form::Pipe => &self.pipe,
            Form::Forging => &self.forging,
            Form::Fitting => &self.fitting,
            Form::Bolting => &self.bolting,
            Form::Nut => &self.nut,
            Form::Tube => &self.tube,
            Form::Structural => &self.structural,
            Form::Plate | Form::Casting | Form::Bar => &None,
        }
    }
}

/// A text that says something.
fn said(m: &Option<String>) -> Option<&str> {
    m.as_deref().map(str::trim).filter(|m| !m.is_empty())
}

/// The vessel's material for parts of `form` that name none themselves.
pub fn of_form(gl: &Global, form: Form) -> String {
    said(gl.materials.get(form)).map_or_else(|| usual(gl, form), str::to_string)
}

/// [`of_form`] had the vessel no material of its own for `form`: what the panels show in an empty
/// field.
pub fn usual(gl: &Global, form: Form) -> String {
    let plate = &gl.default_material;
    match Library::get().companion(plate, form) {
        Some(m) => m.to_string(),
        None if matches!(form, Form::Bolting | Form::Nut) => BOLTING.to_string(),
        None => plate.clone(),
    }
}

/// `material`, chosen for a whole nozzle, in the form of one of its parts: a nozzle of SA-312
/// TP316L pipe has an SA-182 F316L flange. A name the library does not know stays as it is.
fn in_form(gl: &Global, material: &str, form: Form) -> String {
    let lib = Library::get();
    let Some(row) = lib.row(material) else { return material.to_string() };
    if lib.is_in(material, form) {
        return material.to_string();
    }
    // The vessel's own choice of that form, where the material is the vessel's too.
    if material == gl.default_material || of_form(gl, row.form) == material {
        return if form == Form::Plate { gl.default_material.clone() } else { of_form(gl, form) };
    }
    lib.beside(material, form).unwrap_or(material).to_string()
}

/// The product form a nozzle's part is made from.
pub fn nozzle_form(a: &Attachment, part: NozzlePart) -> Form {
    let AttachmentKind::Nozzle { neck_type, hub, fitting, oval, flange, .. } = &a.kind else { return Form::Plate };
    match part {
        NozzlePart::Pad => Form::Plate,
        NozzlePart::Flange => Form::Forging,
        // An elliptical opening's inside cover is cut from plate; the others are blinds.
        NozzlePart::Cover => {
            if oval.is_some() {
                Form::Plate
            } else {
                Form::Forging
            }
        }
        NozzlePart::Neck => {
            let one_piece = flange.as_ref().is_some_and(|f| matches!(f.kind, triya_stdlib::FlangeKind::Lwn | triya_stdlib::FlangeKind::Studding));
            let forged = matches!(neck_type, NeckType::Lwn | NeckType::Forged | NeckType::HeavyBarrel | NeckType::Hub);
            if forged || one_piece || fitting.is_some() || hub.is_some() {
                Form::Forging
            } else if *neck_type == NeckType::Rolled || oval.is_some() {
                Form::Plate
            } else {
                Form::Pipe
            }
        }
    }
}

/// The material of a nozzle's part.
pub fn of_nozzle(gl: &Global, a: &Attachment, part: NozzlePart) -> String {
    let form = nozzle_form(a, part);
    if let Some(m) = a.own_part_material(part).filter(|m| !m.trim().is_empty()) {
        return m.to_string();
    }
    if let Some(m) = said(&a.material) {
        return in_form(gl, m, form);
    }
    if form == Form::Plate { gl.default_material.clone() } else { of_form(gl, form) }
}

/// The material of a nozzle's elbow: the vessel's fittings, or what goes with the neck's own.
pub fn of_elbow(gl: &Global, a: &Attachment) -> String {
    match a.own_part_material(NozzlePart::Neck).or(a.material.as_deref()).filter(|m| !m.trim().is_empty()) {
        Some(m) => in_form(gl, m, Form::Fitting),
        None => of_form(gl, Form::Fitting),
    }
}

/// The material of an element of the stack.
pub fn of_element(gl: &Global, e: &Element) -> String {
    match said(&e.material) {
        Some(m) => m.to_string(),
        None if matches!(e.kind, ElementKind::BodyFlange { .. }) => of_form(gl, Form::Forging),
        None => gl.default_material.clone(),
    }
}

/// Whether an attachment carries or serves the vessel from outside: structural steel. The others
/// (a lifting lug, a ring, an internal) are the vessel's plate.
fn is_structural(a: &Attachment) -> bool {
    use AttachmentKind as K;
    matches!(
        a.kind,
        K::Saddle { .. }
            | K::Leg { .. }
            | K::Bracket { .. }
            | K::AnchorChair { .. }
            | K::InsulationRing { .. }
            | K::Clip { .. }
            | K::Nameplate { .. }
            | K::EarthingBoss { .. }
            | K::DavitSocket { .. }
            | K::Platform { .. }
            | K::Ladder { .. }
    )
}

/// The form a support or an internal comes in, and what most of it is made of when it names no
/// material: what its panel shows in an empty field.
pub fn usual_of_support(gl: &Global, a: &Attachment) -> (Form, String) {
    if matches!(a.kind, AttachmentKind::LimpetCoil { .. }) {
        (Form::Pipe, of_form(gl, Form::Pipe))
    } else if is_structural(a) {
        (Form::Structural, of_form(gl, Form::Structural))
    } else {
        (Form::Plate, gl.default_material.clone())
    }
}

/// The material of a part of a support or an internal. A pad on the shell is the vessel's plate
/// whatever it carries.
pub fn of_support(gl: &Global, a: &Attachment, p: &Part) -> String {
    if let Some(m) = said(&a.material) {
        return m.to_string();
    }
    if matches!(p.stock, Stock::Pipe { .. }) {
        return of_form(gl, Form::Pipe);
    }
    let on_the_shell = p.what.contains(" pad ") || p.what.starts_with("wear plate");
    if is_structural(a) && !on_the_shell { of_form(gl, Form::Structural) } else { gl.default_material.clone() }
}

/// The material of a detail: a gasket, a stud, a nut, a cover, a davit, an internal pipe.
/// `nozzle` is the one it belongs to (none: a joint of the shell).
pub fn of_detail(gl: &Global, nozzle: Option<&Attachment>, p: &Part) -> String {
    if matches!(p.stock, Stock::Nut { .. }) {
        return of_form(gl, Form::Nut);
    }
    if matches!(p.stock, Stock::Stud { .. }) {
        return of_form(gl, Form::Bolting);
    }
    if p.name.ends_with(" gasket") {
        return gasket_text(&p.what).to_string();
    }
    let own = nozzle.and_then(|a| said(&a.material));
    if p.name.ends_with(" cover")
        && let Some(a) = nozzle
    {
        return of_nozzle(gl, a, NozzlePart::Cover);
    }
    let form = if matches!(p.stock, Stock::Pipe { .. }) {
        Form::Pipe
    } else if p.what.contains("elbow") {
        Form::Fitting
    } else if p.name.contains(" davit") || p.name.contains(" hinge") {
        return of_form(gl, Form::Structural);
    } else {
        Form::Plate
    };
    match own {
        Some(m) => in_form(gl, m, form),
        None if form == Form::Plate => gl.default_material.clone(),
        None => of_form(gl, form),
    }
}

/// What a gasket is made as; the document says no more than its kind.
fn gasket_text(what: &str) -> &'static str {
    if what.contains("spiral") {
        "spiral wound"
    } else if what.contains("octagonal ring") || what.contains("ringjoint") {
        "ring joint"
    } else {
        "sheet"
    }
}
