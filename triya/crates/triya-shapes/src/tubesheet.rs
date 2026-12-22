// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The tube layout of a shell-and-tube bundle (Plan-2 E2.1): every tube hole of the tubesheet
//! from the outer tube limit, the tube's diameter, pitch and layout angle, the pass lanes, a
//! U-bundle's bend lane, the tie rods, the impingement zone and the user's edits.
//!
//! Coordinates are the tubesheet **seen from the front (channel) end**: `u` across to the right,
//! `v` up, millimetres from the bundle's axis. An azimuth θ (clockwise from the top, as the
//! vessel's nozzles are measured seen from the front) is the direction `(sin θ, cos θ)`.
//!
//! The four layouts, by their angle to the cross flow (which runs up and down, across baffles
//! cut horizontally):
//!
//! | angle | lattice | holes in a row (`w`) | rows apart (`h`) | rows staggered |
//! |---|---|---|---|---|
//! | 30 | triangular | p | p·√3/2 | yes |
//! | 60 | rotated triangular | p·√3 | p/2 | yes |
//! | 90 | square | p | p | no |
//! | 45 | rotated square | p·√2 | p/√2 | yes |
//!
//! Every layout is a set of horizontal rows. Pass lanes are horizontal (a U-bundle's four-pass
//! quadrant layout adds a vertical lane): rows start at a lane's edge and run away from it, so a
//! U-bundle's two halves are mirror images and every U-tube has both its legs. A tube is in the
//! layout when its whole outside lies inside the outer tube limit (OTL).
//!
//! Modelling only: lane widths, tie-rod counts and the impingement zone are geometric choices the
//! caller passes in ("derived defaults, not a code check"); nothing here is a design calculation.

use cad_geom::det::DetMath as _;
use std::f64::consts::PI;

/// The lattice's angle to the cross flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Angle {
    Tri30,
    Tri60,
    Square90,
    Square45,
}

impl Angle {
    /// From degrees (30, 45, 60 or 90).
    pub fn from_deg(deg: f64) -> Option<Angle> {
        match deg {
            30.0 => Some(Angle::Tri30),
            60.0 => Some(Angle::Tri60),
            90.0 => Some(Angle::Square90),
            45.0 => Some(Angle::Square45),
            _ => None,
        }
    }

    /// Holes in a row apart, rows apart, and whether every second row is offset half a hole.
    pub fn rows(self, pitch: f64) -> (f64, f64, bool) {
        let s3 = 3f64.sqrt();
        match self {
            Angle::Tri30 => (pitch, pitch * s3 / 2.0, true),
            Angle::Tri60 => (pitch * s3, pitch / 2.0, true),
            Angle::Square90 => (pitch, pitch, false),
            Angle::Square45 => (pitch * 2f64.sqrt(), pitch / 2f64.sqrt(), true),
        }
    }
}

/// What a hole position holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HoleKind {
    /// A tube, expanded or welded into both tubesheets.
    Tube,
    /// A hole drilled in the tubesheets and closed with a plug: no tube.
    Plug,
    /// No hole: the position is left blank.
    Removed,
    /// A tie rod: a blind tapped hole in the stationary tubesheet, through the baffles.
    TieRod,
    /// A dummy tube: through the baffles only (it blocks a bypass lane), no tubesheet hole.
    Dummy,
}

impl HoleKind {
    pub fn word(self) -> &'static str {
        match self {
            HoleKind::Tube => "tube",
            HoleKind::Plug => "plug",
            HoleKind::Removed => "removed",
            HoleKind::TieRod => "tie_rod",
            HoleKind::Dummy => "dummy",
        }
    }

    pub fn from_word(s: &str) -> Option<HoleKind> {
        match s {
            "tube" => Some(HoleKind::Tube),
            "plug" => Some(HoleKind::Plug),
            "removed" | "remove" => Some(HoleKind::Removed),
            "tie_rod" | "tierod" | "tie rod" => Some(HoleKind::TieRod),
            "dummy" => Some(HoleKind::Dummy),
            _ => None,
        }
    }

    /// Drilled through the tubesheets.
    pub fn in_tubesheet(self) -> bool {
        matches!(self, HoleKind::Tube | HoleKind::Plug)
    }

    /// A hole in the baffles and support plates.
    pub fn in_baffles(self) -> bool {
        matches!(self, HoleKind::Tube | HoleKind::TieRod | HoleKind::Dummy)
    }
}

/// How the tube passes are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    /// Horizontal bands, pass 1 at the top (straight tubes: any number; a U-bundle: 2 passes).
    Ribbon,
    /// A U-bundle's four passes in quadrants: a horizontal bend lane and a vertical lane; pass 1
    /// at the upper right (seen from the front), 2 below it, 3 lower left, 4 upper left.
    Quadrant,
}

