//! End to end: plan a print cut to its subject's outline from a mask
//! picture, with a border, and check that the exported print leaves out
//! what was cut away, base and all, and that nothing reads it as a
//! rectangle.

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

fn refused_with(output: &Output, words: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && stderr.contains(words), "{stderr}");
}

#[test]
fn simulate_prints_only_the_subject_with_a_border() {
    let dir = std::env::temp_dir().join(format!("photogen-cutout-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    // Green on the left, pale blue on the right.
    image::RgbImage::from_fn(120, 80, |x, _| image::Rgb(if x < 60 { [60, 140, 60] } else { [190, 220, 235] }))
        .save(dir.join("image.png"))
        .unwrap();
    // The subject is the middle half each way, drawn at half the image's size.
    image::GrayImage::from_fn(60, 40, |x, y| image::Luma([if (15..45).contains(&x) && (10..30).contains(&y) { 255 } else { 0 }]))
        .save(dir.join("mask.png"))
        .unwrap();

    let common = ["simulate", "image.png", "--library", "library.json", "--filaments", "black,white,cyan,yellow", "--width-mm", "24"];
    let cut = [&common[..], &["--keep", "mask.png", "--border", "0.8", "--out", "cut", "--export", "cut.3mf"]].concat();
    let output = photogen(&cut, &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(report.contains("Cutout: the subject is 2"), "{report}");
    assert!(report.contains("in 1 piece, with a 0.8 mm border of White"), "{report}");
    for picture in ["cutout.png", "predicted.png", "layer_5.png"] {
        assert!(dir.join("cut").join(picture).exists(), "{picture} was not written");
    }
    // The predicted print is white where nothing is printed.
    let predicted = image::open(dir.join("cut/predicted.png")).unwrap().to_rgb8();
    assert_eq!(predicted.get_pixel(1, 1).0, [255; 3]);

    // At the print's 60 x 40 pixels the subject is columns 15 to 45 and
    // rows 10 to 30, with two pixels of white border around it.
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("cut.print.json")).unwrap()).unwrap();
    assert!(print.has_absent());
    let absent = |x: usize, y: usize| print.column_of[y * print.width + x] == print.absent.unwrap();
    assert!(absent(1, 1) && absent(12, 20) && absent(30, 6));
    assert!(!absent(13, 20) && !absent(30, 20) && !absent(30, 8));
    assert_eq!(print.column(13, 20), [1; 5]);

    // The outline is printed as a smooth curve unless asked for the pixels'
    // steps; what is planned and described is the same either way.
    let stepped = [&cut[..], &["--stepped-outline"]].concat();
    let stepped: Vec<&str> = stepped.iter().map(|a| if *a == "cut.3mf" { "stepped.3mf" } else if *a == "cut" { "stepped" } else { a }).collect();
    assert!(photogen(&stepped, &dir).status.success());
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    assert_eq!(read("stepped.print.json"), read("cut.print.json"));
    assert_ne!(read("stepped.3mf"), read("cut.3mf"));

    // A border of another filament.
    let black = [&common[..], &["--keep", "mask.png", "--border", "0.8", "--border-filament", "black", "--out", "black"]].concat();
    let output = photogen(&black, &dir);
    assert!(String::from_utf8_lossy(&output.stdout).contains("border of Black"), "{}", String::from_utf8_lossy(&output.stderr));

    // The piece is half the print's width unless fitted to its subject, when
    // it is the width asked for.
    assert!(report.contains("Print: a piece 13.6 x 9.6 mm, 34 x 24 px at 0.4 mm, cut from 24 x 16 mm"), "{report}");
    let fitted = [&common[..], &["--keep", "mask.png", "--border", "0.8", "--fit-subject", "--out", "fitted"]].concat();
    let output = photogen(&fitted, &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(report.contains("Print: a piece 24.0 x"), "{report}");
    refused_with(&photogen(&[&common[..], &["--fit-subject"]].concat(), &dir), "--keep");

    // A cutout cannot be framed, laid on a sheet or read by compare.
    refused_with(&photogen(&[&cut[..], &["--frame"]].concat(), &dir), "--frame cannot surround a cutout");
    refused_with(&photogen(&["sheet", "cut.print.json", "--library", "library.json", "--out", "sheet.3mf"], &dir), "is a cutout");
    let corners = ["--corners", "0,0", "10,0", "10,10", "0,10"];
    refused_with(&photogen(&[&["compare", "image.png", "--library", "library.json", "--print", "cut.print.json"][..], &corners].concat(), &dir), "is a cutout");

    // A mask that does not show the image's view is refused.
    image::GrayImage::from_pixel(40, 40, image::Luma([255])).save(dir.join("square.png")).unwrap();
    refused_with(&photogen(&[&common[..], &["--keep", "square.png"]].concat(), &dir), "do not show the same view");

    std::fs::remove_dir_all(&dir).unwrap();
}
