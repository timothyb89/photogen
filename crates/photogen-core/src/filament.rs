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
    /// What a TD meter said of this filament, oldest first. Kept beside its
    /// color and TD, which change only when the user takes a reading for
    /// them: how a meter's numbers relate to measured optics is not known.
    #[serde(default)]
    pub readings: Vec<Reading>,
}

/// One reading of a filament by a TD meter (a BIQU AJAX TD1S), as it was
/// taken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Transmission distance in mm, as the meter gives it.
    pub td_mm: f64,
    /// The color the meter gives, as sRGB.
    pub color: [u8; 3],
    /// When it was taken, as an RFC 3339 time in UTC.
    pub taken: String,
    /// The line the meter sent, kept whole because what its other fields
    /// mean is not known.
    pub line: String,
}

/// What a filament takes of its readings' settled value. The meter's TD
/// agrees with charted filaments' measured optics; its color is that of
/// light through the strand, not of a thick sample, and is worth taking
/// only where a filament has no published color (docs/findings.md,
/// 2026-12-17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// The TD alone, the color left as it is.
    Td,
    ColorAndTd,
}

/// How many readings of a filament must agree before their value is
/// settled and may become its color and TD. One spool's first eight
/// readings held two far-off ones (docs/findings.md, 2026-12-10); with
/// three, two bad readings would have to agree with each other and with a
/// good one to pass, and a third push of the strand costs a few seconds.
pub const READINGS_TO_AGREE: usize = 3;

/// Two TDs agree within this many mm: two steps of the 0.1 mm the meter
/// reports in, where one spool's six good readings spread over one (5.3 to
/// 5.4).
pub const TD_AGREE_MM: f64 = 0.2;

/// …or within this share of the larger, for translucent filaments whose
/// TD runs to tens of mm: 2.5 times the 2% spread of those six.
pub const TD_AGREE_SHARE: f64 = 0.05;

/// Two colors agree within this color difference (100 times their Oklab
/// distance; about 2 is just noticeable side by side): over twice the
/// widest gap among one spool's six good readings (1.3), a fifth of the
/// nearer outlier's distance from them (15.2).
pub const COLOR_AGREE: f32 = 3.0;

/// The highest TD the meter gives, in mm, as one far-off reading of a TD
/// 5.3 filament gave it: a reading there is suspect.
pub const METER_CEILING_MM: f64 = 100.0;

impl Reading {
    /// Whether two readings agree in both TD and color.
    pub fn agrees_with(&self, other: &Reading) -> bool {
        let td = (self.td_mm - other.td_mm).abs() <= TD_AGREE_MM.max(TD_AGREE_SHARE * self.td_mm.max(other.td_mm));
        td && color_difference(self.color, other.color) <= COLOR_AGREE
    }

    /// Whether the TD is at the meter's ceiling, and so suspect.
    pub fn at_ceiling(&self) -> bool {
        self.td_mm >= METER_CEILING_MM
    }
}

/// The color difference of two sRGB colors: 100 times their Oklab
/// distance.
pub fn color_difference(a: [u8; 3], b: [u8; 3]) -> f32 {
    let lab = |c| crate::color::linear_to_oklab(srgb8_to_linear(c));
    crate::color::delta_e(lab(a), lab(b))
}

/// How far a filament's meter readings agree.
#[derive(Clone, Debug, PartialEq)]
pub struct Agreement {
    /// The largest group of readings that agree, by position, oldest
    /// first: those within tolerance of one of them, its middle.
    pub agreeing: Vec<usize>,
    /// Readings outside it: set aside, kept in the record, never used.
    pub set_aside: Vec<usize>,
    /// How many must agree to settle.
    pub needed: usize,
    /// The group's median TD, and its median color channel by channel:
    /// the lower of the two middle values, so a TD the meter gave.
    pub td_mm: f64,
    pub color: [u8; 3],
}

impl Agreement {
    /// Whether enough readings agree for their value to be used.
    pub fn settled(&self) -> bool {
        self.agreeing.len() >= self.needed
    }
}

