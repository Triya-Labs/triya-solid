// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! From points of the analytic vessel to upstream's picks on its regenerated bodies.
//!
//! Upstream saves what a dimension or a leader points at by name, and takes it as a pick: an
//! edge as `{body, index}`, a corner as the edges meeting there or the centre of a circle. The
//! vessel's bodies are revolved half-profiles, so every profile vertex is a corner on the
//! revolve's seam (at +X for a vertical vessel, +Z for a horizontal one) and every station is a
//! circle about the axis. Where two bodies meet (a head on its course) a point is a corner of
//! both, which upstream refuses as ambiguous; [`Edges`] therefore names each corner by one
//! body's own edges, found through `model.edges`.

use cad_geom::det::DetMath as _;
use serde_json::{Value, json};
use solidcraft_engine::Session;
use triya_vessel::nozzle::{V3, dot, norm, sub};

use crate::frame::ViewFrame;

/// One edge of a body as `model.edges` lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyEdge {
    pub body: String,
    pub index: usize,
    pub start: Option<V3>,
    pub end: Option<V3>,
    pub mid: V3,
    pub length: f64,
    /// The whole circle it is: (centre, radius).
    pub circle: Option<(V3, f64)>,
}

impl BodyEdge {
    /// It may be a whole circle: closed, its length π × the span from its seam to its middle (within
    /// 1 %: `model.edges` measures a curve's length to a tolerance). The saddle where a joined
    /// nozzle meets its shell is as long as a circle within that, so this only spares measuring
    /// the edges that can't be one.
    fn may_be_circle(&self) -> bool {
        let (Some(s), Some(e)) = (self.start, self.end) else { return false };
        let d = norm(sub(self.mid, s));
        norm(sub(s, e)) <= 1e-6 * self.length.max(1.0) && d > 1e-6 && (self.length - std::f64::consts::PI * d).abs() <= 1e-2 * self.length
    }

    /// The whole circle the edge is on its exact curve, as `inspect.measure` tells it: what a
    /// dimension or a centre line can name the centre of.
    fn measured_circle(&self, s: &mut Session) -> Option<(V3, f64)> {
        let item = json!({"type": "edge", "body": self.body, "index": self.index});
        let r = crate::call(s, "inspect.measure", json!({"items": [item]})).ok()?;
        let one = r.pointer("/items/0")?;
        (one.get("round")?.as_str()? == "circle").then_some((point(one.get("center"))?, one.get("radius")?.as_f64()?))
    }

    pub fn pick(&self) -> Value {
        json!({"body": self.body, "index": self.index})
    }
}

/// How near two model points are the same corner (mm).
const SAME: f64 = 1e-3;

/// The edges of the vessel's bodies.
#[derive(Clone, Debug, Default)]
pub struct Edges {
    pub edges: Vec<BodyEdge>,
}

fn point(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// A corner: where 2 or more of one body's edges end.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub at: V3,
    pub body: String,
    pub edges: Vec<usize>,
}

impl Corner {
    pub fn pick(&self) -> Value {
        json!({"edges": self.edges.iter().take(2).map(|i| json!({"body": self.body, "index": i})).collect::<Vec<_>>()})
    }
}

impl Edges {
    /// The edges of `bodies` (by name); a body `model.edges` can't list is left out.
    pub fn read(s: &mut Session, bodies: &[String]) -> Edges {
        let mut edges = Vec::new();
        for b in bodies {
            let Ok(r) = crate::call(s, "model.edges", json!({"body": b})) else { continue };
            for e in r.get("edges").and_then(Value::as_array).into_iter().flatten() {
                let (Some(index), Some(mid)) = (e.get("index").and_then(Value::as_u64), point(e.get("mid"))) else { continue };
                let Ok(index) = usize::try_from(index) else { continue };
                let mut edge = BodyEdge {
                    body: b.clone(),
                    index,
                    start: point(e.get("start")),
                    end: point(e.get("end")),
                    mid,
                    length: e.get("length").and_then(Value::as_f64).unwrap_or(0.0),
                    circle: None,
                };
                if edge.may_be_circle() {
                    edge.circle = edge.measured_circle(s);
                }
                edges.push(edge);
            }
        }
        Edges { edges }
    }

