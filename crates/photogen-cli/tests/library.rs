//! End to end: someone with no HueForge files builds a library of their
//! own, brings a HueForge library into it, and the other commands read it
//! without being told where it is. HueForge's file is left as it was.

use std::path::Path;
use std::process::{Command, Output};

const HUEFORGE: &str = r##"{"Filaments": [
    {"Brand": "Test", "Name": "Black", "Color": "#1c1c1c", "Transmissivity": 0.3, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "White", "Color": "#e6dddb", "Transmissivity": 2.5, "Type": "PLA", "Owned": true},
    {"Brand": "Test", "Name": "Cyan", "Color": "#08abfb", "Transmissivity": 5.3, "Type": "PLA", "Owned": false}
]}"##;

/// Runs photogen with its own library kept in `dir` and no HueForge
/// library to fall back on.
fn photogen(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_photogen"))
        .args(args)
        .current_dir(dir)
        .env("PHOTOGEN_LIBRARY", dir.join("mine/library.json"))
        .env("APPDATA", dir.join("no-such-settings"))
        .env("HOME", dir.join("no-such-home"))
        .env_remove("XDG_CONFIG_HOME")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn refused_with(output: &Output, words: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && stderr.contains(words), "{stderr}");
}

#[test]
fn a_library_of_ones_own_is_built_changed_and_read_by_default() {
    let dir = std::env::temp_dir().join(format!("photogen-library-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hueforge.json"), HUEFORGE).unwrap();

    // With nothing made yet, listing says how to start.
    refused_with(&photogen(&["filaments"], &dir), "photogen library add");
    assert!(said(&photogen(&["library", "path"], &dir)).contains("not made yet"));

    // A filament added by hand makes the library.
    let added = said(&photogen(
        &["library", "add", "--brand", "Test", "--name", "White", "--color", "#ffffff", "--td", "4"],
        &dir,
    ));
    assert!(added.contains("Test White  #ffffff  TD 4  PLA"), "{added}");
    refused_with(
        &photogen(&["library", "add", "--brand", "test", "--name", "white", "--color", "#fff000", "--td", "1"], &dir),
        "already has",
    );
    refused_with(
        &photogen(&["library", "add", "--brand", "Test", "--name", "Glass", "--color", "#ffffff", "--td", "0"], &dir),
        "must be positive",
    );

    // Bringing in a HueForge library adds what is missing and keeps the
    // white already there.
    let imported = said(&photogen(&["library", "import", "hueforge.json"], &dir));
    assert!(imported.contains("Brought in 2 filaments"), "{imported}");
    assert!(imported.contains("1 were already there"), "{imported}");
    assert_eq!(std::fs::read_to_string(dir.join("hueforge.json")).unwrap(), HUEFORGE);

    // The other commands now read it without being told where it is.
    let listed = said(&photogen(&["filaments"], &dir));
    assert!(listed.contains("Test White") && listed.contains("#ffffff") && listed.contains("TD 4"), "{listed}");
    assert!(listed.lines().any(|l| l.contains("Test Cyan") && l.contains("(not owned)")), "{listed}");

    // Changing and removing.
    let changed = said(&photogen(&["library", "set", "cyan", "--owned", "true", "--td", "6.5"], &dir));
    assert!(changed.contains("Test Cyan  #08abfb  TD 6.5  PLA") && !changed.contains("not owned"), "{changed}");
    refused_with(&photogen(&["library", "set", "cyan"], &dir), "nothing to change");
    refused_with(&photogen(&["library", "set", "cyan", "--td", "0"], &dir), "must be positive");
    assert!(said(&photogen(&["library", "remove", "black"], &dir)).contains("Removed Test Black"));
    let listed = said(&photogen(&["filaments"], &dir));
    assert_eq!(listed.lines().count(), 2, "{listed}");
    assert!(listed.contains("TD 6.5"), "{listed}");
    assert!(said(&photogen(&["library", "path"], &dir)).contains("2 filaments, 2 owned"));

    // A HueForge library named as the one to change is refused, not rewritten.
    refused_with(
        &photogen(&["library", "--file", "hueforge.json", "remove", "black"], &dir),
        "not a photogen library",
    );
    assert_eq!(std::fs::read_to_string(dir.join("hueforge.json")).unwrap(), HUEFORGE);
    let _ = std::fs::remove_dir_all(&dir);
}
