//! A floating window, the same for all of them: a title, a button to shut
//! it, what it holds, and at its foot the buttons that finish what it is
//! for.

use eframe::egui;
use egui::{Align, Context, Layout, Stroke, Ui, Window};

use super::theme::color;

/// A window titled `title`, shut by its close button while `open` is
/// given. It does not fold to its title, since a folded window is a
/// title in the way; it can be dragged and resized.
pub fn window<'a>(title: &'a str, open: Option<&'a mut bool>) -> Window<'a> {
    let window = Window::new(title).collapsible(false).resizable(true);
    match open {
        Some(open) => window.open(open),
        None => window,
    }
}

/// Where a window opens the first time: toward the top of the screen and
/// centred, clear of the left column where the user was working.
pub fn place<'a>(window: Window<'a>, ctx: &Context, width: f32) -> Window<'a> {
    let screen = ctx.content_rect();
    window.default_width(width.min(screen.width() - 40.0)).default_pos(egui::pos2(screen.center().x - width / 2.0, screen.top() + 60.0))
}

/// The foot of a window: a line, and under it the buttons `add` makes,
/// from the right, the first of them rightmost. Put the button the window
/// is for first, as a [`super::button::primary`].
pub fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, color::RULE));
    ui.add_space(8.0);
    // One row and no more: a window that is as tall as what it holds must
    // not have its foot take the height left.
    let row = egui::vec2(ui.available_width(), super::theme::ROW);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), add);
}

/// A few words at the head of a window saying what it is for, in the
/// weaker color, wrapped to the window's width.
pub fn lead(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).color(color::WEAK)).wrap());
    ui.add_space(4.0);
}
