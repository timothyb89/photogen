//! One setting: its label in the column every label stands in, and its
//! control filling the rest of the row.
//!
//! Hovering anywhere on the row says what the setting does, so the help is
//! given once, to the row, and not to the label and each control again.

use eframe::egui;
use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{Align, Label, Layout, Response, RichText, Sense, Ui, UiBuilder, vec2};

use super::number::NumberField;
use super::segmented::{self, Choice};
use super::theme::{self, color};

/// A row with `label` in the label column and whatever `add` puts in the
/// rest of it. `add`'s ui is as wide as the room left, so a control that
/// fills its ui (a [`NumberField`], a segmented choice) reaches the
/// panel's edge. Hovering over the row shows `help` ("" for none).
pub fn row<R>(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::ROW), Sense::hover());
    let label_width = theme::LABEL.min(width * 0.45);
    let label_rect = rect.with_max_x(rect.left() + label_width);
    let control_rect = rect.with_min_x(label_rect.right() + ui.spacing().item_spacing.x);
    let ink = if ui.is_enabled() { color::WEAK } else { theme::mix(color::PANEL, color::WEAK, 0.55) };
    ui.scope_builder(UiBuilder::new().max_rect(label_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.add(Label::new(RichText::new(label).color(ink)).truncate().selectable(false));
    });
    let inner = ui
        .scope_builder(UiBuilder::new().max_rect(control_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.set_height(theme::ROW);
            add(ui)
        })
        .inner;
    if !help.is_empty() {
        ui.interact(rect, ui.scope_id().with(("row", label)), Sense::hover()).on_hover_text(help);
    }
    inner
}

/// A row whose control is a number: see [`NumberField`]. `field` finishes
/// it (its unit, decimals, step); `name` is what a screen reader calls it.
pub fn number<N: Numeric>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    field: impl FnOnce(NumberField<'_>) -> NumberField<'_>,
) -> Response {
    row(ui, label, help, |ui| ui.add(field(NumberField::new(value, range))).accessible_name(label))
}

/// A row for a number the planner chooses unless the user does: the field
/// shows the value in force, and "Auto" at its right hands the choice back
/// to the planner. `value` is `None` while the planner chooses. Returns the
/// field's response, for a name of its own or more to say on hovering.
pub fn number_auto<N: Numeric>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    value: &mut Option<N>,
    in_force: N,
    range: RangeInclusive<N>,
    field: impl FnOnce(NumberField<'_>) -> NumberField<'_>,
) -> Response {
    row(ui, label, help, |ui| {
        let auto_width = 46.0;
        let field_width = (ui.available_width() - auto_width - ui.spacing().item_spacing.x).max(48.0);
        let mut shown = value.unwrap_or(in_force);
        let before = shown.to_f64();
        let response = ui.add(field(NumberField::new(&mut shown, range)).width(field_width)).accessible_name(label);
        // Moving the field takes the choice from the planner.
        if shown.to_f64() != before {
            *value = Some(shown);
        }
        let mut auto = value.is_none();
        let button = ui
            .add_sized([auto_width, theme::ROW], egui::Button::selectable(auto, "Auto"))
            .on_hover_text("Let the planner choose this value.")
            .accessible_name(format!("{label}: let the planner choose"));
        if button.clicked() {
            auto = !auto;
            *value = if auto { None } else { Some(shown) };
        }
        response
    })
}

/// A row whose control is a box to tick. The label says what is turned
/// on; nothing is written beside the box again.
pub fn toggle(ui: &mut Ui, label: &str, help: &str, on: &mut bool) -> Response {
    row(ui, label, help, |ui| ui.add(egui::Checkbox::without_text(on)).accessible_name(label))
}

/// A row whose control is one of a few: see [`segmented::segmented`].
/// Returns whether the choice changed.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, label: &str, help: &str, current: &mut T, choices: &[Choice<'_, T>]) -> bool {
    row(ui, label, help, |ui| segmented::segmented(ui, current, choices))
}

/// A line under a row, in the control column, for what must be said about
/// the row above it: a warning, or what a value amounts to. Returns the
/// line's response, for more to say on hovering.
pub fn note(ui: &mut Ui, kind: super::Kind, text: &str) -> Response {
    let indent = theme::LABEL.min(ui.available_width() * 0.45) + ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        super::notice(ui, kind, text)
    })
    .inner
}
