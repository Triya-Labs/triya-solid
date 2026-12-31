// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! The marks written round a drawing of the vessel (the orientation wheel, the elevation strip,
//! the orientation page). Attachments at one angle or height would print their marks over each
//! other; here they are moved apart, sideways to the way they point, and kept in the drawing.

use egui::{Color32, FontId, Pos2, Rect, Sense, Vec2, vec2};

use super::workspace::publish;

/// The least space between two marks.
const GAP: f32 = 2.0;
/// How often the marks are pushed apart at most (a crowd that has no room stays crowded).
const ROUNDS: usize = 200;

/// One mark: its text, where it would stand alone, and which way it points (from the vessel).
pub struct Label {
    pub id: String,
    pub text: String,
    pub at: Pos2,
    pub out: Vec2,
    pub size: f32,
    pub color: Color32,
}

/// Move `rects` apart until none touch, each inside `within`: those that point up or down go
/// side by side, those that point left or right one below the other, in the order given.
pub fn spread(rects: &mut [(Rect, Vec2)], within: Rect) {
    for _ in 0..ROUNDS {
        let mut moved = false;
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                let ((a, da), (b, db)) = (rects[i], rects[j]);
                let over = vec2(
                    (a.width() + b.width()) / 2.0 + GAP - (a.center().x - b.center().x).abs(),
                    (a.height() + b.height()) / 2.0 + GAP - (a.center().y - b.center().y).abs(),
                );
                if over.x <= 0.1 || over.y <= 0.1 {
                    continue;
                }
                moved = true;
                let d = da + db;
                let upright = d.x.abs() > d.y.abs();
                let (gap, first) =
                    if upright { (over.y, a.center().y <= b.center().y + 0.01) } else { (over.x, a.center().x <= b.center().x + 0.01) };
                let step = (gap / 2.0 + 0.05) * if first { 1.0 } else { -1.0 };
                let step = if upright { vec2(0.0, step) } else { vec2(step, 0.0) };
                rects[i].0 = inside(a.translate(-step), within);
                rects[j].0 = inside(b.translate(step), within);
            }
        }
        if !moved {
            break;
        }
    }
}

/// `r` moved into `within` (its left and top edges win where it is too large).
fn inside(r: Rect, within: Rect) -> Rect {
    let by = |lo: f32, hi: f32, from: f32, to: f32| (to - hi).min(0.0).max(from - lo);
    r.translate(vec2(by(r.left(), r.right(), within.left(), within.right()), by(r.top(), r.bottom(), within.top(), within.bottom())))
}

/// Write `labels` in `within`, clear of each other. A click on one gives its id. Each is
/// published as `<name>:<id>`.
pub fn show(ui: &egui::Ui, labels: &[Label], within: Rect, name: &str) -> Option<String> {
    let painter = ui.painter_at(within.expand(2.0));
    let galleys: Vec<_> = labels.iter().map(|l| painter.layout_no_wrap(l.text.clone(), FontId::proportional(l.size), l.color)).collect();
    let mut rects: Vec<(Rect, Vec2)> =
        labels.iter().zip(&galleys).map(|(l, g)| (inside(Rect::from_center_size(l.at, g.size()), within), l.out)).collect();
    spread(&mut rects, within);
    let mut clicked = None;
    for ((l, galley), (rect, _)) in labels.iter().zip(galleys).zip(rects) {
        painter.galley(rect.min, galley, l.color);
        if ui.interact(rect, ui.scope_id().with((name, &l.id)), Sense::click()).clicked() {
            clicked = Some(l.id.clone());
        }
        publish(&format!("{name}:{}", l.id), rect);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn wheel(angles: &[f32]) -> Vec<(Rect, Vec2)> {
        angles
            .iter()
            .map(|a| {
                let d = Vec2::angled((a - 90.0).to_radians());
                (Rect::from_center_size(pos2(90.0, 90.0) + d * 81.0, vec2(18.0, 12.0)), d)
            })
            .collect()
    }

    fn clear(r: &[(Rect, Vec2)], within: Rect) {
        for (i, (a, _)) in r.iter().enumerate() {
            assert!(within.expand(0.1).contains_rect(*a), "{a:?} leaves the drawing");
            for (b, _) in &r[i + 1..] {
                assert!(!a.shrink(0.1).intersects(b.shrink(0.1)), "{a:?} over {b:?}");
            }
        }
    }

    #[test]
    fn marks_at_one_angle_stand_beside_each_other() {
        let within = Rect::from_min_size(Pos2::ZERO, vec2(180.0, 180.0));
        for angle in [0.0, 45.0, 90.0, 135.0, 180.0, 270.0, 315.0] {
            for n in 1..=5 {
                let mut r = wheel(&vec![angle; n]);
                spread(&mut r, within);
                clear(&r, within);
            }
        }
        // At the right one below the other, at the top side by side, in the order given.
        let mut r = wheel(&[90.0, 90.0, 0.0, 0.0]);
        spread(&mut r, within);
        assert!(r[0].0.bottom() < r[1].0.top() && r[2].0.right() < r[3].0.left());
        // A full wheel, some angles shared.
        let mut r = wheel(&[0.0, 0.0, 5.0, 45.0, 45.0, 90.0, 90.0, 95.0, 180.0, 180.0, 180.0, 225.0, 270.0, 270.0]);
        spread(&mut r, within);
        clear(&r, within);
    }

    #[test]
    fn a_mark_with_room_stays_where_it_is() {
        let within = Rect::from_min_size(Pos2::ZERO, vec2(180.0, 180.0));
        let was = wheel(&[0.0, 90.0, 180.0, 270.0]);
        let mut r = was.clone();
        spread(&mut r, within);
        assert_eq!(r, was);
    }
}
