//! A group of settings within a panel, under a heading that folds it.

use eframe::egui;
use egui::collapsing_header::CollapsingState;
use egui::{Response, Sense, Stroke, Ui, WidgetInfo, vec2};

use super::icon;
use super::theme::{self, color};

/// A folding group of rows with a heading. Whether it is open is
/// remembered between runs under its `id`.
///
/// A group that a setting turns on and off (the cutout, say) carries that
/// setting as a box in its heading with [`Section::switch`]; switched off,
/// it shows its heading alone.
pub struct Section<'a> {
    id: &'a str,
    title: &'a str,
    open: bool,
    switch: Option<&'a mut bool>,
    help: Option<&'a str>,
}

impl<'a> Section<'a> {
    pub fn new(id: &'a str, title: &'a str) -> Self {
        Self { id, title, open: true, switch: None, help: None }
    }

    /// Whether it is open the first time it is seen.
    pub fn default_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The setting that turns the whole group on, as a box in its heading.
    pub fn switch(mut self, on: &'a mut bool) -> Self {
        self.switch = Some(on);
        self
    }

    /// What hovering over the heading says.
    pub fn help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    /// Draws the heading, and the rows `add` makes while the group is open
    /// (and switched on, if it has a switch). Returns what `add` returned.
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let id = ui.make_persistent_id(("section", self.id));
        let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, self.open);
        let on = self.switch.as_ref().is_none_or(|on| **on);

        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::SECTION), Sense::click());
        let shown = state.is_open() && on;
        response.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, shown, format!("{} section", self.title)));
        let box_width = if self.switch.is_some() { ui.spacing().icon_width + 6.0 } else { 0.0 };
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, color::RULE));
            let openness = if on { state.openness(ui.ctx()) } else { 0.0 };
            let ink = if response.hovered() { color::STRONG } else { color::WEAK };
            icon::chevron(painter, egui::pos2(rect.left() + 5.0, rect.center().y + 1.0), openness, ink);
            let title = if on { color::TEXT } else { color::WEAK };
            painter.text(
                egui::pos2(rect.left() + 16.0 + box_width, rect.center().y + 1.0),
                egui::Align2::LEFT_CENTER,
                self.title,
                theme::heading_font(),
                title,
            );
        }
        let mut switched = None;
        if let Some(on) = self.switch {
            let at = egui::Rect::from_min_size(egui::pos2(rect.left() + 15.0, rect.top() + 1.0), vec2(box_width, theme::SECTION));
            let before = *on;
            let name = format!("{} on", self.title);
            ui.put(at, egui::Checkbox::without_text(on)).widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, before, &name));
            switched = Some(*on != before).filter(|changed| *changed).map(|_| *on);
        }
        let response: Response = match self.help {
            Some(help) => response.on_hover_text(help),
            None => response,
        };
        match switched {
            // Turned on, it opens to show what it has turned on.
            Some(true) => state.set_open(true),
            Some(false) => {}
            None if response.clicked() && on => state.toggle(ui),
            None => {}
        }
        state.store(ui.ctx());
        if !on {
            return None;
        }
        let body = state.show_body_unindented(ui, |ui| {
            let inner = add(ui);
            ui.add_space(4.0);
            inner
        });
        body.map(|body| body.inner)
    }
}
