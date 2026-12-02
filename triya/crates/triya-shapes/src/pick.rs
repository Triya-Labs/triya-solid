// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Ray picks on surfaces of revolution.
//!
//! A point `p` has the axial coordinate `z = p·axis` and the radius `ρ = |p − z axis|` (the axis
//! passes through the origin). Along a ray `o + t d`, `z(t)` is linear and `ρ(t)² ` quadratic,
//! so a profile piece's implicit function ([`Seg::implicit`]) becomes a function of `t` alone.
//! Its roots are bracketed by sampling the part of the ray inside the piece's bounding band
//! (axial range × radius), with an extra sample where the ray passes closest to the axis, and
//! refined by bisection to round-off; each root is kept when it lies on the piece itself. A ray
//! that only grazes a piece (a double root) may be missed: for picking, that is a miss by a
//! pixel.

use crate::profile::{P2, Seg};
use crate::v3::{V3, add, dot, finite, mul, norm, sub, unit};

/// One revolved part: a closed profile (or any pieces) and the id the caller knows it by.
#[derive(Clone, Debug, PartialEq)]
pub struct Revolved {
    pub id: String,
    pub segs: Vec<Seg>,
}

/// Where a ray first meets the parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Index into the parts, and that part's id.
    pub part: usize,
    pub id: String,
    /// Index of the piece hit within the part's profile.
    pub seg: usize,
    /// Distance along the (unit) ray direction.
    pub t: f64,
    pub point: V3,
    /// `p·axis`.
    pub axial: f64,
    /// Distance from the axis.
    pub radius: f64,
    /// Unit direction from the axis to the point (perpendicular to the axis); `None` on the axis.
    pub radial: Option<V3>,
    /// Unit surface normal, facing the ray.
    pub normal: V3,
}

/// Samples per piece along the clipped ray.
const SAMPLES: usize = 400;
/// Farthest a ray is followed (units).
const FAR: f64 = 1.0e9;

/// The first hit of the ray `origin + t dir` (t > 0) on the parts revolved about the unit `axis`
/// through the origin. `None` when it misses or the input is not finite.
pub fn pick(origin: V3, dir: V3, axis: V3, parts: &[Revolved]) -> Option<Hit> {
    let d = unit(dir)?;
    let axis = unit(axis)?;
    if !finite(origin) {
        return None;
    }
    let mut best: Option<Hit> = None;
    for (pi, part) in parts.iter().enumerate() {
        for (si, seg) in part.segs.iter().enumerate() {
            if !seg.finite() {
                continue;
            }
            for t in roots(origin, d, axis, seg) {
                if best.as_ref().is_some_and(|b| b.t <= t) {
                    continue;
                }
                let p = add(origin, mul(d, t));
                let z = dot(p, axis);
                let rv = sub(p, mul(axis, z));
                let rho = norm(rv);
                let radial = unit(rv).filter(|_| rho > 1e-9 * (1.0 + z.abs()));
                let Some((_, g)) = seg.implicit([rho, z]) else { continue };
                let n = add(mul(radial.unwrap_or([0.0; 3]), g[0]), mul(axis, g[1]));
                let n = unit(n).unwrap_or(mul(d, -1.0));
                let n = if dot(n, d) > 0.0 { mul(n, -1.0) } else { n };
                best = Some(Hit { part: pi, id: part.id.clone(), seg: si, t, point: p, axial: z, radius: rho, radial, normal: n });
            }
        }
    }
    best
}

/// The ray parameters (t > 0, ascending) where the ray meets the piece.
fn roots(o: V3, d: V3, axis: V3, seg: &Seg) -> Vec<f64> {
    let (rb, zb) = seg.bounds();
    let scale = 1.0 + rb[1].abs().max(zb[0].abs()).max(zb[1].abs());
    let pad = 1e-6 * scale;
    let z0 = dot(o, axis);
    let dz = dot(d, axis);
    let r0 = sub(o, mul(axis, z0));
    let rd = sub(d, mul(axis, dz));
    let (aa, bb, cc) = (dot(rd, rd), dot(r0, rd), dot(r0, r0));
    // Axial band.
    let (mut lo, mut hi) = (0.0_f64, FAR);
    if dz.abs() > 1e-15 {
        let (t1, t2) = ((zb[0] - pad - z0) / dz, (zb[1] + pad - z0) / dz);
        lo = lo.max(t1.min(t2));
        hi = hi.min(t1.max(t2));
    } else if z0 < zb[0] - pad || z0 > zb[1] + pad {
        return Vec::new();
    }
    // Inside the radius ρ_max: aa t² + 2 bb t + cc ≤ ρ_max².
    let rmax = rb[1] + pad;
    if aa > 1e-30 {
        let disc = bb * bb - aa * (cc - rmax * rmax);
        if disc < 0.0 {
            return Vec::new();
        }
        let s = disc.sqrt();
        lo = lo.max((-bb - s) / aa);
        hi = hi.min((-bb + s) / aa);
    } else if cc > rmax * rmax {
        return Vec::new();
    }
    if !(lo.is_finite() && hi.is_finite() && lo < hi) {
        return Vec::new();
    }
    let f = |t: f64| -> Option<f64> {
        let z = z0 + t * dz;
        let rho = (aa * t * t + 2.0 * bb * t + cc).max(0.0).sqrt();
        seg.implicit([rho, z]).map(|(v, _)| v)
    };
    // Sample points, with the closest approach to the axis among them.
    let mut ts: Vec<f64> = (0..=SAMPLES).map(|i| lo + (hi - lo) * i as f64 / SAMPLES as f64).collect();
    if aa > 1e-30 {
        let tc = -bb / aa;
        if tc > lo && tc < hi {
            ts.push(tc);
            ts.sort_by(f64::total_cmp);
        }
    }
    let tol = 1e-7 * scale;
    let on = |t: f64| {
        let z = z0 + t * dz;
        let rho = (aa * t * t + 2.0 * bb * t + cc).max(0.0).sqrt();
        seg.on_piece([rho, z], tol)
    };
    let mut out: Vec<f64> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for &t in &ts {
        let Some(v) = f(t) else { return Vec::new() };
        if v == 0.0 {
            if t > 1e-12 && on(t) {
                out.push(t);
            }
        } else if let Some((tp, vp)) = prev
            && vp != 0.0
            && (vp < 0.0) != (v < 0.0)
        {
            let (mut a, mut b, mut fa) = (tp, t, vp);
            for _ in 0..200 {
                let m = 0.5 * (a + b);
                if !(m > a && m < b) {
                    break;
                }
                let Some(fm) = f(m) else { break };
                if fm == 0.0 {
                    a = m;
                    b = m;
                    break;
                }
                if (fm < 0.0) == (fa < 0.0) {
                    a = m;
                    fa = fm;
                } else {
                    b = m;
                }
            }
            let r = 0.5 * (a + b);
            if r > 1e-12 && on(r) {
                out.push(r);
            }
        }
        prev = Some((t, v));
    }
    out.dedup_by(|a, b| (*a - *b).abs() <= 1e-9 * scale);
    out
}

/// A profile point `[r, z]` turned to 3D at the radial direction `radial` (unit, perpendicular
/// to `axis`).
pub fn point_at(axis: V3, radial: V3, p: P2) -> V3 {
    add(mul(radial, p[0]), mul(axis, p[1]))
}
