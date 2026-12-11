//! Filaments to start from, for someone with no library: sets that ship
//! inside the tool, so that a first plan needs no file. Making one's own
//! library from a set writes it where the user's library belongs, with its
//! measured optics beside it, and never over anything already there.
//!
//! There is one set today: the filaments this project measured itself from
//! printed charts (`calibration.json`). Its colors and TDs come from those
//! measurements alone ([`Filament::from_measured`]), not from a maker's or
//! HueForge's lists. Whether a maker's published colors and TDs may ship
//! as further sets is the user's decision; [`starter_sets`] is where they
//! would go.

use std::path::Path;

use anyhow::{Context, Result, bail};
use photogen_core::filament::{Filament, Library};

/// The project's own measurements, as the tool was built with them.
const MEASURED: &str = include_str!("../../../calibration.json");

/// A set of filaments to start a library from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StarterSet {
    /// What it is, for a button: "8 measured filaments".
    pub name: &'static str,
    /// What it is good for, in a sentence or two.
    pub about: &'static str,
    /// The calibration file that comes with it, its measured optics.
    pub calibration: &'static str,
    /// The polymer every filament of it is.
    pub material: &'static str,
}

impl StarterSet {
    /// Its filaments, owned, with their measured optics.
    pub fn library(&self) -> Library {
        Library::from_calibration(self.calibration, self.material).expect("a starter set built into the tool reads")
    }

    /// Its filaments' labels, "Brand Name".
    pub fn labels(&self) -> Vec<String> {
        self.library().filaments.iter().map(Filament::label).collect()
    }
}

/// The sets to start from, in the order offered.
pub fn starter_sets() -> Vec<StarterSet> {
    vec![StarterSet {
        name: "measured filaments",
        about: "Filaments this project measured from printed charts (Polymaker's PolyTerra and Panchroma PLA), so \
                plans with them are the most trustworthy the tool makes. They are useful as they stand only if you \
                have those filaments; untick or remove the ones you do not.",
        calibration: MEASURED,
        material: "PLA",
    }]
}

/// What starting a library writes: the library's text, and the
/// calibration's when none is there yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Started {
    pub library: String,
    /// `None` when a calibration is there already, which is left as it is.
    pub calibration: Option<String>,
}

/// The files that make a library from `set`, given what is where the
/// library and its calibration go now (`None` where nothing is). A library
/// that is already there is never replaced: that is refused. `place` names
/// it, for the refusal.
pub fn start_library_json(set: &StarterSet, library: Option<&str>, calibration: Option<&str>, place: &Path) -> Result<Started> {
    if library.is_some() {
        bail!("there is a library at {} already, so it is left as it is", place.display());
    }
    Ok(Started { library: set.library().to_json(), calibration: calibration.is_none().then(|| set.calibration.to_string()) })
}

/// Where the calibration that comes with a library made here is kept:
/// beside the library, as `calibration.json`.
pub fn calibration_beside(library: &Path) -> std::path::PathBuf {
    library.with_file_name("calibration.json")
}

/// Makes a library at `into` from `set`, with its calibration beside it
/// ([`calibration_beside`]) unless one is there. Returns where the
/// calibration is and whether it was written. Refused, with nothing
/// written, when a file is at `into` already.
pub fn start_library(set: &StarterSet, into: &Path) -> Result<(std::path::PathBuf, bool)> {
    let calibration = calibration_beside(into);
    let read = |path: &Path| match path.exists() {
        true => std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display())).map(Some),
        false => Ok(None),
    };
    let started = start_library_json(set, read(into)?.as_deref(), read(&calibration)?.as_deref(), into)?;
    if let Some(dir) = into.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let written = started.calibration.is_some();
    if let Some(json) = started.calibration {
        std::fs::write(&calibration, json).with_context(|| format!("writing {}", calibration.display()))?;
    }
    // Made only if nothing appeared there meanwhile.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(into)
        .with_context(|| format!("writing {}", into.display()))?;
    std::io::Write::write_all(&mut file, started.library.as_bytes()).with_context(|| format!("writing {}", into.display()))?;
    Ok((calibration, written))
}

#[cfg(test)]
mod tests {
    use super::*;
    use photogen_core::filament::Library;

