// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The exchanger's sheets drawn from its exact layout (Plan-2 F2.1, F2.2): the TEMA data table on
//! the GA, the tubesheet layout, the baffles and support plates, and the bundle. They come from
//! `triya-hx`'s layout engine and bundle (the same holes, plates and BOM the 3D bundle is built
//! from), whatever level of detail the 3D model shows, so thousands of holes draw at once (plan
//! §8: "diagrams the solid can't show well ... are drawn as sheet sketches straight from the
//! analytic model").
//!
//! Tubesheet coordinates are `triya-hx`'s (u, v): seen from the front head, u to the right and v
//! up. The bundle's side view has the axis (`z`, world X) to the right and v up, as the GA's
//! elevation shows it.
//!
//! Only entered values, the derived defaults the exchanger reports and counts of the layout are
//! written: nothing is calculated (owner decision, 2026-12-01).

use cad_geom::det::DetMath as _;
use std::f64::consts::{FRAC_PI_4, PI, TAU};

use triya_drawing::fmt::{deg, mm, num};
use triya_drawing::model::{DimKind, Dimension, Edge, Label, LabelStyle, Layer, LineStyle, P2, StyledEdge, Table, TableKind, View, ViewKind};
use triya_drawing::tables::{MAX_ROWS, fit_columns};
use triya_drawing::vessel_views::VesselModel;
use triya_hx::bundle::{self, BaffleKind, BomLine, Bundle, CutOrientation, PlateKind};
use triya_hx::designation::Rear;
use triya_hx::model::{Hx, HxSpec};
use triya_shapes::tubesheet::{HalfPlane, HoleKind, LaneKind};
use triya_vessel::emit::Seg;
use triya_vessel::eval::Detail;

/// An exchanger as its sheets need it.
#[derive(Clone, Debug)]
pub struct HxSet {
    pub hx: Hx,
    pub b: Bundle,
    pub bom: Vec<BomLine>,
    /// The vessel's id (marks and titles).
    pub tag: String,
}

/// The exchanger of the vessel model, if it is one: `Some(Err)` when its block or bundle does not
/// resolve (the sheets are left out with a warning).
pub fn of(m: &VesselModel) -> Option<Result<HxSet, String>> {
    let read = HxSpec::of(&m.doc)?;
    Some((|| {
        let (d, spec) = read.map_err(|e| e.to_string())?;
        let hx = spec.resolve(d).map_err(|e| e.to_string())?;
        let b = bundle::resolve(&hx, &m.doc, &m.r).map_err(|e| e.to_string())?;
        let bom = bundle::bom(&b, &hx, &m.doc);
        Ok(HxSet { hx, b, bom, tag: m.doc.id.clone() })
    })())
}

fn kind_word(k: BaffleKind) -> &'static str {
    match k {
        BaffleKind::SingleSegmental => "SINGLE SEGMENTAL",
        BaffleKind::DoubleSegmental => "DOUBLE SEGMENTAL",
        BaffleKind::SupportPlates => "SUPPORT PLATES",
        BaffleKind::None => "NONE",
    }
}

fn row(t: &mut Table, k: &str, v: impl Into<String>) {
    t.rows.push(vec![k.to_string(), v.into()]);
}

