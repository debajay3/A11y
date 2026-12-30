//! Figma-style canvas cursors the OS doesn't have: resize arrows at any angle (they turn
//! with a rotated selection) and the curved rotate arrow that faces its corner.
//! Drawn by the canvas at the pointer while the system cursor is hidden.

use egui::{Color32, Pos2, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Custom {
    /// Double-headed resize arrow pointing along `angle` (radians, 0 = right, y down).
    Resize(f32),
    /// Curved rotate arrow bulging towards `angle` (the corner's outward direction).
    Rotate(f32),
}

const INK: Color32 = Color32::BLACK;
const HALO: Color32 = Color32::WHITE;

fn rot(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// The resize arrow as a closed outline along +x, centred on the origin.
fn resize_outline() -> Vec<Vec2> {
    // half length 9, head length 5, head half width 4.5, shaft half width 1.2
    let (l, hl, hw, sw) = (9.0, 5.0, 4.5, 1.2);
    [(l, 0.0), (l - hl, -hw), (l - hl, -sw), (-(l - hl), -sw), (-(l - hl), -hw), (-l, 0.0), (-(l - hl), hw), (-(l - hl), sw), (l - hl, sw), (l - hl, hw)]
        .into_iter()
        .map(|(x, y)| Vec2::new(x, y))
        .collect()
}

/// The shapes of a cursor at `at`, in screen points.
pub fn shapes(c: Custom, at: Pos2) -> Vec<Shape> {
    match c {
        Custom::Resize(a) => {
            let pts: Vec<Pos2> = resize_outline().into_iter().map(|v| at + rot(v, a)).collect();
            vec![Shape::convex_polygon(pts.clone(), INK, Stroke::NONE), Shape::closed_line(pts, Stroke::new(1.5, HALO))]
        }
        Custom::Rotate(a) => {
            // A quarter arc around a point behind the pointer, with a head at each end.
            let r = 8.0;
            let centre = at - rot(Vec2::new(r * 0.55, 0.0), a);
            let arc: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = a - std::f32::consts::FRAC_PI_4 * 1.1 + (i as f32 / 12.0) * std::f32::consts::FRAC_PI_2 * 1.1;
                    centre + Vec2::new(t.cos(), t.sin()) * r
                })
                .collect();
            let head = |tip: Pos2, dir: Vec2| {
                let d = dir.normalized();
                let n = Vec2::new(-d.y, d.x);
                vec![tip + d * 4.0, tip - d * 1.5 + n * 3.8, tip - d * 1.5 - n * 3.8]
            };
            let (first, last) = (arc[0], arc[arc.len() - 1]);
            let h1 = head(first, first - arc[1]);
            let h2 = head(last, last - arc[arc.len() - 2]);
            vec![
                Shape::line(arc.clone(), Stroke::new(4.0, HALO)),
                Shape::convex_polygon(h1.clone(), HALO, Stroke::new(2.5, HALO)),
                Shape::convex_polygon(h2.clone(), HALO, Stroke::new(2.5, HALO)),
                Shape::line(arc, Stroke::new(1.6, INK)),
                Shape::convex_polygon(h1, INK, Stroke::NONE),
                Shape::convex_polygon(h2, INK, Stroke::NONE),
            ]
        }
    }
}

/// Hides the system cursor and draws `c` at the pointer, above everything else.
pub fn paint(ui: &Ui, c: Custom) {
    let Some(at) = ui.ctx().pointer_latest_pos() else { return };
    ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("canvas-cursor")));
    painter.extend(shapes(c, at));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_arrow_points_along_its_angle() {
        let at = Pos2::new(100.0, 100.0);
        let tip = |a: f32| match &shapes(Custom::Resize(a), at)[0] {
            Shape::Path(p) => p.points[0],
            _ => panic!("polygon"),
        };
        assert!((tip(0.0) - Pos2::new(109.0, 100.0)).length() < 1e-3, "points right");
        assert!((tip(std::f32::consts::FRAC_PI_2) - Pos2::new(100.0, 109.0)).length() < 1e-3, "turned 90° points down");
    }
}
