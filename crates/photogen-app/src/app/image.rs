//! The Image panel: the photo, its maps, the cutout's controls under a
//! subject mask, and the levels.

use super::*;

impl App {
    /// The Image panel: the image and its maps.
    pub(super) fn image_panel(&mut self, ui: &mut Ui) {
        ui.heading("Image");
        ui.horizontal(|ui| {
            if ui.button("Open…").on_hover_text(OPEN_HELP).accessible_name("Open an image").clicked() {
                self.host.pick(FileKind::Image);
            }
            match &self.image {
                Some((path, image)) => {
                    ui.weak(format!("{} x {} px", image.width, image.height));
                    ui.add(egui::Label::new(file_name(path)).truncate()).on_hover_text(path.display().to_string());
                }
                None => {
                    ui.weak("none");
                }
            }
        });
        self.map_rows(ui);
        if self.mask.is_some() {
            ui.indent("cutout", |ui| self.cutout_controls(ui));
        }
        self.levels_section(ui);
    }

    /// The cutout's controls, shown under the subject mask that brings them.
    pub(super) fn cutout_controls(&mut self, ui: &mut Ui) {
        let mut place = None;
        // Widths the nozzle cannot print, or prints as one fragile line,
        // noted on a row of their own under their controls, the sentence
        // saying why on hovering.
        let warnings = width_warnings(&self.settings);
        let thin_tab = self.shown.as_ref().and_then(|shown| shown.outcome.summary.report.tab_warning.clone());
        let note = |ui: &mut Ui, whats: &[Width]| {
            for warning in warnings.iter().filter(|w| whats.contains(&w.what)) {
                ui.label("");
                ui.colored_label(ui.visuals().warn_fg_color, &warning.short).on_hover_text(&warning.words);
                ui.end_row();
            }
        };
        let s = &mut self.settings;
        ui.checkbox(&mut s.cutout, "Cut the print to the subject's outline").on_hover_text(
            "Print only the subject, cut to its outline, as the subject mask gives it; nothing is printed elsewhere, not even the base",
        );
        ui.add_enabled_ui(s.cutout, |ui| {
            ui.checkbox(&mut s.fit_to_subject, "Size the print by the subject").on_hover_text(
                "Crop the print to the subject and its border, so that the printed width is the piece's own and not the whole image's",
            );
            ui.checkbox(&mut s.smooth_outline, "Smooth the printed outline").on_hover_text(
                "Print the outline as a curve, by moving it up to half a pixel, instead of in pixel-sized steps. \
                 The pictures here still show it in steps. The edges of levels are smoothed or stepped with it",
            );
            egui::Grid::new("cutout").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Narrowest part").on_hover_text(
                    "Parts of the outline narrower than this, in mm, are dropped, since they would not print or would snap off",
                );
                ui.add(slider(&mut s.cutout_min_width_mm, 0.0..=5.0).suffix(" mm").step_by(0.1).max_decimals(2))
                    .accessible_name("Narrowest part of the outline kept, in mm");
                ui.end_row();

                ui.label("Border").on_hover_text("Width in mm of a border of one filament around the subject, as a sticker has. 0 for none");
                ui.add(slider(&mut s.border_mm, 0.0..=5.0).suffix(" mm").step_by(0.1).max_decimals(2))
                    .accessible_name("Border width in mm");
                ui.end_row();
                note(ui, &[Width::Border]);

                ui.label("Border filament").on_hover_text("Which of the chosen filaments makes the border");
                let lightest = "lightest (the planner's choice)";
                let current = self.choice.border().map(str::to_string);
                let shown = current.as_deref().map_or(lightest, |label| label);
                let mut picked = None;
                ui.add_enabled_ui(s.border_mm > 0.0, |ui| {
                    egui::ComboBox::new("border filament", "")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current.is_none(), lightest).clicked() {
                                picked = Some(None);
                            }
                            for label in &self.choice.chosen {
                                if ui.selectable_label(current.as_deref() == Some(label), label).clicked() {
                                    picked = Some(Some(label.clone()));
                                }
                            }
                        })
                        .response
                        .accessible_name("Border filament");
                });
                if let Some(picked) = picked {
                    self.choice.set_border(picked.as_deref());
                }
                ui.end_row();

                ui.label("Border height").on_hover_text(
                    "On a textured or relief cutout: whether the border follows the subject's height, changing gently along its length, or stands level all round",
                );
                ui.add_enabled_ui(s.border_mm > 0.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut s.border_height, BorderHeight::Follow, "Follows the subject")
                            .on_hover_text("Rises and falls with the subject beside it, ramping gently where the subject steps");
                        ui.radio_value(&mut s.border_height, BorderHeight::Level, "Level")
                            .on_hover_text("One height all the way round");
                    });
                });
                ui.end_row();

                ui.label("Border rise").on_hover_text(
                    "How much of the subject's rise the border takes: of the subject beside it when following, of its highest point when level. 0 as on a level print, 1 the subject's height, above 1 a lip standing proud of it",
                );
                ui.add_enabled_ui(s.border_mm > 0.0, |ui| {
                    ui.add(slider(&mut s.border_rise, 0.0..=1.5).suffix(" ×").step_by(0.05).max_decimals(2))
                        .accessible_name("Border rise, as a share of the subject's");
                });
                ui.end_row();

                ui.label("Hang by").on_hover_text("Something to hang the piece by, as a keychain or an ornament");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut s.hang, Hang::None, "Nothing");
                    ui.radio_value(&mut s.hang, Hang::Hole, "A hole")
                        .on_hover_text("A round hole through the piece, base and all, with at least 1.2 mm of the piece round it");
                    ui.radio_value(&mut s.hang, Hang::Loop, "A loop").on_hover_text(
                        "A ring joined to the outline from outside, of the border's filament, standing at least 1.6 mm and climbing gently from the piece",
                    );
                    ui.radio_value(&mut s.hang, Hang::Tab, "A tab").on_hover_text(
                        "The outline swells into a rounded tab round a hole, with fillets where it meets the outline: no neck and no corner",
                    );
                });
                ui.end_row();

                let hanging = s.hang != Hang::None;
                ui.label("Hole").on_hover_text("Diameter in mm of the hole, or of the loop's opening");
                ui.add_enabled_ui(hanging, |ui| {
                    ui.add(slider(&mut s.hole_mm, 0.4..=8.0).suffix(" mm").step_by(0.1).max_decimals(2))
                        .accessible_name("Hole diameter in mm");
                });
                ui.end_row();
                note(ui, &[Width::Hole, Width::HoleWall]);

                ui.label("Loop ring").on_hover_text("Width in mm of the loop's ring");
                ui.add_enabled_ui(s.hang == Hang::Loop, |ui| {
                    ui.add(slider(&mut s.loop_width_mm, 0.4..=4.0).suffix(" mm").step_by(0.1).max_decimals(2))
                        .accessible_name("Loop ring width in mm");
                });
                ui.end_row();
                note(ui, &[Width::LoopRing]);

                ui.label("Tab").on_hover_text("Width in mm of the tab round its hole, and the radius in mm of the fillets where it meets the outline");
                ui.add_enabled_ui(s.hang == Hang::Tab, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(slider(&mut s.tab_wall_mm, 0.4..=5.0).suffix(" mm").step_by(0.1).max_decimals(2))
                            .on_hover_text("Width of the tab round its hole")
                            .accessible_name("Tab width round its hole in mm");
                        ui.add(slider(&mut s.tab_blend_mm, 0.4..=6.0).suffix(" mm").step_by(0.1).max_decimals(2))
                            .on_hover_text("Radius of the fillets where the tab meets the outline")
                            .accessible_name("Tab fillet radius in mm");
                    });
                });
                ui.end_row();
                note(ui, &[Width::TabWall]);

                ui.label("Tab height").on_hover_text(
                    "How tall the tab stands: as the border beside it, or at least a height you choose, base included, the border climbing to it gently",
                );
                ui.add_enabled_ui(s.hang == Hang::Tab, |ui| {
                    ui.horizontal(|ui| {
                        let mut raised = s.tab_least_mm.is_some();
                        let asked = ui
                            .checkbox(&mut raised, "at least")
                            .on_hover_text("Raise the tab to at least this height, base included; the border climbs to it gently");
                        if asked.changed() {
                            s.tab_least_mm = raised.then_some(photogen_core::cutout::LOOP_MIN_HEIGHT_MM);
                        }
                        match &mut s.tab_least_mm {
                            Some(mm) => {
                                ui.add(slider(mm, 0.4..=5.0).suffix(" mm").step_by(0.04).max_decimals(2))
                                    .accessible_name("Least tab height, base included, in mm");
                            }
                            None => {
                                ui.weak("as the border");
                            }
                        }
                    });
                });
                ui.end_row();
                // A tab thinner than holds a key ring, as last planned.
                if s.hang == Hang::Tab
                    && let Some((short, words)) = &thin_tab
                {
                    ui.label("");
                    ui.colored_label(ui.visuals().warn_fg_color, short).on_hover_text(words);
                    ui.end_row();
                }

                ui.label("Place").on_hover_text("Where on the outline the hole, loop or tab goes");
                ui.add_enabled_ui(hanging, |ui| {
                    ui.horizontal(|ui| {
                        let words = match s.hang_at {
                            None => "above the centre".to_string(),
                            Some([x, y]) => format!("near {:.0}%, {:.0}%", 100.0 * x, 100.0 * y),
                        };
                        ui.label(words);
                        if ui
                            .add(egui::Button::selectable(self.placing, "On the picture"))
                            .on_hover_text("Show the whole image and click where the piece should hang from")
                            .clicked()
                        {
                            place = Some(!self.placing);
                        }
                        if s.hang_at.is_some() && ui.small_button("Centre").on_hover_text("Back to straight above the subject's centre").clicked() {
                            s.hang_at = None;
                        }
                    });
                });
                ui.end_row();
            });
        });
        if let Some(placing) = place {
            self.set_placing(placing);
        }
    }
}
