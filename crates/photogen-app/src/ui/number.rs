//! A number as one control: drag it to change it, click it to type it, and
//! see from how much of it is filled where it stands in its range.
//!
//! It takes the place of a slider with a number box beside it, in half the
//! width, so a row of a panel is a label and one control.

use eframe::egui;
use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{Color32, CornerRadius, DragValue, Response, Sense, Stroke, Ui, UiBuilder, Widget, vec2};

use super::theme::{self, color};

/// A number within a range, drawn as a field that fills from the left as
/// the number rises. Dragging across the whole field covers the whole
/// range; a click or a double-click types a value; the arrow keys step it.
pub struct NumberField<'a> {
    get_set: Box<dyn 'a + FnMut(Option<f64>) -> f64>,
    range: RangeInclusive<f64>,
    suffix: &'a str,
    decimals: usize,
    fixed: bool,
    step: Option<f64>,
    logarithmic: Option<f64>,
    width: Option<f32>,
}

impl<'a> NumberField<'a> {
    pub fn new<N: Numeric>(value: &'a mut N, range: RangeInclusive<N>) -> Self {
        let whole = N::INTEGRAL;
        Self {
            get_set: Box::new(move |new: Option<f64>| {
                if let Some(new) = new {
                    *value = N::from_f64(new);
                }
                value.to_f64()
            }),
            range: range.start().to_f64()..=range.end().to_f64(),
            suffix: "",
            decimals: if whole { 0 } else { 2 },
            fixed: false,
            step: whole.then_some(1.0),
            logarithmic: None,
            width: None,
        }
    }

    /// The unit, written after the number (with its space: `" mm"`).
    pub fn suffix(mut self, suffix: &'a str) -> Self {
        self.suffix = suffix;
        self
    }

    /// The most decimals shown.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// Always this many decimals, so that a column of values lines up
    /// ("1.00 mm" and not "1 mm").
    pub fn fixed_decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self.fixed = true;
        self
    }

    /// Values are whole multiples of this.
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    /// For a range worth as much care at its low end as at its high one:
    /// a drag changes the value in proportion to itself, and the fill
    /// follows its logarithm. `smallest` is the least value above zero
    /// that matters.
    pub fn logarithmic(mut self, smallest: f64) -> Self {
        self.logarithmic = Some(smallest.max(f64::MIN_POSITIVE));
        self
    }

    /// A width of its own, where it should not fill the row.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Where `value` stands in the range, from 0 to 1.
    fn filled(&self, value: f64) -> f32 {
        let (low, high) = (*self.range.start(), *self.range.end());
        if high <= low {
            return 0.0;
        }
        let t = match self.logarithmic {
            Some(smallest) => {
                let scale = |v: f64| ((v - low).max(0.0) / smallest).ln_1p();
                scale(value) / scale(high)
            }
            None => (value - low) / (high - low),
        };
        t.clamp(0.0, 1.0) as f32
    }
}

impl Widget for NumberField<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or_else(|| ui.available_width()).max(48.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, theme::ROW), Sense::hover());
        let value = (self.get_set)(None);
        let filled = self.filled(value);
        let (low, high) = (*self.range.start(), *self.range.end());
        let enabled = ui.is_enabled();

        if ui.is_rect_visible(rect) {
            let hovered = enabled && ui.rect_contains_pointer(rect);
            let radius = CornerRadius::same(theme::RADIUS);
            let painter = ui.painter();
            painter.rect_filled(rect, radius, if hovered { color::FIELD_HOVER } else { color::FIELD });
            if filled > 0.0 {
                let part = rect.with_max_x(rect.left() + rect.width() * filled);
                // Quieter than a chosen button: a panel of fields should not
                // read as a wall of the accent color.
                let fill = theme::mix(color::FIELD, color::ACCENT_FILL, if hovered { 1.0 } else { 0.7 });
                let fill = if enabled { fill } else { theme::mix(color::FIELD, fill, 0.35) };
                painter.with_clip_rect(part.intersect(painter.clip_rect())).rect_filled(rect, radius, fill);
            }
        }

        // Dragged across its whole width, the field covers its whole range;
        // on a logarithmic one each point is a hundredth of the value.
        let speed = match self.logarithmic {
            Some(smallest) => value.abs().max(smallest) * 0.01,
            None => (high - low) / f64::from(rect.width()),
        };
        let (step, get_set) = (self.step, &mut self.get_set);
        let stepped = move |new: Option<f64>| {
            let new = new.map(|v| match step {
                Some(step) if step > 0.0 => ((v / step).round() * step).clamp(low, high),
                _ => v.clamp(low, high),
            });
            get_set(new)
        };
        let field = DragValue::from_get_set(stepped)
            .range(low..=high)
            // A value from a settings file beyond the range is shown as it
            // is, and changes only when the user moves the field.
            .clamp_existing_to_range(false)
            .speed(speed)
            .max_decimals(self.decimals)
            .min_decimals(if self.fixed { self.decimals } else { 0 })
            .suffix(self.suffix)
            .update_while_editing(false);
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            // The field is drawn above; the number over it has no face of
            // its own until it is being typed.
            let widgets = &mut ui.visuals_mut().widgets;
            for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.noninteractive] {
                state.bg_fill = Color32::TRANSPARENT;
                state.weak_bg_fill = Color32::TRANSPARENT;
                state.bg_stroke = Stroke::NONE;
            }
            ui.add_sized(rect.size(), field)
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fill_follows_the_value_through_the_range() {
        let mut value = 0.2_f64;
        let field = NumberField::new(&mut value, 0.0..=0.8);
        assert_eq!(field.filled(0.0), 0.0);
        assert!((field.filled(0.2) - 0.25).abs() < 1e-6);
        assert_eq!(field.filled(0.8), 1.0);
        assert_eq!(field.filled(2.0), 1.0, "a value beyond the range fills the field and no more");
    }

    #[test]
    fn a_logarithmic_field_gives_its_low_end_as_much_room() {
        let mut value = 1.0_f64;
        let field = NumberField::new(&mut value, 0.0..=20.0).logarithmic(0.05);
        assert_eq!(field.filled(0.0), 0.0);
        assert!(field.filled(1.0) > 0.4, "1 of 20 is near the middle, not a twentieth of the way");
        assert_eq!(field.filled(20.0), 1.0);
    }

    #[test]
    fn whole_numbers_step_by_one_and_show_no_decimals() {
        let mut layers = 5_usize;
        let field = NumberField::new(&mut layers, 1..=12);
        assert_eq!(field.step, Some(1.0));
        assert_eq!(field.decimals, 0);
    }
}
