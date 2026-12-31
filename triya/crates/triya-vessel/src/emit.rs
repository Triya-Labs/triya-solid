// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The plan: ordinary engine commands that build the resolved vessel.
//!
//! Every shell element becomes a closed half-profile in a sketch on the plane through the axis
//! (sketch x = radius, sketch y = position along the axis), revolved 360° about the axis into
//! its own body (`Vessel <id>`). The ids and parameter shapes are upstream's
//! (`crates/engine/src/cmd/sketch.rs`, `sketch_create.rs`, `features.rs`):
//!
//! | step | command | params |
//! |---|---|---|
//! | 0 | `sketch.create` | `{name, plane: {origin: [0,0,0], x_dir, y_dir}}` → `{sketch: id, …}` |
//! | 1… | `sketch.line` / `sketch.arc.center_point` / `sketch.conic` / `sketch.rectangle.two_point` | the profile, segment by segment |
//! | n | `sketch.finish` | `{}` |
//! | n+1 | `solid.revolve` | `{sketch: $ref:0.sketch, axis: "Z" (or "X"), angle: "360 deg", operation: "new", name, body_name}` |
//!
//! The plane is explicit: upstream's named `XZ` plane has its sketch y along −Z
//! (`solidcraft_geom::Plane::XZ`); `{x_dir: +X, y_dir: +Z}` (vertical) or `{x_dir: +Z, y_dir: +X}`
//! (horizontal) keeps sketch y = the vessel's axial coordinate. Segments share endpoints by
//! value, and upstream's `connect` (default on) makes coincident points one point, so the
//! profile closes.
//!
//! # Profiles
//! - cylinder: rectangle from the inside to the outside radius.
//! - head: straight flange lines, then the dish, inside and outside: a semi-ellipse is a quarter
//!   conic with `rho = √2 − 1` (a rational quadratic with weight `√2/2`, which is exactly an
//!   ellipse arc: the affine image of a quarter circle); a hemisphere is an arc; a torispherical
//!   head is a knuckle arc (centre `(R − r, TL)`) and a crown arc (centre on the axis `c =
//!   √((L − r)² − (R − r)²)` behind the TL), meeting on the line through both centres. The
//!   outside curve uses the same centres with `R + t`, `r + t`, `L + t` (`vessel-schema.md` §3.1),
//!   so the outside of a 2:1 head is the ellipse with semi-axes `R + t`, `D/4 + t`.
//! - cone: the inside follows the knuckle arcs and the line tangent to them (`eval::ConeFit`);
//!   the outside is the concentric offset (large knuckle `+ t`, small knuckle `− t`, line `+ t`);
//!   without a knuckle the end is where the offset line meets the end plane.
//! - flat cover: a disc (rectangle from the axis) out to the adjacent shell's outside radius.
//! - skirt: one L-shaped profile, the shell on top of its base ring (no boolean).
//! - body flange: the weld-neck section (bore = shell ID, hub tapering from the shell OD at the
//!   weld end to `hub_od` at the ring, ring to the flange OD), then one bolt hole sketched on the
//!   face, cut through the ring (`solid.extrude` cut) and patterned (`solid.pattern.circular`).
//!
//! A later step may need an earlier reply (the sketch's id): a string parameter
//! `"$ref:<step>.<field>"` is replaced by that field of that step's reply when the plan runs
//! ([`substitute`]).
//!
//! # Parameters
//! [`parameters`] lists every dimension as a user parameter `V<vessel>_<element>_<field>` (mm),
//! which `vessel.regenerate` writes to upstream's parameter table so users can read (and later
//! adopt) them.

use cad_geom::det::DetMath as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::eval::{Detail, HeadShape, HeadSide, Profile, Resolved, Station};
use crate::model::Orientation;
use crate::{Result, VesselError};

/// One engine command to run, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandCall {
    pub id: String,
    pub params: Value,
}

/// The prefix of a parameter that refers to an earlier reply.
pub const REF: &str = "$ref:";

/// Most planned steps (a hostile document cannot make the executor loop for long).
pub const MAX_STEPS: usize = 10_000;

/// `rho` of a conic that is exactly a quarter ellipse: weight `w = cos 45°`, `rho = w / (1 + w)`.
pub const QUARTER_ELLIPSE_RHO: f64 = std::f64::consts::SQRT_2 - 1.0;

