//! Pictures of the screen with real plans on it, for looking at the layout.
//! They need a photo, its depth map, a mask of its subject and HueForge's
//! library on this machine, so they run only when asked:
//!
//! ```sh
//! PHOTOGEN_APP_IMAGE=photo.jpg PHOTOGEN_APP_DEPTH=depth.png PHOTOGEN_APP_MASK=mask.png \
//!   cargo test --release -p photogen-app --test screenshots -- --ignored --nocapture
//! ```
//!
//! `picking` needs only the photo, the click model and HueForge's library;
//! its clicks are on the frog photo unless PHOTOGEN_APP_PICK gives others.
//! The pictures are written to `out/app/`. Every one is also checked for
//! controls a screen reader could not name. `gallery` is apart: it writes
//! the same surfaces at three window sizes to `out/ui/gallery/`, for
//! comparing a change to the layout, and finds no control by its label.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::epaint::{ClippedShape, TessellationOptions, Tessellator};
use eframe::egui::{self, PointerButton, Pos2, Rect, Shape, TextureId, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, GuideStep, PickTool, Startup};
use photogen_core::printer::{SNAPMAKER_U1, template};
use photogen_app::crop::Handle;
use photogen_app::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut, MeterNews};
use photogen_app::maps::{Made, MapJob, MapKind, ModelState, ModelUse};
use photogen_app::native::Native;
use photogen_app::pick::{ForLevel, PickJob, Sight, Target, UsePick};
use photogen_app::pictures::Picture;
use photogen_app::solid::{Camera, Orbit, Projection, Solid};
use photogen_app::suggestions::SuggestJob;
use photogen_app::view::View;
use photogen_core::export::{CornerShift, EMPTY, PrintVolume, VolumeLayer};
use photogen_core::filament::{Library, Taken};
use photogen_core::job::{Mode, Settings};
use photogen_core::raster::LinearImage;
use photogen_core::cutout::{BorderHeight, Hang};
use photogen_core::texture::Steep;
use photogen_core::watch::Stage;
use photogen_models::{Click, ModelFile, Step};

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
    /// Says the models are not on this machine, to show the question asked
    /// before fetching one.
    fresh: Rc<Cell<bool>>,
    /// A newcomer's machine: the user's own library is kept in this folder
    /// under out/, with no HueForge and no calibration to find.
    newcomer: Option<PathBuf>,
}

impl Holding {
    fn newcomers_library(&self) -> Option<PathBuf> {
        self.newcomer.as_ref().map(|dir| dir.join("library.json"))
    }
}

impl Host for Holding {
    fn pick(&mut self, kind: FileKind) {
        self.native.pick(kind);
    }
    fn open_dropped(&mut self, file: eframe::egui::DroppedFileHandle) {
        self.native.open_dropped(file);
    }
    fn export_library(&mut self, library: Library) {
        self.native.export_library(library);
    }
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
            (None, Some(own)) if !own.exists() => self.told.borrow_mut().push(Event::NoLibrary),
            (None, Some(own)) => self.native.load_library(Some(own), calibration),
            (library, _) => self.native.load_library(library, calibration),
        }
    }
    fn load_settings(&mut self, path: PathBuf) {
        self.native.load_settings(path);
    }
    fn save_settings(&mut self, settings: &Settings) {
        self.native.save_settings(settings);
    }
    fn default_calibration(&self) -> Option<PathBuf> {
        match self.newcomer {
            Some(_) => None,
            None => self.native.default_calibration(),
        }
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
        self.newcomers_library().or_else(|| self.native.own_library_path())
    }
    fn hueforge_library_path(&self) -> Option<PathBuf> {
        match self.newcomer {
            Some(_) => None,
            None => self.native.hueforge_library_path(),
        }
    }
    // Only a newcomer's library, under out/, is made.
    fn start_library(&mut self, library: Library, into: PathBuf) {
        match into.starts_with(repository().join("out")) {
            true => self.native.start_library(library, into),
            false => self.told.borrow_mut().push(Event::LibraryStarted(Err("not written while taking screenshots".into()))),
        }
    }
    // The user's own library is never written by taking pictures; a copy
    // made for them under out/ is.
    fn save_library(&mut self, library: Library, path: PathBuf) {
        match path.starts_with(repository().join("out")) {
            true => self.native.save_library(library, path),
            false => self.told.borrow_mut().push(Event::LibrarySaved(Err("not written while taking screenshots".into()))),
        }
    }
    fn read_library_file(&mut self, path: PathBuf) {
        self.native.read_library_file(path);
    }
    fn can_read_meter(&self) -> bool {
        self.native.can_read_meter()
    }
    fn watch_meter(&mut self, port: Option<String>) {
        self.native.watch_meter(port);
    }
    fn stop_meter(&mut self) {
        self.native.stop_meter();
    }
    fn import_library(&mut self, _: PathBuf, _: PathBuf, _: bool) {
        self.told.borrow_mut().push(Event::LibraryImported(Err("not written while taking screenshots".into())));
    }
    fn suggest(&mut self, job: SuggestJob) {
        self.native.suggest(job);
    }
    fn model_state(&self, model: &'static ModelFile) -> ModelState {
        let state = self.native.model_state(model);
        ModelState { cached: state.cached && !self.fresh.get(), ..state }
    }
    fn make_map(&mut self, job: MapJob) {
        self.native.make_map(job);
    }
    fn stop_map(&mut self, ticket: u64) {
        self.native.stop_map(ticket);
    }
    fn save_map(&mut self, map: Made, name: String) {
        self.native.save_map(map, name);
    }
    fn see_for_picking(&mut self, job: PickJob) {
        self.native.see_for_picking(job);
    }
    fn stop_seeing(&mut self, ticket: u64) {
        self.native.stop_seeing(ticket);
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
    fn save_levels(&mut self, levels: LevelsOut, name: String) {
        self.native.save_levels(levels, name);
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
    fresh: Rc<Cell<bool>>,
}

fn screen(startup: Startup) -> Screen {
    screen_at(startup, 1.0)
}

/// The window's size, in points, unless a picture asks for another.
const WINDOW: [f32; 2] = [1600.0, 1000.0];

/// The screen drawn at `pixels_per_point` pixels to a point.
fn screen_at(startup: Startup, pixels_per_point: f32) -> Screen {
    screen_for(startup, pixels_per_point, None, WINDOW)
}

/// The screen in a window of `size` points, as a smaller window or a
/// browser's tab might be.
fn screen_sized(startup: Startup, size: [f32; 2]) -> Screen {
    screen_for(startup, 1.0, None, size)
}

/// The screen as a newcomer sees it, their own library kept in `dir`.
fn newcomers_screen(dir: PathBuf) -> Screen {
    screen_for(Startup::default(), 1.0, Some(dir), WINDOW)
}

fn screen_for(startup: Startup, pixels_per_point: f32, newcomer: Option<PathBuf>, size: [f32; 2]) -> Screen {
    let (hold, held, told) = (Rc::new(Cell::new(false)), Rc::new(RefCell::new(None)), Rc::new(RefCell::new(Vec::new())));
    let fresh = Rc::new(Cell::new(false));
    let host = (hold.clone(), held.clone(), told.clone(), fresh.clone(), newcomer);
    let builder = Harness::builder().with_size(vec2(size[0], size[1])).with_pixels_per_point(pixels_per_point);
    let harness = builder.wgpu().build_eframe(move |cc| {
        let native = Native::new(cc.egui_ctx.clone());
        let newcomer = host.4.is_some();
        let host = Holding { native, hold: host.0, held: host.1, told: host.2, fresh: host.3, newcomer: host.4 };
        let mut app = App::new(Box::new(host), None, startup);
        // Only a newcomer's screen is a first run, which the set-up guide opens for.
        if !newcomer {
            app.close_wizard();
        }
        app
    });
    Screen { harness, hold, held, told, fresh }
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
    let Screen { mut harness, hold, held, told, fresh } = screen(startup);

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

        // The textured print as a solid, from the first view and from the
        // back right with its heights stretched; and how long the solid
        // takes to build and to draw.
        harness.state_mut().show_pictures(Picture::Predicted, Picture::Solid);
        harness.run_steps(2);
        save(&mut harness, "textured-3d");
        harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 3.6, tilt: 0.6, ..Camera::START }, exaggeration: 5.0 });
        harness.run_steps(2);
        save(&mut harness, "textured-3d-turned");
        harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.3, tilt: 0.5, zoom: 6.0, ..Camera::START }, exaggeration: 3.0 });
        harness.run_steps(2);
        save(&mut harness, "textured-3d-close");
        time_solid(&mut harness);
        harness.state_mut().set_orbit(Orbit::default());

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

        // Taller texture, with steep parts as slopes, cliffs and cliffs on
        // the picture's edges, as a solid from the front left.
        harness.state_mut().settings_mut().texture_mm = 3.0;
        for (steep, name) in [(Steep::Slope, "slope"), (Steep::Cliff, "cliff"), (Steep::Edge, "edge")] {
            harness.state_mut().settings_mut().texture_steep = steep;
            wait_for_plan(&mut harness);
            harness.state_mut().show_pictures(Picture::Shaded, Picture::Solid);
            harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.5, tilt: 0.6, zoom: 2.5, ..Camera::START }, exaggeration: 1.0 });
            harness.run_steps(2);
            save(&mut harness, &format!("textured-3mm-{name}-3d"));
        }
        harness.state_mut().settings_mut().texture_steep = Steep::default();
        harness.state_mut().set_orbit(Orbit::default());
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
        harness.state_mut().show_pictures(Picture::Predicted, Picture::Solid);
        harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 5.6, tilt: 0.55, ..Camera::START }, exaggeration: 3.0 });
        harness.run_steps(2);
        save(&mut harness, "cutout-3d");

        // A textured cutout sized by its subject, its border seen from the
        // side low down: following the subject, at half its rise, and level.
        if harness.state().maps_loaded().0 {
            let s = harness.state_mut().settings_mut();
            (s.texture_mm, s.fit_to_subject, s.width_mm, s.border_mm) = (2.1, true, 100.0, 1.5);
            for (height, rise, name) in [(BorderHeight::Follow, 1.0, "follow"), (BorderHeight::Follow, 0.5, "follow-half"), (BorderHeight::Level, 1.0, "level")] {
                (harness.state_mut().settings_mut().border_height, harness.state_mut().settings_mut().border_rise) = (height, rise);
                wait_for_plan(&mut harness);
                harness.state_mut().show_pictures(Picture::Shaded, Picture::Solid);
                harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.15, tilt: 0.25, zoom: 1.6, ..Camera::START }, exaggeration: 3.0 });
                harness.run_steps(2);
                save(&mut harness, &format!("cutout-border-{name}-3d"));
                println!("border {name}: {}", harness.state().report().unwrap().lines()[0]);
            }
            // Hung by a loop, a tab and a hole above the subject's centre, seen
            // close from behind, where the loop or tab joins the border.
            (harness.state_mut().settings_mut().border_height, harness.state_mut().settings_mut().border_rise) = (BorderHeight::Follow, 1.0);
            for (hang, name) in [(Hang::Loop, "loop"), (Hang::Tab, "tab"), (Hang::Hole, "hole")] {
                harness.state_mut().settings_mut().hang = hang;
                wait_for_plan(&mut harness);
                harness.state_mut().show_pictures(Picture::Shaded, Picture::Solid);
                // The loop is at the middle of the piece's top edge: below
                // the middle of the pane seen from behind, above it from in front.
                let view = |turn: f32, tilt: f32, zoom: f32, shift: f32| Camera { turn, tilt, zoom, shift: vec2(0.0, shift) };
                let views = [view(std::f32::consts::PI, 0.45, 3.0, -155.0), view(std::f32::consts::PI, 0.3, 6.0, -210.0), view(0.0, 0.45, 3.0, 155.0)];
                for (i, camera) in views.into_iter().enumerate() {
                    harness.state_mut().set_orbit(Orbit { camera, exaggeration: 1.0 });
                    harness.run_steps(2);
                    save(&mut harness, &format!("cutout-{name}-3d-{i}"));
                }
                let report = harness.state().report().unwrap().lines();
                println!("{name}: {}", report[0]);
                for line in report.iter().filter(|l| l.starts_with("Hangs by") || l.starts_with("Total")) {
                    println!("{name}: {line}");
                }
            }
            // Placing it by a click on the picture.
            harness.state_mut().set_placing(true);
            harness.state_mut().place_hang([0.6, 0.3]);
            harness.run_steps(4);
            save(&mut harness, "cutout-place");
            harness.state_mut().set_placing(false);
            harness.state_mut().settings_mut().hang_at = None;
            // A tab on a level border, flush with it, from behind.
            (harness.state_mut().settings_mut().hang, harness.state_mut().settings_mut().border_height) = (Hang::Tab, BorderHeight::Level);
            wait_for_plan(&mut harness);
            harness.state_mut().show_pictures(Picture::Shaded, Picture::Solid);
            let behind = Camera { turn: std::f32::consts::PI, tilt: 0.45, zoom: 3.0, shift: vec2(0.0, -155.0) };
            harness.state_mut().set_orbit(Orbit { camera: behind, exaggeration: 1.0 });
            harness.run_steps(2);
            save(&mut harness, "cutout-tab-level-3d");
            harness.state_mut().settings_mut().border_height = BorderHeight::Follow;
            // On a 0.6 mm base with no texture the tab is as tall as the border,
            // noted as thin under its height control; raised, the border
            // climbs to it.
            let base = harness.state_mut().settings_mut().base_thickness_mm;
            (harness.state_mut().settings_mut().texture_mm, harness.state_mut().settings_mut().base_thickness_mm) = (0.0, 0.6);
            wait_for_plan(&mut harness);
            harness.run_steps(2);
            save(&mut harness, "cutout-tab-flat-thin");
            println!("flat tab: {:?}", harness.state().report().unwrap().hang);
            harness.state_mut().settings_mut().tab_least_mm = Some(1.6);
            wait_for_plan(&mut harness);
            harness.run_steps(2);
            save(&mut harness, "cutout-tab-flat-raised-3d");
            println!("raised tab: {:?}", harness.state().report().unwrap().hang);
            (harness.state_mut().settings_mut().texture_mm, harness.state_mut().settings_mut().tab_least_mm) = (2.1, None);
            harness.state_mut().settings_mut().base_thickness_mm = base;
            // Widths the nozzle prints as one line, noted beside their controls.
            (harness.state_mut().settings_mut().border_mm, harness.state_mut().settings_mut().tab_wall_mm) = (0.5, 0.6);
            harness.state_mut().settings_mut().hole_mm = 1.5;
            harness.run_steps(4);
            save(&mut harness, "cutout-thin-warnings");
            let s = harness.state_mut().settings_mut();
            (s.border_mm, s.tab_wall_mm, s.hole_mm) = (1.5, 2.0, 3.0);
            (harness.state_mut().settings_mut().hang, harness.state_mut().settings_mut().hang_at) = (Hang::None, None);
            let s = harness.state_mut().settings_mut();
            (s.texture_mm, s.fit_to_subject, s.width_mm, s.border_height, s.border_rise) = (0.0, false, 180.0, BorderHeight::Follow, 1.0);
        }
        harness.state_mut().set_orbit(Orbit::default());
        harness.state_mut().settings_mut().cutout = false;
        harness.state_mut().settings_mut().border_mm = 0.0;
    }

    make_maps_here(&mut harness, &fresh);

    harness.state_mut().settings_mut().mode = Mode::Relief;
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    wait_for_plan(&mut harness);
    save(&mut harness, "relief");
    harness.state_mut().show_pictures(Picture::Ramps, Picture::Shaded);
    harness.run_steps(2);
    save(&mut harness, "relief-ramps");
    harness.state_mut().show_pictures(Picture::Predicted, Picture::Solid);
    harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.6, tilt: 0.6, ..Camera::START }, exaggeration: 2.0 });
    harness.run_steps(2);
    save(&mut harness, "relief-3d");
    time_solid(&mut harness);
    time_worst_solid();

    // The first run, with no library at all: told so, as the host would.
    told.borrow_mut().push(Event::NoLibrary);
    harness.run_steps(4);
    save(&mut harness, "first-run");
}

