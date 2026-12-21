//! One planning run of a print to be lit from behind, from an image and a
//! filament set to its plan, its pictures and its file for the slicer.
//! Every front end plans a rear-lit print through [`run`], as flat and
//! relief prints go through [`crate::job::run`].

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{delta_e, linear_to_oklab};
use crate::export::{PrintVolume, write_3mf};
use crate::filament::Filament;
use crate::job::{Maps, Settings, crop_px, same_view};
use crate::optics::EstimateParams;
use crate::plan::{ErrorStats, error_stats};
use crate::raster::LinearImage;
use crate::rearlit::{self, RearLitModel, RearLitOptions, RearLitPlan};
use crate::recipe::EMPTY;
use crate::shade;
use crate::watch::{Stage, Watch, reached};

/// What a rear-lit print needs to know beyond the settings every print
/// has: the holder it slides into and how its columns are built. Fields
/// left out of a saved settings file take their defaults.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RearLitSettings {
    /// The opening of the light panel's holder, width and height in mm.
    /// The print is made to fit it, the picture trimmed to its shape.
    pub opening_mm: [f64; 2],
    /// The holder's slot in mm: the print is at most the whole layers that
    /// fit.
    pub thickness_mm: f64,
    /// Dark frame around the picture in mm, for the holder's slots to
    /// cover.
    pub frame_mm: f64,
    /// The carrier under every pixel in mm, enough to hide the lamps: the
    /// first layer plus whole layers.
    pub base_mm: f64,
    /// How much color error one more layer of height is worth: higher
    /// makes tone from thin color, lower from thick white.
    pub height_cost: f32,
    /// How much color error one layer of the carrier more or fewer than
    /// the columns within 2 mm hold is worth. It keeps one tone from
    /// being made of thick carrier beside thin carrier under more color,
    /// which print as specks; 0 lets every pixel choose alone.
    pub even_carrier: f32,
    /// The share of the light the print turns back that the panel returns.
    pub panel_return: f64,
}

/// How far around a pixel its surroundings reach when their carrier is
/// counted, in mm.
const CARRIER_SURROUNDINGS_MM: f64 = 2.0;

impl Default for RearLitSettings {
    fn default() -> Self {
        Self { opening_mm: [144.5, 96.5], thickness_mm: 2.8, frame_mm: 6.0, base_mm: 0.52, height_cost: 0.1, even_carrier: 1.0, panel_return: 0.0 }
    }
}

/// What the picture is taken to lie over when the light is off, as the
/// share of the room's light it returns: a switched-off panel.
pub const UNLIT_BACKING: f64 = 0.5;

/// A planned rear-lit print and what is needed to show, judge and export
/// it.
#[derive(Clone, Debug)]
pub struct RearLitPrint {
    pub plan: RearLitPlan,
    pub model: RearLitModel,
    pub options: RearLitOptions,
    pub pixel_mm: f64,
    /// The image as planned: cropped, trimmed to the opening's shape and
    /// at the print's resolution, without the frame.
    pub picture: LinearImage,
    /// Which of the filaments carries the picture's tones and lies toward
    /// the light.
    pub carrier: usize,
}

