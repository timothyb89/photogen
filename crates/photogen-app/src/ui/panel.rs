//! A panel: a heading that stays where it is, over contents that scroll.
//!
//! The heading says what the panel is, folds it, and holds the actions that
//! are the panel's own. Only the body scrolls, in one scroll area; nothing
//! within it scrolls again, so the wheel always moves the panel under the
//! pointer.

use eframe::egui;
use egui::scroll_area::ScrollAreaOutput;
use egui::{Align, Frame, Layout, Margin, Response, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2};

use super::icon;
use super::theme::{self, color};

/// The frame of a panel made of a [`header`] and a [`body`]: its color and
/// no margin, since the heading reaches the panel's edges and the body
/// brings its own.
pub fn frame() -> Frame {
    Frame::NONE.fill(color::PANEL)
}

/// A panel's heading: its `title`, and at the right the buttons `actions`
/// adds, the first of them rightmost. With `open`, an arrow before the
/// title folds the panel, as does clicking the heading; the caller draws
/// the body only while it is open.
pub fn header(ui: &mut Ui, title: &str, open: Option<&mut bool>, actions: impl FnOnce(&mut Ui)) -> Response {
    let folds = open.is_some();
    let sense = if folds { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::HEADER), sense);
    let is_open = open.as_ref().is_none_or(|open| **open);
    if folds {
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, is_open, format!("{title} panel")));
    } else {
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Heading, true, title));
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, color::HEADER);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, color::BORDER));
        let mut left = rect.left() + theme::PAD;
        if folds {
            let turned = ui.ctx().animate_bool_with_time(response.id.with("turn"), is_open, 0.1);
            let ink = if response.hovered() { color::STRONG } else { color::WEAK };
            icon::chevron(painter, egui::pos2(left + 5.0, rect.center().y), turned, ink);
            left += 16.0;
        }
        painter.text(egui::pos2(left, rect.center().y), egui::Align2::LEFT_CENTER, title, theme::heading_font(), color::STRONG);
    }
    let room = rect.shrink2(vec2(theme::PAD - 2.0, 3.0));
    ui.scope_builder(UiBuilder::new().max_rect(room).layout(Layout::right_to_left(Align::Center)), actions);
    if let Some(open) = open
        && response.clicked()
    {
        *open = !*open;
    }
    response
}

/// A panel's contents, which scroll under its heading when they are taller
/// than the room it has. The body fills the room it is given, so that the
/// panel's height is the layout's to decide and not its contents'.
pub fn body<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
    ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| inset(ui, add))
}

/// A panel's contents at their own height, for a panel that is as tall as
/// what it holds and never scrolls.
pub fn fixed<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    inset(ui, add)
}

fn inset<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pad = theme::PAD as i8;
    Frame::NONE
        .inner_margin(Margin { left: pad, right: pad, top: pad - 2, bottom: pad })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        })
        .inner
}