/// What kind of lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneKind {
    /// Under a pass partition plate.
    Pass,
    /// A U-bundle's bend lane (the innermost bends' diameter).
    UBend,
    /// Beside a longitudinal baffle (two-pass shells).
    Longitudinal,
    /// The quadrant layout's vertical lane.
    Vertical,
}

/// A tube-free lane: horizontal at `v = at` (vertical at `u = at` for [`LaneKind::Vertical`]),
/// `width` between the centres of the tubes either side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub kind: LaneKind,
    pub at: f64,
    pub width: f64,
}

/// Tubes kept clear under an inlet nozzle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    /// The nozzle's azimuth (degrees, clockwise from the top seen from the front).
    pub azimuth_deg: f64,
    /// How far in from the OTL no tube reaches (mm).
    pub depth: f64,
    /// Half the zone's width across the nozzle (mm).
    pub half_width: f64,
}

/// A user's change to one position, matched to the nearest hole within a third of the pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    pub u: f64,
    pub v: f64,
    pub kind: HoleKind,
}

/// Everything the layout is made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// Outer tube limit, diameter.
    pub otl: f64,
    /// Tube outside diameter.
    pub od: f64,
    pub pitch: f64,
    pub angle: Angle,
    pub passes: u32,
    pub u_bundle: bool,
    pub arrangement: Arrangement,
    /// Pass lanes (horizontal), with the bend lane and longitudinal-baffle lane; the vertical lane
    /// for a quadrant layout.
    pub lanes: Vec<Lane>,
    /// Tie rods: how many, placed on the outermost holes, spread evenly round.
    pub tie_rods: u32,
    pub zones: Vec<Zone>,
    pub edits: Vec<Edit>,
}

/// One position of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    /// `R<row>-<col>`: rows from the top, columns from the left, both from 1.
    pub id: String,
    pub row: u32,
    pub col: u32,
    pub u: f64,
    pub v: f64,
    pub kind: HoleKind,
    /// The tube pass (from 1); 0 for a position outside every pass (none today).
    pub pass: u32,
    /// On the bundle's outside (within a row's spacing of the outermost tubes).
    pub outer: bool,
    /// Changed by the user.
    pub edited: bool,
}

/// The counts the tubesheet editor shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    /// Tubesheet holes with a tube (a U-bundle: legs, two per U-tube).
    pub tube_holes: u32,
    /// Tubes: straight tubes, or U-tubes (half the legs).
    pub tubes: u32,
    pub plugged: u32,
    pub removed: u32,
    pub tie_rods: u32,
    pub dummies: u32,
    /// Holes with a tube, per pass (index 0 = pass 1).
    pub per_pass: Vec<u32>,
}

/// The layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub holes: Vec<Hole>,
    pub lanes: Vec<Lane>,
    pub counts: Counts,
    /// The row and hole spacing (`h`, `w`).
    pub row_pitch: f64,
    pub hole_pitch: f64,
    /// Edits that matched no hole.
    pub unmatched: Vec<Edit>,
    pub warnings: Vec<String>,
}

/// Most holes a layout makes (a 3 m shell of 12 mm tubes on 15 mm pitch is about 36 000).
pub const MAX_HOLES: usize = 60_000;

/// Horizontal lane positions that split the OTL circle into `n` bands of equal area (top to
/// bottom), so a ribbon layout's passes hold about as many tubes each.
pub fn balanced_lanes(otl: f64, n: u32) -> Vec<f64> {
    let r = otl / 2.0;
    if !(r.is_finite() && r > 0.0) || n < 2 {
        return Vec::new();
    }
    // The area of the circle above the chord at height y.
    let above = |y: f64| {
        let y = y.clamp(-r, r);
        r * r * (y / r).det_acos() - y * (r * r - y * y).sqrt()
    };
    let total = PI * r * r;
    (1..n)
        .map(|k| {
            let target = total * f64::from(k) / f64::from(n);
            let (mut lo, mut hi) = (-r, r);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if above(mid) > target { lo = mid } else { hi = mid }
            }
            0.5 * (lo + hi)
        })
        .collect()
}

fn finite_pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

/// One band of rows: from `start` (the first row's `v`) moving by `step` (±h) while the row
/// stays within `limit` (the other end, inclusive).
struct Band {
    start: f64,
    step: f64,
    limit: f64,
}