pub(crate) type P2 = [f64; 2];

/// One piece of a profile, in sketch coordinates (radius, axial).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(P2, P2),
    /// A circular arc of less than 180° about `c` between `a` and `b` (either way round).
    Arc {
        c: P2,
        a: P2,
        b: P2,
    },
    /// A quarter ellipse from `a` to `b` whose tangents meet at `apex`.
    QuarterEllipse {
        a: P2,
        b: P2,
        apex: P2,
    },
}

fn sketch_name(st: &Station) -> String {
    format!("Vessel {} profile", st.id)
}

fn body_name(st: &Station) -> String {
    format!("Vessel {}", st.id)
}

/// The commands that draw one segment in the active sketch.
pub(crate) fn draw(seg: &Seg) -> CommandCall {
    match *seg {
        Seg::Line(a, b) => CommandCall { id: "sketch.line".into(), params: json!({"points": [a, b]}) },
        Seg::Arc { c, a, b } => {
            // A true arc (Plan-2 A.5, T8): solidcore revolves arcs that end on the axis exactly
            // (kernel case `torispherical-arc-revolve.json`), so the conic workaround truck needed
            // is gone. `sketch.arc.center_point` runs counter-clockwise from start to end.
            let cross = (a[0] - c[0]) * (b[1] - c[1]) - (a[1] - c[1]) * (b[0] - c[0]);
            let (a, b) = if cross >= 0.0 { (a, b) } else { (b, a) };
            CommandCall { id: "sketch.arc.center_point".into(), params: json!({"center": c, "start": a, "end": b}) }
        }
        Seg::QuarterEllipse { a, b, apex } => {
            CommandCall { id: "sketch.conic".into(), params: json!({"start": a, "end": b, "apex": apex, "rho": QUARTER_ELLIPSE_RHO}) }
        }
    }
}

fn finite(segs: &[Seg]) -> bool {
    segs.iter().all(|s| match s {
        Seg::Line(a, b) => a.iter().chain(b).all(|v| v.is_finite()),
        Seg::Arc { c, a, b } | Seg::QuarterEllipse { a, b, apex: c } => a.iter().chain(b).chain(c).all(|v| v.is_finite()),
    })
}

/// The dish of a head from its tangent line `tl` to the axis, for radius `r_shell` and wall
/// offset `off` (0 inside, t outside). `dir` is −1 when the dish runs toward −axis.
fn dish(shape: HeadShape, r_shell: f64, depth: f64, tl: f64, dir: f64, off: f64) -> Result<Vec<Seg>> {
    let start = [r_shell + off, tl];
    let axis = [0.0, tl + dir * (depth + off)];
    Ok(match shape {
        HeadShape::Ellipsoidal if (depth - r_shell).abs() < 1e-9 => vec![Seg::Arc { c: [0.0, tl], a: start, b: axis }],
        HeadShape::Ellipsoidal => vec![Seg::QuarterEllipse { a: start, b: axis, apex: [start[0], axis[1]] }],
        HeadShape::Torispherical { crown_r: l, knuckle_r: r } => {
            let k = [r_shell - r, tl];
            let c_len = ((l - r).det_powi(2) - (r_shell - r).det_powi(2)).max(0.0).sqrt();
            let c = [0.0, tl - dir * c_len];
            let (dx, dy) = (k[0] - c[0], k[1] - c[1]);
            let n = dx.det_hypot(dy);
            if !(n > 0.0) {
                return Err(VesselError::Invalid("degenerate torispherical head".into()));
            }
            let p = [c[0] + (l + off) * dx / n, c[1] + (l + off) * dy / n];
            vec![Seg::Arc { c: k, a: start, b: p }, Seg::Arc { c, a: p, b: axis }]
        }
    })
}

/// A skirt's wall measured across the axis: its thickness over the cosine of its slope (a
/// straight skirt: the thickness).
pub fn skirt_wall_across(st: &Station) -> f64 {
    let h = st.z_to - st.z_from;
    if h > 0.0 { st.thickness / ((st.r_from - st.r_to) / h).det_atan().det_cos() } else { st.thickness }
}