/// Plans a print of `image` to be lit from behind, with `filaments` on the
/// printer the settings name. The settings' base filament is the carrier;
/// the rest are laid on it in the order given. Of `maps` the shading map
/// is used, to lift shade where the settings keep less than all of it,
/// and the subject mask, to keep that change to the subject. `watch` is
/// told each stage, and ends the run with [`Error::Stopped`] by answering
/// no.
pub fn run(image: &LinearImage, maps: &Maps, filaments: &[Filament], settings: &Settings, watch: Watch) -> Result<RearLitPrint, Error> {
    let invalid = |why: String| Err(Error::InvalidPrint(why));
    settings.printer.check()?;
    if settings.base >= filaments.len() {
        return Err(Error::InvalidStack("the carrier must be one of the print's filaments".into()));
    }
    let rear = &settings.rear_lit;
    let (pixel_mm, first_layer_mm, layer_mm) = (settings.pixel_in_force(), settings.first_layer_mm, settings.layer_height_mm);
    let [width_mm, height_mm] = rear.opening_mm;
    let sizes = [width_mm, height_mm, rear.thickness_mm, rear.frame_mm, rear.base_mm, pixel_mm, first_layer_mm, layer_mm];
    if !sizes.iter().all(|v| v.is_finite()) || pixel_mm <= 0.0 || layer_mm <= 0.0 || first_layer_mm <= 0.0 || rear.frame_mm < 0.0 {
        return invalid("a rear-lit print's sizes must be numbers, and its pixels and layers larger than 0".into());
    }
    if rear.thickness_mm < first_layer_mm || rear.base_mm < first_layer_mm {
        return invalid(format!("the holder's slot and the base must each hold the {first_layer_mm} mm first layer"));
    }
    if rear.base_mm > rear.thickness_mm {
        return invalid(format!("a {} mm base does not fit a {} mm slot", rear.base_mm, rear.thickness_mm));
    }
    if !(0.0..1.0).contains(&rear.panel_return) {
        return invalid("the share of light the panel returns is between 0 and 1".into());
    }
    if !(0.0..=1.0).contains(&settings.shading_kept) {
        return invalid("the shading kept is a share from 0 (none) to 1 (all)".into());
    }
    let shading = match &maps.shading {
        _ if settings.shading_kept == 1.0 => None,
        None => return invalid("reducing shadows needs a shading map of the image".into()),
        Some(shading) => {
            same_view("shading map", shading.width, shading.height, image)?;
            Some(shading)
        }
    };
    let subject = match (&maps.keep, settings.shade_everywhere) {
        (Some(mask), false) if shading.is_some() => {
            same_view("subject mask", mask.width, mask.height, image)?;
            Some(mask)
        }
        _ => None,
    };
    let whole = |mm: f64, step: f64| ((mm + 1e-9) / step).floor() as usize;
    let border_px = (rear.frame_mm / pixel_mm).round() as usize;
    let (width, height) = (whole(width_mm, pixel_mm), whole(height_mm, pixel_mm));
    if width <= 2 * border_px || height <= 2 * border_px {
        return invalid(format!("a {} mm frame leaves no room for the picture in {width_mm} x {height_mm} mm", rear.frame_mm));
    }
    let options = RearLitOptions {
        first_layer_mm,
        layer_height_mm: layer_mm,
        base_layers: 1 + ((rear.base_mm - first_layer_mm) / layer_mm).round() as usize,
        layers: 1 + whole(rear.thickness_mm - first_layer_mm, layer_mm),
        panel_return: rear.panel_return,
        smoothness: settings.smoothness_in_force(),
        border_px,
        height_cost: rear.height_cost,
        white_cost: rear.even_carrier,
        white_window_px: (CARRIER_SURROUNDINGS_MM / pixel_mm).round().max(1.0) as usize,
        min_region_px: (settings.min_region_in_force() / (pixel_mm * pixel_mm)).round() as usize,
        ..RearLitOptions::default()
    };

    // The picture, trimmed about its middle to the shape of the opening.
    reached(watch, Stage::Sizing)?;
    let cropped = match settings.crop {
        Some(crop) => image.crop(crop_px(image, crop)?),
        None => image.clone(),
    };
    if cropped.width == 0 || cropped.height == 0 {
        return invalid("the image is empty".into());
    }
    let (w, h) = (width - 2 * border_px, height - 2 * border_px);
    let (keep_w, keep_h) = match cropped.width * h > cropped.height * w {
        true => (cropped.height * w / h, cropped.height),
        false => (cropped.width, cropped.width * h / w),
    };
    let (left, top) = ((cropped.width - keep_w) / 2, (cropped.height - keep_h) / 2);
    let mut picture = cropped.crop([left, top, left + keep_w.max(1), top + keep_h.max(1)]).resize(w, h);
    if let Some(shading) = shading {
        // The shading map and the mask show the whole view; the picture
        // is the part of it left by the crop and the trim.
        let [crop_left, crop_top, ..] = match settings.crop {
            Some(crop) => crop_px(image, crop)?,
            None => [0, 0, image.width, image.height],
        };
        let (whole_w, whole_h) = (image.width as f64, image.height as f64);
        let part = [
            (crop_left + left) as f64 / whole_w,
            (crop_top + top) as f64 / whole_h,
            ((crop_left + left + keep_w.max(1)) as f64 / whole_w).min(1.0),
            ((crop_top + top + keep_h.max(1)) as f64 / whole_h).min(1.0),
        ];
        let light = shading.crop(crop_px(shading, part)?).resize(w, h);
        let within = subject.map(|mask| mask.fitted(Some(part), w, h).coverage);
        picture = shade::reduce(&picture, &light, shade::lit_level(shading), settings.shading_kept, within.as_deref())?;
    }

    reached(watch, Stage::Colors)?;
    let model = RearLitModel::new(filaments, settings.base, &options, &EstimateParams::default());
    let order: Vec<usize> = std::iter::once(settings.base).chain((0..filaments.len()).filter(|&f| f != settings.base)).collect();
    reached(watch, Stage::Stacks)?;
    let plan = rearlit::plan(&picture, &model, &order, &options)?;
    Ok(RearLitPrint { plan, model, options, pixel_mm, picture, carrier: settings.base })
}

