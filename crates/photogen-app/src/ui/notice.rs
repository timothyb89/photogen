//! What the screen says of itself, in one look: a note, a next step, a
//! warning or an error, each a mark and a line of text.

use eframe::egui;
use egui::{Label, Response, RichText, Sense, Ui, vec2};

use super::theme::{self, color};

/// What kind of thing is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Something worth knowing, in passing.
    Note,
    /// What to do next.
    Next,
    /// Something that will print badly or not as asked.
    Warning,
    /// Something that cannot be done.
    Error,
    /// Something done.
    Done,
}

impl Kind {
    /// The color of its mark.
    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Note => color::WEAK,
            Self::Next => color::ACCENT,
            Self::Warning => color::WARN,
            Self::Error => color::ERROR,
            Self::Done => color::GOOD,
        }
    }

    /// The color of its text.
    pub fn ink(self) -> egui::Color32 {
        match self {
            Self::Note => color::WEAK,
            Self::Next | Self::Done => color::TEXT,
            Self::Warning => color::WARN,
            Self::Error => color::ERROR,
        }
    }
}

/// A line that says `text`, wrapped within the width it has, with the mark
/// of its kind before it.
pub fn notice(ui: &mut Ui, kind: Kind, text: &str) -> Response {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        mark(ui, kind, theme::SMALL + 6.0);
        ui.add(Label::new(RichText::new(text).font(theme::small_font()).color(kind.ink())).wrap())
    })
    .inner
}

/// A notice kept to one line of a bar: `text` in the size of the bar's
/// other text, cut short where the room ends, the whole of it shown on
/// hovering.
pub fn line(ui: &mut Ui, kind: Kind, text: &str) -> Response {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        mark(ui, kind, theme::ROW);
        ui.add(Label::new(RichText::new(text).color(kind.ink())).truncate().selectable(false)).on_hover_text(text)
    })
    .inner
}

/// The mark of a kind of notice, centred in a space `height` tall.
fn mark(ui: &mut Ui, kind: Kind, height: f32) {
    {
        let (mark, _) = ui.allocate_exact_size(vec2(8.0, height), Sense::hover());
        if ui.is_rect_visible(mark) {
            let center = mark.center();
            match kind {
                Kind::Note => {
                    ui.painter().circle_filled(center, 1.5, kind.color());
                }
                Kind::Warning | Kind::Error => {
                    let up = [center + vec2(0.0, -4.0), center + vec2(4.0, 3.5), center + vec2(-4.0, 3.5)];
                    ui.painter().add(egui::Shape::convex_polygon(up.to_vec(), kind.color(), egui::Stroke::NONE));
                }
                Kind::Next | Kind::Done => {
                    ui.painter().circle_filled(center, 3.0, kind.color());
                }
            }
        }
    }
}
