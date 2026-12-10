//! Filament libraries, including import of HueForge library files.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{parse_hex, srgb8_to_linear, to_hex};
use crate::optics::{EstimateParams, Optics, estimate_optics};

/// As plain data (serde) a filament carries its measured optics with it,
/// as a library file does not: for handing a set to another part of a
/// program, not for keeping.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filament {
    pub brand: String,
    pub name: String,
    /// Polymer, e.g. "PLA". Sets printed together should share one.
    pub material: String,
    /// sRGB color of a thick sample.
    pub color: [u8; 3],
    /// HueForge transmission distance in mm.
    pub td_mm: f64,
    pub owned: bool,
    /// Optics measured from a calibration print, when there are any.
    pub measured: Option<Optics>,
}

impl Filament {
    pub fn label(&self) -> String {
        format!("{} {}", self.brand, self.name).trim().to_string()
    }

    /// Refuses a filament no print could be planned with: one without a
    /// name, or whose transmission distance is not a positive length.
    pub fn check(&self) -> Result<(), Error> {
        if self.name.trim().is_empty() {
            return Err(Error::InvalidLibrary("a filament needs a name".into()));
        }
        if !(self.td_mm.is_finite() && self.td_mm > 0.0) {
            return Err(Error::InvalidLibrary(format!(
                "{}: transmission distance must be positive, got {}",
                self.label(),
                self.td_mm
            )));
        }
        Ok(())
    }

    /// Optics estimated from color and TD alone.
    pub fn estimated_optics(&self, params: &EstimateParams) -> Optics {
        let linear = srgb8_to_linear(self.color).map(f64::from);
        estimate_optics(linear, self.td_mm, params)
    }

    /// Measured optics if the filament has been calibrated, otherwise the
    /// estimate.
    pub fn optics(&self, params: &EstimateParams) -> Optics {
        self.measured.unwrap_or_else(|| self.estimated_optics(params))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub filaments: Vec<Filament>,
}

#[derive(Deserialize)]
struct HueForgeFile {
    #[serde(rename = "Filaments")]
    filaments: Vec<HueForgeFilament>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct HueForgeFilament {
    #[serde(default)]
    brand: String,
    name: String,
    color: String,
    transmissivity: f64,
    #[serde(default, rename = "Type")]
    material: String,
    #[serde(default)]
    owned: bool,
}

/// The version written into photogen's own library files.
pub const LIBRARY_VERSION: u32 = 1;

/// photogen's own library file: what a filament maker or a meter says of
/// each filament, and whether the user has it.
#[derive(Serialize, Deserialize)]
struct OwnFile {
    photogen_library: u32,
    filaments: Vec<OwnFilament>,
}

#[derive(Serialize, Deserialize)]
struct OwnFilament {
    #[serde(default)]
    brand: String,
    name: String,
    #[serde(default)]
    material: String,
    /// sRGB color of a thick sample, as `#rrggbb`.
    color: String,
    td_mm: f64,
    #[serde(default)]
    owned: bool,
}

/// What bringing one library into another did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    /// Left as they were, because the library already had a filament of
    /// that brand and name.
    pub already_there: usize,
}

/// Measured optics for filaments, kept apart from the library they refine
/// so that HueForge's own files are never modified.
#[derive(Serialize, Deserialize)]
struct CalibrationFile {
    filaments: Vec<CalibrationEntry>,
}

#[derive(Serialize, Deserialize)]
struct CalibrationEntry {
    brand: String,
    name: String,
    /// Absorption per mm for the linear sRGB red, green and blue channels.
    k: [f64; 3],
    /// Scattering per mm for the same channels.
    s: [f64; 3],
}

/// Serializes the measured optics of `filaments`, skipping any without.
pub fn calibration_json(filaments: &[Filament]) -> String {
    let file = CalibrationFile {
        filaments: filaments
            .iter()
            .filter_map(|f| {
                let optics = f.measured?;
                Some(CalibrationEntry { brand: f.brand.clone(), name: f.name.clone(), k: optics.k, s: optics.s })
            })
            .collect(),
    };
    serde_json::to_string_pretty(&file).expect("plain data always serializes")
}

impl Library {
    /// Attaches measured optics from a calibration file to the filaments
    /// with the same brand and name. Returns the labels of entries that
    /// match nothing in the library.
    pub fn apply_calibration(&mut self, json: &str) -> Result<Vec<String>, Error> {
        let file: CalibrationFile = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .map_err(|e| Error::InvalidLibrary(format!("calibration file: {e}")))?;
        let mut unmatched = Vec::new();
        for entry in file.filaments {
            let valid = |v: &[f64; 3]| v.iter().all(|c| c.is_finite() && *c >= 0.0);
            if !valid(&entry.k) || !valid(&entry.s) {
                return Err(Error::InvalidLibrary(format!(
                    "calibration file: {} {} has a negative or non-finite coefficient",
                    entry.brand, entry.name
                )));
            }
            let mut found = false;
            for f in self.filaments.iter_mut().filter(|f| f.brand == entry.brand && f.name == entry.name) {
                f.measured = Some(Optics { k: entry.k, s: entry.s });
                found = true;
            }
            if !found {
                unmatched.push(format!("{} {}", entry.brand, entry.name));
            }
        }
        Ok(unmatched)
    }