/// The exchanger's data for the GA: what the designation, the block and the layout say.
pub fn tema_table(x: &HxSet) -> Table {
    let (hx, b) = (&x.hx, &x.b);
    let mut t = Table::new(TableKind::Other, "TEMA DATA", &["ITEM", "VALUE"], &[]);
    row(&mut t, "TEMA TYPE", format!("{} {}-{}", hx.d, mm(hx.id), mm(hx.l)));
    row(&mut t, "SHELL ID x THK", format!("{} x {}", mm(hx.id), num(hx.t)));
    if let Some(k) = hx.kettle_id {
        row(&mut t, "KETTLE ID", mm(k));
    }
    let c = &b.layout.counts;
    let tubes = if b.u_bend { format!("{} U-TUBES ({} HOLES)", c.tubes, c.tube_holes) } else { format!("{}", c.tubes) };
    row(&mut t, "TUBES", tubes);
    row(&mut t, "TUBE OD x WALL x LENGTH", format!("{} x {} x {}", num(hx.tubes.od_mm), num(hx.tube_wall), mm(hx.l)));
    row(&mut t, "PITCH / LAYOUT", format!("{} / {}", num(hx.pitch), deg(hx.tubes.layout_deg)));
    row(&mut t, "TUBE PASSES", hx.tubes.passes.to_string());
    row(&mut t, "OTL", mm(hx.otl));
    let n_baffles = b.plates.iter().filter(|p| p.kind == PlateKind::Baffle).count();
    let n_support = b.plates.len() - n_baffles;
    let mut baffles = format!("{} {}", n_baffles, kind_word(b.baffle_kind));
    if b.baffle_kind != BaffleKind::SupportPlates && b.baffle_kind != BaffleKind::None {
        baffles.push_str(&format!(", CUT {}% {}", num(b.cut_pct), if b.orientation == CutOrientation::Vertical { "VERTICAL" } else { "HORIZONTAL" }));
    }
    row(&mut t, "BAFFLES", baffles);
    if n_support > 0 {
        row(&mut t, "SUPPORT PLATES", n_support.to_string());
    }
    row(&mut t, "BAFFLE SPACING IN / CENTRAL / OUT", format!("{} / {} / {}", mm(b.inlet), mm(spacing_of(b)), mm(b.outlet)));
    row(&mut t, "BAFFLE OD x THK", format!("{} x {}", num(b.baffle_od), num(b.plate_thk)));
    row(&mut t, "TIE RODS", format!("{} x DIA {}", c.tie_rods, num(b.tie_rod_d)));
    if !b.strips.is_empty() {
        row(&mut t, "SEALING STRIPS (PAIRS)", (b.strips.len() / 2).to_string());
    }
    if !b.impingement.is_empty() {
        let under: Vec<&str> = b.impingement.iter().map(|i| i.nozzle.as_str()).collect();
        row(&mut t, "IMPINGEMENT PLATE", format!("UNDER {}", under.join(", ")));
    }
    row(&mut t, "TUBESHEET THK", num(hx.ts));
    if let Some((kind, h, n, thk)) = &hx.joint {
        row(&mut t, "EXPANSION JOINT", format!("{kind:?} H {} x {n} x {}", mm(*h), num(*thk)).to_ascii_uppercase());
    }
    if let Some((units, spacing)) = hx.stacked {
        row(&mut t, "STACKED UNITS", format!("{units} AT {} CRS", mm(spacing)));
    }
    let weight: f64 = x.bom.iter().map(|l| l.weight_kg).sum();
    row(&mut t, "BUNDLE WEIGHT (EMPTY)", format!("{} kg", num(triya_drawing::bom_round(weight))));
    row(&mut t, "LEVEL OF DETAIL (3D)", hx.lod.word().to_ascii_uppercase());
    fit_columns(&mut t, 12.0, 120.0);
    t
}

/// The central baffle spacing as built (the plates' pitch between the first and last baffle).
fn spacing_of(b: &Bundle) -> f64 {
    let zs: Vec<f64> = b.plates.iter().filter(|p| p.kind == PlateKind::Baffle).map(|p| p.z).collect();
    match (zs.first(), zs.last()) {
        (Some(f), Some(l)) if zs.len() > 1 => (l - f) / (zs.len() - 1) as f64 - b.plate_thk,
        _ => b.spacing,
    }
}

fn circle(c: P2, r: f64, layer: Layer) -> StyledEdge {
    StyledEdge::new(Edge::Circle { center: c, radius: r }, layer)
}

fn line(a: P2, b: P2, layer: Layer) -> StyledEdge {
    StyledEdge::line(a, b, layer)
}

fn label(at: P2, text: impl Into<String>, height: f64) -> Label {
    let mut l = Label::note(at, text);
    l.height = height;
    l
}

/// One hole's symbol (seen from the front): a tube a circle, a plugged hole a circle crossed, a tie
/// rod a circle with a cross and a smaller ring, a dummy tube a dashed circle.
fn hole_symbol(v: &mut View, c: P2, r: f64, kind: HoleKind) {
    match kind {
        HoleKind::Tube => v.edges.push(circle(c, r, Layer::Visible)),
        HoleKind::Plug => {
            v.edges.push(circle(c, r, Layer::Visible));
            let k = r * FRAC_PI_4.det_cos();
            v.edges.push(line(P2::new(c.x - k, c.y - k), P2::new(c.x + k, c.y + k), Layer::Visible));
            v.edges.push(line(P2::new(c.x - k, c.y + k), P2::new(c.x + k, c.y - k), Layer::Visible));
        }
        HoleKind::TieRod => {
            v.edges.push(circle(c, r, Layer::Visible));
            v.edges.push(circle(c, r * 0.55, Layer::Visible));
            v.edges.push(line(P2::new(c.x - r * 1.3, c.y), P2::new(c.x + r * 1.3, c.y), Layer::Visible));
            v.edges.push(line(P2::new(c.x, c.y - r * 1.3), P2::new(c.x, c.y + r * 1.3), Layer::Visible));
        }
        HoleKind::Dummy => v.edges.push(circle(c, r, Layer::Hidden)),
        HoleKind::Removed => {}
    }
}

