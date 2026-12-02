// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Profile pieces in the half-plane through the axis: `[r, z]` = distance from the axis, position
//! along it. Revolved about the axis, each one is a cone or cylinder (a line), a sphere or torus
//! (an arc) or a spheroid (a quarter ellipse).

pub type P2 = [f64; 2];

/// One piece of a profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(P2, P2),
    /// A circular arc of less than 180° about `c` between `a` and `b` (either way round).
    Arc {
        c: P2,
        a: P2,
        b: P2,
    },
    /// A quarter ellipse from `a` to `b` whose end tangents meet at `apex` (centre `a + b − apex`,
    /// conjugate semi-diameters `a − c` and `b − c`).
    QuarterEllipse {
        a: P2,
        b: P2,
        apex: P2,
    },
}

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn len2(a: P2) -> f64 {
    dot2(a, a).sqrt()
}

impl Seg {
    pub fn finite(&self) -> bool {
        let pts: &[P2] = match self {
            Seg::Line(a, b) => &[*a, *b],
            Seg::Arc { c, a, b } => &[*c, *a, *b],
            Seg::QuarterEllipse { a, b, apex } => &[*a, *b, *apex],
        };
        pts.iter().all(|p| p[0].is_finite() && p[1].is_finite())
    }

    /// The box `[r_min, r_max] × [z_min, z_max]` the piece lies in.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut r = [f64::INFINITY, f64::NEG_INFINITY];
        let mut z = [f64::INFINITY, f64::NEG_INFINITY];
        let mut take = |p: P2| {
            r = [r[0].min(p[0]), r[1].max(p[0])];
            z = [z[0].min(p[1]), z[1].max(p[1])];
        };
        match *self {
            Seg::Line(a, b) => {
                take(a);
                take(b);
            }
            Seg::Arc { c, a, b } => {
                // The arc's extremes: its ends, and any of the four axis points it passes.
                take(a);
                take(b);
                let rad = len2(sub2(a, c));
                for d in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                    let p = [c[0] + rad * d[0], c[1] + rad * d[1]];
                    if self.on_piece(p, 1e-9 * (1.0 + rad)) {
                        take(p);
                    }
                }
            }
            Seg::QuarterEllipse { a, b, apex } => {
                // Inside the parallelogram a, apex, b, a + b − apex.
                take(a);
                take(b);
                take(apex);
                take([a[0] + b[0] - apex[0], a[1] + b[1] - apex[1]]);
            }
        }
        (r, z)
    }

    /// An implicit function of the piece's whole curve (line, circle, ellipse): zero on it,
    /// changing sign across it, and its gradient. `None` for a degenerate piece.
    pub fn implicit(&self, q: P2) -> Option<(f64, P2)> {
        match *self {
            Seg::Line(a, b) => {
                let d = sub2(b, a);
                let l = len2(d);
                if !(l > 1e-300) {
                    return None;
                }
                let n = [-d[1] / l, d[0] / l];
                Some((dot2(n, sub2(q, a)), n))
            }
            Seg::Arc { c, a, .. } => {
                let rad = len2(sub2(a, c));
                let v = sub2(q, c);
                let l = len2(v);
                if !(rad > 1e-300) {
                    return None;
                }
                let g = if l > 1e-300 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] };
                Some((l - rad, g))
            }
            Seg::QuarterEllipse { a, b, apex } => {
                let (alpha, beta, inv) = self.ellipse_coords(q, a, b, apex)?;
                // f = α² + β² − 1; ∇f = 2 M⁻ᵀ [α, β].
                let g = [2.0 * (inv[0][0] * alpha + inv[1][0] * beta), 2.0 * (inv[0][1] * alpha + inv[1][1] * beta)];
                Some((alpha * alpha + beta * beta - 1.0, g))
            }
        }
    }

    /// `q − c = α u + β v` for the ellipse with centre `c` and semi-diameters `u = a − c`,
    /// `v = b − c`; also `M⁻¹` (rows) for `M = [u v]`.
    fn ellipse_coords(&self, q: P2, a: P2, b: P2, apex: P2) -> Option<(f64, f64, [[f64; 2]; 2])> {
        let c = [a[0] + b[0] - apex[0], a[1] + b[1] - apex[1]];
        let u = sub2(a, c);
        let v = sub2(b, c);
        let det = cross2(u, v);
        if !(det.abs() > 1e-300) {
            return None;
        }
        let inv = [[v[1] / det, -v[0] / det], [-u[1] / det, u[0] / det]];
        let w = sub2(q, c);
        Some((inv[0][0] * w[0] + inv[0][1] * w[1], inv[1][0] * w[0] + inv[1][1] * w[1], inv))
    }

    /// Whether `q`, a point of the piece's whole curve, lies on the piece itself (within `tol`).
    pub fn on_piece(&self, q: P2, tol: f64) -> bool {
        match *self {
            Seg::Line(a, b) => {
                let d = sub2(b, a);
                let l2 = dot2(d, d);
                if !(l2 > 0.0) {
                    return false;
                }
                let s = dot2(sub2(q, a), d) / l2;
                let slack = tol / l2.sqrt();
                (-slack..=1.0 + slack).contains(&s)
            }
            Seg::Arc { c, a, b } => {
                let (ca, cb, cq) = (sub2(a, c), sub2(b, c), sub2(q, c));
                let rad = len2(ca).max(1e-300);
                let turn = cross2(ca, cb);
                // Within the minor arc: on the same side of both end radii as the other end.
                let s1 = cross2(ca, cq) * turn.signum();
                let s2 = cross2(cq, cb) * turn.signum();
                let near_end = len2(sub2(q, a)) <= tol || len2(sub2(q, b)) <= tol;
                near_end || (s1 >= -tol * rad && s2 >= -tol * rad && dot2(cq, [ca[0] + cb[0], ca[1] + cb[1]]) > 0.0)
            }
            Seg::QuarterEllipse { a, b, apex } => match self.ellipse_coords(q, a, b, apex) {
                Some((alpha, beta, _)) => {
                    let scale = len2(sub2(apex, a)).max(len2(sub2(apex, b))).max(1e-300);
                    let slack = tol / scale;
                    alpha >= -slack && beta >= -slack
                }
                None => false,
            },
        }
    }
}
