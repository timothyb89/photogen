use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use image::RgbImage;
use photogen_core::calibration::{
    BacklitChartReading, Chart, ChartConfig, Layout, Patch, PatchKind, PatchMeasurement, Reading, chart, fit_optics,
    fit_optics_with_backlit, fit_splits,
    predict_chart, predict_patch,
};
use photogen_core::backlit::{self, BacklitConfig, BacklitKind, BacklitLayout, BacklitSet};
use photogen_core::capture::{CaptureOptions, ChartReading, Corners, read_chart, rectify};
use photogen_core::color::{as_viewed, delta_e, linear_to_oklab, linear_to_srgb8, to_hex};
use photogen_core::export::{PrintVolume, write_3mf};
use photogen_core::filament::{Filament, Library, calibration_json_keeping};
use photogen_core::frame::{self, FrameConfig, FrameFilaments, Panel, PrintFile, frame, sheet};
use photogen_core::job::{self, Detail, Maps, Planned, SMALL_REGION_MM2, Settings, base_fits_layers};
use photogen_core::swaps::Sheet;
use photogen_core::optics::{EstimateParams, Optics};
use photogen_core::proof::{self, ColumnReading, black_level, expected, read_columns, reading_layout};
use photogen_core::raster::LinearImage;
use photogen_core::backlit_capture::{BacklitReadOptions, BacklitReadingFile, read_backlit};
use photogen_core::rearlit::RearLitModel;
use photogen_core::rearlit_job::{self, RearLitPrint, RearLitSettings};
use photogen_core::recipe::{EMPTY, StackConfig};
use photogen_core::suggest::{Advice, IMAGINED, PURCHASE_SEEDS, SuggestOptions, WORTHWHILE_GAIN, buying, suggest};
use photogen_core::texture;
use photogen_core::cutout::{BorderHeight, Hang, Part, SubjectMask};
use photogen_io::levels::{SavedLevel, SavedSet};
use photogen_io::project::{Kept, Photo, Project};
use photogen_io::{load_depth, load_image, load_mask, load_shading, save_depth, save_mask, to_rgb_image, write_3mf_file};
use photogen_models::{ModelFile, Step};
use std::sync::Mutex;
use std::time::Instant;
use photogen_core::validation::{
    self, ChartFile, ReadingFile, Validation, ValidationConfig, anchor, misplaced_tools, validate,
};

mod library;
mod printer;
mod td1s;

use printer::PrinterArgs;

#[derive(Parser)]
#[command(name = "photogen", version, about = "Plan multi-filament photo prints")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the filaments in a library
    Filaments(LibraryArgs),
    /// Keep your own list of filaments: add, change, remove, or bring them
    /// in from a HueForge library
    Library(library::LibraryCommand),
    /// Listen to a BIQU AJAX TD1S filament meter and show each reading;
    /// `photogen library read` keeps readings with filaments
    Td1s(td1s::Td1sArgs),
    /// Predict how an image prints with a chosen filament set
    Simulate(Box<SimulateArgs>),
    /// Rank filament sets from the library for an image
    Suggest(SuggestArgs),
    /// Write a printable chart for measuring how filaments really look when layered
    Calibration(CalibrationArgs),
    /// Measure filaments from a photo of a printed calibration chart
    Calibrate(CalibrateArgs),
    /// Write a printable chart for measuring the light filaments pass, to
    /// be photographed on a light panel
    Backlit(BacklitArgs),
    /// Read a photo of a printed backlit chart lit from behind, and
    /// compare it with what the filaments' optics predict
    BacklitRead(BacklitReadArgs),
    /// Plan a print to be looked at with a light panel behind it, sized
    /// as an insert for the panel's holder
    Rearlit(RearLitArgs),
    /// Write a printable chart of mixed stacks for checking measured filaments
    Validation(ValidationArgs),
    /// Compare a photo of a printed validation chart with what the model predicts
    Validate(ValidateArgs),
    /// Measure filaments from several chart photos at once
    Fit(FitArgs),
    /// Lay several exported prints out as one framed print, to try several
    /// ways of planning a picture in one run of the printer
    Sheet(SheetArgs),
    /// Compare a photo of a framed print with what was planned
    Compare(CompareArgs),
    /// Say what an exported print was planned from, which its 3MF keeps:
    /// the photo, its maps, the filaments as they then were and every
    /// setting; and unpack them to plan it again
    Project(ProjectArgs),
    /// Estimate a photo's depth map with a model run on this machine, for
    /// `simulate --depth`
    Depth(ModelArgs),
    /// Find a photo's subject with a model run on this machine, as a mask
    /// for `simulate --keep`
    Mask(ModelArgs),
    /// Cut out the object under a click with a model run on this machine,
    /// as a mask
    Object(ObjectArgs),
    /// List the printer templates `--printer` names, with their numbers
    /// and where they came from
    Printers,
}

#[derive(Args)]
struct ObjectArgs {
    /// The photo
    image: PathBuf,
    /// Where to write the mask, as a grayscale PNG the size of the photo:
    /// white on the object, grey where the model is unsure
    out: PathBuf,
    /// A point on the object, as shares of the photo's width and height
    /// from its top left (0.5,0.5 is the middle); give several to say more
    #[arg(long = "point", value_name = "X,Y", value_parser = parse_share_point, required = true)]
    points: Vec<(f32, f32)>,
    /// A point on something that is not the object, as for --point
    #[arg(long = "not", value_name = "X,Y", value_parser = parse_share_point)]
    away: Vec<(f32, f32)>,
    /// Keep guess N (counted from 0, as listed) instead of the default: the
    /// most confident of the sizes one click may mean, or with several
    /// clicks the model's single answer
    #[arg(long, value_name = "N")]
    guess: Option<usize>,
    /// Ask the model about all the points at once, with no mask to start
    /// from, instead of in turn (each --point, then each --not, with the
    /// mask it answered the points before with), as the screen asks it.
    /// With many points the mask breaks up
    #[arg(long)]
    at_once: bool,
    /// Also write each guess as PREFIX_N.png
    #[arg(long, value_name = "PREFIX")]
    candidates: Option<String>,
    /// Threads to run the model on [default: half the logical processors]
    #[arg(long)]
    threads: Option<usize>,
    /// An encoder file to use as it is, in place of the one kept for this
    /// user (fetched from Hugging Face the first time)
    #[arg(long, value_name = "FILE")]
    encoder: Option<PathBuf>,
    /// A decoder file to use as it is, as for --encoder
    #[arg(long, value_name = "FILE")]
    decoder: Option<PathBuf>,
}

/// A point given as two shares of the photo, "X,Y", each from 0 to 1.
fn parse_share_point(text: &str) -> Result<(f32, f32), String> {
    let parts: Vec<&str> = text.split(',').map(str::trim).collect();
    let [x, y] = parts[..] else {
        return Err(format!("{text}: give X,Y"));
    };
    let share = |v: &str| v.parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
    match (share(x), share(y)) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(format!("{text}: both numbers are shares of the photo, 0 to 1")),
    }
}

#[derive(Args)]
struct ModelArgs {
    /// The photo
    image: PathBuf,
    /// Where to write the map, as a grayscale PNG the size of the photo
    out: PathBuf,
    /// A model file to use as it is, in place of the one kept for this user
    /// (fetched from Hugging Face the first time)
    #[arg(long, value_name = "FILE")]
    model: Option<PathBuf>,
}

#[derive(Args)]
struct LibraryArgs {
    /// Filament library, photogen's own or a HueForge library JSON
    /// [default: your own library, or HueForge's personal one if you have not made one]
    #[arg(long)]
    library: Option<PathBuf>,
    /// Measured filament optics to use in place of estimates from color and TD
    #[arg(long, value_name = "FILE")]
    calibration: Option<PathBuf>,
}

#[derive(Args)]
struct StackArgs {
    /// Thin color layers above the base; in relief mode, the tallest a column
    /// may be [default: 5 flat, 20 relief]
    #[arg(long)]
    layers: Option<usize>,
    /// Height of each color layer in mm
    #[arg(long, default_value_t = 0.08)]
    layer_height: f64,
    /// Thickness of the base slab in mm [default: the nearest to 1 that is
    /// the first layer plus whole layers]
    #[arg(long)]
    base_thickness: Option<f64>,
    /// First layer height the slicer will use, in mm [default: half the
    /// nozzle, as slicers' profiles have it: 0.2 at 0.4 mm, 0.1 at 0.2 mm]
    #[arg(long)]
    first_layer: Option<f64>,
}

impl StackArgs {
    fn config(&self, default_layers: usize) -> StackConfig {
        StackConfig {
            layer_height_mm: self.layer_height,
            color_layers: self.layers.unwrap_or(default_layers),
            base_thickness_mm: self.base_thickness(),
            ..StackConfig::default()
        }
    }

    /// These with the first layer and base that the printer's nozzle
    /// brings, where none was asked for.
    fn for_printer(&self, printer: &photogen_core::printer::Printer) -> StackArgs {
        let first_layer = self.first_layer.unwrap_or_else(|| printer.first_layer_mm());
        StackArgs {
            layers: self.layers,
            layer_height: self.layer_height,
            base_thickness: Some(self.base_thickness.unwrap_or_else(|| job::usual_base_mm(first_layer, self.layer_height))),
            first_layer: Some(first_layer),
        }
    }

    /// The first layer asked for, or a 0.4 mm nozzle's.
    fn first_layer(&self) -> f64 {
        self.first_layer.unwrap_or(0.2)
    }

    /// The base asked for, or the usual one over the first layer.
    fn base_thickness(&self) -> f64 {
        self.base_thickness.unwrap_or_else(|| job::usual_base_mm(self.first_layer(), self.layer_height))
    }
}

#[derive(Args)]
struct SimulateArgs {
    image: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    #[command(flatten)]
    stack: StackArgs,
    #[command(flatten)]
    printer: PrinterArgs,
    /// Filaments to print with, comma separated; each must match one library entry
    #[arg(long, value_delimiter = ',', required = true)]
    filaments: Vec<String>,
    /// Filament for the base slab [default: the first of --filaments]
    #[arg(long)]
    base: Option<String>,
    /// Print only part of the image: its left, top, right and bottom edges
    /// as fractions of the image's width and height
    #[arg(long, value_name = "L,T,R,B")]
    crop: Option<String>,
    /// Printed width in mm
    #[arg(long, default_value_t = 180.0)]
    width_mm: f64,
    /// Size of one printed pixel in mm [default: the nozzle diameter]
    #[arg(long)]
    pixel_mm: Option<f64>,
    /// Flat: a level top with color mixed through a few layers. Relief:
    /// height follows the image's tones, with a filament ramp per region
    #[arg(long, value_enum, default_value_t = Mode::Flat)]
    mode: Mode,
    /// Relief: how many filament ramps the image may be divided between
    #[arg(long, default_value_t = 3)]
    ramps: usize,
    /// Flat: error-diffusion strength from 0 (off) to 1
    #[arg(long, default_value_t = 0.0)]
    dither: f32,
    /// Flat: how filaments may be arranged within a stack
    #[arg(long, value_enum, default_value_t = Order::Free)]
    order: Order,
    /// Flat: filaments never to be a stack's top layer, comma separated. An
    /// opaque filament on top shows only its own matte surface; under a
    /// layer of a translucent one it keeps the depth of the rest of the print
    #[arg(long, value_delimiter = ',')]
    cover: Vec<String>,
    /// Color error traded for coherence: what a pixel accepts per layer to
    /// match a neighbour's stack when flat, or what a pixel of border
    /// between regions on different ramps costs in relief (0 = off)
    /// [default: 1 flat, 4 relief]
    #[arg(long)]
    smoothness: Option<f32>,
    /// Relief: color error a pixel accepts per layer of height closer to a neighbour
    #[arg(long, default_value_t = 0.5)]
    height_smoothness: f32,
    /// Absorb regions smaller than this area in mm²: of one filament in a
    /// layer when flat, of one ramp in relief (0 = off) [default: 1 flat, 4 relief]
    #[arg(long)]
    min_region: Option<f64>,
    /// Flat: a depth map of the image, as a grayscale picture in which
    /// lighter is nearer (`uv run tools/depth_map.py` makes one). The base
    /// then rises under the colors so the surface follows the scene
    #[arg(long, value_name = "FILE")]
    depth: Option<PathBuf>,
    /// Flat, with --depth: how far the nearest point of the scene stands
    /// above the farthest, in mm
    #[arg(long, value_name = "MM", default_value_t = job::TEXTURE_WITH_DEPTH_MM, requires = "depth")]
    texture: f64,
    /// With --depth: how gently the surface moves between heights, as the
    /// width in mm of the blur the depth map gets (0 = none) [default: one
    /// printed pixel]
    #[arg(long, value_name = "MM", requires = "depth")]
    texture_smoothing: Option<f64>,
    /// With --depth: the surface rises in steps of this many layers, as
    /// terraces, like stacked paper
    #[arg(long, value_name = "LAYERS", default_value_t = 1, requires = "depth")]
    texture_steps: usize,
    /// With --depth: what steep parts of the surface become, where it rises
    /// by more than a stack of color layers within a few pixels
    #[arg(long, value_enum, default_value_t = Steep::Edge, requires = "depth")]
    texture_steep: Steep,
    /// Flat: an object to stand on a level of its own, as a sheet of cut
    /// paper does: a grayscale mask of the same view as the image, white
    /// on the object (`photogen object` makes one), and its height above
    /// the ground in mm. Repeat for more objects; where two overlap, the
    /// later one is on top. With --depth, each level gets texture of its
    /// own, --texture tall, over its own range of depth
    #[arg(long, value_name = "MASK:MM")]
    level: Vec<String>,
    /// Flat: objects on levels, each with its name, height and mask, from
    /// a levels file the app saves (or one mask as a level 1 mm high). They
    /// are laid down first, before any --level
    #[arg(long, value_name = "FILE")]
    levels: Option<PathBuf>,
    /// Flat: filaments of a level's own, in place of the print's, as the
    /// level's name (a --level's is its mask's file name without the
    /// extension) or its number from 1, then the filaments, the first
    /// making the level's slab: frog="cotton white,panchroma red". The
    /// printer need not hold them beside --filaments: a level that stands
    /// clear of everything below it is printed after a pause in which
    /// they are put in. Repeat for more levels
    #[arg(long, value_name = "LEVEL=NAMES")]
    level_filaments: Vec<String>,
    /// Print only the subject, cut to its outline: a grayscale picture of
    /// the same view as the image, white where the subject is and black
    /// elsewhere. Nothing is printed outside it, not even the base
    #[arg(long, value_name = "FILE")]
    keep: Option<PathBuf>,
    /// With --keep: parts of the outline narrower than this, in mm, are
    /// dropped, since they would not print or would snap off
    #[arg(long, value_name = "MM", default_value_t = 1.2, requires = "keep")]
    min_width: f64,
    /// With --keep: a border this wide, in mm, of one filament around the
    /// subject, as a sticker has
    #[arg(long, value_name = "MM", default_value_t = 0.0, requires = "keep")]
    border: f64,
    /// Filament for the border [default: the lightest of --filaments]
    #[arg(long, value_name = "NAME", requires = "keep")]
    border_filament: Option<String>,
    /// With --border, on a textured or relief cutout: whether the border
    /// follows the subject's height, changing gently along its length, or
    /// stands level all round
    #[arg(long, value_enum, default_value_t = BorderHeightArg::Follow, requires = "keep")]
    border_height: BorderHeightArg,
    /// With --border, on a textured or relief cutout: how much of the
    /// subject's rise the border takes, of the subject beside it when
    /// following and of its highest point when level: 0 as on a level
    /// print, 1 the subject's height, above 1 a lip standing proud of it
    #[arg(long, value_name = "SHARE", default_value_t = 1.0, requires = "keep")]
    border_rise: f64,
    /// With --keep: crop to the subject, outline and border, so that
    /// --width-mm is the width of the piece itself (within --crop if given)
    #[arg(long, requires = "keep")]
    fit_subject: bool,
    /// Print a cutout's outline and the edges of levels as the pixels'
    /// stair steps instead of smooth curves
    #[arg(long)]
    stepped_outline: bool,
    /// With --keep: something to hang the piece by, as a keychain or an
    /// ornament: a hole through it, a loop joined to its outline, or a tab
    /// the outline swells into round a hole; a loop or tab is of the
    /// border's filament
    #[arg(long, value_enum, default_value_t = HangArg::None, requires = "keep")]
    hang: HangArg,
    /// With --hang: the point, as fractions of the image's width and
    /// height, nearest which the hole, loop or tab goes on the outline
    /// [default: straight above the subject's centre of area, so that the
    /// piece hangs straight]
    #[arg(long, value_name = "X,Y", requires = "keep")]
    hang_at: Option<String>,
    /// With --hang: the diameter in mm of the hole, or of the loop's opening
    #[arg(long, value_name = "MM", default_value_t = 3.0, requires = "keep")]
    hole: f64,
    /// With --hang loop: the width in mm of the loop's ring
    #[arg(long, value_name = "MM", default_value_t = 1.6, requires = "keep")]
    loop_width: f64,
    /// With --hang tab: the width in mm of the tab round its hole
    #[arg(long, value_name = "MM", default_value_t = 2.0, requires = "keep")]
    tab_wall: f64,
    /// With --hang tab: the radius in mm of the fillets where the tab meets
    /// the outline
    #[arg(long, value_name = "MM", default_value_t = 2.5, requires = "keep")]
    tab_blend: f64,
    /// With --hang tab: the least height in mm, base included, the tab
    /// stands, the border climbing to it [default: as the border beside it]
    #[arg(long, value_name = "MM", requires = "keep")]
    tab_least: Option<f64>,
    /// Also write the print as a 3MF for the slicer, with a description
    /// beside it for comparing a photo of the print with the plan later
    #[arg(long, value_name = "FILE")]
    export: Option<PathBuf>,
    /// Leave the photo, the depth map and the shading map out of the
    /// exported 3MF, for a file to give to someone else: it then names
    /// them, and keeps the settings, the filaments, the masks and the
    /// levels. Without this the file keeps them all, and the app opens it
    /// again by itself
    #[arg(long, requires = "export")]
    without_pictures: bool,
    /// Surround the exported print with a dark outline, a light band and a
    /// strip of tool swatches, so that a photo of it can be found, evenly
    /// lit and checked against the preview
    #[arg(long, requires = "export")]
    frame: bool,
    /// Clip tones the filaments cannot reach instead of compressing the range
    #[arg(long)]
    no_fit_lightness: bool,
    /// A shading map of the image: a picture of the light falling on the
    /// scene, brighter where lit and darker in shade (`uv run
    /// tools/shading_map.py` makes one). Hard shadows are then lifted
    /// before planning, so that a shaded face does not print as a dark patch
    #[arg(long, value_name = "FILE")]
    shading: Option<PathBuf>,
    /// With --shading: how much of the shading the picture keeps, from 1
    /// (the photo as it is) to 0 (as if evenly lit)
    #[arg(long, value_name = "SHARE", default_value_t = job::SHADING_KEPT_WITH_MAP, requires = "shading")]
    shading_kept: f32,
    /// With --shading: a mask of the image's subject, as --keep takes, to
    /// lift shade on the subject only; a shading map calls the sky dark,
    /// and lifting it bleaches the sky. A cutout's own mask does the same
    #[arg(long, value_name = "FILE", requires = "shading", conflicts_with = "keep")]
    shade_within: Option<PathBuf>,
    /// With --shading and --keep: lift shade over the whole picture, not
    /// only on the cutout's subject
    #[arg(long, requires = "shading", conflicts_with = "shade_within")]
    shade_everywhere: bool,
    /// Directory for the output images [default: out/<image name>]
    #[arg(long)]
    out: Option<PathBuf>,
}

