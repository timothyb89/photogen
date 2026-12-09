//! What the screen asks of the machine it runs on: files, dialogs and
//! planning off the screen's thread. The screen talks only to [`Host`], so
//! that a browser build can answer the same requests its own way. Every
//! request is answered later, as an [`Event`] from [`Host::poll`].

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::ColorImage;
use photogen_core::filament::{Filament, Library};
use photogen_core::job::{Maps, Planned, Settings};
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;

use crate::pictures::Pictures;
use crate::report::Report;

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

/// A finished plan with what the screen shows of it.
pub struct Outcome {
    pub planned: Arc<Planned>,
    pub pictures: Pictures,
    pub report: Report,
    /// The filaments it was planned with.
    pub set: Vec<Filament>,
    pub seconds: f64,
}

impl Outcome {
    /// Plans `job` and prepares its pictures and report. This is the work
    /// that runs off the screen's thread.
    pub fn plan(job: &Job, printer: &photogen_core::printer::Printer) -> Result<Self, String> {
        let planned = photogen_core::job::run(&job.image, &job.maps, &job.set, printer, &job.settings)
            .map_err(|e| e.to_string())?;
        let pictures = Pictures::of(&planned);
        let report = Report::of(&planned, &job.set, &job.settings.cover);
        Ok(Self { planned: Arc::new(planned), pictures, report, set: job.set.clone(), seconds: 0.0 })
    }
}

/// A plan to make ready for the slicer.
pub struct ExportRequest {
    pub planned: Arc<Planned>,
    /// The filaments it was planned with.
    pub set: Vec<Filament>,
    /// The print's name inside the 3MF.
    pub title: String,
    /// With the frame that makes a photo of the print readable.
    pub framed: bool,
}

/// What an export left behind, for telling the user how to slice it.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportReport {
    pub path: PathBuf,
    /// Width, depth and height of the print in mm, frame included.
    pub size_mm: [f64; 3],
    pub megabytes: f64,
    pub preview: PathBuf,
    pub description: PathBuf,
}

/// Which file a dialog is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Depth,
    Library,
    Calibration,
    Settings,
}

pub enum Event {
    /// The user picked a file of this kind.
    Picked(FileKind, PathBuf),
    /// An image, with a picture of it small enough to show.
    Image { path: PathBuf, image: Arc<LinearImage>, preview: ColorImage },
    Depth { path: PathBuf, depth: DepthMap },
    Library { library: Library, unmatched: Vec<String> },
    /// The library or its calibration could not be read.
    LibraryFailed(String),
    Settings(Box<Settings>),
    Planned { ticket: u64, result: Result<Box<Outcome>, String> },
    Exported(Result<ExportReport, String>),
    /// Something asked for could not be done.
    Failed(String),
    /// A message with nothing else to do, such as a file written.
    Note(String),
}

pub trait Host {
    /// Asks the user for a file to open; answered with [`Event::Picked`].
    fn pick(&mut self, kind: FileKind);
    fn load_image(&mut self, path: PathBuf);
    fn load_depth(&mut self, path: PathBuf);
    /// Reads a library, HueForge's own when `library` is `None`, with a
    /// calibration laid over it.
    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>);
    fn load_settings(&mut self, path: PathBuf);
    /// Asks where to save settings and saves them there.
    fn save_settings(&mut self, settings: &Settings);
    /// The calibration to use when none is named, if there is one.
    fn default_calibration(&self) -> Option<PathBuf>;
    /// Plans off the screen's thread.
    fn plan(&mut self, job: Job);
    /// Exports the print to `path`, asking the user where when it is `None`.
    fn export(&mut self, request: ExportRequest, path: Option<PathBuf>);
    /// Answers that have arrived since the last call.
    fn poll(&mut self) -> Vec<Event>;
}