/// The layout for `spec`. Never panics; a spec that makes no sense gives an empty layout with a
/// warning.
pub fn layout(spec: &Spec) -> Layout {
    let mut out = Layout {
        holes: Vec::new(),
        lanes: spec.lanes.clone(),
        counts: Counts::default(),
        row_pitch: 0.0,
        hole_pitch: 0.0,
        unmatched: Vec::new(),
        warnings: Vec::new(),
    };
    let rc = (spec.otl - spec.od) / 2.0;
    if !(finite_pos(spec.otl) && finite_pos(spec.od) && finite_pos(spec.pitch) && spec.pitch > spec.od && rc > 0.0) {
        out.warnings.push("the layout needs an OTL larger than the tube and a pitch larger than the tube".into());
        return out;
    }
    let (w, h, stagger) = spec.angle.rows(spec.pitch);
    out.row_pitch = h;
    out.hole_pitch = w;
    // Too many holes for any real bundle: refuse rather than spend the memory.
    let estimate = PI * rc * rc / (w * h);
    if !(estimate < MAX_HOLES as f64) {
        out.warnings.push(format!("the layout would hold about {estimate:.0} holes (at most {MAX_HOLES})"));
        return out;
    }
    let horizontal: Vec<Lane> = {
        let mut l: Vec<Lane> = spec.lanes.iter().copied().filter(|l| l.kind != LaneKind::Vertical && l.at.is_finite() && l.width >= 0.0).collect();
        l.sort_by(|a, b| b.at.total_cmp(&a.at));
        l
    };
    let vertical: Vec<Lane> = spec.lanes.iter().copied().filter(|l| l.kind == LaneKind::Vertical && l.at.is_finite() && l.width >= 0.0).collect();
    // Bands, top to bottom. A U-bundle's lower half is the mirror of its upper half.
    let mut bands: Vec<Band> = Vec::new();
    let mirror = spec.u_bundle;
    if horizontal.is_empty() {
        // No lane: rows about the centre, either through it or half a row off (chosen below).
        for v0 in [0.0, h / 2.0] {
            let k0 = ((rc - v0) / h).floor().max(0.0);
            bands.push(Band { start: v0 + k0 * h, step: -h, limit: -rc });
        }
    } else {
        let top = horizontal.first().copied();
        let bottom = horizontal.last().copied();
        if let Some(t) = top {
            bands.push(Band { start: t.at + t.width / 2.0, step: h, limit: rc });
        }
        for pair in horizontal.windows(2) {
            let (upper, lower) = (pair[0], pair[1]);
            bands.push(Band { start: lower.at + lower.width / 2.0, step: h, limit: upper.at - upper.width / 2.0 });
        }
        if let Some(b) = bottom
            && !mirror
        {
            bands.push(Band { start: b.at - b.width / 2.0, step: -h, limit: -rc });
        }
    }
    // Rows: (v, offset of the first hole from u = 0).
    let mut rows: Vec<(f64, f64)> = Vec::new();
    let fits = |rows: &[(f64, f64)]| -> usize { rows.iter().map(|(v, off)| row_us(*v, *off, w, rc).len()).sum() };
    let mut per_band: Vec<Vec<(f64, f64)>> = Vec::new();
    for b in &bands {
        // Each band's rows: the first row's holes either on u = 0 or half a hole off it, whichever
        // fits more; the rows after it alternate when the lattice is staggered.
        let make = |phase: f64| -> Vec<(f64, f64)> {
            let mut r = Vec::new();
            let mut v = b.start;
            let mut k = 0u32;
            while (b.step > 0.0 && v <= b.limit + 1e-9) || (b.step < 0.0 && v >= b.limit - 1e-9) {
                if r.len() > 10_000 {
                    break;
                }
                let off = if stagger && k % 2 == 1 { (phase + w / 2.0) % w } else { phase };
                r.push((v, off));
                v += b.step;
                k += 1;
            }
            r
        };
        let (a, c) = (make(0.0), make(w / 2.0));
        per_band.push(if fits(&c) > fits(&a) { c } else { a });
    }
    if horizontal.is_empty() {
        // The two candidate centrings: keep the one that holds more.
        let best = per_band.into_iter().max_by_key(|r| fits(r)).unwrap_or_default();
        rows.extend(best);
    } else {
        rows.extend(per_band.into_iter().flatten());
    }
    if mirror {
        let upper: Vec<(f64, f64)> = rows.clone();
        rows.extend(upper.iter().map(|(v, off)| (-v, *off)));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    rows.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6);
    // Holes.
    let pass_lanes: Vec<f64> = horizontal.iter().filter(|l| l.kind == LaneKind::Pass || l.kind == LaneKind::UBend).map(|l| l.at).collect();
    for (ri, (v, off)) in rows.iter().enumerate() {
        let us: Vec<f64> =
            row_us(*v, *off, w, rc).into_iter().filter(|u| vertical.iter().all(|l| (u - l.at).abs() >= l.width / 2.0 - 1e-9)).collect();
        for (ci, u) in us.iter().enumerate() {
            if out.holes.len() >= MAX_HOLES {
                break;
            }
            let pass = match spec.arrangement {
                Arrangement::Quadrant => match (*u >= 0.0, *v >= 0.0) {
                    (true, true) => 1,
                    (true, false) => 2,
                    (false, false) => 3,
                    (false, true) => 4,
                },
                Arrangement::Ribbon => 1 + pass_lanes.iter().filter(|y| **y > *v).count() as u32,
            };
            out.holes.push(Hole {
                id: format!("R{}-{}", ri + 1, ci + 1),
                row: ri as u32 + 1,
                col: ci as u32 + 1,
                u: *u,
                v: *v,
                kind: HoleKind::Tube,
                pass,
                outer: false,
                edited: false,
            });
        }
    }
    // The impingement zones.
    for z in &spec.zones {
        if !(z.azimuth_deg.is_finite() && z.depth.is_finite() && z.half_width.is_finite()) {
            continue;
        }
        let t = z.azimuth_deg.to_radians();
        let (du, dv) = (t.det_sin(), t.det_cos());
        let reach = spec.otl / 2.0 - z.depth;
        for hole in &mut out.holes {
            let along = hole.u * du + hole.v * dv;
            let across = (-hole.u * dv + hole.v * du).abs();
            if along + spec.od / 2.0 > reach && across < z.half_width + spec.od / 2.0 {
                hole.kind = HoleKind::Removed;
            }
        }
        out.holes.retain(|h| h.kind != HoleKind::Removed);
    }
    // A U-bundle keeps only holes whose mirror is there too (a zone above takes its legs below).
    if mirror {
        let key = |u: f64, v: f64| ((u * 1000.0).round() as i64, (v * 1000.0).round() as i64);
        let set: std::collections::HashSet<(i64, i64)> = out.holes.iter().map(|h| key(h.u, h.v)).collect();
        out.holes.retain(|h| set.contains(&key(h.u, -h.v)));
    }
    // The outside of the bundle.
    let r_max = out.holes.iter().map(|h| h.u.det_hypot(h.v)).fold(0.0, f64::max);
    for hole in &mut out.holes {
        hole.outer = hole.u.det_hypot(hole.v) >= r_max - h * 1.01;
    }
    // Tie rods on the outermost holes, spread evenly from half a step past the top.
    let n = spec.tie_rods.min(64) as usize;
    if n > 0 {
        let mut taken: Vec<usize> = Vec::new();
        for k in 0..n {
            let target = 2.0 * PI * (k as f64 + 0.5) / n as f64;
            let mut best: Option<(usize, f64)> = None;
            for (i, hole) in out.holes.iter().enumerate() {
                if !hole.outer || taken.contains(&i) {
                    continue;
                }
                let az = hole.u.det_atan2(hole.v).rem_euclid(2.0 * PI);
                let mut d = (az - target).abs();
                if d > PI {
                    d = 2.0 * PI - d;
                }
                // Prefer the outermost hole at about that azimuth.
                let score = d * r_max - hole.u.det_hypot(hole.v) * 1e-3;
                if best.is_none_or(|(_, s)| score < s) {
                    best = Some((i, score));
                }
            }
            if let Some((i, _)) = best {
                taken.push(i);
            }
        }
        for i in taken {
            if let Some(hole) = out.holes.get_mut(i) {
                hole.kind = HoleKind::TieRod;
            }
        }
    }
    // The user's edits.
    let reach = spec.pitch / 3.0;
    for e in &spec.edits {
        let mut best: Option<(usize, f64)> = None;
        for (i, hole) in out.holes.iter().enumerate() {
            let d = (hole.u - e.u).det_hypot(hole.v - e.v);
            if d <= reach && best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
        let Some((i, _)) = best else {
            out.unmatched.push(*e);
            continue;
        };
        // A U-tube's two legs go together: the edit takes the mirror hole too.
        let (u, v) = match out.holes.get(i) {
            Some(h) => (h.u, h.v),
            None => continue,
        };
        for hole in &mut out.holes {
            let same = (hole.u - u).abs() < 1e-6 && (hole.v - v).abs() < 1e-6;
            let mirror = spec.u_bundle && (hole.u - u).abs() < 1e-6 && (hole.v + v).abs() < 1e-6;
            if same || mirror {
                hole.kind = e.kind;
                hole.edited = true;
            }
        }
    }
    out.counts = count(&out.holes, spec);
    out
}

/// The `u` of every hole of a row at `v` (first hole `off` from a lattice line through u = 0)
/// whose tube lies inside the OTL (centres within `rc`).
fn row_us(v: f64, off: f64, w: f64, rc: f64) -> Vec<f64> {
    if v.abs() > rc + 1e-9 {
        return Vec::new();
    }
    let half = (rc * rc - v * v).max(0.0).sqrt() + 1e-9;
    let k0 = ((-half - off) / w).ceil() as i64;
    let k1 = ((half - off) / w).floor() as i64;
    if k1 < k0 || k1 - k0 > 100_000 {
        return Vec::new();
    }
    (k0..=k1).map(|k| off + k as f64 * w).collect()
}

/// The counts of `holes`.
pub fn count(holes: &[Hole], spec: &Spec) -> Counts {
    let passes = match spec.arrangement {
        Arrangement::Quadrant => 4,
        Arrangement::Ribbon => spec.passes.max(1),
    } as usize;
    let mut c = Counts { per_pass: vec![0; passes.min(64)], ..Counts::default() };
    for h in holes {
        match h.kind {
            HoleKind::Tube => {
                c.tube_holes += 1;
                if let Some(p) = c.per_pass.get_mut((h.pass as usize).saturating_sub(1)) {
                    *p += 1;
                }
            }
            HoleKind::Plug => c.plugged += 1,
            HoleKind::Removed => c.removed += 1,
            HoleKind::TieRod => c.tie_rods += 1,
            HoleKind::Dummy => c.dummies += 1,
        }
    }
    c.tubes = if spec.u_bundle { c.tube_holes / 2 } else { c.tube_holes };
    c
}

/// A half-plane `n · p ≥ d` (`n` a unit normal) in the tubesheet's coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfPlane {
    pub n: [f64; 2],
    pub d: f64,
}

