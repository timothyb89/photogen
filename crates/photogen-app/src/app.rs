//! The planning screen: opening, exporting, cropping and the printer in a
//! toolbar along the top; the image and its maps, the filaments and the
//! settings in three panels of their own on the left, each resizable; the
//! source beside the predicted print in the middle; statistics in a panel on
//! the right that starts closed, with their headline in the status line. It
//! reaches files and threads only through [`Host`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, Pos2, Rect, RichText, Sense, TextureFilter, TextureHandle,
    TextureOptions, TextureWrapMode, Ui, Vec2, pos2, vec2,
};
use photogen_core::cutout::{BorderHeight, Hang, SubjectMask};
use photogen_core::filament::Library;
use photogen_core::job::{Maps, Mode, Order, SHADING_KEPT_WITH_MAP, Settings, TEXTURE_WITH_DEPTH_MM, Width, base_fits_layers, width_warnings};
use photogen_core::printer::Printer;
use photogen_core::raster::LinearImage;
use photogen_core::texture::{DepthMap, Steep};
use photogen_core::watch::Stage;
use serde::{Deserialize, Serialize};

use photogen_core::color::to_hex;

use crate::choice::Choice;
use crate::crop::{self, Handle};
use crate::host::{Event, ExportReport, ExportRequest, FileKind, Host, Job, LibraryFile, Outcome};
use crate::suggestions::Suggesting;

mod filaments;
mod levels;
mod meter;
mod models;
mod picking;
mod printer;
mod project;
mod wizard;

use crate::maps::{MapKind, ModelUse};
use crate::pick::{Picking, Target};
use filaments::{Manage, Saving, SuggestKey};
use meter::MeterState;
use wizard::Wizard;
pub use wizard::{Entry as GuideEntry, Source as GuideSource, Step as GuideStep};
pub use picking::PickTool;
use models::{MapSource, Making};
use crate::pictures::{self, Picture};
use crate::report::{self, Report};
use crate::schedule::{Schedule, stage_words};
use crate::solid::{self, Orbit};
use crate::view::{self, View};

/// The longer side, in pixels, a shading map is kept at: more than a print
/// of 270 mm has at a 0.4 mm nozzle.
const SHADING_SIDE: usize = 768;

/// What the buttons that open a photo say they open.
const OPEN_HELP: &str = "Open a photo, or a print exported from here (its .3mf) to carry on with it as it was; or drop either on the window";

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

/// What the screen is started with, from the command line.
#[derive(Clone, Debug, Default)]
pub struct Startup {
    pub image: Option<PathBuf>,
    pub depth: Option<PathBuf>,
    /// A subject mask, for a cutout.
    pub mask: Option<PathBuf>,
    /// A shading map, for lifting shadows.
    pub shading: Option<PathBuf>,
    pub library: Option<PathBuf>,
    pub calibration: Option<PathBuf>,
    /// Queries such as "charcoal black", resolved against the library.
    pub filaments: Vec<String>,
    pub settings: Option<Settings>,
    /// Settings to read through the host and start from, where they cannot
    /// be read before the screen starts (in a browser).
    pub settings_file: Option<PathBuf>,
    /// Export the first plan made here, as "Export 3MF…" would.
    pub export: Option<PathBuf>,
    /// The pictures to show, left then right.
    pub pictures: Option<[Picture; 2]>,
    /// Open the suggested filaments at once.
    pub suggest: bool,
    /// A library to bring into the user's own once the screen has read
    /// what it has.
    pub import: Option<PathBuf>,
    /// A map to make with its model once the image is in, as "Make" or
    /// "Find" would, asking first if the model must be fetched.
    pub make: Option<MapKind>,
    /// A point to pick the subject at, as shares of the photo seen: the
    /// picking view is opened, clicked there and its guess used.
    pub pick: Option<[f32; 2]>,
    /// Objects on levels: a levels file, or one object's mask.
    pub levels: Option<PathBuf>,
}

/// What is kept between runs of the app.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub library: Option<PathBuf>,
    pub calibration: Option<PathBuf>,
    pub choice: Choice,
    pub settings: Settings,
    /// Whether the statistics panel is open.
    pub statistics_open: bool,
    /// The left column's width, in points.
    pub left_width: Option<f32>,
    /// The heights of the Image and Filaments panels above the settings,
    /// in points.
    pub image_height: Option<f32>,
    pub filaments_panel_height: Option<f32>,
    /// The printer the user last described, when it is none of the
    /// templates, to go back to after trying one.
    pub own_printer: Option<Printer>,
    /// Whether an export leaves the photo and its maps out of the file.
    pub leave_out_pictures: bool,
}

/// The left column's width, in points, until the user drags it.
const LEFT_WIDTH: f32 = 450.0;

/// The shares of the left column's height the Image and Filaments panels
/// take until the user drags their edges; the settings have the rest.
const IMAGE_SHARE: f32 = 0.17;
const FILAMENTS_SHARE: f32 = 0.43;

/// The least height of the Image, Filaments and Settings panels, in points.
const LEAST_PANEL: f32 = 90.0;

/// The most of the left column the Image panel takes by itself to show
/// all it holds (a cutout's controls, a list of levels), and the least it
/// leaves the Filaments panel when it grows. Past the first it scrolls; a
/// drag of its edge can still go further.
const IMAGE_MOST: f32 = 0.45;
const FILAMENTS_LEAST: f32 = 0.22;

/// A crop being dragged: the handle held, the crop when the drag began,
/// and the crop as dragged so far. The settings take it when the drag ends.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CropDrag {
    handle: Handle,
    start: [f64; 4],
    now: [f64; 4],
}

/// Everything a plan depends on, compared frame to frame to tell when to
/// plan again.
#[derive(Clone, Debug, PartialEq)]
struct Inputs {
    image: u64,
    maps: u64,
    library: u64,
    chosen: Vec<String>,
    /// Every filament the job is given, the print's own and then those
    /// only levels use, by label: one level's own filament in place of
    /// another can leave every position in the settings as it was.
    set: Vec<String>,
    settings: Settings,
}

/// A plan on screen, with the pictures already sent to the graphics card.
struct Shown {
    /// The ticket it was planned with.
    ticket: u64,
    outcome: Outcome,
    textures: HashMap<Picture, TextureHandle>,
    /// The printed layer last drawn, counted from 0 at the bottom.
    layer: Option<(usize, TextureHandle)>,
}

/// How the slicer must be set up for an exported plan.
#[derive(Clone, Debug, Default)]
struct Slicing {
    layer_height_mm: f64,
    first_layer_mm: f64,
    /// The filament for each tool, first tool first.
    labels: Vec<String>,
    /// The pictures the file names and was asked not to hold, in words.
    left_out: Vec<String>,
}

/// An export, as the command line reports it.
struct Exported {
    report: ExportReport,
    slicing: Slicing,
}

pub struct App {
    host: Box<dyn Host>,
    /// Whether the printer's window is open.
    printer_window: bool,
    /// The printer the user last described, when it is none of the templates.
    own_printer: Option<Printer>,

    image: Option<(PathBuf, Arc<LinearImage>)>,
    /// The bytes of the file the image was read from, where the host had
    /// them: an exported print keeps them as its photo.
    image_source: Option<Arc<Vec<u8>>>,
    /// The filaments a print just opened was planned with, until the
    /// library is there to compare their values with.
    opened_with: Option<Vec<photogen_core::filament::Filament>>,
    /// Whether an export leaves the photo, the depth map and the shading
    /// map out of its file, which then only names them.
    leave_out_pictures: bool,
    /// A print opened from a file that names its photo and does not hold
    /// it, until that photo is opened.
    waiting: Option<(PathBuf, Box<crate::host::Project>)>,
    /// The maps a print just opened was planned with and its file only
    /// named, to know them by when they are opened.
    expected: project::Expected,
    image_preview: Option<TextureHandle>,
    depth: Option<(MapSource, DepthMap)>,
    mask: Option<(MapSource, SubjectMask)>,
    /// A picture of the light on the scene, for lifting shadows, and the
    /// file it came from.
    shading: Option<(PathBuf, LinearImage)>,
    /// A model making a depth map or finding the subject.
    making: Option<Making>,
    /// Counts model runs, to tell their answers apart.
    map_tickets: u64,
    /// What the screen is asking leave to fetch a model for.
    asking_fetch: Option<ModelUse>,
    /// Picking an object by clicking it, while the view for it is open.
    picking: Option<Picking>,
    /// Objects on levels of their own, bottom first.
    levels: levels::Levels,
    /// What the next picking is for.
    pick_target: Target,
    /// The picture of what the mask being picked would keep.
    pick_shown: picking::PickShown,
    /// What the pointer does on the photo while picking, and the brush's
    /// radius, as a share of the longer side of the part shown.
    pick_tool: picking::PickTool,
    pick_brush: f32,
    /// What the subject mask was picked with, while it is the mask picked.
    pick_kept: Option<crate::pick::Kept>,
    /// How long the model took to answer the last clicks, in seconds.
    pick_seconds: Option<f64>,
    /// What each map's row last said of a run, and whether it failed.
    map_said: HashMap<MapKind, (bool, String)>,
    /// The depth map and mask as the core takes them.
    maps: Arc<Maps>,
    library_path: Option<PathBuf>,
    calibration_path: Option<PathBuf>,
    library: Option<Library>,
    /// The file the library on screen was read from, and whether it is
    /// one of photogen's own.
    library_file: Option<LibraryFile>,
    /// There is no library to read at all: the first run.
    no_library: bool,
    library_error: Option<String>,
    unmatched: Vec<String>,
    /// Whether the next library read follows a change made here, after
    /// which chosen filaments it no longer holds are let go.
    forget_missing: bool,
    /// A change to the library, or an import, being written.
    saving: Option<Saving>,
    /// The library window.
    manage: Manage,
    /// The TD1S meter, read in the library window.
    meter: MeterState,
    /// The set-up guide, which makes a first library.
    wizard: Wizard,
    /// Whether the library has been asked for and not yet read, after
    /// which a change made now would start from what it was.
    library_reloading: bool,
    /// Filament sets suggested for the image.
    suggesting: Suggesting<SuggestKey>,
    /// The level, by id, whose own filaments the suggestions are for; the
    /// print's when none.
    suggest_for: Option<u64>,
    /// Counts rankings started, to tell their answers apart.
    suggest_tickets: u64,
    /// Filaments named on the command line, waiting for the library.
    queries: Option<Vec<String>>,
    /// Where to export the first plan made, as asked at start-up.
    export_pending: Option<PathBuf>,
    /// A library to bring in once the library has been read, as asked at
    /// start-up.
    import_pending: Option<PathBuf>,
    /// A map to make, and a point to pick the subject at, once the image
    /// is in, as asked at start-up; and whether that picking has begun.
    make_pending: Option<MapKind>,
    pick_pending: Option<([f32; 2], bool)>,
    /// A settings file whose base, covered and border filaments, positions
    /// in the set, wait for the set.
    positions: Option<Settings>,
    choice: Choice,
    settings: Settings,
    /// Counts loads of the image, the maps and the library, so that a new
    /// one plans again.
    loads: [u64; 3],

    schedule: Schedule,
    /// The stage the running plan has reached.
    stage: Option<Stage>,
    inputs: Option<Inputs>,
    shown: Option<Shown>,
    plan_error: Option<String>,

    view: View,
    left: Picture,
    right: Picture,
    layer: usize,
    /// Where the 3D view looks from, and how much it stretches heights.
    orbit: Orbit,
    framed: bool,
    /// The plan being exported, as the slicer needs to know it.
    exporting: Option<Slicing>,
    exported: Option<Result<Exported, String>>,
    /// Whether the last export's report is open.
    export_window: bool,
    /// Notes and errors from loading files, newest last.
    messages: Vec<(bool, String)>,

    statistics_open: bool,
    left_width: f32,
    /// The heights of the Image and Filaments panels; until the user drags
    /// them, shares of the column.
    image_height: Option<f32>,
    filaments_height: Option<f32>,
    /// How tall the Image panel's contents were when last drawn, and the
    /// panel height that would show all of them, set when that changes
    /// and taken up by the next frame.
    image_content: Option<f32>,
    image_fit: Option<f32>,
    /// Whether the middle shows the whole image for choosing the crop.
    cropping: bool,
    crop_drag: Option<CropDrag>,
    /// Whether a dragged crop keeps its shape.
    crop_shape: bool,
    /// Squares shown where nothing is printed.
    checker: Option<TextureHandle>,
    /// Whether the middle shows the whole image for placing a cutout's hole
    /// or loop by clicking on it.
    placing: bool,
}

impl App {
    /// A screen restoring what was `remembered`, the printer among the
    /// settings, and then taking what `startup` names.
    pub fn new(mut host: Box<dyn Host>, remembered: Option<Remembered>, startup: Startup) -> Self {
        let had_memory = remembered.is_some();
        let remembered = remembered.unwrap_or_default();
        let library_path = startup.library.or(remembered.library);
        // A first run, which the set-up guide opens for: nothing
        // remembered, and no library named.
        let first_run = !had_memory && library_path.is_none();
        let calibration_path = match (startup.calibration, had_memory) {
            (Some(path), _) => Some(path),
            (None, true) => remembered.calibration,
            (None, false) => host.default_calibration(),
        };
        let positions = startup.settings.clone();
        // Levels come with their masks, from a levels file, not with settings.
        let settings = Settings { levels: Vec::new(), ..startup.settings.unwrap_or(remembered.settings) };
        host.load_library(library_path.clone(), calibration_path.clone());
        if let Some(path) = startup.levels {
            host.load_levels(path);
        }
        if let Some(path) = startup.image {
            host.load_image(path);
        }
        if let Some(path) = startup.depth {
            host.load_depth(path);
        }
        if let Some(path) = startup.mask {
            host.load_mask(path);
        }
        if let Some(path) = startup.shading {
            host.load_shading(path);
        }
        if let Some(path) = startup.settings_file {
            host.load_settings(path);
        }
        Self {
            export_pending: startup.export,
            import_pending: startup.import,
            make_pending: startup.make,
            pick_pending: startup.pick.map(|at| (at, false)),
            host,
            printer_window: false,
            own_printer: remembered.own_printer,
            image: None,
            image_source: None,
            opened_with: None,
            leave_out_pictures: remembered.leave_out_pictures,
            waiting: None,
            expected: project::Expected::default(),
            image_preview: None,
            depth: None,
            mask: None,
            shading: None,
            making: None,
            map_tickets: 0,
            asking_fetch: None,
            picking: None,
            levels: levels::Levels::default(),
            pick_target: Target::Subject,
            pick_shown: Default::default(),
            pick_tool: Default::default(),
            pick_brush: picking::BRUSH,
            pick_kept: None,
            pick_seconds: None,
            map_said: HashMap::new(),
            maps: Arc::new(Maps::default()),
            library_path,
            calibration_path,
            library: None,
            library_file: None,
            no_library: false,
            library_error: None,
            unmatched: Vec::new(),
            forget_missing: false,
            saving: None,
            manage: Manage::default(),
            meter: MeterState::default(),
            wizard: Wizard::new(first_run),
            library_reloading: true,
            suggesting: {
                let mut suggesting = Suggesting::new(settings.printer.filaments);
                if startup.suggest {
                    suggesting.open();
                }
                suggesting
            },
            suggest_tickets: 0,
            suggest_for: None,
            queries: (!startup.filaments.is_empty()).then_some(startup.filaments),
            positions,
            choice: remembered.choice,
            settings,
            loads: [0; 3],
            schedule: Schedule::default(),
            stage: None,
            inputs: None,
            shown: None,
            plan_error: None,
            view: View::FIT,
            left: startup.pictures.map_or(Picture::Source, |p| p[0]),
            right: startup.pictures.map_or(Picture::Predicted, |p| p[1]),
            layer: 0,
            orbit: Orbit::default(),
            framed: false,
            exporting: None,
            exported: None,
            export_window: false,
            messages: Vec::new(),
            statistics_open: remembered.statistics_open,
            left_width: remembered.left_width.unwrap_or(LEFT_WIDTH),
            image_height: remembered.image_height,
            filaments_height: remembered.filaments_panel_height,
            image_content: None,
            image_fit: None,
            cropping: false,
            crop_drag: None,
            crop_shape: false,
            checker: None,
            placing: false,
        }
    }

    pub fn remembered(&self) -> Remembered {
        Remembered {
            library: self.library_path.clone(),
            calibration: self.calibration_path.clone(),
            choice: self.choice.clone(),
            settings: self.settings.clone(),
            statistics_open: self.statistics_open,
            left_width: Some(self.left_width),
            image_height: self.image_height,
            filaments_panel_height: self.filaments_height,
            own_printer: self.own_printer.clone(),
            leave_out_pictures: self.leave_out_pictures,
        }
    }

    /// Closes the window that reports the last export.
    pub fn close_export_report(&mut self) {
        self.export_window = false;
    }

    /// Opens or closes the statistics panel.
    pub fn set_statistics_open(&mut self, open: bool) {
        self.statistics_open = open;
    }

    /// Shows the whole image in the middle for choosing the crop, or the
    /// pictures again.
    pub fn set_cropping(&mut self, cropping: bool) {
        self.cropping = cropping;
        self.crop_drag = None;
        self.placing &= !cropping;
        if cropping {
            self.cancel_picking();
        }
    }

    /// Shows the whole image in the middle for placing a cutout's hole or
    /// loop with a click, or the pictures again.
    pub fn set_placing(&mut self, placing: bool) {
        self.placing = placing;
        if placing {
            self.set_cropping(false);
            self.cancel_picking();
        }
    }

    /// Puts a cutout's hole or loop on the outline nearest `at`, a point
    /// given as fractions of the image's width and height, as a click on
    /// the image does.
    pub fn place_hang(&mut self, at: [f64; 2]) {
        self.settings.hang_at = Some(at.map(|v| v.clamp(0.0, 1.0)));
    }

    /// The crop on screen: the one being dragged, or the one set.
    pub fn crop_shown(&self) -> [f64; 4] {
        self.crop_drag.map_or_else(|| self.settings.crop.unwrap_or(crop::WHOLE), |d| d.now)
    }

    /// Takes hold of the crop by `handle`.
    pub fn begin_crop_drag(&mut self, handle: Handle) {
        let start = self.crop_shown();
        self.crop_drag = Some(CropDrag { handle, start, now: start });
    }

    /// Moves the crop held by `moved` since the drag began, as a fraction of
    /// the image's width and height. Nothing is planned until it is let go.
    pub fn move_crop_drag(&mut self, moved: Vec2) {
        let size = self.image.as_ref().map_or([1, 1], |(_, i)| [i.width, i.height]);
        if let Some(drag) = &mut self.crop_drag {
            drag.now = crop::dragged(drag.start, drag.handle, moved, size, self.crop_shape);
        }
    }

    /// Lets go of the crop: the settings take it, and it is planned.
    pub fn end_crop_drag(&mut self) {
        if let Some(drag) = self.crop_drag.take() {
            self.settings.crop = crop::setting(drag.now);
        }
    }

    /// Whether a plan is on screen and made from the inputs as they are.
    pub fn planned_and_current(&self) -> bool {
        self.shown.is_some() && !self.schedule.stale() && !self.schedule.running() && self.plan_error.is_none()
    }

    pub fn plan_error(&self) -> Option<&str> {
        self.plan_error.as_deref()
    }

