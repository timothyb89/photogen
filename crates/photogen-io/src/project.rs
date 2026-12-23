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
//! Only a 3MF that holds a project is opened as one: any other, a slicer's
//! or an older export, is refused with words that say so.

use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use image::ImageFormat;
use photogen_core::cutout::SubjectMask;
use photogen_core::export::{DESCRIPTION_PATH, OWN_FOLDER};
use photogen_core::filament::Filament;
use photogen_core::frame::PrintFile;
use photogen_core::job::Settings;
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::levels::{SavedLevel, levels_from_json, levels_json};

/// What a project says it is.
const FORMAT: &str = "photogen project";

/// The version of the project's layout this program writes and reads.
const VERSION: u32 = 1;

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

/// Everything a print was planned from.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    /// The print's name, as the slicer shows it.
    pub title: String,
    pub photo: Photo,
    pub depth: Option<DepthMap>,
    /// The subject's mask, for a cutout.
    pub mask: Option<SubjectMask>,
    /// The light on the scene, for lifting shadows.
    pub shading: Option<LinearImage>,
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
    photo: PhotoEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    levels: Option<String>,
    filaments: Vec<Filament>,
    settings: Settings,
}

#[derive(Serialize, Deserialize)]
struct PhotoEntry {
    /// The file in the project's folder.
    file: String,
    /// What the photo's file was called when it was opened.
    name: String,
}

/// One file of a project: its name within the project's folder, what it
/// holds, and whether it is worth packing smaller (a photo or a PNG
/// already is).
struct Entry {
    name: String,
    bytes: Vec<u8>,
    pack: bool,
}

impl Project {
    /// The project's files, `project.json` first.
    fn entries(&self) -> Result<Vec<Entry>> {
        let mut files = Vec::new();
        let photo = format!("photo.{}", self.photo.extension()?);
        files.push(Entry { name: photo.clone(), bytes: self.photo.bytes.to_vec(), pack: false });
        let mut picture = |name: &str, bytes: Option<Vec<u8>>| {
            bytes.map(|bytes| {
                files.push(Entry { name: name.into(), bytes, pack: false });
                name.to_string()
            })
        };
        let depth = picture("depth.png", self.depth.as_ref().map(crate::depth_png));
        let mask = picture("mask.png", self.mask.as_ref().map(crate::mask_png));
        let shading = picture("shading.png", self.shading.as_ref().map(crate::picture_png));
        let levels = (!self.levels.is_empty()).then(|| {
            files.push(Entry { name: "levels.json".into(), bytes: levels_json(&self.levels).into_bytes(), pack: true });
            "levels.json".to_string()
        });
        let contents = Contents {
            format: FORMAT.into(),
            version: VERSION,
            program: format!("photogen {}", env!("CARGO_PKG_VERSION")),
            title: self.title.clone(),
            framed: self.framed,
            photo: PhotoEntry { file: photo, name: self.photo.name.clone() },
            depth,
            mask,
            shading,
            levels,
            filaments: self.filaments.clone(),
            settings: self.settings.clone(),
        };
        let json = serde_json::to_string_pretty(&contents).expect("a project is plain data");
        files.insert(0, Entry { name: "project.json".into(), bytes: json.into_bytes(), pack: true });
        Ok(files)
    }

    /// The 3MF `threemf` with this project put in it, beside the model:
    /// the slicer reads the file as it did, and this program opens it again
    /// as the project.
    pub fn add_to(&self, threemf: &[u8]) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new_append(Cursor::new(threemf.to_vec())).context("reading the 3MF to keep the project in")?;
        // Written as the model beside it is: as from one kind of system,
        // and undated, so that the same print gives the same file anywhere.
        let options = SimpleFileOptions::default().system(zip::System::Unix);
        for entry in self.entries()? {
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
        if contents.version != VERSION {
            bail!("this project is of version {}, newer than this program reads ({VERSION})", contents.version);
        }
        let mut needed = |name: &str| -> Result<Vec<u8>> {
            file(&mut archive, name)?.ok_or_else(|| anyhow!("the project names {name:?}, which the 3MF does not hold"))
        };
        let photo = Photo { name: contents.photo.name, bytes: Arc::new(needed(&contents.photo.file)?) };
        let depth = contents.depth.map(|name| crate::depth_from_bytes(&needed(&name)?)).transpose()?;
        let mask = contents.mask.map(|name| crate::mask_from_bytes(&needed(&name)?)).transpose()?;
        let shading = contents.shading.map(|name| crate::shading_from_bytes(&needed(&name)?)).transpose()?;
        let levels = match contents.levels {
            Some(name) => levels_from_json(&String::from_utf8_lossy(&needed(&name)?))?,
            None => Vec::new(),
        };
        Ok(Self {
            title: contents.title,
            photo,
            depth,
            mask,
            shading,
            levels,
            filaments: contents.filaments,
            settings: contents.settings,
            framed: contents.framed,
        })
    }

    /// The project as files to lay out in a folder, to plan it again from
    /// the command line: the photo, each map, the levels and the settings,
    /// each under the name given, and the filaments as they then were.
    pub fn unpacked(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let mut files: Vec<(String, Vec<u8>)> =
            self.entries()?.into_iter().filter(|e| e.name != "project.json").map(|e| (e.name, e.bytes)).collect();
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
            photo: Photo::of_image("frog.jpg", &photo),
            depth: Some(DepthMap::new(6, 4, ramp(24, 65535.0)).unwrap()),
            mask: Some(SubjectMask::new(3, 2, ramp(6, 255.0)).unwrap()),
            shading: Some(crate::picture_as_saved(&picture(5, 3))),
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
        let kept = project.add_to(&plain).unwrap();
        assert_eq!(Project::from_3mf(&kept).unwrap(), project);
        // The photo opens as the picture it was made from, value for value.
        assert_eq!(project.photo.image().unwrap(), crate::picture_as_saved(&picture(12, 8)));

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
        assert_eq!(project.add_to(&plain).unwrap(), kept);

        // Laid out in a folder: the pictures, and the settings and
        // filaments as files the command line reads.
        let unpacked = project.unpacked().unwrap();
        let named: Vec<&str> = unpacked.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(named, ["photo.png", "depth.png", "mask.png", "shading.png", "levels.json", "settings.json", "filaments.json"]);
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
        let whole = project().add_to(&plain).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(&whole[..])).unwrap();
        let mut json = String::new();
        archive.by_name("photogen/project.json").unwrap().read_to_string(&mut json).unwrap();
        let later = put("photogen/project.json", &json.replace("\"version\": 1", "\"version\": 2"));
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
        assert_eq!(photo.extension().unwrap(), "jpg");
        let project = Project { photo: photo.clone(), ..project() };
        let kept = project.add_to(&plain_3mf()).unwrap();
        let back = Project::from_3mf(&kept).unwrap();
        assert_eq!(back.photo, photo);
        assert_eq!(back.photo.image().unwrap(), photo.image().unwrap());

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
        let both = project.add_to(&described).unwrap();
        assert_eq!(description_from_3mf(&both).unwrap(), Some(description));
        assert_eq!(Project::from_3mf(&both).unwrap().photo, photo);
    }
}
