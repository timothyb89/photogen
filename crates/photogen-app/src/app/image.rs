//! The Image panel: the photo and its three maps, a row each; and the
//! cutout's rows, which the Settings panel shows under a subject mask.

use super::settings::number;
use super::*;
use crate::ui::{self, Kind, prop};

/// What the photo's row is for.
const PHOTO_HELP: &str = "The photo the print is planned from.";

impl App {
    /// The buttons in the Image panel's heading, from the right. Every
    /// action of the panel is on the row of the file it acts on.
    pub(super) fn image_actions(&mut self, _ui: &mut Ui) {}

    /// The Image panel: the photo, then its depth map, shading map and
    /// subject mask.
    pub(super) fn image_panel(&mut self, ui: &mut Ui) {
        let name = self.image.as_ref().map(|(path, image)| {
            (file_name(path), format!("{}\n{} x {} px", path.display(), image.width, image.height))
        });
        let mut open = false;
        ui::file::row(ui, "Photo", PHOTO_HELP, name.as_ref().map(|n| n.0.as_str()), name.as_ref().map(|n| n.1.as_str()), "none", |ui| {
            open = ui.button("Open…").on_hover_text(OPEN_HELP).accessible_name("Open an image").clicked();
        });
        if open {
            self.host.pick(FileKind::Image);
        }
        self.map_rows(ui);
    }

