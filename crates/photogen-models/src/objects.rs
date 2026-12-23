//! Choosing an object in a photo by clicking it, with MobileSAM: the photo
//! is seen once by the model's heavy half (the encoder), which gives a
//! [`Seen`] to keep, and each set of clicks is answered by its light half
//! (the decoder) with several guesses at what was meant, from a part to the
//! whole, each with the model's confidence.
//!
//! Clicks are answered in turn: the model is given the mask it answered
//! the clicks before with, and so corrects that mask with each new click,
//! as it was trained to. Asked about many clicks at once with no mask, it
//! is less and less sure and its mask breaks up (see
//! [`Objects::answer_in_turn`]).
//!
//! `tools/object_mask.py` was the first to run the model and remains the
//! reference for what it is fed and what is made of its answers. The model
//! file's own last step, enlarging the masks to the photo, cannot be run by
//! tract (its size comes from an input at run time), so the decoder is cut
//! before it and [`enlarge`] does the same here.

#[cfg(feature = "run")]
use std::path::Path;

#[cfg(feature = "run")]
use photogen_core::cutout::SubjectMask;
#[cfg(feature = "run")]
use photogen_core::raster::LinearImage;

use crate::prepare;
#[cfg(feature = "run")]
use crate::{Error, Step, Watch, reached, runtime};

/// The long side, in pixels, of the photo the encoder sees; the rest of its
/// 1024-pixel square is padding.
pub const SIDE: usize = 1024;

/// The side of the square masks the decoder answers with, which cover the
/// encoder's whole square, padding included.
pub const LOW_SIDE: usize = 256;

/// One click on the photo: where, as shares of its width and height from
/// the top left (0 to 1), and whether it says "this is the object" or "this
/// is not".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub x: f32,
    pub y: f32,
    pub object: bool,
}

impl Click {
    /// A click on the object.
    pub fn on(x: f32, y: f32) -> Self {
        Self { x, y, object: true }
    }

    /// A click on something that is not the object.
    pub fn not(x: f32, y: f32) -> Self {
        Self { x, y, object: false }
    }
}

/// Which of the model's guesses to keep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// The reference helper's rule (see [`auto_guess`]).
    #[default]
    Auto,
    /// This guess, counted from 0 in the order the model gives them.
    Guess(usize),
}

/// The guess kept by default, from the model's confidence in each and the
/// number of clicks (on and not on the object together). MobileSAM's first
/// guess is its single answer, made for several clicks; the others are
/// three sizes of what one click may mean. With one click the most
/// confident of those three is kept, which in the trial was what the click
/// meant in ten of twelve cases; with several, the single answer.
pub fn auto_guess(confidences: &[f32], clicks: usize) -> usize {
    if clicks > 1 || confidences.len() < 2 {
        return 0;
    }
    let mut best = 1;
    for (n, c) in confidences.iter().enumerate().skip(1) {
        if *c > confidences[best] {
            best = n;
        }
    }
    best
}

/// How many of `clicks` the model is first asked about, when they are
/// answered in turn: those up to the first on the object, which it needs,
/// with any "not this" made before it. None while no click is on the object.
pub fn first_question(clicks: &[Click]) -> Option<usize> {
    clicks.iter().position(|c| c.object).map(|first| first + 1)
}

/// The guess `choice` names, given the model's confidences and the number
/// of clicks, or None if it names one the model did not give.
pub fn chosen(choice: Choice, confidences: &[f32], clicks: usize) -> Option<usize> {
    match choice {
        Choice::Auto => Some(auto_guess(confidences, clicks)),
        Choice::Guess(n) => (n < confidences.len()).then_some(n),
    }
}

/// The size, width by height, of a `width` by `height` photo scaled so that
/// its long side is [`SIDE`], each side rounded half up as the model's own
/// code rounds it.
pub fn fitted_size(width: usize, height: usize) -> (usize, usize) {
    // In 32 bits, as the decoder file works out the same size.
    let scale = SIDE as f32 / width.max(height) as f32;
    let side = |s: usize| ((s as f32 * scale + 0.5).floor() as usize).clamp(1, SIDE);
    (side(width), side(height))
}

