//! The few signs the screen draws itself, so that they are sharp at any
//! size and need no font of their own.

use eframe::egui;
use egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};

/// A sign a button can carry in place of words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Take away, or shut.
    Close,
    /// More to choose from, in a menu.
    More,
    /// Add one.
    Plus,
    /// Move earlier in a list.
    Up,
    /// Move later in a list.
    Down,
    /// Fill the space with this pane, or give it back.
    Maximize,
    /// Open the menu of the button beside this.
    Menu,
}

/// The arrow at the head of something that folds: pointing right when shut
/// (`open` 0) and down when open (1), turning between.
pub fn chevron(painter: &Painter, center: Pos2, open: f32, color: Color32) {
    let turn = egui::emath::Rot2::from_angle(open.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-2.0, -4.0), vec2(2.5, 0.0), vec2(-2.0, 4.0)].map(|p| center + turn * p);
    painter.add(Shape::line(points.to_vec(), Stroke::new(1.5, color)));
}

/// Draws `icon` about `center`.
pub fn paint(painter: &Painter, icon: Icon, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    match icon {
        Icon::Close => {
            painter.line_segment([center + vec2(-3.5, -3.5), center + vec2(3.5, 3.5)], stroke);
            painter.line_segment([center + vec2(-3.5, 3.5), center + vec2(3.5, -3.5)], stroke);
        }
        Icon::More => {
            for x in [-4.5, 0.0, 4.5] {
                painter.circle_filled(center + vec2(x, 0.0), 1.3, color);
            }
        }
        Icon::Plus => {
            painter.line_segment([center + vec2(-4.0, 0.0), center + vec2(4.0, 0.0)], stroke);
            painter.line_segment([center + vec2(0.0, -4.0), center + vec2(0.0, 4.0)], stroke);
        }
        Icon::Up => {
            painter.add(Shape::line([vec2(-4.0, 2.0), vec2(0.0, -2.5), vec2(4.0, 2.0)].map(|p| center + p).to_vec(), stroke));
        }
        Icon::Down => {
            painter.add(Shape::line([vec2(-4.0, -2.0), vec2(0.0, 2.5), vec2(4.0, -2.0)].map(|p| center + p).to_vec(), stroke));
        }
        Icon::Menu => {
            let points = [vec2(-3.5, -1.5), vec2(3.5, -1.5), vec2(0.0, 2.5)].map(|p| center + p);
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        }
        Icon::Maximize => {
            let rect = egui::Rect::from_center_size(center, vec2(9.0, 8.0));
            painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment([rect.left_top() + vec2(0.0, 2.0), rect.right_top() + vec2(0.0, 2.0)], stroke);
        }
    }
}