    /// The cutout's rows, in the Cutout section of the settings, which a
    /// subject mask brings and whose heading turns the cutout on. Rows for
    /// a way of hanging the piece show only while it hangs that way.
    pub(super) fn cutout_controls(&mut self, ui: &mut Ui) {
        let mut place = None;
        // Widths the nozzle cannot print, or prints as one fragile line,
        // noted under their rows, the sentence saying why on hovering.
        let warnings = width_warnings(&self.settings);
        let thin_tab = self.shown.as_ref().and_then(|shown| shown.outcome.summary.report.tab_warning.clone());
        let notes = |ui: &mut Ui, whats: &[Width]| {
            for warning in warnings.iter().filter(|w| whats.contains(&w.what)) {
                warning_row(ui, &warning.short, &warning.words);
            }
        };
        let s = &mut self.settings;
        let help = "Crop the print to the subject and its border, so that Printed width sets the width of the piece.";
        prop::toggle(ui, "Size by subject", help, &mut s.fit_to_subject);
        let help = "Print the outline and the edges of levels as smooth curves instead of pixel steps. The pictures here still show the steps.";
        prop::toggle(ui, "Smooth outline", help, &mut s.smooth_outline);
        let help = "Drop parts of the subject narrower than this, since they would not print or would snap off.";
        number(ui, "Narrowest part", help, &mut s.cutout_min_width_mm, 0.0..=5.0, |f| f.suffix(" mm").step(0.1))
            .accessible_name("Narrowest part of the outline kept, in mm");
        let help = "Add a border of one filament around the subject, like a sticker's. 0 turns it off.";
        number(ui, "Border", help, &mut s.border_mm, 0.0..=5.0, |f| f.suffix(" mm").step(0.1)).accessible_name("Border width in mm");
        notes(ui, &[Width::Border]);

        // The border's own rows stay in place, greyed, while there is no
        // border, so that the rows under them do not jump as it is dragged
        // to 0 and back.
        let mut picked = None;
        ui.add_enabled_ui(s.border_mm > 0.0, |ui| {
            let help = "Choose the filament that prints the border. Auto uses the lightest neutral one.";
            let lightest = "Auto (lightest)";
            let current = self.choice.border().map(str::to_string);
            prop::row(ui, "Border filament", help, |ui| {
                egui::ComboBox::from_id_salt("border filament")
                    .selected_text(current.as_deref().unwrap_or(lightest))
                    .width(ui.available_width())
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
            let heights = [
                (BorderHeight::Follow, "Follow", "Rise and fall with the subject beside it, sloping gently where the subject steps."),
                (BorderHeight::Level, "Level", "Keep one height all the way around."),
            ];
            let help = "Choose whether the border of a textured or relief cutout follows the subject's height or stays level.";
            prop::choice(ui, "Border height", help, &mut s.border_height, &heights);
            let help = "Raise the border by this share of the subject's rise. 1 matches the subject, above 1 makes a lip, and 0 keeps it as on a level print.";
            number(ui, "Border rise", help, &mut s.border_rise, 0.0..=1.5, |f| f.suffix(" ×").step(0.05))
                .accessible_name("Border rise, as a share of the subject's");
        });
        if let Some(picked) = picked {
            self.choice.set_border(picked.as_deref());
        }
        let s = &mut self.settings;

        let hangs = [
            (Hang::None, "None", ""),
            (Hang::Hole, "Hole", "Make a round hole through the whole piece, with at least 1.2 mm of the piece around it."),
            (Hang::Loop, "Loop", "Attach a ring of the border's filament to the outline, at least 1.6 mm tall and sloping up gently from the piece."),
            (Hang::Tab, "Tab", "Extend the outline into a rounded tab around a hole, with no neck or sharp corner."),
        ];
        prop::choice(ui, "Hang by", "Add a way to hang the piece, as a keychain or an ornament.", &mut s.hang, &hangs);
        if s.hang == Hang::None {
            return;
        }
        let help = "Set the diameter of the hole, or of the loop's opening.";
        number(ui, "Hole", help, &mut s.hole_mm, 0.4..=8.0, |f| f.suffix(" mm").step(0.1)).accessible_name("Hole diameter in mm");
        notes(ui, &[Width::Hole, Width::HoleWall]);
        match s.hang {
            Hang::Loop => {
                number(ui, "Loop ring", "Set the width of the loop's ring.", &mut s.loop_width_mm, 0.4..=4.0, |f| f.suffix(" mm").step(0.1))
                    .accessible_name("Loop ring width in mm");
                notes(ui, &[Width::LoopRing]);
            }
            Hang::Tab => {
                number(ui, "Tab width", "Set the width of the tab around its hole.", &mut s.tab_wall_mm, 0.4..=5.0, |f| f.suffix(" mm").step(0.1))
                    .accessible_name("Tab width round its hole in mm");
                notes(ui, &[Width::TabWall]);
                let help = "Round the corners where the tab meets the outline to this radius.";
                number(ui, "Tab fillet", help, &mut s.tab_blend_mm, 0.4..=6.0, |f| f.suffix(" mm").step(0.1))
                    .accessible_name("Tab fillet radius in mm");
                let mut raised = s.tab_least_mm.is_some();
                let heights = [
                    (false, "As border", "Make the tab as tall as the border beside it."),
                    (true, "At least", "Make the tab at least as tall as Least height. The border slopes up to it gently."),
                ];
                if prop::choice(ui, "Tab height", "Choose how tall the tab is.", &mut raised, &heights) {
                    s.tab_least_mm = raised.then_some(photogen_core::cutout::LOOP_MIN_HEIGHT_MM);
                }
                if let Some(mm) = &mut s.tab_least_mm {
                    let help = "Make the tab at least this tall, base included.";
                    number(ui, "Least height", help, mm, 0.4..=5.0, |f| f.suffix(" mm").step(0.04))
                        .accessible_name("Least tab height, base included, in mm");
                }
                // A tab thinner than holds a key ring, as last planned.
                if let Some((short, words)) = &thin_tab {
                    warning_row(ui, short, words);
                }
            }
            Hang::Hole | Hang::None => {}
        }
        prop::row(ui, "Place", "Choose where on the outline the hole, loop or tab goes.", |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if s.hang_at.is_some() && ui.button("Center").on_hover_text("Put it straight above the subject's center.").clicked() {
                    s.hang_at = None;
                }
                let on = ui.add(egui::Button::new("On the picture").selected(self.placing))
                    .on_hover_text("Show the whole photo and click where the piece should hang from.");
                if on.clicked() {
                    place = Some(!self.placing);
                }
                let words = match s.hang_at {
                    None => "above center".to_string(),
                    Some([x, y]) => format!("near {:.0}%, {:.0}%", 100.0 * x, 100.0 * y),
                };
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(words).truncate().selectable(false));
                });
            });
        });
        if let Some(placing) = place {
            self.set_placing(placing);
        }
    }
}

