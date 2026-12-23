//! The image models photogen runs on the user's machine: a depth map from
//! Depth Anything V2 Small, a subject mask from BiRefNet lite and the mask
//! of a clicked object from MobileSAM, made from a photo already decoded,
//! with the model files fetched from Hugging Face on first use and kept in
//! a per-user cache.
//!
//! Front ends call [`depth`] and [`subject`] (or [`Depth`] and [`Subject`],
//! which keep a loaded model for several photos), and [`Objects`] for
//! clicks, from a background thread, with a [`Watch`] that is told each
//! [`Step`] and answers whether to go on. The inference runtime is private
//! to this crate, so it can be changed without touching any caller.
//!
//! The helpers `tools/depth_map.py`, `tools/subject_mask.py` and
//! `tools/object_mask.py` were the first to run these models and remain the
//! reference for what they are fed and what is made of their answers.

use std::path::{Path, PathBuf};

#[cfg(feature = "run")]
use photogen_core::cutout::SubjectMask;
#[cfg(feature = "run")]
use photogen_core::raster::LinearImage;
#[cfg(feature = "run")]
use photogen_core::texture::DepthMap;

#[cfg(feature = "fetch")]
pub mod fetch;
pub mod objects;
pub mod place;
pub mod prepare;
#[cfg(feature = "run")]
mod runtime;

pub use objects::{Answer, Choice, Click, Guess, Preview};
#[cfg(feature = "run")]
pub use objects::{Objects, Seen};

#[cfg(feature = "run")]
use prepare::{IMAGENET_MEAN, IMAGENET_STD};

/// One model file, pinned: the repository and revision it is fetched from,
/// and the size and SHA-256 it must have, so that the file cannot change
/// underneath the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// What the model is called, for messages.
    pub name: &'static str,
    /// The Hugging Face repository that publishes it.
    pub repository: &'static str,
    /// The repository's commit the file is taken from.
    pub revision: &'static str,
    /// The file's path within the repository.
    pub path: &'static str,
    /// What the file is called in the cache.
    pub file_name: &'static str,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: &'static str,
    /// The licence the model's weights are published under.
    pub licence: &'static str,
}

impl ModelFile {
    /// Where the pinned file is downloaded from. Hugging Face serves it to
    /// pages on other sites too, so a browser build can fetch the same URL.
    pub fn url(&self) -> String {
        format!("https://huggingface.co/{}/resolve/{}/{}", self.repository, self.revision, self.path)
    }
}

// Sizes and digests below are those Hugging Face lists for these revisions
// (its API's LFS object ids are SHA-256), read on 2026-12-09, and those of
// the files downloaded from these URLs and checked on the same day.

/// Depth Anything V2 Small, as ONNX with 32-bit weights (Apache-2.0).
pub const DEPTH: ModelFile = ModelFile {
    name: "Depth Anything V2 Small",
    repository: "onnx-community/depth-anything-v2-small",
    revision: "4472b7362082ad9968fee890ca0f1e5aca36b93d",
    path: "onnx/model.onnx",
    file_name: "depth-anything-v2-small-afb6a5c2.onnx",
    size: 99_060_839,
    sha256: "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c",
    licence: "Apache-2.0",
};

/// BiRefNet lite, as ONNX with 16-bit weights (code and weights MIT; see
/// docs/features/depth-and-texture.md on its training data).
pub const SUBJECT: ModelFile = ModelFile {
    name: "BiRefNet lite",
    repository: "onnx-community/BiRefNet_lite-ONNX",
    revision: "de15b22ba131738a16dff04aab8bdf8dc32e3ac1",
    path: "onnx/model_fp16.onnx",
    file_name: "birefnet-lite-fp16-d39b897c.onnx",
    size: 114_538_221,
    sha256: "d39b897ceb16ae654c1731f3dba0cf9b368d9cae74b5a57459b455cc8bfec402",
    licence: "MIT",
};

/// MobileSAM's image encoder, the half that sees the photo once, as ONNX
/// (code Apache-2.0; this export's weights tagged MIT, see
/// docs/features/depth-and-texture.md).
pub const OBJECT_ENCODER: ModelFile = ModelFile {
    name: "MobileSAM encoder",
    repository: "Acly/MobileSAM",
    revision: "0d3b403339b4674a82493d5e97964dd78089ddc8",
    path: "mobile_sam_image_encoder.onnx",
    file_name: "mobilesam-encoder-580f5fb6.onnx",
    size: 28_157_093,
    sha256: "580f5fb648ea1062c0aabc26217aed56921985f03f0cbbd852bba81d760cc749",
    licence: "MIT",
};

