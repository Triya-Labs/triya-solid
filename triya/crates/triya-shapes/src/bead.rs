// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! A weld bead as triangles: a cross-section swept along a joint, for drawing only.
//!
//! Each [`Section`] is the bead at one point of the joint: a toe on either part, a root inside
//! the metal behind them, and the way the face bulges. The face is a shallow parabola from toe to
//! toe with smooth shading normals; the two sides that run to the root lie inside the parts.
//! The mesh is closed: a ring joins its last section to its first, a run has an end cap at
//! either end.

use crate::v3::{V3, add, cross, dot, finite, mul, norm, sub, unit};

/// The bead at one point of the joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// The toes: where the bead's face meets the one part and the other.
    pub a: V3,
    pub b: V3,
    /// Behind the face, inside the parts' metal.
    pub root: V3,
    /// Roughly outward (any length): which way the face bulges.
    pub out: V3,
}

/// Triangles with a shading normal at each corner, counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeadMesh {
    pub positions: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
    pub normals: Vec<[V3; 3]>,
}

impl BeadMesh {
    /// The enclosed volume.
    pub fn volume(&self) -> f64 {
        let at = |i: u32| self.positions.get(i as usize).copied().unwrap_or_default();
        self.triangles.iter().map(|t| dot(at(t[0]), cross(at(t[1]), at(t[2]))) / 6.0).sum()
    }

    /// Every side between two triangles once, as corners into `positions` (the mesh is closed, so
    /// each side is run along both ways and counted the way its first corner is the lower).
    pub fn sides(&self) -> Vec<[u32; 2]> {
        self.triangles.iter().flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]]).filter(|[a, b]| a < b).collect()
    }

    /// Whether every edge is shared by exactly two triangles that run along it opposite ways.
    pub fn is_closed(&self) -> bool {
        let mut edges = std::collections::BTreeMap::new();
        for t in &self.triangles {
            for (p, q) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((p.min(q), p.max(q))).or_insert(0i32) += if p < q { 1 } else { 1 << 16 };
            }
        }
        !edges.is_empty() && edges.values().all(|n| *n == 1 + (1 << 16))
    }
}

/// Pieces the face is drawn in, from toe to toe.
const FACE: usize = 4;
/// Corners of a cross-section: the face's points and the root.
const CORNERS: usize = FACE + 2;
/// Most sections one bead may have.
pub const MAX_SECTIONS: usize = 4096;

/// The bead through `sections` (a ring when `closed`), its face raised by `bulge` × the distance
/// between the toes. `None` for fewer than two sections (three for a ring), more than
/// [`MAX_SECTIONS`], a non-finite point, or toes that fall together.
pub fn sweep(sections: &[Section], closed: bool, bulge: f64) -> Option<BeadMesh> {
    let n = sections.len();
    if n < if closed { 3 } else { 2 } || n > MAX_SECTIONS || !bulge.is_finite() {
        return None;
    }
    let mut positions = Vec::with_capacity(n * CORNERS);
    // The face's normals, section by section.
    let mut face: Vec<V3> = Vec::with_capacity(n * (FACE + 1));
    for s in sections {
        if ![s.a, s.b, s.root, s.out].into_iter().all(finite) {
            return None;
        }
        let ab = sub(s.b, s.a);
        let len = norm(ab);
        let e = unit(ab)?;
        let out = unit(sub(s.out, mul(e, dot(s.out, e))))?;
        for k in 0..=FACE {
            let t = k as f64 / FACE as f64;
            positions.push(add(add(s.a, mul(ab, t)), mul(out, 4.0 * bulge * len * t * (1.0 - t))));
            // Square to the parabola's tangent, `e + 4 bulge (1 − 2t) out`.
            face.push(unit(sub(out, mul(e, 4.0 * bulge * (1.0 - 2.0 * t))))?);
        }
        positions.push(s.root);
    }
    let mut m = BeadMesh { positions, triangles: Vec::new(), normals: Vec::new() };
    let id = |i: usize, k: usize| ((i % n) * CORNERS + k) as u32;
    for i in 0..if closed { n } else { n - 1 } {
        for k in 0..CORNERS {
            let l = (k + 1) % CORNERS;
            // The quad between corners k and l of this section and the next.
            let quad = [id(i, k), id(i, l), id(i + 1, l), id(i + 1, k)];
            let smooth = (k < FACE).then(|| [(i, k), (i, l), (i + 1, l), (i + 1, k)].map(|(i, k)| face.get((i % n) * (FACE + 1) + k).copied()));
            for c in [[0, 1, 2], [0, 2, 3]] {
                m.push(c.map(|j| quad[j]), smooth.and_then(|f| Some([f[c[0]]?, f[c[1]]?, f[c[2]]?])));
            }
        }
    }
    if !closed {
        for (i, turned) in [(0, false), (n - 1, true)] {
            for k in 0..FACE {
                let (p, q) = if turned { (k, k + 1) } else { (k + 1, k) };
                m.push([id(i, FACE + 1), id(i, p), id(i, q)], None);
            }
        }
    }
    // Which way round the sections run was the caller's choice: outside is where the volume is
    // positive.
    if m.volume() < 0.0 {
        for (t, c) in m.triangles.iter_mut().zip(m.normals.iter_mut()) {
            t.swap(1, 2);
            c.swap(1, 2);
        }
        for (c, t) in m.normals.iter_mut().zip(&m.triangles) {
            // A flat side's normal follows its triangle; the face's already point outward.
            if c[0] == c[1] && c[1] == c[2] {
                let at = |i: u32| m.positions.get(i as usize).copied().unwrap_or_default();
                if let Some(flat) = unit(cross(sub(at(t[1]), at(t[0])), sub(at(t[2]), at(t[0])))) {
                    *c = [flat; 3];
                }
            }
        }
    }
    Some(m)
}

impl BeadMesh {
    /// Add a triangle with the normals given, or its own; a sliver keeps the mesh closed and takes
    /// any unit normal.
    fn push(&mut self, t: [u32; 3], normals: Option<[V3; 3]>) {
        let at = |i: u32| self.positions.get(i as usize).copied().unwrap_or_default();
        let n = normals.unwrap_or_else(|| {
            let flat = unit(cross(sub(at(t[1]), at(t[0])), sub(at(t[2]), at(t[0])))).unwrap_or([0.0, 0.0, 1.0]);
            [flat; 3]
        });
        self.triangles.push(t);
        self.normals.push(n);
    }
}
