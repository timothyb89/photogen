//! Picking an object by clicking it on the photo, with the click model
//! (MobileSAM in `photogen-models`): the photo, within the crop, is seen
//! once, and each click is answered with the model's guesses, from a part
//! to the whole. Clicks are asked about in turn, each with the mask the
//! model answered the clicks before with, which it then corrects; asked
//! about many clicks at once it grows unsure and its mask breaks up.
//!
//! What the model gets wrong is mended by hand: brush strokes paint parts
//! of the photo into the mask or out of it, over whatever the model
//! answers. This is the state of one picking, kept apart from drawing and
//! from the machine so that it can be tested without the model.
//!
//! What a picked mask is for is its [`Target`]: the subject mask, or an
//! object on a level of its own, picked in the same way. What it was
//! picked with can be kept beside it ([`Kept`]) and taken up again.

use std::sync::Arc;

use photogen_core::cutout::{Stroke, SubjectMask};
use photogen_core::raster::LinearImage;
use photogen_models::objects::{enlarge, first_question, fitted_size};
use photogen_models::{Answer, Choice, Click, Step};

/// What a picked mask becomes once used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The subject mask, which cuts the print to its outline.
    Subject,
    /// The subject mask as it is, with what is picked and painted added
    /// to it or painted out of it.
    Mend,
    /// An object to stand on a level of its own.
    Level(ForLevel),
}

impl Target {
    /// Whether the mask already there is kept under what is picked.
    pub fn mends(self) -> bool {
        matches!(self, Target::Mend | Target::Level(ForLevel::Add(_)))
    }
}

/// What a mask picked for a level does, the level known by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForLevel {
    /// Makes a level of its own, laid over the others.
    New,
    /// Takes the place of the level's mask.
    Replace(u64),
    /// Is added to the level's mask, or painted out of it: the mask it has
    /// is kept under what is picked.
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

/// What "Use" takes of a picking.
#[derive(Clone, Debug)]
pub enum Used {
    /// The model's guess, to be brought to the photo's size; the strokes
    /// are painted over it when it arrives.
    Guess(UsePick),
    /// Nothing of the model's: the strokes alone.
    Painted,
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

/// What the user has marked on the photo, as shares of the whole image's
/// width and height, so that it keeps its place when the crop changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// The clicks, in the order made.
    pub clicks: Vec<Click>,
    /// For each click, which guess of the model's answer to the clicks up
    /// to it is in use: the one the next click's answer starts from.
    pub sizes: Vec<Choice>,
    /// Brush strokes over whatever the model answers, in the order made.
    pub strokes: Vec<Stroke>,
}

impl Marks {
    pub fn is_empty(&self) -> bool {
        self.clicks.is_empty() && self.strokes.is_empty()
    }
}

/// Clicks asked about together, and the sizes in use of the answers to
/// the clicks before the last: what the model's answer follows from.
#[derive(Clone, Debug, PartialEq)]
struct Question {
    clicks: Vec<Click>,
    built_on: Vec<Choice>,
}

/// A question for the model: the clicks, as shares of the part seen, and
/// the mask to start from, which is its answer to the clicks before the
/// last.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub request: u64,
    pub clicks: Vec<Click>,
    /// One guess's low mask, in logits; none for the first question.
    pub before: Option<Vec<f32>>,
}

/// Two guesses that have this much of what either covers in common are
/// one size to step through: MobileSAM often gives the same mask twice.
const SAME_SIZE: f32 = 0.9;

/// How many answers are kept, each about a megabyte: undoing a click goes
/// back to the answer shown for the clicks before it.
const ANSWERS_KEPT: usize = 32;

/// An answer from the model, with what it answers and what is worked out
/// from it once rather than at every frame.
#[derive(Clone, Debug)]
struct Known {
    request: u64,
    question: Question,
    answer: Answer,
    /// Each guess's share of the photo.
    shares: Vec<f32>,
    /// The guesses as sizes, smallest first: each a list of guesses that
    /// are nearly the same mask.
    sizes: Vec<Vec<usize>>,
}

impl Known {
    fn new(request: u64, question: Question, answer: Answer) -> Self {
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
        Self { request, question, answer, shares, sizes }
    }
}

/// What a mask was picked with, kept beside the mask so that picking it
/// again opens where it was left: the marks and what they were before
/// each change, the crop they were made within, and the model's last
/// answer, which further clicks start from.
#[derive(Clone, Debug)]
pub struct Kept {
    marks: Marks,
    history: Vec<Marks>,
    crop: Option<[f64; 4]>,
    answer: Option<Known>,
}

impl Kept {
    pub fn marks(&self) -> &Marks {
        &self.marks
    }
}

