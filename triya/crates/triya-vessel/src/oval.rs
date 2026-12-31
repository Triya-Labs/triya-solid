// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Elliptical manways: the drawing of an ellipse and the cover inside.
//!
//! The cover is the kind that pressure holds shut: an elliptical plate inside the vessel, as large
//! as the neck's outside, on a flat gasket on the neck's square inner end. Two studs on the long
//! axis run from the plate out through the opening to a yoke each, a bar across the neck's outer
//! end. It leaves the vessel turned, its short side through the opening's long one.
//!
//! The neck's end is flat only where it stands clear of the wall all round, so the cover needs an
//! inside projection at least as deep as the wall curves under the neck ([`seat_depth`]).

use serde_json::json;
use triya_stdlib::TableSet;

use crate::detail;
use crate::emit::CommandCall;
use crate::eval::{Resolved, Station};
use crate::model::{Attachment, Global, Manway, VesselDoc};
use crate::nozzle::{NozzleGeom, V3, add, body_name, mul};
use crate::support::{Part, SupportGeom, hole, plate, rect};

/// The cover plate's thickness when nobody gives it.
pub const COVER_THK_MM: f64 = 20.0;
/// The gasket's thickness when nobody gives it.
pub const GASKET_THK_MM: f64 = 6.0;

/// A sketch of an ellipse about `c`, its half axes `a` along `x` and `b` along `y` (3 commands).
pub(crate) fn ellipse(name: &str, c: V3, x: V3, y: V3, a: f64, b: f64) -> Vec<CommandCall> {
    let call = |id: &str, params| CommandCall { id: id.into(), params };
    vec![
        call("sketch.create", json!({"name": name, "plane": {"origin": c, "x_dir": x, "y_dir": y}})),
        call("sketch.ellipse", json!({"center": [0.0, 0.0], "major": [a, 0.0], "minor_radius": b})),
        call("sketch.finish", json!({})),
    ]
}

/// A plate of the shape of `g`'s curve of radius `r`, from `s` along the nozzle for `thk`, with
/// the curve of radius `inside` cut out of it.
fn disc(name: &str, what: String, g: &NozzleGeom, r: f64, s: f64, thk: f64, inside: Option<f64>) -> Part {
    let less = g.oval.map_or(0.0, |o| o.less);
    let (e1, e2) = g.across();
    let mut p = plate(name, &what, g.frame.at(s), e1, e2, &[], thk, false);
    p.calls = ellipse(&format!("{name} sketch"), g.frame.at(s), e1, e2, r, r - less);
    p.calls.push(CommandCall {
        id: "solid.extrude".into(),
        params: json!({"sketch": format!("{}0.sketch", crate::emit::REF), "distance": thk, "direction": "positive", "operation": "new",
            "name": name, "body_name": name}),
    });
    p.volume = g.area(r) * thk;
    if let Some(ri) = inside {
        let first = p.calls.len();
        p.calls.extend(ellipse(&format!("{name} opening sketch"), g.frame.at(s - 1.0), e1, e2, ri, ri - less));
        p.calls.push(CommandCall {
            id: "solid.extrude".into(),
            params: json!({"sketch": format!("{}{first}.sketch", crate::emit::REF), "distance": thk + 2.0, "direction": "positive", "operation": "cut",
                "targets": [name], "name": format!("{name} opening")}),
        });
        p.volume -= g.area(ri) * thk;
    }
    p
}

/// The least inside projection that leaves the neck's inner end flat all round, so a cover can
/// seat on it.
pub fn seat_depth(gl: &Global, host: &Station, g: &NozzleGeom) -> Option<f64> {
    let (deepest, _) = crate::nozzle::inside_range(gl, host, g, g.neck_od / 2.0)?;
    Some((g.frame.s_inner - deepest).max(0.0))
}

/// Whether the neck's inner end is flat all round, for a cover.
pub fn seated(gl: &Global, host: &Station, g: &NozzleGeom) -> bool {
    seat_depth(gl, host, g).is_some_and(|need| (g.inside_projection + 1e-6 >= need && need > 0.0) || host.cover.is_some())
}

/// The inside projection the elliptical manway `a` starts with: its end clear of the wall all
/// round, by 10 mm or more, so its cover seats flat (whole 5 mm).
pub fn start_inside(doc: &VesselDoc, r: &Resolved, a: &Attachment, tables: &TableSet) -> Option<f64> {
    let g = crate::nozzle::resolve(doc, r, a, tables).ok()?;
    g.oval?;
    Some(((seat_depth(&doc.global, r.station(&a.host)?, &g)? + 10.0) / 5.0).ceil() * 5.0)
}

