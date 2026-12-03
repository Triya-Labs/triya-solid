// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Where a model point lands on an upstream view's paper.
//!
//! An upstream view is centred on its sheet at its place (`place.at`, paper mm from the sheet's
//! lower-left corner) on the middle of what it draws (`extents`, in the view's own plane: model
//! mm along its `x` and `y` directions), at its scale. Notes and balloons on a view are placed
//! from that centre; dimension lines through absolute paper points. [`ViewFrame`] reads all of
//! it from `drawing.view.inspect`, so the composer never guesses upstream's layout.

use serde_json::Value;
use solidcraft_engine::{EngineError, Session};
use triya_drawing::model::P2;
use triya_drawing::proj::Basis;
use triya_vessel::nozzle::{V3, add, dot, mul};

/// An upstream view as the composer sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewFrame {
    /// The view's id (`ids::encode`d, as the commands take it).
    pub id: String,
    /// The model directions of the view's paper x and y.
    pub x: V3,
    pub y: V3,
    /// The direction the view looks in.
    pub dir: V3,
    /// The middle of what it draws, in its plane (model mm along `x` and `y`).
    pub centre: [f64; 2],
    /// Paper mm per model mm.
    pub scale: f64,
    /// Where its centre is on the sheet (paper mm from the lower-left corner).
    pub at: P2,
}

fn v3(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

fn v2(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
}

/// `"1:30"` → 1/30, `"2:1"` → 2.
pub fn parse_scale(t: &str) -> Option<f64> {
    let (a, b) = t.split_once(':')?;
    let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0.0 && b > 0.0 && (a / b).is_finite()).then(|| a / b)
}

impl ViewFrame {
    /// The frame of view `id` as `drawing.view.inspect` answers it now.
    pub fn read(s: &mut Session, id: &str) -> solidcraft_engine::Result<ViewFrame> {
        let r = crate::call(s, "drawing.view.inspect", serde_json::json!({"view": id}))?;
        ViewFrame::from_inspect(id, &r).ok_or_else(|| EngineError::Other(format!("view {id}: drawing.view.inspect gave no frame")))
    }

    pub fn from_inspect(id: &str, r: &Value) -> Option<ViewFrame> {
        let d = r.get("direction")?;
        let (x, y, dir) = (v3(d.get("x")?)?, v3(d.get("y")?)?, v3(d.get("direction")?)?);
        let scale = r.pointer("/settings/scale/value").and_then(Value::as_str).and_then(parse_scale)?;
        let at = v2(r.pointer("/place/at")?).map(|a| P2::new(a[0], a[1]));
        // A view lined up with its parent answers its place as `aligned`; its boundary's middle is
        // its centre either way.
        let boundary = r.get("boundary_mm");
        let at = at.or_else(|| {
            let lo = v2(boundary?.get("min")?)?;
            let hi = v2(boundary?.get("max")?)?;
            Some(P2::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0))
        })?;
        let centre = match (r.pointer("/extents/min").and_then(v2), r.pointer("/extents/max").and_then(v2)) {
            (Some(lo), Some(hi)) => [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0],
            _ => [0.0, 0.0],
        };
        Some(ViewFrame { id: id.to_string(), x, y, dir, centre, scale, at })
    }

    /// A model point in the view's plane coordinates (model mm).
    pub fn plane(&self, p: V3) -> [f64; 2] {
        [dot(p, self.x), dot(p, self.y)]
    }

    /// A model point on paper, from the view's centre (what notes and balloons on a view take).
    pub fn rel(&self, p: V3) -> P2 {
        let q = self.plane(p);
        P2::new((q[0] - self.centre[0]) * self.scale, (q[1] - self.centre[1]) * self.scale)
    }

    /// A model point on paper, from the sheet's lower-left corner.
    pub fn paper(&self, p: V3) -> P2 {
        self.at.add(self.rel(p))
    }

    /// A direction in the model as a direction on the view's paper (not normalised).
    pub fn paper_dir(&self, d: V3) -> P2 {
        P2::new(dot(d, self.x), dot(d, self.y))
    }

    /// The model point a paper point (from the sheet's corner) shows on the view's middle plane.
    pub fn model_at(&self, paper: P2) -> V3 {
        let q = paper.sub(self.at).mul(1.0 / self.scale);
        add(mul(self.x, q.x + self.centre[0]), mul(self.y, q.y + self.centre[1]))
    }

    /// Where the view's centre goes so that the middle of what it draws lands where the
    /// analytic view (`basis`, `origin`, `scale`: sheet = origin + basis.p(point) × scale) put it.
    pub fn place_like(&self, basis: &Basis, origin: P2, scale: f64) -> P2 {
        let c3 = add(mul(self.x, self.centre[0]), mul(self.y, self.centre[1]));
        origin.add(basis.p(c3).mul(scale))
    }
}

/// A point of an analytic view (`basis`'s plane coordinates) in the model, on the plane through
/// the origin.
pub fn model_point(basis: &Basis, p: P2) -> V3 {
    add(mul(basis.right, p.x), mul(basis.up, p.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_front_view_maps_model_points_round_its_centre() {
        let r = json!({
            "direction": {"direction": [0.0, 1.0, 0.0], "x": [1.0, 0.0, 0.0], "y": [0.0, 0.0, 1.0]},
            "extents": {"min": [-1328.0, -2500.0], "max": [1314.0, 9990.0]},
            "place": {"at": [200.0, 300.0]},
            "settings": {"scale": {"value": "1:30"}},
        });
        let f = ViewFrame::from_inspect("v", &r).unwrap();
        assert!((f.scale - 1.0 / 30.0).abs() < 1e-12);
        let p = f.paper([1314.0, 55.0, 9990.0]);
        let (lo, hi) = (f.paper([-1328.0, 0.0, -2500.0]), p);
        // The extents' middle is the view's place.
        assert!(((lo.x + hi.x) / 2.0 - 200.0).abs() < 1e-9 && ((lo.y + hi.y) / 2.0 - 300.0).abs() < 1e-9);
        let back = f.model_at(f.paper([10.0, 0.0, 20.0]));
        assert!((back[0] - 10.0).abs() < 1e-9 && (back[2] - 20.0).abs() < 1e-9);
        assert_eq!(parse_scale("2:1"), Some(2.0));
        assert_eq!(parse_scale("x"), None);
    }
}
