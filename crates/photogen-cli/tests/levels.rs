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
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 9.2, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Red", "Color": "#c81e1e", "Transmissivity": 2.0, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Navy", "Color": "#1e3cc8", "Transmissivity": 2.0, "Type": "PLA", "Owned": true}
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

    // The exported file keeps what it was planned from: the photo's own
    // file, the levels with their masks, the filaments and the settings,
    // and beside them what was planned.
    let exported = std::fs::read(dir.join("levels.3mf")).unwrap();
    let project = photogen_io::project::Project::from_3mf(&exported).unwrap();
    let photo = project.photo.here().unwrap();
    assert_eq!((project.title.as_str(), photo.name.as_str()), ("image", "image.png"));
    assert_eq!(*photo.bytes, std::fs::read(dir.join("image.png")).unwrap());
    assert_eq!(project.filaments.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Black", "White", "Cyan", "Yellow"]);
    assert_eq!((project.settings.width_mm, project.settings.levels.len(), project.levels[1].name.as_str()), (48.0, 2, "blue"));
    assert_eq!(project.levels[0].mask, photogen_io::load_mask(&dir.join("green.png")).unwrap());
    assert_eq!(photogen_io::project::description_from_3mf(&exported).unwrap(), Some(print.clone()));
    // `photogen project` says what it holds and unpacks it.
    let output = photogen(&["project", "levels.3mf", "--out", "unpacked"], &dir);
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}\n{}", String::from_utf8_lossy(&output.stderr));
    for line in [
        "levels.3mf: the print \"image\", exported for the Snapmaker U1",
        "Photo: image.png (120 x 80 px",
        "  3: Test Cyan  #08abfb  TD 5.3 mm, optics estimated from its color and TD",
        "Level 2: \"blue\", 0.8 mm above the ground",
        "What was planned is in the file too (120 x 80 pixels",
        "Wrote photo.png, levels.json, settings.json, filaments.json to unpacked",
    ] {
        assert!(said.contains(line), "{line:?} not in:\n{said}");
    }
    assert_eq!(std::fs::read(dir.join("unpacked/photo.png")).unwrap(), std::fs::read(dir.join("image.png")).unwrap());
    let unpacked = photogen_io::read_settings(&dir.join("unpacked/settings.json")).unwrap();
    assert_eq!(unpacked, project.settings);
    assert_eq!(photogen_io::levels::read_levels(&dir.join("unpacked/levels.json")).unwrap(), project.levels);
    // A 3MF that is not one of photogen's has no project to show.
    let plain = photogen_core::export::write_3mf(
        &photogen_core::export::PrintVolume {
            width: 1,
            height: 1,
            pixel_mm: 0.4,
            layers: vec![photogen_core::export::VolumeLayer { thickness_mm: 0.2, cells: vec![0] }],
        },
        &["Test Black".to_string()],
        "plain",
    )
    .unwrap();
    std::fs::write(dir.join("plain.3mf"), plain).unwrap();
    let refused = photogen(&["project", "plain.3mf"], &dir);
    assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("holds no photogen project"));

    // Exported without its pictures, the file names the photo and keeps
    // the rest; the photo is taken from a folder that holds it, and only
    // if it is the very photo.
    let lean = [&common[..], &["--level", "green.png:0.4", "--level", "blue.png:0.8", "--export", "lean/levels.3mf", "--without-pictures"]].concat();
    assert!(photogen(&lean, &dir).status.success());
    let (whole, without) = (exported.len(), std::fs::read(dir.join("lean/levels.3mf")).unwrap());
    assert!(without.len() < whole);
    let named = photogen_io::project::Project::from_3mf(&without).unwrap();
    assert!(named.photo.here().is_none());
    assert_eq!((&named.settings, &named.levels, &named.filaments), (&project.settings, &project.levels, &project.filaments));
    assert_eq!(photogen_io::project::description_from_3mf(&without).unwrap(), Some(print.clone()));
    let said = |args: &[&str]| {
        let output = photogen(args, &dir);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let alone = said(&["project", "lean/levels.3mf", "--out", "lean/unpacked"]);
    assert!(alone.contains("Photo: image.png (120 x 80 px), ") && alone.contains(", not in the file (SHA-256 "), "{alone}");
    assert!(alone.contains("The file names without holding the photo image.png (120 x 80 px): give --pictures DIR"), "{alone}");
    assert!(alone.contains("Wrote levels.json, settings.json, filaments.json to lean/unpacked"), "{alone}");
    let found = said(&["project", "lean/levels.3mf", "--pictures", ".", "--out", "lean/found"]);
    assert!(found.contains("Photo: image.png (120 x 80 px, ") && found.contains("not in the file; found in ."), "{found}");
    assert!(!found.contains("names without holding"), "{found}");
    assert_eq!(std::fs::read(dir.join("lean/found/photo.png")).unwrap(), std::fs::read(dir.join("image.png")).unwrap());
    // Another picture under the photo's name is not taken for it.
    std::fs::create_dir_all(dir.join("other")).unwrap();
    std::fs::copy(dir.join("green.png"), dir.join("other/image.png")).unwrap();
    let other = said(&["project", "lean/levels.3mf", "--pictures", "other"]);
    assert!(other.contains("not in the file (SHA-256 ") && other.contains("names without holding the photo"), "{other}");

    // The same levels from a levels file, as the app saves them, plan the
    // same print, named as the file names them; a mask alone is one level.
    let saved = |name: &str, height_mm: f64| {
        photogen_io::levels::SavedLevel::new(name, height_mm, photogen_io::load_mask(&dir.join(format!("{name}.png"))).unwrap())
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

#[test]
fn simulate_pauses_for_a_levels_own_filaments() {
    let dir = std::env::temp_dir().join(format!("photogen-own-levels-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    // A ground that runs from dark green to pale yellow and toward blue,
    // which takes all four of the print's filaments, and on it a block
    // that runs from blue to red.
    let block = |x: u32, y: u32| (50..110).contains(&x) && (20..60).contains(&y);
    image::RgbImage::from_fn(120, 80, |x, y| {
        let (x8, y8) = (x as u8, y as u8);
        image::Rgb(if block(x, y) { [60 + 2 * (x8 - 50), 30, 200 - 2 * (x8 - 50)] } else { [40 + x8, 90 + x8, 30 + 2 * y8] })
    })
    .save(dir.join("image.png"))
    .unwrap();
    image::GrayImage::from_fn(120, 80, |x, y| image::Luma([if block(x, y) { 255 } else { 0 }])).save(dir.join("blue.png")).unwrap();
    let common = ["simulate", "image.png", "--library", "library.json", "--filaments", "black,white,cyan,yellow", "--width-mm", "48"];

    // Its own filaments, two of them not the print's: six filaments on a
    // printer that holds four, so the print pauses under the block for
    // them to be put in.
    let own = [&common[..], &["--level", "blue.png:0.8", "--level-filaments", "blue=navy,white,red", "--out", "own", "--export", "own.3mf"]].concat();
    let output = photogen(&own, &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(report.contains("Filaments of blue: Navy, White, Red; "), "{report}");
    assert!(report.contains("on a 0.40 mm slab of Navy over Black"), "{report}");
    assert!(report.contains("Mean color error vs source image by level: the ground "), "{report}");
    assert!(report.contains("Pause 1 of 1, with the print 1.40 mm tall, by the slicer's filament numbers: 1 from Test Black to Test Navy; 2 from Test White to Test Red"), "{report}");
    assert!(report.contains("Pause 1, with the print 1.40 mm tall, before layer 17 (the layer whose top is at 1.48 mm):"), "{report}");
    // The sheet is kept beside the file, and the file carries the pause
    // and parts on the printer's four tools only.
    let sheet = std::fs::read_to_string(dir.join("own.swaps.txt")).unwrap();
    assert!(sheet.contains("  filament 1: take out Test Black, put in Test Navy\n"), "{sheet}");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(dir.join("own.3mf")).unwrap()).unwrap();
    let mut read = |path: &str| {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut archive.by_name(path).unwrap(), &mut text).unwrap();
        text
    };
    assert!(read("Metadata/custom_gcode_per_layer.xml").contains(r#"<layer top_z="1.4800" type="1" "#));
    let parts = read("Metadata/model_settings.config");
    assert!(parts.contains(r#"value="Test Navy (filament 1, from the pause at 1.40 mm)""#), "{parts}");
    assert!(!parts.contains(r#"key="extruder" value="5""#), "{parts}");
    // The level by its number, and from a levels file that names its filaments.
    let numbered = [&common[..], &["--level", "blue.png:0.8", "--level-filaments", "1=navy,white,red", "--export", "numbered.3mf"]].concat();
    assert!(photogen(&numbered, &dir).status.success());
    assert_eq!(std::fs::read(dir.join("numbered.3mf")).unwrap(), std::fs::read(dir.join("own.3mf")).unwrap());
    let set = photogen_io::levels::SavedSet { filaments: vec!["Test Navy".into(), "Test White".into(), "Test Red".into()], ..Default::default() };
    let mask = photogen_io::load_mask(&dir.join("blue.png")).unwrap();
    let with_set = photogen_io::levels::SavedLevel { filaments: Some(set), ..photogen_io::levels::SavedLevel::new("blue", 0.8, mask) };
    photogen_io::levels::save_levels(&[with_set], &dir.join("own-levels.json")).unwrap();
    let from_file = [&common[..], &["--levels", "own-levels.json", "--export", "own-from-file.3mf"]].concat();
    assert!(photogen(&from_file, &dir).status.success());
    assert_eq!(std::fs::read(dir.join("own-from-file.3mf")).unwrap(), std::fs::read(dir.join("own.3mf")).unwrap());
    // Too low to stand clear of the ground's colors, it is refused with
    // the height that would do; a level that is not there, by its name.
    let low = photogen(&[&common[..], &["--level", "blue.png:0.2", "--level-filaments", "blue=navy,white,red"]].concat(), &dir);
    let error = String::from_utf8_lossy(&low.stderr).into_owned();
    assert!(!low.status.success() && error.contains("blue would stand clear at 0.40 mm"), "{error}");
    let missing = photogen(&[&common[..], &["--level", "blue.png:0.8", "--level-filaments", "frog=navy"]].concat(), &dir);
    assert!(!missing.status.success() && String::from_utf8_lossy(&missing.stderr).contains("the levels are blue"));

    std::fs::remove_dir_all(&dir).unwrap();
}

/// A red object on a navy ground, the object the larger part: the best one
/// filament for the whole picture is red, and navy for what is left once
/// the object's part goes to filaments of its own.
#[test]
fn suggest_leaves_out_what_other_filaments_print() {
    let dir = std::env::temp_dir().join(format!("photogen-suggest-levels-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    let object = |x: u32, _: u32| x < 70;
    image::RgbImage::from_fn(120, 80, |x, y| image::Rgb(if object(x, y) { [200, 30, 30] } else { [30, 60, 200] })).save(dir.join("image.png")).unwrap();
    image::GrayImage::from_fn(120, 80, |x, y| image::Luma([if object(x, y) { 255 } else { 0 }])).save(dir.join("object.png")).unwrap();
    let best = |more: &[&str]| {
        let common = ["suggest", "image.png", "--library", "library.json", "--count", "1", "--top", "1"];
        let output = photogen(&[&common[..], more].concat(), &dir);
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    let (ok, whole) = best(&[]);
    assert!(ok && whole.contains("Test Red (base)"), "{whole}");
    let (ok, ground) = best(&["--leave-out", "object.png"]);
    assert!(ok && ground.contains("Test Navy (base)"), "{ground}");
    let (ok, own) = best(&["--keep", "object.png"]);
    assert!(ok && own.contains("Test Red (base)"), "{own}");
    // An object wholly under another has nothing left to judge.
    let (ok, nothing) = best(&["--keep", "object.png", "--leave-out", "object.png"]);
    assert!(!ok && nothing.contains("print nothing of this part of the image"), "{nothing}");
    std::fs::remove_dir_all(&dir).ok();
}
