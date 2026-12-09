//! The files photogen's front ends read and write, so that the command
//! line and the desktop app open the same libraries and pictures and leave
//! the same files behind. The core does no I/O; this is where it happens.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use photogen_core::cutout::SubjectMask;
use photogen_core::filament::Library;
use photogen_core::frame::PrintFile;
use photogen_core::job::Exported;
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;

/// Where HueForge keeps the user's own filament library.
pub fn hueforge_library_path() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA")
        .context("no --library given and APPDATA is not set, so HueForge's library cannot be located")?;
    Ok(PathBuf::from(appdata).join("HueForge/Filaments/personal_library.json"))
}

/// Reads a HueForge filament library, HueForge's own personal library when
/// no path is given, and lays measured optics from a calibration file over
/// it. Also returns the calibrated filaments the library does not hold.
pub fn load_library(library: Option<&Path>, calibration: Option<&Path>) -> Result<(Library, Vec<String>)> {
    let path = match library {
        Some(path) => path.to_path_buf(),
        None => hueforge_library_path()?,
    };
    let json =
        std::fs::read_to_string(&path).with_context(|| format!("reading filament library {}", path.display()))?;
    let mut library = Library::from_hueforge_json(&json)?;
    let mut unmatched = Vec::new();
    if let Some(path) = calibration {
        let json = std::fs::read_to_string(path).with_context(|| format!("reading calibration {}", path.display()))?;
        unmatched = library.apply_calibration(&json)?;
    }
    Ok((library, unmatched))
}

fn decode(path: &Path, what: &str) -> Result<DynamicImage> {
    let open = || format!("reading {what} {}", path.display());
    let mut decoder =
        ImageReader::open(path).with_context(open)?.with_guessed_format()?.into_decoder().with_context(open)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder).with_context(open)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// Reads a picture as linear light, turned the way its camera says is up.
pub fn load_image(path: &Path) -> Result<LinearImage> {
    let rgb = decode(path, "image")?.into_rgb16();
    Ok(LinearImage::from_srgb16(rgb.width() as usize, rgb.height() as usize, rgb.as_raw()))
}

/// Reads a depth map: a picture whose brightness is nearness, taken as it
/// is stored, with no tone curve undone.
pub fn load_depth(path: &Path) -> Result<DepthMap> {
    let gray = decode(path, "depth map")?.into_luma16();
    let nearness = gray.as_raw().iter().map(|&v| f32::from(v) / 65535.0).collect();
    Ok(DepthMap::new(gray.width() as usize, gray.height() as usize, nearness)?)
}

/// Reads a subject mask: a grayscale picture, white where the subject is
/// and black where it is not, taken as it is stored.
pub fn load_mask(path: &Path) -> Result<SubjectMask> {
    let gray = decode(path, "subject mask")?.into_luma16();
    let coverage = gray.as_raw().iter().map(|&v| f32::from(v) / 65535.0).collect();
    Ok(SubjectMask::new(gray.width() as usize, gray.height() as usize, coverage)?)
}

/// A linear-light picture as 8-bit sRGB, ready to save or show.
pub fn to_rgb_image(image: &LinearImage) -> RgbImage {
    RgbImage::from_raw(image.width as u32, image.height as u32, image.to_srgb8()).expect("buffer matches dimensions")
}

/// Writes a 3MF's bytes, making the folder if it is not there.
pub fn write_3mf_file(bytes: &[u8], path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// Writes a print's description and the picture of how it should look
/// beside its 3MF at `path`, as `NAME.print.json` and `NAME.preview.png`.
/// Returns the two paths, the preview's first.
pub fn write_description(file: &PrintFile, preview: &LinearImage, path: &Path) -> Result<(PathBuf, PathBuf)> {
    let description = path.with_extension("print.json");
    std::fs::write(&description, file.to_json()).with_context(|| format!("writing {}", description.display()))?;
    let picture = path.with_extension("preview.png");
    to_rgb_image(preview).save(&picture).with_context(|| format!("writing {}", picture.display()))?;
    Ok((picture, description))
}

/// Writes everything an exported print consists of: the 3MF at `path`, and
/// its description and preview beside it. Returns the preview's and the
/// description's paths.
pub fn write_export(exported: &Exported, path: &Path) -> Result<(PathBuf, PathBuf)> {
    write_3mf_file(&exported.threemf, path)?;
    write_description(&exported.description, &exported.preview, path)
}
