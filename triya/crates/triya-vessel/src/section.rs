// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A nozzle cut along its axis, for the picture in the panel: the wall it is on, its neck, pads
//! and flange, and what is bolted to it, as closed outlines in the cutting plane. It is worked
//! out from the same sizes as the solid ([`nozzle::resolve`], [`detail::joint`]) without the
//! kernel, so it follows a size while it is typed.
//!
//! A point is `[across, s]`: `s` along the nozzle's axis (outward, as in [`nozzle`]), `across` in
//! the plane from that axis. The plane holds the nozzle's axis and either runs [`Cut::Along`] the
//! vessel's axis or [`Cut::Across`] it. The wall is the host's own surface followed from the neck
//! outward, over the seam into the next element where it comes to one, so a curved or slanted
//! wall shows as it is. By convention a bolt hole is drawn in the plane wherever the holes are.
//!
//! A nozzle that turns outside is cut in the plane it turns in, a long run shortened between two
//! breaks; cut the other way its neck ends in a break. One on another nozzle is drawn on that
//! one's pipe, "the vessel's axis" being the pipe's. An elliptical neck is as wide as it is in the
//! plane.
//!
//! Not drawn: a manway's davit or hinge, a vortex breaker, and an internal pipe past its first
//! straight run.

use cad_geom::det::DetMath as _;
use triya_stdlib::TableSet;

use crate::bend::Bend;
use crate::detail::{self, Joint, nut_size, stud_protrusion};
use crate::eval::{Resolved, Station};
use crate::model::{Attachment, AttachmentKind, NozzleAttach, VesselDoc};
use crate::nozzle::{
    self, NozzleFrame, NozzleGeom, PadGeom, V3, add, cross, dot, flange_x, host_axis, mul, perpendiculars, sub, surface_at, tell_tales, unit,
    wall_beside,
};
use crate::{Result, VesselError};

/// `[across, s]`.
pub type P2 = [f64; 2];

/// Which way the plane through the nozzle's axis runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Along the vessel's axis: a shell's wall is straight in it, a head's and a cone's true.
    Along,
    /// Across the vessel's axis: a shell's wall is round in it.
    Across,
}

/// What an [`Area`] is a cut through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Shell,
    Neck,
    Pad,
    Flange,
    Gasket,
    Cover,
    Bolting,
    InternalPipe,
}

/// One cut face.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub piece: Piece,
    pub outline: Vec<P2>,
}

/// The section of one nozzle.
#[derive(Clone, Debug, PartialEq)]
pub struct NozzleSection {
    pub cut: Cut,
    /// The other cut shows something else (not on a nozzle along the vessel's axis).
    pub both: bool,
    pub areas: Vec<Area>,
    /// Where the picture stops and the metal does not: the ends of the wall and of a long pipe.
    pub breaks: Vec<[P2; 2]>,
    /// The nozzle as wide as it is in the plane (an elliptical one's sizes are by its long side).
    pub seen: NozzleGeom,
    /// The run's axis past the elbow, from the corner to its end, when it is in the plane.
    pub run: Vec<P2>,
    /// The outside of the insulation, when the projection is measured from it.
    pub insulation: Vec<Vec<P2>>,
    /// The box of all of it.
    pub lo: P2,
    pub hi: P2,
}

/// The cut that shows how nozzle `g` stands on its host: across a shell (round, and a hillside
/// nozzle's offset shows), along it where the nozzle leans or the wall does.
pub fn best_cut(ax: V3, host: &Station, g: &NozzleGeom) -> Cut {
    let d = g.frame.dir;
    // An elbow: the one it turns in.
    if let (Some(b), Some(x)) = (&g.bend, unit(sub(ax, mul(d, dot(ax, d))))) {
        return if dot(x, b.toward).abs() > 0.7 { Cut::Along } else { Cut::Across };
    }
    let leans = dot(d, ax).abs() > 1e-6;
    // How far the nozzle's axis passes the vessel's.
    let past = unit(cross(ax, d)).map_or(0.0, |n| dot(sub(g.frame.origin, host.axis_offset), n).abs());
    match host.kind {
        "cylinder" if !leans => Cut::Across,
        "cone" if !leans && past > 1e-6 && host.half_apex_deg.is_some() => Cut::Across,
        _ => Cut::Along,
    }
}

