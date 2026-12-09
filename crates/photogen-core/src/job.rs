//! One planning run, from an image and a filament set to a plan with its
//! statistics and previews. Every front end plans a print through
//! [`run`], so a choice made here (a default, a new option) reaches all of
//! them at once.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{Lab, linear_to_oklab};
use crate::export::PrintVolume;
use crate::filament::Filament;
use crate::optics::EstimateParams;
use crate::plan::{self, Plan, PlanOptions, PlanStats};
use crate::printer::{PrintSize, Printer};
use crate::raster::LinearImage;
use crate::recipe::{Palette, StackConfig, StackModel};
use crate::relief::{ReliefOptions, plan_relief};

/// Regions of one filament in one layer smaller than this, in mm², are
/// counted as small in a plan's statistics, and relief levels bumps and
/// specks under it: each is a separate dot for the printer to place.
pub const SMALL_REGION_MM2: f64 = 1.0;

/// Image colors sampled when searching for the best slab order.
const ORDER_SEARCH_SAMPLES: usize = 4000;

/// How the print carries the image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// A level top, with color mixed through a few thin layers.
    #[default]
    Flat,
    /// Height follows the image's tones, with a filament ramp per region.
    Relief,
}

/// How filaments may be arranged within a flat stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Any filament in any layer: the most colors, the most fragmented layers.
    #[default]
    Free,
    /// Each filament forms one slab per pixel, in the best single order for
    /// the image.
    Slabs,
}

/// Everything that decides how an image is planned, apart from the image
/// and the filaments themselves. Fields left out of a saved settings file
/// take their defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    /// The part of the image to print: its left, top, right and bottom
    /// edges as fractions of the image's width and height.
    pub crop: Option<[f64; 4]>,
    /// Printed width in mm.
    pub width_mm: f64,
    /// Size of one printed pixel in mm; the nozzle diameter when absent,
    /// since a printed line cannot be narrower.
    pub pixel_mm: Option<f64>,
    /// Which of the filaments makes the base slab.
    pub base: usize,
    /// Flat: filaments never to be a stack's top layer.
    pub cover: Vec<usize>,
    /// Flat: how filaments may be arranged within a stack.
    pub order: Order,
    /// Thin color layers above the base, or in relief the tallest a column
    /// may be; 5 flat and 20 relief when absent.
    pub layers: Option<usize>,
    /// Height of each color layer in mm.
    pub layer_height_mm: f64,
    /// Thickness of the base slab in mm.
    pub base_thickness_mm: f64,
    /// Compress the image's tones into what the filaments can print instead
    /// of clipping them.
    pub fit_lightness: bool,
    /// Flat: error-diffusion strength from 0 (off) to 1.
    pub dither: f32,
    /// Color error traded for coherence: what a pixel accepts per layer to
    /// match a neighbour's stack when flat, or what a pixel of border
    /// between regions on different ramps costs in relief. 1 flat and 4
    /// relief when absent.
    pub smoothness: Option<f32>,
    /// Regions smaller than this area in mm² are absorbed: of one filament
    /// in a layer when flat, of one ramp in relief. 1 flat and 4 relief
    /// when absent.
    pub min_region_mm2: Option<f64>,
    /// Relief: how many filament ramps the image may be divided between.
    pub ramps: usize,
    /// Relief: color error a pixel accepts per layer of height closer to a
    /// neighbour.
    pub height_smoothness: f32,
}

impl Default for Settings {
    fn default() -> Self {
        let stack = StackConfig::default();
        let relief = ReliefOptions::default();
        Self {
            mode: Mode::Flat,
            crop: None,
            width_mm: 180.0,
            pixel_mm: None,
            base: 0,
            cover: Vec::new(),
            order: Order::Free,
            layers: None,
            layer_height_mm: stack.layer_height_mm,
            base_thickness_mm: stack.base_thickness_mm,
            fit_lightness: true,
            dither: 0.0,
            smoothness: None,
            min_region_mm2: None,
            ramps: relief.ramps,
            height_smoothness: relief.height_smoothness,
        }
    }
}

