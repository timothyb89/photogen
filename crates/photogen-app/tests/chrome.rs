//! Pictures of the toolbar, the status bar and the export's menu in the
//! states the gallery does not show: a plan in progress, a plan that
//! failed with messages beside it and the list of them on hover, and the
//! menu beside Export open. They need the frog photo and a filament
//! library on this machine, so they run only when asked:
//!
//! ```sh
//! cargo test --release -p photogen-app --test chrome -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/ui/chrome/`.
#![cfg(not(target_arch = "wasm32"))]

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut};
use photogen_app::maps::{Made, MapJob, ModelState, ModelUse};
use photogen_app::native::Native;
use photogen_app::pick::{PickJob, UsePick};
use photogen_app::suggestions::SuggestJob;
use photogen_core::filament::Library;
use photogen_core::job::Settings;
use photogen_core::watch::Stage;
use photogen_models::{Click, ModelFile};

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The main checkout, where the frog photo is when this runs in a
/// worktree. It is only read.
fn main_checkout() -> PathBuf {
    let here = repository();
    let Ok(pointer) = std::fs::read_to_string(here.join(".git")) else {
        return here;
    };
    let folder = pointer.trim().strip_prefix("gitdir:").map(|path| PathBuf::from(path.trim()));
    folder.and_then(|folder| folder.ancestors().nth(3).map(PathBuf::from)).unwrap_or(here)
}

/// The frog photo: PHOTOGEN_APP_IMAGE, or the one in the test images.
fn frog() -> Option<PathBuf> {
    if let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") {
        return Some(image.into());
    }
    [repository().join("test-images"), main_checkout().join("test-images")].into_iter().find_map(|dir| {
        let entries = std::fs::read_dir(dir).ok()?;
        entries
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("White-lipped_tree_frog_")))
    })
}

/// The desktop's host, except that a plan can be held back instead of run,
/// so that one is caught in progress, and that nothing of the user's is
/// written.
struct Holding {
    native: Native,
    hold: Rc<Cell<bool>>,
    held: Rc<RefCell<Option<Job>>>,
    told: Rc<RefCell<Vec<Event>>>,
}

impl Host for Holding {
    fn pick(&mut self, _: FileKind) {}
    fn open_dropped(&mut self, file: egui::DroppedFileHandle) {
        self.native.open_dropped(file);
    }
    fn export_library(&mut self, _: Library) {}
    fn why_no_model(&self, model_use: ModelUse) -> Option<String> {
        self.native.why_no_model(model_use)
    }
    fn load_image(&mut self, path: PathBuf) {
        self.native.load_image(path);
    }
    fn load_depth(&mut self, path: PathBuf) {
        self.native.load_depth(path);
    }
    fn load_mask(&mut self, path: PathBuf) {
        self.native.load_mask(path);
    }
    fn load_shading(&mut self, path: PathBuf) {
        self.native.load_shading(path);
    }
    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
        self.native.load_library(library, calibration);
    }
    fn load_settings(&mut self, path: PathBuf) {
        self.native.load_settings(path);
    }
    fn save_settings(&mut self, _: &Settings) {}
    fn default_calibration(&self) -> Option<PathBuf> {
        self.native.default_calibration()
    }
    fn plan(&mut self, job: Job) {
        match self.hold.get() {
            true => *self.held.borrow_mut() = Some(job),
            false => self.native.plan(job),
        }
    }
    fn stop(&mut self, ticket: u64) {
        self.native.stop(ticket);
    }
    fn export(&mut self, request: ExportRequest, path: Option<PathBuf>) {
        self.native.export(request, path);
    }
    fn own_library_path(&self) -> Option<PathBuf> {
        self.native.own_library_path()
    }
    fn hueforge_library_path(&self) -> Option<PathBuf> {
        self.native.hueforge_library_path()
    }
    fn start_library(&mut self, _: Library, _: PathBuf) {
        self.told.borrow_mut().push(Event::LibraryStarted(Err("not written while taking pictures".into())));
    }
    fn save_library(&mut self, _: Library, _: PathBuf) {
        self.told.borrow_mut().push(Event::LibrarySaved(Err("not written while taking pictures".into())));
    }
    fn read_library_file(&mut self, path: PathBuf) {
        self.native.read_library_file(path);
    }
    fn can_read_meter(&self) -> bool {
        false
    }
    fn watch_meter(&mut self, _: Option<String>) {}
    fn stop_meter(&mut self) {}
    fn import_library(&mut self, _: PathBuf, _: PathBuf, _: bool) {
        self.told.borrow_mut().push(Event::LibraryImported(Err("not written while taking pictures".into())));
    }
    fn suggest(&mut self, job: SuggestJob) {
        self.native.suggest(job);
    }
    fn model_state(&self, model: &'static ModelFile) -> ModelState {
        self.native.model_state(model)
    }
    fn make_map(&mut self, _: MapJob) {}
    fn stop_map(&mut self, _: u64) {}
    fn save_map(&mut self, _: Made, _: String) {}
    fn see_for_picking(&mut self, _: PickJob) {}
    fn stop_seeing(&mut self, _: u64) {}
    fn answer_clicks(&mut self, _: u64, _: u64, _: Vec<Click>, _: Option<Vec<f32>>) {}
    fn make_picked(&mut self, _: UsePick) {}
    fn load_levels(&mut self, path: PathBuf) {
        self.native.load_levels(path);
    }
    fn save_levels(&mut self, _: LevelsOut, _: String) {}
    fn poll(&mut self) -> Vec<Event> {
        let mut events = self.native.poll();
        events.append(&mut self.told.borrow_mut());
        events
    }
}