/// One picking: the photo's sight, the marks with their undo, the model's
/// answers and which of its guesses is in use.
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
    marks: Marks,
    /// The marks before each change, for undoing it.
    history: Vec<Marks>,
    /// Counts changes to the marks, to the guess in use and to the answers:
    /// what is drawn of them is made again when it moves on.
    edits: u64,
    /// Whether the stroke made last is still being drawn.
    stroking: bool,
    /// Counts requests for answers.
    requests: u64,
    /// The question last asked, and the request still awaited, if any.
    asked: Option<Question>,
    awaiting: Option<u64>,
    /// The answers so far, the latest last, each with its question.
    known: Vec<Known>,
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
            marks: Marks::default(),
            history: Vec::new(),
            edits: 0,
            stroking: false,
            requests: 0,
            asked: None,
            awaiting: None,
            known: Vec::new(),
            failed: None,
            using: false,
        }
    }

    /// What this picking was made with, to keep beside the mask it made.
    pub fn keep(&self) -> Kept {
        let answer = self.latest().filter(|_| self.current()).map(|(_, known)| known.clone());
        Kept { marks: self.marks.clone(), history: self.history.clone(), crop: self.crop, answer }
    }

    /// Takes up what an earlier picking was made with, before anything is
    /// marked in this one: its marks, those of its clicks that lie within
    /// the part now seen, and, where the part is the same, what there is
    /// to undo and the model's answer, so that it shows without asking
    /// again.
    pub fn resume(&mut self, kept: &Kept) {
        self.marks = kept.marks.clone();
        self.retain_inside();
        if kept.crop == self.crop && self.marks.clicks == kept.marks.clicks {
            self.history = kept.history.clone();
            self.known = kept.answer.iter().cloned().map(|known| Known { request: 0, ..known }).collect();
        }
        self.edits += 1;
    }

    /// Drops the clicks outside the part seen, with their sizes.
    fn retain_inside(&mut self) {
        let part = self.part();
        let inside: Vec<bool> = self.marks.clicks.iter().map(|c| inside(part, c)).collect();
        let mut at = inside.iter();
        self.marks.clicks.retain(|_| *at.next().expect("a flag for each click"));
        let mut at = inside.iter();
        self.marks.sizes.retain(|_| *at.next().expect("a flag for each click"));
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

    /// The whole image's size, width by height.
    pub fn size(&self) -> (usize, usize) {
        self.size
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
        self.retain_inside();
        self.history.clear();
        self.known.clear();
        self.edits += 1;
        (self.asked, self.awaiting, self.failed, self.using, self.stroking) = (None, None, None, false, false);
    }

    /// Everything marked, as shares of the whole image.
    pub fn marks(&self) -> &Marks {
        &self.marks
    }

    /// The clicks, as shares of the whole image.
    pub fn clicks(&self) -> &[Click] {
        &self.marks.clicks
    }

    /// Counts changes to what is marked, to the guess in use and to the
    /// answers: while it stands still, what is drawn stands too.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// A point of the part seen, given as shares of it, as shares of the
    /// whole image; none off the part.
    fn whole(&self, x: f32, y: f32) -> Option<[f32; 2]> {
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return None;
        }
        let [l, t, r, b] = self.part();
        let whole = |v: f32, low: f64, high: f64| (low + f64::from(v) * (high - low)) as f32;
        Some([whole(x, l, r), whole(y, t, b)])
    }

    /// A click at (`x`, `y`), shares of the part seen: on the object, or
    /// with `object` false on something that is not part of it.
    pub fn click(&mut self, x: f32, y: f32, object: bool) {
        let Some([x, y]) = self.whole(x, y) else {
            return;
        };
        self.change(|marks| {
            marks.clicks.push(Click { x, y, object });
            marks.sizes.push(Choice::Auto);
        });
    }

    /// Starts a brush stroke at (`x`, `y`), shares of the part seen, with
    /// a brush of radius `radius`, a share of the part's longer side: it
    /// paints the photo under it into the mask, or with `keep` false out
    /// of it. Undone as one change, however long it is drawn.
    pub fn stroke(&mut self, x: f32, y: f32, radius: f32, keep: bool) {
        let Some(point) = self.whole(x, y) else {
            return;
        };
        if self.using {
            return;
        }
        let [width, height] = self.part_size();
        let radius = radius * width.max(height) as f32 / self.size.0.max(self.size.1).max(1) as f32;
        self.change(|marks| marks.strokes.push(Stroke { points: vec![point], radius, keep }));
        self.stroking = true;
    }

    /// Draws the stroke begun on to (`x`, `y`), shares of the part seen;
    /// a point beyond its edge is brought to the edge.
    pub fn stroke_to(&mut self, x: f32, y: f32) {
        if !self.stroking {
            return;
        }
        let Some(point) = self.whole(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)) else {
            return;
        };
        if let Some(stroke) = self.marks.strokes.last_mut()
            && stroke.points.last() != Some(&point)
        {
            stroke.points.push(point);
            self.edits += 1;
        }
    }

    /// The brush is lifted.
    pub fn end_stroke(&mut self) {
        self.stroking = false;
    }

    /// Whether a stroke is being drawn.
    pub fn stroking(&self) -> bool {
        self.stroking
    }

    /// Takes back the last change to the marks: a click, a stroke, or
    /// clearing them.
    pub fn undo(&mut self) {
        if !self.using
            && let Some(marks) = self.history.pop()
        {
            self.marks = marks;
            self.stroking = false;
            self.edits += 1;
        }
    }

    /// Takes every click and stroke away; undone as one change.
    pub fn clear(&mut self) {
        if !self.marks.is_empty() {
            self.change(|marks| *marks = Marks::default());
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty() && !self.using
    }

    fn change(&mut self, how: impl FnOnce(&mut Marks)) {
        if self.using {
            return;
        }
        self.history.push(self.marks.clone());
        how(&mut self.marks);
        self.stroking = false;
        self.edits += 1;
    }

    /// `clicks` as shares of the part seen, as the model takes them.
    fn in_part(&self, clicks: &[Click]) -> Vec<Click> {
        let [l, t, r, b] = self.part();
        let part = |v: f32, low: f64, high: f64| ((f64::from(v) - low) / (high - low).max(1e-12)) as f32;
        clicks.iter().map(|c| Click { x: part(c.x, l, r), y: part(c.y, t, b), object: c.object }).collect()
    }

    /// The clicks as shares of the part seen.
    pub fn clicks_in_part(&self) -> Vec<Click> {
        self.in_part(&self.marks.clicks)
    }

    /// Whether any click says "this is it"; the model needs one.
    pub fn has_object_click(&self) -> bool {
        self.marks.clicks.iter().any(|c| c.object)
    }

    /// The question whose answer covers the first `upto` clicks, which
    /// are at least the first question's.
    fn question(&self, first: usize, upto: usize) -> Question {
        Question { clicks: self.marks.clicks[..upto].to_vec(), built_on: self.marks.sizes[first - 1..upto - 1].to_vec() }
    }

    /// The answer, if it is known, to the first `upto` clicks as they and
    /// the sizes chosen before them now stand.
    fn known_at(&self, upto: usize) -> Option<&Known> {
        let first = first_question(&self.marks.clicks)?;
        if upto < first || upto > self.marks.clicks.len() {
            return None;
        }
        let built_on = &self.marks.sizes[first - 1..upto - 1];
        self.known.iter().rev().find(|known| known.question.clicks == self.marks.clicks[..upto] && known.question.built_on == built_on)
    }

    /// The answer to the most of the clicks that has one, and how many of
    /// them it answers.
    fn latest(&self) -> Option<(usize, &Known)> {
        let first = first_question(&self.marks.clicks)?;
        (first..=self.marks.clicks.len()).rev().find_map(|upto| self.known_at(upto).map(|known| (upto, known)))
    }

    /// The guess in use of the answer to the first `upto` clicks.
    fn guess_of(&self, upto: usize, known: &Known) -> Option<usize> {
        known.answer.choose(self.marks.sizes[upto - 1]).or_else(|| known.answer.choose(Choice::Auto))
    }

    /// What to ask the model now: once the photo is seen and no answer is
    /// awaited, the clicks one more than those already answered, with the
    /// mask in use of that answer to start from; first, those up to the
    /// first on the object. One request at a time, so clicks made while
    /// one is answered are asked about, in turn, when it returns.
    pub fn next_request(&mut self) -> Option<Ask> {
        let ready = matches!(self.sight, Sight::Ready(_));
        if !ready || self.awaiting.is_some() || self.using {
            return None;
        }
        let first = first_question(&self.marks.clicks)?;
        let (upto, before) = match self.latest() {
            Some((answered, _)) if answered == self.marks.clicks.len() => return None,
            Some((answered, known)) => {
                let guess = self.guess_of(answered, known)?;
                (answered + 1, Some(known.answer.guesses[guess].low.clone()))
            }
            None => (first, None),
        };
        let question = self.question(first, upto);
        // One that failed is not asked again as it is.
        if self.asked.as_ref() == Some(&question) {
            return None;
        }
        self.requests += 1;
        let clicks = self.in_part(&question.clicks);
        self.asked = Some(question);
        self.awaiting = Some(self.requests);
        Some(Ask { request: self.requests, clicks, before })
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
        match (result, self.asked.clone()) {
            (Ok(answer), Some(question)) => {
                self.known.push(Known::new(request, question, answer));
                if self.known.len() > ANSWERS_KEPT {
                    self.known.remove(0);
                }
                // Answered, it may be asked again should its answer be
                // let go.
                self.asked = None;
                self.failed = None;
                self.edits += 1;
            }
            (Ok(_), None) => {}
            (Err(e), _) => self.failed = Some(e),
        }
    }

    /// Why the last request had no answer.
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// The answer to show, its request and the guess in use, while there
    /// is a click on the object: that to the most of the clicks answered
    /// so far, so that the picture stays until the next answer replaces it.
    pub fn shown(&self) -> Option<(u64, &Answer, usize)> {
        let (upto, known) = self.latest()?;
        Some((known.request, &known.answer, self.guess_of(upto, known)?))
    }

    /// Whether the answer shown answers the clicks as they are now.
    pub fn current(&self) -> bool {
        self.latest().is_some_and(|(upto, _)| upto == self.marks.clicks.len())
    }

    /// Whether there is something for "Use" to take: the model's answer
    /// to the clicks as they are, or with no click on the object, strokes.
    pub fn usable(&self) -> bool {
        !self.using && self.awaiting.is_none() && if self.has_object_click() { self.current() } else { !self.marks.strokes.is_empty() }
    }

    /// About how much of the photo guess `n` of the answer shown covers.
    pub fn share(&self, n: usize) -> Option<f32> {
        self.latest()?.1.shares.get(n).copied()
    }

    /// The sizes of the answer shown, smallest first, each the guesses
    /// that are nearly the same mask (nine tenths in common), and the
    /// place among them of the guess in use.
    pub fn sizes(&self) -> Option<(&[Vec<usize>], usize)> {
        let (upto, known) = self.latest()?;
        let guess = self.guess_of(upto, known)?;
        let at = known.sizes.iter().position(|size| size.contains(&guess))?;
        Some((&known.sizes, at))
    }

    /// Uses the next size larger (`step` 1) or smaller (-1) than the guess
    /// in use, by the share of the photo it covers; of a size given by
    /// several guesses, the most confident. Only of the answer to the
    /// clicks as they are: the next click's answer starts from it.
    pub fn step_guess(&mut self, step: isize) {
        if self.using || !self.current() {
            return;
        }
        let Some((_, known)) = self.latest() else {
            return;
        };
        let Some((sizes, at)) = self.sizes() else {
            return;
        };
        let to = at.saturating_add_signed(step).min(sizes.len() - 1);
        let confidence = |n: &usize| known.answer.guesses[*n].confidence;
        let Some(&guess) = sizes[to].iter().max_by(|a, b| confidence(a).total_cmp(&confidence(b))) else {
            return;
        };
        if let Some(size) = self.marks.sizes.last_mut() {
            *size = Choice::Guess(guess);
            self.edits += 1;
        }
    }

    /// Whether there is a size larger (`step` 1) or smaller (-1).
    pub fn can_step(&self, step: isize) -> bool {
        !self.using
            && self.current()
            && self.sizes().is_some_and(|(sizes, at)| at.checked_add_signed(step).is_some_and(|to| to < sizes.len()))
    }

    /// The rule choosing the guess in use of the answer shown.
    pub fn choice(&self) -> Choice {
        self.latest().map_or(Choice::Auto, |(upto, _)| self.marks.sizes[upto - 1])
    }

    /// What "Use" makes the mask of: the guess in use, to be brought to
    /// the photo's size, once the answer shown answers the clicks as they
    /// are; or with no click on the object, the strokes alone. After this
    /// the marks are held until the mask is made, or [`Picking::not_made`]
    /// says it could not be.
    pub fn take(&mut self) -> Option<Used> {
        if !self.usable() {
            return None;
        }
        let used = match self.shown() {
            Some((_, answer, guess)) => {
                Used::Guess(UsePick { ticket: self.ticket, answer: answer.clone(), guess, rect: self.rect(), width: self.size.0, height: self.size.1 })
            }
            None => Used::Painted,
        };
        self.using = true;
        self.stroking = false;
        Some(used)
    }

    /// Whether the guess in use is being brought to the photo's size.
    pub fn using(&self) -> bool {
        self.using
    }

    /// The mask could not be made: the marks are free again.
    pub fn not_made(&mut self, error: String) {
        self.using = false;
        self.failed = Some(error);
    }

    /// The size, width by height, of the picture of the mask drawn over
    /// the photo while picking: the part seen as the model sees it, its
    /// longer side 1024 pixels.
    pub fn picture_size(&self) -> (usize, usize) {
        let [width, height] = self.part_size();
        fitted_size(width, height)
    }

    /// How much of each pixel of the picture ([`Picking::picture_size`])
    /// the mask would keep before the strokes: the guess in use, enlarged
    /// as the mask itself will be and cut at one half, over `under`, the
    /// mask already there (the whole image's) when that is kept. None
    /// with neither.
    pub fn covered(&self, under: Option<&SubjectMask>) -> Option<SubjectMask> {
        let (width, height) = self.picture_size();
        let guess = self.shown().map(|(_, answer, guess)| {
            let mut logits = enlarge(&answer.guesses[guess].low, width, height);
            for v in &mut logits {
                *v = if *v > 0.0 { 1.0 } else { 0.0 };
            }
            logits
        });
        let under = under.filter(|mask| (mask.width, mask.height) == self.size).map(|mask| {
            let [left, top, right, bottom] = self.rect;
            let across: Vec<usize> = (0..width).map(|x| left + (x * 2 + 1) * (right - left) / (2 * width)).collect();
            let mut values = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = top + (y * 2 + 1) * (bottom - top) / (2 * height);
                values.extend(across.iter().map(|&x| mask.coverage[row * mask.width + x]));
            }
            values
        });
        let coverage = match (guess, under) {
            (Some(guess), Some(under)) => guess.iter().zip(&under).map(|(a, b)| a.max(*b)).collect(),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => return None,
        };
        SubjectMask::new(width, height, coverage).ok()
    }

    /// Whether each pixel of the picture would be in the mask "Use"
    /// makes: `covered` (see [`Picking::covered`]) with the strokes
    /// painted over it, cut at one half as a print's outline is. None
    /// when there is nothing to show.
    pub fn kept(&self, covered: Option<&SubjectMask>) -> Option<Vec<bool>> {
        if covered.is_none() && self.marks.strokes.is_empty() {
            return None;
        }
        let (width, height) = self.picture_size();
        let mut mask = match covered {
            Some(mask) => mask.clone(),
            None => SubjectMask { width, height, coverage: vec![0.0; width * height] },
        };
        mask.paint_within(&self.marks.strokes, self.part());
        Some(mask.coverage.iter().map(|&c| c >= 0.5).collect())
    }
}