impl RearLitPrint {
    /// The image as planned, set in the print's frame, which is shown
    /// black: the same size as every other picture of the print.
    pub fn source(&self) -> LinearImage {
        let (b, w) = (self.plan.border_px, self.picture.width);
        let mut pixels = vec![[0.0; 3]; self.plan.width * self.plan.height];
        for (y, row) in self.picture.pixels.chunks(w).enumerate() {
            let start = (y + b) * self.plan.width + b;
            pixels[start..start + w].copy_from_slice(row);
        }
        LinearImage { width: self.plan.width, height: self.plan.height, pixels }
    }

    /// The print as it should look lit from behind, the bare base as white.
    pub fn lit(&self) -> LinearImage {
        self.plan.lit(&self.model)
    }

    /// The print as it should look with the light off.
    pub fn unlit(&self) -> LinearImage {
        self.plan.unlit(&self.model, UNLIT_BACKING)
    }

    /// Color error of every pixel lit from behind against what was aimed
    /// for, which is the picture fitted to the range of light the print
    /// can pass; none in the frame.
    pub fn errors(&self) -> Vec<f32> {
        let (b, w) = (self.plan.border_px, self.picture.width);
        let mut errors = vec![0.0; self.plan.width * self.plan.height];
        for (i, &aim) in self.plan.target.iter().enumerate() {
            let (x, y) = (b + i % w, b + i / w);
            errors[y * self.plan.width + x] = delta_e(linear_to_oklab(self.model.seen(self.plan.stack(x, y))), aim);
        }
        errors
    }

    /// The errors of the picture's pixels, in brief.
    pub fn error_stats(&self) -> ErrorStats {
        let (b, w) = (self.plan.border_px, self.plan.width);
        let inside = |i: &usize| (b..w - b).contains(&(i % w)) && (b..self.plan.height - b).contains(&(i / w));
        error_stats(self.errors().into_iter().enumerate().filter(|(i, _)| inside(i)).map(|(_, e)| e).collect())
    }

    /// How bright the bare base is beside the frame, in green.
    pub fn contrast(&self) -> f64 {
        self.model.white()[1] / self.model.passes(self.plan.stack(0, 0))[1].max(1e-9)
    }

    /// Mean and greatest height of the picture's columns, in mm.
    pub fn heights_mm(&self) -> (f64, f64) {
        let (b, w) = (self.plan.border_px, self.plan.width);
        let heights = self.plan.heights();
        let inside: Vec<usize> = (b..self.plan.height - b).flat_map(|y| (b..w - b).map(move |x| y * w + x)).map(|i| usize::from(heights[i])).collect();
        let mean = inside.iter().sum::<usize>() as f64 / inside.len().max(1) as f64;
        (self.options.thickness_mm(mean.round() as usize), self.options.thickness_mm(inside.iter().copied().max().unwrap_or(0)))
    }

    /// Layers of each filament under a pixel of the picture, on average.
    pub fn layers_of(&self, filaments: usize) -> Vec<f64> {
        let (b, w) = (self.plan.border_px, self.plan.width);
        let mut layers = vec![0usize; filaments];
        let mut pixels = 0;
        for y in b..self.plan.height - b {
            for x in b..w - b {
                pixels += 1;
                for &f in self.plan.stack(x, y).iter().filter(|&&f| f != EMPTY) {
                    layers[f as usize] += 1;
                }
            }
        }
        layers.into_iter().map(|n| n as f64 / f64::from(pixels.max(1))).collect()
    }

    /// The print's layers, the bed's first.
    pub fn volume(&self) -> PrintVolume {
        self.plan.volume(&self.options, self.pixel_mm)
    }

