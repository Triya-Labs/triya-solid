// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Convex envelopes and the distance between them.
//!
//! An attachment's envelope is a few convex [`Solid`]s (a nozzle: its neck and its flange as
//! cylinders; a ring: box sectors around the axis). [`distance`] is the exact gap between two
//! convex solids, found by the GJK algorithm (Gilbert, Johnson and Keerthi, 1988) on their
//! support functions: 0 when they touch or overlap. [`pairs_within`] lists every pair of
//! envelopes closer than a clearance, pruning by bounding boxes first.

use crate::v3::{V3, add, cross, dot, finite, mul, norm, perpendiculars, sub, unit};
use cad_geom::det::DetMath as _;

/// A convex solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Solid {
    Sphere {
        c: V3,
        r: f64,
    },
    /// The cylinder of radius `r` whose axis runs from `a` to `b`.
    Cylinder {
        a: V3,
        b: V3,
        r: f64,
    },
    /// A box with centre `c`, orthonormal `axes` and half sizes `half` along them.
    Box {
        c: V3,
        axes: [V3; 3],
        half: [f64; 3],
    },
}

impl Solid {
    /// A box from its centre, one axis direction (its first axis), a second direction (made
    /// perpendicular to the first) and its half sizes; `None` when the directions are degenerate.
    pub fn oriented_box(c: V3, x: V3, y: V3, half: [f64; 3]) -> Option<Solid> {
        let ax = unit(x)?;
        let ay = unit(sub(y, mul(ax, dot(y, ax))))?;
        let az = cross(ax, ay);
        Some(Solid::Box { c, axes: [ax, ay, az], half })
    }

    pub fn is_finite(&self) -> bool {
        match *self {
            Solid::Sphere { c, r } => finite(c) && r.is_finite() && r >= 0.0,
            Solid::Cylinder { a, b, r } => finite(a) && finite(b) && r.is_finite() && r >= 0.0,
            Solid::Box { c, axes, half } => finite(c) && axes.iter().all(|a| finite(*a)) && half.iter().all(|h| h.is_finite() && *h >= 0.0),
        }
    }

    /// The point of the solid farthest along `d`.
    pub fn support(&self, d: V3) -> V3 {
        match *self {
            Solid::Sphere { c, r } => match unit(d) {
                Some(u) => add(c, mul(u, r)),
                None => c,
            },
            Solid::Cylinder { a, b, r } => {
                let axis = sub(b, a);
                let end = if dot(d, axis) >= 0.0 { b } else { a };
                match unit(axis) {
                    Some(u) => {
                        let perp = sub(d, mul(u, dot(d, u)));
                        match unit(perp) {
                            Some(p) => add(end, mul(p, r)),
                            None => end,
                        }
                    }
                    // A disc of zero height: treat as a sphere-less point set around `a`.
                    None => match unit(d) {
                        Some(u) => add(end, mul(u, r)),
                        None => end,
                    },
                }
            }
            Solid::Box { c, axes, half } => {
                let mut p = c;
                for (ax, h) in axes.iter().zip(half) {
                    let s = if dot(d, *ax) >= 0.0 { h } else { -h };
                    p = add(p, mul(*ax, s));
                }
                p
            }
        }
    }

    /// The axis-aligned box around the solid.
    pub fn aabb(&self) -> (V3, V3) {
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for i in 0..3 {
            let mut e = [0.0; 3];
            e[i] = 1.0;
            hi[i] = self.support(e)[i];
            e[i] = -1.0;
            lo[i] = self.support(e)[i];
        }
        (lo, hi)
    }
}

/// The support point of `A − B` along `d`.
fn support_diff(a: &Solid, b: &Solid, d: V3) -> V3 {
    sub(a.support(d), b.support(mul(d, -1.0)))
}

