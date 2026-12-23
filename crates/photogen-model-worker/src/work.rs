//! The model worker's work, apart from the browser: the models it has
//! read, the image it holds, the photo seen for picking, and each run made
//! exactly as the desktop makes it (the same crop, the same placing back,
//! maps rounded as their PNGs store them), so that a map made in a browser
//! plans the print the desktop's does. It is tested on the desktop.

use photogen_core::raster::LinearImage;
use photogen_models::{Click, Depth, Objects, Seen, Subject, Watch, place};

use crate::crossing::{AnswerData, Map, UseData};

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

/// A photo seen for picking: under which picking, within which crop of the
/// image held, and the encoder's sight of it.
struct Sight {
    ticket: u64,
    crop: Option<[f64; 4]>,
    seen: Seen,
}

/// What the worker holds between requests. The models stay read until the
/// page ends the worker; the photo seen, until another image or crop is.
#[derive(Default)]
pub struct Models {
    depth: Option<Depth>,
    subject: Option<Subject>,
    objects: Option<Objects>,
    image: Option<LinearImage>,
    sight: Option<Sight>,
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

    /// Whether the image held was seen within `crop` already; if so it is
    /// now seen for the picking `ticket`, with nothing run.
    pub fn seen_already(&mut self, ticket: u64, crop: Option<[f64; 4]>) -> bool {
        match self.sight.as_mut().filter(|s| s.crop == crop) {
            Some(sight) => {
                sight.ticket = ticket;
                true
            }
            None => false,
        }
    }

    /// Sees the image within `crop` for the picking `ticket`.
    pub fn see(&mut self, ticket: u64, crop: Option<[f64; 4]>, watch: Watch) -> Result<(), String> {
        // A photo no longer to be clicked on is let go before the next is seen.
        self.sight = None;
        let model = self.objects.as_ref().ok_or("the click model is not loaded")?;
        let image = self.image.as_ref().ok_or("the model worker holds no image")?;
        let rect = place::subject_rect(image, crop)?;
        let seen = model.see_within(image, rect.unwrap_or([0, 0, image.width, image.height]), watch).map_err(said)?;
        self.sight = Some(Sight { ticket, crop, seen });
        Ok(())
    }

    /// The answer to `clicks`, shares of the part seen, on the photo seen
    /// for the picking `ticket`, starting from the mask `before` if there
    /// is one.
    pub fn answer(&self, ticket: u64, clicks: &[Click], before: Option<&[f32]>) -> Result<AnswerData, String> {
        let model = self.objects.as_ref().ok_or("the click model is not loaded")?;
        let sight = self.sight.as_ref().filter(|s| s.ticket == ticket).ok_or("the photo is no longer seen; pick again")?;
        let answer = model.answer_after(&sight.seen, clicks, before, &photogen_models::unwatched).map_err(said)?;
        Ok(AnswerData::of(&answer))
    }
}

/// The guess the page asks for at the whole image's size, placed back from
/// the crop it was picked within, as its PNG would read: what the desktop's
/// "Use" makes.
pub fn picked(asked: UseData) -> Result<Map, String> {
    let answer = asked.answer.into_answer();
    if asked.guess >= answer.guesses.len() {
        return Err(format!("there is no guess {}", asked.guess));
    }
    let mask = place::picked(&answer, asked.guess, asked.rect, asked.width, asked.height);
    Ok(Map::of_mask(&photogen_io::mask_as_saved(&mask)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use photogen_models::{Answer, Guess};

    fn image() -> LinearImage {
        LinearImage { width: 8, height: 6, pixels: vec![[0.5; 3]; 48] }
    }

    #[test]
    fn runs_without_their_model_say_so() {
        let mut models = Models::default();
        assert_eq!(models.depth(&photogen_models::unwatched), Err("the depth model is not loaded".into()));
        models.hold(image());
        assert!(models.see(1, None, &photogen_models::unwatched).unwrap_err().contains("not loaded"));
        assert!(!models.seen_already(1, None));
        assert!(models.answer(1, &[], None).is_err());
        assert!(!models.loaded(Model::Objects));
        assert!(models.load(Model::Objects, &[b"one"], &photogen_models::unwatched).unwrap_err().contains("1 files"));
        assert_eq!(Model::named("objects"), Some(Model::Objects));
        assert_eq!(Model::named("eyes"), None);
    }

    #[test]
    fn a_guess_used_in_the_browser_is_the_mask_the_desktop_makes() {
        let (width, height) = (40, 30);
        let side = photogen_models::objects::LOW_SIDE;
        // A guess sure of the left half of the part seen.
        let low: Vec<f32> = (0..side * side).map(|i| if i % side < side / 2 { 8.0 } else { -8.0 }).collect();
        let answer = Answer::new(vec![Guess { confidence: 0.9, low }], 1, 20, 10);
        let rect = Some([10, 5, 30, 15]);
        let asked = UseData { answer: AnswerData::of(&answer), guess: 0, rect, width, height };
        let map = picked(asked.clone()).unwrap();
        let desktop = photogen_io::mask_as_saved(&place::picked(&answer, 0, rect, width, height));
        assert_eq!(map.into_mask().unwrap(), desktop);
        assert!(desktop.coverage[10 * width + 12] > 0.9 && desktop.coverage[10 * width + 28] < 0.1);
        assert_eq!(desktop.coverage[2 * width + 12], 0.0, "nothing is kept outside the crop");
        assert!(picked(UseData { guess: 3, ..asked }).is_err());
    }
}