/// The closed half-profile of a station.
pub fn profile(st: &Station) -> Result<Vec<Seg>> {
    let t = st.thickness;
    let segs = match (st.kind, st.profile) {
        ("skirt", Profile::Straight) => match st.detail {
            Detail::BaseRing { id, od, thickness: tb } => {
                let (r, z0, z1) = (st.r_from, st.z_from, st.z_to);
                closed(&[
                    [id / 2.0, z0],
                    [od / 2.0, z0],
                    [od / 2.0, z0 + tb],
                    [r + t, z0 + tb],
                    [r + t, z1],
                    [r, z1],
                    [r, z0 + tb],
                    [id / 2.0, z0 + tb],
                ])
            }
            _ => return Err(VesselError::Invalid(format!("element `{}`: skirt without its base ring", st.id))),
        },
        // A flared skirt (Plan-2 D2.1): the wall's inside runs straight from the base's radius
        // to the top's, its outside the wall's width across the axis (t / cos slope) further out.
        ("skirt", Profile::Conical { .. }) => match st.detail {
            Detail::BaseRing { id, od, thickness: tb } => {
                let (rb, rt, z0, z1) = (st.r_from, st.r_to, st.z_from, st.z_to);
                let tw = skirt_wall_across(st);
                let r_ring = rb + (rt - rb) * tb / (z1 - z0);
                closed(&[
                    [id / 2.0, z0],
                    [od / 2.0, z0],
                    [od / 2.0, z0 + tb],
                    [r_ring + tw, z0 + tb],
                    [rt + tw, z1],
                    [rt, z1],
                    [r_ring, z0 + tb],
                    [id / 2.0, z0 + tb],
                ])
            }
            _ => return Err(VesselError::Invalid(format!("element `{}`: skirt without its base ring", st.id))),
        },
        ("body_flange", Profile::Straight) => match st.detail {
            Detail::Flange(g) => {
                let (r, ro) = (st.r_from, st.r_from + t);
                let (zh, zf) = (g.hub_len, g.hub_len + g.thickness);
                let z = |u: f64| if g.hub_at_start { st.z_from + u } else { st.z_to - u };
                closed(&[[r, z(0.0)], [ro, z(0.0)], [g.hub_od / 2.0, z(zh)], [g.od / 2.0, z(zh)], [g.od / 2.0, z(zf)], [r, z(zf)]])
            }
            _ => return Err(VesselError::Invalid(format!("element `{}`: body flange without its dimensions", st.id))),
        },
        ("cylinder", Profile::Straight) => {
            let (a, b) = ([st.r_from, st.z_from], [st.r_from + t, st.z_to]);
            vec![Seg::Line(a, [b[0], a[1]]), Seg::Line([b[0], a[1]], b), Seg::Line(b, [a[0], b[1]]), Seg::Line([a[0], b[1]], a)]
        }
        ("flat_cover", Profile::Straight) => {
            let (a, b) = ([0.0, st.z_from], [st.r_from, st.z_to]);
            vec![Seg::Line(a, [b[0], a[1]]), Seg::Line([b[0], a[1]], b), Seg::Line(b, [a[0], b[1]]), Seg::Line([a[0], b[1]], a)]
        }
        ("head", Profile::Head { side, sf, dish: depth, shape }) => {
            let (dir, tl, seam, rs) = match side {
                HeadSide::CrownAtStart => (-1.0, st.z_to - sf, st.z_to, st.r_to),
                HeadSide::CrownAtEnd => (1.0, st.z_from + sf, st.z_from, st.r_from),
            };
            let mut segs = vec![Seg::Line([rs, seam], [rs + t, seam])];
            if sf > 0.0 {
                segs.push(Seg::Line([rs + t, seam], [rs + t, tl]));
            }
            segs.extend(dish(shape, rs, depth, tl, dir, t)?);
            segs.push(Seg::Line([0.0, tl + dir * (depth + t)], [0.0, tl + dir * depth]));
            segs.extend(dish(shape, rs, depth, tl, dir, 0.0)?);
            if sf > 0.0 {
                segs.push(Seg::Line([rs, tl], [rs, seam]));
            }
            segs
        }
        ("cone", Profile::Conical { knuckle_from, knuckle_to }) => cone(st, knuckle_from, knuckle_to)?,
        (kind, _) => return Err(VesselError::NotSupportedYet(format!("element `{}`: {kind} geometry", st.id))),
    };
    if !finite(&segs) {
        return Err(VesselError::Invalid(format!("element `{}`: the profile has non-finite points", st.id)));
    }
    Ok(segs)
}