/// The tubesheet layout seen from the front head at `scale`: shell, OTL, lanes, every hole by
/// kind, the pass numbers, the pitch and a legend.
pub fn tubesheet_view(x: &HxSet, scale: f64) -> View {
    let (hx, b) = (&x.hx, &x.b);
    let mut v = View::new("tubesheet", P2::default(), scale);
    v.kind = ViewKind::Detail;
    v.title = "TUBESHEET LAYOUT (SEEN FROM THE FRONT HEAD)".into();
    let rs = hx.id / 2.0;
    let ro = hx.otl / 2.0;
    v.edges.push(circle(P2::default(), rs, Layer::Visible));
    v.edges.push(circle(P2::default(), ro, Layer::Hidden));
    let reach = rs + 8.0 / scale;
    v.edges.push(line(P2::new(-reach, 0.0), P2::new(reach, 0.0), Layer::Center));
    v.edges.push(line(P2::new(0.0, -reach), P2::new(0.0, reach), Layer::Center));
    // Lanes: the partition plate's line across the shell (vertical lanes up and down).
    for l in &b.layout.lanes {
        if l.at.abs() >= rs {
            continue;
        }
        let half = (rs * rs - l.at * l.at).sqrt();
        let (a, c) =
            if l.kind == LaneKind::Vertical { (P2::new(l.at, -half), P2::new(l.at, half)) } else { (P2::new(-half, l.at), P2::new(half, l.at)) };
        v.edges.push(StyledEdge { style: LineStyle::Phantom, ..line(a, c, Layer::Center) });
    }
    let r = b.od / 2.0;
    for h in &b.layout.holes {
        hole_symbol(&mut v, P2::new(h.u, h.v), r, h.kind);
    }
    // Pass numbers in a balloon at the middle of each pass's holes.
    let passes = b.layout.counts.per_pass.len() as u32;
    for p in 1..=passes {
        let pts: Vec<P2> = b.layout.holes.iter().filter(|h| h.pass == p && h.kind != HoleKind::Removed).map(|h| P2::new(h.u, h.v)).collect();
        if pts.is_empty() {
            continue;
        }
        let n = pts.len() as f64;
        let c = P2::new(pts.iter().map(|q| q.x).sum::<f64>() / n, pts.iter().map(|q| q.y).sum::<f64>() / n);
        // Beside the bundle on the right, a leader to the pass's middle.
        let at = P2::new(rs + 14.0 / scale, c.y);
        v.labels.push(Label { at, text: format!("PASS {p}"), leader: Some(c), style: LabelStyle::Mark, height: 3.5, angle: 0.0 });
    }
    // Diameters: shell and OTL, at 135° and 225°.
    let dia = |radius: f64, a: f64, text: String| Dimension {
        kind: DimKind::Diameter { center: P2::default(), radius, text_at: P2::new(a.det_cos(), a.det_sin()).mul(rs + 12.0 / scale) },
        text,
        source: String::new(),
        text_at: None,
    };
    v.dimensions.push(dia(rs, 0.75 * PI, format!("SHELL ID {}", mm(hx.id))));
    v.dimensions.push(dia(ro, 1.25 * PI, format!("OTL {}", mm(hx.otl))));
    // The pitch between the two tube holes nearest the centre that are a hole pitch apart.
    let tubes: Vec<&triya_shapes::tubesheet::Hole> = b.layout.holes.iter().filter(|h| h.kind == HoleKind::Tube).collect();
    let near = tubes
        .iter()
        .filter_map(|h| {
            let next = tubes.iter().find(|o| o.row == h.row && ((o.u - h.u) - b.layout.hole_pitch).abs() < 1e-6)?;
            Some((h.u.det_hypot(h.v), *h, *next))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, a, c)) = near {
        let y = a.v + r + 6.0 / scale;
        v.dimensions.push(Dimension::linear(
            P2::new(a.u, a.v),
            P2::new(c.u, c.v),
            P2::new(a.u, y),
            P2::new(1.0, 0.0),
            num(b.layout.hole_pitch),
            "tubes.pitch_mm",
        ));
    }
    // Legend under the right of the shell.
    let mut y = -rs + 4.0 * 7.0 / scale;
    let lx = rs + 18.0 / scale;
    let legend = [(HoleKind::Tube, "TUBE"), (HoleKind::Plug, "PLUGGED"), (HoleKind::TieRod, "TIE ROD"), (HoleKind::Dummy, "DUMMY TUBE")];
    let sym = 2.0 / scale;
    for (k, word) in legend {
        hole_symbol(&mut v, P2::new(lx, y), sym, k);
        let mut l = label(P2::new(lx + 4.0 / scale + triya_drawing::plot::text_width(word, 2.5) / 2.0 / scale, y), word, 2.5);
        l.style = LabelStyle::Note;
        v.labels.push(l);
        y -= 7.0 / scale;
    }
    v
}

