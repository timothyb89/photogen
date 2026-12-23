//! The Settings panel: the settings in folding sections, one property row
//! each, and loading, saving and resetting them.

use std::ops::RangeInclusive;

use eframe::egui::emath::Numeric;

use super::*;
use crate::ui::{self, Kind, NumberField, Section, prop};

/// What the Image and Settings panels keep of their own: how the user has
/// arranged them. It is remembered between runs; a field that should not
/// be is marked `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {}

/// Which maps are open, since each brings a section of its own.
#[derive(Clone, Copy, Debug, Default)]
struct Present {
    depth: bool,
    shading: bool,
    mask: bool,
}

impl App {
    /// The buttons in the Settings panel's heading, from the right.
    pub(super) fn settings_actions(&mut self, ui: &mut Ui) {
        let defaults = "Reset every setting to its default for the maps that are open. The chosen filaments, the base and Never on top are kept.";
        if ui::button::quiet(ui, "Defaults").on_hover_text(defaults).clicked() {
            self.settings = Settings::for_printer(self.settings.printer.clone());
            if self.depth.is_some() {
                self.settings.texture_mm = TEXTURE_WITH_DEPTH_MM;
            }
            self.settings.cutout = self.mask.is_some();
            if self.shading.is_some() {
                self.settings.shading_kept = SHADING_KEPT_WITH_MAP;
            }
        }
        if ui::button::quiet(ui, "Save…").on_hover_text("Save these settings to a JSON file.").clicked() {
            let settings = self.job_settings();
            self.host.save_settings(&settings);
        }
        if ui::button::quiet(ui, "Load…").on_hover_text("Load settings from a JSON file.").clicked() {
            self.host.pick(FileKind::Settings);
        }
    }

    /// The Settings panel: a section for the print, its layers and its
    /// color, and one for each map that brings settings of its own.
    pub(super) fn settings_panel(&mut self, ui: &mut Ui) {
        let present = Present { depth: self.depth.is_some(), shading: self.shading.is_some(), mask: self.mask.is_some() };
        if let Some(cropping) = settings_controls(ui, &mut self.settings, present, self.cropping) {
            self.set_cropping(cropping);
        }
        if present.mask {
            let mut on = self.settings.cutout;
            Section::new("cutout", "Cutout").switch(&mut on).help(CUTOUT_HELP).show(ui, |ui| self.cutout_controls(ui));
            self.settings.cutout = on;
        }
    }
}

/// What the cutout's switch does, said on its section's heading.
const CUTOUT_HELP: &str = "Print only the subject, cut to its outline. Nothing else is printed, not even the base.";

/// What a print lit from behind leaves out, said under its mode.
const REAR_LIT_NOTE: &str = "A rear-lit print ignores the depth map, the cutout and levels, and uses the subject mask only to keep lifted shade on the subject. Suggest… still ranks filaments as lit from the front.";

