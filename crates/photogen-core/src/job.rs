//! One planning run, from an image and a filament set to a plan with its
//! statistics and previews. Every front end plans a print through
//! [`run`], so a choice made here (a default, a new option) reaches all of
//! them at once.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{Lab, as_viewed, linear_to_oklab};
use crate::cutout::{self, BorderHeight, Hang, Hanging, Part, SubjectMask};
use crate::export::{CornerShift, DESCRIPTION_PATH, Extra, PartSpec, PrintVolume, whole_parts, write_3mf_parts};
use crate::filament::Filament;
use crate::frame::{FrameConfig, FrameFilaments, PrintFile, frame, neutral_extremes};
use crate::levels::{self, Level, LevelMap, LevelRules, OwnSet};
use crate::optics::{EstimateParams, Optics};
use crate::plan::{self, Plan, PlanOptions, PlanStats};
use crate::proof;
use crate::printer::{PrintSize, Printer};
use crate::raster::LinearImage;
use crate::recipe::{EMPTY, Palette, SetSpec, StackConfig, StackModel};
use crate::rearlit_job::RearLitSettings;
use crate::relief::{ReliefOptions, plan_relief_watched};
use crate::shade;
use crate::swaps::{self, Band, Crowded, Schedule, Sheet, Slabs};
use crate::texture::{self, DepthMap, Shaping, Steep, StepEdges};
use crate::watch::{Stage, Watch, reached, unwatched};

/// Regions of one filament in one layer smaller than this, in mm², are
/// counted as small in a plan's statistics, and relief levels bumps and
/// specks under it: each is a separate dot for the printer to place.
pub const SMALL_REGION_MM2: f64 = 1.0;

/// The texture height, in mm, a front end starts from when it is given a
/// depth map and no height: enough to see on a print the size of a hand,
/// for about half as many layers again as a level one.
pub const TEXTURE_WITH_DEPTH_MM: f64 = 0.8;

/// The share of the shading a front end keeps when it is given a shading
/// map and no share: in the middle of the range that read best in
/// predicted prints of two photos with hard shadows on faces, where more
/// left a dark band across a face and less left faces pale and without form.
pub const SHADING_KEPT_WITH_MAP: f32 = 0.4;

/// The most color error, per pixel, that absorbing a sliver left by texture
/// may add. Beside a step in height a sliver's only neighbour in its layer
/// can be the base under the taller column, and taking that filament would
/// put a dark speck on the surface.
const SLIVER_ERROR_LIMIT: f32 = 20.0;

/// A difference in height between neighbouring pixels, in layers, from
/// which it counts as a step whose place against the colors is measured:
/// at 0.08 mm a layer, a quarter of a mm, which shows as an edge.
pub const STEP_MEASURED_LAYERS: u8 = 3;

/// A difference in the picture's color between neighbouring pixels, as
/// [`delta_e`](crate::color::delta_e), from which it counts as an edge
/// that a step should keep to: one thing meeting another, not the grain
/// within one. About one neighbouring pair in sixteen of the frog is one.
pub const EDGE_MEASURED: f32 = 10.0;

/// How far a map's proportions may differ from its image's, as a fraction,
/// and still be taken to show the same view.
const MAP_SHAPE_TOLERANCE: f64 = 0.02;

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
    /// A print to be lit from behind: every pixel a column on a base of
    /// the carrier, judged by the light it passes. Planned by
    /// [`crate::rearlit_job::run`], whose plans are of another kind.
    RearLit,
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
    /// First layer height the slicer will use, in mm. The base slab has to
    /// end on one of the slicer's layer boundaries.
    pub first_layer_mm: f64,
    /// Compress the image's tones into what the filaments can print instead
    /// of clipping them.
    pub fit_lightness: bool,
    /// How much of the scene's shading the picture keeps, from 1 (the photo
    /// as it is) to 0 (as if evenly lit), where [`Maps::shading`] shows the
    /// light. Less than all of it lifts hard shadows, which otherwise print
    /// as near-black patches, across a face for one.
    pub shading_kept: f32,
    /// Lift shade over the whole picture even when a subject mask is given.
    /// Left off, the mask keeps the change to the subject, since a shading
    /// map calls the sky dark and lifting it bleaches the sky.
    pub shade_everywhere: bool,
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
    /// Flat: how far, in mm, the nearest point of the scene stands above
    /// the farthest. The base rises by this much under the colors, following
    /// the depth map. 0 leaves the print level.
    pub texture_mm: f64,
    /// Flat, with texture: how gently the surface moves between heights, as
    /// the width in mm of the blur the depth map gets; the width of one
    /// printed pixel when absent, 0 for none.
    pub texture_smoothing_mm: Option<f64>,
    /// Flat, with texture: the surface rises in steps of this many layers,
    /// as terraces, like stacked paper; 1 for every layer.
    pub texture_step_layers: usize,
    /// Flat, with texture: what steep parts of the surface become, where it
    /// rises by more than a stack of color layers within a few pixels.
    pub texture_steep: Steep,
    /// Flat: how far each object of [`Maps::objects`] stands above the
    /// ground, one for each, in the same order, a later object lying over
    /// an earlier one where they overlap. Empty for a print with no
    /// levels, whatever masks there are.
    pub levels: Vec<Level>,
    /// Print only the subject, cut to its outline, as the subject mask
    /// gives it; nothing is printed elsewhere, not even the base.
    pub cutout: bool,
    /// Cutout: parts of the outline narrower than this, in mm, are dropped,
    /// since they would not print or would snap off.
    pub cutout_min_width_mm: f64,
    /// Cutout: width in mm of a border of one filament around the subject,
    /// as a sticker has. 0 for none.
    pub border_mm: f64,
    /// Cutout: which of the filaments makes the border; the lightest
    /// neutral one when absent.
    pub border_filament: Option<usize>,
    /// Cutout, with texture or in relief: whether the border follows the
    /// subject's height, gently along its length, or stands level all round.
    pub border_height: BorderHeight,
    /// Cutout, with texture or in relief: how much of the subject's rise
    /// the border takes, of the subject beside it when following and of its
    /// highest point when level. 0 stands it as on a level print, 1 at the
    /// subject's height; above 1 it stands proud of the subject, as a lip.
    pub border_rise: f64,
    /// Cutout: crop to the subject, outline and border, so that `width_mm`
    /// is the width of the piece itself. Within `crop` when there is one.
    pub fit_to_subject: bool,
    /// Print a cutout's outline, the line between the subject and its
    /// border, and the cliffs between levels as smooth curves rather than
    /// the pixels' stair steps. The printed edge then lies within half a
    /// pixel of the planned one.
    pub smooth_outline: bool,
    /// Cutout: what the piece hangs by, as a keychain or an ornament:
    /// nothing, a hole through it, or a loop joined to its outline.
    pub hang: Hang,
    /// Cutout, with a hole or loop: the point, as fractions of the image's
    /// width and height, nearest which it goes on the outline. When absent,
    /// straight above the subject's centre of area, so the piece hangs
    /// straight.
    pub hang_at: Option<[f64; 2]>,
    /// Cutout: the diameter in mm of the hole, or of the loop's opening.
    pub hole_mm: f64,
    /// Cutout, with a loop: the width in mm of its ring.
    pub loop_width_mm: f64,
    /// Cutout, with a tab: the width in mm of the tab round its hole, at
    /// its narrowest the wall between the hole and the outside.
    pub tab_wall_mm: f64,
    /// Cutout, with a tab: the radius in mm of the fillets where the tab
    /// meets the outline on either side.
    pub tab_blend_mm: f64,
    /// Cutout, with a tab: the least height in mm, base included, the tab
    /// stands, the border climbing to it; when absent the tab stands as the
    /// border beside it does.
    pub tab_least_mm: Option<f64>,
    /// The printer it is planned for: its nozzle is the pixel size unless
    /// one is set and the narrowest line warned of, and its bed holds the
    /// largest print. A settings file without one was planned for the
    /// Snapmaker U1.
    pub printer: Printer,
    /// How many of the filaments the job is given, from the first, are the
    /// print's own: what the ground and every level without filaments of
    /// its own ([`Level::filaments`]) is planned with, and what the base,
    /// the covered filaments and a cutout's border are among. The rest are
    /// there for the levels that name them. All of them when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_set: Option<usize>,
    /// For a print lit from behind: its holder and how its columns are
    /// built.
    pub rear_lit: RearLitSettings,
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
            first_layer_mm: 0.2,
            fit_lightness: true,
            shading_kept: 1.0,
            shade_everywhere: false,
            dither: 0.0,
            smoothness: None,
            min_region_mm2: None,
            ramps: relief.ramps,
            height_smoothness: relief.height_smoothness,
            texture_mm: 0.0,
            texture_smoothing_mm: None,
            texture_step_layers: 1,
            texture_steep: Steep::Edge,
            levels: Vec::new(),
            cutout: false,
            cutout_min_width_mm: 1.2,
            border_mm: 0.0,
            border_filament: None,
            border_height: BorderHeight::Follow,
            border_rise: 1.0,
            fit_to_subject: false,
            smooth_outline: true,
            hang: Hang::None,
            hang_at: None,
            hole_mm: 3.0,
            loop_width_mm: 1.6,
            tab_wall_mm: 2.0,
            tab_blend_mm: 2.5,
            tab_least_mm: None,
            printer: Printer::default(),
            print_set: None,
            rear_lit: RearLitSettings::default(),
        }
    }
}

impl Settings {
    /// The defaults for a print on `printer`: its nozzle brings the first
    /// layer its slicer profiles use and the base nearest the usual one
    /// that ends on a layer.
    pub fn for_printer(printer: Printer) -> Self {
        let mut settings = Self::default();
        settings.first_layer_mm = printer.first_layer_mm();
        settings.base_thickness_mm = usual_base_mm(settings.first_layer_mm, settings.layer_height_mm);
        settings.printer = printer;
        settings
    }

    /// Plans for `printer` from now on. The first layer and base move to
    /// the new nozzle's own where they were still the old nozzle's own;
    /// ones the user set stay.
    pub fn set_printer(&mut self, printer: Printer) {
        let own = |p: &Printer, layer: f64| (p.first_layer_mm(), usual_base_mm(p.first_layer_mm(), layer));
        if (self.first_layer_mm, self.base_thickness_mm) == own(&self.printer, self.layer_height_mm) {
            (self.first_layer_mm, self.base_thickness_mm) = own(&printer, self.layer_height_mm);
        }
        self.printer = printer;
    }

    /// The smoothness in force: the one set, or the mode's own.
    pub fn smoothness_in_force(&self) -> f32 {
        self.smoothness.unwrap_or(match self.mode {
            Mode::Flat | Mode::RearLit => 1.0,
            Mode::Relief => ReliefOptions::default().region_smoothness,
        })
    }

    /// The smoothness as the planner takes it, for each pixel of border:
    /// the one in force is stated for pixels of [`SMOOTHING_PIXEL_MM`], and
    /// a border of the same length on the print costs the same whatever
    /// the pixel. A pixel half as wide is a quarter of the area and half
    /// the border, so each of its border pixels costs twice as much.
    pub fn smoothness_per_pixel(&self) -> f32 {
        (f64::from(self.smoothness_in_force()) * SMOOTHING_PIXEL_MM / self.pixel_in_force()) as f32
    }

    /// The smallest region kept, in mm²: the one set, or the mode's own.
    pub fn min_region_in_force(&self) -> f64 {
        self.min_region_mm2.unwrap_or(match self.mode {
            Mode::Flat | Mode::RearLit => 1.0,
            Mode::Relief => 4.0,
        })
    }

    /// The size of a printed pixel in mm: the one set, or the diameter of
    /// the printer's nozzle.
    pub fn pixel_in_force(&self) -> f64 {
        self.pixel_mm.unwrap_or(self.printer.nozzle_mm)
    }

    /// Layers the base rises under the nearest point of the scene, as
    /// asked; terraces round it to whole steps (see [`Shaping::top_layers`]).
    pub fn texture_layers(&self) -> usize {
        (self.texture_mm / self.layer_height_mm).round().max(0.0) as usize
    }

    /// Layers each level rises above the ground, the ground's 0 first and
    /// then one for each of [`Settings::levels`], rounded to whole layers.
    pub fn level_layers(&self) -> Vec<usize> {
        let layers = |mm: f64| (mm / self.layer_height_mm).round().max(0.0) as usize;
        std::iter::once(0).chain(self.levels.iter().map(|level| layers(level.height_mm))).collect()
    }

    /// The texture's smoothing in force, in mm, for prints of `pixel_mm`
    /// pixels: the one set, or one pixel's width.
    pub fn texture_smoothing_in_force(&self, pixel_mm: f64) -> f64 {
        self.texture_smoothing_mm.unwrap_or(pixel_mm * f64::from(texture::BLUR_PX))
    }

    /// How these settings make a depth map into a height field, for prints
    /// of `pixel_mm` pixels.
    pub fn texture_shaping(&self, pixel_mm: f64) -> Shaping {
        let blur_px = match self.texture_smoothing_mm {
            // Unset, the blur is exactly a pixel whatever the pixel's size.
            None => texture::BLUR_PX,
            Some(mm) => (mm / pixel_mm).max(0.0) as f32,
        };
        Shaping {
            layers: self.texture_layers(),
            min_island_px: (SMALL_REGION_MM2 / (pixel_mm * pixel_mm)).ceil() as usize,
            blur_px,
            step_layers: self.texture_step_layers.max(1),
            steep: self.texture_steep,
            steep_rise_layers: self.stack_config().color_layers,
        }
    }

    /// How many of `count` filaments are the print's own
    /// ([`Settings::print_set`]).
    pub fn print_set_of(&self, count: usize) -> usize {
        self.print_set.unwrap_or(count).min(count)
    }

    /// Whether any level is planned with filaments of its own.
    pub fn has_own_sets(&self) -> bool {
        self.levels.iter().any(|level| level.filaments.is_some())
    }

    /// The layers each level's colors lie in and the filaments they are
    /// made of, the ground first, for a print of `count` filaments whose
    /// texture rises `texture_layers` over each level.
    fn bands(&self, count: usize, texture_layers: usize) -> Vec<Band> {
        let span = texture_layers + self.stack_config().color_layers;
        let print: Vec<u8> = (0..self.print_set_of(count) as u8).collect();
        self.level_layers()
            .into_iter()
            .enumerate()
            .map(|(i, rise)| match i.checked_sub(1).and_then(|level| self.levels[level].filaments.as_ref()) {
                Some(own) => Band { rise, top: rise + span, filaments: own.filaments.iter().map(|&f| f as u8).collect(), base: own.base as u8 },
                None => Band { rise, top: rise + span, filaments: print.clone(), base: self.base as u8 },
            })
            .collect()
    }

    /// The filaments every layer of the print needs whatever its levels: a
    /// cutout's border, which stands from the base to the subject's height.
    fn always_needed(&self, filaments: &[Filament]) -> Vec<u8> {
        if self.cutout && self.border_mm > 0.0 { vec![border_in_force(self, filaments) as u8] } else { Vec::new() }
    }

    /// The least height in mm at which level `level` (0 for the first of
    /// [`Settings::levels`]) can stand, the other levels left where they
    /// are, for the printer to hold the filaments every layer needs: clear
    /// of the colors of every level below it that it does not share its
    /// filaments with. `None` when no height does, or there is no such
    /// level. Texture counts as these settings ask for it.
    pub fn least_level_mm(&self, filaments: &[Filament], level: usize) -> Option<f64> {
        if level >= self.levels.len() || self.levels.len() > levels::MAX_LEVELS || !self.owns_are_sound(filaments.len()) {
            return None;
        }
        let texture = self.texture_shaping(self.pixel_in_force()).top_layers();
        let bands = self.bands(filaments.len(), texture);
        let limit = usize::from(EMPTY).saturating_sub(texture + self.stack_config().color_layers + 1);
        let always = self.always_needed(filaments);
        let rise = swaps::least_rise(&bands, level + 1, &always, self.printer.filaments, 0, limit)?;
        Some(rise as f64 * self.layer_height_mm)
    }

    /// Whether every level's own filaments, the base and the border are
    /// positions among `count` filaments, so that the rest can be worked out.
    fn owns_are_sound(&self, count: usize) -> bool {
        let shared = self.print_set_of(count);
        let own = |own: &OwnSet| {
            !own.filaments.is_empty() && own.filaments.iter().all(|&f| f < count) && own.filaments.contains(&own.base)
        };
        shared > 0
            && self.base < shared
            && self.border_filament.is_none_or(|f| f < count)
            && self.levels.iter().filter_map(|level| level.filaments.as_ref()).all(own)
    }

    /// The geometry of the stacks these settings ask for.
    pub fn stack_config(&self) -> StackConfig {
        let default_layers = match self.mode {
            Mode::Flat | Mode::RearLit => 5,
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

/// Which of `filaments` makes a cutout's border under `settings`: the one
/// asked for, or the lightest neutral one of the print's own filaments,
/// among those every level with filaments of its own also has where there
/// are any, so that it can stay in its tool from the base to the top.
pub fn border_in_force(settings: &Settings, filaments: &[Filament]) -> usize {
    if let Some(filament) = settings.border_filament {
        return filament;
    }
    let shared = settings.print_set_of(filaments.len());
    let in_every = |f: usize| settings.levels.iter().filter_map(|level| level.filaments.as_ref()).all(|own| own.filaments.contains(&f));
    let mut candidates: Vec<usize> = (0..shared).filter(|&f| in_every(f)).collect();
    if candidates.is_empty() {
        candidates = (0..shared).collect();
    }
    let of: Vec<Filament> = candidates.iter().map(|&f| filaments[f].clone()).collect();
    neutral_extremes(&of).map_or(settings.base, |(_, light)| candidates[light])
}

/// What is known about the scene besides its colors, each as a map that
/// covers the same view as the image, at any resolution.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maps {
    pub depth: Option<DepthMap>,
    /// The light falling on each point of the scene, as a picture: brighter
    /// where lit, darker in shade, colored as the light is. An intrinsic
    /// image model makes one. Used when [`Settings::shading_kept`] asks for
    /// less than all of the shading.
    pub shading: Option<LinearImage>,
    /// Which part of the scene is its subject, for a cutout, and for
    /// keeping a change of shading to it.
    pub keep: Option<SubjectMask>,
    /// Masks of chosen objects, or parts of one, each to stand on a level
    /// of its own ([`Settings::levels`]), in order.
    pub objects: Vec<SubjectMask>,
}

/// A planned print made ready for the slicer.
#[derive(Clone, Debug)]
pub struct Exported {
    /// The print as a grid of filament choices, with its frame if it has one.
    pub volume: PrintVolume,
    /// The 3MF file, with one part per filament.
    pub threemf: Vec<u8>,
    /// What was planned, column by column. Kept beside the 3MF, it is what
    /// a photo of the print is later compared with.
    pub description: PrintFile,
    /// How the print should look from above, frame and all.
    pub preview: LinearImage,
    /// Which filament each tool holds through the print, frame included:
    /// more than one stage when it pauses for filaments to be changed.
    /// `None` when some layer needs more filaments at once than the printer
    /// holds, and no loading can print it.
    pub schedule: Option<Schedule>,
    /// For a print that pauses for filaments to be changed, or whose
    /// filaments are not loaded in the order given, what to load and what
    /// to change at each pause.
    pub sheet: Option<Sheet>,
}

/// The pixel size, in mm, that the smoothing strengths are stated for: the
/// nozzle every print so far was made with.
pub const SMOOTHING_PIXEL_MM: f64 = 0.4;

/// The base thickness, in mm, that a print has unless another is asked for,
/// as nearly as the slicer's layers allow.
pub const USUAL_BASE_MM: f64 = 1.0;

/// The base thickness nearest [`USUAL_BASE_MM`] that the slicer can print:
/// its first layer and then whole layers. 1 mm with a 0.2 mm first layer
/// and 0.08 mm layers; 0.98 mm with the 0.1 mm first layer of a 0.2 mm
/// nozzle.
pub fn usual_base_mm(first_layer_mm: f64, layer_height_mm: f64) -> f64 {
    let layers = ((USUAL_BASE_MM - first_layer_mm) / layer_height_mm).round().max(0.0);
    ((first_layer_mm + layers * layer_height_mm) * 1e6).round() / 1e6
}

/// The share of its nozzle's diameter a layer can be without the slicer
/// refusing it or the line failing to press down: slicers' profiles stop
/// at about this.
const TALLEST_LAYER: f64 = 0.8;

/// What is wrong with the layer heights asked for on this printer, when
/// one is taller than its nozzle can lay: as words to follow "Warning: ".
pub fn layer_warning(settings: &Settings) -> Option<String> {
    let nozzle = settings.printer.nozzle_mm;
    let most = nozzle * TALLEST_LAYER;
    let too_tall = |mm: f64| mm > most + 1e-9;
    let what = match (too_tall(settings.first_layer_mm), too_tall(settings.layer_height_mm)) {
        (true, true) => format!("The first layer ({} mm) and the layers ({} mm) are", settings.first_layer_mm, settings.layer_height_mm),
        (true, false) => format!("The first layer ({} mm) is", settings.first_layer_mm),
        (false, true) => format!("The layers ({} mm) are", settings.layer_height_mm),
        (false, false) => return None,
    };
    Some(format!(
        "{what} taller than a {nozzle} mm nozzle lays well (about {most:.2} mm at most): the slicer may refuse, and its profile's first layer for this nozzle is {} mm",
        settings.printer.first_layer_mm()
    ))
}

/// Whether a base slab ends on one of the slicer's layer boundaries: a
/// first layer and then whole layers. The slicer cuts at its own heights,
/// so a base that does not would be printed at another thickness.
pub fn base_fits_layers(base_thickness_mm: f64, first_layer_mm: f64, layer_height_mm: f64) -> bool {
    let layers = (base_thickness_mm - first_layer_mm) / layer_height_mm;
    layers >= -1e-6 && (layers - layers.round()).abs() <= 1e-6
}

/// A width of a cutout's own parts that a front end lets the user set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Border,
    /// A loop's ring.
    LoopRing,
    /// A tab's width round its hole.
    TabWall,
    /// The wall a hole keeps to the outline.
    HoleWall,
    /// The hole itself, or a loop's or tab's opening.
    Hole,
    /// A tab's height, as planned.
    TabHeight,
}

/// The least cross-section, in mm², of the wall beyond a tab's hole that
/// is judged to hold a key ring: that of the ring at its defaults, 1.6 mm
/// wide and 1.6 mm tall with the base, the least the ring is given so as
/// to be as stiff across as along. A tab's 2 mm wall reaches it at 1.28 mm
/// tall; a level piece's 1.0 mm does not.
pub const SOUND_SECTION_MM2: f64 = 1.6 * cutout::LOOP_MIN_HEIGHT_MM;

/// A width that the nozzle cannot print, or prints badly: which, a few
/// words to show beside its control, and a sentence saying why.
#[derive(Clone, Debug, PartialEq)]
pub struct WidthWarning {
    pub what: Width,
    pub short: String,
    pub words: String,
}

/// The smallest hole, in mm, that passes a key ring's wire (about 1.5 mm)
/// once printed: a printed hole comes out a little small.
pub const SMALLEST_USEFUL_HOLE_MM: f64 = 2.0;

/// Warnings for the widths of a cutout's border, loop, tab and hole that
/// the printer's nozzle cannot print or prints as a single fragile line, as
/// the plan will print them: walls in whole pixels of the print. One line
/// of the nozzle is the narrowest that prints at all, and a wall one line
/// wide is a single extrusion that tears or lifts; two lines make a wall
/// that holds. None for a print that is not cut out, or for widths not in
/// use.
pub fn width_warnings(settings: &Settings) -> Vec<WidthWarning> {
    let mut warnings = Vec::new();
    if !settings.cutout {
        return warnings;
    }
    let (pixel, line) = (settings.pixel_in_force(), settings.printer.nozzle_mm);
    let mut wall = |what: Width, name: &str, mm: f64| {
        let printed = (mm / pixel).round() * pixel;
        let (short, why) = if printed <= 0.0 {
            ("prints as nothing".to_string(), format!("rounds to no whole {pixel} mm pixel, so none is printed"))
        } else if printed < line - 1e-9 {
            (format!("{printed:.1} mm: cannot print"), format!("is narrower than one line of the {line} mm nozzle and cannot print"))
        } else if printed < 2.0 * line - 1e-9 {
            (format!("{printed:.1} mm: one line"), format!("is one line of the {line} mm nozzle: a single wall, fragile, that can tear or lift"))
        } else {
            return;
        };
        let words = format!("{name} ({mm} mm) is printed {printed:.1} mm wide in whole {pixel} mm pixels, and {why}");
        warnings.push(WidthWarning { what, short, words });
    };
    if settings.border_mm > 0.0 {
        wall(Width::Border, "The border", settings.border_mm);
    }
    match settings.hang {
        Hang::Loop => wall(Width::LoopRing, "The loop's ring", settings.loop_width_mm),
        Hang::Tab => wall(Width::TabWall, "The tab round its hole", settings.tab_wall_mm),
        Hang::Hole => wall(Width::HoleWall, "The wall round the hole", cutout::HOLE_WALL_MM),
        Hang::None => {}
    }
    if settings.hang != Hang::None && settings.hole_mm < SMALLEST_USEFUL_HOLE_MM {
        let (short, why) = if settings.hole_mm < line {
            ("closes up".to_string(), format!("is narrower than one line of the {line} mm nozzle: it closes up as it prints and nothing passes"))
        } else {
            (
                "too small for a key ring".to_string(),
                format!("is under {SMALLEST_USEFUL_HOLE_MM} mm: a printed hole comes out a little small, and a key ring's wire is about 1.5 mm"),
            )
        };
        let words = format!("The hole ({} mm) {why}", settings.hole_mm);
        warnings.push(WidthWarning { what: Width::Hole, short, words });
    }
    warnings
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
        /// Index into `ramps` for every pixel; [`NO_RAMP`] for a cutout's
        /// border and what it cuts away.
        ramp_of: Vec<u8>,
        /// Layers printed above the base at every pixel.
        heights: Vec<u8>,
    },
}

