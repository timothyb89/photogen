//! The desktop's answers to the screen's requests: file dialogs, files read
//! and written through `photogen-io`, and threads for the slow work. This
//! is the only part of the app that touches the operating system.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use eframe::egui;
use photogen_td1s::{Heard, Meter};
use photogen_core::cutout::SubjectMask;
use photogen_core::filament::Library;
use photogen_core::job::Settings;
use photogen_core::raster::LinearImage;
use photogen_core::watch::Stage;
use photogen_models::{Answer, Click, ModelFile, OBJECT_DECODER, OBJECT_ENCODER, Step};

use crate::host::{Event, ExportReport, ExportRequest, FileKind, Host, Job, LevelsOut, LibraryFile, MeterNews, Outcome, Printed, Started, ended};
use crate::maps::{self, Made, MapJob, MapKind, ModelState, ModelUse};
use crate::pick::{PickJob, UsePick};
use crate::pictures::printed_extent;
use crate::suggestions::SuggestJob;

const PICTURES: &[&str] = &["jpg", "jpeg", "png", "webp"];

/// Samples a pixel the window is drawn with: four, which every graphics
/// card wgpu drives offers, so that the 3D view's edges are smoothed. egui
/// blends the edges of everything else it draws itself; the 3D view's
/// triangles it leaves sharp.
pub const MULTISAMPLING: u16 = 4;

pub struct Native {
    /// Wakes the screen when an answer arrives.
    ctx: egui::Context,
    send: Sender<Event>,
    receive: Receiver<Event>,
    /// The plan last started, and the flag that stops it.
    planning: Option<(u64, Arc<AtomicBool>)>,
    /// The model run last started, and the flag that stops it.
    making: Option<(u64, Arc<AtomicBool>)>,
    subject: Arc<KeptSubject>,
    /// The photo being seen for picking, and the flag that stops it.
    seeing: Option<(u64, Arc<AtomicBool>)>,
    objects: Arc<KeptObjects>,
    /// The flag that stops listening for the TD1S, while it is listened for.
    meter: Option<Arc<AtomicBool>>,
}

