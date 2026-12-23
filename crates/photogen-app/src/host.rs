//! What the screen asks of the machine it runs on: files, dialogs and
//! planning off the screen's thread. The screen talks only to [`Host`], so
//! that a browser build can answer the same requests its own way. Every
//! request is answered later, as an [`Event`] from [`Host::poll`].

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, ColorImage};
use serde::{Deserialize, Serialize};
use photogen_core::Error;
use photogen_core::cutout::SubjectMask;
use photogen_core::filament::{Filament, Imported, Library, Reading as MeterReading};
pub use photogen_td1s::Found;
use photogen_core::job::{Maps, Mode, Planned, Settings, border_in_force, run_watched};
use photogen_core::rearlit_job::{self, RearLitPrint};
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;
use photogen_core::watch::{Stage, Watch};
pub use photogen_io::levels::SavedLevel;
pub use photogen_io::project::{Kept, Photo, Project, Reference};

pub use crate::library::LibraryFile;
use crate::maps::{Made, MapJob, MapKind, ModelState, ModelUse};
use crate::pick::{PickJob, UsePick};
use photogen_models::{Answer, Click, ModelFile, Step};
use crate::pictures::Pictures;
use crate::report::Report;
use crate::suggestions::{SuggestJob, Suggested};

/// One planning run: everything [`photogen_core::job::run`] is given.
#[derive(Clone)]
pub struct Job {
    /// Handed back with the result, to tell which inputs it came from.
    pub ticket: u64,
    pub image: Arc<LinearImage>,
    pub maps: Arc<Maps>,
    pub set: Vec<Filament>,
    pub settings: Settings,
}

/// The printed layers of a plan: which filament each cell holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cells {
    pub width: usize,
    pub height: usize,
    /// Color layers per pixel.
    pub depth: usize,
    /// `depth` per pixel, bottom layer first, pixels row-major.
    pub stacks: Vec<u8>,
}

impl Cells {
    /// The filament of each pixel in printed layer `layer`, counted from 0
    /// at the bottom.
    pub fn layer(&self, layer: usize) -> impl Iterator<Item = u8> + '_ {
        self.stacks.iter().skip(layer).step_by(self.depth.max(1)).copied()
    }
}

/// Everything the screen shows of a plan and needs to know of it, as plain
/// data: in a browser it is made in a worker and handed to the page.
#[derive(Clone, Serialize, Deserialize)]
pub struct Summary {
    pub pictures: Pictures,
    pub report: Report,
    pub cells: Cells,
    pub layer_height_mm: f64,
    pub first_layer_mm: f64,
    /// Whether the print is cut to its subject, which has no frame.
    pub cutout: bool,
    /// Whether the print is made to be lit from behind: it has a frame of
    /// its own, for its holder's slots.
    pub rear_lit: bool,
}

impl Summary {
    /// What the screen shows of `planned`, planned as `job` asked.
    pub fn of(planned: &Planned, job: &Job) -> Self {
        let plan = &planned.plan;
        Self {
            pictures: Pictures::of(planned, &job.set, border_in_force(&job.settings, &job.set)),
            report: Report::of(planned, &job.set, &job.settings),
            cells: Cells { width: plan.width, height: plan.height, depth: plan.depth, stacks: plan.stacks.clone() },
            layer_height_mm: planned.config.layer_height_mm,
            first_layer_mm: planned.first_layer_mm,
            cutout: planned.cutout.is_some(),
            rear_lit: false,
        }
    }

    /// What the screen shows of a print made to be lit from behind,
    /// planned as `job` asked. Its layers are counted from the bed, the
    /// base among them.
    pub fn of_rear_lit(print: &RearLitPrint, job: &Job) -> Self {
        let plan = &print.plan;
        Self {
            pictures: Pictures::of_rear_lit(print, &job.set),
            report: Report::of_rear_lit(print, &job.set, &job.settings),
            cells: Cells { width: plan.width, height: plan.height, depth: plan.depth, stacks: plan.stacks.clone() },
            layer_height_mm: print.options.layer_height_mm,
            first_layer_mm: print.options.first_layer_mm,
            cutout: false,
            rear_lit: true,
        }
    }
}

