//! End to end: plan a print with texture from a depth map picture, and
//! check that the exported print stands taller where the scene is nearer.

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
fn simulate_raises_the_print_where_the_depth_map_is_lighter() {
    let dir = std::env::temp_dir().join(format!("photogen-texture-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    // Green on the left, pale blue on the right.
    image::RgbImage::from_fn(120, 80, |x, _| image::Rgb(if x < 60 { [60, 140, 60] } else { [190, 220, 235] }))
        .save(dir.join("image.png"))
        .unwrap();
    // Sixteen bits deep and half the image's size: far on the left, near on the right.
    image::ImageBuffer::<image::Luma<u16>, _>::from_fn(60, 40, |x, _| image::Luma([if x < 30 { 9000 } else { 52000 }]))
        .save(dir.join("depth.png"))
        .unwrap();

    let common = ["simulate", "image.png", "--library", "library.json", "--filaments", "black,white,cyan,yellow", "--width-mm", "24"];
    let textured = [&common[..], &["--depth", "depth.png", "--texture", "0.4", "--out", "textured", "--export", "textured.3mf"]].concat();
    let output = photogen(&textured, &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(report.contains("Texture: the base rises up to 5 layers (0.40 mm)"), "{report}");
    for picture in ["texture.png", "shaded.png", "predicted.png", "layer_10.png"] {
        assert!(dir.join("textured").join(picture).exists(), "{picture} was not written");
    }

    // Five layers of color everywhere, on five more of base at the right.
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("textured.print.json")).unwrap()).unwrap();
    let height = |x: usize| print.column(x, print.height / 2).len();
    assert_eq!((height(2), height(print.width - 3)), (5, 10));
    assert_eq!(print.column(print.width - 3, print.height / 2)[..5], [0; 5]);

    // Without a depth map the same print is level.
    let level = [&common[..], &["--out", "level", "--export", "level.3mf"]].concat();
    assert!(photogen(&level, &dir).status.success());
    let print = PrintFile::from_json(&std::fs::read_to_string(dir.join("level.print.json")).unwrap()).unwrap();
    assert!((0..print.width).all(|x| print.column(x, print.height / 2).len() == 5));

    // A relief's height carries its tones, so it takes no texture.
    let relief = photogen(&[&common[..], &["--depth", "depth.png", "--mode", "relief"]].concat(), &dir);
    assert!(!relief.status.success());
    assert!(String::from_utf8_lossy(&relief.stderr).contains("--depth applies to flat prints"));

    std::fs::remove_dir_all(&dir).unwrap();
}