impl Native {
    pub fn new(ctx: egui::Context) -> Self {
        let (send, receive) = channel();
        Self {
            ctx,
            send,
            receive,
            planning: None,
            making: None,
            subject: Arc::default(),
            seeing: None,
            objects: Arc::default(),
            meter: None,
        }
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
/// it, and for a print that pauses, the sheet of its filament changes, as
/// `photogen simulate --export` does.
pub fn export(request: &ExportRequest, path: PathBuf) -> anyhow::Result<ExportReport> {
    let planned = request.planned.as_ref().ok_or_else(|| anyhow::anyhow!("The plan is no longer available. Change a setting to plan it again."))?;
    let planned = match planned {
        Printed::Usual(planned) => planned,
        // A print lit from behind: its file, and beside it the picture of
        // it lit. No photo of one is read yet, so it has no description.
        Printed::RearLit(print) => {
            use anyhow::Context;
            let (volume, threemf) = print.export(&request.set, &request.title)?;
            let threemf = request.with_project(threemf).map_err(anyhow::Error::msg)?;
            photogen_io::write_3mf_file(&threemf, &path)?;
            let preview = path.with_extension("preview.png");
            photogen_io::to_rgb_image(&print.lit()).save(&preview).with_context(|| format!("Could not write {}", preview.display()))?;
            return Ok(ExportReport {
                size_mm: [volume.width as f64 * volume.pixel_mm, volume.height as f64 * volume.pixel_mm, volume.thickness_mm()],
                megabytes: threemf.len() as f64 / 1e6,
                sheet: None,
                path,
                preview: Some(preview),
                description: None,
                project: request.project.is_some(),
            });
        }
    };
    let mut exported = planned.export(&request.set, &request.title, request.framed)?;
    exported.threemf = request.with_project(std::mem::take(&mut exported.threemf)).map_err(anyhow::Error::msg)?;
    let (preview, description) = photogen_io::write_export(&exported, &path)?;
    let volume = &exported.volume;
    let [width, depth] = printed_extent(volume);
    Ok(ExportReport {
        size_mm: [width as f64 * volume.pixel_mm, depth as f64 * volume.pixel_mm, volume.thickness_mm()],
        megabytes: exported.threemf.len() as f64 / 1e6,
        sheet: exported.sheet.as_ref().map(|sheet| (sheet.text(), photogen_io::sheet_path(&path))),
        path,
        preview: Some(preview),
        description: Some(description),
        project: request.project.is_some(),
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

/// The click model once read, and the photo it saw last. The model stays
/// loaded until the app closes, as the subject model does, so that picking
/// again starts at once; the photo seen (about 4 MB) is kept until another
/// photo or crop is seen, so that reopening the picking view on the same
/// one answers clicks with no wait. The model's two halves follow
/// `objects::threads()`.
pub type KeptObjects = Mutex<ClickModel>;

/// What [`KeptObjects`] holds.
#[derive(Default)]
pub struct ClickModel {
    model: Option<Arc<photogen_models::Objects>>,
    seen: Option<SeenPart>,
}

/// A photo as the click model saw it, within a crop.
struct SeenPart {
    /// The picking it is seen for, by its ticket.
    ticket: u64,
    /// Which photo: held weakly, so that a photo closed is not kept for it.
    image: Weak<LinearImage>,
    crop: Option<[f64; 4]>,
    seen: Arc<photogen_models::Seen>,
}

/// Has the click model see the photo within the crop `job` asks for,
/// fetching and loading it first if it is not loaded yet. Returns whether
/// it was seen now, rather than kept from the last time.
pub fn see(job: &PickJob, kept: &KeptObjects, watch: photogen_models::Watch) -> Result<bool, photogen_models::Error> {
    let loaded = {
        let mut kept = kept.lock().expect("a run panicked");
        if let Some(part) = &mut kept.seen
            && part.crop == job.crop
            && part.image.upgrade().is_some_and(|image| Arc::ptr_eq(&image, &job.image))
        {
            part.ticket = job.ticket;
            return Ok(false);
        }
        // A photo no longer to be clicked on is let go before the next is seen.
        kept.seen = None;
        kept.model.clone()
    };
    let model = match loaded {
        Some(model) => model,
        None => {
            let dir = photogen_models::fetch::models_dir()?;
            let encoder = photogen_models::fetch::ensure(&OBJECT_ENCODER, &dir, watch)?;
            let decoder = photogen_models::fetch::ensure(&OBJECT_DECODER, &dir, watch)?;
            let model = Arc::new(photogen_models::Objects::load(&encoder, &decoder, watch)?);
            kept.lock().expect("a run panicked").model = Some(model.clone());
            model
        }
    };
    let image = &*job.image;
    let rect = maps::subject_rect(image, job.crop).map_err(photogen_models::Error::Model)?;
    let seen = model.see_within(image, rect.unwrap_or([0, 0, image.width, image.height]), watch)?;
    let part = SeenPart { ticket: job.ticket, image: Arc::downgrade(&job.image), crop: job.crop, seen: Arc::new(seen) };
    let mut kept = kept.lock().expect("a run panicked");
    // A later picking may have seen its photo while this one ran; tickets
    // only grow, so the later one's is kept.
    if kept.seen.as_ref().is_none_or(|seen| seen.ticket < job.ticket) {
        kept.seen = Some(part);
    }
    Ok(true)
}

/// The click model's answer to `clicks`, shares of the part seen, on the
/// photo seen for the picking `ticket`, starting from the mask `before`
/// if there is one.
pub fn answer(ticket: u64, clicks: &[Click], before: Option<&[f32]>, kept: &KeptObjects) -> Result<Answer, photogen_models::Error> {
    let (model, seen) = {
        let kept = kept.lock().expect("a run panicked");
        match (&kept.model, &kept.seen) {
            (Some(model), Some(part)) if part.ticket == ticket => (model.clone(), part.seen.clone()),
            _ => return Err(photogen_models::Error::Model("The model no longer has the photo. Pick again.".into())),
        }
    };
    model.answer_after(&seen, clicks, before, &photogen_models::unwatched)
}

/// A picked guess at the whole image's size, placed back from the crop it
/// was picked within, as its PNG would read, so that planning with it gives
/// the plan its saved file gives.
pub fn picked(pick: &UsePick) -> SubjectMask {
    photogen_io::mask_as_saved(&photogen_models::place::picked(&pick.answer, pick.guess, pick.rect, pick.width, pick.height))
}

pub use photogen_io::read_settings;

/// Writes levels as a levels file, or one level's mask as a PNG.
pub fn write_levels(levels: &LevelsOut, path: &std::path::Path) -> anyhow::Result<()> {
    match levels {
        LevelsOut::File(levels) => photogen_io::levels::save_levels(levels, path),
        LevelsOut::Mask(mask) => photogen_io::save_mask(mask, path),
    }
}

impl Host for Native {
    fn pick(&mut self, kind: FileKind) {
        let dialog = rfd::FileDialog::new();
        let dialog = match kind {
            FileKind::Image => dialog
                .set_title("Open a photo or an exported 3MF")
                .add_filter("Photos and 3MF files", &["jpg", "jpeg", "png", "webp", "3mf"])
                .add_filter("Pictures", PICTURES)
                .add_filter("3MF files", &["3mf"]),
            FileKind::Depth => dialog.set_title("Open a depth map").add_filter("Pictures", PICTURES),
            FileKind::Mask => dialog.set_title("Open a subject mask").add_filter("Pictures", PICTURES),
            FileKind::Shading => dialog.set_title("Open a shading map").add_filter("Pictures", PICTURES),
            FileKind::Library => dialog.set_title("Open a filament library").add_filter("JSON", &["json"]),
            FileKind::ImportLibrary => {
                dialog.set_title("Import filaments from a HueForge or photogen library").add_filter("JSON", &["json"])
            }
            FileKind::ChooseFrom => {
                dialog.set_title("Choose filaments from a HueForge or photogen library").add_filter("JSON", &["json"])
            }
            FileKind::Calibration => dialog.set_title("Open a calibration").add_filter("JSON", &["json"]),
            FileKind::Settings => dialog.set_title("Load settings").add_filter("JSON", &["json"]),
            FileKind::Levels => dialog
                .set_title("Open levels, or a mask to add as a level")
                .add_filter("Levels or a mask", &["json", "jpg", "jpeg", "png", "webp"]),
        };
        if let Some(path) = dialog.pick_file() {
            let _ = self.send.send(Event::Picked(kind, path));
        }
    }

    fn load_image(&mut self, path: PathBuf) {
        self.spawn(move || {
            use anyhow::Context;
            let bytes = std::fs::read(&path).with_context(|| format!("Could not read {}", path.display()));
            // A print exported without its pictures finds them beside it.
            let beside = path.parent().map(std::path::Path::to_path_buf);
            bytes.and_then(|bytes| crate::host::opened(path, bytes, beside.as_deref())).unwrap_or_else(failed)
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

    fn start_library(&mut self, library: Library, into: PathBuf) {
        self.spawn(move || {
            let result = photogen_io::start::start_library(&library, &into)
                .map(|(calibration, calibration_written)| Started { library: into, calibration, calibration_written });
            Event::LibraryStarted(result.map_err(|e| format!("{e:#}")))
        });
    }

    fn read_library_file(&mut self, path: PathBuf) {
        self.spawn(move || {
            let result = photogen_io::read_library(&path).map_err(|e| format!("{e:#}"));
            Event::LibraryRead { path, result }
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
            .set_title("Export a copy of the filament library")
            .add_filter("JSON", &["json"])
            .set_file_name("photogen-library.json")
            .save_file()
        else {
            return;
        };
        self.spawn(move || match photogen_io::save_library(&library, &path) {
            Ok(()) => Event::Note(format!("Exported the library to {}.", path.display())),
            Err(e) => failed(e),
        });
    }

    fn why_no_model(&self, _: ModelUse) -> Option<String> {
        None
    }

    fn model_state(&self, model: &'static ModelFile) -> ModelState {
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

    fn see_for_picking(&mut self, job: PickJob) {
        let stop = Arc::new(AtomicBool::new(false));
        self.seeing = Some((job.ticket, stop.clone()));
        let (send, ctx, kept) = (self.send.clone(), self.ctx.clone(), self.objects.clone());
        self.spawn(move || {
            let started = Instant::now();
            let last = Mutex::new(None::<Step>);
            let watch = |step: Step| {
                let mut last = last.lock().expect("a step was reported mid-panic");
                if !last.is_some_and(|seen| maps::same_on_screen(seen, step)) {
                    *last = Some(step);
                    let _ = send.send(Event::PickStep { ticket: job.ticket, step });
                    ctx.request_repaint();
                }
                !stop.load(Ordering::Relaxed)
            };
            match see(&job, &kept, &watch) {
                Ok(now) => Event::PickSeen { ticket: job.ticket, result: Ok(if now { started.elapsed().as_secs_f64() } else { 0.0 }) },
                Err(photogen_models::Error::Stopped) => Event::PickStopped { ticket: job.ticket },
                Err(e) => Event::PickSeen { ticket: job.ticket, result: Err(e.to_string()) },
            }
        });
    }

    fn stop_seeing(&mut self, ticket: u64) {
        if let Some((running, stop)) = &self.seeing
            && *running == ticket
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn answer_clicks(&mut self, ticket: u64, request: u64, clicks: Vec<Click>, before: Option<Vec<f32>>) {
        let kept = self.objects.clone();
        self.spawn(move || {
            let started = Instant::now();
            let result = answer(ticket, &clicks, before.as_deref(), &kept).map(|a| (a, started.elapsed().as_secs_f64())).map_err(|e| e.to_string());
            Event::PickAnswered { ticket, request, result }
        });
    }

    fn make_picked(&mut self, pick: UsePick) {
        self.spawn(move || Event::PickMade { ticket: pick.ticket, result: Ok(picked(&pick)) });
    }

    fn load_levels(&mut self, path: PathBuf) {
        self.spawn(move || match photogen_io::levels::read_levels(&path) {
            Ok(levels) => Event::Levels { path, levels },
            Err(e) => failed(e),
        });
    }

    fn save_levels(&mut self, levels: LevelsOut, name: String) {
        let (title, filter, extension) = match &levels {
            LevelsOut::File(_) => ("Save the levels", "Levels", "json"),
            LevelsOut::Mask(_) => ("Save the level's mask", "PNG", "png"),
        };
        let Some(path) = rfd::FileDialog::new().set_title(title).add_filter(filter, &[extension]).set_file_name(name).save_file() else {
            return;
        };
        self.spawn(move || Event::LevelsSaved(write_levels(&levels, &path).map(|()| path).map_err(|e| format!("{e:#}"))));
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
            Ok(()) => Event::Note(format!("Saved the settings to {}.", path.display())),
            Err(e) => Event::Failed(format!("Could not write {}: {e}", path.display())),
        };
        let _ = self.send.send(event);
    }

    /// `calibration.json` in the working folder, else the one kept beside
    /// the user's own library, as made by the set-up guide.
    fn default_calibration(&self) -> Option<PathBuf> {
        let path = PathBuf::from("calibration.json");
        if path.is_file() {
            return Some(std::path::absolute(&path).unwrap_or(path));
        }
        let beside = photogen_io::start::calibration_beside(&photogen_io::own_library_path().ok()?);
        beside.is_file().then_some(beside)
    }

    fn plan(&mut self, job: Job) {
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
            let result = Outcome::plan(&job, &watch).map(|mut outcome| {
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

    fn load_shading(&mut self, path: PathBuf) {
        self.spawn(move || match photogen_io::load_shading(&path) {
            Ok(shading) => Event::Shading { path, shading },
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

    fn can_read_meter(&self) -> bool {
        true
    }

    fn watch_meter(&mut self, port: Option<String>) {
        self.stop_meter();
        let stop = Arc::new(AtomicBool::new(false));
        self.meter = Some(stop.clone());
        let (send, ctx) = (self.send.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let tell = |news: MeterNews| {
                let _ = send.send(Event::Meter(news));
                ctx.request_repaint();
            };
            listen(port, &stop, &tell);
        });
    }

    fn stop_meter(&mut self) {
        if let Some(stop) = self.meter.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn poll(&mut self) -> Vec<Event> {
        self.receive.try_iter().collect()
    }
}

/// How long to wait before looking for the meter again, or opening its
/// port again after it was lost.
const METER_RETRY: Duration = Duration::from_secs(2);

/// Listens for the TD1S on `port`, or on the port found by its USB ids,
/// telling `tell` what it hears, until `stop` is set. Ports are only
/// listed to find it, never opened, and a lost or missing meter is looked
/// for again every two seconds.
pub fn listen(port: Option<String>, stop: &AtomicBool, tell: &dyn Fn(MeterNews)) {
    let stopped = || stop.load(Ordering::Relaxed);
    // Waits, a little at a time so that a stop is heard; says whether to go on.
    let wait = |how_long: Duration| {
        let until = Instant::now() + how_long;
        while Instant::now() < until && !stopped() {
            std::thread::sleep(Duration::from_millis(100));
        }
        !stopped()
    };
    let mut last_found = None;
    while !stopped() {
        let found = photogen_td1s::serial::find();
        if last_found.as_ref() != Some(&found) {
            tell(MeterNews::Looked(found.clone()));
            last_found = Some(found.clone());
        }
        let Some(port) = port.clone().or(found.port) else {
            if wait(METER_RETRY) {
                continue;
            }
            return;
        };
        let mut meter = match photogen_td1s::serial::open(&port) {
            Ok(meter) => meter,
            Err(e) => {
                tell(MeterNews::Lost { port, why: e.to_string() });
                if wait(METER_RETRY) {
                    continue;
                }
                return;
            }
        };
        tell(MeterNews::Listening(port.clone()));
        if let Some(why) = hear(&mut meter, &stopped, tell) {
            tell(MeterNews::Lost { port, why });
            // Looked for afresh: it may come back on another port.
            last_found = None;
            if !wait(METER_RETRY) {
                return;
            }
        }
    }
}

/// Tells what the meter sends until `stopped`, or until it stops answering,
/// which is returned as why.
pub fn hear<R: std::io::Read>(meter: &mut Meter<R>, stopped: &dyn Fn() -> bool, tell: &dyn Fn(MeterNews)) -> Option<String> {
    while !stopped() {
        let received = match meter.receive() {
            Ok(Some(received)) => received,
            Ok(None) => return Some("the port closed (was the meter unplugged?)".into()),
            Err(e) => return Some(e.to_string()),
        };
        for heard in received.heard {
            match heard {
                Heard::Reading(reading) => tell(MeterNews::Reading(reading.taken(photogen_td1s::serial::now()))),
                Heard::Unreadable { line, why } => tell(MeterNews::Unreadable { line, why }),
                Heard::Message(_) => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;
    use photogen_td1s::Chunks;

    #[test]
    fn a_print_lit_from_behind_is_exported_with_the_picture_of_it_lit_beside_it() {
        use photogen_core::job::{Mode, Settings};
        use photogen_core::rearlit_job::{self, RearLitSettings};
        let set = crate::pictures::tests::filaments();
        let image = crate::pictures::tests::image(120, 90);
        let rear_lit = RearLitSettings { opening_mm: [24.0, 16.0], thickness_mm: 1.5, frame_mm: 2.0, ..RearLitSettings::default() };
        let settings = Settings { mode: Mode::RearLit, base: 1, rear_lit, ..Settings::default() };
        let print = Arc::new(rearlit_job::run(&image, &photogen_core::job::Maps::default(), &set, &settings, &photogen_core::watch::unwatched).unwrap());
        let dir = std::env::temp_dir().join(format!("photogen-app-{}-rearlit", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Asked for with a frame for photographing, it still has only its own.
        let request =
            ExportRequest { ticket: 1, planned: Some(Printed::RearLit(print.clone())), set: set.clone(), title: "lit".into(), framed: true, project: None, pictures: true };
        let report = export(&request, dir.join("lit.3mf")).unwrap();
        assert_eq!(report.size_mm, [24.0, 16.0, print.volume().thickness_mm()]);
        assert_eq!((report.preview.clone(), report.description.clone(), report.sheet.clone()), (Some(dir.join("lit.preview.png")), None, None));
        assert_eq!(std::fs::read(dir.join("lit.3mf")).unwrap(), print.export(&set, "lit").unwrap().1);
        let preview = image::open(dir.join("lit.preview.png")).unwrap();
        assert_eq!((preview.width(), preview.height()), (60, 40));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_print_that_pauses_is_exported_with_its_sheet_beside_it_and_one_that_does_not_without() {
        let (maps, settings) = crate::report::tests::own_level();
        let set = crate::report::tests::six();
        let image = crate::pictures::tests::image(120, 90);
        let planned = Arc::new(photogen_core::job::run(&image, &maps, &set, &settings).unwrap());
        let dir = std::env::temp_dir().join(format!("photogen-app-{}-sheet", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let request = |planned: &Arc<photogen_core::job::Planned>, set: &[photogen_core::filament::Filament]| ExportRequest {
            ticket: 1,
            planned: Some(Printed::Usual(planned.clone())),
            set: set.to_vec(),
            title: "own".into(),
            framed: false,
            project: None,
            pictures: true,
        };
        let report = export(&request(&planned, &set), dir.join("own.3mf")).unwrap();
        let (text, path) = report.sheet.expect("a sheet for a print that pauses");
        assert_eq!(path, dir.join("own.swaps.txt"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert!(text.contains("Pause 1, with the print "), "{text}");
        // A print loaded once has none, and no file is written for one.
        let plain = Arc::new(photogen_core::job::run(&image, &photogen_core::job::Maps::default(), &set[..4], &Settings { width_mm: 16.0, ..Settings::default() }).unwrap());
        let report = export(&request(&plain, &set[..4]), dir.join("plain.3mf")).unwrap();
        assert!(report.sheet.is_none() && !dir.join("plain.swaps.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_meter_sends_reaches_the_screen_as_readings_with_their_time() {
        // A reading split across reads, a message for the meter's screen,
        // a wait, a line that does not read, and then the meter unplugged.
        let chunks = ["clearScreen\r\n58562", "12600,,,,3.7,7A", "", "2938\r\n1,,,,x,000000\n"];
        let mut meter = Meter::new(Chunks(chunks.iter().map(|c| c.as_bytes().to_vec()).collect()));
        let told = RefCell::new(Vec::new());
        let why = hear(&mut meter, &|| false, &|news| told.borrow_mut().push(news));
        assert_eq!(why.as_deref(), Some("the port closed (was the meter unplugged?)"));
        let told = told.into_inner();
        assert_eq!(told.len(), 2, "{told:?}");
        let MeterNews::Reading(reading) = &told[0] else { panic!("{told:?}") };
        assert_eq!((reading.td_mm, reading.color, reading.line.as_str()), (3.7, [0x7a, 0x29, 0x38], "5856212600,,,,3.7,7A2938"));
        assert!(reading.taken.starts_with("20") && reading.taken.ends_with('Z'), "{}", reading.taken);
        assert!(matches!(&told[1], MeterNews::Unreadable { line, .. } if line == "1,,,,x,000000"));

        // Told to stop, it stops before reading.
        let mut meter = Meter::new(Chunks(VecDeque::from([b"1,,,,1,000000\n".to_vec()])));
        assert_eq!(hear(&mut meter, &|| true, &|_| panic!("nothing is heard once stopped")), None);
    }
}
