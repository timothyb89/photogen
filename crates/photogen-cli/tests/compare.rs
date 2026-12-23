//! End to end: plan and export a framed print, photograph a simulated print
//! of it, and check that `photogen compare` finds it as planned, measures
//! its stacks, and notices tools loaded in another order. Then the same for
//! a sheet of two prints planned differently.

use std::path::{Path, PathBuf};
use std::process::Command;

use photogen_core::capture::Projection;
use photogen_core::color::linear_to_srgb8;
use photogen_core::filament::{Library, calibration_json};
use photogen_core::frame::PrintFile;
use photogen_core::optics::{EstimateParams, Optics};
use photogen_core::proof::expected;
use photogen_core::validation::ReadingFile;

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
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

/// A photo of the print as made with `printed` optics per tool, lying on
/// paper in uneven light and seen at an angle.
fn photograph(print: &PrintFile, printed: &[Optics], path: &Path) {
    let (width, height) = (1280u32, 1000u32);
    let to_print = Projection::from_corners(print.width as f64, print.height as f64, &CORNERS).unwrap().inverse();
    let colors = expected(print, printed, PAPER);
    let photo = image::RgbImage::from_fn(width, height, |x, y| {
        let [px, py] = to_print.apply(f64::from(x) + 0.5, f64::from(y) + 0.5);
        let on_print = px >= 0.0 && py >= 0.0 && px < print.width as f64 && py < print.height as f64;
        let reflectance =
            if on_print { colors[print.column_of[py as usize * print.width + px as usize] as usize] } else { [PAPER; 3] };
        let light = 0.9 * (1.0 - 0.12 * f64::from(x) / f64::from(width) + 0.08 * f64::from(y) / f64::from(height));
        image::Rgb(linear_to_srgb8(reflectance.map(|r| (r * light) as f32)))
    });
    photo.save(path).unwrap();
}

/// The figure in column `column` of the report line starting with `label`.
fn figure(report: &str, label: &str, column: usize) -> f32 {
    let line = report.lines().find(|l| l.trim_start().starts_with(label)).unwrap_or_else(|| panic!("no {label:?} in:\n{report}"));
    line[line.find(label).unwrap() + label.len()..].split_whitespace().nth(column).unwrap().trim_end_matches(',').parse().unwrap()
}

const SHARED: [&str; 4] = ["--library", "library.json", "--calibration", "calibration.json"];

/// A working directory holding a library, the filaments as measured (and
/// those measurements), and an image to print.
fn setup(name: &str) -> (PathBuf, Vec<Optics>) {
    let dir = std::env::temp_dir().join(format!("photogen-{name}-test-{}", std::process::id()));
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

    // An image of flat blocks, so the plan has stacks large enough to measure.
    let blocks: [[u8; 3]; 6] = [[40, 60, 40], [200, 210, 190], [60, 140, 90], [150, 180, 60], [70, 110, 150], [110, 120, 110]];
    let source = image::RgbImage::from_fn(90, 60, |x, y| image::Rgb(blocks[(x / 30 + 3 * (y / 30)) as usize]));
    source.save(dir.join("blocks.png")).unwrap();
    (dir, truth)
}

fn corner_args() -> Vec<String> {
    CORNERS.iter().map(|c| format!("{},{}", c[0], c[1])).collect()
}

