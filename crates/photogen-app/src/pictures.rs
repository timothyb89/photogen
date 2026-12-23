//! The pictures of a planned print the screen can show: the core's
//! previews, and maps of error, height, ramps and each printed layer drawn
//! the way `photogen simulate` writes them. Where nothing is printed (what
//! a cutout cuts away, the empty cells of a layer) a picture is
//! transparent, and the screen shows a checkerboard through it.

use eframe::egui::{Color32, ColorImage};
use photogen_core::color::linear_to_srgb8;
use photogen_core::cutout::Part;
use photogen_core::export::PrintVolume;
use photogen_core::filament::Filament;
use photogen_core::job::{Detail, NO_RAMP, Planned};
use photogen_core::levels::{GROUND, OUTSIDE};
use crate::host::Cells;
use photogen_core::raster::LinearImage;
use photogen_core::rearlit_job::RearLitPrint;
use photogen_core::recipe::EMPTY;

use crate::solid::Solid;

/// Color error shown as full scale (white) in the error map.
pub const ERROR_FULL_SCALE: f32 = 30.0;

/// Colors for the map of which ramp each pixel uses.
pub const RAMP_COLORS: [[u8; 3]; 8] = [
    [230, 159, 0],
    [86, 180, 233],
    [0, 158, 115],
    [240, 228, 66],
    [0, 114, 178],
    [213, 94, 0],
    [204, 121, 167],
    [120, 120, 120],
];

/// What a picture shows where nothing is printed, so that empty space
/// cannot pass for a filament or for paper.
pub const UNPRINTED: Color32 = Color32::TRANSPARENT;

/// What the screen can show of a plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    /// The image as planned: cropped and at the print's resolution.
    Source,
    /// The print as it should look.
    Predicted,
    /// The print lit from the upper left, for a surface that is not level.
    Shaded,
    /// Color error against the source, black to white.
    Errors,
    /// The print as a calibrated photo of it should show it.
    Measured,
    /// A rear-lit print with its light off.
    Unlit,
    /// How far the base rises under the colors, or a relief's height.
    Height,
    /// Which ramp each pixel of a relief uses.
    Ramps,
    /// For a cutout: the subject as in the image, the border in its
    /// filament, and what is cut away left clear.
    Cutout,
    /// For a print with levels: the image, each level tinted in its own
    /// color over it, as the plan has them.
    Levels,
    /// The filament of every cell of one printed layer.
    Layer,
    /// The print as a solid to turn and look at from any side.
    Solid,
}

impl Picture {
    pub const ALL: [Self; 12] = [
        Self::Source,
        Self::Predicted,
        Self::Shaded,
        Self::Errors,
        Self::Measured,
        Self::Unlit,
        Self::Height,
        Self::Ramps,
        Self::Cutout,
        Self::Levels,
        Self::Layer,
        Self::Solid,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Source => "Source",
            Self::Predicted => "Predicted print",
            Self::Shaded => "Shaded surface",
            Self::Errors => "Color error",
            Self::Measured => "As measured",
            Self::Unlit => "Light off",
            Self::Height => "Height",
            Self::Ramps => "Ramps",
            Self::Cutout => "Cutout",
            Self::Levels => "Levels",
            Self::Layer => "Printed layers",
            Self::Solid => "3D",
        }
    }

    pub fn help(self) -> String {
        match self {
            Self::Source => "Show the photo as it is planned, cropped and at the print's resolution.".into(),
            Self::Predicted => "Show how the finished print should look.".into(),
            Self::Shaded => "Show how the print should look with its surface lit from the upper left.".into(),
            Self::Errors => format!("Show how far the print's color is from the photo. Black is a match, white is {ERROR_FULL_SCALE} or more off."),
            Self::Measured => "Show what a calibrated photo of the print should look like, to compare with one.".into(),
            Self::Unlit => "Show how the rear-lit print should look with its light off.".into(),
            Self::Height => "Show how high each pixel stands above the base. White is the tallest.".into(),
            Self::Ramps => "Show which filament ramp each pixel of the relief uses.".into(),
            Self::Cutout => {
                "Show what is printed, with the subject's border and any loop in their filament. The checkerboard is cut away."
                    .into()
            }
            Self::Levels => {
                "Show which level each part of the picture stands on, tinted in its color from the Levels list. The ground is untinted."
                    .into()
            }
            Self::Layer => "Show the filament in each cell of one printed layer. The checkerboard is empty.".into(),
            Self::Solid => {
                "Show the print as a solid, with tops in their predicted colors and sides in their filaments. Drag to turn it.".into()
            }
        }
    }
}

