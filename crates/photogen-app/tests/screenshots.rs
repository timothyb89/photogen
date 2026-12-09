//! Pictures of the screen with real plans on it, for looking at the layout.
//! They need a photo, its depth map, a mask of its subject and HueForge's
//! library on this machine, so they run only when asked:
//!
//! ```sh
//! PHOTOGEN_APP_IMAGE=photo.jpg PHOTOGEN_APP_DEPTH=depth.png PHOTOGEN_APP_MASK=mask.png \
//!   cargo test --release -p photogen-app --test screenshots -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/app/`. Every one is also checked for
//! controls a screen reader could not name.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::crop::Handle;
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job};
use photogen_app::native::Native;
use photogen_app::pictures::Picture;
use photogen_app::suggestions::SuggestJob;
use photogen_app::view::View;
use photogen_core::filament::Library;
use photogen_core::job::{Mode, Settings};
use photogen_core::printer::SNAPMAKER_U1;
use photogen_core::watch::Stage;

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The desktop's host, except that a plan can be held back instead of run,
/// and stages reported for it by hand: a plan caught mid-run, every time.
struct Holding {
    native: Native,
    hold: Rc<Cell<bool>>,
    held: Rc<RefCell<Option<Job>>>,
    told: Rc<RefCell<Vec<Event>>>,
}

impl Host for Holding {
    fn pick(&mut self, kind: FileKind) {
        self.native.pick(kind);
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
    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
        self.native.load_library(library, calibration);
    }
    fn load_settings(&mut self, path: PathBuf) {
        self.native.load_settings(path);
    }
    fn save_settings(&mut self, settings: &Settings) {
        self.native.save_settings(settings);
    }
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
    // The user's own library is never written by taking pictures.
    fn save_library(&mut self, _: Library, _: PathBuf) {
        self.told.borrow_mut().push(Event::LibrarySaved(Err("not written while taking screenshots".into())));
    }
    fn import_library(&mut self, _: PathBuf, _: PathBuf, _: bool) {
        self.told.borrow_mut().push(Event::LibraryImported(Err("not written while taking screenshots".into())));
    }
    fn suggest(&mut self, job: SuggestJob) {
        self.native.suggest(job);
    }
    fn poll(&mut self) -> Vec<Event> {
        let mut events = self.native.poll();
        events.append(&mut self.told.borrow_mut());
        events
    }
}

/// The screen, and the handles that hold its plans back.
struct Screen {
    harness: Harness<'static, App>,
    hold: Rc<Cell<bool>>,
    held: Rc<RefCell<Option<Job>>>,
    told: Rc<RefCell<Vec<Event>>>,
}

fn screen(startup: Startup) -> Screen {
    let (hold, held, told) = (Rc::new(Cell::new(false)), Rc::new(RefCell::new(None)), Rc::new(RefCell::new(Vec::new())));
    let host = (hold.clone(), held.clone(), told.clone());
    let harness = Harness::builder().with_size(vec2(1600.0, 1000.0)).wgpu().build_eframe(move |cc| {
        let native = Native::new(cc.egui_ctx.clone(), SNAPMAKER_U1);
        let host = Holding { native, hold: host.0, held: host.1, told: host.2 };
        App::new(Box::new(host), SNAPMAKER_U1, None, startup)
    });
    Screen { harness, hold, held, told }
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
    harness.run_steps(3);
}

/// Steps the screen until the plan of its current inputs is on it.
fn wait_for_plan(harness: &mut Harness<'_, App>) {
    step_until(harness, Duration::from_secs(300), App::planned_and_current);
}