/// A plan as its run made it, of whichever kind the job's mode asks for:
/// what the screen's pictures and an export are made from.
#[derive(Clone)]
pub enum Printed {
    Usual(Arc<Planned>),
    RearLit(Arc<RearLitPrint>),
}

impl Printed {
    /// Plans `job`, telling `watch` each stage. It ends with
    /// [`Error::Stopped`] when `watch` answers no.
    pub fn plan(job: &Job, watch: Watch) -> Result<Self, Error> {
        Ok(match job.settings.mode {
            Mode::RearLit => Self::RearLit(Arc::new(rearlit_job::run(&job.image, &job.maps, &job.set, &job.settings, watch)?)),
            Mode::Flat | Mode::Relief => Self::Usual(Arc::new(run_watched(&job.image, &job.maps, &job.set, &job.settings, watch)?)),
        })
    }

    pub fn summary(&self, job: &Job) -> Summary {
        match self {
            Self::Usual(planned) => Summary::of(planned, job),
            Self::RearLit(print) => Summary::of_rear_lit(print, job),
        }
    }

    /// The print as the page hands it to the user. A print lit from
    /// behind has its own frame and takes no other.
    pub fn export_file(&self, set: &[Filament], title: &str, framed: bool) -> Result<crate::crossing::ExportedFile, Error> {
        match self {
            Self::Usual(planned) => planned.export(set, title, framed).map(crate::crossing::ExportedFile::of),
            Self::RearLit(print) => {
                let (volume, threemf) = print.export(set, title)?;
                let size_mm = [volume.width as f64 * volume.pixel_mm, volume.height as f64 * volume.pixel_mm, volume.thickness_mm()];
                Ok(crate::crossing::ExportedFile { threemf, size_mm, sheet: None })
            }
        }
    }
}

/// A finished plan with what the screen shows of it.
pub struct Outcome {
    pub summary: Summary,
    /// The filaments it was planned with.
    pub set: Vec<Filament>,
    pub seconds: f64,
    /// The plan itself, for exporting, where the host keeps it beside the
    /// screen; in a browser the worker that made it keeps it.
    pub planned: Option<Arc<Planned>>,
    /// The plan of a print made to be lit from behind, kept the same way.
    pub rear_lit: Option<Arc<RearLitPrint>>,
}

impl Outcome {
    /// Plans `job`, telling `watch` each stage, and prepares its pictures
    /// and report. This is the work that runs off the screen's thread. It
    /// ends with [`Error::Stopped`] when `watch` answers no.
    pub fn plan(job: &Job, watch: Watch) -> Result<Self, Error> {
        let printed = Printed::plan(job, watch)?;
        let summary = printed.summary(job);
        let (planned, rear_lit) = match printed {
            Printed::Usual(planned) => (Some(planned), None),
            Printed::RearLit(print) => (None, Some(print)),
        };
        Ok(Self { summary, set: job.set.clone(), seconds: 0.0, planned, rear_lit })
    }

    /// The plan itself, where this host keeps it.
    pub fn printed(&self) -> Option<Printed> {
        match (&self.planned, &self.rear_lit) {
            (Some(planned), _) => Some(Printed::Usual(planned.clone())),
            (None, Some(print)) => Some(Printed::RearLit(print.clone())),
            (None, None) => None,
        }
    }
}

/// How a planning run ended, as the screen hears of it.
pub fn ended(ticket: u64, result: Result<Outcome, Error>) -> Event {
    match result {
        Ok(outcome) => Event::Planned { ticket, result: Ok(Box::new(outcome)) },
        Err(Error::Stopped) => Event::Stopped { ticket },
        Err(e) => Event::Planned { ticket, result: Err(e.to_string()) },
    }
}

/// A project read from an exported print, with its photo, where the file
/// holds it or it was found beside the file, decoded, and a picture of it
/// small enough to show.
pub struct Opened {
    pub project: Project,
    pub photo: Option<(Arc<LinearImage>, ColorImage)>,
}

