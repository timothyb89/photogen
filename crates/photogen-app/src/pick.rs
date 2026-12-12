//! Picking an object by clicking it on the photo, with the click model
//! (MobileSAM in `photogen-models`): the photo, within the crop, is seen
//! once, and each change to the clicks is answered with the model's
//! guesses, from a part to the whole. This is the state of one picking,
//! kept apart from drawing and from the machine so that it can be tested
//! without the model.
//!
//! What a picked mask is for is its [`Target`]: the subject mask, or an
//! object on a level of its own, picked in the same way.

use std::sync::Arc;

use photogen_core::raster::LinearImage;
use photogen_models::{Answer, Choice, Click, Step};

/// What a picked mask becomes once used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The subject mask, which cuts the print to its outline.
    Subject,
    /// An object to stand on a level of its own.
    Level(ForLevel),
}

/// What a mask picked for a level does, the level known by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForLevel {
    /// Makes a level of its own, laid over the others.
    New,
    /// Takes the place of the level's mask.
    Replace(u64),
    /// Is added to the level's mask, as another part of the same level.
    Add(u64),
}

/// The photo, or the crop of it, to be seen by the click model.
#[derive(Clone)]
pub struct PickJob {
    /// Handed back with each step, the answer and every answer to clicks.
    pub ticket: u64,
    pub image: Arc<LinearImage>,
    /// The crop to see within, as `Settings::crop` gives it.
    pub crop: Option<[f64; 4]>,
}

/// A guess to bring to the photo's size and place in the whole image, as
/// the mask it becomes.
#[derive(Clone, Debug)]
pub struct UsePick {
    pub ticket: u64,
    pub answer: Answer,
    pub guess: usize,
    /// The pixels of the crop the photo was seen within; none for all of it.
    pub rect: Option<[usize; 4]>,
    /// The whole image's size.
    pub width: usize,
    pub height: usize,
}

/// Where the photo stands with the click model.
#[derive(Clone, Debug, PartialEq)]
pub enum Sight {
    /// Being seen: the step last reported, and whether asked to stop.
    Seeing { step: Option<Step>, stopping: bool },
    /// Seen, in this many seconds (none when it had been seen already).
    Ready(f64),
    Stopped,
    Failed(String),
}

/// Two guesses that have this much of what either covers in common are
/// one size to step through: MobileSAM often gives the same mask twice.
const SAME_SIZE: f32 = 0.9;

/// An answer from the model, with what it answers and what is worked out
/// from it once rather than at every frame.
#[derive(Clone, Debug)]
struct Known {
    request: u64,
    clicks: Vec<Click>,
    answer: Answer,
    /// Each guess's share of the photo.
    shares: Vec<f32>,
    /// The guesses as sizes, smallest first: each a list of guesses that
    /// are nearly the same mask.
    sizes: Vec<Vec<usize>>,
}

impl Known {
    fn new(request: u64, clicks: Vec<Click>, answer: Answer) -> Self {
        let count = answer.guesses.len();
        let inside: Vec<Vec<bool>> =
            (0..count).map(|n| answer.preview(n).shares.iter().map(|&s| s > 0.5).collect()).collect();
        let shares: Vec<f32> = inside.iter().map(|m| m.iter().filter(|&&v| v).count() as f32 / m.len().max(1) as f32).collect();
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|&a, &b| shares[a].total_cmp(&shares[b]).then(a.cmp(&b)));
        let common = |a: usize, b: usize| {
            let (mut both, mut either) = (0usize, 0usize);
            for (x, y) in inside[a].iter().zip(&inside[b]) {
                both += usize::from(*x && *y);
                either += usize::from(*x || *y);
            }
            if either == 0 { 1.0 } else { both as f32 / either as f32 }
        };
        let mut sizes: Vec<Vec<usize>> = Vec::new();
        for n in order {
            match sizes.last_mut() {
                Some(size) if common(size[0], n) >= SAME_SIZE => size.push(n),
                _ => sizes.push(vec![n]),
            }
        }
        Self { request, clicks, answer, shares, sizes }
    }
}