fn save(harness: &mut Harness<'_, App>, name: &str) {
    harness.check_accessibility();
    let dir = repository().join("out/app");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

#[test]
#[ignore = "needs a photo, its maps and HueForge's library; see the module's comment"]
fn screenshots() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let depth = std::env::var("PHOTOGEN_APP_DEPTH").ok().map(PathBuf::from);
    let mask = std::env::var("PHOTOGEN_APP_MASK").ok().map(PathBuf::from);
    let startup = Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, hold, held, told } = screen(startup);

    // The default flat plan, as `simulate` makes it with no maps.
    wait_for_plan(&mut harness);
    for line in harness.state().report().unwrap().lines() {
        println!("{line}");
    }
    save(&mut harness, "flat");

    // The statistics, opened; they start closed.
    harness.state_mut().set_statistics_open(true);
    harness.run_steps(20);
    save(&mut harness, "flat-statistics");
    harness.state_mut().set_statistics_open(false);
    harness.run_steps(20);

    // Choosing the crop, caught while its corner is dragged.
    harness.state_mut().set_cropping(true);
    harness.state_mut().begin_crop_drag(Handle::BottomRight);
    harness.state_mut().move_crop_drag(vec2(-0.3, -0.15));
    harness.run_steps(3);
    save(&mut harness, "crop-adjusting");
    harness.state_mut().end_crop_drag();
    harness.state_mut().set_cropping(false);
    wait_for_plan(&mut harness);
    save(&mut harness, "cropped");
    harness.state_mut().settings_mut().crop = None;
    wait_for_plan(&mut harness);

    // Close on the frog's eye, where each printed pixel should be a block.
    harness.state_mut().show_pictures(Picture::Source, Picture::Errors);
    harness.state_mut().set_view(View { scale: 10.0, center: [0.35, 0.53] });
    harness.run_steps(2);
    save(&mut harness, "flat-zoomed-errors");
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    harness.state_mut().set_view(View::FIT);

    harness.state_mut().set_framed(true);
    harness.state_mut().export(Some(repository().join("out/app/frog.3mf")));
    step_until(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some());
    assert_eq!(harness.state().export_result(), Some(Ok(())));
    save(&mut harness, "flat-exported");
    harness.state_mut().close_export_report();

    // Filament sets suggested for the whole frog, from the owned filaments.
    harness.state_mut().open_suggestions();
    step_until(&mut harness, Duration::from_secs(300), |app| app.suggestion_seconds().is_some());
    println!("suggestions ranked in {:.1} s", harness.state().suggestion_seconds().unwrap());
    for s in harness.state().suggestions().unwrap_or_default() {
        let names: Vec<&str> = s.set.iter().map(|m| m.label.as_str()).collect();
        println!("  {:5.1}  {} (base {})", s.score, names.join(", "), s.base);
    }
    save(&mut harness, "suggestions");
    harness.state_mut().close_windows();

    // The library: HueForge's here, read as the fallback, with the offer to
    // make one's own; then the form to change a filament.
    harness.state_mut().open_library_window(false);
    harness.run_steps(4);
    save(&mut harness, "library");
    let black = harness.state().library().unwrap().filaments.iter().find(|f| f.name == "Charcoal Black").unwrap().label();
    harness.state_mut().edit_filament(&black);
    harness.run_steps(4);
    save(&mut harness, "library-edit");
    harness.state_mut().close_windows();
    harness.state_mut().open_library_window(true);
    harness.run_steps(4);
    save(&mut harness, "library-add");
    harness.state_mut().close_windows();
    harness.run_steps(2);

    // A plan held mid-run, with the stage it has reached in the status line.
    hold.set(true);
    harness.state_mut().settings_mut().dither = 0.25;
    step_until(&mut harness, Duration::from_secs(10), |_| held.borrow().is_some());
    let job = held.borrow_mut().take().unwrap();
    told.borrow_mut().push(Event::Stage { ticket: job.ticket, stage: Stage::Stacks });
    harness.run_steps(3);
    assert!(harness.state().planning_words().contains("choosing a stack"));
    save(&mut harness, "planning-stage");
    // Changing a setting now stops the held plan; tell the screen it stopped.
    hold.set(false);
    harness.state_mut().settings_mut().dither = 0.0;
    harness.run_steps(3);
    told.borrow_mut().push(Event::Stopped { ticket: job.ticket });
    wait_for_plan(&mut harness);

    if let Some(depth) = depth {
        // A depth map brings the texture height `simulate --depth` uses.
        harness.state_mut().open_depth(depth);
        step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().0);
        wait_for_plan(&mut harness);
        harness.state_mut().show_pictures(Picture::Source, Picture::Shaded);
        harness.run_steps(2);
        save(&mut harness, "textured-shaded");
        for line in harness.state().report().unwrap().lines().iter().take(7) {
            println!("{line}");
        }

        harness.state_mut().show_pictures(Picture::Height, Picture::Layer);
        harness.state_mut().show_layer(8);
        harness.state_mut().set_statistics_open(true);
        harness.run_steps(20);
        harness.get_by_label_contains("Layers (").click();
        harness.run_steps(4);
        save(&mut harness, "textured-layers");
        harness.get_by_label_contains("Layers (").click();
        harness.state_mut().set_statistics_open(false);
        harness.run_steps(20);
        harness.state_mut().settings_mut().texture_mm = 0.0;
    }

    if let Some(mask) = mask {
        harness.state_mut().open_mask(mask);
        step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);
        harness.state_mut().settings_mut().border_mm = 2.0;
        wait_for_plan(&mut harness);
        harness.state_mut().show_pictures(Picture::Cutout, Picture::Predicted);
        harness.run_steps(2);
        save(&mut harness, "cutout-border");
        // Sized by the subject, the whole image's crop becomes the area searched.
        harness.state_mut().settings_mut().fit_to_subject = true;
        wait_for_plan(&mut harness);
        harness.state_mut().show_pictures(Picture::Predicted, Picture::Layer);
        harness.state_mut().show_layer(0);
        harness.run_steps(2);
        save(&mut harness, "cutout-fitted-layers");
        harness.state_mut().settings_mut().fit_to_subject = false;
        for line in harness.state().report().unwrap().lines() {
            println!("{line}");
        }
        harness.state_mut().settings_mut().cutout = false;
        harness.state_mut().settings_mut().border_mm = 0.0;
    }

    harness.state_mut().settings_mut().mode = Mode::Relief;
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    wait_for_plan(&mut harness);
    save(&mut harness, "relief");
    harness.state_mut().show_pictures(Picture::Ramps, Picture::Shaded);
    harness.run_steps(2);
    save(&mut harness, "relief-ramps");

    // The first run, with no library at all: told so, as the host would.
    told.borrow_mut().push(Event::NoLibrary);
    harness.run_steps(4);
    save(&mut harness, "first-run");
}