/// The sizes of an inside cover's parts, along the nozzle and across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverSizes {
    pub gasket: f64,
    /// Where the gasket meets the cover.
    pub seat: f64,
    /// The studs.
    pub stud: f64,
    /// The yoke bars, across the opening and along the nozzle.
    pub yoke: [f64; 2],
    /// From the nozzle's axis to either stud, along the long side.
    pub at: f64,
}

/// The cover's parts for the elliptical nozzle `g`, in proportion to its opening (whole sizes): a
/// stud M24 on a 400 mm opening.
pub fn cover_sizes(g: &NozzleGeom, gasket_thk: Option<f64>) -> CoverSizes {
    let (long, gasket) = (g.neck_id(), gasket_thk.unwrap_or(GASKET_THK_MM));
    CoverSizes {
        gasket,
        seat: g.s_start - gasket,
        stud: (0.03 * long).round().clamp(6.0, 20.0) * 2.0,
        yoke: [5.0 * (0.025 * long).round().max(4.0), 5.0 * (0.03 * long).round().max(4.0)],
        at: 0.25 * long,
    }
}

/// The inside cover of the elliptical manway `g`: gasket, plate, studs, yokes and nuts.
pub(crate) fn cover(gl: &Global, host: &Station, id: &str, g: &NozzleGeom, m: &Manway, gasket_thk: Option<f64>, out: &mut SupportGeom) {
    let Some(o) = g.oval else { return };
    if m.davit || m.hinge {
        out.warnings.push(format!("nozzle `{id}`: an elliptical manway's cover is inside, held by its yokes; no davit or hinge"));
    }
    match seat_depth(gl, host, g) {
        _ if seated(gl, host, g) => {}
        need => {
            let need = need.map_or(String::new(), |n| format!(" ({:.0} mm or more)", (n + 0.5).ceil()));
            out.warnings
                .push(format!("nozzle `{id}`: its cover needs a flat seat inside; give the neck a longer inside projection{need}. No cover built"));
            return;
        }
    }
    let (r, ri) = (g.neck_od / 2.0, g.neck_id() / 2.0);
    let (b, bi) = (r - o.less, ri - o.less);
    if b >= ri {
        out.warnings.push(format!(
            "nozzle `{id}`: the cover ({:.0} x {:.0}) cannot be turned out through the opening ({:.0} x {:.0}); make the opening longer or the neck thinner",
            2.0 * r,
            2.0 * b,
            2.0 * ri,
            2.0 * bi
        ));
    }
    let name = |part: &str| body_name(id, part);
    let CoverSizes { gasket: tg, seat, stud: d, yoke: [w, h], at: off } = cover_sizes(g, gasket_thk);
    let tc = o.cover_thk;
    let dir = g.frame.dir;
    let (e1, e2) = g.across();
    out.parts.push(disc(&name("gasket"), format!("elliptical gasket {:.0}x{:.0} inside x {tg}", 2.0 * ri, 2.0 * bi), g, r, seat, tg, Some(ri)));
    out.parts.push(disc(&name("cover"), format!("elliptical manway cover {:.0}x{:.0} x {tc}", 2.0 * r, 2.0 * b), g, r, seat - tc, tc, None));
    let at = mul(e1, off);
    let top = g.s_face + h;
    let mut yoke = plate(
        &name("yoke"),
        &format!("yoke bar {w:.0}x{h:.0}x{:.0}", 2.0 * b),
        g.frame.at(g.s_face),
        e1,
        e2,
        &rect([off - w / 2.0, -b], [off + w / 2.0, b]),
        h,
        false,
    );
    hole(&mut yoke, "stud hole", add(g.frame.at(g.s_face), at), dir, h, d + 2.0);
    detail::pattern(&mut yoke, g.frame.origin, dir, 2);
    let len = top + detail::nut_size(d).1 + detail::stud_protrusion(d) - seat;
    let mut stud = detail::stud(&name("cover stud"), d, add(g.frame.at(seat), at), dir, len);
    detail::pattern(&mut stud, g.frame.origin, dir, 2);
    let mut nut = detail::nut(&name("cover nut"), d, add(g.frame.at(top), at), dir);
    detail::pattern(&mut nut, g.frame.origin, dir, 2);
    out.parts.extend([yoke, stud, nut]);
}