/// In [`Detail::Relief`]'s `ramp_of`, a pixel that carries no part of the
/// image: a cutout's border, or what it cuts away.
pub const NO_RAMP: u8 = u8::MAX;

/// How a relief's ramps are used by the image it prints: for a cutout, by
/// the subject alone.
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefUse {
    /// Pixels that carry the image.
    pub pixels: usize,
    /// For each ramp, how many of those pixels are on it and the tallest
    /// column among them, in layers.
    pub ramps: Vec<(usize, u8)>,
    /// The mean height of the image's columns, in layers.
    pub mean_height: f64,
    /// The tallest of the image's columns, in layers.
    pub tallest: u8,
}

/// How a print's image uses one of its levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelUse {
    /// Layers the level rises above the ground.
    pub layers: usize,
    /// Pixels of the image that stand on it.
    pub pixels: usize,
    /// Their share of the image's pixels.
    pub share: f64,
    /// The most layers texture rises above the level within it.
    pub texture: usize,
}

/// How one level with filaments of its own was planned.
#[derive(Clone, Debug, PartialEq)]
pub struct SetUse {
    /// The level, as a [`LevelMap`] numbers it: 1 for the first object.
    pub level: usize,
    /// Its filaments, among those the job was given.
    pub filaments: Vec<usize>,
    /// Which of them its slab is made of.
    pub base: usize,
    /// Distinct colors its filaments can print on its slab.
    pub colors: usize,
    /// The darkest and lightest of them, as seen, 0 to 1.
    pub lightness: [f32; 2],
    /// With [`Order::Slabs`], its filaments bottom to top.
    pub slab_order: Option<Vec<usize>>,
    /// Layers of its own base directly under its colors, before any
    /// texture: its slab. Its whole rise where its base is the print's.
    pub slab_layers: usize,
    /// The filament its slab lies on, where that is not its own base's:
    /// what shows through a slab too thin to hide it.
    pub stands_on: Option<usize>,
    /// How light its bare slab is, as seen, 0 to 1, and how light a whole
    /// base of the same filament would be: the further apart, the more of
    /// what is under the slab shows, and the less of the filaments' range
    /// the level has.
    pub slab_lightness: f32,
    pub base_lightness: f32,
}

/// A planned print and what is needed to show, judge and export it.
#[derive(Clone, Debug)]
pub struct Planned {
    pub size: PrintSize,
    pub config: StackConfig,
    /// First layer height the slicer will use, in mm.
    pub first_layer_mm: f64,
    /// Which of the filaments makes the base slab.
    pub base: usize,
    /// The image, cropped and at the print's resolution, under the light
    /// the settings ask for ([`Settings::shading_kept`]).
    pub source: LinearImage,
    /// A filament for every pixel of every printed layer above the base
    /// slab, texture included.
    pub plan: Plan,
    pub model: StackModel,
    pub stats: PlanStats,
    pub detail: Detail,
    /// With texture or levels, the layers the base rises under each pixel's
    /// colors, level and texture together; none where a cutout cuts away.
    pub texture: Option<Vec<u8>>,
    /// With levels, which each pixel stands on and how far each rises.
    pub levels: Option<LevelMap>,
    /// For a cutout, what each pixel is: the subject, its border, or cut
    /// away.
    pub cutout: Option<Vec<Part>>,
    /// For a cutout or a print with levels, smoothed: how the corners of
    /// its pixels move when it is made into meshes, so that the outline
    /// and the cliffs between levels are curves.
    pub outline: Option<CornerShift>,
    /// For a cutout with a hole or loop to hang it by, where that is.
    pub hang: Option<Hanging>,
    /// How each level with filaments of its own was planned, in order.
    pub sets: Vec<SetUse>,
    /// How many of the job's filaments are the print's own.
    pub print_set: usize,
    /// The printer it was planned for.
    pub printer: Printer,
    /// Which filament each tool holds through the print, with a pause
    /// between each stage and the next for filaments to be changed. `None`
    /// when some layer needs more filaments at once than the printer holds.
    pub schedule: Option<Schedule>,
}

impl Planned {
    /// Whether pixel `i` carries the image: everywhere but a cutout's
    /// border and what it cuts away.
    fn is_image(&self, i: usize) -> bool {
        self.cutout.as_ref().is_none_or(|parts| parts[i] == Part::Kept)
    }

    /// Shows what a cutout cuts away as white, the paper it would lie on.
    fn on_paper(&self, mut image: LinearImage) -> LinearImage {
        if let Some(parts) = &self.cutout {
            for (pixel, _) in image.pixels.iter_mut().zip(parts).filter(|&(_, &part)| part == Part::Discarded) {
                *pixel = proof::PAPER;
            }
        }
        image
    }

    /// The print as it should look.
    pub fn predicted(&self) -> LinearImage {
        self.on_paper(self.plan.predicted(&self.model))
    }

    /// The print as a calibrated photo of it should show it.
    pub fn measured(&self) -> LinearImage {
        self.on_paper(self.plan.measured(&self.model))
    }

    /// Color error of every pixel against the source image, as
    /// [`delta_e`](crate::color::delta_e). A cutout's border and what it
    /// cuts away carry no image, and count none.
    pub fn errors(&self) -> Vec<f32> {
        let source: Vec<Lab> = self.source.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
        let mut errors = plan::pixel_errors(&self.plan.predicted_lab(&self.model), &source);
        for (i, error) in errors.iter_mut().enumerate() {
            if !self.is_image(i) {
                *error = 0.0;
            }
        }
        errors
    }

    /// The print as it should look with its surface lit from the upper
    /// left, for a print whose surface is not level.
    pub fn shaded(&self) -> Option<LinearImage> {
        let mut heights: Vec<f32> = match (&self.texture, &self.detail) {
            (Some(rise), _) => rise.iter().map(|&h| f32::from(h)).collect(),
            (None, Detail::Relief { heights, .. }) => heights.iter().map(|&h| f32::from(h)).collect(),
            (None, Detail::Flat { .. }) => return None,
        };
        // A textured cutout's border and loop stand as they were built,
        // counted from the color layers as the subject's rise is.
        if let (Some(_), Some(parts)) = (&self.texture, &self.cutout) {
            for (p, _) in parts.iter().enumerate().filter(|&(_, &part)| matches!(part, Part::Border | Part::Loop)) {
                heights[p] = self.column_height(p) as f32 - self.config.color_layers as f32;
            }
        }
        let heights_mm: Vec<f32> = heights.iter().map(|h| h * self.config.layer_height_mm as f32).collect();
        Some(self.on_paper(texture::shaded(&self.predicted(), &heights_mm, self.size.pixel_mm)))
    }

    /// Layers printed above the base at pixel `p`.
    pub fn column_height(&self, p: usize) -> usize {
        self.plan.stacks[p * self.plan.depth..(p + 1) * self.plan.depth].iter().take_while(|&&f| f != EMPTY).count()
    }

    /// The piece's height in mm, base and tallest column, when texture,
    /// relief or a loop makes it differ from the base and the color layers
    /// alone.
    pub fn total_height_mm(&self) -> Option<f64> {
        let tallest = (0..self.plan.width * self.plan.height).map(|p| self.column_height(p)).max().unwrap_or(0);
        let level = self.texture.is_none() && matches!(self.detail, Detail::Flat { .. });
        if level && tallest <= self.config.color_layers {
            return None;
        }
        Some(self.config.base_thickness_mm + tallest as f64 * self.config.layer_height_mm)
    }

    /// For a cutout with a hole or loop, a sentence on where it is and how
    /// it is made, its place in mm from the piece's top left corner.
    pub fn hang_words(&self) -> Option<String> {
        let hang = self.hang.as_ref()?;
        let mm = |px: f64| px * self.size.pixel_mm;
        let [left, top, ..] = self.piece_px().unwrap_or([0; 4]);
        let at = format!(
            "centred {:.1} mm from the piece's left and {:.1} mm from its top",
            mm(hang.centre[0] + 0.5 - left as f64),
            mm(hang.centre[1] + 0.5 - top as f64)
        );
        Some(match hang.kind {
            Hang::Hole => format!(
                "Hangs by a {:.1} mm hole, {at}, with {:.1} mm of wall to the outline at its narrowest{}",
                mm(hang.hole_px),
                mm(hang.wall_px),
                if hang.moved { "; there was no room on the line from its place toward the subject's centre, so it is at the nearest place with room" } else { "" }
            ),
            Hang::Loop => format!(
                "Hangs by a loop: a {:.1} mm ring round a {:.1} mm opening, {at}, standing {:.2} mm ({} layers on the base) where clear of the piece",
                mm(hang.wall_px),
                mm(hang.hole_px),
                self.config.base_thickness_mm + hang.layers as f64 * self.config.layer_height_mm,
                hang.layers
            ),
            Hang::Tab => format!(
                "Hangs by a tab: the outline swells round a {:.1} mm hole, {at}, with {:.1} mm of tab round the hole, its top standing {:.2} mm ({} layers on the base)",
                mm(hang.hole_px),
                mm(hang.wall_px),
                self.config.base_thickness_mm + hang.layers as f64 * self.config.layer_height_mm,
                hang.layers
            ),
            Hang::None => return None,
        })
    }

    /// For a tab thinner than holds a key ring, a warning: its wall beyond
    /// the hole, as wide as asked and as tall as the tab stands, is less
    /// across than [`SOUND_SECTION_MM2`].
    pub fn tab_warning(&self) -> Option<WidthWarning> {
        let tab = self.hang.as_ref().filter(|h| h.kind == Hang::Tab)?;
        let tall = self.config.base_thickness_mm + tab.layers as f64 * self.config.layer_height_mm;
        let wall = tab.wall_px * self.size.pixel_mm;
        let section = tall * wall;
        (section < SOUND_SECTION_MM2 - 1e-9).then(|| WidthWarning {
            what: Width::TabHeight,
            short: format!("{tall:.2} mm tall: thin"),
            words: format!(
                "The tab stands {tall:.2} mm with the base, as the border beside it does: its {wall:.1} mm wall beyond the hole is \
                 {section:.1} mm² across, less than the {SOUND_SECTION_MM2:.1} mm² of a ring 1.6 mm wide and tall. \
                 A least height for the tab raises it"
            ),
        })
    }

    /// For a textured print, how its steps of [`STEP_MEASURED_LAYERS`] or
    /// more lie against the picture's edges of [`EDGE_MEASURED`] or more,
    /// counting the subject alone in a cutout.
    pub fn step_edges(&self) -> Option<StepEdges> {
        let rise = self.texture.as_ref()?;
        let within: Option<Vec<bool>> = self.cutout.as_ref().map(|parts| parts.iter().map(|&p| p == Part::Kept).collect());
        let colors: Vec<Lab> = self.source.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
        let (width, height) = (self.plan.width, self.plan.height);
        Some(texture::step_edges(rise, &colors, width, height, STEP_MEASURED_LAYERS, EDGE_MEASURED, within.as_deref()))
    }

    /// For a print with levels, how each is used, the ground first,
    /// counting only the pixels that carry the image (a cutout's subject).
    pub fn level_use(&self) -> Option<Vec<LevelUse>> {
        let levels = self.levels.as_ref()?;
        let rise = self.texture.as_ref()?;
        let image: Vec<usize> = (0..levels.labels.len()).filter(|&p| self.is_image(p)).collect();
        let uses = levels
            .layers
            .iter()
            .enumerate()
            .map(|(level, &layers)| {
                let on: Vec<usize> = image.iter().copied().filter(|&p| usize::from(levels.labels[p]) == level).collect();
                let texture = on.iter().map(|&p| usize::from(rise[p]).saturating_sub(layers)).max().unwrap_or(0);
                LevelUse { layers, pixels: on.len(), share: on.len() as f64 / image.len().max(1) as f64, texture }
            })
            .collect();
        Some(uses)
    }

    /// For a print with levels, the mean color error against the source
    /// image over each, the ground first, as [`delta_e`](crate::color::delta_e),
    /// counting only the pixels that carry the image; 0 for a level nothing
    /// stands on. It says how well each level's filaments suit its part of
    /// the picture.
    pub fn level_errors(&self) -> Option<Vec<f32>> {
        let levels = self.levels.as_ref()?;
        let errors = self.errors();
        let mut sums = vec![(0.0f64, 0usize); levels.layers.len()];
        for p in (0..levels.labels.len()).filter(|&p| self.is_image(p)) {
            if let Some((sum, count)) = sums.get_mut(usize::from(levels.labels[p])) {
                *sum += f64::from(errors[p]);
                *count += 1;
            }
        }
        Some(sums.into_iter().map(|(sum, count)| (sum / count.max(1) as f64) as f32).collect())
    }

    /// For a print with levels, a line naming each, the ground first, with
    /// its share of the picture (of the subject in a cutout), its height and
    /// the texture over it, as `simulate` prints it. `levels` are those it
    /// was planned with; one with no name is called by its place.
    pub fn levels_line(&self, levels: &[Level]) -> Option<String> {
        let mm = |layers: usize| layers as f64 * self.config.layer_height_mm;
        let named: Vec<String> = self
            .level_use()?
            .iter()
            .enumerate()
            .map(|(i, used)| {
                let name = match levels.get(i.wrapping_sub(1)).map(|l| l.name.as_str()) {
                    _ if i == 0 => "the ground".to_string(),
                    Some(name) if !name.is_empty() => name.to_string(),
                    _ => format!("level {i}"),
                };
                let texture = match used.texture {
                    0 => String::new(),
                    t => format!(", texture up to {:.2} mm over it", mm(t)),
                };
                format!("{name} {:.1}% at {:.2} mm ({} layers){texture}", 100.0 * used.share, mm(used.layers), used.layers)
            })
            .collect();
        let of = if self.cutout.is_some() { "subject" } else { "picture" };
        Some(format!("Levels, bottom first, with their share of the {of}: {}", named.join("; ")))
    }

    /// For a cutout, the extent of the piece, subject and border, in the
    /// print's pixels: left, top, right and bottom, right and bottom
    /// exclusive.
    pub fn piece_px(&self) -> Option<[usize; 4]> {
        cutout::piece_bounds(self.cutout.as_ref()?, self.plan.width)
    }

    /// For a relief, how the image uses its ramps and how tall it stands,
    /// counting only the pixels that carry the image.
    pub fn relief_use(&self) -> Option<ReliefUse> {
        let Detail::Relief { ramps, ramp_of, heights } = &self.detail else { return None };
        let image: Vec<usize> = (0..ramp_of.len()).filter(|&p| self.is_image(p)).collect();
        let ramps = (0..ramps.len())
            .map(|r| {
                let on: Vec<usize> = image.iter().copied().filter(|&p| usize::from(ramp_of[p]) == r).collect();
                (on.len(), on.iter().map(|&p| heights[p]).max().unwrap_or(0))
            })
            .collect();
        let mean_height = image.iter().map(|&p| f64::from(heights[p])).sum::<f64>() / image.len().max(1) as f64;
        let tallest = image.iter().map(|&p| heights[p]).max().unwrap_or(0);
        Some(ReliefUse { pixels: image.len(), ramps, mean_height, tallest })
    }

    /// For a cutout, the share of the print's rectangle that is subject and
    /// the separate pieces it prints as, border included.
    pub fn cutout_summary(&self) -> Option<(f64, usize)> {
        let parts = self.cutout.as_ref()?;
        let kept = parts.iter().filter(|&&p| p == Part::Kept).count();
        Some((kept as f64 / parts.len() as f64, cutout::pieces(parts, self.plan.width, self.plan.height)))
    }

    /// Makes the print ready for the slicer under the name `title`.
    /// `filaments` are those it was planned with. With `framed`, the print
    /// is surrounded by a dark outline, a light band and a strip of tool
    /// swatches, so that a photo of it can be found, evenly lit and checked
    /// against the plan.
    pub fn export(&self, filaments: &[Filament], title: &str, framed: bool) -> Result<Exported, Error> {
        if framed && self.cutout.is_some() {
            return Err(Error::InvalidPrint(
                "a cutout cannot be framed: the frame would be a loose ring around a loose piece".into(),
            ));
        }
        if !base_fits_layers(self.config.base_thickness_mm, self.first_layer_mm, self.config.layer_height_mm) {
            return Err(Error::InvalidPrint(format!(
                "a {} mm base is not a {} mm first layer plus whole {} mm layers",
                self.config.base_thickness_mm, self.first_layer_mm, self.config.layer_height_mm
            )));
        }
        let mut volume = self.volume();
        let base_layers = usize::from(self.config.base_thickness_mm > 0.0);
        let mut image_px = [0, 0, volume.width, volume.height];
        let mut swatches_px = Vec::new();
        let mut schedule = self.schedule.clone();
        let mut outline = self.outline.clone();
        if framed {
            // The frame is drawn with the print's own filaments, which are
            // in the tools of their own numbers from the first layer, and
            // shows those; a print no loading can print shows them all.
            let count = match &schedule {
                Some(_) => self.print_set.min(self.printer.filaments).min(filaments.len()),
                None => filaments.len(),
            };
            let (dark, light) = neutral_extremes(&filaments[..count])
                .ok_or_else(|| Error::InvalidPrint("a frame needs filaments to draw it with".into()))?;
            let with = FrameFilaments { base: self.base, dark, light, count };
            let framed = frame(&volume, base_layers, with, &FrameConfig::for_pixel(volume.pixel_mm))?;
            (volume, image_px, swatches_px) = (framed.volume, framed.image_px, framed.swatches_px);
            // The cliffs between levels stay curves within the frame.
            outline = outline.map(|outline| outline.set_in(volume.width, volume.height, image_px[0], image_px[1]));
            if schedule.is_some() {
                let with_frame = Schedule::plan(&swaps::used(&volume), self.printer.filaments).map_err(|crowded| {
                    let names: Vec<&str> =
                        crowded.filaments.iter().filter_map(|&f| filaments.get(usize::from(f))).map(|f| f.name.as_str()).collect();
                    Error::InvalidPrint(format!(
                        "with its frame, which shows each of the print's own filaments, one layer needs {} filaments at once ({}) and the {} holds {}",
                        crowded.filaments.len(),
                        names.join(", "),
                        self.printer.name,
                        self.printer.filaments
                    ))
                })?;
                schedule = Some(with_frame);
            }
        }
        let labels: Vec<String> = filaments.iter().map(Filament::label).collect();
        let mut sheet = None;
        let mut extras: Vec<Extra> = Vec::new();
        let pauses;
        let parts = match &schedule {
            Some(schedule) if !schedule.as_given() => {
                let made = Sheet::of(schedule, &volume, &labels, &self.printer, self.first_layer_mm);
                // The pauses go in the file, for the slicers that read them.
                pauses = made.pauses_xml();
                if !made.pauses.is_empty() {
                    extras.push((swaps::PAUSES_PATH, pauses.as_bytes()));
                }
                let parts = self.parts(schedule, &volume, &labels);
                sheet = Some(made);
                parts
            }
            // Loaded once, each filament in the tool of its number: one
            // part a filament, as every print without a pause is written.
            _ => whole_parts(&volume, &labels),
        };
        // What was planned goes in the file with the model, so that the
        // file alone says, later, what a photo of the print should show.
        let description = PrintFile::new(labels, &volume, base_layers, self.base, image_px, swatches_px);
        let described = description.to_json();
        extras.push((DESCRIPTION_PATH, described.as_bytes()));
        let threemf = write_3mf_parts(&volume, &parts, title, outline.as_ref(), &extras)?;
        let optics: Vec<Optics> = filaments.iter().map(|f| f.optics(&EstimateParams::default())).collect();
        let preview = proof::preview(&description, &optics);
        Ok(Exported { volume, threemf, description, preview, schedule, sheet })
    }

    /// The parts a print whose tools change filament is exported as: one
    /// for each stretch of layers a filament stays in one tool, named for
    /// the filament, the slicer's number for it (its extruder there; which
    /// toolhead that is on the printer is chosen when the print is sent)
    /// and the pauses it lies between.
    fn parts(&self, schedule: &Schedule, volume: &PrintVolume, labels: &[String]) -> Vec<PartSpec> {
        let mut heights = vec![0.0];
        for layer in &volume.layers {
            heights.push(heights[heights.len() - 1] + layer.thickness_mm);
        }
        schedule
            .holdings()
            .into_iter()
            .map(|holding| {
                let (from, until) = (holding.layers.start, holding.layers.end);
                let when = match (from > 0, until < volume.layers.len()) {
                    (false, false) => String::new(),
                    (true, false) => format!(", from the pause at {:.2} mm", heights[from]),
                    (false, true) => format!(", until the pause at {:.2} mm", heights[until]),
                    (true, true) => format!(", between the pauses at {:.2} and {:.2} mm", heights[from], heights[until]),
                };
                let label = labels.get(usize::from(holding.filament)).map_or("", String::as_str);
                PartSpec {
                    filament: holding.filament,
                    layers: holding.layers,
                    name: format!("{label} (filament {}{when})", holding.tool + 1),
                    extruder: holding.tool + 1,
                }
            })
            .collect()
    }

