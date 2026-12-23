//! Pictures of the set-up windows and the picking view in the states the
//! gallery does not show: each step of the set-up guide, the printer
//! window for a fed nozzle, the question asked before a model is fetched,
//! and the picking view while the model sees the photo, when it fails,
//! with a guess, with the brush and when picking a level. They need the
//! frog photo and, for a guess, the click model on this machine, so they
//! run only when asked:
//!
//! ```sh
//! cargo test --release -p photogen-app --test setup -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/ui/setup/<width>x<height>/`. Nothing of
//! the user's is written: the newcomer's library is made under `out/`.
#![cfg(not(target_arch = "wasm32"))]

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2};
use egui_kittest::Harness;
use photogen_app::app::{App, GuideStep, PickTool, Startup};
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut};
use photogen_app::maps::{Made, MapJob, MapKind, ModelState, ModelUse};
use photogen_app::native::Native;
use photogen_app::pick::{ForLevel, PickJob, Sight, Target, UsePick};
use photogen_app::suggestions::SuggestJob;
use photogen_core::filament::Library;
use photogen_core::job::Settings;
use photogen_core::printer::{SNAPMAKER_U1, template};
use photogen_models::{Click, ModelFile, Step};

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";
const SIZES: [[f32; 2]; 3] = [[1024.0, 700.0], [1280.0, 800.0], [1600.0, 1000.0]];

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

fn frog() -> Option<PathBuf> {
    if let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") {
        return Some(image.into());
    }
    [repository().join("test-images"), main_checkout().join("test-images")].into_iter().find_map(|dir| {
        std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("White-lipped_tree_frog_")))
    })
}

/// What the pictures ask of the host beyond the desktop's own.
#[derive(Default)]
struct Asks {
    /// A newcomer's machine: their library is kept in this folder under
    /// out/, with no HueForge and no calibration to find.
    newcomer: Option<PathBuf>,
    /// The models are not on this machine, and a downloaded copy can be
    /// handed over.
    fresh: Cell<bool>,
    /// No folder can be found to keep a model in.
    no_folder: Cell<bool>,
    /// The photo is not handed to the click model, so that what it says
    /// is told by hand.
    hold_sight: Cell<bool>,
    told: RefCell<Vec<Event>>,
}

/// The desktop's host, with the asks above, writing nothing of the user's.
struct Setup {
    native: Native,
    asks: Rc<Asks>,
}

impl Setup {
    fn newcomers_library(&self) -> Option<PathBuf> {
        self.asks.newcomer.as_ref().map(|dir| dir.join("library.json"))
    }
}

impl Host for Setup {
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
        match (library, self.newcomers_library()) {
            (None, Some(own)) if !own.exists() => self.asks.told.borrow_mut().push(Event::NoLibrary),
            (None, Some(own)) => self.native.load_library(Some(own), calibration),
            (library, _) => self.native.load_library(library, calibration),
        }
    }
    fn load_settings(&mut self, path: PathBuf) {
        self.native.load_settings(path);
    }
    fn save_settings(&mut self, _: &Settings) {}
    fn default_calibration(&self) -> Option<PathBuf> {
        match self.asks.newcomer {
            Some(_) => None,
            None => self.native.default_calibration(),
        }
    }
    fn plan(&mut self, job: Job) {
        self.native.plan(job);
    }
    fn stop(&mut self, ticket: u64) {
        self.native.stop(ticket);
    }
    fn export(&mut self, _: ExportRequest, _: Option<PathBuf>) {}
    fn own_library_path(&self) -> Option<PathBuf> {
        self.newcomers_library().or_else(|| self.native.own_library_path())
    }
    fn hueforge_library_path(&self) -> Option<PathBuf> {
        match self.asks.newcomer {
            Some(_) => None,
            None => self.native.hueforge_library_path(),
        }
    }
    // Only a library under out/ is made or changed.
    fn start_library(&mut self, library: Library, into: PathBuf) {
        match into.starts_with(repository().join("out")) {
            true => self.native.start_library(library, into),
            false => self.asks.told.borrow_mut().push(Event::LibraryStarted(Err("not written while taking pictures".into()))),
        }
    }
    fn save_library(&mut self, library: Library, path: PathBuf) {
        match path.starts_with(repository().join("out")) {
            true => self.native.save_library(library, path),
            false => self.asks.told.borrow_mut().push(Event::LibrarySaved(Err("not written while taking pictures".into()))),
        }
    }
    // A file named "never.json" is never read, to show the guide reading.
    fn read_library_file(&mut self, path: PathBuf) {
        if !path.ends_with("never.json") {
            self.native.read_library_file(path);
        }
    }
    fn import_library(&mut self, _: PathBuf, _: PathBuf, _: bool) {
        self.asks.told.borrow_mut().push(Event::LibraryImported(Err("not written while taking pictures".into())));
    }
    fn suggest(&mut self, job: SuggestJob) {
        self.native.suggest(job);
    }
    fn takes_model_files(&self) -> bool {
        self.asks.fresh.get()
    }
    fn model_state(&self, model: &'static ModelFile) -> ModelState {
        let state = self.native.model_state(model);
        let path = if self.asks.no_folder.get() { None } else { state.path.clone() };
        ModelState { cached: state.cached && !self.asks.fresh.get(), path, ..state }
    }
    fn make_map(&mut self, job: MapJob) {
        self.native.make_map(job);
    }
    fn stop_map(&mut self, ticket: u64) {
        self.native.stop_map(ticket);
    }
    fn save_map(&mut self, _: Made, _: String) {}
    fn see_for_picking(&mut self, job: PickJob) {
        if !self.asks.hold_sight.get() {
            self.native.see_for_picking(job);
        }
    }
    fn stop_seeing(&mut self, ticket: u64) {
        match self.asks.hold_sight.get() {
            true => self.asks.told.borrow_mut().push(Event::PickStopped { ticket }),
            false => self.native.stop_seeing(ticket),
        }
    }
    fn answer_clicks(&mut self, ticket: u64, request: u64, clicks: Vec<Click>, before: Option<Vec<f32>>) {
        self.native.answer_clicks(ticket, request, clicks, before);
    }
    fn make_picked(&mut self, pick: UsePick) {
        self.native.make_picked(pick);
    }
    fn load_levels(&mut self, path: PathBuf) {
        self.native.load_levels(path);
    }
    fn save_levels(&mut self, _: LevelsOut, _: String) {}
    fn can_read_meter(&self) -> bool {
        self.native.can_read_meter()
    }
    fn watch_meter(&mut self, port: Option<String>) {
        self.native.watch_meter(port);
    }
    fn stop_meter(&mut self) {
        self.native.stop_meter();
    }
    fn poll(&mut self) -> Vec<Event> {
        let mut events = self.native.poll();
        events.append(&mut self.asks.told.borrow_mut());
        events
    }
}