/// What defines a chart. Reading a calibration chart back needs exactly the
/// options it was written with.
#[derive(Args)]
struct ChartArgs {
    #[command(flatten)]
    library: LibraryArgs,
    #[command(flatten)]
    stack: StackArgs,
    #[command(flatten)]
    printer: PrinterArgs,
    /// Filaments to measure, comma separated, in tool order
    #[arg(long, value_delimiter = ',', required = true)]
    filaments: Vec<String>,
    /// Filament for the dark backing [default: the darkest of --filaments]
    #[arg(long)]
    black: Option<String>,
    /// Filament for the light backing and base [default: the lightest of --filaments]
    #[arg(long)]
    white: Option<String>,
    /// Side of each patch in mm
    #[arg(long, default_value_t = 8.0)]
    patch_mm: f64,
    /// Size of one printed pixel in mm [default: the nozzle diameter]
    #[arg(long)]
    pixel_mm: Option<f64>,
}

#[derive(Args)]
struct CalibrationArgs {
    #[command(flatten)]
    chart: ChartArgs,
    /// Output file
    #[arg(long, default_value = "out/calibration.3mf")]
    out: PathBuf,
}

#[derive(Args)]
struct BacklitArgs {
    #[command(flatten)]
    chart: ChartArgs,
    /// The opening of the light panel's holder in mm, as WxH; the chart is
    /// made to fit it
    #[arg(long, default_value = "144.5x96.5", value_name = "WxH")]
    size_mm: String,
    /// The holder's slot in mm; the chart is the most whole layers that fit
    #[arg(long, default_value_t = 2.8)]
    thickness_mm: f64,
    /// Black border around the patches in mm, for the holder's slots to cover
    #[arg(long, default_value_t = 6.0)]
    border_mm: f64,
    /// Width of the black walls between patches in mm
    #[arg(long, default_value_t = 1.6)]
    wall_mm: f64,
    /// Hold only stacks as thick as a rear-lit print's dark parts, in
    /// patches twice --patch-mm wide: the walls take light out of a thick
    /// stack near them, so its middle must be far from any wall
    #[arg(long)]
    thick: bool,
    /// Output file; the chart's description is written beside it
    #[arg(long, default_value = "out/backlit.3mf")]
    out: PathBuf,
}

#[derive(Args)]
struct BacklitReadArgs {
    /// Photo of the chart lit from behind in a dark room, its first row
    /// at the top and its open wells toward the camera. Join bracketed
    /// raw exposures with tools/develop_backlit.py
    photo: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    /// Chart description written by `photogen backlit`
    #[arg(long, default_value = "out/backlit.json")]
    chart: PathBuf,
    /// The chart's filaments, comma separated, in the order they were
    /// given to `photogen backlit`
    #[arg(long, value_delimiter = ',', required = true)]
    filaments: Vec<String>,
    /// Share of the light a well turns back that the panel returns, used
    /// in the comparison with the model
    #[arg(long, default_value_t = 0.0)]
    panel_return: f64,
    /// Share of each well's width that is read, about its middle. Two
    /// readings of a thick well with different shares agree when its
    /// middle is clear of the walls' shade
    #[arg(long, default_value_t = 0.5)]
    core: f64,
    /// Directory for the reading and a picture of where each well was read
    #[arg(long, default_value = "out/backlit-read")]
    check: PathBuf,
}

#[derive(Args)]
struct RearLitArgs {
    image: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    #[command(flatten)]
    printer: PrinterArgs,
    /// Filaments to print with, comma separated: first the white that
    /// carries the picture's tones and lies toward the light, then the
    /// colors in the order they are laid on it
    #[arg(long, value_delimiter = ',', required = true)]
    filaments: Vec<String>,
    /// Print only part of the image: its left, top, right and bottom edges
    /// as fractions of the image's width and height
    #[arg(long, value_name = "L,T,R,B")]
    crop: Option<String>,
    /// The opening of the light panel's holder in mm, as WxH; the print is
    /// made to fit it, the picture trimmed to its shape
    #[arg(long, default_value = "144.5x96.5", value_name = "WxH")]
    size_mm: String,
    /// The holder's slot in mm; the print is at most the whole layers that fit
    #[arg(long, default_value_t = 2.8)]
    thickness_mm: f64,
    /// Dark frame around the picture in mm, for the holder's slots to cover
    #[arg(long, default_value_t = 6.0)]
    border_mm: f64,
    /// White under every pixel in mm, to hide the lamps: the first layer
    /// plus whole layers
    #[arg(long, default_value_t = 0.52)]
    base_mm: f64,
    /// Height of each layer in mm
    #[arg(long, default_value_t = 0.08)]
    layer_height: f64,
    /// First layer height the slicer will use, in mm [default: half the nozzle]
    #[arg(long)]
    first_layer: Option<f64>,
    /// Size of one printed pixel in mm [default: the nozzle diameter]
    #[arg(long)]
    pixel_mm: Option<f64>,
    /// How strongly each pixel is held to its neighbours' layers; 0 is off
    #[arg(long, default_value_t = 1.0)]
    smoothness: f32,
    /// The share of the light the print turns back that the panel returns
    #[arg(long, default_value_t = 0.0)]
    panel_return: f64,
    /// Smallest region of one filament in a layer, in mm²; smaller ones
    /// are given to a neighbouring filament. 0 keeps every region
    #[arg(long, default_value_t = 1.0)]
    min_region: f64,
    /// How much color error (2 is just visible) one more layer of height
    /// is worth: higher makes tone from thin color, lower from thick white
    #[arg(long, default_value_t = 0.1)]
    height_cost: f32,
    /// How much color error one layer of white more or fewer than the
    /// columns within 2 mm hold is worth: it keeps a tone from being made
    /// of thick white beside thin white under more color, which print as
    /// specks. 0 lets every pixel choose alone
    #[arg(long, default_value_t = 1.0)]
    even_carrier: f32,
    /// A shading map of the image: a picture of the light falling on the
    /// scene, brighter where lit and darker in shade (`uv run
    /// tools/shading_map.py` makes one). Hard shadows are then lifted
    /// before planning, so that a shaded face is not a thick dark patch
    #[arg(long, value_name = "FILE")]
    shading: Option<PathBuf>,
    /// With --shading: how much of the shading the picture keeps, from 1
    /// (the photo as it is) to 0 (as if evenly lit)
    #[arg(long, value_name = "SHARE", default_value_t = job::SHADING_KEPT_WITH_MAP, requires = "shading")]
    shading_kept: f32,
    /// With --shading: a mask of the image's subject, to lift shade on the
    /// subject only; a shading map calls the sky dark, and lifting it
    /// bleaches the sky
    #[arg(long, value_name = "FILE", requires = "shading")]
    shade_within: Option<PathBuf>,
    /// Output file; pictures of the plan are written beside it
    #[arg(long, default_value = "out/rearlit.3mf")]
    out: PathBuf,
    /// Also say how the same plan looks lit by other measured optics: the
    /// plan is made with --calibration, and its lit picture by this file
    /// is written beside the first, to hold a new calibration against a
    /// print already made
    #[arg(long, value_name = "FILE")]
    seen_with: Option<PathBuf>,
}

#[derive(Args)]
struct CalibrateArgs {
    #[command(flatten)]
    chart: ChartArgs,
    /// Photo of the printed chart, taken from above on white paper. A
    /// camera's JPEG has a contrast curve that skews the readings: develop
    /// a raw file with tools/develop_raw.py instead
    photo: PathBuf,
    /// The chart's four outer corners in the photo, in pixels, as
    /// "x,y x,y x,y x,y": top-left, top-right, bottom-right, bottom-left
    /// of the chart as laid out (first filament's row at the top)
    #[arg(long, required = true, num_args = 4, value_name = "X,Y")]
    corners: Vec<String>,
    /// Reflectance assumed for the white paper under the chart
    #[arg(long, default_value_t = 0.85)]
    paper_reflectance: f64,
    /// Calibration file to write; measurements already in it are kept
    #[arg(long, default_value = "calibration.json")]
    out: PathBuf,
    /// Directory for images that show how the photo was read
    #[arg(long, default_value = "out/calibrate")]
    check: PathBuf,
}

#[derive(Args)]
struct ValidationArgs {
    #[command(flatten)]
    chart: ChartArgs,
    /// Output file; the chart's description is written beside it
    #[arg(long, default_value = "out/validation.3mf")]
    out: PathBuf,
}

#[derive(Args)]
struct ValidateArgs {
    /// Photo of the printed chart, taken from above on white paper with the
    /// strip of tool numbers at the bottom. Develop a raw file with
    /// tools/develop_raw.py rather than using a camera's JPEG
    photo: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    /// Chart description written by `photogen validation`
    #[arg(long, default_value = "out/validation.chart.json")]
    chart: PathBuf,
    /// The chart's four outer corners in the photo, in pixels, as
    /// "x,y x,y x,y x,y": top-left, top-right, bottom-right, bottom-left
    #[arg(long, required = true, num_args = 4, value_name = "X,Y")]
    corners: Vec<String>,
    /// Reflectance assumed for the white paper under the chart
    #[arg(long, default_value_t = 0.85)]
    paper_reflectance: f64,
    /// Directory for images that show how the photo was read
    #[arg(long, default_value = "out/validate")]
    check: PathBuf,
}

#[derive(Args)]
struct ProjectArgs {
    /// A print exported by photogen: its 3MF
    file: PathBuf,
    /// Unpack what the print was planned from into this folder: the photo,
    /// its maps, the levels, the settings and the filaments as they were
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// A folder to look in for the pictures of a print exported without
    /// them (`--without-pictures`, or the app's "Photo in the file"
    /// unticked), by the names their files had; only the very pictures the
    /// print was planned from are taken
    #[arg(long, value_name = "DIR")]
    pictures: Option<PathBuf>,
}

#[derive(Args)]
struct SheetArgs {
    /// The prints to lay out, left to right and top to bottom: each one's
    /// exported 3MF, or the .print.json that `simulate --export` writes
    /// beside it. Export them without --frame; the sheet gets one frame
    /// around them all
    #[arg(required = true, num_args = 1.., value_name = "PRINT")]
    prints: Vec<PathBuf>,
    #[command(flatten)]
    library: LibraryArgs,
    /// Prints per row
    #[arg(long, default_value_t = 2)]
    columns: usize,
    /// First layer height the slicer will use, in mm
    #[arg(long, default_value_t = 0.2)]
    first_layer: f64,
    /// Output file; the sheet's description and preview are written beside it
    #[arg(long, default_value = "out/sheet.3mf")]
    out: PathBuf,
}

#[derive(Args)]
struct CompareArgs {
    /// Photo of the print, taken from above on white paper with the strip
    /// of tool numbers at the bottom. Develop a raw file with
    /// tools/develop_raw.py rather than using a camera's JPEG
    photo: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    /// The print: its exported 3MF, or the description written beside it
    /// (NAME.print.json) by `simulate --export --frame` or `sheet`
    #[arg(long, value_name = "FILE")]
    print: PathBuf,
    /// The print's four outer corners in the photo, in pixels, as
    /// "x,y x,y x,y x,y": top-left, top-right, bottom-right, bottom-left
    #[arg(long, required = true, num_args = 4, value_name = "X,Y")]
    corners: Vec<String>,
    /// Reflectance assumed for the white paper under the print
    #[arg(long, default_value_t = 0.85)]
    paper_reflectance: f64,
    /// Directory for images and tables that show how the photo compares
    #[arg(long, default_value = "out/compare")]
    check: PathBuf,
}

#[derive(Args)]
struct FitArgs {
    /// Readings to fit together: the reading.json that `calibrate` and
    /// `validate` each write beside their check images. The first sets the
    /// brightness scale, so list the best-lit photo first
    #[arg(num_args = 0.., value_name = "READING")]
    readings: Vec<PathBuf>,
    /// Readings of backlit charts to fit along with them: the
    /// reading.json that `backlit-read` writes
    #[arg(long, num_args = 1.., value_name = "READING")]
    backlit: Vec<PathBuf>,
    /// Share of the light a backlit well turns back that the panel returns
    #[arg(long, default_value_t = 0.0)]
    panel_return: f64,
    /// Keep the absorption and scattering this calibration file holds, and
    /// fit from the backlit readings only how unevenly each filament
    /// absorbs each channel, which is what thick stacks lit from behind
    /// show. What the filaments are predicted to look like from the front
    /// is not changed. Takes no front-lit readings; --out gets this file's
    /// measurements with the result added
    #[arg(long, value_name = "FILE")]
    held: Option<PathBuf>,
    /// Filament library, photogen's own or a HueForge library JSON
    /// [default: your own library, or HueForge's personal one if you have not made one]
    #[arg(long)]
    library: Option<PathBuf>,
    /// Calibration file to write; measurements already in it for other
    /// filaments are kept
    #[arg(long, default_value = "calibration.json")]
    out: PathBuf,
}

#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Flat,
    Relief,
}

#[derive(Clone, Copy, ValueEnum)]
enum BorderHeightArg {
    /// Rising and falling with the subject beside it, gently along its length
    Follow,
    /// One height all the way round
    Level,
}

#[derive(Clone, Copy, ValueEnum)]
enum HangArg {
    /// Nothing to hang it by
    None,
    /// A round hole through the piece, inside its outline
    Hole,
    /// A ring outside the outline, joined to it
    Loop,
    /// The outline swelling into a rounded tab round a hole, with fillets
    /// where it meets the outline
    Tab,
}

#[derive(Clone, Copy, ValueEnum)]
enum Steep {
    /// A slope, a layer at a time, as the depth map gives it
    Slope,
    /// One cliff half way across each steep part, level up to it on either side
    Cliff,
    /// One cliff along the strongest edge in the picture within each steep part
    Edge,
}

#[derive(Clone, Copy, ValueEnum)]
enum Order {
    /// Any filament in any layer: the most colors, the most fragmented layers
    Free,
    /// Each filament forms one slab per pixel, in the best single order for the image
    Slabs,
}

#[derive(Args)]
struct SuggestArgs {
    image: PathBuf,
    #[command(flatten)]
    library: LibraryArgs,
    #[command(flatten)]
    stack: StackArgs,
    #[command(flatten)]
    printer: PrinterArgs,
    /// Filaments per set [default: as many as the printer holds]
    #[arg(long)]
    count: Option<usize>,
    /// Filaments every set must include, comma separated
    #[arg(long, value_delimiter = ',')]
    require: Vec<String>,
    /// Consider filaments not marked as owned
    #[arg(long)]
    include_unowned: bool,
    /// Number of sets to show
    #[arg(long, default_value_t = 5)]
    top: usize,
    /// Judge only part of the image: its left, top, right and bottom edges
    /// as fractions of the image's width and height
    #[arg(long, value_delimiter = ',', num_args = 4, value_name = "L,T,R,B")]
    crop: Option<Vec<f64>>,
    /// Judge only the image's subject, for a print cut out to it, or one
    /// object's part of the picture, for filaments of its own on a level:
    /// a grayscale image, white where the subject is
    #[arg(long, value_name = "FILE")]
    keep: Option<PathBuf>,
    /// Leave out of the judging what other filaments print: a grayscale
    /// image, white where they do. For the print's own filaments, each
    /// object on a level with filaments of its own; for an object given
    /// with --keep, each later object lying over it. Repeat for each
    #[arg(long, value_name = "FILE")]
    leave_out: Vec<PathBuf>,
    /// Also say what could be bought: which one filament of Polymaker's
    /// published list would improve the best set most, and what kind of
    /// filament from any maker would
    #[arg(long, conflicts_with = "include_unowned")]
    buy: bool,
}

fn load_library(args: &LibraryArgs) -> Result<Library> {
    let (library, unmatched) = photogen_io::load_library(args.library.as_deref(), args.calibration.as_deref())?;
    for label in unmatched {
        println!("note: calibration for {label} matches no filament in the library");
    }
    Ok(library)
}

fn describe(f: &Filament) -> String {
    let source = if f.measured.is_some() { "  measured" } else { "" };
    format!("{:<34} {}  TD {:<5} {}{source}{}", f.label(), to_hex(f.color), f.td_mm, f.material, readings_words(f))
}

/// The TD1S readings kept with a filament, and how far they agree; nothing
/// when there are none.
fn readings_words(f: &Filament) -> String {
    let Some(agreed) = f.agreement() else {
        return String::new();
    };
    let count = match f.readings.len() {
        1 => "1 TD1S reading".to_string(),
        n => format!("{n} TD1S readings"),
    };
    let aside = match agreed.set_aside.len() {
        0 => String::new(),
        n => format!(", {n} set aside"),
    };
    match agreed.settled() {
        true => format!(
            "  ({count}: {} agree on TD {} {}{aside})",
            agreed.agreeing.len(),
            agreed.td_mm,
            to_hex(agreed.color)
        ),
        false => format!("  ({count}, not settled: {} of {} agree)", agreed.agreeing.len(), agreed.needed),
    }
}