/// MobileSAM's mask decoder, the half that answers each set of clicks, with
/// all four guesses (SAM's own decoder; same terms as the encoder).
pub const OBJECT_DECODER: ModelFile = ModelFile {
    name: "MobileSAM decoder",
    repository: "Acly/MobileSAM",
    revision: "0d3b403339b4674a82493d5e97964dd78089ddc8",
    path: "sam_mask_decoder_multi.onnx",
    file_name: "mobilesam-decoder-multi-8976b90a.onnx",
    size: 16_496_559,
    sha256: "8976b90a87ba50a6a72217a5ff994f7d25ce16f2229fcc1ed259e1294c622ffe",
    licence: "MIT",
};

/// The shorter side, in pixels, of the photo the depth model sees: the size
/// it was trained at. Larger keeps finer shapes and takes longer.
pub const DEPTH_SHORT_SIDE: usize = 518;

/// The side of the square photo the subject model sees.
pub const SUBJECT_SIDE: usize = 1024;

/// Where a model run has got to, for a front end to show while it waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Checking a model file already on this machine.
    Checking,
    /// Downloading a model file: bytes so far, and of how many.
    Fetching { done: u64, total: u64 },
    /// Reading the model and preparing it for the photo's size.
    Loading,
    /// Running the model: parts done, of how many.
    Running { done: usize, total: usize },
    /// Bringing the answer to the photo's size.
    Finishing,
}

/// Told each [`Step`] as a run reaches it, often within a long one, and
/// answers whether to go on. Called from the thread doing the work; once it
/// answers no, the run ends with [`Error::Stopped`].
pub type Watch<'a> = &'a (dyn Fn(Step) -> bool + Sync);

/// A watch that lets every run finish.
pub fn unwatched(_: Step) -> bool {
    true
}

#[cfg_attr(not(any(feature = "fetch", feature = "run")), allow(dead_code))]
fn reached(watch: Watch, step: Step) -> Result<(), Error> {
    if watch(step) { Ok(()) } else { Err(Error::Stopped) }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("stopped")]
    Stopped,
    #[error(
        "could not fetch {name} ({reason}). Download {url} by hand and save it as {path}",
        path = path.display()
    )]
    Offline { name: String, url: String, path: PathBuf, reason: String },
    #[error("{0}; the file is not the pinned model and was not used")]
    Mismatch(String),
    #[error("{0}")]
    NoCache(String),
    #[error("{reason}: {path}", path = path.display())]
    Io { path: PathBuf, reason: String },
    #[error("running the model: {0}")]
    Model(String),
    #[error(transparent)]
    Map(#[from] photogen_core::Error),
}

impl Error {
    #[cfg_attr(not(feature = "fetch"), allow(dead_code))]
    fn io(path: &Path, error: std::io::Error) -> Self {
        Self::Io { path: path.to_path_buf(), reason: error.to_string() }
    }
}

/// Depth Anything V2 Small, read from its file and ready for photos.
#[cfg(feature = "run")]
pub struct Depth {
    model: runtime::Model,
}

#[cfg(feature = "run")]
impl Depth {
    /// Reads the model from `path`, a file already fetched and checked.
    pub fn load(path: &Path, watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        Ok(Self { model: runtime::Model::read(path)? })
    }

    /// The model from its file's bytes, already checked, as a browser has
    /// them.
    pub fn from_bytes(bytes: &[u8], watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        Ok(Self { model: runtime::Model::read_bytes(bytes)? })
    }

    /// How near each point of `image` is, lighter nearer, stretched to use
    /// 0..1, at the image's own size.
    pub fn estimate(&self, image: &LinearImage, watch: Watch) -> Result<DepthMap, Error> {
        let (width, height) = prepare::depth_input_size(image.width, image.height, DEPTH_SHORT_SIDE);
        let input = model_input(image, width, height);
        reached(watch, Step::Loading)?;
        let mut nearness = self.model.run(input, width, height, watch)?;
        reached(watch, Step::Finishing)?;
        if nearness.len() != width * height {
            return Err(Error::Model(format!("expected {width} x {height} depths, got {}", nearness.len())));
        }
        // The model answers in units of its own, larger nearer.
        prepare::stretch(&mut nearness);
        let full = prepare::to_photo_size(&nearness, width, height, image.width, image.height);
        Ok(DepthMap::new(image.width, image.height, full)?)
    }
}