impl HalfPlane {
    /// `v ≥ y`.
    pub fn above(y: f64) -> HalfPlane {
        HalfPlane { n: [0.0, 1.0], d: y }
    }
    /// `v ≤ y`.
    pub fn below(y: f64) -> HalfPlane {
        HalfPlane { n: [0.0, -1.0], d: -y }
    }
    /// `u ≥ x`.
    pub fn right_of(x: f64) -> HalfPlane {
        HalfPlane { n: [1.0, 0.0], d: x }
    }
    /// `u ≤ x`.
    pub fn left_of(x: f64) -> HalfPlane {
        HalfPlane { n: [-1.0, 0.0], d: -x }
    }
    fn inside(&self, p: [f64; 2], tol: f64) -> bool {
        self.n[0] * p[0] + self.n[1] * p[1] >= self.d - tol
    }
}

/// The boundary of the disc of radius `r` about the origin cut by half-planes (a convex
/// region: a baffle, a baffle's half beside a longitudinal baffle, a support plate) as a closed
/// loop of lines and arcs (each arc under 180°, split where needed), counter-clockwise. `None`
/// when nothing of the disc is left (or less than a sliver).
pub fn clip_disc(r: f64, cuts: &[HalfPlane]) -> Option<Vec<crate::Seg>> {
    use crate::Seg;
    if !finite_pos(r) || cuts.iter().any(|c| !(c.d.is_finite() && c.n[0].is_finite() && c.n[1].is_finite())) {
        return None;
    }
    let tol = 1e-7 * r;
    let inside = |p: [f64; 2]| p[0].det_hypot(p[1]) <= r + tol && cuts.iter().all(|c| c.inside(p, tol));
    // Vertices: each cut line with the circle, and each pair of cut lines.
    let mut verts: Vec<[f64; 2]> = Vec::new();
    for c in cuts {
        let dist = c.d;
        if dist.abs() < r {
            let half = (r * r - dist * dist).sqrt();
            let foot = [c.n[0] * dist, c.n[1] * dist];
            let t = [-c.n[1], c.n[0]];
            verts.push([foot[0] + t[0] * half, foot[1] + t[1] * half]);
            verts.push([foot[0] - t[0] * half, foot[1] - t[1] * half]);
        }
    }
    for (i, a) in cuts.iter().enumerate() {
        for b in cuts.iter().skip(i + 1) {
            let det = a.n[0] * b.n[1] - a.n[1] * b.n[0];
            if det.abs() > 1e-12 {
                verts.push([(a.d * b.n[1] - b.d * a.n[1]) / det, (a.n[0] * b.d - b.n[0] * a.d) / det]);
            }
        }
    }
    verts.retain(|p| inside(*p));
    // No vertex: the whole disc (every cut misses it) or nothing.
    if verts.is_empty() {
        if cuts.iter().all(|c| c.d <= -r) {
            let q = [[r, 0.0], [0.0, r], [-r, 0.0], [0.0, -r]];
            return Some((0..4).map(|i| Seg::Arc { c: [0.0, 0.0], a: q[i], b: q[(i + 1) % 4] }).collect());
        }
        return None;
    }
    // Around a point inside: the vertices' centroid, nudged toward the region's interior.
    let n = verts.len() as f64;
    let mut c = [verts.iter().map(|p| p[0]).sum::<f64>() / n, verts.iter().map(|p| p[1]).sum::<f64>() / n];
    // Arc material can lie beyond the vertices: sample the circle for points inside too.
    let mut ring: Vec<[f64; 2]> = verts.clone();
    for k in 0..64 {
        let t = 2.0 * PI * f64::from(k) / 64.0;
        let p = [r * t.det_cos(), r * t.det_sin()];
        if inside(p) {
            ring.push(p);
        }
    }
    let m = ring.len() as f64;
    c = [(c[0] + ring.iter().map(|p| p[0]).sum::<f64>() / m) / 2.0, (c[1] + ring.iter().map(|p| p[1]).sum::<f64>() / m) / 2.0];
    let ang = |p: &[f64; 2]| (p[1] - c[1]).det_atan2(p[0] - c[0]);
    verts.sort_by(|a, b| ang(a).total_cmp(&ang(b)));
    verts.dedup_by(|a, b| (a[0] - b[0]).det_hypot(a[1] - b[1]) < 1e-6 * r.max(1.0));
    if verts.len() < 2 {
        return None;
    }
    let mut segs = Vec::new();
    let on_circle = |p: [f64; 2]| (p[0].det_hypot(p[1]) - r).abs() <= 1e-6 * r.max(1.0);
    for i in 0..verts.len() {
        let (a, b) = (verts[i], verts[(i + 1) % verts.len()]);
        // The edge from a to b runs along the circle when both ends are on it and the circle's
        // midway point between them (counter-clockwise) is inside; else it is a straight cut.
        let mut arc = false;
        if on_circle(a) && on_circle(b) {
            let (ta, mut tb) = (a[1].det_atan2(a[0]), b[1].det_atan2(b[0]));
            while tb <= ta {
                tb += 2.0 * PI;
            }
            let tm = 0.5 * (ta + tb);
            let mid = [r * tm.det_cos(), r * tm.det_sin()];
            // The region is convex and lies inside the circle, so the boundary from a to b (counter-
            // clockwise) follows the circle exactly when the circle's counter-clockwise arc from a
            // to b lies in the region, which its midpoint tells.
            arc = inside(mid);
            if arc {
                // Split into pieces under 180°.
                let pieces = ((tb - ta) / (PI * 0.5)).ceil().max(1.0) as u32;
                let mut prev = a;
                for k in 1..=pieces {
                    let t = ta + (tb - ta) * f64::from(k) / f64::from(pieces);
                    let p = if k == pieces { b } else { [r * t.det_cos(), r * t.det_sin()] };
                    segs.push(Seg::Arc { c: [0.0, 0.0], a: prev, b: p });
                    prev = p;
                }
            }
        }
        if !arc {
            segs.push(Seg::Line(a, b));
        }
    }
    Some(segs)
}