/// What a file handed over as a photo holds: the photo, or, for a 3MF
/// exported from here, the project of the print in it. Any other 3MF is
/// refused with why. Pictures a project names and does not hold are looked
/// for in the folder `beside` it, where the host can look there.
pub fn opened(path: PathBuf, bytes: Vec<u8>, beside: Option<&std::path::Path>) -> anyhow::Result<Event> {
    use anyhow::Context;
    if photogen_io::project::is_3mf(&bytes) {
        let mut project = Project::from_3mf(&bytes).with_context(|| format!("opening {}", path.display()))?;
        if let Some(folder) = beside {
            project.find_in(folder);
        }
        let photo = match project.photo.here() {
            Some(photo) => {
                let image = photo.image().with_context(|| format!("reading the photo of {}", path.display()))?;
                Some((crate::pictures::preview(&image), image))
            }
            None => None,
        };
        let opened = Opened { photo: photo.map(|(preview, image)| (Arc::new(image), preview)), project };
        return Ok(Event::Project { path, opened: Box::new(opened) });
    }
    let image = photogen_io::image_from_bytes(&bytes).with_context(|| format!("reading image {}", path.display()))?;
    Ok(Event::Image { path, preview: crate::pictures::preview(&image), image: Arc::new(image), source: Some(Arc::new(bytes)) })
}

/// A plan to make ready for the slicer.
pub struct ExportRequest {
    /// The ticket the plan was made with.
    pub ticket: u64,
    /// The plan, where the screen's host keeps it; otherwise the host finds
    /// it by its ticket.
    pub planned: Option<Printed>,
    /// The filaments it was planned with.
    pub set: Vec<Filament>,
    /// The print's name inside the 3MF.
    pub title: String,
    /// With the frame that makes a photo of the print readable.
    pub framed: bool,
    /// What the plan was made from, to keep in the file with the model.
    pub project: Option<Arc<Project>>,
    /// Whether the file keeps the project's pictures (the photo, the depth
    /// map and the shading map) or only names them.
    pub pictures: bool,
}

impl ExportRequest {
    /// The exported 3MF with the request's project kept in it, if it has
    /// one.
    pub fn with_project(&self, threemf: Vec<u8>) -> Result<Vec<u8>, String> {
        match &self.project {
            Some(project) => project.add_to(&threemf, self.pictures).map_err(|e| format!("{e:#}")),
            None => Ok(threemf),
        }
    }
}

/// What an export left behind, for telling the user how to slice it.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportReport {
    pub path: PathBuf,
    /// Width and depth of what is printed, and its height, in mm: a frame
    /// included, and for a cutout only the subject and its border.
    pub size_mm: [f64; 3],
    pub megabytes: f64,
    /// The picture of the print and its description, written beside the
    /// 3MF where there is somewhere to write them.
    pub preview: Option<PathBuf>,
    pub description: Option<PathBuf>,
    /// Whether the 3MF holds the project it was planned from, to be opened
    /// here again.
    pub project: bool,
    /// For a print that pauses for filaments to be changed, the sheet the
    /// person printing it follows (`Sheet::text`), and where it was written.
    pub sheet: Option<(String, PathBuf)>,
}

/// Which file a dialog is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Depth,
    /// A subject mask, for a cutout.
    Mask,
    /// A shading map, for lifting shadows.
    Shading,
    Library,
    /// A library to bring into the user's own.
    ImportLibrary,
    /// A library to choose filaments from in the set-up guide.
    ChooseFrom,
    Calibration,
    Settings,
    /// Objects on levels: a levels file, or one object's mask.
    Levels,
}

/// Levels to write: every one as a levels file, or one level's mask as a
/// PNG, the form `simulate --level` reads.
#[derive(Clone, Debug, PartialEq)]
pub enum LevelsOut {
    File(Vec<SavedLevel>),
    Mask(SubjectMask),
}