/// The point of the simplex `w` (1 to 4 points) closest to the origin, and the smallest
/// sub-simplex that holds it. Brute force over the sub-simplices: the closest point lies in the
/// relative interior of one face, where the affine projection of the origin has positive
/// barycentric coordinates; of those projections the shortest wins.
fn closest_on_simplex(w: &[V3]) -> Option<(V3, Vec<V3>)> {
    let n = w.len();
    let mut best: Option<(f64, V3, Vec<V3>)> = None;
    for mask in 1u32..(1 << n) {
        let pts: Vec<V3> = (0..n).filter(|i| mask & (1 << i) != 0).map(|i| w[i]).collect();
        let Some((p, lambdas)) = affine_projection(&pts) else { continue };
        if lambdas.iter().any(|l| *l < -1e-12) {
            continue;
        }
        let d2 = dot(p, p);
        if best.as_ref().is_none_or(|b| d2 < b.0) {
            best = Some((d2, p, pts));
        }
    }
    best.map(|(_, p, pts)| (p, pts))
}

/// The origin projected onto the affine hull of `pts`, with its barycentric coordinates.
fn affine_projection(pts: &[V3]) -> Option<(V3, Vec<f64>)> {
    let p0 = *pts.first()?;
    let k = pts.len() - 1;
    if k == 0 {
        return Some((p0, vec![1.0]));
    }
    let e: Vec<V3> = pts[1..].iter().map(|p| sub(*p, p0)).collect();
    // G μ = −[eᵢ·p0], G_ij = eᵢ·eⱼ.
    let mut m = [[0.0f64; 4]; 3];
    for i in 0..k {
        for j in 0..k {
            m[i][j] = dot(e[i], e[j]);
        }
        m[i][3] = -dot(e[i], p0);
    }
    let scale = (0..k).map(|i| m[i][i]).fold(0.0f64, f64::max);
    if !(scale > 0.0) {
        return None;
    }
    // Gaussian elimination with partial pivoting.
    for col in 0..k {
        let piv = (col..k).max_by(|a, b| m[*a][col].abs().total_cmp(&m[*b][col].abs()))?;
        if m[piv][col].abs() <= 1e-13 * scale {
            return None;
        }
        m.swap(col, piv);
        let pivot = m[col];
        for (r, row) in m.iter_mut().enumerate().take(k) {
            if r != col {
                let f = row[col] / pivot[col];
                for (x, y) in row.iter_mut().zip(pivot.iter()).skip(col) {
                    *x -= f * y;
                }
            }
        }
    }
    let mu: Vec<f64> = (0..k).map(|i| m[i][3] / m[i][i]).collect();
    let mut p = p0;
    for (ei, mi) in e.iter().zip(&mu) {
        p = add(p, mul(*ei, *mi));
    }
    let mut lambdas = vec![1.0 - mu.iter().sum::<f64>()];
    lambdas.extend(mu);
    Some((p, lambdas))
}

/// The gap between two convex solids: 0 when they touch or overlap; `f64::INFINITY` when either
/// is not finite.
pub fn distance(a: &Solid, b: &Solid) -> f64 {
    if !a.is_finite() || !b.is_finite() {
        return f64::INFINITY;
    }
    let mut v = support_diff(a, b, [1.0, 0.0, 0.0]);
    let mut simplex: Vec<V3> = vec![v];
    for _ in 0..96 {
        let vv = dot(v, v);
        if vv <= 1e-24 {
            return 0.0;
        }
        let w = support_diff(a, b, mul(v, -1.0));
        // No support point is nearer the origin along v than v itself: v is the closest point.
        if vv - dot(v, w) <= 1e-12 * vv.max(1.0) {
            return vv.sqrt();
        }
        if simplex.iter().any(|p| norm(sub(*p, w)) <= 1e-12 * (1.0 + norm(w))) {
            return vv.sqrt();
        }
        simplex.push(w);
        match closest_on_simplex(&simplex) {
            Some((p, kept)) => {
                if kept.len() == 4 {
                    return 0.0;
                }
                if dot(p, p) >= vv {
                    // No progress (round-off): v is as close as it gets.
                    return vv.sqrt();
                }
                v = p;
                simplex = kept;
            }
            None => return vv.sqrt(),
        }
    }
    norm(v)
}