/// A short warning under the row it is about, which says why in full on
/// hovering.
fn warning_row(ui: &mut Ui, short: &str, words: &str) {
    ui.scope(|ui| prop::note(ui, Kind::Warning, short)).response.on_hover_text(words);
}

#[cfg(test)]
mod tests {
    use super::super::settings::tests::press;
    use super::super::tests::started;
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn mask(width: usize, height: usize) -> SubjectMask {
        SubjectMask::new(width, height, (0..width * height).map(|i| if i % width < width / 2 { 1.0 } else { 0.0 }).collect()).unwrap()
    }

    /// The screen with its image and a subject mask, drawn by a harness
    /// that finds controls by name.
    fn with_mask() -> egui_kittest::Harness<'static, App> {
        let (_ctx, mut app, _calls) = started();
        app.close_wizard();
        app.set_mask(Some((MapSource::File("frog-mask.png".into()), mask(60, 45))));
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 1600.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(3);
        harness
    }

    #[test]
    fn the_image_panel_is_a_row_for_the_photo_and_each_map() {
        let harness = with_mask();
        for row in ["Photo", "Depth map", "Shading map", "Subject mask"] {
            assert!(harness.query_by_label(row).is_some(), "{row}");
        }
        assert!(harness.query_by_label("frog.jpg").is_some(), "the photo's name");
        assert!(harness.query_by_label("frog-mask.png").is_some(), "the mask's name");
        // Used most: making a depth map, opening one, touching up the mask.
        for button in ["Make a depth map", "Open a depth map", "Open a shading map", "Touch up the subject mask", "More for the subject mask"] {
            assert!(harness.query_by_label(button).is_some(), "{button}");
        }
        // The rest are in the mask's menu until it is opened.
        assert!(harness.query_by_label("Clear the subject mask").is_none());
    }

    #[test]
    fn the_mask_s_menu_holds_its_other_actions_and_clears_it() {
        let mut harness = with_mask();
        press(&mut harness, "More for the subject mask");
        harness.run_steps(3);
        for item in ["Find the subject", "Pick the subject by clicking it", "Open a subject mask", "Clear the subject mask"] {
            assert!(harness.query_by_label(item).is_some(), "{item}");
        }
        press(&mut harness, "Clear the subject mask");
        harness.run_steps(3);
        assert!(harness.state().maps_on_screen().1.is_none());
    }

    #[test]
    fn the_cutout_is_switched_in_its_heading_and_shows_only_the_rows_of_how_it_hangs() {
        let mut harness = with_mask();
        assert!(harness.state().settings.cutout, "a mask brings its cutout");
        assert!(harness.query_by_label("Border width in mm").is_some());
        assert!(harness.query_by_label("Hole diameter in mm").is_none(), "hung by nothing, so no hole");

        press(&mut harness, "Tab");
        harness.run_steps(3);
        assert_eq!(harness.state().settings.hang, Hang::Tab);
        for row in ["Hole diameter in mm", "Tab width round its hole in mm", "Tab fillet radius in mm"] {
            assert!(harness.query_by_label(row).is_some(), "{row}");
        }
        assert!(harness.query_by_label("Loop ring width in mm").is_none());
        assert!(harness.query_by_label("Least tab height, base included, in mm").is_none(), "as tall as the border");
        press(&mut harness, "At least");
        harness.run_steps(3);
        assert_eq!(harness.state().settings.tab_least_mm, Some(photogen_core::cutout::LOOP_MIN_HEIGHT_MM));
        assert!(harness.query_by_label("Least tab height, base included, in mm").is_some());

        press(&mut harness, "Cutout on");
        harness.run_steps(3);
        assert!(!harness.state().settings.cutout);
        assert!(harness.query_by_label("Border width in mm").is_none(), "switched off, the section is its heading");
    }
}
