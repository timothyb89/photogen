//! A print's project, kept inside the 3MF exported for the slicer: the
//! photo, its maps, the objects on levels, the filaments as they were
//! planned with and every setting, so that the one file that was printed
//! says what it was printed from and can be opened again to carry on.
//!
//! The project lies in the 3MF's `photogen/` folder beside the model, which
//! a slicer passes by: `project.json` (what this module reads first: the
//! settings, the filaments with their colors, TDs and measured optics as
//! they then were, and the names of the other files), the photo as it was
//! opened, each map as the PNG it would be saved as, and the levels as a
//! levels file. The description of what was planned (`print.json`, see
//! [`photogen_core::export::DESCRIPTION_PATH`]) is written there by the
//! export itself.
//!
//! An export may leave the pictures out, for a file that is to be given to
//! someone else: the photo, the depth map and the shading map. The project
//! then names each one, with its size and a digest of it, and keeps
//! everything else (the settings, the filaments, the masks and the levels),
//! so that the print is still described, and can be put together again
//! from the pictures where they are at hand ([`Project::take_photo`] and
//! its fellows, which take only the very picture that was planned from).
//!
//! Only a 3MF that holds a project is opened as one: any other, a slicer's
//! or an older export, is refused with words that say so.

use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use image::metadata::Orientation;
use image::{ImageDecoder, ImageFormat, ImageReader};
use photogen_core::cutout::SubjectMask;
use photogen_core::export::{DESCRIPTION_PATH, OWN_FOLDER};
use photogen_core::filament::Filament;
use photogen_core::frame::PrintFile;
use photogen_core::job::Settings;
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::levels::{SavedLevel, levels_from_json, levels_json};

/// What a project says it is.
const FORMAT: &str = "photogen project";

/// The version of the project's layout this program writes. It reads the
/// one before too, which named a picture's file and nothing else of it.
const VERSION: u32 = 2;

/// The most one file of a project may hold once unpacked, in bytes: more
/// than any photo or map, and little enough that a file made to swell
/// cannot take the machine's memory.
const MOST_BYTES: u64 = 1 << 30;

/// The photo a print was planned from: its file as it was opened, so that
/// opening the project decodes the very same picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Photo {
    /// What its file was called, such as "frog.jpg".
    pub name: String,
    /// Its file's bytes: a JPEG, PNG or WebP.
    pub bytes: Arc<Vec<u8>>,
}

impl Photo {
    /// A photo whose file is not at hand, from the picture itself: a 16-bit
    /// PNG, which reads back value for value.
    pub fn of_image(name: impl Into<String>, image: &LinearImage) -> Self {
        Self { name: name.into(), bytes: Arc::new(crate::picture_png(image)) }
    }

    /// The picture, as opening its file gave it.
    pub fn image(&self) -> Result<LinearImage> {
        crate::image_from_bytes(&self.bytes)
    }

    /// Its width and height in pixels, turned the way its camera says is
    /// up, read from the start of its file.
    pub fn size(&self) -> Result<(usize, usize)> {
        let mut decoder =
            ImageReader::new(Cursor::new(&self.bytes[..])).with_guessed_format()?.into_decoder().context("reading the photo")?;
        let (width, height) = decoder.dimensions();
        let turned = matches!(
            decoder.orientation().context("reading the photo")?,
            Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
        );
        Ok(if turned { (height as usize, width as usize) } else { (width as usize, height as usize) })
    }

    /// What names this photo where its file is left out.
    pub fn reference(&self) -> Result<Reference> {
        let (width, height) = self.size()?;
        Ok(Reference {
            name: Some(self.name.clone()),
            sha256: file_digest(&self.bytes),
            width,
            height,
            bytes: Some(self.bytes.len() as u64),
        })
    }

    /// The ending its kind of file has, "jpg", "png" or "webp".
    pub fn extension(&self) -> Result<&'static str> {
        match image::guess_format(&self.bytes).context("reading the photo")? {
            ImageFormat::Jpeg => Ok("jpg"),
            ImageFormat::Png => Ok("png"),
            ImageFormat::WebP => Ok("webp"),
            other => bail!("the photo is a {other:?} file, which is not kept in a project"),
        }
    }
}

/// A picture a print was planned from: in the print's file, or left out of
/// it and only named there.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept<T> {
    Here(T),
    Named(Reference),
}