fn screen(size: [f32; 2], startup: Startup, newcomer: Option<PathBuf>) -> (Harness<'static, App>, Rc<Asks>) {
    let asks = Rc::new(Asks { newcomer, ..Asks::default() });
    let given = asks.clone();
    let harness = Harness::builder().with_size(vec2(size[0], size[1])).wgpu().build_eframe(move |cc| {
        let newcomer = given.newcomer.is_some();
        let mut app = App::new(Box::new(Setup { native: Native::new(cc.egui_ctx.clone()), asks: given }), None, startup);
        if !newcomer {
            app.close_wizard();
        }
        app
    });
    (harness, asks)
}

/// Steps the screen until `done`, for at most `limit`; whether it came.
fn came(harness: &mut Harness<'_, App>, limit: Duration, done: impl Fn(&App) -> bool) -> bool {
    let started = Instant::now();
    harness.run_steps(3);
    while !done(harness.state()) {
        if started.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(6);
    true
}

fn save(harness: &mut Harness<'_, App>, size: [f32; 2], name: &str) {
    let dir = repository().join(format!("out/ui/setup/{}x{}", size[0], size[1]));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

/// The guide's steps as a newcomer goes through them, and the printer's
/// window for a printer with one nozzle.
#[test]
#[ignore = "draws pictures; run with --ignored"]
fn guide() {
    for size in SIZES {
        let dir = repository().join(format!("out/ui/setup/newcomer-{}x{}", size[0], size[1]));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut harness, asks) = screen(size, Startup::default(), Some(dir.clone()));
        assert!(came(&mut harness, Duration::from_secs(20), App::wizard_open), "the guide opens on a first run");
        assert_eq!(harness.state().wizard_step(), GuideStep::Printer);
        save(&mut harness, size, "guide-1-printer");
        let mut x1c = template("x1c").unwrap().printer.clone();
        x1c.nozzle_mm = 0.6;
        harness.state_mut().set_printer(x1c);
        harness.run_steps(6);
        save(&mut harness, size, "guide-1-printer-x1c");
        harness.state_mut().set_printer(SNAPMAKER_U1);

        harness.state_mut().wizard_go(GuideStep::Source);
        harness.run_steps(8);
        save(&mut harness, size, "guide-2-source");
        harness.state_mut().wizard_choose_file(dir.join("never.json"));
        harness.run_steps(4);
        save(&mut harness, size, "guide-2-source-reading");
        asks.told.borrow_mut().push(Event::LibraryRead { path: dir.join("never.json"), result: Err("never.json is not a filament library".into()) });
        harness.run_steps(6);
        assert!(harness.state().wizard_error().is_some());
        save(&mut harness, size, "guide-2-source-error");

        harness.state_mut().wizard_choose_polymaker();
        harness.run_steps(8);
        save(&mut harness, size, "guide-3-polymaker");
        for label in ["Panchroma Matte Charcoal Black", "Panchroma Matte Cotton White", "Panchroma Translucent Yellow", "Panchroma Translucent Cyan"] {
            harness.state_mut().wizard_tick(label, true);
        }
        harness.state_mut().set_wizard_view("matte", None, false);
        harness.run_steps(6);
        save(&mut harness, size, "guide-3-filtered");
        harness.state_mut().set_wizard_view("", None, false);
        harness.state_mut().wizard_finish();
        assert!(came(&mut harness, Duration::from_secs(20), |app| app.wizard_step() == GuideStep::Done), "the library is made");
        save(&mut harness, size, "guide-4-done");
        harness.state_mut().close_wizard();

        harness.state_mut().set_printer(template("x1c").unwrap().printer.clone());
        harness.state_mut().set_printer_window(true);
        harness.run_steps(6);
        save(&mut harness, size, "printer-x1c");
    }
}

/// The guide on this machine, with HueForge's library if it has one: where
/// the filaments come from, and HueForge's to choose from. The user's own
/// library is only read.
#[test]
#[ignore = "reads this machine's libraries; run with --ignored"]
fn guide_on_this_machine() {
    for size in SIZES {
        let (mut harness, _) = screen(size, Startup::default(), None);
        came(&mut harness, Duration::from_secs(20), |app| app.library().is_some());
        harness.state_mut().open_wizard();
        harness.run_steps(8);
        save(&mut harness, size, "guide-2-source-here");
        let Some(hueforge) = photogen_io::hueforge_library_path().ok().filter(|path| path.is_file()) else {
            println!("no HueForge library on this machine");
            continue;
        };
        harness.state_mut().wizard_choose_file(hueforge);
        if came(&mut harness, Duration::from_secs(20), |app| app.wizard_step() == GuideStep::Owned) {
            save(&mut harness, size, "guide-3-hueforge");
        }
    }
}

/// The question before a model is fetched, and the picking view in each
/// of its states that can be reached here.
#[test]
#[ignore = "needs the frog photo; run with --ignored"]
fn picking_and_fetching() {
    let Some(frog) = frog() else {
        panic!("no frog photo: set PHOTOGEN_APP_IMAGE");
    };
    for size in SIZES {
        let startup = Startup {
            image: Some(frog.clone()),
            calibration: Some(repository().join("calibration.json")),
            filaments: FILAMENTS.split(',').map(String::from).collect(),
            ..Startup::default()
        };
        let (mut harness, asks) = screen(size, startup, None);
        assert!(came(&mut harness, Duration::from_secs(120), |app| app.planned_and_current()), "the frog is planned");

        // Asked before fetching: the click model's two files, then the
        // depth model's one with no folder to keep it in.
        asks.fresh.set(true);
        harness.state_mut().pick(Target::Subject);
        harness.run_steps(6);
        assert_eq!(harness.state().asking_fetch(), Some(ModelUse::Pick));
        save(&mut harness, size, "fetch-pick");
        harness.state_mut().answer_fetch(false);
        asks.no_folder.set(true);
        harness.state_mut().make_map(MapKind::Depth);
        harness.run_steps(6);
        save(&mut harness, size, "fetch-depth-no-folder");
        harness.state_mut().answer_fetch(false);
        asks.fresh.set(false);
        asks.no_folder.set(false);

        // Seeing the photo, as the host tells it, then failing.
        asks.hold_sight.set(true);
        harness.state_mut().pick(Target::Subject);
        harness.run_steps(2);
        let Some(ticket) = harness.state().picking().map(|p| p.ticket()) else {
            println!("the click model cannot run here");
            continue;
        };
        asks.told.borrow_mut().push(Event::PickStep { ticket, step: Step::Fetching { done: 12_000_000, total: 28_000_000 } });
        harness.run_steps(4);
        save(&mut harness, size, "pick-seeing");
        asks.told.borrow_mut().push(Event::PickSeen { ticket, result: Err("the model file could not be read".into()) });
        harness.run_steps(4);
        save(&mut harness, size, "pick-failed");
        harness.state_mut().cancel_picking();
        asks.hold_sight.set(false);

        // A new level, picked within a crop, with the brush.
        harness.state_mut().settings_mut().crop = Some([0.2, 0.2, 0.9, 0.95]);
        harness.state_mut().pick(Target::Level(ForLevel::New));
        let ready = |app: &App| matches!(app.picking().map(|p| &p.sight), Some(Sight::Ready(_)));
        if !came(&mut harness, Duration::from_secs(120), ready) {
            println!("the click model did not see the photo; is it on this machine?");
            harness.state_mut().cancel_picking();
            continue;
        }
        harness.state_mut().set_pick_tool(PickTool::Brush);
        harness.run_steps(4);
        save(&mut harness, size, "pick-level-brush");
        harness.state_mut().cancel_picking();
        harness.state_mut().settings_mut().crop = None;

        // The subject: a "not" point alone, then the frog clicked and its
        // guess shown.
        harness.state_mut().pick(Target::Subject);
        came(&mut harness, Duration::from_secs(120), ready);
        harness.state_mut().pick_click(0.1, 0.1, false);
        came(&mut harness, Duration::from_secs(30), |app| app.picking().unwrap().current());
        save(&mut harness, size, "pick-not-only");
        harness.state_mut().pick_clear();
        harness.state_mut().pick_click(0.55, 0.55, true);
        came(&mut harness, Duration::from_secs(30), |app| app.picking().unwrap().current() && app.picking().unwrap().shown().is_some());
        save(&mut harness, size, "pick-guess");
        harness.state_mut().cancel_picking();
    }
}
