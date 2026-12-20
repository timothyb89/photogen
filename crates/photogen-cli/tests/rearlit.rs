//! End to end: plan a picture for a light behind it, and check that the
//! print fits the holder and that its pictures show the bright half bright.

use std::path::Path;
use std::process::{Command, Output};

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 2.0, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Magenta", "Color": "#d93b90", "Transmissivity": 2.0, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 3.0, "Type": "PLA", "Owned": true}
]}"##;

fn photogen(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).current_dir(dir).output().unwrap()
}

#[test]
fn rearlit_writes_an_insert_that_is_tall_where_the_picture_is_dark() {
    let dir = std::env::temp_dir().join(format!("photogen-rearlit-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    // White on the left, dark grey on the right.
    image::RgbImage::from_fn(120, 80, |x, _| image::Rgb(if x < 60 { [255, 255, 255] } else { [40, 40, 40] })).save(dir.join("image.png")).unwrap();

    let common = ["rearlit", "image.png", "--library", "library.json", "--filaments", "white,cyan,magenta,yellow"];
    let output = photogen(&[&common[..], &["--size-mm", "40.5x30.5", "--border-mm", "4", "--out", "insert.3mf"]].concat(), &dir);
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}\n{}", String::from_utf8_lossy(&output.stderr));
    // The most whole pixels and layers that fit the opening and the slot.
    assert!(report.contains("(40 x 30 x 2.76 mm"), "{report}");
    assert!(report.contains("Mount it bed side toward the light"), "{report}");
    assert!(report.contains("No measured optics for Test White"), "{report}");

    // The frame is ten pixels wide; inside it the left is light and low, the right dark and tall.
    let lit = image::open(dir.join("insert.lit.png")).unwrap().to_rgb8();
    let heights = image::open(dir.join("insert.heights.png")).unwrap().to_luma8();
    assert_eq!(lit.dimensions(), (101, 76));
    let (left, right, frame) = ((25, 38), (75, 38), (3, 38));
    assert!(lit.get_pixel(left.0, left.1).0.iter().all(|&v| v > 240));
    assert!(lit.get_pixel(right.0, right.1).0.iter().all(|&v| v < 120));
    assert!(lit.get_pixel(frame.0, frame.1).0.iter().all(|&v| v < 120));
    assert!(heights.get_pixel(left.0, left.1).0[0] < heights.get_pixel(right.0, right.1).0[0]);
    assert!(heights.get_pixel(right.0, right.1).0[0] <= heights.get_pixel(frame.0, frame.1).0[0]);
    for picture in ["insert.unlit.png", "insert.compare.png", "insert.3mf"] {
        assert!(dir.join(picture).exists(), "{picture} was not written");
    }

    // The same plan as other optics have it: with a white measured to dim
    // the light faster, the dark half comes out darker and the heights
    // are those already planned.
    let calibration = r#"{"filaments": [{"brand": "Test", "name": "White", "k": [0.9, 0.9, 0.9], "s": [9.0, 9.0, 9.0]}]}"#;
    std::fs::write(dir.join("other.json"), calibration).unwrap();
    let again = photogen(&[&common[..], &["--size-mm", "40.5x30.5", "--border-mm", "4", "--out", "again.3mf", "--seen-with", "other.json"]].concat(), &dir);
    let report = String::from_utf8_lossy(&again.stdout);
    assert!(again.status.success(), "{report}\n{}", String::from_utf8_lossy(&again.stderr));
    assert!(report.contains("the same plan lit, by the optics in other.json"), "{report}");
    assert_eq!(image::open(dir.join("again.heights.png")).unwrap().to_luma8(), heights);
    assert_eq!(image::open(dir.join("again.lit.png")).unwrap().to_rgb8(), lit);
    let other = image::open(dir.join("again.lit-other.png")).unwrap().to_rgb8();
    assert!(other.get_pixel(left.0, left.1).0.iter().all(|&v| v > 240));
    assert_ne!(other.get_pixel(right.0, right.1), lit.get_pixel(right.0, right.1));

    // A frame that leaves no picture is refused.
    let none = photogen(&[&common[..], &["--size-mm", "10x10", "--border-mm", "6"]].concat(), &dir);
    assert!(!none.status.success());
    assert!(String::from_utf8_lossy(&none.stderr).contains("leaves no room for the picture"));

    std::fs::remove_dir_all(&dir).unwrap();
}
