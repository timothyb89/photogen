//! A model run within a crop of the photo, and what it gives placed back in
//! the whole photo: the same for every front end, so that a map made in a
//! browser is the map the desktop makes.

use photogen_core::cutout::SubjectMask;
use photogen_core::job::crop_px;
use photogen_core::raster::LinearImage;

/// The pixels of `image` the subject model looks within: the crop's, or
/// none for the whole image.
pub fn subject_rect(image: &LinearImage, crop: Option<[f64; 4]>) -> Result<Option<[usize; 4]>, String> {
    crop.map(|crop| crop_px(image, crop)).transpose().map_err(|e| e.to_string())
}

/// A mask found within the pixels `rect` of an image `width` by `height`,
/// placed back in the whole image: nothing is kept outside the crop.
pub fn placed(mask: &SubjectMask, rect: [usize; 4], width: usize, height: usize) -> SubjectMask {
    let [left, top, right, bottom] = rect;
    assert_eq!((mask.width, mask.height), (right - left, bottom - top), "the mask is the crop's size");
    let mut coverage = vec![0.0; width * height];
    for y in top..bottom {
        let row = &mask.coverage[(y - top) * mask.width..(y - top + 1) * mask.width];
        coverage[y * width + left..y * width + right].copy_from_slice(row);
    }
    SubjectMask::new(width, height, coverage).expect("values come from a mask")
}

/// Guess `guess` of the click model's `answer` at the size of an image
/// `width` by `height`, placed back from the pixels `rect` it was picked
/// within (none for the whole image).
#[cfg(feature = "run")]
pub fn picked(answer: &crate::Answer, guess: usize, rect: Option<[usize; 4]>, width: usize, height: usize) -> SubjectMask {
    let part = answer.mask(guess);
    match rect {
        Some(rect) => placed(&part, rect, width, height),
        None => part,
    }
}