/// How far `readings` agree: the largest group within tolerance of one of
/// them, and its median, settled once `needed` agree. Of equal groups the
/// one around the latest reading wins, so a new spool's readings can
/// overtake an old one's. `None` when there are no readings.
pub fn agreement(readings: &[Reading], needed: usize) -> Option<Agreement> {
    let group = |i: usize| -> Vec<usize> { (0..readings.len()).filter(|&j| readings[i].agrees_with(&readings[j])).collect() };
    // The last of the largest, as max_by_key gives it.
    let middle = (0..readings.len()).max_by_key(|&i| group(i).len())?;
    let agreeing = group(middle);
    let lower_median = |mut values: Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[(values.len() - 1) / 2]
    };
    let td_mm = lower_median(agreeing.iter().map(|&i| readings[i].td_mm).collect());
    let color = [0, 1, 2].map(|c| lower_median(agreeing.iter().map(|&i| f64::from(readings[i].color[c])).collect()) as u8);
    let set_aside = (0..readings.len()).filter(|i| !agreeing.contains(i)).collect();
    Some(Agreement { agreeing, set_aside, needed: needed.max(1), td_mm, color })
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

    /// Keeps a meter's reading with the filament, leaving its color and TD
    /// as they are. The same reading twice is kept once.
    pub fn record(&mut self, reading: Reading) {
        if !self.readings.contains(&reading) {
            self.readings.push(reading);
        }
    }

    /// How far its readings agree, as [`agreement`] judges them with
    /// [`READINGS_TO_AGREE`]; `None` when it has none.
    pub fn agreement(&self) -> Option<Agreement> {
        agreement(&self.readings, READINGS_TO_AGREE)
    }

    /// Takes the settled value of its readings, the median of those that
    /// agree, as the filament's TD, and as its color too when `taken` says
    /// so. Refused, with the filament
    /// unchanged, while fewer than `needed` agree, or when the settled TD
    /// could not be planned with. A lone reading is never taken: two of the
    /// first eight readings of one spool were far off (docs/findings.md,
    /// 2026-12-10).
    pub fn use_settled(&mut self, needed: usize, taken: Taken) -> Result<Agreement, Error> {
        let Some(agreed) = agreement(&self.readings, needed) else {
            return Err(Error::InvalidLibrary(format!("{} has no TD1S readings", self.label())));
        };
        if !agreed.settled() {
            return Err(Error::InvalidLibrary(format!(
                "{}: only {} of its {} TD1S readings agree, and {needed} must",
                self.label(),
                agreed.agreeing.len(),
                self.readings.len()
            )));
        }
        let color = match taken {
            Taken::Td => self.color,
            Taken::ColorAndTd => agreed.color,
        };
        Filament { color, td_mm: agreed.td_mm, ..self.clone() }.check()?;
        (self.color, self.td_mm) = (color, agreed.td_mm);
        Ok(agreed)
    }

    /// The filament as planning sees it: without its meter readings, which
    /// planning does not read.
    pub fn for_planning(&self) -> Filament {
        Filament { readings: Vec::new(), ..self.clone() }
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
    /// Left out of the file when there are none, so a library without
    /// readings is written as it was before readings were kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    readings: Vec<OwnReading>,
}

#[derive(Serialize, Deserialize)]
struct OwnReading {
    td_mm: f64,
    /// As `#rrggbb`.
    color: String,
    taken: String,
    line: String,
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
    /// Other names the measured filament is sold or listed under, as a
    /// library may hold it: PolyTerra Charcoal Black is Polymaker's
    /// Panchroma Matte Charcoal Black now. Written into the file by hand,
    /// one by one, so that no filament is taken for another by accident.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    also_named: Vec<OtherName>,
    /// Absorption per mm for the linear sRGB red, green and blue channels.
    k: [f64; 3],
    /// Scattering per mm for the same channels.
    s: [f64; 3],
    /// How unevenly each channel is absorbed, as light through thick
    /// stacks lit from behind shows it: see `Optics::split`.
    #[serde(default, skip_serializing_if = "no_split")]
    split: [f64; 3],
}

fn no_split(split: &[f64; 3]) -> bool {
    split.iter().all(|&v| v == 0.0)
}

#[derive(Clone, Serialize, Deserialize)]
struct OtherName {
    brand: String,
    name: String,
}

/// Serializes the measured optics of `filaments`, skipping any without.
pub fn calibration_json(filaments: &[Filament]) -> String {
    calibration_json_keeping(filaments, None)
}

