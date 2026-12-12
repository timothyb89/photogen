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
use photogen_core::levels::Level;
use serde::{Deserialize, Serialize};

/// What a levels file says it is.
const FORMAT: &str = "photogen levels";

/// The height a level is given when its mask comes alone, as a picture,
/// with nothing to say how high it stands.
pub const NEW_LEVEL_MM: f64 = 1.0;

/// One object on a level of its own: its name, its height and its mask.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedLevel {
    pub name: String,
    pub height_mm: f64,
    pub mask: SubjectMask,
}

impl SavedLevel {
    /// The level as the planning job takes it.
    pub fn level(&self) -> Level {
        Level { height_mm: self.height_mm, name: self.name.clone() }
    }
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
}

/// The text of a levels file holding `levels`, bottom first.
pub fn levels_json(levels: &[SavedLevel]) -> String {
    let file = File {
        format: FORMAT.into(),
        version: 1,
        levels: levels
            .iter()
            .map(|l| Entry { name: l.name.clone(), height_mm: l.height_mm, mask_png: STANDARD.encode(crate::mask_png(&l.mask)) })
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
            Ok(SavedLevel { name: entry.name, height_mm: entry.height_mm, mask })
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
        return Ok(vec![SavedLevel { name: stem, height_mm: NEW_LEVEL_MM, mask }]);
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
        let leaf = SavedLevel { name: "leaf".into(), height_mm: 1.0, mask: mask(30, 20, |x, _| x < 20) };
        // A soft edge, as the click model gives, kept to the PNG's levels.
        let soft = SubjectMask::new(30, 20, (0..600).map(|i| (i % 30) as f32 / 29.0).collect()).unwrap();
        let frog = SavedLevel { name: "frog".into(), height_mm: 2.04, mask: crate::mask_as_saved(&soft) };
        let json = levels_json(&[leaf.clone(), frog.clone()]);
        assert!(json.contains(r#""format": "photogen levels""#), "{json}");
        let read = levels_from_json(&json).unwrap();
        assert_eq!(read, [leaf.clone(), frog]);
        assert_eq!(read[1].level(), Level { height_mm: 2.04, name: "frog".into() });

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
        assert_eq!(read, [SavedLevel { name: "leaf".into(), height_mm: NEW_LEVEL_MM, mask: leaf }]);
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