/// The rows of the Print, Layers and Color sections, and of Texture and
/// Shading when their maps are open. Rows that do not apply to the mode
/// are not shown. Returns whether the user asked to start or stop drawing
/// the crop on the image, which is drawn while `cropping`.
fn settings_controls(ui: &mut Ui, s: &mut Settings, present: Present, cropping: bool) -> Option<bool> {
    let flat = s.mode == Mode::Flat;
    let relief = s.mode == Mode::Relief;
    let rear = s.mode == Mode::RearLit;
    let mut draw_crop = None;

    Section::new("print", "Print").show(ui, |ui| {
        let modes = [
            (Mode::Flat, "Flat", "Mix colors in a few thin layers, with a level top."),
            (Mode::Relief, "Relief", "Raise each part by its tone, with a ramp of filaments for each region."),
            (Mode::RearLit, "Rear-lit", "Print for a light panel, judged by the light that comes through it. Use a white base filament."),
        ];
        prop::choice(ui, "Mode", "Choose how the print shows the picture.", &mut s.mode, &modes);
        if rear {
            prop::note(ui, Kind::Note, REAR_LIT_NOTE);
            let help = "Fit the print to the width and height of the holder's opening. The picture is trimmed around its center to that shape.";
            prop::row(ui, "Holder opening", help, |ui| {
                let each = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                for (side, name) in s.rear_lit.opening_mm.iter_mut().zip(["width", "height"]) {
                    let mut shown = *side;
                    ui.add(NumberField::new(&mut shown, 10.0..=400.0).suffix(" mm").decimals(1).width(each))
                        .on_hover_text(format!("The opening's {name}."))
                        .accessible_name(format!("Holder opening {name} in mm"));
                    take(side, shown, &(10.0..=400.0));
                }
            });
            let help = "Keep the print thin enough for the holder's slot. Its tallest columns and its frame use as many whole layers as fit.";
            number(ui, "Slot thickness", help, &mut s.rear_lit.thickness_mm, 0.6..=5.0, |f| f.suffix(" mm").step(0.02))
                .accessible_name("Slot thickness in mm");
            let help = "Add a dark frame around the picture for the holder's slots to cover.";
            number(ui, "Frame", help, &mut s.rear_lit.frame_mm, 0.0..=15.0, |f| f.suffix(" mm").step(0.5).decimals(1))
                .accessible_name("Frame width in mm");
        } else {
            let bed = s.printer.bed_mm[0];
            number(ui, "Printed width", "Set the width of the finished print. Its height follows the shape of the photo or crop.", &mut s.width_mm, 10.0..=bed, |f| f.suffix(" mm").decimals(1))
                .accessible_name("Printed width in mm");
        }
        draw_crop = crop_rows(ui, s, cropping);
        let in_force = s.pixel_in_force();
        let help = "Set the size of one printed pixel. Auto uses the nozzle's diameter.";
        number_auto(ui, "Pixel size", help, &mut s.pixel_mm, in_force, 0.2..=1.2, |f| f.suffix(" mm"));
    });

    Section::new("layers", "Layers").show(ui, |ui| {
        if !rear {
            let (name, help) = match flat {
                true => ("Color layers", "Mix colors in this many thin layers above the base."),
                false => ("Relief layers", "Limit the tallest column of the relief to this many layers."),
            };
            let in_force = s.stack_config().color_layers;
            let most = if flat { 12 } else { 60 };
            number_auto(ui, name, help, &mut s.layers, in_force, 1..=most, |f| f);
        }
        number(ui, "Layer height", "Print each color layer this tall.", &mut s.layer_height_mm, 0.04..=0.32, |f| f.suffix(" mm").step(0.01))
            .accessible_name("Layer height in mm");
        if rear {
            let help = "Print this much base filament under every pixel, to hide the lamps and make the picture's white. Set it to the first layer plus whole layers.";
            number(ui, "Base", help, &mut s.rear_lit.base_mm, 0.2..=1.5, |f| f.suffix(" mm").step(0.02))
                .accessible_name("Base under the picture in mm");
        } else {
            number(ui, "Base thickness", "Print the base slab under the colors this thick.", &mut s.base_thickness_mm, 0.0..=3.0, |f| {
                f.suffix(" mm").step(0.02)
            })
            .accessible_name("Base thickness in mm");
        }
        let help = "Set this to the first layer height the slicer uses.";
        number(ui, "First layer", help, &mut s.first_layer_mm, 0.08..=0.4, |f| f.suffix(" mm").step(0.01))
            .accessible_name("First layer height in mm");
        if let Some(warning) = photogen_core::job::layer_warning(s) {
            prop::note(ui, Kind::Warning, &warning);
        }
        if !rear && !base_fits_layers(s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm) {
            let said = format!(
                "A {} mm base is not a {} mm first layer plus whole {} mm layers, so the print cannot be exported.",
                s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm
            );
            prop::note(ui, Kind::Warning, &said);
        }
    });

    Section::new("color", "Color").show(ui, |ui| {
        if !rear {
            let help = "Squeeze the photo's tones into the range the filaments can print, instead of clipping them.";
            prop::toggle(ui, "Fit lightness", help, &mut s.fit_lightness);
        }
        if flat {
            let help = "Mix neighboring pixels' colors to suggest tones in between. Higher looks smoother from a distance and grainier up close. 0 turns it off.";
            number(ui, "Dither", help, &mut s.dither, 0.0..=1.0, |f| f).accessible_name("Dither strength, 0 to 1");
            let orders = [
                (Order::Free, "Free", "Let any filament go in any layer. This gives the most colors and the most broken-up layers."),
                (Order::Slabs, "Slabs", "Give each filament one slab in every pixel, in the single order that suits the photo best."),
            ];
            prop::choice(ui, "Order", "Choose how filaments may stack within a pixel.", &mut s.order, &orders);
        }
        let in_force = s.smoothness_in_force();
        let help = match relief {
            true => "Accept some color error for fewer, cleaner borders between ramps. 0 turns it off.",
            false => "Accept some color error so that neighboring pixels share stacks, for cleaner layers. 0 turns it off.",
        };
        number_auto(ui, "Smoothness", help, &mut s.smoothness, in_force, 0.0..=20.0, |f| f.logarithmic(0.05));
        let in_force = s.min_region_in_force();
        let help = "Merge specks smaller than this into their surroundings. Higher prints cleaner and loses fine detail. 0 turns it off.";
        number_auto(ui, "Smallest region", help, &mut s.min_region_mm2, in_force, 0.0..=50.0, |f| f.logarithmic(0.1).suffix(" mm²"));
        if relief {
            let help = "Divide the photo among at most this many filament ramps.";
            number(ui, "Ramps", help, &mut s.ramps, 1..=pictures::RAMP_COLORS.len(), |f| f).accessible_name("Ramps");
            let help = "Accept some color error to keep each column's height close to its neighbors'. 0 turns it off.";
            number(ui, "Height smoothness", help, &mut s.height_smoothness, 0.0..=5.0, |f| f).accessible_name("Height smoothness");
        }
        if rear {
            let help = "Weigh each extra layer of height against color error. Higher makes tones from thin color, lower from thick white.";
            number(ui, "Height cost", help, &mut s.rear_lit.height_cost, 0.0..=1.0, |f| f).accessible_name("Height cost");
            let help = "Keep the white under neighboring pixels even, which prevents dark specks. 0 lets each pixel choose alone.";
            number(ui, "Even white", help, &mut s.rear_lit.even_carrier, 0.0..=3.0, |f| f.decimals(1)).accessible_name("Even white");
        }
    });

    if flat && present.depth {
        Section::new("texture", "Texture").show(ui, |ui| {
            let help = "Raise the base under the colors to follow the depth map, with the nearest point this far above the farthest. 0 keeps the print level.";
            number(ui, "Height", help, &mut s.texture_mm, 0.0..=8.0, |f| f.suffix(" mm").step(0.02)).accessible_name("Texture height in mm");
            let in_force = s.texture_smoothing_in_force(s.pixel_in_force());
            let help = "Smooth the surface between heights over this width. Auto is one pixel. 0 turns it off.";
            number_auto(ui, "Smoothing", help, &mut s.texture_smoothing_mm, in_force, 0.0..=5.0, |f| f.suffix(" mm").step(0.1).decimals(1));
            let unit = if s.texture_step_layers == 1 { " layer" } else { " layers" };
            let help = "Rise in terraces of this many layers, like stacked paper. 1 follows every layer.";
            number(ui, "Steps", help, &mut s.texture_step_layers, 1..=10, |f| f.suffix(unit)).accessible_name("Texture steps in layers");
            let steep = [
                (Steep::Slope, "Slope", "Climb one layer at a time, following the depth map. Tall slopes cut the layers into slivers."),
                (Steep::Cliff, "Cliff", "Make one cliff halfway across each steep part, with level ground on either side."),
                (Steep::Edge, "Edge", "Put the cliff along the strongest edge of the photo within each steep part."),
            ];
            let help = "Choose what the surface does where it rises steeply, as between near and far things.";
            prop::choice(ui, "Steep parts", help, &mut s.texture_steep, &steep);
        });
    }

    if present.shading {
        Section::new("shading", "Shading").show(ui, |ui| {
            let mut percent = (s.shading_kept * 100.0).round();
            let before = percent;
            let help = "Keep this much of the scene's shading. Less lifts hard shadows that would print as dark patches. Near 0%, faces turn pale and flat.";
            number(ui, "Shading kept", help, &mut percent, 0.0..=100.0, |f| f.suffix("%").step(5.0).decimals(0));
            if percent != before {
                s.shading_kept = percent / 100.0;
            }
            if present.mask {
                let mut subject_only = !s.shade_everywhere;
                let help = "Lift shade on the subject only. A shading map counts the sky as dark, and lifting shade there bleaches the sky.";
                if prop::toggle(ui, "Subject only", help, &mut subject_only).changed() {
                    s.shade_everywhere = !subject_only;
                }
            }
        });
    }
    draw_crop
}

