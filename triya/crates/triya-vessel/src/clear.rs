// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Whether a nozzle's outer end stands clear of the vessel: its flange, the nuts and studs behind
//! it, its cover, or a weld end, against every element of the stack (a tangential, offset or
//! leaning nozzle can be long enough on its axis and still touch the shell beside it). Points on
//! the end against each element's own profile; nothing here runs the engine.

use cad_geom::det::DetMath as _;

use crate::detail::{nut_size, stud_protrusion};
use crate::emit::{self, P2, Seg};
use crate::eval::{Resolved, Station};
use crate::model::{Attachment, AttachmentKind, Global, VesselDoc};
use crate::nozzle::{NozzleGeom, V3, add, cross, dot, flange_x, host_axis, mul, norm, sub};

/// The part of a nozzle that is too close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Flange,
    Bolts,
    Cover,
    WeldEnd,
}

impl End {
    pub fn code(self) -> &'static str {
        match self {
            End::Flange => "flange",
            End::Bolts => "bolts",
            End::Cover => "cover",
            End::WeldEnd => "weld_end",
        }
    }

    /// As the subject of a sentence, and its verb's ending.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            End::Flange => ("flange", "touches"),
            End::Bolts => ("flange bolts", "touch"),
            End::Cover => ("cover", "touches"),
            End::WeldEnd => ("weld end", "touches"),
        }
    }
}

/// A nozzle's end too close to an element.
#[derive(Clone, Debug, PartialEq)]
pub struct Touch {
    pub part: End,
    /// The element.
    pub element: String,
    /// The gap; 0 where they touch.
    pub distance_mm: f64,
    /// How much longer the nozzle must be to stand clear (by the distance asked for, 1 mm at
    /// least). `None` when no length does.
    pub longer_mm: Option<f64>,
    /// The projection that is, in whole 5 mm.
    pub projection_mm: Option<f64>,
}

impl Touch {
    /// What is wrong and what would help, about an element shown as `element`.
    pub fn text(&self, element: &str) -> String {
        let (what, touches) = self.part.words();
        let gap = if self.distance_mm > 0.0 {
            format!("its {what} {} {:.0} mm from {element}", if touches == "touch" { "are" } else { "is" }, self.distance_mm)
        } else {
            format!("its {what} {touches} {element}")
        };
        match self.projection_mm {
            Some(mm) => format!("{gap}; a projection of {mm:.0} mm clears it"),
            None => format!("{gap}, and a longer projection does not help"),
        }
    }
}

/// An element (or another nozzle's neck) as a solid about its axis: its half-profile in (radius, z), rounded off to
/// straight pieces.
struct Body<'a> {
    st: &'a Station,
    ax: V3,
    edges: Vec<[P2; 2]>,
    /// The cylinder that holds it: its radius (about the vessel's axis), bottom and top.
    round: [f64; 3],
    /// Hollow: what stands inside it touches nothing (a skirt).
    hollow: bool,
}

/// How far a point of the nozzle is from an element.
enum Place {
    /// In its metal, or (all but a skirt) inside the vessel.
    In,
    /// Outside, this far.
    Out(f64),
    /// Within a skirt, this far from it.
    Within(f64),
}

fn flatten(segs: &[Seg]) -> Vec<[P2; 2]> {
    let mut out = Vec::new();
    for s in segs {
        // The piece at `k` of 0 … 1.
        let (n, at): (u32, Box<dyn Fn(f64) -> P2>) = match *s {
            Seg::Line(a, b) => (1, Box::new(move |k| if k < 1.0 { a } else { b })),
            Seg::Arc { c, a, b } => {
                let (r, a0) = ((a[0] - c[0]).det_hypot(a[1] - c[1]), (a[1] - c[1]).det_atan2(a[0] - c[0]));
                let mut turn = (b[1] - c[1]).det_atan2(b[0] - c[0]) - a0;
                let whole = std::f64::consts::TAU;
                turn -= (turn / whole).round() * whole;
                (
                    ((turn.abs().to_degrees() / 2.0).ceil() as u32).clamp(1, 90),
                    Box::new(move |k| {
                        let (s, co) = (a0 + turn * k).det_sin_cos();
                        [c[0] + r * co, c[1] + r * s]
                    }),
                )
            }
            Seg::QuarterEllipse { a, b, apex } => (
                45,
                Box::new(move |k| {
                    let c = [a[0] + b[0] - apex[0], a[1] + b[1] - apex[1]];
                    let (s, co) = (k * std::f64::consts::FRAC_PI_2).det_sin_cos();
                    [c[0] + (a[0] - c[0]) * co + (b[0] - c[0]) * s, c[1] + (a[1] - c[1]) * co + (b[1] - c[1]) * s]
                }),
            ),
        };
        out.extend((0..n).map(|i| [at(f64::from(i) / f64::from(n)), at(f64::from(i + 1) / f64::from(n))]));
    }
    out
}

