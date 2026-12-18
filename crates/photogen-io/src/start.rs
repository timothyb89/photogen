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
use photogen_core::filament::{Agreement, Filament, Library};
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

    /// The maker's filament that `filament` of someone's library is, if it
    /// is one: of the same brand and name; a PolyTerra color under the name
    /// it is sold by now ("Matte Charcoal Black"); one this project
    /// measured, found by its measured optics, which `calibration.json`
    /// ties to its names by hand; or one filed under the maker's own name
    /// as brand. Never by its name alone, which other makers share.
    pub fn entry_for(&self, filament: &Filament) -> Option<&PublishedFilament> {
        let named = |name: &str| {
            let mut found = self.filaments.iter().filter(|p| p.filament.name.eq_ignore_ascii_case(name));
            found.next().filter(|_| found.next().is_none())
        };
        let same = self.filaments.iter().find(|p| p.filament.brand == filament.brand && p.filament.name.eq_ignore_ascii_case(&filament.name));
        let renamed = || match filament.brand.as_str() {
            "PolyTerra" => named(&format!("Matte {}", filament.name)).or_else(|| named(&format!("Satin {}", filament.name))),
            _ => None,
        };
        let measured = || self.filaments.iter().find(|p| filament.measured.is_some() && p.filament.measured == filament.measured);
        let makers_own = || named(&filament.name).filter(|_| filament.brand == self.owner);
        same.or_else(renamed).or_else(measured).or_else(makers_own)
    }

    /// The values the filaments of `library` could take in place of their
    /// own, from a better source, for those that would change. By what
    /// this project's charts showed of each source (docs/findings.md,
    /// 2026-12-17):
    ///
    /// - **color**: the maker's published color, in place of whatever the
    ///   library holds. A TD meter's color is never taken: it is the color
    ///   of light through the strand.
    /// - **TD**: the maker's published TD; where the maker lists no such
    ///   filament, the settled TD of its meter readings, unless that is
    ///   the meter's ceiling.
    ///
    /// A filament measured from a chart is listed too, and marked: its
    /// color and TD change what is shown, and planning keeps its measured
    /// optics. Nothing here knows a value typed by hand from one that came
    /// with a library, so the list is for the user to choose from.
    pub fn better_values(&self, library: &Library) -> Vec<Better> {
        library
            .filaments
            .iter()
            .filter_map(|f| {
                let entry = self.entry_for(f);
                let settled = || f.agreement().filter(Agreement::settled).filter(|a| a.td_mm < photogen_core::filament::METER_CEILING_MM);
                let (color, td) = match entry {
                    Some(p) => (Some(p.filament.color), Some((p.filament.td_mm, Source::Published))),
                    None => (None, settled().map(|a| (a.td_mm, Source::Meter))),
                };
                let color = color.filter(|&c| c != f.color);
                let td = td.filter(|&(td_mm, _)| td_mm != f.td_mm);
                (color.is_some() || td.is_some()).then(|| Better {
                    brand: f.brand.clone(),
                    name: f.name.clone(),
                    color,
                    td,
                    published_as: entry.map(|p| p.filament.label()),
                    measured: f.measured.is_some(),
                })
            })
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

/// Where a better value for a filament comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The maker's published list.
    Published,
    /// The settled value of the filament's TD meter readings.
    Meter,
}

/// A color and a TD that a filament of someone's library could take in
/// place of its own, from [`Published::better_values`].
#[derive(Clone, Debug, PartialEq)]
pub struct Better {
    /// The filament of the library, by its brand and name there.
    pub brand: String,
    pub name: String,
    /// The color to take, where the maker publishes one that differs.
    pub color: Option<[u8; 3]>,
    /// The TD to take, where it differs, and whose it is.
    pub td: Option<(f64, Source)>,
    /// The maker's filament it was taken for, as "Brand Name".
    pub published_as: Option<String>,
    /// Measured from a chart: planning keeps its measured optics, and the
    /// change shows only in its swatch and its listed TD.
    pub measured: bool,
}