    pub fn report(&self) -> Option<&Report> {
        self.shown.as_ref().map(|s| &s.outcome.summary.report)
    }

    /// Which picture each side shows.
    pub fn show_pictures(&mut self, left: Picture, right: Picture) {
        (self.left, self.right) = (left, right);
    }

    pub fn show_layer(&mut self, layer: usize) {
        self.layer = layer;
    }

    /// Which part of the pictures shows, and how magnified.
    pub fn set_view(&mut self, view: View) {
        self.view = view;
    }

    /// Where the 3D view looks from, and how much it stretches heights.
    pub fn set_orbit(&mut self, orbit: Orbit) {
        self.orbit = orbit;
    }

    /// The plan on screen, with its pictures.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.shown.as_ref().map(|s| &s.outcome)
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    fn note(&mut self, error: bool, text: impl Into<String>) {
        self.messages.push((error, text.into()));
        let excess = self.messages.len().saturating_sub(4);
        self.messages.drain(..excess);
    }

    fn handle(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Picked(kind, path) => match kind {
                FileKind::Image => self.host.load_image(path),
                FileKind::Depth => self.host.load_depth(path),
                FileKind::Mask => self.host.load_mask(path),
                FileKind::Shading => self.host.load_shading(path),
                FileKind::Library => {
                    self.library_path = Some(path);
                    self.reload_library();
                }
                FileKind::ImportLibrary => self.import_library(path, self.manage.owned_only),
                FileKind::ChooseFrom => self.wizard_choose_file(path),
                FileKind::Calibration => {
                    self.calibration_path = Some(path);
                    self.reload_library();
                }
                FileKind::Settings => self.host.load_settings(path),
                FileKind::Levels => self.host.load_levels(path),
            },
            event @ (Event::Levels { .. } | Event::LevelsSaved(_)) => self.handle_levels(event),
            Event::Project { path, opened } => self.open_project(ctx, path, *opened),
            Event::Image { path, image, preview, source } if self.waiting.is_some() => {
                self.photo_while_waiting(ctx, path, image, preview, source);
            }
            Event::Image { path, image, preview, source } => self.take_image(ctx, path, image, preview, source),
            Event::Depth { path, depth } => {
                self.map_said.remove(&MapKind::Depth);
                self.set_depth(Some((MapSource::File(path), depth)));
            }
            Event::Mask { path, mask } => {
                self.map_said.remove(&MapKind::Subject);
                self.set_mask(Some((MapSource::File(path), mask)));
            }
            Event::Shading { path, shading } => self.set_shading(Some((path, shading))),
            event @ (Event::MapStep { .. } | Event::MapMade { .. } | Event::MapStopped { .. } | Event::MapSaved { .. }) => {
                self.handle_maps(event);
            }
            event @ (Event::PickStep { .. }
            | Event::PickSeen { .. }
            | Event::PickStopped { .. }
            | Event::PickAnswered { .. }
            | Event::PickMade { .. }) => self.handle_picking(event),
            event @ (Event::Library { .. }
            | Event::NoLibrary
            | Event::LibrarySaved(_)
            | Event::LibraryImported(_)
            | Event::LibraryStarted(_)) => self.handle_library(event),
            Event::Meter(news) => self.handle_meter(news),
            Event::LibraryRead { path, result } => self.wizard_read(path, result),
            Event::LibraryFailed(e) => {
                self.wizard.due = false;
                // Planning with another library's optics would mislead, so
                // nothing is planned until one can be read.
                self.library_reloading = false;
                self.library = None;
                self.library_file = None;
                self.library_error = Some(capitalize(&e));
                self.loads[2] += 1;
            }
            Event::Suggested { ticket, result, seconds } => self.suggesting.arrived(ticket, result, seconds),
            Event::Settings(settings) => {
                self.choice.take_positions(&settings);
                // A settings file plans the print it was saved with, on its
                // own printer; the user is told when that changes theirs.
                if settings.printer != self.settings.printer {
                    self.note(false, format!("These settings were saved for the {}, which is now the printer", settings.printer.name));
                }
                self.settings = *settings;
                self.drop_levels_from_settings();
            }
            Event::Stage { ticket, stage } => {
                if self.schedule.running_ticket() == Some(ticket) {
                    self.stage = Some(stage);
                }
            }
            Event::Stopped { ticket } => {
                self.schedule.stopped(ticket);
                self.stage = None;
            }
            Event::Planned { ticket, result } => {
                self.schedule.finished(ticket);
                self.stage = None;
                match result {
                    Ok(outcome) => {
                        self.plan_error = None;
                        self.layer = self.layer.min(outcome.summary.cells.depth.saturating_sub(1));
                        let fits = |p: Picture| outcome.summary.pictures.has(p);
                        if !fits(self.left) {
                            self.left = Picture::Source;
                        }
                        if !fits(self.right) {
                            self.right = Picture::Predicted;
                        }
                        self.shown = Some(Shown { ticket, outcome: *outcome, textures: HashMap::new(), layer: None });
                    }
                    Err(e) => self.plan_error = Some(e),
                }
            }
            Event::Exported(result) => {
                let slicing = self.exporting.take().unwrap_or_default();
                self.exported = Some(result.map(|report| Exported { report, slicing }));
                self.export_window = true;
            }
            Event::Failed(e) => self.note(true, e),
            Event::Note(text) => self.note(false, text),
        }
    }

    /// Takes a depth map, or none. A depth map brings the texture height
    /// the command line starts from when none is set; without one there is
    /// no texture.
    fn set_depth(&mut self, depth: Option<(MapSource, DepthMap)>) {
        if depth.is_none() {
            self.settings.texture_mm = 0.0;
        } else if self.settings.texture_mm == 0.0 {
            self.settings.texture_mm = TEXTURE_WITH_DEPTH_MM;
        }
        self.depth = depth;
        self.say_if_expected_depth();
        self.rebuild_maps();
    }

    /// Takes a subject mask, or none: a print with a mask is cut to it, one
    /// without is whole.
    fn set_mask(&mut self, mask: Option<(MapSource, SubjectMask)>) {
        self.settings.cutout = mask.is_some();
        self.mask = mask;
        // Whatever the mask before was picked with would not make this one.
        self.pick_kept = None;
        self.rebuild_maps();
    }

    /// Takes a shading map, or none. A shading map brings the share of the
    /// shading the command line keeps when none is set; without one the
    /// photo is planned as it is. The map is kept no larger than a print
    /// needs: it shows light, which has no fine detail worth carrying.
    fn set_shading(&mut self, shading: Option<(PathBuf, LinearImage)>) {
        if shading.is_none() {
            self.settings.shading_kept = 1.0;
        } else if self.settings.shading_kept == 1.0 {
            self.settings.shading_kept = SHADING_KEPT_WITH_MAP;
        }
        self.shading = shading.map(|(path, light)| {
            let longer = light.width.max(light.height);
            let side = |v: usize| (v * SHADING_SIDE / longer).max(1);
            let small = if longer <= SHADING_SIDE { light } else { light.resize(side(light.width), side(light.height)) };
            // As a file kept of it reads, so that a print opened again from
            // its export is planned with the very map it was planned with.
            (path, photogen_io::picture_as_saved(&small))
        });
        self.say_if_expected_shading();
        self.rebuild_maps();
    }

    fn rebuild_maps(&mut self) {
        self.maps = Arc::new(Maps {
            depth: self.depth.as_ref().map(|(_, d)| d.clone()),
            shading: self.shading.as_ref().map(|(_, s)| s.clone()),
            keep: self.mask.as_ref().map(|(_, m)| m.clone()),
            objects: self.levels.masks(),
        });
        self.loads[1] += 1;
    }

    /// Whether the print as now set is a cutout.
    fn is_cutout(&self) -> bool {
        self.settings.cutout && self.mask.is_some()
    }

    /// The settings the core would be given for the current choice, or the
    /// screen's own when the choice cannot be resolved.
    fn job_settings(&self) -> Settings {
        let resolved = self.library.as_ref().and_then(|l| self.choice.resolve(l, self.settings.mode).ok());
        match resolved {
            Some(resolved) => {
                resolved.settings(&self.settings, self.depth.is_some(), self.mask.is_some(), self.shading.is_some())
            }
            None => self.settings.clone(),
        }
    }

    fn reload_library(&mut self) {
        self.library_reloading = true;
        self.host.load_library(self.library_path.clone(), self.calibration_path.clone());
    }

    /// What would be planned now, or why nothing can be.
    fn job_inputs(&mut self) -> Result<(Inputs, Job), String> {
        let Some((_, image)) = &self.image else {
            return Err("Open an image, or drop one on the window, to plan a print".into());
        };
        let Some(library) = &self.library else {
            return Err(match &self.library_error {
                Some(e) => e.clone(),
                None if self.no_library => "There are no filaments yet: add some, or import a library".into(),
                None => "Reading the filament library…".into(),
            });
        };
        if let Some(saved) = self.positions.take() {
            self.choice.take_positions(&saved);
        }
        let resolved = self.choice.resolve(library, self.settings.mode).map_err(|e| capitalize(&e))?;
        let maps = self.maps.clone();
        let mut settings =
            resolved.settings(&self.settings, self.depth.is_some(), self.mask.is_some(), self.shading.is_some());
        // Levels stand objects on flat prints; a relief leaves them out. A
        // level's own filaments join the set after the print's own, as
        // `simulate --levels` adds them, and the settings say how many are
        // the print's; with none added, the job is the print's alone.
        let mut set = resolved.set;
        settings.print_set = None;
        if settings.mode == Mode::Flat {
            let own = set.len();
            settings.levels = self.levels.for_job(library, &mut set).map_err(|e| capitalize(&e))?;
            settings.print_set = (set.len() > own).then_some(own);
        }
        let inputs = Inputs {
            image: self.loads[0],
            maps: self.loads[1],
            library: self.loads[2],
            chosen: self.choice.chosen.clone(),
            set: set.iter().map(|f| f.label()).collect(),
            settings: settings.clone(),
        };
        Ok((inputs, Job { ticket: 0, image: image.clone(), maps, set, settings }))
    }

    /// Reads answers, notices changed inputs and starts a plan when due.
    fn step(&mut self, ctx: &egui::Context) {
        for event in self.host.poll() {
            self.handle(ctx, event);
        }
        let now = ctx.input(|i| i.time);
        match self.job_inputs() {
            Ok((inputs, mut job)) => {
                if self.inputs.as_ref() != Some(&inputs) {
                    self.inputs = Some(inputs);
                    self.schedule.changed(now);
                    self.exported = None;
                }
                if self.schedule.due(now) {
                    job.ticket = self.schedule.start();
                    self.stage = None;
                    self.host.plan(job);
                }
            }
            Err(_) => {
                if self.inputs.take().is_some() {
                    self.schedule.changed(now);
                }
            }
        }
        // A plan of inputs that have changed would only be thrown away.
        if let Some(ticket) = self.schedule.stop_due() {
            self.host.stop(ticket);
        }
        if let Some(wait) = self.schedule.wait(now) {
            ctx.request_repaint_after_secs(wait as f32 + 0.01);
        }
        self.step_suggestions(ctx, now);
        self.step_meter();
        self.step_picking();
        self.step_asked_at_start();
        self.step_opened();
        if self.planned_and_current()
            && let Some(path) = self.export_pending.take()
        {
            self.export(Some(path));
        }
        if (self.library.is_some() || self.no_library)
            && self.saving.is_none()
            && let Some(path) = self.import_pending.take()
        {
            self.import_library(path, false);
        }
    }

    /// What the status line says while a plan runs.
    pub fn planning_words(&self) -> String {
        match self.stage {
            Some(stage) => format!("Planning: {}…", stage_words(stage)),
            None => "Planning…".into(),
        }
    }

    /// Stops the plan running, at the user's word; nothing more is planned
    /// until a setting or input changes.
    pub fn stop_planning(&mut self) {
        if let Some(ticket) = self.schedule.hold() {
            self.host.stop(ticket);
        }
    }

    /// Whether planning was stopped by the user and waits for a change.
    pub fn planning_held(&self) -> bool {
        self.schedule.held()
    }

    fn status(&mut self, ui: &mut Ui) {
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

    /// The Image panel: the image and its maps.
    fn image_panel(&mut self, ui: &mut Ui) {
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

    /// The Filaments panel: the library, the calibration and the filaments
    /// to print with.
    fn filaments_panel(&mut self, ui: &mut Ui) {
        ui.heading("Filaments");
        self.library_controls(ui);
        self.filament_list(ui);
    }

    /// The bottom of the left column: the settings.
    fn settings_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Settings");
            if ui.small_button("Load…").on_hover_text("Load settings from a JSON file").clicked() {
                self.host.pick(FileKind::Settings);
            }
            if ui.small_button("Save…").on_hover_text("Save these settings as a JSON file").clicked() {
                let settings = self.job_settings();
                self.host.save_settings(&settings);
            }
            let defaults = "Put every setting back to its default, as if the image's maps had just been opened: \
                            a depth map brings its texture, a subject mask its cutout and a shading map its lifted shadows. \
                            The filaments chosen, their base and the never-on-top marks stay as they are";
            if ui.small_button("Defaults").on_hover_text(defaults).clicked() {
                self.settings = Settings::for_printer(self.settings.printer.clone());
                if self.depth.is_some() {
                    self.settings.texture_mm = TEXTURE_WITH_DEPTH_MM;
                }
                self.settings.cutout = self.mask.is_some();
                if self.shading.is_some() {
                    self.settings.shading_kept = SHADING_KEPT_WITH_MAP;
                }
            }
        });
        let has_depth = self.depth.is_some();
        if settings_controls(ui, &mut self.settings, has_depth) {
            self.set_cropping(true);
        }
    }

    /// The cutout's controls, shown under the subject mask that brings them.
    fn cutout_controls(&mut self, ui: &mut Ui) {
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

    fn library_controls(&mut self, ui: &mut Ui) {
        egui::Grid::new("library").num_columns(2).show(ui, |ui| {
            ui.label("Library:");
            ui.horizontal(|ui| {
                let own = self.host.own_library_path();
                let (name, help) = filaments::library_words(
                    self.library_path.as_deref(),
                    self.library_file.as_ref(),
                    self.no_library,
                    own.as_deref(),
                );
                ui.add(egui::Label::new(name).truncate()).on_hover_text(help);
                if ui.small_button("Open…").on_hover_text("A filament library file: photogen's own or HueForge's").clicked() {
                    self.host.pick(FileKind::Library);
                }
                if self.library_path.is_some() && ui.small_button("Yours").on_hover_text("Go back to your own library").clicked() {
                    self.library_path = None;
                    self.reload_library();
                }
                if ui
                    .small_button("Manage…")
                    .on_hover_text("Add, change and remove filaments, or bring them in from another library")
                    .clicked()
                {
                    self.open_library_window(false);
                }
            });
            ui.end_row();
            ui.label("Calibration:");
            ui.horizontal(|ui| {
                let name = self.calibration_path.as_deref().map_or("none".to_string(), file_name);
                ui.label(name).on_hover_text(
                    self.calibration_path
                        .as_ref()
                        .map_or("Filaments are estimated from color and TD".into(), |p| p.display().to_string()),
                );
                if ui
                    .small_button("Open…")
                    .on_hover_text("Measured filament optics to use in place of estimates from color and TD")
                    .clicked()
                {
                    self.host.pick(FileKind::Calibration);
                }
                if self.calibration_path.is_some() && ui.small_button("Clear").clicked() {
                    self.calibration_path = None;
                    self.reload_library();
                }
            });
            ui.end_row();
        });
        for label in self.unmatched.clone() {
            ui.weak(format!("Calibration for {label} matches no filament in the library"));
        }
    }

    fn filament_list(&mut self, ui: &mut Ui) {
        if self.no_library {
            self.first_run(ui);
            return;
        }
        if self.library.is_none() {
            match &self.library_error {
                Some(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                None => ui.weak("Reading the library…"),
            };
            return;
        }
        let printer = self.settings.printer.clone();
        let tools = printer.filaments;
        ui.horizontal(|ui| {
            let suggest = ui
                .add_enabled(self.image.is_some(), egui::Button::new("Suggest…"))
                .on_hover_text("Rank sets of your filaments by how closely they would print this image")
                .on_disabled_hover_text("Open an image to have filaments suggested for it");
            if suggest.clicked() {
                self.open_suggestions();
            }
            let holder = printer.holder();
            let words = format!(
                "Choose up to {tools}, one per {holder} of the {}. {}s are numbered in the order chosen.",
                printer.name,
                capitalize(holder)
            );
            ui.add(egui::Label::new(RichText::new(words).weak()).wrap())
                .on_hover_text("The printer is chosen with the Printer button at the top right");
        });
        if self.choice.chosen.len() > tools {
            let words = format!(
                "{} filaments are chosen but the {} holds {tools}: untick some. A level can have filaments of its own \
                 instead (\"Its own…\" on its row of the levels), put in at a pause in the print.",
                self.choice.chosen.len(),
                printer.name
            );
            ui.add(egui::Label::new(RichText::new(words).color(ui.visuals().warn_fg_color)).wrap());
        }
        self.filaments_next_step(ui);
        let Some(library) = &self.library else {
            return;
        };
        let flat = self.settings.mode == Mode::Flat;
        let asked = choose_filaments(ui, library, &self.choice, tools, Some(printer.holder()), flat, "");
        if let Some(asked) = asked {
            asked.apply(&mut self.choice, tools);
        }
    }

    /// Exports the plan on screen to `path`, or where the user says when it
    /// is `None`, with a frame if one is ticked.
    pub fn export(&mut self, path: Option<PathBuf>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let summary = &shown.outcome.summary;
        let title = self.image.as_ref().map(|(p, _)| file_stem(p)).unwrap_or_default();
        let framed = self.framed && !summary.cutout && !summary.rear_lit;
        let project = self.project(&title, framed);
        let pictures = !self.leave_out_pictures;
        self.exporting = Some(Slicing {
            layer_height_mm: summary.layer_height_mm,
            first_layer_mm: summary.first_layer_mm,
            labels: shown.outcome.set.iter().map(|f| f.label()).collect(),
            left_out: match &project {
                Some(project) if !pictures => project::pictures_of(project),
                _ => Vec::new(),
            },
        });
        let request = ExportRequest {
            ticket: shown.ticket,
            planned: shown.outcome.printed(),
            set: shown.outcome.set.clone(),
            project: project.map(Arc::new),
            pictures,
            title,
            framed,
        };
        self.host.export(request, path);
    }

    /// Whether an export has finished, and its error if it failed.
    pub fn export_result(&self) -> Option<Result<(), &str>> {
        self.exported.as_ref().map(|e| e.as_ref().map(|_| ()).map_err(String::as_str))
    }

    /// For the last export, of a print that pauses for filaments to be
    /// changed, the sheet that says what to change and where it was written.
    pub fn export_sheet(&self) -> Option<(&str, &Path)> {
        let exported = self.exported.as_ref()?.as_ref().ok()?;
        exported.report.sheet.as_ref().map(|(text, path)| (text.as_str(), path.as_path()))
    }

    /// Asks for a depth map to be read; it arrives as the screen polls.
    pub fn open_depth(&mut self, path: PathBuf) {
        self.host.load_depth(path);
    }

    /// Asks for a subject mask to be read; it arrives as the screen polls.
    pub fn open_mask(&mut self, path: PathBuf) {
        self.host.load_mask(path);
    }

    /// Asks for a shading map to be read; it arrives as the screen polls.
    pub fn open_shading(&mut self, path: PathBuf) {
        self.host.load_shading(path);
    }

    /// Whether a shading map is loaded.
    pub fn shading_loaded(&self) -> bool {
        self.shading.is_some()
    }

    /// Whether a depth map and a subject mask are loaded.
    pub fn maps_loaded(&self) -> (bool, bool) {
        (self.depth.is_some(), self.mask.is_some())
    }

    pub fn set_framed(&mut self, framed: bool) {
        self.framed = framed;
    }

    /// The toolbar along the top: opening an image, exporting, drawing the
    /// crop, and the statistics panel's switch.
    fn toolbar(&mut self, ui: &mut Ui) {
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
                ui.toggle_value(&mut self.statistics_open, "Statistics")
                    .on_hover_text("Everything `photogen simulate` says about the plan");
                ui.separator();
                self.printer_button(ui);
            });
        });
    }

    /// What the last export wrote and how to slice it, as the command line
    /// says it, in a window of its own.
    fn export_report(&mut self, ctx: &egui::Context) {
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

    fn statistics_panel(&mut self, ui: &mut Ui) {
        ui.heading("Statistics");
        let Some(shown) = &self.shown else {
            ui.weak("No plan yet.");
            return;
        };
        if self.schedule.stale() || self.plan_error.is_some() {
            ui.colored_label(ui.visuals().warn_fg_color, "From earlier settings: the current ones are not planned yet.");
        }
        let r = &shown.outcome.summary.report;
        egui::ScrollArea::vertical().id_salt("statistics").show(ui, |ui| {
            // Keep text clear of the scroll bar.
            ui.set_max_width(ui.available_width() - 12.0);
            ui.label(&r.print);
            ui.label("Filaments:");
            for f in &r.filaments {
                ui.label(format!("    {f}"));
            }
            if let Some(levels) = &r.levels {
                ui.label(levels);
            }
            for line in r.sets.iter().chain(&r.level_errors) {
                ui.label(line);
            }
            if let Some(texture) = &r.texture {
                ui.label(texture);
            }
            if let Some(cutout) = &r.cutout {
                ui.label(cutout);
            }
            if let Some(hang) = &r.hang {
                ui.label(hang);
            }
            if let Some((_, words)) = &r.tab_warning {
                ui.colored_label(ui.visuals().warn_fg_color, format!("Warning: {words}"));
            }
            for line in &r.detail {
                ui.label(line);
            }
            ui.label(&r.black);
            ui.label(&r.stacks);
            ui.add_space(4.0);
            ui.label("Color error");
            egui::Grid::new("errors").num_columns(5).striped(true).show(ui, |ui| {
                for heading in ["vs", "mean", "median", "95% under", "worst"] {
                    ui.weak(heading);
                }
                ui.end_row();
                for (name, e) in &r.errors {
                    ui.label(name.as_str());
                    for value in [e.mean, e.median, e.p95, e.max] {
                        ui.label(format!("{value:.1}"));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(&r.total);
            if let Some(changes) = &r.changes {
                ui.add(egui::Label::new(RichText::new(changes).color(ui.visuals().warn_fg_color)).wrap());
            }
            for line in &r.pauses {
                ui.label(line);
            }
            if let Some(none) = &r.no_loading {
                ui.add(egui::Label::new(RichText::new(none).color(ui.visuals().warn_fg_color)).wrap());
            }
            egui::CollapsingHeader::new(format!("Layers ({})", r.layers.len())).id_salt("layers").show(ui, |ui| {
                ui.label(&r.layers_heading);
                for l in &r.layers {
                    ui.label(format!("{}: {} regions, {} small; {}", l.number, l.regions, l.small, l.shares));
                }
            });
        });
    }

    fn pictures_panel(&mut self, ui: &mut Ui) {
        let available: Vec<Picture> = match &self.shown {
            Some(shown) => Picture::ALL.into_iter().filter(|&p| shown.outcome.summary.pictures.has(p)).collect(),
            None => vec![Picture::Source],
        };
        let depth = self.shown.as_ref().map_or(0, |s| s.outcome.summary.cells.depth);
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            for (side, picture) in [("first", &mut self.left), ("second", &mut self.right)] {
                egui::ComboBox::new(side, "")
                    .selected_text(picture.name())
                    .show_ui(ui, |ui| {
                        for &p in &available {
                            ui.selectable_value(picture, p, p.name()).on_hover_text(p.help());
                        }
                    })
                    .response
                    .on_hover_text(format!("What the {side} picture shows"))
                    .accessible_name(format!("What the {side} picture shows"));
            }
            if ui.add_enabled(!self.view.is_fit(), egui::Button::new("Fit")).clicked() {
                self.view = View::FIT;
            }
            ui.weak("Scroll to zoom, drag to move, double-click to fit");
        });
        if (self.left == Picture::Layer || self.right == Picture::Layer) && depth > 0 {
            ui.horizontal(|ui| {
                let mut number = self.layer + 1;
                ui.label("Printed layer");
                ui.add(slider(&mut number, 1..=depth).text(format!("of {depth}, counted from the base up")))
                    .accessible_name("Printed layer shown, counted from the base up");
                self.layer = number - 1;
            });
        }
        if self.left == Picture::Solid || self.right == Picture::Solid {
            ui.horizontal(|ui| solid::controls(ui, &mut self.orbit));
        }

        let textures = [self.texture(ui.ctx(), self.left), self.texture(ui.ctx(), self.right)];
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let size = textures.iter().flatten().next().map_or([3, 2], |t| t.resolution());
        let panes = view::arrange(area, 6.0, size);
        for (i, (pane, texture)) in panes.into_iter().zip(textures).enumerate() {
            let picture = if i == 0 { self.left } else { self.right };
            let response = ui
                .interact(pane, ui.scope_id().with(("pane", i)), Sense::click_and_drag())
                .accessible_name(format!("{} picture: scroll to zoom, drag to move, double-click to fit", picture.name()));
            let painter = ui.painter_at(pane);
            painter.rect_filled(pane, 0.0, ui.visuals().extreme_bg_color);
            match &texture {
                Some(texture) if picture == Picture::Solid => {
                    if let Some(shown) = &self.shown {
                        solid::show(ui, &response, &painter, &shown.outcome.summary.pictures.solid, texture.id(), &mut self.orbit);
                    }
                    caption_at(&painter, pane, &format!("3D, {}", self.orbit.scale_words()));
                }
                Some(texture) => {
                    let size = texture.resolution();
                    if response.double_clicked() {
                        self.view = View::FIT;
                    }
                    if response.dragged() {
                        self.view.pan(pane, size, response.drag_delta());
                    }
                    if let Some(cursor) = response.hover_pos() {
                        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                        let factor = (scroll * 0.003).exp() * zoom;
                        if factor != 1.0 {
                            self.view.zoom_about(pane, size, cursor, factor);
                        }
                    }
                    let placed = self.view.placement(pane, size);
                    // Where nothing is printed the picture is clear, and the
                    // checkerboard behind it shows through.
                    if picture != Picture::Source {
                        let behind = placed.intersect(pane);
                        let checker = self.checker(ui.ctx());
                        painter.image(checker.id(), behind, view::checker_uv(behind), Color32::WHITE);
                    }
                    painter.image(texture.id(), placed, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                    let caption = match picture {
                        Picture::Layer => format!("Layer {} of {depth}", self.layer + 1),
                        Picture::Source => picture.name().to_string(),
                        p if self.shown.is_none() => format!("{} (not yet planned)", p.name()),
                        // Until something is exported, the next step is said
                        // where the plan is seen.
                        Picture::Predicted if self.exported.is_none() && self.planned_and_current() => {
                            "Predicted print. Next: Export 3MF… (top left) makes the file for the slicer".to_string()
                        }
                        p => p.name().to_string(),
                    };
                    caption_at(&painter, pane, &caption);
                }
                None if self.shown.is_none() => self.next_step_pane(ui, pane, picture == Picture::Source),
                None => {
                    let text = match picture {
                        Picture::Source => "No image",
                        _ => "No plan yet",
                    };
                    painter.text(pane.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(16.0), ui.visuals().weak_text_color());
                }
            }
        }
    }

    /// Two grays, two by two, repeated behind pictures where nothing is
    /// printed, as transparency is usually shown.
    fn checker(&mut self, ctx: &egui::Context) -> TextureHandle {
        self.checker
            .get_or_insert_with(|| {
                let (light, dark) = (Color32::from_gray(150), Color32::from_gray(110));
                let image = ColorImage::new([2, 2], vec![light, dark, dark, light]);
                let options = TextureOptions {
                    magnification: TextureFilter::Nearest,
                    minification: TextureFilter::Nearest,
                    wrap_mode: TextureWrapMode::Repeat,
                    mipmap_mode: None,
                };
                ctx.load_texture("checkerboard", image, options)
            })
            .clone()
    }

    /// The middle while choosing the crop: the whole image, the crop on it
    /// as a rectangle to drag by its edges, corners or middle, and what is
    /// left out dimmed.
    fn crop_panel(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.button("Whole image").on_hover_text("Print the whole image").clicked() {
                self.crop_drag = None;
                self.settings.crop = None;
            }
            ui.checkbox(&mut self.crop_shape, "Keep its shape")
                .on_hover_text("Dragging an edge or corner keeps the crop's width to height, and so the print's");
            if ui.button("Done").on_hover_text("Back to the pictures").clicked() {
                self.set_cropping(false);
            }
            ui.weak("Drag the edges, corners or middle; double-click for the whole image. Planning waits until you let go.");
        });
        if self.settings.cutout && self.settings.fit_to_subject && self.mask.is_some() {
            ui.label("The print is sized by its subject: this is the area the subject is looked for in.");
        }
        let Some(texture) = self.image_preview.clone() else {
            ui.weak("Open an image to crop it.");
            return;
        };
        let area = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(area, Sense::click_and_drag())
            .accessible_name("Crop: drag its edges, corners or middle; double-click for the whole image");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.crop_shown(), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
        painter.image(texture.id(), image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        // What is left out, dimmed: above, below, left and right of the crop.
        let dim = Color32::from_black_alpha(170);
        for outside in [
            Rect::from_min_max(image.min, pos2(image.max.x, rect.min.y)),
            Rect::from_min_max(pos2(image.min.x, rect.max.y), image.max),
            Rect::from_min_max(pos2(image.min.x, rect.min.y), pos2(rect.min.x, rect.max.y)),
            Rect::from_min_max(pos2(rect.max.x, rect.min.y), pos2(image.max.x, rect.max.y)),
        ] {
            painter.rect_filled(outside, 0.0, dim);
        }
        painter.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Middle);
        for corner in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
            painter.rect_filled(Rect::from_center_size(corner, vec2(9.0, 9.0)), 1.0, Color32::WHITE);
        }

        if let Some(pos) = response.hover_pos()
            && let Some(handle) = crop::hit(rect, pos)
        {
            ui.ctx().set_cursor_icon(match handle {
                Handle::Middle => CursorIcon::Move,
                Handle::Left | Handle::Right => CursorIcon::ResizeHorizontal,
                Handle::Top | Handle::Bottom => CursorIcon::ResizeVertical,
                Handle::TopLeft | Handle::BottomRight => CursorIcon::ResizeNwSe,
                Handle::TopRight | Handle::BottomLeft => CursorIcon::ResizeNeSw,
            });
        }
        if response.double_clicked() {
            self.crop_drag = None;
            self.settings.crop = None;
        } else if response.drag_started() {
            let held = response.interact_pointer_pos().and_then(|pos| crop::hit(rect, pos));
            if let Some(handle) = held {
                self.begin_crop_drag(handle);
            }
        } else if response.dragged()
            && let Some(moved) = response.total_drag_delta()
        {
            self.move_crop_drag(moved / image.size());
        }
        if response.drag_stopped() {
            self.end_crop_drag();
        }
    }

    /// The middle while placing a cutout's hole or loop: the whole image,
    /// the crop dimmed around it, and a mark where it was asked for. A
    /// click puts it on the outline nearest the point clicked.
    fn place_panel(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.button("Above the centre").on_hover_text("Straight above the subject's centre of area, so that the piece hangs straight").clicked() {
                self.settings.hang_at = None;
            }
            if ui.button("Done").on_hover_text("Back to the pictures").clicked() {
                self.set_placing(false);
            }
            ui.weak("Click near the outline where the piece should hang from; the hole or loop goes on the outline nearest the click.");
        });
        let Some(texture) = self.image_preview.clone() else {
            ui.weak("Open an image to place a hole or loop on it.");
            return;
        };
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click()).accessible_name("Place the hole or loop: click near the outline");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.settings.crop.unwrap_or(crop::WHOLE), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
        painter.image(texture.id(), image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let dim = Color32::from_black_alpha(120);
        for outside in [
            Rect::from_min_max(image.min, pos2(image.max.x, rect.min.y)),
            Rect::from_min_max(pos2(image.min.x, rect.max.y), image.max),
            Rect::from_min_max(pos2(image.min.x, rect.min.y), pos2(rect.min.x, rect.max.y)),
            Rect::from_min_max(pos2(rect.max.x, rect.min.y), pos2(image.max.x, rect.max.y)),
        ] {
            painter.rect_filled(outside, 0.0, dim);
        }
        if let Some([x, y]) = self.settings.hang_at {
            let at = pos2(image.min.x + x as f32 * image.width(), image.min.y + y as f32 * image.height());
            painter.circle_stroke(at, 9.0, egui::Stroke::new(3.0, Color32::BLACK));
            painter.circle_stroke(at, 9.0, egui::Stroke::new(1.5, Color32::WHITE));
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let at = (pos - image.min) / image.size();
            self.place_hang([f64::from(at.x), f64::from(at.y)]);
        }
    }

    /// The texture of a picture of the plan on screen, sent to the
    /// graphics card the first time it is shown.
    fn texture(&mut self, ctx: &egui::Context, picture: Picture) -> Option<TextureHandle> {
        let Some(shown) = &mut self.shown else {
            return (picture == Picture::Source).then(|| self.image_preview.clone()).flatten();
        };
        if picture == Picture::Layer {
            let layer = self.layer.min(shown.outcome.summary.cells.depth.saturating_sub(1));
            if shown.layer.as_ref().is_none_or(|(l, _)| *l != layer) {
                let image = pictures::layer(&shown.outcome.summary.cells, layer, &shown.outcome.set);
                shown.layer = Some((layer, ctx.load_texture("layer", image, texture_options())));
            }
            return shown.layer.as_ref().map(|(_, t)| t.clone());
        }
        if let Some(texture) = shown.textures.get(&picture) {
            return Some(texture.clone());
        }
        let image = shown.outcome.summary.pictures.get(picture)?.clone();
        let texture = ctx.load_texture(picture.name(), image, texture_options());
        shown.textures.insert(picture, texture.clone());
        Some(texture)
    }

    /// Draws the whole screen; what [`eframe::App::ui`] calls.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.step(&ctx);
        if let Some(file) = ctx.input(|i| i.raw.dropped_files.first().cloned()) {
            self.host.open_dropped(file);
        }

        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        let left = egui::Panel::left("inputs").default_size(self.left_width).size_range(300.0..=720.0).show(ui, |ui| {
            // The image, the filaments and the settings, each a panel of its
            // own, their edges dragged to taste. Each scrolls within itself
            // and fills its height, so the height is the user's and not that
            // of whatever it held when first drawn.
            let column = ui.available_height();
            let before = self.image_height.unwrap_or((column * IMAGE_SHARE).round());
            let most = (column - 2.0 * LEAST_PANEL).max(LEAST_PANEL);
            // When what the Image panel holds has changed height (a mask
            // brought its cutout controls, a level was added or removed),
            // the panel takes that height for this frame, so nothing new
            // is hidden below its edge; the Filaments panel gives or takes
            // the difference. Between such changes the edges are the
            // user's to drag.
            let fit = self.image_fit.take().map(|fit| fit.clamp(LEAST_PANEL, most.min((column * IMAGE_MOST).round())));
            let image_range = fit.map_or(LEAST_PANEL..=most, |fit| fit..=fit);
            let image = egui::Panel::top("image").resizable(true).default_size(before).size_range(image_range).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("image").auto_shrink(false).show(ui, |ui| self.image_panel(ui))
            });
            let image_height = image.response.rect.height();
            let (content, around) = (image.inner.content_size.y, image_height - image.inner.inner_rect.height());
            if self.image_content.is_none_or(|was| (was - content).abs() > 1.0) {
                // A height remembered from an earlier run is kept as it
                // was left; anything later is a change in what is held.
                let remembered = self.image_content.is_none() && self.image_height.is_some();
                self.image_content = Some(content);
                if !remembered {
                    self.image_fit = Some((content + around).ceil());
                    ui.ctx().request_repaint();
                }
            }
            let filaments_height = self.filaments_height.unwrap_or((column * FILAMENTS_SHARE).round());
            let filaments_most = (column - image_height - LEAST_PANEL).max(LEAST_PANEL);
            let filaments_range = match fit {
                Some(_) => {
                    let least = (column * FILAMENTS_LEAST).round().clamp(LEAST_PANEL, filaments_most);
                    let given = (filaments_height - (image_height - before)).clamp(least, filaments_most.max(least));
                    given..=given
                }
                None => LEAST_PANEL..=filaments_most,
            };
            let filaments = egui::Panel::top("filaments")
                .resizable(true)
                .default_size(filaments_height)
                .size_range(filaments_range)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("filaments")
                        .auto_shrink(false)
                        .show(ui, |ui| self.filaments_panel(ui));
                });
            // Kept once the user has dragged an edge, or once the column
            // has been laid out, so the next run starts as this one ends.
            self.image_height = Some(image_height);
            self.filaments_height = Some(filaments.response.rect.height());
            // Inset as the panels above it are, so the three headings line up.
            let inset = egui::Frame::side_top_panel(ui.style());
            egui::CentralPanel::no_frame().frame(inset).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("settings").auto_shrink(false).show(ui, |ui| self.settings_panel(ui));
            });
        });
        self.left_width = left.response.rect.width();
        let mut open = self.statistics_open;
        egui::Panel::right("statistics")
            .default_size(400.0)
            .size_range(280.0..=700.0)
            .show_collapsible(ui, &mut open, |ui| self.statistics_panel(ui));
        self.statistics_open = open;
        egui::CentralPanel::default().show(ui, |ui| match (self.picking.is_some(), self.cropping, self.placing && self.is_cutout()) {
            (true, ..) => self.pick_panel(ui),
            (false, true, _) => self.crop_panel(ui),
            (false, false, true) => self.place_panel(ui),
            (false, false, false) => self.pictures_panel(ui),
        });
        self.export_report(&ctx);
        self.suggestions_window(&ctx);
        self.level_filaments_window(&ctx);
        self.library_window(&ctx);
        self.wizard_window(&ctx);
        self.printer_window(&ctx);
        self.fetch_window(&ctx);

        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(160));
            painter.text(screen.center(), egui::Align2::CENTER_CENTER, "Drop an image to plan it", egui::FontId::proportional(24.0), Color32::WHITE);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.remembered());
    }
}