/// The distance from `q` to an edge, squared.
fn to_edge(q: P2, [a, b]: [P2; 2]) -> f64 {
    let (d, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
    let l2 = d[0] * d[0] + d[1] * d[1];
    let k = if l2 > 0.0 { ((v[0] * d[0] + v[1] * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let off = [v[0] - k * d[0], v[1] - k * d[1]];
    off[0] * off[0] + off[1] * off[1]
}

impl<'a> Body<'a> {
    fn new(gl: &Global, st: &'a Station) -> Option<Body<'a>> {
        let edges = if st.eccentric.is_some() {
            // Straight between its ends, each about its own centre.
            let (a, b) = ([st.r_from + st.thickness, st.z_from], [st.r_to + st.thickness, st.z_to]);
            vec![[[0.0, a[1]], a], [a, b], [b, [0.0, b[1]]]]
        } else {
            flatten(&emit::profile(st).ok()?)
        };
        let ends = || edges.iter().flatten();
        let round = [
            ends().map(|p| p[0]).fold(0.0, f64::max) + norm(st.shift_at(st.z_to)),
            ends().map(|p| p[1]).fold(f64::INFINITY, f64::min),
            ends().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
        ];
        Some(Body { st, ax: host_axis(gl, st), edges, round, hollow: st.kind == "skirt" })
    }

    /// At least how far a point is from it: to the cylinder that holds it.
    fn at_least(&self, p: V3) -> f64 {
        let ax = self.ax;
        let p = sub(p, self.st.axis_offset);
        let z = dot(p, ax);
        let [r, z0, z1] = self.round;
        (norm(sub(p, mul(ax, z))) - r).max(z0 - z).max(z - z1).max(0.0)
    }

    fn place(&self, p: V3) -> Place {
        let ax = self.ax;
        let p = sub(p, self.st.axis_offset);
        let z = dot(p, ax);
        let q = [norm(sub(sub(p, mul(ax, z)), self.st.shift_at(z.clamp(self.st.z_from, self.st.z_to)))), z];
        // The profile's edges further out at the same height.
        let beyond =
            self.edges.iter().filter(|[a, b]| (a[1] <= z) != (b[1] <= z) && a[0] + (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]) >= q[0]).count();
        let gap = || self.edges.iter().map(|e| to_edge(q, *e)).fold(f64::INFINITY, f64::min).sqrt();
        match beyond {
            0 => Place::Out(gap()),
            n if self.hollow && n % 2 == 0 => Place::Within(gap()),
            _ => Place::In,
        }
    }
}

/// The points of a nozzle's end that can touch something, by part, and a ball that holds them.
struct Ends {
    points: Vec<(End, V3)>,
    centre: V3,
    reach: f64,
}

fn ends(gl: &Global, a: &Attachment, g: &NozzleGeom) -> Option<Ends> {
    let AttachmentKind::Nozzle { fitting: None, manway, blind_cover, bolting, .. } = &a.kind else { return None };
    let mut points = Vec::new();
    let mut ring = |part: End, s: f64, r: f64, n: u32| {
        let c = g.frame.at(s);
        points.extend((0..n).map(|k| (part, add(c, g.rim(r, std::f64::consts::TAU * f64::from(k) / f64::from(n))))));
    };
    match &g.flange {
        None => {
            let s = g.s_neck_end;
            ring(End::WeldEnd, s - g.bevel.as_ref().map_or(0.0, |b| b.depth()), g.pipe_od / 2.0, 48);
            ring(End::WeldEnd, s, g.neck_r(s - 1e-6), 48);
        }
        Some(f) => {
            let ((face, back), hub) = (f.ring(g.s_face), f.back(g.s_face));
            let ro = f.od / 2.0;
            ring(End::Flange, hub, f.hub_weld_d.max(g.pipe_od) / 2.0, 48);
            let inner = f.hub_od.min(f.od) / 2.0;
            for k in 0..4 {
                ring(End::Flange, back, inner + (ro - inner) * f64::from(k) / 3.0, 48);
            }
            ring(End::Flange, face, ro, 48);
            if *blind_cover || manway.is_some_and(|m| m.cover) {
                // (the gasket, a blind as thick as the flange and what stands past it)
                ring(End::Cover, g.s_face + f.mating_thk + 5.0, ro, 48);
            }
            let d = bolting.as_ref().and_then(|b| b.stud_dia_mm).unwrap_or(f.bolt_d);
            let (across, high) = nut_size(d);
            let corner = across / 3f64.sqrt();
            let x = flange_x(gl, g);
            let y = cross(g.frame.dir, x);
            // (studs in tapped holes have nothing behind the ring)
            for i in 0..if f.tapped.is_some() { 0 } else { f.bolt_count.min(200) } {
                let th = (f.first_hole_deg + 360.0 * f64::from(i) / f64::from(f.bolt_count)).to_radians();
                let (sn, co) = th.det_sin_cos();
                let at = |s: f64| add(g.frame.at(s), add(mul(x, f.bolt_circle / 2.0 * co), mul(y, f.bolt_circle / 2.0 * sn)));
                let (nut, tip) = (at(back - high), at(back - high - stud_protrusion(d)));
                for k in 0..6 {
                    let (sn, co) = (std::f64::consts::TAU * f64::from(k) / 6.0).det_sin_cos();
                    let side = add(mul(x, co), mul(y, sn));
                    points.push((End::Bolts, add(nut, mul(side, corner))));
                    points.push((End::Bolts, add(tip, mul(side, d / 2.0))));
                }
            }
        }
    }
    let centre = g.frame.at(g.s_face);
    let reach = points.iter().map(|(_, p)| norm(sub(*p, centre))).fold(0.0, f64::max);
    (reach.is_finite()).then_some(Ends { points, centre, reach })
}

/// The part and element nearest each other, and their distance, with the nozzle `longer`; `None`
/// when nothing is within `limit`.
fn nearest(bodies: &[Body<'_>], e: &Ends, g: &NozzleGeom, longer: f64, limit: f64) -> Option<(End, usize, f64)> {
    let by = mul(g.frame.dir, longer);
    let centre = add(e.centre, by);
    let mut best: Option<(End, usize, f64)> = None;
    for (i, b) in bodies.iter().enumerate() {
        // Its host's pads stand on its outside.
        let pads = if b.st.id == g.host { g.pads(0.0) } else { Vec::new() };
        let thick = pads.last().map_or(0.0, |p| p.2);
        // (which side of a skirt a point is on counts however far it is)
        let far = |p: V3, reach: f64, best: Option<(End, usize, f64)>| b.at_least(p) > best.map_or(limit, |x| x.2) + thick + reach;
        if !b.hollow && far(centre, e.reach, best) {
            continue;
        }
        let (mut within, mut without) = (None, None);
        for (part, p) in &e.points {
            let p = add(*p, by);
            if !b.hollow && far(p, 0.0, best) {
                continue;
            }
            let d = match b.place(p) {
                Place::In => 0.0,
                Place::Within(d) => {
                    within = Some(*part);
                    d
                }
                Place::Out(d) => {
                    if b.hollow && (b.st.z_from..=b.st.z_to).contains(&dot(p, b.ax)) {
                        without = Some(*part);
                    }
                    if pads.is_empty() {
                        d
                    } else {
                        let q = sub(p, g.frame.origin);
                        let off = norm(sub(q, mul(g.frame.dir, dot(q, g.frame.dir))));
                        (d - pads.iter().filter(|x| off <= x.0 / 2.0).map(|x| x.2).fold(0.0, f64::max)).max(0.0)
                    }
                }
            };
            if d <= limit && best.is_none_or(|x| d < x.2) {
                best = Some((*part, i, d));
            }
        }
        // On both sides of a skirt: through it.
        if let (Some(part), Some(_)) = (within, without) {
            best = Some((part, i, 0.0));
        }
    }
    best
}

/// The nozzle's end where it is nearer an element than `clearance` (0: where they touch). A
/// coupling or outlet has none: its length is its table's.
pub fn touches(doc: &VesselDoc, r: &Resolved, a: &Attachment, g: &NozzleGeom, clearance: f64) -> Option<Touch> {
    // (past an elbow: the run's; a longer nozzle moves it along the neck all the same)
    let e = ends(&doc.global, a, g.tip())?;
    let neck = r.station(&g.host).filter(|st| st.neck.is_some());
    let bodies: Vec<Body<'_>> = r.stations.iter().chain(neck).filter_map(|st| Body::new(&doc.global, st)).collect();
    let (part, i, distance) = nearest(&bodies, &e, g, 0.0, clearance.max(1e-6))?;
    let gap = clearance.max(1.0);
    let clear = |longer: f64| nearest(&bodies, &e, g, longer, gap).is_none_or(|x| x.2 >= gap);
    // Doubling, then halving.
    let mut hi = 5.0;
    while hi < 1e4 && !clear(hi) {
        hi *= 2.0;
    }
    let longer = (hi < 1e4).then(|| {
        let mut lo = 0.0;
        while hi - lo > 0.1 {
            let m = 0.5 * (lo + hi);
            if clear(m) { hi = m } else { lo = m }
        }
        hi
    });
    let now = if let AttachmentKind::Nozzle { projection, .. } = &a.kind { projection.mm } else { 0.0 };
    Some(Touch {
        part,
        element: bodies.get(i).map(|b| b.st.id.clone()).unwrap_or_default(),
        distance_mm: distance,
        longer_mm: longer,
        projection_mm: longer.map(|mm| ((now + mm) / 5.0).ceil() * 5.0),
    })
}
