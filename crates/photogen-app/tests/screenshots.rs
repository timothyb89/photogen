//! Pictures of the screen with real plans on it, for looking at the layout.
//! They need a photo, its depth map and HueForge's library on this machine,
//! so they run only when asked:
//!
//! ```sh
//! PHOTOGEN_APP_IMAGE=photo.jpg PHOTOGEN_APP_DEPTH=depth.png \
//!   cargo test --release -p photogen-app --test screenshots -- --ignored --nocapture
//! ```
//!
//! The pictures are written to `out/app/`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::app::{App, Startup};
use photogen_app::native::Native;
use photogen_app::pictures::Picture;
use photogen_app::view::View;
use photogen_core::job::Mode;
use photogen_core::printer::SNAPMAKER_U1;

const FILAMENTS: &str = "charcoal black,cotton white,translucent yellow,translucent cyan";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn screen(startup: Startup) -> Harness<'static, App> {
    Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(move |cc| {
            let host = Native::new(cc.egui_ctx.clone(), SNAPMAKER_U1);
            App::new(Box::new(host), SNAPMAKER_U1, None, startup)
        })
}

/// Steps the screen until the plan of its current inputs is on it.
fn wait_for_plan(harness: &mut Harness<'_, App>) {
    let started = Instant::now();
    // A few steps first, so that a change just made is noticed.
    harness.run_steps(3);
    while !harness.state().planned_and_current() {
        if let Some(error) = harness.state().plan_error() {
            panic!("planning failed: {error}");
        }
        assert!(started.elapsed() < Duration::from_secs(300), "no plan after five minutes");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    harness.run_steps(3);
}

fn save(harness: &mut Harness<'_, App>, name: &str) {
    let dir = repository().join("out/app");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.png"));
    harness.render().expect("the screen renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}

#[test]
#[ignore = "needs a photo, a depth map and HueForge's library; see the module's comment"]
fn screenshots() {
    let Ok(image) = std::env::var("PHOTOGEN_APP_IMAGE") else {
        panic!("set PHOTOGEN_APP_IMAGE to a photo");
    };
    let depth = std::env::var("PHOTOGEN_APP_DEPTH").ok().map(PathBuf::from);
    let startup = Startup {
        image: Some(image.into()),
        depth: depth.clone(),
        calibration: Some(repository().join("calibration.json")),
        filaments: FILAMENTS.split(',').map(String::from).collect(),
        ..Startup::default()
    };
    let mut harness = screen(startup);

    // The default flat plan; with a depth map loaded but no texture asked
    // for, it is the same plan as without one.
    wait_for_plan(&mut harness);
    for line in harness.state().report().unwrap().lines() {
        println!("{line}");
    }
    save(&mut harness, "flat");

    // Close on the frog's eye, where each printed pixel should be a block.
    harness.state_mut().show_pictures(Picture::Source, Picture::Errors);
    harness.state_mut().set_view(View { scale: 10.0, center: [0.35, 0.53] });
    harness.run_steps(2);
    save(&mut harness, "flat-zoomed-errors");
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    harness.state_mut().set_view(View::FIT);

    harness.state_mut().set_framed(true);
    harness.state_mut().export(Some(repository().join("out/app/frog.3mf")));
    let started = Instant::now();
    while harness.state().export_result().is_none() {
        assert!(started.elapsed() < Duration::from_secs(120), "no export after two minutes");
        std::thread::sleep(Duration::from_millis(50));
        harness.step();
    }
    assert_eq!(harness.state().export_result(), Some(Ok(())));
    harness.run_steps(2);
    save(&mut harness, "flat-exported");

    if depth.is_some() {
        harness.state_mut().settings_mut().texture_mm = 0.8;
        wait_for_plan(&mut harness);
        harness.state_mut().show_pictures(Picture::Source, Picture::Shaded);
        harness.run_steps(2);
        save(&mut harness, "textured-shaded");
        for line in harness.state().report().unwrap().lines().iter().take(4) {
            println!("{line}");
        }

        harness.state_mut().show_pictures(Picture::Height, Picture::Layer);
        harness.state_mut().show_layer(8);
        harness.get_by_label_contains("Layers (").click();
        harness.run_steps(4);
        save(&mut harness, "textured-layers");
        harness.state_mut().settings_mut().texture_mm = 0.0;
    }

    harness.state_mut().settings_mut().mode = Mode::Relief;
    harness.state_mut().show_pictures(Picture::Source, Picture::Predicted);
    wait_for_plan(&mut harness);
    save(&mut harness, "relief");
    harness.state_mut().show_pictures(Picture::Ramps, Picture::Shaded);
    harness.run_steps(2);
    save(&mut harness, "relief-ramps");
}