    /// For a print whose levels have filaments of their own, a line for
    /// each such level: its filaments, how many colors they print on its
    /// slab, and what the slab is made of and lies on. `levels` and
    /// `filaments` are those it was planned with.
    pub fn sets_lines(&self, levels: &[Level], filaments: &[Filament]) -> Vec<String> {
        let name = |f: usize| filaments.get(f).map_or("?", |f| f.name.as_str());
        self.sets
            .iter()
            .map(|set| {
                let names: Vec<&str> = set.filaments.iter().map(|&f| name(f)).collect();
                let slab_mm = set.slab_layers as f64 * self.config.layer_height_mm;
                let slab = match set.stands_on {
                    Some(below) => format!(
                        "on a {slab_mm:.2} mm slab of {} over {}, lightness {:.0} of 100 as seen where a whole base of it is {:.0}",
                        name(set.base),
                        name(below),
                        100.0 * set.slab_lightness,
                        100.0 * set.base_lightness
                    ),
                    None => format!("on the print's base of {}", name(set.base)),
                };
                let order = match &set.slab_order {
                    Some(order) => format!("; slab order, bottom to top: {}", order.iter().map(|&f| name(f)).collect::<Vec<_>>().join(", ")),
                    None => String::new(),
                };
                format!(
                    "Filaments of {}: {}; {} colors, lightness {:.0}-{:.0} of 100 as seen, {slab}{order}",
                    level_name(levels, set.level),
                    names.join(", "),
                    set.colors,
                    100.0 * set.lightness[0],
                    100.0 * set.lightness[1]
                )
            })
            .collect()
    }

    /// The print as a grid of filament choices, base slab included. What a
    /// cutout cuts away is empty in every layer, the base's too.
    pub fn volume(&self) -> PrintVolume {
        let mut volume = PrintVolume::from_plan(&self.plan, self.base, &self.config, self.size.pixel_mm);
        if let Some(parts) = &self.cutout
            && self.config.base_thickness_mm > 0.0
        {
            for (cell, _) in volume.layers[0].cells.iter_mut().zip(parts).filter(|&(_, &p)| p == Part::Discarded) {
                *cell = EMPTY;
            }
        }
        volume
    }
}

/// Refuses a map whose proportions differ from its image's: it cannot show
/// the same view.
pub(crate) fn same_view(what: &str, width: usize, height: usize, image: &LinearImage) -> Result<(), Error> {
    let (map, picture) = (width as f64 / height as f64, image.width as f64 / image.height as f64);
    if (map / picture - 1.0).abs() > MAP_SHAPE_TOLERANCE {
        return Err(Error::InvalidPrint(format!(
            "the {what} is {width} x {height} and the image {} x {}: they do not show the same view",
            image.width, image.height
        )));
    }
    Ok(())
}

/// The pixels a crop keeps of `image`: its left, top, right and bottom
/// edges, from the fractions a [`Settings::crop`] gives, rounded as
/// planning rounds them, and never empty.
pub fn crop_px(image: &LinearImage, [left, top, right, bottom]: [f64; 4]) -> Result<[usize; 4], Error> {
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

/// Plans a print of `image` with `filaments` on the printer the settings
/// name. `maps` holds whatever else is known about the scene.
pub fn run(image: &LinearImage, maps: &Maps, filaments: &[Filament], settings: &Settings) -> Result<Planned, Error> {
    run_watched(image, maps, filaments, settings, &unwatched)
}

/// As [`run`], telling `watch` each stage as the run reaches it. When
/// `watch` answers no, the run ends there with [`Error::Stopped`].
pub fn run_watched(
    image: &LinearImage,
    maps: &Maps,
    filaments: &[Filament],
    settings: &Settings,
    watch: Watch,
) -> Result<Planned, Error> {
    let printer = &settings.printer;
    printer.check()?;
    if settings.mode == Mode::RearLit {
        return Err(Error::InvalidPrint("a print lit from behind is planned by its own run, not this one".into()));
    }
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
    if settings.print_set.is_some_and(|shared| shared == 0 || shared > filaments.len()) {
        return Err(Error::InvalidStack("the print's own filaments are the first of those given, and at least one".into()));
    }
    let shared = settings.print_set_of(filaments.len());
    if settings.base >= shared || settings.cover.iter().any(|&f| f >= shared) {
        return Err(Error::InvalidStack("the base and the covered filaments must be among the print's own filaments".into()));
    }
    let print_filaments = &filaments[..shared];

    let shaping = settings.texture_shaping(settings.pixel_in_force());
    let rise = shaping.top_layers();
    let depth = match (rise, settings.mode, &maps.depth) {
        (0, _, _) => None,
        (_, Mode::Relief, _) => {
            return Err(Error::InvalidStack(
                "texture applies to flat prints; a relief's height already carries its tones".into(),
            ));
        }
        (_, Mode::Flat, None) => {
            return Err(Error::InvalidPrint("texture needs a depth map of the image".into()));
        }
        (_, Mode::Flat, Some(depth)) => {
            same_view("depth map", depth.width, depth.height, image)?;
            Some(depth)
        }
        (_, Mode::RearLit, _) => unreachable!("a rear-lit print was refused above"),
    };
    let objects = match settings.levels.len() {
        0 => None,
        _ if settings.mode == Mode::Relief => {
            return Err(Error::InvalidStack("levels apply to flat prints; a relief's height already carries its tones".into()));
        }
        count if count != maps.objects.len() => {
            return Err(Error::InvalidPrint(format!(
                "{count} level{} asked for and {} object mask{} given: each level stands on its object's mask",
                if count == 1 { "" } else { "s" },
                maps.objects.len(),
                if maps.objects.len() == 1 { "" } else { "s" }
            )));
        }
        count if count > levels::MAX_LEVELS => {
            return Err(Error::InvalidPrint(format!("a print can have at most {} levels", levels::MAX_LEVELS)));
        }
        _ => {
            if !settings.levels.iter().all(|level| level.height_mm.is_finite() && level.height_mm >= 0.0) {
                return Err(Error::InvalidPrint("a level's height is 0 mm or more above the ground".into()));
            }
            for mask in &maps.objects {
                same_view("object mask", mask.width, mask.height, image)?;
            }
            Some(&maps.objects)
        }
    };
    let own_sets = objects.is_some() && settings.has_own_sets();
    if own_sets {
        for (i, level) in settings.levels.iter().enumerate() {
            let Some(own) = &level.filaments else { continue };
            let name = level_name(&settings.levels, i + 1);
            let listed_once = own.filaments.iter().enumerate().all(|(n, f)| !own.filaments[..n].contains(f));
            if own.filaments.is_empty() || own.filaments.iter().any(|&f| f >= filaments.len()) || !listed_once {
                return Err(Error::InvalidStack(format!("the filaments of {name} must each be one of the print's, listed once")));
            }
            if !own.filaments.contains(&own.base) || own.cover.iter().any(|f| !own.filaments.contains(f)) {
                return Err(Error::InvalidStack(format!("the base and the covered filaments of {name} must be among its own filaments")));
            }
            if own.filaments.len() > printer.filaments {
                return Err(Error::InvalidStack(format!(
                    "{name} has {} filaments of its own and the {} holds {} at once",
                    own.filaments.len(),
                    printer.name,
                    printer.filaments
                )));
            }
        }
    }
    let lift = if objects.is_some() { settings.level_layers().into_iter().max().unwrap_or(0) } else { 0 };
    if rise + lift + settings.stack_config().color_layers >= usize::from(EMPTY) {
        return Err(Error::InvalidStack(format!("a column can be at most {} layers tall", EMPTY - 1)));
    }
    if !(0.0..=1.0).contains(&settings.shading_kept) {
        return Err(Error::InvalidPrint("the shading kept is a share from 0 (none) to 1 (all)".into()));
    }
    let shading = match &maps.shading {
        _ if settings.shading_kept == 1.0 => None,
        None => return Err(Error::InvalidPrint("reducing shadows needs a shading map of the image".into())),
        Some(shading) => {
            same_view("shading map", shading.width, shading.height, image)?;
            if let (Some(mask), false) = (&maps.keep, settings.shade_everywhere) {
                same_view("subject mask", mask.width, mask.height, image)?;
            }
            Some(shading)
        }
    };
    let keep = match (settings.cutout, &maps.keep) {
        (false, _) => None,
        (true, None) => return Err(Error::InvalidPrint("a cutout needs a mask of the image's subject".into())),
        (true, Some(mask)) => {
            same_view("subject mask", mask.width, mask.height, image)?;
            let sizes = [settings.cutout_min_width_mm, settings.border_mm];
            if !sizes.iter().all(|mm| mm.is_finite() && *mm >= 0.0) {
                return Err(Error::InvalidPrint("a cutout's minimum width and border cannot be negative".into()));
            }
            if !(settings.border_rise.is_finite() && settings.border_rise >= 0.0) {
                return Err(Error::InvalidPrint("a border's rise is a share of the subject's, 0 or more".into()));
            }
            let positive = |mm: f64| mm.is_finite() && mm > 0.0;
            if settings.hang != Hang::None && !(positive(settings.hole_mm) && positive(settings.loop_width_mm)) {
                return Err(Error::InvalidPrint("a hole, and a loop's opening and ring, need a width above 0".into()));
            }
            if settings.hang == Hang::Tab && !(positive(settings.tab_wall_mm) && positive(settings.tab_blend_mm)) {
                return Err(Error::InvalidPrint("a tab's wall and the radius of its fillets need to be above 0".into()));
            }
            if settings.tab_least_mm.is_some_and(|mm| !positive(mm)) {
                return Err(Error::InvalidPrint("a tab's least height needs to be above 0".into()));
            }
            if settings.hang_at.is_some_and(|at| !at.iter().all(|v| v.is_finite())) {
                return Err(Error::InvalidPrint("a hole or loop's place is a point given as fractions of the image".into()));
            }
            if settings.fit_to_subject && settings.width_mm <= 2.0 * settings.border_mm {
                return Err(Error::InvalidPrint(format!(
                    "a piece {} mm wide has no room for a {} mm border on either side",
                    settings.width_mm, settings.border_mm
                )));
            }
            Some(mask)
        }
    };
    if settings.fit_to_subject && keep.is_none() {
        return Err(Error::InvalidPrint("fitting the print to its subject needs a cutout".into()));
    }
    if settings.border_filament.is_some_and(|f| f >= filaments.len()) {
        return Err(Error::InvalidStack("the border must be one of the print's filaments".into()));
    }
    let border_filament = border_in_force(settings, filaments);
    if !own_sets && border_filament >= shared {
        return Err(Error::InvalidStack("the border must be one of the print's own filaments, or of a level's".into()));
    }
    // What each level with filaments of its own stands on, and whether the
    // printer can hold what every layer then needs.
    let slabs = match own_sets {
        true => {
            let bands = settings.bands(filaments.len(), rise);
            let always = settings.always_needed(filaments);
            let slabs = swaps::slabs(&bands, &always, printer.filaments).map_err(|crowded| {
                // The level to raise: the highest of those whose colors the
                // crowded layer lies in.
                let layer = crowded.layer.unwrap_or(0);
                let raise = (1..bands.len()).filter(|&i| bands[i].rise <= layer && layer < bands[i].top).max_by_key(|&i| bands[i].rise);
                let advice = match raise.and_then(|i| settings.least_level_mm(filaments, i - 1).map(|mm| (i, mm))) {
                    Some((i, mm)) => format!(
                        ": levels whose colors share layers must share filaments, or stand clear of each other; {} would stand clear at {mm:.2} mm",
                        level_name(&settings.levels, i)
                    ),
                    None => ": levels whose colors share layers must share filaments".to_string(),
                };
                Error::InvalidPrint(format!("{}{advice}", crowded_words(&crowded, filaments, settings)))
            })?;
            Some((bands, slabs))
        }
        false => None,
    };

    reached(watch, Stage::Sizing)?;
    let pixel_mm = settings.pixel_in_force();
    let area_px = |mm2: f64| (mm2 / (pixel_mm * pixel_mm)).ceil() as usize;
    let rules = cutout::OutlineRules {
        min_width_px: settings.cutout_min_width_mm / pixel_mm,
        speck_px: area_px(cutout::SPECK_MM2),
        border_px: settings.border_mm / pixel_mm,
    };
    let nothing_left = || {
        Error::InvalidPrint(format!(
            "nothing of the subject is left: the mask keeps no part {} mm wide and {} mm² in area",
            settings.cutout_min_width_mm,
            cutout::SPECK_MM2
        ))
    };
    // Fitted to its subject, the print is the piece: the image is cropped
    // to the outline and border, found within any crop asked for.
    let crop = match keep {
        Some(mask) if settings.fit_to_subject => {
            let within = settings.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            crop_px(image, within)?;
            let width_px = ((settings.width_mm / pixel_mm).round() as usize).max(1);
            let piece = cutout::subject_bounds(mask, within, (image.width, image.height), width_px, &rules);
            Some(piece.ok_or_else(nothing_left)?)
        }
        _ => settings.crop,
    };
    let whole = [image.width, image.height];
    let bounds = match crop {
        Some(crop) => crop_px(image, crop)?,
        None => [0, 0, image.width, image.height],
    };
    let cropped;
    let image = match crop {
        Some(_) => {
            cropped = image.crop(bounds);
            &cropped
        }
        None => image,
    };
    let mut size = printer.print_size(image.width, image.height, settings.width_mm, pixel_mm)?;
    let mut source = image.resize(size.width_px, size.height_px);
    if let Some(shading) = shading {
        // The shading map and the mask show the whole view; the print may
        // show a part of it.
        let part = match crop {
            Some(crop) => shading.crop(crop_px(shading, crop)?),
            None => shading.clone(),
        };
        let light = part.resize(size.width_px, size.height_px);
        let within = match (&maps.keep, settings.shade_everywhere) {
            (Some(mask), false) => Some(mask.fitted(crop, size.width_px, size.height_px).coverage),
            _ => None,
        };
        source = shade::reduce(&source, &light, shade::lit_level(shading), settings.shading_kept, within.as_deref())?;
    }

    let params = EstimateParams::default();
    let config = settings.stack_config();

    // A cutout is planned as a whole picture whose cut-away part is the
    // subject's mean color, so that only the subject shapes the plan, and
    // then cut.
    let kept = match keep {
        Some(mask) => {
            let mask = mask.fitted(crop, size.width_px, size.height_px);
            let kept = cutout::outline(&mask, rules.min_width_px, rules.speck_px);
            if !kept.contains(&true) {
                return Err(nothing_left());
            }
            Some(kept)
        }
        None => None,
    };
    // Where a hole or loop is asked for, in the print's pixels.
    let hang_at = settings.hang_at.map(|[fx, fy]| {
        let [left, top, right, bottom] = bounds.map(|v| v as f64);
        let along = |f: f64, whole: usize, low: f64, high: f64, px: usize| (f * whole as f64 - low) / (high - low) * px as f64 - 0.5;
        [along(fx, whole[0], left, right, size.width_px), along(fy, whole[1], top, bottom, size.height_px)]
    });
    let px = |mm: f64| mm / pixel_mm;
    // A hole is placed in the piece, border and all, and taken out of the
    // subject before it is cut, so that what it leaves is tidied with the
    // rest. The plan itself is made from the whole subject.
    let hole = match (&kept, settings.hang) {
        (Some(kept), Hang::Hole) => {
            let ring = cutout::border(kept, size.width_px, size.height_px, rules.border_px);
            let printed: Vec<bool> = kept.iter().zip(&ring).map(|(&k, r)| k || r.is_some()).collect();
            let wall = cutout::HOLE_WALL_MM;
            match cutout::place_hole(&printed, kept, size.width_px, size.height_px, hang_at, px(settings.hole_mm), px(wall)) {
                Ok(hole) => Some(hole),
                Err(room) => {
                    return Err(Error::InvalidPrint(format!(
                        "no part of the piece has room for a {} mm hole with {wall} mm of wall round it: the widest takes one of {:.1} mm",
                        settings.hole_mm,
                        (2.0 * (room * pixel_mm - wall)).max(0.0)
                    )));
                }
            }
        }
        _ => None,
    };
    let mut cut: Option<Vec<bool>> = kept.as_ref().map(|kept| {
        let mut cut = kept.clone();
        for &[x, y] in hole.iter().flat_map(|hole| &hole.pixels) {
            cut[y as usize * size.width_px + x as usize] = false;
        }
        cut
    });
    let filled;
    let planning = match &kept {
        Some(kept) => {
            filled = cutout::fill_outside(&source, kept);
            &filled
        }
        None => &source,
    };

    let options = PlanOptions {
        fit_lightness: settings.fit_lightness,
        dither: settings.dither,
        smoothness: settings.smoothness_per_pixel(),
        min_region_px: area_px(settings.min_region_in_force()),
    };
    // With filaments of their own, levels are told apart before anything is
    // planned, by the picture itself, and each set plans its own.
    let mut own_labels = None;
    let mut sets = Vec::new();
    let (plan, model, mut detail) = match (settings.mode, objects, &slabs) {
        (Mode::Flat, Some(objects), Some((bands, slabs))) => {
            reached(watch, Stage::Colors)?;
            let (width, height) = (size.width_px, size.height_px);
            let guide: Vec<Lab> = planning.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
            let rules = LevelRules { min_width_px: px(levels::MIN_WIDTH_MM), speck_px: area_px(cutout::SPECK_MM2) };
            let masks: Vec<SubjectMask> = objects.iter().map(|mask| mask.fitted(crop, width, height)).collect();
            let labels = levels::assign(&masks, width, height, kept.as_deref(), Some(&guide), &rules);
            let job = SetsJob { source: &source, labels: &labels, filaments, settings, shared, config: &config, params: &params, bands, slabs, options: &options };
            let planned = plan_sets(&job, watch)?;
            own_labels = Some(labels);
            sets = planned.sets;
            (planned.plan, planned.model, planned.detail)
        }
        (Mode::Flat, ..) => {
            reached(watch, Stage::Colors)?;
            let filaments = print_filaments;
            let (palette, slab_order) = match settings.order {
                Order::Free => {
                    (Palette::build_limited(filaments, settings.base, &config, &params, None, &settings.cover)?, None)
                }
                Order::Slabs => {
                    let subject: Vec<Lab> = match &kept {
                        Some(kept) => {
                            source.pixels.iter().zip(kept).filter(|(_, k)| **k).map(|(&p, _)| linear_to_oklab(p)).collect()
                        }
                        None => source.pixels.iter().map(|&p| linear_to_oklab(p)).collect(),
                    };
                    let stride = (subject.len() / ORDER_SEARCH_SAMPLES).max(1);
                    let sample: Vec<Lab> = subject.into_iter().step_by(stride).collect();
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
            let plan = plan::plan_watched(planning, &palette, &options, watch)?;
            let detail = Detail::Flat { colors: palette.len(), lightness: palette.lightness_range(), slab_order };
            (plan, palette.model, detail)
        }
        (Mode::Relief, ..) => {
            let filaments = print_filaments;
            let defaults = ReliefOptions::default();
            let options = ReliefOptions {
                ramps: settings.ramps,
                region_smoothness: settings.smoothness_per_pixel(),
                height_smoothness: settings.height_smoothness,
                min_region_px: area_px(settings.min_region_in_force()),
                min_island_px: area_px(SMALL_REGION_MM2),
                fit_lightness: settings.fit_lightness,
                ..defaults
            };
            let (relief, model) =
                plan_relief_watched(planning, filaments, settings.base, &config, &params, &options, watch)?;
            let detail = Detail::Relief { ramps: relief.ramps, ramp_of: relief.ramp_of, heights: relief.heights };
            (relief.plan, model, detail)
        }
        (Mode::RearLit, ..) => unreachable!("a rear-lit print was refused above"),
    };
    let limits = plan::Absorb { never_on_top: &settings.cover, max_added_error: SLIVER_ERROR_LIMIT };
    let mut level_map = None;
    let (mut plan, mut texture) = match (objects, depth) {
        (Some(objects), depth) => {
            reached(watch, Stage::Texture)?;
            let (width, height) = (size.width_px, size.height_px);
            // Lines between levels, and texture's steps within each, keep
            // to the edges between the colors the level print gives.
            let guide = plan.predicted_lab(&model);
            let labels = match own_labels.take() {
                Some(labels) => labels,
                None => {
                    let rules = LevelRules { min_width_px: px(levels::MIN_WIDTH_MM), speck_px: area_px(cutout::SPECK_MM2) };
                    let masks: Vec<SubjectMask> = objects.iter().map(|mask| mask.fitted(crop, width, height)).collect();
                    levels::assign(&masks, width, height, kept.as_deref(), Some(&guide), &rules)
                }
            };
            let layers = settings.level_layers();
            let map = depth.map(|depth| depth.fitted(crop, width, height));
            let heights = levels::rise(&labels, &layers, width, height, map.as_ref(), Some(&guide), &shaping);
            let raised = match &slabs {
                // Each level stands on what was decided for it, and its
                // texture on more of its own base.
                Some((bands, slabs)) => texture::raise_on(&plan, &heights, &|p, z| match usize::from(labels[p]) {
                    level if level < bands.len() => slabs.under[level].get(z).copied().unwrap_or(bands[level].base),
                    _ => settings.base as u8,
                }),
                None => texture::raise(&plan, &heights, settings.base as u8),
            };
            level_map = Some(LevelMap { labels, layers });
            (raised, Some(heights))
        }
        (None, Some(depth)) => {
            reached(watch, Stage::Texture)?;
            let map = depth.fitted(crop, size.width_px, size.height_px);
            let map = match &kept {
                Some(kept) => cutout::fill_depth_outside(&map, kept),
                None => map,
            };
            // Steps follow the colors the level print gives each pixel.
            let guide = (settings.texture_steep == Steep::Edge).then(|| plan.predicted_lab(&model));
            // A cutout's height spans its subject's own nearest and farthest
            // points: what is cut away, and the subject's edge continued past
            // the outline, set none of it.
            let mut heights = texture::shape(&map, guide.as_deref(), kept.as_deref(), &shaping);
            if let Some(kept) = &kept {
                // The outline cuts bands of height that were large enough
                // across the whole picture down to specks along its edge;
                // measured within the subject alone, they are levelled too.
                texture::level_within(&mut heights, Some(kept), map.width, map.height, rise, area_px(SMALL_REGION_MM2), true);
            }
            (texture::raise(&plan, &heights, settings.base as u8), Some(heights))
        }
        (None, None) => (plan, None),
    };
    if let Some(cut) = &cut {
        reached(watch, Stage::Cutting)?;
        cutout::empty_outside(&mut plan, cut);
        if let Some(rise) = &mut texture {
            for (h, _) in rise.iter_mut().zip(cut).filter(|(_, k)| !**k) {
                *h = 0;
            }
        }
        if let Some(levels) = &mut level_map {
            for (label, _) in levels.labels.iter_mut().zip(cut).filter(|(_, k)| !**k) {
                *label = levels::OUTSIDE;
            }
        }
        if let Detail::Relief { heights, .. } = &mut detail {
            // As with texture, bumps the outline cuts down to specks are
            // shaved, measured within the subject alone.
            for (h, _) in heights.iter_mut().zip(cut).filter(|(_, k)| !**k) {
                *h = 0;
            }
            texture::level_within(heights, Some(cut), plan.width, plan.height, plan.depth, area_px(SMALL_REGION_MM2), false);
            for (p, &h) in heights.iter().enumerate() {
                plan.stacks[p * plan.depth + usize::from(h)..(p + 1) * plan.depth].fill(EMPTY);
            }
        }
    }
    if texture.is_some() || kept.is_some() {
        // A printed layer cuts through textured stacks at a different depth
        // in each band of height, and an outline cuts through regions; both
        // leave slivers. They print as specks, so they join what is around
        // them, as the level plan's small regions already have. A cutout is
        // cut first, so nothing joins what is cut away.
        plan.absorb_small_regions(&model, area_px(SMALL_REGION_MM2), &limits);
    }
    let mut parts = match (&kept, &cut) {
        (Some(kept), Some(cut)) => {
            // The border rings the whole subject, not a hole in it; where
            // its nearest part of the subject went with a hole, it follows
            // the subject beside the hole instead.
            let mut ring = cutout::border(kept, plan.width, plan.height, rules.border_px);
            if let Some(hole) = &hole {
                for &[x, y] in &hole.pixels {
                    ring[y as usize * plan.width + x as usize] = None;
                }
                cutout::repoint(&mut ring, cut, plan.width, plan.height);
            }
            // A border's rise is counted from what every column has: a flat
            // print's color layers, nothing in relief.
            let floor = match settings.mode {
                Mode::Flat => config.color_layers,
                Mode::Relief | Mode::RearLit => 0,
            };
            let shape = cutout::BorderShape { height: settings.border_height, rise: settings.border_rise, floor };
            cutout::build_border(&mut plan, &ring, border_filament as u8, &shape);
            let parts = cutout::parts(cut, &ring);
            if let Detail::Relief { ramp_of, heights, .. } = &mut detail {
                // Only the subject is on a ramp; the border stands as it was
                // built and nothing stands where the print is cut.
                for (p, part) in parts.iter().enumerate() {
                    if *part != Part::Kept {
                        ramp_of[p] = NO_RAMP;
                    }
                    let column = &plan.stacks[p * plan.depth..(p + 1) * plan.depth];
                    heights[p] = column.iter().take_while(|&&f| f != EMPTY).count() as u8;
                }
            }
            Some(parts)
        }
        _ => None,
    };
    let mut hang = hole;
    if matches!(settings.hang, Hang::Loop | Hang::Tab)
        && let (Some(parts), Some(kept), Some(cut)) = (&mut parts, &kept, &mut cut)
    {
        let printed: Vec<bool> = parts.iter().map(|&p| p != Part::Discarded).collect();
        let (width, height) = (size.width_px, size.height_px);
        let placed = match settings.hang {
            Hang::Tab => cutout::place_tab(
                &printed,
                kept,
                width,
                height,
                hang_at,
                px(settings.hole_mm),
                px(settings.tab_wall_mm),
                px(settings.tab_blend_mm),
                px(cutout::TAB_CLEAR_MM),
            ),
            _ => cutout::place_loop(&printed, kept, width, height, hang_at, px(settings.hole_mm), px(settings.loop_width_mm)),
        }
        .ok_or_else(nothing_left)?;
        // The print grows to hold the loop or tab, with a pixel clear round it so
        // that the smoothed outline can curve there.
        let low = |axis: usize| placed.pixels.iter().map(|p| p[axis]).min().unwrap_or(1);
        let high = |axis: usize| placed.pixels.iter().map(|p| p[axis]).max().unwrap_or(0);
        let grown = [
            (1 - low(0)).max(0) as usize,
            (1 - low(1)).max(0) as usize,
            (high(0) + 2 - width as isize).max(0) as usize,
            (high(1) + 2 - height as isize).max(0) as usize,
        ];
        if grown != [0; 4] {
            plan.stacks = pad(&plan.stacks, width, height, plan.depth, grown, EMPTY);
            plan.target = pad(&plan.target, width, height, 1, grown, [0.0; 3]);
            *parts = pad(parts, width, height, 1, grown, Part::Discarded);
            *cut = pad(cut, width, height, 1, grown, false);
            source = LinearImage { pixels: pad(&source.pixels, width, height, 1, grown, proof::PAPER), ..source };
            if let Some(rise) = &mut texture {
                *rise = pad(rise, width, height, 1, grown, 0);
            }
            if let Some(levels) = &mut level_map {
                levels.labels = pad(&levels.labels, width, height, 1, grown, levels::OUTSIDE);
            }
            if let Detail::Relief { ramp_of, heights, .. } = &mut detail {
                *ramp_of = pad(ramp_of, width, height, 1, grown, NO_RAMP);
                *heights = pad(heights, width, height, 1, grown, 0);
            }
            size.width_px += grown[0] + grown[2];
            size.height_px += grown[1] + grown[3];
            (plan.width, plan.height) = (size.width_px, size.height_px);
            (source.width, source.height) = (size.width_px, size.height_px);
            if size.width_mm() > printer.bed_mm[0] || size.height_mm() > printer.bed_mm[1] {
                return Err(Error::InvalidPrint(format!(
                    "with its loop or tab the print is {:.0} x {:.0} mm, more than the {} bed holds",
                    size.width_mm(),
                    size.height_mm(),
                    printer.name
                )));
            }
        }
        let placed = placed.moved_by(grown[0], grown[1]);
        for &[x, y] in &placed.pixels {
            parts[y as usize * size.width_px + x as usize] = Part::Loop;
        }
        if placed.kind == Hang::Tab {
            // The tab's hole goes through the tab and the border under it,
            // and keeps clear of the subject.
            for p in 0..parts.len() {
                let (x, y) = ((p % size.width_px) as f64, (p / size.width_px) as f64);
                if (x - placed.centre[0]).hypot(y - placed.centre[1]) <= placed.hole_px / 2.0 {
                    debug_assert!(parts[p] != Part::Kept, "a tab's hole keeps clear of the subject");
                    parts[p] = Part::Discarded;
                    cut[p] = false;
                    plan.stacks[p * plan.depth..(p + 1) * plan.depth].fill(EMPTY);
                    if let Detail::Relief { ramp_of, heights, .. } = &mut detail {
                        (ramp_of[p], heights[p]) = (NO_RAMP, 0);
                    }
                }
            }
        }
        // Of the border's filament where there is a border, so that the
        // loop or tab and the border are one, and otherwise of the base's.
        let filament = if rules.border_px > 0.0 { border_filament } else { settings.base };
        let layers_for = |mm: f64| ((mm - config.base_thickness_mm) / config.layer_height_mm - 1e-9).ceil().max(0.0) as usize;
        // A ring stands at least its own least height. A tab stands no
        // higher than the piece it is part of, unless asked to: on a border
        // it takes one plain height from the border, which climbs to it if
        // it is raised; with no border it climbs from the subject as a
        // ring does, from the subject's own height.
        let tab_least = settings.tab_least_mm.map_or(0, layers_for);
        let layers = match placed.kind {
            Hang::Tab if rules.border_px > 0.0 => cutout::build_tab(&mut plan, parts, filament as u8, tab_least),
            Hang::Tab => cutout::build_loop(&mut plan, parts, filament as u8, tab_least),
            _ => cutout::build_loop(&mut plan, parts, filament as u8, layers_for(cutout::LOOP_MIN_HEIGHT_MM)),
        };
        if let Detail::Relief { heights, .. } = &mut detail {
            for (p, _) in parts.iter().enumerate().filter(|&(_, &part)| matches!(part, Part::Loop | Part::Border)) {
                heights[p] = plan.stacks[p * plan.depth..(p + 1) * plan.depth].iter().take_while(|&&f| f != EMPTY).count() as u8;
            }
        }
        hang = Some(Hanging { layers, ..placed });
    }
    reached(watch, Stage::Measuring)?;
    let stats = match &cut {
        Some(cut) => plan::stats_within(&plan, &model, &source, area_px(SMALL_REGION_MM2), cut),
        None => plan::stats(&plan, &model, &source, area_px(SMALL_REGION_MM2)),
    };
    // Levels at one height have no cliff between them to smooth.
    let standing: Option<Vec<usize>> = level_map
        .as_ref()
        .map(|levels| levels.labels.iter().map(|&l| levels.layers.get(usize::from(l)).copied().unwrap_or(0)).collect());
    let outline = (settings.smooth_outline && (parts.is_some() || standing.is_some())).then(|| {
        let mut outline = cutout::smooth_edges(parts.as_deref(), standing.as_deref(), size.width_px, size.height_px);
        if let (Some(hang), Some(parts)) = (&hang, &parts) {
            hang.round_outline(&mut outline, parts);
        }
        outline
    });
    let mut planned = Planned {
        size,
        config,
        first_layer_mm: settings.first_layer_mm,
        base: settings.base,
        source,
        plan,
        model,
        stats,
        detail,
        texture,
        levels: level_map,
        outline,
        cutout: parts,
        hang,
        sets,
        print_set: shared,
        printer: printer.clone(),
        schedule: None,
    };
    match Schedule::plan(&swaps::used(&planned.volume()), printer.filaments) {
        Ok(schedule) => planned.schedule = Some(schedule),
        // A plain print of more filaments than the printer holds is still
        // planned, to be looked at; one made for changing filaments has to
        // be printable.
        Err(crowded) if own_sets => return Err(Error::InvalidPrint(crowded_words(&crowded, filaments, settings))),
        Err(_) => {}
    }
    Ok(planned)
}

/// What a level is called in a message: its name, or its place among the
/// levels, the ground being 0.
fn level_name(levels: &[Level], level: usize) -> String {
    match level.checked_sub(1).and_then(|i| levels.get(i)) {
        None => "the ground".to_string(),
        Some(named) if !named.name.is_empty() => named.name.clone(),
        Some(_) => format!("level {level}"),
    }
}

/// A sentence saying which layer needs more filaments than the printer
/// holds, and which.
pub fn crowded_words(crowded: &Crowded, filaments: &[Filament], settings: &Settings) -> String {
    let names: Vec<&str> = crowded.filaments.iter().filter_map(|&f| filaments.get(usize::from(f))).map(|f| f.name.as_str()).collect();
    let at = match crowded.layer {
        None => "The base".to_string(),
        Some(layer) => format!("The layer {:.2} mm up", settings.base_thickness_mm + layer as f64 * settings.layer_height_mm),
    };
    format!(
        "{at} needs {} filaments at once ({}) and the {} holds {}",
        crowded.filaments.len(),
        names.join(", "),
        settings.printer.name,
        settings.printer.filaments
    )
}

/// How much less light a level's darkest tone must reflect than the
/// print's, as a share of it, for the level's to be what is taken for
/// black: the same black filament on another slab differs by less.
const SAME_BLACK: f64 = 0.9;

/// What planning each filament set of a print on levels needs.
struct SetsJob<'a> {
    /// The picture at the print's size.
    source: &'a LinearImage,
    /// The level each pixel stands on.
    labels: &'a [u8],
    filaments: &'a [Filament],
    settings: &'a Settings,
    /// How many of the filaments are the print's own.
    shared: usize,
    config: &'a StackConfig,
    params: &'a EstimateParams,
    bands: &'a [Band],
    slabs: &'a Slabs,
    options: &'a PlanOptions,
}

struct SetsPlanned {
    plan: Plan,
    model: StackModel,
    detail: Detail,
    sets: Vec<SetUse>,
}

/// Plans a print whose levels have filaments of their own: the print's own
/// set over the ground and the levels without, and each other level with
/// its set on its slab, every one from the picture with the rest of it
/// filled in with its own mean color, as a cutout is planned, so that each
/// set's tones are fitted to its own part. Each is planned against its own
/// black, the least its own filaments reflect where they lie, as it would
/// be printed alone, so that choosing other filaments for one part leaves
/// the plan of the rest as it was. The picture of the whole print, and what
/// the plan says of lightness, is seen against one black: that of the set
/// that prints the darkest tone.
fn plan_sets(job: &SetsJob, watch: Watch) -> Result<SetsPlanned, Error> {
    let SetsJob { source, labels, filaments, settings, config, params, bands, slabs, .. } = *job;
    let depth = config.color_layers;
    let on_base = StackModel::new(filaments, settings.base, config, params);
    let print: Vec<usize> = (0..job.shared).collect();
    struct Group<'a> {
        /// The level it is the set of; 0 for the print's own.
        level: usize,
        allowed: &'a [usize],
        base: usize,
        cover: &'a [usize],
        /// What its colors lie on reflects.
        under: [f64; 3],
    }
    let mut groups = vec![Group { level: 0, allowed: &print, base: settings.base, cover: &settings.cover, under: on_base.base_reflectance() }];
    for (i, level) in settings.levels.iter().enumerate() {
        if let Some(own) = &level.filaments {
            let under = on_base.under(&slabs.under[i + 1]);
            groups.push(Group { level: i + 1, allowed: &own.filaments, base: own.base, cover: &own.cover, under });
        }
    }
    // Seen together, the sets are shown against one black: that of
    // whichever prints the darkest tone, the print's own unless a level's
    // is clearly darker. (The least any of them reflects in any one channel
    // would let a saturated filament of one set, dark in one channel only,
    // turn another set's black to gray.)
    let mut darkest = &groups[0];
    for group in &groups[1..] {
        let tone = |g: &Group| on_base.darkest_tone(g.allowed, g.under, depth);
        if tone(group) < SAME_BLACK * tone(darkest) {
            darkest = group;
        }
    }
    let model = on_base.with_black_level(on_base.darkest(darkest.allowed, darkest.under, depth));
    let group_of = |label: u8| groups.iter().position(|g| g.level > 0 && g.level == usize::from(label)).unwrap_or(0);
    let lightness = |reflectance: [f64; 3]| linear_to_oklab(as_viewed(reflectance, model.black_level()))[0];

    let mut whole: Option<Plan> = None;
    let mut detail = None;
    let mut sets = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        let region: Vec<bool> = labels.iter().map(|&l| l != levels::OUTSIDE && group_of(l) == g).collect();
        let any = region.contains(&true);
        let spec = SetSpec { allowed: group.allowed, base: group.base, order: None, covered: group.cover };
        let seen = model.standing_on(group.under);
        let on = seen.with_black_level(on_base.darkest(group.allowed, group.under, depth));
        let (palette, slab_order) = match settings.order {
            Order::Free => (Palette::build_on(filaments, on, config, &spec)?, None),
            Order::Slabs => {
                let colors: Vec<Lab> =
                    source.pixels.iter().zip(&region).filter(|(_, r)| **r || !any).map(|(&p, _)| linear_to_oklab(p)).collect();
                let stride = (colors.len() / ORDER_SEARCH_SAMPLES).max(1);
                let sample: Vec<Lab> = colors.into_iter().step_by(stride).collect();
                let (palette, order) = Palette::build_best_ordered_on(filaments, on, config, &spec, &sample)?;
                (palette, Some(order))
            }
        };
        // How dark and how light the set's colors are in the whole print.
        let range = (0..palette.len()).map(|c| linear_to_oklab(seen.color(palette.recipe(c)))[0]).fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], l| [low.min(l), high.max(l)]);
        if g == 0 {
            detail = Some(Detail::Flat { colors: palette.len(), lightness: range, slab_order: slab_order.clone() });
        } else {
            let (level, band) = (group.level, &bands[group.level]);
            let from = slabs.from[level];
            let stands_on = match from.checked_sub(1) {
                Some(below) => Some(usize::from(slabs.under[level][below])),
                None => Some(settings.base),
            }
            .filter(|&f| f != group.base);
            let whole_base = filaments[group.base].optics(params).layer(config.base_thickness_mm).over([config.backing_reflectance; 3]);
            sets.push(SetUse {
                level,
                filaments: group.allowed.to_vec(),
                base: group.base,
                colors: palette.len(),
                lightness: range,
                slab_order,
                slab_layers: band.rise - from,
                stands_on,
                slab_lightness: lightness(group.under),
                base_lightness: lightness(whole_base),
            });
        }
        // A level nothing stands on has nothing to plan.
        if !any && g > 0 {
            continue;
        }
        let picture = if any { cutout::fill_outside(source, &region) } else { source.clone() };
        let plan = plan::plan_watched(&picture, &palette, job.options, watch)?;
        match &mut whole {
            None => whole = Some(plan),
            Some(whole) => {
                for p in (0..region.len()).filter(|&p| region[p]) {
                    whole.stacks[p * depth..(p + 1) * depth].copy_from_slice(&plan.stacks[p * depth..(p + 1) * depth]);
                    whole.target[p] = plan.target[p];
                }
            }
        }
    }
    let (Some(plan), Some(detail)) = (whole, detail) else { unreachable!("the print's own set is always planned") };
    Ok(SetsPlanned { plan, model, detail, sets })
}