/// The pictures of one plan, made once when it arrives.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Pictures {
    pub source: ColorImage,
    pub predicted: ColorImage,
    pub shaded: Option<ColorImage>,
    pub errors: ColorImage,
    /// Not for a print lit from behind: no photo of one is read yet.
    pub measured: Option<ColorImage>,
    /// For a print lit from behind, how it looks with the light off.
    pub unlit: Option<ColorImage>,
    pub height: Option<ColorImage>,
    pub ramps: Option<ColorImage>,
    pub cutout: Option<ColorImage>,
    pub levels: Option<ColorImage>,
    pub solid: Solid,
}

impl Pictures {
    /// The pictures of `planned`, which was planned with `set` and, if it
    /// is a cutout, a border of `set[border]`.
    pub fn of(planned: &Planned, set: &[Filament], border: usize) -> Self {
        let (width, height) = (planned.plan.width, planned.plan.height);
        let (height_map, ramps) = match (&planned.texture, &planned.detail) {
            (Some(rise), _) => {
                let tallest = rise.iter().copied().max().unwrap_or(0);
                (Some(gray(width, height, rise, tallest)), None)
            }
            (None, Detail::Relief { ramp_of, heights, .. }) => {
                let top = u8::try_from(planned.config.color_layers).unwrap_or(u8::MAX);
                (Some(gray(width, height, heights, top)), Some(ramp_map(width, height, ramp_of)))
            }
            (None, Detail::Flat { .. }) => (None, None),
        };
        // What a cutout cuts away is not printed, whatever the picture.
        let parts = planned.cutout.as_deref();
        let clear = |image: ColorImage| cut_away(image, parts);
        let predicted = planned.predicted();
        let colors: Vec<[u8; 3]> = set.iter().map(|f| f.color).collect();
        Self {
            source: color_image(&planned.source),
            predicted: clear(color_image(&predicted)),
            shaded: planned.shaded().as_ref().map(|s| clear(color_image(s))),
            errors: clear(error_map(width, height, &planned.errors())),
            measured: Some(clear(color_image(&planned.measured()))),
            unlit: None,
            height: height_map.map(clear),
            ramps: ramps.map(clear),
            cutout: parts.map(|parts| {
                let color = |f: usize| set.get(f).map_or([255, 0, 255], |f| f.color);
                // A loop is of whichever filament it was built in: the
                // border's, or the base's when there is no border.
                let ring = parts.iter().position(|&p| p == Part::Loop).map(|p| usize::from(planned.plan.stacks[p * planned.plan.depth]));
                cutout_map(&planned.source, parts, color(border), color(ring.unwrap_or(border)))
            }),
            levels: planned.levels.as_ref().map(|levels| clear(levels_map(&planned.source, &levels.labels))),
            solid: Solid::of(&planned.volume(), &predicted, &colors, planned.outline.as_ref()),
        }
    }

    /// The pictures of a print made to be lit from behind, planned with
    /// `set`. "Predicted print" is the print lit, the bare base as white;
    /// the source is set in the print's frame, shown black.
    pub fn of_rear_lit(print: &RearLitPrint, set: &[Filament]) -> Self {
        let (width, height) = (print.plan.width, print.plan.height);
        let lit = print.lit();
        let colors: Vec<[u8; 3]> = set.iter().map(|f| f.color).collect();
        let top = u8::try_from(print.options.layers).unwrap_or(u8::MAX);
        Self {
            source: color_image(&print.source()),
            predicted: color_image(&lit),
            shaded: None,
            errors: error_map(width, height, &print.errors()),
            measured: None,
            unlit: Some(color_image(&print.unlit())),
            height: Some(gray(width, height, &print.plan.heights(), top)),
            ramps: None,
            cutout: None,
            levels: None,
            solid: Solid::of(&print.volume(), &lit, &colors, None),
        }
    }