/// A closed polygon through `pts` (consecutive duplicates dropped).
fn closed(pts: &[P2]) -> Vec<Seg> {
    let mut v: Vec<P2> = Vec::with_capacity(pts.len());
    for p in pts {
        if v.last() != Some(p) {
            v.push(*p);
        }
    }
    if v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    (0..v.len()).filter_map(|i| Some(Seg::Line(*v.get(i)?, *v.get((i + 1) % v.len())?))).collect()
}

/// A cone's side, `off` out from its inside, from the large end to the small one, in (radius, `u`
/// from the large end); and the two ends' points.
fn cone_side(st: &Station, knuckle_from: f64, knuckle_to: f64, off: f64) -> Result<(Vec<Seg>, P2, P2)> {
    let len = st.length();
    let (r_l, r_s, k_l, k_s) =
        if st.r_from >= st.r_to { (st.r_from, st.r_to, knuckle_from, knuckle_to) } else { (st.r_to, st.r_from, knuckle_to, knuckle_from) };
    let alpha = st.half_apex_deg.map(f64::to_radians).ok_or_else(|| VesselError::Invalid(format!("element `{}`: unresolved cone", st.id)))?;
    let (sa, ca) = alpha.det_sin_cos();
    // The line: x cos α + u sin α = c.
    let c = (r_l - k_l) * ca + k_l + off;
    let mut side = Vec::new();
    let start = if k_l > 0.0 {
        let kc = [r_l - k_l, 0.0];
        let start = [r_l + off, 0.0];
        let p = [kc[0] + (k_l + off) * ca, (k_l + off) * sa];
        side.push(Seg::Arc { c: kc, a: start, b: p });
        side.push(Seg::Line(p, [0.0; 2]));
        start
    } else {
        let start = [if off == 0.0 { r_l } else { c / ca }, 0.0];
        side.push(Seg::Line(start, [0.0; 2]));
        start
    };
    let end = if k_s > 0.0 {
        let kc = [r_s + k_s, len];
        let end = [r_s + off, len];
        let p = [kc[0] - (k_s - off) * ca, len - (k_s - off) * sa];
        set_line_end(&mut side, p);
        side.push(Seg::Arc { c: kc, a: p, b: end });
        end
    } else {
        let end = [if off == 0.0 { r_s } else { (c - len * sa) / ca }, len];
        set_line_end(&mut side, end);
        end
    };
    Ok((side, start, end))
}

/// `u` from a cone's large end → `z`.
fn cone_to_z(st: &Station, segs: Vec<Seg>) -> Vec<Seg> {
    let large_first = st.r_from >= st.r_to;
    let z = |p: P2| if large_first { [p[0], st.z_from + p[1]] } else { [p[0], st.z_to - p[1]] };
    segs.into_iter()
        .map(|s| match s {
            Seg::Line(a, b) => Seg::Line(z(a), z(b)),
            Seg::Arc { c, a, b } => Seg::Arc { c: z(c), a: z(a), b: z(b) },
            Seg::QuarterEllipse { a, b, apex } => Seg::QuarterEllipse { a: z(a), b: z(b), apex: z(apex) },
        })
        .collect()
}

fn cone(st: &Station, knuckle_from: f64, knuckle_to: f64) -> Result<Vec<Seg>> {
    let (inner, i0, i1) = cone_side(st, knuckle_from, knuckle_to, 0.0)?;
    let (outer, o0, o1) = cone_side(st, knuckle_from, knuckle_to, st.thickness)?;
    let mut segs = vec![Seg::Line(o0, i0)];
    segs.extend(inner);
    segs.push(Seg::Line(i1, o1));
    segs.extend(outer);
    Ok(cone_to_z(st, segs))
}