impl<T> Kept<T> {
    /// The picture, if the file holds it.
    pub fn here(&self) -> Option<&T> {
        match self {
            Self::Here(picture) => Some(picture),
            Self::Named(_) => None,
        }
    }

    /// What names the picture, if the file does not hold it.
    pub fn named(&self) -> Option<&Reference> {
        match self {
            Self::Here(_) => None,
            Self::Named(reference) => Some(reference),
        }
    }
}

/// What a project says of a picture it does not hold: enough to know the
/// picture again when it is handed over, and to refuse another.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    /// What its file was called, where it came from a file.
    pub name: Option<String>,
    /// The SHA-256, in hex, of the photo's file ([`file_digest`]), or of a
    /// map's values as a file of it holds them ([`depth_digest`],
    /// [`picture_digest`]).
    pub sha256: String,
    pub width: usize,
    pub height: usize,
    /// How large the photo's file is.
    pub bytes: Option<u64>,
}

impl Reference {
    /// The picture in words: "frog.jpg (5221 x 3480 px)".
    pub fn words(&self) -> String {
        match &self.name {
            Some(name) => format!("{name} ({} x {} px)", self.width, self.height),
            None => format!("{} x {} px, from no file of its own", self.width, self.height),
        }
    }
}

fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The digest of a file's bytes.
pub fn file_digest(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes))
}

/// The digest of 16-bit values `width` wide and `height` high.
fn values_digest(width: usize, height: usize, values: impl Iterator<Item = u16>) -> String {
    let mut hasher = Sha256::new();
    hasher.update((width as u64).to_le_bytes());
    hasher.update((height as u64).to_le_bytes());
    let mut buffer = Vec::with_capacity(1 << 16);
    for value in values {
        buffer.extend(value.to_le_bytes());
        if buffer.len() >= 1 << 16 {
            hasher.update(&buffer);
            buffer.clear();
        }
    }
    hasher.update(&buffer);
    hex(hasher.finalize())
}

/// The digest of a depth map's values as a file of it holds them
/// ([`crate::depth_png`]), whatever kind of file it is kept in.
pub fn depth_digest(map: &DepthMap) -> String {
    values_digest(map.width, map.height, map.nearness.iter().map(|&v| crate::quantise(v, 65535.0) as u16))
}

/// The digest of a picture's values as a file of it holds them
/// ([`crate::picture_png`]).
pub fn picture_digest(image: &LinearImage) -> String {
    values_digest(image.width, image.height, image.to_srgb16().into_iter())
}

/// Everything a print was planned from.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    /// The print's name, as the slicer shows it.
    pub title: String,
    pub photo: Kept<Photo>,
    pub depth: Option<Kept<DepthMap>>,
    /// What the depth map's file was called, where it came from one or was
    /// saved to one.
    pub depth_name: Option<String>,
    /// The subject's mask, for a cutout.
    pub mask: Option<SubjectMask>,
    /// The light on the scene, for lifting shadows.
    pub shading: Option<Kept<LinearImage>>,
    pub shading_name: Option<String>,
    /// The objects on levels of their own, bottom first.
    pub levels: Vec<SavedLevel>,
    /// Every filament the print was planned with, the print's own first and
    /// then those only its levels use, each as it then was: its color, its
    /// TD and its measured optics.
    pub filaments: Vec<Filament>,
    /// The settings as the plan was given them: the base, the covered and
    /// the levels' filaments are positions in `filaments`.
    pub settings: Settings,
    /// Whether it was exported in the frame that makes a photo of it
    /// readable.
    pub framed: bool,
}

/// `project.json`: the project but for its pictures, which are files of
/// their own beside it.
#[derive(Serialize, Deserialize)]
struct Contents {
    format: String,
    version: u32,
    /// The program that wrote it, and its version.
    program: String,
    title: String,
    framed: bool,
    photo: Entry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<EntryOrFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shading: Option<EntryOrFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    levels: Option<String>,
    filaments: Vec<Filament>,
    settings: Settings,
}

/// What `project.json` says of one picture: the file of the project's
/// folder that holds it, if it was not left out, and what it is known by
/// either way.
#[derive(Default, Serialize, Deserialize)]
struct Entry {
    /// What the picture's own file was called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// The file in the project's folder; absent when it was left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    width: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    height: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bytes: Option<u64>,
}

/// A picture's entry, or, as the first layout wrote a map, its file alone.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum EntryOrFile {
    File(String),
    Entry(Entry),
}