impl Settings {
    /// The geometry of the stacks these settings ask for.
    pub fn stack_config(&self) -> StackConfig {
        let default_layers = match self.mode {
            Mode::Flat => 5,
            Mode::Relief => 20,
        };
        StackConfig {
            layer_height_mm: self.layer_height_mm,
            color_layers: self.layers.unwrap_or(default_layers),
            base_thickness_mm: self.base_thickness_mm,
            ..StackConfig::default()
        }
    }
}

/// What is particular to the mode a print was planned in.
#[derive(Clone, Debug, PartialEq)]
pub enum Detail {
    Flat {
        /// Distinct colors the filaments can print in this arrangement.
        colors: usize,
        /// Darkest and lightest printable lightness, as seen, 0 to 1.
        lightness: [f32; 2],
        /// With [`Order::Slabs`], the filaments bottom to top.
        slab_order: Option<Vec<usize>>,
    },
    Relief {
        /// The ramps in use: a filament index per layer, bottom first.
        ramps: Vec<Vec<u8>>,
        /// Index into `ramps` for every pixel.
        ramp_of: Vec<u8>,
        /// Layers printed above the base at every pixel.
        heights: Vec<u8>,
    },
}

/// A planned print and what is needed to show, judge and export it.
#[derive(Clone, Debug)]
pub struct Planned {
    pub size: PrintSize,
    pub config: StackConfig,
    /// Which of the filaments makes the base slab.
    pub base: usize,
    /// The image, cropped and at the print's resolution.
    pub source: LinearImage,
    pub plan: Plan,
    pub model: StackModel,
    pub stats: PlanStats,
    pub detail: Detail,
}

impl Planned {
    /// The print as it should look.
    pub fn predicted(&self) -> LinearImage {
        self.plan.predicted(&self.model)
    }

    /// The print as a calibrated photo of it should show it.
    pub fn measured(&self) -> LinearImage {
        self.plan.measured(&self.model)
    }

    /// Color error of every pixel against the source image, as
    /// [`delta_e`](crate::color::delta_e).
    pub fn errors(&self) -> Vec<f32> {
        let source: Vec<Lab> = self.source.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
        plan::pixel_errors(&self.plan.predicted_lab(&self.model), &source)
    }

    /// The print as a grid of filament choices, base slab included.
    pub fn volume(&self) -> PrintVolume {
        PrintVolume::from_plan(&self.plan, self.base, &self.config, self.size.pixel_mm)
    }
}

fn crop_px(image: &LinearImage, [left, top, right, bottom]: [f64; 4]) -> Result<[usize; 4], Error> {
    if !(0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0) {
        return Err(Error::InvalidPrint(
            "a crop is the image's left, top, right and bottom edges as fractions, such as 0.2, 0.2, 0.7, 0.7".into(),
        ));
    }
    let (width, height) = (image.width as f64, image.height as f64);
    let px = |fraction: f64, size: f64| (fraction * size).round() as usize;
    Ok([
        px(left, width),
        px(top, height),
        px(right, width).max(px(left, width) + 1),
        px(bottom, height).max(px(top, height) + 1),
    ])
}