/// A change asked for in a list of filaments to choose from, by label.
enum Chose {
    Toggle(String),
    Base(String),
    Cover(String),
}

impl Chose {
    /// Makes the change in `choice`, of at most `tools` filaments.
    fn apply(self, choice: &mut Choice, tools: usize) {
        match self {
            Chose::Toggle(label) => choice.toggle(&label, tools),
            Chose::Base(label) => choice.set_base(&label),
            Chose::Cover(label) => choice.toggle_cover(&label),
        }
    }
}

/// The owned filaments of `library`, and any chosen, to choose up to
/// `tools` of: each with its swatch and TD, and once chosen, whether it
/// makes the base and, on a flat print, whether it is never on top. With
/// `numbered`, each chosen is numbered by the tool or slot it goes in.
/// `named` starts the names a screen reader gives the base and cover
/// controls, and the list's id, to tell one list from another. Returns the
/// change asked for.
fn choose_filaments(
    ui: &mut Ui,
    library: &Library,
    choice: &Choice,
    tools: usize,
    numbered: Option<&str>,
    flat: bool,
    named: &str,
) -> Option<Chose> {
    let mut asked = None;
    egui::Grid::new(("filaments", named)).num_columns(4).striped(true).show(ui, |ui| {
        ui.weak("Filament");
        ui.weak("TD mm");
        ui.weak("Base");
        ui.weak(if flat { "Never on top" } else { "" });
        ui.end_row();
        for f in library.filaments.iter().filter(|f| f.owned || choice.is_chosen(&f.label())) {
            let label = f.label();
            let chosen = choice.is_chosen(&label);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(f.color[0], f.color[1], f.color[2]));
                let tool = choice.chosen.iter().position(|c| *c == label);
                let mut on = chosen;
                let full = !chosen && choice.chosen.len() >= tools;
                let text = match (tool, numbered) {
                    (Some(t), Some(holder)) => format!("{} ({holder} {})", f.name, t + 1),
                    _ => f.name.clone(),
                };
                let response = ui.add_enabled(!full, egui::Checkbox::new(&mut on, text));
                let response = response.on_hover_text(report::describe(f));
                if response.changed() {
                    asked = Some(Chose::Toggle(label.clone()));
                }
                if f.measured.is_some() {
                    ui.label(RichText::new("measured").small().strong())
                        .on_hover_text("Measured from a printed chart; not estimated from color and TD");
                }
            });
            ui.label(format!("{}", f.td_mm));
            if chosen {
                let radio = ui.radio(choice.is_base(&label), "").on_hover_text("Makes the base slab");
                if radio.accessible_name(format!("{named}{} makes the base", f.name)).clicked() {
                    asked = Some(Chose::Base(label.clone()));
                }
                if flat {
                    let mut covered = choice.is_covered(&label);
                    if ui
                        .checkbox(&mut covered, "")
                        .on_hover_text(
                            "Never a stack's top layer. An opaque filament on top shows only its own matte surface; under a layer of a translucent one it keeps the depth of the rest of the print",
                        )
                        .accessible_name(format!("{named}{} never on top", f.name))
                        .changed()
                    {
                        asked = Some(Chose::Cover(label.clone()));
                    }
                } else {
                    ui.label("");
                }
            } else {
                ui.label("");
                ui.label("");
            }
            ui.end_row();
        }
    });
    asked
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