/// Picking the subject by clicking it, with the click model if it is on
/// this machine: the question asked before a first fetch, the photo seen,
/// a click on the frog, on the leaf, and on the leaf with a "not" on the
/// frog, the times from click to tint, and a picked mask used, checked
/// against the plan from its saved PNG. Clicks are made through the
/// screen's own calls, not the pointer. Shares of the frog photo; another
/// photo can be given its own with PHOTOGEN_APP_PICK="x,y;x,y".
#[test]
#[ignore = "needs a photo, the click model and HueForge's library; see the module's comment"]
fn picking() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let points: Vec<(f32, f32)> = std::env::var("PHOTOGEN_APP_PICK")
        .unwrap_or_else(|_| "0.594,0.508;0.105,0.60".into())
        .split(';')
        .map(|p| {
            let (x, y) = p.split_once(',').expect("x,y");
            (x.trim().parse().unwrap(), y.trim().parse().unwrap())
        })
        .collect();
    let (subject, other) = (points[0], points[1]);
    let startup = Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, fresh, .. } = screen(startup);
    wait_for_plan(&mut harness);

    // As it would be on a machine without the model: asked first.
    fresh.set(true);
    harness.state_mut().pick(Target::Subject);
    harness.run_steps(3);
    assert_eq!(harness.state().asking_fetch(), Some(ModelUse::Pick));
    save(&mut harness, "pick-fetch-ask");
    harness.state_mut().answer_fetch(false);
    assert!(harness.state().picking().is_none());
    fresh.set(false);

    let opened = Instant::now();
    harness.state_mut().pick(Target::Subject);
    harness.run_steps(2);
    if harness.state().asking_fetch().is_some() {
        println!("the click model is not on this machine; `photogen object` fetches it");
        harness.state_mut().answer_fetch(false);
        return;
    }
    let ready = |app: &App| matches!(app.picking().map(|p| &p.sight), Some(Sight::Ready(_)));
    step_until(&mut harness, Duration::from_secs(120), ready);
    let seen = opened.elapsed();
    println!("picking: the photo seen {:.2} s after opening, the model loaded first ({:?})", seen.as_secs_f64(), harness.state().picking().unwrap().sight);

    // Each click, timed from the click to the frame that draws its tint.
    let click = |harness: &mut Harness<'_, App>, x: f32, y: f32, object: bool| {
        let clicked = Instant::now();
        harness.state_mut().pick_click(x, y, object);
        let limit = Instant::now() + Duration::from_secs(30);
        while !harness.state().picking().unwrap().current() {
            assert!(Instant::now() < limit, "no answer");
            harness.step();
        }
        harness.step();
        let tinted = clicked.elapsed().as_secs_f64();
        harness.run_steps(2);
        let picking = harness.state().picking().unwrap();
        let (_, answer, guess) = picking.shown().unwrap();
        let shares: Vec<String> = (0..answer.guesses.len()).map(|n| format!("{:.3}", answer.share(n))).collect();
        println!(
            "  click at {x},{y} ({}): tinted {tinted:.3} s after the click, the model {:.3} s; guess {guess}, shares {}",
            if object { "this" } else { "not this" },
            harness.state().pick_seconds().unwrap(),
            shares.join(" ")
        );
        tinted
    };
    let first = click(&mut harness, subject.0, subject.1, true);
    println!("picking: first tint {:.2} s after opening on a new photo", opened.elapsed().as_secs_f64());
    save(&mut harness, "pick-frog");
    harness.state_mut().pick_step(1);
    harness.run_steps(3);
    save(&mut harness, "pick-frog-larger");
    harness.state_mut().pick_clear();
    let leaf = click(&mut harness, other.0, other.1, true);
    save(&mut harness, "pick-leaf");
    let not = click(&mut harness, subject.0, subject.1, false);
    save(&mut harness, "pick-leaf-not-frog");
    // Undone back to the frog alone, which is asked about again.
    let undone = Instant::now();
    for _ in 0..3 {
        harness.state_mut().pick_undo();
    }
    assert_eq!(harness.state().picking().unwrap().clicks(), [Click::on(subject.0, subject.1)], "undone back to the frog");
    while !harness.state().picking().unwrap().current() {
        assert!(undone.elapsed() < Duration::from_secs(30), "no answer");
        harness.step();
    }
    harness.step();
    let again = undone.elapsed().as_secs_f64();
    println!("picking: click to tint {first:.3}, {leaf:.3}, {not:.3} s; undo to tint {again:.3} s");

    // Used: the subject mask, planned as its saved PNG plans.
    harness.state_mut().pick_clear();
    click(&mut harness, subject.0, subject.1, true);
    let used = Instant::now();
    harness.state_mut().use_pick();
    step_until(&mut harness, Duration::from_secs(60), |app| app.picking().is_none());
    println!("picking: the mask at the photo's size in {:.2} s", used.elapsed().as_secs_f64());
    assert_eq!(harness.state().maps_made_here(), (false, true));
    wait_for_plan(&mut harness);
    harness.state_mut().show_pictures(Picture::Cutout, Picture::Predicted);
    harness.run_steps(3);
    save(&mut harness, "pick-used");
    let made = harness.state().report().unwrap().lines();
    let mask_png = repository().join("out/app/picked-mask.png");
    photogen_io::save_mask(harness.state().maps_on_screen().1.unwrap(), &mask_png).unwrap();
    harness.state_mut().open_mask(mask_png);
    step_until(&mut harness, Duration::from_secs(60), |app| app.maps_made_here() == (false, false));
    wait_for_plan(&mut harness);
    assert_eq!(harness.state().report().unwrap().lines(), made, "the saved mask plans the same print");
    println!("the plan from the saved PNG matches the plan from the mask picked here");

    // Opened again on the same photo: nothing to see again.
    let opened = Instant::now();
    harness.state_mut().pick(Target::Subject);
    step_until(&mut harness, Duration::from_secs(60), ready);
    println!("picking: reopened on the same photo, ready in {:.3} s ({:?})", opened.elapsed().as_secs_f64(), harness.state().picking().unwrap().sight);
    // A crop changed underneath: seen again within it, the model kept.
    let changed = Instant::now();
    harness.state_mut().settings_mut().crop = Some([0.3, 0.2, 0.9, 0.85]);
    harness.step();
    step_until(&mut harness, Duration::from_secs(60), ready);
    println!("picking: seen again within a new crop in {:.2} s", changed.elapsed().as_secs_f64());
    click(&mut harness, (subject.0 - 0.3) / 0.6, (subject.1 - 0.2) / 0.65, true);
    save(&mut harness, "pick-cropped");
    harness.state_mut().cancel_picking();
    harness.state_mut().settings_mut().crop = None;
    harness.run_steps(3);
}

