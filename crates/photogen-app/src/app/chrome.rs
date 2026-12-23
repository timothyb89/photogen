//! The screen's chrome: the toolbar along the top, the status line along
//! the bottom and the window that reports an export.

use super::*;

/// What the box that keeps the photo in an exported file says it does.
const PICTURES_HELP: &str = "Keep the photo, the depth map and the shading map in the exported 3MF, so that it can be opened here again \
                             by itself. Unticked, for a file to give to someone else, the file names them and holds only the settings, \
                             the filaments, the masks and the levels: it is smaller, and opens here again when the photo is beside it \
                             or is opened after it";

/// What an export's report says of the project its file keeps.
const KEPT_HELP: &str = "The 3MF keeps the photo, its maps, the levels, the filaments with their values as they are now and every \
                         setting: open it here again, as a photo is opened, to carry on with this print or to see what it was made \
                         from. Anyone given the file is given the photo with it";

/// Why a cutout has no frame, for the disabled frame box.
const OWN_FRAME_WHEN_REAR_LIT: &str = "A print lit from behind has a dark frame of its own, for its holder's slots to cover";
const NO_FRAME_FOR_CUTOUT: &str = "A cutout cannot be framed: the frame would be a loose ring around a loose piece";

/// What the toolbar and the status bar keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {}

