//! A levels file: the objects of a print on levels, each with its name, its
//! height and its mask, in the order they are laid down, in one file, so
//! that what was picked in the app can be opened again there and planned
//! from the command line (`simulate --levels`).
//!
//! It is JSON, each mask the bytes of the 8-bit grayscale PNG
//! [`crate::mask_png`] writes, in base64: one file to keep beside the photo,
//! to download from a browser and to upload again.

use std::path::Path;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use photogen_core::cutout::SubjectMask;
use photogen_core::filament::{Filament, Library};
use photogen_core::levels::{Level, OwnSet};
use serde::{Deserialize, Serialize};

/// What a levels file says it is.
const FORMAT: &str = "photogen levels";

/// The height a level is given when its mask comes alone, as a picture,
/// with nothing to say how high it stands.
pub const NEW_LEVEL_MM: f64 = 1.0;

/// One object on a level of its own: its name, its height and its mask,
/// and its own filaments if it has any.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedLevel {
    pub name: String,
    pub height_mm: f64,
    pub mask: SubjectMask,
    /// The filaments its colors are planned with, in place of the print's.
    pub filaments: Option<SavedSet>,
}

/// A level's own filaments, by label ("Brand Name"), as a levels file
/// holds them: whatever library the file is opened with, the names say
/// which they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedSet {
    pub filaments: Vec<String>,
    /// Which of them makes the level's slab; the first when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Those of them never to be a stack's top layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cover: Vec<String>,
}

impl SavedLevel {
    /// A level with no filaments of its own.
    pub fn new(name: impl Into<String>, height_mm: f64, mask: SubjectMask) -> Self {
        Self { name: name.into(), height_mm, mask, filaments: None }
    }

    /// The level as the planning job takes it, without its own filaments,
    /// which [`with_filaments`] finds.
    pub fn level(&self) -> Level {
        Level::named(self.height_mm, self.name.clone())
    }
}

/// The levels as the planning job takes them, each with its own filaments
/// as positions in `set`: the print's own filaments to start with, to
/// which every filament a level names and the print does not have is
/// added from `library`. Names are matched as the command line matches
/// them: a whole label, or a part of exactly one.
pub fn with_filaments(levels: &[SavedLevel], library: &Library, set: &mut Vec<Filament>) -> Result<Vec<Level>> {
    levels
        .iter()
        .map(|saved| {
            let Some(own) = &saved.filaments else { return Ok(saved.level()) };
            let what = || format!("the filaments of level {:?}", saved.name);
            if own.filaments.is_empty() {
                bail!("{} are none: a level with filaments of its own names at least one", what());
            }
            let mut position = |query: &str| -> Result<usize> {
                let filament = &library.filaments[library.find(query).with_context(what)?];
                Ok(set.iter().position(|f| f == filament).unwrap_or_else(|| {
                    set.push(filament.clone());
                    set.len() - 1
                }))
            };
            let filaments = own.filaments.iter().map(|query| position(query)).collect::<Result<Vec<_>>>()?;
            let among = |at: usize, which: &str| match filaments.contains(&at) {
                true => Ok(at),
                false => Err(anyhow::anyhow!("{which} of level {:?} must be one of its own filaments", saved.name)),
            };
            let base = match &own.base {
                Some(query) => among(position(query)?, "the base")?,
                None => filaments[0],
            };
            let cover = own.cover.iter().map(|query| among(position(query)?, "a covered filament")).collect::<Result<Vec<_>>>()?;
            Ok(Level { filaments: Some(OwnSet { filaments, base, cover }), ..saved.level() })
        })
        .collect()
}

