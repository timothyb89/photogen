//! The Settings panel: one control per setting, and loading, saving and
//! resetting them.

use super::*;

/// What the Image and Settings panels keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {}

impl App {
    /// The buttons in the Settings panel's heading, from the right.
    pub(super) fn settings_actions(&mut self, ui: &mut Ui) {
        {
            let defaults = "Put every setting back to its default, as if the image's maps had just been opened: \
                            a depth map brings its texture, a subject mask its cutout and a shading map its lifted shadows. \
                            The filaments chosen, their base and the never-on-top marks stay as they are";
            if crate::ui::button::quiet(ui, "Defaults").on_hover_text(defaults).clicked() {
                self.settings = Settings::for_printer(self.settings.printer.clone());
                if self.depth.is_some() {
                    self.settings.texture_mm = TEXTURE_WITH_DEPTH_MM;
                }
                self.settings.cutout = self.mask.is_some();
                if self.shading.is_some() {
                    self.settings.shading_kept = SHADING_KEPT_WITH_MAP;
                }
            }
            if crate::ui::button::quiet(ui, "Save…").on_hover_text("Save these settings as a JSON file").clicked() {
                let settings = self.job_settings();
                self.host.save_settings(&settings);
            }
            if crate::ui::button::quiet(ui, "Load…").on_hover_text("Load settings from a JSON file").clicked() {
                self.host.pick(FileKind::Settings);
            }
        }
    }

    /// The Settings panel: one control per setting, and under them the
    /// cutout's, which a subject mask brings.
    pub(super) fn settings_panel(&mut self, ui: &mut Ui) {
        let has_depth = self.depth.is_some();
        if settings_controls(ui, &mut self.settings, has_depth) {
            self.set_cropping(true);
        }
        if self.mask.is_some() {
            crate::ui::Section::new("cutout", "Cutout").show(ui, |ui| self.cutout_controls(ui));
        }
    }
}