/// The clicks as the decoder reads them, for a photo seen at `fitted`
/// (width, height): each point in the encoder's pixels, labelled 1 on the
/// object and 0 off it, then the point the model expects in place of a box,
/// at the origin with label -1. Returns the points as (x, y) pairs and the
/// labels.
pub fn model_points(clicks: &[Click], fitted: (usize, usize)) -> (Vec<f32>, Vec<f32>) {
    let mut points = Vec::with_capacity(2 * clicks.len() + 2);
    let mut labels = Vec::with_capacity(clicks.len() + 1);
    for click in clicks {
        points.push(click.x.clamp(0.0, 1.0) * fitted.0 as f32);
        points.push(click.y.clamp(0.0, 1.0) * fitted.1 as f32);
        labels.push(if click.object { 1.0 } else { 0.0 });
    }
    points.extend([0.0, 0.0]);
    labels.push(-1.0);
    (points, labels)
}

/// Resamples a `width` by `height` map to `to_width` by `to_height` by
/// linear interpolation between the nearest samples, pixel centres aligned
/// and edges held, with no averaging when shrinking: what the decoder file's
/// own `Resize` steps do.
pub fn linear(values: &[f32], width: usize, height: usize, to_width: usize, to_height: usize) -> Vec<f32> {
    assert_eq!(values.len(), width * height, "buffer does not match dimensions");
    assert!(to_width > 0 && to_height > 0, "target size must be non-zero");
    // For each output position, the two sources it lies between and the
    // weight of the second.
    let taps = |from: usize, to: usize| -> Vec<(usize, usize, f32)> {
        let scale = to as f32 / from as f32;
        (0..to)
            .map(|i| {
                let x = ((i as f32 + 0.5) / scale - 0.5).clamp(0.0, (from - 1) as f32);
                let first = x as usize;
                (first, (first + 1).min(from - 1), x - first as f32)
            })
            .collect()
    };
    let across = taps(width, to_width);
    let mut wide = vec![0.0; height * to_width];
    for y in 0..height {
        let row = &values[y * width..(y + 1) * width];
        for (x, &(a, b, t)) in across.iter().enumerate() {
            wide[y * to_width + x] = row[a] * (1.0 - t) + row[b] * t;
        }
    }
    let down = taps(height, to_height);
    let mut out = vec![0.0; to_width * to_height];
    for (y, &(a, b, t)) in down.iter().enumerate() {
        let (top, bottom) = (&wide[a * to_width..(a + 1) * to_width], &wide[b * to_width..(b + 1) * to_width]);
        for (x, d) in out[y * to_width..(y + 1) * to_width].iter_mut().enumerate() {
            *d = top[x] * (1.0 - t) + bottom[x] * t;
        }
    }
    out
}

/// One of the decoder's [`LOW_SIDE`]-square masks, in logits, brought to a
/// `width` by `height` photo as the model file itself would: enlarged to
/// the encoder's square, the padding cut off, and resized to the photo.
pub fn enlarge(low: &[f32], width: usize, height: usize) -> Vec<f32> {
    let square = linear(low, LOW_SIDE, LOW_SIDE, SIDE, SIDE);
    let (fit_width, fit_height) = fitted_size(width, height);
    let mut cropped = Vec::with_capacity(fit_width * fit_height);
    for row in square.as_chunks::<SIDE>().0.iter().take(fit_height) {
        cropped.extend_from_slice(&row[..fit_width]);
    }
    linear(&cropped, fit_width, fit_height, width, height)
}

/// The number of threads the click model runs on: half the processors the
/// system offers, which on a desktop with two threads to a core is one a
/// core. More is slower for this model, by the trial on an 8-core machine.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1))
}

/// MobileSAM's two halves, read from their files and ready for photos.
#[cfg(feature = "run")]
pub struct Objects {
    encoder: runtime::Model,
    decoder: runtime::Model,
}

/// A photo as the encoder saw it: what the decoder needs to answer clicks
/// on it. About 4 MB; keep it while the user clicks on that photo.
#[cfg(feature = "run")]
pub struct Seen {
    embedding: Vec<f32>,
    width: usize,
    height: usize,
}

#[cfg(feature = "run")]
impl Seen {
    /// The size, width by height, of the photo, or the part of it, seen.
    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
}

/// One of the model's guesses at what the clicks meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    /// The model's own estimate of how well the mask fits the object, about
    /// 0 to 1.
    pub confidence: f32,
    /// The mask in logits, [`LOW_SIDE`] square over the encoder's square
    /// (see [`enlarge`]).
    pub low: Vec<f32>,
}

