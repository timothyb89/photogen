//! What the model worker tells the page, as plain data the page decodes:
//! where a run has got to, and the maps, sights and answers it made.
//! Nothing here runs a model, so the page reads these without the models'
//! runtime in its program.

use photogen_core::cutout::SubjectMask;
use photogen_core::texture::DepthMap;
use photogen_models::{Answer, Guess, Step};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The bytes of `value`, compactly (postcard).
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    postcard::to_allocvec(value).expect("plain data always encodes")
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    postcard::from_bytes(bytes).map_err(|e| format!("a message from the model worker was garbled: {e}"))
}

/// The threads the models run on in a page, from the logical processors
/// the browser reports: half of them, as most desktops have two to a core
/// and the models gain nothing from the second, and no more than
/// [`MOST_THREADS`], past which they gained nothing measured and the tab
/// would take the whole machine.
pub fn threads_for(logical: usize) -> usize {
    (logical / 2).clamp(1, MOST_THREADS)
}

/// The most threads a page's models are given.
pub const MOST_THREADS: usize = 8;

/// A map the size of the whole image: a depth map's nearness or a mask's
/// coverage, row by row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Map {
    pub fn of_depth(map: &DepthMap) -> Self {
        Self { width: map.width, height: map.height, values: map.nearness.clone() }
    }

    pub fn of_mask(mask: &SubjectMask) -> Self {
        Self { width: mask.width, height: mask.height, values: mask.coverage.clone() }
    }

    pub fn into_depth(self) -> Result<DepthMap, String> {
        DepthMap::new(self.width, self.height, self.values).map_err(|e| e.to_string())
    }

    pub fn into_mask(self) -> Result<SubjectMask, String> {
        SubjectMask::new(self.width, self.height, self.values).map_err(|e| e.to_string())
    }
}

/// A model's [`Step`], as it crosses to the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepData {
    Checking,
    Fetching { done: u64, total: u64 },
    Loading,
    Running { done: usize, total: usize },
    Finishing,
}

impl From<Step> for StepData {
    fn from(step: Step) -> Self {
        match step {
            Step::Checking => Self::Checking,
            Step::Fetching { done, total } => Self::Fetching { done, total },
            Step::Loading => Self::Loading,
            Step::Running { done, total } => Self::Running { done, total },
            Step::Finishing => Self::Finishing,
        }
    }
}

impl From<StepData> for Step {
    fn from(step: StepData) -> Self {
        match step {
            StepData::Checking => Self::Checking,
            StepData::Fetching { done, total } => Self::Fetching { done, total },
            StepData::Loading => Self::Loading,
            StepData::Running { done, total } => Self::Running { done, total },
            StepData::Finishing => Self::Finishing,
        }
    }
}

/// The click model's answer, as it crosses to the page: each guess's
/// confidence and low mask, how many clicks it answers, and the size of
/// the photo, or the part of it, the clicks were on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnswerData {
    pub guesses: Vec<(f32, Vec<f32>)>,
    pub clicks: usize,
    pub width: usize,
    pub height: usize,
}

impl AnswerData {
    pub fn of(answer: &Answer) -> Self {
        let (width, height) = answer.size();
        Self { guesses: answer.guesses.iter().map(|g| (g.confidence, g.low.clone())).collect(), clicks: answer.clicks, width, height }
    }

    pub fn into_answer(self) -> Answer {
        let guesses = self.guesses.into_iter().map(|(confidence, low)| Guess { confidence, low }).collect();
        Answer::new(guesses, self.clicks, self.width, self.height)
    }
}

/// A guess the page asks to have brought to the image's size: the answer
/// it is in, which guess, the pixels of the crop the photo was seen within
/// (none for all of it) and the whole image's size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UseData {
    pub answer: AnswerData,
    pub guess: usize,
    pub rect: Option<[usize; 4]>,
    pub width: usize,
    pub height: usize,
}

/// What the worker tells the page about the run started with `ticket`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    /// The run has reached this step.
    Step { ticket: u64, step: StepData },
    /// A depth map or subject mask of the whole image, as its PNG would
    /// read, and the seconds the run took; or why there is none.
    Made { ticket: u64, result: Result<(Map, f64), String> },
    /// The photo was seen for picking, in this many seconds; 0 when the
    /// same photo and crop had been seen already.
    Seen { ticket: u64, result: Result<f64, String> },
    /// The answer to the clicks of `request`, and the seconds it took.
    Answered { ticket: u64, request: u64, result: Result<(AnswerData, f64), String> },
    /// A picked guess at the whole image's size, as its PNG would read.
    Picked { ticket: u64, result: Result<Map, String> },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gives_its_models_a_thread_a_core_up_to_a_limit() {
        assert_eq!(threads_for(0), 1);
        assert_eq!(threads_for(1), 1);
        assert_eq!(threads_for(4), 2);
        assert_eq!(threads_for(16), 8);
        assert_eq!(threads_for(64), MOST_THREADS);
    }

    #[test]
    fn replies_cross_to_the_page_unchanged() {
        let answer = Answer::new(vec![Guess { confidence: 0.9, low: vec![0.5; 4] }, Guess { confidence: 0.2, low: vec![-1.0; 4] }], 2, 30, 20);
        let replies = [
            Reply::Step { ticket: 3, step: Step::Fetching { done: 5, total: 9 }.into() },
            Reply::Made { ticket: 3, result: Ok((Map { width: 2, height: 1, values: vec![0.0, 1.0] }, 2.5)) },
            Reply::Seen { ticket: 4, result: Err("no photo".into()) },
            Reply::Answered { ticket: 4, request: 7, result: Ok((AnswerData::of(&answer), 0.05)) },
            Reply::Picked { ticket: 4, result: Ok(Map { width: 1, height: 1, values: vec![1.0] }) },
        ];
        for reply in &replies {
            assert_eq!(&decode::<Reply>(&encode(reply)).unwrap(), reply);
        }
        let Reply::Answered { result: Ok((data, _)), .. } = &replies[3] else { unreachable!() };
        assert_eq!(data.clone().into_answer(), answer);
        assert_eq!(Step::from(StepData::from(Step::Running { done: 1, total: 2 })), Step::Running { done: 1, total: 2 });
        let depth = DepthMap::new(2, 1, vec![0.25, 0.75]).unwrap();
        assert_eq!(Map::of_depth(&depth).into_depth().unwrap(), depth);
    }
}