impl Entry {
    fn of(reference: Reference, file: Option<String>) -> Self {
        Self {
            name: reference.name,
            file,
            sha256: Some(reference.sha256),
            width: Some(reference.width),
            height: Some(reference.height),
            bytes: reference.bytes,
        }
    }

    /// What names the picture, for an entry that holds no file.
    fn reference(self, what: &str) -> Result<Reference> {
        let missing = || anyhow!("the project neither holds {what} nor says enough of it to know it again");
        Ok(Reference {
            name: self.name,
            sha256: self.sha256.ok_or_else(missing)?,
            width: self.width.ok_or_else(missing)?,
            height: self.height.ok_or_else(missing)?,
            bytes: self.bytes,
        })
    }
}

impl From<EntryOrFile> for Entry {
    fn from(entry: EntryOrFile) -> Self {
        match entry {
            EntryOrFile::File(file) => Self { file: Some(file), ..Self::default() },
            EntryOrFile::Entry(entry) => entry,
        }
    }
}

/// One file of a project: its name within the project's folder, what it
/// holds, and whether it is worth packing smaller (a photo or a PNG
/// already is).
struct Packed {
    name: String,
    bytes: Vec<u8>,
    pack: bool,
}

impl Project {
    /// The project's files, `project.json` first: with its `pictures`, or
    /// with them left out and named.
    fn entries(&self, pictures: bool) -> Result<Vec<Packed>> {
        let mut files = Vec::new();
        let mut hold = |name: String, bytes: Vec<u8>, pack: bool| {
            files.push(Packed { name: name.clone(), bytes, pack });
            name
        };
        let photo = match &self.photo {
            Kept::Here(photo) => {
                let file = match pictures {
                    true => Some(hold(format!("photo.{}", photo.extension()?), photo.bytes.to_vec(), false)),
                    false => None,
                };
                Entry::of(photo.reference()?, file)
            }
            Kept::Named(reference) => Entry::of(reference.clone(), None),
        };
        let depth = self.depth.as_ref().map(|depth| match depth {
            Kept::Here(map) => {
                let reference =
                    Reference { name: self.depth_name.clone(), sha256: depth_digest(map), width: map.width, height: map.height, bytes: None };
                Entry::of(reference, pictures.then(|| hold("depth.png".into(), crate::depth_png(map), false)))
            }
            Kept::Named(reference) => Entry::of(reference.clone(), None),
        });
        let shading = self.shading.as_ref().map(|shading| match shading {
            Kept::Here(light) => {
                let reference = Reference {
                    name: self.shading_name.clone(),
                    sha256: picture_digest(light),
                    width: light.width,
                    height: light.height,
                    bytes: None,
                };
                Entry::of(reference, pictures.then(|| hold("shading.png".into(), crate::picture_png(light), false)))
            }
            Kept::Named(reference) => Entry::of(reference.clone(), None),
        });
        // What was picked and placed by hand stays with the print either
        // way: it is small, and no other file may hold it.
        let mask = self.mask.as_ref().map(|mask| hold("mask.png".into(), crate::mask_png(mask), false));
        let levels = (!self.levels.is_empty()).then(|| hold("levels.json".into(), levels_json(&self.levels).into_bytes(), true));
        let contents = Contents {
            format: FORMAT.into(),
            version: VERSION,
            program: format!("photogen {}", env!("CARGO_PKG_VERSION")),
            title: self.title.clone(),
            framed: self.framed,
            photo,
            depth: depth.map(EntryOrFile::Entry),
            mask,
            shading: shading.map(EntryOrFile::Entry),
            levels,
            filaments: self.filaments.clone(),
            settings: self.settings.clone(),
        };
        let json = serde_json::to_string_pretty(&contents).expect("a project is plain data");
        files.insert(0, Packed { name: "project.json".into(), bytes: json.into_bytes(), pack: true });
        Ok(files)
    }