/// The crop's rows: whether there is one and a button to draw it on the
/// image, then, with one, its edges. With a cutout sized by its subject the
/// crop is where the subject is looked for. Returns whether drawing was
/// asked to start or stop.
fn crop_rows(ui: &mut Ui, s: &mut Settings, cropping: bool) -> Option<bool> {
    let search = s.cutout && s.fit_to_subject;
    let (label, help) = match search {
        true => ("Search area", "Look for the subject only within this part of the photo. The print is then cut to the subject found."),
        false => ("Crop", "Print only part of the photo. Draw the crop on the photo, or set its edges as fractions of the photo's width and height."),
    };
    let mut draw = None;
    prop::row(ui, label, help, |ui| {
        let mut cropped = s.crop.is_some();
        let toggle = ui.add(egui::Checkbox::without_text(&mut cropped)).accessible_name("Crop: print only part of the image");
        if toggle.changed() {
            s.crop = cropped.then_some([0.0, 0.0, 1.0, 1.0]);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = ui.add(egui::Button::new("Draw").selected(cropping))
                .on_hover_text("Drag a rectangle over the whole photo to set the crop.")
                .accessible_name("Draw the crop on the image");
            if button.clicked() {
                draw = Some(!cropping);
            }
        });
    });
    if let Some(edges) = &mut s.crop {
        for (label, sides) in [("Left, right", [(0, "left"), (2, "right")]), ("Top, bottom", [(1, "top"), (3, "bottom")])] {
            let help = "Set the crop's edges as fractions of the photo, from 0 at the left or top to 1 at the right or bottom.";
            prop::row(ui, label, help, |ui| {
                let each = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                for (at, name) in sides {
                    let mut shown = edges[at];
                    ui.add(NumberField::new(&mut shown, 0.0..=1.0).decimals(3).width(each))
                        .accessible_name(format!("Crop {name} edge, as a fraction of the image"));
                    take(&mut edges[at], shown, &(0.0..=1.0));
                }
            });
        }
    }
    draw
}