fn filaments(args: &LibraryArgs) -> Result<()> {
    for f in &load_library(args)?.filaments {
        println!("{}{}", describe(f), if f.owned { "" } else { "  (not owned)" });
    }
    Ok(())
}

/// Maps a color error to a heat color: black at 0, through red and yellow,
/// to white at `full_scale` and beyond.
fn heat(error: f32, full_scale: f32) -> [u8; 3] {
    let t = (error / full_scale).clamp(0.0, 1.0) * 3.0;
    [t, t - 1.0, t - 2.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Color error shown as full scale in the error image.
const ERROR_FULL_SCALE: f32 = 30.0;

/// Colors for the map of which ramp each pixel uses.
const RAMP_COLORS: [[u8; 3]; 8] = [
    [230, 159, 0], [86, 180, 233], [0, 158, 115], [240, 228, 66],
    [0, 114, 178], [213, 94, 0], [204, 121, 167], [120, 120, 120],
];

/// Photo samples per chart pixel in the calibration check images.
const CHECK_SCALE: usize = 4;

/// Color of the sampled-area outlines in the calibration check image.
const OUTLINE: [u8; 3] = [255, 0, 255];

/// Resolves filament queries against the library, in the order given.
fn select_filaments(library: &Library, queries: &[String]) -> Result<Vec<Filament>> {
    let mut set: Vec<Filament> = Vec::new();
    for query in queries {
        let filament = &library.filaments[library.find(query)?];
        if set.contains(filament) {
            bail!("{} is listed twice", filament.label());
        }
        set.push(filament.clone());
    }
    Ok(set)
}

/// Position within `set` of the filament a query names.
fn position_in(library: &Library, set: &[Filament], query: &str, flag: &str) -> Result<usize> {
    let wanted = &library.filaments[library.find(query)?];
    set.iter().position(|f| f == wanted).with_context(|| format!("{flag} must be one of --filaments"))
}

/// Writes a print as 3MF and says how the slicer must be set up for it.
/// The slicer cuts at its own layer heights, so the base slab has to end
/// exactly on one of its layer boundaries.
fn check_base(stack: &StackArgs) -> Result<()> {
    if !base_fits_layers(stack.base_thickness(), stack.first_layer(), stack.layer_height) {
        bail!(
            "a {} mm base is not a {} mm first layer plus whole {} mm layers; adjust --base-thickness, --first-layer or --layer-height",
            stack.base_thickness(),
            stack.first_layer(),
            stack.layer_height
        );
    }
    Ok(())
}

/// Writes a print's 3MF and says how to slice it.
fn write_print(volume: &PrintVolume, bytes: &[u8], set: &[Filament], path: &Path, stack: &StackArgs) -> Result<()> {
    write_3mf_file(bytes, path)?;
    // The extent of what is printed, which for a cutout is less than its rectangle.
    let printed = |i: usize| volume.layers.iter().any(|layer| layer.cells[i] != EMPTY);
    let (mut xs, mut ys) = ([usize::MAX, 0], [usize::MAX, 0]);
    for i in (0..volume.width * volume.height).filter(|&i| printed(i)) {
        let (x, y) = (i % volume.width, i / volume.width);
        (xs, ys) = ([xs[0].min(x), xs[1].max(x + 1)], [ys[0].min(y), ys[1].max(y + 1)]);
    }
    println!(
        "Wrote {} ({:.0} x {:.0} x {:.2} mm, {:.1} MB)",
        path.display(),
        xs[1].saturating_sub(xs[0]) as f64 * volume.pixel_mm,
        ys[1].saturating_sub(ys[0]) as f64 * volume.pixel_mm,
        volume.thickness_mm(),
        bytes.len() as f64 / 1e6
    );
    println!(
        "Slice with layer height {} mm, first layer height {} mm and 100% infill{}",
        stack.layer_height,
        stack.first_layer(),
        if set.is_empty() { "." } else { ", and load:" }
    );
    for (i, f) in set.iter().enumerate() {
        println!("  filament {}: {}", i + 1, f.label());
    }
    Ok(())
}

fn export_print(volume: &PrintVolume, set: &[Filament], title: &str, path: &Path, stack: &StackArgs) -> Result<()> {
    check_base(stack)?;
    let names: Vec<String> = set.iter().map(Filament::label).collect();
    write_print(volume, &write_3mf(volume, &names, title)?, set, path, stack)
}

fn simulate(args: &SimulateArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let printer = args.printer.printer()?;
    let mut set = select_filaments(&library, &args.filaments)?;
    printer::note_swaps(set.len(), &printer);
    printer::note_nozzle(&printer);
    let stack = &args.stack.for_printer(&printer);
    let heights = Settings { first_layer_mm: stack.first_layer(), layer_height_mm: stack.layer_height, printer: printer.clone(), ..Settings::default() };
    if let Some(warning) = job::layer_warning(&heights) {
        println!("Warning: {warning}");
    }
    let own_count = set.len();
    let base = match &args.base {
        Some(query) => position_in(&library, &set, query, "--base")?,
        None => 0,
    };

    let source = load_image(&args.image)?;
    let crop = match &args.crop {
        Some(crop) => {
            let usage = "--crop takes left,top,right,bottom as fractions of the image, such as 0.2,0.2,0.7,0.7";
            let edges: Vec<f64> = crop.split(',').map(|v| v.trim().parse()).collect::<Result<_, _>>().context(usage)?;
            let &[left, top, right, bottom] = edges.as_slice() else { bail!(usage) };
            if !(0.0 <= left && left < right && right <= 1.0 && 0.0 <= top && top < bottom && bottom <= 1.0) {
                bail!(usage);
            }
            Some([left, top, right, bottom])
        }
        None => None,
    };
    let hang_at = match &args.hang_at {
        Some(at) => {
            let usage = "--hang-at takes x,y as fractions of the image's width and height, such as 0.5,0.1";
            let point: Vec<f64> = at.split(',').map(|v| v.trim().parse()).collect::<Result<_, _>>().context(usage)?;
            let &[x, y] = point.as_slice() else { bail!(usage) };
            Some([x, y])
        }
        None => None,
    };
    // A levels file's levels first, then each --level, a mask and a height
    // split at the last colon so that a path with a drive letter reads
    // whole, named after its file.
    let mut saved = match &args.levels {
        Some(path) => photogen_io::levels::read_levels(path)?,
        None => Vec::new(),
    };
    for level in &args.level {
        let usage = || format!("--level takes a mask and a height in mm, such as frog.png:2, not {level:?}");
        let (path, mm) = level.rsplit_once(':').with_context(usage)?;
        let height_mm: f64 = mm.trim().parse().with_context(usage)?;
        let mask = load_mask(Path::new(path)).with_context(|| format!("reading the level mask {path}"))?;
        let name = Path::new(path).file_stem().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
        saved.push(SavedLevel::new(name, height_mm, mask));
    }
    // A level's own filaments, by its name or its number; the first named
    // makes its slab, as the first of --filaments makes the print's base.
    for own in &args.level_filaments {
        let usage = || format!("--level-filaments takes a level and its filaments, such as frog=\"cotton white,red\", not {own:?}");
        let (level, names) = own.split_once('=').with_context(usage)?;
        let level = level.trim();
        let at = match saved.iter().position(|l| l.name == level) {
            Some(at) => at,
            None => level.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|&n| n < saved.len()).with_context(|| {
                let names: Vec<&str> = saved.iter().map(|l| l.name.as_str()).collect();
                format!("--level-filaments names the level {level:?}; the levels are {}, or their numbers from 1", names.join(", "))
            })?,
        };
        let filaments: Vec<String> = names.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        if filaments.is_empty() {
            bail!(usage());
        }
        saved[at].filaments = Some(SavedSet { filaments, ..SavedSet::default() });
    }
    // The print's own filaments first, then whatever the levels add.
    let levels = photogen_io::levels::with_filaments(&saved, &library, &mut set)?;
    // An exported print keeps its levels with what else it was planned from.
    let kept_levels = if args.export.is_some() { photogen_io::levels::with_labels(&saved, &levels, &set) } else { Vec::new() };
    let objects: Vec<SubjectMask> = saved.into_iter().map(|l| l.mask).collect();
    let print_set = (set.len() > own_count).then_some(own_count);
    let print = &set[..own_count];
    let covered = args.cover.iter().map(|query| position_in(&library, print, query, "--cover")).collect::<Result<Vec<_>>>()?;
    if !covered.is_empty() && matches!(args.mode, Mode::Relief) {
        bail!("--cover applies to flat prints; a relief's columns stop at every height, so any layer can be on top");
    }
    let border_filament = match &args.border_filament {
        Some(query) => Some(position_in(&library, &set, query, "--border-filament")?),
        None => None,
    };
    let settings = Settings {
        mode: match args.mode {
            Mode::Flat => job::Mode::Flat,
            Mode::Relief => job::Mode::Relief,
        },
        crop,
        width_mm: args.width_mm,
        pixel_mm: args.pixel_mm,
        base,
        cover: covered.clone(),
        order: match args.order {
            Order::Free => job::Order::Free,
            Order::Slabs => job::Order::Slabs,
        },
        layers: stack.layers,
        layer_height_mm: stack.layer_height,
        base_thickness_mm: stack.base_thickness(),
        first_layer_mm: stack.first_layer(),
        fit_lightness: !args.no_fit_lightness,
        shading_kept: if args.shading.is_some() { args.shading_kept } else { 1.0 },
        shade_everywhere: args.shade_everywhere,
        dither: args.dither,
        smoothness: args.smoothness,
        min_region_mm2: args.min_region,
        ramps: args.ramps,
        height_smoothness: args.height_smoothness,
        texture_mm: if args.depth.is_some() { args.texture } else { 0.0 },
        texture_smoothing_mm: args.texture_smoothing,
        texture_step_layers: args.texture_steps,
        texture_steep: match args.texture_steep {
            Steep::Slope => texture::Steep::Slope,
            Steep::Cliff => texture::Steep::Cliff,
            Steep::Edge => texture::Steep::Edge,
        },
        levels,
        cutout: args.keep.is_some(),
        cutout_min_width_mm: args.min_width,
        border_mm: args.border,
        border_filament,
        border_height: match args.border_height {
            BorderHeightArg::Follow => BorderHeight::Follow,
            BorderHeightArg::Level => BorderHeight::Level,
        },
        border_rise: args.border_rise,
        fit_to_subject: args.fit_subject,
        smooth_outline: !args.stepped_outline,
        hang: match args.hang {
            HangArg::None => Hang::None,
            HangArg::Hole => Hang::Hole,
            HangArg::Loop => Hang::Loop,
            HangArg::Tab => Hang::Tab,
        },
        hang_at,
        hole_mm: args.hole,
        loop_width_mm: args.loop_width,
        tab_wall_mm: args.tab_wall,
        tab_blend_mm: args.tab_blend,
        tab_least_mm: args.tab_least,
        printer,
        print_set,
        rear_lit: RearLitSettings::default(),
    };
    if args.depth.is_some() && matches!(args.mode, Mode::Relief) {
        bail!("--depth applies to flat prints; a relief's height already carries its tones");
    }
    if args.keep.is_some() && args.frame {
        bail!("--frame cannot surround a cutout: the frame would be a loose ring around a loose piece");
    }
    let maps = Maps {
        depth: args.depth.as_deref().map(load_depth).transpose()?,
        shading: args.shading.as_deref().map(load_shading).transpose()?,
        keep: args.keep.as_deref().or(args.shade_within.as_deref()).map(load_mask).transpose()?,
        objects,
    };
    let planned = job::run(&source, &maps, &set, &settings)?;
    let Planned { size, config, plan, model, stats, .. } = &planned;
    let scaled = &planned.source;
    let pixel_mm = size.pixel_mm;

    let layers = match &planned.detail {
        Detail::Flat { .. } => format!("{} color layers", config.color_layers),
        Detail::Relief { .. } => format!("relief of up to {} layers", config.color_layers),
    };
    // Where texture or relief makes the piece taller than its base and
    // color layers, its height in all, as the export gives it.
    let tall = planned.total_height_mm().map_or(String::new(), |t| format!(" x {t:.2}"));
    match planned.piece_px() {
        // A cutout's size is the piece's, not its rectangle's.
        Some([left, top, right, bottom]) => println!(
            "Print: a piece {:.1} x {:.1}{tall} mm, {} x {} px at {} mm, cut from {:.0} x {:.0} mm; {layers} of {} mm on a {} mm base",
            (right - left) as f64 * pixel_mm,
            (bottom - top) as f64 * pixel_mm,
            right - left,
            bottom - top,
            pixel_mm,
            size.width_mm(),
            size.height_mm(),
            config.layer_height_mm,
            config.base_thickness_mm
        ),
        None => println!(
            "Print: {:.0} x {:.0}{tall} mm, {} x {} px at {} mm, {layers} of {} mm on a {} mm base",
            size.width_mm(),
            size.height_mm(),
            size.width_px,
            size.height_px,
            pixel_mm,
            config.layer_height_mm,
            config.base_thickness_mm
        ),
    }
    println!("Filaments:");
    for (i, f) in set.iter().enumerate() {
        println!("  {}{}", describe(f), if i == base { "  (base)" } else { "" });
    }

    let mut extra_images = Vec::new();
    if let Some(rise) = &planned.texture {
        let tallest = rise.iter().copied().max().unwrap_or(0);
        // Averaged over the subject alone when the rest is cut away.
        let subject: Vec<u8> = match &planned.cutout {
            Some(parts) => rise.iter().zip(parts).filter(|&(_, &p)| p == Part::Kept).map(|(&h, _)| h).collect(),
            None => rise.clone(),
        };
        let mean = subject.iter().map(|&h| f64::from(h)).sum::<f64>() / subject.len() as f64;
        if let Some(line) = planned.levels_line(&settings.levels) {
            println!("{line}");
        }
        for line in planned.sets_lines(&settings.levels, &set) {
            println!("{line}");
        }
        if let (Some(errors), true) = (planned.level_errors(), settings.levels.len() < 12) {
            let named: Vec<String> = errors
                .iter()
                .enumerate()
                .map(|(i, e)| match i.checked_sub(1).map(|l| settings.levels[l].name.as_str()) {
                    None => format!("the ground {e:.1}"),
                    Some("") => format!("level {i} {e:.1}"),
                    Some(name) => format!("{name} {e:.1}"),
                })
                .collect();
            println!("Mean color error vs source image by level: {}", named.join("; "));
        }
        println!(
            "{}: the base rises up to {tallest} layers ({:.2} mm) under the colors, {:.2} mm on average",
            if planned.levels.is_some() { "Levels and texture" } else { "Texture" },
            f64::from(tallest) * config.layer_height_mm,
            mean * config.layer_height_mm
        );
        if let Some(edges) = planned.step_edges() {
            let share = |n: usize| 100.0 * n as f64 / edges.steps.max(1) as f64;
            println!(
                "Steps of {} layers or more: {} between neighbouring pixels; {:.0}% on an edge in the picture \
                 (a color change of {} or more, as {:.0}% of all neighbours are), {:.0}% within 2 px of one; \
                 those off an edge {:.1} px from one on average",
                job::STEP_MEASURED_LAYERS,
                edges.steps,
                share(edges.on_edge),
                job::EDGE_MEASURED,
                100.0 * edges.edge_share,
                share(edges.near_edge),
                edges.mean_off_px
            );
        }
        let map: Vec<u8> = rise.iter().map(|&h| (255 * u32::from(h) / u32::from(tallest.max(1))) as u8).collect();
        let map = image::GrayImage::from_raw(plan.width as u32, plan.height as u32, map).expect("buffer matches dimensions");
        extra_images.push(("texture.png", image::DynamicImage::ImageLuma8(map)));
    }
    if let Some(shaded) = planned.shaded() {
        extra_images.push(("shaded.png", image::DynamicImage::ImageRgb8(to_rgb_image(&shaded))));
    }
    if let (Some(parts), Some((share, pieces))) = (&planned.cutout, planned.cutout_summary()) {
        let border = job::border_in_force(&settings, &set);
        let edge = if args.border > 0.0 {
            format!("with a {} mm border of {}", args.border, set[border].name)
        } else {
            "with no border".to_string()
        };
        println!(
            "Cutout: the subject is {:.1}% of the image, in {pieces} piece{}, {edge}; parts under {} mm wide dropped",
            100.0 * share,
            if pieces == 1 { "" } else { "s" },
            args.min_width
        );
        if let Some(words) = planned.hang_words() {
            println!("{words}");
        }
        for warning in job::width_warnings(&settings) {
            println!("Warning: {}", warning.words);
        }
        if let Some(warning) = planned.tab_warning() {
            println!("Warning: {}", warning.words);
        }
        // The subject as it is in the image, the border and loop in their
        // filament, and what is cut away hatched, as empty space is in the
        // layer pictures.
        let ring = if args.border > 0.0 { border } else { base };
        let rgb: Vec<u8> = parts
            .iter()
            .enumerate()
            .flat_map(|(i, part)| match part {
                Part::Kept => linear_to_srgb8(planned.source.pixels[i]),
                Part::Border => set[border].color,
                Part::Loop => set[ring].color,
                Part::Discarded if (i % plan.width + i / plan.width) % 4 == 0 => [96; 3],
                Part::Discarded => [48; 3],
            })
            .collect();
        let map = RgbImage::from_raw(plan.width as u32, plan.height as u32, rgb).expect("buffer matches dimensions");
        extra_images.push(("cutout.png", image::DynamicImage::ImageRgb8(map)));
    }
    match &planned.detail {
        Detail::Flat { colors, lightness: [dark, light], slab_order } => {
            if let Some(order) = slab_order {
                let names: Vec<&str> = order.iter().map(|&f| set[f].name.as_str()).collect();
                println!("Slab order, bottom to top: {}", names.join(", "));
            }
            if !covered.is_empty() {
                let names: Vec<&str> = covered.iter().map(|&f| set[f].name.as_str()).collect();
                println!("Never on top: {}", names.join(", "));
            }
            println!(
                "Printable colors: {colors} distinct, lightness {:.0}-{:.0} of 100 as seen",
                dark * 100.0,
                light * 100.0
            );
        }
        Detail::Relief { ramps, ramp_of, heights } => {
            // Counted over the image alone: a cutout's subject.
            let usage = planned.relief_use().expect("a relief");
            println!("Ramps, bottom to top, up to the tallest column that uses each:");
            for (r, ramp) in ramps.iter().enumerate() {
                let (members, tallest) = usage.ramps[r];
                let tallest = usize::from(tallest);
                let mut slabs: Vec<(u8, usize)> = Vec::new();
                for &f in &ramp[..tallest] {
                    match slabs.last_mut() {
                        Some((last, n)) if *last == f => *n += 1,
                        _ => slabs.push((f, 1)),
                    }
                }
                let text: Vec<String> = slabs.iter().map(|&(f, n)| format!("{n} x {}", set[f as usize].name)).collect();
                println!(
                    "  {}: {:.0}% of the image; {}",
                    r + 1,
                    100.0 * members as f64 / usage.pixels as f64,
                    if text.is_empty() { "bare base".to_string() } else { text.join(", ") }
                );
            }
            println!(
                "Relief height: mean {:.2} mm, tallest {:.2} mm above the base",
                usage.mean_height * config.layer_height_mm,
                f64::from(usage.tallest) * config.layer_height_mm
            );
            let dims = (plan.width as u32, plan.height as u32);
            let height_map: Vec<u8> = heights.iter().map(|&h| (255 * usize::from(h) / config.color_layers) as u8).collect();
            // Pixels on no ramp, a cutout's border and what it cuts away, are
            // drawn dark, as empty space is elsewhere.
            let ramp_map: Vec<u8> = ramp_of
                .iter()
                .flat_map(|&k| if k == job::NO_RAMP { [48; 3] } else { RAMP_COLORS[k as usize % RAMP_COLORS.len()] })
                .collect();
            extra_images.extend([
                ("height.png", image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(dims.0, dims.1, height_map).expect("buffer matches dimensions"))),
                ("ramps.png", image::DynamicImage::ImageRgb8(RgbImage::from_raw(dims.0, dims.1, ramp_map).expect("buffer matches dimensions"))),
            ]);
        }
    }
    println!(
        "Colors are judged as the print is seen: the {:.1}% that its darkest tone reflects is taken for black",
        100.0 * model.black_level()
    );
    if settings.shading_kept < 1.0 {
        let place = match (&maps.keep, settings.shade_everywhere) {
            (Some(_), false) => "on the subject only",
            _ => "over the whole picture",
        };
        println!(
            "Shadows are lifted {place}: {:.0}% of the shading is kept, and the source shown and judged is the picture so lit",
            100.0 * settings.shading_kept
        );
    }
    println!("Distinct stacks used by this image: {}", stats.stacks_used);
    for (name, e) in [("source image", &stats.vs_source), ("fitted target", &stats.vs_target)] {
        println!(
            "Color error vs {name}: mean {:.1}, median {:.1}, 95% under {:.1}, worst {:.1}",
            e.mean, e.median, e.p95, e.max
        );
    }
    println!("Layers, bottom to top (regions under {SMALL_REGION_MM2} mm² count as small):");
    for (i, layer) in stats.layers.iter().enumerate() {
        let total = plan.width * plan.height;
        let printed: usize = layer.pixels.iter().sum();
        let mut shares: Vec<String> = set
            .iter()
            .zip(&layer.pixels)
            .filter(|&(_, &n)| n > 0)
            .map(|(f, &n)| format!("{} {:.0}%", f.name, 100.0 * n as f64 / total as f64))
            .collect();
        if printed < total {
            shares.push(format!("empty {:.0}%", 100.0 * (total - printed) as f64 / total as f64));
        }
        println!(
            "  {}: {} regions, {} small; {}",
            i + 1,
            layer.regions,
            layer.small_regions,
            shares.join(", ")
        );
    }
    println!(
        "Total: {} regions, {} small; {} tool changes in color layers",
        stats.regions(),
        stats.small_regions(),
        stats.tool_changes()
    );
    if let Some(note) = settings.printer.changes_note() {
        println!("{note}");
    }
    match &planned.schedule {
        Some(schedule) if schedule.pauses() > 0 => {
            let volume = planned.volume();
            let labels: Vec<String> = set.iter().map(Filament::label).collect();
            let sheet = Sheet::of(schedule, &volume, &labels, &settings.printer, settings.first_layer_mm);
            for line in sheet.pause_lines() {
                println!("{line}");
            }
        }
        Some(_) => {}
        None => println!(
            "No loading prints this: some layer needs more filaments at once than the {} holds. \
             Give a level filaments of its own (--level-filaments) to change them at a pause.",
            settings.printer.name
        ),
    }

    let out = match &args.out {
        Some(dir) => dir.clone(),
        None => Path::new("out").join(args.image.file_stem().context("image path has no file name")?),
    };
    std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;

    let predicted = planned.predicted();
    to_rgb_image(&predicted).save(out.join("predicted.png"))?;

    let mut compare = RgbImage::new(2 * scaled.width as u32, scaled.height as u32);
    image::imageops::replace(&mut compare, &to_rgb_image(scaled), 0, 0);
    image::imageops::replace(&mut compare, &to_rgb_image(&predicted), scaled.width as i64, 0);
    compare.save(out.join("compare.png"))?;
    // What a calibrated photo of the print should show, for setting beside one.
    to_rgb_image(&planned.measured()).save(out.join("measured.png"))?;

    let errors = planned.errors();
    let error_rgb: Vec<u8> = errors.iter().flat_map(|&e| heat(e, ERROR_FULL_SCALE)).collect();
    RgbImage::from_raw(plan.width as u32, plan.height as u32, error_rgb)
        .expect("buffer matches dimensions")
        .save(out.join("error.png"))?;

    for (name, image) in &extra_images {
        image.save(out.join(name))?;
    }
    for layer in 0..plan.depth {
        // Empty space is drawn as a hatch so it cannot pass for a filament.
        let rgb: Vec<u8> = plan
            .layer(layer)
            .iter()
            .enumerate()
            .flat_map(|(i, &f)| match f {
                EMPTY if (i % plan.width + i / plan.width) % 4 == 0 => [96; 3],
                EMPTY => [48; 3],
                f => set[f as usize].color,
            })
            .collect();
        RgbImage::from_raw(plan.width as u32, plan.height as u32, rgb)
            .expect("buffer matches dimensions")
            .save(out.join(format!("layer_{}.png", layer + 1)))?;
    }
    println!(
        "Wrote compare.png (source | the print as it should look), predicted.png, measured.png (as a calibrated photo should show it), error.png (white = {ERROR_FULL_SCALE}+){} \
         and layer_1..{}.png to {}",
        extra_images.iter().map(|(name, _)| format!(", {name}")).collect::<String>(),
        plan.depth,
        out.display()
    );

    if let Some(path) = &args.export {
        let title = args.image.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        check_base(stack)?;
        let mut exported = planned.export(&set, &title, args.frame)?;
        // The file keeps what it was planned from, to be opened in the app
        // or unpacked by `photogen project`.
        let name = args.image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = std::fs::read(&args.image).with_context(|| format!("reading image {}", args.image.display()))?;
        let file_name = |path: &PathBuf| path.file_name().map(|n| n.to_string_lossy().into_owned());
        let project = Project {
            title: title.clone(),
            photo: Kept::Here(Photo { name, bytes: std::sync::Arc::new(bytes) }),
            depth: maps.depth.clone().map(Kept::Here),
            depth_name: args.depth.as_ref().and_then(file_name),
            mask: maps.keep.clone(),
            shading: maps.shading.clone().map(Kept::Here),
            shading_name: args.shading.as_ref().and_then(file_name),
            levels: kept_levels,
            filaments: set.clone(),
            settings: settings.clone(),
            framed: args.frame,
        };
        exported.threemf = project.add_to(&exported.threemf, !args.without_pictures)?;
        match &exported.sheet {
            // A print that pauses, or uses a level's own filaments, is
            // loaded as its sheet says, not in the order they were given.
            Some(sheet) => {
                write_print(&exported.volume, &exported.threemf, &[], path, stack)?;
                let beside = photogen_io::sheet_path(path);
                std::fs::write(&beside, sheet.text()).with_context(|| format!("writing {}", beside.display()))?;
                println!("\n{}", sheet.text());
                println!("Wrote this sheet to {}", beside.display());
            }
            // Loaded once, each filament in the tool of its number: those
            // the printer has tools for, a level's own among them.
            None => {
                let held = if exported.schedule.is_some() { set.len().min(settings.printer.filaments) } else { set.len() };
                write_print(&exported.volume, &exported.threemf, &set[..held], path, stack)?
            }
        }
        report_description(&exported.description, &exported.preview, path)?;
    }
    Ok(())
}

