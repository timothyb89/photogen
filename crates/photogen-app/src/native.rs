//! The desktop's answers to the screen's requests: file dialogs, files read
//! and written through `photogen-io`, and threads for the slow work. This
//! is the only part of the app that touches the operating system.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui;
use photogen_core::filament::Library;
use photogen_core::job::Settings;
use photogen_core::printer::Printer;
use photogen_core::watch::Stage;
use photogen_models::Step;

use crate::host::{Event, ExportReport, ExportRequest, FileKind, Host, Job, LibraryFile, Outcome, ended};
use crate::maps::{self, Made, MapJob, MapKind, ModelState};
use crate::pictures::printed_extent;
use crate::suggestions::SuggestJob;

const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp"];

pub struct Native {
    printer: Printer,
    /// Wakes the screen when an answer arrives.
    ctx: egui::Context,
    send: Sender<Event>,
    receive: Receiver<Event>,
    /// The plan last started, and the flag that stops it.
    planning: Option<(u64, Arc<AtomicBool>)>,
    /// The model run last started, and the flag that stops it.
    making: Option<(u64, Arc<AtomicBool>)>,
    subject: Arc<KeptSubject>,
}

impl Native {
    pub fn new(ctx: egui::Context, printer: Printer) -> Self {
        let (send, receive) = channel();
        Self { printer, ctx, send, receive, planning: None, making: None, subject: Arc::default() }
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
    let planned = request.planned.as_ref().ok_or_else(|| anyhow::anyhow!("the plan is no longer at hand; plan again"))?;
    let exported = planned.export(&request.set, &request.title, request.framed)?;
    let (preview, description) = photogen_io::write_export(&exported, &path)?;
    let volume = &exported.volume;
    let [width, depth] = printed_extent(volume);
    Ok(ExportReport {
        size_mm: [width as f64 * volume.pixel_mm, depth as f64 * volume.pixel_mm, volume.thickness_mm()],
        megabytes: exported.threemf.len() as f64 / 1e6,
        path,
        preview: Some(preview),
        description: Some(description),
    })
}

/// The subject model, once read, kept for the next mask: finding the
/// subject again (after a new crop, say) then takes 15 s instead of 23 for
/// about 0.3 GB held (docs/findings.md, 2026-12-09). The depth model is read
/// for each map; it takes seconds, and is prepared for each photo's shape.
pub type KeptSubject = Mutex<Option<Arc<photogen_models::Subject>>>;

/// Makes the map `job` asks for: fetches the model if it is not on this
/// machine, and runs it. The subject is looked for within the crop and
/// placed back in the whole image. The map comes back as its PNG would
/// read, so that planning with it gives the plan its saved file gives.
pub fn make(job: &MapJob, kept: &KeptSubject, watch: photogen_models::Watch) -> Result<Made, photogen_models::Error> {
    let path = photogen_models::fetch::ensure(job.kind.model(), &photogen_models::fetch::models_dir()?, watch)?;
    let image = &*job.image;
    Ok(match job.kind {
        MapKind::Depth => Made::Depth(photogen_io::depth_as_saved(&photogen_models::depth(image, &path, watch)?)),
        MapKind::Subject => {
            let loaded = kept.lock().expect("a run panicked").clone();
            let model = match loaded {
                Some(model) => model,
                None => {
                    let model = Arc::new(photogen_models::Subject::load(&path, watch)?);
                    *kept.lock().expect("a run panicked") = Some(model.clone());
                    model
                }
            };
            let rect = maps::subject_rect(image, job.crop).map_err(photogen_models::Error::Model)?;
            let mask = match rect {
                Some(rect) => maps::placed(&model.find(&image.crop(rect), watch)?, rect, image.width, image.height),
                None => model.find(image, watch)?,
            };
            Made::Mask(photogen_io::mask_as_saved(&mask))
        }
    })
}

pub use photogen_io::read_settings;

impl Host for Native {
    fn pick(&mut self, kind: FileKind) {
        let dialog = rfd::FileDialog::new();
        let dialog = match kind {
            FileKind::Image => dialog.set_title("Open an image").add_filter("Pictures", PICTURES),
            FileKind::Depth => dialog.set_title("Open a depth map").add_filter("Pictures", PICTURES),
            FileKind::Mask => dialog.set_title("Open a subject mask").add_filter("Pictures", PICTURES),
            FileKind::Library => dialog.set_title("Open a filament library").add_filter("JSON", &["json"]),
            FileKind::ImportLibrary => {
                dialog.set_title("Bring filaments in from a library: HueForge's or photogen's").add_filter("JSON", &["json"])
            }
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
        self.spawn(move || {
            // With none named, the user's own, or HueForge's; with neither,
            // there is nothing yet, which is not a failure.
            let path = match library.map_or_else(photogen_io::default_library_path, Ok) {
                Ok(path) => path,
                Err(_) => return Event::NoLibrary,
            };
            match photogen_io::load_library_file(Some(&path), calibration.as_deref()) {
                Ok(loaded) => Event::Library {
                    library: loaded.library,
                    unmatched: loaded.unmatched,
                    file: if loaded.own { LibraryFile::Own(loaded.path) } else { LibraryFile::Other(loaded.path) },
                },
                Err(e) => Event::LibraryFailed(format!("{e:#}")),
            }
        });
    }

    fn own_library_path(&self) -> Option<PathBuf> {
        photogen_io::own_library_path().ok()
    }

    fn hueforge_library_path(&self) -> Option<PathBuf> {
        photogen_io::hueforge_library_path().ok().filter(|path| path.is_file())
    }

    fn save_library(&mut self, library: Library, path: PathBuf) {
        self.spawn(move || {
            Event::LibrarySaved(photogen_io::save_library(&library, &path).map(|()| path).map_err(|e| format!("{e:#}")))
        });
    }

    fn import_library(&mut self, from: PathBuf, into: PathBuf, owned_only: bool) {
        self.spawn(move || {
            Event::LibraryImported(
                photogen_io::import_library(&from, &into, owned_only).map(|done| (done, into)).map_err(|e| format!("{e:#}")),
            )
        });
    }

    fn open_dropped(&mut self, file: egui::DroppedFileHandle) {
        let path = file.path().to_path_buf();
        if !path.as_os_str().is_empty() {
            self.load_image(path);
        }
    }

    fn export_library(&mut self, library: Library) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Write a copy of the filament library")
            .add_filter("JSON", &["json"])
            .set_file_name("photogen-library.json")
            .save_file()
        else {
            return;
        };
        self.spawn(move || match photogen_io::save_library(&library, &path) {
            Ok(()) => Event::Note(format!("Wrote the library to {}", path.display())),
            Err(e) => failed(e),
        });
    }

