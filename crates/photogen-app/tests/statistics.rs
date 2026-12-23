//! Pictures of the Statistics panel for the kinds of print the gallery
//! does not show: flat with no maps, flat in slabs, a relief, a print lit
//! from behind, a level with filaments of its own that pauses on a
//! printer that feeds one nozzle, and a cutout hung by a hole. The window
//! is tall, so that the whole panel shows, and the dock as narrow as it
//! goes, 300 points. They need the frog photo, its
//! subject mask and a filament library on this machine, so they run only
//! when asked:
//!
//! ```sh
//! cargo test --release -p photogen-app --test statistics -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/ui/statistics/`.
#![cfg(not(target_arch = "wasm32"))]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, PointerButton, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut};
use photogen_app::maps::{Made, MapJob, ModelState, ModelUse};
use photogen_app::native::Native;
use photogen_app::pick::{PickJob, UsePick};
use photogen_app::suggestions::SuggestJob;
use photogen_core::cutout::Hang;
use photogen_core::filament::Library;
use photogen_core::job::{Mode, Order, Settings};
use photogen_models::{Click, ModelFile};

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The main checkout, where the frog photo and its mask are when this runs
/// in a worktree. They are only read.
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

/// The frog's subject mask: PHOTOGEN_APP_MASK, or the one made in the main
/// checkout's out/.
fn frog_mask() -> Option<PathBuf> {
    let path = std::env::var("PHOTOGEN_APP_MASK").map_or_else(|_| main_checkout().join("out/cutouts/frog-mask.png"), PathBuf::from);
    path.is_file().then_some(path)
}

/// The desktop's host, except that nothing of the user's is written, and
/// that a file can be handed over as the file dialog would hand it.
struct Reading {
    native: Native,
    told: Rc<RefCell<Vec<Event>>>,
}

impl Host for Reading {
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
        self.native.plan(job);
    }
    fn stop(&mut self, ticket: u64) {
        self.native.stop(ticket);
    }
    fn export(&mut self, _: ExportRequest, _: Option<PathBuf>) {}
    fn own_library_path(&self) -> Option<PathBuf> {
        self.native.own_library_path()
    }
    fn hueforge_library_path(&self) -> Option<PathBuf> {
        self.native.hueforge_library_path()
    }
    fn start_library(&mut self, _: Library, _: PathBuf) {}
    fn save_library(&mut self, _: Library, _: PathBuf) {}
    fn read_library_file(&mut self, path: PathBuf) {
        self.native.read_library_file(path);
    }
    fn can_read_meter(&self) -> bool {
        false
    }
    fn watch_meter(&mut self, _: Option<String>) {}
    fn stop_meter(&mut self) {}
    fn import_library(&mut self, _: PathBuf, _: PathBuf, _: bool) {}
    fn suggest(&mut self, _: SuggestJob) {}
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
        if let Some(error) = harness.state().plan_error() {
            panic!("planning failed: {error}");
        }
        assert!(started.elapsed() < limit, "still waiting after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(6);
}

fn planned(harness: &mut Harness<'_, App>) {
    harness.run_steps(2);
    step_until(harness, Duration::from_secs(300), App::planned_and_current);
}

fn save(harness: &mut Harness<'_, App>, name: &str) {
    harness.check_accessibility();
    let dir = repository().join("out/ui/statistics");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
    for line in harness.state().report().map(|r| r.lines()).unwrap_or_default().iter().take(3) {
        println!("  {line}");
    }
}

/// The left of the dock's first tab, which stands 4 points in from its
/// edge.
fn dock_tabs_left(harness: &Harness<'_, App>) -> f32 {
    let tabs = harness.get_all_by_label("Levels").map(|n| n.rect()).filter(|r| r.top() > 30.0);
    tabs.map(|r| r.left()).fold(f32::INFINITY, f32::min)
}

/// Drags the dock's left edge `by` points to the right.
fn drag_dock(harness: &mut Harness<'_, App>, by: f32) {
    let before = dock_tabs_left(harness);
    let at = egui::pos2(before - 4.0, 400.0);
    let press = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    harness.hover_at(at);
    harness.step();
    harness.event(press(at, true));
    harness.step();
    for moved in 1..=7 {
        harness.hover_at(at + vec2(by * moved as f32 / 7.0, 0.0));
        harness.step();
    }
    harness.event(press(at + vec2(by, 0.0), false));
    harness.run_steps(6);
    harness.remove_cursor();
    harness.run_steps(2);
    println!("the dock's tabs start at {:.0} after the drag, {before:.0} before", dock_tabs_left(harness));
}