/// Writes a print's description beside its 3MF, and a picture of the print
/// as the model expects it to look from above, frame and all.
fn write_description(file: &PrintFile, optics: &[Optics], path: &Path) -> Result<()> {
    report_description(file, &proof::preview(file, optics), path)
}

fn report_description(file: &PrintFile, preview: &LinearImage, path: &Path) -> Result<()> {
    let (preview, description) = photogen_io::write_description(file, preview, path)?;
    println!(
        "Wrote {} (how the print should look from above) and {} (keep it: a photo of the print is compared with it)",
        preview.display(),
        description.display()
    );
    Ok(())
}

/// A print's name, from the path of its description or of its 3MF.
fn print_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.strip_suffix(".print.json").or(name.strip_suffix(".json")).or(name.strip_suffix(".3mf")).unwrap_or(&name).to_string()
}

/// Whether a path names a 3MF.
fn is_3mf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
}

/// What was planned for a print: read from the description written beside
/// its 3MF (`NAME.print.json`), or from the exported 3MF itself, which
/// holds the same description.
fn read_print(path: &Path) -> Result<PrintFile> {
    let reading = || format!("reading print {}", path.display());
    if is_3mf(path) {
        let bytes = std::fs::read(path).with_context(reading)?;
        return photogen_io::project::description_from_3mf(&bytes).with_context(reading)?.with_context(|| {
            format!(
                "{} holds no description of its print: it was exported before prints carried theirs, or not by photogen. \
                 Give the .print.json written beside it",
                path.display()
            )
        });
    }
    let json = std::fs::read_to_string(path).with_context(reading)?;
    PrintFile::from_json(&json).with_context(reading)
}

fn project(args: &ProjectArgs) -> Result<()> {
    let bytes = std::fs::read(&args.file).with_context(|| format!("reading {}", args.file.display()))?;
    let mut project = Project::from_3mf(&bytes).with_context(|| format!("opening {}", args.file.display()))?;
    // Pictures the file names and does not hold, taken from a folder where
    // they are the very ones.
    let named: Vec<&str> = project.left_out().into_iter().map(|(what, _)| what).collect();
    if let Some(folder) = &args.pictures {
        project.find_in(folder);
    }
    let settings = &project.settings;
    println!("{}: the print {:?}, exported for the {}", args.file.display(), project.title, settings.printer.name);
    let found = |what: &str| if named.contains(&what) { format!(", not in the file; found in {}", args.pictures.as_ref().map_or_else(String::new, |f| f.display().to_string())) } else { String::new() };
    let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1e6);
    match &project.photo {
        Kept::Here(photo) => {
            let (width, height) = photo.size()?;
            println!("Photo: {} ({width} x {height} px, {}){}", photo.name, megabytes(photo.bytes.len() as u64), found("the photo"));
        }
        Kept::Named(r) => println!(
            "Photo: {}{}, not in the file (SHA-256 {})",
            r.words(),
            r.bytes.map(|bytes| format!(", {}", megabytes(bytes))).unwrap_or_default(),
            r.sha256
        ),
    }
    if let Some([left, top, right, bottom]) = settings.crop {
        println!("Crop: {left:.3},{top:.3},{right:.3},{bottom:.3} of the photo");
    }
    let size = |width: usize, height: usize| format!("{width} x {height} px");
    let named_or = |name: &Option<String>| name.as_ref().map(|name| format!("{name}, ")).unwrap_or_default();
    let mut maps = Vec::new();
    match &project.depth {
        Some(Kept::Here(d)) => maps.push(format!("a depth map ({}{}{})", named_or(&project.depth_name), size(d.width, d.height), found("the depth map"))),
        Some(Kept::Named(r)) => maps.push(format!("a depth map ({}, not in the file, SHA-256 of its values {})", r.words(), r.sha256)),
        None => {}
    }
    if let Some(mask) = &project.mask {
        maps.push(format!("a subject mask ({})", size(mask.width, mask.height)));
    }
    match &project.shading {
        Some(Kept::Here(s)) => maps.push(format!("a shading map ({}{}{})", named_or(&project.shading_name), size(s.width, s.height), found("the shading map"))),
        Some(Kept::Named(r)) => maps.push(format!("a shading map ({}, not in the file, SHA-256 of its values {})", r.words(), r.sha256)),
        None => {}
    }
    println!("Maps: {}", if maps.is_empty() { "none".to_string() } else { maps.join(", ") });
    println!(
        "Planned {:?}, {} mm wide, {} mm layers on a {} mm base, pixels of {} mm{}",
        settings.mode,
        settings.width_mm,
        settings.layer_height_mm,
        settings.base_thickness_mm,
        settings.pixel_mm.unwrap_or(settings.printer.nozzle_mm),
        if project.framed { ", exported in a frame" } else { "" }
    );
    let own = settings.print_set.unwrap_or(project.filaments.len()).min(project.filaments.len());
    println!("Filaments, as they were when it was planned (the print's own first):");
    for (i, f) in project.filaments.iter().enumerate() {
        let role = match i {
            i if i >= own => "  (a level's own)",
            i if i == settings.base => "  (the base)",
            _ => "",
        };
        let optics = if f.measured.is_some() { "measured optics" } else { "optics estimated from its color and TD" };
        println!("  {}: {}  {}  TD {} mm, {optics}{role}", i + 1, f.label(), to_hex(f.color), f.td_mm);
    }
    for (i, (level, at)) in project.levels.iter().zip(&settings.levels).enumerate() {
        let with = match &level.filaments {
            Some(set) => format!(", with its own filaments: {}", set.filaments.join(", ")),
            None => String::new(),
        };
        println!("Level {}: {:?}, {} mm above the ground{with}", i + 1, level.name, at.height_mm);
    }
    match photogen_io::project::description_from_3mf(&bytes)? {
        Some(print) => println!(
            "What was planned is in the file too ({} x {} pixels, {} distinct stacks): `photogen compare --print {}` reads it",
            print.width,
            print.height,
            print.columns.len(),
            args.file.display()
        ),
        None => println!("The file holds no description of what was planned (a print lit from behind has none)"),
    }

    let still: Vec<String> = project.left_out().into_iter().map(|(what, r)| format!("{what} {}", r.words())).collect();
    if !still.is_empty() {
        println!(
            "The file names without holding {}: give --pictures DIR, a folder that holds {}, to take {} from there",
            still.join(", "),
            if still.len() == 1 { "it under that name" } else { "them under those names" },
            if still.len() == 1 { "it" } else { "them" }
        );
    }
    let Some(out) = &args.out else {
        println!("Give --out DIR to unpack the photo, the maps, the levels, the settings and the filaments there");
        return Ok(());
    };
    std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let files = project.unpacked()?;
    for (name, bytes) in &files {
        let path = out.join(name);
        std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    }
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    println!("Wrote {} to {}", names.join(", "), out.display());
    // What `simulate` takes of them as they are; the settings are a
    // settings file, which the app's Settings panel loads.
    let given: Vec<String> = [("--depth", "depth.png"), ("--keep", "mask.png"), ("--shading", "shading.png"), ("--levels", "levels.json")]
        .iter()
        .filter(|(_, name)| names.contains(name))
        .map(|(flag, name)| format!("{flag} {name}"))
        .collect();
    let labels: Vec<String> = project.filaments[..own].iter().map(Filament::label).collect();
    println!(
        "`photogen simulate` takes the photo{} and --filaments \"{}\"; settings.json holds every setting, as the app's Settings panel loads them",
        given.iter().map(|g| format!(", {g}")).collect::<String>(),
        labels.join(",")
    );
    Ok(())
}

fn sheet_prints(args: &SheetArgs) -> Result<()> {
    let mut prints = Vec::with_capacity(args.prints.len());
    for path in &args.prints {
        let print = read_print(path)?;
        if print.has_absent() {
            bail!("{} is a cutout, which cannot go on a sheet: the sheet's base would fill in what was cut away", path.display());
        }
        prints.push(print);
    }
    let names: Vec<String> = args.prints.iter().map(|path| print_name(path)).collect();
    let library = load_library(&args.library)?;
    let set = select_filaments(&library, &prints[0].filaments)?;
    let (dark, light) = neutral_extremes(&set)?;
    let base = prints[0].base;
    let config = FrameConfig::for_pixel(prints[0].pixel_mm);

    let laid = sheet(&prints, args.columns, light, &config)?;
    let base_layers = usize::from(prints[0].base_thickness_mm > 0.0);
    let framed = frame(&laid.volume, base_layers, FrameFilaments { base, dark, light, count: set.len() }, &config)?;
    let stack = StackArgs {
        layers: None,
        layer_height: prints[0].layer_height_mm,
        base_thickness: Some(prints[0].base_thickness_mm),
        first_layer: Some(args.first_layer),
    };
    let title = args.out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    export_print(&framed.volume, &set, &title, &args.out, &stack)?;

    let [left, top, ..] = framed.image_px;
    let labels = set.iter().map(Filament::label).collect();
    let mut file = PrintFile::new(labels, &framed.volume, base_layers, base, framed.image_px, framed.swatches_px);
    file.panels = names
        .iter()
        .zip(&laid.panels_px)
        .map(|(name, &[l, t, r, b])| Panel { name: name.clone(), rect_px: [l + left, t + top, r + left, b + top] })
        .collect();
    println!("Laid out with the strip of tool numbers at the bottom:");
    for (row, names) in names.chunks(args.columns).enumerate() {
        println!("  row {}: {}", row + 1, names.join(" | "));
    }
    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    write_description(&file, &optics, &args.out)
}

/// The darkest and the lightest of a set of filaments, by library color.
/// Each should be neutral as well as dark or light, so that a saturated
/// yellow does not pass for white: colorfulness counts against both.
fn neutral_extremes(set: &[Filament]) -> Result<(usize, usize)> {
    frame::neutral_extremes(set).context("no filaments")
}

