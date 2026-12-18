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

/// What a TD1S might send while two strands are pushed through it, as the
/// unofficial reader of it describes: messages for its screen, and
/// readings with the TD fifth and the color sixth.
const METER: &str = "clearScreen\r\n5856212600,,,,3.7,7A2938\r\nclearScreen\r\n1,,,,abc,123456\r\n5856212601,,,,0.4,#1C1C1C\r\n5856212602,,,,5.0,08abfb\n";

/// The user's first log from the TD1S: one spool (Translucent Cyan, library
/// TD 5.3) read eight times, two `clearScreen` lines before each reading
/// (docs/findings.md, 2026-12-10).
const FIRST_LOG: [&str; 8] = [
    "50591149876,,,,11.1,665E96",
    "51805838229,,,,5.3,2B74F9",
    "52416587514,,,,5.4,2A73F6",
    "53085622368,,,,100,5B486D",
    "55713881523,,,,5.3,2A71F2",
    "56714637104,,,,5.3,2B72F4",
    "57413461233,,,,5.4,2B74F9",
    "58076283358,,,,5.4,2B72F5",
];

#[test]
fn readings_from_the_meter_are_kept_and_taken_only_when_asked() {
    let dir = std::env::temp_dir().join(format!("photogen-td1s-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hueforge.json"), HUEFORGE).unwrap();
    std::fs::write(dir.join("meter.txt"), METER).unwrap();
    let first_log: String = FIRST_LOG.iter().map(|line| format!("clearScreen\r\nclearScreen\r\n{line}\r\n")).collect();
    std::fs::write(dir.join("cyan.txt"), first_log).unwrap();

    // With no library of one's own, nothing is read and it says why.
    refused_with(&photogen(&["library", "read", "white", "--replay", "meter.txt"], &dir), "library import");
    said(&photogen(&["library", "import", "hueforge.json"], &dir));
    let before = said(&photogen(&["filaments"], &dir));
    assert!(!before.contains("TD1S"), "{before}");

    // The meter by itself: every reading, the malformed line told; --raw
    // shows each whole line, messages included, and --bytes the pieces.
    let heard = photogen(&["td1s", "--replay", "meter.txt", "--raw"], &dir);
    let stdout = String::from_utf8_lossy(&heard.stdout);
    let stderr = String::from_utf8_lossy(&heard.stderr);
    assert!(stdout.contains("TD 3.7  #7a2938  (5856212600,,,,3.7,7A2938)") && stdout.contains("TD 0.4  #1c1c1c"), "{stdout}");
    assert!(stderr.contains("did not read"), "{stderr}");
    assert_eq!(stderr.lines().filter(|l| l.starts_with("line clearScreen") && l.ends_with("a message")).count(), 2, "{stderr}");
    assert!(!stderr.contains(r"\r\n"), "{stderr}");
    let bytes = photogen(&["td1s", "--replay", "meter.txt", "--bytes"], &dir);
    assert!(String::from_utf8_lossy(&bytes.stderr).contains(r"clearScreen\r\n"));
    let once = said(&photogen(&["td1s", "--replay", "meter.txt", "--once"], &dir));
    assert_eq!(once.lines().count(), 1, "{once}");
    let first = said(&photogen(&["td1s", "--replay", "cyan.txt"], &dir));
    assert_eq!(first.lines().count(), 8, "{first}");
    assert!(first.contains("TD 100  #5b486d  (the meter's ceiling: suspect)"), "{first}");

    // Read until three agree: the far-off readings are set aside, and the
    // filament's own values stay.
    let read = said(&photogen(&["library", "read", "white", "--replay", "cyan.txt"], &dir));
    assert!(read.contains("Test White: read TD 11.1  #665e96; 1 of 3 agree. Push it through again."), "{read}");
    assert!(read.contains("Test White: read TD 5.4  #2a73f6; 2 of 3 agree; set aside: TD 11.1 #665e96. Push"), "{read}");
    assert!(read.contains("2 of 3 agree; set aside: TD 11.1 #665e96, TD 100 #5b486d (ceiling)"), "{read}");
    assert!(
        read.contains("Test White: settled on TD 5.3  #2a73f6, the median of 3 agreeing readings (2 set aside); library TD 2.5  #e6dddb"),
        "{read}"
    );
    let listed = said(&photogen(&["filaments"], &dir));
    assert!(
        listed.lines().any(|l| l.contains("Test White") && l.contains("#e6dddb") && l.contains("(5 TD1S readings: 3 agree on TD 5.3 #2a73f6, 2 set aside)")),
        "{listed}"
    );
    let file = std::fs::read_to_string(dir.join("mine/library.json")).unwrap();
    assert!(file.contains("\"line\": \"50591149876,,,,11.1,665E96\"") && file.contains("\"taken\": \"20"), "{file}");

    // The whole first log, six asked to agree: the six close readings
    // settle and the two far-off ones are set aside.
    let read = said(&photogen(&["library", "read", "cyan", "--agree", "6", "--replay", "cyan.txt"], &dir));
    assert!(read.contains("Test Cyan: settled on TD 5.3  #2b72f5, the median of 6 agreeing readings (2 set aside)"), "{read}");
    // Taken with --use: the settled value, not the latest reading (11.1).
    let used = said(&photogen(&["library", "read", "cyan", "--use", "--replay", "cyan.txt"], &dir));
    assert!(used.contains("now Test Cyan  #2b72f5  TD 5.3"), "{used}");
    // With --use-td the TD alone: the white keeps its own color.
    let used = said(&photogen(&["library", "read", "white", "--use-td", "--replay", "cyan.txt"], &dir));
    assert!(used.contains("now Test White  #e6dddb  TD 5.3") && used.contains("settled and taken as their TD"), "{used}");
    refused_with(&photogen(&["library", "read", "white", "--use-td", "--use", "--replay", "cyan.txt"], &dir), "cannot be used with");

    // Readings that run out before settling are kept, and it says so.
    refused_with(&photogen(&["library", "read", "black", "--replay", "meter.txt"], &dir), "no more readings");
    let listed = said(&photogen(&["filaments"], &dir));
    assert!(listed.lines().any(|l| l.contains("Test Black") && l.contains("(3 TD1S readings, not settled: 1 of 3 agree)")), "{listed}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library as one brought in from HueForge holds Polymaker's filaments:
/// a PolyTerra color under its old name and values, a translucent with an
/// older TD, one with the maker's values already, another maker's filament
/// of a name Polymaker has, and one Polymaker does not list.
const OLDER: &str = r##"{"Filaments": [
    {"Brand": "PolyTerra", "Name": "Army Dark Green", "Color": "#515234", "Transmissivity": 1.8, "Type": "PLA", "Owned": true},
    {"Brand": "Panchroma", "Name": "Translucent Cyan", "Color": "#08abfb", "Transmissivity": 5.3, "Type": "PLA", "Owned": true},
    {"Brand": "Panchroma", "Name": "Yellow", "Color": "#ffe800", "Transmissivity": 4.3, "Type": "PLA", "Owned": true},
    {"Brand": "Acme", "Name": "Yellow", "Color": "#ffff00", "Transmissivity": 6, "Type": "PLA", "Owned": true},
    {"Brand": "Polysonic", "Name": "PLA Pro Red", "Color": "#e62216", "Transmissivity": 1, "Type": "PLA", "Owned": true}
]}"##;