    /// The 3MF `threemf` with this project put in it, beside the model:
    /// the slicer reads the file as it did, and this program opens it again
    /// as the project. Without its `pictures`, the photo, the depth map
    /// and the shading map are named and not held.
    pub fn add_to(&self, threemf: &[u8], pictures: bool) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new_append(Cursor::new(threemf.to_vec())).context("reading the 3MF to keep the project in")?;
        // Written as the model beside it is: as from one kind of system,
        // and undated, so that the same print gives the same file anywhere.
        let options = SimpleFileOptions::default().system(zip::System::Unix);
        for entry in self.entries(pictures)? {
            let method = if entry.pack { CompressionMethod::Deflated } else { CompressionMethod::Stored };
            let large = entry.bytes.len() as u64 >= u64::from(u32::MAX);
            zip.start_file(format!("{OWN_FOLDER}{}", entry.name), options.compression_method(method).large_file(large))
                .with_context(|| format!("keeping {} in the 3MF", entry.name))?;
            zip.write_all(&entry.bytes).with_context(|| format!("keeping {} in the 3MF", entry.name))?;
        }
        Ok(zip.finish().context("keeping the project in the 3MF")?.into_inner())
    }

    /// The project inside the 3MF whose bytes these are. A 3MF with none,
    /// a slicer's or one exported before prints carried theirs, is refused.
    pub fn from_3mf(bytes: &[u8]) -> Result<Self> {
        let mut archive = open(bytes)?;
        let Some(json) = file(&mut archive, "project.json")? else {
            bail!(
                "this 3MF holds no photogen project: it was not exported by photogen, or by a version from before prints carried their projects"
            );
        };
        let contents: Contents = serde_json::from_slice(&json).context("reading the project")?;
        if contents.format != FORMAT {
            bail!("this is not a photogen project: it says it is {:?}", contents.format);
        }
        if contents.version > VERSION {
            bail!("this project is of version {}, newer than this program reads ({VERSION})", contents.version);
        }
        let mut needed = |name: &str| -> Result<Vec<u8>> {
            file(&mut archive, name)?.ok_or_else(|| anyhow!("the project names {name:?}, which the 3MF does not hold"))
        };
        let photo = match contents.photo.file.clone() {
            Some(file) => {
                Kept::Here(Photo { name: contents.photo.name.clone().unwrap_or_else(|| file.clone()), bytes: Arc::new(needed(&file)?) })
            }
            None => Kept::Named(contents.photo.reference("the photo")?),
        };
        let (depth, depth_name) = match contents.depth.map(Entry::from) {
            Some(entry) => {
                let name = entry.name.clone();
                let depth = match entry.file.clone() {
                    Some(file) => Kept::Here(crate::depth_from_bytes(&needed(&file)?)?),
                    None => Kept::Named(entry.reference("the depth map")?),
                };
                (Some(depth), name)
            }
            None => (None, None),
        };
        let mask = contents.mask.map(|name| crate::mask_from_bytes(&needed(&name)?)).transpose()?;
        let (shading, shading_name) = match contents.shading.map(Entry::from) {
            Some(entry) => {
                let name = entry.name.clone();
                let shading = match entry.file.clone() {
                    Some(file) => Kept::Here(crate::shading_from_bytes(&needed(&file)?)?),
                    None => Kept::Named(entry.reference("the shading map")?),
                };
                (Some(shading), name)
            }
            None => (None, None),
        };
        let levels = match contents.levels {
            Some(name) => levels_from_json(&String::from_utf8_lossy(&needed(&name)?))?,
            None => Vec::new(),
        };
        Ok(Self {
            title: contents.title,
            photo,
            depth,
            depth_name,
            mask,
            shading,
            shading_name,
            levels,
            filaments: contents.filaments,
            settings: contents.settings,
            framed: contents.framed,
        })
    }

    /// The pictures the file names and does not hold, each with what it is
    /// called: "the photo", "the depth map", "the shading map".
    pub fn left_out(&self) -> Vec<(&'static str, &Reference)> {
        let pictures = [
            ("the photo", self.photo.named()),
            ("the depth map", self.depth.as_ref().and_then(Kept::named)),
            ("the shading map", self.shading.as_ref().and_then(Kept::named)),
        ];
        pictures.into_iter().filter_map(|(what, reference)| Some((what, reference?))).collect()
    }

    /// Takes the photo whose file these `bytes` are, if it is the photo the
    /// project names and does not hold; any other is left, and the answer
    /// is no.
    pub fn take_photo(&mut self, bytes: &Arc<Vec<u8>>) -> bool {
        let Kept::Named(reference) = &self.photo else {
            return false;
        };
        if reference.bytes.is_some_and(|size| size != bytes.len() as u64) || file_digest(bytes) != reference.sha256 {
            return false;
        }
        let name = reference.name.clone().unwrap_or_else(|| "photo".into());
        self.photo = Kept::Here(Photo { name, bytes: bytes.clone() });
        true
    }

    /// Takes `depth` if it is the depth map the project names and does not
    /// hold, value for value.
    pub fn take_depth(&mut self, depth: &DepthMap) -> bool {
        let wanted = matches!(&self.depth, Some(Kept::Named(r)) if (r.width, r.height) == (depth.width, depth.height) && r.sha256 == depth_digest(depth));
        if wanted {
            self.depth = Some(Kept::Here(crate::depth_as_saved(depth)));
        }
        wanted
    }

    /// Takes `light` if it is the shading map the project names and does
    /// not hold: as it is, or, being larger, shrunk to the named map's
    /// size, as the screen shrinks a shading map it opens.
    pub fn take_shading(&mut self, light: &LinearImage) -> bool {
        let Some(Kept::Named(reference)) = &self.shading else {
            return false;
        };
        let (width, height) = (reference.width, reference.height);
        let sized = match (light.width, light.height) {
            size if size == (width, height) => crate::picture_as_saved(light),
            (w, h) if w >= width && h >= height => crate::picture_as_saved(&light.resize(width, height)),
            _ => return false,
        };
        let wanted = picture_digest(&sized) == reference.sha256;
        if wanted {
            self.shading = Some(Kept::Here(sized));
        }
        wanted
    }

    /// Looks in `folder` for each picture the project names and does not
    /// hold, by the name its file had, and takes those that are the very
    /// pictures. A file that is not there, or is another picture, is passed
    /// by.
    pub fn find_in(&mut self, folder: &Path) {
        let read = |reference: &Reference| reference.name.as_ref().and_then(|name| std::fs::read(folder.join(name)).ok());
        if let Some(bytes) = self.photo.named().and_then(read) {
            self.take_photo(&Arc::new(bytes));
        }
        if let Some(depth) = self.depth.as_ref().and_then(Kept::named).and_then(read).and_then(|b| crate::depth_from_bytes(&b).ok()) {
            self.take_depth(&depth);
        }
        if let Some(light) = self.shading.as_ref().and_then(Kept::named).and_then(read).and_then(|b| crate::shading_from_bytes(&b).ok()) {
            self.take_shading(&light);
        }
    }

    /// The project as files to lay out in a folder, to plan it again from
    /// the command line: the photo and each map it holds, the levels and
    /// the settings, each under the name given, and the filaments as they
    /// then were.
    pub fn unpacked(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let mut files: Vec<(String, Vec<u8>)> =
            self.entries(true)?.into_iter().filter(|e| e.name != "project.json").map(|e| (e.name, e.bytes)).collect();
        let settings = serde_json::to_string_pretty(&self.settings).expect("settings are plain data");
        files.push(("settings.json".into(), settings.into_bytes()));
        let filaments = serde_json::to_string_pretty(&self.filaments).expect("filaments are plain data");
        files.push(("filaments.json".into(), filaments.into_bytes()));
        Ok(files)
    }
}

