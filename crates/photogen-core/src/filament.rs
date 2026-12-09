//! Filament libraries, including import of HueForge library files.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{parse_hex, srgb8_to_linear};
use crate::optics::{EstimateParams, Optics, estimate_optics};

#[derive(Clone, Debug, PartialEq)]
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
        format!("{} {}", self.brand, self.name)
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
            if !(f.transmissivity.is_finite() && f.transmissivity > 0.0) {
                return Err(Error::InvalidLibrary(format!(
                    "{} {}: transmission distance must be positive, got {}",
                    f.brand, f.name, f.transmissivity
                )));
            }
            filaments.push(Filament {
                color: parse_hex(&f.color)?,
                brand: f.brand,
                name: f.name,
                material: f.material,
                td_mm: f.transmissivity,
                owned: f.owned,
                measured: None,
            });
        }
        Ok(Self { filaments })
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
    fn rejects_non_positive_td() {
        let json = r##"{"Filaments": [{"Name": "X", "Color": "#000000", "Transmissivity": 0}]}"##;
        assert!(Library::from_hueforge_json(json).is_err());
    }
}