/// One picking: the photo's sight, the clicks with their undo, the model's
/// latest answer and which of its guesses is in use.
#[derive(Clone, Debug)]
pub struct Picking {
    pub target: Target,
    /// Of the photo's sight: answers under another ticket are let go.
    ticket: u64,
    /// The image picked on, by count of images opened.
    image: u64,
    /// The crop it is seen within, and its pixels (left, top, right,
    /// bottom) in the whole image of `size`.
    crop: Option<[f64; 4]>,
    rect: [usize; 4],
    size: (usize, usize),
    pub sight: Sight,
    /// The clicks, as shares of the whole image's width and height, so that
    /// they keep their place on the photo when the crop changes.
    clicks: Vec<Click>,
    /// The clicks before each change, for undoing it.
    history: Vec<Vec<Click>>,
    choice: Choice,
    /// Counts requests for answers.
    requests: u64,
    /// The clicks last asked about, and the request still awaited, if any.
    asked: Option<Vec<Click>>,
    awaiting: Option<u64>,
    /// The latest answer: its request, the clicks it answers and the answer.
    answer: Option<Known>,
    /// Why the last request had no answer.
    failed: Option<String>,
    /// Waiting for the chosen guess at the photo's size, after "Use".
    using: bool,
}

impl Picking {
    /// A picking for `target` on the image counted `image`, of `size`
    /// (width, height), seen within `crop`, whose pixels are `rect` (none
    /// for the whole image).
    pub fn new(target: Target, ticket: u64, image: u64, size: (usize, usize), crop: Option<[f64; 4]>, rect: Option<[usize; 4]>) -> Self {
        Self {
            target,
            ticket,
            image,
            crop,
            rect: rect.unwrap_or([0, 0, size.0, size.1]),
            size,
            sight: Sight::Seeing { step: None, stopping: false },
            clicks: Vec::new(),
            history: Vec::new(),
            choice: Choice::Auto,
            requests: 0,
            asked: None,
            awaiting: None,
            answer: None,
            failed: None,
            using: false,
        }
    }

    pub fn ticket(&self) -> u64 {
        self.ticket
    }

    /// The image picked on, by count of images opened.
    pub fn image(&self) -> u64 {
        self.image
    }

    pub fn crop(&self) -> Option<[f64; 4]> {
        self.crop
    }

    /// The crop's pixels, or none for the whole image.
    pub fn rect(&self) -> Option<[usize; 4]> {
        (self.rect != [0, 0, self.size.0, self.size.1]).then_some(self.rect)
    }

    /// The size in pixels, width by height, of the part seen.
    pub fn part_size(&self) -> [usize; 2] {
        let [l, t, r, b] = self.rect;
        [r - l, b - t]
    }

    /// The part of the whole image seen, as shares of its width and height
    /// (left, top, right, bottom): the crop as its pixels make it.
    pub fn part(&self) -> [f64; 4] {
        let [l, t, r, b] = self.rect;
        let (w, h) = (self.size.0.max(1) as f64, self.size.1.max(1) as f64);
        [l as f64 / w, t as f64 / h, r as f64 / w, b as f64 / h]
    }

    /// The photo is seen again within another crop, under a new ticket:
    /// clicks outside it are dropped, as is what the model said before.
    pub fn recrop(&mut self, ticket: u64, crop: Option<[f64; 4]>, rect: Option<[usize; 4]>) {
        self.ticket = ticket;
        self.crop = crop;
        self.rect = rect.unwrap_or([0, 0, self.size.0, self.size.1]);
        self.sight = Sight::Seeing { step: None, stopping: false };
        let part = self.part();
        self.clicks.retain(|c| inside(part, c));
        self.history.clear();
        self.choice = Choice::Auto;
        (self.asked, self.awaiting, self.answer, self.failed, self.using) = (None, None, None, None, false);
    }

    /// The clicks, as shares of the whole image.
    pub fn clicks(&self) -> &[Click] {
        &self.clicks
    }

