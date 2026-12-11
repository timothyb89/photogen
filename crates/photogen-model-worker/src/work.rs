//! The model worker's work, apart from the browser: the models it has
//! read, the image it holds, the photo seen for picking and the answers
//! given since, and each run made exactly as the desktop makes it (the
//! same crop, the same placing back, maps rounded as their PNGs store
//! them), so that a map made in a browser plans the print the desktop's
//! does. It is tested on the desktop.

use photogen_core::raster::LinearImage;
use photogen_models::{Answer, Click, Depth, Objects, Seen, Subject, Watch, place};

use crate::crossing::{AnswerData, Map};

/// The answers kept for "Use": the latest few, as the page uses only the
/// one it shows.
const ANSWERS_KEPT: usize = 4;

/// Which model a run needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Depth,
    Subject,
    Objects,
}

impl Model {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "depth" => Some(Self::Depth),
            "subject" => Some(Self::Subject),
            "objects" => Some(Self::Objects),
            _ => None,
        }
    }
}

/// A photo seen for picking: under which picking, within which pixels of
/// the image, and the encoder's sight of it.
struct Sight {
    ticket: u64,
    rect: Option<[usize; 4]>,
    seen: Seen,
}

#[derive(Default)]
pub struct Models {
    depth: Option<Depth>,
    subject: Option<Subject>,
    objects: Option<Objects>,
    image: Option<LinearImage>,
    sight: Option<Sight>,
    answers: Vec<(u64, u64, Answer)>,
}

fn said(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Models {
    /// Holds `image` for the runs that follow, letting go of what was seen
    /// of the last one.
    pub fn hold(&mut self, image: LinearImage) {
        self.image = Some(image);
        self.sight = None;
        self.answers.clear();
    }

    pub fn loaded(&self, model: Model) -> bool {
        match model {
            Model::Depth => self.depth.is_some(),
            Model::Subject => self.subject.is_some(),
            Model::Objects => self.objects.is_some(),
        }
    }

    /// Reads `model` from its files' bytes, already checked: one file, or
    /// the encoder's and the decoder's for the click model.
    pub fn load(&mut self, model: Model, files: &[&[u8]], watch: Watch) -> Result<(), String> {
        match (model, files) {
            (Model::Depth, [file]) => self.depth = Some(Depth::from_bytes(file, watch).map_err(said)?),
            (Model::Subject, [file]) => self.subject = Some(Subject::from_bytes(file, watch).map_err(said)?),
            (Model::Objects, [encoder, decoder]) => {
                self.objects = Some(Objects::from_bytes(encoder, decoder, watch).map_err(said)?);
            }
            _ => return Err(format!("{model:?} was given {} files", files.len())),
        }
        Ok(())
    }

    fn image(&self) -> Result<&LinearImage, String> {
        self.image.as_ref().ok_or_else(|| "the model worker holds no image".to_string())
    }

    /// The image's depth map, as its PNG would read.
    pub fn depth(&self, watch: Watch) -> Result<Map, String> {
        let model = self.depth.as_ref().ok_or("the depth model is not loaded")?;
        let map = model.estimate(self.image()?, watch).map_err(said)?;
        Ok(Map::of_depth(&photogen_io::depth_as_saved(&map)))
    }

    /// The subject found within `crop` and placed back in the whole image,
    /// as its PNG would read.
    pub fn subject(&self, crop: Option<[f64; 4]>, watch: Watch) -> Result<Map, String> {
        let model = self.subject.as_ref().ok_or("the subject model is not loaded")?;
        let image = self.image()?;
        let mask = match place::subject_rect(image, crop)? {
            Some(rect) => place::placed(&model.find(&image.crop(rect), watch).map_err(said)?, rect, image.width, image.height),
            None => model.find(image, watch).map_err(said)?,
        };
        Ok(Map::of_mask(&photogen_io::mask_as_saved(&mask)))
    }

    /// Sees the image within `crop` for the picking `ticket`.
    pub fn see(&mut self, ticket: u64, crop: Option<[f64; 4]>, watch: Watch) -> Result<(), String> {
        let model = self.objects.as_ref().ok_or("the click model is not loaded")?;
        let image = self.image.as_ref().ok_or("the model worker holds no image")?;
        let rect = place::subject_rect(image, crop)?;
        let seen = model.see_within(image, rect.unwrap_or([0, 0, image.width, image.height]), watch).map_err(said)?;
        self.sight = Some(Sight { ticket, rect, seen });
        self.answers.clear();
        Ok(())
    }

    /// The answer to `clicks`, shares of the part seen, on the photo seen
    /// for the picking `ticket`; kept as `request` for "Use".
    pub fn answer(&mut self, ticket: u64, request: u64, clicks: &[Click]) -> Result<AnswerData, String> {
        let model = self.objects.as_ref().ok_or("the click model is not loaded")?;
        let sight = self.sight.as_ref().filter(|s| s.ticket == ticket).ok_or("the photo is no longer seen; pick again")?;
        let answer = model.answer(&sight.seen, clicks, &photogen_models::unwatched).map_err(said)?;
        let data = AnswerData::of(&answer);
        self.answers.push((ticket, request, answer));
        let excess = self.answers.len().saturating_sub(ANSWERS_KEPT);
        self.answers.drain(..excess);
        Ok(data)
    }

    /// Guess `guess` of the answer to `request` at the whole image's size,
    /// placed back from the crop it was picked within, as its PNG would
    /// read.
    pub fn picked(&self, ticket: u64, request: u64, guess: usize) -> Result<Map, String> {
        let image = self.image()?;
        let sight = self.sight.as_ref().filter(|s| s.ticket == ticket).ok_or("the photo is no longer seen; pick again")?;
        let (_, _, answer) =
            self.answers.iter().find(|(t, r, _)| *t == ticket && *r == request).ok_or("that answer is no longer held; click again")?;
        if guess >= answer.guesses.len() {
            return Err(format!("there is no guess {guess}"));
        }
        let part = answer.mask(guess);
        let mask = match sight.rect {
            Some(rect) => place::placed(&part, rect, image.width, image.height),
            None => part,
        };
        Ok(Map::of_mask(&photogen_io::mask_as_saved(&mask)))
    }
}