#[test]
fn compare_reads_a_photo_of_a_framed_print_against_its_plan() {
    let (dir, truth) = setup("compare");
    let shared = SHARED;
    let mut args = vec!["simulate", "blocks.png", "--filaments", "black,white,cyan,yellow", "--width-mm", "80"];
    args.extend(["--out", "out/sim", "--export", "out/blocks.3mf", "--frame"]);
    args.extend(shared);
    let made = photogen(&args, &dir);
    assert!(made.contains("Wrote out/blocks.3mf (88 x "), "{made}");
    for file in ["out/blocks.3mf", "out/blocks.preview.png", "out/blocks.print.json", "out/sim/compare.png", "out/sim/measured.png"] {
        assert!(dir.join(file).exists(), "{file} missing");
    }
    assert!(made.contains("is taken for black"), "{made}");
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("out/blocks.print.json")).unwrap()).unwrap();
    assert_eq!(print.filaments, ["Test Black", "Test White", "Test Cyan", "Test Yellow"]);
    assert_eq!((print.width, print.image_px, print.swatches_px.len()), (220, [10, 10, 210, 143], 4));

    let corners = corner_args();
    let compare_with = |photo: &str, print: &str| {
        let mut args = vec!["compare", photo, "--print", print];
        args.extend(shared);
        args.push("--corners");
        args.extend(corners.iter().map(String::as_str));
        photogen(&args, &dir)
    };
    let compare = |photo: &str| compare_with(photo, "out/blocks.print.json");

    // Printed as planned: every measured stack is as predicted, the whole
    // image agrees, and the uncalibrated estimates do far worse.
    photograph(&print, &truth, &dir.join("photo.png"));
    let report = compare("photo.png");
    assert!(!report.contains("warning: tool"), "{report}");
    assert!(figure(&report, "calibrated", 0) >= 4.0, "{report}");
    assert!(figure(&report, "calibrated", 1) < 1.0, "{report}");
    assert!(figure(&report, "from color and TD alone", 1) > 5.0 * figure(&report, "calibrated", 1), "{report}");
    assert!(figure(&report, "Whole image, both smoothed over 1 mm: mean", 0) < 1.5, "{report}");
    assert!(figure(&report, "Whole image, as it is seen, smoothed likewise: mean", 0) < 2.5, "{report}");
    // The exported 3MF alone says what was planned: read in place of the
    // description beside it, the photo is judged the same.
    assert_eq!(compare_with("photo.png", "out/blocks.3mf"), report);
    for file in ["predicted-vs-printed.png", "as-viewed.png", "printed.png", "difference.png", "stacks.csv", "reading.json"] {
        assert!(dir.join("out/compare").join(file).exists(), "{file} missing");
    }
    let reading = ReadingFile::from_json(&std::fs::read_to_string(dir.join("out/compare/reading.json")).unwrap()).unwrap();
    assert!(reading.layout.patches.len() > 4 + 4, "{}", reading.layout.patches.len());

    // Printed with cyan and yellow in each other's tools: noticed.
    photograph(&print, &[truth[0], truth[1], truth[3], truth[2]], &dir.join("swapped.png"));
    let report = compare("swapped.png");
    assert!(report.contains("warning: tool 3's swatch looks like Test Yellow, not Test Cyan"), "{report}");
    assert!(report.contains("warning: tool 4's swatch looks like Test Cyan, not Test Yellow"), "{report}");

    // A print exported without a frame cannot be compared.
    let bare = ["simulate", "blocks.png", "--filaments", "black,white,cyan,yellow", "--width-mm", "80", "--out", "out/sim", "--export", "out/bare.3mf"];
    photogen(&[&bare[..], &shared[..]].concat(), &dir);
    let refused = Command::new(env!("CARGO_BIN_EXE_photogen"))
        .args(["compare", "photo.png", "--print", "out/bare.print.json", "--library", "library.json", "--corners"])
        .args(&corners)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no frame"));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_sheet_of_prints_is_compared_print_by_print() {
    let (dir, truth) = setup("sheet");
    // Blocks again, one of them as light as the white filament itself.
    let blocks: [[u8; 3]; 6] = [[40, 60, 40], [232, 224, 221], [60, 140, 90], [150, 180, 60], [70, 110, 150], [110, 120, 110]];
    let source = image::RgbImage::from_fn(90, 60, |x, y| image::Rgb(blocks[(x / 30 + 3 * (y / 30)) as usize]));
    source.save(dir.join("light.png")).unwrap();
    let simulate = |name: &str, extra: &[&str]| {
        let (out, export) = (format!("out/{name}"), format!("out/{name}.3mf"));
        let mut args = vec!["simulate", "light.png", "--filaments", "black,white,cyan,yellow", "--width-mm", "40"];
        args.extend(["--out", &out, "--export", &export]);
        args.extend(SHARED);
        args.extend(extra);
        photogen(&args, &dir)
    };
    // The whole image as planned by default, and its top half with white
    // kept off the top.
    simulate("plain", &[]);
    let covered = simulate("covered", &["--cover", "white", "--crop", "0,0,1,0.5"]);
    assert!(covered.contains("Print: 40 x 13 mm") && covered.contains("Never on top: White"), "{covered}");

    let laid = photogen(&[&["sheet", "out/plain.print.json", "out/covered.print.json", "--out", "out/both.3mf"][..], &SHARED[..]].concat(), &dir);
    assert!(laid.contains("row 1: plain | covered"), "{laid}");
    // Laid out from the prints' 3MFs, the sheet is the same.
    let from_3mf = photogen(&[&["sheet", "out/plain.3mf", "out/covered.3mf", "--out", "out/again.3mf"][..], &SHARED[..]].concat(), &dir);
    assert!(from_3mf.contains("row 1: plain | covered"), "{from_3mf}");
    assert_eq!(std::fs::read(dir.join("out/again.print.json")).unwrap(), std::fs::read(dir.join("out/both.print.json")).unwrap());
    for file in ["out/both.3mf", "out/both.preview.png", "out/both.print.json"] {
        assert!(dir.join(file).exists(), "{file} missing");
    }
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("out/both.print.json")).unwrap()).unwrap();
    let panels: Vec<(&str, [usize; 4])> = print.panels.iter().map(|p| (p.name.as_str(), p.rect_px)).collect();
    assert_eq!(panels, [("plain", [10, 10, 110, 77]), ("covered", [115, 10, 215, 43])]);
    assert_eq!((print.image_px, print.swatches_px.len()), ([10, 10, 215, 77], 4));
    let white_on_top = |[left, top, right, bottom]: [usize; 4]| {
        (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))).filter(|&(x, y)| print.column(x, y).last() == Some(&1)).count()
    };
    assert!(white_on_top(panels[0].1) > 100);
    assert_eq!(white_on_top(panels[1].1), 0);

    photograph(&print, &truth, &dir.join("photo.png"));
    let corners = corner_args();
    let mut args = vec!["compare", "photo.png", "--print", "out/both.print.json"];
    args.extend(SHARED);
    args.push("--corners");
    args.extend(corners.iter().map(String::as_str));
    let report = photogen(&args, &dir);
    assert!(!report.contains("Whole image"), "{report}");
    for panel in ["plain", "covered"] {
        assert!(figure(&report, &format!("Panel {panel}, its"), 0) >= 3.0, "{report}");
        assert!(figure(&report, &format!("Panel {panel}, its {} measured stacks", figure(&report, &format!("Panel {panel}, its"), 0)), 4) < 1.0, "{report}");
        assert!(figure(&report, &format!("Panel {panel}, both smoothed over 1 mm: mean"), 0) < 1.5, "{report}");
    }

    // What cannot be done is refused with a reason.
    let refused = |args: &[&str], why: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).args(SHARED).current_dir(&dir).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success() && said.contains(why), "{args:?}: {said}");
    };
    let simulate = ["simulate", "blocks.png", "--filaments", "black,white,cyan,yellow", "--out", "out/no"];
    refused(&[&simulate[..], &["--mode", "relief", "--cover", "white"]].concat(), "flat prints");
    refused(&[&simulate[..], &["--crop", "0.5,0,0.4,1"]].concat(), "fractions of the image");
    refused(&[&simulate[..], &["--cover", "black,white,cyan,yellow"]].concat(), "kept off the top");
    refused(&["sheet", "out/both.print.json"], "without frames");

    std::fs::remove_dir_all(&dir).unwrap();
}