/// Plans a print of `image` with `filaments` on `printer`.
pub fn run(
    image: &LinearImage,
    filaments: &[Filament],
    printer: &Printer,
    settings: &Settings,
) -> Result<Planned, Error> {
    if settings.base >= filaments.len() {
        return Err(Error::InvalidStack("the base must be one of the print's filaments".into()));
    }
    if settings.cover.iter().any(|&f| f >= filaments.len()) {
        return Err(Error::InvalidStack("a covered filament must be one of the print's filaments".into()));
    }
    if !settings.cover.is_empty() && settings.mode == Mode::Relief {
        return Err(Error::InvalidStack(
            "covering applies to flat prints; a relief's columns stop at every height, so any layer can be on top"
                .into(),
        ));
    }

    let cropped;
    let image = match settings.crop {
        Some(crop) => {
            cropped = image.crop(crop_px(image, crop)?);
            &cropped
        }
        None => image,
    };
    let pixel_mm = settings.pixel_mm.unwrap_or(printer.nozzle_mm);
    let size = printer.print_size(image.width, image.height, settings.width_mm, pixel_mm)?;
    let source = image.resize(size.width_px, size.height_px);

    let params = EstimateParams::default();
    let config = settings.stack_config();
    let area_px = |mm2: f64| (mm2 / (pixel_mm * pixel_mm)).ceil() as usize;

    let (plan, model, detail) = match settings.mode {
        Mode::Flat => {
            let (palette, slab_order) = match settings.order {
                Order::Free => {
                    (Palette::build_limited(filaments, settings.base, &config, &params, None, &settings.cover)?, None)
                }
                Order::Slabs => {
                    let stride = (source.pixels.len() / ORDER_SEARCH_SAMPLES).max(1);
                    let sample: Vec<Lab> =
                        source.pixels.iter().step_by(stride).map(|&p| linear_to_oklab(p)).collect();
                    let (palette, order) = Palette::build_best_ordered(
                        filaments,
                        settings.base,
                        &config,
                        &params,
                        &sample,
                        &settings.cover,
                    )?;
                    (palette, Some(order))
                }
            };
            let options = PlanOptions {
                fit_lightness: settings.fit_lightness,
                dither: settings.dither,
                smoothness: settings.smoothness.unwrap_or(1.0),
                min_region_px: area_px(settings.min_region_mm2.unwrap_or(1.0)),
            };
            let plan = plan::plan(&source, &palette, &options);
            let detail = Detail::Flat { colors: palette.len(), lightness: palette.lightness_range(), slab_order };
            (plan, palette.model, detail)
        }
        Mode::Relief => {
            let defaults = ReliefOptions::default();
            let options = ReliefOptions {
                ramps: settings.ramps,
                region_smoothness: settings.smoothness.unwrap_or(defaults.region_smoothness),
                height_smoothness: settings.height_smoothness,
                min_region_px: area_px(settings.min_region_mm2.unwrap_or(4.0)),
                min_island_px: area_px(SMALL_REGION_MM2),
                fit_lightness: settings.fit_lightness,
                ..defaults
            };
            let (relief, model) = plan_relief(&source, filaments, settings.base, &config, &params, &options)?;
            let detail = Detail::Relief { ramps: relief.ramps, ramp_of: relief.ramp_of, heights: relief.heights };
            (relief.plan, model, detail)
        }
    };
    let stats = plan::stats(&plan, &model, &source, area_px(SMALL_REGION_MM2));
    Ok(Planned { size, config, base: settings.base, source, plan, model, stats, detail })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::srgb8_to_linear;
    use crate::printer::SNAPMAKER_U1;

    fn filaments() -> Vec<Filament> {
        let filament = |name: &str, color, td_mm| Filament {
            brand: "Test".into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
        };
        vec![
            filament("Black", [20, 20, 20], 0.3),
            filament("White", [240, 240, 240], 4.0),
            filament("Yellow", [240, 220, 40], 6.0),
            filament("Cyan", [20, 160, 230], 6.0),
        ]
    }

    /// Left to right from dark green to pale yellow, top to bottom toward blue.
    fn image(width: usize, height: usize) -> LinearImage {
        let pixels = (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as f32 / width as f32, (i / width) as f32 / height as f32);
                srgb8_to_linear([(40.0 + 200.0 * x) as u8, (90.0 + 150.0 * x) as u8, (30.0 + 200.0 * y) as u8])
            })
            .collect();
        LinearImage { width, height, pixels }
    }

    fn small() -> Settings {
        Settings { width_mm: 16.0, ..Settings::default() }
    }

    #[test]
    fn settings_left_out_of_a_file_take_their_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"mode": "relief", "ramps": 2}"#).unwrap();
        assert_eq!(settings, Settings { mode: Mode::Relief, ramps: 2, ..Settings::default() });
        assert_eq!(settings.stack_config().color_layers, 20);
        assert_eq!(Settings::default().stack_config(), StackConfig::default());
    }

    #[test]
    fn settings_survive_being_saved() {
        let settings = Settings {
            crop: Some([0.1, 0.2, 0.8, 0.9]),
            pixel_mm: Some(0.2),
            cover: vec![1],
            order: Order::Slabs,
            smoothness: Some(0.25),
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }

    #[test]
    fn a_flat_job_is_the_flat_planner_at_print_size() {
        let (image, filaments) = (image(120, 90), filaments());
        let planned = run(&image, &filaments, &SNAPMAKER_U1, &small()).unwrap();
        assert_eq!((planned.size.width_px, planned.size.height_px), (40, 30));
        assert_eq!(planned.source, image.resize(40, 30));

        let config = StackConfig::default();
        let palette = Palette::build(&filaments, 0, &config, &EstimateParams::default()).unwrap();
        let options = PlanOptions { smoothness: 1.0, min_region_px: 7, ..PlanOptions::default() };
        assert_eq!(planned.plan, plan::plan(&planned.source, &palette, &options));
        assert_eq!(planned.stats, plan::stats(&planned.plan, &planned.model, &planned.source, 7));
        assert_eq!(planned.detail, Detail::Flat { colors: palette.len(), lightness: palette.lightness_range(), slab_order: None });

        assert_eq!(planned.errors().len(), 40 * 30);
        let volume = planned.volume();
        assert_eq!((volume.width, volume.height, volume.layers.len()), (40, 30, 6));
        assert!(volume.layers[0].cells.iter().all(|&f| f == 0));
    }

    #[test]
    fn a_crop_plans_only_that_part_of_the_image() {
        let (image, filaments) = (image(120, 90), filaments());
        let settings = Settings { crop: Some([0.5, 0.0, 1.0, 1.0]), ..small() };
        let planned = run(&image, &filaments, &SNAPMAKER_U1, &settings).unwrap();
        // Half as wide, so at the same printed width it is twice as tall.
        assert_eq!((planned.size.width_px, planned.size.height_px), (40, 60));
        assert_eq!(planned.source, image.crop([60, 0, 120, 90]).resize(40, 60));

        for crop in [[0.5, 0.0, 0.5, 1.0], [0.0, 0.0, 1.2, 1.0], [0.0, 0.6, 1.0, 0.4]] {
            let settings = Settings { crop: Some(crop), ..small() };
            assert!(run(&image, &filaments, &SNAPMAKER_U1, &settings).is_err(), "{crop:?}");
        }
    }

    #[test]
    fn a_relief_job_reports_its_ramps_and_heights() {
        let (image, filaments) = (image(60, 45), filaments());
        let settings = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..small() };
        let planned = run(&image, &filaments, &SNAPMAKER_U1, &settings).unwrap();
        assert_eq!(planned.plan.depth, 8);
        let Detail::Relief { ramps, ramp_of, heights } = &planned.detail else { panic!("not a relief") };
        assert!(!ramps.is_empty() && ramps.len() <= 2);
        assert_eq!((ramp_of.len(), heights.len()), (40 * 30, 40 * 30));
        assert!(heights.iter().all(|&h| h <= 8));
        // The volume is as tall as its tallest column, over the base.
        let tallest = usize::from(*heights.iter().max().unwrap());
        let filled = planned.volume().layers.iter().filter(|l| l.cells.iter().any(|&f| f != crate::recipe::EMPTY)).count();
        assert_eq!(filled, tallest + 1);
    }

    #[test]
    fn settings_that_cannot_be_printed_are_refused() {
        let (image, filaments) = (image(60, 45), filaments());
        let refused = |settings: Settings| run(&image, &filaments, &SNAPMAKER_U1, &settings).is_err();
        assert!(refused(Settings { base: 4, ..small() }));
        assert!(refused(Settings { cover: vec![9], ..small() }));
        assert!(refused(Settings { mode: Mode::Relief, cover: vec![1], ..small() }));
        assert!(refused(Settings { width_mm: 400.0, ..small() }));
        assert!(!refused(Settings { cover: vec![1], order: Order::Slabs, ..small() }));
    }
}