/// The filaments a chart is made for and the scale it is drawn at.
struct ChartSetup {
    library: Library,
    set: Vec<Filament>,
    black: usize,
    white: usize,
    pixel_mm: f64,
    patch_px: usize,
}

fn chart_setup(args: &ChartArgs) -> Result<ChartSetup> {
    let library = load_library(&args.library)?;
    let printer = args.printer.printer()?;
    let set = select_filaments(&library, &args.filaments)?;
    printer::note_swaps(set.len(), &printer);
    let (darkest, lightest) = neutral_extremes(&set)?;
    let black = match &args.black {
        Some(query) => position_in(&library, &set, query, "--black")?,
        None => darkest,
    };
    let white = match &args.white {
        Some(query) => position_in(&library, &set, query, "--white")?,
        None => lightest,
    };
    let pixel_mm = args.pixel_mm.unwrap_or(printer.nozzle_mm);
    let patch_px = ((args.patch_mm / pixel_mm).round() as usize).max(1);
    Ok(ChartSetup { library, set, black, white, pixel_mm, patch_px })
}

fn calibration_chart(setup: &ChartSetup, stack: &StackArgs) -> Result<(ChartConfig, Chart)> {
    let config = ChartConfig {
        patch_px: setup.patch_px,
        layer_height_mm: stack.layer_height,
        base_thickness_mm: stack.base_thickness(),
        pixel_mm: setup.pixel_mm,
        ..ChartConfig::default()
    };
    let chart = chart(setup.set.len(), setup.black, setup.white, &config)?;
    Ok((config, chart))
}

fn calibration(args: &CalibrationArgs) -> Result<()> {
    let setup = chart_setup(&args.chart)?;
    let (config, chart) = calibration_chart(&setup, &args.chart.stack)?;
    let ChartSetup { set, black, white, .. } = &setup;
    export_print(&chart.volume, set, "photogen calibration chart", &args.out, &args.chart.stack)?;

    let steps: Vec<String> = config.steps.iter().map(|n| n.to_string()).collect();
    println!("Chart rows, top to bottom (each {} mm tall):", args.chart.patch_mm);
    for f in set {
        for backing in [*black, *white] {
            println!("  {} over {}", f.label(), set[backing].label());
        }
    }
    println!("Columns, left to right: bare backing, then {} layers of the row's filament", steps.join(", "));
    Ok(())
}

fn backlit(args: &BacklitArgs) -> Result<()> {
    let setup = chart_setup(&args.chart)?;
    let ChartSetup { set, black, white, pixel_mm, patch_px, .. } = &setup;
    let stack = &args.chart.stack;
    let usage = "--size-mm takes the holder's opening as WxH in mm, such as 144.5x96.5";
    let (width_mm, height_mm) = args.size_mm.split_once('x').context(usage)?;
    let config = BacklitConfig {
        set: if args.thick { BacklitSet::Thick } else { BacklitSet::Stepped },
        width_mm: width_mm.trim().parse().context(usage)?,
        height_mm: height_mm.trim().parse().context(usage)?,
        thickness_mm: args.thickness_mm,
        pixel_mm: *pixel_mm,
        first_layer_mm: stack.first_layer(),
        layer_height_mm: stack.layer_height,
        patch_px: if args.thick { 2 * patch_px } else { *patch_px },
        wall_px: ((args.wall_mm / pixel_mm).round() as usize).max(1),
        border_mm: args.border_mm,
    };
    let chart = backlit::chart(set.len(), *black, *white, &config)?;
    let layout = &chart.layout;
    export_print(&chart.volume, set, "photogen backlit chart", &args.out, stack)?;
    let description = args.out.with_extension("json");
    std::fs::write(&description, layout.to_json()).with_context(|| format!("writing {}", description.display()))?;
    println!("Wrote {} (keep it: a photo of the chart is read with it)", description.display());

    // What each patch is, and what the filaments' present optics say it passes.
    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    let columns = layout.patches.iter().take_while(|p| p.rect_px[1] == layout.patches[0].rect_px[1]).count();
    let references = layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference).count();
    println!(
        "{} patches in {} rows of {columns}, the bed side toward the light; {references} are the reference ({}), marked =",
        layout.patches.len(),
        layout.patches.len() / columns,
        set[*white].label()
    );
    println!("Each patch from the bed up, with the light it is predicted to pass (red, green, blue):");
    for (index, patch) in layout.patches.iter().enumerate() {
        if patch.kind == BacklitKind::Reference && index != layout.patches.iter().position(|p| p.kind == BacklitKind::Reference).unwrap_or(0) {
            continue;
        }
        let mut below = 0;
        let slabs: Vec<String> = patch
            .runs()
            .into_iter()
            .map(|(f, layers)| {
                let mm = layout.thickness_mm(below + layers) - layout.thickness_mm(below);
                below += layers;
                format!("{} {mm:.2} mm", set[f].name)
            })
            .collect();
        let passed = layout.passage(&optics, patch).t().map(|t| format!("{:.1}%", 100.0 * t));
        println!(
            "  row {} column {}{}: {} ({})",
            index / columns + 1,
            index % columns + 1,
            if patch.kind == BacklitKind::Reference { " =" } else { "" },
            slabs.join(", then "),
            passed.join(", ")
        );
    }
    Ok(())
}

/// The typical factor by which values miss: e to the middle of the
/// absolute logarithms.
fn typical_factor(mut logs: Vec<f64>) -> Option<f64> {
    if logs.is_empty() {
        return None;
    }
    logs.iter_mut().for_each(|v| *v = v.abs());
    logs.sort_by(f64::total_cmp);
    Some(logs[logs.len() / 2].exp())
}

/// Reads a photo of a backlit chart, says how well it could be read and
/// how it compares with the filaments' present optics, and saves the
/// reading for `photogen fit`.
fn backlit_read(args: &BacklitReadArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let set = select_filaments(&library, &args.filaments)?;
    let json = std::fs::read_to_string(&args.chart).with_context(|| format!("reading {}", args.chart.display()))?;
    let layout = BacklitLayout::from_json(&json)?;
    let used = layout.patches.iter().flat_map(|p| &p.stack).map(|&f| f as usize + 1).max().unwrap_or(0);
    if set.len() < used {
        bail!("the chart uses {used} filaments and --filaments names {}", set.len());
    }
    if !(0.0..1.0).contains(&args.panel_return) {
        bail!("--panel-return is a share between 0 and 1");
    }
    let photo = load_image(&args.photo)?;
    if !(args.core > 0.0 && args.core <= 1.0) {
        bail!("--core is a share of a well's width, above 0 and at most 1");
    }
    let reading = read_backlit(&photo, &layout, &BacklitReadOptions { core: args.core, ..BacklitReadOptions::default() })?;
    let file = BacklitReadingFile::new(set.iter().map(Filament::label).collect(), &layout, &reading);

    let wells = layout.patches.len();
    let references = layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference).count();
    println!(
        "Found {} lit wells of {wells} and placed {} of them; the middle one lies {:.1} px from where the chart puts it.",
        reading.wells_seen, reading.wells_matched, reading.placement_px
    );
    println!(
        "The {references} reference wells: brightest to dimmest {:.2} to 1; each is predicted from the others within {:.1}%.",
        reading.reference_range,
        100.0 * (reading.reference_scatter.exp() - 1.0)
    );
    println!(
        "Their color against green: red {:.2}, blue {:.2}. Stray light, by the well of {} alone: {:.2}% of a reference well (green).",
        reading.reference[0] / reading.reference[1],
        reading.reference[2] / reading.reference[1],
        set[layout.frame].name,
        100.0 * reading.stray[1] / reading.reference[1]
    );
    let cut = (0..wells).filter(|&i| layout.patches[i].kind != BacklitKind::Reference && file.overexposed[i] > 0.02).count();
    let uneven = (0..wells)
        .filter(|&i| layout.patches[i].kind != BacklitKind::Reference && file.overexposed[i] <= 0.02 && !file.usable(i))
        .count();
    if cut + uneven > 0 {
        println!(
            "Left out of a fit: {cut} cut off at white and {uneven} too uneven (an LED shows through): a shorter exposure, or paper part-way to the LEDs, would bring them in."
        );
    }

    // Against the filaments' present optics.
    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    let panel = [args.panel_return; 3];
    let reference = layout.patches.iter().find(|p| p.kind == BacklitKind::Reference).context("the chart has no reference well")?;
    let white = layout.passage(&optics, reference).over_panel(panel);
    let predicted: Vec<[f64; 3]> = layout.patches.iter().map(|p| layout.passage(&optics, p).over_panel(panel)).collect();
    // Up to here a rear-lit print carries most of its color.
    let thin_layers = 11;
    println!("Against the filaments' present optics (wells predicted to pass over 1%):");
    for (label, keep) in [
        (format!("stacks up to {:.2} mm", layout.thickness_mm(thin_layers)), true),
        ("thicker stacks".to_string(), false),
    ] {
        let logs: Vec<f64> = (0..wells)
            .filter(|&i| file.usable(i) && (layout.patches[i].stack.len() <= thin_layers) == keep)
            .flat_map(|i| {
                let (relative, predicted) = (file.relative[i], predicted[i]);
                (0..3).filter(move |&c| predicted[c] > 0.01).map(move |c| (relative[c].max(1e-6) * white[c] / predicted[c]).ln())
            })
            .collect();
        let middle = {
            let mut sorted = logs.clone();
            sorted.sort_by(f64::total_cmp);
            sorted.get(sorted.len() / 2).copied()
        };
        match (typical_factor(logs.clone()), middle) {
            (Some(typical), Some(middle)) => println!(
                "  {label}: {} readings, measured over predicted {:.2} in the middle, a typical miss of {typical:.2}x",
                logs.len(),
                middle.exp()
            ),
            _ => println!("  {label}: none"),
        }
    }
    let columns = layout.patches.iter().take_while(|p| p.rect_px[1] == layout.patches[0].rect_px[1]).count();
    println!("Each well from the bed up: measured, then predicted, as light passed (red, green, blue); the reference wells are taken as predicted:");
    for (index, patch) in layout.patches.iter().enumerate() {
        if patch.kind == BacklitKind::Reference {
            continue;
        }
        let slabs: Vec<String> = patch.runs().into_iter().map(|(f, layers)| format!("{} x{layers}", set[f].name)).collect();
        let percent = |v: [f64; 3]| v.map(|t| format!("{:.2}%", 100.0 * t)).join(", ");
        let measured: [f64; 3] = std::array::from_fn(|c| file.relative[index][c] * white[c]);
        let note = match (file.overexposed[index] > 0.02, file.usable(index)) {
            (true, _) => "  (cut off at white)",
            (false, false) => "  (uneven)",
            _ => "",
        };
        println!(
            "  row {} column {}: {}: {} | {}{note}",
            index / columns + 1,
            index % columns + 1,
            slabs.join(", "),
            percent(measured),
            percent(predicted[index])
        );
    }

    // Where each well was read, on the photo brightened so that thick wells show.
    std::fs::create_dir_all(&args.check).with_context(|| format!("creating {}", args.check.display()))?;
    let gain = (0.5 / reading.reference[1].max(1e-6)) as f32;
    let shown = LinearImage {
        width: photo.width,
        height: photo.height,
        pixels: photo.pixels.iter().map(|p| p.map(|v| (v * gain * 4.0).min(1.0))).collect(),
    };
    let mut picture = to_rgb_image(&shown);
    for patch in &layout.patches {
        let [l, t, r, b] = patch.rect_px.map(|v| v as f64);
        let inset = 0.25 * (r - l);
        let corners = [[l + inset, t + inset], [r - inset, t + inset], [r - inset, b - inset], [l + inset, b - inset]];
        for side in 0..4 {
            let (from, to) = (corners[side], corners[(side + 1) % 4]);
            for step in 0..=200 {
                let share = step as f64 / 200.0;
                let [x, y] = reading.projection.apply(from[0] + (to[0] - from[0]) * share, from[1] + (to[1] - from[1]) * share);
                if x >= 0.0 && y >= 0.0 && (x as u32) < picture.width() && (y as u32) < picture.height() {
                    picture.put_pixel(x as u32, y as u32, image::Rgb([255, 0, 0]));
                }
            }
        }
    }
    let wells_path = args.check.join("wells.png");
    picture.save(&wells_path).with_context(|| format!("writing {}", wells_path.display()))?;
    let path = args.check.join("reading.json");
    std::fs::write(&path, file.to_json()).with_context(|| format!("writing {}", path.display()))?;
    println!("Wrote {} (where each well was read) and {}: the measurements, for `photogen fit --backlit`", wells_path.display(), path.display());
    Ok(())
}

/// Plans a picture for a light behind it and writes it as an insert for
/// the panel's holder, with pictures of what is predicted.
fn rearlit_print(args: &RearLitArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let printer = args.printer.printer()?;
    let set = select_filaments(&library, &args.filaments)?;
    printer::note_swaps(set.len(), &printer);
    let pixel_mm = args.pixel_mm.unwrap_or(printer.nozzle_mm);
    let first_layer_mm = args.first_layer.unwrap_or_else(|| printer.first_layer_mm());
    let usage = "--size-mm takes the holder's opening as WxH in mm, such as 144.5x96.5";
    let (width_mm, height_mm) = args.size_mm.split_once('x').context(usage)?;
    let (width_mm, height_mm): (f64, f64) = (width_mm.trim().parse().context(usage)?, height_mm.trim().parse().context(usage)?);
    let crop = match &args.crop {
        Some(crop) => {
            let usage = "--crop takes left,top,right,bottom as fractions of the image, such as 0.2,0.2,0.7,0.7";
            let e: Vec<f64> = crop.split(',').map(|v| v.trim().parse()).collect::<Result<_, _>>().context(usage)?;
            if e.len() != 4 {
                bail!(usage);
            }
            Some([e[0], e[1], e[2], e[3]])
        }
        None => None,
    };
    // The first of --filaments is the carrier; the rest are laid on it in
    // the order given.
    let settings = Settings {
        mode: job::Mode::RearLit,
        crop,
        pixel_mm: Some(pixel_mm),
        base: 0,
        layer_height_mm: args.layer_height,
        first_layer_mm,
        smoothness: Some(args.smoothness),
        min_region_mm2: Some(args.min_region),
        printer,
        shading_kept: if args.shading.is_some() { args.shading_kept } else { 1.0 },
        rear_lit: RearLitSettings {
            opening_mm: [width_mm, height_mm],
            thickness_mm: args.thickness_mm,
            frame_mm: args.border_mm,
            base_mm: args.base_mm,
            height_cost: args.height_cost,
            even_carrier: args.even_carrier,
            panel_return: args.panel_return,
        },
        ..Settings::default()
    };
    let image = load_image(&args.image)?;
    let started = Instant::now();
    let maps = Maps {
        shading: args.shading.as_deref().map(load_shading).transpose()?,
        keep: args.shade_within.as_deref().map(load_mask).transpose()?,
        ..Maps::default()
    };
    let print = rearlit_job::run(&image, &maps, &set, &settings, &photogen_core::watch::unwatched)?;
    let RearLitPrint { plan, model, options, picture, .. } = &print;
    let (border_px, w, h) = (plan.border_px, picture.width, picture.height);
    let volume = print.volume();
    let names: Vec<String> = set.iter().map(Filament::label).collect();
    let stack = StackArgs { layers: None, layer_height: args.layer_height, base_thickness: None, first_layer: Some(first_layer_mm) };
    write_print(&volume, &write_3mf(&volume, &names, "photogen rear-lit print")?, &set, &args.out, &stack)?;
    println!("Mount it bed side toward the light. Planned in {:.1} s.", started.elapsed().as_secs_f64());

    let lit = print.lit();
    let beside = |tag: &str| args.out.with_extension(format!("{tag}.png"));
    to_rgb_image(&lit).save(beside("lit")).context("writing the lit picture")?;
    if let Some(other) = &args.seen_with {
        let library = load_library(&LibraryArgs { library: args.library.library.clone(), calibration: Some(other.clone()) })?;
        let other_set = select_filaments(&library, &args.filaments)?;
        let other_model = RearLitModel::new(&other_set, 0, options, &EstimateParams::default());
        to_rgb_image(&plan.lit(&other_model)).save(beside("lit-other")).context("writing the lit picture by the other optics")?;
        let (mean, most) = plan.error(&other_model);
        println!(
            "Wrote {}: the same plan lit, by the optics in {}. By them its color error against the picture is {mean:.1} in the mean, 95% of pixels within {most:.1}.",
            beside("lit-other").display(),
            other.display()
        );
    }
    to_rgb_image(&print.unlit()).save(beside("unlit")).context("writing the unlit picture")?;
    let heights = plan.heights();
    let grey: Vec<u8> = heights.iter().map(|&layers| (255 * usize::from(layers) / options.layers) as u8).collect();
    image::GrayImage::from_raw(plan.width as u32, plan.height as u32, grey).context("heights")?.save(beside("heights"))?;
    let mut compare = image::RgbImage::new(2 * w as u32, h as u32);
    image::imageops::replace(&mut compare, &to_rgb_image(picture), 0, 0);
    image::imageops::replace(&mut compare, &to_rgb_image(&lit.crop([border_px, border_px, border_px + w, border_px + h])), w as i64, 0);
    compare.save(beside("compare"))?;
    println!("Wrote {}, and .unlit, .heights and .compare beside it", beside("lit").display());

    // What the plan holds and how near the model says it comes.
    let (mean, p95) = plan.error(model);
    let white = model.white();
    let darkest = model.passes(plan.stack(0, 0));
    println!(
        "The bare {:.2} mm base passes {:.0}%, {:.0}% and {:.0}% of the light (red, green, blue); the frame, the darkest column, {:.2}% of green: {:.0} to 1.",
        options.thickness_mm(options.base_layers),
        100.0 * white[0],
        100.0 * white[1],
        100.0 * white[2],
        100.0 * darkest[1],
        white[1] / darkest[1].max(1e-9)
    );
    println!("Predicted color error against the picture fitted to that range: mean {mean:.1}, 95% of pixels within {p95:.1}.");
    let inside: Vec<usize> = (0..h).flat_map(|y| (0..w).map(move |x| (y + border_px) * plan.width + x + border_px)).collect();
    let mean_layers = inside.iter().map(|&i| f64::from(heights[i])).sum::<f64>() / inside.len() as f64;
    let tallest = inside.iter().map(|&i| heights[i]).max().unwrap_or(0);
    println!(
        "The picture stands {:.2} mm on average and {:.2} mm at most. Layers of each filament under a pixel, on average:",
        options.thickness_mm(mean_layers.round() as usize),
        options.thickness_mm(usize::from(tallest))
    );
    for (f, filament) in set.iter().enumerate() {
        let layers: usize = inside.iter().map(|&i| plan.stacks[i * plan.depth..(i + 1) * plan.depth].iter().filter(|&&c| c as usize == f).count()).sum();
        println!("  {}: {:.1}", filament.label(), layers as f64 / inside.len() as f64);
    }
    let small_px = options.min_region_px.max(((1.0 / (pixel_mm * pixel_mm)).round() as usize).max(1));
    let (regions, small, uses) = plan.work(small_px);
    println!(
        "For the printer: {} layers that call for a filament {uses} times in all, in {regions} separate regions, {small} of them under {:.1} mm².",
        plan.depth,
        small_px as f64 * pixel_mm * pixel_mm
    );
    let measured = set.iter().filter(|f| f.measured.is_none()).map(Filament::label).collect::<Vec<_>>();
    if !measured.is_empty() {
        println!("No measured optics for {}: its colors here come from its library color and TD.", measured.join(", "));
    }
    Ok(())
}