    /// The picture asked for, when this plan has it. Layers are made one
    /// at a time elsewhere.
    pub fn get(&self, picture: Picture) -> Option<&ColorImage> {
        match picture {
            Picture::Source => Some(&self.source),
            Picture::Predicted => Some(&self.predicted),
            Picture::Shaded => self.shaded.as_ref(),
            Picture::Errors => Some(&self.errors),
            Picture::Measured => self.measured.as_ref(),
            Picture::Unlit => self.unlit.as_ref(),
            Picture::Height => self.height.as_ref(),
            Picture::Ramps => self.ramps.as_ref(),
            Picture::Cutout => self.cutout.as_ref(),
            Picture::Levels => self.levels.as_ref(),
            Picture::Layer => None,
            Picture::Solid => Some(&self.solid.surface),
        }
    }

    /// Whether this plan has the picture.
    pub fn has(&self, picture: Picture) -> bool {
        picture == Picture::Layer || self.get(picture).is_some()
    }
}

/// `image` with what a cutout's `parts` cut away made unprinted.
pub fn cut_away(mut image: ColorImage, parts: Option<&[Part]>) -> ColorImage {
    if let Some(parts) = parts {
        for (pixel, _) in image.pixels_mut().iter_mut().zip(parts).filter(|&(_, &p)| p == Part::Discarded) {
            *pixel = UNPRINTED;
        }
    }
    image
}

