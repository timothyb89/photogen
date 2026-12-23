//! The screen's buttons. An ordinary one is `ui.button(…)`, which the
//! theme sizes; these are the others.

use eframe::egui;
use egui::{Button, Response, RichText, Sense, Ui, WidgetInfo, vec2};

use super::icon::{self, Icon};
use super::theme::{self, color};

/// The one button a window or a step is for: what the user most likely
/// came to press.
pub fn primary<'a>(text: &str) -> Button<'a> {
    Button::new(RichText::new(text).color(color::STRONG)).fill(color::ACCENT)
}

/// A button without a face, for the actions in a panel's heading and
/// others that should not draw the eye until wanted.
pub fn quiet(ui: &mut Ui, text: &str) -> Response {
    ui.add(Button::new(text).frame_when_inactive(false))
}

/// A square button that carries a sign in place of words. `name` is what a
/// screen reader says and what hovering shows.
pub fn icon(ui: &mut Ui, sign: Icon, name: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(theme::ROW, theme::ROW), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if response.hovered() || response.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let ink = if !ui.is_enabled() {
            theme::mix(color::PANEL, color::WEAK, 0.5)
        } else if response.hovered() {
            color::STRONG
        } else {
            color::WEAK
        };
        icon::paint(ui.painter(), sign, rect.center(), ink);
    }
    response.on_hover_text(name)
}

/// A tool that is taken up and put down, or a view that is shown and
/// hidden: a button with a face like any other, filled while `on`.
pub fn tool(ui: &mut Ui, on: bool, text: &str) -> Response {
    ui.add(Button::new(text).selected(on))
}