/// The closed half-profile of everything on the vessel's inside of a head's or cone's wall
/// surface `off` out from its inside, carried on `beyond` past the ends that open into the
/// vessel: revolved, what trims a nozzle's neck or pad to that surface. `None` for the other
/// kinds and for an eccentric cone (not a revolution).
pub(crate) fn within_profile(st: &Station, off: f64, beyond: f64) -> Result<Option<Vec<Seg>>> {
    let segs = match (st.kind, st.profile) {
        ("head", Profile::Head { side, sf, dish: depth, shape }) => {
            let (dir, tl, rs) = match side {
                HeadSide::CrownAtStart => (-1.0, st.z_to - sf, st.r_to),
                HeadSide::CrownAtEnd => (1.0, st.z_from + sf, st.r_from),
            };
            let (ro, base) = (rs + off, tl - dir * beyond);
            let mut segs = vec![Seg::Line([0.0, base], [ro, base]), Seg::Line([ro, base], [ro, tl])];
            segs.extend(dish(shape, rs, depth, tl, dir, off)?);
            segs.push(Seg::Line([0.0, tl + dir * (depth + off)], [0.0, base]));
            segs
        }
        ("cone", Profile::Conical { knuckle_from, knuckle_to }) if st.eccentric.is_none() => {
            let (mut side, a, mut b) = cone_side(st, knuckle_from, knuckle_to, off)?;
            let mut segs = vec![Seg::Line([0.0, -beyond], [a[0], -beyond]), Seg::Line([a[0], -beyond], a)];
            if st.closes() {
                // Its sides meet on the axis.
                let alpha = st.half_apex_deg.unwrap_or(45.0).to_radians();
                b = [0.0, b[1] + b[0] / alpha.det_tan()];
                set_line_end(&mut side, b);
                segs.extend(side);
            } else {
                segs.extend(side);
                let top = b[1] + beyond;
                segs.push(Seg::Line(b, [b[0], top]));
                segs.push(Seg::Line([b[0], top], [0.0, top]));
                b = [0.0, top];
            }
            segs.push(Seg::Line(b, [0.0, -beyond]));
            cone_to_z(st, segs)
        }
        ("flat_cover", Profile::Straight) if st.cover.is_some() => {
            // A plane: the inside of a cylinder wide enough for whatever leans through the cover.
            let (z, base) = match st.cover {
                Some(HeadSide::CrownAtStart) => (st.z_to - off, st.z_to + beyond),
                _ => (st.z_from + off, st.z_from - beyond),
            };
            closed(&[[0.0, base], [beyond, base], [beyond, z], [0.0, z]])
        }
        _ => return Ok(None),
    };
    if !finite(&segs) {
        return Err(VesselError::Invalid(format!("element `{}`: the profile has non-finite points", st.id)));
    }
    Ok(Some(segs))
}

/// The commands that revolve a closed half-profile about the station's axis; `first` numbers
/// them (for `$ref`s), `how` holds the revolve's `operation`, `targets` or `body_name`.
pub(crate) fn revolved(st: &Station, orientation: Orientation, segs: &[Seg], first: usize, name: &str, how: Value) -> Vec<CommandCall> {
    let mut out =
        vec![CommandCall { id: "sketch.create".into(), params: json!({"name": format!("{name} profile"), "plane": half_plane(st, orientation)}) }];
    out.extend(segs.iter().map(draw));
    out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    let mut p = json!({"sketch": format!("{REF}{first}.sketch"), "axis": station_axis(st, orientation), "angle": "360 deg", "name": name});
    if let (Some(p), Value::Object(how)) = (p.as_object_mut(), how) {
        p.extend(how);
    }
    out.push(CommandCall { id: "solid.revolve".into(), params: p });
    out
}

/// The plane a station's half-profile is drawn on: x its radius, y the position along the axis.
fn half_plane(st: &Station, orientation: Orientation) -> Value {
    match orientation {
        Orientation::Vertical => json!({"origin": st.axis_offset, "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 0.0, 1.0]}),
        Orientation::Horizontal => json!({"origin": st.axis_offset, "x_dir": [0.0, 0.0, 1.0], "y_dir": [1.0, 0.0, 0.0]}),
    }
}

/// Close the open straight segment of a cone side at `end`.
fn set_line_end(segs: &mut [Seg], end: P2) {
    if let Some(Seg::Line(_, b)) = segs.last_mut() {
        *b = end;
    }
}

/// The revolve axis of a station: the world axis, or a parallel line through its offset.
fn station_axis(st: &Station, orientation: Orientation) -> Value {
    let (name, dir) = match orientation {
        Orientation::Vertical => ("Z", [0.0, 0.0, 1.0]),
        Orientation::Horizontal => ("X", [1.0, 0.0, 0.0]),
    };
    if st.axis_offset == [0.0; 3] { json!(name) } else { json!({"origin": st.axis_offset, "dir": dir}) }
}

/// An eccentric cone: two annuli (inside and outside radius at each end, the far one on the
/// shifted axis) lofted (an oblique frustum, whose volume is a right one's: Cavalieri).
fn eccentric_cone(st: &Station, r: &Resolved, side: [f64; 3], shift: f64, first: usize) -> Vec<CommandCall> {
    let ax = crate::nozzle::vessel_axis(r.orientation);
    let t = st.thickness;
    let mut out = Vec::new();
    let mut sketches = Vec::new();
    for (k, (z, rr, off)) in
        [(st.z_from, st.r_from, st.axis_offset), (st.z_to, st.r_to, crate::nozzle::add(st.axis_offset, crate::nozzle::mul(side, shift)))]
            .into_iter()
            .enumerate()
    {
        let origin = crate::nozzle::add(off, crate::nozzle::mul(ax, z));
        sketches.push(json!({"sketch": format!("{REF}{}.sketch", first + out.len())}));
        out.push(CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": format!("Vessel {} end {}", st.id, k + 1), "plane": across_plane(origin, r.orientation)}),
        });
        for radius in [rr + t, rr] {
            out.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [0.0, 0.0], "radius": radius}) });
        }
        out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    }
    out.push(CommandCall {
        id: "solid.loft".into(),
        params: json!({"sections": sketches, "operation": "new", "name": body_name(st), "body_name": body_name(st)}),
    });
    out
}

