//! Two panes with a divider between them that can be dragged.
//!
//! Left alone, the panes are arranged for the pictures they show (side by
//! side or one above the other, in halves). Dragging the divider makes the
//! split the user's, which is remembered; a double-click on it hands the
//! arrangement back.

use eframe::egui;
use egui::{CursorIcon, Rect, Sense, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};

use super::theme::color;

/// The least of the area a pane keeps, however far the divider is dragged.
pub const LEAST: f32 = 0.15;

/// How two panes share their area, when the user has said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// The first pane's share of the area and whether the panes are one
    /// above the other, once the divider has been dragged; `None` while
    /// the arrangement is automatic.
    pub chosen: Option<(f32, bool)>,
}

impl Split {
    /// The two panes within `area`, `gap` apart. `stacked` is the automatic
    /// arrangement: whether the pictures show larger one above the other.
    pub fn panes(&self, area: Rect, gap: f32, stacked: bool) -> [Rect; 2] {
        let (share, stacked) = self.chosen.unwrap_or((0.5, stacked));
        let share = share.clamp(LEAST, 1.0 - LEAST);
        if stacked {
            let first = ((area.height() - gap) * share).round();
            [
                Rect::from_min_size(area.min, vec2(area.width(), first)),
                Rect::from_min_max(pos2(area.min.x, area.min.y + first + gap), area.max),
            ]
        } else {
            let first = ((area.width() - gap) * share).round();
            [
                Rect::from_min_size(area.min, vec2(first, area.height())),
                Rect::from_min_max(pos2(area.min.x + first + gap, area.min.y), area.max),
            ]
        }
    }

    /// Lays the two panes out in `area` and draws the divider between them,
    /// which takes drags and a double-click. Returns the panes.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, gap: f32, stacked: bool) -> [Rect; 2] {
        let panes = self.panes(area, gap, stacked);
        let now_stacked = self.chosen.map_or(stacked, |(_, stacked)| stacked);
        let divider = if now_stacked {
            Rect::from_min_max(pos2(area.min.x, panes[0].max.y), pos2(area.max.x, panes[1].min.y))
        } else {
            Rect::from_min_max(pos2(panes[0].max.x, area.min.y), pos2(panes[1].min.x, area.max.y))
        };
        let response = ui
            .interact(divider.expand(2.0), ui.scope_id().with("split divider"), Sense::click_and_drag())
            .on_hover_text("Drag to resize the two views. Double-click to arrange them automatically.")
            .accessible_name("Divider between the two views");
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if now_stacked { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
            ui.painter().rect_filled(divider, 2.0, if response.dragged() { color::ACCENT } else { color::FIELD_ACTIVE });
        }
        if response.double_clicked() {
            self.chosen = None;
        } else if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let share = if now_stacked {
                (pointer.y - area.min.y - gap / 2.0) / (area.height() - gap).max(1.0)
            } else {
                (pointer.x - area.min.x - gap / 2.0) / (area.width() - gap).max(1.0)
            };
            self.chosen = Some((share.clamp(LEAST, 1.0 - LEAST), now_stacked));
        }
        self.panes(area, gap, stacked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(806.0, 406.0))
    }

    #[test]
    fn left_alone_the_panes_are_halves_as_the_pictures_ask() {
        let split = Split::default();
        let [a, b] = split.panes(area(), 6.0, false);
        assert_eq!((a.width(), b.width()), (400.0, 400.0));
        assert_eq!(a.height(), 406.0);
        let [a, b] = split.panes(area(), 6.0, true);
        assert_eq!((a.height(), b.height()), (200.0, 200.0));
        assert_eq!(b.min.y - a.max.y, 6.0);
    }

    #[test]
    fn a_dragged_split_keeps_its_share_and_its_direction() {
        let split = Split { chosen: Some((0.25, false)) };
        // The pictures would now show larger stacked, but the user's split stands.
        let [a, b] = split.panes(area(), 6.0, true);
        assert_eq!(a.width(), 200.0);
        assert_eq!(b.width(), 600.0);
        assert_eq!(b.max, area().max);
    }

    #[test]
    fn neither_pane_can_be_dragged_away() {
        let split = Split { chosen: Some((0.0, false)) };
        let [a, _] = split.panes(area(), 6.0, false);
        assert_eq!(a.width(), 120.0);
        let split = Split { chosen: Some((1.0, true)) };
        let [_, b] = split.panes(area(), 6.0, true);
        assert_eq!(b.height(), 60.0);
    }
}