#[test]
fn filaments_are_brought_up_to_the_makers_values_only_when_asked() {
    let dir = std::env::temp_dir().join(format!("photogen-update-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("older.json"), OLDER).unwrap();
    // Three readings of the red that agree, as a meter sends them.
    let red: String = (0..3).map(|n| format!("clearScreen\nclearScreen\n5059114987{n},,,,1.8,A3202F\n")).collect();
    std::fs::write(dir.join("red.txt"), red).unwrap();
    said(&photogen(&["library", "import", "older.json"], &dir));
    said(&photogen(&["library", "read", "pro red", "--replay", "red.txt"], &dir));
    let file = dir.join("mine/library.json");
    let before = std::fs::read_to_string(&file).unwrap();

    // Said, not done: the maker's values where it lists the filament, a
    // charted one marked, the meter's TD where it lists none, and nothing
    // for a filament that has them or is another maker's.
    let offered = said(&photogen(&["library", "update"], &dir));
    assert!(
        offered.contains(
            "PolyTerra Army Dark Green: #515234 -> #5f6244, TD 1.8 -> 0.1  (Polymaker's published values for Panchroma Matte Army Dark Green; measured from a chart, so plans stay as they are)"
        ),
        "{offered}"
    );
    assert!(offered.contains("Panchroma Translucent Cyan: TD 5.3 -> 8  (Polymaker's published values; measured from a chart"), "{offered}");
    assert!(offered.contains("Polysonic PLA Pro Red: TD 1 -> 1.8  (its TD1S readings; Polymaker lists no such filament)"), "{offered}");
    assert!(!offered.contains("Yellow") && offered.contains("3 filaments would change") && offered.contains("--apply"), "{offered}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    // One by name, then the rest; each keeps its readings.
    let one = said(&photogen(&["library", "update", "pro red", "--apply"], &dir));
    assert!(one.contains("Polysonic PLA Pro Red: TD 1 -> 1.8") && one.contains("Changed 1 filament in"), "{one}");
    let listed = said(&photogen(&["filaments"], &dir));
    assert!(listed.lines().any(|l| l.contains("PLA Pro Red") && l.contains("#e62216  TD 1.8") && l.contains("3 TD1S readings")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("Army Dark Green") && l.contains("#515234  TD 1.8")), "{listed}");
    let rest = said(&photogen(&["library", "update", "--apply"], &dir));
    assert!(rest.contains("Changed 2 filaments in") && !rest.contains("Pro Red"), "{rest}");
    let listed = said(&photogen(&["filaments"], &dir));
    assert!(listed.lines().any(|l| l.contains("Army Dark Green") && l.contains("#5f6244  TD 0.1")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("Translucent Cyan") && l.contains("#08abfb  TD 8")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("Acme Yellow") && l.contains("#ffff00  TD 6")), "{listed}");
    // Then there is nothing left to change, and a name that is not there
    // is refused.
    assert!(said(&photogen(&["library", "update"], &dir)).contains("Nothing to change"));
    refused_with(&photogen(&["library", "update", "teal"], &dir), "no filament matches");
    let _ = std::fs::remove_dir_all(&dir);
}