/// [`within_profile`] for an eccentric cone: its two circles, `off` out from the inside, carried on
/// along its sides past both ends and lofted.
pub(crate) fn eccentric_within(st: &Station, orientation: Orientation, off: f64, first: usize, name: &str, how: Value) -> Vec<CommandCall> {
    use crate::nozzle::{add, mul};
    let Some((side, shift)) = st.eccentric else { return Vec::new() };
    let ax = crate::nozzle::vessel_axis(orientation);
    let (dr, len) = (st.r_to - st.r_from, st.length());
    let (k0, k1) = st.eccentric_span(off);
    let mut out = Vec::new();
    let mut sections = Vec::new();
    for (i, k) in [k0, k1].into_iter().enumerate() {
        let centre = add(st.axis_offset, add(mul(side, shift * k), mul(ax, st.z_from + len * k)));
        sections.push(json!({"sketch": format!("{REF}{}.sketch", first + out.len())}));
        out.push(CommandCall {
            id: "sketch.create".into(),
            params: json!({"name": format!("{name} end {}", i + 1), "plane": across_plane(centre, orientation)}),
        });
        out.push(CommandCall { id: "sketch.circle.center".into(), params: json!({"center": [0.0, 0.0], "radius": st.r_from + dr * k + off}) });
        out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    }
    let mut p = json!({"sections": sections, "name": name});
    if let (Some(p), Value::Object(how)) = (p.as_object_mut(), how) {
        p.extend(how);
    }
    out.push(CommandCall { id: "solid.loft".into(), params: p });
    out
}

/// The plane across the axis at `origin`.
fn across_plane(origin: [f64; 3], orientation: Orientation) -> Value {
    let (x_dir, y_dir) = match orientation {
        Orientation::Vertical => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        Orientation::Horizontal => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    };
    json!({"origin": origin, "x_dir": x_dir, "y_dir": y_dir})
}

/// The commands for one station, numbered from `first` (for `$ref`s).
pub fn plan_station(st: &Station, r: &Resolved, first: usize) -> Result<Vec<CommandCall>> {
    if let Some((side, shift)) = st.eccentric {
        return Ok(eccentric_cone(st, r, side, shift, first));
    }
    let segs = profile(st)?;
    let sketch_ref = format!("{REF}{first}.sketch");
    let plane = half_plane(st, r.orientation);
    let axis = station_axis(st, r.orientation);
    let mut out = vec![CommandCall { id: "sketch.create".into(), params: json!({"name": sketch_name(st), "plane": plane}) }];
    // A plain rectangle stays one command (the skeleton's plan; upstream constrains it as one).
    let rect = match (st.kind, st.profile) {
        ("cylinder", Profile::Straight) => Some(([st.r_from, st.z_from], [st.r_from + st.thickness, st.z_to])),
        ("flat_cover", Profile::Straight) => Some(([0.0, st.z_from], [st.r_from, st.z_to])),
        _ => None,
    };
    match rect {
        Some((p0, p1)) => {
            out.push(CommandCall { id: "sketch.rectangle.two_point".into(), params: json!({"p0": p0, "p1": p1, "sketch": sketch_ref}) })
        }
        None => out.extend(segs.iter().map(draw)),
    }
    out.push(CommandCall { id: "sketch.finish".into(), params: json!({}) });
    out.push(CommandCall {
        id: "solid.revolve".into(),
        params: json!({"sketch": sketch_ref, "axis": axis, "angle": "360 deg", "operation": "new", "name": body_name(st), "body_name": body_name(st)}),
    });
    if let Detail::Flange(g) = st.detail {
        let at = first + out.len();
        let face = if g.hub_at_start { st.z_from + g.hub_len + g.thickness } else { st.z_to - g.hub_len - g.thickness };
        let drill = crate::eval::Drilling { bolt_circle: g.bolt_circle, bolt_count: g.bolt_count, bolt_hole: g.bolt_hole };
        out.extend(bolt_holes(st, &drill, face, g.thickness, !g.hub_at_start, r.orientation, at));
    }
    if let Some(d) = st.drilling {
        let at = first + out.len();
        out.extend(bolt_holes(st, &d, st.z_from, st.thickness, true, r.orientation, at));
    }
    Ok(out)
}