fn parse_corners(values: &[String]) -> Result<Corners> {
    let mut corners = [[0.0; 2]; 4];
    for (corner, text) in corners.iter_mut().zip(values) {
        let (x, y) = text.split_once(',').with_context(|| format!("corner {text:?} is not \"x,y\""))?;
        *corner = [x.trim().parse()?, y.trim().parse()?];
    }
    Ok(corners)
}

/// Lighting across the chart dimmer than this fraction of its brightest
/// point, or patch variation above this fraction of paper white, earns a
/// warning: the measurements are then less trustworthy.
const MIN_EVENNESS: f64 = 0.8;
const MAX_PATCH_NOISE: f64 = 0.03;

/// How much of what lies beneath it one layer of a filament hides, judged in
/// the green channel: 0 is clear, 1 is opaque.
fn hiding(optics: &Optics, thickness_mm: f64) -> f64 {
    let layer = optics.layer(thickness_mm);
    1.0 - layer.t[1] * layer.t[1] / (1.0 - layer.r[1])
}

fn reflectance_hex(reflectance: [f64; 3]) -> String {
    to_hex(linear_to_srgb8(reflectance.map(|v| v as f32)))
}

/// Reads a chart from a photo and reports how well the photo served.
/// Returns the reading and the paper reflectance it settled on.
fn read_photo(photo: &LinearImage, corners: &Corners, layout: &Layout, options: &CaptureOptions) -> Result<ChartReading> {
    let paper_reflectance = options.paper_reflectance;
    let reading = read_chart(photo, corners, layout, options)?;
    println!(
        "Read {} patches; lighting evenness {:.0}%, patch variation {:.1}% of paper white",
        reading.measurements.len(),
        reading.evenness * 100.0,
        reading.patch_noise * 100.0
    );
    if reading.overexposed_patches > 0 || reading.overexposed_paper > 0.0 {
        println!(
            "warning: {} patches and {:.0}% of the paper are at the photo's maximum brightness, so they read too dark              and everything else too bright against them; expose less, or develop the raw file again",
            reading.overexposed_patches,
            reading.overexposed_paper * 100.0
        );
    }
    if reading.evenness < MIN_EVENNESS {
        println!("warning: lighting is uneven across the chart; it is corrected for, but flatter light measures better");
    }
    if reading.paper_reflectance < paper_reflectance {
        println!(
            "note: a patch is brighter than paper reflecting {paper_reflectance} would allow, so the paper is taken to reflect {:.2}",
            reading.paper_reflectance
        );
    }
    if reading.patch_noise > MAX_PATCH_NOISE {
        println!("warning: patches are not uniform; check the corner positions and look for glare");
    }
    Ok(reading)
}

/// A patch's layers in words, bottom to top.
fn describe_stack(patch: &Patch, set: &[Filament]) -> String {
    let runs: Vec<String> = patch.runs().iter().map(|&(f, layers)| format!("{layers} {}", set[f].name)).collect();
    runs.join(" | ")
}

fn kind_name(kind: PatchKind) -> &'static str {
    match kind {
        PatchKind::Step => "step",
        PatchKind::Reference => "reference",
        PatchKind::Swatch => "swatch",
        PatchKind::Flat => "flat",
        PatchKind::Tall => "relief",
    }
}

/// A patch as measured and as a model has it, for the check files.
struct Compared {
    patch: Patch,
    measured: [f64; 3],
    model: [f64; 3],
}

/// Writes the files that show how a photo was read: the photo flattened
/// onto the chart with the sampled areas outlined, each patch as measured
/// (top half) against the model (bottom half), and the numbers as a table.
fn write_check(
    dir: &Path,
    photo: &LinearImage,
    corners: &Corners,
    layout: &Layout,
    set: &[Filament],
    compared: &[Compared],
    comparison: &str,
) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let core = CaptureOptions::default().patch_core;
    let mut flat = to_rgb_image(&rectify(photo, corners, layout, CHECK_SCALE)?);
    let mut compare = RgbImage::from_pixel(flat.width(), flat.height(), image::Rgb([128, 128, 128]));
    let mut table = String::from("kind,stack bottom to top,measured_r,measured_g,measured_b,model_r,model_g,model_b,color_difference\n");
    let lab = |v: [f64; 3]| linear_to_oklab(v.map(|c| c.max(0.0) as f32));
    for c in compared {
        let [left, top, right, bottom] = c.patch.rect_px.map(|v| (v * CHECK_SCALE) as u32);
        let inset = ((right - left) as f64 * 0.5 * (1.0 - core)) as u32;
        for x in left + inset..right - inset {
            for y in [top + inset, bottom - inset - 1] {
                flat.put_pixel(x, y, image::Rgb(OUTLINE));
            }
        }
        for y in top + inset..bottom - inset {
            for x in [left + inset, right - inset - 1] {
                flat.put_pixel(x, y, image::Rgb(OUTLINE));
            }
        }
        let middle = (top + bottom) / 2;
        for y in top..bottom {
            let color = if y < middle { c.measured } else { c.model };
            for x in left..right {
                compare.put_pixel(x, y, image::Rgb(linear_to_srgb8(color.map(|v| v as f32))));
            }
        }
        let numbers: Vec<String> = c.measured.iter().chain(&c.model).map(|v| format!("{v:.4}")).collect();
        table += &format!(
            "{},{},{},{:.2}\n",
            kind_name(c.patch.kind),
            describe_stack(&c.patch, set),
            numbers.join(","),
            delta_e(lab(c.measured), lab(c.model))
        );
    }
    flat.save(dir.join("sampled.png"))?;
    compare.save(dir.join(format!("{comparison}.png")))?;
    std::fs::write(dir.join("measurements.csv"), table)?;
    println!(
        "Wrote sampled.png (photo flattened, sampled areas outlined), {comparison}.png \
         (each patch: measured above, model below) and measurements.csv to {}",
        dir.display()
    );
    Ok(())
}

/// What fitting changed about each filament: its color when thick and how
/// much one layer of it hides.
fn describe_measured(set: &[Filament], estimates: &[Optics], measured: &[Optics], layer_height_mm: f64) {
    println!("Thick-sample color and how much one {layer_height_mm} mm layer hides, library -> measured:");
    for ((f, estimate), measured) in set.iter().zip(estimates).zip(measured) {
        println!(
            "  {:<34} {} -> {}   {:>3.0}% -> {:>3.0}%",
            f.label(),
            reflectance_hex(estimate.r_inf()),
            reflectance_hex(measured.r_inf()),
            hiding(estimate, layer_height_mm) * 100.0,
            hiding(measured, layer_height_mm) * 100.0
        );
    }
}

/// Records measured optics for `set` in the library and writes every
/// measured filament to the calibration file. A file already there keeps
/// the other names its filaments were given by hand.
fn write_calibration(library: &mut Library, set: &[Filament], optics: &[Optics], out: &Path) -> Result<()> {
    for (f, &optics) in set.iter().zip(optics) {
        for entry in library.filaments.iter_mut().filter(|e| e.brand == f.brand && e.name == f.name) {
            entry.measured = Some(optics);
        }
    }
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let earlier = std::fs::read_to_string(out).ok();
    std::fs::write(out, calibration_json_keeping(&library.filaments, earlier.as_deref()))
        .with_context(|| format!("writing {}", out.display()))?;
    let measured = library.filaments.iter().filter(|f| f.measured.is_some()).count();
    println!("Wrote {} ({measured} filaments measured); pass it with --calibration", out.display());
    Ok(())
}

/// Saves what a photo measured, so `photogen fit` can combine it with other
/// charts without the photo.
fn write_reading(dir: &Path, set: &[Filament], layout: &Layout, reading: &ChartReading) -> Result<()> {
    let file = ReadingFile {
        filaments: set.iter().map(Filament::label).collect(),
        layout: layout.clone(),
        paper_reflectance: reading.paper_reflectance,
        reflectance: reading.measurements.iter().map(|m| m.reflectance).collect(),
    };
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("reading.json");
    std::fs::write(&path, file.to_json()).with_context(|| format!("writing {}", path.display()))?;
    println!("Wrote {}: the measurements, for `photogen fit` to combine with other charts", path.display());
    Ok(())
}

fn fit(args: &FitArgs) -> Result<()> {
    if args.held.is_some() && (!args.readings.is_empty() || args.backlit.is_empty()) {
        bail!("--held fits backlit readings alone: give them with --backlit, and no front-lit readings");
    }
    let mut library = load_library(&LibraryArgs { library: args.library.clone(), calibration: args.held.clone() })?;
    // Every filament any reading used, once, and where each reading's
    // filaments sit in that list.
    let mut set: Vec<Filament> = Vec::new();
    let mut files = Vec::new();
    for path in &args.readings {
        let json = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let file = ReadingFile::from_json(&json).with_context(|| format!("in {}", path.display()))?;
        let mut places = Vec::new();
        for label in &file.filaments {
            let filament = &library.filaments[library.find(label)?];
            let place = set.iter().position(|f| f == filament).unwrap_or_else(|| {
                set.push(filament.clone());
                set.len() - 1
            });
            places.push(place);
        }
        let measurements = file.measurements();
        files.push((path, file, places, measurements));
    }
    let readings: Vec<Reading> = files
        .iter()
        .map(|(_, file, places, measurements)| Reading {
            layout: &file.layout,
            filaments: places,
            behind: file.paper_reflectance,
            measurements,
        })
        .collect();

    let mut backlit_files = Vec::new();
    for path in &args.backlit {
        let json = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let file = BacklitReadingFile::from_json(&json).with_context(|| format!("in {}", path.display()))?;
        let mut places = Vec::new();
        for label in &file.filaments {
            let filament = &library.filaments[library.find(label)?];
            let place = set.iter().position(|f| f == filament).unwrap_or_else(|| {
                set.push(filament.clone());
                set.len() - 1
            });
            places.push(place);
        }
        let measurements = file.measurements();
        backlit_files.push((path, file, places, measurements));
    }
    let backlit: Vec<BacklitChartReading> = backlit_files
        .iter()
        .map(|(_, file, places, measurements)| BacklitChartReading {
            layout: &file.layout,
            filaments: places,
            panel_return: args.panel_return,
            measurements,
        })
        .collect();
    if readings.is_empty() && backlit.is_empty() {
        bail!("give at least one reading to fit: a reading.json from `calibrate` or `validate`, or with --backlit from `backlit-read`");
    }

    let params = EstimateParams::default();
    if args.held.is_some() {
        let held: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
        let fitted = fit_splits(&held, &backlit)?;
        println!("Model vs each backlit chart (light passed, as a share of the chart's reference well), before and after:");
        for (((path, ..), reading), (before, after)) in backlit_files.iter().zip(&backlit).zip(fitted.error_before.iter().zip(&fitted.error)) {
            println!(
                "  {:<40} {:>4} wells  rms miss {:.2}x -> {:.2}x",
                path.display().to_string(),
                reading.measurements.len(),
                before.exp(),
                after.exp()
            );
        }
        println!("How unevenly each channel is absorbed (red, green, blue; 0 is evenly, the sign says which half of the channel absorbs more):");
        for (f, optics) in set.iter().zip(&fitted.optics) {
            println!(
                "  {:<34} {:>+6.2} {:>+6.2} {:>+6.2}{}",
                f.label(),
                optics.split[0],
                optics.split[1],
                optics.split[2],
                if f.measured.is_none() { "   (no measured optics: fitted about library values)" } else { "" }
            );
        }
        return write_calibration(&mut library, &set, &fitted.optics, &args.out);
    }
    let estimates: Vec<Optics> = set.iter().map(|f| f.estimated_optics(&params)).collect();
    let fitted = fit_optics_with_backlit(&estimates, &readings, &backlit)?;

    println!("Model vs each photo after fitting them together (color difference is 100 x Oklab distance):");
    println!("  {:<40} {:>7} {:>9} {:>6} {:>10}  exposure", "", "patches", "rms refl.", "mean", "95% under");
    let lab = |v: [f64; 3]| linear_to_oklab(v.map(|c| c.max(0.0) as f32));
    for (i, ((path, ..), reading)) in files.iter().zip(&readings).enumerate() {
        let optics: Vec<Optics> = reading.filaments.iter().map(|&f| fitted.optics[f]).collect();
        let exposure = fitted.exposure[i];
        let differences: Vec<f32> = reading
            .measurements
            .iter()
            .map(|m| {
                let seen: [f64; 3] = std::array::from_fn(|c| m.reflectance[c] * exposure[c]);
                delta_e(lab(seen), lab(predict_patch(&optics, reading.layout, &m.patch, reading.behind)))
            })
            .collect();
        let (n, mean, _, most, _) = spread(differences).context("a reading has no patches")?;
        println!(
            "  {:<40} {n:>7} {:>9.3} {mean:>6.1} {most:>10.1}  {:.3} / {:.3} / {:.3}",
            path.display().to_string(),
            fitted.rms_error[i],
            exposure[0],
            exposure[1],
            exposure[2]
        );
    }
    if !backlit.is_empty() {
        println!("Model vs each backlit chart after the fit (light passed, as a share of the chart's reference well):");
        println!("  {:<40} {:>7} {:>12}", "", "wells", "rms miss");
        for (((path, file, ..), reading), error) in backlit_files.iter().zip(&backlit).zip(&fitted.backlit_error) {
            let left_out = file.layout.patches.iter().filter(|p| p.kind != BacklitKind::Reference).count() - reading.measurements.len();
            println!(
                "  {:<40} {:>7} {:>11.2}x{}",
                path.display().to_string(),
                reading.measurements.len(),
                error.exp(),
                if left_out > 0 { format!("  ({left_out} wells left out: cut off at white or too uneven)") } else { String::new() }
            );
        }
    }
    let layer_height = readings.first().map(|r| r.layout.layer_height_mm).unwrap_or_else(|| backlit[0].layout.layer_height_mm);
    describe_measured(&set, &estimates, &fitted.optics, layer_height);

    // Keep what the file already holds for filaments these charts lack.
    if args.out.exists() {
        let json = std::fs::read_to_string(&args.out)
            .with_context(|| format!("reading calibration {}", args.out.display()))?;
        library.apply_calibration(&json)?;
    }
    write_calibration(&mut library, &set, &fitted.optics, &args.out)
}

fn calibrate(args: &CalibrateArgs) -> Result<()> {
    let mut setup = chart_setup(&args.chart)?;
    let (config, chart) = calibration_chart(&setup, &args.chart.stack)?;
    let layout = &chart.layout;
    // Keep what earlier charts measured for other filaments.
    if args.chart.library.calibration.is_none() && args.out.exists() {
        let json = std::fs::read_to_string(&args.out)
            .with_context(|| format!("reading calibration {}", args.out.display()))?;
        setup.library.apply_calibration(&json)?;
    }
    let ChartSetup { mut library, set, .. } = setup;

    let photo = load_image(&args.photo)?;
    let corners = parse_corners(&args.corners)?;
    let options = CaptureOptions { paper_reflectance: args.paper_reflectance, ..CaptureOptions::default() };
    let reading = read_photo(&photo, &corners, layout, &options)?;
    let paper = reading.paper_reflectance;

    let params = EstimateParams::default();
    let estimates: Vec<Optics> = set.iter().map(|f| f.estimated_optics(&params)).collect();
    let fit = fit_optics(&estimates, layout, paper, &reading.measurements);
    let residual = |optics: &[Optics]| {
        let total: f64 = reading
            .measurements
            .iter()
            .flat_map(|m| {
                let predicted = predict_patch(optics, layout, &m.patch, paper);
                (0..3).map(move |c| (predicted[c] - m.reflectance[c]).powi(2))
            })
            .sum();
        (total / (3 * reading.measurements.len()) as f64).sqrt()
    };
    println!(
        "Model vs photo, rms reflectance error: {:.3} from color and TD alone, {:.3} after fitting",
        residual(&estimates),
        fit.rms_error
    );
    describe_measured(&set, &estimates, &fit.optics, config.layer_height_mm);
    write_calibration(&mut library, &set, &fit.optics, &args.out)?;
    write_reading(&args.check, &set, layout, &reading)?;

    let compared: Vec<Compared> = reading
        .measurements
        .iter()
        .map(|m| Compared {
            patch: m.patch.clone(),
            measured: m.reflectance,
            model: predict_patch(&fit.optics, layout, &m.patch, paper),
        })
        .collect();
    write_check(&args.check, &photo, &corners, layout, &set, &compared, "measured-vs-fitted")
}