pub enum Event {
    /// The user picked a file of this kind.
    Picked(FileKind, PathBuf),
    /// An image, with a picture of it small enough to show, and the bytes
    /// of the file it was read from, where they are at hand: an exported
    /// print keeps them as its photo.
    Image { path: PathBuf, image: Arc<LinearImage>, preview: ColorImage, source: Option<Arc<Vec<u8>>> },
    /// A print exported from here, opened again: the 3MF at `path` held
    /// its project.
    Project { path: PathBuf, opened: Box<Opened> },
    Depth { path: PathBuf, depth: DepthMap },
    Mask { path: PathBuf, mask: SubjectMask },
    /// A picture of the light on the scene, for lifting shadows.
    Shading { path: PathBuf, shading: LinearImage },
    /// A library, with its calibration laid over it, and the file it came from.
    Library { library: Library, unmatched: Vec<String>, file: LibraryFile },
    /// There is no library to read: the user has made none, and there is
    /// no HueForge library to fall back on.
    NoLibrary,
    /// The library or its calibration could not be read.
    LibraryFailed(String),
    /// A library was written to this file, or why it was not.
    LibrarySaved(Result<PathBuf, String>),
    /// The user's own library was made, or why not.
    LibraryStarted(Result<Started, String>),
    /// A library file read to choose filaments from, as it is, or why it
    /// could not be read.
    LibraryRead { path: PathBuf, result: Result<Library, String> },
    /// Filaments were brought into the library at this file, or why not.
    LibraryImported(Result<(Imported, PathBuf), String>),
    /// The ranking started with `ticket`, and how long it took in seconds.
    Suggested { ticket: u64, result: Result<Vec<Suggested>, String>, seconds: f64 },
    /// The model run started with `ticket` has reached `step`.
    MapStep { ticket: u64, step: Step },
    /// The model run started with `ticket` made its map, with how long it
    /// took in seconds, or could not.
    MapMade { ticket: u64, result: Result<(Made, f64), String> },
    /// The model run started with `ticket` was stopped, as asked.
    MapStopped { ticket: u64 },
    /// A made map was written to this file, or why it was not.
    MapSaved { kind: MapKind, result: Result<PathBuf, String> },
    /// Seeing the photo for picking, started with `ticket`, has reached `step`.
    PickStep { ticket: u64, step: Step },
    /// The photo was seen for picking, in this many seconds (none if it had
    /// been seen already), or could not be.
    PickSeen { ticket: u64, result: Result<f64, String> },
    /// Seeing the photo for picking was stopped, as asked.
    PickStopped { ticket: u64 },
    /// The click model's answer to request `request` on the photo seen
    /// under `ticket`, with how long it took in seconds, or why there is none.
    PickAnswered { ticket: u64, request: u64, result: Result<(Answer, f64), String> },
    /// A picked guess at the whole image's size, as its PNG would read, or
    /// why it could not be made.
    PickMade { ticket: u64, result: Result<SubjectMask, String> },
    Settings(Box<Settings>),
    /// Levels read from a file, bottom first.
    Levels { path: PathBuf, levels: Vec<SavedLevel> },
    /// Levels, or one level's mask, were written to this file, or why not.
    LevelsSaved(Result<PathBuf, String>),
    /// The plan started with `ticket` has reached `stage`.
    Stage { ticket: u64, stage: Stage },
    Planned { ticket: u64, result: Result<Box<Outcome>, String> },
    /// The plan started with `ticket` was stopped, as asked, and has no result.
    Stopped { ticket: u64 },
    Exported(Result<ExportReport, String>),
    /// Something asked for could not be done.
    Failed(String),
    /// A message with nothing else to do, such as a file written.
    Note(String),
    /// News of the TD1S meter.
    Meter(MeterNews),
}

/// The user's first library, made.
#[derive(Clone, Debug, PartialEq)]
pub struct Started {
    /// The library made.
    pub library: PathBuf,
    /// Its calibration: the project's measured optics, or one that was there.
    pub calibration: PathBuf,
    /// Whether the calibration was written now.
    pub calibration_written: bool,
}

/// What the host hears of the TD1S meter while it listens for it.
#[derive(Clone, Debug, PartialEq)]
pub enum MeterNews {
    /// Where the meter is, if it was found among the ports listed, and
    /// every port there is. Said again only when it changes.
    Looked(Found),
    /// Listening to the meter on this port.
    Listening(String),
    /// The port could not be opened, or stopped answering; the host tries
    /// again shortly.
    Lost { port: String, why: String },
    /// A reading, stamped with when it came.
    Reading(MeterReading),
    /// A line shaped like a reading that did not read, and why.
    Unreadable { line: String, why: String },
}