/// The bolt holes of a body flange: one hole sketched on the flange face, cut through the ring
/// and patterned `bolt_count` times about the axis. Holes straddle the centrelines (the first at
/// 180°/n from the sketch x axis), the usual drilling.
/// `face`: the plane the holes start on; they run `depth` toward +axis (`positive`) or −axis.
fn bolt_holes(
    st: &Station,
    g: &crate::eval::Drilling,
    face: f64,
    depth: f64,
    positive: bool,
    orientation: Orientation,
    first: usize,
) -> Vec<CommandCall> {
    let ax = crate::nozzle::vessel_axis(orientation);
    let origin = crate::nozzle::add(st.axis_offset, crate::nozzle::mul(ax, face));
    let plane = match orientation {
        Orientation::Vertical => json!({"origin": origin, "x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0]}),
        Orientation::Horizontal => json!({"origin": origin, "x_dir": [0.0, 1.0, 0.0], "y_dir": [0.0, 0.0, 1.0]}),
    };
    let axis = station_axis(st, orientation);
    let a = std::f64::consts::PI / f64::from(g.bolt_count.max(1));
    let centre = [g.bolt_circle / 2.0 * a.det_cos(), g.bolt_circle / 2.0 * a.det_sin()];
    let hole = format!("Vessel {} bolt hole", st.id);
    let sketch_ref = format!("{REF}{first}.sketch");
    let mut out = vec![
        CommandCall { id: "sketch.create".into(), params: json!({"name": format!("{hole} sketch"), "plane": plane}) },
        CommandCall { id: "sketch.circle.center".into(), params: json!({"center": centre, "radius": g.bolt_hole / 2.0}) },
        CommandCall { id: "sketch.finish".into(), params: json!({}) },
        CommandCall {
            id: "solid.extrude".into(),
            params: json!({"sketch": sketch_ref, "distance": depth, "direction": if positive { "positive" } else { "negative" },
                "operation": "cut", "targets": [body_name(st)], "name": hole}),
        },
    ];
    if g.bolt_count > 1 {
        out.push(CommandCall {
            id: "solid.pattern.circular".into(),
            params: json!({"features": [hole], "axis": axis, "count": g.bolt_count, "name": format!("Vessel {} bolt holes", st.id)}),
        });
    }
    out
}

/// The whole vessel's commands, element by element.
pub fn plan(r: &Resolved) -> Result<Vec<CommandCall>> {
    let mut out = Vec::new();
    for st in &r.stations {
        let steps = plan_station(st, r, out.len())?;
        out.extend(steps);
        if out.len() > MAX_STEPS {
            return Err(VesselError::Invalid(format!("the plan exceeds {MAX_STEPS} steps")));
        }
    }
    Ok(out)
}

/// One user parameter the regeneration writes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    /// Millimetres (or degrees, for `_half_apex`).
    pub value: f64,
    pub unit: &'static str,
    pub comment: String,
}

/// Letters, digits and `_` only (upstream parameter names are identifiers).
pub(crate) fn ident(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
}

/// The parameter prefix of a vessel: its tag without punctuation, starting with `V`.
pub fn parameter_prefix(vessel_id: &str) -> String {
    let id = ident(vessel_id);
    if id.starts_with('V') || id.starts_with('v') { id } else { format!("V{id}") }
}

/// Every station's dimensions as named parameters (`V101_E3_length`, …).
pub fn parameters(vessel_id: &str, r: &Resolved) -> Vec<Param> {
    let prefix = parameter_prefix(vessel_id);
    let mut out = Vec::new();
    for st in &r.stations {
        let el = ident(&st.id);
        let mut push = |field: &str, value: f64, unit: &'static str, what: &str| {
            if value.is_finite() {
                out.push(Param { name: format!("{prefix}_{el}_{field}"), value, unit, comment: format!("{} {}: {what}", st.kind, st.id) });
            }
        };
        push("diameter", st.diameter_mm, "mm", "diameter on the vessel's basis");
        push("thickness", st.thickness, "mm", "wall thickness");
        push("z_from", st.z_from, "mm", "start from the datum");
        push("length", st.length(), "mm", "axial length");
        match st.profile {
            Profile::Head { sf, dish, shape, .. } => {
                push("sf", sf, "mm", "straight flange");
                push("depth", dish, "mm", "inside dish depth");
                if let HeadShape::Torispherical { crown_r, knuckle_r } = shape {
                    push("crown_r", crown_r, "mm", "inside crown radius");
                    push("knuckle_r", knuckle_r, "mm", "inside knuckle radius");
                }
            }
            Profile::Conical { knuckle_from, knuckle_to } => {
                if let Detail::BaseRing { id, od, thickness } = st.detail {
                    push("ring_id", id, "mm", "base ring inside diameter");
                    push("ring_od", od, "mm", "base ring outside diameter");
                    push("ring_thk", thickness, "mm", "base ring thickness");
                }
                push("r_from", st.r_from, "mm", "inside radius at the start");
                push("r_to", st.r_to, "mm", "inside radius at the end");
                push("knuckle_from", knuckle_from, "mm", "inside knuckle at the start");
                push("knuckle_to", knuckle_to, "mm", "inside knuckle at the end");
                if let Some(a) = st.half_apex_deg {
                    push("half_apex", a, "deg", "half-apex angle");
                }
            }
            Profile::Straight => match st.detail {
                Detail::Flange(g) => {
                    push("flange_od", g.od, "mm", "flange outside diameter");
                    push("bolt_circle", g.bolt_circle, "mm", "bolt circle diameter");
                    push("bolt_count", f64::from(g.bolt_count), "", "bolt count");
                    push("bolt_hole", g.bolt_hole, "mm", "bolt hole diameter");
                    push("flange_thk", g.thickness, "mm", "flange ring thickness");
                    push("hub_od", g.hub_od, "mm", "hub diameter at the ring");
                    push("hub_len", g.hub_len, "mm", "hub length");
                }
                Detail::BaseRing { id, od, thickness } => {
                    push("ring_id", id, "mm", "base ring inside diameter");
                    push("ring_od", od, "mm", "base ring outside diameter");
                    push("ring_thk", thickness, "mm", "base ring thickness");
                }
                Detail::None => {}
            },
        }
    }
    out
}

/// `params` with every `"$ref:<step>.<field>"` string replaced by that field of `replies[step]`.
pub fn substitute(params: &Value, replies: &[Value]) -> Result<Value> {
    fn walk(v: &Value, replies: &[Value], depth: usize) -> Result<Value> {
        if depth > 32 {
            return Err(VesselError::Invalid("parameters nested too deep".into()));
        }
        Ok(match v {
            Value::String(s) if s.starts_with(REF) => {
                let rest = &s[REF.len()..];
                let (step, field) = rest.split_once('.').ok_or_else(|| VesselError::Invalid(format!("bad reference `{s}`")))?;
                let step: usize = step.parse().map_err(|_| VesselError::Invalid(format!("bad reference `{s}`")))?;
                let reply = replies.get(step).ok_or_else(|| VesselError::Invalid(format!("reference `{s}` to a step that has not run")))?;
                reply.get(field).cloned().ok_or_else(|| VesselError::Invalid(format!("step {step} replied without `{field}`")))?
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| walk(x, replies, depth + 1)).collect::<Result<_>>()?),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| Ok((k.clone(), walk(x, replies, depth + 1)?))).collect::<Result<_>>()?),
            other => other.clone(),
        })
    }
    walk(params, replies, 0)
}