/// The panel before any plan, then over each kind of plan in turn.
#[test]
#[ignore = "needs the frog photo, its subject mask and a filament library; see the module's comment"]
fn kinds() {
    let frog = frog().expect("the frog photo, or PHOTOGEN_APP_IMAGE");
    let startup = Startup {
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let told = Rc::new(RefCell::new(Vec::new()));
    let host_told = told.clone();
    let builder = Harness::builder().with_size(vec2(1024.0, 1500.0));
    let mut harness = builder.wgpu().build_eframe(move |cc| {
        let host = Reading { native: Native::new(cc.egui_ctx.clone()), told: host_told };
        let mut app = App::new(Box::new(host), None, startup);
        app.close_wizard();
        app
    });
    step_until(&mut harness, Duration::from_secs(20), |app| app.library().is_some());
    harness.state_mut().set_statistics_open(true);
    harness.run_steps(4);
    save(&mut harness, "none");
    // The dock dragged from 340 points to about the narrowest it goes,
    // 300, where it stays for the pictures after.
    drag_dock(&mut harness, 36.0);

    told.borrow_mut().push(Event::Picked(FileKind::Image, frog));
    planned(&mut harness);
    harness.get_by_label_contains("Layers (").click();
    harness.run_steps(6);
    save(&mut harness, "flat");
    harness.get_by_label_contains("Layers (").click();

    harness.state_mut().settings_mut().order = Order::Slabs;
    harness.state_mut().settings_mut().cover = vec![1];
    planned(&mut harness);
    save(&mut harness, "flat-slabs");
    harness.state_mut().settings_mut().order = Order::default();
    harness.state_mut().settings_mut().cover = Vec::new();

    harness.state_mut().settings_mut().mode = Mode::Relief;
    planned(&mut harness);
    save(&mut harness, "relief");

    harness.state_mut().settings_mut().mode = Mode::RearLit;
    planned(&mut harness);
    save(&mut harness, "rear-lit");
    harness.state_mut().settings_mut().mode = Mode::Flat;

    let Some(mask) = frog_mask() else {
        println!("no subject mask: set PHOTOGEN_APP_MASK; the level and the cutout are not drawn");
        return;
    };
    harness.state_mut().open_mask(mask);
    step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);

    // The subject on a level of its own filaments, which pauses, on a
    // printer that feeds one nozzle.
    harness.state_mut().settings_mut().cutout = false;
    harness.state_mut().subject_as_level();
    let library = harness.state().library().unwrap().clone();
    let label = |query: &str| library.filaments[library.find(query).unwrap()].label();
    let own = ["cotton white", "translucent yellow", "polyterra army dark green"].map(label);
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    harness.state_mut().set_level_filaments(0, &own, Some(&label("cotton white")));
    harness.state_mut().set_printer(photogen_core::printer::template("x1c").unwrap().printer.clone());
    let least = harness.state_mut().level_least_mm()[0].unwrap_or(1.0);
    harness.state_mut().set_level(0, "Subject", least.max(1.0));
    planned(&mut harness);
    // A level made opens the dock on the levels; back to the statistics.
    harness.state_mut().set_statistics_open(true);
    harness.run_steps(6);
    save(&mut harness, "level-pauses");

    // The subject cut out, with a border, hung by a hole.
    harness.state_mut().remove_level(0);
    harness.state_mut().set_printer(photogen_core::printer::SNAPMAKER_U1);
    harness.state_mut().settings_mut().cutout = true;
    harness.state_mut().settings_mut().border_mm = 1.2;
    harness.state_mut().settings_mut().hang = Hang::Hole;
    planned(&mut harness);
    harness.state_mut().set_statistics_open(true);
    harness.run_steps(6);
    save(&mut harness, "cutout-hole");
    // One in the settings, one in the statistics.
    assert_eq!(harness.query_all_by_label("Cutout section").count(), 2);
}