/// The tube layout's counts and data.
pub fn layout_table(x: &HxSet) -> Table {
    let (hx, b) = (&x.hx, &x.b);
    let c = &b.layout.counts;
    let mut t = Table::new(TableKind::Other, "TUBE LAYOUT", &["ITEM", "VALUE"], &[]);
    row(&mut t, "TEMA TYPE", format!("{} {}-{}", hx.d, mm(hx.id), mm(hx.l)));
    row(&mut t, "TUBE OD x WALL", format!("{} x {}", num(b.od), num(b.wall)));
    row(&mut t, "PITCH / LAYOUT", format!("{} / {}", num(hx.pitch), deg(hx.tubes.layout_deg)));
    row(&mut t, "ROW PITCH / HOLE PITCH", format!("{} / {}", num(b.layout.row_pitch), num(b.layout.hole_pitch)));
    row(&mut t, "OTL", mm(hx.otl));
    row(&mut t, "TUBE PASSES", hx.tubes.passes.to_string());
    if b.u_bend {
        row(&mut t, "U-TUBES", c.tubes.to_string());
        row(&mut t, "TUBE HOLES", c.tube_holes.to_string());
    } else {
        row(&mut t, "TUBES", c.tubes.to_string());
    }
    for (i, n) in c.per_pass.iter().enumerate() {
        row(&mut t, &format!("HOLES IN PASS {}", i + 1), n.to_string());
    }
    row(&mut t, "TIE RODS", format!("{} x DIA {}", c.tie_rods, num(b.tie_rod_d)));
    row(&mut t, "PLUGGED HOLES", c.plugged.to_string());
    row(&mut t, "DUMMY TUBES", c.dummies.to_string());
    row(&mut t, "REMOVED POSITIONS", c.removed.to_string());
    for l in &b.layout.lanes {
        let word = match l.kind {
            LaneKind::Pass => "PASS LANE",
            LaneKind::UBend => "U-BEND LANE",
            LaneKind::Longitudinal => "LONG. BAFFLE LANE",
            LaneKind::Vertical => "VERTICAL LANE",
        };
        let at = if l.kind == LaneKind::Vertical { format!("U {}", num(l.at)) } else { format!("V {}", num(l.at)) };
        row(&mut t, word, format!("{} WIDE AT {at}", num(l.width)));
    }
    fit_columns(&mut t, 12.0, 100.0);
    t
}

/// A piece's outline (the piece's segments, arcs under 180° either way round).
fn seg_edge(s: &Seg) -> Edge {
    match *s {
        Seg::Line(a, b) => Edge::Line { a: P2::new(a[0], a[1]), b: P2::new(b[0], b[1]) },
        Seg::Arc { c, a, b } => {
            let (t0, t1) = ((a[1] - c[1]).det_atan2(a[0] - c[0]), (b[1] - c[1]).det_atan2(b[0] - c[0]));
            let radius = (a[0] - c[0]).det_hypot(a[1] - c[1]);
            let mut sweep = t1 - t0;
            while sweep < 0.0 {
                sweep += TAU;
            }
            let (start, end) = if sweep <= PI { (t0, t1) } else { (t1, t0) };
            Edge::Arc { center: P2::new(c[0], c[1]), radius, start, end }
        }
        Seg::QuarterEllipse { a, b, apex } => {
            let c = [a[0] + b[0] - apex[0], a[1] + b[1] - apex[1]];
            let pts = (0..=16)
                .map(|i| {
                    let t = f64::from(i) / 16.0 * PI / 2.0;
                    P2::new(
                        c[0] + (a[0] - c[0]) * t.det_cos() + (b[0] - c[0]) * t.det_sin(),
                        c[1] + (a[1] - c[1]) * t.det_cos() + (b[1] - c[1]) * t.det_sin(),
                    )
                })
                .collect();
            Edge::Polyline { points: pts, closed: false }
        }
    }
}