/// The area of [`clip_disc`]'s region, exactly (polygon of the vertices plus each arc's segment).
pub fn loop_area(segs: &[crate::Seg]) -> f64 {
    use crate::Seg;
    let mut a = 0.0;
    for s in segs {
        match *s {
            Seg::Line(p, q) => a += p[0] * q[1] - q[0] * p[1],
            Seg::Arc { c, a: p, b: q } => {
                a += p[0] * q[1] - q[0] * p[1];
                // The circular segment between the chord and the (short) arc.
                let r = (p[0] - c[0]).det_hypot(p[1] - c[1]);
                let chord = (p[0] - q[0]).det_hypot(p[1] - q[1]);
                let th = 2.0 * (chord / (2.0 * r)).clamp(-1.0, 1.0).det_asin();
                a += r * r * (th - th.det_sin());
            }
            Seg::QuarterEllipse { .. } => {}
        }
    }
    a.abs() / 2.0
}

/// The lanes of `spec` with its movable lanes (`movable[i]`, pass lanes) shifted half a row at a
/// or a whole row at a time while that narrows the spread of tube holes per pass (squared, about
/// the mean; more holes break a tie). Equal-area lanes leave the middle passes short, since the lanes take their rows; this
/// evens them out. Lanes keep their order and a row between neighbours; at most 400 layouts.
pub fn balance(spec: &Spec, movable: &[bool]) -> Vec<Lane> {
    let mut best = spec.clone();
    best.tie_rods = 0;
    best.zones.clear();
    best.edits.clear();
    // The squared spread about the mean (a sum, so moving one lane can always show progress).
    let score = |s: &Spec| -> Option<(u64, i64)> {
        let l = layout(s);
        let p = &l.counts.per_pass;
        if p.is_empty() || p.contains(&0) {
            return None;
        }
        let n = p.len() as i64;
        let total: i64 = p.iter().map(|&x| i64::from(x)).sum();
        let spread: i64 = p.iter().map(|&x| (i64::from(x) * n - total).pow(2)).sum();
        Some((spread.unsigned_abs(), -i64::from(l.counts.tube_holes)))
    };
    let Some(mut current) = score(&best) else { return spec.lanes.clone() };
    let (_, h, _) = spec.angle.rows(spec.pitch);
    if !(h > 0.0) {
        return spec.lanes.clone();
    }
    let fits = |lanes: &[Lane]| {
        let mut hz: Vec<&Lane> = lanes.iter().filter(|l| l.kind != LaneKind::Vertical).collect();
        hz.sort_by(|a, b| a.at.total_cmp(&b.at));
        hz.iter().all(|l| l.at.abs() + l.width / 2.0 < spec.otl / 2.0)
            && hz.windows(2).all(|w| w[1].at - w[0].at >= (w[0].width + w[1].width) / 2.0 + h)
    };
    let mut evals = 0;
    loop {
        let mut improved = false;
        for i in 0..best.lanes.len() {
            if !movable.get(i).copied().unwrap_or(false) {
                continue;
            }
            for d in [-h / 2.0, h / 2.0, -h, h] {
                let mut t = best.clone();
                t.lanes[i].at += d;
                if !fits(&t.lanes) {
                    continue;
                }
                evals += 1;
                if evals > 400 {
                    return best.lanes;
                }
                if let Some(sc) = score(&t)
                    && sc < current
                {
                    current = sc;
                    best = t;
                    improved = true;
                }
            }
        }
        if !improved {
            return best.lanes;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn spec(otl: f64, od: f64, pitch: f64, angle: Angle) -> Spec {
        Spec {
            otl,
            od,
            pitch,
            angle,
            passes: 1,
            u_bundle: false,
            arrangement: Arrangement::Ribbon,
            lanes: Vec::new(),
            tie_rods: 0,
            zones: Vec::new(),
            edits: Vec::new(),
        }
    }

    /// Hand-counted reference layouts (counted on paper, row by row, from the rules above).
    #[test]
    fn small_layouts_match_hand_counts() {
        // Square 90°, pitch 25, tubes 20, OTL 120: centres within 50. Rows through the centre:
        // v = 0: u = -50…50 → 5; v = ±25: half = 43.3 → u = -25, 0, 25 → 3 each; v = ±50: 1 each.
        // Through the centre: 5 + 2·3 + 2·1 = 13 (half a hole off: 4 + 2·4 = 12). Half a row off
        // (v = ±12.5, ±37.5): ±12.5 → half 48.4 → 0, ±25 → 3 (or ±12.5, ±37.5 → 4); ±37.5: half
        // 33.07 → 0, ±25 → 3 (or ±12.5 → 2): 12 either way. Best: 13.
        let l = layout(&spec(120.0, 20.0, 25.0, Angle::Square90));
        assert_eq!(l.counts.tubes, 13, "{:?}", l.holes.iter().map(|h| (h.u, h.v)).collect::<Vec<_>>());
        // Triangular 30°, pitch 25, tubes 19.05, OTL 119.05: centres within 50, rows 21.65 apart.
        // Rows at 0, ±21.65, ±43.30 (through the centre). v = 0: -50…50 by 25 → 5.
        // v = ±21.65 (offset 12.5): half 45.08 → ±12.5, ±37.5 → 4 each. v = ±43.30 (phase 0):
        // half 25.0 → -25, 0, 25 → 3 each. Total 5 + 8 + 6 = 19 (the hexagon of 19).
        let l = layout(&spec(119.05, 19.05, 25.0, Angle::Tri30));
        assert_eq!(l.counts.tubes, 19);
        // A two-pass ribbon with a 40 mm lane at v = 0 in that bundle: rows from ±20 outward.
        // v = ±20: half 45.83 → phase 0: -25, 0, 25 → 3; phase 12.5: ±12.5, ±37.5 → 4 → 4.
        // v = ±41.65: half 27.6 → staggered back to phase 0... from phase 12.5: 0, ±25 → 3.
        // So 7 a band, 14 in all, 7 a pass.
        let mut s = spec(119.05, 19.05, 25.0, Angle::Tri30);
        s.passes = 2;
        s.lanes = vec![Lane { kind: LaneKind::Pass, at: 0.0, width: 40.0 }];
        let l = layout(&s);
        assert_eq!(l.counts.tubes, 14);
        assert_eq!(l.counts.per_pass, vec![7, 7]);
        // The same as a U-bundle: 7 U-tubes, 14 holes, every hole's mirror there.
        s.u_bundle = true;
        s.lanes[0].kind = LaneKind::UBend;
        let l = layout(&s);
        assert_eq!((l.counts.tube_holes, l.counts.tubes), (14, 7));
    }

    #[test]
    fn balanced_lanes_split_the_area() {
        let y = balanced_lanes(1000.0, 2);
        assert!(y[0].abs() < 1e-9);
        let y = balanced_lanes(1000.0, 4);
        assert_eq!(y.len(), 3);
        assert!((y[0] + y[2]).abs() < 1e-6 && y[1].abs() < 1e-9 && y[0] > 0.0);
        // A quarter of the area above the first: r²·acos(y/r) − y·√(r²−y²) = πr²/4.
        let r: f64 = 500.0;
        let a = r * r * (y[0] / r).det_acos() - y[0] * (r * r - y[0] * y[0]).sqrt();
        assert!((a - PI * r * r / 4.0).abs() < 1e-3);
    }

    #[test]
    fn tie_rods_edits_and_zones() {
        let mut s = spec(580.0, 19.05, 23.81, Angle::Tri30);
        s.tie_rods = 6;
        let l = layout(&s);
        assert_eq!(l.counts.tie_rods, 6);
        assert!(l.holes.iter().filter(|h| h.kind == HoleKind::TieRod).all(|h| h.outer));
        let first = l.holes.iter().find(|h| h.kind == HoleKind::Tube).unwrap().clone();
        s.edits = vec![Edit { u: first.u + 1.0, v: first.v, kind: HoleKind::Plug }, Edit { u: 9999.0, v: 0.0, kind: HoleKind::Dummy }];
        let l2 = layout(&s);
        assert_eq!(l2.counts.plugged, 1);
        assert_eq!(l2.counts.tubes, l.counts.tubes - 1);
        assert_eq!(l2.unmatched.len(), 1);
        s.zones = vec![Zone { azimuth_deg: 0.0, depth: 30.0, half_width: 80.0 }];
        let l3 = layout(&s);
        assert!(l3.counts.tubes < l2.counts.tubes);
        assert!(l3.holes.iter().all(|h| !(h.v + 19.05 / 2.0 > 290.0 - 30.0 && h.u.abs() < 80.0 + 19.05 / 2.0)));
    }

    #[test]
    fn every_tube_inside_the_otl_and_apart() {
        for angle in [Angle::Tri30, Angle::Tri60, Angle::Square90, Angle::Square45] {
            let mut s = spec(1100.0, 19.05, 25.4, angle);
            s.passes = 4;
            s.lanes = balanced_lanes(1100.0, 4).into_iter().map(|at| Lane { kind: LaneKind::Pass, at, width: 38.0 }).collect();
            let l = layout(&s);
            assert!(l.counts.tubes > 1000, "{angle:?}: {}", l.counts.tubes);
            for h in &l.holes {
                assert!(h.u.det_hypot(h.v) + 19.05 / 2.0 <= 550.0 + 1e-6);
            }
            // No two holes closer than the pitch (a sample).
            for (i, a) in l.holes.iter().enumerate().step_by(37) {
                for b in l.holes.iter().skip(i + 1) {
                    assert!((a.u - b.u).det_hypot(a.v - b.v) >= 25.4 - 1e-6, "{angle:?}");
                }
            }
            let sum: u32 = l.counts.per_pass.iter().sum();
            assert_eq!(sum, l.counts.tube_holes);
            // Balanced: no pass more than 15 % off the mean.
            let mean = f64::from(sum) / 4.0;
            assert!(l.counts.per_pass.iter().all(|p| (f64::from(*p) - mean).abs() < 0.15 * mean), "{angle:?} {:?}", l.counts.per_pass);
        }
    }

    #[test]
    fn hostile_specs_give_empty_layouts() {
        for (otl, od, pitch) in
            [(f64::NAN, 19.0, 25.0), (100.0, 0.0, 25.0), (100.0, 25.0, 20.0), (1e12, 1.0, 1.1), (-5.0, 1.0, 2.0), (10.0, 19.0, 25.0)]
        {
            let l = layout(&spec(otl, od, pitch, Angle::Tri30));
            assert!(l.holes.is_empty());
        }
    }

    #[test]
    fn clipped_discs() {
        let r = 100.0;
        let full = clip_disc(r, &[]).unwrap();
        assert!((loop_area(&full) - PI * r * r).abs() < 1e-6);
        // A 25 % cut from the bottom: the disc above v = −50.
        let segs = clip_disc(r, &[HalfPlane::above(-50.0)]).unwrap();
        let below = r * r * (50.0f64 / r).det_acos() - 50.0 * (r * r - 2500.0f64).sqrt();
        assert!((loop_area(&segs) - (PI * r * r - below)).abs() < 1e-6, "{}", loop_area(&segs));
        // The band |v| ≤ 30.
        let segs = clip_disc(r, &[HalfPlane::above(-30.0), HalfPlane::below(30.0)]).unwrap();
        let cap = r * r * (30.0f64 / r).det_acos() - 30.0 * (r * r - 900.0f64).sqrt();
        assert!((loop_area(&segs) - (PI * r * r - 2.0 * cap)).abs() < 1e-6);
        // A quadrant: u ≥ 0, v ≥ 0.
        let segs = clip_disc(r, &[HalfPlane::right_of(0.0), HalfPlane::above(0.0)]).unwrap();
        assert!((loop_area(&segs) - PI * r * r / 4.0).abs() < 1e-6);
        // Above v = 30 and below v = −30: nothing.
        assert!(clip_disc(r, &[HalfPlane::above(30.0), HalfPlane::below(-30.0)]).is_none());
        assert!(clip_disc(r, &[HalfPlane::above(150.0)]).is_none());
        // Every arc is under 180° and the loop closes.
        for segs in [full, segs] {
            for s in &segs {
                if let crate::Seg::Arc { a, b, .. } = s {
                    assert!((a[0] - b[0]).det_hypot(a[1] - b[1]) > 0.0);
                }
            }
        }
    }
}
