//! Pictures of the middle of the screen that the gallery does not take:
//! the views in narrow places, a dragged split, a view filling the middle,
//! the crop being drawn and the hole being placed. They need the frog
//! photo, its subject mask and the library the desktop reads, so they run
//! only when asked:
//!
//! ```sh
//! cargo test --release -p photogen-app --test views -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/ui/views/`.
#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::native::Native;
use photogen_app::pictures::Picture;

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The main checkout, which holds the test images and the maps made from
/// them when this is a worktree. They are only read.
fn main_checkout() -> PathBuf {
    let here = repository();
    let Ok(pointer) = std::fs::read_to_string(here.join(".git")) else {
        return here;
    };
    let folder = pointer.trim().strip_prefix("gitdir:").map(|path| PathBuf::from(path.trim()));
    folder.and_then(|folder| folder.ancestors().nth(3).map(PathBuf::from)).unwrap_or(here)
}

fn frog() -> Option<PathBuf> {
    [repository().join("test-images"), main_checkout().join("test-images")].into_iter().find_map(|dir| {
        std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("White-lipped_tree_frog_")))
    })
}

fn screen(size: [f32; 2], startup: Startup) -> Harness<'static, App> {
    Harness::builder().with_size(vec2(size[0], size[1])).wgpu().build_eframe(move |cc| {
        let mut app = App::new(Box::new(Native::new(cc.egui_ctx.clone())), None, startup);
        app.close_wizard();
        app
    })
}

/// Steps the screen until `done`, for at most `limit`.
fn until(harness: &mut Harness<'_, App>, limit: Duration, done: impl Fn(&App) -> bool) {
    let started = Instant::now();
    harness.run_steps(3);
    while !done(harness.state()) {
        assert!(harness.state().plan_error().is_none(), "planning failed: {:?}", harness.state().plan_error());
        assert!(started.elapsed() < limit, "still waiting after {limit:?}");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(3);
}

fn save(harness: &mut Harness<'_, App>, name: &str) {
    let dir = repository().join("out/ui/views");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

#[test]
#[ignore = "needs the frog photo, its subject mask and a library; run with --ignored"]
fn pictures() {
    let Some(frog) = frog() else {
        println!("no frog photo in the test images: nothing drawn");
        return;
    };
    let mask = main_checkout().join("out/cutouts/frog-mask.png");
    for size in [[1024.0, 700.0], [1280.0, 800.0], [1600.0, 1000.0]] {
        let tag = format!("{}x{}", size[0], size[1]);
        let startup = Startup {
            image: Some(frog.clone()),
            calibration: Some(repository().join("calibration.json")),
            filaments: FILAMENTS.split(',').map(String::from).collect(),
            ..Startup::default()
        };
        let mut harness = screen(size, startup);
        until(&mut harness, Duration::from_secs(300), App::planned_and_current);

        // With the dock open the views are at their narrowest.
        harness.state_mut().set_statistics_open(true);
        harness.state_mut().show_pictures(Picture::Solid, Picture::Layer);
        harness.run_steps(4);
        save(&mut harness, &format!("{tag}-dock-3d-layers"));
        harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
        harness.run_steps(4);
        save(&mut harness, &format!("{tag}-dock-flat"));
        harness.state_mut().set_statistics_open(false);
        harness.run_steps(4);

        // The divider dragged a third of the way up.
        let divider = harness.get_by_label("Divider between the two views").rect();
        let to = divider.center() - vec2(0.0, divider.center().y * 0.3);
        harness.drag_at(divider.center());
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.drop_at(to);
        harness.run_steps(3);
        save(&mut harness, &format!("{tag}-dragged"));

        // The second view filling the middle, showing 3D.
        harness.state_mut().show_pictures(Picture::Source, Picture::Solid);
        harness.run_steps(2);
        let lowest = harness.get_all_by_label("Fill the middle with this view").map(|n| n.rect()).max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        harness.hover_at(lowest.center());
        harness.drag_at(lowest.center());
        harness.drop_at(lowest.center());
        harness.run_steps(4);
        save(&mut harness, &format!("{tag}-maximized-3d"));
        harness.get_by_label("Show both views").click();
        harness.run_steps(3);
        harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);

        harness.state_mut().set_cropping(true);
        harness.run_steps(4);
        save(&mut harness, &format!("{tag}-crop"));
        harness.state_mut().set_cropping(false);
        harness.run_steps(2);

        if mask.is_file() {
            harness.state_mut().open_mask(mask.clone());
            until(&mut harness, Duration::from_secs(60), |app| app.maps_loaded().1);
            harness.state_mut().settings_mut().cutout = true;
            harness.state_mut().set_placing(true);
            harness.run_steps(4);
            save(&mut harness, &format!("{tag}-place"));
            harness.state_mut().set_placing(false);
        } else {
            println!("no subject mask at {}: the hole-placing view is not drawn", mask.display());
        }

        // Before anything is opened.
        let mut fresh = screen(size, Startup { filaments: FILAMENTS.split(',').map(String::from).collect(), ..Startup::default() });
        fresh.run_steps(8);
        save(&mut fresh, &format!("{tag}-start"));
    }
}