/// BiRefNet lite, read from its file and ready for photos.
#[cfg(feature = "run")]
pub struct Subject {
    model: runtime::Model,
}

#[cfg(feature = "run")]
impl Subject {
    /// Reads the model from `path`, a file already fetched and checked.
    pub fn load(path: &Path, watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        Ok(Self { model: runtime::Model::read(path)? })
    }

    /// The model from its file's bytes, already checked, as a browser has
    /// them.
    pub fn from_bytes(bytes: &[u8], watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        Ok(Self { model: runtime::Model::read_bytes(bytes)? })
    }

    /// How much of each point of `image` is its subject, from 0 to 1, at
    /// the image's own size. Soft where the model is unsure, as at fur and
    /// petals; nothing is cut here.
    pub fn find(&self, image: &LinearImage, watch: Watch) -> Result<SubjectMask, Error> {
        let side = SUBJECT_SIDE;
        let input = model_input(image, side, side);
        reached(watch, Step::Loading)?;
        let mut matte = self.model.run(input, side, side, watch)?;
        reached(watch, Step::Finishing)?;
        if matte.len() != side * side {
            return Err(Error::Model(format!("expected a {side} x {side} mask, got {} values", matte.len())));
        }
        // The model answers in logits.
        prepare::sigmoid(&mut matte);
        let full = prepare::to_photo_size(&matte, side, side, image.width, image.height);
        Ok(SubjectMask::new(image.width, image.height, full)?)
    }
}

/// The photo as the models read it: resized to `width` by `height` as an
/// 8-bit sRGB picture and normalised against their training photos,
/// channel by channel.
#[cfg(feature = "run")]
fn model_input(image: &LinearImage, width: usize, height: usize) -> Vec<f32> {
    let srgb = prepare::srgb_values(image);
    let seen = prepare::resize_8bit(&srgb, image.width, image.height, width, height);
    prepare::normalised_planes(&seen, IMAGENET_MEAN, IMAGENET_STD)
}

/// A depth map for `image` from the model file at `model`: loads the model,
/// runs it once and lets it go.
#[cfg(feature = "run")]
pub fn depth(image: &LinearImage, model: &Path, watch: Watch) -> Result<DepthMap, Error> {
    Depth::load(model, watch)?.estimate(image, watch)
}

/// A subject mask for `image` from the model file at `model`: loads the
/// model, runs it once and lets it go.
#[cfg(feature = "run")]
pub fn subject(image: &LinearImage, model: &Path, watch: Watch) -> Result<SubjectMask, Error> {
    Subject::load(model, watch)?.find(image, watch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "run")]
    fn loaded_models_can_be_handed_to_a_background_thread() {
        fn shareable<T: Send + Sync>() {}
        shareable::<Depth>();
        shareable::<Subject>();
        shareable::<Objects>();
        shareable::<Seen>();
    }

    #[test]
    fn pinned_files_are_fetched_from_their_revision() {
        assert_eq!(
            DEPTH.url(),
            "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/\
             4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model.onnx"
        );
        assert_eq!(
            OBJECT_DECODER.url(),
            "https://huggingface.co/Acly/MobileSAM/resolve/\
             0d3b403339b4674a82493d5e97964dd78089ddc8/sam_mask_decoder_multi.onnx"
        );
        let all = [&DEPTH, &SUBJECT, &OBJECT_ENCODER, &OBJECT_DECODER];
        for model in all {
            assert_eq!(model.revision.len(), 40);
            assert_eq!(model.sha256.len(), 64);
            assert!(model.url().contains(model.revision));
            // Each is kept under a name of its own, carrying its digest.
            assert!(model.file_name.contains(&model.sha256[..8]));
            assert_eq!(all.iter().filter(|m| m.file_name == model.file_name).count(), 1);
        }
    }
}

/// These run the real models, so they need the model files (about 260 MB,
/// fetched into the per-user cache on first use) and take a minute in a
/// release build:
///
/// ```sh
/// cargo test --release -p photogen-models -- --ignored --nocapture
/// ```
#[cfg(all(test, feature = "fetch", feature = "run"))]
mod with_models {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use super::*;

    fn model(file: &ModelFile) -> PathBuf {
        let dir = fetch::models_dir().unwrap();
        fetch::ensure(file, &dir, &unwatched).unwrap()
    }