/// Picking where one click is not enough: many clicks, on the object and
/// off it, each answered in turn, with how sure the model is and how much
/// it takes after each; the brush painting a part in; the mask used, and
/// opened again as it was left; and a mask touched up. Needs the photo and
/// PHOTOGEN_APP_MARKS, its clicks as "x,y,+;x,y,-;..." in shares of the
/// photo; PHOTOGEN_APP_STROKE, "x,y;x,y;...", is a stroke to paint in.
#[test]
#[ignore = "needs a photo, clicks on it, the click model and a library; see the module's comment"]
fn mending() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let numbers = |text: &str| -> Vec<f32> { text.split(',').take(2).map(|v| v.trim().parse().expect("a share of the photo")).collect() };
    let marks: Vec<(f32, f32, bool)> = std::env::var("PHOTOGEN_APP_MARKS")
        .expect("set PHOTOGEN_APP_MARKS to clicks, as x,y,+;x,y,-")
        .split(';')
        .map(|mark| (numbers(mark)[0], numbers(mark)[1], !mark.trim().ends_with('-')))
        .collect();
    let stroke: Vec<[f32; 2]> = std::env::var("PHOTOGEN_APP_STROKE").map(|s| s.split(';').map(|p| [numbers(p)[0], numbers(p)[1]]).collect()).unwrap_or_default();
    let startup = Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, .. } = screen(startup);
    // Narrow enough for a photo that stands upright to fit the bed.
    harness.state_mut().settings_mut().width_mm = 100.0;
    wait_for_plan(&mut harness);
    harness.state_mut().pick(Target::Subject);
    harness.run_steps(2);
    if harness.state().asking_fetch().is_some() {
        println!("the click model is not on this machine; `photogen object` fetches it");
        harness.state_mut().answer_fetch(false);
        return;
    }
    let ready = |app: &App| matches!(app.picking().map(|p| &p.sight), Some(Sight::Ready(_)));
    step_until(&mut harness, Duration::from_secs(120), ready);
    let answered = |app: &App| app.picking().unwrap().current();
    for (n, &(x, y, object)) in marks.iter().enumerate() {
        let clicked = Instant::now();
        harness.state_mut().pick_click(x, y, object);
        if harness.state().picking().unwrap().has_object_click() {
            step_until(&mut harness, Duration::from_secs(30), answered);
            let picking = harness.state().picking().unwrap();
            let (_, answer, guess) = picking.shown().unwrap();
            println!(
                "{} clicks: confidence {:.2}, {:.1}% of the photo, {:.2} s",
                n + 1,
                answer.guesses[guess].confidence,
                100.0 * answer.share(guess),
                clicked.elapsed().as_secs_f64()
            );
        }
        if [1, 4, 8].contains(&(n + 1)) || n + 1 == marks.len() {
            save(&mut harness, &format!("mend-clicks-{}", n + 1));
        }
    }
    // The brush, with its size on the screen. From the pointer itself
    // first, at the middle of the photo: a drag paints in, a right-drag
    // paints out, each one stroke through where the pointer went; then
    // both are undone.
    harness.state_mut().set_pick_tool(PickTool::Brush);
    harness.run_steps(2);
    let middle = harness.ctx.content_rect().center() + vec2(225.0, 0.0);
    for (button, keep) in [(PointerButton::Primary, true), (PointerButton::Secondary, false)] {
        let press = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        harness.hover_at(middle);
        harness.step();
        harness.event(press(middle, true));
        harness.step();
        for moved in 1..=4 {
            harness.hover_at(middle + vec2(10.0 * moved as f32, 5.0 * moved as f32));
            harness.step();
        }
        harness.event(press(middle + vec2(40.0, 20.0), false));
        harness.step();
        let picking = harness.state().picking().unwrap();
        let drawn = picking.marks().strokes.last().expect("the drag made a stroke");
        assert!(drawn.keep == keep && drawn.points.len() >= 4 && !picking.stroking(), "{drawn:?}");
        println!("a {button:?} drag: a stroke of {} points, radius {:.3}, painting {}", drawn.points.len(), drawn.radius, if keep { "in" } else { "out" });
    }
    assert_eq!(harness.state().picking().unwrap().marks().strokes.len(), 2);
    harness.state_mut().pick_undo();
    harness.state_mut().pick_undo();
    harness.remove_cursor();
    if !stroke.is_empty() {
        harness.state_mut().pick_stroke(&stroke, true);
    }
    harness.run_steps(3);
    save(&mut harness, "mend-brush");
    let marked = harness.state().picking().unwrap().marks().clone();
    harness.state_mut().use_pick();
    step_until(&mut harness, Duration::from_secs(60), |app| app.picking().is_none());
    wait_for_plan(&mut harness);
    save(&mut harness, "mend-used");

    // Opened again, it is as it was left, with nothing asked of the model.
    assert!(harness.state().subject_pick_kept());
    harness.state_mut().pick(Target::Subject);
    step_until(&mut harness, Duration::from_secs(120), ready);
    let picking = harness.state().picking().unwrap();
    assert!(picking.marks() == &marked && picking.current() && !picking.answering());
    save(&mut harness, "mend-opened-again");
    harness.state_mut().cancel_picking();

    // Touched up: the mask as it is, with a stroke painting part of it out.
    harness.state_mut().pick(Target::Mend);
    step_until(&mut harness, Duration::from_secs(120), ready);
    harness.state_mut().set_pick_tool(PickTool::Brush);
    if let (Some(&from), Some(&to)) = (stroke.first(), stroke.last()) {
        harness.state_mut().pick_stroke(&[from, to], false);
    }
    harness.run_steps(3);
    save(&mut harness, "mend-touch-up");
    harness.state_mut().use_pick();
    assert!(harness.state().picking().is_none() && !harness.state().subject_pick_kept());
}

/// Objects on levels made by clicking them, with the click model if it is
/// on this machine: on the frog photo, a "leaf" level from two picks (its
/// upper part, then its lower part added) and a "frog" level over it, at 1
/// and 2 mm; the list, the tints while picking, the picture of the levels
/// and the 3D view. The plan's statistics are written to
/// `out/app/levels/app-*.txt`, with the masks as PNGs and the levels file
/// beside them and the 3MF, for `photogen simulate --level` and `--levels`
/// to plan from; the levels file is opened again here and must plan the
/// same. With PHOTOGEN_APP_DEPTH and PHOTOGEN_APP_MASK, the same with
/// texture over each level, and cut out.
#[test]
#[ignore = "needs a photo, the click model and HueForge's library; see the module's comment"]
fn levels() {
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
    let Screen { mut harness, .. } = screen(startup);
    wait_for_plan(&mut harness);
    let dir = repository().join("out/app/levels");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // One picking: the photo seen, each click answered, the guess used.
    let pick = |harness: &mut Harness<'_, App>, for_level: ForLevel, clicks: &[(f32, f32)], picture: &str| {
        let opened = Instant::now();
        harness.state_mut().pick_level(for_level);
        harness.run_steps(2);
        let ready = |app: &App| matches!(app.picking().map(|p| &p.sight), Some(Sight::Ready(_)));
        step_until(harness, Duration::from_secs(120), ready);
        for &(x, y) in clicks {
            harness.state_mut().pick_click(x, y, true);
            step_until(harness, Duration::from_secs(30), |app| app.picking().unwrap().current());
        }
        let (_, answer, guess) = harness.state().picking().unwrap().shown().map(|(r, a, g)| (r, a.clone(), g)).unwrap();
        println!("picked at {clicks:?}: the model's guess {guess}, {:.1}% of the photo, {:.2} s after opening", 100.0 * answer.share(guess), opened.elapsed().as_secs_f64());
        save(harness, picture);
        harness.state_mut().use_pick();
        step_until(harness, Duration::from_secs(60), |app| app.picking().is_none());
    };
    let leaf = [(0.105, 0.60)];
    let lower_leaf = [(0.5, 0.92)];
    let frog = [(0.594, 0.508)];
    pick(&mut harness, ForLevel::New, &leaf, "levels-pick-leaf");
    let id = harness.state().level_id(0).unwrap();
    pick(&mut harness, ForLevel::Add(id), &lower_leaf, "levels-pick-leaf-add");
    harness.state_mut().set_level(0, "leaf", 1.0);
    pick(&mut harness, ForLevel::New, &frog, "levels-pick-frog");
    harness.state_mut().set_level(1, "frog", 2.0);
    assert_eq!(harness.state().level_count(), 2);
    println!("levels' cost: {:?}", harness.state().level_cost_words());

    wait_for_plan(&mut harness);
    harness.state_mut().show_pictures(Picture::Levels, Picture::Predicted);
    harness.run_steps(3);
    save(&mut harness, "levels");
    harness.state_mut().show_pictures(Picture::Levels, Picture::Solid);
    harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.5, tilt: 0.65, ..Camera::START }, exaggeration: 3.0 });
    harness.run_steps(3);
    save(&mut harness, "levels-3d");
    save_pane(&mut harness, "levels-3d-pane", 1);
    harness.state_mut().set_orbit(Orbit::default());

    // What the plan says, the masks and the levels file, and the export.
    let write_lines = |harness: &Harness<'_, App>, name: &str| {
        let lines = harness.state().report().unwrap().lines();
        std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
        for line in lines.iter().take(8) {
            println!("{line}");
        }
        lines
    };
    let made = write_lines(&harness, "app-flat.txt");
    let levels = harness.state().levels_on_screen();
    for level in &levels {
        photogen_io::save_mask(&level.mask, &dir.join(format!("{}.png", level.name))).unwrap();
    }
    photogen_io::levels::save_levels(&levels, &dir.join("frog-levels.json")).unwrap();
    harness.state_mut().export(Some(dir.join("app-flat.3mf")));
    step_until(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some());
    assert_eq!(harness.state().export_result(), Some(Ok(())));
    harness.state_mut().close_export_report();

    // The levels file opened again plans the same print.
    harness.state_mut().remove_level(1);
    harness.state_mut().open_levels(dir.join("frog-levels.json"));
    step_until(&mut harness, Duration::from_secs(60), |app| app.level_count() == 2 && app.levels_on_screen() == levels);
    wait_for_plan(&mut harness);
    assert_eq!(harness.state().report().unwrap().lines(), made, "the levels file plans the same print");
    println!("the plan from the levels file matches the plan from the levels picked here");

    if let Some(depth) = depth {
        harness.state_mut().open_depth(depth);
        step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().0);
        harness.state_mut().settings_mut().texture_mm = 1.0;
        wait_for_plan(&mut harness);
        write_lines(&harness, "app-textured.txt");
        harness.state_mut().show_pictures(Picture::Levels, Picture::Solid);
        harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.5, tilt: 0.65, ..Camera::START }, exaggeration: 3.0 });
        harness.run_steps(3);
        save(&mut harness, "levels-textured-3d");
        harness.state_mut().set_orbit(Orbit::default());
        if let Some(mask) = mask {
            harness.state_mut().open_mask(mask);
            step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);
            harness.state_mut().settings_mut().border_mm = 1.5;
            wait_for_plan(&mut harness);
            write_lines(&harness, "app-cut.txt");
            harness.state_mut().export(Some(dir.join("app-cut.3mf")));
            step_until(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some());
            harness.state_mut().close_export_report();
            harness.state_mut().show_pictures(Picture::Levels, Picture::Solid);
            harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.5, tilt: 0.65, ..Camera::START }, exaggeration: 3.0 });
            harness.run_steps(3);
            save(&mut harness, "levels-cut-3d");
        }
    }
}