/// As [`calibration_json`], for a file that replaces `earlier`, a
/// calibration file's text: a filament measured again keeps the other
/// names its earlier entry listed, which were written in by hand and which
/// no chart can supply.
pub fn calibration_json_keeping(filaments: &[Filament], earlier: Option<&str>) -> String {
    let earlier: Vec<CalibrationEntry> = earlier
        .and_then(|json| serde_json::from_str::<CalibrationFile>(json.trim_start_matches('\u{feff}')).ok())
        .map(|file| file.filaments)
        .unwrap_or_default();
    let file = CalibrationFile {
        filaments: filaments
            .iter()
            .filter_map(|f| {
                let optics = f.measured?;
                let also_named = earlier
                    .iter()
                    .find(|e| e.brand == f.brand && e.name == f.name)
                    .map(|e| e.also_named.clone())
                    .unwrap_or_default();
                Some(CalibrationEntry { brand: f.brand.clone(), name: f.name.clone(), also_named, k: optics.k, s: optics.s, split: optics.split })
            })
            .collect(),
    };
    serde_json::to_string_pretty(&file).expect("plain data always serializes")
}

impl Library {
    /// Attaches measured optics from a calibration file to the filaments
    /// with the same brand and name, exactly, or one of the other names the
    /// entry lists for itself. Returns the labels of entries that match
    /// nothing in the library.
    pub fn apply_calibration(&mut self, json: &str) -> Result<Vec<String>, Error> {
        let file: CalibrationFile = serde_json::from_str(json.trim_start_matches('\u{feff}'))
            .map_err(|e| Error::InvalidLibrary(format!("calibration file: {e}")))?;
        let mut unmatched = Vec::new();
        for entry in file.filaments {
            let valid = |v: &[f64; 3]| v.iter().all(|c| c.is_finite() && *c >= 0.0);
            let split_valid = entry.split.iter().all(|v| v.abs() <= crate::optics::MAX_SPLIT);
            if !valid(&entry.k) || !valid(&entry.s) || !split_valid {
                return Err(Error::InvalidLibrary(format!(
                    "calibration file: {} {} has a negative or non-finite coefficient",
                    entry.brand, entry.name
                )));
            }
            let mut found = false;
            let named = |f: &Filament| {
                (f.brand == entry.brand && f.name == entry.name)
                    || entry.also_named.iter().any(|other| f.brand == other.brand && f.name == other.name)
            };
            for f in self.filaments.iter_mut().filter(|f| named(f)) {
                f.measured = Some(Optics { k: entry.k, s: entry.s, split: entry.split });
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
                readings: Vec::new(),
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
            let readings = f
                .readings
                .into_iter()
                .map(|r| Ok(Reading { td_mm: r.td_mm, color: parse_hex(&r.color)?, taken: r.taken, line: r.line }))
                .collect::<Result<_, Error>>()?;
            library.add(Filament {
                color: parse_hex(&f.color)?,
                brand: f.brand,
                name: f.name,
                material: f.material,
                td_mm: f.td_mm,
                owned: f.owned,
                measured: None,
                readings,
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
                    readings: f
                        .readings
                        .iter()
                        .map(|r| OwnReading {
                            td_mm: r.td_mm,
                            color: to_hex(r.color),
                            taken: r.taken.clone(),
                            line: r.line.clone(),
                        })
                        .collect(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).expect("plain data always serializes")
    }

    /// Whether planning would see the two libraries as one: the same
    /// filaments with the same values and optics, meter readings aside.
    pub fn same_for_planning(&self, other: &Library) -> bool {
        self.filaments.len() == other.filaments.len()
            && self.filaments.iter().zip(&other.filaments).all(|(a, b)| a.for_planning() == b.for_planning())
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

        let measured = Optics { k: [1.0, 2.0, 3.5], s: [0.25, 0.0, 9.0], split: [0.0; 3] };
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
    fn a_measured_filament_is_found_under_the_other_names_it_lists_and_no_others() {
        let mut lib = Library::from_hueforge_json(SAMPLE).unwrap();
        // "Other White" is sold as "Acme White" too; "Acme Black" is named
        // nowhere, and letter case is not loosened.
        let json = r#"{"filaments": [{"brand": "Other", "name": "White",
            "also_named": [{"brand": "Acme", "name": "White"}, {"brand": "acme", "name": "black"}],
            "k": [1, 2, 3], "s": [4, 5, 6]}]}"#;
        assert!(lib.apply_calibration(json).unwrap().is_empty());
        let measured: Vec<bool> = lib.filaments.iter().map(|f| f.measured.is_some()).collect();
        assert_eq!(measured, [true, false, true]);
        // Listed under another name only, it is still found.
        let mut acme = Library { filaments: vec![lib.filaments[0].clone()] };
        acme.filaments[0].measured = None;
        assert!(acme.apply_calibration(json).unwrap().is_empty());
        assert!(acme.filaments[0].measured.is_some());
        // A file without other names is written as before.
        assert!(!calibration_json(&lib.filaments).contains("also_named"));
    }

    #[test]
    fn a_filament_measured_again_keeps_the_other_names_written_in_by_hand() {
        let mut lib = Library::from_hueforge_json(SAMPLE).unwrap();
        let earlier = r#"{"filaments": [{"brand": "Other", "name": "White",
            "also_named": [{"brand": "Acme", "name": "White"}],
            "k": [1, 2, 3], "s": [4, 5, 6]}]}"#;
        // Measured again, with different optics, and a second filament
        // measured for the first time.
        for f in &mut lib.filaments {
            if (f.brand == "Other" && f.name == "White") || (f.brand == "Acme" && f.name == "Black") {
                f.measured = Some(Optics { k: [7.0, 8.0, 9.0], s: [1.0, 1.0, 1.0], split: [0.0; 3] });
            }
        }
        let written = calibration_json_keeping(&lib.filaments, Some(earlier));
        assert_eq!(written.matches("also_named").count(), 1);
        // The file still finds the filament under its other name, with the
        // new measurement.
        let mut acme = Library::from_hueforge_json(SAMPLE).unwrap();
        acme.filaments.retain(|f| f.brand == "Acme" && f.name == "White");
        assert!(acme.apply_calibration(&written).unwrap().iter().all(|n| n != "Other White"));
        assert_eq!(acme.filaments[0].measured.unwrap().k, [7.0, 8.0, 9.0]);
        // Text that is no calibration file lends no names and stops nothing.
        assert!(!calibration_json_keeping(&lib.filaments, Some("not json")).contains("also_named"));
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
            readings: Vec::new(),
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