    #[test]
    fn the_starter_set_is_what_the_calibration_measured() {
        let set = starter_sets()[0];
        let library = set.library();
        let measured: serde_json::Value = serde_json::from_str(MEASURED).unwrap();
        let entries = measured["filaments"].as_array().unwrap();
        assert_eq!(library.filaments.len(), entries.len());
        assert!(library.filaments.len() >= 8, "the eight measured filaments, at least");
        for (f, entry) in library.filaments.iter().zip(entries) {
            assert_eq!((f.brand.as_str(), f.name.as_str()), (entry["brand"].as_str().unwrap(), entry["name"].as_str().unwrap()));
            let optics = f.measured.expect("each comes with its measured optics");
            let k: Vec<f64> = entry["k"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(optics.k.to_vec(), k);
            assert!(f.owned && f.td_mm > 0.0 && f.material == "PLA");
        }
        // Its library file reads back, and with its calibration laid over
        // it, every filament is measured.
        let mut back = Library::from_json(&library.to_json()).unwrap();
        assert!(back.apply_calibration(set.calibration).unwrap().is_empty());
        assert_eq!(back, library);
        let black = &library.filaments[library.find("charcoal black").unwrap()];
        assert!(black.color.iter().all(|&c| c < 80), "{:?}", black.color);
        println!("{}", library.filaments.iter().map(|f| format!("{}  {}  TD {}", f.label(), photogen_core::color::to_hex(f.color), f.td_mm)).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn the_starter_set_plans_with_its_measured_optics_as_the_saved_files_do() {
        use photogen_core::job::{Maps, Settings, run};
        use photogen_core::printer::SNAPMAKER_U1;
        use photogen_core::raster::LinearImage;
        let set = starter_sets()[0];
        let library = set.library();
        let pick = |q: &str| library.filaments[library.find(q).unwrap()].clone();
        let four = vec![pick("charcoal black"), pick("cotton white"), pick("translucent yellow"), pick("translucent cyan")];
        // A small picture of greens, yellows and darks.
        let (w, h) = (40, 30);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % 7 * 30) as u8, (90 + i % 11 * 15) as u8, (i % 5 * 20) as u8]).collect();
        let image = LinearImage::from_srgb8(w, h, &rgb);
        let settings = Settings { width_mm: 16.0, base: 1, ..Settings::default() };
        let planned = run(&image, &Maps::default(), &four, &SNAPMAKER_U1, &settings).unwrap();
        // The same set read back from the files a start writes plans the same.
        let mut back = Library::from_json(&start_library_json(&set, None, None, Path::new("x")).unwrap().library).unwrap();
        back.apply_calibration(set.calibration).unwrap();
        let again: Vec<_> = ["charcoal black", "cotton white", "translucent yellow", "translucent cyan"]
            .iter()
            .map(|q| back.filaments[back.find(q).unwrap()].clone())
            .collect();
        assert!(again.iter().all(|f| f.measured.is_some()));
        let replanned = run(&image, &Maps::default(), &again, &SNAPMAKER_U1, &settings).unwrap();
        assert_eq!(planned.plan.stacks, replanned.plan.stacks);
    }

    #[test]
    fn a_library_or_calibration_already_there_is_never_replaced() {
        let set = starter_sets()[0];
        let place = Path::new("mine.json");
        assert!(start_library_json(&set, Some("{}"), None, place).is_err());
        let fresh = start_library_json(&set, None, None, place).unwrap();
        assert!(Library::is_own_json(&fresh.library) && fresh.calibration.as_deref() == Some(set.calibration));
        assert_eq!(start_library_json(&set, None, Some("theirs"), place).unwrap().calibration, None);

        let dir = std::env::temp_dir().join(format!("photogen-io-starter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let into = dir.join("settings/library.json");
        let (calibration, written) = start_library(&set, &into).unwrap();
        assert!(written && calibration == dir.join("settings/calibration.json"));
        assert_eq!(crate::read_library(&into).unwrap().filaments.len(), set.library().filaments.len());
        // A second time: the library made is left exactly as it is.
        std::fs::write(&into, "my own").unwrap();
        assert!(start_library(&set, &into).is_err());
        assert_eq!(std::fs::read_to_string(&into).unwrap(), "my own");
        // A calibration of one's own beside it is kept, and used.
        std::fs::remove_file(&into).unwrap();
        std::fs::write(&calibration, "{\"filaments\": []}").unwrap();
        assert_eq!(start_library(&set, &into).unwrap(), (calibration.clone(), false));
        assert_eq!(std::fs::read_to_string(&calibration).unwrap(), "{\"filaments\": []}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