    /// A click at (`x`, `y`), shares of the part seen: on the object, or
    /// with `object` false on something that is not part of it.
    pub fn click(&mut self, x: f32, y: f32, object: bool) {
        if self.using || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return;
        }
        let [l, t, r, b] = self.part();
        let whole = |v: f32, low: f64, high: f64| (low + f64::from(v) * (high - low)) as f32;
        let click = Click { x: whole(x, l, r), y: whole(y, t, b), object };
        self.change(|clicks| clicks.push(click));
    }

    /// Takes back the last change to the clicks: a click, or clearing them.
    pub fn undo(&mut self) {
        if !self.using
            && let Some(clicks) = self.history.pop()
        {
            self.clicks = clicks;
            self.choice = Choice::Auto;
        }
    }

    /// Takes every click away; undone as one change.
    pub fn clear(&mut self) {
        if !self.clicks.is_empty() {
            self.change(Vec::clear);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty() && !self.using
    }

    fn change(&mut self, how: impl FnOnce(&mut Vec<Click>)) {
        if self.using {
            return;
        }
        self.history.push(self.clicks.clone());
        how(&mut self.clicks);
        // A guess chosen by its place among the last answer's means
        // nothing for the next.
        self.choice = Choice::Auto;
    }

    /// The clicks as shares of the part seen, as the model takes them.
    pub fn clicks_in_part(&self) -> Vec<Click> {
        let [l, t, r, b] = self.part();
        let part = |v: f32, low: f64, high: f64| ((f64::from(v) - low) / (high - low).max(1e-12)) as f32;
        self.clicks.iter().map(|c| Click { x: part(c.x, l, r), y: part(c.y, t, b), object: c.object }).collect()
    }

    /// Whether any click says "this is it"; the model needs one.
    pub fn has_object_click(&self) -> bool {
        self.clicks.iter().any(|c| c.object)
    }

    /// The clicks to ask the model about now, under the request number
    /// returned, as shares of the part seen: once the photo is seen, when
    /// no answer is awaited and the clicks are not those last asked about.
    /// One request at a time, so clicks made while one is answered are
    /// asked about together when it returns.
    pub fn next_request(&mut self) -> Option<(u64, Vec<Click>)> {
        let ready = matches!(self.sight, Sight::Ready(_));
        if !ready || self.awaiting.is_some() || self.using || !self.has_object_click() {
            return None;
        }
        if self.asked.as_ref() == Some(&self.clicks) {
            return None;
        }
        self.requests += 1;
        self.asked = Some(self.clicks.clone());
        self.awaiting = Some(self.requests);
        Some((self.requests, self.clicks_in_part()))
    }

    /// Whether an answer is awaited.
    pub fn answering(&self) -> bool {
        self.awaiting.is_some()
    }

    /// The model's answer to request `request` under `ticket`, or why it
    /// could not answer. Answers to another ticket or request are let go.
    pub fn answered(&mut self, ticket: u64, request: u64, result: Result<Answer, String>) {
        if ticket != self.ticket || self.awaiting != Some(request) {
            return;
        }
        self.awaiting = None;
        let asked = self.asked.clone().unwrap_or_default();
        match result {
            Ok(answer) => {
                self.answer = Some(Known::new(request, asked, answer));
                self.failed = None;
            }
            Err(e) => self.failed = Some(e),
        }
    }

    /// Why the last request had no answer.
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// The answer to show, its request and the guess in use, while there
    /// is a click on the object: the latest, even while a newer one is
    /// awaited, so that the tint stays until the next replaces it.
    pub fn shown(&self) -> Option<(u64, &Answer, usize)> {
        if !self.has_object_click() {
            return None;
        }
        let known = self.answer.as_ref()?;
        let answer = &known.answer;
        let guess = answer.choose(self.choice).or_else(|| answer.choose(Choice::Auto))?;
        Some((known.request, answer, guess))
    }

    /// Whether the answer shown answers the clicks as they are now.
    pub fn current(&self) -> bool {
        self.answer.as_ref().is_some_and(|known| known.clicks == self.clicks) && self.has_object_click()
    }

    /// About how much of the photo guess `n` of the answer shown covers.
    pub fn share(&self, n: usize) -> Option<f32> {
        self.answer.as_ref()?.shares.get(n).copied()
    }

    /// The sizes of the answer shown, smallest first, each the guesses
    /// that are nearly the same mask (nine tenths in common), and the
    /// place among them of the guess in use.
    pub fn sizes(&self) -> Option<(&[Vec<usize>], usize)> {
        let (_, _, guess) = self.shown()?;
        let sizes = &self.answer.as_ref()?.sizes;
        let at = sizes.iter().position(|size| size.contains(&guess))?;
        Some((sizes, at))
    }

    /// Uses the next size larger (`step` 1) or smaller (-1) than the guess
    /// in use, by the share of the photo it covers; of a size given by
    /// several guesses, the most confident.
    pub fn step_guess(&mut self, step: isize) {
        if self.using {
            return;
        }
        let Some((sizes, at)) = self.sizes() else {
            return;
        };
        let to = at.saturating_add_signed(step).min(sizes.len() - 1);
        let answer = &self.answer.as_ref().expect("sizes come from an answer").answer;
        let confidence = |n: &usize| answer.guesses[*n].confidence;
        if let Some(&guess) = sizes[to].iter().max_by(|a, b| confidence(a).total_cmp(&confidence(b))) {
            self.choice = Choice::Guess(guess);
        }
    }

    /// Whether there is a size larger (`step` 1) or smaller (-1).
    pub fn can_step(&self, step: isize) -> bool {
        !self.using && self.sizes().is_some_and(|(sizes, at)| at.checked_add_signed(step).is_some_and(|to| to < sizes.len()))
    }

    /// The rule choosing the guess in use.
    pub fn choice(&self) -> Choice {
        self.choice
    }

    /// The guess in use, to be brought to the photo's size and become the
    /// mask: only once the answer shown answers the clicks as they are.
    /// After this the clicks are held until the mask arrives, or
    /// [`Picking::not_made`] says it could not be made.
    pub fn take(&mut self) -> Option<UsePick> {
        if self.using || !self.current() || self.awaiting.is_some() {
            return None;
        }
        let (_, answer, guess) = self.shown()?;
        let used = UsePick { ticket: self.ticket, answer: answer.clone(), guess, rect: self.rect(), width: self.size.0, height: self.size.1 };
        self.using = true;
        Some(used)
    }

    /// Whether the guess in use is being brought to the photo's size.
    pub fn using(&self) -> bool {
        self.using
    }

    /// The mask could not be made: the clicks are free again.
    pub fn not_made(&mut self, error: String) {
        self.using = false;
        self.failed = Some(error);
    }
}