/// A print exported, opened again from its 3MF alone and exported again:
/// the photo (PHOTOGEN_APP_IMAGE) with its depth map and its subject as a
/// level where PHOTOGEN_APP_DEPTH and PHOTOGEN_APP_MASK give them, cropped
/// and with settings that are not the defaults. The second screen is given
/// nothing but the first one's file, and the file it exports must be the
/// first one byte for byte. Written to `out/app/project/`.
#[test]
#[ignore = "needs a photo and HueForge's library; see the module's comment"]
fn project() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let dir = repository().join("out/app/project");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let export = |harness: &mut Harness<'_, App>, name: &str| {
        let path = dir.join(name);
        harness.state_mut().export(Some(path.clone()));
        step_until(harness, Duration::from_secs(120), |app| app.export_result().is_some());
        harness.state().export_result().unwrap().expect("exported");
        std::fs::read(path).unwrap()
    };

    let startup = Startup {
        image: Some(image.clone().into()),
        depth: std::env::var("PHOTOGEN_APP_DEPTH").ok().map(PathBuf::from),
        mask: std::env::var("PHOTOGEN_APP_MASK").ok().map(PathBuf::from),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let with_mask = startup.mask.is_some();
    let Screen { mut harness, .. } = screen(startup);
    wait_for_plan(&mut harness);
    if with_mask {
        harness.state_mut().subject_as_level();
        harness.state_mut().settings_mut().cutout = false;
    }
    let settings = harness.state_mut().settings_mut();
    (settings.width_mm, settings.crop, settings.dither) = (100.0, Some([0.1, 0.05, 0.9, 0.95]), 0.3);
    wait_for_plan(&mut harness);
    let first = export(&mut harness, "first.3mf");
    let photo = std::fs::read(&image).unwrap();
    println!("exported {:.1} MB, of which the photo's own file is {:.1} MB", first.len() as f64 / 1e6, photo.len() as f64 / 1e6);
    drop(harness);

    // A screen given the file and nothing else.
    let opened = Instant::now();
    let startup = Startup { image: Some(dir.join("first.3mf")), calibration: Some(repository().join("calibration.json")), ..Startup::default() };
    let Screen { mut harness, .. } = screen(startup);
    wait_for_plan(&mut harness);
    println!("opened and planned again in {:.1} s", opened.elapsed().as_secs_f64());
    save(&mut harness, "project-opened");
    let second = export(&mut harness, "second.3mf");
    assert!(second == first, "the print opened again exports as another file ({} and {} bytes)", first.len(), second.len());
    let project = photogen_io::project::Project::from_3mf(&second).unwrap();
    assert!(*project.photo.here().unwrap().bytes == photo, "the photo kept is not the photo's own file");
    println!("the print opened from its 3MF exports the same file, byte for byte; it keeps the photo's own file");

    // Exported without its pictures, into a folder that holds the photo
    // and the depth map under the names their files had: a third screen
    // given only that 3MF finds them there, and exports the first file.
    let beside = dir.join("beside");
    std::fs::create_dir_all(&beside).unwrap();
    harness.state_mut().set_leave_out_pictures(true);
    let lean_path = beside.join("lean.3mf");
    harness.state_mut().export(Some(lean_path.clone()));
    // The screen still holds the report of the export before this one.
    let written = Instant::now();
    while !lean_path.exists() {
        assert!(written.elapsed() < Duration::from_secs(120), "the export without pictures was not written");
        std::thread::sleep(Duration::from_millis(50));
    }
    harness.run_steps(5);
    harness.state().export_result().unwrap().expect("exported");
    let lean = std::fs::read(&lean_path).unwrap();
    let named = photogen_io::project::Project::from_3mf(&lean).unwrap();
    let words: Vec<String> = named.left_out().iter().map(|(what, reference)| format!("{what} {}", reference.words())).collect();
    println!("without its pictures {:.1} MB; it names {}", lean.len() as f64 / 1e6, words.join(", "));
    save(&mut harness, "project-export-without-pictures");
    drop(harness);
    for path in std::iter::once(image.clone()).chain(std::env::var("PHOTOGEN_APP_DEPTH").ok()) {
        let path = PathBuf::from(path);
        std::fs::copy(&path, beside.join(path.file_name().unwrap())).unwrap();
    }
    let startup = Startup { image: Some(lean_path), calibration: Some(repository().join("calibration.json")), ..Startup::default() };
    let Screen { mut harness, .. } = screen(startup);
    wait_for_plan(&mut harness);
    let third = export(&mut harness, "third.3mf");
    assert!(third == first, "the print put together from its pictures exports as another file ({} and {} bytes)", first.len(), third.len());
    println!("opened without its pictures beside the photo and the depth map, it exports the first file, byte for byte");
}

/// The subject on a level of its own with filaments of its own: the subject
/// mask (PHOTOGEN_APP_MASK) made a level with "Subject as a level", the print
/// not cut out, given cotton white, translucent yellow and army dark green
/// on a slab of white; first too low, with the height that clears it
/// offered, then raised to it; the list and its window, the statistics,
/// and the export's sheet of filament changes. Written to `out/app/own/`:
/// the pictures, the report's lines, the levels file and the exported 3MF
/// with its sheet, for `photogen simulate --levels` to plan from and be
/// compared with.
#[test]
#[ignore = "needs a photo, its subject mask and HueForge's library; see the module's comment"]
fn own_filaments() {
    let (Ok(image), Ok(mask)) = (std::env::var("PHOTOGEN_APP_IMAGE"), std::env::var("PHOTOGEN_APP_MASK")) else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo and PHOTOGEN_APP_MASK to its subject mask");
    };
    // Taller than the other pictures, so that the levels' list shows below
    // the cutout's controls without scrolling.
    let startup = Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, .. } = screen_sized(startup, [1600.0, 1600.0]);
    wait_for_plan(&mut harness);
    let dir = repository().join("out/app/own");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    harness.state_mut().open_mask(mask.into());
    step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);
    harness.state_mut().settings_mut().cutout = false;
    harness.state_mut().subject_as_level();
    assert_eq!(harness.state().levels_on_screen()[0].name, "Subject");
    let library = harness.state().library().unwrap().clone();
    let label = |query: &str| library.filaments[library.find(query).unwrap()].label();
    let own = ["cotton white", "translucent yellow", "polyterra army dark green"].map(label);
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let base = label("cotton white");
    harness.state_mut().set_level_filaments(0, &own, Some(&base));
    // Too low: its colors would lie among the ground's.
    harness.state_mut().set_level(0, "Subject", 0.24);
    harness.state_mut().choose_level_filaments(0);
    harness.state_mut().set_statistics_open(true);
    step_until(&mut harness, Duration::from_secs(300), |app| app.plan_error().is_some() || app.planned_and_current());
    let least = harness.state_mut().level_least_mm()[0].expect("a height clears the subject");
    println!("too low: {:?}; it stands clear from {least:.2} mm", harness.state().plan_error());
    save(&mut harness, "own-too-low");

    harness.state_mut().set_level(0, "Subject", least);
    // The refusal stays on screen until the plan that replaces it arrives.
    let started = Instant::now();
    while !harness.state().planned_and_current() {
        assert!(started.elapsed() < Duration::from_secs(300), "still planning: {:?}", harness.state().plan_error());
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(3);
    harness.state_mut().show_pictures(Picture::Levels, Picture::Predicted);
    harness.run_steps(3);
    save(&mut harness, "own-levels");
    harness.state_mut().close_windows();
    let lines = harness.state().report().unwrap().lines();
    std::fs::write(dir.join("app-own.txt"), lines.join("\n") + "\n").unwrap();
    for line in lines.iter().filter(|l| l.starts_with("Filaments of") || l.starts_with("Mean color error vs source image by") || l.starts_with("Pause")) {
        println!("{line}");
    }
    let levels = harness.state().levels_on_screen();
    photogen_io::levels::save_levels(&levels, &dir.join("frog-own-levels.json")).unwrap();

    harness.state_mut().export(Some(dir.join("app-own.3mf")));
    step_until(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some());
    assert_eq!(harness.state().export_result(), Some(Ok(())));
    let (_, written) = harness.state().export_sheet().expect("a sheet for a print that pauses");
    println!("the sheet was written to {}", written.display());
    harness.run_steps(3);
    save(&mut harness, "own-export");
    harness.state_mut().close_export_report();
}

