//! The desktop's answers to the screen's requests: file dialogs, files read
//! and written through `photogen-io`, and threads for the slow work. This
//! is the only part of the app that touches the operating system.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use eframe::egui;
use photogen_core::job::Settings;
use photogen_core::printer::Printer;
use photogen_core::watch::Stage;

use crate::host::{Event, ExportReport, ExportRequest, FileKind, Host, Job, Outcome, ended};
use crate::pictures::printed_extent;

const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub struct Native {
    printer: Printer,
    /// Wakes the screen when an answer arrives.
    ctx: egui::Context,
    send: Sender<Event>,
    receive: Receiver<Event>,
    /// The plan last started, and the flag that stops it.
    planning: Option<(u64, Arc<AtomicBool>)>,
}

impl Native {
    pub fn new(ctx: egui::Context, printer: Printer) -> Self {
        let (send, receive) = channel();
        Self { printer, ctx, send, receive, planning: None }
    }

    /// Runs `work` on its own thread and delivers its answer.
    fn spawn(&self, work: impl FnOnce() -> Event + Send + 'static) {
        let (send, ctx) = (self.send.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // The screen may have closed meanwhile; then nobody is waiting.
            let _ = send.send(work());
            ctx.request_repaint();
        });
    }
}

fn failed(error: anyhow::Error) -> Event {
    Event::Failed(format!("{error:#}"))
}

/// Writes the 3MF at `path` and the print's description and preview beside
/// it, as `photogen simulate --export` does.
pub fn export(request: &ExportRequest, path: PathBuf) -> anyhow::Result<ExportReport> {
    let exported = request.planned.export(&request.set, &request.title, request.framed)?;
    let (preview, description) = photogen_io::write_export(&exported, &path)?;
    let volume = &exported.volume;
    let [width, depth] = printed_extent(volume);
    Ok(ExportReport {
        size_mm: [width as f64 * volume.pixel_mm, depth as f64 * volume.pixel_mm, volume.thickness_mm()],
        megabytes: exported.threemf.len() as f64 / 1e6,
        path,
        preview,
        description,
    })
}

/// Reads a settings file. Fields it leaves out take their defaults.
pub fn read_settings(path: &Path) -> anyhow::Result<Settings> {
    use anyhow::Context;
    let json = std::fs::read_to_string(path).with_context(|| format!("reading settings {}", path.display()))?;
    serde_json::from_str(&json).with_context(|| format!("reading settings {}", path.display()))
}

impl Host for Native {
    fn pick(&mut self, kind: FileKind) {
        let dialog = rfd::FileDialog::new();
        let dialog = match kind {
            FileKind::Image => dialog.set_title("Open an image").add_filter("Pictures", PICTURES),
            FileKind::Depth => dialog.set_title("Open a depth map").add_filter("Pictures", PICTURES),
            FileKind::Mask => dialog.set_title("Open a subject mask").add_filter("Pictures", PICTURES),
            FileKind::Library => dialog.set_title("Open a HueForge filament library").add_filter("JSON", &["json"]),
            FileKind::Calibration => dialog.set_title("Open a calibration").add_filter("JSON", &["json"]),
            FileKind::Settings => dialog.set_title("Load settings").add_filter("JSON", &["json"]),
        };
        if let Some(path) = dialog.pick_file() {
            let _ = self.send.send(Event::Picked(kind, path));
        }
    }

    fn load_image(&mut self, path: PathBuf) {
        self.spawn(move || match photogen_io::load_image(&path) {
            Ok(image) => Event::Image { path, preview: crate::pictures::preview(&image), image: Arc::new(image) },
            Err(e) => failed(e),
        });
    }

    fn load_depth(&mut self, path: PathBuf) {
        self.spawn(move || match photogen_io::load_depth(&path) {
            Ok(depth) => Event::Depth { path, depth },
            Err(e) => failed(e),
        });
    }

    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
        self.spawn(move || match photogen_io::load_library(library.as_deref(), calibration.as_deref()) {
            Ok((library, unmatched)) => Event::Library { library, unmatched },
            Err(e) => Event::LibraryFailed(format!("{e:#}")),
        });
    }

    fn load_settings(&mut self, path: PathBuf) {
        let event = match read_settings(&path) {
            Ok(settings) => Event::Settings(Box::new(settings)),
            Err(e) => failed(e),
        };
        let _ = self.send.send(event);
    }

    fn save_settings(&mut self, settings: &Settings) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save settings")
            .add_filter("JSON", &["json"])
            .set_file_name("settings.json")
            .save_file()
        else {
            return;
        };
        let json = serde_json::to_string_pretty(settings).expect("settings are plain data");
        let event = match std::fs::write(&path, json) {
            Ok(()) => Event::Note(format!("Saved settings to {}", path.display())),
            Err(e) => Event::Failed(format!("writing {}: {e}", path.display())),
        };
        let _ = self.send.send(event);
    }

    fn default_calibration(&self) -> Option<PathBuf> {
        let path = PathBuf::from("calibration.json");
        path.is_file().then(|| std::path::absolute(&path).unwrap_or(path))
    }

    fn plan(&mut self, job: Job) {
        let printer = self.printer;
        let stop = Arc::new(AtomicBool::new(false));
        self.planning = Some((job.ticket, stop.clone()));
        let (send, ctx) = (self.send.clone(), self.ctx.clone());
        self.spawn(move || {
            let started = Instant::now();
            // The core may report a long stage more than once; the screen
            // hears of each stage once.
            let last = Cell::new(None);
            let watch = |stage: Stage| {
                if last.replace(Some(stage)) != Some(stage) {
                    let _ = send.send(Event::Stage { ticket: job.ticket, stage });
                    ctx.request_repaint();
                }
                !stop.load(Ordering::Relaxed)
            };
            let result = Outcome::plan(&job, &printer, &watch).map(|mut outcome| {
                outcome.seconds = started.elapsed().as_secs_f64();
                outcome
            });
            ended(job.ticket, result)
        });
    }

    fn stop(&mut self, ticket: u64) {
        if let Some((running, stop)) = &self.planning
            && *running == ticket
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn load_mask(&mut self, path: PathBuf) {
        self.spawn(move || match photogen_io::load_mask(&path) {
            Ok(mask) => Event::Mask { path, mask },
            Err(e) => failed(e),
        });
    }

    fn export(&mut self, request: ExportRequest, path: Option<PathBuf>) {
        let path = path.or_else(|| {
            rfd::FileDialog::new()
                .set_title("Export the print for the slicer")
                .add_filter("3MF", &["3mf"])
                .set_file_name(format!("{}.3mf", request.title))
                .save_file()
        });
        let Some(path) = path else {
            return;
        };
        self.spawn(move || Event::Exported(export(&request, path).map_err(|e| format!("{e:#}"))));
    }

    fn poll(&mut self) -> Vec<Event> {
        self.receive.try_iter().collect()
    }
}