/// `values`, `width` by `height` pixels of `chunk` values each, with
/// `fill` added round them: `[left, top, right, bottom]` pixels.
fn pad<T: Clone>(values: &[T], width: usize, height: usize, chunk: usize, [left, top, right, bottom]: [usize; 4], fill: T) -> Vec<T> {
    let wide = left + width + right;
    let mut out = vec![fill; wide * (top + height + bottom) * chunk];
    for y in 0..height {
        let to = ((top + y) * wide + left) * chunk;
        out[to..to + width * chunk].clone_from_slice(&values[y * width * chunk..(y + 1) * width * chunk]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::srgb8_to_linear;
    use crate::export::write_3mf_with;

    /// The text of one file inside a 3MF.
    fn entry(threemf: &[u8], path: &str) -> String {
        use std::io::Read;
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(threemf)).unwrap();
        let mut text = String::new();
        archive.by_name(path).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    /// What a slicer prints a 3MF from: its model, and which tool prints
    /// each part of it.
    fn printed(threemf: &[u8]) -> [String; 2] {
        ["3D/3dmodel.model", "Metadata/model_settings.config"].map(|path| entry(threemf, path))
    }
    use crate::export::write_3mf;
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
            readings: Vec::new(),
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
        // What is left unset follows the mode, and what is set stays.
        assert_eq!((settings.smoothness_in_force(), settings.min_region_in_force()), (4.0, 4.0));
        let flat = Settings::default();
        assert_eq!((flat.smoothness_in_force(), flat.min_region_in_force()), (1.0, 1.0));
        assert_eq!(Settings { smoothness: Some(0.25), ..settings.clone() }.smoothness_in_force(), 0.25);
        assert_eq!((flat.pixel_in_force(), Settings { pixel_mm: Some(0.2), ..flat }.pixel_in_force()), (0.4, 0.2));
        assert_eq!(Settings::default().stack_config(), StackConfig::default());
        // Texture is shaped unless asked otherwise with a pixel's blur,
        // whatever the pixel's size, every layer, and steep parts as cliffs
        // on the picture's edges.
        let textured = Settings { texture_mm: 1.2, ..Settings::default() };
        assert_eq!(textured.texture_shaping(0.4), Shaping { steep: Steep::Edge, ..Shaping::plain(15, 7) });
        // A file saved before steep parts could be chosen takes the default
        // too: it was saved with no choice made.
        let older: Settings = serde_json::from_str(r#"{"texture_mm": 1.2, "texture_smoothing_mm": null, "texture_step_layers": 1}"#).unwrap();
        assert_eq!(older.texture_steep, Steep::Edge);
        let chosen: Settings = serde_json::from_str(r#"{"texture_mm": 1.2, "texture_steep": "slope"}"#).unwrap();
        assert_eq!(chosen.texture_steep, Steep::Slope);
        assert_eq!(textured.texture_shaping(0.25).blur_px, texture::BLUR_PX);
        assert_eq!((textured.texture_smoothing_in_force(0.4), textured.texture_smoothing_in_force(0.25)), (0.4, 0.25));
        let smoothed = Settings { texture_smoothing_mm: Some(1.2), texture_step_layers: 5, ..textured };
        assert_eq!((smoothed.texture_shaping(0.4).blur_px, smoothed.texture_smoothing_in_force(0.25)), (3.0, 1.2));
        assert_eq!(smoothed.texture_shaping(0.4).top_layers(), 15);
    }

    #[test]
    fn settings_survive_being_saved() {
        let settings = Settings {
            crop: Some([0.1, 0.2, 0.8, 0.9]),
            pixel_mm: Some(0.2),
            cover: vec![1],
            order: Order::Slabs,
            smoothness: Some(0.25),
            texture_smoothing_mm: Some(0.8),
            texture_step_layers: 5,
            texture_steep: Steep::Cliff,
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }

    #[test]
    fn the_first_layer_and_base_follow_the_nozzle_until_the_user_sets_them() {
        let fine = Printer { nozzle_mm: 0.2, ..SNAPMAKER_U1 };
        assert_eq!((SNAPMAKER_U1.first_layer_mm(), fine.first_layer_mm()), (0.2, 0.1));
        assert_eq!((usual_base_mm(0.2, 0.08), usual_base_mm(0.1, 0.08), usual_base_mm(0.3, 0.08)), (1.0, 0.98, 1.02));
        assert_eq!(Settings::for_printer(SNAPMAKER_U1), Settings::default());
        let at_fine = Settings::for_printer(fine.clone());
        assert_eq!((at_fine.first_layer_mm, at_fine.base_thickness_mm), (0.1, 0.98));
        assert!(base_fits_layers(at_fine.base_thickness_mm, at_fine.first_layer_mm, at_fine.layer_height_mm));

        // Changing the nozzle moves them, there and back.
        let mut settings = Settings::default();
        settings.set_printer(fine.clone());
        assert_eq!(settings, at_fine);
        assert_eq!(layer_warning(&settings), None);
        settings.set_printer(SNAPMAKER_U1);
        assert_eq!(settings, Settings::default());
        // Ones the user set stay, and a first layer the nozzle cannot lay is warned of.
        settings.base_thickness_mm = 0.6;
        settings.set_printer(fine);
        assert_eq!((settings.first_layer_mm, settings.base_thickness_mm), (0.2, 0.6));
        let warning = layer_warning(&settings).unwrap();
        assert!(warning.starts_with("The first layer (0.2 mm) is taller than a 0.2 mm nozzle") && warning.ends_with("is 0.1 mm"), "{warning}");
        assert_eq!(layer_warning(&Settings::default()), None);
    }

    #[test]
    fn smoothing_is_as_strong_on_the_print_whatever_the_pixel() {
        let at = |pixel_mm| Settings { pixel_mm, smoothness: Some(1.5), ..Settings::default() }.smoothness_per_pixel();
        assert_eq!((at(None), at(Some(0.4)), at(Some(0.2)), at(Some(0.8))), (1.5, 1.5, 3.0, 0.75));
        let fine = Settings::for_printer(Printer { nozzle_mm: 0.2, ..SNAPMAKER_U1 });
        assert_eq!((fine.smoothness_in_force(), fine.smoothness_per_pixel()), (1.0, 2.0));
    }

    #[test]
    fn settings_carry_their_printer_and_older_ones_mean_the_u1() {
        // A file from before printers could be chosen was planned on the U1.
        let older: Settings = serde_json::from_str(r#"{"width_mm": 100.0}"#).unwrap();
        assert_eq!(older.printer, SNAPMAKER_U1);
        let x1c = crate::printer::template("x1c").unwrap().printer.clone();
        let fine = Settings { printer: Printer { nozzle_mm: 0.2, ..x1c }, ..Settings::default() };
        let json = serde_json::to_string(&fine).unwrap();
        assert!(json.contains(r#""printer":{"name":"Bambu Lab X1C with one AMS","kind":"fed_nozzle""#), "{json}");
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), fine);
        assert_eq!(fine.pixel_in_force(), 0.2);
    }

    #[test]
    fn the_printer_sets_the_pixel_and_the_bed() {
        let (image, filaments) = (image(120, 90), filaments());
        let on = |printer: Printer| run(&image, &Maps::default(), &filaments, &Settings { printer, ..small() });
        // A 0.8 mm nozzle prints pixels twice the size, half as many.
        let coarse = on(Printer { nozzle_mm: 0.8, ..SNAPMAKER_U1 }).unwrap();
        assert_eq!((coarse.size.width_px, coarse.size.height_px, coarse.size.pixel_mm), (20, 15, 0.8));
        // A print wider than the bed is refused, naming the printer.
        let error = on(Printer { name: "Small".into(), bed_mm: [10.0, 10.0], ..SNAPMAKER_U1 }).unwrap_err().to_string();
        assert!(error.contains("Small bed"), "{error}");
        assert!(on(Printer { filaments: 0, ..SNAPMAKER_U1 }).is_err());
    }

    #[test]
    fn a_flat_job_is_the_flat_planner_at_print_size() {
        let (image, filaments) = (image(120, 90), filaments());
        let planned = run(&image, &Maps::default(), &filaments, &small()).unwrap();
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
        let planned = run(&image, &Maps::default(), &filaments, &settings).unwrap();
        // Half as wide, so at the same printed width it is twice as tall.
        assert_eq!((planned.size.width_px, planned.size.height_px), (40, 60));
        assert_eq!(planned.source, image.crop([60, 0, 120, 90]).resize(40, 60));

        for crop in [[0.5, 0.0, 0.5, 1.0], [0.0, 0.0, 1.2, 1.0], [0.0, 0.6, 1.0, 0.4]] {
            let settings = Settings { crop: Some(crop), ..small() };
            assert!(run(&image, &Maps::default(), &filaments, &settings).is_err(), "{crop:?}");
        }
    }

    #[test]
    fn a_relief_job_reports_its_ramps_and_heights() {
        let (image, filaments) = (image(60, 45), filaments());
        let settings = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..small() };
        let planned = run(&image, &Maps::default(), &filaments, &settings).unwrap();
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

    /// Far on the left, rising to near on the right.
    fn slope(width: usize, height: usize) -> Maps {
        let nearness = (0..width * height).map(|i| (i % width) as f32).collect();
        Maps { depth: Some(DepthMap::new(width, height, nearness).unwrap()), ..Maps::default() }
    }

    #[test]
    fn texture_raises_the_base_and_keeps_the_colors() {
        let (image, filaments) = (image(120, 90), filaments());
        let level = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        assert!(level.texture.is_none() && level.shaded().is_none());

        // Half the size of the image: a map need only show the same view.
        let settings = Settings { texture_mm: 0.48, ..small() };
        let textured = run(&image, &slope(60, 45), &filaments, &settings).unwrap();
        let rise = textured.texture.as_ref().unwrap();
        assert_eq!((rise[0], rise[39]), (0, 6));
        assert_eq!(textured.plan.depth, 5 + 6);
        // Every column is its rise and five layers of color tall.
        for (p, &h) in rise.iter().enumerate() {
            let column = &textured.plan.stacks[p * 11..(p + 1) * 11];
            assert_eq!(column.iter().filter(|&&f| f != EMPTY).count(), usize::from(h) + 5);
        }
        assert!((textured.stats.vs_source.mean - level.stats.vs_source.mean).abs() < 0.5);
        assert_eq!(textured.stats.layers.len(), 11);
        assert_eq!(textured.volume().layers.len(), 12);
        assert_eq!(textured.config, level.config);
        assert!(textured.shaded().is_some());

        // Joining slivers to what is around them leaves fewer small regions
        // than cutting the level plan's stacks at each height does.
        let cut = texture::raise(&level.plan, rise, 0);
        assert!(textured.stats.small_regions() <= plan::stats(&cut, &level.model, &level.source, 7).small_regions());
    }

    #[test]
    fn tall_texture_with_cliffs_leaves_fewer_slivers() {
        // A near thing on the right of a far one, the step between them a
        // few pixels soft, as a depth model gives it; 3 mm of texture.
        let (image, filaments) = (image(120, 90), filaments());
        let nearness = (0..120 * 90).map(|i| 1.0 / (1.0 + (-((i % 120) as f32 - 60.0) / 3.0).exp())).collect();
        let maps = Maps { depth: Some(DepthMap::new(120, 90, nearness).unwrap()), ..Maps::default() };
        let plan = |steep: Steep| {
            let settings = Settings { texture_mm: 3.0, texture_steep: steep, ..small() };
            run(&image, &maps, &filaments, &settings).unwrap()
        };
        let (slope, cliff, edge) = (plan(Steep::Slope), plan(Steep::Cliff), plan(Steep::Edge));
        assert!(cliff.stats.small_regions() < slope.stats.small_regions(), "{} {}", cliff.stats.small_regions(), slope.stats.small_regions());
        assert!(edge.stats.small_regions() < slope.stats.small_regions());
        // As a cliff, the step is one step in each row.
        let rise = cliff.texture.as_ref().unwrap();
        for row in rise.chunks(40) {
            assert_eq!(row.windows(2).filter(|w| w[0].abs_diff(w[1]) >= STEP_MEASURED_LAYERS).count(), 1, "{row:?}");
        }
        let edges = cliff.step_edges().unwrap();
        assert_eq!(edges.steps, 30);
        assert!(run(&image, &Maps::default(), &filaments, &small()).unwrap().step_edges().is_none());
    }

    #[test]
    fn a_textured_cutout_spans_its_own_relief_and_its_border_has_no_notch() {
        // The subject rises from left to right in front of a far
        // background, and along part of its top edge the depth model's
        // edge falls short: its outermost two printed rows there carry the
        // background's depth.
        let (image, filaments) = (image(120, 90), filaments());
        let nearness = (0..120 * 90)
            .map(|i| {
                let (x, y) = (i % 120, i / 120);
                let subject = (30..90).contains(&x) && (18..72).contains(&y);
                let short = (40..80).contains(&x) && y < 24;
                if subject && !short { 1.0 + x as f32 / 60.0 } else { 0.0 }
            })
            .collect();
        let maps = with_subject(Maps { depth: Some(DepthMap::new(120, 90, nearness).unwrap()), ..Maps::default() });
        let settings = Settings { texture_mm: 1.2, border_mm: 0.8, ..cut() };
        for fitted in [false, true] {
            let planned = run(&image, &maps, &filaments, &Settings { fit_to_subject: fitted, ..settings.clone() }).unwrap();
            let (rise, parts) = (planned.texture.as_ref().unwrap(), planned.cutout.as_ref().unwrap());
            // The subject's own lowest point stands on the base, its highest
            // at the asked height: nothing lies under everything.
            let subject: Vec<u8> = rise.iter().zip(parts).filter(|&(_, &p)| p == Part::Kept).map(|(&h, _)| h).collect();
            assert_eq!((subject.iter().min(), subject.iter().max()), (Some(&0), Some(&15)), "fitted: {fitted}");
            if fitted {
                // Sized by the subject the print is finer, and the strip
                // more pixels deep than the rim that is continued.
                continue;
            }
            // Along the top the border stands as the subject a few pixels
            // in does, and climbs with it a layer or two a pixel: no notch.
            let width = planned.size.width_px;
            let height = |p: usize| planned.plan.stacks[p * planned.plan.depth..(p + 1) * planned.plan.depth].iter().filter(|&&f| f != EMPTY).count();
            let top = (0..planned.size.height_px).find(|&y| (0..width).any(|x| parts[y * width + x] == Part::Kept)).unwrap();
            let columns: Vec<usize> = (0..width).filter(|&x| parts[top * width + x] == Part::Kept).collect();
            let border: Vec<usize> = columns.iter().map(|&x| height((top - 1) * width + x)).collect();
            let inside: Vec<usize> = columns.iter().map(|&x| height((top + 3) * width + x)).collect();
            assert!(border.len() > 15, "{border:?}");
            assert!(border.windows(2).all(|w| w[0].abs_diff(w[1]) <= 2), "{border:?}");
            assert!(border.iter().zip(&inside).all(|(b, i)| b.abs_diff(*i) <= 2), "{border:?} {inside:?}");
            // The piece stands on its base, five color layers and 15 of
            // texture.
            assert!((planned.total_height_mm().unwrap() - (1.0 + 20.0 * 0.08)).abs() < 1e-9);
        }
        // Level all round, at half the subject's highest rise over its five
        // color layers.
        let level = Settings { border_height: BorderHeight::Level, border_rise: 0.5, ..settings };
        let planned = run(&image, &maps, &filaments, &level).unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let heights: Vec<usize> = (0..parts.len()).filter(|&p| parts[p] == Part::Border).map(|p| planned.column_height(p)).collect();
        assert!(!heights.is_empty() && heights.iter().all(|&h| h == 5 + 8), "{heights:?}");
    }

    /// The test image with its right half in shade a quarter as bright,
    /// and the picture of that light.
    fn shaded(width: usize, height: usize) -> (LinearImage, LinearImage) {
        let mut photo = image(width, height);
        let mut light = LinearImage { width, height, pixels: vec![[0.8; 3]; width * height] };
        for i in (0..width * height).filter(|i| i % width >= width / 2) {
            photo.pixels[i] = photo.pixels[i].map(|v| v * 0.25);
            light.pixels[i] = [0.2; 3];
        }
        (photo, light)
    }

    #[test]
    fn less_shading_kept_lifts_the_shade_before_planning() {
        let (photo, light) = shaded(120, 90);
        let filaments = filaments();
        let maps = Maps { shading: Some(light), ..Maps::default() };
        let as_it_is = run(&photo, &maps, &filaments, &small()).unwrap();
        // A shading map with all of the shading kept changes nothing.
        assert_eq!(as_it_is.source, run(&photo, &Maps::default(), &filaments, &small()).unwrap().source);
        let even = run(&photo, &maps, &filaments, &Settings { shading_kept: 0.0, ..small() }).unwrap();
        let (width, row) = (even.source.width, 10 * even.source.width);
        let (lit, shade) = (row + width / 8, row + width * 7 / 8);
        assert_eq!(even.source.pixels[lit], as_it_is.source.pixels[lit]);
        assert!(even.source.pixels[shade][1] > 3.5 * as_it_is.source.pixels[shade][1]);
        // The plan follows: the shaded half is no longer the darkest stacks.
        assert_ne!(even.plan.stacks, as_it_is.plan.stacks);
        // Asked for with no map of the light, it is refused, and so is a
        // map of another view.
        let less = Settings { shading_kept: 0.5, ..small() };
        assert!(run(&photo, &Maps::default(), &filaments, &less).is_err());
        let square = Maps { shading: Some(shaded(50, 50).1), ..Maps::default() };
        assert!(run(&photo, &square, &filaments, &less).is_err());
        assert!(run(&photo, &maps, &filaments, &Settings { shading_kept: 1.5, ..small() }).is_err());
    }

    #[test]
    fn a_subject_mask_keeps_the_lifted_shade_to_the_subject() {
        let (photo, light) = shaded(120, 90);
        let filaments = filaments();
        // The subject is the lower half of the picture.
        let lower = SubjectMask::new(120, 90, (0..120 * 90).map(|i| if i / 120 >= 45 { 1.0 } else { 0.0 }).collect()).unwrap();
        let maps = Maps { shading: Some(light), keep: Some(lower), ..Maps::default() };
        let plain = run(&photo, &Maps::default(), &filaments, &small()).unwrap().source;
        let even = Settings { shading_kept: 0.0, ..small() };
        let kept_to_subject = run(&photo, &maps, &filaments, &even).unwrap().source;
        let everywhere = run(&photo, &maps, &filaments, &Settings { shade_everywhere: true, ..even }).unwrap().source;
        let (width, height) = (plain.width, plain.height);
        let (sky, subject) = (2 * width + width * 7 / 8, (height - 3) * width + width * 7 / 8);
        assert_eq!(kept_to_subject.pixels[sky], plain.pixels[sky]);
        assert!(kept_to_subject.pixels[subject][1] > 3.5 * plain.pixels[subject][1]);
        assert!(everywhere.pixels[sky][1] > 3.5 * plain.pixels[sky][1]);
    }

    #[test]
    fn a_crop_takes_its_part_of_the_shading_map() {
        // Cropped to its shaded right half, the print is lifted all over,
        // by the light of that half of the map.
        let (photo, light) = shaded(120, 90);
        let filaments = filaments();
        let maps = Maps { shading: Some(light), ..Maps::default() };
        let right = Settings { crop: Some([0.5, 0.0, 1.0, 1.0]), ..small() };
        let plain = run(&photo, &maps, &filaments, &right).unwrap().source;
        let even = run(&photo, &maps, &filaments, &Settings { shading_kept: 0.0, ..right }).unwrap().source;
        assert!(even.pixels.iter().zip(&plain.pixels).all(|(e, p)| e[1] > 3.5 * p[1]));
    }

    #[test]
    fn a_crop_takes_its_part_of_the_depth_map() {
        let (image, filaments) = (image(120, 90), filaments());
        let settings = Settings { texture_mm: 0.32, crop: Some([0.5, 0.0, 1.0, 1.0]), ..small() };
        let planned = run(&image, &slope(120, 90), &filaments, &settings).unwrap();
        // The crop's own farthest point is level and its nearest stands full height.
        let rise = planned.texture.unwrap();
        assert_eq!(rise.len(), 40 * 60);
        assert_eq!((rise[0], rise[39]), (0, 4));
    }

    #[test]
    fn texture_that_cannot_be_made_is_refused() {
        let (image, filaments) = (image(60, 45), filaments());
        let textured = Settings { texture_mm: 0.4, ..small() };
        let refused = |maps: &Maps, settings: &Settings| run(&image, maps, &filaments, settings).is_err();
        assert!(refused(&Maps::default(), &textured), "no depth map");
        assert!(refused(&slope(60, 60), &textured), "a map of another shape");
        assert!(refused(&slope(60, 45), &Settings { mode: Mode::Relief, ..textured.clone() }));
        assert!(refused(&slope(60, 45), &Settings { texture_mm: 30.0, ..textured.clone() }), "too tall");
        assert!(!refused(&slope(60, 45), &textured));
        // A depth map with no texture asked for changes nothing.
        let level = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        assert_eq!(run(&image, &slope(60, 45), &filaments, &small()).unwrap().plan, level.plan);
    }

    /// A subject filling the middle of a 120 x 90 image, from columns 30 to
    /// 90 and rows 18 to 72: at 40 x 30 print pixels, columns 10 to 30 and
    /// rows 6 to 24.
    fn subject() -> SubjectMask {
        let keep = |i: usize| (30..90).contains(&(i % 120)) && (18..72).contains(&(i / 120));
        SubjectMask::new(120, 90, (0..120 * 90).map(|i| if keep(i) { 1.0 } else { 0.0 }).collect()).unwrap()
    }

    fn cut() -> Settings {
        Settings { cutout: true, ..small() }
    }

    fn with_subject(maps: Maps) -> Maps {
        Maps { keep: Some(subject()), ..maps }
    }

    #[test]
    fn a_cutout_prints_only_the_subject() {
        let (image, filaments) = (image(120, 90), filaments());
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &cut()).unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let at = |x: usize, y: usize| y * 40 + x;
        assert_eq!((parts[at(0, 0)], parts[at(20, 15)], parts[at(9, 15)], parts[at(10, 15)]), (Part::Discarded, Part::Kept, Part::Discarded, Part::Kept));
        assert!(!parts.contains(&Part::Border));
        let (share, pieces) = planned.cutout_summary().unwrap();
        assert_eq!(pieces, 1);
        assert!((share - 20.0 * 18.0 / 1200.0).abs() < 0.01, "{share}");

        // Nothing is printed where the subject is not, not even the base.
        let volume = planned.volume();
        assert!(volume.layers.iter().all(|layer| layer.cells[at(0, 0)] == EMPTY));
        assert_eq!(volume.layers[0].cells[at(20, 15)], 0);
        assert!(volume.layers[1..].iter().all(|layer| layer.cells[at(20, 15)] != EMPTY));
        // The pictures show paper there.
        assert_eq!((planned.predicted().pixels[at(0, 0)], planned.measured().pixels[at(0, 0)]), (proof::PAPER, proof::PAPER));
        assert_ne!(planned.predicted().pixels[at(20, 15)], proof::PAPER);

        // Color error is the subject's alone.
        let errors = planned.errors();
        let kept: Vec<bool> = parts.iter().map(|&p| p == Part::Kept).collect();
        assert!(errors.iter().zip(&kept).all(|(&e, &k)| k || e == 0.0));
        let mean = errors.iter().sum::<f32>() / kept.iter().filter(|&&k| k).count() as f32;
        assert!((planned.stats.vs_source.mean - mean).abs() < 1e-4);
        assert_eq!(planned.stats, plan::stats_within(&planned.plan, &planned.model, &planned.source, 7, &kept));
        assert!(planned.stats.layers.iter().all(|layer| layer.pixels.iter().sum::<usize>() == 360 - 4));

        // What is cut away has no say in the plan: painting it black changes nothing.
        let mut dark = image.clone();
        for (i, pixel) in dark.pixels.iter_mut().enumerate() {
            if subject().coverage[i] == 0.0 {
                *pixel = [0.0; 3];
            }
        }
        let same = run(&dark, &with_subject(Maps::default()), &filaments, &cut()).unwrap();
        assert_eq!(same.plan, planned.plan);

        // In relief too the base goes where the subject does not.
        let relief = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..cut() };
        let relief = run(&image, &with_subject(Maps::default()), &filaments, &relief).unwrap();
        assert!(relief.volume().layers.iter().all(|layer| layer.cells[at(0, 0)] == EMPTY));
        assert_eq!(relief.volume().layers[0].cells[at(20, 15)], 0);
    }

    #[test]
    fn a_border_rings_the_subject_as_tall_as_its_edge() {
        let (image, filaments) = (image(120, 90), filaments());
        let bare = run(&image, &with_subject(Maps::default()), &filaments, &cut()).unwrap();
        let bordered = Settings { border_mm: 0.8, ..cut() };
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &bordered).unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let at = |x: usize, y: usize| y * 40 + x;
        // Two pixels wide, in white: the lightest neutral filament.
        assert_eq!((parts[at(7, 15)], parts[at(8, 15)], parts[at(9, 15)]), (Part::Discarded, Part::Border, Part::Border));
        assert_eq!((parts[at(20, 3)], parts[at(20, 4)], parts[at(20, 25)], parts[at(20, 26)]), (Part::Discarded, Part::Border, Part::Border, Part::Discarded));
        assert_eq!(planned.plan.stacks[at(8, 15) * 5..at(8, 15) * 5 + 5], [1; 5]);
        // On a level cutout the border's height and rise change nothing.
        for (border_height, border_rise) in [(BorderHeight::Level, 1.0), (BorderHeight::Follow, 0.0), (BorderHeight::Level, 1.5)] {
            let shaped = Settings { border_height, border_rise, ..bordered.clone() };
            let again = run(&image, &with_subject(Maps::default()), &filaments, &shaped).unwrap();
            assert_eq!(again.plan, planned.plan);
        }
        assert_eq!(planned.total_height_mm(), None, "as tall as its base and color layers");
        let volume = planned.volume();
        assert_eq!(volume.layers[0].cells[at(8, 15)], 0, "the border stands on the base");
        // The border is no part of the image: the subject's colors and their
        // error are as they were without it.
        assert_eq!(planned.stats.vs_source, bare.stats.vs_source);
        assert_eq!(planned.errors()[at(8, 15)], 0.0);
        let black = Settings { border_filament: Some(0), ..bordered };
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &black).unwrap();
        assert_eq!(planned.plan.stacks[at(8, 15) * 5], 0);

        // On a textured print the border rises with the subject beside it.
        let textured = Settings { texture_mm: 0.48, border_mm: 0.8, ..cut() };
        let planned = run(&image, &with_subject(slope(120, 90)), &filaments, &textured).unwrap();
        let height = |p: usize| planned.plan.stacks[p * planned.plan.depth..(p + 1) * planned.plan.depth].iter().filter(|&&f| f != EMPTY).count();
        // The subject's own farthest and nearest points set the range, as a crop's would.
        let rise = planned.texture.as_ref().unwrap();
        assert_eq!((rise[at(10, 15)], rise[at(29, 15)], rise[at(0, 15)], rise[at(39, 15)]), (0, 6, 0, 0));
        for y in [10, 15, 20] {
            assert_eq!(height(at(9, y)), height(at(10, y)));
            assert_eq!(height(at(30, y)), height(at(29, y)));
            assert!(height(at(30, y)) > height(at(9, y)));
        }
    }

    #[test]
    fn a_crop_takes_its_part_of_the_subject_mask() {
        let (image, filaments) = (image(120, 90), filaments());
        // Columns 15 to 105 of the image, in which the subject runs from a
        // sixth of the way across to five sixths: print columns 7 to 33.
        let settings = Settings { crop: Some([0.125, 0.0, 0.875, 1.0]), ..cut() };
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &settings).unwrap();
        assert_eq!((planned.size.width_px, planned.size.height_px), (40, 40));
        let parts = planned.cutout.unwrap();
        let row = |y: usize| -> Vec<Part> { parts[y * 40..(y + 1) * 40].to_vec() };
        assert_eq!((row(20)[5], row(20)[8], row(20)[31], row(20)[35]), (Part::Discarded, Part::Kept, Part::Kept, Part::Discarded));
        assert!(row(3).iter().all(|&p| p == Part::Discarded));
    }

    /// Width in pixels of what a planned cutout prints, border and all.
    fn piece_width(planned: &Planned) -> usize {
        let [left, _, right, _] = planned.piece_px().unwrap();
        right - left
    }

    #[test]
    fn a_cutout_fitted_to_its_subject_is_as_wide_as_asked() {
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(Maps::default());
        // Unfitted, the subject is half the 16 mm print; fitted, the piece
        // with its border is the 16 mm.
        let bordered = Settings { border_mm: 0.8, ..cut() };
        let whole = run(&image, &maps, &filaments, &bordered).unwrap();
        assert_eq!((whole.size.width_px, piece_width(&whole)), (40, 24));
        let fitted = Settings { fit_to_subject: true, ..bordered.clone() };
        let planned = run(&image, &maps, &filaments, &fitted).unwrap();
        assert_eq!(planned.size.width_px, 40);
        assert!(piece_width(&planned).abs_diff(40) <= 2, "{}", piece_width(&planned));
        let [_, top, _, bottom] = planned.piece_px().unwrap();
        // The subject is 60 x 54 image pixels and its border a fifth of
        // its width on either side, so the piece is about as tall as wide.
        assert!((bottom - top).abs_diff(planned.size.height_px) <= 2 && (34..=42).contains(&(bottom - top)), "{top}..{bottom}");
        let (share, pieces) = planned.cutout_summary().unwrap();
        assert!(share > 0.5 && pieces == 1, "{share}");
        // At other sizes too.
        for (width_mm, border_mm) in [(30.0, 0.0), (24.0, 1.6), (60.0, 2.0)] {
            let settings = Settings { width_mm, border_mm, ..fitted.clone() };
            let planned = run(&image, &maps, &filaments, &settings).unwrap();
            let wanted = (width_mm / 0.4).round() as usize;
            assert!(piece_width(&planned).abs_diff(wanted) <= 2, "{width_mm} mm: {} px of {wanted}", piece_width(&planned));
        }

        // Within a crop that cuts the subject at its right, the piece is the
        // part of the subject in the crop, and fills the width asked for.
        let cropped = Settings { crop: Some([0.0, 0.0, 0.6, 1.0]), ..fitted.clone() };
        let planned = run(&image, &maps, &filaments, &cropped).unwrap();
        assert!(piece_width(&planned).abs_diff(40) <= 2, "{}", piece_width(&planned));
        let parts = planned.cutout.as_ref().unwrap();
        let right = planned.size.width_px - 1;
        assert_eq!(parts[planned.size.height_px / 2 * planned.size.width_px + right], Part::Kept, "cut by the crop");

        // The depth map is cropped along: the subject's farthest edge is
        // level and its nearest stands full height.
        let textured = Settings { texture_mm: 0.48, ..fitted.clone() };
        let planned = run(&image, &with_subject(slope(120, 90)), &filaments, &textured).unwrap();
        let (rise, parts) = (planned.texture.as_ref().unwrap(), planned.cutout.as_ref().unwrap());
        let row = planned.size.height_px / 2 * planned.size.width_px;
        let kept: Vec<usize> = (row..row + planned.size.width_px).filter(|&p| parts[p] == Part::Kept).collect();
        assert_eq!((rise[kept[0]], rise[*kept.last().unwrap()]), (0, 6));

        // Fitting needs a cutout, and room for the border.
        let refused = |settings: &Settings| run(&image, &maps, &filaments, settings).is_err();
        assert!(refused(&Settings { fit_to_subject: true, ..small() }));
        assert!(refused(&Settings { width_mm: 1.6, ..fitted }));
    }

    #[test]
    fn a_relief_cutout_describes_its_subject() {
        let (image, filaments) = (image(120, 90), filaments());
        let settings = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, border_mm: 0.8, ..cut() };
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &settings).unwrap();
        let Detail::Relief { ramp_of, heights, .. } = &planned.detail else { panic!("not a relief") };
        let parts = planned.cutout.as_ref().unwrap();
        for (p, part) in parts.iter().enumerate() {
            let column = &planned.plan.stacks[p * 8..(p + 1) * 8];
            assert_eq!(usize::from(heights[p]), column.iter().take_while(|&&f| f != EMPTY).count());
            assert_eq!(ramp_of[p] == NO_RAMP, *part != Part::Kept);
            if *part == Part::Discarded {
                assert_eq!(heights[p], 0);
            }
        }
        // Its ramps share the subject between them, and its heights are the subject's.
        let usage = planned.relief_use().unwrap();
        let subject = parts.iter().filter(|&&p| p == Part::Kept).count();
        assert_eq!(usage.pixels, subject);
        assert_eq!(usage.ramps.iter().map(|&(n, _)| n).sum::<usize>(), subject);
        let mean = (0..parts.len()).filter(|&p| parts[p] == Part::Kept).map(|p| f64::from(heights[p])).sum::<f64>() / subject as f64;
        assert!((usage.mean_height - mean).abs() < 1e-9 && usage.mean_height > 0.0);
        // A whole relief counts every pixel.
        let whole = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..small() };
        let whole = run(&image, &Maps::default(), &filaments, &whole).unwrap();
        assert_eq!(whole.relief_use().unwrap().pixels, 40 * 30);
        assert!(planned.relief_use().is_some() && run(&image, &Maps::default(), &filaments, &small()).unwrap().relief_use().is_none());
    }

    #[test]
    fn cutouts_that_cannot_be_made_are_refused() {
        let (image, filaments) = (image(120, 90), filaments());
        let refused = |maps: &Maps, settings: &Settings| run(&image, maps, &filaments, settings).is_err();
        let subject = with_subject(Maps::default());
        assert!(refused(&Maps::default(), &cut()), "no mask");
        let square = Maps { keep: Some(SubjectMask::new(90, 90, vec![1.0; 90 * 90]).unwrap()), ..Maps::default() };
        assert!(refused(&square, &cut()), "a mask of another shape");
        assert!(refused(&subject, &Settings { border_filament: Some(4), ..cut() }));
        assert!(refused(&subject, &Settings { border_mm: -1.0, ..cut() }));
        assert!(refused(&subject, &Settings { border_rise: -0.5, ..cut() }));
        assert!(refused(&subject, &Settings { border_rise: f64::NAN, ..cut() }));
        // A subject only a pixel wide leaves nothing to print.
        let thread = SubjectMask::new(120, 90, (0..120 * 90).map(|i| if i / 120 == 45 { 1.0 } else { 0.0 }).collect()).unwrap();
        assert!(refused(&Maps { keep: Some(thread), ..Maps::default() }, &cut()));
        assert!(!refused(&subject, &cut()));
        // A mask with no cutout asked for changes nothing.
        let whole = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        let ignored = run(&image, &subject, &filaments, &small()).unwrap();
        assert_eq!((ignored.plan, ignored.cutout), (whole.plan, None));
    }

    #[test]
    fn a_cutout_prints_a_smooth_outline_unless_told_not_to() {
        let (image, filaments) = (image(120, 90), filaments());
        let names: Vec<String> = filaments.iter().map(Filament::label).collect();
        let settings = Settings { width_mm: 80.0, border_mm: 0.8, ..cut() };
        let smooth = run(&image, &with_subject(Maps::default()), &filaments, &settings).unwrap();
        let outline = smooth.outline.as_ref().expect("smooth by default");
        assert!(outline.shift.iter().any(|&s| s != [0.0; 2]));
        let exported = smooth.export(&filaments, "test", false).unwrap();
        assert_eq!(printed(&exported.threemf), printed(&write_3mf_with(&exported.volume, &names, "test", Some(outline)).unwrap()));
        assert_ne!(printed(&exported.threemf), printed(&write_3mf(&exported.volume, &names, "test").unwrap()));
        // The plan, its pictures and its description stay pixel by pixel.
        let stepped = Settings { smooth_outline: false, ..settings };
        let stepped = run(&image, &with_subject(Maps::default()), &filaments, &stepped).unwrap();
        assert!(stepped.outline.is_none());
        assert_eq!((&stepped.plan, &stepped.cutout), (&smooth.plan, &smooth.cutout));
        let plain = stepped.export(&filaments, "test", false).unwrap();
        assert_eq!((printed(&plain.threemf), &plain.description), (printed(&write_3mf(&plain.volume, &names, "test").unwrap()), &exported.description));
        // A print that is not cut has no outline to smooth.
        assert!(run(&image, &Maps::default(), &filaments, &small()).unwrap().outline.is_none());
    }

    #[test]
    fn the_cliffs_between_levels_print_as_smooth_curves_unless_told_not_to() {
        let (image, filaments) = (image(120, 90), filaments());
        let names: Vec<String> = filaments.iter().map(Filament::label).collect();
        // A round object, so that its cliff is a staircase in pixels.
        let round = SubjectMask::new(120, 90, (0..120 * 90).map(|p| {
            let (x, y) = ((p % 120) as f32 - 60.0, (p / 120) as f32 - 45.0);
            if x * x + y * y < 30.0 * 30.0 { 1.0 } else { 0.0 }
        }).collect()).unwrap();
        let maps = Maps { objects: vec![round], ..Maps::default() };
        let settings = Settings { width_mm: 80.0, ..levelled(&[0.8], small()) };
        let smooth = run(&image, &maps, &filaments, &settings).unwrap();
        let outline = smooth.outline.as_ref().expect("smooth by default");
        let (width, height) = (smooth.plan.width, smooth.plan.height);
        // Only corners on the cliff move: those with both levels round them.
        let labels = &smooth.levels.as_ref().unwrap().labels;
        let mut moved = 0;
        for cy in 0..=height {
            for cx in 0..=width {
                if outline.shift[cy * (width + 1) + cx] == [0.0; 2] {
                    continue;
                }
                moved += 1;
                let around = [labels[(cy - 1) * width + cx - 1], labels[(cy - 1) * width + cx], labels[cy * width + cx - 1], labels[cy * width + cx]];
                assert!(around.contains(&levels::GROUND) && around.contains(&1), "{cx}, {cy}");
            }
        }
        assert!(moved > 100, "{moved}");
        let exported = smooth.export(&filaments, "test", false).unwrap();
        assert_eq!(printed(&exported.threemf), printed(&write_3mf_with(&exported.volume, &names, "test", Some(outline)).unwrap()));
        assert_ne!(printed(&exported.threemf), printed(&write_3mf(&exported.volume, &names, "test").unwrap()));
        // In a frame the cliff is smooth too, the frame as it was.
        let framed = smooth.export(&filaments, "test", true).unwrap();
        let [left, top, ..] = framed.description.image_px;
        let within = outline.set_in(framed.volume.width, framed.volume.height, left, top);
        assert_eq!(printed(&framed.threemf), printed(&write_3mf_with(&framed.volume, &names, "test", Some(&within)).unwrap()));
        // The plan and its description stay pixel by pixel.
        let stepped = run(&image, &maps, &filaments, &Settings { smooth_outline: false, ..settings }).unwrap();
        assert!(stepped.outline.is_none());
        assert_eq!((&stepped.plan, &stepped.levels), (&smooth.plan, &smooth.levels));
        let plain = stepped.export(&filaments, "test", false).unwrap();
        assert_eq!((printed(&plain.threemf), &plain.description), (printed(&write_3mf(&plain.volume, &names, "test").unwrap()), &exported.description));
    }

    /// The cutout of [`subject`] at 32 mm: 80 x 60 print pixels, the
    /// subject columns 20 to 60 and rows 12 to 48.
    fn hung(hang: Hang) -> Settings {
        Settings { width_mm: 32.0, hang, ..cut() }
    }

    /// The most two neighbouring pixels differ in height, one of them in
    /// the loop and the other printed.
    fn steepest_join(planned: &Planned) -> usize {
        let parts = planned.cutout.as_ref().unwrap();
        let (width, height) = (planned.plan.width, planned.plan.height);
        let mut steepest = 0;
        for p in (0..parts.len()).filter(|&p| parts[p] == Part::Loop) {
            let (x, y) = ((p % width) as isize, (p / width) as isize);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                    continue;
                }
                let n = ny as usize * width + nx as usize;
                if parts[n] != Part::Discarded {
                    steepest = steepest.max(planned.column_height(p).abs_diff(planned.column_height(n)));
                }
            }
        }
        steepest
    }

    #[test]
    fn plans_without_a_hole_or_loop_are_as_they_were() {
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(slope(120, 90));
        let plain = Settings { texture_mm: 0.48, border_mm: 0.8, ..hung(Hang::None) };
        let planned = run(&image, &maps, &filaments, &plain).unwrap();
        assert!(planned.hang.is_none() && planned.hang_words().is_none());
        // The hole's and loop's sizes and place change nothing until one is asked for.
        let sized = Settings { hole_mm: 5.0, loop_width_mm: 3.0, tab_wall_mm: 3.0, tab_blend_mm: 1.0, tab_least_mm: Some(2.0), hang_at: Some([0.1, 0.9]), ..plain.clone() };
        let again = run(&image, &maps, &filaments, &sized).unwrap();
        assert_eq!((&again.plan, &again.cutout, &again.stats, &again.outline), (&planned.plan, &planned.cutout, &planned.stats, &planned.outline));
        // Nor does one asked for on a print that is not cut out.
        let whole = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        let ignored = run(&image, &maps, &filaments, &Settings { hang: Hang::Loop, ..small() }).unwrap();
        assert_eq!((ignored.plan, ignored.cutout, ignored.hang), (whole.plan, None, None));
        // A settings file saved before holes and loops reads as none, and
        // one with them survives being saved.
        let older: Settings = serde_json::from_str(r#"{"cutout": true, "border_mm": 1.5}"#).unwrap();
        assert_eq!((older.hang, older.hang_at, older.hole_mm, older.loop_width_mm, older.tab_wall_mm, older.tab_blend_mm, older.tab_least_mm), (Hang::None, None, 3.0, 1.6, 2.0, 2.5, None));
        let chosen = Settings { hang: Hang::Tab, tab_wall_mm: 2.4, tab_blend_mm: 3.0, tab_least_mm: Some(1.8), hang_at: Some([0.25, 0.1]), hole_mm: 4.0, loop_width_mm: 2.0, ..older };
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&chosen).unwrap()).unwrap(), chosen);
        assert!(serde_json::to_string(&chosen).unwrap().contains(r#""hang":"tab""#));
    }

    #[test]
    fn a_hole_goes_through_everything_above_the_subjects_centre_with_a_wall_round_it() {
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(Maps::default());
        let bare = run(&image, &maps, &filaments, &Settings { border_mm: 0.8, ..hung(Hang::None) }).unwrap();
        let planned = run(&image, &maps, &filaments, &Settings { border_mm: 0.8, ..hung(Hang::Hole) }).unwrap();
        let hole = planned.hang.as_ref().unwrap();
        // Straight above the subject's centre (column 39.5), as near the
        // top as a 1.2 mm wall allows to a pixel, the print the same size.
        assert_eq!((planned.size.width_px, planned.size.height_px), (80, 60));
        assert!((hole.centre[0] - 39.5).abs() <= 0.5, "{:?}", hole.centre);
        assert!(!hole.moved && hole.wall_px * 0.4 >= cutout::HOLE_WALL_MM - 1e-9 && hole.wall_px * 0.4 < cutout::HOLE_WALL_MM + 0.41, "{}", hole.wall_px);
        // 3 mm across: about 44 pixels, none printed in any layer, base included.
        assert!((40..=48).contains(&hole.pixels.len()), "{}", hole.pixels.len());
        let parts = planned.cutout.as_ref().unwrap();
        let volume = planned.volume();
        for &[x, y] in &hole.pixels {
            let p = y as usize * 80 + x as usize;
            assert_eq!(parts[p], Part::Discarded);
            assert!(volume.layers.iter().all(|layer| layer.cells[p] == EMPTY));
        }
        // Every pixel within the wall of the hole's edge is printed: it does not break out.
        let wall_px = cutout::HOLE_WALL_MM / 0.4;
        for (p, part) in parts.iter().enumerate() {
            let d = ((p % 80) as f64 - hole.centre[0]).hypot((p / 80) as f64 - hole.centre[1]);
            if d > 7.5 / 2.0 && d < 7.5 / 2.0 + wall_px {
                assert_ne!(*part, Part::Discarded, "pixel {p}, {d:.1} from the centre");
            }
        }
        assert_eq!(cutout::pieces(parts, 80, 60), 1);
        // The border outside it is as it was, and the rest of the subject too.
        let changed = (0..parts.len()).filter(|&p| parts[p] != bare.cutout.as_ref().unwrap()[p]).count();
        assert_eq!(changed, hole.pixels.iter().filter(|&&[x, y]| bare.cutout.as_ref().unwrap()[y as usize * 80 + x as usize] != Part::Discarded).count());
        assert!((planned.stats.vs_source.mean - bare.stats.vs_source.mean).abs() < 0.2);
        let words = planned.hang_words().unwrap();
        assert!(words.starts_with("Hangs by a 3.0 mm hole") && words.contains("wall"), "{words}");

        // Asked for beside the subject's left edge, it goes there.
        let left = run(&image, &maps, &filaments, &Settings { hang_at: Some([0.2, 0.5]), ..hung(Hang::Hole) }).unwrap();
        let centre = left.hang.as_ref().unwrap().centre;
        assert!(centre[0] < 32.0 && (centre[1] - 29.5).abs() < 2.0, "{centre:?}");

        // A subject 4.8 mm tall has no room for a 3 mm hole and its two
        // walls, and is refused, saying what would fit; a 2 mm one fits.
        let narrow = SubjectMask::new(120, 90, (0..120 * 90).map(|i| if (30..90).contains(&(i % 120)) && (36..54).contains(&(i / 120)) { 1.0 } else { 0.0 }).collect()).unwrap();
        let narrow = Maps { keep: Some(narrow), ..Maps::default() };
        let error = run(&image, &narrow, &filaments, &hung(Hang::Hole)).unwrap_err().to_string();
        assert!(error.contains("no part of the piece has room") && error.contains("takes one of 2."), "{error}");
        assert!(run(&image, &narrow, &filaments, &Settings { hole_mm: 2.0, ..hung(Hang::Hole) }).is_ok());
        assert!(run(&image, &maps, &filaments, &Settings { hole_mm: 0.0, ..hung(Hang::Hole) }).is_err());
    }

    #[test]
    fn a_loop_stands_out_above_the_subject_and_joins_it_without_a_step() {
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(Maps::default());
        let bordered = Settings { border_mm: 0.8, ..hung(Hang::Loop) };
        let bare = run(&image, &maps, &filaments, &Settings { hang: Hang::None, ..bordered.clone() }).unwrap();
        let planned = run(&image, &maps, &filaments, &bordered).unwrap();
        let ring = planned.hang.as_ref().unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let width = planned.size.width_px;
        // The print grows upward to hold it, the piece still one piece.
        assert_eq!(width, 80);
        assert!(planned.size.height_px > 60);
        let [_, top, _, _] = planned.piece_px().unwrap();
        let [_, bare_top, _, bare_bottom] = bare.piece_px().unwrap();
        assert_eq!(cutout::pieces(parts, width, planned.size.height_px), 1);
        assert!((ring.centre[0] - 39.5).abs() <= 0.5, "{:?}", ring.centre);
        assert!(planned.piece_px().unwrap()[3] - top > bare_bottom - bare_top + 10);
        // Of the border's filament, standing 1.6 mm with the base where it
        // is clear: 13 layers on a 0.6 mm base would be needed, 8 on 1 mm.
        assert_eq!(ring.layers, 8);
        let loop_pixels: Vec<usize> = (0..parts.len()).filter(|&p| parts[p] == Part::Loop).collect();
        assert!(loop_pixels.len() > 60);
        assert!(loop_pixels.iter().all(|&p| planned.plan.stacks[p * planned.plan.depth] == 1));
        assert_eq!(loop_pixels.iter().map(|&p| planned.column_height(p)).max(), Some(8));
        assert!(steepest_join(&planned) <= 2, "{}", steepest_join(&planned));
        // Its opening is clear.
        let centre = ring.centre;
        for (p, part) in parts.iter().enumerate() {
            let d = ((p % width) as f64 - centre[0]).hypot((p / width) as f64 - centre[1]);
            if d < 7.5 / 2.0 - 0.5 {
                assert_eq!(*part, Part::Discarded);
            }
        }
        // It makes the piece taller and says so; the subject's colors are as they were.
        assert!((planned.total_height_mm().unwrap() - 1.64).abs() < 1e-9);
        assert_eq!(planned.stats.vs_source, bare.stats.vs_source);
        assert!(planned.stats.layers.len() == 8 && bare.stats.layers.len() == 5);
        assert!(planned.hang_words().unwrap().starts_with("Hangs by a loop: a 1.6 mm ring round a 3.0 mm opening"));

        // With no border it is of the base's filament.
        let plain = run(&image, &maps, &filaments, &hung(Hang::Loop)).unwrap();
        let parts = plain.cutout.as_ref().unwrap();
        assert!((0..parts.len()).filter(|&p| parts[p] == Part::Loop).all(|p| plain.plan.stacks[p * plain.plan.depth] == 0));
        assert!(steepest_join(&plain) <= 2);

        // On a textured subject it is as tall as the piece it joins, and
        // climbs from it gently, sized by the subject or not.
        for fit_to_subject in [false, true] {
            let textured = Settings { texture_mm: 1.2, fit_to_subject, ..bordered.clone() };
            let planned = run(&image, &with_subject(slope(120, 90)), &filaments, &textured).unwrap();
            assert!(steepest_join(&planned) <= 2, "{fit_to_subject}: {}", steepest_join(&planned));
            let ring = planned.hang.as_ref().unwrap();
            assert!(ring.layers > 8 && ring.layers <= 5 + 15, "{}", ring.layers);
            assert_eq!(cutout::pieces(planned.cutout.as_ref().unwrap(), planned.size.width_px, planned.size.height_px), 1);
            assert!(planned.shaded().is_some());
            // Sized by the subject, the width asked for is the piece's
            // without its loop, and the loop adds to its height.
            if fit_to_subject {
                let [left, top, right, bottom] = planned.piece_px().unwrap();
                assert!((right - left).abs_diff(80) <= 2, "{}", right - left);
                assert!(bottom - top > planned.size.height_px - 4);
            }
        }
        // To one side when asked.
        let side = run(&image, &maps, &filaments, &Settings { hang_at: Some([0.9, 0.5]), ..bordered.clone() }).unwrap();
        let centre = side.hang.as_ref().unwrap().centre;
        assert!(centre[0] > 62.0 && (centre[1] - 29.5).abs() < 2.0, "{centre:?}");
        assert!(steepest_join(&side) <= 2);
        // In relief too.
        let relief = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..bordered };
        let relief = run(&image, &maps, &filaments, &relief).unwrap();
        let Detail::Relief { ramp_of, heights, .. } = &relief.detail else { panic!("not a relief") };
        let parts = relief.cutout.as_ref().unwrap();
        for p in (0..parts.len()).filter(|&p| parts[p] == Part::Loop) {
            assert_eq!((ramp_of[p], usize::from(heights[p])), (NO_RAMP, relief.column_height(p)));
        }
        assert!(steepest_join(&relief) <= 2);
    }

    /// The sharpest turn, in degrees, of the printed outline within
    /// `within` pixels of `centre`: between the stretch from each corner two
    /// corners back to it and the stretch from it two corners on, with the
    /// corners moved as the export moves them.
    fn sharpest_turn(planned: &Planned, centre: [f64; 2], within: f64) -> f64 {
        let parts = planned.cutout.as_ref().unwrap();
        let shift = planned.outline.as_ref().unwrap();
        let (width, height) = (planned.size.width_px, planned.size.height_px);
        let across = width + 1;
        let printed = |x: usize, y: usize| parts[y * width + x] != Part::Discarded;
        let mut joined: Vec<Vec<usize>> = vec![Vec::new(); across * (height + 1)];
        for y in 1..height {
            for x in (0..width).filter(|&x| printed(x, y - 1) != printed(x, y)) {
                joined[y * across + x].push(y * across + x + 1);
                joined[y * across + x + 1].push(y * across + x);
            }
        }
        for y in 0..height {
            for x in (1..width).filter(|&x| printed(x - 1, y) != printed(x, y)) {
                joined[y * across + x].push((y + 1) * across + x);
                joined[(y + 1) * across + x].push(y * across + x);
            }
        }
        let at = |c: usize| {
            let [dx, dy] = shift.shift[c];
            [(c % across) as f64 + dx, (c / across) as f64 + dy]
        };
        let beyond = |from: usize, to: usize| joined[to].iter().copied().find(|&n| n != from);
        let mut worst: f64 = 0.0;
        for c in (0..joined.len()).filter(|&c| joined[c].len() == 2) {
            let [x, y] = at(c);
            if (x - centre[0] - 0.5).hypot(y - centre[1] - 0.5) > within {
                continue;
            }
            let (a, b) = (joined[c][0], joined[c][1]);
            let (Some(a2), Some(b2)) = (beyond(c, a), beyond(c, b)) else { continue };
            let ([ax, ay], [bx, by]) = (at(a2), at(b2));
            let turn = ((by - y).atan2(bx - x) - (y - ay).atan2(x - ax)).to_degrees().rem_euclid(360.0);
            worst = worst.max(turn.min(360.0 - turn));
        }
        worst
    }

    #[test]
    fn a_tab_swells_from_the_outline_round_its_hole_without_a_corner_or_a_step() {
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(Maps::default());
        let bordered = Settings { border_mm: 0.8, ..hung(Hang::Tab) };
        let bare = run(&image, &maps, &filaments, &Settings { hang: Hang::None, ..bordered.clone() }).unwrap();
        let planned = run(&image, &maps, &filaments, &bordered).unwrap();
        let tab = planned.hang.as_ref().unwrap();
        let parts = planned.cutout.as_ref().unwrap();
        let width = planned.size.width_px;
        // Above the subject's centre, grown upward to hold it, one piece.
        assert!((tab.centre[0] - 39.5).abs() <= 0.5, "{:?}", tab.centre);
        assert!(planned.size.height_px > 60 && width == 80);
        assert_eq!(cutout::pieces(parts, width, planned.size.height_px), 1);
        // The hole keeps two lines clear of the subject, cuts every layer, and is round.
        let r = tab.hole_px / 2.0;
        for (p, part) in parts.iter().enumerate() {
            let d = ((p % width) as f64 - tab.centre[0]).hypot((p / width) as f64 - tab.centre[1]);
            if d <= r {
                assert_eq!(*part, Part::Discarded);
                assert!(planned.volume().layers.iter().all(|l| l.cells[p] == EMPTY));
            }
            if *part == Part::Kept {
                assert!(d - 0.5 >= r + cutout::TAB_CLEAR_MM / 0.4 - 1e-9, "the subject at {p} is {d:.1} px from the hole's centre");
            }
            // Its wall all round: everything within the wall of the hole's edge is printed.
            if d > r && d < r + 2.0 / 0.4 - 0.5 {
                assert_ne!(*part, Part::Discarded, "pixel {p}, {d:.1} from the centre");
            }
        }
        // Of the border's filament, as tall as the border: 5 layers, the
        // border as it was, 1.4 mm on a 1 mm base and sound.
        let tab_pixels: Vec<usize> = (0..parts.len()).filter(|&p| parts[p] == Part::Loop).collect();
        assert!(tab_pixels.len() > 100 && tab_pixels.iter().all(|&p| planned.plan.stacks[p * planned.plan.depth] == 1));
        assert!(tab.layers == 5 && tab_pixels.iter().all(|&p| planned.column_height(p) == 5));
        assert!((0..parts.len()).filter(|&p| parts[p] == Part::Border).all(|p| planned.column_height(p) == 5), "the border is as it was");
        assert!(planned.tab_warning().is_none());
        // On a 0.6 mm base the same tab is 1.0 mm and warned of as thin;
        // asked to, it stands 1.64 mm with the border climbing to it, and
        // is not.
        let thin_base = Settings { base_thickness_mm: 0.6, ..bordered.clone() };
        let thin = run(&image, &maps, &filaments, &thin_base).unwrap().tab_warning().expect("a 1.0 mm tab is thin");
        assert_eq!((thin.what, thin.short.as_str()), (Width::TabHeight, "1.00 mm tall: thin"));
        assert!(thin.words.contains("2.0 mm² across, less than the 2.6 mm²"), "{}", thin.words);
        let raised = run(&image, &maps, &filaments, &Settings { tab_least_mm: Some(1.6), ..thin_base }).unwrap();
        assert_eq!(raised.hang.as_ref().unwrap().layers, 13);
        assert!(steepest_join(&raised) <= 2 && raised.tab_warning().is_none());
        assert!(steepest_join(&planned) <= 2, "{}", steepest_join(&planned));
        assert_eq!(planned.stats.vs_source, bare.stats.vs_source);
        assert!(planned.hang_words().unwrap().starts_with("Hangs by a tab"));
        // No corner where it meets the outline: the outline turns no more
        // sharply near the tab than along the fillets' own curve, while a
        // tab with next to no fillet meets it in corners.
        let near = r + 2.0 / 0.4 + 2.0 * 2.5 / 0.4 + 2.0;
        let smooth = sharpest_turn(&planned, tab.centre, near);
        let sharp = run(&image, &maps, &filaments, &Settings { tab_blend_mm: 0.1, ..bordered.clone() }).unwrap();
        let cornered = sharpest_turn(&sharp, sharp.hang.as_ref().unwrap().centre, near);
        assert!(smooth < 30.0 && cornered > 1.5 * smooth, "{smooth:.0} degrees with fillets, {cornered:.0} without");
        // With no border it is of the base's filament; on a textured
        // subject it climbs from it gently; in relief too.
        let plain = run(&image, &maps, &filaments, &hung(Hang::Tab)).unwrap();
        let parts = plain.cutout.as_ref().unwrap();
        assert!((0..parts.len()).filter(|&p| parts[p] == Part::Loop).all(|p| plain.plan.stacks[p * plain.plan.depth] == 0));
        assert!(steepest_join(&plain) <= 2);
        for fit_to_subject in [false, true] {
            let textured = Settings { texture_mm: 1.2, fit_to_subject, ..bordered.clone() };
            let planned = run(&image, &with_subject(slope(120, 90)), &filaments, &textured).unwrap();
            assert!(steepest_join(&planned) <= 2, "{fit_to_subject}: {}", steepest_join(&planned));
            assert_eq!(cutout::pieces(planned.cutout.as_ref().unwrap(), planned.size.width_px, planned.size.height_px), 1);
        }
        let relief = Settings { mode: Mode::Relief, layers: Some(8), ramps: 2, ..bordered.clone() };
        assert!(steepest_join(&run(&image, &maps, &filaments, &relief).unwrap()) <= 2);
        assert!(run(&image, &maps, &filaments, &Settings { tab_blend_mm: 0.0, ..bordered }).is_err());
    }

    #[test]
    fn a_tab_is_part_of_its_border_flush_with_a_level_one_and_plain_on_top() {
        let (image, filaments) = (image(120, 90), filaments());
        let tab_heights = |planned: &Planned| -> Vec<usize> {
            let parts = planned.cutout.as_ref().unwrap();
            (0..parts.len()).filter(|&p| parts[p] == Part::Loop).map(|p| planned.column_height(p)).collect()
        };
        let border_heights = |planned: &Planned| -> Vec<usize> {
            let parts = planned.cutout.as_ref().unwrap();
            (0..parts.len()).filter(|&p| parts[p] == Part::Border).map(|p| planned.column_height(p)).collect()
        };
        // A level border, on a level piece and a textured one: the tab is
        // the border's height, every column of it, below the least a ring
        // takes too.
        let level = Settings { border_mm: 0.8, border_height: BorderHeight::Level, ..hung(Hang::Tab) };
        for (maps, texture_mm) in [(with_subject(Maps::default()), 0.0), (with_subject(slope(120, 90)), 1.2)] {
            let planned = run(&image, &maps, &filaments, &Settings { texture_mm, ..level.clone() }).unwrap();
            let border = border_heights(&planned);
            assert!(border.iter().all(|&h| h == border[0]), "{texture_mm}: the border is level");
            assert!(tab_heights(&planned).iter().all(|&h| h == border[0]), "{texture_mm}: {:?} against {}", tab_heights(&planned), border[0]);
            assert_eq!(planned.hang.as_ref().unwrap().layers, border[0]);
        }
        // A hole in a level border leaves it level; a ring climbs from it.
        let holed = run(&image, &with_subject(slope(120, 90)), &filaments, &Settings { texture_mm: 1.2, hang: Hang::Hole, ..level.clone() }).unwrap();
        let border = border_heights(&holed);
        assert!(border.iter().all(|&h| h == border[0]));
        // Following, on a subject that rises from left to right under the
        // tab: the tab's top is one height, the border meets it gently.
        let following = Settings { border_mm: 0.8, texture_mm: 1.2, ..hung(Hang::Tab) };
        let maps = with_subject(slope(120, 90));
        let planned = run(&image, &maps, &filaments, &following).unwrap();
        let tab = tab_heights(&planned);
        assert!(tab.iter().all(|&h| h == tab[0]), "{tab:?}");
        assert!(steepest_join(&planned) <= 2);
        // Its height is the border's beside it: half way between the
        // lowest and highest columns of it the tab touches.
        let parts = planned.cutout.as_ref().unwrap();
        let width = planned.plan.width;
        let touching: Vec<usize> = (0..parts.len())
            .filter(|&p| parts[p] == Part::Border)
            .filter(|&p| {
                let near = [1, width - 1, width, width + 1];
                near.iter().any(|&d| parts.get(p + d) == Some(&Part::Loop) || p.checked_sub(d).is_some_and(|n| parts[n] == Part::Loop))
            })
            .map(|p| planned.column_height(p))
            .collect();
        let (low, high) = (*touching.iter().min().unwrap(), *touching.iter().max().unwrap());
        assert!(low <= tab[0] && tab[0] <= high, "{low}..{high}: {}", tab[0]);
        // A level border with a least height asked for climbs to it.
        let raised = Settings { tab_least_mm: Some(2.0), ..level.clone() };
        let lifted = run(&image, &with_subject(Maps::default()), &filaments, &raised).unwrap();
        assert!(tab_heights(&lifted).iter().all(|&h| h == 13) && steepest_join(&lifted) <= 2);
        // What the depth map says beyond the subject plays no part.
        let Some(depth) = &maps.depth else { unreachable!() };
        let mut rough = depth.clone();
        for (i, v) in rough.nearness.iter_mut().enumerate() {
            if subject().coverage[i] == 0.0 {
                *v = ((i * 7919) % 97) as f32;
            }
        }
        let rough = run(&image, &Maps { depth: Some(rough), ..maps.clone() }, &filaments, &following).unwrap();
        assert_eq!((&rough.plan, &rough.cutout), (&planned.plan, &planned.cutout));
    }

    #[test]
    fn widths_the_nozzle_cannot_print_well_are_warned_of() {
        let cut = |settings: Settings| Settings { cutout: true, ..settings };
        let warned = |settings: Settings| width_warnings(&cut(settings));
        // None at the defaults, nor for a print that is not cut out.
        for hang in [Hang::None, Hang::Hole, Hang::Loop, Hang::Tab] {
            assert!(warned(Settings { border_mm: 1.5, hang, ..Settings::default() }).is_empty(), "{hang:?}");
        }
        assert!(width_warnings(&Settings { border_mm: 0.4, ..Settings::default() }).is_empty());
        let only = |settings: Settings| {
            let warnings = warned(settings);
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            warnings.into_iter().next().unwrap()
        };
        // A border rounding to one pixel is one line; to none, nothing.
        let one = only(Settings { border_mm: 0.6, ..Settings::default() });
        assert_eq!((one.what, one.short.as_str()), (Width::Border, "0.4 mm: one line"));
        assert!(one.words.starts_with("The border (0.6 mm) is printed 0.4 mm wide in whole 0.4 mm pixels"), "{}", one.words);
        assert_eq!(only(Settings { border_mm: 0.1, ..Settings::default() }).short, "prints as nothing");
        // Finer pixels than the nozzle can make a wall it cannot print.
        let fine = only(Settings { border_mm: 0.2, pixel_mm: Some(0.2), ..Settings::default() });
        assert_eq!(fine.short, "0.2 mm: cannot print");
        // The loop's ring, the tab's wall and the hole.
        assert_eq!(only(Settings { hang: Hang::Loop, loop_width_mm: 0.6, ..Settings::default() }).what, Width::LoopRing);
        assert_eq!(only(Settings { hang: Hang::Tab, tab_wall_mm: 0.6, ..Settings::default() }).what, Width::TabWall);
        let small = only(Settings { hang: Hang::Hole, hole_mm: 1.5, ..Settings::default() });
        assert_eq!((small.what, small.short.as_str()), (Width::Hole, "too small for a key ring"));
        assert_eq!(only(Settings { hang: Hang::Tab, hole_mm: 0.3, ..Settings::default() }).short, "closes up");
        // A hole's wall is three lines of a 0.4 mm nozzle, one of a 0.8 mm one.
        let wide = Printer { nozzle_mm: 0.8, ..SNAPMAKER_U1 };
        let wall = width_warnings(&cut(Settings { hang: Hang::Hole, pixel_mm: Some(0.4), printer: wide, ..Settings::default() }));
        assert_eq!(wall.iter().map(|w| w.what).collect::<Vec<_>>(), [Width::HoleWall]);
    }

    #[test]
    fn a_hole_and_a_loop_export_round_and_every_part_closed() {
        use crate::export::{Mesh, is_closed};
        let (image, filaments) = (image(120, 90), filaments());
        let maps = with_subject(slope(120, 90));
        for hang in [Hang::Hole, Hang::Loop, Hang::Tab] {
            let settings = Settings { texture_mm: 0.48, border_mm: 0.8, ..hung(hang) };
            let planned = run(&image, &maps, &filaments, &settings).unwrap();
            let exported = planned.export(&filaments, "test", false).unwrap();
            let shift = planned.outline.as_ref().unwrap();
            let meshes: Vec<Mesh> = (0..4).map(|f| exported.volume.mesh_with(f, Some(shift))).collect();
            assert!(meshes.iter().all(is_closed), "{hang:?}");
            // The corners of the bottom of the base along the opening's
            // edge, and along the ring's free side, lie on circles, where
            // the pixels' corners lie up to half a pixel off them.
            let ring = planned.hang.as_ref().unwrap();
            let parts = planned.cutout.as_ref().unwrap();
            let (width, height, pixel) = (planned.size.width_px, planned.size.height_px, planned.size.pixel_mm);
            let centre = [ring.centre[0] + 0.5, ring.centre[1] + 0.5];
            let (inner, outer) = (ring.hole_px / 2.0, ring.hole_px / 2.0 + ring.wall_px);
            // The most a corner on the edge is off that edge's mean radius,
            // in mm, with the corners moved by `shift`.
            let off = |shift: &CornerShift, radius: f64, free_side: bool| {
                let mut on = Vec::new();
                for (cy, cx) in (1..height).flat_map(|y| (1..width).map(move |x| (y, x))) {
                    let around = [(cx - 1, cy - 1), (cx, cy - 1), (cx - 1, cy), (cx, cy)].map(|(x, y)| parts[y * width + x] != Part::Discarded);
                    let [dx, dy] = shift.shift[cy * (width + 1) + cx];
                    let [x, y] = [cx as f64 + dx, cy as f64 + dy];
                    let d = (x - centre[0]).hypot(y - centre[1]);
                    let edge = around.contains(&true) && around.contains(&false);
                    if edge && (d - radius).abs() < 1.0 && (!free_side || y < centre[1]) {
                        let vertex = [x * pixel, (height as f64 - y) * pixel, 0.0];
                        assert!(meshes[0].vertices.contains(&vertex) || shift.shift.iter().all(|&s| s == [0.0; 2]), "{vertex:?}");
                        on.push(d);
                    }
                }
                let mean = on.iter().sum::<f64>() / on.len() as f64;
                assert!(on.len() >= 12 && (mean - radius).abs() < 0.25, "{} corners, {mean:.2} px from the centre", on.len());
                on.iter().fold(0.0f64, |worst, d| worst.max((d - mean).abs())) * pixel
            };
            let still = CornerShift::none(width, height);
            let (smooth, steps) = (off(shift, inner, false), off(&still, inner, false));
            assert!(smooth < 0.3 * steps && smooth < 0.05, "{hang:?}: the opening is off a circle by {smooth:.3} mm, {steps:.3} in steps");
            if hang == Hang::Loop {
                let (smooth, steps) = (off(shift, outer, true), off(&still, outer, true));
                assert!(smooth < 0.3 * steps && smooth < 0.05, "the ring is off a circle by {smooth:.3} mm, {steps:.3} in steps");
            }
        }
    }

    #[test]
    fn a_cutout_exports_without_a_frame_and_says_what_is_absent() {
        let (image, filaments) = (image(120, 90), filaments());
        let wide = Settings { width_mm: 80.0, border_mm: 0.8, ..cut() };
        let planned = run(&image, &with_subject(Maps::default()), &filaments, &wide).unwrap();
        let error = planned.export(&filaments, "test", true).unwrap_err().to_string();
        assert!(error.contains("cannot be framed"), "{error}");

        let exported = planned.export(&filaments, "test", false).unwrap();
        let print = &exported.description;
        assert!(print.has_absent());
        let parts = planned.cutout.as_ref().unwrap();
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(print.column_of[i] == print.absent.unwrap(), *part == Part::Discarded, "pixel {i}");
        }
        assert_eq!(PrintFile::from_json(&print.to_json()).unwrap(), *print);
        // Its picture shows paper where nothing is printed, and the print
        // as planned elsewhere.
        let predicted = planned.predicted();
        for (i, part) in parts.iter().enumerate() {
            let shown = exported.preview.pixels[i];
            match part {
                Part::Discarded => assert_eq!(shown, proof::PAPER),
                _ => assert!(crate::color::delta_e(linear_to_oklab(shown), linear_to_oklab(predicted.pixels[i])) < 3.0),
            }
        }
        // The base under the piece is the piece's outline and no more.
        let base_cells = exported.volume.layers[0].cells.iter().filter(|&&f| f != EMPTY).count();
        assert_eq!(base_cells, parts.iter().filter(|&&p| p != Part::Discarded).count());
    }

    #[test]
    fn an_export_is_what_was_planned_with_a_frame_if_asked() {
        let (image, filaments) = (image(120, 90), filaments());
        let planned = run(&image, &Maps::default(), &filaments, &small()).unwrap();

        let bare = planned.export(&filaments, "test", false).unwrap();
        assert_eq!(bare.volume, planned.volume());
        assert_eq!(printed(&bare.threemf), printed(&write_3mf(&bare.volume, &["Test Black".into(), "Test White".into(), "Test Yellow".into(), "Test Cyan".into()], "test").unwrap()));
        assert_eq!((bare.description.width, bare.description.height), (40, 30));
        // The file carries its own description, as planned.
        assert_eq!(PrintFile::from_json(&entry(&bare.threemf, crate::export::DESCRIPTION_PATH)).unwrap(), bare.description);
        // The description holds the plan: each pixel's column is its stack.
        assert_eq!(bare.description.column(7, 9), &planned.plan.stacks[(9 * 40 + 7) * 5..(9 * 40 + 8) * 5]);
        // Its picture is the predicted print, seen as the description alone tells it.
        assert_eq!((bare.preview.width, bare.preview.height), (40, 30));
        let predicted = planned.predicted();
        for (shown, planned) in bare.preview.pixels.iter().zip(&predicted.pixels) {
            assert!(crate::color::delta_e(linear_to_oklab(*shown), linear_to_oklab(*planned)) < 3.0);
        }

        // A frame needs a print wide enough for its strip of tool swatches.
        assert!(planned.export(&filaments, "test", true).is_err());
        let wide = Settings { width_mm: 80.0, ..Settings::default() };
        let wide = run(&image, &Maps::default(), &filaments, &wide).unwrap();
        let framed = wide.export(&filaments, "test", true).unwrap();
        assert!(framed.volume.width > 200 && framed.volume.height > 150);
        assert_eq!((framed.preview.width, framed.preview.height), (framed.volume.width, framed.volume.height));
        assert_eq!(framed.description.swatches_px.len(), 4);

        // A 1 mm base is a 0.2 mm first layer and ten layers of 0.08 mm, not a 0.25 mm one and some.
        assert!(base_fits_layers(1.0, 0.2, 0.08) && base_fits_layers(0.6, 0.2, 0.08) && base_fits_layers(0.2, 0.2, 0.08));
        assert!(!base_fits_layers(1.0, 0.25, 0.08) && !base_fits_layers(0.1, 0.2, 0.08));
        assert!(Planned { first_layer_mm: 0.25, ..planned }.export(&filaments, "test", false).is_err());
    }

    /// A mask over the 120 x 90 test image, white within the given image
    /// columns and rows.
    fn block(columns: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> SubjectMask {
        let on = |i: usize| columns.contains(&(i % 120)) && rows.contains(&(i / 120));
        SubjectMask::new(120, 90, (0..120 * 90).map(|i| if on(i) { 1.0 } else { 0.0 }).collect()).unwrap()
    }

    /// Two objects: a wide one across the lower middle (print columns 6 to
    /// 34 and rows 12 to 27 at 40 x 30), and a smaller one over its top
    /// (columns 15 to 25, rows 7 to 18), laid down after it.
    fn objects(maps: Maps) -> Maps {
        Maps { objects: vec![block(18..102, 36..81), block(45..75, 21..54)], ..maps }
    }

    fn levelled(heights: &[f64], settings: Settings) -> Settings {
        Settings { levels: heights.iter().map(|&height_mm| Level::at(height_mm)).collect(), ..settings }
    }

    #[test]
    fn levels_raise_each_object_on_a_sheet_of_base_and_keep_the_colors() {
        let (image, filaments) = (image(120, 90), filaments());
        let level = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        let settings = levelled(&[0.48, 0.96], small());
        let planned = run(&image, &objects(Maps::default()), &filaments, &settings).unwrap();
        let levels = planned.levels.as_ref().unwrap();
        assert_eq!(levels.layers, [0, 6, 12]);
        let at = |x: usize, y: usize| levels.labels[y * 40 + x];
        // Where the two overlap, the later one is on top.
        assert_eq!([at(2, 2), at(8, 22), at(20, 9), at(20, 15)], [levels::GROUND, 1, 2, 2]);
        // Each column is its level's rise and five layers of color, and
        // the colors are the level print's.
        let rise = planned.texture.as_ref().unwrap();
        for (p, (&rise, &label)) in rise.iter().zip(&levels.labels).enumerate() {
            assert_eq!(usize::from(rise), levels.layers[usize::from(label)]);
            assert_eq!(planned.column_height(p), usize::from(rise) + 5);
        }
        assert!((planned.stats.vs_source.mean - level.stats.vs_source.mean).abs() < 0.3);
        assert!((planned.total_height_mm().unwrap() - (1.0 + 17.0 * 0.08)).abs() < 1e-9);
        assert!(planned.shaded().is_some() && planned.step_edges().unwrap().steps > 0);
        // What each level holds of the picture.
        let uses = planned.level_use().unwrap();
        assert_eq!(uses.iter().map(|u| u.layers).collect::<Vec<_>>(), [0, 6, 12]);
        assert_eq!(uses.iter().map(|u| u.pixels).sum::<usize>(), 40 * 30);
        assert!(uses.iter().all(|u| u.pixels > 50 && u.texture == 0), "{uses:?}");
        // Named in a line as `simulate` prints it, by name or by place.
        let mut named = settings.levels.clone();
        named[1].name = "top".into();
        let line = planned.levels_line(&named).unwrap();
        assert!(line.starts_with("Levels, bottom first, with their share of the picture: the ground "), "{line}");
        assert!(line.contains("; level 1 ") && line.contains(" at 0.48 mm (6 layers); top ") && line.ends_with(" at 0.96 mm (12 layers)"), "{line}");
        assert!(level.levels_line(&named).is_none());
        // Three levels whose color layers lie in printed layers of their
        // own cost at most three times the level print's tool changes.
        assert_eq!(planned.stats.layers.len(), 17);
        assert!(planned.stats.tool_changes() <= level.stats.tool_changes() * 3, "{} {}", planned.stats.tool_changes(), level.stats.tool_changes());
    }

    #[test]
    fn plans_without_levels_are_as_they_were() {
        let (image, filaments) = (image(120, 90), filaments());
        for settings in [small(), Settings { texture_mm: 0.48, ..small() }, Settings { texture_mm: 0.48, border_mm: 0.8, ..cut() }] {
            let maps = with_subject(slope(120, 90));
            let before = run(&image, &maps, &filaments, &settings).unwrap();
            // Masks of objects with no levels asked for change nothing.
            let after = run(&image, &objects(maps), &filaments, &settings).unwrap();
            assert_eq!((&after.plan, &after.texture, &after.stats, &after.cutout), (&before.plan, &before.texture, &before.stats, &before.cutout));
            assert!(after.levels.is_none() && after.level_use().is_none());
        }
        // A settings file saved before levels reads as none, and one with
        // them survives being saved.
        let older: Settings = serde_json::from_str(r#"{"texture_mm": 1.2}"#).unwrap();
        assert!(older.levels.is_empty());
        assert_eq!(older.level_layers(), [0]);
        let chosen = levelled(&[1.0, 2.0], older);
        let json = serde_json::to_string(&chosen).unwrap();
        assert!(json.contains(r#""levels":[{"height_mm":1.0},{"height_mm":2.0}]"#), "{json}");
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), chosen);
        assert_eq!(chosen.level_layers(), [0, 13, 25]);
        // A name is kept with its level, and plans nothing differently.
        let mut named = chosen.clone();
        named.levels[1].name = "frog".into();
        let json = serde_json::to_string(&named).unwrap();
        assert!(json.contains(r#"{"height_mm":2.0,"name":"frog"}"#), "{json}");
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), named);
        let maps = objects(Maps::default());
        let plain = run(&image, &maps, &filaments, &levelled(&[0.48, 0.96], small())).unwrap();
        let mut called = levelled(&[0.48, 0.96], small());
        called.levels[0].name = "leaf".into();
        let called = run(&image, &maps, &filaments, &called).unwrap();
        assert_eq!((&called.plan, &called.texture, &called.stats), (&plain.plan, &plain.texture, &plain.stats));
    }

    #[test]
    fn each_level_takes_the_texture_height_over_its_own_depth() {
        let (image, filaments) = (image(120, 90), filaments());
        // The depth map rises from left to right across the whole picture;
        // each object spans only part of it.
        let settings = levelled(&[0.48, 0.96], Settings { texture_mm: 0.48, ..small() });
        let planned = run(&image, &objects(slope(120, 90)), &filaments, &settings).unwrap();
        let (levels, rise) = (planned.levels.as_ref().unwrap(), planned.texture.as_ref().unwrap());
        for (level, &layers) in levels.layers.iter().enumerate() {
            let above: Vec<usize> =
                (0..rise.len()).filter(|&p| usize::from(levels.labels[p]) == level).map(|p| usize::from(rise[p]) - layers).collect();
            assert_eq!((above.iter().min(), above.iter().max()), (Some(&0), Some(&6)), "level {level}");
        }
        assert!(planned.level_use().unwrap().iter().all(|u| u.texture == 6));
        assert!((planned.total_height_mm().unwrap() - (1.0 + 23.0 * 0.08)).abs() < 1e-9);
    }

    #[test]
    fn a_cutout_on_levels_meets_its_border_and_loop_without_a_step() {
        use crate::export::{Mesh, is_closed};
        let (image, filaments) = (image(120, 90), filaments());
        // The subject's right half stands 12 layers up: at 32 mm, subject
        // columns 20 to 60 and the raised half from column 40.
        let maps = Maps { objects: vec![block(60..120, 0..90)], ..with_subject(Maps::default()) };
        for hang_at in [None, Some([0.65, 0.1])] {
            let settings = levelled(&[0.96], Settings { border_mm: 0.8, hang_at, ..hung(Hang::Loop) });
            let planned = run(&image, &maps, &filaments, &settings).unwrap();
            let parts = planned.cutout.as_ref().unwrap();
            let levels = planned.levels.as_ref().unwrap();
            let width = planned.size.width_px;
            assert!(parts.iter().zip(&levels.labels).all(|(&part, &l)| (part == Part::Kept) == (l != levels::OUTSIDE)));
            // The loop climbs to the piece beside it, raised or not.
            assert!(steepest_join(&planned) <= 2, "{hang_at:?}: {}", steepest_join(&planned));
            // Down the raised side, the border stands as tall as the subject.
            let mid = planned.piece_px().unwrap()[3] - 15;
            let right = (0..width).rev().find(|&x| parts[mid * width + x] == Part::Kept).unwrap();
            assert_eq!(planned.column_height(mid * width + right), 17);
            assert_eq!(planned.column_height(mid * width + right + 1), 17);
            // Every part of the export is closed.
            let exported = planned.export(&filaments, "test", false).unwrap();
            let meshes: Vec<Mesh> = (0..4).map(|f| exported.volume.mesh_with(f, planned.outline.as_ref())).collect();
            assert!(meshes.iter().all(is_closed), "{hang_at:?}");
        }
    }

    #[test]
    fn levels_that_cannot_be_made_are_refused() {
        let (image, filaments) = (image(120, 90), filaments());
        let refused = |maps: &Maps, settings: &Settings| run(&image, maps, &filaments, settings).is_err();
        let two = objects(Maps::default());
        assert!(refused(&two, &levelled(&[1.0], small())), "a level for each mask");
        assert!(refused(&Maps::default(), &levelled(&[1.0], small())), "no masks");
        assert!(refused(&two, &levelled(&[1.0, -0.5], small())));
        assert!(refused(&two, &levelled(&[1.0, f64::NAN], small())));
        assert!(refused(&two, &levelled(&[1.0, 30.0], small())), "too tall");
        assert!(refused(&two, &levelled(&[1.0, 2.0], Settings { mode: Mode::Relief, layers: Some(8), ..small() })));
        let square = Maps { objects: vec![SubjectMask::new(90, 90, vec![1.0; 8100]).unwrap()], ..Maps::default() };
        assert!(refused(&square, &levelled(&[1.0], small())), "a mask of another view");
        assert!(!refused(&two, &levelled(&[1.0, 2.0], small())));
    }

    /// The stages a run reports, in order and without repeats, and its outcome.
    fn stages(maps: &Maps, settings: &Settings, stop_at: Option<Stage>) -> (Vec<Stage>, Result<Planned, Error>) {
        let (image, filaments) = (image(60, 45), filaments());
        let seen = std::cell::RefCell::new(Vec::new());
        let watch = |stage: Stage| {
            if seen.borrow().last() != Some(&stage) {
                seen.borrow_mut().push(stage);
            }
            stop_at != Some(stage)
        };
        let outcome = run_watched(&image, maps, &filaments, settings, &watch);
        (seen.into_inner(), outcome)
    }

    #[test]
    fn a_watched_run_reports_its_stages_in_order() {
        use Stage::*;
        let (flat, outcome) = stages(&Maps::default(), &small(), None);
        assert_eq!(flat, [Sizing, Colors, Stacks, Tidying, Measuring]);
        // Being watched changes nothing about the plan.
        let unwatched = run(&image(60, 45), &Maps::default(), &filaments(), &small()).unwrap();
        assert_eq!(outcome.unwrap().plan, unwatched.plan);

        let textured = Settings { texture_mm: 0.4, ..small() };
        assert_eq!(stages(&slope(60, 45), &textured, None).0, [Sizing, Colors, Stacks, Tidying, Texture, Measuring]);
        let keep = Maps { keep: Some(SubjectMask::new(4, 3, vec![1.0; 12]).unwrap()), ..slope(60, 45) };
        let cut = Settings { cutout: true, ..textured };
        assert_eq!(stages(&keep, &cut, None).0, [Sizing, Colors, Stacks, Tidying, Texture, Cutting, Measuring]);

        let relief = Settings { mode: Mode::Relief, layers: Some(8), ..small() };
        assert_eq!(stages(&Maps::default(), &relief, None).0, [Sizing, Colors, Regions, Heights, Tidying, Measuring]);
    }

    #[test]
    fn a_run_told_to_stop_ends_at_that_stage() {
        use Stage::*;
        let relief = Settings { mode: Mode::Relief, layers: Some(8), ..small() };
        for (settings, stop, reported) in [
            (small(), Sizing, vec![Sizing]),
            (small(), Stacks, vec![Sizing, Colors, Stacks]),
            (small(), Measuring, vec![Sizing, Colors, Stacks, Tidying, Measuring]),
            (relief.clone(), Regions, vec![Sizing, Colors, Regions]),
            (relief, Tidying, vec![Sizing, Colors, Regions, Heights, Tidying]),
        ] {
            let (seen, outcome) = stages(&Maps::default(), &settings, Some(stop));
            assert_eq!(seen, reported);
            assert!(matches!(outcome, Err(Error::Stopped)), "stopping at {stop:?}");
        }
        // A request that is refused is refused before anything is reported.
        let (seen, outcome) = stages(&Maps::default(), &Settings { base: 9, ..small() }, None);
        assert!(seen.is_empty() && outcome.is_err());
    }

    #[test]
    fn settings_that_cannot_be_printed_are_refused() {
        let (image, filaments) = (image(60, 45), filaments());
        let refused = |settings: Settings| run(&image, &Maps::default(), &filaments, &settings).is_err();
        assert!(refused(Settings { base: 4, ..small() }));
        assert!(refused(Settings { cover: vec![9], ..small() }));
        assert!(refused(Settings { mode: Mode::Relief, cover: vec![1], ..small() }));
        assert!(refused(Settings { width_mm: 400.0, ..small() }));
        assert!(!refused(Settings { cover: vec![1], order: Order::Slabs, ..small() }));
    }

    /// The four filaments and two more, for a level of its own.
    fn six() -> Vec<Filament> {
        let mut set = filaments();
        for (name, color) in [("Red", [200, 30, 30]), ("Blue", [30, 60, 200])] {
            set.push(Filament { name: name.into(), color, td_mm: 2.0, ..set[0].clone() });
        }
        set
    }

    /// The small object over the top of the picture on a level 0.96 mm up,
    /// planned with White, Red and Blue on a slab of Red, on a print
    /// whose own filaments are the first four.
    fn own_level() -> (Maps, Settings) {
        let maps = Maps { objects: vec![block(45..75, 21..54)], ..Maps::default() };
        let own = OwnSet { filaments: vec![1, 4, 5], base: 4, cover: Vec::new() };
        let level = Level { height_mm: 0.96, name: "top".into(), filaments: Some(own) };
        (maps, Settings { levels: vec![level], print_set: Some(4), ..small() })
    }

    #[test]
    fn a_level_with_filaments_of_its_own_is_planned_with_them_on_a_slab_of_its_base() {
        let (image, filaments) = (image(120, 90), six());
        let (maps, settings) = own_level();
        let planned = run(&image, &maps, &filaments, &settings).unwrap();
        let labels = &planned.levels.as_ref().unwrap().labels;
        let depth = planned.plan.depth;
        assert_eq!(depth, 12 + 5);
        for (p, &label) in labels.iter().enumerate() {
            let column = &planned.plan.stacks[p * depth..(p + 1) * depth];
            if label == 1 {
                // The print's base as high as the ground's colors, whose
                // filaments fill the printer, then its own base, then its
                // colors of its own filaments.
                assert_eq!(column[..5], [0; 5]);
                assert_eq!(column[5..12], [4; 7]);
                assert!(column[12..].iter().all(|f| [1, 4, 5].contains(f)), "{column:?}");
            } else {
                assert!(column[..5].iter().all(|&f| f < 4), "{column:?}");
                assert!(column[5..].iter().all(|&f| f == EMPTY));
            }
        }
        assert!(labels.iter().filter(|&&l| l == 1).count() > 80);
        // What is said of the set: a slab of seven layers over the print's
        // black, darker than a whole base of red would be.
        let [set] = planned.sets.as_slice() else { panic!("one set: {:?}", planned.sets) };
        assert_eq!((set.level, set.slab_layers, set.stands_on, set.base), (1, 7, Some(0), 4));
        assert!(set.slab_lightness < set.base_lightness && set.slab_lightness > 0.2, "{set:?}");
        let lines = planned.sets_lines(&settings.levels, &filaments);
        assert!(lines[0].starts_with("Filaments of top: White, Red, Blue; ") && lines[0].contains("on a 0.56 mm slab of Red over Black"), "{lines:?}");
        // The colors are predicted from the columns as they are printed,
        // slab and all, and the level's are judged with the rest.
        assert_eq!(planned.errors().len(), labels.len());
        assert!(planned.stats.vs_source.mean < 15.0, "{}", planned.stats.vs_source.mean);

        // One pause, before the first layer of the slab: red and blue go
        // in where black and yellow were, and the white stays.
        let errors = planned.level_errors().unwrap();
        assert!(errors.len() == 2 && errors.iter().all(|&e| e > 0.0 && e < 40.0), "{errors:?}");
        let schedule = planned.schedule.as_ref().unwrap();
        assert_eq!(schedule.pauses(), 1);
        assert_eq!(schedule.stages[1].from_layer, 6);
        assert_eq!(schedule.stages[0].holds, [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(schedule.stages[1].holds[1], Some(1));
        let put_in: Vec<u8> = schedule.changes(1).iter().map(|c| c.put_in).collect();
        assert_eq!(put_in, [4, 5]);

        // Exported, each filament is a part for each tool it is in, on one
        // of the printer's four extruders, named for where it pauses.
        let exported = planned.export(&filaments, "own", false).unwrap();
        assert_eq!(exported.schedule.as_ref(), Some(schedule));
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(exported.threemf)).unwrap();
        let mut config = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("Metadata/model_settings.config").unwrap(), &mut config).unwrap();
        assert_eq!(config.matches("<part ").count(), 6, "{config}");
        assert!(config.contains(r#"value="Test White (filament 2)""#), "{config}");
        assert!(config.contains(r#"value="Test Yellow (filament 3, until the pause at 1.40 mm)""#), "{config}");
        assert!(config.contains(r#"value="Test Red (filament 1, from the pause at 1.40 mm)""#), "{config}");
        assert!(config.contains(r#"value="Test Cyan (filament 4)""#), "{config}");
        assert!(!config.contains(r#"key="extruder" value="5""#) && !config.contains(r#"key="extruder" value="6""#));
        // The file carries the pause where the slicer reads it, at the top
        // of the first layer printed after it, and the sheet says the same.
        let mut pauses = String::new();
        std::io::Read::read_to_string(&mut archive.by_name(swaps::PAUSES_PATH).unwrap(), &mut pauses).unwrap();
        assert!(pauses.contains(r#"<layer top_z="1.4800" type="1" "#) && pauses.matches("<layer ").count() == 1, "{pauses}");
        let sheet = exported.sheet.as_ref().unwrap();
        assert_eq!((sheet.pauses.len(), sheet.pauses[0].layer_number, sheet.filaments), (1, 17, 6));
        // With a frame, which shows the print's own four, it is the same
        // pause, on a print wide enough for the strip.
        let wide = run(&image, &maps, &filaments, &Settings { width_mm: 80.0, ..settings }).unwrap();
        let framed = wide.export(&filaments, "own", true).unwrap();
        assert_eq!(framed.description.swatches_px.len(), 4);
        assert_eq!(framed.schedule.as_ref().map(Schedule::pauses), Some(1));
    }

    #[test]
    fn a_levels_filaments_leave_the_grounds_plan_as_it_was() {
        // The print's own four have no black; the level's set has, or has
        // not.
        let mut filaments = six();
        filaments.swap(0, 4);
        let image = image(120, 90);
        let (maps, settings) = own_level();
        let with = |own: OwnSet| {
            let level = Level { filaments: Some(own), ..settings.levels[0].clone() };
            run(&image, &maps, &filaments, &Settings { base: 1, levels: vec![level], ..settings.clone() }).unwrap()
        };
        let dark = with(OwnSet { filaments: vec![1, 4, 5], base: 4, cover: Vec::new() });
        let pale = with(OwnSet { filaments: vec![1, 2, 5], base: 1, cover: Vec::new() });
        // The picture of the whole print is seen against the black of the
        // set that prints the darkest tone, the level's where it holds the
        // black...
        assert!(dark.model.black_level() < 0.8 * pale.model.black_level(), "{} {}", dark.model.black_level(), pale.model.black_level());
        // ...but the ground is planned against its own, so it is the same
        // print under either level.
        let labels = &dark.levels.as_ref().unwrap().labels;
        assert!(labels == &pale.levels.as_ref().unwrap().labels);
        let depth = dark.plan.depth;
        assert_eq!(depth, pale.plan.depth);
        let ground = |planned: &Planned| -> Vec<u8> {
            (0..labels.len()).filter(|&p| labels[p] == 0).flat_map(|p| planned.plan.stacks[p * depth..(p + 1) * depth].to_vec()).collect()
        };
        assert!(ground(&dark).len() > 1000 * depth && ground(&dark) == ground(&pale));
        // The level itself is planned with what it was given.
        let on_level = |planned: &Planned| -> Vec<u8> {
            (0..labels.len()).filter(|&p| labels[p] == 1).flat_map(|p| planned.plan.stacks[p * depth..(p + 1) * depth].to_vec()).collect()
        };
        assert!(on_level(&dark) != on_level(&pale));
    }

    #[test]
    fn a_level_among_another_sets_colors_must_share_its_filaments() {
        let (image, filaments) = (image(120, 90), six());
        let (maps, settings) = own_level();
        // Three layers up, its colors would lie among the ground's.
        let low = |settings: &Settings| {
            let mut low = settings.clone();
            low.levels[0].height_mm = 0.24;
            low
        };
        let error = run(&image, &maps, &filaments, &low(&settings)).unwrap_err().to_string();
        assert!(error.starts_with("The layer 1.24 mm up needs 6 filaments at once (Black, White, Yellow, Cyan, Red, Blue) and the Snapmaker U1 holds 4"), "{error}");
        assert!(error.ends_with("top would stand clear at 0.40 mm"), "{error}");
        assert_eq!(settings.least_level_mm(&filaments, 0), Some(0.4));
        assert_eq!(settings.least_level_mm(&filaments, 1), None);
        // With texture over the ground, clear of that too.
        let textured = Settings { texture_mm: 0.8, ..settings.clone() };
        assert_eq!(textured.least_level_mm(&filaments, 0), Some(1.2));
        // A printer that holds six prints it at any height, with no pause.
        let roomy = Settings { printer: Printer { filaments: 6, ..SNAPMAKER_U1 }, ..low(&settings) };
        let planned = run(&image, &maps, &filaments, &roomy).unwrap();
        assert_eq!(planned.schedule.as_ref().map(Schedule::pauses), Some(0));
        assert_eq!(planned.sets[0].slab_layers, 3, "its base from the first layer");
        // And a level that shares all but one filament with a print of
        // three fits the printer's four beside it.
        let mut sharing = low(&settings);
        sharing.print_set = Some(3);
        sharing.levels[0].filaments = Some(OwnSet { filaments: vec![0, 1, 4], base: 0, cover: Vec::new() });
        let planned = run(&image, &maps, &filaments, &sharing).unwrap();
        assert_eq!(planned.schedule.as_ref().map(Schedule::pauses), Some(0));
        assert_eq!(planned.sets[0].stands_on, None);
        // A base the print has too is the level's slab from the first
        // layer, on the print's own base slab.
        let mut white = settings.clone();
        white.levels[0].filaments = Some(OwnSet { filaments: vec![1, 4, 5], base: 1, cover: Vec::new() });
        let planned = run(&image, &maps, &filaments, &white).unwrap();
        assert_eq!((planned.sets[0].slab_layers, planned.sets[0].stands_on), (12, Some(0)));
        assert_eq!(planned.schedule.as_ref().map(|s| s.stages[1].from_layer), Some(13));
        // A set that names a filament the job was not given, twice, or no
        // base among them, or more than the printer holds, is refused.
        for own in [
            OwnSet { filaments: vec![1, 9], base: 1, cover: Vec::new() },
            OwnSet { filaments: vec![1, 4, 4], base: 1, cover: Vec::new() },
            OwnSet { filaments: vec![4, 5], base: 1, cover: Vec::new() },
            OwnSet { filaments: vec![1, 4], base: 1, cover: vec![5] },
            OwnSet { filaments: vec![0, 1, 2, 4, 5], base: 1, cover: Vec::new() },
            OwnSet::default(),
        ] {
            let mut bad = settings.clone();
            bad.levels[0].filaments = Some(own.clone());
            assert!(run(&image, &maps, &filaments, &bad).is_err(), "{own:?}");
        }
        assert!(run(&image, &maps, &filaments, &Settings { print_set: Some(0), ..settings.clone() }).is_err());
        assert!(run(&image, &maps, &filaments, &Settings { print_set: Some(7), ..settings.clone() }).is_err());
        assert!(run(&image, &maps, &filaments, &Settings { base: 4, ..settings.clone() }).is_err());
        // A border of a filament no part of the print is planned with.
        let mut plain = Settings { cutout: true, border_mm: 0.8, border_filament: Some(5), ..settings };
        plain.levels[0].filaments = None;
        assert!(run(&image, &with_subject(maps), &filaments, &plain).is_err());
    }

    #[test]
    fn filaments_beyond_the_prints_own_change_nothing_until_a_level_names_them() {
        let (image, filaments) = (image(120, 90), six());
        let four = run(&image, &Maps::default(), &filaments[..4], &small()).unwrap();
        let six = run(&image, &Maps::default(), &filaments, &Settings { print_set: Some(4), ..small() }).unwrap();
        assert_eq!((&six.plan, &six.stats, &six.detail), (&four.plan, &four.stats, &four.detail));
        assert!(six.sets.is_empty() && four.sets.is_empty());
        // Loaded once, as given: the file is the one a print with no
        // schedule is written as.
        let schedule = four.schedule.as_ref().unwrap();
        assert!(schedule.as_given() && schedule.pauses() == 0);
        let labels: Vec<String> = filaments[..4].iter().map(Filament::label).collect();
        assert_eq!(printed(&four.export(&filaments[..4], "plain", false).unwrap().threemf), printed(&write_3mf(&four.volume(), &labels, "plain").unwrap()));
        // Six at once on four tools: planned to be looked at, with no
        // loading that prints it.
        let crowded = run(&image, &Maps::default(), &filaments, &small()).unwrap();
        assert!(crowded.schedule.is_none());
        // Levels without filaments of their own are planned as before
        // whatever else the job was given.
        let (maps, mut settings) = own_level();
        settings.levels[0].filaments = None;
        let with = run(&image, &maps, &filaments, &settings).unwrap();
        let without = run(&image, &maps, &filaments[..4], &Settings { print_set: None, ..settings }).unwrap();
        assert_eq!(with.plan, without.plan);
    }

    #[test]
    fn a_cutouts_border_is_of_a_filament_every_set_has() {
        let (image, filaments) = (image(120, 90), six());
        let (maps, settings) = own_level();
        let settings = Settings { cutout: true, border_mm: 0.8, ..settings };
        // White is the lightest the print and the level both have; without
        // the level's set the lightest of the print's four is still white.
        assert_eq!(border_in_force(&settings, &filaments), 1);
        let planned = run(&image, &with_subject(maps.clone()), &filaments, &settings).unwrap();
        assert_eq!(planned.schedule.as_ref().map(Schedule::pauses), Some(1));
        // A border of a filament the level does not have is needed in every
        // layer beside the level's own, which is one more than fits.
        let mut full = settings.clone();
        full.levels[0].filaments = Some(OwnSet { filaments: vec![1, 2, 4, 5], base: 1, cover: Vec::new() });
        full.border_filament = Some(3);
        let error = run(&image, &with_subject(maps), &filaments, &full).unwrap_err().to_string();
        assert!(error.contains("needs 5 filaments at once"), "{error}");
    }
}