/// Whether these bytes are an archive, as a 3MF is, and not a picture: how
/// a file handed over as a photo is told from a print to open again.
pub fn is_3mf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// The description of the print in the 3MF whose bytes these are: what was
/// planned, column by column, as the export wrote it. None in a 3MF that
/// does not carry one.
pub fn description_from_3mf(bytes: &[u8]) -> Result<Option<PrintFile>> {
    let mut archive = open(bytes)?;
    let name = DESCRIPTION_PATH.strip_prefix(OWN_FOLDER).expect("the description lies in photogen's folder");
    let Some(json) = file(&mut archive, name)? else {
        return Ok(None);
    };
    Ok(Some(PrintFile::from_json(&String::from_utf8_lossy(&json))?))
}

fn open(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>> {
    ZipArchive::new(Cursor::new(bytes)).context("this is not a 3MF file")
}

/// The file called `name` in the archive's folder of photogen's own, or
/// none if it holds no such file.
fn file(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Option<Vec<u8>>> {
    let path = format!("{OWN_FOLDER}{name}");
    let entry = match archive.by_name(&path) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {path} from the 3MF")),
    };
    let mut bytes = Vec::new();
    entry.take(MOST_BYTES + 1).read_to_end(&mut bytes).with_context(|| format!("reading {path} from the 3MF"))?;
    if bytes.len() as u64 > MOST_BYTES {
        bail!("{path} in the 3MF is larger than any project's file");
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use photogen_core::export::{PrintVolume, write_3mf};
    use photogen_core::levels::Level;

    fn filament(name: &str, color: [u8; 3], td_mm: f64) -> Filament {
        Filament {
            brand: "Test".into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
            readings: Vec::new(),
        }
    }

    /// A 3MF as a slicer sees it: one layer of two filaments.
    fn plain_3mf() -> Vec<u8> {
        write_3mf(&volume(), &names(), "test").unwrap()
    }

    fn volume() -> PrintVolume {
        let layer = photogen_core::export::VolumeLayer { thickness_mm: 0.2, cells: vec![0, 1, 1, 0] };
        PrintVolume { width: 2, height: 2, pixel_mm: 0.4, layers: vec![layer] }
    }

    fn names() -> Vec<String> {
        vec!["Test Black".into(), "Test White".into()]
    }

    fn picture(width: usize, height: usize) -> LinearImage {
        let pixels = (0..width * height).map(|i| [i as f32 / 97.0 % 1.0, i as f32 / 31.0 % 1.0, i as f32 / 7.0 % 1.0]).collect();
        LinearImage { width, height, pixels }
    }

    fn project() -> Project {
        let photo = picture(12, 8);
        let ramp = |n: usize, top: f32| (0..n).map(|i| (i as f32 / (n - 1) as f32 * top).round() / top).collect::<Vec<f32>>();
        let level = SavedLevel::new("frog", 0.96, SubjectMask::new(4, 2, ramp(8, 255.0)).unwrap());
        Project {
            title: "frog".into(),
            photo: Kept::Here(Photo::of_image("frog.png", &photo)),
            depth: Some(Kept::Here(DepthMap::new(6, 4, ramp(24, 65535.0)).unwrap())),
            depth_name: Some("frog-depth.png".into()),
            mask: Some(SubjectMask::new(3, 2, ramp(6, 255.0)).unwrap()),
            shading: Some(Kept::Here(crate::picture_as_saved(&picture(5, 3)))),
            shading_name: Some("light.png".into()),
            levels: vec![level],
            filaments: vec![filament("Black", [10, 10, 10], 0.3), filament("White", [250, 250, 250], 5.0)],
            settings: Settings { width_mm: 77.0, base: 1, levels: vec![Level::at(0.96)], ..Settings::default() },
            framed: true,
        }
    }

    #[test]
    fn a_project_put_in_a_3mf_comes_out_as_it_went_in_and_the_slicers_files_stay() {
        let plain = plain_3mf();
        let project = project();
        let kept = project.add_to(&plain, true).unwrap();
        assert_eq!(Project::from_3mf(&kept).unwrap(), project);
        // The photo opens as the picture it was made from, value for value.
        assert_eq!(project.photo.here().unwrap().image().unwrap(), crate::picture_as_saved(&picture(12, 8)));

        // What the slicer reads is there as it was, before the project.
        let read = |bytes: &[u8], name: &str| {
            let mut text = Vec::new();
            ZipArchive::new(Cursor::new(bytes)).unwrap().by_name(name).unwrap().read_to_end(&mut text).unwrap();
            text
        };
        for name in ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model", "Metadata/model_settings.config"] {
            assert_eq!(read(&kept, name), read(&plain, name), "{name}");
        }
        let names: Vec<String> =
            ZipArchive::new(Cursor::new(&kept[..])).unwrap().file_names().map(|name| name.unwrap().into_owned()).collect();
        for name in ["project.json", "photo.png", "depth.png", "mask.png", "shading.png", "levels.json"] {
            assert!(names.contains(&format!("photogen/{name}")), "{name} among {names:?}");
        }
        // The same project gives the same file.
        assert_eq!(project.add_to(&plain, true).unwrap(), kept);

        // Laid out in a folder: the pictures, and the settings and
        // filaments as files the command line reads.
        let unpacked = project.unpacked().unwrap();
        let named: Vec<&str> = unpacked.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(named, ["photo.png", "depth.png", "shading.png", "mask.png", "levels.json", "settings.json", "filaments.json"]);
        let settings = String::from_utf8(unpacked[5].1.clone()).unwrap();
        assert_eq!(crate::settings_from_json(&settings).unwrap(), project.settings);
    }

    #[test]
    fn only_a_3mf_holding_a_project_opens_as_one() {
        let plain = plain_3mf();
        assert!(is_3mf(&plain) && !is_3mf(&crate::picture_png(&picture(2, 2))));
        let said = |bytes: &[u8]| format!("{:#}", Project::from_3mf(bytes).unwrap_err());
        assert!(said(&plain).contains("holds no photogen project"), "{}", said(&plain));
        assert!(said(b"not an archive").contains("not a 3MF file"));

        // One from a later version says so, and one missing a file it names.
        let put = |name: &str, text: &str| {
            let mut zip = ZipWriter::new_append(Cursor::new(plain.clone())).unwrap();
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
            zip.finish().unwrap().into_inner()
        };
        let whole = project().add_to(&plain, true).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(&whole[..])).unwrap();
        let mut json = String::new();
        archive.by_name("photogen/project.json").unwrap().read_to_string(&mut json).unwrap();
        let later = put("photogen/project.json", &json.replace("\"version\": 2", "\"version\": 3"));
        assert!(said(&later).contains("newer than this program reads"), "{}", said(&later));
        let bare = put("photogen/project.json", &json);
        assert!(said(&bare).contains("which the 3MF does not hold"), "{}", said(&bare));
        let other = put("photogen/project.json", &json.replace("photogen project", "something else"));
        assert!(said(&other).contains("not a photogen project"), "{}", said(&other));
    }

    #[test]
    fn a_photo_is_kept_as_its_file_and_a_print_carries_its_description() {
        // A JPEG stays the JPEG it was: nothing is decoded and packed again.
        let mut jpeg = Cursor::new(Vec::new());
        crate::to_rgb_image(&picture(16, 16)).write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        let photo = Photo { name: "small.jpeg".into(), bytes: Arc::new(jpeg.into_inner()) };
        assert_eq!((photo.extension().unwrap(), photo.size().unwrap()), ("jpg", (16, 16)));
        let project = Project { photo: Kept::Here(photo.clone()), ..project() };
        let kept = project.add_to(&plain_3mf(), true).unwrap();
        let back = Project::from_3mf(&kept).unwrap();
        assert_eq!(back.photo.here(), Some(&photo));
        assert_eq!(back.photo.here().unwrap().image().unwrap(), photo.image().unwrap());

        // A 3MF written without a description has none; one put there by
        // the export reads, with the project beside it or without.
        assert_eq!(description_from_3mf(&kept).unwrap(), None);
        assert!(description_from_3mf(b"nothing").is_err());
        let (volume, names) = (volume(), names());
        let description = PrintFile::new(names.clone(), &volume, 0, 0, [0, 0, 2, 2], Vec::new());
        let json = description.to_json();
        let parts = photogen_core::export::whole_parts(&volume, &names);
        let described =
            photogen_core::export::write_3mf_parts(&volume, &parts, "test", None, &[(DESCRIPTION_PATH, json.as_bytes())]).unwrap();
        assert_eq!(description_from_3mf(&described).unwrap().as_ref(), Some(&description));
        let both = project.add_to(&described, true).unwrap();
        assert_eq!(description_from_3mf(&both).unwrap(), Some(description));
        assert_eq!(Project::from_3mf(&both).unwrap().photo.here(), Some(&photo));
    }

    #[test]
    fn a_project_without_its_pictures_names_them_and_takes_only_those_back() {
        let plain = plain_3mf();
        let project = project();
        let lean = project.add_to(&plain, false).unwrap();
        let whole = project.add_to(&plain, true).unwrap();
        assert!(lean.len() < whole.len());
        let names: Vec<String> =
            ZipArchive::new(Cursor::new(&lean[..])).unwrap().file_names().map(|name| name.unwrap().into_owned()).collect();
        let own: Vec<&str> = names.iter().filter_map(|name| name.strip_prefix("photogen/")).collect();
        assert_eq!(own, ["project.json", "mask.png", "levels.json"]);

        // Everything but the pictures is there, and each picture is named.
        let mut read = Project::from_3mf(&lean).unwrap();
        assert_eq!((&read.settings, &read.filaments, &read.mask, &read.levels), (&project.settings, &project.filaments, &project.mask, &project.levels));
        let photo = project.photo.here().unwrap();
        let said: Vec<(&str, String)> = read.left_out().into_iter().map(|(what, r)| (what, r.words())).collect();
        assert_eq!(
            said,
            [
                ("the photo", "frog.png (12 x 8 px)".to_string()),
                ("the depth map", "frog-depth.png (6 x 4 px)".to_string()),
                ("the shading map", "light.png (5 x 3 px)".to_string()),
            ]
        );
        let named = read.photo.named().unwrap();
        assert_eq!((named.bytes, named.sha256.len(), named.sha256 == file_digest(&photo.bytes)), (Some(photo.bytes.len() as u64), 64, true));

        // Another photo, map or light is not taken; the very ones are, the
        // shading map from the larger picture it was shrunk from too, and
        // the project is then whole again.
        assert!(!read.take_photo(&Arc::new(crate::picture_png(&picture(12, 9)))));
        let other = DepthMap::new(6, 4, vec![0.5; 24]).unwrap();
        assert!(!read.take_depth(&other) && !read.take_shading(&picture(5, 4)) && !read.take_shading(&picture(4, 3)));
        assert_eq!(read.left_out().len(), 3);
        assert!(read.take_photo(&photo.bytes) && read.take_depth(project.depth.as_ref().unwrap().here().unwrap()));
        assert!(read.take_shading(project.shading.as_ref().unwrap().here().unwrap()));
        assert!(read.left_out().is_empty() && !read.take_photo(&photo.bytes));
        assert_eq!(read, project);
        let large = picture(20, 12);
        let shrunk = crate::picture_as_saved(&large.resize(5, 3));
        let from_large = Project { shading: Some(Kept::Here(shrunk.clone())), ..project.clone() };
        let mut read = Project::from_3mf(&from_large.add_to(&plain, false).unwrap()).unwrap();
        assert!(read.take_shading(&large));
        assert_eq!(read.shading, Some(Kept::Here(shrunk)));

        // Found in a folder by the names their files had.
        let folder = std::env::temp_dir().join(format!("photogen-io-{}-project", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("frog.png"), &photo.bytes[..]).unwrap();
        std::fs::write(folder.join("frog-depth.png"), crate::depth_png(&other)).unwrap();
        let mut read = Project::from_3mf(&lean).unwrap();
        read.find_in(&folder);
        let still: Vec<&str> = read.left_out().into_iter().map(|(what, _)| what).collect();
        assert_eq!(still, ["the depth map", "the shading map"], "the photo is found, another depth map is not taken");
        std::fs::write(folder.join("frog-depth.png"), crate::depth_png(project.depth.as_ref().unwrap().here().unwrap())).unwrap();
        std::fs::write(folder.join("light.png"), crate::picture_png(project.shading.as_ref().unwrap().here().unwrap())).unwrap();
        read.find_in(&folder);
        assert_eq!(read, project);
        let _ = std::fs::remove_dir_all(&folder);

        // Without its pictures, unpacked, it is what it holds.
        let lean_read = Project::from_3mf(&lean).unwrap();
        let unpacked: Vec<String> = lean_read.unpacked().unwrap().into_iter().map(|(name, _)| name).collect();
        assert_eq!(unpacked, ["mask.png", "levels.json", "settings.json", "filaments.json"]);
        // Kept again, it still names them.
        assert_eq!(Project::from_3mf(&lean_read.add_to(&plain, true).unwrap()).unwrap(), lean_read);
    }

    #[test]
    fn a_project_of_the_first_layout_still_opens() {
        // As written before pictures could be left out: a map was its
        // file's name, and the photo its file and its name.
        let plain = plain_3mf();
        let project = Project { depth_name: None, shading_name: None, ..project() };
        let whole = project.add_to(&plain, true).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(&whole[..])).unwrap();
        let mut read = |name: &str| {
            let mut bytes = Vec::new();
            archive.by_name(&format!("photogen/{name}")).unwrap().read_to_end(&mut bytes).unwrap();
            bytes
        };
        let mut contents: serde_json::Value = serde_json::from_slice(&read("project.json")).unwrap();
        contents["version"] = 1.into();
        contents["photo"] = serde_json::json!({ "file": "photo.png", "name": "frog.png" });
        contents["depth"] = "depth.png".into();
        contents["shading"] = "shading.png".into();
        let mut zip = ZipWriter::new_append(Cursor::new(plain.clone())).unwrap();
        for name in ["photo.png", "depth.png", "mask.png", "shading.png", "levels.json"] {
            zip.start_file(format!("photogen/{name}"), SimpleFileOptions::default()).unwrap();
            zip.write_all(&read(name)).unwrap();
        }
        zip.start_file("photogen/project.json", SimpleFileOptions::default()).unwrap();
        zip.write_all(contents.to_string().as_bytes()).unwrap();
        let first = zip.finish().unwrap().into_inner();
        assert_eq!(Project::from_3mf(&first).unwrap(), project);
    }
}