/// The 3D view of the frog cut out with a 1.5 mm border and a tab: the
/// whole piece, the tab and its hole close up, and the border along the
/// frog's nose, at 100 mm wide; and the time to build the solid and to
/// draw a frame at 100 and 180 mm, beside the worst case. It needs the
/// photo, its depth map and mask (PHOTOGEN_APP_IMAGE, PHOTOGEN_APP_DEPTH,
/// PHOTOGEN_APP_MASK) and HueForge's library. The pictures are
/// `solid-<view>-<tag>.png`, the tag from PHOTOGEN_APP_TAG. With
/// PHOTOGEN_APP_SUPERSAMPLE=2 the screen is drawn at twice the pixels and
/// shrunk back, four samples to a pixel, standing in for the desktop's
/// multisampling, which the test's renderer does not do.
#[test]
#[ignore = "needs a photo, its maps and HueForge's library; see the comment"]
fn solid_view() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let tag = std::env::var("PHOTOGEN_APP_TAG").unwrap_or_else(|_| "now".into());
    let samples: u32 = std::env::var("PHOTOGEN_APP_SUPERSAMPLE").ok().map_or(1, |s| s.parse().unwrap());
    let startup = Startup {
        image: Some(var("PHOTOGEN_APP_IMAGE").into()),
        depth: Some(var("PHOTOGEN_APP_DEPTH").into()),
        mask: Some(var("PHOTOGEN_APP_MASK").into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, .. } = screen_at(startup, samples as f32);
    step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded() == (true, true));
    for width in [100.0, 180.0] {
        let s = harness.state_mut().settings_mut();
        (s.cutout, s.fit_to_subject, s.width_mm, s.border_mm, s.hang) = (true, true, width, 1.5, Hang::Tab);
        wait_for_plan(&mut harness);
        let report = harness.state().report().unwrap().lines();
        println!("{width} mm: {}", report[0]);
        harness.state_mut().show_pictures(Picture::Shaded, Picture::Solid);
        harness.run_steps(3);
        time_solid(&mut harness);
        if width == 100.0 {
            solid_views(&mut harness, &tag, samples);
        }
    }
    time_worst_solid();
}

/// Pictures of the 3D pane: the whole piece, and close views centred on
/// the tab and on the border at the frog's nose.
fn solid_views(harness: &mut Harness<'_, App>, tag: &str, samples: u32) {
    let start = Camera { turn: 0.35, tilt: 0.7, ..Camera::START };
    harness.state_mut().set_orbit(Orbit { camera: start, exaggeration: 1.0 });
    harness.run_steps(3);
    save_pane(harness, &format!("solid-whole-{tag}"), samples);

    // Where things are, in the solid's millimetres: from the centre of
    // what is printed, as the solid measures it.
    let planned = harness.state().outcome().unwrap().planned.clone().unwrap();
    let volume = planned.volume();
    let (width, height) = (volume.width, volume.height);
    let tops: Vec<usize> = (0..width * height).map(|i| volume.layers.iter().take_while(|l| l.cells[i] != EMPTY).count()).collect();
    let printed: Vec<usize> = (0..width * height).filter(|&i| tops[i] > 0).collect();
    let (xs, ys) = (printed.iter().map(|i| i % width), printed.iter().map(|i| i / width));
    let (x0, x1, y0, y1) = (xs.clone().min().unwrap(), xs.max().unwrap() + 1, ys.clone().min().unwrap(), ys.max().unwrap() + 1);
    let pixel = volume.pixel_mm as f32;
    let centre = [(x0 + x1) as f32 / 2.0 * pixel, (y0 + y1) as f32 / 2.0 * pixel];
    let at = |x: usize, row: usize| {
        let z: f64 = volume.layers.iter().take(tops[row * width + x]).map(|l| l.thickness_mm).sum();
        [(x as f32 + 0.5) * pixel - centre[0], centre[1] - (row as f32 + 0.5) * pixel, z as f32]
    };
    // The tab's hole: what is not printed and cannot be reached from the
    // edge of the rectangle without crossing the print.
    let mut outside = vec![false; width * height];
    let mut todo: Vec<usize> = (0..width * height)
        .filter(|&i| tops[i] == 0 && (i % width == 0 || i % width == width - 1 || i / width == 0 || i / width == height - 1))
        .collect();
    while let Some(i) = todo.pop() {
        if outside[i] || tops[i] > 0 {
            continue;
        }
        outside[i] = true;
        let (x, row) = (i % width, i / width);
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as isize + dx, row as isize + dy);
            if nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height {
                todo.push(ny as usize * width + nx as usize);
            }
        }
    }
    let hole: Vec<usize> = (0..width * height).filter(|&i| tops[i] == 0 && !outside[i]).collect();
    assert!(!hole.is_empty(), "the tab has a hole");
    let (tab_x, tab_y) = (hole.iter().map(|i| i % width).sum::<usize>() / hole.len(), hole.iter().map(|i| i / width).sum::<usize>() / hole.len());
    // At the height of the tab just below its hole.
    let below = (tab_y..height).find(|&row| tops[row * width + tab_x] > 0).unwrap_or(tab_y);
    let tab = [at(tab_x, tab_y)[0], at(tab_x, tab_y)[1], at(tab_x, below)[2]];
    // The nose: the leftmost column printed, at its middle.
    let nose_rows: Vec<usize> = printed.iter().filter(|&&i| i % width == x0).map(|i| i / width).collect();
    let nose = at(x0 + 1, nose_rows[nose_rows.len() / 2]);
    println!("printed {x0}..{x1} x {y0}..{y1} of {width} x {height}; hole of {} px about {tab_x}, {tab_y}; nose {nose:?} mm", hole.len());
    for (name, point, camera) in [
        ("tab", tab, Camera { turn: 0.3, tilt: 0.75, zoom: 7.0, ..Camera::START }),
        ("tab-closer", tab, Camera { turn: 0.3, tilt: 0.75, zoom: 16.0, ..Camera::START }),
        ("nose", nose, Camera { turn: 1.0, tilt: 0.6, zoom: 7.0, ..Camera::START }),
    ] {
        let pane = harness.get_by_label_contains("3D picture").rect();
        let solid = &harness.state().outcome().unwrap().summary.pictures.solid;
        let orbit = Orbit { camera, exaggeration: 1.0 };
        let shift = pane.center() - Projection::new(solid, &orbit, pane).point(point);
        harness.state_mut().set_orbit(Orbit { camera: Camera { shift, ..camera }, exaggeration: 1.0 });
        harness.run_steps(3);
        save_pane(harness, &format!("solid-{name}-{tag}"), samples);
    }
    harness.state_mut().set_orbit(Orbit::default());
}

/// Writes the 3D pane alone, shrunk back to a pixel a point when drawn at
/// more, each pixel the mean of the samples drawn in it.
fn save_pane(harness: &mut Harness<'_, App>, name: &str, samples: u32) {
    let pane = harness.get_by_label_contains("3D picture").rect();
    let drawn = harness.render().expect("the screen renders");
    let s = samples.max(1);
    let (left, top) = (pane.min.x.round() as u32, pane.min.y.round() as u32);
    let (width, height) = (pane.width().round() as u32, pane.height().round() as u32);
    let picture = image::RgbaImage::from_fn(width, height, |x, y| {
        let mut sum = [0u32; 4];
        for dy in 0..s {
            for dx in 0..s {
                let p = drawn.get_pixel((left + x) * s + dx, (top + y) * s + dy);
                for c in 0..4 {
                    sum[c] += u32::from(p[c]);
                }
            }
        }
        image::Rgba(sum.map(|v| (v / (s * s)) as u8))
    });
    let dir = repository().join("out/app");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    picture.save(&path).unwrap();
    println!("wrote {}", path.display());
}

/// A first run on a newcomer's desktop, step by step, from nothing to a
/// plan exported: no library, no HueForge, no calibration, no image. The
/// set-up guide opens by itself; the newcomer chooses from Polymaker's list.
/// Their library is kept under out/app/first-run/, made afresh each time;
/// the user's own is not read or written.
#[test]
#[ignore = "needs a photo (PHOTOGEN_APP_IMAGE); run with --ignored"]
fn first_run() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let dir = repository().join("out/app/first-run");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let Screen { mut harness, told, .. } = newcomers_screen(dir.clone());
    harness.run_steps(6);
    assert!(harness.state().wizard_open(), "the guide opens by itself on a first run");
    // First the printer, the U1 to begin with; then a fed nozzle, which
    // says what its changes cost; then back to the U1 for the rest.
    assert_eq!(harness.state().wizard_step(), GuideStep::Printer);
    harness.run_steps(6);
    save(&mut harness, "first-run-0-printer");
    harness.state_mut().set_printer(template("x1c").unwrap().printer.clone());
    harness.run_steps(6);
    save(&mut harness, "first-run-0-printer-x1c");
    harness.state_mut().set_printer(SNAPMAKER_U1);
    harness.state_mut().wizard_go(GuideStep::Source);
    harness.run_steps(12);
    save(&mut harness, "first-run-1-guide");

    // Polymaker's list, nothing ticked.
    let started = Instant::now();
    harness.state_mut().wizard_choose_polymaker();
    harness.run_steps(12);
    save(&mut harness, "first-run-2-polymaker");

    // Narrowed to one product line, and some ticked.
    let ticked = [
        "Panchroma Matte Charcoal Black",
        "Panchroma Matte Cotton White",
        "Panchroma Matte Army Dark Green",
        "Panchroma Translucent Yellow",
        "Panchroma Translucent Cyan",
        "Panchroma Translucent Magenta",
    ];
    for label in ticked {
        harness.state_mut().wizard_tick(label, true);
    }
    harness.state_mut().set_wizard_view("", Some("Panchroma Matte PLA"), false);
    harness.run_steps(4);
    save(&mut harness, "first-run-3-ticked");

    // Made: the library, with the project's measurements beside it.
    harness.state_mut().wizard_finish();
    step_until(&mut harness, Duration::from_secs(20), |app| app.library().is_some() && app.wizard_step() == GuideStep::Done);
    println!("library made and read in {:.2} s", started.elapsed().as_secs_f64());
    let library = harness.state().library().unwrap();
    let owned: Vec<String> = library.filaments.iter().filter(|f| f.owned).map(|f| f.label()).collect();
    assert_eq!(owned.len(), ticked.len());
    assert!(library.filaments.iter().filter(|f| f.owned).all(|f| f.measured.is_some()), "the six ticked are measured");
    assert!(dir.join("library.json").is_file() && dir.join("calibration.json").is_file());
    save(&mut harness, "first-run-4-made");
    harness.state_mut().close_wizard();

    // An image, opened as the dialog would hand it over.
    told.borrow_mut().push(Event::Picked(FileKind::Image, image.into()));
    step_until(&mut harness, Duration::from_secs(60), |app| app.next_step_words(true).is_none());
    save(&mut harness, "first-run-5-image");

    // Suggested sets, and the best one used.
    harness.state_mut().open_suggestions();
    step_until(&mut harness, Duration::from_secs(120), |app| app.suggestion_seconds().is_some());
    save(&mut harness, "first-run-6-suggested");
    harness.state_mut().use_suggestion(0);
    harness.state_mut().close_windows();
    wait_for_plan(&mut harness);
    println!("from nothing to a plan in {:.1} s of the screen's time, clicks not counted", started.elapsed().as_secs_f64());
    for line in harness.state().report().unwrap().lines() {
        println!("{line}");
    }
    save(&mut harness, "first-run-7-planned");

    // Exported for the slicer.
    harness.state_mut().export(Some(dir.join("first-print.3mf")));
    step_until(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some());
    assert_eq!(harness.state().export_result(), Some(Ok(())));
    save(&mut harness, "first-run-8-exported");
    harness.state_mut().close_export_report();

    // The library window: whose figures each filament carries.
    harness.state_mut().open_library_window(false);
    harness.run_steps(4);
    save(&mut harness, "first-run-9-library");
    harness.state_mut().close_windows();

    // Adding a filament by hand: what color and TD are, and, once, how far
    // to trust them.
    harness.state_mut().open_library_window(true);
    harness.run_steps(4);
    save(&mut harness, "first-run-10-add-by-hand");
}