    fn can_run_models(&self) -> bool {
        true
    }

    fn model_state(&self, kind: MapKind) -> ModelState {
        let model = kind.model();
        let path = photogen_models::fetch::models_dir().ok().map(|dir| photogen_models::fetch::model_path(model, &dir));
        // Its size is checked here, its digest when it is used.
        let cached = path.as_ref().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == model.size));
        ModelState { model, path, cached }
    }

    fn make_map(&mut self, job: MapJob) {
        let stop = Arc::new(AtomicBool::new(false));
        self.making = Some((job.ticket, stop.clone()));
        let (send, ctx, kept) = (self.send.clone(), self.ctx.clone(), self.subject.clone());
        self.spawn(move || {
            let started = Instant::now();
            // A model reports after every one of its operations; the screen
            // hears of a step only when what it shows would change.
            let last = Mutex::new(None::<Step>);
            let watch = |step: Step| {
                let mut last = last.lock().expect("a step was reported mid-panic");
                if !last.is_some_and(|seen| maps::same_on_screen(seen, step)) {
                    *last = Some(step);
                    let _ = send.send(Event::MapStep { ticket: job.ticket, step });
                    ctx.request_repaint();
                }
                !stop.load(Ordering::Relaxed)
            };
            match make(&job, &kept, &watch) {
                Ok(made) => Event::MapMade { ticket: job.ticket, result: Ok((made, started.elapsed().as_secs_f64())) },
                Err(photogen_models::Error::Stopped) => Event::MapStopped { ticket: job.ticket },
                Err(e) => Event::MapMade { ticket: job.ticket, result: Err(e.to_string()) },
            }
        });
    }

    fn stop_map(&mut self, ticket: u64) {
        if let Some((running, stop)) = &self.making
            && *running == ticket
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn save_map(&mut self, map: Made, name: String) {
        let kind = match map {
            Made::Depth(_) => MapKind::Depth,
            Made::Mask(_) => MapKind::Subject,
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title(format!("Save the {}", kind.noun()))
            .add_filter("PNG", &["png"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        self.spawn(move || {
            let saved = match &map {
                Made::Depth(depth) => photogen_io::save_depth(depth, &path),
                Made::Mask(mask) => photogen_io::save_mask(mask, &path),
            };
            Event::MapSaved { kind, result: saved.map(|()| path).map_err(|e| format!("{e:#}")) }
        });
    }

    fn suggest(&mut self, job: SuggestJob) {
        self.spawn(move || {
            let started = Instant::now();
            let result = job.run();
            Event::Suggested { ticket: job.ticket, result, seconds: started.elapsed().as_secs_f64() }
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
