//! Starting a library, for someone with none: the filaments a maker
//! publishes, which ship inside the tool, and the writing of a first
//! library where the user's belongs, with the project's measured optics
//! beside it, never over anything already there.
//!
//! The one maker's list today is Polymaker's (`data/polymaker.json`, with
//! a note beside it saying where it came from). Its colors and TDs are the
//! maker's figures. The filaments this project measured from printed charts
//! are among them and plan with their measured optics, found by the names
//! `calibration.json` gives them.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use photogen_core::color::parse_hex;
use photogen_core::filament::{Filament, Library};
use serde::Deserialize;

/// The project's own measurements, as the tool was built with them.
pub const MEASURED: &str = include_str!("../../../calibration.json");

/// Polymaker's published colors and TDs, as converted from its sheet.
const POLYMAKER: &str = include_str!("../data/polymaker.json");

/// A maker's published list of filaments.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    /// Whose figures they are: "Polymaker".
    pub owner: String,
    /// What the list is, in a sentence.
    pub about: String,
    /// The file it was converted from, and when.
    pub source: String,
    pub converted: String,
    /// Its filaments in the maker's order, none owned, those this project
    /// measured carrying their measured optics.
    pub filaments: Vec<PublishedFilament>,
}

/// One filament of a maker's list.
#[derive(Clone, Debug, PartialEq)]
pub struct PublishedFilament {
    /// The product line it is sold in now, such as "Panchroma Matte PLA".
    pub line: String,
    /// Other product lines the maker's sheet listed it under, older names
    /// among them ("PolyTerra PLA").
    pub also_listed_under: Vec<String>,
    pub filament: Filament,
}

#[derive(Deserialize)]
struct PublishedFile {
    owner: String,
    about: String,
    source: String,
    converted: String,
    filaments: Vec<PublishedEntry>,
}

#[derive(Deserialize)]
struct PublishedEntry {
    line: String,
    brand: String,
    name: String,
    material: String,
    color: String,
    td_mm: f64,
    #[serde(default)]
    also_listed_under: Vec<String>,
}

impl Published {
    fn read(json: &str, measured: &str) -> Result<Self> {
        let file: PublishedFile = serde_json::from_str(json).context("reading a maker's list")?;
        let mut library = Library::default();
        let mut lines = Vec::new();
        for e in file.filaments {
            let filament = Filament {
                color: parse_hex(&e.color)?,
                brand: e.brand,
                name: e.name,
                material: e.material,
                td_mm: e.td_mm,
                owned: false,
                measured: None,
                readings: Vec::new(),
            };
            library.add(filament)?;
            lines.push((e.line, e.also_listed_under));
        }
        library.apply_calibration(measured)?;
        let filaments = library
            .filaments
            .into_iter()
            .zip(lines)
            .map(|(filament, (line, also_listed_under))| PublishedFilament { line, also_listed_under, filament })
            .collect();
        Ok(Self { owner: file.owner, about: file.about, source: file.source, converted: file.converted, filaments })
    }

    /// Its filaments as a library, none owned.
    pub fn library(&self) -> Library {
        Library { filaments: self.filaments.iter().map(|f| f.filament.clone()).collect() }
    }