/// The three panels on the left, Image, Filaments and Settings, at the size
/// the other pictures use and at two smaller windows; then the printer's
/// window, and a plan for a printer that feeds one nozzle. Needs the photo
/// and HueForge's library.
#[test]
#[ignore = "needs a photo (PHOTOGEN_APP_IMAGE) and HueForge's library; run with --ignored"]
fn panels_and_printer() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let startup = || Startup {
        image: Some(image.clone().into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    for (size, name) in [(WINDOW, "panels"), ([1280.0, 800.0], "panels-1280x800"), ([1024.0, 700.0], "panels-1024x700")] {
        let Screen { mut harness, .. } = screen_sized(startup(), size);
        wait_for_plan(&mut harness);
        save(&mut harness, name);
        let kept = harness.state().remembered();
        println!(
            "{name}: Filaments {:.0} points high, the column {:.0} wide",
            kept.filaments_panel_height.unwrap(),
            kept.left_width.unwrap()
        );
        if name == "panels" {
            harness.state_mut().set_printer_window(true);
            harness.run_steps(6);
            save(&mut harness, "printer-window");
            harness.state_mut().set_printer(template("x1c").unwrap().printer.clone());
            wait_for_plan(&mut harness);
            harness.state_mut().set_printer_window(false);
            harness.state_mut().set_statistics_open(true);
            harness.run_steps(20);
            let report = harness.state().report().unwrap();
            let changes = report.changes.clone().expect("a fed nozzle's changes are said to cost more");
            println!("{}\n{changes}", report.total);
            save(&mut harness, "printer-x1c-statistics");
        }
    }
}

/// The screen with a shading map open: its row, the share of the shading
/// kept and the box that keeps the change to the subject, with the photo as
/// it is beside it. PHOTOGEN_APP_SHADING is the map; PHOTOGEN_APP_MASK, if
/// set, a mask of the subject, opened without cutting the print to it.
#[test]
#[ignore = "needs a photo, its shading map and HueForge's library; run with --ignored"]
fn shading() {
    let (Ok(image), Ok(light)) = (std::env::var("PHOTOGEN_APP_IMAGE"), std::env::var("PHOTOGEN_APP_SHADING")) else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo and PHOTOGEN_APP_SHADING to its shading map");
    };
    let Screen { mut harness, .. } = screen(Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    });
    wait_for_plan(&mut harness);
    save(&mut harness, "shading-none");
    println!("as it is: {}", harness.state().report().unwrap().lines()[0]);

    harness.state_mut().open_shading(light.into());
    step_until(&mut harness, Duration::from_secs(60), App::shading_loaded);
    if let Ok(mask) = std::env::var("PHOTOGEN_APP_MASK") {
        harness.state_mut().open_mask(mask.into());
        step_until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);
        harness.state_mut().settings_mut().cutout = false;
    }
    wait_for_plan(&mut harness);
    save(&mut harness, "shading-lifted");
    println!("lifted: {}", harness.state().report().unwrap().lines()[0]);
}

/// The screen planning a print to be lit from behind: its own settings in
/// the panel, the source beside the print lit, then the print with its
/// light off beside its heights, with the statistics open.
#[test]
#[ignore = "needs a photo (PHOTOGEN_APP_IMAGE) and HueForge's library; run with --ignored"]
fn rear_lit() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let Screen { mut harness, .. } = screen(Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: "cotton white,translucent cyan,translucent magenta,translucent yellow".split(',').map(String::from).collect(),
        settings: Some(Settings { mode: Mode::RearLit, ..Settings::default() }),
        ..Startup::default()
    });
    wait_for_plan(&mut harness);
    save(&mut harness, "rear-lit");
    let outcome = harness.state().outcome().unwrap();
    println!("planned in {:.1} s", outcome.seconds);
    for line in outcome.summary.report.lines().iter().filter(|l| !l.starts_with("  ") || l.contains("carrier")) {
        println!("{line}");
    }
    // The plan the screen made is the one `photogen rearlit` makes of the
    // same photo and filaments: its heights are written for comparing.
    let print = outcome.rear_lit.clone().expect("a print lit from behind");
    let heights: Vec<u8> = print.plan.heights().iter().map(|&layers| (255 * usize::from(layers) / print.options.layers) as u8).collect();
    let path = repository().join("out/app/rear-lit.heights.png");
    image::GrayImage::from_raw(print.plan.width as u32, print.plan.height as u32, heights).unwrap().save(&path).unwrap();
    println!("wrote {}", path.display());

    harness.state_mut().show_pictures(Picture::Unlit, Picture::Height);
    harness.state_mut().set_statistics_open(true);
    harness.run_steps(20);
    save(&mut harness, "rear-lit-unlit-heights");
}

/// The suggestions asked what could be bought for a photo.
#[test]
#[ignore = "needs a photo (PHOTOGEN_APP_IMAGE) and HueForge's library; run with --ignored"]
fn buying() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let Screen { mut harness, .. } = screen(Startup {
        image: Some(image.into()),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    });
    wait_for_plan(&mut harness);
    harness.state_mut().ask_what_to_buy(true);
    harness.state_mut().open_suggestions();
    step_until(&mut harness, Duration::from_secs(300), |app| app.suggestion_seconds().is_some());
    println!("ranked with what could be bought in {:.1} s", harness.state().suggestion_seconds().unwrap());
    for s in harness.state().suggestions().unwrap_or_default().iter().filter(|s| s.buy.is_some()) {
        let b = s.buy.as_ref().unwrap();
        println!("{:.1} ({:+.1}) {}", s.score, b.gain, b.label);
    }
    harness.run_steps(5);
    save(&mut harness, "buying");
}

/// The set-up guide's second step for someone coming from HueForge: their
/// personal library, read only, with the owned marks it brings to check.
#[test]
#[ignore = "needs HueForge's library; run with --ignored"]
fn first_run_from_hueforge() {
    let hueforge = photogen_io::hueforge_library_path().unwrap();
    assert!(hueforge.is_file(), "HueForge's personal library");
    let dir = repository().join("out/app/first-run-hueforge");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let Screen { mut harness, .. } = newcomers_screen(dir);
    harness.run_steps(6);
    harness.state_mut().wizard_choose_file(hueforge);
    step_until(&mut harness, Duration::from_secs(20), |app| app.wizard_step() == GuideStep::Owned);
    // The window takes a few frames to grow to its new step.
    harness.run_steps(12);
    save(&mut harness, "first-run-hueforge-owned");
}

/// A TD1S reading as the meter's host would hand it over.
fn td1s_reading(td_mm: f64, hex: &str, line: &str) -> Event {
    let color = photogen_core::color::parse_hex(hex).unwrap();
    let reading = photogen_core::filament::Reading { td_mm, color, taken: "2026-12-10T15:20:00Z".into(), line: line.into() };
    Event::Meter(MeterNews::Reading(reading))
}

