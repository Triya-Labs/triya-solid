// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The nozzle shapes that are no plain cylinder about the nozzle's axis, in the vessel's views: an
//! elbow outside the vessel and an elliptical neck.

use cad_geom::det::DetMath as _;
use triya_vessel::bend::Bend;
use triya_vessel::nozzle::{NozzleGeom, V3, add, cross, dot, mul, unit};

use crate::model::Layer;
use crate::proj::Wire;

/// Steps an elbow's curves are drawn in.
const STEPS: u32 = 24;

/// The elbow's centre line at the fraction `t` of its turn: the point, and the direction there.
fn on_elbow(g: &NozzleGeom, b: &Bend, t: f64) -> (V3, V3) {
    let (s, c) = (b.angle_deg.to_radians() * t).det_sin_cos();
    let start = g.frame.at(b.s_corner - b.tangent);
    let centre = add(start, mul(b.toward, b.radius));
    let p = add(centre, mul(add(mul(g.frame.dir, s), mul(b.toward, -c)), b.radius));
    (p, add(mul(g.frame.dir, c), mul(b.toward, s)))
}

/// The elbow's two walls cut in its own plane, each a closed outline.
pub fn elbow_walls(g: &NozzleGeom, b: &Bend) -> [Vec<V3>; 2] {
    let (ro, ri) = (g.pipe_od / 2.0, g.neck_id() / 2.0);
    let arc = |r: f64| -> Vec<V3> {
        (0..=STEPS)
            .map(|i| {
                let (p, dir) = on_elbow(g, b, f64::from(i) / f64::from(STEPS));
                // (away from the elbow's centre)
                let out = add(mul(g.frame.dir, dot(dir, b.toward)), mul(b.toward, -dot(dir, g.frame.dir)));
                add(p, mul(out, r))
            })
            .collect()
    };
    [1.0, -1.0].map(|k| arc(k * ri).into_iter().chain(arc(k * ro).into_iter().rev()).collect())
}

/// The elbow: its end circles and its outline.
pub fn draw_elbow(wire: &mut Wire, g: &NozzleGeom, b: &Bend) {
    let r = g.pipe_od / 2.0;
    let toward = wire.basis.toward;
    let mut sides: [Vec<V3>; 2] = [Vec::new(), Vec::new()];
    let mut last: Option<V3> = None;
    for i in 0..=STEPS {
        let (p, dir) = on_elbow(g, b, f64::from(i) / f64::from(STEPS));
        // The outline of a bent tube: where its surface turns away from the eye.
        let Some(n) = unit(cross(dir, toward)) else { continue };
        let n = if last.is_some_and(|l| dot(l, n) < 0.0) { mul(n, -1.0) } else { n };
        last = Some(n);
        for (side, k) in sides.iter_mut().zip([1.0, -1.0]) {
            side.push(add(p, mul(n, k * r)));
        }
    }
    for side in &sides {
        wire.polyline(side, Layer::Visible);
    }
    for t in [0.0, 1.0] {
        let (p, dir) = on_elbow(g, b, t);
        wire.circle(p, dir, r, Layer::Visible);
    }
}

/// An elliptical barrel about `g`'s axis from `s0` to `s1`, its long half axis `r`.
pub fn draw_oval(wire: &mut Wire, g: &NozzleGeom, s0: f64, s1: f64, r: f64) {
    for s in [s0, s1] {
        let rim: Vec<V3> = (0..=48).map(|k| add(g.frame.at(s), g.rim(r, std::f64::consts::TAU * f64::from(k) / 48.0))).collect();
        wire.polyline(&rim, Layer::Visible);
    }
    let Some(v) = unit(cross(g.frame.dir, wire.basis.toward)) else { return };
    // How far the ellipse reaches across the view.
    let (e1, e2) = g.across();
    let half = (r * dot(v, e1)).det_hypot((r - g.oval.map_or(0.0, |o| o.less)) * dot(v, e2));
    for k in [half, -half] {
        wire.line(add(g.frame.at(s0), mul(v, k)), add(g.frame.at(s1), mul(v, k)), Layer::Visible);
    }
}