/// `levels` with each one's own filaments named by their whole labels, as
/// `planned`, what [`with_filaments`] made of them, found them in `set`:
/// how a print keeps its levels, whatever part of a name each filament was
/// asked for by.
pub fn with_labels(levels: &[SavedLevel], planned: &[Level], set: &[Filament]) -> Vec<SavedLevel> {
    let label = |&at: &usize| set[at].label();
    levels
        .iter()
        .zip(planned)
        .map(|(saved, level)| SavedLevel {
            filaments: level.filaments.as_ref().map(|own| SavedSet {
                filaments: own.filaments.iter().map(label).collect(),
                base: Some(label(&own.base)),
                cover: own.cover.iter().map(label).collect(),
            }),
            ..saved.clone()
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    /// Bottom first: a later level lies over an earlier one.
    levels: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(default)]
    name: String,
    height_mm: f64,
    /// The mask as an 8-bit grayscale PNG, in base64.
    mask_png: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filaments: Option<SavedSet>,
}

/// The text of a levels file holding `levels`, bottom first.
pub fn levels_json(levels: &[SavedLevel]) -> String {
    let file = File {
        format: FORMAT.into(),
        version: 1,
        levels: levels
            .iter()
            .map(|l| Entry {
                name: l.name.clone(),
                height_mm: l.height_mm,
                mask_png: STANDARD.encode(crate::mask_png(&l.mask)),
                filaments: l.filaments.clone(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&file).expect("a levels file is plain data")
}

/// The levels in the text of a levels file, bottom first.
pub fn levels_from_json(json: &str) -> Result<Vec<SavedLevel>> {
    let file: File = serde_json::from_str(json.trim_start_matches('\u{feff}')).context("reading a levels file")?;
    if file.format != FORMAT {
        bail!("this is not a levels file: it says it is {:?}", file.format);
    }
    if file.version != 1 {
        bail!("this levels file is of version {}, newer than this program reads (1)", file.version);
    }
    file.levels
        .into_iter()
        .enumerate()
        .map(|(i, entry)| {
            let what = || format!("reading the mask of level {} ({:?})", i + 1, entry.name);
            let png = STANDARD.decode(entry.mask_png.trim()).with_context(what)?;
            let mask = crate::mask_from_bytes(&png).with_context(what)?;
            if !(entry.height_mm.is_finite() && entry.height_mm >= 0.0) {
                bail!("level {} ({:?}) stands {} mm high; a level stands 0 mm or more above the ground", i + 1, entry.name, entry.height_mm);
            }
            Ok(SavedLevel { name: entry.name, height_mm: entry.height_mm, mask, filaments: entry.filaments })
        })
        .collect()
}

/// The levels in the bytes of a file called `name`: a levels file, or a
/// single object's mask as a picture, which becomes one level named after
/// the file and standing [`NEW_LEVEL_MM`] high.
pub fn levels_from_bytes(bytes: &[u8], name: &str) -> Result<Vec<SavedLevel>> {
    if image::guess_format(bytes).is_ok() {
        let mask = crate::mask_from_bytes(bytes).with_context(|| format!("reading the mask {name}"))?;
        let stem = Path::new(name).file_stem().map_or_else(|| name.to_string(), |s| s.to_string_lossy().into_owned());
        return Ok(vec![SavedLevel::new(stem, NEW_LEVEL_MM, mask)]);
    }
    levels_from_json(&String::from_utf8_lossy(bytes)).with_context(|| format!("reading {name}"))
}

/// Reads a levels file, or a single mask as one level.
pub fn read_levels(path: &Path) -> Result<Vec<SavedLevel>> {
    let bytes = std::fs::read(path).with_context(|| format!("reading levels {}", path.display()))?;
    levels_from_bytes(&bytes, &path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))
}

/// Writes a levels file.
pub fn save_levels(levels: &[SavedLevel], path: &Path) -> Result<()> {
    crate::write_bytes(levels_json(levels).as_bytes(), path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(width: usize, height: usize, on: impl Fn(usize, usize) -> bool) -> SubjectMask {
        let coverage = (0..width * height).map(|i| if on(i % width, i / width) { 1.0 } else { 0.0 }).collect();
        crate::mask_as_saved(&SubjectMask::new(width, height, coverage).unwrap())
    }

    #[test]
    fn a_levels_file_keeps_names_heights_masks_and_order() {
        let leaf = SavedLevel::new("leaf", 1.0, mask(30, 20, |x, _| x < 20));
        // A soft edge, as the click model gives, kept to the PNG's levels.
        let soft = SubjectMask::new(30, 20, (0..600).map(|i| (i % 30) as f32 / 29.0).collect()).unwrap();
        let frog = SavedLevel::new("frog", 2.04, crate::mask_as_saved(&soft));
        let json = levels_json(&[leaf.clone(), frog.clone()]);
        assert!(json.contains(r#""format": "photogen levels""#), "{json}");
        assert!(!json.contains("filaments"), "a level with the print's filaments says nothing of them: {json}");
        let read = levels_from_json(&json).unwrap();
        assert_eq!(read, [leaf.clone(), frog]);
        assert_eq!(read[1].level(), Level::named(2.04, "frog"));

        // Written and read as a file, and from its bytes.
        let path = std::env::temp_dir().join(format!("photogen-io-{}-levels.json", std::process::id()));
        save_levels(std::slice::from_ref(&leaf), &path).unwrap();
        assert_eq!(read_levels(&path).unwrap(), std::slice::from_ref(&leaf));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_mask_alone_is_one_level_named_after_its_file() {
        let leaf = mask(30, 20, |x, _| x < 20);
        let read = levels_from_bytes(&crate::mask_png(&leaf), "masks/leaf.png").unwrap();
        assert_eq!(read, [SavedLevel::new("leaf", NEW_LEVEL_MM, leaf)]);
    }

    #[test]
    fn a_levels_own_filaments_travel_by_name_and_join_the_prints() {
        let filament = |name: &str| Filament {
            brand: "Acme".into(),
            name: name.into(),
            material: "PLA".into(),
            color: [128, 128, 128],
            td_mm: 1.0,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        let library = Library { filaments: ["Black", "White", "Yellow", "Red", "Blue"].map(filament).to_vec() };
        let own = SavedSet { filaments: vec!["Acme Red".into(), "Acme White".into(), "Acme Blue".into()], base: Some("Acme White".into()), cover: vec!["Acme Blue".into()] };
        let frog = SavedLevel { filaments: Some(own.clone()), ..SavedLevel::new("frog", 2.0, mask(30, 20, |x, _| x < 20)) };
        let leaf = SavedLevel::new("leaf", 1.0, mask(30, 20, |x, _| x > 10));
        let read = levels_from_json(&levels_json(&[leaf.clone(), frog.clone()])).unwrap();
        assert_eq!(read[1].filaments, Some(own));

        // The print has black, white and yellow: red and blue are added
        // after them, and the level's set is positions among all five.
        let mut set: Vec<Filament> = library.filaments[..3].to_vec();
        let levels = with_filaments(&read, &library, &mut set).unwrap();
        assert_eq!(set.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Black", "White", "Yellow", "Red", "Blue"]);
        assert_eq!(levels[0], Level::named(1.0, "leaf"));
        assert_eq!(levels[1].filaments, Some(OwnSet { filaments: vec![3, 1, 4], base: 1, cover: vec![4] }));
        // Without a base named, the first is the base, as with the print's.
        let first = SavedLevel { filaments: Some(SavedSet { filaments: vec!["red".into(), "white".into()], ..SavedSet::default() }), ..leaf.clone() };
        let levels = with_filaments(std::slice::from_ref(&first), &library, &mut set).unwrap();
        assert_eq!(levels[0].filaments.as_ref().map(|own| own.base), Some(3));
        // Kept with a print, they are named whole, the base among them,
        // whatever part of a name each was asked for by.
        let kept = with_labels(std::slice::from_ref(&first), &levels, &set);
        let whole = SavedSet { filaments: vec!["Acme Red".into(), "Acme White".into()], base: Some("Acme Red".into()), cover: Vec::new() };
        assert_eq!((kept.len(), &kept[0].filaments, &kept[0].name), (1, &Some(whole), &leaf.name));
        assert!(kept[0].mask == leaf.mask);
        assert_eq!(with_filaments(&kept, &library, &mut set).unwrap(), levels);
        // A name the library does not have, or a base outside the set, is
        // refused with the level's name.
        let refused = |own: SavedSet| {
            let level = SavedLevel { filaments: Some(own), ..leaf.clone() };
            format!("{:#}", with_filaments(&[level], &library, &mut library.filaments[..3].to_vec()).unwrap_err())
        };
        assert!(refused(SavedSet { filaments: vec!["teal".into()], ..SavedSet::default() }).contains(r#"level "leaf""#));
        assert!(refused(SavedSet { filaments: vec!["red".into()], base: Some("white".into()), cover: Vec::new() }).contains("the base of level"));
        assert!(refused(SavedSet::default()).contains("at least one"));
    }

    #[test]
    fn what_is_not_a_levels_file_is_refused_with_why() {
        let error = |text: &str| format!("{:#}", levels_from_bytes(text.as_bytes(), "x.json").unwrap_err());
        assert!(error(r#"{"format": "photogen settings", "version": 1, "levels": []}"#).contains("not a levels file"));
        assert!(error(r#"{"format": "photogen levels", "version": 2, "levels": []}"#).contains("newer"));
        let negative = r#"{"format": "photogen levels", "version": 1, "levels": [{"height_mm": -1, "mask_png": "AAAA"}]}"#;
        assert!(error(negative).contains("reading the mask of level 1"));
        assert!(error("{").contains("reading x.json"));
        let png = STANDARD.encode(crate::mask_png(&mask(4, 4, |_, _| true)));
        let below = format!(r#"{{"format": "photogen levels", "version": 1, "levels": [{{"height_mm": -1, "mask_png": "{png}"}}]}}"#);
        assert!(error(&below).contains("0 mm or more"));
    }
}
