//! One of a few, chosen by pressing it: joined buttons for a setting with
//! two to five values, and tabs for what a panel shows.

use eframe::egui;
use egui::{Align2, CornerRadius, FontId, Response, Sense, Stroke, Ui, WidgetInfo, vec2};

use super::theme::{self, color};

/// One of the choices: its value, its name on the button, and what
/// hovering over it says ("" for nothing).
pub type Choice<'a, T> = (T, &'a str, &'a str);

/// Joined buttons, one per choice, the chosen one filled. They share the
/// width they are given equally. Returns whether the choice changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, choices: &[Choice<'_, T>]) -> bool {
    segmented_sized(ui, current, choices, None)
}

/// As [`segmented`], with each button as wide as its name needs and no
/// wider, for a strip that stands beside other things.
pub fn segmented_compact<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, choices: &[Choice<'_, T>]) -> bool {
    let font = FontId::proportional(theme::TEXT);
    let widest = choices
        .iter()
        .map(|(_, name, _)| ui.painter().layout_no_wrap(name.to_string(), font.clone(), color::TEXT).size().x)
        .fold(0.0, f32::max);
    segmented_sized(ui, current, choices, Some(widest + 18.0))
}

fn segmented_sized<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, choices: &[Choice<'_, T>], each: Option<f32>) -> bool {
    let count = choices.len().max(1) as f32;
    let width = each.map_or_else(|| ui.available_width(), |each| each * count);
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::ROW), Sense::hover());
    let enabled = ui.is_enabled();
    let radius = CornerRadius::same(theme::RADIUS);
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, radius, color::FIELD);
    }
    let mut changed = false;
    let part = rect.width() / count;
    for (i, &(value, name, help)) in choices.iter().enumerate() {
        let cell = egui::Rect::from_min_size(egui::pos2(rect.left() + part * i as f32, rect.top()), vec2(part, rect.height()));
        let chosen = *current == value;
        let response = ui.interact(cell, ui.scope_id().with(("segment", name, i)), Sense::click());
        response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, enabled, chosen, name));
        if ui.is_rect_visible(cell) {
            let painter = ui.painter();
            let hovered = enabled && response.hovered();
            if chosen {
                painter.rect_filled(cell.shrink(1.0), CornerRadius::same(theme::RADIUS - 1), if enabled { color::ACCENT_FILL } else { color::FIELD_HOVER });
            } else if hovered {
                painter.rect_filled(cell.shrink(1.0), CornerRadius::same(theme::RADIUS - 1), color::FIELD_HOVER);
            } else if i > 0 && choices[i - 1].0 != *current {
                painter.vline(cell.left(), cell.y_range().shrink(5.0), Stroke::new(1.0, color::BORDER));
            }
            let ink = match (enabled, chosen || hovered) {
                (false, _) => theme::mix(color::FIELD, color::WEAK, 0.6),
                (true, true) => color::STRONG,
                (true, false) => color::TEXT,
            };
            painter.text(cell.center(), Align2::CENTER_CENTER, name, FontId::proportional(theme::TEXT), ink);
        }
        let response: Response = if help.is_empty() { response } else { response.on_hover_text(help) };
        if response.clicked() && !chosen {
            *current = value;
            changed = true;
        }
    }
    changed
}

/// Tabs along the top of a panel: the names of what it can show, the one
/// shown marked with a line under it. Returns whether another was chosen.
pub fn tabs<T: PartialEq + Copy>(ui: &mut Ui, current: &mut T, choices: &[Choice<'_, T>]) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::HEADER), Sense::hover());
    let font = theme::heading_font();
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 0.0, color::HEADER);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, color::BORDER));
    }
    let mut changed = false;
    let mut left = rect.left() + theme::PAD - 4.0;
    for (i, &(value, name, help)) in choices.iter().enumerate() {
        let text = ui.painter().layout_no_wrap(name.to_string(), font.clone(), color::TEXT).size().x;
        let cell = egui::Rect::from_min_size(egui::pos2(left, rect.top()), vec2(text + 16.0, rect.height()));
        left = cell.right();
        let chosen = *current == value;
        let response = ui.interact(cell, ui.scope_id().with(("tab", name, i)), Sense::click());
        response.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
        if ui.is_rect_visible(cell) {
            let painter = ui.painter();
            let ink = if chosen || response.hovered() { color::STRONG } else { color::WEAK };
            painter.text(cell.center(), Align2::CENTER_CENTER, name, font.clone(), ink);
            if chosen {
                painter.hline(cell.x_range().shrink(6.0), cell.bottom() - 1.0, Stroke::new(2.0, color::ACCENT));
            }
        }
        let response: Response = if help.is_empty() { response } else { response.on_hover_text(help) };
        if response.clicked() && !chosen {
            *current = value;
            changed = true;
        }
    }
    changed
}
