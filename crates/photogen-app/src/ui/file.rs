//! A file the print is made from: what it is, its name, and what can be
//! done with it.

use eframe::egui;
use egui::{Align, Label, Layout, RichText, Ui};

use super::prop;
use super::theme::color;

/// A row for a file: `label` in the label column, then the buttons
/// `actions` adds (the first of them rightmost), and the file's `name` in
/// the room left between, shortened in the middle if it is too long, its
/// `whole` path shown on hovering. Without a name the row says `none`
/// (for instance "none", or "made here").
pub fn row(ui: &mut Ui, label: &str, help: &str, name: Option<&str>, whole: Option<&str>, none: &str, actions: impl FnOnce(&mut Ui)) {
    prop::row(ui, label, help, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| match name {
                Some(name) => {
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let fits = |text: &str| ui.painter().layout_no_wrap(text.to_string(), font.clone(), color::TEXT).size().x;
                    let shown = shortened(name, ui.available_width(), fits);
                    let response = ui.add(Label::new(shown).truncate().selectable(false));
                    if let Some(whole) = whole {
                        response.on_hover_text(whole);
                    }
                }
                None => {
                    ui.add(Label::new(RichText::new(none).color(color::WEAK)).truncate().selectable(false));
                }
            });
        });
    });
}

/// `name` cut in the middle to fit `width`, keeping its start and its end
/// (where a file's kind and a number in its name are), as measured by
/// `fits`.
pub fn shortened(name: &str, width: f32, fits: impl Fn(&str) -> f32) -> String {
    if fits(name) <= width {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    // Take ever more from the middle until what is left fits.
    for cut in 1..chars.len().saturating_sub(2) {
        let keep = chars.len() - cut;
        let (head, tail) = (keep.div_ceil(2), keep / 2);
        let text: String = chars[..head].iter().chain(['…'].iter()).chain(chars[chars.len() - tail..].iter()).collect();
        if fits(&text) <= width {
            return text;
        }
    }
    chars.first().map(|first| format!("{first}…")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_count(text: &str) -> f32 {
        text.chars().count() as f32
    }

    #[test]
    fn a_name_that_fits_is_left_whole() {
        assert_eq!(shortened("frog.jpg", 8.0, by_count), "frog.jpg");
    }

    #[test]
    fn a_long_name_keeps_its_start_and_its_end() {
        let name = "White-lipped_tree_frog_(Nyctimystes_infrafrenatus)_Daintree.jpg";
        let short = shortened(name, 21.0, by_count);
        assert_eq!(short.chars().count(), 21);
        assert!(short.starts_with("White-lipp"), "{short}");
        assert!(short.ends_with("intree.jpg"), "{short}");
        assert!(short.contains('…'));
    }

    #[test]
    fn a_name_with_no_room_is_one_letter_and_the_mark() {
        assert_eq!(shortened("frog.jpg", 1.0, by_count), "f…");
    }
}