impl App {
    pub(super) fn status(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let reason = self.job_inputs().err();
            if self.schedule.stopping() {
                ui.spinner();
                ui.label(match self.schedule.held() {
                    true => "Stopping…",
                    false => "Stopping the plan of earlier settings…",
                });
            } else if self.schedule.running() {
                if ui.small_button("Stop").on_hover_text("Stop this plan; change a setting to plan again").clicked() {
                    self.stop_planning();
                }
                ui.spinner();
                ui.label(self.planning_words());
            } else if let Some(reason) = reason {
                ui.label(reason);
            } else if let Some(error) = &self.plan_error {
                ui.colored_label(ui.visuals().error_fg_color, format!("Cannot plan this: {error}"));
            } else if self.schedule.held() {
                ui.label("Stopped. Change a setting to plan again");
            } else if self.schedule.stale() || self.shown.is_none() {
                ui.label("Waiting for the controls to settle…");
            } else if let Some(shown) = &self.shown {
                ui.label(format!("Planned in {:.1} s", shown.outcome.seconds));
                // The numbers worth seeing without opening the statistics.
                ui.separator();
                let report = &shown.outcome.summary.report;
                let mut hover = "The print's size, its color error against the source, and its tool changes".to_string();
                if let Some(changes) = &report.changes {
                    hover = format!("{hover}. {changes}");
                }
                // Where it pauses for filaments to be changed, when and what.
                for line in report.pauses.iter().chain(&report.no_loading) {
                    hover = format!("{hover}\n{line}");
                }
                let color = match report.no_loading {
                    Some(_) => ui.visuals().warn_fg_color,
                    None => ui.visuals().text_color(),
                };
                ui.label(RichText::new(&report.headline).color(color)).on_hover_text(hover);
            }
            if let Some(note) = self.host.planning_note() {
                ui.separator();
                ui.colored_label(ui.visuals().warn_fg_color, note);
            }
            if let Some((error, text)) = self.messages.last() {
                ui.separator();
                if *error {
                    ui.colored_label(ui.visuals().error_fg_color, text);
                } else {
                    ui.label(text);
                }
            }
        });
    }

    /// The toolbar along the top: opening an image, exporting, drawing the
    /// crop, and the statistics panel's switch.
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("Open image…").on_hover_text(OPEN_HELP).clicked() {
                self.host.pick(FileKind::Image);
            }
            ui.separator();
            let ready = self.planned_and_current();
            let button = ui.add_enabled(ready, egui::Button::new("Export 3MF…"));
            let button = button
                .on_hover_text(
                    "Write the print for the slicer, with its description and preview beside it. The file keeps the photo, \
                     its maps, the filaments and every setting too, so that it can be opened here again",
                )
                .on_disabled_hover_text("Export once the plan is made from the current settings");
            if button.clicked() {
                self.export(None);
            }
            let rear_lit = self.settings.mode == Mode::RearLit;
            let cutout = self.is_cutout() && !rear_lit;
            let mut framed = self.framed && !cutout && !rear_lit;
            ui.add_enabled(!cutout && !rear_lit, egui::Checkbox::new(&mut framed, "Frame for photographing"))
                .on_hover_text(
                    "Surround the print with a dark outline, a light band and a strip of tool swatches, so that a photo of it can be found, evenly lit and checked against the preview",
                )
                .on_disabled_hover_text(if rear_lit { OWN_FRAME_WHEN_REAR_LIT } else { NO_FRAME_FOR_CUTOUT });
            if !cutout && !rear_lit {
                self.framed = framed;
            }
            let mut pictures = !self.leave_out_pictures;
            ui.checkbox(&mut pictures, "Photo in the file").on_hover_text(PICTURES_HELP);
            self.leave_out_pictures = !pictures;
            if rear_lit {
                ui.weak("(it has its own frame)").on_hover_text(OWN_FRAME_WHEN_REAR_LIT);
            } else if cutout {
                ui.weak("(no frame for a cutout)").on_hover_text(NO_FRAME_FOR_CUTOUT);
            }
            if self.exported.is_some() && ui.small_button("Last export…").clicked() {
                self.export_window = true;
            }
            ui.separator();
            let mut cropping = self.cropping;
            let crop = ui
                .add_enabled(self.image.is_some(), egui::Button::selectable(cropping, "Crop"))
                .on_hover_text("Choose the part of the image to print by dragging a rectangle over it");
            if crop.clicked() {
                cropping = !cropping;
                self.set_cropping(cropping);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.dock_buttons(ui);
                ui.separator();
                self.printer_button(ui);
            });
        });
    }

    /// What the last export wrote and how to slice it, as the command line
    /// says it, in a window of its own.
    pub(super) fn export_report(&mut self, ctx: &egui::Context) {
        let mut open = self.export_window;
        let below_toolbar = ctx.content_rect().center_top() + vec2(-280.0, 70.0);
        let window = egui::Window::new("Export")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .default_pos(below_toolbar);
        window.show(ctx, |ui| match &self.exported {
            Some(Ok(e)) => {
                let [w, h, t] = e.report.size_mm;
                ui.label(format!(
                    "Wrote {} ({w:.0} x {h:.0} x {t:.2} mm, {:.1} MB)",
                    e.report.path.display(),
                    e.report.megabytes
                ));
                match &e.report.sheet {
                    // A print that pauses is loaded as its sheet says, not in
                    // the order the filaments were given.
                    Some((text, path)) => {
                        ui.label(format!(
                            "Slice with layer height {} mm, first layer height {} mm and 100% infill.",
                            e.slicing.layer_height_mm, e.slicing.first_layer_mm
                        ));
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "It pauses for filaments to be changed: follow these instructions, also written to {}.",
                                    path.display()
                                ))
                                .strong(),
                            )
                            .wrap(),
                        );
                        if ui.button("Copy").on_hover_text("Copy the instructions as text").accessible_name("Copy the filament changes").clicked() {
                            ui.ctx().copy_text(text.clone());
                        }
                        egui::ScrollArea::vertical().id_salt("sheet").max_height(360.0).show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
                        });
                    }
                    None => {
                        ui.label(format!(
                            "Slice with layer height {} mm, first layer height {} mm and 100% infill, and load:",
                            e.slicing.layer_height_mm, e.slicing.first_layer_mm
                        ));
                        for (i, label) in e.slicing.labels.iter().enumerate() {
                            ui.label(format!("    filament {}: {label}", i + 1));
                        }
                    }
                }
                match (&e.report.preview, &e.report.description) {
                    (Some(preview), Some(description)) => ui.label(format!(
                        "Wrote {} (how the print should look from above) and {} (what was planned, which the 3MF holds too: \
                         a photo of the print is compared with either)",
                        preview.display(),
                        description.display()
                    )),
                    (Some(preview), None) => ui.label(format!("Wrote {} (how the print should look)", preview.display())),
                    _ => ui.weak("Only the 3MF is written here. It holds what was planned, which a photo of the print is compared with"),
                };
                if e.report.project && e.slicing.left_out.is_empty() {
                    ui.add(egui::Label::new(KEPT_HELP).wrap());
                } else if e.report.project {
                    ui.add(
                        egui::Label::new(format!(
                            "The 3MF keeps every setting, the filaments with their values as they are now, the masks and the levels, \
                             and names without holding {}. Opened here again it takes them from beside it or asks for the photo, \
                             so keep those files to carry on with this print",
                            e.slicing.left_out.join(", ")
                        ))
                        .wrap(),
                    );
                }
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("Export failed: {e}"));
            }
            None => {}
        });
        self.export_window = open;
    }
}
