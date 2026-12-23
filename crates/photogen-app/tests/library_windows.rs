//! Pictures of the filament windows in the states the gallery does not
//! show: the suggestions asked what could be bought, the library window
//! with TD1S readings arriving and a removal to confirm, the form of a
//! filament being changed and of one being added from readings, the
//! window offering better values, and the library window with no library.
//! They need the frog photo and the library the desktop reads, which is
//! only read: the windows work on a copy of it under out/. So they run
//! only when asked:
//!
//! ```sh
//! cargo test --release -p photogen-app --test library_windows -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/ui/library-windows/`.
#![cfg(not(target_arch = "wasm32"))]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut, MeterNews};
use photogen_app::maps::{Made, MapJob, ModelState, ModelUse};
use photogen_app::native::Native;
use photogen_app::pick::{PickJob, UsePick};
use photogen_app::suggestions::SuggestJob;
use photogen_core::filament::{Library, Reading};
use photogen_core::job::Settings;
use photogen_models::{Click, ModelFile};

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Where the pictures and the copy of the library go.
fn out() -> PathBuf {
    repository().join("out/ui/library-windows")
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

/// The desktop's host, except that it writes a library only under out/,
/// says the TD1S meter can be read without listening for one (the
/// readings are handed over by hand), and keeps its own library in a
/// folder of its own under out/.
struct Copying {
    native: Native,
    told: Rc<RefCell<Vec<Event>>>,
}

impl Host for Copying {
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
        Some(out().join("own/library.json"))
    }
    fn hueforge_library_path(&self) -> Option<PathBuf> {
        self.native.hueforge_library_path()
    }
    fn start_library(&mut self, _: Library, _: PathBuf) {
        self.told.borrow_mut().push(Event::LibraryStarted(Err("not written while taking pictures".into())));
    }
    // Only the copy under out/ is written.
    fn save_library(&mut self, library: Library, path: PathBuf) {
        match path.starts_with(out()) {
            true => self.native.save_library(library, path),
            false => self.told.borrow_mut().push(Event::LibrarySaved(Err("not written while taking pictures".into()))),
        }
    }
    fn read_library_file(&mut self, path: PathBuf) {
        self.native.read_library_file(path);
    }
    fn can_read_meter(&self) -> bool {
        true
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
    std::fs::create_dir_all(out()).unwrap();
    let path = out().join(format!("{}x{}-{name}.png", size[0], size[1]));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

/// A TD1S reading as the meter's host would hand it over.
fn reading(td_mm: f64, hex: &str, n: usize) -> Event {
    let color = photogen_core::color::parse_hex(hex).unwrap();
    let line = format!("585621260{n},,,,{td_mm},{}", &hex[1..]);
    Event::Meter(MeterNews::Reading(Reading { td_mm, color, taken: "2026-12-23T10:00:00Z".into(), line }))
}

/// The screen in a window of `size`, planning from `library` with the
/// project's calibration, and the events to hand it.
fn screen(size: [f32; 2], library: &Path, image: Option<PathBuf>, filaments: Vec<String>) -> (Harness<'static, App>, Rc<RefCell<Vec<Event>>>) {
    let told = Rc::new(RefCell::new(Vec::new()));
    let startup = Startup {
        image,
        library: Some(library.to_path_buf()),
        calibration: Some(repository().join("calibration.json")),
        filaments,
        ..Startup::default()
    };
    let handed = told.clone();
    let harness = Harness::builder().with_size(vec2(size[0], size[1])).wgpu().build_eframe(move |cc| {
        let host = Copying { native: Native::new(cc.egui_ctx.clone()), told: handed };
        let mut app = App::new(Box::new(host), None, startup);
        app.close_wizard();
        app
    });
    (harness, told)
}

/// Each state at 1024 x 700, the smallest window the gallery draws, and
/// at 1600 x 1000.
#[test]
#[ignore = "needs the frog photo and the library the desktop reads; see the module's comment"]
fn pictures() {
    let source = photogen_io::default_library_path().expect("a library on this machine");
    let mut library = photogen_io::read_library(&source).expect("the library the desktop reads");
    library.filaments.retain(|f| f.owned);
    let frog = frog().expect("the frog photo, or PHOTOGEN_APP_IMAGE");
    for size in [[1024.0, 700.0], [1600.0, 1000.0]] {
        // A fresh copy each time, so that readings kept start from none.
        let copy = out().join(format!("library-{}x{}.json", size[0], size[1]));
        let _ = std::fs::remove_file(&copy);
        std::fs::create_dir_all(out()).unwrap();
        photogen_io::save_library(&library, &copy).unwrap();

        // The suggestions, asked what could be bought.
        let filaments = FILAMENTS.split(',').map(String::from).collect();
        let (mut harness, told) = screen(size, &copy, Some(frog.clone()), filaments);
        step_until(&mut harness, Duration::from_secs(300), App::planned_and_current);
        harness.state_mut().ask_what_to_buy(true);
        harness.state_mut().open_suggestions();
        step_until(&mut harness, Duration::from_secs(300), |app| app.suggestion_seconds().is_some());
        harness.run_steps(4);
        save(&mut harness, size, "suggestions-buying");
        harness.state_mut().close_windows();

        // The library window; a filament with no readings yet chosen for
        // them, and three readings that do not yet agree.
        let filaments = &harness.state().library().unwrap().filaments;
        let first = filaments.iter().find(|f| f.readings.is_empty()).unwrap_or(&filaments[0]).clone();
        let before = first.readings.len();
        harness.state_mut().open_library_window(false);
        harness.state_mut().read_meter_into(&first.brand, &first.name);
        let kept = |app: &App, n: usize| {
            let library = app.library().unwrap();
            library.filaments[library.position(&first.brand, &first.name).unwrap()].readings.len() == before + n
        };
        let td = first.td_mm;
        for (n, (td, hex)) in [(td, "#ece8dc"), (td * 3.0 + 1.0, "#665e96"), (td, "#ebe7db")].into_iter().enumerate() {
            told.borrow_mut().push(reading(td, hex, n));
            harness.run_steps(5);
            step_until(&mut harness, Duration::from_secs(20), |app| kept(app, n + 1));
        }
        save(&mut harness, size, "library-td1s-unsettled");
        told.borrow_mut().push(reading(td + 0.1, "#ece8dc", 3));
        step_until(&mut harness, Duration::from_secs(20), |app| kept(app, 4));
        save(&mut harness, size, "library-td1s-settled");

        // A filament's removal, asked from its row and waiting to be confirmed.
        let last = harness.state().library().unwrap().filaments.last().unwrap().label();
        harness.get_by_label(&format!("Remove {last}…")).scroll_to_me();
        harness.run_steps(3);
        harness.get_by_label(&format!("Remove {last}…")).click();
        harness.run_steps(3);
        save(&mut harness, size, "library-remove");
        harness.get_by_label("Keep").click();
        harness.run_steps(2);

        // The form of a filament being changed, a reading offered in it.
        harness.state_mut().edit_filament(&first.label());
        told.borrow_mut().push(reading(td, "#ece8dc", 4));
        harness.run_steps(6);
        save(&mut harness, size, "form-edit");
        harness.state_mut().close_windows();
        harness.run_steps(2);

        // A new filament's form, filled once three readings agree.
        harness.state_mut().open_library_window(true);
        for (n, (td, hex)) in [(5.2, "#3fa0d8"), (5.3, "#3fa1d8"), (100.0, "#5b486d"), (5.2, "#40a0d9")].into_iter().enumerate() {
            told.borrow_mut().push(reading(td, hex, n));
            harness.run_steps(2);
        }
        harness.run_steps(4);
        save(&mut harness, size, "form-add");
        harness.state_mut().close_windows();
        harness.run_steps(2);

        // The filaments offered better values.
        harness.state_mut().open_update_values();
        harness.run_steps(6);
        println!("offered {} better values", harness.state().update_rows().len());
        save(&mut harness, size, "update");
        harness.state_mut().close_windows();

        // No library at all.
        told.borrow_mut().push(Event::NoLibrary);
        harness.state_mut().open_library_window(false);
        harness.run_steps(6);
        save(&mut harness, size, "library-none");
    }
}
