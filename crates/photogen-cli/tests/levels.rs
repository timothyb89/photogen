//! End to end: plan a print with two objects on levels of their own, from
//! mask pictures, and check that the exported print stands each object at
//! its height, the later one on top where they overlap.

use std::path::Path;
use std::process::{Command, Output};

use photogen_core::frame::PrintFile;

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 5.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 9.2, "Type": "PLA", "Owned": true}
]}"##;

fn photogen(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).current_dir(dir).output().unwrap()
}

#[test]
fn simulate_stands_each_object_on_its_own_level() {
    let dir = std::env::temp_dir().join(format!("photogen-levels-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    // A pale ground, a green block on the left and a blue one on the right
    // that overlaps it in the middle.
    let green = |x: u32, y: u32| (10..70).contains(&x) && (20..60).contains(&y);
    let blue = |x: u32, y: u32| (50..110).contains(&x) && (20..60).contains(&y);
    image::RgbImage::from_fn(120, 80, |x, y| {
        image::Rgb(if blue(x, y) { [40, 120, 200] } else if green(x, y) { [60, 140, 60] } else { [220, 215, 200] })
    })
    .save(dir.join("image.png"))
    .unwrap();
    let mask = |on: &dyn Fn(u32, u32) -> bool, name: &str| {
        image::GrayImage::from_fn(120, 80, |x, y| image::Luma([if on(x, y) { 255 } else { 0 }])).save(dir.join(name)).unwrap();
    };
    mask(&green, "green.png");
    mask(&blue, "blue.png");

    let common = ["simulate", "image.png", "--library", "library.json", "--filaments", "black,white,cyan,yellow", "--width-mm", "48"];
    let levels = [&common[..], &["--level", "green.png:0.4", "--level", "blue.png:0.8", "--out", "levels", "--export", "levels.3mf"]].concat();
    let output = photogen(&levels, &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    // The green block's two free corners are rounded by a pixel or so, as
    // a smoothed mask's are.
    let line = "Levels, bottom first, with their share of the picture: the ground 58.4% at 0.00 mm (0 layers); green 16.6% at 0.40 mm (5 layers); blue 25.0% at 0.80 mm (10 layers)";
    assert!(report.contains(line), "{report}");
    assert!(report.contains("Print: 48 x 32 x 2.20 mm"), "{report}");
    for picture in ["texture.png", "shaded.png", "layer_15.png"] {
        assert!(dir.join("levels").join(picture).exists(), "{picture} was not written");
    }
    // Five layers of color everywhere, on five or ten of base under the
    // objects; the blue one on top where they overlap.
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("levels.print.json")).unwrap()).unwrap();
    let height = |x: usize| print.column(x, print.height / 2).len();
    assert_eq!([height(1), height(12), height(40), height(60), height(100), height(118)], [5, 10, 10, 15, 15, 5]);

    // The same levels from a levels file, as the app saves them, plan the
    // same print, named as the file names them; a mask alone is one level.
    let saved = |name: &str, height_mm: f64| photogen_io::levels::SavedLevel {
        name: name.into(),
        height_mm,
        mask: photogen_io::load_mask(&dir.join(format!("{name}.png"))).unwrap(),
    };
    photogen_io::levels::save_levels(&[saved("green", 0.4), saved("blue", 0.8)], &dir.join("levels.json")).unwrap();
    let from_file = [&common[..], &["--levels", "levels.json", "--export", "from-file.3mf"]].concat();
    let output = photogen(&from_file, &dir);
    let again = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{again}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(again.contains(line), "{again}");
    assert_eq!(std::fs::read(dir.join("from-file.3mf")).unwrap(), std::fs::read(dir.join("levels.3mf")).unwrap());
    let mixed = [&common[..], &["--levels", "green.png", "--level", "blue.png:0.8"]].concat();
    let output = photogen(&mixed, &dir);
    assert!(String::from_utf8_lossy(&output.stdout).contains("; green 16.6% at 1.04 mm (13 layers); blue 25.0% at 0.80 mm (10 layers)"));

    // A level is a mask and a height.
    let bad = photogen(&[&common[..], &["--level", "green.png"]].concat(), &dir);
    assert!(!bad.status.success() && String::from_utf8_lossy(&bad.stderr).contains("--level takes a mask and a height"));

    std::fs::remove_dir_all(&dir).unwrap();
}