/// Steps the screen until `done`, for at most `limit`.
fn step_until(harness: &mut Harness<'_, App>, limit: Duration, done: impl Fn(&App) -> bool) {
    let started = Instant::now();
    harness.run_steps(3);
    while !done(harness.state()) {
        assert!(started.elapsed() < limit, "still waiting after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(3);
}

fn save(harness: &mut Harness<'_, App>, size: [f32; 2], name: &str) {
    harness.check_accessibility();
    let dir = repository().join("out/ui/chrome");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{}x{}-{name}.png", size[0], size[1]));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

/// The bars at 1024 x 700, the narrowest window the gallery draws, and at
/// 1600 x 1000: a plan in progress, a failed plan with messages and their
/// list on hover, a plan made, and the export's menu open, whose box for
/// the photo is ticked off and on again by clicking it.
#[test]
#[ignore = "needs the frog photo and a filament library; see the module's comment"]
fn bars() {
    let frog = frog().expect("the frog photo, or PHOTOGEN_APP_IMAGE");
    for size in [[1024.0, 700.0], [1600.0, 1000.0]] {
        let (hold, held, told) = (Rc::new(Cell::new(true)), Rc::new(RefCell::new(None)), Rc::new(RefCell::new(Vec::new())));
        let host = (hold.clone(), held.clone(), told.clone());
        let startup = Startup {
            calibration: Some(repository().join("calibration.json")),
            filaments: FILAMENTS.split(',').map(String::from).collect(),
            ..Startup::default()
        };
        let builder = Harness::builder().with_size(vec2(size[0], size[1]));
        let mut harness = builder.wgpu().build_eframe(move |cc| {
            let native = Native::new(cc.egui_ctx.clone());
            let host = Holding { native, hold: host.0, held: host.1, told: host.2 };
            let mut app = App::new(Box::new(host), None, startup);
            app.close_wizard();
            app
        });
        step_until(&mut harness, Duration::from_secs(20), |app| app.library().is_some());

        // A plan caught in progress, at a stage it has reported.
        told.borrow_mut().push(Event::Picked(FileKind::Image, frog.clone()));
        let started = Instant::now();
        while held.borrow().is_none() {
            assert!(started.elapsed() < Duration::from_secs(60), "no plan was asked for");
            std::thread::sleep(Duration::from_millis(50));
            harness.step();
        }
        let ticket = held.borrow().as_ref().unwrap().ticket;
        told.borrow_mut().push(Event::Stage { ticket, stage: Stage::Stacks });
        told.borrow_mut().push(Event::Note("Read frog-depth.png, 1024 x 682 px".into()));
        harness.run_steps(4);
        save(&mut harness, size, "planning");

        // It fails, after a file that could not be read.
        told.borrow_mut().push(Event::Failed("Could not read frog-mask.png: the file is not an image of a format this reads".into()));
        told.borrow_mut().push(Event::Planned { ticket, result: Err("the base is thinner than the first layer".into()) });
        harness.run_steps(4);
        save(&mut harness, size, "failed");
        harness.hover_at(egui::pos2(size[0] - 60.0, size[1] - 12.0));
        harness.run_steps(4);
        save(&mut harness, size, "messages");

        // Planned for real, and the menu beside Export opened.
        hold.set(false);
        harness.state_mut().settings_mut().dither = 0.1;
        step_until(&mut harness, Duration::from_secs(300), App::planned_and_current);
        save(&mut harness, size, "planned");
        harness.get_by_label("Export options").click();
        harness.run_steps(4);
        save(&mut harness, size, "export-menu");
        let kept = harness.state().remembered().leave_out_pictures;
        harness.get_by_label("Keep the photo in the file").click();
        harness.run_steps(2);
        assert_eq!(harness.state().remembered().leave_out_pictures, !kept, "the box sets what the export leaves out");
        harness.get_by_label("Keep the photo in the file").click();
        harness.run_steps(2);
        assert_eq!(harness.state().remembered().leave_out_pictures, kept);
        assert!(harness.query_by_label("Frame for photographing").is_some(), "the menu stays open while its boxes are ticked");
    }
}