/// One control per setting, each showing the value the core will use.
/// Controls that do not apply to the current mode are not shown.
/// Returns whether the user asked to draw the crop on the image.
fn settings_controls(ui: &mut Ui, s: &mut Settings, has_depth: bool) -> bool {
    let flat = s.mode == Mode::Flat;
    let relief = s.mode == Mode::Relief;
    let rear = s.mode == Mode::RearLit;
    let mut draw_crop = false;
    egui::Grid::new("settings").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Mode").on_hover_text(
            "Flat: a level top with color mixed through a few layers. Relief: height follows the image's tones, with a filament ramp per region. Rear-lit: a print for a light panel, judged by the light it passes",
        );
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.mode, Mode::Flat, "Flat");
            ui.radio_value(&mut s.mode, Mode::Relief, "Relief");
            ui.radio_value(&mut s.mode, Mode::RearLit, "Rear-lit").on_hover_text(
                "A print to stand in front of a light panel: every pixel a column on a thin base of the base filament, which should be a white, with the other filaments laid on it in the order chosen",
            );
        });
        ui.end_row();

        if rear {
            ui.label("");
            ui.add(egui::Label::new(RichText::new(REAR_LIT_NOTE).weak()).wrap());
            ui.end_row();

            ui.label("Holder opening").on_hover_text(
                "Width and height in mm of the opening the print slides into. The print is made to fit it, and the picture is trimmed about its middle to that shape",
            );
            ui.horizontal(|ui| {
                for (side, name) in s.rear_lit.opening_mm.iter_mut().zip(["width", "height"]) {
                    ui.add(egui::DragValue::new(side).range(10.0..=400.0).speed(0.5).max_decimals(1).suffix(" mm"))
                        .on_hover_text(format!("The opening's {name} in mm"))
                        .accessible_name(format!("Holder opening {name} in mm"));
                }
            });
            ui.end_row();

            ui.label("Slot thickness").on_hover_text("The holder's slot in mm: the print's tallest columns and its frame are the whole layers that fit");
            ui.add(slider(&mut s.rear_lit.thickness_mm, 0.6..=5.0).suffix(" mm").step_by(0.02).max_decimals(2))
                .accessible_name("Slot thickness in mm");
            ui.end_row();

            ui.label("Frame").on_hover_text("Width in mm of the dark frame around the picture, which the holder's slots cover");
            ui.add(slider(&mut s.rear_lit.frame_mm, 0.0..=15.0).suffix(" mm").step_by(0.5).max_decimals(1))
                .accessible_name("Frame width in mm");
            ui.end_row();

            ui.label("Base under the picture").on_hover_text(
                "Thickness in mm of the base filament under every pixel, which hides the lamps and is the picture's white: the first layer plus whole layers",
            );
            ui.add(slider(&mut s.rear_lit.base_mm, 0.2..=1.5).suffix(" mm").step_by(0.02).max_decimals(2))
                .accessible_name("Base under the picture in mm");
            ui.end_row();

            ui.label("Height cost").on_hover_text(
                "How much color error (2 is just visible) one more layer of height is worth: higher makes tones from thin color, lower from thick white",
            );
            ui.add(slider(&mut s.rear_lit.height_cost, 0.0..=1.0).max_decimals(2)).accessible_name("Height cost");
            ui.end_row();

            ui.label("Even white").on_hover_text(
                "How much color error one layer of white more or fewer than the columns within 2 mm hold is worth. It keeps one tone from being made of thick white beside thin white under more color, which print as dark specks; 0 lets every pixel choose alone",
            );
            ui.add(slider(&mut s.rear_lit.even_carrier, 0.0..=3.0).max_decimals(1)).accessible_name("Even white");
            ui.end_row();
        } else {
            ui.label("Printed width").on_hover_text("Printed width in mm");
            ui.add(slider(&mut s.width_mm, 10.0..=s.printer.bed_mm[0]).suffix(" mm").max_decimals(1))
                .accessible_name("Printed width in mm");
            ui.end_row();
        }

        ui.label("Pixel size").on_hover_text("Size of one printed pixel in mm; auto is the nozzle diameter");
        let in_force = s.pixel_in_force();
        auto(ui, "Pixel size in mm", &mut s.pixel_mm, in_force, |ui, v| {
            ui.add(slider(v, 0.2..=1.2).suffix(" mm").max_decimals(2))
        });
        ui.end_row();

        // Sized by its subject, a print looks for the subject within the crop.
        let search = s.cutout && s.fit_to_subject;
        ui.label(if search { "Search area" } else { "Crop" }).on_hover_text(if search {
            "Where the subject is looked for: its left, top, right and bottom edges as fractions of the image's width and height. The print is then cut to the subject found"
        } else {
            "Print only part of the image: its left, top, right and bottom edges as fractions of the image's width and height"
        });
        ui.horizontal(|ui| {
            let mut cropped = s.crop.is_some();
            let toggle = ui.checkbox(&mut cropped, "").on_hover_text("Print only part of the image");
            if toggle.accessible_name("Crop: print only part of the image").changed() {
                s.crop = cropped.then_some([0.0, 0.0, 1.0, 1.0]);
            }
            if ui
                .small_button("Draw…")
                .on_hover_text("Choose the crop by dragging a rectangle over the whole image")
                .accessible_name("Draw the crop on the image")
                .clicked()
            {
                draw_crop = true;
            }
            let mut edges = s.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            ui.add_enabled_ui(cropped, |ui| {
                for (edge, name) in edges.iter_mut().zip(["left", "top", "right", "bottom"]) {
                    ui.add(egui::DragValue::new(edge).range(0.0..=1.0).speed(0.005).max_decimals(3))
                        .on_hover_text(format!("The crop's {name} edge, as a fraction of the image"))
                        .accessible_name(format!("Crop {name} edge, as a fraction of the image"));
                }
            });
            if cropped {
                s.crop = Some(edges);
            }
        });
        ui.end_row();

        if !rear {
            let layers_help = if flat { "Thin color layers above the base" } else { "The tallest a relief column may be, in layers" };
            let layers_name = if flat { "Color layers" } else { "Relief layers" };
            ui.label(layers_name).on_hover_text(layers_help);
            let in_force = s.stack_config().color_layers;
            let most = if flat { 12 } else { 60 };
            auto(ui, layers_name, &mut s.layers, in_force, |ui, v| ui.add(slider(v, 1..=most)));
            ui.end_row();
        }

        ui.label("Layer height").on_hover_text("Height of each color layer in mm");
        ui.add(slider(&mut s.layer_height_mm, 0.04..=0.32).suffix(" mm").step_by(0.01).max_decimals(2))
            .accessible_name("Layer height in mm");
        ui.end_row();

        if !rear {
            ui.label("Base thickness").on_hover_text("Thickness of the base slab in mm");
            ui.add(slider(&mut s.base_thickness_mm, 0.0..=3.0).suffix(" mm").step_by(0.02).max_decimals(2))
                .accessible_name("Base thickness in mm");
            ui.end_row();
        }

        ui.label("First layer").on_hover_text("First layer height the slicer will use, in mm");
        ui.add(slider(&mut s.first_layer_mm, 0.08..=0.4).suffix(" mm").step_by(0.01).max_decimals(2))
            .accessible_name("First layer height in mm");
        ui.end_row();

        if let Some(warning) = photogen_core::job::layer_warning(s) {
            ui.label("");
            ui.add(egui::Label::new(RichText::new(warning).color(ui.visuals().warn_fg_color)).wrap());
            ui.end_row();
        }
        if !rear && !base_fits_layers(s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm) {
            ui.label("");
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "A {} mm base is not a {} mm first layer plus whole {} mm layers, so it cannot be exported",
                    s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm
                ),
            );
            ui.end_row();
        }

        if !rear {
            ui.label("Fit lightness").on_hover_text("Compress the image's tones into what the filaments can print instead of clipping them");
            ui.checkbox(&mut s.fit_lightness, "compress tones to the printable range");
            ui.end_row();
        }

        if flat {
            ui.label("Dither").on_hover_text("Error-diffusion strength from 0 (off) to 1");
            ui.add(slider(&mut s.dither, 0.0..=1.0)).accessible_name("Dither strength, 0 to 1");
            ui.end_row();

            ui.label("Order").on_hover_text("How filaments may be arranged within a stack");
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.order, Order::Free, "Free")
                    .on_hover_text("Any filament in any layer: the most colors, the most fragmented layers");
                ui.radio_value(&mut s.order, Order::Slabs, "Slabs")
                    .on_hover_text("Each filament forms one slab per pixel, in the best single order for the image");
            });
            ui.end_row();
        }

        ui.label("Smoothness").on_hover_text(
            "Color error traded for coherence: what a pixel accepts per layer to match a neighbour's stack when flat or lit from behind, or what a pixel of border between regions on different ramps costs in relief (0 = off)",
        );
        let in_force = s.smoothness_in_force();
        auto(ui, "Smoothness", &mut s.smoothness, in_force, |ui, v| {
            ui.add(slider(v, 0.0..=20.0).logarithmic(true).smallest_positive(0.05))
        });
        ui.end_row();

        ui.label("Smallest region").on_hover_text(
            "Absorb regions smaller than this area in mm²: of one filament in a layer when flat or lit from behind, of one ramp in relief (0 = off)",
        );
        let in_force = s.min_region_in_force();
        auto(ui, "Smallest region in mm²", &mut s.min_region_mm2, in_force, |ui, v| {
            ui.add(slider(v, 0.0..=50.0).logarithmic(true).smallest_positive(0.1).suffix(" mm²"))
        });
        ui.end_row();

        if relief {
            ui.label("Ramps").on_hover_text("How many filament ramps the image may be divided between");
            ui.add(slider(&mut s.ramps, 1..=pictures::RAMP_COLORS.len())).accessible_name("Ramps");
            ui.end_row();

            ui.label("Height smoothness").on_hover_text("Color error a pixel accepts per layer of height closer to a neighbour");
            ui.add(slider(&mut s.height_smoothness, 0.0..=5.0)).accessible_name("Height smoothness");
            ui.end_row();
        }

        if flat && has_depth {
            ui.label("Texture height").on_hover_text(
                "How far the nearest point of the scene stands above the farthest, in mm. The base rises by this much under the colors, following the depth map. 0 leaves the print level",
            );
            ui.add(slider(&mut s.texture_mm, 0.0..=8.0).suffix(" mm").step_by(0.02).max_decimals(2))
                .accessible_name("Texture height in mm");
            ui.end_row();

            ui.label("Texture smoothing").on_hover_text(
                "How gently the surface moves between heights: the width in mm of the blur the depth map gets (0 = none)",
            );
            let in_force = s.texture_smoothing_in_force(s.pixel_in_force());
            auto(ui, "Texture smoothing in mm", &mut s.texture_smoothing_mm, in_force, |ui, v| {
                ui.add(slider(v, 0.0..=5.0).suffix(" mm").step_by(0.1).max_decimals(1))
            });
            ui.end_row();

            ui.label("Texture steps").on_hover_text(
                "The surface rises in steps of this many layers, as terraces, like stacked paper; 1 for every layer",
            );
            let unit = if s.texture_step_layers == 1 { " layer" } else { " layers" };
            ui.add(slider(&mut s.texture_step_layers, 1..=10).suffix(unit)).accessible_name("Texture steps in layers");
            ui.end_row();

            ui.label("Steep parts").on_hover_text(
                "What the surface does where it rises by more than a stack of color layers within a few pixels, as between near and far things",
            );
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.texture_steep, Steep::Slope, "Slope")
                    .on_hover_text("A slope, a layer at a time, as the depth map gives it; tall ones cut the layers into slivers");
                ui.radio_value(&mut s.texture_steep, Steep::Cliff, "Cliff")
                    .on_hover_text("One cliff half way across each steep part, level up to it on either side");
                ui.radio_value(&mut s.texture_steep, Steep::Edge, "Edge")
                    .on_hover_text("One cliff along the strongest edge in the picture within each steep part");
            });
            ui.end_row();
        }
    });
    draw_crop
}

/// What a print lit from behind leaves out, said where its mode is chosen.
const REAR_LIT_NOTE: &str = "Planned from the image, its crop and its shading map, with the subject mask used only to keep lifted shade to the subject: the depth map, the cutout and levels are not used, and Suggest still ranks filaments by reflected color.";

/// A control for a setting the core fills in when it is unset: "auto"
/// shows the value in force and stores nothing; unticking it starts from
/// that value. `name` names the control for a screen reader.
fn auto<T: Copy>(
    ui: &mut Ui,
    name: &str,
    value: &mut Option<T>,
    in_force: T,
    control: impl FnOnce(&mut Ui, &mut T) -> egui::Response,
) {
    ui.horizontal(|ui| {
        let mut automatic = value.is_none();
        let toggle = ui.checkbox(&mut automatic, "auto").on_hover_text("Use the value the planner picks for this mode");
        if toggle.accessible_name(format!("{name}: the planner's own")).changed() {
            *value = if automatic { None } else { Some(in_force) };
        }
        let mut shown = value.unwrap_or(in_force);
        ui.add_enabled_ui(!automatic, |ui| control(ui, &mut shown).accessible_name(name));
        if value.is_some() {
            *value = Some(shown);
        }
    });
}