/// The decoder's answer to a set of clicks on one photo.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// Every guess, in the model's order: the single answer for several
    /// clicks first, then three sizes of what one click may mean.
    pub guesses: Vec<Guess>,
    /// How many clicks were answered, on and not on the object.
    pub clicks: usize,
    #[cfg_attr(not(feature = "run"), allow(dead_code))]
    width: usize,
    #[cfg_attr(not(feature = "run"), allow(dead_code))]
    height: usize,
}

/// A guess's mask at the decoder's own resolution, over the photo only:
/// small enough to draw over the photo as a tint after every click, where
/// enlarging it to the photo would take longer than the click itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub width: usize,
    pub height: usize,
    /// How much of each cell is the object, 0 to 1, row by row; each cell
    /// covers `SIDE / LOW_SIDE` of the encoder's pixels each way.
    pub shares: Vec<f32>,
}

impl Answer {
    /// An answer as the decoder would give it, for a photo `width` by
    /// `height`: for a front end's tests, which have no model to ask.
    pub fn new(guesses: Vec<Guess>, clicks: usize, width: usize, height: usize) -> Self {
        Self { guesses, clicks, width, height }
    }

    /// The size, width by height, of the photo the clicks were on.
    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// The guess `choice` names, or None if the model gave no such guess.
    pub fn choose(&self, choice: Choice) -> Option<usize> {
        let confidences: Vec<f32> = self.guesses.iter().map(|g| g.confidence).collect();
        chosen(choice, &confidences, self.clicks)
    }

    /// Guess `n`'s mask as the decoder gave it, cut to the cells that lie
    /// over the photo (the encoder's padding left off) and made shares.
    /// The photo's right and bottom edges may fall within the last cells.
    pub fn preview(&self, n: usize) -> Preview {
        let (fit_width, fit_height) = fitted_size(self.width, self.height);
        let cell = SIDE / LOW_SIDE;
        let (width, height) = (fit_width.div_ceil(cell), fit_height.div_ceil(cell));
        let low = &self.guesses[n].low;
        let mut shares = Vec::with_capacity(width * height);
        for row in low.as_chunks::<LOW_SIDE>().0.iter().take(height) {
            shares.extend_from_slice(&row[..width]);
        }
        prepare::sigmoid(&mut shares);
        Preview { width, height, shares }
    }

    /// About how much of the photo guess `n` covers, 0 to 1: the share of
    /// its preview's cells that are more the object than not.
    pub fn share(&self, n: usize) -> f32 {
        let preview = self.preview(n);
        preview.shares.iter().filter(|&&s| s > 0.5).count() as f32 / preview.shares.len().max(1) as f32
    }

    /// Guess `n`'s mask at the photo's size: how much of each pixel is the
    /// object, from 0 to 1, soft where the model is unsure. Nothing is cut.
    #[cfg(feature = "run")]
    pub fn mask(&self, n: usize) -> SubjectMask {
        let mut logits = enlarge(&self.guesses[n].low, self.width, self.height);
        prepare::sigmoid(&mut logits);
        SubjectMask::new(self.width, self.height, logits).expect("a sigmoid stays within 0..1")
    }
}

#[cfg(feature = "run")]
impl Objects {
    /// Reads both halves from their files, already fetched and checked, to
    /// run on [`threads`] threads.
    pub fn load(encoder: &Path, decoder: &Path, watch: Watch) -> Result<Self, Error> {
        Self::load_with_threads(encoder, decoder, threads(), watch)
    }

    /// [`Objects::load`] on a chosen number of threads.
    pub fn load_with_threads(encoder: &Path, decoder: &Path, threads: usize, watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        // One prepared size for the encoder (photos of one shape share it),
        // several for the decoder, one for each number of clicks.
        let encoder = runtime::Model::read_with(encoder, &[], threads, 1)?;
        reached(watch, Step::Loading)?;
        let decoder = runtime::Model::read_with(decoder, &["iou_predictions", "low_res_masks"], threads, 8)?;
        Ok(Self { encoder, decoder })
    }

    /// Both halves from their files' bytes, already checked, as a browser
    /// has them, to run on [`threads`] threads.
    pub fn from_bytes(encoder: &[u8], decoder: &[u8], watch: Watch) -> Result<Self, Error> {
        reached(watch, Step::Loading)?;
        let encoder = runtime::Model::from_bytes(encoder, &[], threads(), 1)?;
        reached(watch, Step::Loading)?;
        let decoder = runtime::Model::from_bytes(decoder, &["iou_predictions", "low_res_masks"], threads(), 8)?;
        Ok(Self { encoder, decoder })
    }