/// The library window with the TD1S row, on a copy of HueForge's library
/// made photogen's own under out/app/. Where the meter is, is what this
/// machine says; the readings are made up, standing in for the meter.
#[test]
#[ignore = "needs HueForge's library; run with --ignored"]
fn library_with_td1s() {
    let hueforge = photogen_io::hueforge_library_path().unwrap();
    let mut library = photogen_io::read_library(&hueforge).expect("HueForge's personal library");
    library.filaments.retain(|f| f.owned);
    let path = repository().join("out/app/td1s-library.json");
    let _ = std::fs::remove_file(&path);
    photogen_io::save_library(&library, &path).unwrap();
    let startup = Startup {
        library: Some(path.clone()),
        calibration: Some(repository().join("calibration.json")),
        ..Startup::default()
    };
    let Screen { mut harness, told, .. } = screen(startup);
    step_until(&mut harness, Duration::from_secs(20), |app| app.library().is_some());
    harness.state_mut().open_library_window(false);
    // Long enough for the ports to be listed.
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(100));
        harness.step();
    }

    // Cotton White chosen in the list; a reading arrives and is kept with it.
    let white = |app: &App| {
        let library = app.library().unwrap();
        library.filaments[library.position("PolyTerra", "Cotton White").unwrap()].clone()
    };
    harness.state_mut().read_meter_into("PolyTerra", "Cotton White");
    let readings = [(3.9, "#ece8dc"), (11.1, "#665e96"), (3.9, "#ebe7db")];
    for (n, (td, hex)) in readings.into_iter().enumerate() {
        told.borrow_mut().push(td1s_reading(td, hex, &format!("585621260{n},,,,{td},{}", &hex[1..])));
        step_until(&mut harness, Duration::from_secs(20), |app| white(app).readings.len() == n + 1);
    }
    save(&mut harness, "library-td1s-unsettled");
    told.borrow_mut().push(td1s_reading(4.0, "#ece8dc", "5856212603,,,,4.0,ECE8DC"));
    step_until(&mut harness, Duration::from_secs(20), |app| white(app).readings.len() == 4);
    let kept = white(harness.state());
    println!("kept with {}: {:?}; its color {:?} and TD {}", kept.label(), kept.agreement(), kept.color, kept.td_mm);
    save(&mut harness, "library-td1s");

    // The settled TD used with one click, the color left as it is.
    harness.state_mut().use_settled(Taken::Td);
    step_until(&mut harness, Duration::from_secs(20), |app| white(app).td_mm == 3.9);
    save(&mut harness, "library-td1s-used");

    // The form of a filament being changed, a reading offered in it.
    let black = harness.state().library().unwrap().filaments.iter().find(|f| f.name == "Charcoal Black").unwrap().label();
    harness.state_mut().edit_filament(&black);
    told.borrow_mut().push(td1s_reading(0.4, "#1e1e1e", "5856212601,,,,0.4,1E1E1E"));
    harness.run_steps(6);
    save(&mut harness, "library-td1s-edit");
    harness.state_mut().close_windows();

    // A new filament's form, filled once three readings agree.
    harness.state_mut().open_library_window(true);
    for (td, hex) in [(5.2, "#3fa0d8"), (5.3, "#3fa1d8"), (100.0, "#5b486d"), (5.2, "#40a0d9")] {
        told.borrow_mut().push(td1s_reading(td, hex, &format!("5856212602,,,,{td},{}", &hex[1..])));
        harness.run_steps(2);
    }
    harness.run_steps(4);
    save(&mut harness, "library-td1s-add");
    harness.state_mut().close_windows();
    harness.run_steps(2);

    // The filaments offered Polymaker's published values, or the TD their
    // TD1S readings settle on, then all of them taken.
    harness.state_mut().open_update_values();
    harness.run_steps(6);
    let offered = harness.state().update_rows();
    for (b, _) in &offered {
        println!("offered {} {}: color {:?}, TD {:?}, as {:?}, measured {}", b.brand, b.name, b.color, b.td, b.published_as, b.measured);
    }
    save(&mut harness, "library-update");
    if let Some((first, _)) = offered.first() {
        harness.state_mut().take_updates();
        let taken = |app: &App| {
            let library = app.library().unwrap();
            let f = &library.filaments[library.position(&first.brand, &first.name).unwrap()];
            first.td.is_none_or(|(td_mm, _)| f.td_mm == td_mm) && first.color.is_none_or(|c| f.color == c)
        };
        step_until(&mut harness, Duration::from_secs(20), taken);
        harness.state_mut().open_library_window(false);
        harness.run_steps(4);
        save(&mut harness, "library-update-done");
        println!("left to offer once taken: {}", harness.state().library().map_or(0, |l| photogen_io::start::polymaker().better_values(l).len()));
    }
    println!("library written to {}", path.display());
}

/// A depth map and the subject mask made in the screen by the models, if
/// they are on this machine: the question asked before a first fetch, a run
/// caught part way, the frog with both maps made here in 3D, and the plan
/// from them checked against the plan from the PNGs saved from them.
fn make_maps_here(harness: &mut Harness<'_, App>, fresh: &Cell<bool>) {
    // As it would be on a machine without the model.
    fresh.set(true);
    harness.state_mut().make_map(MapKind::Subject);
    harness.run_steps(3);
    assert_eq!(harness.state().asking_fetch(), Some(ModelUse::Map(MapKind::Subject)));
    save(harness, "model-fetch-ask");
    harness.state_mut().answer_fetch(false);
    fresh.set(false);

    harness.state_mut().make_map(MapKind::Depth);
    harness.run_steps(2);
    if harness.state().asking_fetch().is_some() {
        println!("the models are not on this machine; `photogen depth` and `photogen mask` fetch them");
        harness.state_mut().answer_fetch(false);
        return;
    }
    let started = Instant::now();
    step_until(harness, Duration::from_secs(120), |app| {
        matches!(app.making_step(), Some(Step::Running { done, total }) if done * 4 > total)
    });
    save(harness, "model-running");
    step_until(harness, Duration::from_secs(300), |app| app.making().is_none());
    println!("depth map made in {:.1} s: {:?}", started.elapsed().as_secs_f64(), harness.state().map_said(MapKind::Depth));

    harness.state_mut().make_map(MapKind::Subject);
    let started = Instant::now();
    step_until(harness, Duration::from_secs(300), |app| app.making().is_none());
    println!("subject found in {:.1} s: {:?}", started.elapsed().as_secs_f64(), harness.state().map_said(MapKind::Subject));
    assert_eq!(harness.state().maps_made_here(), (true, true));
    assert!(harness.state_mut().settings_mut().cutout, "a mask made here turns the cutout on");

    wait_for_plan(harness);
    harness.state_mut().show_pictures(Picture::Cutout, Picture::Solid);
    harness.state_mut().set_orbit(Orbit { camera: Camera { turn: 0.5, tilt: 0.7, ..Camera::START }, exaggeration: 3.0 });
    harness.run_steps(3);
    save(harness, "made-maps-3d");
    let made = harness.state().report().unwrap().lines();
    let made_volume = harness.state().outcome().unwrap().planned.as_ref().unwrap().volume();
    for line in made.iter().take(8) {
        println!("{line}");
    }

    // The same maps, saved as PNGs and opened as files, plan the same print.
    let dir = repository().join("out/app");
    let (depth, mask) = harness.state().maps_on_screen();
    let (depth_png, mask_png) = (dir.join("made-depth.png"), dir.join("made-mask.png"));
    photogen_io::save_depth(depth.unwrap(), &depth_png).unwrap();
    photogen_io::save_mask(mask.unwrap(), &mask_png).unwrap();
    harness.state_mut().open_depth(depth_png);
    harness.state_mut().open_mask(mask_png);
    step_until(harness, Duration::from_secs(60), |app| app.maps_made_here() == (false, false));
    wait_for_plan(harness);
    assert_eq!(harness.state().report().unwrap().lines(), made, "the saved maps plan the same print");
    assert!(harness.state().outcome().unwrap().planned.as_ref().unwrap().volume() == made_volume, "and the same volume");
    println!("the plan from the saved PNGs matches the plan from the maps made here");
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    harness.state_mut().settings_mut().cutout = false;
    harness.state_mut().settings_mut().texture_mm = 0.0;
}

/// The solid the screen builds for a plan, its outline as the export has it.
fn build_solid(volume: &PrintVolume, predicted: &LinearImage, colors: &[[u8; 3]], outline: Option<&CornerShift>) -> Solid {
    Solid::of(volume, predicted, colors, outline)
}

/// How long a solid takes to build (the fastest of five) and to project
/// for one frame.
fn time_building_and_projecting(
    what: &str,
    volume: &PrintVolume,
    predicted: &LinearImage,
    colors: &[[u8; 3]],
    outline: Option<&CornerShift>,
) -> Solid {
    let mut built = Duration::MAX;
    let mut solid = None;
    for _ in 0..5 {
        let started = Instant::now();
        solid = Some(build_solid(volume, predicted, colors, outline));
        built = built.min(started.elapsed());
    }
    let solid = solid.unwrap();
    let pane = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    let frames = 60;
    let (mut triangles, mut tessellating, started) = (0, Duration::ZERO, Instant::now());
    for frame in 0..frames {
        let camera = Camera { turn: frame as f32 * 0.1, ..Camera::START };
        let mesh = solid.mesh(&Orbit { camera, exaggeration: 3.0 }, pane, TextureId::default());
        triangles = triangles.max(mesh.indices.len() / 3);
        // What egui does with the triangles before the graphics card.
        let tessellated = Instant::now();
        let mut tessellator = Tessellator::new(1.0, TessellationOptions::default(), [1, 1], Vec::new());
        tessellator.tessellate_shapes(vec![ClippedShape { clip_rect: pane, shape: Shape::mesh(mesh), transform_after_tessellation: Default::default() }]);
        tessellating += tessellated.elapsed();
    }
    let projected = (started.elapsed() - tessellating) / frames;
    println!(
        "{what}, {} x {} columns: {} faces, built in {:.1} ms; at most {triangles} triangles a frame, \
         projected in {:.2} ms and handed on by egui in {:.2} ms a frame",
        volume.width,
        volume.height,
        solid.faces(),
        built.as_secs_f64() * 1e3,
        projected.as_secs_f64() * 1e3,
        (tessellating / frames).as_secs_f64() * 1e3
    );
    solid
}

/// The worst a print could be for the 3D view: every column a different
/// height and filament from its neighbours, so that nothing merges.
fn time_worst_solid() {
    let (width, height) = (450, 350);
    let mut seed = 12345u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    let tops: Vec<usize> = (0..width * height).map(|_| 2 + next() % 20).collect();
    let layers = (0..22)
        .map(|l| VolumeLayer {
            thickness_mm: if l == 0 { 1.0 } else { 0.08 },
            cells: tops.iter().map(|&t| if l < t { (next() % 4) as u8 } else { EMPTY }).collect(),
        })
        .collect();
    let volume = PrintVolume { width, height, pixel_mm: 0.4, layers };
    let predicted = LinearImage { width, height, pixels: (0..width * height).map(|i| [(i % 7) as f32 / 7.0, 0.5, 0.5]).collect() };
    time_building_and_projecting("worst case", &volume, &predicted, &[[30, 30, 30], [230, 230, 230], [240, 220, 40], [20, 160, 230]], None);
}

/// Prints how long the plan on screen takes to become a solid, and to be
/// projected for one frame while it is turned.
fn time_solid(harness: &mut Harness<'_, App>) {
    let outcome = harness.state().outcome().unwrap();
    let colors: Vec<[u8; 3]> = outcome.set.iter().map(|f| f.color).collect();
    let planned = outcome.planned.as_ref().unwrap();
    let (volume, predicted) = (planned.volume(), planned.predicted());
    let what = match (planned.cutout.is_some(), planned.texture.is_some()) {
        (true, _) => "frog cut out",
        (false, true) => "textured frog",
        (false, false) => "frog in relief",
    };
    time_building_and_projecting(what, &volume, &predicted, &colors, planned.outline.as_ref());
    let frames = 60;
    let started = Instant::now();
    for frame in 0..frames {
        let camera = Camera { turn: frame as f32 * 0.1, ..Camera::START };
        harness.state_mut().set_orbit(Orbit { camera, exaggeration: 3.0 });
        harness.step();
    }
    println!("screen with the solid turning: {:.2} ms a frame, drawing to the graphics card left out", (started.elapsed() / frames).as_secs_f64() * 1e3);
}

