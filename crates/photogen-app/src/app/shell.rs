//! The screen's frame: the left column's three panels, each under a
//! heading that stays in place, and the dock at the right that shows the
//! levels or the statistics.

use super::*;
use crate::ui;

/// What the dock at the right of the pictures shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dock {
    /// The objects on levels of their own.
    Levels,
    /// Everything said about the plan.
    Statistics,
}

/// What each part of the screen keeps of how the user has arranged it,
/// remembered between runs. Each part's is defined in its own file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Panels {
    /// The Image and Settings panels.
    pub inputs: super::settings::State,
    /// The Filaments panel.
    pub filaments: super::filaments::PanelState,
    /// The two views in the middle.
    pub views: super::views::State,
    /// The toolbar and the status bar.
    pub chrome: super::chrome::State,
}

/// The least height of the Filaments and Settings panels, in points.
pub(super) const LEAST_PANEL: f32 = 90.0;

/// The share of the left column's height the Filaments panel takes until
/// the user drags its edge; the settings have the rest.
const FILAMENTS_SHARE: f32 = 0.36;

impl App {
    /// The left column: the image, the filaments and the settings. Image
    /// is as tall as its rows; the edge between Filaments and Settings is
    /// the user's to drag; a folded panel is its heading, and the room it
    /// gives up goes to the panel below it, or above it for the last.
    pub(super) fn left_column(&mut self, ui: &mut Ui) {
        let frame = ui::panel::frame();
        let left = egui::Panel::left("inputs").frame(frame).default_size(self.left_width).size_range(320.0..=720.0).show(ui, |ui| {
            let column = ui.available_height();
            // A few rows, all of them always in view.
            egui::Panel::top("image").frame(frame).resizable(false).show(ui, |ui| {
                let mut open = self.image_open;
                ui::panel::header(ui, "Image", Some(&mut open), |ui| self.image_actions(ui));
                self.image_open = open;
                if self.image_open {
                    ui::panel::fixed(ui, |ui| self.image_panel(ui));
                }
            });
            if self.settings_open {
                if self.filaments_open {
                    let most = (ui.available_height() - LEAST_PANEL).max(LEAST_PANEL);
                    let height = self.filaments_height.unwrap_or((column * FILAMENTS_SHARE).round());
                    let panel = egui::Panel::top("filaments")
                        .frame(frame)
                        .resizable(true)
                        .default_size(height)
                        .size_range(LEAST_PANEL..=most)
                        .show(ui, |ui| {
                            self.filaments_header(ui);
                            ui::panel::body(ui, "filaments", |ui| self.filaments_panel(ui));
                        });
                    self.filaments_height = Some(panel.response.rect.height());
                } else {
                    egui::Panel::top("filaments folded").frame(frame).resizable(false).show(ui, |ui| self.filaments_header(ui));
                }
                egui::CentralPanel::no_frame().frame(frame).show(ui, |ui| {
                    self.settings_header(ui);
                    ui::panel::body(ui, "settings", |ui| self.settings_panel(ui));
                });
            } else {
                egui::Panel::bottom("settings folded").frame(frame).resizable(false).show(ui, |ui| self.settings_header(ui));
                egui::CentralPanel::no_frame().frame(frame).show(ui, |ui| {
                    self.filaments_header(ui);
                    if self.filaments_open {
                        ui::panel::body(ui, "filaments", |ui| self.filaments_panel(ui));
                    }
                });
            }
        });
        self.left_width = left.response.rect.width();
    }

    /// The Filaments panel's heading, with the panel's own buttons.
    fn filaments_header(&mut self, ui: &mut Ui) {
        let mut open = self.filaments_open;
        ui::panel::header(ui, "Filaments", Some(&mut open), |ui| self.filaments_actions(ui));
        self.filaments_open = open;
    }

    /// The Settings panel's heading, with the buttons that load, save and
    /// reset the settings.
    fn settings_header(&mut self, ui: &mut Ui) {
        let mut open = self.settings_open;
        ui::panel::header(ui, "Settings", Some(&mut open), |ui| self.settings_actions(ui));
        self.settings_open = open;
    }

    /// The dock at the right: the levels or the statistics, chosen by the
    /// tabs at its head or the buttons at the right of the toolbar.
    pub(super) fn dock_panel(&mut self, ui: &mut Ui) {
        // A level made, opened or brought by a print opens the dock on
        // the levels, where its row and what can be done with it are.
        let levels = self.level_count();
        if levels > self.levels_seen {
            self.dock = Some(Dock::Levels);
        }
        self.levels_seen = levels;

        let mut open = self.dock.is_some();
        let mut shown = self.dock.unwrap_or(self.dock_last);
        egui::Panel::right("dock")
            .frame(ui::panel::frame())
            .default_size(340.0)
            .size_range(300.0..=700.0)
            .show_collapsible(ui, &mut open, |ui| {
                let tabs = [
                    (Dock::Levels, "Levels", "The parts of the picture raised above the rest."),
                    (Dock::Statistics, "Statistics", "The print's size, color error and tool changes."),
                ];
                ui::segmented::tabs(ui, &mut shown, &tabs);
                match shown {
                    Dock::Levels => {
                        ui::panel::body(ui, "levels", |ui| self.levels_section(ui));
                    }
                    Dock::Statistics => {
                        ui::panel::body(ui, "statistics", |ui| self.statistics_panel(ui));
                    }
                }
            });
        self.dock_last = shown;
        self.dock = open.then_some(shown);
    }

    /// The buttons at the right of the toolbar that open the dock on one
    /// of what it shows, and close it again.
    pub(super) fn dock_buttons(&mut self, ui: &mut Ui) {
        let buttons = [
            (Dock::Statistics, "Statistics", "Show the print's size, color error and tool changes."),
            (Dock::Levels, "Levels", "Show the levels, the parts of the picture raised above the rest."),
        ];
        for (dock, name, help) in buttons {
            let on = self.dock == Some(dock);
            if ui::button::tool(ui, on, name).on_hover_text(help).clicked() {
                self.dock = (!on).then_some(dock);
            }
        }
    }
}