/// A number row, as [`prop::number`], that leaves a value from outside the
/// field's range (from a settings file, say) as it is until the user moves
/// it, so that showing a setting never changes it.
pub(super) fn number<N: Numeric>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    field: impl FnOnce(NumberField<'_>) -> NumberField<'_>,
) -> egui::Response {
    let mut shown = *value;
    let response = prop::number(ui, label, help, &mut shown, range.clone(), field);
    take(value, shown, &range);
    response
}

/// A row for a number the planner chooses unless the user does, as
/// [`prop::number_auto`], that leaves a value from outside the field's
/// range as it is until the user moves it or hands it back.
pub(super) fn number_auto<N: Numeric>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    value: &mut Option<N>,
    in_force: N,
    range: RangeInclusive<N>,
    field: impl FnOnce(NumberField<'_>) -> NumberField<'_>,
) {
    // The planner's own value is always within reach of the field.
    let range = if in_force.to_f64() < range.start().to_f64() {
        in_force..=*range.end()
    } else if in_force.to_f64() > range.end().to_f64() {
        *range.start()..=in_force
    } else {
        range
    };
    let mut shown = *value;
    prop::number_auto(ui, label, help, &mut shown, in_force, range.clone(), field);
    match (*value, shown) {
        (Some(mut before), Some(after)) => {
            take(&mut before, after, &range);
            *value = Some(before);
        }
        _ => *value = shown,
    }
}