    /// Every corner of every body (a point shared by bodies is one corner per body).
    pub fn corners(&self) -> Vec<Corner> {
        let mut out: Vec<Corner> = Vec::new();
        for e in &self.edges {
            for p in [e.start, e.end].into_iter().flatten() {
                match out.iter_mut().find(|c| c.body == e.body && norm(sub(c.at, p)) <= SAME) {
                    Some(c) if !c.edges.contains(&e.index) => c.edges.push(e.index),
                    Some(_) => {}
                    None => out.push(Corner { at: p, body: e.body.clone(), edges: vec![e.index] }),
                }
            }
        }
        out.retain(|c| c.edges.len() >= 2);
        out
    }

    /// Whole circles: (centre, radius, edge).
    pub fn circles(&self) -> Vec<(V3, f64, &BodyEdge)> {
        self.edges.iter().filter_map(|e| e.circle.map(|(c, r)| (c, r, e))).collect()
    }
}

/// What a dimension's end is on the model.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Corner(Corner),
    /// The centre of a circle edge.
    Centre {
        at: V3,
        edge: BodyEdge,
    },
}

impl End {
    pub fn pick(&self) -> Value {
        match self {
            End::Corner(c) => c.pick(),
            End::Centre { edge, .. } => json!({"centre": edge.pick()}),
        }
    }
    pub fn at(&self) -> V3 {
        match self {
            End::Corner(c) => c.at,
            End::Centre { at, .. } => *at,
        }
    }
}

/// Finds the model's corners and circle centres where a view sees a point.
pub struct Finder {
    corners: Vec<Corner>,
    centres: Vec<(V3, BodyEdge)>,
}

impl Finder {
    pub fn new(edges: &Edges) -> Finder {
        let centres = edges.circles().into_iter().map(|(c, _, e)| (c, e.clone())).collect();
        Finder { corners: edges.corners(), centres }
    }

    /// The corner or circle centre that `view` shows within `tol` (model mm) of the plane point
    /// `p` (view x, y), nearest the viewer; `bodies` first when any of them has one.
    pub fn end_at(&self, view: &ViewFrame, p: [f64; 2], tol: f64, bodies: &[String]) -> Option<End> {
        let near = |q: V3| {
            let a = view.plane(q);
            (a[0] - p[0]).det_hypot(a[1] - p[1]) <= tol
        };
        let depth = |q: V3| dot(q, view.dir);
        let mut found: Vec<(bool, f64, End)> = self
            .corners
            .iter()
            .filter(|c| near(c.at))
            .map(|c| (bodies.contains(&c.body), depth(c.at), End::Corner(c.clone())))
            .chain(
                self.centres
                    .iter()
                    .filter(|(c, _)| near(*c))
                    .map(|(c, e)| (bodies.contains(&e.body), depth(*c) + 1e6, End::Centre { at: *c, edge: e.clone() })),
            )
            .collect();
        // Preferred bodies first, then corners before centres and nearest the viewer.
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        found.into_iter().next().map(|(_, _, e)| e)
    }

    /// The corner or circle centre that `view` shows at the same place as the plane point `p`
    /// along the unit plane direction `along` (within `tol`), nearest `p` across it: what a
    /// dimension measuring along `along` from `p` can be taken from instead.
    pub fn end_along(&self, view: &ViewFrame, p: [f64; 2], along: [f64; 2], tol: f64) -> Option<End> {
        let score = |q: V3| {
            let a = view.plane(q);
            let d = [a[0] - p[0], a[1] - p[1]];
            let on = d[0] * along[0] + d[1] * along[1];
            let across = (d[0] * along[1] - d[1] * along[0]).abs();
            (on.abs() <= tol).then_some(across)
        };
        self.corners
            .iter()
            .filter_map(|c| score(c.at).map(|x| (x, End::Corner(c.clone()))))
            .chain(self.centres.iter().filter_map(|(c, e)| score(*c).map(|x| (x, End::Centre { at: *c, edge: e.clone() }))))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e)
    }
}