fn validation(args: &ValidationArgs) -> Result<()> {
    let ChartSetup { set, black, white, pixel_mm, patch_px, .. } = chart_setup(&args.chart)?;
    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    for f in set.iter().filter(|f| f.measured.is_none()) {
        println!("note: {} has not been calibrated; its patches are chosen from its library color and TD", f.label());
    }
    let config = ValidationConfig {
        patch_px,
        layer_height_mm: args.chart.stack.layer_height,
        base_thickness_mm: args.chart.stack.base_thickness(),
        pixel_mm,
        ..ValidationConfig::default()
    };
    let chart = validation::chart(&optics, black, white, &config)?;
    export_print(&chart.volume, &set, "photogen validation chart", &args.out, &args.chart.stack)?;

    let count = |kind| chart.layout.patches.iter().filter(|p| p.kind == kind).count();
    let whites = chart.layout.patches.iter().filter(|p| p.kind == PatchKind::Reference && p.uniform() == Some(white)).count();
    println!(
        "{} flat-style and {} relief-style mixes, with {} white and {} black reference patches among them",
        count(PatchKind::Flat),
        count(PatchKind::Tall),
        whites,
        count(PatchKind::Reference) - whites
    );
    // What the model expects the print to look like, as a picture to check
    // the print and the photo against.
    let preview = predict_chart(&optics, &chart, PREVIEW_BEHIND);
    let preview = preview.resize(preview.width * CHECK_SCALE, preview.height * CHECK_SCALE);
    let preview_path = args.out.with_extension("preview.png");
    to_rgb_image(&preview).save(&preview_path).with_context(|| format!("writing {}", preview_path.display()))?;
    println!("Wrote {}: how the model expects the print to look from above", preview_path.display());

    let file = ChartFile { filaments: set.iter().map(Filament::label).collect(), layout: chart.layout };
    let description = args.out.with_extension("chart.json");
    std::fs::write(&description, file.to_json()).with_context(|| format!("writing {}", description.display()))?;
    println!("Wrote {}: keep it, `photogen validate` reads a photo of the print with it", description.display());
    println!("Photograph the print from above on white paper, with the strip of tool numbers at the bottom");
    Ok(())
}

/// Reflectance of the surface a chart is pictured lying on in its preview.
const PREVIEW_BEHIND: f64 = 0.8;

/// Count, mean, median, 95th percentile and worst of some color differences.
fn spread(mut values: Vec<f32>) -> Option<(usize, f32, f32, f32, f32)> {
    values.sort_by(f32::total_cmp);
    let (&worst, n) = (values.last()?, values.len());
    let mean = values.iter().sum::<f32>() / n as f32;
    Some((n, mean, values[n / 2], values[(n * 95 / 100).min(n - 1)], worst))
}

const WORST_SHOWN: usize = 8;

fn validate_photo(args: &ValidateArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let json = std::fs::read_to_string(&args.chart).with_context(|| format!("reading chart {}", args.chart.display()))?;
    let ChartFile { filaments: labels, layout } = ChartFile::from_json(&json)?;
    let set = select_filaments(&library, &labels)?;

    let photo = load_image(&args.photo)?;
    let corners = parse_corners(&args.corners)?;
    let options = CaptureOptions { paper_reflectance: args.paper_reflectance, ..CaptureOptions::default() };
    let reading = read_photo(&photo, &corners, &layout, &options)?;
    let (paper, measurements) = (reading.paper_reflectance, &reading.measurements);

    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    let estimates: Vec<Optics> = set.iter().map(|f| f.estimated_optics(&params)).collect();
    for f in set.iter().filter(|f| f.measured.is_none()) {
        println!("note: {} has not been calibrated; its library color and TD stand in", f.label());
    }

    let anchored = anchor(&optics, &layout, measurements, paper);
    let result = validate(&optics, &layout, measurements, paper, anchored);
    println!(
        "Measurements scaled by {:.3} / {:.3} / {:.3} (red / green / blue) to match the white references",
        anchored[0], anchored[1], anchored[2]
    );
    let misplaced = misplaced_tools(&optics, &layout, &result, paper);
    for &(tool, other) in &misplaced {
        println!(
            "warning: tool {}'s patch looks like {}, not {}",
            tool + 1,
            set[other].label(),
            set[tool].label()
        );
    }
    if !misplaced.is_empty() {
        println!("warning: the filaments seem to have been loaded in a different order from the chart's; the figures below assume the chart's order");
    }

    // The same photo judged three ways: with the optics as calibrated, with
    // the uncalibrated estimates, and with optics refitted to this chart
    // (the best this kind of model can do for these patches).
    let from_estimates = validate(&estimates, &layout, measurements, paper, anchor(&estimates, &layout, measurements, paper));
    let scaled: Vec<PatchMeasurement> = measurements
        .iter()
        .map(|m| PatchMeasurement { patch: m.patch.clone(), reflectance: std::array::from_fn(|c| m.reflectance[c] * anchored[c]) })
        .collect();
    let refit = fit_optics(&optics, &layout, paper, &scaled);
    let refitted = validate(&refit.optics, &layout, measurements, paper, anchored);

    let differences = |v: &Validation, kinds: &[PatchKind]| -> Vec<f32> {
        v.results.iter().filter(|r| kinds.contains(&r.patch.kind)).map(|r| r.delta_e).collect()
    };
    let mixes = [PatchKind::Flat, PatchKind::Tall];
    println!("Predicted vs printed color of the mixed stacks (100 x Oklab distance; about 2 is just noticeable):");
    println!("  {:<38} {:>7} {:>6} {:>7} {:>10} {:>6}", "", "patches", "mean", "median", "95% under", "worst");
    let rows: [(&str, Vec<f32>); 5] = [
        ("flat-style, calibrated", differences(&result, &[PatchKind::Flat])),
        ("relief-style, calibrated", differences(&result, &[PatchKind::Tall])),
        ("all mixes, calibrated", differences(&result, &mixes)),
        ("all mixes, from color and TD alone", differences(&from_estimates, &mixes)),
        ("all mixes, refitted to this chart", differences(&refitted, &mixes)),
    ];
    for (label, values) in rows {
        if let Some((n, mean, median, most, worst)) = spread(values) {
            println!("  {label:<38} {n:>7} {mean:>6.1} {median:>7.1} {most:>10.1} {worst:>6.1}");
        }
    }
    if let Some((_, mean, ..)) = spread(differences(&result, &[PatchKind::Reference])) {
        println!("  (reference patches, which should all agree: mean {mean:.1})");
    }

    let mut worst: Vec<_> = result.results.iter().filter(|r| mixes.contains(&r.patch.kind)).collect();
    worst.sort_by(|a, b| b.delta_e.total_cmp(&a.delta_e));
    println!("Worst-predicted mixes (layers bottom to top; printed -> predicted):");
    for r in worst.iter().take(WORST_SHOWN) {
        println!(
            "  {:>5.1}  {} -> {}  {}",
            r.delta_e,
            reflectance_hex(r.measured),
            reflectance_hex(r.predicted),
            describe_stack(&r.patch, &set)
        );
    }

    let compared: Vec<Compared> =
        result.results.iter().map(|r| Compared { patch: r.patch.clone(), measured: r.measured, model: r.predicted }).collect();
    write_reading(&args.check, &set, &layout, &reading)?;
    write_check(&args.check, &photo, &corners, &layout, &set, &compared, "printed-vs-predicted")
}

/// The paper around a print is sampled this far from its edge, in mm. A
/// print fills more of the frame than a chart does and is thin enough to
/// cast next to no shadow, so the band sits closer in.
const PRINT_PAPER_BAND_MM: [f64; 2] = [5.0, 12.0];
/// A column of layers is measured only this many pixels clear of any other,
/// since light bleeds sideways and the photo is never placed to the pixel.
const COLUMN_INSET: usize = 2;
/// Columns with less than this much measurable area are left out, in mm².
const COLUMN_MIN_MM2: f64 = 4.0;
/// How much larger than the print's pixels the comparison images are drawn.
const COMPARE_SCALE: usize = 2;
/// The whole image is also compared after smoothing both the prediction
/// and the photo by this much, in mm, which takes out the light that
/// bleeds between neighbouring stacks and small errors in placing the photo.
const COMPARE_BLUR_MM: f64 = 1.0;

/// A Gaussian blur in linear light.
fn blurred(image: &LinearImage, sigma_px: f32) -> LinearImage {
    let raw: Vec<f32> = image.pixels.iter().flatten().copied().collect();
    let buffer = image::Rgb32FImage::from_raw(image.width as u32, image.height as u32, raw).expect("buffer matches dimensions");
    let pixels = image::imageops::blur(&buffer, sigma_px).pixels().map(|p| p.0).collect();
    LinearImage { width: image.width, height: image.height, pixels }
}

/// A reflectance image as someone looking at the print sees it.
fn image_as_viewed(image: &LinearImage, black_level: f64) -> LinearImage {
    let pixels = image.pixels.iter().map(|p| as_viewed(p.map(f64::from), black_level)).collect();
    LinearImage { width: image.width, height: image.height, pixels }
}

/// Mean, median, 95th percentile and worst of values that each stand for a
/// number of pixels.
fn weighted_spread(mut values: Vec<(f32, usize)>) -> Option<(f32, f32, f32, f32)> {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: usize = values.iter().map(|v| v.1).sum();
    let worst = values.last()?.0;
    let mean = values.iter().map(|&(v, n)| f64::from(v) * n as f64).sum::<f64>() / total as f64;
    let at = |share: f64| {
        let mut seen = 0;
        values.iter().find(|&&(_, n)| { seen += n; seen as f64 >= share * total as f64 }).map_or(worst, |v| v.0)
    };
    Some((mean as f32, at(0.5), at(0.95), worst))
}

/// A measured stack as printed and as predicted, with the pixels it was
/// measured on.
type Judged = ([f64; 3], [f64; 3], usize);

fn compare(args: &CompareArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let print = read_print(&args.print)?;
    if print.has_absent() {
        bail!(
            "{} is a cutout: compare reads a photo by the frame around a rectangular print, and a cutout has none",
            args.print.display()
        );
    }
    let set = select_filaments(&library, &print.filaments)?;
    let layout = reading_layout(&print);
    if !layout.patches.iter().any(|p| p.kind == PatchKind::Reference) {
        bail!("this print has no frame to read a photo by; export it with --frame");
    }

    let photo = load_image(&args.photo)?;
    let corners = parse_corners(&args.corners)?;
    let options = CaptureOptions {
        paper_reflectance: args.paper_reflectance,
        paper_band_mm: PRINT_PAPER_BAND_MM,
        ..CaptureOptions::default()
    };
    let reading = read_photo(&photo, &corners, &layout, &options)?;
    let paper = reading.paper_reflectance;
    let seen = reading.light.flatten(&photo, &corners, &layout)?;
    let min_px = (COLUMN_MIN_MM2 / (print.pixel_mm * print.pixel_mm)).ceil() as usize;
    let columns = read_columns(&print, &seen, print.image_px, COLUMN_INSET, min_px);
    if columns.is_empty() {
        bail!("no part of the print is large enough to measure");
    }
    let [left, top, right, bottom] = print.image_px;
    let measured_px: usize = columns.iter().map(|c| c.pixels).sum();
    println!(
        "Measured {} of the print's {} distinct stacks, on {:.0}% of the image (the rest is within {:.1} mm of an edge between stacks)",
        columns.len(),
        print.columns.len(),
        100.0 * measured_px as f64 / ((right - left) * (bottom - top)) as f64,
        COLUMN_INSET as f64 * print.pixel_mm
    );

    let params = EstimateParams::default();
    let optics: Vec<Optics> = set.iter().map(|f| f.optics(&params)).collect();
    let estimates: Vec<Optics> = set.iter().map(|f| f.estimated_optics(&params)).collect();
    for f in set.iter().filter(|f| f.measured.is_none()) {
        println!("note: {} has not been calibrated; its library color and TD stand in", f.label());
    }

    // The photo's exposure is settled on the frame's light band: the factor
    // per channel that makes its measured patches match what a set of
    // optics predicts for them.
    let band_anchor = |optics: &[Optics]| -> [f64; 3] {
        std::array::from_fn(|c| {
            let mut ratios: Vec<f64> = reading
                .measurements
                .iter()
                .filter(|m| m.patch.kind == PatchKind::Reference && m.reflectance[c] > 0.0)
                .map(|m| predict_patch(optics, &layout, &m.patch, paper)[c] / m.reflectance[c])
                .collect();
            ratios.sort_by(f64::total_cmp);
            ratios.get(ratios.len() / 2).copied().unwrap_or(1.0)
        })
    };
    let lab = |v: [f64; 3]| linear_to_oklab(v.map(|c| c.max(0.0) as f32));
    // Each measured column as printed and as predicted, with its pixels.
    let judge = |optics: &[Optics], anchor: [f64; 3]| -> Vec<Judged> {
        let predicted = expected(&print, optics, paper);
        columns
            .iter()
            .map(|c| (std::array::from_fn(|i| c.reflectance[i] * anchor[i]), predicted[c.column], c.pixels))
            .collect()
    };
    let differences = |judged: &[Judged]| -> Vec<(f32, usize)> {
        judged.iter().map(|&(printed, predicted, pixels)| (delta_e(lab(printed), lab(predicted)), pixels)).collect()
    };

    let anchor = band_anchor(&optics);
    println!(
        "Measurements scaled by {:.3} / {:.3} / {:.3} (red / green / blue) to match the frame's light band",
        anchor[0], anchor[1], anchor[2]
    );
    let frame_check = validate(&optics, &layout, &reading.measurements, paper, anchor);
    let misplaced = misplaced_tools(&optics, &layout, &frame_check, paper);
    for &(tool, other) in &misplaced {
        println!("warning: tool {}'s swatch looks like {}, not {}", tool + 1, set[other].label(), set[tool].label());
    }
    if !misplaced.is_empty() {
        println!("warning: the filaments seem to have been loaded in a different order from the print's; the figures below assume the print's order");
    }

    let judged = judge(&optics, anchor);
    let from_estimates = judge(&estimates, band_anchor(&estimates));
    // Optics refitted to this print: the best this kind of model can do
    // for it, the frame's patches included.
    let column_patch = |c: &ColumnReading| Patch {
        kind: PatchKind::Flat,
        stack: print.columns[c.column].clone(),
        rect_px: [c.example_px[0], c.example_px[1], c.example_px[0] + 1, c.example_px[1] + 1],
    };
    let mut everything: Vec<PatchMeasurement> = reading.measurements.clone();
    everything.extend(columns.iter().map(|c| PatchMeasurement { patch: column_patch(c), reflectance: c.reflectance }));
    let scaled: Vec<PatchMeasurement> = everything
        .iter()
        .map(|m| PatchMeasurement { patch: m.patch.clone(), reflectance: std::array::from_fn(|c| m.reflectance[c] * anchor[c]) })
        .collect();
    let refit = fit_optics(&optics, &layout, paper, &scaled);
    let refitted = judge(&refit.optics, anchor);

    println!("Predicted vs printed color of the measured stacks (100 x Oklab distance; about 2 is just noticeable):");
    println!("  {:<26} {:>6} {:>6} {:>7} {:>10} {:>6} {:>13}", "", "stacks", "mean", "median", "95% under", "worst", "mean by area");
    for (label, judged) in [
        ("calibrated", &judged),
        ("from color and TD alone", &from_estimates),
        ("refitted to this print", &refitted),
    ] {
        let by_area = weighted_spread(differences(judged)).map_or(0.0, |s| s.0);
        if let Some((n, mean, median, most, worst)) = spread(differences(judged).iter().map(|d| d.0).collect()) {
            println!("  {label:<26} {n:>6} {mean:>6.1} {median:>7.1} {most:>10.1} {worst:>6.1} {by_area:>13.1}");
        }
    }

    let total = measured_px as f64;
    let mut worst: Vec<(f32, &ColumnReading, &Judged)> =
        differences(&judged).iter().zip(&columns).zip(&judged).map(|((d, c), j)| (d.0, c, j)).collect();
    worst.sort_by(|a, b| (b.0 * b.1.pixels as f32).total_cmp(&(a.0 * a.1.pixels as f32)));
    println!("Stacks that cost the most (difference x area; layers bottom to top; printed -> predicted):");
    for (difference, column, (printed, predicted, _)) in worst.iter().take(WORST_SHOWN) {
        println!(
            "  {:>5.1}  {:>4.1}% of the measured area  {} -> {}  {}",
            difference,
            100.0 * column.pixels as f64 / total,
            reflectance_hex(*printed),
            reflectance_hex(*predicted),
            describe_stack(&column_patch(column), &set)
        );
    }

    // Check files: the print as photographed beside the prediction, where
    // they differ, the table, and the measurements for `photogen fit`.
    std::fs::create_dir_all(&args.check).with_context(|| format!("creating {}", args.check.display()))?;
    let predicted_colors = expected(&print, &optics, paper);
    let predicted = LinearImage {
        width: print.width,
        height: print.height,
        pixels: print.column_of.iter().map(|&c| predicted_colors[c as usize].map(|v| v as f32)).collect(),
    };
    let printed = LinearImage {
        width: seen.width,
        height: seen.height,
        pixels: seen.pixels.iter().map(|p| std::array::from_fn(|c| p[c] * anchor[c] as f32)).collect(),
    };
    let enlarge = |image: &LinearImage| to_rgb_image(&image.resize(image.width * COMPARE_SCALE, image.height * COMPARE_SCALE));
    let (printed_rgb, predicted_rgb) = (enlarge(&printed), enlarge(&predicted));
    printed_rgb.save(args.check.join("printed.png"))?;
    let mut side_by_side = RgbImage::new(2 * printed_rgb.width(), printed_rgb.height());
    image::imageops::replace(&mut side_by_side, &predicted_rgb, 0, 0);
    image::imageops::replace(&mut side_by_side, &printed_rgb, i64::from(printed_rgb.width()), 0);
    side_by_side.save(args.check.join("predicted-vs-printed.png"))?;
    let pixel_errors: Vec<f32> = printed
        .pixels
        .iter()
        .zip(&predicted.pixels)
        .map(|(&a, &b)| delta_e(linear_to_oklab(a.map(|v| v.max(0.0))), linear_to_oklab(b)))
        .collect();
    let heat_rgb: Vec<u8> = pixel_errors.iter().flat_map(|&e| heat(e, ERROR_FULL_SCALE)).collect();
    RgbImage::from_raw(print.width as u32, print.height as u32, heat_rgb)
        .expect("buffer matches dimensions")
        .save(args.check.join("difference.png"))?;
    // The same after smoothing both, and how the print differs in tone.
    let sigma = (COMPARE_BLUR_MM / print.pixel_mm) as f32;
    let (smooth_printed, smooth_predicted) = (blurred(&printed, sigma), blurred(&predicted, sigma));
    let labs = |image: &LinearImage| -> Vec<_> { image.pixels.iter().map(|&p| linear_to_oklab(p.map(|v| v.max(0.0)))).collect() };
    let (printed_lab, predicted_lab) = (labs(&smooth_printed), labs(&smooth_predicted));
    let smooth_errors: Vec<f32> = printed_lab.iter().zip(&predicted_lab).map(|(&a, &b)| delta_e(a, b)).collect();
    let lightness: Vec<f32> = printed_lab.iter().zip(&predicted_lab).map(|(a, b)| 100.0 * (a[0] - b[0])).collect();
    let colorfulness: Vec<f32> =
        printed_lab.iter().zip(&predicted_lab).map(|(a, b)| 100.0 * (a[1].hypot(a[2]) - b[1].hypot(b[2]))).collect();
    // The same again as someone looking at the print sees it, with what the
    // darkest stack reflects shown as black. That is the color a plan aims
    // at, and it makes more of differences in the dark tones.
    let black = black_level(&predicted_colors);
    let viewed_labs = |image: &LinearImage| -> Vec<_> {
        image.pixels.iter().map(|&p| linear_to_oklab(as_viewed(p.map(f64::from), black))).collect()
    };
    let (printed_seen, predicted_seen) = (viewed_labs(&smooth_printed), viewed_labs(&smooth_predicted));
    let seen_errors: Vec<f32> = printed_seen.iter().zip(&predicted_seen).map(|(&a, &b)| delta_e(a, b)).collect();
    let seen_lightness: Vec<f32> = printed_seen.iter().zip(&predicted_seen).map(|(a, b)| 100.0 * (a[0] - b[0])).collect();
    let seen_colorfulness: Vec<f32> =
        printed_seen.iter().zip(&predicted_seen).map(|(a, b)| 100.0 * (a[1].hypot(a[2]) - b[1].hypot(b[2]))).collect();
    // A sheet is judged print by print; anything else as one image.
    let parts: Vec<(String, [usize; 4])> = if print.panels.is_empty() {
        vec![("Whole image".to_string(), print.image_px)]
    } else {
        print.panels.iter().map(|panel| (format!("Panel {}", panel.name), panel.rect_px)).collect()
    };
    for (name, rect) in &parts {
        let [left, top, right, bottom] = *rect;
        let within = |values: &[f32]| -> Vec<f32> {
            (top..bottom).flat_map(|y| (left..right).map(move |x| y * print.width + x)).map(|i| values[i]).collect()
        };
        if !print.panels.is_empty() {
            let own = read_columns(&print, &seen, *rect, COLUMN_INSET, min_px);
            let own_px: usize = own.iter().map(|c| c.pixels).sum();
            let differences: Vec<(f32, usize)> = own
                .iter()
                .map(|c| {
                    let printed: [f64; 3] = std::array::from_fn(|i| c.reflectance[i] * anchor[i]);
                    (delta_e(lab(printed), lab(predicted_colors[c.column])), c.pixels)
                })
                .collect();
            let by_area = weighted_spread(differences.clone()).map_or(0.0, |s| s.0);
            match spread(differences.iter().map(|d| d.0).collect()) {
                Some((n, mean, median, most, _)) => println!(
                    "{name}, its {n} measured stacks ({:.0}% of it): mean {mean:.1}, median {median:.1}, 95% under {most:.1}, mean by area {by_area:.1}",
                    100.0 * own_px as f64 / ((right - left) * (bottom - top)) as f64
                ),
                None => println!("{name}: no stack in it is large enough to measure"),
            }
        }
        if let Some((_, mean, median, most, _)) = spread(within(&pixel_errors)) {
            println!("{name}, pixel by pixel, edges between stacks included: mean {mean:.1}, median {median:.1}, 95% under {most:.1}");
        }
        if let Some((n, mean, median, most, _)) = spread(within(&smooth_errors)) {
            println!("{name}, both smoothed over {COMPARE_BLUR_MM} mm: mean {mean:.1}, median {median:.1}, 95% under {most:.1}");
            println!(
                "{name}, the print against its prediction, on average: lightness {:+.1}, colorfulness {:+.1} (both of 100)",
                within(&lightness).iter().sum::<f32>() / n as f32,
                within(&colorfulness).iter().sum::<f32>() / n as f32
            );
        }
        if let Some((n, mean, median, most, _)) = spread(within(&seen_errors)) {
            println!(
                "{name}, as it is seen, smoothed likewise: mean {mean:.1}, median {median:.1}, 95% under {most:.1}; lightness {:+.1}, colorfulness {:+.1}",
                within(&seen_lightness).iter().sum::<f32>() / n as f32,
                within(&seen_colorfulness).iter().sum::<f32>() / n as f32
            );
        }
    }
    let mut viewed = RgbImage::new(2 * printed_rgb.width(), printed_rgb.height());
    image::imageops::replace(&mut viewed, &enlarge(&image_as_viewed(&predicted, black)), 0, 0);
    image::imageops::replace(&mut viewed, &enlarge(&image_as_viewed(&printed, black)), i64::from(printed_rgb.width()), 0);
    viewed.save(args.check.join("as-viewed.png"))?;

    let mut table = String::from("stack bottom to top,share of measured area,printed_r,printed_g,printed_b,predicted_r,predicted_g,predicted_b,color_difference\n");
    for ((printed, predicted, pixels), column) in judged.iter().zip(&columns) {
        let numbers: Vec<String> = printed.iter().chain(predicted).map(|v| format!("{v:.4}")).collect();
        table += &format!(
            "{},{:.4},{},{:.2}\n",
            describe_stack(&column_patch(column), &set),
            *pixels as f64 / total,
            numbers.join(","),
            delta_e(lab(*printed), lab(*predicted))
        );
    }
    std::fs::write(args.check.join("stacks.csv"), table)?;
    let file = ReadingFile {
        filaments: print.filaments.clone(),
        layout: Layout { patches: everything.iter().map(|m| m.patch.clone()).collect(), ..layout.clone() },
        paper_reflectance: paper,
        reflectance: everything.iter().map(|m| m.reflectance).collect(),
    };
    std::fs::write(args.check.join("reading.json"), file.to_json())?;
    println!(
        "Wrote predicted-vs-printed.png (prediction | photo, as measured), as-viewed.png (the same with the print's black shown as black), \
         printed.png, difference.png (white = {ERROR_FULL_SCALE}+), stacks.csv and reading.json (for `photogen fit`) to {}",
        args.check.display()
    );
    Ok(())
}