/// Takes what a field `shown` holds as the value, unless it is only the
/// value brought within `range`.
fn take<N: Numeric>(value: &mut N, shown: N, range: &RangeInclusive<N>) {
    let within = value.to_f64().clamp(range.start().to_f64(), range.end().to_f64());
    if shown.to_f64() != within {
        *value = shown;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::started;
    use super::*;
    use egui_kittest::kittest::Queryable;

    /// The settings panel drawn alone, for a few frames.
    fn drawn(s: &mut Settings, present: Present) {
        let ctx = egui::Context::default();
        for time in 0..3 {
            let input = egui::RawInput { time: Some(f64::from(time)), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                settings_controls(ui, s, present, false);
            });
        }
    }

    #[test]
    fn showing_the_settings_changes_none_of_them_even_beyond_their_fields() {
        let every = Present { depth: true, shading: true, mask: true };
        for mode in [Mode::Flat, Mode::Relief, Mode::RearLit] {
            let mut s = Settings {
                mode,
                width_mm: 400.0,
                layers: Some(80),
                pixel_mm: Some(2.0),
                smoothness: Some(30.0),
                min_region_mm2: Some(0.0),
                texture_mm: 12.0,
                texture_smoothing_mm: Some(9.0),
                crop: Some([0.1, 0.2, 0.9, 0.8]),
                shading_kept: 0.33,
                ..Settings::default()
            };
            s.rear_lit.opening_mm = [500.0, 96.5];
            s.rear_lit.thickness_mm = 9.0;
            let before = s.clone();
            drawn(&mut s, every);
            assert_eq!(s, before, "{mode:?}");
        }
    }

    #[test]
    fn a_row_takes_what_the_user_sets_and_keeps_what_lies_beyond_its_field() {
        let mut width = 400.0;
        take(&mut width, 270.0, &(10.0..=270.0));
        assert_eq!(width, 400.0, "brought within the field only by being shown");
        take(&mut width, 250.0, &(10.0..=270.0));
        assert_eq!(width, 250.0, "moved by the user");
        let mut layers = 5_usize;
        take(&mut layers, 7, &(1..=12));
        assert_eq!(layers, 7);
    }

    /// Brings the control a screen reader calls `name` into view, and
    /// clicks it.
    pub(in crate::app) fn press(harness: &mut egui_kittest::Harness<'_, App>, name: &str) {
        harness.get_by_label(name).scroll_to_me();
        harness.run_steps(2);
        harness.get_by_label(name).hover();
        harness.run_steps(2);
        harness.get_by_label(name).click();
        harness.run_steps(2);
    }

    #[test]
    fn the_sections_follow_the_mode_and_the_maps() {
        // The screen with its image, drawn for its settings' sections.
        let (_ctx, mut app, _calls) = started();
        app.close_wizard();
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 1400.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(3);
        let has = |harness: &egui_kittest::Harness<'_, App>, name: &str| harness.query_by_label(name).is_some();
        for section in ["Print section", "Layers section", "Color section"] {
            assert!(has(&harness, section), "{section}");
        }
        for section in ["Texture section", "Shading section", "Cutout on"] {
            assert!(!has(&harness, section), "no map brings {section}");
        }
        assert!(has(&harness, "Printed width in mm") && has(&harness, "Dither strength, 0 to 1"));
        assert!(!has(&harness, "Crop left edge, as a fraction of the image"), "no crop, so no edges");

        press(&mut harness, "Crop: print only part of the image");
        harness.run_steps(3);
        assert_eq!(harness.state().settings.crop, Some([0.0, 0.0, 1.0, 1.0]));
        assert!(has(&harness, "Crop left edge, as a fraction of the image"));

        press(&mut harness, "Rear-lit");
        harness.run_steps(3);
        assert_eq!(harness.state().settings.mode, Mode::RearLit);
        assert!(has(&harness, "Holder opening width in mm") && has(&harness, "Base under the picture in mm"));
        assert!(!has(&harness, "Printed width in mm") && !has(&harness, "Dither strength, 0 to 1"));
    }
}
