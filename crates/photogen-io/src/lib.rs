//! The files photogen's front ends read and write, so that the command
//! line and the desktop app open the same libraries and pictures and leave
//! the same files behind. The core does no I/O; this is where it happens.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::{DynamicImage, GrayImage, ImageBuffer, ImageDecoder, ImageFormat, ImageReader, Luma, RgbImage};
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

/// A share from 0 to 1 as a whole number from 0 to `top`, rounded to the
/// nearest.
fn quantise(value: f32, top: f32) -> f32 {
    (value.clamp(0.0, 1.0) * top + 0.5).floor()
}

fn create_parent(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Ok(())
}

/// Writes a depth map as a 16-bit grayscale PNG, lighter nearer, the form
/// [`load_depth`] reads. Values are taken as shares from 0 to 1.
pub fn save_depth(map: &DepthMap, path: &Path) -> Result<()> {
    let values = map.nearness.iter().map(|&v| quantise(v, 65535.0) as u16).collect();
    let gray = ImageBuffer::<Luma<u16>, Vec<u16>>::from_raw(map.width as u32, map.height as u32, values)
        .expect("buffer matches dimensions");
    create_parent(path)?;
    gray.save_with_format(path, ImageFormat::Png).with_context(|| format!("writing {}", path.display()))
}

/// Writes a subject mask as an 8-bit grayscale PNG, white where the subject
/// is, the form [`load_mask`] reads.
pub fn save_mask(mask: &SubjectMask, path: &Path) -> Result<()> {
    let values = mask.coverage.iter().map(|&v| quantise(v, 255.0) as u8).collect();
    let gray = GrayImage::from_raw(mask.width as u32, mask.height as u32, values).expect("buffer matches dimensions");
    create_parent(path)?;
    gray.save_with_format(path, ImageFormat::Png).with_context(|| format!("writing {}", path.display()))
}

/// A linear-light picture as 8-bit sRGB, ready to save or show.
pub fn to_rgb_image(image: &LinearImage) -> RgbImage {
    RgbImage::from_raw(image.width as u32, image.height as u32, image.to_srgb8()).expect("buffer matches dimensions")
}

/// Writes a 3MF's bytes, making the folder if it is not there.
pub fn write_3mf_file(bytes: &[u8], path: &Path) -> Result<()> {
    create_parent(path)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("photogen-io-test-{}-{name}", std::process::id()))
    }

    #[test]
    fn depth_maps_are_written_as_16_bit_and_read_back() {
        let map = DepthMap::new(3, 2, vec![0.0, 0.5, 1.0, 0.25, 1.5, -0.1]).unwrap();
        let path = scratch("depth").join("map.png");
        save_depth(&map, &path).unwrap();
        assert_eq!(image::open(&path).unwrap().color(), image::ColorType::L16);
        let back = load_depth(&path).unwrap();
        // 0.5 is 32767.5, which rounds up; values outside 0..1 are held to it.
        let expected = [0.0, 32768.0 / 65535.0, 1.0, 16384.0 / 65535.0, 1.0, 0.0];
        for (got, want) in back.nearness.iter().zip(expected) {
            assert!((got - want).abs() < 1e-7, "{got} {want}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn masks_are_written_as_8_bit_and_read_back() {
        let mask = SubjectMask::new(2, 2, vec![0.0, 1.0, 0.5, 0.2]).unwrap();
        let path = scratch("mask").join("mask.png");
        save_mask(&mask, &path).unwrap();
        assert_eq!(image::open(&path).unwrap().color(), image::ColorType::L8);
        let back = load_mask(&path).unwrap();
        let expected = [0.0, 1.0, 128.0 / 255.0, 51.0 / 255.0];
        for (got, want) in back.coverage.iter().zip(expected) {
            assert!((got - want).abs() < 1e-6, "{got} {want}");
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