fn suggest_sets(args: &SuggestArgs) -> Result<()> {
    let library = load_library(&args.library)?;
    let printer = args.printer.printer()?;
    let required = args.require.iter().map(|q| library.find(q)).collect::<Result<Vec<_>, _>>()?;
    let candidates: Vec<usize> = (0..library.filaments.len())
        .filter(|&i| args.include_unowned || library.filaments[i].owned || required.contains(&i))
        .collect();
    if candidates.is_empty() {
        bail!("the library has no owned filaments; pass --include-unowned to consider all of it");
    }
    let image = load_image(&args.image)?;
    // The sets are for what is kept of the picture and no other filaments print.
    let keep = args.keep.as_deref().map(load_mask).transpose()?;
    let left_out = args.leave_out.iter().map(|path| load_mask(path)).collect::<Result<Vec<_>>>()?;
    let others: Vec<(&SubjectMask, bool)> = left_out.iter().map(|mask| (mask, true)).collect();
    let options = SuggestOptions {
        set_size: args.count.unwrap_or(printer.filaments),
        results: if args.buy { args.top.max(PURCHASE_SEEDS) } else { args.top },
        required,
        crop: args.crop.as_ref().map(|c| [c[0], c[1], c[2], c[3]]),
        keep: photogen_core::levels::printed_by(&others, None, keep.as_ref()),
        ..SuggestOptions::default()
    };
    let config = args.stack.for_printer(&printer).config(5);
    let found = suggest(&library.filaments, &candidates, &image, &config, &EstimateParams::default(), &options)?;
    println!(
        "Best sets of {} from {} filaments (mean color error, lower is better):",
        options.set_size,
        candidates.len()
    );
    for s in found.iter().take(args.top) {
        let names: Vec<String> = s
            .filaments
            .iter()
            .map(|&i| {
                let label = library.filaments[i].label();
                if i == s.base { format!("{label} (base)") } else { label }
            })
            .collect();
        println!("  {:5.1}  {}", s.mean_error, names.join(", "));
    }
    if args.buy {
        let list = photogen_io::start::polymaker();
        let offered = list.to_buy(&library.filaments);
        let advice = buying(&library.filaments, &candidates, &found, &offered, &image, &config, &EstimateParams::default(), &options, args.top)?;
        let line = |a: &Advice| {
            let mut names: Vec<String> = a
                .purchase
                .with
                .iter()
                .map(|&i| {
                    let label = library.filaments[i].label();
                    if a.purchase.base == Some(i) { format!("{label} (base)") } else { label }
                })
                .collect();
            let bought = if a.filament.brand == IMAGINED { format!("a {}", a.filament.name) } else { a.filament.label() };
            names.push(if a.purchase.base.is_none() { format!("{bought} (base)") } else { bought });
            format!("{:5.1}  {:+5.1}  {}", a.purchase.mean_error, -a.gain, names.join(", "))
        };
        println!(
            "\nWith one filament bought, of {}'s {} plain {} colors you do not have (error, change from your best set, the set):",
            list.owner,
            offered.len(),
            offered.first().map_or("PLA", |f| f.material.as_str())
        );
        for a in &advice.real {
            println!("  {}", line(a));
        }
        println!("With one filament of a kind, from any maker (a color and a TD to look for, not a product):");
        for a in &advice.imagined {
            let hex = photogen_core::color::to_hex(a.filament.color);
            let like: Vec<String> = a.like.iter().map(|&i| format!("{} (TD {})", offered[i].label(), offered[i].td_mm)).collect();
            println!("  {}\n         about {hex}, TD {} mm; nearest of {}'s: {}", line(a), a.filament.td_mm, list.owner, like.join(", "));
        }
        // Judged as it is printed, to one decimal place.
        let best = advice.real.iter().chain(&advice.imagined).map(|a| (a.gain * 10.0).round() / 10.0).fold(f32::MIN, f32::max);
        if best < WORTHWHILE_GAIN {
            println!("Nothing here gains {WORTHWHILE_GAIN} or more: no one filament would visibly improve on what you have.");
        }
        println!(
            "These are the model's predictions from makers' published colors and TDs, a loose guide: each filament is tried only in your {} best sets, and silk, sparkle, glow and fluorescent filaments are left out.",
            found.len().min(PURCHASE_SEEDS)
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    match &Cli::parse().command {
        Command::Filaments(args) => filaments(args),
        Command::Library(command) => library::run(command),
        Command::Td1s(args) => td1s::run(args),
        Command::Simulate(args) => simulate(args),
        Command::Suggest(args) => suggest_sets(args),
        Command::Calibration(args) => calibration(args),
        Command::Calibrate(args) => calibrate(args),
        Command::Backlit(args) => backlit(args),
        Command::BacklitRead(args) => backlit_read(args),
        Command::Rearlit(args) => rearlit_print(args),
        Command::Validation(args) => validation(args),
        Command::Validate(args) => validate_photo(args),
        Command::Fit(args) => fit(args),
        Command::Sheet(args) => sheet_prints(args),
        Command::Compare(args) => compare(args),
        Command::Project(args) => project(args),
        Command::Depth(args) => run_model(args, &photogen_models::DEPTH),
        Command::Mask(args) => run_model(args, &photogen_models::SUBJECT),
        Command::Object(args) => object(args),
        Command::Printers => {
            printer::list();
            Ok(())
        }
    }
}

/// A watch for the model commands: says on the error stream how far a run
/// has got, one line overwritten in place.
fn progress(name: &'static str) -> impl Fn(Step) -> bool + Sync {
    let last = Mutex::new(None::<String>);
    move |step: Step| {
        let line = match step {
            Step::Checking => format!("checking {name}"),
            Step::Fetching { done, total } => format!("fetching {name} ({} of {} MB)", done >> 20, total >> 20),
            Step::Loading => format!("loading {name}"),
            Step::Running { done, total } => format!("running {name} ({}%)", done * 100 / total.max(1)),
            Step::Finishing => "finishing".into(),
        };
        let mut last = last.lock().unwrap();
        if last.as_deref() != Some(&line) {
            eprint!("\r{line:<60}");
            *last = Some(line);
        }
        true
    }
}

/// Cuts out the object under the clicks, fetching the model the first time,
/// and lists every guess the model made with its share of the photo and its
/// confidence.
fn object(args: &ObjectArgs) -> Result<()> {
    use photogen_models::{Choice, Click, OBJECT_DECODER, OBJECT_ENCODER, Objects};
    let image = load_image(&args.image)?;
    let file = |given: &Option<PathBuf>, model: &ModelFile| -> Result<PathBuf> {
        Ok(match given {
            Some(path) => path.clone(),
            None => photogen_models::fetch::ensure(
                model,
                &photogen_models::fetch::models_dir()?,
                &progress(model.name),
            )?,
        })
    };
    let (encoder, decoder) = (file(&args.encoder, &OBJECT_ENCODER)?, file(&args.decoder, &OBJECT_DECODER)?);
    let threads = args.threads.unwrap_or_else(photogen_models::objects::threads);
    let watch = progress("MobileSAM");
    let started = Instant::now();
    let objects = Objects::load_with_threads(&encoder, &decoder, threads, &watch)?;
    let load_seconds = started.elapsed().as_secs_f64();

    // Each half's time in three parts: making its input, up to its last step
    // of loading; preparing the model for the input's shape, which a second
    // input of that shape is spared, up to its first step of running; and
    // running.
    let marks = Mutex::new((None::<Instant>, None::<Instant>));
    let timed = |step: Step| {
        let mut marks = marks.lock().unwrap();
        match step {
            Step::Loading => marks.0 = Some(Instant::now()),
            Step::Running { .. } if marks.1.is_none() => marks.1 = Some(Instant::now()),
            _ => {}
        }
        watch(step)
    };
    let phases = |started: Instant| {
        let ended = Instant::now();
        let (loaded, running) = std::mem::take(&mut *marks.lock().unwrap());
        let (loaded, running) = (loaded.unwrap_or(started), running.unwrap_or(ended));
        [loaded - started, running - loaded, ended - running].map(|d| d.as_secs_f64())
    };
    let started = Instant::now();
    let seen = objects.see(&image, &timed)?;
    let [shrinking, encoder_preparing, encoder_running] = phases(started);

    let clicks: Vec<Click> = args
        .points
        .iter()
        .map(|&(x, y)| Click::on(x, y))
        .chain(args.away.iter().map(|&(x, y)| Click::not(x, y)))
        .collect();
    let started = Instant::now();
    let answer = match args.at_once {
        true => objects.answer(&seen, &clicks, &timed)?,
        false => objects.answer_in_turn(&seen, &clicks, &timed)?,
    };
    let [_, decoder_preparing, decoder_running] = phases(started);
    // In turn, the model is prepared for each number of points as it comes.
    let answering = match args.at_once || clicks.len() == 1 {
        true => format!("answering the clicks {decoder_running:.3} (and {decoder_preparing:.3} preparing for their number)"),
        false => format!("answering the {} clicks in turn {:.3}, preparing for each number of them included", clicks.len(), started.elapsed().as_secs_f64()),
    };
    let choice = args.guess.map_or(Choice::Auto, Choice::Guess);
    let Some(kept) = answer.choose(choice) else {
        bail!("there is no guess {}: the model gave {}", args.guess.unwrap_or(0), answer.guesses.len());
    };
    let started = Instant::now();
    let mask = answer.mask(kept);
    let enlarge_seconds = started.elapsed().as_secs_f64();
    eprintln!();

    let share = |mask: &photogen_core::cutout::SubjectMask| {
        mask.coverage.iter().filter(|&&v| v > 0.5).count() as f64 / mask.coverage.len() as f64
    };
    let mut listed = Vec::new();
    for (n, guess) in answer.guesses.iter().enumerate() {
        let this = if n == kept { mask.clone() } else { answer.mask(n) };
        listed.push(format!("{:.3} {:.2}", share(&this), guess.confidence));
        if let Some(prefix) = &args.candidates {
            save_mask(&this, Path::new(&format!("{prefix}_{n}.png")))?;
        }
    }
    println!("guesses (share of photo, confidence): {}", listed.join(", "));
    save_mask(&mask, &args.out)?;
    println!(
        "Wrote {}: {} x {}, white is the object (guess {kept} of {}, confidence {:.2})",
        args.out.display(),
        image.width,
        image.height,
        answer.guesses.len(),
        answer.guesses[kept].confidence,
    );
    println!(
        "MobileSAM on {threads} threads, in seconds: reading the files {load_seconds:.2}; seeing the photo \
         {encoder_running:.2} (and {shrinking:.2} shrinking it, {encoder_preparing:.2} preparing for its shape); \
         {answering}; enlarging the kept mask to the photo {enlarge_seconds:.3}"
    );
    Ok(())
}

/// Makes a depth map or a subject mask for a photo, fetching the model the
/// first time, and says on the error stream how far it has got.
fn run_model(args: &ModelArgs, model: &ModelFile) -> Result<()> {
    let started = Instant::now();
    let watch = progress(model.name);
    let image = load_image(&args.image)?;
    let path = match &args.model {
        Some(path) => path.clone(),
        None => photogen_models::fetch::ensure(model, &photogen_models::fetch::models_dir()?, &watch)?,
    };
    let loaded = Instant::now();
    if model == &photogen_models::DEPTH {
        let map = photogen_models::depth(&image, &path, &watch)?;
        save_depth(&map, &args.out)?;
    } else {
        let mask = photogen_models::subject(&image, &path, &watch)?;
        save_mask(&mask, &args.out)?;
    }
    eprintln!();
    println!(
        "Wrote {}: {} x {}, {} ({}: {:.1} s to load and run, {:.1} s in all)",
        args.out.display(),
        image.width,
        image.height,
        if model == &photogen_models::DEPTH { "lighter is nearer" } else { "white is subject" },
        model.name,
        loaded.elapsed().as_secs_f64(),
        started.elapsed().as_secs_f64(),
    );
    Ok(())
}