fn inside(part: [f64; 4], click: &Click) -> bool {
    let (x, y) = (f64::from(click.x), f64::from(click.y));
    // The shares a click was made at, through 32 bits and back, may stray
    // from the crop's edge by a little.
    let near = 1e-6;
    part[0] - near <= x && x <= part[2] + near && part[1] - near <= y && y <= part[3] + near
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use photogen_models::Guess;
    use photogen_models::objects::LOW_SIDE;

    /// An answer of guesses covering, of the photo, these shares from the
    /// left, with these confidences.
    pub fn answer(shares: &[f32], confidences: &[f32], clicks: usize) -> Answer {
        // A 1024 x 1024 photo fills the low mask: a column a cell.
        let guesses = shares
            .iter()
            .zip(confidences)
            .map(|(&share, &confidence)| {
                let columns = (share * LOW_SIDE as f32).round() as usize;
                let low = (0..LOW_SIDE * LOW_SIDE).map(|i| if i % LOW_SIDE < columns { 10.0 } else { -10.0 }).collect();
                Guess { confidence, low }
            })
            .collect();
        Answer::new(guesses, clicks, 1024, 1024)
    }

    fn ready() -> Picking {
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), None, None);
        picking.sight = Sight::Ready(0.7);
        picking
    }

    #[test]
    fn clicks_are_asked_about_one_request_at_a_time_and_answered_in_turn() {
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), None, None);
        picking.click(0.5, 0.5, true);
        // Not before the photo is seen.
        assert_eq!(picking.next_request(), None);
        picking.sight = Sight::Ready(0.7);
        let (first, clicks) = picking.next_request().unwrap();
        assert_eq!(clicks, [Click::on(0.5, 0.5)]);
        // Nothing more while it is answered; a click meanwhile waits.
        picking.click(0.1, 0.2, false);
        assert_eq!(picking.next_request(), None);
        assert!(picking.answering());
        picking.answered(7, first, Ok(answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 1)));
        // Shown at once, though the clicks have moved on.
        let (shown, _, guess) = picking.shown().unwrap();
        assert_eq!((shown, guess), (first, 2));
        assert!(!picking.current());
        // Then both clicks are asked about together.
        let (second, clicks) = picking.next_request().unwrap();
        assert_eq!(clicks, [Click::on(0.5, 0.5), Click::not(0.1, 0.2)]);
        // An answer to an old ticket or request is let go.
        picking.answered(6, second, Ok(answer(&[0.5], &[0.5], 2)));
        picking.answered(7, first, Ok(answer(&[0.5], &[0.5], 2)));
        assert!(picking.answering());
        picking.answered(7, second, Ok(answer(&[0.2, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 2)));
        // Two clicks: the single answer.
        assert_eq!(picking.shown().unwrap().2, 0);
        assert!(picking.current());
        assert_eq!(picking.next_request(), None, "nothing new to ask");

        // A failure is said, and the same clicks are not asked again.
        picking.click(0.9, 0.9, true);
        let (third, _) = picking.next_request().unwrap();
        picking.answered(7, third, Err("the model failed".into()));
        assert_eq!(picking.failure(), Some("the model failed"));
        assert_eq!(picking.next_request(), None);
    }

    #[test]
    fn only_not_clicks_ask_nothing_and_show_nothing() {
        let mut picking = ready();
        picking.click(0.3, 0.3, false);
        assert_eq!(picking.next_request(), None);
        assert!(picking.shown().is_none());
        // Clicks off the part seen are not taken.
        picking.click(1.2, 0.3, true);
        assert_eq!(picking.clicks().len(), 1);
    }

    #[test]
    fn undo_takes_back_a_click_or_a_clearing_and_a_change_returns_to_auto() {
        let mut picking = ready();
        assert!(!picking.can_undo());
        picking.click(0.5, 0.5, true);
        picking.click(0.2, 0.2, false);
        picking.clear();
        assert!(picking.clicks().is_empty());
        picking.undo();
        assert_eq!(picking.clicks().len(), 2);
        picking.undo();
        assert_eq!(picking.clicks(), [Click::on(0.5, 0.5)]);
        let (request, _) = picking.next_request().unwrap();
        picking.answered(7, request, Ok(answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 1)));
        picking.step_guess(1);
        assert_eq!(picking.choice(), Choice::Guess(3));
        // A click makes the guess the model's own again.
        picking.click(0.6, 0.6, true);
        assert_eq!(picking.choice(), Choice::Auto);
        picking.undo();
        assert_eq!(picking.choice(), Choice::Auto);
        // Undoing to the clicks already answered shows that answer as current.
        assert!(picking.current());
    }

    #[test]
    fn guesses_are_stepped_through_by_the_share_they_cover() {
        let mut picking = ready();
        picking.click(0.5, 0.5, true);
        let (request, _) = picking.next_request().unwrap();
        // By share: guess 1 (0.1), 0 (0.25), 2 (0.3), 3 (0.6).
        picking.answered(7, request, Ok(answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 1)));
        let (sizes, at) = picking.sizes().unwrap();
        assert_eq!((sizes.to_vec(), at), (vec![vec![1], vec![0], vec![2], vec![3]], 2));
        assert!((picking.share(3).unwrap() - 154.0 / 256.0).abs() < 1e-6);
        assert!(picking.can_step(1) && picking.can_step(-1));
        picking.step_guess(1);
        assert_eq!(picking.shown().unwrap().2, 3);
        assert!(!picking.can_step(1));
        picking.step_guess(1);
        assert_eq!(picking.shown().unwrap().2, 3, "held at the largest");
        for _ in 0..5 {
            picking.step_guess(-1);
        }
        assert_eq!(picking.shown().unwrap().2, 1);
        assert!(!picking.can_step(-1));
    }

    #[test]
    fn guesses_that_are_nearly_the_same_mask_are_one_size() {
        let mut picking = ready();
        picking.click(0.5, 0.5, true);
        let (request, _) = picking.next_request().unwrap();
        // As on the frog: guesses 0 and 2 the whole frog, 3 the frog and
        // the leaf. The model's choice is 2; "larger" goes past 0 to 3.
        picking.answered(7, request, Ok(answer(&[0.218, 0.132, 0.217, 0.56], &[0.94, 0.94, 1.01, 0.75], 1)));
        let (sizes, at) = picking.sizes().unwrap();
        assert_eq!((sizes.to_vec(), at), (vec![vec![1], vec![0, 2], vec![3]], 1));
        picking.step_guess(1);
        assert_eq!(picking.shown().unwrap().2, 3);
        // Back down, the size's most confident guess.
        picking.step_guess(-1);
        assert_eq!(picking.shown().unwrap().2, 2);
        picking.step_guess(-1);
        assert_eq!(picking.shown().unwrap().2, 1);
    }

    #[test]
    fn use_takes_the_guess_in_use_only_when_it_answers_the_clicks_as_they_are() {
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), Some([0.5, 0.0, 1.0, 1.0]), Some([100, 0, 200, 100]));
        picking.sight = Sight::Ready(0.7);
        picking.click(0.5, 0.5, true);
        // The click is kept in the whole image's shares, and asked about
        // in the crop's.
        assert_eq!(picking.clicks(), [Click::on(0.75, 0.5)]);
        let (request, clicks) = picking.next_request().unwrap();
        assert_eq!(clicks, [Click::on(0.5, 0.5)]);
        assert!(picking.take().is_none(), "no answer yet");
        picking.answered(7, request, Ok(answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 1)));
        picking.step_guess(-1);
        let used = picking.take().unwrap();
        assert_eq!((used.ticket, used.guess, used.rect, used.width, used.height), (7, 0, Some([100, 0, 200, 100]), 200, 100));
        // Held while the mask is made: no clicks, undo or second use.
        assert!(picking.using());
        picking.click(0.1, 0.1, true);
        picking.undo();
        assert_eq!(picking.clicks().len(), 1);
        assert!(picking.take().is_none());
        // Free again if it cannot be made.
        picking.not_made("out of memory".into());
        assert!(!picking.using() && picking.failure() == Some("out of memory"));
        picking.click(0.1, 0.1, true);
        assert!(picking.take().is_none(), "the answer no longer answers the clicks");
    }

    #[test]
    fn a_new_crop_keeps_the_clicks_inside_it_and_forgets_the_answers() {
        let mut picking = ready();
        picking.click(0.2, 0.5, true);
        picking.click(0.8, 0.5, false);
        let (request, _) = picking.next_request().unwrap();
        picking.recrop(8, Some([0.5, 0.0, 1.0, 1.0]), Some([100, 0, 200, 100]));
        assert!(matches!(picking.sight, Sight::Seeing { .. }));
        assert_eq!(picking.clicks(), [Click::not(0.8, 0.5)]);
        assert_eq!(picking.part(), [0.5, 0.0, 1.0, 1.0]);
        assert!(!picking.can_undo());
        // The old request's answer is let go; nothing is asked without a
        // click on the object.
        picking.answered(7, request, Ok(answer(&[0.5], &[0.5], 1)));
        picking.sight = Sight::Ready(0.0);
        assert!(picking.shown().is_none() && picking.next_request().is_none());
        picking.click(0.5, 0.5, true);
        let (_, clicks) = picking.next_request().unwrap();
        assert_eq!(clicks, [Click::not(0.6, 0.5), Click::on(0.5, 0.5)]);
    }
}