    /// A library file as photogen wrote it before readings were kept.
    const OWN_WITHOUT_READINGS: &str = r##"{
  "photogen_library": 1,
  "filaments": [
    {
      "brand": "Polymaker",
      "name": "Cotton White",
      "material": "PLA",
      "color": "#e6e1d7",
      "td_mm": 3.6,
      "owned": true
    }
  ]
}"##;

    fn reading(td_mm: f64, color: [u8; 3]) -> Reading {
        Reading { td_mm, color, taken: "2026-12-10T14:03:05Z".into(), line: format!("5856212600,,,,{td_mm},{}", to_hex(color)) }
    }

    #[test]
    fn a_library_without_readings_is_written_back_as_it_was() {
        let lib = Library::from_json(OWN_WITHOUT_READINGS).unwrap();
        assert!(lib.filaments[0].readings.is_empty());
        assert_eq!(lib.to_json(), OWN_WITHOUT_READINGS);
    }

    #[test]
    fn readings_are_kept_beside_the_filaments_values_and_read_back() {
        let mut lib = Library::from_json(OWN_WITHOUT_READINGS).unwrap();
        let white = &mut lib.filaments[0];
        white.record(reading(3.7, [0x7a, 0x29, 0x38]));
        white.record(reading(3.7, [0x7a, 0x29, 0x38]));
        white.record(reading(3.9, [0xe0, 0xe0, 0xd0]));
        // Recorded, not taken: planning sees the filament as it was.
        assert_eq!((white.color, white.td_mm, white.readings.len()), ([0xe6, 0xe1, 0xd7], 3.6, 2));
        let before = Library::from_json(OWN_WITHOUT_READINGS).unwrap();
        assert!(lib.same_for_planning(&before) && lib != before);

        let json = lib.to_json();
        assert!(json.contains("\"readings\"") && json.contains("\"line\": \"5856212600,,,,3.7,#7a2938\""));
        assert_eq!(Library::from_json(&json).unwrap(), lib);

        // Taken as the filament's own only when asked, and only once enough
        // readings agree.
        let white = &mut lib.filaments[0];
        assert!(white.use_settled(3, Taken::ColorAndTd).is_err(), "two readings that differ settle nothing");
        assert!(white.use_settled(3, Taken::Td).is_err());
        assert_eq!((white.color, white.td_mm), ([0xe6, 0xe1, 0xd7], 3.6));
        white.record(reading(3.95, [0xe1, 0xe0, 0xd0]));
        // The TD alone leaves the color as it was.
        let settled = white.use_settled(2, Taken::Td).unwrap();
        assert_eq!((settled.agreeing.as_slice(), settled.set_aside.as_slice()), (&[1, 2][..], &[0][..]));
        assert_eq!((white.color, white.td_mm, white.readings.len()), ([0xe6, 0xe1, 0xd7], 3.9, 3));
        assert_eq!(white.use_settled(2, Taken::ColorAndTd).unwrap(), settled);
        assert_eq!((white.color, white.td_mm, white.readings.len()), ([0xe0, 0xe0, 0xd0], 3.9, 3));
        assert!(!lib.same_for_planning(&before));

        // A settled TD that could not be planned with is refused.
        let mut clear = lib.filaments[0].clone();
        clear.readings = vec![reading(0.0, [1, 2, 3]); 3];
        assert!(clear.use_settled(3, Taken::Td).is_err() && clear.use_settled(3, Taken::ColorAndTd).is_err());
    }

    /// The first eight readings of one spool (Panchroma Translucent Cyan,
    /// library TD 5.3), as the user's TD1S gave them (docs/findings.md,
    /// 2026-12-10).
    const CYAN: [(f64, &str); 8] = [
        (11.1, "665E96"),
        (5.3, "2B74F9"),
        (5.4, "2A73F6"),
        (100.0, "5B486D"),
        (5.3, "2A71F2"),
        (5.3, "2B72F4"),
        (5.4, "2B74F9"),
        (5.4, "2B72F5"),
    ];

    fn cyan() -> Vec<Reading> {
        CYAN.iter().map(|&(td, hex)| Reading { td_mm: td, color: parse_hex(hex).unwrap(), taken: String::new(), line: hex.into() }).collect()
    }

    #[test]
    fn the_first_spool_read_settles_on_its_six_close_readings() {
        let readings = cyan();
        let agreed = agreement(&readings, READINGS_TO_AGREE).unwrap();
        assert_eq!(agreed.agreeing, [1, 2, 4, 5, 6, 7]);
        assert_eq!(agreed.set_aside, [0, 3]);
        assert!(agreed.settled());
        assert_eq!((agreed.td_mm, to_hex(agreed.color)), (5.3, "#2b72f5".to_string()));
        assert!(color_difference(agreed.color, parse_hex("#2b73f6").unwrap()) < 1.0);
        assert!(readings[3].at_ceiling() && !readings[0].at_ceiling());

        // The tolerances against what the meter gave: the six good readings
        // sit well inside them, the two bad ones far outside.
        let good: Vec<&Reading> = agreed.agreeing.iter().map(|&i| &readings[i]).collect();
        let widest = good.iter().flat_map(|a| good.iter().map(|b| color_difference(a.color, b.color))).fold(0.0, f32::max);
        let nearest_bad = [0, 3].iter().flat_map(|&i| good.iter().map(move |g| (i, g))).map(|(i, g)| color_difference(readings[i].color, g.color)).fold(f32::MAX, f32::min);
        println!("widest gap among the six: {widest:.2}; nearest of an outlier to them: {nearest_bad:.1}");
        assert!(widest < COLOR_AGREE / 2.0 && nearest_bad > 5.0 * COLOR_AGREE);

        // Read in order, it settles at the fifth reading, the third good one.
        let settles_at = (1..=readings.len()).find(|&n| agreement(&readings[..n], READINGS_TO_AGREE).unwrap().settled());
        assert_eq!(settles_at, Some(5));
        // A lone reading settles nothing, however it is asked.
        assert!(!agreement(&readings[..1], READINGS_TO_AGREE).unwrap().settled());
        assert!(agreement(&[], 3).is_none());
    }

    #[test]
    fn of_equal_groups_the_latest_wins() {
        let mut readings = cyan()[1..3].to_vec();
        readings.extend([reading(2.0, [200, 0, 0]), reading(2.05, [201, 0, 0])]);
        let agreed = agreement(&readings, 2).unwrap();
        assert_eq!((agreed.agreeing.as_slice(), agreed.td_mm), (&[2, 3][..], 2.0));
    }

    #[test]
    fn rejects_non_positive_td() {
        let json = r##"{"Filaments": [{"Name": "X", "Color": "#000000", "Transmissivity": 0}]}"##;
        assert!(Library::from_hueforge_json(json).is_err());
    }
}