/// The plane's across direction for `cut`, and whether the other cut is another picture.
fn across(ax: V3, host: &Station, g: &NozzleGeom, cut: Cut) -> (V3, bool) {
    let d = g.frame.dir;
    match unit(sub(ax, mul(d, dot(ax, d)))) {
        Some(x) => (if cut == Cut::Along { x } else { cross(d, x) }, true),
        // Along the vessel's axis: the plane that holds both.
        None => {
            let o = sub(g.frame.origin, host.axis_offset);
            (unit(sub(o, mul(ax, dot(o, ax)))).unwrap_or_else(|| perpendiculars(d).0), false)
        }
    }
}

/// `g` as wide as it is along `e`, round.
fn seen(g: &NozzleGeom, e: V3) -> NozzleGeom {
    if g.oval.is_none() {
        return g.clone();
    }
    let wide = |d: f64| 2.0 * g.reach(d / 2.0, e);
    let pad = |p: &PadGeom| PadGeom { od: wide(p.od), ..*p };
    let neck_od = wide(g.neck_od);
    NozzleGeom {
        oval: None,
        neck_od,
        pipe_od: neck_od,
        neck_wall: (neck_od - wide(g.neck_id())) / 2.0,
        pad: g.pad.as_ref().map(pad),
        extra_pads: g.extra_pads.iter().map(pad).collect(),
        ..g.clone()
    }
}

/// The plane and what is cut by it.
struct Plane<'a> {
    ax: V3,
    o: V3,
    d: V3,
    e: V3,
    stations: &'a [Station],
}

/// How a run of wall ended.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// At the edge of the picture.
    Edge,
    /// At the element's own end, at this `z`.
    Seam(f64),
    /// It has a rim there, or the surface could not be followed on.
    Rim,
}

/// The picture's window for the wall.
#[derive(Clone, Copy)]
struct Window {
    x: f64,
    lo: f64,
    hi: f64,
}