    /// Its product lines, in the order they first come.
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for f in &self.filaments {
            if !lines.contains(&f.line) {
                lines.push(f.line.clone());
            }
        }
        lines
    }

    /// Those of its filaments worth offering someone who has `library`, to
    /// buy for a better print: plain colors only, of the material most of
    /// their own filaments are, and none they have already.
    ///
    /// Left out are the lines whose look is not a color and a TD (silk,
    /// sparkle, marble, glow, fluorescent and the like), which the model
    /// cannot judge. A filament of theirs is taken for one of these when it
    /// has its brand and name, the same measured optics, or the name it
    /// was sold under as PolyTerra.
    pub fn to_buy(&self, library: &[Filament]) -> Vec<Filament> {
        let owned: Vec<&Filament> = library.iter().filter(|f| f.owned).collect();
        let mut materials: Vec<(&str, usize)> = Vec::new();
        for f in &owned {
            match materials.iter_mut().find(|(m, _)| *m == f.material) {
                Some((_, count)) => *count += 1,
                None => materials.push((&f.material, 1)),
            }
        }
        let material = materials.iter().max_by_key(|(_, count)| *count).map_or("PLA", |(m, _)| m);
        let had = |p: &Filament| {
            owned.iter().any(|f| {
                let renamed = f.brand == "PolyTerra"
                    && ["Matte ", "Satin "].iter().any(|line| p.name.strip_prefix(line).is_some_and(|rest| rest.eq_ignore_ascii_case(&f.name)));
                (f.brand == p.brand && f.name.eq_ignore_ascii_case(&p.name))
                    || (f.measured.is_some() && f.measured == p.measured)
                    || renamed
            })
        };
        self.filaments
            .iter()
            .filter(|p| !EFFECT_LINES.iter().any(|word| p.line.contains(word)))
            .map(|p| &p.filament)
            .filter(|p| p.material == material && !had(p))
            .cloned()
            .collect()
    }

    /// Whether `filament` is one of these, with the values the maker gives.
    pub fn holds(&self, filament: &Filament) -> bool {
        self.filaments.iter().any(|p| {
            let p = &p.filament;
            p.brand == filament.brand && p.name == filament.name && p.color == filament.color && p.td_mm == filament.td_mm
        })
    }
}

/// Words in the names of product lines whose look is more than a color
/// and a TD: they shine, sparkle, glow, fluoresce or are speckled.
const EFFECT_LINES: [&str; 10] =
    ["Silk", "Starlight", "Celestial", "Neon", "Metallic", "Galaxy", "Luminous", "Marble", "Glow", "UV Shift"];

/// Polymaker's published colors and TDs, with the filaments this project
/// measured carrying their measured optics. Read once.
pub fn polymaker() -> &'static Published {
    static READ: std::sync::OnceLock<Published> = std::sync::OnceLock::new();
    READ.get_or_init(|| Published::read(POLYMAKER, MEASURED).expect("the maker's list built into the tool reads"))
}

/// What starting a library writes: the library's text, and the
/// calibration's when none is there yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Started {
    pub library: String,
    /// `None` when a calibration is there already, which is left as it is.
    pub calibration: Option<String>,
}

/// The files that make `library` the user's first, given what is where the
/// library and its calibration go now (`None` where nothing is): the
/// library, and the project's measurements unless a calibration is there
/// already. A library that is already there is never replaced: that is
/// refused. `place` names it, for the refusal.
pub fn start_library_json(library: &Library, existing: Option<&str>, calibration: Option<&str>, place: &Path) -> Result<Started> {
    if existing.is_some() {
        bail!("there is a library at {} already, so it is left as it is", place.display());
    }
    Ok(Started { library: library.to_json(), calibration: calibration.is_none().then(|| MEASURED.to_string()) })
}

/// Where the calibration that comes with a library made here is kept:
/// beside the library, as `calibration.json`.
pub fn calibration_beside(library: &Path) -> PathBuf {
    library.with_file_name("calibration.json")
}