/// An attachment's envelope: convex solids that together hold it.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub id: String,
    pub solids: Vec<Solid>,
}

impl Envelope {
    pub fn aabb(&self) -> Option<(V3, V3)> {
        let mut it = self.solids.iter().filter(|s| s.is_finite()).map(Solid::aabb);
        let first = it.next()?;
        Some(it.fold(first, |(lo, hi), (l, h)| {
            ([lo[0].min(l[0]), lo[1].min(l[1]), lo[2].min(l[2])], [hi[0].max(h[0]), hi[1].max(h[1]), hi[2].max(h[2])])
        }))
    }
}

/// The gap between two envelopes (the least over their solids).
pub fn envelope_distance(a: &Envelope, b: &Envelope) -> f64 {
    let mut best = f64::INFINITY;
    for sa in &a.solids {
        for sb in &b.solids {
            best = best.min(distance(sa, sb));
            if best == 0.0 {
                return 0.0;
            }
        }
    }
    best
}

/// Two envelopes and the gap between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub a: String,
    pub b: String,
    pub distance: f64,
}

/// Every pair of envelopes whose gap is below `clearance` (0: only those that touch or overlap),
/// in input order. Pairs whose bounding boxes, grown by the clearance, miss are not measured.
pub fn pairs_within(envelopes: &[Envelope], clearance: f64) -> Vec<Pair> {
    let c = if clearance.is_finite() { clearance.max(0.0) } else { 0.0 };
    let boxes: Vec<Option<(V3, V3)>> = envelopes.iter().map(Envelope::aabb).collect();
    let mut out = Vec::new();
    for i in 0..envelopes.len() {
        for j in i + 1..envelopes.len() {
            let (Some((la, ha)), Some((lb, hb))) = (boxes[i], boxes[j]) else { continue };
            if (0..3).any(|k| la[k] > hb[k] + c || lb[k] > ha[k] + c) {
                continue;
            }
            let d = envelope_distance(&envelopes[i], &envelopes[j]);
            if d < c || d <= 0.0 {
                out.push(Pair { a: envelopes[i].id.clone(), b: envelopes[j].id.clone(), distance: d });
            }
        }
    }
    out
}

/// Box sectors that together hold the ring `r_in ≤ ρ ≤ r_out`, `z0 ≤ z ≤ z1` about the unit
/// `axis` through the origin: `n` sectors (at least 8), each a box from `r_in cos(π/n)` out to
/// `r_out` and as wide as the outer chord, so their union covers the ring.
pub fn ring(axis: V3, z0: f64, z1: f64, r_in: f64, r_out: f64, n: usize) -> Vec<Solid> {
    let Some(ax) = unit(axis) else { return Vec::new() };
    if !(z0.is_finite() && z1.is_finite() && r_in.is_finite() && r_out.is_finite() && r_out > 0.0) {
        return Vec::new();
    }
    let n = n.clamp(8, 720);
    let (u, v) = perpendiculars(ax);
    let half_angle = std::f64::consts::PI / n as f64;
    let inner = r_in.max(0.0) * half_angle.det_cos();
    let half_w = r_out * half_angle.det_tan();
    let zc = 0.5 * (z0 + z1);
    let hz = 0.5 * (z1 - z0).abs();
    (0..n)
        .filter_map(|i| {
            let th = 2.0 * half_angle * i as f64;
            let radial = add(mul(u, th.det_cos()), mul(v, th.det_sin()));
            let mid = 0.5 * (inner + r_out);
            let c = add(mul(radial, mid), mul(ax, zc));
            Solid::oriented_box(c, radial, ax, [0.5 * (r_out - inner), hz, half_w])
        })
        .collect()
}