fn opaque([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// What a cutout prints, as `simulate` writes `cutout.png`: the subject as
/// it is in `source`, the border in `border` and a loop to hang it by in
/// `ring`; what is cut away is left unprinted.
pub fn cutout_map(source: &LinearImage, parts: &[Part], border: [u8; 3], ring: [u8; 3]) -> ColorImage {
    let pixels = parts
        .iter()
        .enumerate()
        .map(|(i, part)| match part {
            Part::Kept => opaque(linear_to_srgb8(source.pixels[i])),
            Part::Border => opaque(border),
            Part::Loop => opaque(ring),
            Part::Discarded => UNPRINTED,
        })
        .collect();
    ColorImage::new([source.width, source.height], pixels)
}

/// The color level `level` (1 for the first object) is tinted in, in the
/// picture of the levels, in the list of them and while picking.
pub fn level_color(level: usize) -> [u8; 3] {
    // The ramps' colors but their gray, which would not show.
    RAMP_COLORS[level.saturating_sub(1) % (RAMP_COLORS.len() - 1)]
}

/// How much of a level's color is laid over the picture.
pub const LEVEL_TINT: f32 = 0.55;

/// Which level each pixel stands on, as `labels` give it: the picture as it
/// is on the ground and where nothing stands on a level (a cutout's border),
/// and tinted in each level's color over it.
pub fn levels_map(source: &LinearImage, labels: &[u8]) -> ColorImage {
    let pixels = labels
        .iter()
        .enumerate()
        .map(|(i, &label)| {
            let seen = linear_to_srgb8(source.pixels[i]);
            match label {
                GROUND | OUTSIDE => opaque(seen),
                level => {
                    let tint = level_color(usize::from(level));
                    opaque(std::array::from_fn(|c| {
                        (f32::from(seen[c]) * (1.0 - LEVEL_TINT) + f32::from(tint[c]) * LEVEL_TINT).round() as u8
                    }))
                }
            }
        })
        .collect();
    ColorImage::new([source.width, source.height], pixels)
}

/// Width and depth, in cells, of the part of `volume` that is printed: for
/// a cutout less than its rectangle.
pub fn printed_extent(volume: &PrintVolume) -> [usize; 2] {
    let printed = |i: usize| volume.layers.iter().any(|layer| layer.cells[i] != EMPTY);
    let (mut xs, mut ys) = ([usize::MAX, 0], [usize::MAX, 0]);
    for i in (0..volume.width * volume.height).filter(|&i| printed(i)) {
        let (x, y) = (i % volume.width, i / volume.width);
        (xs, ys) = ([xs[0].min(x), xs[1].max(x + 1)], [ys[0].min(y), ys[1].max(y + 1)]);
    }
    [xs[1].saturating_sub(xs[0]), ys[1].saturating_sub(ys[0])]
}

/// A linear-light picture as the screen shows it.
pub fn color_image(image: &LinearImage) -> ColorImage {
    ColorImage::from_rgb([image.width, image.height], &image.to_srgb8())
}

/// The longest side of the picture shown of an image before it is planned.
pub const PREVIEW_SIDE: usize = 2048;

/// A picture of a photo small enough for the graphics card.
pub fn preview(image: &LinearImage) -> ColorImage {
    let longest = image.width.max(image.height);
    if longest <= PREVIEW_SIDE {
        return color_image(image);
    }
    let scale = PREVIEW_SIDE as f64 / longest as f64;
    let size = |side: usize| ((side as f64 * scale).round() as usize).max(1);
    color_image(&image.resize(size(image.width), size(image.height)))
}

/// A color error as a heat color: black at 0, through red and yellow, to
/// white at `full_scale` and beyond.
pub fn heat(error: f32, full_scale: f32) -> [u8; 3] {
    let t = (error / full_scale).clamp(0.0, 1.0) * 3.0;
    [t, t - 1.0, t - 2.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn error_map(width: usize, height: usize, errors: &[f32]) -> ColorImage {
    let rgb: Vec<u8> = errors.iter().flat_map(|&e| heat(e, ERROR_FULL_SCALE)).collect();
    ColorImage::from_rgb([width, height], &rgb)
}

/// Heights in layers as grays, white at `top`.
pub fn gray(width: usize, height: usize, layers: &[u8], top: u8) -> ColorImage {
    let top = u32::from(top.max(1));
    let pixels = layers.iter().map(|&h| Color32::from_gray((255 * u32::from(h).min(top) / top) as u8)).collect();
    ColorImage::new([width, height], pixels)
}

pub fn ramp_map(width: usize, height: usize, ramp_of: &[u8]) -> ColorImage {
    // Where no ramp is printed (a cutout's border and what it cuts away)
    // the map is dark, as empty space is elsewhere.
    let rgb: Vec<u8> = ramp_of
        .iter()
        .flat_map(|&k| if k == NO_RAMP { [48; 3] } else { RAMP_COLORS[usize::from(k) % RAMP_COLORS.len()] })
        .collect();
    ColorImage::from_rgb([width, height], &rgb)
}

/// One printed layer, bottom first from 0: each cell in its filament's
/// color, and empty cells unprinted.
pub fn layer(plan: &Cells, layer: usize, set: &[Filament]) -> ColorImage {
    let pixels = plan
        .layer(layer)
        .map(|f| match f {
            EMPTY => UNPRINTED,
            f => opaque(set.get(usize::from(f)).map_or([255, 0, 255], |f| f.color)),
        })
        .collect();
    ColorImage::new([plan.width, plan.height], pixels)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use photogen_core::color::srgb8_to_linear;
    use photogen_core::cutout::SubjectMask;
    use photogen_core::job::{Maps, Mode, Settings, run};
    use photogen_core::texture::DepthMap;

    pub(crate) fn filaments() -> Vec<Filament> {
        let filament = |name: &str, color, td_mm| Filament {
            brand: "Test".into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        vec![
            filament("Black", [20, 20, 20], 0.3),
            filament("White", [240, 240, 240], 4.0),
            filament("Yellow", [240, 220, 40], 6.0),
            filament("Cyan", [20, 160, 230], 6.0),
        ]
    }

    pub(crate) fn image(width: usize, height: usize) -> LinearImage {
        let pixels = (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as f32 / width as f32, (i / width) as f32 / height as f32);
                srgb8_to_linear([(40.0 + 200.0 * x) as u8, (90.0 + 150.0 * x) as u8, (30.0 + 200.0 * y) as u8])
            })
            .collect();
        LinearImage { width, height, pixels }
    }

    #[test]
    fn heat_runs_from_black_through_red_and_yellow_to_white() {
        assert_eq!(heat(0.0, 30.0), [0, 0, 0]);
        assert_eq!(heat(10.0, 30.0), [255, 0, 0]);
        assert_eq!(heat(20.0, 30.0), [255, 255, 0]);
        assert_eq!(heat(30.0, 30.0), [255, 255, 255]);
        assert_eq!(heat(90.0, 30.0), [255, 255, 255]);
        let map = error_map(2, 1, &[0.0, 15.0]);
        assert_eq!(map.pixels()[1], Color32::from_rgb(255, 127, 0));
    }

    #[test]
    fn a_layer_shows_filament_colors_and_leaves_what_is_empty_clear() {
        let set = filaments();
        let plan = Cells { width: 4, height: 2, depth: 2, stacks: vec![0, 1, 2, EMPTY, 3, EMPTY, 1, EMPTY, EMPTY, EMPTY, 0, 0, 0, 0, 0, 0] };
        let bottom = layer(&plan, 0, &set);
        assert_eq!(bottom.resolution(), [4, 2]);
        assert_eq!(bottom.pixels()[0], Color32::from_rgb(20, 20, 20));
        assert_eq!(bottom.pixels()[1], Color32::from_rgb(240, 220, 40));
        let top = layer(&plan, 1, &set);
        assert_eq!(top.pixels()[0], Color32::from_rgb(240, 240, 240));
        // Empty cells are clear, for the screen's checkerboard to show through.
        assert_eq!(top.pixels()[1], UNPRINTED);
        assert_eq!(bottom.pixels()[4], UNPRINTED);
        assert!(bottom.pixels()[..4].iter().all(|p| p.a() == 255));
    }

    #[test]
    fn a_flat_plan_has_no_height_map_and_a_relief_has_its_ramps() {
        let (image, set) = (image(60, 45), filaments());
        let small = Settings { width_mm: 16.0, ..Settings::default() };
        let flat = Pictures::of(&run(&image, &Maps::default(), &set, &small).unwrap(), &set, 1);
        assert!(flat.has(Picture::Predicted) && flat.has(Picture::Layer) && flat.has(Picture::Solid));
        assert!(!flat.has(Picture::Shaded) && !flat.has(Picture::Height) && !flat.has(Picture::Ramps));
        assert!(!flat.has(Picture::Cutout));
        assert_eq!(flat.predicted.resolution(), [40, 30]);

        let relief = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..small.clone() };
        let relief = Pictures::of(&run(&image, &Maps::default(), &set, &relief).unwrap(), &set, 1);
        assert!(relief.has(Picture::Shaded) && relief.has(Picture::Height) && relief.has(Picture::Ramps));
        assert!(relief.ramps.unwrap().pixels().iter().all(|p| RAMP_COLORS[..2].iter().any(|&[r, g, b]| *p == Color32::from_rgb(r, g, b))));

        let nearness = (0..60 * 45).map(|i| (i % 60) as f32).collect();
        let maps = Maps { depth: Some(DepthMap::new(60, 45, nearness).unwrap()), ..Maps::default() };
        let textured = Settings { texture_mm: 0.48, ..small };
        let textured = Pictures::of(&run(&image, &maps, &set, &textured).unwrap(), &set, 1);
        let height = textured.height.as_ref().unwrap();
        // The far left is level, the near right the tallest.
        assert_eq!((height.pixels()[0], height.pixels()[39]), (Color32::from_gray(0), Color32::from_gray(255)));
        assert!(textured.has(Picture::Shaded) && !textured.has(Picture::Ramps));
    }

    #[test]
    fn the_levels_are_tinted_each_in_its_color_over_the_picture() {
        use photogen_core::levels::Level;
        let (image, set) = (image(120, 90), filaments());
        let maps = Maps { objects: vec![middle(120, 90)], ..Maps::default() };
        let settings = Settings { width_mm: 32.0, levels: vec![Level::at(0.8)], ..Settings::default() };
        let planned = run(&image, &maps, &set, &settings).unwrap();
        let pictures = Pictures::of(&planned, &set, 1);
        let levels = pictures.get(Picture::Levels).unwrap();
        let labels = &planned.levels.as_ref().unwrap().labels;
        let centre = planned.plan.width * planned.plan.height / 2 + planned.plan.width / 2;
        assert_eq!((labels[0], labels[centre]), (GROUND, 1));
        // The ground as it is; the level tinted toward its own color.
        let [r, g, b] = linear_to_srgb8(planned.source.pixels[0]);
        assert_eq!(levels.pixels()[0], Color32::from_rgb(r, g, b));
        let seen = linear_to_srgb8(planned.source.pixels[centre]);
        let tinted = levels.pixels()[centre];
        let tint = level_color(1);
        for (c, value) in [tinted.r(), tinted.g(), tinted.b()].into_iter().enumerate() {
            let toward = (f32::from(value) - f32::from(seen[c])) * (f32::from(tint[c]) - f32::from(seen[c]));
            assert!(toward >= 0.0, "channel {c}: {seen:?} to {tinted:?}, toward {tint:?}");
        }
        assert_ne!(level_color(1), level_color(2));
        // A print without levels has no such picture.
        let plain = run(&image, &Maps::default(), &set, &Settings { width_mm: 32.0, ..Settings::default() }).unwrap();
        assert!(!Pictures::of(&plain, &set, 1).has(Picture::Levels));
    }

    /// A subject filling the middle of the picture, as a mask.
    pub(crate) fn middle(width: usize, height: usize) -> SubjectMask {
        let coverage = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                if (width / 4..3 * width / 4).contains(&x) && (height / 4..3 * height / 4).contains(&y) { 1.0 } else { 0.0 }
            })
            .collect();
        SubjectMask::new(width, height, coverage).unwrap()
    }

    #[test]
    fn a_cutout_shows_the_subject_its_border_and_what_is_cut_away() {
        let (image, set) = (image(120, 90), filaments());
        let settings = Settings { width_mm: 32.0, cutout: true, border_mm: 1.2, ..Settings::default() };
        let maps = Maps { keep: Some(middle(120, 90)), ..Maps::default() };
        let planned = run(&image, &maps, &set, &settings).unwrap();
        let pictures = Pictures::of(&planned, &set, 1);
        let cutout = pictures.cutout.as_ref().unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let (width, centre) = (planned.plan.width, planned.plan.width * planned.plan.height / 2 + planned.plan.width / 2);
        // The subject as it is in the image.
        assert_eq!(parts[centre], Part::Kept);
        let [r, g, b] = linear_to_srgb8(planned.source.pixels[centre]);
        assert_eq!(cutout.pixels()[centre], Color32::from_rgb(r, g, b));
        // Its border in the border's filament, and the corner cut away and clear.
        let ring = parts.iter().position(|&p| p == Part::Border).unwrap();
        assert_eq!(cutout.pixels()[ring], Color32::from_rgb(240, 240, 240));
        assert_eq!(parts[width + 1], Part::Discarded);
        assert_eq!((cutout.pixels()[0], cutout.pixels()[width + 1]), (UNPRINTED, UNPRINTED));
        // Every picture of the print leaves what is cut away clear, and keeps
        // the subject and its border.
        for picture in [Picture::Predicted, Picture::Measured, Picture::Errors] {
            let shown = pictures.get(picture).unwrap();
            assert_eq!(shown.pixels()[0], UNPRINTED, "{picture:?}");
            assert_eq!((shown.pixels()[centre].a(), shown.pixels()[ring].a()), (255, 255), "{picture:?}");
        }
        // The source is the photo as it is.
        assert!(pictures.source.pixels().iter().all(|p| p.a() == 255));

        // What is printed is the subject and its border, not the rectangle.
        let [w, h] = printed_extent(&planned.volume());
        assert!(w < width && w >= width / 2 && h < planned.plan.height && h >= planned.plan.height / 2, "{w} x {h}");
        assert_eq!(printed_extent(&run(&image, &Maps::default(), &set, &Settings { width_mm: 32.0, ..Settings::default() }).unwrap().volume()), [80, 60]);
    }
}
