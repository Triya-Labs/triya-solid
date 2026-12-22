// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Girth seams: circles about the axis where two shell parts are welded together.

use crate::v3::{V3, dot, mul, norm, sub, unit};
use cad_geom::det::DetMath as _;

/// A girth seam: the circle of radius `r` about the axis at axial position `z`, between the parts
/// `before` and `after`.
#[derive(Clone, Debug, PartialEq)]
pub struct GirthSeam {
    pub z: f64,
    pub r: f64,
    pub before: String,
    pub after: String,
}

/// The distance from `p` to the circle of radius `r` about the unit `axis` (through the origin)
/// at axial position `z`. `f64::INFINITY` for non-finite input.
pub fn distance_to_circle(p: V3, axis: V3, z: f64, r: f64) -> f64 {
    let Some(ax) = unit(axis) else { return f64::INFINITY };
    let pz = dot(p, ax);
    let rho = norm(sub(p, mul(ax, pz)));
    let d = (rho - r).det_hypot(pz - z);
    if d.is_finite() { d } else { f64::INFINITY }
}

/// The seam nearest to `p` and its distance.
pub fn nearest(p: V3, axis: V3, seams: &[GirthSeam]) -> Option<(&GirthSeam, f64)> {
    seams.iter().map(|s| (s, distance_to_circle(p, axis, s.z, s.r))).filter(|(_, d)| d.is_finite()).min_by(|a, b| a.1.total_cmp(&b.1))
}