/// The window sizes the gallery draws the screen at, in points.
const GALLERY_SIZES: [[f32; 2]; 3] = [[1024.0, 700.0], [1280.0, 800.0], [1600.0, 1000.0]];

/// Where the gallery looks for the frog photo and its maps when nothing
/// names them: the main checkout, which a worktree's out/ and
/// test-images/ do not hold. They are only read. A worktree's `.git` is
/// a file naming its folder under the main checkout's `.git/worktrees`.
fn main_checkout() -> PathBuf {
    let here = repository();
    let Ok(pointer) = std::fs::read_to_string(here.join(".git")) else {
        return here;
    };
    let folder = pointer.trim().strip_prefix("gitdir:").map(|path| PathBuf::from(path.trim()));
    folder.and_then(|folder| folder.ancestors().nth(3).map(PathBuf::from)).unwrap_or(here)
}

/// The frog photo: PHOTOGEN_APP_IMAGE, or the one in the test images.
fn gallery_frog() -> Option<PathBuf> {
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

/// A map of the frog named by `variable`, or at `default`, if it is there.
fn gallery_map(variable: &str, default: &str) -> Option<PathBuf> {
    let path = std::env::var(variable).map_or_else(|_| main_checkout().join(default), PathBuf::from);
    path.is_file().then_some(path)
}

/// Steps the screen until `done`, for at most `limit`; whether it came.
/// Unlike [`step_until`] it gives up quietly, so that one surface that
/// cannot be made leaves the others to be.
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
    harness.run_steps(3);
    true
}

/// Steps the screen until the plan of its current inputs is on it; why
/// not, if it does not come.
fn planned_in_gallery(harness: &mut Harness<'_, App>) -> Result<(), String> {
    let done = |app: &App| app.planned_and_current() || app.plan_error().is_some();
    if !came(harness, Duration::from_secs(300), done) {
        return Err("no plan after 300 s".into());
    }
    match harness.state().plan_error() {
        Some(error) => Err(format!("planning failed: {error}")),
        None => Ok(()),
    }
}

/// The pictures of one window size, and what could not be made.
struct Gallery {
    dir: PathBuf,
    size: String,
    made: usize,
    skipped: Vec<String>,
}

impl Gallery {
    fn save(&mut self, harness: &mut Harness<'_, App>, surface: &str) {
        let path = self.dir.join(format!("{surface}.png"));
        match harness.render().map_err(|e| e.to_string()).and_then(|image| image.save(&path).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.made += 1;
                println!("wrote {}", path.display());
            }
            Err(e) => self.skip(surface, &format!("not drawn: {e}")),
        }
    }

    fn skip(&mut self, surface: &str, why: &str) {
        println!("skipped {surface} at {}: {why}", self.size);
        self.skipped.push(format!("{}/{surface}: {why}", self.size));
    }
}

/// The same surfaces of the screen at 1024 x 700, 1280 x 800 and 1600 x
/// 1000, to `out/ui/gallery/<width>x<height>/<surface>.png`, for comparing
/// a change to the layout before and after: nothing opened; the frog
/// planned flat; with the views showing 3D and a printed layer; the
/// click-to-pick view; each floating window over the flat plan; the frog
/// with its depth map, its subject mask and the subject as a level; and
/// that with the statistics, and with the level's own filaments' window.
/// The screen is driven by its own calls, not by finding controls, so
/// that it keeps working as the controls change, and the pictures are not
/// checked for unnamed controls. The frog is PHOTOGEN_APP_IMAGE or the one
/// in the test images; its maps PHOTOGEN_APP_DEPTH and PHOTOGEN_APP_MASK,
/// or the ones made in the main checkout's out/. The library is the one
/// the desktop reads, which the screen's host here never writes. What
/// cannot be made is skipped and said.
#[test]
#[ignore = "needs the frog photo, its maps and a library; run with --ignored"]
fn gallery() {
    let started = Instant::now();
    let root = repository().join("out/ui/gallery");
    let _ = std::fs::remove_dir_all(&root);
    let frog = gallery_frog();
    let depth = gallery_map("PHOTOGEN_APP_DEPTH", "out/next/frog-depth.png");
    let mask = gallery_map("PHOTOGEN_APP_MASK", "out/cutouts/frog-mask.png");
    println!("frog {frog:?}, depth map {depth:?}, subject mask {mask:?}");
    let (mut made, mut skipped) = (0, Vec::new());
    for [width, height] in GALLERY_SIZES {
        let size = format!("{width}x{height}");
        let dir = root.join(&size);
        std::fs::create_dir_all(&dir).unwrap();
        let mut g = Gallery { dir, size, made: 0, skipped: Vec::new() };
        let at = Instant::now();
        gallery_at(&mut g, [width, height], frog.clone(), depth.clone(), mask.clone());
        println!("{}: {} pictures in {:.0} s", g.size, g.made, at.elapsed().as_secs_f64());
        made += g.made;
        skipped.append(&mut g.skipped);
    }
    println!("gallery: {made} pictures in {:.0} s, under {}", started.elapsed().as_secs_f64(), root.display());
    for line in &skipped {
        println!("  skipped {line}");
    }
}

/// The gallery's surfaces at one window size.
fn gallery_at(g: &mut Gallery, size: [f32; 2], frog: Option<PathBuf>, depth: Option<PathBuf>, mask: Option<PathBuf>) {
    const FLAT: [&str; 8] = [
        "flat",
        "views-3d-layers",
        "picking",
        "window-export",
        "window-suggestions",
        "window-library",
        "window-printer",
        "window-guide",
    ];
    const MAPS: [&str; 3] = ["maps-level", "statistics", "window-level-filaments"];
    let startup = Startup {
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let Screen { mut harness, told, .. } = screen_sized(startup, size);
    came(&mut harness, Duration::from_secs(20), |app| app.library().is_some());
    harness.run_steps(6);
    g.save(&mut harness, "start");

    // The frog, opened as the file dialog would hand it over, planned flat.
    let Some(frog) = frog else {
        for surface in FLAT.iter().chain(&MAPS) {
            g.skip(surface, "no frog photo: set PHOTOGEN_APP_IMAGE");
        }
        return;
    };
    told.borrow_mut().push(Event::Picked(FileKind::Image, frog));
    if let Err(why) = planned_in_gallery(&mut harness) {
        for surface in FLAT.iter().chain(&MAPS) {
            g.skip(surface, &why);
        }
        return;
    }
    g.save(&mut harness, "flat");

    harness.state_mut().show_pictures(Picture::Solid, Picture::Layer);
    let depth_in_layers = harness.state().outcome().map_or(0, |o| o.summary.cells.depth);
    harness.state_mut().show_layer(depth_in_layers / 2);
    harness.run_steps(4);
    g.save(&mut harness, "views-3d-layers");
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    harness.run_steps(2);

    // The click-to-pick view, once the model has seen the photo.
    harness.state_mut().pick(Target::Subject);
    harness.run_steps(2);
    if harness.state().asking_fetch().is_some() {
        harness.state_mut().answer_fetch(false);
        g.skip("picking", "the click model is not on this machine; `photogen object` fetches it");
    } else if harness.state().picking().is_none() {
        g.skip("picking", "the click-to-pick view did not open");
    } else {
        let ready = |app: &App| matches!(app.picking().map(|p| &p.sight), Some(Sight::Ready(_)));
        if !came(&mut harness, Duration::from_secs(120), ready) {
            println!("picking at {}: the model had not seen the photo after 120 s; drawn as it was", g.size);
        }
        g.save(&mut harness, "picking");
        harness.state_mut().cancel_picking();
        harness.run_steps(3);
    }

    // Each floating window over the flat plan.
    let tmp = repository().join("out/ui/gallery/tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    harness.state_mut().export(Some(tmp.join("frog.3mf")));
    if !came(&mut harness, Duration::from_secs(120), |app| app.export_result().is_some()) {
        g.skip("window-export", "the export did not finish in 120 s");
    } else if let Some(Err(e)) = harness.state().export_result() {
        let why = format!("the export failed: {e}");
        g.skip("window-export", &why);
    } else {
        g.save(&mut harness, "window-export");
    }
    harness.state_mut().close_export_report();

    harness.state_mut().open_suggestions();
    if came(&mut harness, Duration::from_secs(300), |app| app.suggestion_seconds().is_some()) {
        g.save(&mut harness, "window-suggestions");
    } else {
        g.skip("window-suggestions", "no suggestions after 300 s");
    }
    harness.state_mut().close_windows();

    harness.state_mut().open_library_window(false);
    harness.run_steps(4);
    g.save(&mut harness, "window-library");
    harness.state_mut().close_windows();

    harness.state_mut().set_printer_window(true);
    harness.run_steps(6);
    g.save(&mut harness, "window-printer");
    harness.state_mut().set_printer_window(false);

    // The set-up guide at its first step; it takes a few frames to size.
    harness.state_mut().open_wizard();
    harness.state_mut().wizard_go(GuideStep::Printer);
    harness.run_steps(12);
    g.save(&mut harness, "window-guide");
    harness.state_mut().close_wizard();
    harness.run_steps(2);

    // The frog with its depth map and subject mask, the subject a level.
    let (Some(depth), Some(mask)) = (depth, mask) else {
        for surface in MAPS {
            g.skip(surface, "no depth map or subject mask: set PHOTOGEN_APP_DEPTH and PHOTOGEN_APP_MASK");
        }
        return;
    };
    harness.state_mut().open_depth(depth);
    harness.state_mut().open_mask(mask);
    if !came(&mut harness, Duration::from_secs(60), |app| app.maps_loaded() == (true, true)) {
        for surface in MAPS {
            g.skip(surface, "the depth map and subject mask were not read in 60 s");
        }
        return;
    }
    harness.state_mut().subject_as_level();
    if let Err(why) = planned_in_gallery(&mut harness) {
        for surface in MAPS {
            g.skip(surface, &why);
        }
        return;
    }
    g.save(&mut harness, "maps-level");

    harness.state_mut().set_statistics_open(true);
    harness.run_steps(20);
    g.save(&mut harness, "statistics");
    harness.state_mut().set_statistics_open(false);
    harness.run_steps(20);

    harness.state_mut().choose_level_filaments(0);
    harness.run_steps(6);
    g.save(&mut harness, "window-level-filaments");
    harness.state_mut().close_level_filaments();
}