fn inside(cuts: &[HalfPlane], p: P2, margin: f64) -> bool {
    cuts.iter().all(|c| c.n[0] * p.x + c.n[1] * p.y - c.d >= margin)
}

/// The parts of a circle inside a convex piece (a hole the cut line runs through), as polylines.
fn clipped_circle(cuts: &[HalfPlane], c: P2, r: f64) -> Vec<Vec<P2>> {
    let n = 48;
    let pts: Vec<(P2, bool)> = (0..=n)
        .map(|i| {
            let t = TAU * f64::from(i) / f64::from(n);
            let p = P2::new(c.x + r * t.det_cos(), c.y + r * t.det_sin());
            (p, inside(cuts, p, 0.0))
        })
        .collect();
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut cur: Vec<P2> = Vec::new();
    for (p, ok) in pts {
        if ok {
            cur.push(p);
        } else if cur.len() > 1 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.clear();
        }
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

/// The kinds of plate the bundle has, each once: (marks, plate index, piece index).
pub fn plate_types(b: &Bundle) -> Vec<(Vec<String>, usize, usize)> {
    let mut out: Vec<(Vec<String>, usize, usize, String)> = Vec::new();
    for (pi, p) in b.plates.iter().enumerate() {
        for (k, piece) in p.pieces.iter().enumerate() {
            let sig =
                format!("{:?}|{}|{:?}", p.kind, num(p.thk), piece.cuts.iter().map(|c| (num(c.n[0]), num(c.n[1]), num(c.d))).collect::<Vec<_>>());
            let mark = if piece.label.is_empty() { p.mark.clone() } else { format!("{} {}", p.mark, piece.label.to_ascii_uppercase()) };
            match out.iter_mut().find(|o| o.3 == sig) {
                Some(o) => o.0.push(mark),
                None => out.push((vec![mark], pi, k, sig)),
            }
        }
    }
    out.into_iter().map(|(m, p, k, _)| (m, p, k)).collect()
}

/// Marks as a short list: `B1, B3, B5 … B15 (8)`.
pub fn marks_text(marks: &[String]) -> String {
    if marks.len() <= 4 {
        return marks.join(", ");
    }
    format!("{}, {}, {} ... {} ({})", marks[0], marks[1], marks[2], marks[marks.len() - 1], marks.len())
}

/// One kind of plate seen from the front at `scale`: its outline, its holes (whole ones as circles,
/// those the cut line runs through as the part left), its diameter and cut.
pub fn plate_view(x: &HxSet, marks: &[String], plate: usize, piece: usize, scale: f64, n: usize) -> Option<View> {
    let b = &x.b;
    let p = b.plates.get(plate)?;
    let pc = p.pieces.get(piece)?;
    let mut v = View::new(&format!("plate.{n}"), P2::default(), scale);
    v.kind = ViewKind::Detail;
    let what = match p.kind {
        PlateKind::Baffle => "BAFFLE",
        PlateKind::Support => "SUPPORT PLATE",
    };
    v.title = format!("{what} TYPE {} ({})", n + 1, marks_text(marks));
    for s in &pc.segs {
        v.edges.push(StyledEdge::new(seg_edge(s), Layer::Visible));
    }
    let reach = b.baffle_od / 2.0 + 6.0 / scale;
    v.edges.push(line(P2::new(-reach, 0.0), P2::new(reach, 0.0), Layer::Center));
    v.edges.push(line(P2::new(0.0, -reach), P2::new(0.0, reach), Layer::Center));
    let r = b.od / 2.0;
    let rt = b.tie_rod_d / 2.0;
    let mut holes = 0usize;
    for h in b.layout.holes.iter().filter(|h| h.kind.in_baffles()) {
        let c = P2::new(h.u, h.v);
        let hr = if h.kind == HoleKind::TieRod { rt } else { r };
        if inside(&pc.cuts, c, hr) {
            v.edges.push(circle(c, hr, Layer::Visible));
            holes += 1;
        } else if inside(&pc.cuts, c, -hr) {
            for pts in clipped_circle(&pc.cuts, c, hr) {
                v.edges.push(StyledEdge::new(Edge::Polyline { points: pts, closed: false }, Layer::Visible));
            }
            holes += 1;
        }
    }
    let rb = b.baffle_od / 2.0;
    v.dimensions.push(Dimension {
        kind: DimKind::Diameter { center: P2::default(), radius: rb, text_at: P2::new(-1.0, -1.0).mul(rb * FRAC_PI_4.det_cos() + 10.0 / scale) },
        text: format!("OD {}", num(b.baffle_od)),
        source: "baffles.clearance_mm".into(),
        text_at: None,
    });
    // The cut: from the centre to each cut line across the flow.
    for c in &pc.cuts {
        let foot = P2::new(c.n[0] * c.d, c.n[1] * c.d);
        if foot.len() < 1e-6 || foot.len() >= rb {
            continue;
        }
        let horizontal_cut = c.n[0].abs() < 0.5;
        let (dir, line_at) = if horizontal_cut {
            (P2::new(0.0, 1.0), P2::new(-rb - 10.0 / scale, 0.0))
        } else {
            (P2::new(1.0, 0.0), P2::new(0.0, -rb - 10.0 / scale))
        };
        v.dimensions.push(Dimension::linear(P2::default(), foot, line_at, dir, mm(foot.len()), "baffles.cut_pct"));
    }
    v.labels.push(label(P2::new(0.0, -rb - 24.0 / scale), format!("{holes} HOLES, THK {}", num(p.thk)), 2.5));
    Some(v)
}

/// Every plate in order along the bundle.
pub fn plate_schedule(x: &HxSet) -> Table {
    let b = &x.b;
    let types = plate_types(b);
    let mut t = Table::new(TableKind::Other, "BAFFLE AND SUPPORT PLATE SCHEDULE", &["MARK", "TYPE", "FROM TS FACE", "THK", "OD", "KIND"], &[]);
    for p in b.plates.iter().take(MAX_ROWS) {
        let ty: Vec<String> = types
            .iter()
            .enumerate()
            .filter(|(_, (m, _, _))| m.iter().any(|m| m == &p.mark || m.starts_with(&format!("{} ", p.mark))))
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        let kind = match p.kind {
            PlateKind::Baffle => kind_word(b.baffle_kind).to_string(),
            PlateKind::Support => "SUPPORT PLATE".into(),
        };
        t.rows.push(vec![p.mark.clone(), ty.join("+"), mm(p.z - b.run.0), num(p.thk), num(b.baffle_od), kind]);
    }
    if b.plates.len() > MAX_ROWS {
        t.rows.push(vec!["...".into(), format!("{} MORE", b.plates.len() - MAX_ROWS), String::new(), String::new(), String::new(), String::new()]);
    }
    fit_columns(&mut t, 10.0, 60.0);
    t
}

/// The bundle's parts list.
pub fn bundle_bom_table(x: &HxSet) -> Table {
    let mut t = Table::new(TableKind::Other, "BUNDLE PARTS LIST", &["ITEM", "QTY", "MARK", "DESCRIPTION", "LENGTH", "MATERIAL", "WEIGHT kg"], &[]);
    for (i, l) in x.bom.iter().take(MAX_ROWS).enumerate() {
        t.rows.push(vec![
            (i + 1).to_string(),
            l.qty.to_string(),
            l.part.clone(),
            l.description.to_ascii_uppercase(),
            l.length_mm.map_or("-".into(), mm),
            l.material.clone(),
            num(triya_drawing::bom_round(l.weight_kg)),
        ]);
    }
    let total: f64 = x.bom.iter().map(|l| l.weight_kg).sum();
    t.rows.push(vec![
        String::new(),
        String::new(),
        String::new(),
        "TOTAL BUNDLE".into(),
        String::new(),
        String::new(),
        num(triya_drawing::bom_round(total)),
    ]);
    fit_columns(&mut t, 8.0, 120.0);
    t
}

/// A station's outside radius (its flange's, a flanged one).
fn outer_radius(m: &VesselModel, id: &str) -> Option<(f64, f64, f64)> {
    let st = m.r.station(id)?;
    let r = match st.detail {
        Detail::Flange(f) => f.od / 2.0,
        Detail::BaseRing { od, .. } => od / 2.0,
        Detail::None => st.r_from.max(st.r_to) + st.thickness,
    };
    Some((st.z_from, st.z_to, r))
}

fn rect(v: &mut View, x0: f64, x1: f64, y0: f64, y1: f64, layer: Layer) {
    v.edges.push(StyledEdge::new(
        Edge::Polyline { points: vec![P2::new(x0, y0), P2::new(x1, y0), P2::new(x1, y1), P2::new(x0, y1)], closed: true },
        layer,
    ));
}

/// The vertical reach of a plate's pieces (v from … to).
fn v_range(p: &bundle::Plate) -> Option<(f64, f64)> {
    let pts = p.pieces.iter().flat_map(|pc| pc.segs.iter().flat_map(|s| seg_edge(s).sample(16)));
    triya_drawing::model::bounds(pts).map(|(lo, hi)| (lo.y, hi.y))
}

/// The bundle seen from the side (the GA elevation's direction) at `scale`: tubesheets, the tube
/// field's outline, U-bends, every plate with its mark, tie rods, impingement plates; the
/// spacings and lengths dimensioned.
pub fn bundle_view(m: &VesselModel, x: &HxSet, scale: f64) -> View {
    let (hx, b) = (&x.hx, &x.b);
    let mut v = View::new("bundle", P2::default(), scale);
    v.kind = ViewKind::Detail;
    v.title = format!("TUBE BUNDLE {}", x.tag);
    let ro = hx.otl / 2.0;
    let (z0, z1) = b.z_tubes;
    let (za, zb) = b.run;
    let mut top = ro;
    // The stationary tubesheet (and a double one's second plate).
    let ts1 = outer_radius(m, triya_hx::compose::ids::TUBESHEET);
    if let Some((f, t, r)) = ts1 {
        rect(&mut v, f, t, -r, r, Layer::Visible);
        top = top.max(r);
        v.labels.push(Label {
            at: P2::new(f - 30.0 / scale, r + 12.0 / scale),
            text: "STATIONARY TUBESHEET".into(),
            leader: Some(P2::new((f + t) / 2.0, r * 0.8)),
            style: LabelStyle::Note,
            height: 2.5,
            angle: 0.0,
        });
    }
    let mut end = zb;
    match hx.d.rear {
        Rear::U => {
            // The bends: the outermost and innermost, about the bend lane.
            let inner = b.layout.lanes.iter().find(|l| l.kind == LaneKind::UBend).map_or(b.od, |l| l.width / 2.0);
            for rr in [ro - b.od / 2.0, inner] {
                if rr > 0.0 {
                    v.edges
                        .push(StyledEdge::new(Edge::Arc { center: P2::new(zb, 0.0), radius: rr, start: -PI / 2.0, end: PI / 2.0 }, Layer::Visible));
                }
            }
            end = zb + ro;
        }
        Rear::L | Rear::M | Rear::N => {
            if let Some((f, t, r)) = outer_radius(m, triya_hx::compose::ids::REAR_TUBESHEET) {
                rect(&mut v, f, t, -r, r, Layer::Visible);
                end = t;
            }
        }
        _ => {
            let r = hx.fh.as_ref().map_or(b.baffle_od / 2.0, |f| f.r_ts);
            rect(&mut v, zb, zb + hx.fts, -r, r, Layer::Visible);
            end = zb + hx.fts;
            v.labels.push(Label {
                at: P2::new(zb + 30.0 / scale, r + 12.0 / scale),
                text: "FLOATING TUBESHEET".into(),
                leader: Some(P2::new(zb + hx.fts / 2.0, r * 0.8)),
                style: LabelStyle::Note,
                height: 2.5,
                angle: 0.0,
            });
        }
    }
    // The tube field: its outer tubes' lines and the axis.
    for y in [ro - b.od / 2.0, -(ro - b.od / 2.0)] {
        v.edges.push(line(P2::new(za, y), P2::new(zb, y), Layer::Visible));
    }
    v.edges.push(line(P2::new(z0 - 10.0 / scale, 0.0), P2::new(end + 10.0 / scale, 0.0), Layer::Center));
    // The plates, each where it is, its window cut away; its mark above it.
    for p in &b.plates {
        let Some((lo, hi)) = v_range(p) else { continue };
        rect(&mut v, p.z, p.z + p.thk, lo, hi, Layer::Visible);
        v.labels.push(label(P2::new(p.z + p.thk / 2.0, b.baffle_od / 2.0 + 5.0 / scale), p.mark.clone(), 2.5));
    }
    // Tie rods (hidden behind the tubes): from the stationary tubesheet to the last plate.
    if let Some(last) = b.plates.last() {
        let mut vs: Vec<f64> = b.layout.holes.iter().filter(|h| h.kind == HoleKind::TieRod).map(|h| h.v).collect();
        vs.sort_by(f64::total_cmp);
        vs.dedup_by(|a, c| (*a - *c).abs() < 1.0);
        for y in vs {
            v.edges.push(line(P2::new(za, y), P2::new(last.z + last.thk + 25.0, y), Layer::Hidden));
        }
    }
    for i in &b.impingement {
        let s = i.azimuth_deg.to_radians().det_cos();
        if s.abs() > 0.5 {
            let (y0, y1) = (s.signum() * (i.outer - i.thk), s.signum() * i.outer);
            rect(&mut v, i.z - i.side / 2.0, i.z + i.side / 2.0, y0.min(y1), y0.max(y1), Layer::Visible);
        }
    }
    // Spacings on one line above the plates: the inlet, each gap, the outlet.
    let line_y = top + 18.0 / scale;
    let mut stops: Vec<(f64, String)> = vec![(za, "ts".into())];
    for p in &b.plates {
        stops.push((p.z, p.mark.clone()));
    }
    let last_face = b.plates.last().map_or(za, |p| p.z + p.thk);
    if b.plates.is_empty() {
        stops.clear();
    }
    let gaps: Vec<(f64, f64)> = stops.windows(2).map(|w| (w[0].0, w[1].0)).collect();
    let small = gaps.iter().any(|(a, c)| (c - a) * scale < 12.0);
    let mut push = |a: f64, c: f64, text: String, src: &str, y: f64| {
        if c - a > 1e-6 {
            v.dimensions.push(Dimension::linear(P2::new(a, 0.0), P2::new(c, 0.0), P2::new(a, y), P2::new(1.0, 0.0), text, src));
        }
    };
    if small && gaps.len() > 2 {
        if let (Some(first), Some(last)) = (gaps.first(), gaps.last()) {
            push(first.0, first.1, mm(first.1 - first.0), "baffles.inlet_mm", line_y);
            push(
                first.1,
                last.1,
                format!("{} x {} = {}", gaps.len() - 1, mm((last.1 - first.1) / (gaps.len() - 1) as f64), mm(last.1 - first.1)),
                "baffles.spacing_mm",
                line_y,
            );
        }
    } else {
        for (i, (a, c)) in gaps.iter().enumerate() {
            push(*a, *c, mm(c - a), if i == 0 { "baffles.inlet_mm" } else { "baffles.spacing_mm" }, line_y);
        }
    }
    if !b.plates.is_empty() {
        push(last_face, zb, mm(zb - last_face), "baffles.outlet_mm", line_y);
    }
    // Lengths under the bundle: the straight tubes, then the whole bundle.
    let low = -top - 14.0 / scale;
    push(z0, z1, format!("TUBE LENGTH {}", mm(z1 - z0)), "tube_length_mm", low);
    push(z0, end, format!("BUNDLE {}", mm(end - z0)), "", low - 12.0 / scale);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_shorten_and_arcs_run_the_short_way() {
        let m: Vec<String> = (1..=9).map(|i| format!("B{}", 2 * i - 1)).collect();
        assert_eq!(marks_text(&m), "B1, B3, B5 ... B17 (9)");
        assert_eq!(marks_text(&m[..2]), "B1, B3");
        // A quarter arc from +x to +y, given either way round, draws counter-clockwise from +x.
        for (a, b) in [([1.0, 0.0], [0.0, 1.0]), ([0.0, 1.0], [1.0, 0.0])] {
            let Edge::Arc { start, end, .. } = seg_edge(&Seg::Arc { c: [0.0, 0.0], a, b }) else { panic!() };
            assert!(start.abs() < 1e-12 && (end - PI / 2.0).abs() < 1e-12, "{start} {end}");
        }
        let cuts = [HalfPlane::above(0.0)];
        let parts = clipped_circle(&cuts, P2::new(0.0, 0.0), 1.0);
        assert!(parts.iter().flatten().all(|p| p.y >= -1e-9) && !parts.is_empty());
    }
}