/// The edge of one of `bodies` that `view` shows nearest the paper-plane point `p`: by its
/// middle, start or end, the visible one first when two are as near.
pub fn edge_near<'a>(edges: &'a Edges, view: &ViewFrame, p: [f64; 2], bodies: &[&str]) -> Option<&'a BodyEdge> {
    let dist = |q: V3| {
        let a = view.plane(q);
        (a[0] - p[0]).det_hypot(a[1] - p[1])
    };
    edges
        .edges
        .iter()
        .filter(|e| bodies.contains(&e.body.as_str()))
        .map(|e| {
            let d = [Some(e.mid), e.start, e.end].into_iter().flatten().map(dist).fold(f64::INFINITY, f64::min);
            (d + 1e-6 * dot(e.mid, view.dir), e)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use triya_vessel::nozzle::{add, mul};

    fn e(body: &str, index: usize, start: V3, end: V3, mid: V3, length: f64) -> BodyEdge {
        let circle = (start == end).then(|| (mul(add(mid, start), 0.5), norm(sub(mid, start)) / 2.0));
        BodyEdge { body: body.into(), index, start: Some(start), end: Some(end), mid, length, circle }
    }

    #[test]
    fn corners_and_circles_of_a_revolved_course() {
        // A course of `model.edges` (vessel A's E3): two seam lines and four circles.
        let pi = std::f64::consts::PI;
        let edges = Edges {
            edges: vec![
                e("E3", 0, [812.0, 0.0, 5540.0], [812.0, 0.0, 5540.0], [-812.0, 0.0, 5540.0], pi * 1624.0),
                e("E3", 4, [812.0, 0.0, 3040.0], [812.0, 0.0, 3040.0], [-812.0, 0.0, 3040.0], pi * 1624.0),
                e("E3", 5, [812.0, 0.0, 5540.0], [812.0, 0.0, 3040.0], [812.0, 0.0, 4290.0], 2500.0),
                e("E2", 0, [812.0, 0.0, 3040.0], [812.0, 0.0, 3040.0], [-812.0, 0.0, 3040.0], pi * 1624.0),
            ],
        };
        let corners = edges.corners();
        assert_eq!(corners.len(), 2, "{corners:?}");
        assert!(corners.iter().all(|c| c.body == "E3" && c.edges.len() == 2));
        let circles = edges.circles();
        assert_eq!(circles.len(), 3);
        let (c, r, _) = circles[0];
        assert!(norm(sub(c, [0.0, 0.0, 5540.0])) < 1e-9 && (r - 812.0).abs() < 1e-9);
        let front = ViewFrame {
            id: "v".into(),
            x: [1.0, 0.0, 0.0],
            y: [0.0, 0.0, 1.0],
            dir: [0.0, 1.0, 0.0],
            centre: [0.0, 0.0],
            scale: 0.1,
            at: Default::default(),
        };
        let f = Finder::new(&edges);
        let top = f.end_at(&front, [812.0, 5540.0], 0.5, &[]).unwrap();
        assert!(matches!(&top, End::Corner(c) if c.body == "E3"));
        assert_eq!(top.pick(), json!({"edges": [{"body": "E3", "index": 0}, {"body": "E3", "index": 5}]}));
        let axis = f.end_at(&front, [0.0, 3040.0], 0.5, &["E2".to_string()]).unwrap();
        assert_eq!(axis.pick(), json!({"centre": {"body": "E2", "index": 0}}));
        assert!(f.end_at(&front, [-812.0, 4000.0], 0.5, &[]).is_none());
        let near = edge_near(&edges, &front, [800.0, 4300.0], &["E3"]).unwrap();
        assert_eq!(near.index, 5);
    }
}