    /// Reads a HueForge filament library (`personal_library.json` or one of
    /// its vendor library files).
    pub fn from_hueforge_json(json: &str) -> Result<Self, Error> {
        let file: HueForgeFile = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .map_err(|e| Error::InvalidLibrary(e.to_string()))?;
        let mut filaments = Vec::with_capacity(file.filaments.len());
        for f in file.filaments {
            let filament = Filament {
                color: parse_hex(&f.color)?,
                brand: f.brand,
                name: f.name,
                material: f.material,
                td_mm: f.transmissivity,
                owned: f.owned,
                measured: None,
            };
            filament.check()?;
            filaments.push(filament);
        }
        Ok(Self { filaments })
    }

    /// Reads one of photogen's own library files.
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let file: OwnFile = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .map_err(|e| Error::InvalidLibrary(e.to_string()))?;
        if file.photogen_library > LIBRARY_VERSION {
            return Err(Error::InvalidLibrary(format!(
                "the library is version {}, newer than this photogen reads ({LIBRARY_VERSION})",
                file.photogen_library
            )));
        }
        let mut library = Self::default();
        for f in file.filaments {
            library.add(Filament {
                color: parse_hex(&f.color)?,
                brand: f.brand,
                name: f.name,
                material: f.material,
                td_mm: f.td_mm,
                owned: f.owned,
                measured: None,
            })?;
        }
        Ok(library)
    }

    /// Whether this text is one of photogen's own library files, as
    /// opposed to a HueForge library or anything else.
    pub fn is_own_json(json: &str) -> bool {
        #[derive(Deserialize)]
        struct Marker {
            #[serde(rename = "photogen_library")]
            _version: u32,
        }
        serde_json::from_str::<Marker>(json.trim_start_matches('\u{feff}')).is_ok()
    }

    /// Reads a library in either form: photogen's own, or HueForge's.
    pub fn read(json: &str) -> Result<Self, Error> {
        if Self::is_own_json(json) { Self::from_json(json) } else { Self::from_hueforge_json(json) }
    }

