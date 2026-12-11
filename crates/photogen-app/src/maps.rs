//! Depth maps and subject masks made on this machine by the image models
//! (`photogen-models`): what a run is asked, where it has got to in words,
//! and the subject found within a crop placed back in the whole image.

use std::path::PathBuf;
use std::sync::Arc;

use photogen_core::cutout::SubjectMask;
use photogen_core::job::crop_px;
use photogen_core::raster::LinearImage;
use photogen_core::texture::DepthMap;
use photogen_models::{DEPTH, ModelFile, OBJECT_DECODER, OBJECT_ENCODER, SUBJECT, Step};

/// Which map a model makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapKind {
    /// A depth map, from Depth Anything V2 Small.
    Depth,
    /// A subject mask, from BiRefNet lite.
    Subject,
}

impl MapKind {
    /// The model file that makes it.
    pub fn model(self) -> &'static ModelFile {
        match self {
            Self::Depth => &DEPTH,
            Self::Subject => &SUBJECT,
        }
    }

    /// What it makes, in words.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Depth => "depth map",
            Self::Subject => "subject mask",
        }
    }
}

/// What a model is fetched and run for: a map made whole, or objects
/// picked by clicking them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelUse {
    Map(MapKind),
    /// Picking an object by clicking it, with MobileSAM's two halves.
    Pick,
}

impl ModelUse {
    /// The model files it needs.
    pub fn files(self) -> &'static [&'static ModelFile] {
        match self {
            Self::Map(MapKind::Depth) => &[&DEPTH],
            Self::Map(MapKind::Subject) => &[&SUBJECT],
            Self::Pick => &[&OBJECT_ENCODER, &OBJECT_DECODER],
        }
    }

    /// What it is for, in words, as the start of a sentence.
    pub fn doing(self) -> &'static str {
        match self {
            Self::Map(MapKind::Depth) => "Making a depth map",
            Self::Map(MapKind::Subject) => "Finding the subject",
            Self::Pick => "Picking an object by clicking it",
        }
    }
}

/// One run of a model on the image on screen.
#[derive(Clone)]
pub struct MapJob {
    /// Handed back with each step and the result.
    pub ticket: u64,
    pub kind: MapKind,
    pub image: Arc<LinearImage>,
    /// For the subject: the crop to look within, as `Settings::crop` gives
    /// it. A depth map is made of the whole image.
    pub crop: Option<[f64; 4]>,
}

/// A map a model made, the size of the whole image.
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Depth(DepthMap),
    Mask(SubjectMask),
}

/// A model file on this machine, or where it would be kept.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelState {
    pub model: &'static ModelFile,
    /// Where the file is kept for this user; none if no folder for it can
    /// be found.
    pub path: Option<PathBuf>,
    /// Whether it is there already, so that nothing need be fetched.
    pub cached: bool,
}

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

/// Where a run of the model called `name` has got to, in words, and how
/// far through as a share when that is known.
pub fn step_words(name: &str, step: Step) -> (String, Option<f32>) {
    const MB: f64 = 1e6;
    match step {
        Step::Checking => (format!("Checking {name}…"), None),
        Step::Fetching { done, total } => (
            format!("Fetching {name}: {:.0} of {:.0} MB", done as f64 / MB, total as f64 / MB),
            Some(done as f32 / total.max(1) as f32),
        ),
        Step::Loading => (format!("Loading {name}…"), None),
        Step::Running { done, total } => (format!("Running {name}"), Some(done as f32 / total.max(1) as f32)),
        Step::Finishing => ("Bringing it to the photo's size…".into(), None),
    }
}

/// Whether two steps say the same on screen, so that a run reporting after
/// every operation of its model wakes the screen only when something shows.
pub fn same_on_screen(a: Step, b: Step) -> bool {
    match (a, b) {
        (Step::Fetching { done: x, total }, Step::Fetching { done: y, .. }) => percent(x, total) == percent(y, total),
        (Step::Running { done: x, total }, Step::Running { done: y, .. }) => {
            percent(x as u64, total as u64) == percent(y as u64, total as u64)
        }
        _ => a == b,
    }
}

fn percent(done: u64, total: u64) -> u64 {
    done * 100 / total.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pictures::tests::image;

    #[test]
    fn a_subject_found_within_the_crop_is_placed_back_in_the_whole_image() {
        let image = image(60, 40);
        assert_eq!(subject_rect(&image, None), Ok(None));
        // The same pixels the planner crops to.
        let rect = subject_rect(&image, Some([0.25, 0.5, 0.75, 1.0])).unwrap().unwrap();
        assert_eq!(rect, [15, 20, 45, 40]);
        assert!(subject_rect(&image, Some([0.8, 0.0, 0.2, 1.0])).is_err());

        let found = SubjectMask::new(30, 20, (0..600).map(|i| (i % 7) as f32 / 6.0).collect()).unwrap();
        let whole = placed(&found, rect, 60, 40);
        assert_eq!((whole.width, whole.height), (60, 40));
        assert_eq!(whole.coverage[20 * 60 + 15], found.coverage[0]);
        assert_eq!(whole.coverage[39 * 60 + 44], found.coverage[599]);
        // Nothing outside the crop is kept.
        let kept_outside = (0..60 * 40)
            .filter(|i| !((15..45).contains(&(i % 60)) && (20..40).contains(&(i / 60))))
            .any(|i| whole.coverage[i] > 0.0);
        assert!(!kept_outside);
        let inside: f32 = whole.coverage.iter().sum();
        assert!((inside - found.coverage.iter().sum::<f32>()).abs() < 1e-3);
    }

    #[test]
    fn steps_are_told_in_words_with_their_progress() {
        let (words, share) = step_words(DEPTH.name, Step::Fetching { done: 49_530_419, total: 99_060_839 });
        assert_eq!(words, "Fetching Depth Anything V2 Small: 50 of 99 MB");
        assert!((share.unwrap() - 0.5).abs() < 1e-3);
        assert_eq!(step_words(SUBJECT.name, Step::Running { done: 3, total: 4 }).1, Some(0.75));
        assert_eq!(step_words(SUBJECT.name, Step::Loading).1, None);
        // Picking needs both of the click model's halves.
        assert_eq!(ModelUse::Pick.files(), [&OBJECT_ENCODER, &OBJECT_DECODER]);
        assert_eq!(ModelUse::Map(MapKind::Subject).files(), [&SUBJECT]);
        // Within a percent, a step shows the same, so is not sent again.
        assert!(same_on_screen(Step::Running { done: 1000, total: 4000 }, Step::Running { done: 1001, total: 4000 }));
        assert!(!same_on_screen(Step::Running { done: 1000, total: 4000 }, Step::Running { done: 1040, total: 4000 }));
        assert!(!same_on_screen(Step::Loading, Step::Running { done: 0, total: 10 }));
        assert_eq!(MapKind::Subject.model().name, "BiRefNet lite");
    }
}