    /// The print as a 3MF file with one part per filament, named by
    /// `filaments`, and the volume it holds.
    pub fn export(&self, filaments: &[Filament], title: &str) -> Result<(PrintVolume, Vec<u8>), Error> {
        let volume = self.volume();
        let names: Vec<String> = filaments.iter().map(Filament::label).collect();
        let threemf = write_3mf(&volume, &names, title)?;
        Ok((volume, threemf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutout::SubjectMask;
    use crate::job::Mode;
    use crate::recipe::tests::filament;
    use crate::watch::unwatched;

    fn set() -> Vec<Filament> {
        vec![
            filament("Cyan", [0, 160, 240], 2.0),
            filament("White", [240, 240, 240], 4.0),
            filament("Yellow", [250, 240, 40], 3.0),
        ]
    }

    /// A small holder, and the white, which is not the first filament, as
    /// the carrier.
    fn settings() -> Settings {
        let rear_lit = RearLitSettings { opening_mm: [24.0, 16.0], thickness_mm: 1.5, frame_mm: 2.0, ..RearLitSettings::default() };
        Settings { mode: Mode::RearLit, base: 1, rear_lit, ..Settings::default() }
    }

    fn picture(width: usize, height: usize) -> LinearImage {
        let pixels = (0..width * height).map(|i| [(i % width) as f32 / width as f32, 0.6, (i / width) as f32 / height as f32]).collect();
        LinearImage { width, height, pixels }
    }

    #[test]
    fn the_print_fits_the_holder_with_the_picture_in_a_frame_on_a_base_of_the_carrier() {
        let print = run(&picture(90, 40), &Maps::default(), &set(), &settings(), &unwatched).unwrap();
        let (plan, volume) = (&print.plan, print.volume());
        // 24 x 16 mm at 0.4 mm with a 2 mm frame: 60 x 40 px, 50 x 30 of them the picture.
        assert_eq!((plan.width, plan.height, plan.border_px), (60, 40, 5));
        assert_eq!((print.picture.width, print.picture.height), (50, 30));
        assert!(volume.thickness_mm() <= 1.5 + 1e-9 && volume.thickness_mm() > 1.5 - 0.08);
        // Every column starts with the base of white: 0.52 mm is five layers.
        assert_eq!(print.options.base_layers, 5);
        assert!((0..60 * 40).all(|i| plan.stack(i % 60, i / 60)[..5] == [1; 5]));
        // The frame is the darkest column, as tall as the slot allows.
        assert!(plan.stack(0, 0).iter().all(|&f| f != EMPTY));
        assert!(print.contrast() > 3.0);

        // The pictures are all the print's size, and only the picture's
        // pixels are judged.
        let (source, lit, errors) = (print.source(), print.lit(), print.errors());
        assert_eq!((source.width, source.height, lit.width, errors.len()), (60, 40, 60, 60 * 40));
        assert_eq!(source.pixels[0], [0.0; 3]);
        assert_eq!(source.pixels[5 * 60 + 5], print.picture.pixels[0]);
        assert_eq!(errors[0], 0.0);
        let stats = print.error_stats();
        assert!(stats.mean > 0.0 && stats.mean <= stats.p95 && stats.p95 <= stats.max);
        let (mean_mm, most_mm) = print.heights_mm();
        assert!(mean_mm >= 0.52 - 1e-9 && mean_mm <= most_mm && most_mm <= 1.5);
        let layers = print.layers_of(3);
        assert!(layers[1] >= 5.0 && layers.iter().sum::<f64>() <= print.options.layers as f64);

        let (exported, threemf) = print.export(&set(), "rear-lit").unwrap();
        assert_eq!(exported, volume);
        assert!(threemf.starts_with(b"PK"));
    }

    /// A grey picture with its right half in shade a quarter as bright,
    /// and the picture of that light at half the size.
    fn shaded() -> (LinearImage, LinearImage) {
        let photo = LinearImage { width: 100, height: 60, pixels: (0..100 * 60).map(|i| if i % 100 < 50 { [0.6; 3] } else { [0.15; 3] }).collect() };
        let light = LinearImage { width: 50, height: 30, pixels: (0..50 * 30).map(|i| if i % 50 < 25 { [0.8; 3] } else { [0.2; 3] }).collect() };
        (photo, light)
    }

    #[test]
    fn less_shading_kept_lifts_the_shade_before_planning() {
        let (photo, light) = shaded();
        let maps = Maps { shading: Some(light), ..Maps::default() };
        let as_it_is = run(&photo, &maps, &set(), &settings(), &unwatched).unwrap();
        let even = run(&photo, &maps, &set(), &Settings { shading_kept: 0.0, ..settings() }, &unwatched).unwrap();
        // 50 x 30 px of picture: a pixel well inside each half.
        let (lit, shade) = (15 * 50 + 8, 15 * 50 + 42);
        assert!(as_it_is.picture.pixels[shade][1] < 0.2);
        assert!(even.picture.pixels[shade][1] > 3.5 * as_it_is.picture.pixels[shade][1]);
        assert!((even.picture.pixels[lit][1] - as_it_is.picture.pixels[lit][1]).abs() < 0.03);
        // The plan follows: the shaded half's columns are no longer the taller.
        let height = |print: &RearLitPrint, x: usize| print.plan.stack(5 + x, 20).iter().filter(|&&f| f != EMPTY).count();
        assert!(height(&as_it_is, 42) > height(&as_it_is, 8) + 2);
        assert!(height(&even, 42) <= height(&even, 8) + 1);
        // Lifting shade needs the map, and a share that is one.
        assert!(run(&photo, &Maps::default(), &set(), &Settings { shading_kept: 0.5, ..settings() }, &unwatched).is_err());
        assert!(run(&photo, &maps, &set(), &Settings { shading_kept: 1.5, ..settings() }, &unwatched).is_err());
    }

    #[test]
    fn a_subject_mask_keeps_the_lifted_shade_to_the_subject_and_a_crop_takes_its_part() {
        let (photo, light) = shaded();
        // The lower half is the subject.
        let lower = SubjectMask { width: 100, height: 60, coverage: (0..100 * 60).map(|i| if i / 100 >= 30 { 1.0 } else { 0.0 }).collect() };
        let maps = Maps { shading: Some(light), keep: Some(lower), ..Maps::default() };
        let even = Settings { shading_kept: 0.0, ..settings() };
        let subject = run(&photo, &maps, &set(), &even, &unwatched).unwrap().picture;
        let everywhere = run(&photo, &maps, &set(), &Settings { shade_everywhere: true, ..even.clone() }, &unwatched).unwrap().picture;
        let (above, below) = (5 * 50 + 42, 25 * 50 + 42);
        assert!(subject.pixels[above][1] < 0.2 && subject.pixels[below][1] > 0.5);
        assert!(everywhere.pixels[above][1] > 0.5 && everywhere.pixels[below][1] > 0.5);
        // Cropped to its shaded right half, the picture is lifted all
        // over: shade is told from the light of the whole view.
        let right = Settings { crop: Some([0.5, 0.0, 1.0, 1.0]), shade_everywhere: true, ..even };
        let cropped = run(&photo, &maps, &set(), &right, &unwatched).unwrap().picture;
        assert!(cropped.pixels.iter().all(|p| p[1] > 0.5));
    }

    #[test]
    fn a_crop_is_planned_and_a_wide_image_is_trimmed_about_its_middle() {
        // Left half dark, right half light: the middle of a wide image
        // holds both, and a crop to the right half only the light.
        let pixels = (0..200 * 40).map(|i| if i % 200 < 100 { [0.02; 3] } else { [0.9; 3] }).collect();
        let image = LinearImage { width: 200, height: 40, pixels };
        let whole = run(&image, &Maps::default(), &set(), &settings(), &unwatched).unwrap();
        assert!(whole.picture.pixels[0][1] < 0.1 && whole.picture.pixels[49][1] > 0.8);
        let right = Settings { crop: Some([0.5, 0.0, 1.0, 1.0]), ..settings() };
        let print = run(&image, &Maps::default(), &set(), &right, &unwatched).unwrap();
        assert!(print.picture.pixels.iter().all(|p| p[1] > 0.8));
    }

    #[test]
    fn a_print_that_cannot_be_built_is_refused_and_a_run_can_be_stopped() {
        let image = picture(60, 40);
        let refused = |change: &dyn Fn(&mut Settings)| {
            let mut s = settings();
            change(&mut s);
            run(&image, &Maps::default(), &set(), &s, &unwatched).is_err()
        };
        assert!(refused(&|s| s.base = 3));
        assert!(refused(&|s| s.rear_lit.frame_mm = 9.0));
        assert!(refused(&|s| s.rear_lit.thickness_mm = 0.1));
        assert!(refused(&|s| s.rear_lit.base_mm = 2.0));
        assert!(refused(&|s| s.rear_lit.panel_return = 1.0));
        assert!(refused(&|s| s.crop = Some([0.5, 0.0, 0.2, 1.0])));
        assert!(matches!(run(&image, &Maps::default(), &set(), &settings(), &|_| false), Err(Error::Stopped)));
        // The usual run does not plan it: its plans are of another kind.
        assert!(crate::job::run(&image, &crate::job::Maps::default(), &set(), &settings()).is_err());
    }
}
