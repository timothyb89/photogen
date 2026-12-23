//! A list in columns whose headings stay in place while its rows scroll.
//!
//! This is `egui_extras`' table with the screen's row height and look, so
//! that every list reads alike. Give it columns, then a header and a body:
//!
//! ```ignore
//! ui::table::table(ui, "filaments")
//!     .column(Column::auto())
//!     .column(Column::remainder().clip(true))
//!     .header(ui::table::HEADING, |mut row| {
//!         row.col(|ui| ui::table::heading(ui, "Name"));
//!     })
//!     .body(|mut body| {
//!         body.row(ui::table::ROW, |mut row| {
//!             row.col(|ui| { ui.label("…"); });
//!         });
//!     });
//! ```

pub use egui_extras::{Column, TableBody, TableBuilder, TableRow};

use eframe::egui;
use egui::{Align, Layout, RichText, Ui};

use super::theme::{self, color};

/// The height of a row of a list.
pub const ROW: f32 = theme::ROW + 2.0;
/// The height of the row of column headings.
pub const HEADING: f32 = theme::ROW;
/// The space at each side of a cell: little, so that a list of five
/// columns leaves its names room in a narrow panel.
pub const CELL_MARGIN: i8 = 2;

/// A table whose rows are striped and centred on their height, whose
/// columns cannot be dragged unless asked, and whose body scrolls under
/// its headings. `id` tells it from other tables in the same panel.
pub fn table<'a>(ui: &'a mut Ui, id: &str) -> TableBuilder<'a> {
    TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .cell_margin(egui::Margin::symmetric(CELL_MARGIN, 0))
        .cell_layout(Layout::left_to_right(Align::Center))
        .auto_shrink([false, true])
}

/// A column's heading.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small_font()).color(color::WEAK)).selectable(false));
}

/// A column's heading that says more on hovering: what the column is.
pub fn heading_with_help(ui: &mut Ui, text: &str, help: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::small_font()).color(color::WEAK)).selectable(false)).on_hover_text(help);
}
