//! End to end: write a backlit chart, read a picture of it lit from behind,
//! and fit optics to the reading.

use std::path::Path;
use std::process::{Command, Output};

const LIBRARY: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 5.0, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Yellow", "Color": "#f6ff4f", "Transmissivity": 9.0, "Type": "PLA", "Owned": true}
]}"##;

fn photogen(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_photogen")).args(args).current_dir(dir).output().unwrap()
}

/// What a well of `layers` layers shows in the made-up photo: each layer
/// past the reference's five passes four fifths of the light.
fn shown(layers: usize) -> f64 {
    0.3 * 0.8f64.powi(layers as i32 - 5)
}

#[test]
fn a_backlit_chart_is_read_from_its_photo_and_fitted() {
    let dir = std::env::temp_dir().join(format!("photogen-backlit-read-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("library.json"), LIBRARY).unwrap();
    let filaments = ["--library", "library.json", "--filaments", "black,white,cyan,yellow"];
    let made = photogen(&[&["backlit"][..], &filaments[..], &["--out", "chart.3mf"]].concat(), &dir);
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));

    // A photo of it: three photo pixels to one of the chart, off-centre, the
    // plate dark, every well lit by its number of layers and the well of
    // black alone dark.
    let layout: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("chart.json")).unwrap()).unwrap();
    let size = |key: &str| layout[key].as_u64().unwrap() as u32;
    let wells: Vec<([u32; 4], bool, bool, usize)> = layout["patches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let rect: Vec<u32> = p["rect_px"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
            let stack: Vec<u64> = p["stack"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
            ([rect[0], rect[1], rect[2], rect[3]], p["kind"] == "reference", stack.iter().all(|&f| f == 0), stack.len())
        })
        .collect();
    let encode = |linear: f64| {
        let v = if linear <= 0.0031308 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
        (v.clamp(0.0, 1.0) * 65535.0).round() as u16
    };
    let (left, top) = (50, 30);
    let photo = image::ImageBuffer::from_fn(size("width") * 3 + 130, size("height") * 3 + 80, |x, y| {
        let (u, v) = (x.wrapping_sub(left) / 3, y.wrapping_sub(top) / 3);
        let inside = x >= left && y >= top;
        let well = wells.iter().find(|(r, ..)| inside && u >= r[0] && u < r[2] && v >= r[1] && v < r[3]);
        let light = match well {
            Some(&(_, _, true, _)) | None => 0.0002,
            Some(&(_, _, false, layers)) => shown(layers),
        };
        image::Rgb([encode(light); 3])
    });
    photo.save(dir.join("photo.png")).unwrap();

    let read = photogen(&[&["backlit-read", "photo.png", "--chart", "chart.json", "--check", "read"][..], &filaments[..]].concat(), &dir);
    let report = String::from_utf8_lossy(&read.stdout);
    assert!(read.status.success(), "{report}\n{}", String::from_utf8_lossy(&read.stderr));
    assert!(report.contains("lies 0.") && report.contains("reference wells"), "{report}");
    assert!(report.contains("Against the filaments' present optics"), "{report}");
    assert!(dir.join("read/wells.png").exists());
    let reading: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("read/reading.json")).unwrap()).unwrap();
    assert_eq!(reading["filaments"][1], "Test White");
    for (well, &(_, reference, black, layers)) in wells.iter().enumerate() {
        let relative = reading["relative"][well][1].as_f64().unwrap();
        let expected = if black { 0.0 } else { shown(layers) / shown(5) };
        assert!((relative - expected).abs() < 0.03 * expected + 0.002, "well {well}: {relative} against {expected}");
        assert!(!reference || (relative - 1.0).abs() < 0.01);
    }

    // The reading alone is enough to fit optics to, and the wrong chart's
    // filaments are refused.
    let fitted = photogen(&["fit", "--backlit", "read/reading.json", "--library", "library.json", "--out", "calibration.json"], &dir);
    let report = String::from_utf8_lossy(&fitted.stdout);
    assert!(fitted.status.success(), "{report}\n{}", String::from_utf8_lossy(&fitted.stderr));
    assert!(report.contains("Model vs each backlit chart") && report.contains("4 filaments measured"), "{report}");
    assert!(dir.join("calibration.json").exists());
    let nothing = photogen(&["fit", "--library", "library.json"], &dir);
    assert!(!nothing.status.success());
    let short = photogen(&["backlit-read", "photo.png", "--chart", "chart.json", "--library", "library.json", "--filaments", "black,white"], &dir);
    assert!(!short.status.success());
    assert!(String::from_utf8_lossy(&short.stderr).contains("the chart uses 4 filaments"));

    std::fs::remove_dir_all(&dir).unwrap();
}