impl Better {
    /// Gives `library`'s filament these values. Refused, with the library
    /// as it was, when it has no such filament or the values could not be
    /// planned with.
    pub fn take(&self, library: &mut Library) -> Result<()> {
        let label = format!("{} {}", self.brand, self.name);
        let at = library.position(&self.brand, &self.name).with_context(|| format!("the library has no {}", label.trim()))?;
        let mut changed = library.filaments[at].clone();
        if let Some(color) = self.color {
            changed.color = color;
        }
        if let Some((td_mm, _)) = self.td {
            changed.td_mm = td_mm;
        }
        changed.check()?;
        library.filaments[at] = changed;
        Ok(())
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
    /// for six, listed in calibration.json as another name for the rest.
    const MEASURED_AS: [(&str, &str); 10] = [
        ("Panchroma Translucent Cyan", "Panchroma Translucent Cyan"),
        ("Panchroma Translucent Yellow", "Panchroma Translucent Yellow"),
        ("PolyTerra Army Dark Green", "Panchroma Matte Army Dark Green"),
        ("PolyTerra Charcoal Black", "Panchroma Matte Charcoal Black"),
        ("PolyTerra Cotton White", "Panchroma Matte Cotton White"),
        ("Polymaker Translucent Magenta", "Panchroma Translucent Magenta"),
        ("Panchroma Purple", "Panchroma Purple"),
        ("Panchroma Orange", "Panchroma Orange"),
        ("Panchroma Yellow", "Panchroma Yellow"),
        ("Panchroma Red", "Panchroma Red"),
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
    fn the_measured_filaments_are_found_in_polymakers_list_and_no_others() {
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

    fn filament(brand: &str, name: &str, color: [u8; 3], td_mm: f64) -> Filament {
        Filament { brand: brand.into(), name: name.into(), material: "PLA".into(), color, td_mm, owned: true, measured: None, readings: Vec::new() }
    }

    fn reading(td_mm: f64, color: [u8; 3], n: u32) -> photogen_core::filament::Reading {
        photogen_core::filament::Reading { td_mm, color, taken: format!("2026-12-17T10:00:0{n}Z"), line: format!("{n},,,,{td_mm},0") }
    }

    #[test]
    fn a_librarys_filaments_are_offered_the_makers_values_and_a_meters_td_where_there_are_none() {
        let list = polymaker();
        // As a library brought in from HueForge's holds them.
        let mut library = Library::default();
        for f in [
            filament("PolyTerra", "Army Dark Green", [0x51, 0x52, 0x34], 1.8),
            filament("PolyTerra", "Sunrise Orange", [0xf7, 0x8e, 0x0e], 2.0),
            filament("Panchroma", "Translucent Cyan", [0x08, 0xab, 0xfb], 5.3),
            filament("Panchroma", "Yellow", [0xff, 0xe8, 0x00], 4.3),
            filament("Polymaker", "Translucent Magenta", [0xd9, 0x3b, 0x90], 7.0),
            filament("Polysonic", "PLA Pro Red", [0xe6, 0x22, 0x16], 1.0),
            filament("Polysonic", "PLA Pro Grey", [0x73, 0x76, 0x7d], 1.0),
            filament("Acme", "Yellow", [0xff, 0xff, 0x00], 6.0),
        ] {
            library.add(f).unwrap();
        }
        // A meter's readings: of a filament the maker lists, and of two it
        // does not, one of them at the meter's ceiling.
        for (at, td) in [(1, 9.0), (5, 1.8), (6, 100.0)] {
            for n in 0..3 {
                library.filaments[at].record(reading(td, [0xa3, 0x20, 0x2f], n));
            }
        }
        library.apply_calibration(MEASURED).unwrap();
        assert!(library.filaments[0].measured.is_some() && library.filaments[4].measured.is_some());

        let better = list.better_values(&library);
        let of = |name: &str| better.iter().find(|b| b.name == name);
        // A PolyTerra color takes its Panchroma Matte entry's values, a
        // charted one too, marked as such.
        let green = of("Army Dark Green").unwrap();
        assert_eq!((green.color, green.td, green.measured), (Some([0x5f, 0x62, 0x44]), Some((0.1, Source::Published)), true));
        assert_eq!(green.published_as.as_deref(), Some("Panchroma Matte Army Dark Green"));
        // The maker's TD is taken before the meter's, and the meter's
        // color never.
        let orange = of("Sunrise Orange").unwrap();
        assert_eq!((orange.color, orange.td, orange.measured), (Some([0xf8, 0x8b, 0x17]), Some((2.9, Source::Published)), false));
        // Only what differs: the color is the maker's already.
        let cyan = of("Translucent Cyan").unwrap();
        assert_eq!((cyan.color, cyan.td), (None, Some((8.0, Source::Published))));
        // One with the maker's values already is not listed, and one found
        // by its measured optics under another brand is.
        assert!(of("Yellow").is_none());
        assert_eq!(of("Translucent Magenta").unwrap().td, Some((7.8, Source::Published)));
        // Where the maker lists none, the meter's settled TD and no color,
        // unless it is the meter's ceiling.
        let red = of("PLA Pro Red").unwrap();
        assert_eq!((red.color, red.td, red.published_as.as_deref()), (None, Some((1.8, Source::Meter)), None));
        assert!(of("PLA Pro Grey").is_none());
        // Another maker's filament of a name the list has is left alone.
        assert!(list.entry_for(&library.filaments[7]).is_none());
        assert_eq!(better.len(), 5);

        // Taken, each has those values, keeps its readings and optics, and
        // nothing more is offered.
        let before = library.clone();
        for b in &better {
            b.take(&mut library).unwrap();
        }
        let now = |name: &str| library.filaments.iter().find(|f| f.name == name).unwrap();
        assert_eq!((now("Army Dark Green").color, now("Army Dark Green").td_mm), ([0x5f, 0x62, 0x44], 0.1));
        assert_eq!((now("PLA Pro Red").color, now("PLA Pro Red").td_mm, now("PLA Pro Red").readings.len()), ([0xe6, 0x22, 0x16], 1.8, 3));
        assert_eq!(now("Army Dark Green").measured, before.filaments[0].measured);
        assert_eq!((now("PLA Pro Grey"), now("Yellow")), (&before.filaments[6], &before.filaments[3]));
        assert!(list.better_values(&library).is_empty());
        assert!(!list.holds(now("Sunrise Orange")), "its brand and name are still the library's");
        // A filament that is gone is refused.
        let gone = Better { name: "Teal".into(), ..better[0].clone() };
        assert!(gone.take(&mut library).is_err());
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