pub trait Host {
    /// Asks the user for a file to open; answered with [`Event::Picked`].
    fn pick(&mut self, kind: FileKind);
    /// Opens an image dropped on the window.
    fn open_dropped(&mut self, file: egui::DroppedFileHandle);
    fn load_image(&mut self, path: PathBuf);
    fn load_depth(&mut self, path: PathBuf);
    fn load_mask(&mut self, path: PathBuf);
    fn load_shading(&mut self, path: PathBuf);
    /// Reads a library, the user's own or failing that HueForge's when `library` is `None`, with a
    /// calibration laid over it.
    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>);
    fn load_settings(&mut self, path: PathBuf);
    /// Asks where to save settings and saves them there.
    fn save_settings(&mut self, settings: &Settings);
    /// The calibration to use when none is named, if there is one.
    fn default_calibration(&self) -> Option<PathBuf>;
    /// Plans off the screen's thread, reporting each stage it reaches and
    /// then how it ended.
    fn plan(&mut self, job: Job);
    /// Asks the plan started with `ticket` to stop at its next stage; it
    /// then ends with [`Event::Stopped`], or with its result if it finished
    /// first.
    fn stop(&mut self, ticket: u64);
    /// Exports the print to `path`, asking the user where when it is `None`.
    fn export(&mut self, request: ExportRequest, path: Option<PathBuf>);
    /// Where the user's own library is kept, whether or not it is made yet.
    fn own_library_path(&self) -> Option<PathBuf>;
    /// HueForge's own library, when HueForge is installed.
    fn hueforge_library_path(&self) -> Option<PathBuf>;
    /// Writes `library` as one of photogen's own files; a file there that
    /// is not one of photogen's is refused. Answered with
    /// [`Event::LibrarySaved`].
    fn save_library(&mut self, library: Library, path: PathBuf);
    /// Brings the filaments of the library at `from` that the one at
    /// `into` lacks into it, all of them or only the owned, making `into`
    /// if it is not there. Answered with [`Event::LibraryImported`].
    fn import_library(&mut self, from: PathBuf, into: PathBuf, owned_only: bool);
    /// Makes `library` the user's own at `into`, with the project's
    /// measured optics beside it unless a calibration is there
    /// ([`photogen_io::start::start_library`]); a library already at `into`
    /// is never replaced. Answered with [`Event::LibraryStarted`].
    fn start_library(&mut self, library: Library, into: PathBuf);
    /// Reads the library at `path`, HueForge's or photogen's, as it is, with
    /// no calibration: answered with [`Event::LibraryRead`].
    fn read_library_file(&mut self, path: PathBuf);
    /// Writes a copy of `library` as one of photogen's own files where the
    /// user says: a download in a browser.
    fn export_library(&mut self, library: Library);
    /// Why the models `model_use` needs cannot run here, or none if they
    /// can: on the desktop all can; in a browser the subject model needs
    /// more memory than a page is given.
    fn why_no_model(&self, model_use: ModelUse) -> Option<String>;
    /// Whether a model file downloaded by hand can be handed over here, by
    /// [`Host::take_model_file`]: in a browser, which keeps its own copy.
    /// On the desktop the file is saved where the fetch window says.
    fn takes_model_files(&self) -> bool {
        false
    }
    /// Asks the user for a downloaded copy of `model`'s file, checks it and
    /// keeps it, so that it need not be fetched: answered with
    /// [`Event::Note`] or [`Event::Failed`], and [`Host::model_state`]
    /// saying it is cached.
    fn take_model_file(&mut self, _model: &'static ModelFile) {}
    /// A remark on how the models run here, for the hover of the buttons
    /// that run them: in a browser, on how many threads, and why on one.
    fn model_note(&self) -> Option<String> {
        None
    }
    /// Ranks filament sets off the screen's thread; answered with
    /// [`Event::Suggested`].
    fn suggest(&mut self, job: SuggestJob);
    /// Whether the model file `model` is on this machine, and where it is
    /// kept.
    fn model_state(&self, model: &'static ModelFile) -> ModelState;
    /// Makes a map with a model off the screen's thread, fetching the model
    /// first if it is not on this machine: answered with
    /// [`Event::MapStep`]s, then [`Event::MapMade`] or [`Event::MapStopped`].
    fn make_map(&mut self, job: MapJob);
    /// Asks the model run started with `ticket` to stop.
    fn stop_map(&mut self, ticket: u64);
    /// Asks where to save a made map, as `name` by default, and saves it
    /// there as a PNG; answered with [`Event::MapSaved`].
    fn save_map(&mut self, map: Made, name: String);
    /// Has the click model see the photo within the crop, off the screen's
    /// thread, fetching the model first if it is not on this machine:
    /// answered with [`Event::PickStep`]s, then [`Event::PickSeen`] or
    /// [`Event::PickStopped`]. A photo and crop seen last time are not seen
    /// again.
    fn see_for_picking(&mut self, job: PickJob);
    /// Asks the seeing started with `ticket` to stop.
    fn stop_seeing(&mut self, ticket: u64);
    /// Answers `clicks`, shares of the part seen, on the photo seen under
    /// `ticket`, off the screen's thread: [`Event::PickAnswered`]. `before`
    /// is the mask the model starts from: the guess in use of its answer
    /// to the clicks before the last, as the model gave it.
    fn answer_clicks(&mut self, ticket: u64, request: u64, clicks: Vec<Click>, before: Option<Vec<f32>>);
    /// Brings a picked guess to the photo's size and places it in the whole
    /// image, off the screen's thread: [`Event::PickMade`].
    fn make_picked(&mut self, pick: UsePick);
    /// Reads a levels file, or one mask as a level: [`Event::Levels`].
    fn load_levels(&mut self, path: PathBuf);
    /// Asks where to write `levels`, as `name` by default, and writes them
    /// there: [`Event::LevelsSaved`]. In a browser, a download.
    fn save_levels(&mut self, levels: LevelsOut, name: String);
    /// Whether a TD1S meter can be read here: on the desktop, not (yet) in
    /// a browser.
    fn can_read_meter(&self) -> bool;
    /// Listens for the TD1S off the screen's thread, on `port` or on the
    /// port found by its USB ids, until [`Host::stop_meter`]: answered with
    /// [`Event::Meter`]s. A second call listens again, on the port it names.
    fn watch_meter(&mut self, port: Option<String>);
    /// Stops listening for the meter, letting its port go.
    fn stop_meter(&mut self);
    /// Whether the user must choose the meter here before it is read: in a
    /// browser, from the browser's own list of ports, the first time.
    fn meter_chosen_by_hand(&self) -> bool {
        false
    }
    /// Asks the user to choose the meter, where [`Host::meter_chosen_by_hand`];
    /// answered as [`Host::watch_meter`] is.
    fn choose_meter(&mut self) {}
    /// Why the meter cannot be read here, where [`Host::can_read_meter`] is false.
    fn why_no_meter(&self) -> String {
        "Reading the TD1S is not available here; the desktop app and `photogen library read` can read it.".into()
    }
    /// Answers that have arrived since the last call.
    fn poll(&mut self) -> Vec<Event>;
    /// A standing remark on how planning runs here, for the status line,
    /// when it is not as the user would expect.
    fn planning_note(&self) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::pictures::tests::{filaments, image};

    fn job() -> Job {
        Job {
            ticket: 3,
            image: Arc::new(image(60, 45)),
            maps: Arc::new(Maps::default()),
            set: filaments(),
            settings: Settings { width_mm: 16.0, ..Settings::default() },
        }
    }

    #[test]
    fn a_run_reports_its_stages_and_ends_with_a_plan() {
        let stages = RefCell::new(Vec::new());
        let watch = |stage: Stage| {
            stages.borrow_mut().push(stage);
            true
        };
        let result = Outcome::plan(&job(), &watch);
        let stages = stages.into_inner();
        assert_eq!(stages.first(), Some(&Stage::Sizing));
        assert!(stages.contains(&Stage::Stacks) && stages.contains(&Stage::Measuring));
        assert!(matches!(ended(3, result), Event::Planned { ticket: 3, result: Ok(_) }));
    }

    #[test]
    fn a_run_told_to_stop_ends_stopped_not_failed() {
        // Stopped at the third stage it reaches.
        let seen = RefCell::new(0);
        let watch = |_: Stage| {
            *seen.borrow_mut() += 1;
            *seen.borrow() < 3
        };
        let result = Outcome::plan(&job(), &watch);
        assert!(matches!(result, Err(Error::Stopped)));
        assert!(matches!(ended(3, result), Event::Stopped { ticket: 3 }));
        // A plan that cannot be made is an error to show.
        let bad = Job { settings: Settings { base: 9, ..Settings::default() }, ..job() };
        let failed = ended(4, Outcome::plan(&bad, &|_| true));
        assert!(matches!(failed, Event::Planned { ticket: 4, result: Err(_) }));
    }
}