impl Plane<'_> {
    fn at(&self, p: P2) -> V3 {
        add(self.o, add(mul(self.e, p[0]), mul(self.d, p[1])))
    }

    fn f(&self, st: &Station, p: P2, off: f64) -> Option<f64> {
        surface_at(st, self.ax, self.at(p), off).filter(|v| v.is_finite())
    }

    /// The surface's slope at `p`, in the plane.
    fn slope(&self, st: &Station, p: P2, off: f64) -> Option<P2> {
        let h = 1e-3;
        let d = |k: usize| {
            let (mut a, mut b) = (p, p);
            a[k] -= h;
            b[k] += h;
            Some((self.f(st, b, off)? - self.f(st, a, off)?) / (2.0 * h))
        };
        let g = [d(0)?, d(1)?];
        (g[0] * g[0] + g[1] * g[1] > 1e-6).then_some(g)
    }

    /// The point of the surface nearest to `p`, about.
    fn onto(&self, st: &Station, mut p: P2, off: f64) -> Option<P2> {
        for _ in 0..12 {
            let v = self.f(st, p, off)?;
            if v.abs() < 1e-6 {
                return Some(p);
            }
            let g = self.slope(st, p, off)?;
            let k = v / (g[0] * g[0] + g[1] * g[1]);
            p = [p[0] - g[0] * k, p[1] - g[1] * k];
        }
        (self.f(st, p, off)?.abs() < 1e-2).then_some(p)
    }

    /// Where a point is along the vessel, and how far from its axis.
    fn station_of(&self, st: &Station, p: P2) -> (f64, f64) {
        let v = sub(self.at(p), st.axis_offset);
        let z = dot(v, self.ax);
        (z, nozzle::norm(sub(v, mul(self.ax, z))))
    }

    /// The surface `off` of `st` from `from` on, turned to `way` at first, as far as the window or
    /// the element goes.
    fn follow(&self, st: &Station, off: f64, from: P2, way: P2, w: Window) -> (Vec<P2>, End) {
        let mut pts = vec![from];
        let (mut p, mut way) = (from, way);
        let step = (w.x / 24.0).max(1e-3);
        for _ in 0..400 {
            let Some(g) = self.slope(st, p, off) else { return (pts, End::Rim) };
            let n = (g[0] * g[0] + g[1] * g[1]).sqrt();
            let mut t = [g[1] / n, -g[0] / n];
            if t[0] * way[0] + t[1] * way[1] < 0.0 {
                t = [-t[0], -t[1]];
            }
            let Some(q) = self.onto(st, [p[0] + t[0] * step, p[1] + t[1] * step], off) else { return (pts, End::Rim) };
            // How far of this step stays within what is drawn.
            let (z0, r0) = self.station_of(st, p);
            let (z1, r1) = self.station_of(st, q);
            let part = |a: f64, b: f64, limit: f64| if (b - a).abs() > 1e-12 { ((limit - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
            let mut stop: Option<(f64, End)> = None;
            let mut end = |k: f64, e: End| {
                if stop.is_none_or(|(k0, _)| k < k0) {
                    stop = Some((k, e));
                }
            };
            if q[0].abs() > w.x {
                end(part(p[0].abs(), q[0].abs(), w.x), End::Edge);
            }
            if q[1] < w.lo {
                end(part(p[1], q[1], w.lo), End::Edge);
            }
            if q[1] > w.hi {
                end(part(p[1], q[1], w.hi), End::Edge);
            }
            if st.cover.is_some() {
                if r1 > st.r_from {
                    end(part(r0, r1, st.r_from), End::Rim);
                }
            } else if st.kind == "head" && r1 < 0.5 * st.r_from {
                // (over the crown, whose outside is past the head's own height)
            } else if z1 < st.z_from - 1e-6 {
                end(part(z0, z1, st.z_from), End::Seam(st.z_from));
            } else if z1 > st.z_to + 1e-6 {
                end(part(z0, z1, st.z_to), End::Seam(st.z_to));
            }
            if let Some((k, e)) = stop {
                pts.push([p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k]);
                return (pts, e);
            }
            way = [q[0] - p[0], q[1] - p[1]];
            if way[0] * way[0] + way[1] * way[1] < 1e-12 {
                return (pts, End::Rim);
            }
            p = q;
            pts.push(q);
        }
        (pts, End::Rim)
    }

    /// The wall from the nozzle outward on one side: each element's part of it, and the break it
    /// ends in at the edge of the picture.
    fn wall(&self, host: &Station, outer: P2, inner: P2, side: f64, w: Window) -> (Vec<Area>, Option<[P2; 2]>) {
        let mut areas = Vec::new();
        let (mut st, mut outer, mut inner, mut way) = (host, outer, inner, [side, 0.0]);
        // (its neighbours are enough: the picture is not much wider than the nozzle)
        for _ in 0..3 {
            let (out, end) = self.follow(st, st.thickness, outer, way, w);
            // The inside: the outside's points brought to it, those that move on.
            let mut back = vec![inner];
            for pair in out.windows(2) {
                let [a, b] = pair else { continue };
                let (Some(q), Some(last)) = (self.onto(st, *b, 0.0), back.last()) else { continue };
                if (q[0] - last[0]) * (b[0] - a[0]) + (q[1] - last[1]) * (b[1] - a[1]) > 0.0 {
                    back.push(q);
                }
            }
            let (Some(o), Some(i)) = (out.last().copied(), back.last().copied()) else { break };
            // (nothing, where the neck itself reaches over the seam)
            let run: f64 = out
                .windows(2)
                .map(|w| if let [a, b] = w { ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt() } else { 0.0 })
                .sum();
            if run > 0.1 {
                if let [.., a, b] = out[..] {
                    way = [b[0] - a[0], b[1] - a[1]];
                }
                let mut outline = out;
                outline.extend(back.into_iter().rev());
                areas.push(Area { piece: Piece::Shell, outline });
            }
            let z = match end {
                End::Edge => return (areas, Some([i, o])),
                End::Rim => break,
                End::Seam(z) => z,
            };
            let beyond = |s: &&Station| {
                !std::ptr::eq(*s, st) && matches!(s.kind, "cylinder" | "head" | "cone") && {
                    let (near, far) = if z <= st.z_from + 1e-6 { (s.z_to, s.z_from) } else { (s.z_from, s.z_to) };
                    (near - z).abs() < 1e-3 && (far - z).abs() > 1e-3
                }
            };
            let Some(next) = self.stations.iter().find(beyond) else { break };
            let (Some(a), Some(b)) = (self.onto(next, o, next.thickness), self.onto(next, i, 0.0)) else { break };
            (st, outer, inner) = (next, a, b);
        }
        (areas, None)
    }
}

/// Where the line through `o` along the nozzle leaves the surface `off`, sought all the way down to
/// where the nozzle is cut from, or where it comes nearest it, `near` it at most (a tangential
/// neck's side touches it).
fn touches(host: &Station, ax: V3, o: V3, f: &NozzleFrame, off: f64, near: f64) -> Option<f64> {
    let v = |s: f64| surface_at(host, ax, add(o, mul(f.dir, s)), off).filter(|v| v.is_finite());
    let low = f.s_cavity.min(0.0);
    let step = (f.s_outer - low) / 256.0;
    let mut least: Option<(f64, f64)> = None;
    for i in 0..=256 {
        let s = f.s_outer - step * f64::from(i);
        if let Some(v) = v(s)
            && least.is_none_or(|(least, _)| v < least)
        {
            least = Some((v, s));
        }
        if least.is_some_and(|(v, _)| v < 0.0) {
            break;
        }
    }
    let (mut at, mut s) = least?;
    if at >= 0.0 {
        // The least of it between the samples beside.
        let (mut a, mut b) = (s - step, s + step);
        for _ in 0..60 {
            let (m, n) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if v(m)? < v(n)? { b = n } else { a = m }
        }
        s = 0.5 * (a + b);
        at = v(s)?;
        if at >= 0.0 {
            return (at < near).then_some(s);
        }
    }
    let (mut inside, mut outside) = (s, s + step);
    for _ in 0..50 {
        let m = 0.5 * (inside + outside);
        if v(m)? < 0.0 { inside = m } else { outside = m }
    }
    Some(outside)
}

/// `outline` with the part between the radii `r0` and `r1` taken out, as two outlines.
fn without(outline: &[P2], r0: f64, r1: f64) -> [Vec<P2>; 2] {
    let keep = |inside: &dyn Fn(f64) -> bool, r: f64| {
        let mut out: Vec<P2> = Vec::new();
        for (i, a) in outline.iter().enumerate() {
            let b = outline.get(i + 1).or(outline.first()).copied().unwrap_or(*a);
            if inside(a[0]) {
                out.push(*a);
            }
            if inside(a[0]) != inside(b[0]) {
                out.push([r, a[1] + (b[1] - a[1]) * (r - a[0]) / (b[0] - a[0])]);
            }
        }
        out
    };
    [keep(&|x| x <= r0, r0), keep(&|x| x >= r1, r1)]
}

/// `cut` (from the outside in, its ends on the level `s`) let into the edge of `outline` that
/// lies there.
fn notch(outline: &mut Vec<P2>, s: f64, cut: &[P2]) {
    let (Some(first), Some(last)) = (cut.first(), cut.last()) else { return };
    let at = outline.windows(2).position(|w| {
        let [a, b] = w else { return false };
        (a[1] - s).abs() < 1e-6 && (b[1] - s).abs() < 1e-6 && a[0].max(b[0]) >= first[0] && a[0].min(b[0]) <= last[0]
    });
    let Some(i) = at else { return };
    let inward = outline.get(i).zip(outline.get(i + 1)).is_some_and(|(a, b)| a[0] > b[0]);
    let mut pts = cut.to_vec();
    if !inward {
        pts.reverse();
    }
    outline.splice(i + 1..i + 1, pts);
}

fn mirrored(outline: &[P2], side: f64) -> Vec<P2> {
    outline.iter().map(|p| [side * p[0], p[1]]).collect()
}

fn rect(x0: f64, x1: f64, s0: f64, s1: f64) -> Vec<P2> {
    vec![[x0, s0], [x1, s0], [x1, s1], [x0, s1]]
}

/// The flange's half section with its groove and, tapped or through, its bolt hole.
fn flange(g: &NozzleGeom) -> Vec<Vec<P2>> {
    let (Some(f), Some(mut half)) = (g.flange, nozzle::flange_section(g)) else { return Vec::new() };
    if let Some([i, o, b, c]) = nozzle::groove_section(g).as_deref() {
        // (the groove's section starts a little over the face)
        notch(&mut half, g.s_face, &[[o[0], g.s_face], *b, *c, [i[0], g.s_face]]);
    }
    let (r0, r1) = (f.bolt_circle / 2.0 - f.bolt_hole / 2.0, f.bolt_circle / 2.0 + f.bolt_hole / 2.0);
    match f.tapped {
        Some(deep) => {
            let (face, _) = f.ring(g.s_face);
            notch(&mut half, face, &[[r1, face], [r1, face - deep], [r0, face - deep], [r0, face]]);
            vec![half]
        }
        None => without(&half, r0, r1).to_vec(),
    }
}

/// One half of a neck and its flange: `foot`, its inner end from the bore out, up at `s` outside.
fn half_neck(g: &NozzleGeom, foot: Vec<P2>, s: f64) -> Vec<Area> {
    let mut half = foot;
    half.extend(g.neck_frusta(s).iter().flat_map(|(a, b, r0, r1)| [[*r0, *a], [*r1, *b]]));
    let (ri, end) = (g.neck_id() / 2.0, g.s_neck_end);
    let mut areas: Vec<Area> = flange(g).into_iter().map(|outline| Area { piece: Piece::Flange, outline }).collect();
    let integral = g.flange.is_some_and(|f| f.integral);
    if integral {
        half.push([ri, end]);
    } else if let Some((d, th)) = g.lap {
        half.extend([[d / 2.0, g.s_face - th], [d / 2.0, g.s_face], [ri, g.s_face]]);
    } else if let Some((d, depth)) = g.socket {
        half.extend([[d / 2.0, end], [d / 2.0, end - depth], [ri, end - depth]]);
    } else {
        half.push([ri, end]);
    }
    half.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6);
    areas.insert(if integral { areas.len() } else { 0 }, Area { piece: Piece::Neck, outline: half });
    areas
}

/// What is bolted to the flange, on one side (a cover's middle with the right one).
fn bolted(g: &NozzleGeom, joint: &Joint, side: f64) -> Vec<Area> {
    let mut areas = Vec::new();
    let Some(fl) = g.flange else { return areas };
    let rb = fl.bolt_circle / 2.0;
    let mut put = |piece: Piece, outline: Vec<P2>| areas.push(Area { piece, outline });
    if let Some(k) = &joint.gasket {
        put(Piece::Gasket, detail::gasket_outline(k, g.s_face));
    }
    if let Some(thk) = joint.cover {
        let s0 = g.s_face + joint.gap;
        let (hole, whole) = (fl.mating_hole / 2.0, fl.od / 2.0);
        put(Piece::Cover, rect(rb + hole, whole, s0, s0 + thk));
        if side > 0.0 {
            put(Piece::Cover, rect(hole - rb, rb - hole, s0, s0 + thk));
        }
    }
    if let Some(st) = joint.studs {
        let ((af, h), out) = (nut_size(st.d), stud_protrusion(st.d));
        let nut = if st.nuts { h } else { 0.0 };
        let from = if fl.tapped.is_some() { st.back } else { st.back - nut - out };
        put(Piece::Bolting, rect(rb - st.d / 2.0, rb + st.d / 2.0, from, st.far + nut + out));
        let nuts = [(fl.tapped.is_none(), st.back - h), (true, st.far)];
        for (_, s) in nuts.into_iter().filter(|(there, _)| *there && st.nuts) {
            for (x0, x1) in [(rb - af / 2.0, rb - st.d / 2.0), (rb + st.d / 2.0, rb + af / 2.0)] {
                put(Piece::Bolting, rect(x0, x1, s, s + h));
            }
        }
    }
    areas
}

/// The elbow and the run past it with all that is on its end, in the plane it turns in (toward the
/// negative side): what is cut, the breaks of a run drawn shorter than it is, and its axis.
fn turned(b: &Bend, joint: &Joint) -> (Vec<Area>, Vec<[P2; 2]>, Vec<P2>) {
    let (tip, theta) = (&b.tip, b.angle_deg.to_radians());
    let (ri, ro) = (tip.neck_id() / 2.0, tip.pipe_od / 2.0);
    let (from, to) = (tip.frame.s_outer, tip.s_neck_end);
    // A long run says little: a piece at either end of it is enough.
    let (keep, gap) = (0.75 * tip.pipe_od, 0.15 * tip.pipe_od);
    let short = (to - from > 3.0 * keep + gap).then_some(to - from - 2.0 * keep - gap);
    let (sin, cos) = theta.det_sin_cos();
    let at = |[x, s]: P2| {
        let s = if s > from + keep + 0.5 * gap { s - short.unwrap_or(0.0) } else { s };
        [x * cos - s * sin, b.s_corner + s * cos + x * sin]
    };
    let mut areas = Vec::new();
    let mut breaks = Vec::new();
    for side in [-1.0, 1.0] {
        // The elbow, about its centre.
        let arc = |r: f64| {
            (0..=24).map(move |k| {
                let (s, c) = (theta * f64::from(k) / 24.0).det_sin_cos();
                [(b.radius + side * r) * c - b.radius, b.s_corner - b.tangent + (b.radius + side * r) * s]
            })
        };
        let mut outline: Vec<P2> = arc(ri).collect();
        let outside: Vec<P2> = arc(ro).collect();
        outline.extend(outside.into_iter().rev());
        areas.push(Area { piece: Piece::Neck, outline });
        let start = if short.is_some() {
            areas.push(Area { piece: Piece::Neck, outline: mirrored(&rect(ri, ro, from, from + keep), side).into_iter().map(at).collect() });
            breaks.extend([from + keep, to - keep].map(|s| [at([side * ri, s]), at([side * ro, s])]));
            to - keep
        } else {
            from
        };
        // (a flange may be welded straight to the elbow)
        let mut ends = half_neck(tip, vec![[ri, start]], start);
        ends.retain(|a| a.piece != Piece::Neck || tip.s_end() - start > 0.5);
        ends.extend(bolted(tip, joint, side));
        areas.extend(ends.into_iter().map(|a| Area { piece: a.piece, outline: mirrored(&a.outline, side).into_iter().map(at).collect() }));
    }
    (areas, breaks, vec![[0.0, b.s_corner], at([0.0, tip.s_face])])
}

/// The inside cover of an elliptical manway, where one is built: its plate and gasket, and along
/// the long side its yokes, studs and nuts.
fn inside_cover(doc: &VesselDoc, host: &Station, a: &Attachment, g: &NozzleGeom, seen: &NozzleGeom, e: V3) -> Vec<Area> {
    let (Some(o), AttachmentKind::Nozzle { manway: Some(m), gasket, .. }) = (g.oval, &a.kind) else { return Vec::new() };
    if !m.cover || !crate::oval::seated(&doc.global, host, g) {
        return Vec::new();
    }
    let c = crate::oval::cover_sizes(g, gasket.and_then(|k| k.thickness_mm));
    let (ri, ro) = (seen.neck_id() / 2.0, seen.neck_od / 2.0);
    let mut areas = vec![Area { piece: Piece::Cover, outline: rect(-ro, ro, c.seat - o.cover_thk, c.seat) }];
    for side in [-1.0, 1.0] {
        let mut put = |piece: Piece, x0: f64, x1: f64, s0: f64, s1: f64| areas.push(Area { piece, outline: mirrored(&rect(x0, x1, s0, s1), side) });
        put(Piece::Gasket, ri, ro, c.seat, g.s_start);
        if dot(e, o.long).abs() < 0.9 {
            continue;
        }
        let ([w, h], (af, nut)) = (c.yoke, nut_size(c.stud));
        let top = g.s_face + h;
        put(Piece::Cover, c.at - w / 2.0, c.at + w / 2.0, g.s_face, top);
        put(Piece::Bolting, c.at - af / 2.0, c.at + af / 2.0, top, top + nut);
        put(Piece::Bolting, c.at - c.stud / 2.0, c.at + c.stud / 2.0, c.seat, top + nut + stud_protrusion(c.stud));
    }
    areas
}

/// The section of nozzle `a`, resolved as `g`, in the plane of `cut` ([`best_cut`]).
pub fn nozzle_section(doc: &VesselDoc, r: &Resolved, a: &Attachment, g: &NozzleGeom, tables: &TableSet, cut: Cut) -> Result<NozzleSection> {
    let lost = |what: &str| VesselError::Invalid(format!("nozzle `{}`: {what} cannot be drawn in section", g.id));
    let host = r.station(&g.host).ok_or_else(|| lost("its host"))?;
    let ax = host_axis(&doc.global, host);
    let (mut e, both) = across(ax, host, g, cut);
    // The plane an elbow turns in, where this is nearly it or there is no other to tell.
    let bend = g.bend.as_deref().filter(|b| !both || dot(e, b.toward).abs() > 0.7);
    if let Some(b) = bend {
        e = mul(b.toward, -1.0);
    } else if let (Some(o), false) = (g.oval, both) {
        e = o.long;
    }
    let whole = g;
    let seen = seen(whole, e);
    let g = &seen;
    let f = &g.frame;
    // (a pipe's wall has nothing beyond its ends)
    let stations = if host.neck.is_some() { std::slice::from_ref(host) } else { &r.stations };
    let plane = Plane { ax, o: f.origin, d: f.dir, e, stations };
    // Where the line `x` from the nozzle's axis leaves the surface `off`.
    let level = |x: f64, off: f64| {
        let beside = mul(e, x);
        wall_beside(&doc.global, host, g, beside, off).or_else(|| touches(host, ax, add(f.origin, beside), f, off, 0.01))
    };
    let (ri, t) = (g.neck_id() / 2.0, host.thickness);
    // The neck's inner end at `x`: on the outside, or in line with the inside, or square further
    // in, but never short of the wall.
    // (the wide foot of an outlet on a tangential one hangs over the shell's side; an outlet, which
    // widens all the way down, ends its own width under the outside at most)
    let least = if g.neck_top_od.is_some() { f.s_outer - g.neck_od } else { f64::NEG_INFINITY };
    let foot = |x: f64| {
        let wall = |off: f64| level(x, off).or_else(|| touches(host, ax, add(f.origin, mul(e, x)), f, off, g.neck_od));
        let s = match g.attach {
            NozzleAttach::SetOn => wall(t),
            NozzleAttach::SetIn if g.inside_projection > 0.0 => wall(0.0).map(|s| s.min(g.s_start)),
            NozzleAttach::SetIn => wall(0.0),
        };
        s.map(|s| s.max(least))
    };

    let mut areas: Vec<Area> = Vec::new();
    let mut breaks = Vec::new();
    let joint = detail::joint(a, whole.tip(), tables, &mut Vec::new())?;
    // The top of everything, and how far it reaches from the axis.
    let mut top = g.s_face;
    let mut reach = g.neck_od.max(g.pipe_od) / 2.0;
    for od in g.pad.iter().chain(g.extra_pads.iter()).map(|p| p.od).chain(g.flange.map(|f| f.od)).chain(g.lap.map(|l| l.0)) {
        reach = reach.max(od / 2.0);
    }
    if let Some(cover) = joint.cover.filter(|_| whole.bend.is_none()) {
        top += joint.gap + cover;
    }
    if let Some(s) = joint.studs.filter(|_| whole.bend.is_none()) {
        top = top.max(s.far + stud_protrusion(s.d) + if s.nuts { nut_size(s.d).1 } else { 0.0 });
    }

    // The neck (with a forged one's ring, or a stub end's lap, in one piece), each side to its
    // own depth where the wall slants.
    let integral = g.flange.is_some_and(|f| f.integral);
    let mut deepest = f64::INFINITY;
    for side in [-1.0, 1.0] {
        let mut ro = g.neck_r(f.s_outer);
        let mut s = foot(side * ro).ok_or_else(|| lost("its neck"))?;
        for _ in 0..4 {
            ro = g.neck_r(s);
            s = foot(side * ro).ok_or_else(|| lost("its neck"))?;
        }
        let mut half: Vec<P2> = Vec::new();
        for i in 0..=8 {
            let x = ri + (ro - ri) * f64::from(i) / 8.0;
            half.push([x, foot(side * x).ok_or_else(|| lost("its neck"))?]);
        }
        deepest = half.iter().map(|p| p[1]).fold(deepest, f64::min);
        areas.extend(half_neck(g, half, s).into_iter().map(|a| Area { outline: mirrored(&a.outline, side), ..a }));
    }

    // The elbow and the run, or where the neck turns out of the plane.
    let mut run = Vec::new();
    if let Some(b) = bend {
        let (more, ends, axis) = turned(b, &joint);
        areas.extend(more);
        breaks.extend(ends);
        run = axis;
    } else if whole.bend.is_some() {
        breaks.extend([-1.0, 1.0].map(|side| [[side * ri, g.s_neck_end], [side * g.pipe_od / 2.0, g.s_neck_end]]));
    }
    let cover = inside_cover(doc, host, a, whole, g, e);
    deepest = cover.iter().flat_map(|a| &a.outline).map(|p| p[1]).fold(deepest, f64::min);
    areas.extend(cover);
    top = areas.iter().flat_map(|a| &a.outline).map(|p| p[1]).fold(top, f64::max);

    // The pads, each on what is under it.
    let pads: Vec<&PadGeom> = g.pad.iter().chain(g.extra_pads.iter()).collect();
    // (the tell-tale holes lie on this line)
    let toward = dot(e, flange_x(&doc.global, g));
    for (k, (od, under, over)) in g.pads(t).into_iter().enumerate() {
        for side in [-1.0, 1.0] {
            let from = g.neck_r(f.s_outer);
            let mut runs = vec![(from, od / 2.0)];
            if let Some((d, rr, n)) = tell_tales(g, &pads, k, e)
                && toward.abs() > 0.999
                && (side * toward < 0.0 || n == 2)
            {
                runs = vec![(from, rr - d / 2.0), (rr + d / 2.0, od / 2.0)];
            }
            for (x0, x1) in runs {
                // (one wider than its shell ends where the shell does)
                let on = |x: f64| level(side * x, under).is_some() && level(side * x, over).is_some();
                let x1 = if on(x1) {
                    x1
                } else {
                    let (mut a, mut b) = (x0, x1);
                    for _ in 0..40 {
                        let m = 0.5 * (a + b);
                        if on(m) { a = m } else { b = m }
                    }
                    a
                };
                if x1 - x0 < 0.1 {
                    continue;
                }
                let xs = (0..=12).map(|i| side * (x0 + (x1 - x0) * f64::from(i) / 12.0));
                let edge = |off: f64| xs.clone().map(|x| level(x, off).map(|s| [x, s])).collect::<Option<Vec<P2>>>();
                let (mut outline, up) = edge(under).zip(edge(over)).ok_or_else(|| lost("its pad"))?;
                outline.extend(up.into_iter().rev());
                areas.push(Area { piece: Piece::Pad, outline });
            }
        }
    }

    // What is bolted to the flange.
    if whole.bend.is_none() {
        for side in [-1.0, 1.0] {
            areas.extend(bolted(g, &joint, side).into_iter().map(|a| Area { outline: mirrored(&a.outline, side), ..a }));
        }
    }

    // A pipe carried on inside: its first straight run, as far as the picture is worth.
    if let AttachmentKind::Nozzle { internal: Some(ip), .. } = &a.kind
        && g.fitting.is_none()
        && whole.oval.is_none()
        && !integral
    {
        let room = (0.6 * (top - f.s_inner)).max(g.pipe_od / 2.0);
        let (from, whole) = (deepest, ip.length_mm <= room && ip.elbow.is_none());
        let to = from - ip.length_mm.min(room);
        for side in [-1.0, 1.0] {
            areas.push(Area { piece: Piece::InternalPipe, outline: mirrored(&rect(ri, g.pipe_od / 2.0, to, from), side) });
            if !whole {
                breaks.push([[side * ri, to], [side * g.pipe_od / 2.0, to]]);
            }
        }
        deepest = to;
    }

    // The wall's hole, outside and inside: the neck's outside, or a set-on neck's bore.
    let hole = |side: f64| {
        let x = side * if g.attach == NozzleAttach::SetOn { ri } else { g.neck_r(f.s_outer) };
        level(x, t).zip(level(x, 0.0)).map(|(o, i)| ([x, o], [x, i])).ok_or_else(|| lost("its shell"))
    };
    let holes = [(-1.0, hole(-1.0)?), (1.0, hole(1.0)?)];
    // The wall, a little past the widest part, as far down as the picture is worth.
    let x = reach + (0.3 * reach).max(4.0 * t);
    // (on a steep wall that is well past the neck's own ends: all of the wall beside the neck)
    let beside = [-1.0, 1.0].map(|side| side * (g.neck_r(f.s_outer) + t)).into_iter();
    let levels: Vec<f64> =
        beside.flat_map(|x| [level(x, t), level(x, 0.0)]).flatten().chain(holes.iter().flat_map(|(_, (o, i))| [o[1], i[1]])).collect();
    let bottom = levels.iter().copied().fold(f.s_inner.min(deepest), f64::min);
    let highest = levels.iter().copied().fold(top, f64::max);
    let window = Window { x, lo: bottom - (0.3 * (top - bottom)).max(2.0 * t), hi: highest };
    let mut covering = Vec::new();
    for (side, (o, i)) in holes {
        let (wall, end) = plane.wall(host, o, i, side, window);
        areas.extend(wall);
        breaks.extend(end);
        let ins = doc.global.insulation_thickness_mm;
        let from_insulation =
            matches!(&a.kind, AttachmentKind::Nozzle { projection, .. } if projection.from == crate::model::ProjectionFrom::Insulation);
        if from_insulation && ins > 0.0 && host.neck.is_none() {
            let x0 = side * g.neck_r(f.s_outer + ins);
            if let Some(s) = level(x0, t + ins) {
                covering.push(plane.follow(host, t + ins, [x0, s], [side, 0.0], window).0);
            }
        }
    }

    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    // (the projection of one with an elbow is to its corner)
    let corner = whole.bend.as_ref().map(|b| [0.0, b.s_corner]);
    for p in areas.iter().flat_map(|a| &a.outline).chain(covering.iter().flatten()).chain(&corner) {
        if !(p[0].is_finite() && p[1].is_finite()) {
            return Err(lost("it"));
        }
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    Ok(NozzleSection { cut, both, areas, breaks, run, insulation: covering, lo, hi, seen })
}

/// The cut faces a section has of `piece`: their area in the plane (mm²).
pub fn cut_area(s: &NozzleSection, piece: Piece) -> f64 {
    let area = |o: &[P2]| {
        let next = o.iter().skip(1).chain(o.first());
        o.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0
    };
    s.areas.iter().filter(|a| a.piece == piece).map(|a| area(&a.outline)).sum()
}