    /// Runs the encoder on `image`: the slow half, once a photo.
    pub fn see(&self, image: &LinearImage, watch: Watch) -> Result<Seen, Error> {
        self.see_within(image, [0, 0, image.width, image.height], watch)
    }

    /// Runs the encoder on the pixels `rect` (left, top, right, bottom) of
    /// `image`, as [`Objects::see`] would on that part cut out; clicks are
    /// then placed on that part.
    pub fn see_within(&self, image: &LinearImage, rect: [usize; 4], watch: Watch) -> Result<Seen, Error> {
        let [left, top, right, bottom] = rect;
        if !(left < right && top < bottom && right <= image.width && bottom <= image.height) {
            return Err(Error::Model(format!("{rect:?} is not a part of a {} x {} photo", image.width, image.height)));
        }
        let (part_width, part_height) = (right - left, bottom - top);
        let (width, height) = fitted_size(part_width, part_height);
        let small = prepare::srgb_8bit_shrunk(image, rect, width, height, prepare::Filter::Bilinear);
        // The encoder normalises and pads inside; it takes 0..255 values,
        // row by row, three to a pixel.
        let input = small.iter().map(|v| (v * 255.0).round()).collect();
        reached(watch, Step::Loading)?;
        let mut outputs =
            self.encoder.run_all(vec![runtime::Values { shape: vec![height, width, 3], values: input }], watch)?;
        let embedding = outputs.pop().ok_or_else(|| Error::Model("the encoder gave no output".into()))?;
        if embedding.values.len() != 256 * 64 * 64 {
            return Err(Error::Model(format!("expected a 256 x 64 x 64 embedding, got {:?}", embedding.shape)));
        }
        Ok(Seen { embedding: embedding.values, width: part_width, height: part_height })
    }

    /// Runs the decoder on `clicks` on a photo already seen, all at once
    /// and with no mask to start from: the quick half, once a set of
    /// clicks. At least one click must be on the object.
    pub fn answer(&self, seen: &Seen, clicks: &[Click], watch: Watch) -> Result<Answer, Error> {
        self.answer_after(seen, clicks, None, watch)
    }

    /// Answers `clicks` one after another, as a person makes them: first
    /// those up to the first on the object ([`first_question`]), then each
    /// later click together with the mask kept from the answer before it
    /// (the guess [`auto_guess`] names), which the model then corrects.
    /// Returns the answer to the last.
    pub fn answer_in_turn(&self, seen: &Seen, clicks: &[Click], watch: Watch) -> Result<Answer, Error> {
        let Some(first) = first_question(clicks) else {
            return Err(Error::Model("at least one click must be on the object".into()));
        };
        let mut answer = self.answer(seen, &clicks[..first], watch)?;
        for upto in first + 1..=clicks.len() {
            let kept = answer.choose(Choice::Auto).unwrap_or(0);
            answer = self.answer_after(seen, &clicks[..upto], Some(&answer.guesses[kept].low), watch)?;
        }
        Ok(answer)
    }