/// How a pixel of the picture of the mask is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// In the mask: the photo shows as it is.
    Inside,
    /// Out of it: the photo is dimmed.
    Outside,
    /// In the mask, on its edge: a light line.
    RimInside,
    /// Out of it, against its edge: a dark line beside the light one, so
    /// that the edge reads on a light photo and on a dark one.
    RimOutside,
}

/// How each pixel of a `width`-wide picture of a mask is drawn, from
/// whether it is `inside`: the edge is a line `rim` pixels wide on each
/// side of it.
pub fn drawn(inside: &[bool], width: usize, rim: usize) -> Vec<Drawn> {
    let height = inside.len() / width.max(1);
    // How far, up to `rim`, each pixel is from one of the other kind, by
    // steps to the four neighbours.
    let far = u8::MAX;
    let mut near = vec![far; inside.len()];
    let mut edge: Vec<usize> = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let p = y * width + x;
            let other = |q: usize| inside[q] != inside[p];
            if (x > 0 && other(p - 1)) || (x + 1 < width && other(p + 1)) || (y > 0 && other(p - width)) || (y + 1 < height && other(p + width)) {
                near[p] = 1;
                edge.push(p);
            }
        }
    }
    for step in 2..=rim.min(254) as u8 {
        let mut next = Vec::new();
        for &p in &edge {
            let (x, y) = (p % width, p / width);
            let around = [(x > 0).then(|| p - 1), (x + 1 < width).then(|| p + 1), (y > 0).then(|| p - width), (y + 1 < height).then(|| p + width)];
            for q in around.into_iter().flatten() {
                if near[q] == far && inside[q] == inside[p] {
                    near[q] = step;
                    next.push(q);
                }
            }
        }
        edge = next;
    }
    inside
        .iter()
        .zip(&near)
        .map(|(&inside, &near)| match (inside, near != far) {
            (true, true) => Drawn::RimInside,
            (true, false) => Drawn::Inside,
            (false, true) => Drawn::RimOutside,
            (false, false) => Drawn::Outside,
        })
        .collect()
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

    /// The model's usual four guesses for `clicks` clicks: by share, guess
    /// 1 (0.1), 0 (0.25), 2 (0.3), 3 (0.6), the third the most confident.
    fn four(clicks: usize) -> Answer {
        answer(&[0.25, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], clicks)
    }

    fn ready() -> Picking {
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), None, None);
        picking.sight = Sight::Ready(0.7);
        picking
    }

    /// Answers whatever is asked next with `answer`, and returns what was
    /// asked.
    fn reply(picking: &mut Picking, answer: Answer) -> Ask {
        let ask = picking.next_request().expect("something to ask");
        picking.answered(7, ask.request, Ok(answer));
        ask
    }

    #[test]
    fn clicks_are_asked_about_in_turn_each_with_the_mask_answered_before() {
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), None, None);
        picking.click(0.5, 0.5, true);
        // Not before the photo is seen.
        assert_eq!(picking.next_request(), None);
        picking.sight = Sight::Ready(0.7);
        let first = picking.next_request().unwrap();
        assert_eq!((first.clicks.as_slice(), &first.before), ([Click::on(0.5, 0.5)].as_slice(), &None));
        // Nothing more while it is answered; clicks meanwhile wait.
        picking.click(0.1, 0.2, false);
        picking.click(0.6, 0.5, true);
        assert_eq!(picking.next_request(), None);
        assert!(picking.answering());
        picking.answered(7, first.request, Ok(four(1)));
        // Shown at once, though the clicks have moved on.
        let (shown, _, guess) = picking.shown().unwrap();
        assert_eq!((shown, guess), (first.request, 2));
        assert!(!picking.current() && !picking.usable());
        // Then the next click is asked about, with the mask in use of the
        // answer to the first to start from, and not yet the third.
        let second = picking.next_request().unwrap();
        assert_eq!(second.clicks, [Click::on(0.5, 0.5), Click::not(0.1, 0.2)]);
        assert!(second.before.as_ref() == Some(&four(1).guesses[2].low));
        // An answer to an old ticket or request is let go.
        picking.answered(6, second.request, Ok(answer(&[0.5], &[0.5], 2)));
        picking.answered(7, first.request, Ok(answer(&[0.5], &[0.5], 2)));
        assert!(picking.answering());
        picking.answered(7, second.request, Ok(answer(&[0.2, 0.1, 0.3, 0.6], &[0.9, 0.8, 0.95, 0.7], 2)));
        // Two clicks: the single answer, which the third starts from.
        assert_eq!(picking.shown().unwrap().2, 0);
        assert!(!picking.current());
        let third = picking.next_request().unwrap();
        assert_eq!(third.clicks.len(), 3);
        assert!(third.before.as_ref() == Some(&answer(&[0.2], &[0.9], 2).guesses[0].low));
        picking.answered(7, third.request, Ok(four(3)));
        assert!(picking.current() && picking.usable());
        assert_eq!(picking.next_request(), None, "nothing new to ask");

        // A failure is said, and the same clicks are not asked again.
        picking.click(0.9, 0.9, true);
        let fourth = picking.next_request().unwrap();
        picking.answered(7, fourth.request, Err("the model failed".into()));
        assert_eq!(picking.failure(), Some("the model failed"));
        assert_eq!(picking.next_request(), None);
        assert_eq!(picking.shown().unwrap().0, third.request, "the answer before it still shows");
    }

    #[test]
    fn only_not_clicks_ask_nothing_and_are_asked_with_the_first_on_the_object() {
        let mut picking = ready();
        picking.click(0.3, 0.3, false);
        assert_eq!(picking.next_request(), None);
        assert!(picking.shown().is_none() && !picking.usable());
        // Clicks off the part seen are not taken.
        picking.click(1.2, 0.3, true);
        assert_eq!(picking.clicks().len(), 1);
        picking.click(0.5, 0.5, true);
        let ask = picking.next_request().unwrap();
        assert_eq!((ask.clicks.as_slice(), &ask.before), ([Click::not(0.3, 0.3), Click::on(0.5, 0.5)].as_slice(), &None));
    }

    #[test]
    fn undo_goes_back_to_the_answer_shown_before_without_asking_again() {
        let mut picking = ready();
        assert!(!picking.can_undo());
        picking.click(0.5, 0.5, true);
        let first = reply(&mut picking, four(1));
        picking.step_guess(1);
        assert_eq!(picking.choice(), Choice::Guess(3));
        // The next click's answer starts from the size chosen, and is the
        // model's own choice again.
        picking.click(0.6, 0.6, true);
        assert_eq!(picking.choice(), Choice::Guess(3), "still of the answer shown");
        let second = reply(&mut picking, four(2));
        assert!(second.before.as_ref() == Some(&four(1).guesses[3].low));
        assert_eq!((picking.choice(), picking.shown().unwrap().2), (Choice::Auto, 0));
        // Undone, the first click's answer shows as it was left, at once.
        picking.undo();
        assert_eq!(picking.clicks(), [Click::on(0.5, 0.5)]);
        assert!(picking.current());
        assert_eq!((picking.shown().unwrap().0, picking.shown().unwrap().2, picking.choice()), (first.request, 3, Choice::Guess(3)));
        assert_eq!(picking.next_request(), None);
        // Clearing takes everything, and undoing that brings it back, the
        // answer with it.
        picking.click(0.6, 0.6, true);
        assert!(picking.current(), "the same click, the same answer");
        picking.clear();
        assert!(picking.clicks().is_empty() && picking.shown().is_none());
        picking.undo();
        assert_eq!(picking.clicks().len(), 2);
        assert!(picking.current() && picking.next_request().is_none());
        // With another size under it, the second click is asked again.
        picking.undo();
        picking.step_guess(-1);
        picking.click(0.6, 0.6, true);
        let again = picking.next_request().unwrap();
        assert!(again.before.as_ref() == Some(&four(1).guesses[2].low));
    }

    #[test]
    fn guesses_are_stepped_through_by_the_share_they_cover() {
        let mut picking = ready();
        picking.click(0.5, 0.5, true);
        // By share: guess 1 (0.1), 0 (0.25), 2 (0.3), 3 (0.6).
        reply(&mut picking, four(1));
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
        // Not while a further click awaits its answer.
        picking.click(0.6, 0.5, true);
        assert!(!picking.can_step(1));
        picking.step_guess(1);
        assert_eq!(picking.shown().unwrap().2, 1);
    }

    #[test]
    fn guesses_that_are_nearly_the_same_mask_are_one_size() {
        let mut picking = ready();
        picking.click(0.5, 0.5, true);
        // As on the frog: guesses 0 and 2 the whole frog, 3 the frog and
        // the leaf. The model's choice is 2; "larger" goes past 0 to 3.
        reply(&mut picking, answer(&[0.218, 0.132, 0.217, 0.56], &[0.94, 0.94, 1.01, 0.75], 1));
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
        let ask = picking.next_request().unwrap();
        assert_eq!(ask.clicks, [Click::on(0.5, 0.5)]);
        assert!(picking.take().is_none(), "no answer yet");
        picking.answered(7, ask.request, Ok(four(1)));
        picking.step_guess(-1);
        let Some(Used::Guess(used)) = picking.take() else { panic!("a guess to use") };
        assert_eq!((used.ticket, used.guess, used.rect, used.width, used.height), (7, 0, Some([100, 0, 200, 100]), 200, 100));
        // Held while the mask is made: no clicks, strokes, undo or second use.
        assert!(picking.using());
        picking.click(0.1, 0.1, true);
        picking.stroke(0.1, 0.1, 0.05, true);
        picking.undo();
        assert_eq!((picking.clicks().len(), picking.marks().strokes.len()), (1, 0));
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
        let ask = picking.next_request().unwrap();
        picking.recrop(8, Some([0.5, 0.0, 1.0, 1.0]), Some([100, 0, 200, 100]));
        assert!(matches!(picking.sight, Sight::Seeing { .. }));
        assert_eq!(picking.clicks(), [Click::not(0.8, 0.5)]);
        assert_eq!(picking.marks().sizes.len(), 1);
        assert_eq!(picking.part(), [0.5, 0.0, 1.0, 1.0]);
        assert!(!picking.can_undo());
        // The old request's answer is let go; nothing is asked without a
        // click on the object.
        picking.answered(7, ask.request, Ok(answer(&[0.5], &[0.5], 1)));
        picking.sight = Sight::Ready(0.0);
        assert!(picking.shown().is_none() && picking.next_request().is_none());
        picking.click(0.5, 0.5, true);
        let ask = picking.next_request().unwrap();
        assert_eq!(ask.clicks, [Click::not(0.6, 0.5), Click::on(0.5, 0.5)]);
    }

    #[test]
    fn brush_strokes_are_marks_undone_whole_and_usable_alone() {
        // The right half of a 200 x 100 image is seen.
        let mut picking = Picking::new(Target::Subject, 7, 1, (200, 100), Some([0.5, 0.0, 1.0, 1.0]), Some([100, 0, 200, 100]));
        picking.sight = Sight::Ready(0.7);
        assert!(!picking.usable());
        picking.stroke_to(0.5, 0.5);
        assert!(picking.marks().strokes.is_empty(), "no stroke was begun");
        let before = picking.edits();
        picking.stroke(0.5, 0.5, 0.1, true);
        picking.stroke_to(0.5, 0.5);
        picking.stroke_to(1.0, 0.5);
        picking.stroke_to(1.4, 0.5);
        assert!(picking.edits() > before);
        // In the whole image's shares, the brush a tenth of the part's
        // longer side (100 pixels), which is a twentieth of the image's.
        let [stroke] = picking.marks().strokes.as_slice() else { panic!("one stroke") };
        assert_eq!((stroke.points.as_slice(), stroke.radius, stroke.keep), ([[0.75, 0.5], [1.0, 0.5]].as_slice(), 0.05, true));
        picking.end_stroke();
        picking.stroke_to(0.2, 0.2);
        assert_eq!(picking.marks().strokes[0].points.len(), 2, "the brush was lifted");
        picking.stroke(0.2, 0.2, 0.1, false);
        assert!(picking.stroking());
        // With no click on the object, the strokes are what is used.
        assert!(picking.usable() && picking.next_request().is_none());
        // Each stroke is undone as one change.
        picking.undo();
        assert_eq!(picking.marks().strokes.len(), 1);
        assert!(!picking.stroking());
        picking.undo();
        assert!(picking.marks().is_empty() && !picking.usable());
        picking.stroke(0.5, 0.5, 0.1, true);
        assert!(matches!(picking.take(), Some(Used::Painted)));
        assert!(picking.using());
    }

    #[test]
    fn the_picture_shows_what_use_would_keep() {
        // A 200 x 100 image, drawn 1024 x 512.
        let mut picking = ready();
        assert_eq!(picking.picture_size(), (1024, 512));
        assert!(picking.covered(None).is_none() && picking.kept(None).is_none());
        picking.click(0.1, 0.5, true);
        // The guess in use covers the left three tenths.
        reply(&mut picking, four(1));
        let covered = picking.covered(None).unwrap();
        let at = |inside: &[bool], x: usize, y: usize| inside[y * 1024 + x];
        let kept = picking.kept(Some(&covered)).unwrap();
        assert!(at(&kept, 300, 256) && !at(&kept, 312, 256) && at(&kept, 5, 5) && at(&kept, 300, 511));
        assert_eq!(kept.iter().filter(|&&k| k).count(), 308 * 512);
        // A stroke paints a part in, and another a part out, of whatever
        // the model answers: a brush of 51 pixels on the picture.
        picking.stroke(0.75, 0.5, 0.05, true);
        picking.stroke(0.1, 0.5, 0.05, false);
        let kept = picking.kept(Some(&covered)).unwrap();
        assert!(at(&kept, 768, 256) && at(&kept, 768, 300) && !at(&kept, 768, 320) && !at(&kept, 830, 256));
        assert!(!at(&kept, 102, 256) && !at(&kept, 140, 256) && at(&kept, 160, 256) && at(&kept, 102, 100));
        // The mask already there, when it is kept, shows under them: here
        // the image's right quarter.
        let under = SubjectMask::new(200, 100, (0..200 * 100).map(|i| if i % 200 >= 150 { 1.0 } else { 0.0 }).collect()).unwrap();
        let both = picking.covered(Some(&under)).unwrap();
        let kept = picking.kept(Some(&both)).unwrap();
        assert!(at(&kept, 900, 10) && at(&kept, 768, 10) && !at(&kept, 760, 10) && at(&kept, 300, 10));
        // With no click at all, the strokes alone over it.
        picking.clear();
        picking.stroke(0.5, 0.5, 0.05, true);
        let alone = picking.kept(None).unwrap();
        assert!(at(&alone, 512, 256) && !at(&alone, 300, 256) && !at(&alone, 900, 10));
        let over = picking.kept(picking.covered(Some(&under)).as_ref()).unwrap();
        assert!(at(&over, 512, 256) && at(&over, 900, 10));
    }

    #[test]
    fn a_picking_is_taken_up_again_where_it_was_left() {
        let mut picking = ready();
        picking.click(0.5, 0.5, true);
        reply(&mut picking, four(1));
        picking.click(0.2, 0.5, false);
        reply(&mut picking, four(2));
        picking.stroke(0.8, 0.5, 0.05, true);
        let kept = picking.keep();
        assert_eq!(kept.marks(), picking.marks());

        // Opened again within the same crop, it shows its answer without
        // asking, and a further click starts from that answer.
        let mut again = Picking::new(Target::Subject, 9, 1, (200, 100), None, None);
        again.resume(&kept);
        again.sight = Sight::Ready(0.0);
        assert_eq!(again.marks(), picking.marks());
        assert!(again.current() && again.usable() && again.can_undo());
        assert_eq!(again.next_request(), None);
        assert_eq!(again.shown().unwrap().2, 0);
        again.click(0.6, 0.5, true);
        let ask = again.next_request().unwrap();
        assert_eq!(ask.clicks.len(), 3);
        assert!(ask.before.as_ref() == Some(&four(2).guesses[0].low));
        // What was done before it was kept can be undone too: the click,
        // then the stroke. Undone past the answer kept, the clicks are
        // asked about again in turn from the first.
        again.answered(9, ask.request, Ok(four(3)));
        again.undo();
        assert!(again.current() && again.marks().strokes.len() == 1);
        again.undo();
        assert!(again.current() && again.marks().strokes.is_empty());
        again.undo();
        assert_eq!(again.clicks().len(), 1);
        let ask = again.next_request().unwrap();
        assert_eq!((ask.clicks.len(), &ask.before), (1, &None));

        // Within another crop, the clicks inside it are asked about anew,
        // and the strokes stay.
        let mut cropped = Picking::new(Target::Subject, 10, 1, (200, 100), Some([0.4, 0.0, 1.0, 1.0]), Some([80, 0, 200, 100]));
        cropped.resume(&kept);
        cropped.sight = Sight::Ready(0.5);
        assert_eq!(cropped.clicks(), [Click::on(0.5, 0.5)]);
        assert_eq!((cropped.marks().sizes.len(), cropped.marks().strokes.len()), (1, 1));
        assert!(!cropped.current() && !cropped.can_undo());
        let ask = cropped.next_request().unwrap();
        assert_eq!((ask.clicks.len(), &ask.before), (1, &None));
    }

    #[test]
    fn the_edge_of_the_mask_is_drawn_light_inside_and_dark_outside() {
        // A 6 x 3 picture, its middle two columns in the mask.
        let inside: Vec<bool> = (0..18).map(|i| (2..4).contains(&(i % 6))).collect();
        use Drawn::{Outside as O, RimInside as I, RimOutside as R};
        assert_eq!(drawn(&inside, 6, 1), [O, R, I, I, R, O].repeat(3));
        // A wider line reaches further out, and in.
        assert_eq!(drawn(&inside, 6, 2), [R, R, I, I, R, R].repeat(3));
        let wide: Vec<bool> = (0..10).map(|i| i >= 3).collect();
        assert_eq!(drawn(&wide, 10, 2)[..8], [O, R, R, I, I, Drawn::Inside, Drawn::Inside, Drawn::Inside]);
        // All in, or all out, there is no edge.
        assert!(drawn(&[true; 6], 3, 2).iter().all(|&d| d == Drawn::Inside));
        assert!(drawn(&[false; 6], 3, 2).iter().all(|&d| d == Drawn::Outside));
    }
}