    /// The library as one of photogen's own files. Measured optics are not
    /// part of it; they stay in the calibration file.
    pub fn to_json(&self) -> String {
        let file = OwnFile {
            photogen_library: LIBRARY_VERSION,
            filaments: self
                .filaments
                .iter()
                .map(|f| OwnFilament {
                    brand: f.brand.clone(),
                    name: f.name.clone(),
                    material: f.material.clone(),
                    color: to_hex(f.color),
                    td_mm: f.td_mm,
                    owned: f.owned,
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).expect("plain data always serializes")
    }

    /// Where the filament of this brand and name is, letter case aside.
    pub fn position(&self, brand: &str, name: &str) -> Option<usize> {
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        self.filaments.iter().position(|f| same(&f.brand, brand) && same(&f.name, name))
    }

    /// Adds a filament. Two of one brand and name are refused, since
    /// calibration and every command tell filaments apart by those.
    pub fn add(&mut self, filament: Filament) -> Result<(), Error> {
        filament.check()?;
        if self.position(&filament.brand, &filament.name).is_some() {
            return Err(Error::InvalidLibrary(format!("the library already has {}", filament.label())));
        }
        self.filaments.push(filament);
        Ok(())
    }

    /// Brings in the filaments of another library that this one lacks,
    /// all of them or only those marked as owned. Filaments already here
    /// keep their values.
    pub fn import(&mut self, other: &Library, owned_only: bool) -> Imported {
        let mut done = Imported::default();
        for f in other.filaments.iter().filter(|f| f.owned || !owned_only) {
            if self.position(&f.brand, &f.name).is_some() {
                done.already_there += 1;
            } else {
                self.filaments.push(f.clone());
                done.added += 1;
            }
        }
        done
    }

    /// Finds one filament by a case-insensitive query against "Brand Name".
    /// An exact match wins; otherwise the query must be a substring of
    /// exactly one label.
    pub fn find(&self, query: &str) -> Result<usize, Error> {
        let query = query.trim().to_lowercase();
        let labels: Vec<String> = self.filaments.iter().map(|f| f.label().to_lowercase()).collect();
        if let Some(i) = labels.iter().position(|l| *l == query) {
            return Ok(i);
        }
        let hits: Vec<usize> = (0..labels.len()).filter(|&i| labels[i].contains(&query)).collect();
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => Err(Error::FilamentNotFound(query)),
            many => Err(Error::FilamentAmbiguous {
                query,
                matches: many.iter().map(|&i| self.filaments[i].label()).collect(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
        "Filaments": [
            {"Brand": "Acme", "Color": "#ffffff", "Name": "White", "Owned": true,
             "Tags": [], "Transmissivity": 5, "Type": "PLA", "uuid": "{1}"},
            {"Brand": "Acme", "Color": "#101010", "Name": "Black", "Owned": false,
             "Transmissivity": 0.3, "Type": "PLA", "uuid": "{2}"},
            {"Brand": "Other", "Color": "#f0f0f0", "Name": "White", "Owned": true,
             "Transmissivity": 3.5, "Type": "PETG", "uuid": "{3}"}
        ]
    }"##;

    #[test]
    fn imports_hueforge_library() {
        let lib = Library::from_hueforge_json(SAMPLE).unwrap();
        assert_eq!(lib.filaments.len(), 3);
        let black = &lib.filaments[1];
        assert_eq!(black.label(), "Acme Black");
        assert_eq!(black.color, [16, 16, 16]);
        assert_eq!(black.td_mm, 0.3);
        assert!(!black.owned);
        assert_eq!(lib.filaments[2].material, "PETG");
    }

    #[test]
    fn accepts_byte_order_mark() {
        let with_bom = format!("\u{feff}{SAMPLE}");
        assert!(Library::from_hueforge_json(&with_bom).is_ok());
    }

    #[test]
    fn find_requires_unique_match() {
        let lib = Library::from_hueforge_json(SAMPLE).unwrap();
        assert_eq!(lib.find("black").unwrap(), 1);
        assert_eq!(lib.find("Other White").unwrap(), 2);
        assert!(matches!(lib.find("white"), Err(Error::FilamentAmbiguous { .. })));
        assert!(matches!(lib.find("teal"), Err(Error::FilamentNotFound(_))));
    }

    #[test]
    fn calibration_round_trips_and_overrides_the_estimate() {
        let mut lib = Library::from_hueforge_json(SAMPLE).unwrap();
        let params = EstimateParams::default();
        assert_eq!(lib.filaments[1].optics(&params), lib.filaments[1].estimated_optics(&params));
        assert_eq!(calibration_json(&lib.filaments), "{\n  \"filaments\": []\n}");

        let measured = Optics { k: [1.0, 2.0, 3.5], s: [0.25, 0.0, 9.0] };
        lib.filaments[1].measured = Some(measured);
        let json = calibration_json(&lib.filaments);

        let mut fresh = Library::from_hueforge_json(SAMPLE).unwrap();
        assert!(fresh.apply_calibration(&json).unwrap().is_empty());
        assert_eq!(fresh.filaments[1].optics(&params), measured);
        assert_eq!(fresh.filaments[0].measured, None);
    }

    #[test]
    fn calibration_reports_unknown_filaments_and_rejects_bad_values() {
        let mut lib = Library::from_hueforge_json(SAMPLE).unwrap();
        let unknown = r#"{"filaments": [{"brand": "Acme", "name": "Teal", "k": [1, 1, 1], "s": [1, 1, 1]}]}"#;
        assert_eq!(lib.apply_calibration(unknown).unwrap(), ["Acme Teal"]);
        let negative = r#"{"filaments": [{"brand": "Acme", "name": "Black", "k": [-1, 1, 1], "s": [1, 1, 1]}]}"#;
        assert!(lib.apply_calibration(negative).is_err());
        assert!(lib.apply_calibration("not json").is_err());
        assert!(lib.filaments.iter().all(|f| f.measured.is_none()));
    }

    #[test]
    fn own_library_round_trips_and_is_told_from_hueforges() {
        let lib = Library::from_hueforge_json(SAMPLE).unwrap();
        let json = lib.to_json();
        assert!(Library::is_own_json(&json));
        assert!(!Library::is_own_json(SAMPLE));
        assert!(!Library::is_own_json("not json"));
        assert_eq!(Library::from_json(&json).unwrap(), lib);
        // Either form is read without being told which it is.
        assert_eq!(Library::read(&json).unwrap(), lib);
        assert_eq!(Library::read(SAMPLE).unwrap(), lib);
        assert!(Library::from_json(SAMPLE).is_err());

        let newer = json.replacen("\"photogen_library\": 1", "\"photogen_library\": 2", 1);
        assert!(Library::from_json(&newer).is_err());
    }

    #[test]
    fn adding_refuses_duplicates_and_unusable_filaments() {
        let mut lib = Library::from_hueforge_json(SAMPLE).unwrap();
        let teal = Filament {
            brand: "Acme".into(),
            name: "Teal".into(),
            material: "PLA".into(),
            color: [0, 128, 128],
            td_mm: 2.0,
            owned: true,
            measured: None,
        };
        lib.add(teal.clone()).unwrap();
        assert_eq!(lib.find("teal").unwrap(), 3);
        assert!(lib.add(Filament { brand: "ACME".into(), name: " teal ".into(), ..teal.clone() }).is_err());
        assert!(lib.add(Filament { name: "Opaque".into(), td_mm: 0.0, ..teal.clone() }).is_err());
        assert!(lib.add(Filament { name: "  ".into(), ..teal }).is_err());
        assert_eq!(lib.filaments.len(), 4);
    }

    #[test]
    fn import_adds_what_is_missing_and_keeps_what_is_there() {
        let theirs = Library::from_hueforge_json(SAMPLE).unwrap();
        let mut mine = Library::default();
        assert_eq!(mine.import(&theirs, true), Imported { added: 2, already_there: 0 });
        assert!(mine.filaments.iter().all(|f| f.owned));
        // A value of my own survives a second import, which brings the rest.
        mine.filaments[0].td_mm = 4.2;
        assert_eq!(mine.import(&theirs, false), Imported { added: 1, already_there: 2 });
        assert_eq!(mine.filaments.len(), 3);
        assert_eq!(mine.filaments[0].td_mm, 4.2);
    }

    #[test]
    fn rejects_non_positive_td() {
        let json = r##"{"Filaments": [{"Name": "X", "Color": "#000000", "Transmissivity": 0}]}"##;
        assert!(Library::from_hueforge_json(json).is_err());
    }
}