    /// A grey field with a red disc in it, a third of its width across.
    fn disc(width: usize, height: usize) -> LinearImage {
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let (dx, dy) = (x as f32 - width as f32 / 2.0, y as f32 - height as f32 / 2.0);
                let inside = (dx * dx + dy * dy).sqrt() < width as f32 / 6.0;
                rgb.extend_from_slice(if inside { &[200, 30, 30] } else { &[120, 120, 120] });
            }
        }
        LinearImage::from_srgb8(width, height, &rgb)
    }

    #[test]
    #[ignore = "needs the depth model; see the module's note"]
    fn depth_fills_the_range_at_the_photos_size() {
        let image = disc(300, 200);
        let map = depth(&image, &model(&DEPTH), &unwatched).unwrap();
        assert_eq!((map.width, map.height), (300, 200));
        let low = map.nearness.iter().copied().fold(f32::INFINITY, f32::min);
        let high = map.nearness.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(low < 0.02 && high > 0.98, "{low} {high}");
    }

    #[test]
    #[ignore = "needs the subject model; see the module's note"]
    fn the_subject_is_the_disc_not_the_field() {
        let image = disc(300, 200);
        let subject = Subject::load(&model(&SUBJECT), &unwatched).unwrap();
        let started = Instant::now();
        let mask = subject.find(&image, &unwatched).unwrap();
        let first = started.elapsed();
        assert_eq!((mask.width, mask.height), (300, 200));
        assert!(mask.coverage[100 * 300 + 150] > 0.9);
        assert!(mask.coverage[5 * 300 + 5] < 0.1);
        // The second photo reuses the model as prepared for the first.
        let started = Instant::now();
        let again = subject.find(&image, &unwatched).unwrap();
        println!("subject: first photo {first:?} with preparing, next {:?}", started.elapsed());
        assert_eq!(again, mask);
    }

    #[test]
    #[ignore = "needs the click model; see the module's note"]
    fn a_click_on_the_disc_gives_the_disc() {
        let image = disc(300, 200);
        let objects = Objects::load(&model(&OBJECT_ENCODER), &model(&OBJECT_DECODER), &unwatched).unwrap();
        let started = Instant::now();
        let seen = objects.see(&image, &unwatched).unwrap();
        let encoder = started.elapsed();
        assert_eq!(seen.size(), (300, 200));
        let started = Instant::now();
        let answer = objects.answer(&seen, &[Click::on(0.5, 0.5)], &unwatched).unwrap();
        println!("objects: encoder {encoder:?} with preparing, one click {:?}", started.elapsed());
        assert_eq!(answer.guesses.len(), 4);
        let mask = answer.mask(answer.choose(Choice::Auto).unwrap());
        assert_eq!((mask.width, mask.height), (300, 200));
        assert!(mask.coverage[100 * 300 + 150] > 0.9);
        assert!(mask.coverage[5 * 300 + 5] < 0.1);
        // The disc, 100 pixels across, is 13% of the photo.
        let share = mask.coverage.iter().filter(|&&v| v > 0.5).count() as f32 / (300.0 * 200.0);
        assert!((0.12..0.14).contains(&share), "{share}");
        // A click beside it, with one on it saying "not this", does not give
        // the disc.
        let field = objects.answer(&seen, &[Click::on(0.1, 0.1), Click::not(0.5, 0.5)], &unwatched).unwrap();
        let mask = field.mask(field.choose(Choice::Auto).unwrap());
        assert!(mask.coverage[100 * 300 + 150] < 0.5);
        // A second photo of the same shape reuses the prepared encoder.
        let started = Instant::now();
        objects.see(&image, &unwatched).unwrap();
        println!("objects: encoder again {:?}", started.elapsed());
        // Seeing a part of the photo is seeing that part cut out.
        let rect = [50, 20, 250, 180];
        let within = objects.see_within(&image, rect, &unwatched).unwrap();
        assert_eq!(within.size(), (200, 160));
        let cut = objects.see(&image.crop(rect), &unwatched).unwrap();
        let click = [Click::on(0.5, 0.5)];
        let (a, b) = (objects.answer(&within, &click, &unwatched).unwrap(), objects.answer(&cut, &click, &unwatched).unwrap());
        assert_eq!(a, b);
        // Its preview covers the part, and the disc is about a fifth of it.
        let preview = a.preview(a.choose(Choice::Auto).unwrap());
        assert_eq!((preview.width, preview.height), (256, 205));
        let share = a.share(a.choose(Choice::Auto).unwrap());
        assert!((0.2..0.3).contains(&share), "{share}");
    }

    #[test]
    #[ignore = "needs the click model; see the module's note"]
    fn clicks_answered_in_turn_each_start_from_the_mask_before() {
        let image = disc(300, 200);
        let objects = Objects::load(&model(&OBJECT_ENCODER), &model(&OBJECT_DECODER), &unwatched).unwrap();
        let seen = objects.see(&image, &unwatched).unwrap();
        // On the disc and off it, eight clicks, a "not this" first.
        let clicks = [
            Click::not(0.1, 0.1),
            Click::on(0.5, 0.5),
            Click::not(0.9, 0.9),
            Click::on(0.45, 0.4),
            Click::not(0.1, 0.9),
            Click::on(0.55, 0.6),
            Click::not(0.9, 0.1),
            Click::on(0.5, 0.35),
        ];
        // One at a time by hand: the first question is the clicks up to
        // the first on the disc, and each later one starts from the mask
        // kept of the answer before.
        let mut by_hand = objects.answer(&seen, &clicks[..2], &unwatched).unwrap();
        for upto in 3..=clicks.len() {
            let kept = by_hand.choose(Choice::Auto).unwrap();
            let before = by_hand.guesses[kept].low.clone();
            by_hand = objects.answer_after(&seen, &clicks[..upto], Some(&before), &unwatched).unwrap();
        }
        let in_turn = objects.answer_in_turn(&seen, &clicks, &unwatched).unwrap();
        assert_eq!(in_turn, by_hand);
        // The mask to start from changes the answer, and it is still the
        // disc, 13% of the photo.
        let at_once = objects.answer(&seen, &clicks, &unwatched).unwrap();
        assert!(in_turn != at_once);
        let share = |answer: &Answer| {
            let mask = answer.mask(answer.choose(Choice::Auto).unwrap());
            mask.coverage.iter().filter(|&&v| v > 0.5).count() as f32 / (300.0 * 200.0)
        };
        let confidence = |answer: &Answer| answer.guesses[answer.choose(Choice::Auto).unwrap()].confidence;
        println!("in turn: {:.3} of the photo at confidence {:.2}; at once: {:.3} at {:.2}", share(&in_turn), confidence(&in_turn), share(&at_once), confidence(&at_once));
        assert!((0.12..0.14).contains(&share(&in_turn)), "{}", share(&in_turn));
        assert!(confidence(&in_turn) > 0.9, "{}", confidence(&in_turn));
        // A mask of the wrong size is refused, as is one with no click on
        // the object.
        assert!(objects.answer_after(&seen, &clicks[..2], Some(&[0.0; 16]), &unwatched).is_err());
        assert!(objects.answer_in_turn(&seen, &clicks[..1], &unwatched).is_err());
    }

    #[test]
    #[ignore = "needs the depth and click models; see the module's note"]
    fn models_read_from_their_bytes_answer_as_read_from_their_files() {
        // As a browser reads them, having kept the files itself.
        let image = disc(120, 80);
        let bytes = |file: &ModelFile| std::fs::read(model(file)).unwrap();
        let from_file = depth(&image, &model(&DEPTH), &unwatched).unwrap();
        assert_eq!(Depth::from_bytes(&bytes(&DEPTH), &unwatched).unwrap().estimate(&image, &unwatched).unwrap(), from_file);
        let read = Objects::load(&model(&OBJECT_ENCODER), &model(&OBJECT_DECODER), &unwatched).unwrap();
        let taken = Objects::from_bytes(&bytes(&OBJECT_ENCODER), &bytes(&OBJECT_DECODER), &unwatched).unwrap();
        let click = [Click::on(0.5, 0.5)];
        let answer = |objects: &Objects| objects.answer(&objects.see(&image, &unwatched).unwrap(), &click, &unwatched).unwrap();
        assert_eq!(answer(&taken), answer(&read));
        assert!(Depth::from_bytes(b"not a model", &unwatched).is_err());
    }

    #[test]
    #[ignore = "needs the depth model; see the module's note"]
    fn a_run_stops_part_way_when_asked() {
        let image = disc(100, 100);
        let steps = AtomicUsize::new(0);
        let watch = |step: Step| !matches!(step, Step::Running { .. }) || steps.fetch_add(1, Ordering::Relaxed) < 10;
        assert!(matches!(depth(&image, &model(&DEPTH), &watch), Err(Error::Stopped)));
        assert_eq!(steps.load(Ordering::Relaxed), 11);
    }
}