/// Makes `library` the user's first at `into`, with the project's
/// measurements beside it ([`calibration_beside`]) unless a calibration is
/// there. Returns where the calibration is and whether it was written.
/// Refused, with nothing written, when a file is at `into` already.
pub fn start_library(library: &Library, into: &Path) -> Result<(PathBuf, bool)> {
    let calibration = calibration_beside(into);
    let read = |path: &Path| match path.exists() {
        true => std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display())).map(Some),
        false => Ok(None),
    };
    let started = start_library_json(library, read(into)?.as_deref(), read(&calibration)?.as_deref(), into)?;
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
    use photogen_core::color::to_hex;

    /// The filaments this project measured, by the names calibration.json
    /// gives them, and the entry of Polymaker's list each is: named the same
    /// for four, listed in calibration.json as another name for the rest.
    const MEASURED_AS: [(&str, &str); 8] = [
        ("Panchroma Translucent Cyan", "Panchroma Translucent Cyan"),
        ("Panchroma Translucent Yellow", "Panchroma Translucent Yellow"),
        ("PolyTerra Army Dark Green", "Panchroma Matte Army Dark Green"),
        ("PolyTerra Charcoal Black", "Panchroma Matte Charcoal Black"),
        ("PolyTerra Cotton White", "Panchroma Matte Cotton White"),
        ("Polymaker Translucent Magenta", "Panchroma Translucent Magenta"),
        ("Panchroma Purple", "Panchroma Purple"),
        ("Panchroma Orange", "Panchroma Orange"),
    ];

    #[test]
    fn polymakers_list_reads_whole_with_none_owned() {
        let list = polymaker();
        assert_eq!(list.filaments.len(), 193, "as docs/findings.md reports the conversion");
        assert_eq!(list.lines().len(), 16);
        assert_eq!(list.owner, "Polymaker");
        assert!(list.filaments.iter().all(|f| !f.filament.owned && f.filament.td_mm > 0.0));
        assert!(list.filaments.iter().all(|f| f.filament.material == "PLA" || f.line == "Panchroma CoPE"));
        // Its library file reads back as it was.
        let library = list.library();
        let mut back = Library::from_json(&library.to_json()).unwrap();
        assert!(back.apply_calibration(MEASURED).unwrap().is_empty());
        assert_eq!(back, library);
        // PolyTerra's old name finds its filaments.
        let terra = list.filaments.iter().filter(|f| f.also_listed_under.iter().any(|l| l == "PolyTerra PLA")).count();
        assert!(terra > 30, "{terra}");
    }

    #[test]
    fn the_eight_measured_filaments_are_found_in_polymakers_list_and_no_others() {
        let list = polymaker();
        let measured: Vec<String> =
            list.filaments.iter().filter(|f| f.filament.measured.is_some()).map(|f| f.filament.label()).collect();
        let mut expected: Vec<String> = MEASURED_AS.iter().map(|(_, ours)| ours.to_string()).collect();
        let mut found = measured.clone();
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
        // Each by its own entry: the same optics as calibration.json gives.
        let calibration: serde_json::Value = serde_json::from_str(MEASURED).unwrap();
        let entries = calibration["filaments"].as_array().unwrap();
        assert_eq!(entries.len(), MEASURED_AS.len(), "a new measurement needs its place in Polymaker's list decided");
        for (theirs, ours) in MEASURED_AS {
            let entry = entries
                .iter()
                .find(|e| format!("{} {}", e["brand"].as_str().unwrap(), e["name"].as_str().unwrap()) == theirs)
                .unwrap();
            let f = &list.filaments.iter().find(|f| f.filament.label() == ours).unwrap().filament;
            let k: Vec<f64> = entry["k"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(f.measured.unwrap().k.to_vec(), k, "{ours}");
        }
        // Shown with the maker's color and TD, not values worked out from
        // the measurements.
        let black = &list.filaments.iter().find(|f| f.filament.label() == "Panchroma Matte Charcoal Black").unwrap().filament;
        assert_eq!((to_hex(black.color).as_str(), black.td_mm), ("#2f2e30", 0.1));
        let cyan = &list.filaments.iter().find(|f| f.filament.label() == "Panchroma Translucent Cyan").unwrap().filament;
        assert_eq!((to_hex(cyan.color).as_str(), cyan.td_mm), ("#08abfb", 8.0));
    }

    #[test]
    fn the_measured_filaments_of_the_list_plan_with_their_measured_optics() {
        use photogen_core::job::{Maps, Settings, run};
        use photogen_core::raster::LinearImage;
        let library = polymaker().library();
        let names = ["matte charcoal black", "matte cotton white", "translucent yellow", "translucent cyan"];
        let pick = |l: &Library, q: &str| l.filaments[l.find(q).unwrap()].clone();
        let four: Vec<Filament> = names.iter().map(|q| pick(&library, q)).collect();
        assert!(four.iter().all(|f| f.measured.is_some()));
        // A small picture of greens, yellows and darks.
        let (w, h) = (40, 30);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % 7 * 30) as u8, (90 + i % 11 * 15) as u8, (i % 5 * 20) as u8]).collect();
        let image = LinearImage::from_srgb8(w, h, &rgb);
        let settings = Settings { width_mm: 16.0, base: 1, ..Settings::default() };
        let planned = run(&image, &Maps::default(), &four, &settings).unwrap();
        // Estimated from the maker's figures, the same four plan otherwise.
        let estimated: Vec<Filament> = four.iter().map(|f| Filament { measured: None, ..f.clone() }).collect();
        let guessed = run(&image, &Maps::default(), &estimated, &settings).unwrap();
        assert_ne!(planned.plan.stacks, guessed.plan.stacks);
        // Read back from the files a start writes, they plan as they did.
        let started = start_library_json(&library, None, None, Path::new("x")).unwrap();
        let mut back = Library::from_json(&started.library).unwrap();
        back.apply_calibration(started.calibration.as_deref().unwrap()).unwrap();
        let again: Vec<Filament> = names.iter().map(|q| pick(&back, q)).collect();
        let replanned = run(&image, &Maps::default(), &again, &settings).unwrap();
        assert_eq!(planned.plan.stacks, replanned.plan.stacks);
    }

    #[test]
    fn a_library_or_calibration_already_there_is_never_replaced() {
        let library = polymaker().library();
        let place = Path::new("mine.json");
        assert!(start_library_json(&library, Some("{}"), None, place).is_err());
        let fresh = start_library_json(&library, None, None, place).unwrap();
        assert!(Library::is_own_json(&fresh.library) && fresh.calibration.as_deref() == Some(MEASURED));
        assert_eq!(start_library_json(&library, None, Some("theirs"), place).unwrap().calibration, None);

        let dir = std::env::temp_dir().join(format!("photogen-io-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let into = dir.join("settings/library.json");
        let (calibration, written) = start_library(&library, &into).unwrap();
        assert!(written && calibration == dir.join("settings/calibration.json"));
        assert_eq!(crate::read_library(&into).unwrap().filaments.len(), library.filaments.len());
        // A second time: the library made is left exactly as it is.
        std::fs::write(&into, "my own").unwrap();
        assert!(start_library(&library, &into).is_err());
        assert_eq!(std::fs::read_to_string(&into).unwrap(), "my own");
        // A calibration of one's own beside it is kept, and used.
        std::fs::remove_file(&into).unwrap();
        std::fs::write(&calibration, "{\"filaments\": []}").unwrap();
        assert_eq!(start_library(&library, &into).unwrap(), (calibration.clone(), false));
        assert_eq!(std::fs::read_to_string(&calibration).unwrap(), "{\"filaments\": []}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_offered_to_buy_is_plain_of_the_users_material_and_not_theirs_already() {
        let list = polymaker();
        let own = |brand: &str, name: &str| Filament {
            brand: brand.into(),
            name: name.into(),
            material: "PLA".into(),
            color: [0; 3],
            td_mm: 1.0,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        let nothing = list.to_buy(&[]);
        // The four plain PLA lines and the one color sold for production.
        assert_eq!(nothing.len(), 51 + 28 + 10 + 5 + 1);
        assert!(nothing.iter().all(|f| f.material == "PLA" && !f.owned));
        assert!(!nothing.iter().any(|f| f.name.contains("Silk") || f.name.contains("Neon")));
        let named = |all: &[Filament], name: &str| all.iter().any(|f| f.name == name);
        assert!(named(&nothing, "Translucent Cyan") && named(&nothing, "Matte Cotton White"));

        // Theirs under its own name, and under the name PolyTerra sold it by.
        let theirs = [own("Panchroma", "Translucent Cyan"), own("PolyTerra", "Cotton White")];
        let offered = list.to_buy(&theirs);
        assert_eq!(offered.len(), nothing.len() - 2);
        assert!(!named(&offered, "Translucent Cyan") && !named(&offered, "Matte Cotton White"));
        // One in the library that is not theirs is still offered.
        let seen = [Filament { owned: false, ..own("Panchroma", "Translucent Cyan") }];
        assert_eq!(list.to_buy(&seen).len(), nothing.len());
        // A CoPE user is offered CoPE.
        let cope = [Filament { material: "CoPE".into(), ..own("Other", "Thing") }];
        assert!(list.to_buy(&cope).iter().all(|f| f.material == "CoPE") && list.to_buy(&cope).len() == 27);
    }
}