    /// [`Objects::answer`] with a mask for the model to start from:
    /// `before`, one guess's `low` mask from its answer to the clicks made
    /// so far, [`LOW_SIDE`] square in logits.
    pub fn answer_after(&self, seen: &Seen, clicks: &[Click], before: Option<&[f32]>, watch: Watch) -> Result<Answer, Error> {
        if !clicks.iter().any(|c| c.object) {
            return Err(Error::Model("at least one click must be on the object".into()));
        }
        if before.is_some_and(|mask| mask.len() != LOW_SIDE * LOW_SIDE) {
            return Err(Error::Model(format!("the mask to start from must be {LOW_SIDE} x {LOW_SIDE}")));
        }
        let (points, labels) = model_points(clicks, fitted_size(seen.width, seen.height));
        let count = labels.len();
        let inputs = vec![
            runtime::Values { shape: vec![1, 256, 64, 64], values: seen.embedding.clone() },
            runtime::Values { shape: vec![1, count, 2], values: points },
            runtime::Values { shape: vec![1, count], values: labels },
            runtime::Values { shape: vec![1, 1, LOW_SIDE, LOW_SIDE], values: before.map_or_else(|| vec![0.0; LOW_SIDE * LOW_SIDE], <[f32]>::to_vec) },
            runtime::Values { shape: vec![1], values: vec![if before.is_some() { 1.0 } else { 0.0 }] },
            // Read only by the enlarging step cut off the file; given all
            // the same, since the file still declares it.
            runtime::Values { shape: vec![2], values: vec![seen.height as f32, seen.width as f32] },
        ];
        // The decoder is prepared once for each number of clicks.
        reached(watch, Step::Loading)?;
        let outputs = self.decoder.run_all(inputs, watch)?;
        reached(watch, Step::Finishing)?;
        let [confidences, masks] = &outputs[..] else {
            return Err(Error::Model(format!("expected two outputs from the decoder, got {}", outputs.len())));
        };
        let side = LOW_SIDE * LOW_SIDE;
        if masks.values.len() != confidences.values.len() * side {
            return Err(Error::Model(format!(
                "expected {} masks of {LOW_SIDE} x {LOW_SIDE}, got shape {:?}",
                confidences.values.len(),
                masks.shape
            )));
        }
        let guesses = confidences
            .values
            .iter()
            .zip(masks.values.chunks_exact(side))
            .map(|(&confidence, low)| Guess { confidence, low: low.to_vec() })
            .collect();
        Ok(Answer { guesses, clicks: clicks.len(), width: seen.width, height: seen.height })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn photos_are_fitted_to_the_long_side_rounding_half_up() {
        // The frog: 3480 * 1024 / 5221 = 682.54.
        assert_eq!(fitted_size(5221, 3480), (1024, 683));
        // The flower stands upright.
        assert_eq!(fitted_size(3191, 5184), (630, 1024));
        assert_eq!(fitted_size(1920, 1280), (1024, 683));
        // 1024 * 3 / 2048 = 1.5 exactly: half up, not to the even 2.
        assert_eq!(fitted_size(2048, 3), (1024, 2));
        assert_eq!(fitted_size(500, 500), (1024, 1024));
        // A sliver keeps a pixel.
        assert_eq!(fitted_size(100_000, 10), (1024, 1));
    }

    #[test]
    fn clicks_become_the_encoders_pixels_with_a_padding_point() {
        let (points, labels) = model_points(&[Click::on(0.5, 0.25), Click::not(1.0, 1.0)], (1024, 683));
        assert_eq!(points, vec![512.0, 170.75, 1024.0, 683.0, 0.0, 0.0]);
        assert_eq!(labels, vec![1.0, 0.0, -1.0]);
        // Points off the photo are brought back onto it.
        let (points, _) = model_points(&[Click::on(-0.2, 1.5)], (630, 1024));
        assert_eq!(&points[..2], &[0.0, 1024.0]);
    }

    #[test]
    fn the_first_question_is_the_clicks_up_to_the_first_on_the_object() {
        assert_eq!(first_question(&[]), None);
        assert_eq!(first_question(&[Click::not(0.1, 0.1), Click::not(0.2, 0.2)]), None);
        assert_eq!(first_question(&[Click::on(0.5, 0.5), Click::not(0.1, 0.1), Click::on(0.6, 0.5)]), Some(1));
        assert_eq!(first_question(&[Click::not(0.1, 0.1), Click::not(0.2, 0.2), Click::on(0.5, 0.5), Click::on(0.6, 0.5)]), Some(3));
    }

    #[test]
    fn linear_resizing_matches_half_pixel_interpolation() {
        // Doubling 0, 1: output centres at 0.25, 0.75, 1.25, 1.75 of the
        // source fall at -0.25 (held to 0), 0.25, 0.75 and 1.25 (held to 1).
        let out = linear(&[0.0, 1.0], 2, 1, 4, 1);
        assert_eq!(out, vec![0.0, 0.25, 0.75, 1.0]);
        // Shrinking picks between neighbours without averaging further:
        // 4 to 2 puts the centres at 0.5 and 2.5 of the source.
        let out = linear(&[0.0, 1.0, 2.0, 3.0], 4, 1, 2, 1);
        assert_eq!(out, vec![0.5, 2.5]);
        // Down the photo as across it.
        let out = linear(&[0.0, 1.0], 1, 2, 1, 4);
        assert_eq!(out, vec![0.0, 0.25, 0.75, 1.0]);
    }

    #[test]
    fn a_low_mask_is_enlarged_to_a_photo_that_is_not_square_without_its_padding() {
        // A photo twice as wide as high fills the top half of the encoder's
        // square; the bottom half is padding. Mark the photo's part of the
        // low mask 1 and the padding -1.
        let mut low = vec![-1.0; LOW_SIDE * LOW_SIDE];
        for v in &mut low[..LOW_SIDE * LOW_SIDE / 2] {
            *v = 1.0;
        }
        let full = enlarge(&low, 300, 150);
        assert_eq!(full.len(), 300 * 150);
        // Nothing of the padding reaches the photo but the last row, which
        // lies against it and takes some of it, as in the model file.
        assert!(full[..300 * 149].iter().all(|&v| close(v, 1.0)));
        assert!(full[300 * 149..].iter().all(|&v| v < 1.0 && v > -1.0));

        // A mark in the low mask's top left corner lands in the photo's top
        // left, and one at the photo's right edge on its right edge.
        let mut low = vec![0.0; LOW_SIDE * LOW_SIDE];
        low[0] = 10.0;
        low[LOW_SIDE * 10 + LOW_SIDE - 1] = 10.0;
        let full = enlarge(&low, 600, 300);
        assert!(full[0] > 5.0);
        assert!(full[300 * 600 - 1] < 1e-6);
        let right_edge = (0..300).map(|y| full[y * 600 + 599]).fold(0.0, f32::max);
        assert!(right_edge > 5.0, "{right_edge}");
        let near = (0..300).map(|y| full[y * 600 + 590]).fold(0.0, f32::max);
        assert!(near < right_edge);
    }

    #[test]
    fn one_click_keeps_the_most_confident_size_and_several_the_single_answer() {
        let confidences = [0.99, 0.70, 0.95, 0.80];
        assert_eq!(auto_guess(&confidences, 1), 2);
        // The single answer is not among one click's choices, however sure.
        assert_eq!(auto_guess(&[0.99, 0.5, 0.6, 0.7], 1), 3);
        assert_eq!(auto_guess(&confidences, 2), 0);
        // Ties keep the earlier.
        assert_eq!(auto_guess(&[0.0, 0.8, 0.8, 0.1], 1), 1);
        assert_eq!(chosen(Choice::Auto, &confidences, 1), Some(2));
        assert_eq!(chosen(Choice::Guess(3), &confidences, 2), Some(3));
        assert_eq!(chosen(Choice::Guess(4), &confidences, 1), None);
        let answer = Answer {
            guesses: confidences.iter().map(|&confidence| Guess { confidence, low: Vec::new() }).collect(),
            clicks: 1,
            width: 1,
            height: 1,
        };
        assert_eq!(answer.choose(Choice::Auto), Some(2));
    }

    #[test]
    fn a_preview_is_the_low_mask_over_the_photo_and_gives_its_share() {
        // A photo twice as wide as high: fitted 1024 x 512, so the low mask's
        // top 128 rows lie over it. The left quarter of it is the object.
        let mut low = vec![-20.0; LOW_SIDE * LOW_SIDE];
        for (y, row) in low.as_chunks_mut::<LOW_SIDE>().0.iter_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                // The padding's rows are marked as the object too; they
                // must not count.
                if x < 64 || y >= 128 {
                    *v = 20.0;
                }
            }
        }
        let answer = Answer::new(vec![Guess { confidence: 0.9, low }], 1, 600, 300);
        assert_eq!(answer.size(), (600, 300));
        let preview = answer.preview(0);
        assert_eq!((preview.width, preview.height, preview.shares.len()), (256, 128, 256 * 128));
        assert!(preview.shares[0] > 0.99 && preview.shares[100] < 0.01);
        assert!((answer.share(0) - 0.25).abs() < 1e-6, "{}", answer.share(0));

        // An odd fitted size takes the cell its last pixels fall in: the
        // frog's 683 rows reach into row 171 of the low mask.
        let answer = Answer::new(vec![Guess { confidence: 0.5, low: vec![0.0; LOW_SIDE * LOW_SIDE] }], 1, 5221, 3480);
        let preview = answer.preview(0);
        assert_eq!((preview.width, preview.height), (256, 171));
        assert!(preview.shares.iter().all(|&s| (s - 0.5).abs() < 1e-6));
    }
}
