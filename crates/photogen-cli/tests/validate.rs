//! End to end: write a validation chart, photograph a simulated print of it,
//! and check that `photogen validate` finds the calibrated filaments
//! predict it, and notices when the tools were loaded in another order; then
//! that `photogen fit` measures filaments from the readings it saved.

use std::path::Path;
use std::process::Command;

use photogen_core::calibration::{Patch, PatchKind, predict_patch};
use photogen_core::capture::Projection;
use photogen_core::color::linear_to_srgb8;
use photogen_core::filament::{Library, calibration_json};
use photogen_core::optics::{EstimateParams, Optics};
use photogen_core::validation::ChartFile;

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 5.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 9.2, "Type": "PLA", "Owned": true}
]}"##;

const PAPER: f64 = 0.85;
const CORNERS: [[f64; 2]; 4] = [[250.0, 240.0], [1050.0, 262.0], [1035.0, 795.0], [232.0, 770.0]];

fn photogen(args: &[&str], dir: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).current_dir(dir).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "photogen {args:?} failed:\n{text}");
    text
}

/// A photo of the chart as printed with `printed` optics per tool: patches
/// on the white the rest of the chart is made of, in uneven light.
fn photograph(chart: &ChartFile, printed: &[Optics], path: &Path) {
    let layout = &chart.layout;
    let (width, height) = (1280u32, 1000u32);
    let to_chart = Projection::from_corners(layout.width as f64, layout.height as f64, &CORNERS).unwrap().inverse();
    let depth = layout.patches[0].stack.len();
    let white = Patch { kind: PatchKind::Reference, stack: vec![layout.base as u8; depth], rect_px: [0; 4] };
    let white = predict_patch(printed, layout, &white, PAPER);
    let colors: Vec<[f64; 3]> = layout.patches.iter().map(|p| predict_patch(printed, layout, p, PAPER)).collect();
    let photo = image::RgbImage::from_fn(width, height, |x, y| {
        let [cx, cy] = to_chart.apply(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let on_chart = cx >= 0.0 && cy >= 0.0 && cx < layout.width as f64 && cy < layout.height as f64;
        let reflectance = if !on_chart {
            [PAPER; 3]
        } else {
            let patch = layout.patches.iter().position(|p| {
                let [l, t, r, b] = p.rect_px.map(|v| v as f64);
                cx >= l && cx < r && cy >= t && cy < b
            });
            patch.map_or(white, |i| colors[i])
        };
        let light = 0.9 * (1.0 - 0.12 * f64::from(x) / f64::from(width) + 0.08 * f64::from(y) / f64::from(height));
        image::Rgb(linear_to_srgb8(reflectance.map(|r| (r * light) as f32)))
    });
    photo.save(path).unwrap();
}

/// The mean color difference `validate` reports on the line starting with
/// `label`.
fn mean(report: &str, label: &str) -> f32 {
    let line = report.lines().find(|l| l.trim_start().starts_with(label)).unwrap_or_else(|| panic!("no {label:?} in:\n{report}"));
    line[line.find(label).unwrap() + label.len()..].split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn validate_compares_a_photo_with_the_calibrated_model() {
    let dir = std::env::temp_dir().join(format!("photogen-validate-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();

    // The filaments as measured: quicker to hide than color and TD suggest.
    let mut library = Library::from_hueforge_json(LIBRARY).unwrap();
    let real = EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() };
    for f in &mut library.filaments {
        f.measured = Some(f.estimated_optics(&real));
    }
    let truth: Vec<Optics> = library.filaments.iter().map(|f| f.measured.unwrap()).collect();
    std::fs::write(dir.join("calibration.json"), calibration_json(&library.filaments)).unwrap();

    let shared = ["--library", "library.json", "--calibration", "calibration.json"];
    let made = photogen(&[&["validation", "--filaments", "white,black,cyan,yellow"], &shared[..]].concat(), &dir);
    assert!(made.contains("41 flat-style and 27 relief-style mixes"), "{made}");
    assert!(!made.contains("note:"), "{made}");
    for file in ["out/validation.3mf", "out/validation.preview.png", "out/validation.chart.json"] {
        assert!(dir.join(file).exists(), "{file} missing");
    }
    let chart = ChartFile::from_json(&std::fs::read_to_string(dir.join("out/validation.chart.json")).unwrap()).unwrap();
    assert_eq!(chart.filaments, ["Test White", "Test Black", "Test Cyan", "Test Yellow"]);

    let corners: Vec<String> = CORNERS.iter().map(|c| format!("{},{}", c[0], c[1])).collect();
    let validate = |photo: &str| {
        let mut args = vec!["validate", photo];
        args.extend(shared);
        args.push("--corners");
        args.extend(corners.iter().map(String::as_str));
        photogen(&args, &dir)
    };

    // Printed as calibrated: predictions hold, and far better than the
    // uncalibrated estimates do.
    photograph(&chart, &truth, &dir.join("photo.png"));
    let report = validate("photo.png");
    assert!(!report.contains("warning"), "{report}");
    assert!(mean(&report, "all mixes, calibrated") < 1.0, "{report}");
    assert!(mean(&report, "all mixes, from color and TD alone") > 5.0 * mean(&report, "all mixes, calibrated"), "{report}");
    assert!(mean(&report, "all mixes, refitted to this chart") < 1.0, "{report}");
    for file in ["sampled.png", "printed-vs-predicted.png", "measurements.csv", "reading.json"] {
        assert!(dir.join("out/validate").join(file).exists(), "{file} missing");
    }
    let table = std::fs::read_to_string(dir.join("out/validate/measurements.csv")).unwrap();
    assert_eq!(table.lines().count(), 1 + chart.layout.patches.len());
    assert!(table.contains("\nreference,20 White,") && table.contains("\nswatch,20 Cyan,"), "{table}");

    // Printed with cyan and yellow in each other's tools: noticed.
    photograph(&chart, &[truth[0], truth[1], truth[3], truth[2]], &dir.join("swapped.png"));
    let report = validate("swapped.png");
    assert!(report.contains("warning: tool 3's patch looks like Test Yellow, not Test Cyan"), "{report}");
    assert!(report.contains("warning: tool 4's patch looks like Test Cyan, not Test Yellow"), "{report}");
    assert!(mean(&report, "all mixes, calibrated") > 5.0, "{report}");

    // Printed with filaments that are not as calibrated: predictions miss,
    // and fitting the saved reading (alone, then together with a second
    // photo's) measures them.
    let other = EstimateParams { hiding_fraction: 0.1, hiding_contrast: 0.25, ..Default::default() };
    let printed: Vec<Optics> = library.filaments.iter().map(|f| f.estimated_optics(&other)).collect();
    photograph(&chart, &printed, &dir.join("other.png"));
    let mut args = vec!["validate", "other.png", "--check", "out/other"];
    args.extend(shared);
    args.push("--corners");
    args.extend(corners.iter().map(String::as_str));
    let report = photogen(&args, &dir);
    assert!(mean(&report, "all mixes, calibrated") > 2.0, "{report}");

    let fitted = photogen(&["fit", "out/other/reading.json", "--library", "library.json", "--out", "fitted.json"], &dir);
    assert!(fitted.contains("Wrote fitted.json (4 filaments measured)"), "{fitted}");
    let calibration = args.iter().position(|&a| a == "--calibration").unwrap() + 1;
    args[calibration] = "fitted.json";
    let report = photogen(&args, &dir);
    assert!(mean(&report, "all mixes, calibrated") < 1.0, "{report}");

    let both = ["fit", "out/other/reading.json", "out/other/reading.json", "--library", "library.json", "--out", "both.json"];
    let fitted = photogen(&both, &dir);
    assert_eq!(fitted.matches("1.000 / 1.000 / 1.000").count(), 2, "{fitted}");
    std::fs::write(dir.join("broken.json"), "{}").unwrap();
    let refused = Command::new(env!("CARGO_BIN_EXE_photogen")).args(["fit", "broken.json", "--library", "library.json"]).current_dir(&dir).output().unwrap();
    assert!(!refused.status.success());

    std::fs::remove_dir_all(&dir).unwrap();
}
