//! End to end: photograph a simulated chart, run `photogen calibrate` on the
//! photo, and check that the calibration it writes describes the filaments
//! the chart was "printed" with rather than the library's estimates.

use std::path::Path;
use std::process::Command;

use photogen_core::calibration::{ChartConfig, chart, predict_chart, predict_patch};
use photogen_core::capture::Projection;
use photogen_core::color::linear_to_srgb8;
use photogen_core::filament::Library;
use photogen_core::optics::{EstimateParams, Optics};

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 5.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 9.2, "Type": "PLA", "Owned": true}
]}"##;

const PAPER: f64 = 0.85;
const CORNERS: [[f64; 2]; 4] = [[310.0, 220.0], [1010.0, 250.0], [985.0, 880.0], [280.0, 845.0]];

fn photogen(args: &[&str], dir: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).current_dir(dir).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "photogen {args:?} failed:\n{text}");
    text
}

#[test]
fn calibrate_measures_filaments_from_a_photo() {
    let dir = std::env::temp_dir().join(format!("photogen-calibrate-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();

    // The filaments as they "really" are: darker and quicker to hide than
    // their library color and TD suggest.
    let library = Library::from_hueforge_json(LIBRARY).unwrap();
    let real = EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() };
    let truth: Vec<Optics> = library
        .filaments
        .iter()
        .map(|f| {
            let mut darker = f.clone();
            darker.color = f.color.map(|c| (f32::from(c) * 0.93) as u8);
            darker.estimated_optics(&real)
        })
        .collect();

    // The chart `photogen calibration` writes by default for this set.
    let config = ChartConfig::default();
    let (white, black) = (0, 1);
    let chart = chart(4, black, white, &config).unwrap();
    let (width, height) = (1280u32, 1100u32);
    let layout = &chart.layout;
    let to_chart = Projection::from_corners(layout.width as f64, layout.height as f64, &CORNERS).unwrap().inverse();
    let top = predict_chart(&truth, &chart, PAPER);
    let photo = image::RgbImage::from_fn(width, height, |x, y| {
        let [cx, cy] = to_chart.apply(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let on_chart = cx >= 0.0 && cy >= 0.0 && cx < layout.width as f64 && cy < layout.height as f64;
        let reflectance =
            if on_chart { top.pixels[cy as usize * top.width + cx as usize].map(f64::from) } else { [PAPER; 3] };
        // Uneven light and an arbitrary exposure.
        let light = 0.9 * (1.0 - 0.12 * f64::from(x) / f64::from(width) + 0.08 * f64::from(y) / f64::from(height));
        image::Rgb(linear_to_srgb8(reflectance.map(|r| (r * light) as f32)))
    });
    photo.save(dir.join("photo.png")).unwrap();

    let corners: Vec<String> = CORNERS.iter().map(|c| format!("{},{}", c[0], c[1])).collect();
    let mut args = vec!["calibrate", "photo.png", "--library", "library.json", "--filaments", "white,black,cyan,yellow", "--corners"];
    args.extend(corners.iter().map(String::as_str));
    let report = photogen(&args, &dir);
    assert!(!report.contains("warning"), "{report}");
    assert!(dir.join("out/calibrate/sampled.png").exists());
    assert!(dir.join("out/calibrate/measured-vs-fitted.png").exists());

    let mut calibrated = Library::from_hueforge_json(LIBRARY).unwrap();
    let json = std::fs::read_to_string(dir.join("calibration.json")).unwrap();
    assert!(calibrated.apply_calibration(&json).unwrap().is_empty());
    let params = EstimateParams::default();
    let measured: Vec<Optics> = calibrated.filaments.iter().map(|f| f.measured.expect("all four measured")).collect();
    let estimated: Vec<Optics> = library.filaments.iter().map(|f| f.estimated_optics(&params)).collect();
    let worst = |optics: &[Optics]| {
        layout
            .patches
            .iter()
            .flat_map(|p| {
                let (want, got) = (predict_patch(&truth, layout, p, PAPER), predict_patch(optics, layout, p, PAPER));
                (0..3).map(move |c| (want[c] - got[c]).abs())
            })
            .fold(0.0, f64::max)
    };
    assert!(worst(&measured) < 0.02, "worst patch error {}", worst(&measured));
    assert!(worst(&estimated) > 5.0 * worst(&measured), "the estimates were already close: {}", worst(&estimated));

    // The calibration is picked up by other commands, and a second run
    // keeps what the first measured.
    let listing = photogen(&["filaments", "--library", "library.json", "--calibration", "calibration.json"], &dir);
    assert_eq!(listing.matches("measured").count(), 4, "{listing}");
    let mut partial = vec!["calibrate", "photo.png", "--library", "library.json", "--filaments", "white,black,cyan,yellow", "--out", "calibration.json", "--corners"];
    partial.extend(corners.iter().map(String::as_str));
    assert!(photogen(&partial, &dir).contains("4 filaments measured"));

    std::fs::remove_dir_all(&dir).unwrap();
}