/// A slider over `range` that leaves a value from outside it alone (from a
/// settings file, say) until the user moves it: the range is only for
/// dragging.
fn slider<Num: egui::emath::Numeric>(value: &mut Num, range: std::ops::RangeInclusive<Num>) -> egui::Slider<'_> {
    egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits)
}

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

fn caption_at(painter: &egui::Painter, pane: Rect, text: &str) {
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let rect = Rect::from_min_size(pane.min + vec2(6.0, 6.0), galley.size() + vec2(8.0, 4.0));
    painter.rect_filled(rect, 3.0, Color32::from_black_alpha(150));
    painter.galley(rect.min + vec2(4.0, 2.0), galley, Color32::WHITE);
}

/// Pictures are smoothed when shrunk and shown as blocks when magnified:
/// a printed pixel is one nozzle wide, and it should be seen as one.
fn texture_options() -> TextureOptions {
    TextureOptions {
        magnification: TextureFilter::Nearest,
        minification: TextureFilter::Linear,
        mipmap_mode: Some(TextureFilter::Linear),
        ..TextureOptions::LINEAR
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::library::{Change, Target};
    use crate::maps::{Made, MapJob, ModelState};
    use photogen_models::Step;
    use crate::pictures::tests::{filaments, image, middle};
    use crate::suggestions::{Member, SuggestJob, Suggested};
    use photogen_core::filament::{Filament, Imported, Taken};
    use photogen_core::printer::SNAPMAKER_U1;

    /// What the screen asked of the machine, and answers waiting for it.
    #[derive(Default)]
    pub(super) struct Calls {
        libraries: Vec<(Option<PathBuf>, Option<PathBuf>)>,
        images: Vec<PathBuf>,
        pub(super) jobs: Vec<Job>,
        /// Levels asked to be read, and written with their names.
        pub(super) level_loads: Vec<PathBuf>,
        pub(super) level_saves: Vec<(crate::host::LevelsOut, String)>,
        stops: Vec<u64>,
        exports: Vec<bool>,
        /// Each export's plan ticket, and whether the plan itself came with it.
        export_plans: Vec<(u64, bool)>,
        /// The project each export was to keep in its file, and whether
        /// with its pictures.
        pub(super) export_projects: Vec<Option<Arc<crate::host::Project>>>,
        pub(super) export_pictures: Vec<bool>,
        picks: Vec<FileKind>,
        /// Libraries written, and where.
        saved: Vec<(Library, PathBuf)>,
        /// Imports asked for: from, into, owned only.
        imports: Vec<(PathBuf, PathBuf, bool)>,
        pub(super) suggestions: Vec<SuggestJob>,
        /// HueForge's own library, when it is installed.
        hueforge: Option<PathBuf>,
        /// The model files on this machine.
        pub(super) cached: Vec<&'static photogen_models::ModelFile>,
        /// Photos to be seen for picking, clicks to answer (ticket,
        /// request, clicks), stops asked for, and guesses to make masks of.
        pick_jobs: Vec<crate::pick::PickJob>,
        pub(super) pick_asks: Vec<(u64, u64, Vec<photogen_models::Click>)>,
        /// Whether each of them came with a mask to start from.
        pub(super) pick_befores: Vec<bool>,
        pick_stops: Vec<u64>,
        pub(super) pick_uses: Vec<crate::pick::UsePick>,
        /// The models cannot run here, as in an old browser.
        no_models: bool,
        /// These uses cannot run here, as the subject model cannot in a
        /// browser.
        unavailable: Vec<ModelUse>,
        /// Model files a downloaded copy was asked for, where the host takes
        /// them, as a browser does.
        takes_files: bool,
        taken: Vec<&'static photogen_models::ModelFile>,
        map_jobs: Vec<MapJob>,
        map_stops: Vec<u64>,
        map_saves: Vec<(Made, String)>,
        /// Each time the meter was listened for, and on which port.
        meter_watches: Vec<Option<String>>,
        meter_stops: usize,
        /// The meter is chosen by hand from the browser's list, as over Web Serial.
        meter_by_hand: bool,
        meter_choices: usize,
        /// First libraries asked to be made, and where.
        starts: Vec<(Library, PathBuf)>,
        /// Library files asked to be read for the set-up guide.
        read_files: Vec<PathBuf>,
        /// No calibration is found by default, as on a machine with none.
        no_calibration: bool,
        answers: Vec<Event>,
    }

    /// Where the user's own library is kept, in these tests.
    const MINE: &str = "settings/library.json";

    struct Fake(Rc<RefCell<Calls>>);

    impl Host for Fake {
        fn pick(&mut self, kind: FileKind) {
            self.0.borrow_mut().picks.push(kind);
        }
        fn open_dropped(&mut self, file: egui::DroppedFileHandle) {
            self.load_image(file.path().to_path_buf());
        }
        fn export_library(&mut self, _: Library) {}
        fn why_no_model(&self, model_use: ModelUse) -> Option<String> {
            let calls = self.0.borrow();
            (calls.no_models || calls.unavailable.contains(&model_use)).then(|| format!("{} cannot run here", model_use.doing()))
        }
        fn takes_model_files(&self) -> bool {
            self.0.borrow().takes_files
        }
        fn take_model_file(&mut self, model: &'static photogen_models::ModelFile) {
            self.0.borrow_mut().taken.push(model);
        }
        fn own_library_path(&self) -> Option<PathBuf> {
            Some(MINE.into())
        }
        fn hueforge_library_path(&self) -> Option<PathBuf> {
            self.0.borrow().hueforge.clone()
        }
        fn save_library(&mut self, library: Library, path: PathBuf) {
            self.0.borrow_mut().saved.push((library, path));
        }
        fn start_library(&mut self, library: Library, into: PathBuf) {
            self.0.borrow_mut().starts.push((library, into));
        }
        fn read_library_file(&mut self, path: PathBuf) {
            self.0.borrow_mut().read_files.push(path);
        }
        fn import_library(&mut self, from: PathBuf, into: PathBuf, owned_only: bool) {
            self.0.borrow_mut().imports.push((from, into, owned_only));
        }
        fn suggest(&mut self, job: SuggestJob) {
            self.0.borrow_mut().suggestions.push(job);
        }
        fn model_state(&self, model: &'static photogen_models::ModelFile) -> ModelState {
            let cached = self.0.borrow().cached.contains(&model);
            ModelState { model, path: Some(format!("models/{}", model.file_name).into()), cached }
        }
        fn see_for_picking(&mut self, job: crate::pick::PickJob) {
            self.0.borrow_mut().pick_jobs.push(job);
        }
        fn stop_seeing(&mut self, ticket: u64) {
            self.0.borrow_mut().pick_stops.push(ticket);
        }
        fn answer_clicks(&mut self, ticket: u64, request: u64, clicks: Vec<photogen_models::Click>, before: Option<Vec<f32>>) {
            self.0.borrow_mut().pick_befores.push(before.is_some());
            self.0.borrow_mut().pick_asks.push((ticket, request, clicks));
        }
        fn make_picked(&mut self, pick: crate::pick::UsePick) {
            self.0.borrow_mut().pick_uses.push(pick);
        }
        fn load_levels(&mut self, path: PathBuf) {
            self.0.borrow_mut().level_loads.push(path);
        }
        fn save_levels(&mut self, levels: crate::host::LevelsOut, name: String) {
            self.0.borrow_mut().level_saves.push((levels, name));
        }
        fn make_map(&mut self, job: MapJob) {
            self.0.borrow_mut().map_jobs.push(job);
        }
        fn stop_map(&mut self, ticket: u64) {
            self.0.borrow_mut().map_stops.push(ticket);
        }
        fn save_map(&mut self, map: Made, name: String) {
            self.0.borrow_mut().map_saves.push((map, name));
        }
        fn load_image(&mut self, path: PathBuf) {
            self.0.borrow_mut().images.push(path);
        }
        fn load_depth(&mut self, _: PathBuf) {}
        fn load_mask(&mut self, _: PathBuf) {}
        fn load_shading(&mut self, _: PathBuf) {}
        fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
            self.0.borrow_mut().libraries.push((library, calibration));
        }
        fn load_settings(&mut self, _: PathBuf) {}
        fn save_settings(&mut self, _: &Settings) {}
        fn default_calibration(&self) -> Option<PathBuf> {
            (!self.0.borrow().no_calibration).then(|| "calibration.json".into())
        }
        fn plan(&mut self, job: Job) {
            self.0.borrow_mut().jobs.push(job);
        }
        fn stop(&mut self, ticket: u64) {
            self.0.borrow_mut().stops.push(ticket);
        }
        fn export(&mut self, request: ExportRequest, _: Option<PathBuf>) {
            let mut calls = self.0.borrow_mut();
            calls.exports.push(request.framed);
            calls.export_plans.push((request.ticket, request.planned.is_some()));
            calls.export_projects.push(request.project.clone());
            calls.export_pictures.push(request.pictures);
        }
        fn can_read_meter(&self) -> bool {
            !self.0.borrow().no_models
        }
        fn watch_meter(&mut self, port: Option<String>) {
            self.0.borrow_mut().meter_watches.push(port);
        }
        fn stop_meter(&mut self) {
            self.0.borrow_mut().meter_stops += 1;
        }
        fn meter_chosen_by_hand(&self) -> bool {
            self.0.borrow().meter_by_hand
        }
        fn choose_meter(&mut self) {
            self.0.borrow_mut().meter_choices += 1;
        }
        fn poll(&mut self) -> Vec<Event> {
            std::mem::take(&mut self.0.borrow_mut().answers)
        }
    }

    pub(super) fn frame(ctx: &egui::Context, app: &mut App, time: f64) {
        let input = egui::RawInput { time: Some(time), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| app.show(ui));
    }

    pub(super) fn answer(calls: &Rc<RefCell<Calls>>, event: Event) {
        calls.borrow_mut().answers.push(event);
    }

    /// A screen started with an image and filaments, both read.
    pub(super) fn started() -> (egui::Context, App, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup {
            image: Some("frog.jpg".into()),
            filaments: vec!["cyan".into(), "test black".into()],
            ..Startup::default()
        };
        let app = App::new(Box::new(Fake(calls.clone())), None, startup);
        {
            let calls = calls.borrow();
            // HueForge's library, with the calibration found beside the app.
            assert_eq!(calls.libraries, [(None, Some("calibration.json".into()))]);
            assert_eq!(calls.images, [PathBuf::from("frog.jpg")]);
        }
        let image = image(60, 45);
        answer(&calls, own_library(filaments()));
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        (egui::Context::default(), app, calls)
    }

    /// The user's own library, read.
    pub(super) fn own_library(filaments: Vec<Filament>) -> Event {
        Event::Library { library: Library { filaments }, unmatched: Vec::new(), file: LibraryFile::Own(MINE.into()) }
    }

    /// Plans `job` as the host would, at a small size.
    pub(super) fn planned(job: &Job) -> Event {
        let job = Job { settings: Settings { width_mm: 16.0, ..job.settings.clone() }, ..job.clone() };
        crate::host::ended(job.ticket, Outcome::plan(&job, &photogen_core::watch::unwatched))
    }

    #[test]
    fn a_plan_starts_once_the_inputs_are_still_and_a_stale_one_is_stopped() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.2);
        assert!(calls.borrow().jobs.is_empty(), "waits for the inputs to settle");
        frame(&ctx, &mut app, 0.5);
        let first = calls.borrow().jobs[0].clone();
        // The set in the order the filaments were named, the first the base.
        let names: Vec<&str> = first.set.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Cyan", "Black"]);
        assert_eq!((first.settings.base, first.settings.cover.clone()), (0, vec![]));

        // The status line follows the stages the plan reports, its own only.
        assert_eq!(app.planning_words(), "Planning…");
        answer(&calls, Event::Stage { ticket: first.ticket, stage: Stage::Stacks });
        answer(&calls, Event::Stage { ticket: first.ticket + 7, stage: Stage::Heights });
        frame(&ctx, &mut app, 0.55);
        assert_eq!(app.planning_words(), format!("Planning: {}…", stage_words(Stage::Stacks)));

        // A change while it runs stops it, once.
        app.settings_mut().width_mm = 16.0;
        app.choice.set_base("Test Black");
        app.choice.toggle_cover("Test Cyan");
        frame(&ctx, &mut app, 0.6);
        frame(&ctx, &mut app, 0.7);
        assert_eq!(calls.borrow().stops, [first.ticket]);
        // One plan at a time: the next waits for the stopped one to end.
        frame(&ctx, &mut app, 2.0);
        assert_eq!(calls.borrow().jobs.len(), 1);

        // Stopping is no error, and nothing was planned to show.
        answer(&calls, Event::Stopped { ticket: first.ticket });
        frame(&ctx, &mut app, 2.1);
        assert!(app.plan_error().is_none() && app.report().is_none());
        let second = calls.borrow().jobs[1].clone();
        assert_eq!((second.settings.base, second.settings.cover.clone(), second.settings.width_mm), (1, vec![0], 16.0));

        answer(&calls, planned(&second));
        frame(&ctx, &mut app, 2.2);
        assert!(app.planned_and_current());
        assert_eq!(calls.borrow().stops.len(), 1);

        // An error is shown, not a panic, and nothing more is planned.
        app.settings_mut().dither = 0.5;
        frame(&ctx, &mut app, 3.0);
        frame(&ctx, &mut app, 3.5);
        let third = calls.borrow().jobs[2].clone();
        answer(&calls, Event::Planned { ticket: third.ticket, result: Err("too tall".into()) });
        frame(&ctx, &mut app, 3.6);
        frame(&ctx, &mut app, 6.0);
        assert_eq!(app.plan_error(), Some("too tall"));
        assert_eq!(calls.borrow().jobs.len(), 3);
    }

    #[test]
    fn a_plan_stopped_by_the_user_waits_for_a_change_and_one_shown_exports_by_its_ticket() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.5);
        let first = calls.borrow().jobs[0].clone();
        answer(&calls, planned(&first));
        frame(&ctx, &mut app, 0.6);

        app.settings_mut().dither = 0.5;
        frame(&ctx, &mut app, 1.0);
        frame(&ctx, &mut app, 1.5);
        let second = calls.borrow().jobs[1].clone();
        app.stop_planning();
        assert_eq!(calls.borrow().stops, [second.ticket]);
        answer(&calls, Event::Stopped { ticket: second.ticket });
        frame(&ctx, &mut app, 1.6);
        frame(&ctx, &mut app, 10.0);
        assert!(app.planning_held(), "stopped by hand, it is not planned again");
        assert_eq!(calls.borrow().jobs.len(), 2);
        // What was shown stays, from earlier settings.
        assert!(app.report().is_some() && !app.planned_and_current());

        app.settings_mut().dither = 0.0;
        frame(&ctx, &mut app, 10.1);
        frame(&ctx, &mut app, 11.0);
        let third = calls.borrow().jobs[2].clone();
        assert!(!app.planning_held());
        answer(&calls, planned(&third));
        frame(&ctx, &mut app, 11.1);

        // The export names the plan's ticket, for a host that keeps the plan
        // elsewhere, and hands over the plan where the host made it here.
        app.export(Some("frog.3mf".into()));
        assert_eq!(calls.borrow().export_plans, [(third.ticket, true)]);
    }

    #[test]
    fn a_print_lit_from_behind_is_planned_by_its_mode_and_exported_with_no_other_frame() {
        use photogen_core::rearlit_job::RearLitSettings;
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        app.settings_mut().mode = Mode::RearLit;
        app.settings_mut().rear_lit =
            RearLitSettings { opening_mm: [24.0, 16.0], thickness_mm: 1.5, frame_mm: 2.0, ..RearLitSettings::default() };
        app.set_framed(true);
        frame(&ctx, &mut app, 0.1);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs.last().unwrap().clone();
        assert_eq!((job.settings.mode, job.settings.rear_lit.opening_mm), (Mode::RearLit, [24.0, 16.0]));
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.1);
        let summary = &app.outcome().expect("the plan is shown").summary;
        assert!(summary.rear_lit && summary.pictures.has(Picture::Unlit) && !summary.pictures.has(Picture::Measured));
        assert_eq!([summary.pictures.predicted.width(), summary.pictures.predicted.height()], [60, 40]);
        // The frame for photographing stays ticked for other prints, and
        // is left off this one, which has a frame of its own.
        app.export(Some("frog.3mf".into()));
        assert_eq!(calls.borrow().exports, [false]);
        assert_eq!(calls.borrow().export_plans, [(job.ticket, true)]);
        assert!(app.framed);
    }

    #[test]
    fn a_shading_map_brings_its_lifted_shadows_and_is_planned_with() {
        let (ctx, mut app, calls) = started();
        let light = |width: usize, height: usize| LinearImage { width, height, pixels: vec![[0.5; 3]; width * height] };
        answer(&calls, Event::Shading { path: "light.png".into(), shading: light(60, 45) });
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.settings.shading_kept, SHADING_KEPT_WITH_MAP);
        // A share already set stays when another map comes, and a large map
        // is kept no larger than a print needs, in its own proportions.
        app.settings_mut().shading_kept = 0.2;
        answer(&calls, Event::Shading { path: "large.png".into(), shading: light(3072, 1536) });
        frame(&ctx, &mut app, 0.1);
        frame(&ctx, &mut app, 1.0);
        assert_eq!(app.settings.shading_kept, 0.2);
        let job = calls.borrow().jobs.last().unwrap().clone();
        let kept = job.maps.shading.as_ref().unwrap();
        assert_eq!((kept.width, kept.height, job.settings.shading_kept), (768, 384, 0.2));
        // Cleared, the photo is planned as it is, whatever the slider said.
        app.set_shading(None);
        assert_eq!(app.settings.shading_kept, 1.0);
        app.settings_mut().shading_kept = 0.2;
        assert_eq!(app.job_settings().shading_kept, 1.0);
    }

    #[test]
    fn a_depth_map_brings_its_texture_and_a_mask_its_cutout() {
        let (ctx, mut app, calls) = started();
        let depth = || DepthMap::new(60, 45, vec![0.5; 60 * 45]).unwrap();
        answer(&calls, Event::Depth { path: "depth.png".into(), depth: depth() });
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.settings.texture_mm, TEXTURE_WITH_DEPTH_MM);
        // A height already set stays when another map comes.
        app.settings_mut().texture_mm = 0.4;
        answer(&calls, Event::Depth { path: "other.png".into(), depth: depth() });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.settings.texture_mm, 0.4);
        app.set_depth(None);
        assert_eq!(app.settings.texture_mm, 0.0);

        let mask = SubjectMask::new(60, 45, vec![1.0; 60 * 45]).unwrap();
        answer(&calls, Event::Mask { path: "mask.png".into(), mask });
        frame(&ctx, &mut app, 0.2);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs[0].clone();
        assert!(job.settings.cutout && job.maps.keep.is_some() && job.maps.depth.is_none());

        // A cutout has no frame, whatever the box said before.
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.1);
        app.set_framed(true);
        app.export(None);
        assert_eq!(calls.borrow().exports, [false]);

        app.set_mask(None);
        assert!(!app.settings.cutout);
        frame(&ctx, &mut app, 1.2);
        frame(&ctx, &mut app, 2.0);
        assert!(!calls.borrow().jobs[1].settings.cutout);
    }

    #[test]
    fn a_hole_or_loop_is_placed_by_a_click_and_planned_with_the_cutout() {
        let (ctx, mut app, calls) = started();
        let mask = SubjectMask::new(60, 45, vec![1.0; 60 * 45]).unwrap();
        answer(&calls, Event::Mask { path: "mask.png".into(), mask });
        frame(&ctx, &mut app, 0.0);
        app.settings_mut().hang = Hang::Loop;
        // Placing and cropping take the middle in turn.
        app.set_cropping(true);
        app.set_placing(true);
        assert!(app.placing && !app.cropping);
        app.set_cropping(true);
        assert!(!app.placing);
        // A click anywhere on the image is a point of it; beyond its edge, its edge.
        app.set_placing(true);
        app.place_hang([0.25, -0.5]);
        frame(&ctx, &mut app, 0.1);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs.last().unwrap().clone();
        assert_eq!((job.settings.hang, job.settings.hang_at), (Hang::Loop, Some([0.25, 0.0])));
        assert!(job.settings.cutout);
    }

    #[test]
    fn a_crop_being_dragged_is_planned_only_when_it_is_let_go() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        assert_eq!(calls.borrow().jobs.len(), 1);
        let first = calls.borrow().jobs[0].clone();
        answer(&calls, planned(&first));
        frame(&ctx, &mut app, 1.1);

        app.set_cropping(true);
        app.begin_crop_drag(Handle::Right);
        app.move_crop_drag(vec2(-0.25, 0.0));
        frame(&ctx, &mut app, 1.2);
        frame(&ctx, &mut app, 3.0);
        // The screen shows the crop being dragged; the settings wait.
        assert_eq!(app.crop_shown(), [0.0, 0.0, 0.75, 1.0]);
        assert_eq!(app.settings.crop, None);
        assert_eq!(calls.borrow().jobs.len(), 1, "nothing is planned while the crop is held");
        app.move_crop_drag(vec2(-0.5, 0.0));
        app.end_crop_drag();
        frame(&ctx, &mut app, 3.1);
        frame(&ctx, &mut app, 4.0);
        let second = calls.borrow().jobs[1].clone();
        assert_eq!(second.settings.crop, Some([0.0, 0.0, 0.5, 1.0]));

        // Dragged back to the whole image, the crop is none.
        app.begin_crop_drag(Handle::Right);
        app.move_crop_drag(vec2(0.9, 0.0));
        app.end_crop_drag();
        assert_eq!(app.settings.crop, None);
    }

    #[test]
    fn the_statistics_start_closed_and_the_layout_is_remembered() {
        let (ctx, mut app, _) = started();
        frame(&ctx, &mut app, 0.0);
        let remembered = app.remembered();
        assert!(!remembered.statistics_open);
        // The column's width and the heights of the Image and Filaments
        // panels, as drawn, to start from next time; the settings below
        // them keep room of their own.
        let width = remembered.left_width.unwrap();
        let (image, filaments) = (remembered.image_height.unwrap(), remembered.filaments_panel_height.unwrap());
        assert!((LEFT_WIDTH..=720.0).contains(&width), "{width}");
        let column = ctx.content_rect().height();
        assert!(image >= LEAST_PANEL && filaments >= LEAST_PANEL, "{image} {filaments}");
        assert!(filaments > image && image + filaments < column - LEAST_PANEL, "{image} {filaments} of {column}");

        app.set_statistics_open(true);
        app.image_height = Some(150.0);
        app.filaments_height = Some(260.0);
        let again = App::new(Box::new(Fake(Rc::default())), Some(app.remembered()), Startup::default());
        assert!(again.remembered().statistics_open);
        assert_eq!(again.remembered().left_width, Some(width));
        assert_eq!((again.image_height, again.filaments_height), (Some(150.0), Some(260.0)));
        // Heights left by an earlier run stay as they were left, though
        // the Image panel holds less than fills it.
        let mut again = again;
        let fresh = egui::Context::default();
        for step in 0..3 {
            frame(&fresh, &mut again, f64::from(step) * 0.01);
        }
        let (image, filaments) = (again.image_height.unwrap(), again.filaments_height.unwrap());
        assert!((image - 150.0).abs() < 1.0 && (filaments - 260.0).abs() < 1.0, "{image} {filaments}");
        // An older memory without them starts from the defaults, its
        // split between the image and filaments and the settings let go.
        let old: Remembered = serde_json::from_str(r#"{"settings": {}, "left_width": 500.0, "filaments_height": 470.0}"#).unwrap();
        assert!(!old.statistics_open && old.left_width == Some(500.0));
        assert!(old.image_height.is_none() && old.filaments_panel_height.is_none());
    }

    #[test]
    fn the_printer_chosen_is_planned_for_remembered_and_kept_by_defaults() {
        let (ctx, mut app, calls) = started();
        assert_eq!(*app.printer(), SNAPMAKER_U1);
        let x1c = photogen_core::printer::template("x1c").unwrap().printer.clone();
        app.set_printer(x1c.clone());
        assert!(app.own_printer().is_none(), "a template is not the user's own");
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.5);
        let job = calls.borrow().jobs[0].clone();
        assert_eq!(job.settings.printer, x1c);
        // The report says what its changes cost, in words and no numbers.
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 0.6);
        let changes = app.report().unwrap().changes.clone().unwrap();
        assert!(changes.contains("purges") && app.report().unwrap().lines().last() == Some(&changes), "{changes}");

        // A nozzle swapped makes it the user's own, kept beside the choice
        // and remembered with the settings.
        let fine = Printer { nozzle_mm: 0.2, ..x1c.clone() };
        app.set_printer(fine.clone());
        assert_eq!(app.own_printer(), Some(&fine));
        app.settings_mut().dither = 0.5;
        app.settings = Settings { printer: app.settings.printer.clone(), ..Settings::default() };
        let again = App::new(Box::new(Fake(Rc::default())), Some(app.remembered()), Startup::default());
        assert_eq!((again.printer(), again.own_printer()), (&fine, Some(&fine)));

        // Remembered state from before printers could be chosen is the U1's.
        let old: Remembered = serde_json::from_str(r#"{"settings": {"width_mm": 100.0}}"#).unwrap();
        let old = App::new(Box::new(Fake(Rc::default())), Some(old), Startup::default());
        assert_eq!(*old.printer(), SNAPMAKER_U1);
    }

    #[test]
    fn a_settings_file_brings_its_printer_and_says_so() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        let xl = photogen_core::printer::template("xl5").unwrap().printer.clone();
        answer(&calls, Event::Settings(Box::new(Settings { printer: xl.clone(), ..Settings::default() })));
        frame(&ctx, &mut app, 0.1);
        assert_eq!(*app.printer(), xl);
        assert!(app.messages.last().unwrap().1.contains("saved for the Prusa XL with five toolheads"));
        // A file from before printers could be chosen was planned on the U1.
        let old: Settings = serde_json::from_str(r#"{"width_mm": 120.0}"#).unwrap();
        answer(&calls, Event::Settings(Box::new(old)));
        frame(&ctx, &mut app, 0.2);
        assert_eq!(*app.printer(), SNAPMAKER_U1);
    }

    #[test]
    fn the_filaments_chosen_and_suggested_follow_the_printer() {
        let (ctx, mut app, _) = started();
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.choice.chosen.len(), 2);
        assert_eq!(app.suggesting.ask.set_size, 4);
        app.set_printer(Printer { filaments: 1, ..SNAPMAKER_U1 });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.suggesting.ask.set_size, 1);
        // Two chosen on a printer of one: kept, and the list says so.
        assert_eq!(app.choice.chosen.len(), 2);
        app.set_printer(photogen_core::printer::template("xl5").unwrap().printer.clone());
        frame(&ctx, &mut app, 0.2);
        assert_eq!(app.suggesting.ask.set_size, 5);
    }

    #[test]
    fn texture_and_cover_are_left_out_where_they_cannot_apply() {
        let (ctx, mut app, calls) = started();
        app.settings_mut().texture_mm = 0.8;
        app.settings_mut().mode = Mode::Relief;
        app.choice.toggle_cover("Test Black");
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs[0].clone();
        assert_eq!((job.settings.texture_mm, job.settings.cover.len()), (0.0, 0));
        // What the screen keeps is untouched, for switching back.
        assert_eq!(app.remembered().settings.texture_mm, 0.8);
    }

    #[test]
    fn nothing_is_planned_without_filaments_and_a_bad_library_says_why() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        app.choice = Choice::default();
        frame(&ctx, &mut app, 1.0);
        assert_eq!(app.job_inputs().err().as_deref(), Some("Choose the filaments to print with"));
        assert!(calls.borrow().jobs.is_empty());
        answer(&calls, Event::LibraryFailed("reading calibration: not json".into()));
        frame(&ctx, &mut app, 1.1);
        assert_eq!(app.job_inputs().err().as_deref(), Some("Reading calibration: not json"));
    }

    /// A suggested set of the test filaments, `base` making its base.
    pub(super) fn suggested(names: &[&str], base: &str, score: f32) -> Suggested {
        let member = |name: &&str| Member { label: format!("Test {name}"), name: name.to_string(), color: [9, 9, 9], measured: false };
        Suggested { set: names.iter().map(member).collect(), base: format!("Test {base}"), score, buy: None }
    }

    #[test]
    fn suggestions_judge_the_crop_and_subject_and_use_plans_the_set() {
        let (ctx, mut app, calls) = started();
        let mask = middle(60, 45);
        answer(&calls, Event::Mask { path: "mask.png".into(), mask });
        app.settings_mut().crop = Some([0.1, 0.0, 0.9, 1.0]);
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        assert!(calls.borrow().suggestions.is_empty(), "nothing is ranked until asked");

        app.open_suggestions();
        frame(&ctx, &mut app, 1.1);
        let job = calls.borrow().suggestions[0].clone();
        // The crop in force and, the print being a cutout, its subject; sets
        // of one filament per tool from those owned.
        assert_eq!(job.options.crop, Some([0.1, 0.0, 0.9, 1.0]));
        assert!(job.options.keep.is_some());
        assert_eq!((job.options.set_size, job.candidates.len()), (4, 4));
        assert!(job.options.required.is_empty());

        // Changing the crop while it ranks lets that ranking go and ranks
        // again once it ends.
        app.settings_mut().crop = None;
        frame(&ctx, &mut app, 1.2);
        answer(&calls, Event::Suggested { ticket: job.ticket, result: Ok(vec![suggested(&["Black"], "Black", 1.0)]), seconds: 0.5 });
        frame(&ctx, &mut app, 1.3);
        assert!(app.suggestions().is_none(), "a ranking of a crop no longer in force is not shown");
        frame(&ctx, &mut app, 2.0);
        let again = calls.borrow().suggestions[1].clone();
        assert_eq!(again.options.crop, None);
        let list = vec![suggested(&["Black", "White", "Yellow"], "White", 2.0), suggested(&["Black", "Cyan", "Yellow"], "Black", 3.0)];
        answer(&calls, Event::Suggested { ticket: again.ticket, result: Ok(list), seconds: 0.5 });
        frame(&ctx, &mut app, 2.1);
        assert_eq!(app.suggestions().map(<[_]>::len), Some(2));

        // Use: the set, its base, and a plan of it.
        app.use_suggestion(0);
        frame(&ctx, &mut app, 2.2);
        // The plan running from the old set is stopped, and the new set
        // planned once it has.
        let running = calls.borrow().jobs.last().unwrap().ticket;
        assert_eq!(calls.borrow().stops.last(), Some(&running));
        answer(&calls, Event::Stopped { ticket: running });
        frame(&ctx, &mut app, 3.0);
        let job = calls.borrow().jobs.last().unwrap().clone();
        let names: Vec<&str> = job.set.iter().map(|f| f.name.as_str()).collect();
        assert_eq!((names, job.settings.base), (vec!["Black", "White", "Yellow"], 1));

        // A filament ticked to be in every set is asked for; closing lets go.
        app.suggesting.ask.required = vec!["Test Yellow".into()];
        frame(&ctx, &mut app, 3.1);
        frame(&ctx, &mut app, 4.0);
        assert_eq!(calls.borrow().suggestions.last().unwrap().options.required, [2]);
        app.suggesting.close();
        assert!(app.suggestions().is_none());
    }

    /// A screen whose own library is read, the last change written, and
    /// the library as written.
    fn written(calls: &Rc<RefCell<Calls>>) -> (Library, PathBuf) {
        calls.borrow().saved.last().cloned().expect("a library was written")
    }

    #[test]
    fn changes_to_ones_own_library_are_saved_and_the_choice_follows_them() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.library_target(), Target::Edit(MINE.into()));
        assert_eq!(app.choice.chosen, ["Test Cyan", "Test Black"]);

        // Add.
        let red = Filament { name: "Red".into(), color: [200, 30, 30], td_mm: 1.5, ..filaments()[0].clone() };
        app.change_library(Change::Add(red.clone())).unwrap();
        let (saved, path) = written(&calls);
        assert_eq!((saved.filaments.len(), saved.filaments[4].label(), path), (5, "Test Red".to_string(), MINE.into()));
        answer(&calls, Event::LibrarySaved(Ok(MINE.into())));
        frame(&ctx, &mut app, 0.1);
        // Written to the user's own file, it is read again as theirs.
        assert_eq!(calls.borrow().libraries.last().unwrap().0, None);

        // Edit, through the form: a renamed filament stays chosen.
        app.edit_filament("Test Cyan");
        let form = app.manage.form.as_mut().unwrap();
        form.name = "Sky".into();
        form.hex = "#3080ff".into();
        form.take_hex();
        let change = form.change();
        app.change_library(change).unwrap();
        let (saved, _) = written(&calls);
        let sky = saved.filaments.iter().find(|f| f.name == "Sky").unwrap();
        assert_eq!(sky.color, [0x30, 0x80, 0xff]);
        answer(&calls, Event::LibrarySaved(Ok(MINE.into())));
        answer(&calls, own_library(saved.filaments.clone()));
        frame(&ctx, &mut app, 0.2);
        assert!(app.manage.form.is_none(), "the form closes once its change is saved");
        assert_eq!(app.choice.chosen, ["Test Sky", "Test Black"]);

        // Remove: a chosen filament that is gone is let go.
        app.change_library(Change::Remove { brand: "Test".into(), name: "Black".into() }).unwrap();
        let (saved, _) = written(&calls);
        assert!(saved.position("Test", "Black").is_none());
        answer(&calls, Event::LibrarySaved(Ok(MINE.into())));
        answer(&calls, own_library(saved.filaments.clone()));
        frame(&ctx, &mut app, 0.3);
        assert_eq!(app.choice.chosen, ["Test Sky"]);

        // Owned, from the list.
        app.change_library(Change::SetOwned { brand: "Test".into(), name: "White".into(), owned: false }).unwrap();
        let (saved, _) = written(&calls);
        assert!(!saved.filaments[saved.position("Test", "White").unwrap()].owned);

        // A refusal from the io layer is shown, not a panic.
        answer(&calls, Event::LibrarySaved(Err("library.json is not a photogen library, so it will not be written over".into())));
        frame(&ctx, &mut app, 0.4);
        assert_eq!(app.manage.said.as_ref().map(|(error, _)| *error), Some(true));

        // Import into one's own library.
        app.import_library("vendor.json".into(), true);
        assert_eq!(calls.borrow().imports, [("vendor.json".into(), MINE.into(), true)]);
        answer(&calls, Event::LibraryImported(Ok((Imported { added: 3, already_there: 2 }, MINE.into()))));
        frame(&ctx, &mut app, 0.5);
        let said = &app.manage.said.as_ref().unwrap().1;
        assert!(said.starts_with("Brought in 3 filaments from vendor.json; 2 were already there"), "{said}");
    }

    #[test]
    fn hueforges_library_is_only_read_and_the_first_change_makes_ones_own() {
        let calls = Rc::new(RefCell::new(Calls { hueforge: Some("hueforge.json".into()), ..Calls::default() }));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        let ctx = egui::Context::default();
        let mut theirs = filaments();
        theirs[3].owned = false;
        let hueforge = |library: Vec<Filament>| Event::Library {
            library: Library { filaments: library },
            unmatched: Vec::new(),
            file: LibraryFile::Other("hueforge.json".into()),
        };
        // Read as the fallback, with no library of one's own: the first
        // change makes one from all of it, written to the user's own file.
        answer(&calls, hueforge(theirs.clone()));
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.library_target(), Target::MakeOwn { from: "hueforge.json".into(), into: MINE.into() });
        app.change_library(Change::SetOwned { brand: "Test".into(), name: "Cyan".into(), owned: true }).unwrap();
        let (saved, path) = written(&calls);
        assert_eq!((saved.filaments.len(), path), (4, MINE.into()));
        assert!(saved.filaments.iter().all(|f| f.owned));
        // Or made explicitly, with only the owned ones.
        app.saving = None;
        app.make_library_own(true);
        assert_eq!(calls.borrow().imports, [("hueforge.json".into(), MINE.into(), true)]);

        // Opened on purpose, HueForge's file is only read; it can be brought in.
        app.saving = None;
        app.library_path = Some("hueforge.json".into());
        assert!(matches!(app.library_target(), Target::ReadOnly { .. }));
        let before = calls.borrow().saved.len();
        assert!(app.change_library(Change::Remove { brand: "Test".into(), name: "Black".into() }).is_err());
        assert_eq!(calls.borrow().saved.len(), before, "nothing is written");
        app.make_library_own(false);
        assert_eq!(calls.borrow().imports.last().unwrap(), &("hueforge.json".into(), MINE.into(), false));
        // Once brought in, the screen reads the user's own.
        answer(&calls, Event::LibraryImported(Ok((Imported { added: 4, already_there: 0 }, MINE.into()))));
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.library_path, None);
    }

    #[test]
    fn with_no_library_at_all_the_screen_offers_to_start_one() {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        let ctx = egui::Context::default();
        let image = image(60, 45);
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.job_inputs().err().as_deref(), Some("There are no filaments yet: add some, or import a library"));
        assert_eq!(app.library_target(), Target::Start { into: MINE.into() });
        // The first filament makes the library.
        app.open_library_window(true);
        assert!(app.manage.open && app.manage.form.is_some());
        let first = Filament { owned: true, ..filaments()[1].clone() };
        app.change_library(Change::Add(first)).unwrap();
        let (saved, path) = written(&calls);
        assert_eq!((saved.filaments.len(), path), (1, MINE.into()));
        // Or an import does.
        app.saving = None;
        app.import_library("hueforge.json".into(), false);
        assert_eq!(calls.borrow().imports, [("hueforge.json".into(), MINE.into(), false)]);
    }

    fn meter_reading(td_mm: f64, color: [u8; 3], second: u32) -> photogen_core::filament::Reading {
        photogen_core::filament::Reading {
            td_mm,
            color,
            taken: format!("2026-12-10T14:03:{second:02}Z"),
            line: format!("5856212600,,,,{td_mm},{}", to_hex(color)),
        }
    }

    fn reading_arrives(calls: &Rc<RefCell<Calls>>, reading: &photogen_core::filament::Reading) {
        answer(calls, Event::Meter(crate::host::MeterNews::Reading(reading.clone())));
    }

    /// The last change written is read back, as the host would.
    fn written_and_read(calls: &Rc<RefCell<Calls>>) -> Library {
        let (saved, path) = written(calls);
        answer(calls, Event::LibrarySaved(Ok(path)));
        answer(calls, own_library(saved.filaments.clone()));
        saved
    }

    #[test]
    fn a_reading_from_the_meter_is_kept_with_the_chosen_filament_and_used_only_when_asked() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.5);
        let job = calls.borrow().jobs[0].clone();
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 0.55);
        let planned = calls.borrow().jobs.len();
        assert!(calls.borrow().meter_watches.is_empty(), "the meter is listened for only in the library window");

        app.open_library_window(false);
        frame(&ctx, &mut app, 0.6);
        assert_eq!(calls.borrow().meter_watches, [None]);
        let found = photogen_td1s::Found::among(Vec::new());
        answer(&calls, Event::Meter(crate::host::MeterNews::Looked(found)));
        answer(&calls, Event::Meter(crate::host::MeterNews::Listening("COM7".into())));
        frame(&ctx, &mut app, 0.7);

        // With no filament chosen, a reading is shown and kept with none.
        let first = meter_reading(3.7, [0x7a, 0x29, 0x38], 1);
        reading_arrives(&calls, &first);
        frame(&ctx, &mut app, 0.8);
        assert_eq!(app.last_reading(), Some((&first, None)));
        assert!(calls.borrow().saved.is_empty());

        // Chosen in the list: kept with it, its color and TD as they were.
        app.read_meter_into("Test", "White");
        let second = meter_reading(4.1, [0xf0, 0xf0, 0xe8], 2);
        let third = meter_reading(4.2, [0xf1, 0xf1, 0xe9], 3);
        reading_arrives(&calls, &second);
        reading_arrives(&calls, &third);
        frame(&ctx, &mut app, 0.9);
        let white = |library: &Library| library.filaments[library.position("Test", "White").unwrap()].clone();
        let before = white(app.library().unwrap());
        // One write at a time: the second waits for the first to be read back.
        assert_eq!(calls.borrow().saved.len(), 1);
        let saved = written_and_read(&calls);
        assert_eq!(white(&saved).readings, std::slice::from_ref(&second));
        assert_eq!((white(&saved).color, white(&saved).td_mm), (before.color, before.td_mm));
        frame(&ctx, &mut app, 1.0);
        frame(&ctx, &mut app, 1.1);
        assert_eq!(calls.borrow().saved.len(), 2);
        let saved = written_and_read(&calls);
        assert_eq!(white(&saved).readings, [second.clone(), third.clone()]);
        frame(&ctx, &mut app, 1.2);
        assert_eq!(app.last_reading(), Some((&third, Some("Test White".into()))));

        // Readings alone change nothing planning reads: nothing is planned again.
        frame(&ctx, &mut app, 2.0);
        assert_eq!(calls.borrow().jobs.len(), planned);

        // Two that agree are not enough to use: refused, and nothing written.
        let writes = calls.borrow().saved.len();
        app.use_settled(Taken::Td);
        app.use_settled(Taken::ColorAndTd);
        assert_eq!(calls.borrow().saved.len(), writes);
        assert!(app.manage.said.as_ref().is_some_and(|(error, said)| *error && said.contains("only 2 of its 2")), "{:?}", app.manage.said);

        // A far-off reading is set aside; a third that agrees settles it.
        let odd = meter_reading(11.1, [0x66, 0x5e, 0x96], 4);
        let agreeing = meter_reading(4.1, [0xf0, 0xf1, 0xe8], 5);
        for (reading, time) in [(&odd, 2.1), (&agreeing, 2.2)] {
            reading_arrives(&calls, reading);
            frame(&ctx, &mut app, time);
            written_and_read(&calls);
            frame(&ctx, &mut app, time + 0.01);
        }
        let agreed = white(app.library().unwrap()).agreement().unwrap();
        assert_eq!((agreed.agreeing.as_slice(), agreed.set_aside.as_slice(), agreed.settled()), (&[0, 1, 3][..], &[2][..], true));

        // One click takes the settled TD, the median and not the latest
        // reading, and leaves the color; another takes the color too.
        let color = white(app.library().unwrap()).color;
        app.use_settled(Taken::Td);
        let saved = written_and_read(&calls);
        assert_eq!((white(&saved).color, white(&saved).td_mm, white(&saved).readings.len()), (color, 4.1, 4));
        frame(&ctx, &mut app, 2.25);
        frame(&ctx, &mut app, 2.95);
        assert_eq!(calls.borrow().jobs.len(), planned + 1, "a new TD is planned with");
        app.use_settled(Taken::ColorAndTd);
        let saved = written_and_read(&calls);
        assert_eq!((white(&saved).color, white(&saved).td_mm, white(&saved).readings.len()), ([0xf0, 0xf1, 0xe8], 4.1, 4));
        frame(&ctx, &mut app, 2.96);

        // A new filament's form keeps every reading, and is filled only once
        // three agree.
        app.open_library_window(true);
        let greys = [(0.6, [0x20; 3]), (0.6, [0x21, 0x21, 0x21]), (0.65, [0x20; 3])];
        for (n, (td_mm, color)) in greys.into_iter().enumerate() {
            reading_arrives(&calls, &meter_reading(td_mm, color, 10 + n as u32));
            frame(&ctx, &mut app, 3.1 + n as f64 * 0.01);
            let form = app.manage.form.as_ref().unwrap();
            let filled = (form.color, form.td_mm);
            assert_eq!(filled, if n < 2 { ([128; 3], 1.0) } else { ([0x20; 3], 0.6) }, "after {} readings", n + 1);
        }
        let form = app.manage.form.as_mut().unwrap();
        form.name = "Grey".into();
        let change = form.change();
        let Change::Add(grey) = &change else { panic!("a new filament is added") };
        assert_eq!(grey.readings.len(), 3);

        // A filament being changed: kept with it at once; its form shows it.
        app.manage.form = None;
        app.edit_filament("Test Black");
        let fifth = meter_reading(0.35, [0x10, 0x10, 0x10], 20);
        reading_arrives(&calls, &fifth);
        frame(&ctx, &mut app, 3.2);
        let saved = written_and_read(&calls);
        let black = &saved.filaments[saved.position("Test", "Black").unwrap()];
        assert_eq!(black.readings, std::slice::from_ref(&fifth));
        assert_ne!(black.color, fifth.color, "kept, not taken");
        let form = app.manage.form.as_mut().unwrap();
        assert_eq!(form.offered.as_ref(), Some(&fifth));
        let Change::Replace { with, .. } = form.change() else { panic!("changing replaces") };
        let replaced = crate::library::apply(&saved, &Change::Replace { brand: "Test".into(), name: "Black".into(), with }).unwrap();
        let black = &replaced.filaments[replaced.position("Test", "Black").unwrap()];
        assert_eq!(black.readings.len(), 1, "its readings stay with it");

        // Choosing a port listens there; closing the window lets the meter go.
        app.choose_meter_port(Some("COM9".into()));
        assert_eq!(calls.borrow().meter_watches.last(), Some(&Some("COM9".into())));
        app.close_windows();
        frame(&ctx, &mut app, 3.3);
        assert_eq!(calls.borrow().meter_stops, 1);
    }

    /// A library as one brought in from HueForge's holds Polymaker's
    /// filaments, two charted, and one of another maker read with a TD1S.
    fn library_to_update() -> Library {
        let filament = |brand: &str, name: &str, color: [u8; 3], td_mm: f64| Filament {
            brand: brand.into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        let mut library = Library {
            filaments: vec![
                filament("PolyTerra", "Army Dark Green", [0x51, 0x52, 0x34], 1.8),
                filament("PolyTerra", "Sunrise Orange", [0xf7, 0x8e, 0x0e], 2.0),
                filament("Panchroma", "Translucent Cyan", [0x08, 0xab, 0xfb], 5.3),
                filament("Acme", "Yellow", [0xff, 0xff, 0x00], 6.0),
                filament("Polysonic", "PLA Pro Red", [0xe6, 0x22, 0x16], 1.0),
            ],
        };
        for n in 0..3 {
            library.filaments[4].record(meter_reading(1.8, [0xa3, 0x20, 0x2f], n));
        }
        // As the host reads it, with the calibration laid over it.
        read_back(&library)
    }

    #[test]
    fn filaments_take_better_values_only_where_ticked_and_a_changed_one_is_planned_again() {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup {
            image: Some("frog.jpg".into()),
            filaments: vec!["sunrise orange".into(), "army dark green".into()],
            ..Startup::default()
        };
        let mut app = App::new(Box::new(Fake(calls.clone())), None, startup);
        let ctx = egui::Context::default();
        let library = library_to_update();
        answer(&calls, own_library(library.filaments.clone()));
        let image = image(60, 45);
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.5);
        let job = calls.borrow().jobs[0].clone();
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 0.55);
        let planned = calls.borrow().jobs.len();
        // The library on screen carries the calibration, so the charted
        // filament is known for one.
        assert!(app.library().unwrap().filaments[0].measured.is_some());

        app.open_update_values();
        frame(&ctx, &mut app, 0.6);
        assert!(app.manage.open && app.manage.updating.is_some());
        let rows = app.update_rows();
        let offered: Vec<(&str, bool)> = rows.iter().map(|(b, on)| (b.name.as_str(), *on)).collect();
        assert_eq!(
            offered,
            [("Army Dark Green", true), ("Sunrise Orange", true), ("Translucent Cyan", true), ("PLA Pro Red", true)],
            "every one ticked; the yellow Polymaker does not list, and has no readings, is not offered"
        );
        let words: Vec<String> = rows.iter().map(|(b, _)| filaments::better_source(b)).collect();
        assert_eq!(
            words,
            [
                "Polymaker's published values for Panchroma Matte Army Dark Green",
                "Polymaker's published values for Panchroma Matte Sunrise Orange",
                "Polymaker's published values",
                "its TD1S readings (Polymaker lists none)",
            ]
        );
        // The green and the cyan were measured from charts.
        assert_eq!(rows.iter().map(|(b, _)| b.measured).collect::<Vec<_>>(), [true, false, true, false]);

        // The cyan unticked, the rest taken in one change and one write.
        app.tick_update("Panchroma", "Translucent Cyan", false);
        assert_eq!(app.update_rows().iter().filter(|(_, on)| *on).count(), 3);
        app.take_updates();
        assert!(app.manage.updating.is_none(), "the window closes once its change is made");
        assert_eq!(calls.borrow().saved.len(), 1);
        let (saved, path) = written(&calls);
        assert_eq!(path, PathBuf::from(MINE));
        let now = |name: &str| {
            let f = saved.filaments.iter().find(|f| f.name == name).unwrap();
            (to_hex(f.color), f.td_mm, f.readings.len())
        };
        assert_eq!(now("Army Dark Green"), ("#5f6244".into(), 0.1, 0));
        assert_eq!(now("Sunrise Orange"), ("#f88b17".into(), 2.9, 0));
        assert_eq!(now("Translucent Cyan"), ("#08abfb".into(), 5.3, 0), "unticked, as it was");
        assert_eq!(now("PLA Pro Red"), ("#e62216".into(), 1.8, 3), "the meter's TD, its color and readings as they were");
        assert_eq!(now("Yellow"), ("#ffff00".into(), 6.0, 0));

        answer(&calls, Event::LibrarySaved(Ok(path)));
        answer(&calls, own_library(read_back(&saved).filaments));
        frame(&ctx, &mut app, 0.7);
        let said = app.manage.said.clone().unwrap();
        assert_eq!(
            said,
            (
                false,
                "Updated 3 filaments: 2 to Polymaker's published values and 1 to the settled TD of its TD1S readings \
                 (the one measured from a chart plans as before); saved to settings/library.json"
                    .to_string()
            )
        );
        // The orange printed with changed: planned again with its new values.
        frame(&ctx, &mut app, 1.4);
        assert_eq!(calls.borrow().jobs.len(), planned + 1, "new values are planned with");
        let replanned = calls.borrow().jobs.last().unwrap().clone();
        let orange = replanned.set.iter().find(|f| f.name == "Sunrise Orange").unwrap();
        assert_eq!((orange.color, orange.td_mm), ([0xf8, 0x8b, 0x17], 2.9));
        // What was left is still offered, and only that.
        app.open_update_values();
        let left: Vec<String> = app.update_rows().iter().map(|(b, _)| b.name.clone()).collect();
        assert_eq!(left, ["Translucent Cyan"]);
        app.close_windows();
        assert!(app.update_rows().is_empty());
    }

    #[test]
    fn better_values_taken_from_hueforges_library_make_ones_own_and_a_file_only_read_refuses_them() {
        let calls = Rc::new(RefCell::new(Calls { hueforge: Some("hueforge.json".into()), ..Calls::default() }));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        let ctx = egui::Context::default();
        answer(&calls, hueforge_library(library_to_update().filaments));
        frame(&ctx, &mut app, 0.0);
        assert!(matches!(app.library_target(), Target::MakeOwn { .. }));
        app.open_update_values();
        assert_eq!(app.update_rows().len(), 4);
        app.take_updates();
        // As any first change: the user's own library, made from all of it.
        let (saved, path) = written(&calls);
        assert_eq!((saved.filaments.len(), path), (5, MINE.into()));
        assert!(app.manage.updating.is_none());

        // Opened on purpose, it is only read: refused, and nothing written.
        app.saving = None;
        app.library_path = Some("hueforge.json".into());
        app.open_update_values();
        app.take_updates();
        assert_eq!(calls.borrow().saved.len(), 1);
        let refused = app.manage.updating.as_ref().and_then(|u| u.error.clone()).unwrap_or_default();
        assert!(refused.contains("only read here"), "{refused}");
    }

    #[test]
    fn in_a_browser_the_meter_is_not_listened_for() {
        let calls = Rc::new(RefCell::new(Calls { no_models: true, ..Calls::default() }));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        let ctx = egui::Context::default();
        answer(&calls, own_library(filaments()));
        app.open_library_window(false);
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.1);
        assert!(calls.borrow().meter_watches.is_empty());
    }

    #[test]
    fn over_web_serial_the_meter_is_chosen_by_hand_then_read_as_on_the_desktop() {
        let calls = Rc::new(RefCell::new(Calls { no_models: true, ..Calls::default() }));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        let ctx = egui::Context::default();
        answer(&calls, own_library(filaments()));
        app.open_library_window(false);
        frame(&ctx, &mut app, 0.0);
        // A host that cannot read it is not asked to choose it.
        app.choose_meter();
        assert_eq!(calls.borrow().meter_choices, 0);

        // One that can, through the browser's list.
        let calls = Rc::new(RefCell::new(Calls { meter_by_hand: true, ..Calls::default() }));
        let mut app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        answer(&calls, own_library(filaments()));
        app.open_library_window(false);
        frame(&ctx, &mut app, 0.0);
        assert_eq!(calls.borrow().meter_watches, [None], "ports granted before are tried at once");
        let note = "choose it once with \u{201c}Choose the meter\u{2026}\u{201d}".to_string();
        answer(&calls, Event::Meter(crate::host::MeterNews::Looked(photogen_td1s::Found { port: None, ports: Vec::new(), note: Some(note) })));
        frame(&ctx, &mut app, 0.1);
        app.choose_meter();
        assert_eq!(calls.borrow().meter_choices, 1);
        // Chosen, it is listened to and its readings go where they go on the desktop.
        answer(&calls, Event::Meter(crate::host::MeterNews::Listening("the TD1S (USB E4B2:0045)".into())));
        app.read_meter_into("Test", "White");
        let reading = meter_reading(4.1, [0xf0, 0xf0, 0xe8], 1);
        reading_arrives(&calls, &reading);
        frame(&ctx, &mut app, 0.2);
        let (saved, _) = written(&calls);
        assert_eq!(saved.filaments[saved.position("Test", "White").unwrap()].readings, [reading]);
    }

    /// A screen opened for the first time on a machine with nothing: nothing
    /// remembered, no library named, no calibration, no image.
    fn newcomer() -> (egui::Context, App, Rc<RefCell<Calls>>) {
        newcomer_with(Calls { no_calibration: true, ..Calls::default() })
    }

    fn newcomer_with(calls: Calls) -> (egui::Context, App, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(calls));
        let app = App::new(Box::new(Fake(calls.clone())), None, Startup::default());
        (egui::Context::default(), app, calls)
    }

    /// HueForge's personal library, read because the user has none of their own.
    fn hueforge_library(filaments: Vec<Filament>) -> Event {
        Event::Library { library: Library { filaments }, unmatched: Vec::new(), file: LibraryFile::Other("hueforge.json".into()) }
    }

    /// The library the host would read back from what was written: the
    /// project's measurements laid over it, as a start writes them beside it.
    fn read_back(library: &Library) -> Library {
        let mut back = Library::from_json(&library.to_json()).unwrap();
        back.apply_calibration(photogen_io::start::MEASURED).unwrap();
        back
    }

    #[test]
    fn the_set_up_guide_opens_by_itself_only_on_a_first_run() {
        // Nothing remembered, no library named, and none at all: it opens.
        let (ctx, mut app, calls) = newcomer();
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open(), "not before the library has been read");
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.1);
        // On a first run it starts with the printer, then the filaments.
        assert!(app.wizard_open() && app.wizard_step() == GuideStep::Printer);
        let x1c = photogen_core::printer::template("x1c").unwrap().printer.clone();
        app.set_printer(x1c.clone());
        app.wizard_go(GuideStep::Source);
        frame(&ctx, &mut app, 0.15);
        assert_eq!((app.wizard_step(), app.printer()), (GuideStep::Source, &x1c));
        app.wizard_go(GuideStep::Done);
        assert_eq!(app.wizard_step(), GuideStep::Source, "only a step that needs nothing chosen first");
        // Closed, it stays closed when the library is read again.
        app.close_wizard();
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.2);
        assert!(!app.wizard_open());

        // HueForge's library read in place of one's own: it opens.
        let (ctx, mut app, calls) = newcomer();
        answer(&calls, hueforge_library(filaments()));
        frame(&ctx, &mut app, 0.0);
        assert!(app.wizard_open());

        // A library of one's own: it does not.
        let (ctx, mut app, calls) = newcomer();
        answer(&calls, own_library(filaments()));
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open());

        // Something remembered from an earlier run: it does not, even with
        // no library at all.
        let calls = Rc::new(RefCell::new(Calls::default()));
        let mut app = App::new(Box::new(Fake(calls.clone())), Some(Remembered::default()), Startup::default());
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open());

        // A library named at start-up: it does not.
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup { library: Some("hueforge.json".into()), ..Startup::default() };
        let mut app = App::new(Box::new(Fake(calls.clone())), None, startup);
        answer(&calls, hueforge_library(filaments()));
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open());

        // A library that cannot be read: it does not.
        let (ctx, mut app, calls) = newcomer();
        answer(&calls, Event::LibraryFailed("broken".into()));
        frame(&ctx, &mut app, 0.0);
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.1);
        assert!(!app.wizard_open());

        // An existing user opens it on purpose, from the library window,
        // at the filaments.
        let (ctx, mut app, _) = started();
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open());
        app.open_wizard();
        assert!(app.wizard_open() && app.wizard_step() == GuideStep::Source);
    }

    #[test]
    fn a_newcomer_choosing_from_polymakers_list_ends_with_a_library_that_plans_with_the_measured_optics() {
        let (ctx, mut app, calls) = newcomer();
        frame(&ctx, &mut app, 0.0);
        // Nothing read yet.
        assert_eq!(app.next_step(false).unwrap().0, "Reading the filament library…");
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.1);
        let (words, step) = app.next_step(false).unwrap();
        assert!(words.starts_with("No filaments yet") && step == Some(filaments::NextStep::SetUp), "{words}");
        let (words, step) = app.next_step(true).unwrap();
        assert!(words.starts_with("No image yet") && step == Some(filaments::NextStep::OpenImage), "{words}");

        // Polymaker's list, none of it ticked; the ten measured marked so.
        assert!(app.wizard_open());
        app.wizard_choose_polymaker();
        assert_eq!(app.wizard_step(), GuideStep::Owned);
        let entries = app.wizard_entries();
        assert_eq!(entries.len(), photogen_io::start::polymaker().filaments.len());
        assert!(entries.iter().all(|e| !e.owned && !e.already));
        assert_eq!(entries.iter().filter(|e| e.filament.measured.is_some()).count(), 10);
        frame(&ctx, &mut app, 0.2);

        // The user ticks four; only those are owned.
        let four = ["Panchroma Matte Charcoal Black", "Panchroma Matte Cotton White", "Panchroma Translucent Yellow", "Panchroma Translucent Cyan"];
        for label in four {
            app.wizard_tick(label, true);
        }
        app.wizard_tick("Panchroma Neon Pink", true);
        app.wizard_tick("Panchroma Neon Pink", false);
        app.wizard_finish();
        app.wizard_finish();
        let (made, into) = {
            let calls = calls.borrow();
            assert_eq!(calls.starts.len(), 1, "one at a time");
            calls.starts[0].clone()
        };
        assert_eq!(into, PathBuf::from(MINE));
        assert_eq!(made.filaments.len(), photogen_io::start::polymaker().filaments.len());
        let mut owned: Vec<String> = made.filaments.iter().filter(|f| f.owned).map(|f| f.label()).collect();
        let mut ticked = four.map(String::from).to_vec();
        owned.sort();
        ticked.sort();
        assert_eq!(owned, ticked);
        assert!(calls.borrow().saved.is_empty());

        let started = crate::host::Started {
            library: MINE.into(),
            calibration: "settings/calibration.json".into(),
            calibration_written: true,
        };
        answer(&calls, Event::LibraryStarted(Ok(started)));
        frame(&ctx, &mut app, 0.3);
        assert_eq!(app.wizard_step(), GuideStep::Done);
        // Read again as the user's own, with the project's measurements.
        assert_eq!(calls.borrow().libraries.last().unwrap(), &(None, Some("settings/calibration.json".into())));
        let back = read_back(&made);
        answer(&calls, own_library(back.filaments.clone()));
        frame(&ctx, &mut app, 0.4);
        assert!(app.next_step(false).unwrap().0.starts_with("Open an image"));
        app.close_wizard();

        // An image: choose filaments, or let Suggest… do it.
        let image = image(60, 45);
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        frame(&ctx, &mut app, 0.5);
        assert_eq!(app.next_step(true), None);
        let (words, step) = app.next_step(false).unwrap();
        assert!(words.starts_with("Choose the filaments") && step == Some(filaments::NextStep::Suggest), "{words}");

        // Chosen: planned, with the measured optics, from the maker's values.
        app.choice = Choice::of_set(four.map(String::from).to_vec(), four[1].into());
        frame(&ctx, &mut app, 0.6);
        frame(&ctx, &mut app, 1.2);
        let job = calls.borrow().jobs.last().cloned().expect("a plan is asked for");
        assert!(job.set.len() == 4 && job.set.iter().all(|f| f.measured.is_some()));
        let black = job.set.iter().find(|f| f.name == "Matte Charcoal Black").unwrap();
        assert_eq!((black.color, black.td_mm), ([0x2f, 0x2e, 0x30], 0.1));
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.3);
        assert!(app.planned_and_current());
        assert_eq!(app.next_step(false), None);
    }

    #[test]
    fn a_newcomer_from_hueforge_confirms_the_owned_marks_it_brings() {
        let (ctx, mut app, calls) = newcomer_with(Calls { hueforge: Some("hueforge.json".into()), ..Calls::default() });
        // HueForge's own names: PolyTerra Charcoal Black was measured by that name.
        let mut theirs = filaments();
        theirs[2].owned = false;
        theirs.push(Filament { brand: "PolyTerra".into(), name: "Charcoal Black".into(), owned: true, ..theirs[0].clone() });
        answer(&calls, hueforge_library(theirs.clone()));
        frame(&ctx, &mut app, 0.0);
        assert!(app.wizard_open());
        // Past the printer, to the filaments.
        app.wizard_go(GuideStep::Source);
        app.wizard_choose_file("hueforge.json".into());
        assert_eq!(calls.borrow().read_files, [PathBuf::from("hueforge.json")]);
        // An answer for another file is not taken.
        answer(&calls, Event::LibraryRead { path: "other.json".into(), result: Ok(Library::default()) });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.wizard_step(), GuideStep::Source);
        answer(&calls, Event::LibraryRead { path: "hueforge.json".into(), result: Ok(Library { filaments: theirs.clone() }) });
        frame(&ctx, &mut app, 0.2);
        assert_eq!(app.wizard_step(), GuideStep::Owned);
        let owned: Vec<bool> = app.wizard_entries().iter().map(|e| e.owned).collect();
        assert_eq!(owned, [true, true, false, true, true], "as HueForge marks them");
        let measured: Vec<bool> = app.wizard_entries().iter().map(|e| e.filament.measured.is_some()).collect();
        assert_eq!(measured, [false, false, false, false, true]);
        // The user unticks one they no longer have.
        app.wizard_tick("Test White", false);
        app.wizard_finish();
        let (made, into) = calls.borrow().starts[0].clone();
        assert_eq!(into, PathBuf::from(MINE));
        let owned: Vec<bool> = made.filaments.iter().map(|f| f.owned).collect();
        assert_eq!(owned, [true, false, false, true, true]);
        assert!(made.filaments.iter().zip(&theirs).all(|(a, b)| (a.color, a.td_mm, a.label()) == (b.color, b.td_mm, b.label())));
        // Read back, the measured one is measured, as planning will find it.
        assert!(read_back(&made).filaments[4].measured.is_some());
    }

    #[test]
    fn the_guide_adds_to_a_library_already_there_and_changes_nothing_in_it() {
        // The user's own library, holding one of Polymaker's filaments with
        // values of their own.
        let (ctx, mut app, calls) = started();
        let mut mine = filaments();
        mine.push(Filament {
            brand: "Panchroma".into(),
            name: "Matte Charcoal Black".into(),
            color: [1, 2, 3],
            td_mm: 0.7,
            owned: false,
            ..mine[0].clone()
        });
        answer(&calls, own_library(mine.clone()));
        frame(&ctx, &mut app, 0.0);
        assert!(!app.wizard_open());
        app.open_wizard();
        app.wizard_choose_polymaker();
        let already: Vec<String> = app.wizard_entries().iter().filter(|e| e.already).map(|e| e.filament.label()).collect();
        assert_eq!(already, ["Panchroma Matte Charcoal Black"]);
        // Its tick cannot be changed here; another's can.
        app.wizard_tick("Panchroma Matte Charcoal Black", true);
        app.wizard_tick("Panchroma Neon Pink", true);
        app.wizard_finish();
        assert!(calls.borrow().starts.is_empty(), "nothing is made over a library");
        let (saved, path) = written(&calls);
        assert_eq!(path, PathBuf::from(MINE));
        assert_eq!(saved.filaments[..mine.len()], mine[..], "every filament there before is as it was");
        assert_eq!(saved.filaments.len(), mine.len() + photogen_io::start::polymaker().filaments.len() - 1);
        let owned: Vec<String> = saved.filaments[mine.len()..].iter().filter(|f| f.owned).map(|f| f.label()).collect();
        assert_eq!(owned, ["Panchroma Neon Pink"]);
        answer(&calls, Event::LibrarySaved(Ok(path)));
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.wizard_step(), GuideStep::Done);

        // A library opened on purpose that is not photogen's is only read:
        // the guide makes nothing from it.
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup { library: Some("hueforge.json".into()), ..Startup::default() };
        let mut app = App::new(Box::new(Fake(calls.clone())), None, startup);
        answer(&calls, hueforge_library(filaments()));
        frame(&ctx, &mut app, 0.0);
        app.open_wizard();
        app.wizard_choose_polymaker();
        app.wizard_finish();
        assert!(calls.borrow().starts.is_empty() && calls.borrow().saved.is_empty());

        // A calibration chosen already is kept when a library is made.
        let (ctx, mut app, calls) = newcomer();
        app.calibration_path = Some("mine/calibration.json".into());
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.0);
        app.wizard_choose_polymaker();
        app.wizard_finish();
        let started = crate::host::Started { library: MINE.into(), calibration: "settings/calibration.json".into(), calibration_written: false };
        answer(&calls, Event::LibraryStarted(Ok(started)));
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.calibration_path, Some("mine/calibration.json".into()));
        // A refusal from the host is shown, and nothing else changes.
        let (ctx, mut app, calls) = newcomer();
        answer(&calls, Event::NoLibrary);
        frame(&ctx, &mut app, 0.0);
        app.wizard_choose_polymaker();
        app.wizard_finish();
        answer(&calls, Event::LibraryStarted(Err("there is a library at settings/library.json already".into())));
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.wizard_step(), GuideStep::Owned);
        assert!(app.wizard_error().is_some());
        assert_eq!(app.manage.said.as_ref().map(|(error, _)| *error), Some(true));
        assert_eq!(app.calibration_path, None);
    }

    /// The models on this machine already, so nothing is asked.
    fn with_models(calls: &Rc<RefCell<Calls>>) {
        use photogen_models::{DEPTH, OBJECT_DECODER, OBJECT_ENCODER, SUBJECT};
        calls.borrow_mut().cached = vec![&DEPTH, &SUBJECT, &OBJECT_ENCODER, &OBJECT_DECODER];
    }

    #[test]
    fn a_made_depth_map_brings_texture_and_is_planned_with() {
        let (ctx, mut app, calls) = started();
        with_models(&calls);
        frame(&ctx, &mut app, 0.0);
        app.make_map(MapKind::Depth);
        let job = calls.borrow().map_jobs[0].clone();
        // A depth map is of the whole image, whatever the crop.
        assert_eq!((job.kind, job.crop, job.image.width), (MapKind::Depth, None, 60));
        assert_eq!(app.making(), Some(MapKind::Depth));
        answer(&calls, Event::MapStep { ticket: job.ticket, step: Step::Running { done: 5, total: 10 } });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.making.as_ref().unwrap().step, Some(Step::Running { done: 5, total: 10 }));

        let depth = DepthMap::new(60, 45, vec![0.5; 60 * 45]).unwrap();
        answer(&calls, Event::MapMade { ticket: job.ticket, result: Ok((Made::Depth(depth.clone()), 2.0)) });
        frame(&ctx, &mut app, 0.2);
        assert!(app.making().is_none());
        assert_eq!(app.settings.texture_mm, TEXTURE_WITH_DEPTH_MM);
        frame(&ctx, &mut app, 1.0);
        let planned = calls.borrow().jobs.last().unwrap().clone();
        assert_eq!(planned.maps.depth.as_ref(), Some(&depth));
        assert_eq!(planned.settings.texture_mm, TEXTURE_WITH_DEPTH_MM);

        // Saved as a PNG under the photo's name, and then said to be.
        app.save_made(MapKind::Depth);
        assert_eq!(calls.borrow().map_saves[0], (Made::Depth(depth), "frog-depth.png".into()));
        answer(&calls, Event::MapSaved { kind: MapKind::Depth, result: Ok("out/frog-depth.png".into()) });
        frame(&ctx, &mut app, 1.1);
        assert!(matches!(&app.depth, Some((MapSource::Made { saved: Some(_), .. }, _))));
    }

    #[test]
    fn the_subject_is_found_within_the_crop_and_a_new_crop_marks_it_without_rerunning() {
        let (ctx, mut app, calls) = started();
        with_models(&calls);
        app.settings_mut().crop = Some([0.25, 0.0, 0.75, 1.0]);
        frame(&ctx, &mut app, 0.0);
        app.make_map(MapKind::Subject);
        let job = calls.borrow().map_jobs[0].clone();
        assert_eq!((job.kind, job.crop), (MapKind::Subject, Some([0.25, 0.0, 0.75, 1.0])));

        // The host answers with the mask placed back in the whole frame.
        let rect = crate::maps::subject_rect(&job.image, job.crop).unwrap().unwrap();
        let found = SubjectMask::new(rect[2] - rect[0], rect[3] - rect[1], vec![1.0; (rect[2] - rect[0]) * (rect[3] - rect[1])]).unwrap();
        let whole = crate::maps::placed(&found, rect, 60, 45);
        answer(&calls, Event::MapMade { ticket: job.ticket, result: Ok((Made::Mask(whole.clone()), 20.0)) });
        frame(&ctx, &mut app, 0.1);
        // Used as an opened mask would be: the cutout comes on.
        assert!(app.settings.cutout && app.is_cutout());
        assert!(!app.mask_stale());
        frame(&ctx, &mut app, 1.0);
        let planned = calls.borrow().jobs.last().unwrap().clone();
        assert_eq!(planned.maps.keep.as_ref(), Some(&whole));
        assert!(planned.settings.cutout);

        // A new crop marks the mask, and nothing is run again on its own.
        app.settings_mut().crop = Some([0.2, 0.0, 0.8, 1.0]);
        frame(&ctx, &mut app, 1.1);
        frame(&ctx, &mut app, 5.0);
        assert!(app.mask_stale());
        assert_eq!(calls.borrow().map_jobs.len(), 1);
        // Found again when asked, within the new crop.
        app.make_map(MapKind::Subject);
        assert_eq!(calls.borrow().map_jobs[1].crop, Some([0.2, 0.0, 0.8, 1.0]));
        // An opened mask is never stale.
        answer(&calls, Event::Mask { path: "mask.png".into(), mask: whole });
        frame(&ctx, &mut app, 5.1);
        assert!(!app.mask_stale());
    }

    #[test]
    fn where_the_models_cannot_run_nothing_is_asked_of_them() {
        let (ctx, mut app, calls) = started();
        calls.borrow_mut().no_models = true;
        frame(&ctx, &mut app, 0.0);
        app.make_map(MapKind::Subject);
        app.make_map(MapKind::Depth);
        assert!(app.asking_fetch().is_none() && calls.borrow().map_jobs.is_empty());
        // Opening a map file still works.
        answer(&calls, Event::Depth { path: "depth.png".into(), depth: DepthMap::new(60, 45, vec![0.5; 2700]).unwrap() });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.maps_loaded(), (true, false));
    }

    #[test]
    fn the_first_plan_is_exported_when_asked_at_start() {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup {
            image: Some("frog.jpg".into()),
            filaments: vec!["black".into(), "white".into()],
            export: Some("frog.3mf".into()),
            ..Startup::default()
        };
        let mut app = App::new(Box::new(Fake(calls.clone())), None, startup);
        let ctx = egui::Context::default();
        let image = image(60, 45);
        answer(&calls, own_library(filaments()));
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        assert!(calls.borrow().exports.is_empty(), "not before the plan is made");
        let job = calls.borrow().jobs[0].clone();
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.1);
        assert_eq!(calls.borrow().exports, [false]);
        frame(&ctx, &mut app, 1.2);
        assert_eq!(calls.borrow().exports.len(), 1, "once");
    }

    #[test]
    fn a_model_is_fetched_only_with_leave_and_one_runs_at_a_time() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        // Not on this machine: asked first, and nothing runs on a no.
        app.make_map(MapKind::Subject);
        assert_eq!(app.asking_fetch(), Some(ModelUse::Map(MapKind::Subject)));
        assert!(calls.borrow().map_jobs.is_empty());
        frame(&ctx, &mut app, 0.1);
        app.answer_fetch(false);
        assert!(app.asking_fetch().is_none() && calls.borrow().map_jobs.is_empty());
        // On a yes it runs, fetching on the way.
        app.make_map(MapKind::Subject);
        app.answer_fetch(true);
        let first = calls.borrow().map_jobs[0].clone();
        // One at a time: the other model waits.
        app.make_map(MapKind::Depth);
        assert_eq!(calls.borrow().map_jobs.len(), 1);
        assert!(app.asking_fetch().is_none());

        // Stopped when asked, and said so.
        app.stop_making();
        assert_eq!(calls.borrow().map_stops, [first.ticket]);
        answer(&calls, Event::MapStopped { ticket: first.ticket });
        frame(&ctx, &mut app, 0.2);
        assert!(app.making().is_none());
        assert_eq!(app.map_said(MapKind::Subject), Some(&(false, "Stopped".into())));

        // Once the file is here, no more asking.
        with_models(&calls);
        app.make_map(MapKind::Depth);
        assert!(app.asking_fetch().is_none());
        let second = calls.borrow().map_jobs[1].clone();
        // A failure is shown in the crate's words, not a panic.
        let offline = "could not fetch Depth Anything V2 Small (offline). Download https://huggingface.co/x by hand and save it as models/d.onnx";
        answer(&calls, Event::MapMade { ticket: second.ticket, result: Err(offline.into()) });
        frame(&ctx, &mut app, 0.3);
        let (failed, said) = app.map_said(MapKind::Depth).unwrap();
        assert!(*failed && said.contains("https://huggingface.co/x") && said.contains("models/d.onnx"));
        assert!(app.depth.is_none());
        frame(&ctx, &mut app, 1.0);

        // A map of an image no longer on screen is let go.
        app.make_map(MapKind::Depth);
        let third = calls.borrow().map_jobs[2].clone();
        let other = image(30, 20);
        answer(&calls, Event::Image { path: "other.jpg".into(), preview: pictures::color_image(&other), image: Arc::new(other), source: None });
        answer(&calls, Event::MapMade { ticket: third.ticket, result: Ok((Made::Depth(DepthMap::new(60, 45, vec![0.1; 2700]).unwrap()), 1.0)) });
        frame(&ctx, &mut app, 1.1);
        assert!(app.depth.is_none());
    }

    /// A guess of the click model, a quarter, a tenth, a third and most of
    /// the photo, the third the most confident.
    fn clicked(clicks: usize) -> photogen_models::Answer {
        crate::pick::tests::answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], clicks)
    }

    #[test]
    fn the_subject_is_picked_by_clicking_and_used_as_a_found_mask_would_be() {
        let (ctx, mut app, calls) = started();
        with_models(&calls);
        app.settings_mut().crop = Some([0.5, 0.0, 1.0, 1.0]);
        frame(&ctx, &mut app, 0.0);
        app.pick(crate::pick::Target::Subject);
        let job = calls.borrow().pick_jobs[0].clone();
        assert_eq!((job.crop, job.image.width), (Some([0.5, 0.0, 1.0, 1.0]), 60));
        // One model at a time: the subject model waits while picking.
        app.make_map(MapKind::Subject);
        assert!(calls.borrow().map_jobs.is_empty());

        // The photo seen, with its steps shown on the way.
        answer(&calls, Event::PickStep { ticket: job.ticket, step: Step::Running { done: 1, total: 4 } });
        frame(&ctx, &mut app, 0.1);
        assert!(matches!(app.picking().unwrap().sight, crate::pick::Sight::Seeing { step: Some(Step::Running { .. }), .. }));
        answer(&calls, Event::PickSeen { ticket: job.ticket, result: Ok(0.7) });
        frame(&ctx, &mut app, 0.2);
        assert_eq!(app.picking().unwrap().sight, crate::pick::Sight::Ready(0.7));

        // A click is asked about at once, in shares of the crop.
        app.pick_click(0.5, 0.5, true);
        frame(&ctx, &mut app, 0.3);
        let (ticket, request, clicks) = calls.borrow().pick_asks[0].clone();
        assert_eq!((ticket, clicks), (job.ticket, vec![photogen_models::Click::on(0.5, 0.5)]));
        answer(&calls, Event::PickAnswered { ticket, request, result: Ok((clicked(1), 0.045)) });
        frame(&ctx, &mut app, 0.4);
        // The tint is drawn from the guess in use; the most confident size.
        assert_eq!(app.picking().unwrap().shown().unwrap().2, 2);
        assert_eq!(app.pick_shown.of(), Some((ticket, Some((request, 2)))));
        assert_eq!(app.pick_seconds(), Some(0.045));
        app.pick_step(-1);
        frame(&ctx, &mut app, 0.5);
        assert_eq!(app.picking().unwrap().shown().unwrap().2, 0);

        // Used: the guess is made at the photo's size off the screen's
        // thread, within the crop's pixels.
        app.use_pick();
        let used = calls.borrow().pick_uses[0].clone();
        assert_eq!((used.guess, used.rect, used.width, used.height), (0, Some([30, 0, 60, 45]), 60, 45));
        let mask = crate::maps::placed(&SubjectMask::new(30, 45, vec![1.0; 30 * 45]).unwrap(), [30, 0, 60, 45], 60, 45);
        answer(&calls, Event::PickMade { ticket, result: Ok(mask.clone()) });
        frame(&ctx, &mut app, 0.6);
        assert!(app.picking().is_none());
        assert!(matches!(&app.mask, Some((MapSource::Made { picked: true, crop: Some(_), saved: None }, _))));
        assert!(app.settings.cutout && !app.mask_stale());
        // The plan of the whole print, started meanwhile, is stopped.
        let running = calls.borrow().jobs.last().unwrap().ticket;
        answer(&calls, Event::Stopped { ticket: running });
        frame(&ctx, &mut app, 1.0);
        frame(&ctx, &mut app, 2.0);
        let planned = calls.borrow().jobs.last().unwrap().clone();
        assert_eq!(planned.maps.keep.as_ref(), Some(&mask));
        // A new crop marks it as a found mask would be marked.
        app.settings_mut().crop = Some([0.4, 0.0, 1.0, 1.0]);
        frame(&ctx, &mut app, 2.1);
        assert!(app.mask_stale());
        assert_eq!(calls.borrow().pick_jobs.len(), 1, "nothing is picked again on its own");
    }

    #[test]
    fn a_picked_mask_opens_again_as_it_was_left_and_any_mask_is_touched_up_by_hand() {
        let (ctx, mut app, calls) = started();
        with_models(&calls);
        frame(&ctx, &mut app, 0.0);
        app.pick(crate::pick::Target::Subject);
        let ticket = calls.borrow().pick_jobs[0].ticket;
        answer(&calls, Event::PickSeen { ticket, result: Ok(0.7) });
        frame(&ctx, &mut app, 0.1);
        // Two clicks: the second is asked about with the mask the model
        // answered the first with.
        app.pick_click(0.2, 0.5, true);
        frame(&ctx, &mut app, 0.2);
        let (_, request, _) = calls.borrow().pick_asks[0].clone();
        answer(&calls, Event::PickAnswered { ticket, request, result: Ok((clicked(1), 0.05)) });
        frame(&ctx, &mut app, 0.3);
        app.pick_click(0.9, 0.5, false);
        frame(&ctx, &mut app, 0.4);
        let (_, request, clicks) = calls.borrow().pick_asks[1].clone();
        assert_eq!(clicks.len(), 2);
        assert_eq!(calls.borrow().pick_befores, [false, true]);
        answer(&calls, Event::PickAnswered { ticket, request, result: Ok((clicked(2), 0.05)) });
        frame(&ctx, &mut app, 0.5);
        // A stroke down the right of the photo, six pixels to each side,
        // paints in what the model's guess, the left quarter, leaves out.
        app.pick_brush = 0.1;
        app.pick_stroke(&[[0.8, 0.2], [0.8, 0.8]], true);
        frame(&ctx, &mut app, 0.6);
        app.use_pick();
        let guess = SubjectMask::new(60, 45, (0..60 * 45).map(|i| if i % 60 < 15 { 1.0 } else { 0.0 }).collect()).unwrap();
        answer(&calls, Event::PickMade { ticket, result: Ok(guess.clone()) });
        frame(&ctx, &mut app, 0.7);
        assert!(app.picking().is_none());
        let at = |app: &App, x: usize, y: usize| app.mask.as_ref().unwrap().1.coverage[y * 60 + x];
        assert_eq!((at(&app, 5, 20), at(&app, 48, 20), at(&app, 40, 20), at(&app, 48, 0)), (1.0, 1.0, 0.0, 0.0));

        // "Pick…" opens it as it was left, the answer with it: nothing is
        // asked again, and the stroke can be undone.
        assert!(app.subject_pick_kept());
        app.pick(crate::pick::Target::Subject);
        let again = calls.borrow().pick_jobs[1].ticket;
        answer(&calls, Event::PickSeen { ticket: again, result: Ok(0.0) });
        frame(&ctx, &mut app, 0.8);
        let picking = app.picking().unwrap();
        assert_eq!((picking.clicks().len(), picking.marks().strokes.len()), (2, 1));
        assert!(picking.current() && picking.usable());
        assert_eq!(calls.borrow().pick_asks.len(), 2, "nothing is asked again");
        app.pick_undo();
        app.use_pick();
        answer(&calls, Event::PickMade { ticket: again, result: Ok(guess) });
        frame(&ctx, &mut app, 0.9);
        assert_eq!((at(&app, 5, 20), at(&app, 48, 20)), (1.0, 0.0));

        // "Touch up…" keeps the mask and starts with no marks; strokes
        // alone are used without the model, even before it has seen the
        // photo.
        app.pick(crate::pick::Target::Mend);
        let third = calls.borrow().pick_jobs[2].ticket;
        frame(&ctx, &mut app, 1.0);
        assert!(app.picking().unwrap().marks().is_empty() && !app.picking().unwrap().usable());
        app.pick_stroke(&[[0.8, 0.5]], true);
        app.pick_stroke(&[[0.1, 0.5]], false);
        frame(&ctx, &mut app, 1.1);
        let uses = calls.borrow().pick_uses.len();
        app.use_pick();
        assert!(app.picking().is_none());
        assert_eq!(calls.borrow().pick_uses.len(), uses, "nothing of the model's to bring to size");
        assert_eq!(calls.borrow().pick_stops.last(), Some(&third), "the photo need not be seen");
        assert_eq!((at(&app, 48, 22), at(&app, 6, 22), at(&app, 6, 5), at(&app, 40, 5)), (1.0, 0.0, 1.0, 0.0));
        assert!(matches!(&app.mask, Some((MapSource::Made { picked: true, .. }, _))));
        // Touched up, it is no longer what the clicks alone made, so
        // "Pick…" starts afresh; as it does once the mask is cleared.
        assert!(!app.subject_pick_kept());
        app.set_mask(None);
        assert!(!app.subject_pick_kept());
    }

    #[test]
    fn cancelling_a_picking_leaves_the_mask_and_the_image_or_crop_changing_follows_it() {
        let (ctx, mut app, calls) = started();
        with_models(&calls);
        let opened = SubjectMask::new(60, 45, vec![0.5; 60 * 45]).unwrap();
        answer(&calls, Event::Mask { path: "mask.png".into(), mask: opened.clone() });
        frame(&ctx, &mut app, 0.0);

        // Cancelled while the photo is seen: stopped, the opened mask kept.
        app.pick(crate::pick::Target::Subject);
        let first = calls.borrow().pick_jobs[0].ticket;
        app.cancel_picking();
        assert_eq!(calls.borrow().pick_stops, [first]);
        assert!(matches!(&app.mask, Some((MapSource::File(_), m)) if *m == opened));
        // Its answers, arriving late, are let go.
        answer(&calls, Event::PickSeen { ticket: first, result: Ok(0.7) });
        frame(&ctx, &mut app, 0.1);
        assert!(app.picking().is_none());

        // Cancelled after a guess: nothing is used.
        app.pick(crate::pick::Target::Subject);
        let second = calls.borrow().pick_jobs[1].ticket;
        answer(&calls, Event::PickSeen { ticket: second, result: Ok(0.0) });
        frame(&ctx, &mut app, 0.2);
        app.pick_click(0.3, 0.3, true);
        frame(&ctx, &mut app, 0.3);
        let (_, request, _) = calls.borrow().pick_asks[0].clone();
        answer(&calls, Event::PickAnswered { ticket: second, request, result: Ok((clicked(1), 0.05)) });
        frame(&ctx, &mut app, 0.4);
        app.cancel_picking();
        assert!(app.picking().is_none() && calls.borrow().pick_uses.is_empty());
        assert!(matches!(&app.mask, Some((MapSource::File(_), _))));

        // The crop changed underneath: seen again within it under a new
        // ticket, the clicks inside it kept, the old answer let go.
        app.pick(crate::pick::Target::Subject);
        let third = calls.borrow().pick_jobs[2].ticket;
        answer(&calls, Event::PickSeen { ticket: third, result: Ok(0.0) });
        frame(&ctx, &mut app, 0.5);
        app.pick_click(0.8, 0.5, true);
        app.pick_click(0.2, 0.5, false);
        frame(&ctx, &mut app, 0.6);
        app.settings_mut().crop = Some([0.5, 0.0, 1.0, 1.0]);
        frame(&ctx, &mut app, 0.7);
        let fourth = calls.borrow().pick_jobs[3].clone();
        assert_eq!(fourth.crop, Some([0.5, 0.0, 1.0, 1.0]));
        assert_ne!(fourth.ticket, third);
        assert_eq!(app.picking().unwrap().clicks(), [photogen_models::Click::on(0.8, 0.5)]);
        let (_, old_request, _) = calls.borrow().pick_asks[1].clone();
        answer(&calls, Event::PickAnswered { ticket: third, request: old_request, result: Ok((clicked(2), 0.05)) });
        answer(&calls, Event::PickSeen { ticket: fourth.ticket, result: Ok(0.6) });
        frame(&ctx, &mut app, 0.8);
        assert!(app.picking().unwrap().shown().is_none());
        // The click is asked about in shares of the new crop.
        let (ticket, _, clicks) = calls.borrow().pick_asks.last().unwrap().clone();
        assert_eq!(ticket, fourth.ticket);
        assert!((clicks[0].x - 0.6).abs() < 1e-6 && (clicks[0].y - 0.5).abs() < 1e-6);

        // Another image opened: picking ends, and the row says why.
        let other = image(30, 20);
        answer(&calls, Event::Image { path: "other.jpg".into(), preview: pictures::color_image(&other), image: Arc::new(other), source: None });
        frame(&ctx, &mut app, 0.9);
        assert!(app.picking().is_none());
        assert!(app.map_said(MapKind::Subject).is_some_and(|(error, said)| !error && said.contains("Another image")));
    }

    #[test]
    fn the_click_model_is_fetched_only_with_leave_and_not_where_it_cannot_run() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        // Only the subject model is here: picking asks first.
        calls.borrow_mut().cached = vec![&photogen_models::SUBJECT];
        app.pick(crate::pick::Target::Subject);
        assert_eq!(app.asking_fetch(), Some(ModelUse::Pick));
        frame(&ctx, &mut app, 0.1);
        app.answer_fetch(false);
        assert!(app.picking().is_none() && calls.borrow().pick_jobs.is_empty());
        app.pick(crate::pick::Target::Subject);
        app.answer_fetch(true);
        assert!(app.picking().is_some() && calls.borrow().pick_jobs.len() == 1);
        // Picking takes the middle from the crop, and the crop takes it back.
        app.set_cropping(true);
        assert!(app.picking().is_none() && app.cropping);
        app.set_cropping(false);

        // In a browser nothing is asked of the model.
        calls.borrow_mut().no_models = true;
        app.pick(crate::pick::Target::Subject);
        assert!(app.picking().is_none() && app.asking_fetch().is_none());
        assert_eq!(calls.borrow().pick_jobs.len(), 1);
    }

    #[test]
    fn a_map_made_and_a_subject_picked_as_asked_at_start_go_through_the_buttons() {
        let calls = Rc::new(RefCell::new(Calls::default()));
        with_models(&calls);
        let startup =
            Startup { image: Some("frog.jpg".into()), make: Some(MapKind::Depth), pick: Some([0.6, 0.5]), ..Startup::default() };
        let mut app = App::new(Box::new(Fake(calls.clone())), None, startup);
        let ctx = egui::Context::default();
        answer(&calls, own_library(filaments()));
        frame(&ctx, &mut app, 0.0);
        assert!(calls.borrow().map_jobs.is_empty(), "not before the image is in");
        let image = image(60, 45);
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image), source: None });
        frame(&ctx, &mut app, 0.1);
        let job = calls.borrow().map_jobs[0].clone();
        assert_eq!(job.kind, MapKind::Depth);
        frame(&ctx, &mut app, 0.2);
        assert!(calls.borrow().pick_jobs.is_empty(), "one model at a time");
        let depth = DepthMap::new(60, 45, vec![0.5; 2700]).unwrap();
        answer(&calls, Event::MapMade { ticket: job.ticket, result: Ok((Made::Depth(depth), 2.0)) });
        frame(&ctx, &mut app, 0.3);
        frame(&ctx, &mut app, 0.4);
        let seeing = calls.borrow().pick_jobs[0].clone();
        answer(&calls, Event::PickSeen { ticket: seeing.ticket, result: Ok(0.7) });
        frame(&ctx, &mut app, 0.5);
        frame(&ctx, &mut app, 0.6);
        let (ticket, request, clicks) = calls.borrow().pick_asks[0].clone();
        assert_eq!(clicks, vec![photogen_models::Click::on(0.6, 0.5)]);
        answer(&calls, Event::PickAnswered { ticket, request, result: Ok((clicked(1), 0.05)) });
        frame(&ctx, &mut app, 0.7);
        frame(&ctx, &mut app, 0.8);
        assert_eq!(calls.borrow().pick_uses.len(), 1, "the model's own choice is used");
        frame(&ctx, &mut app, 0.9);
        assert_eq!(calls.borrow().pick_uses.len(), 1, "once");
        assert!(app.maps_made_here().0);
    }

    #[test]
    fn where_only_the_subject_model_cannot_run_the_others_still_do() {
        let (ctx, mut app, calls) = started();
        calls.borrow_mut().unavailable = vec![ModelUse::Map(MapKind::Subject)];
        with_models(&calls);
        frame(&ctx, &mut app, 0.0);
        app.make_map(MapKind::Subject);
        assert!(app.making().is_none() && calls.borrow().map_jobs.is_empty() && app.asking_fetch().is_none());
        app.make_map(MapKind::Depth);
        assert_eq!(app.making(), Some(MapKind::Depth));
        let job = calls.borrow().map_jobs[0].clone();
        answer(&calls, Event::MapStopped { ticket: job.ticket });
        frame(&ctx, &mut app, 0.1);
        app.pick(crate::pick::Target::Subject);
        assert!(app.picking().is_some() && calls.borrow().pick_jobs.len() == 1);
    }

    #[test]
    fn a_model_file_handed_over_by_hand_runs_with_nothing_fetched() {
        let (ctx, mut app, calls) = started();
        calls.borrow_mut().takes_files = true;
        frame(&ctx, &mut app, 0.0);
        app.make_map(MapKind::Depth);
        assert_eq!(app.asking_fetch(), Some(ModelUse::Map(MapKind::Depth)));
        frame(&ctx, &mut app, 0.1);
        assert!(calls.borrow().map_jobs.is_empty(), "still asking");
        // The host checked and kept the file the user picked: nothing is
        // left to fetch, and the run starts without another question.
        app.host.take_model_file(&photogen_models::DEPTH);
        let taken = calls.borrow().taken.clone();
        calls.borrow_mut().cached = taken;
        frame(&ctx, &mut app, 0.2);
        assert!(app.asking_fetch().is_none());
        assert_eq!(calls.borrow().map_jobs.len(), 1);
        assert_eq!(app.making(), Some(MapKind::Depth));
    }
}
