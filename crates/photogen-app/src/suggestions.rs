//! Suggesting filament sets for what is on screen, through the core's own
//! ranking (`photogen suggest`): the image, the crop in force and, for a
//! cutout, the subject.

use std::sync::Arc;

use photogen_core::cutout::SubjectMask;
use photogen_core::filament::{Filament, Library};
use photogen_core::job::{Mode, Settings};
use photogen_core::optics::EstimateParams;
use photogen_core::raster::LinearImage;
use photogen_core::recipe::StackConfig;
use photogen_core::suggest::{Advice, IMAGINED, PURCHASE_SEEDS, SuggestOptions, buying, suggest};

use crate::schedule::DEBOUNCE_S;

/// How many of the best sets the screen lists.
pub const SHOWN: usize = 8;

/// How many of a maker's filaments the screen lists as worth buying.
pub const BOUGHT_SHOWN: usize = 5;

/// What the user asks for.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ask {
    /// Filaments every set must hold, by label.
    pub required: Vec<String>,
    /// Consider only the filaments marked as owned (and those required).
    pub owned_only: bool,
    /// Filaments per set.
    pub set_size: usize,
    /// Also say what could be bought: which one filament the user does not
    /// have would improve their best set most. Asked only of owned
    /// filaments, since it is those a bought one joins.
    #[serde(default)]
    pub buy: bool,
}

impl Ask {
    /// The usual question: sets of one filament per tool, from those owned.
    pub fn new(tools: usize) -> Self {
        Self { required: Vec::new(), owned_only: true, set_size: tools, buy: false }
    }

    /// Whether what could be bought is asked for and can be answered.
    pub fn buying(&self) -> bool {
        self.buy && self.owned_only
    }
}

/// One ranking, everything the core is given.
#[derive(Clone)]
pub struct SuggestJob {
    /// Handed back with the result, to tell which inputs it came from.
    pub ticket: u64,
    pub library: Vec<Filament>,
    pub candidates: Vec<usize>,
    pub image: Arc<LinearImage>,
    pub config: StackConfig,
    pub options: SuggestOptions,
    /// Whether to say what could be bought as well.
    pub buy: bool,
    /// The filaments offered to buy: a maker's published list, less what
    /// the user has. Empty unless `buy`.
    pub offered: Vec<Filament>,
}

/// A filament of a suggested set that the user does not have: one to buy,
/// or a kind of filament to look for.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bought {
    /// Its label among the set's members.
    pub label: String,
    /// How much lower the set's score is than the best set of the user's
    /// own filaments.
    pub gain: f32,
    /// A color and TD to look for from any maker, not a product.
    pub imagined: bool,
    pub color: [u8; 3],
    pub td_mm: f64,
    /// For an imagined one: the offered filaments most like it, each with
    /// its TD.
    pub like: Vec<String>,
}

/// A filament of a suggested set, as the screen shows it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Member {
    pub label: String,
    pub name: String,
    pub color: [u8; 3],
    pub measured: bool,
}

/// A suggested set.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Suggested {
    /// In library order.
    pub set: Vec<Member>,
    /// The label of the filament that makes the base.
    pub base: String,
    /// Mean color error over the small sample the set was judged on.
    pub score: f32,
    /// The member the user does not have, when the set is advice on what
    /// to buy; such sets come after the sets of their own filaments.
    #[serde(default)]
    pub buy: Option<Bought>,
}

impl Suggested {
    pub fn measured(&self) -> usize {
        self.set.iter().filter(|m| m.measured).count()
    }
}

impl SuggestJob {
    /// The ranking asked for of `image` as `settings` would print it: its
    /// crop and, when the print is cut out to it, its subject. Filaments are
    /// judged as a flat print with the settings' layers.
    pub fn new(
        library: &Library,
        ask: &Ask,
        image: Arc<LinearImage>,
        settings: &Settings,
        keep: Option<&SubjectMask>,
    ) -> Result<Self, String> {
        let required = ask
            .required
            .iter()
            .filter_map(|label| library.filaments.iter().position(|f| f.label() == *label))
            .collect::<Vec<_>>();
        let candidates: Vec<usize> = (0..library.filaments.len())
            .filter(|&i| !ask.owned_only || library.filaments[i].owned || required.contains(&i))
            .collect();
        if candidates.is_empty() {
            return Err("No filament in the library is marked as yours. Untick Owned only to rank all of them.".into());
        }
        let options = SuggestOptions {
            set_size: ask.set_size,
            results: SHOWN,
            required,
            crop: settings.crop,
            keep: if settings.cutout { keep.cloned() } else { None },
            ..SuggestOptions::default()
        };
        let config = Settings { mode: Mode::Flat, ..settings.clone() }.stack_config();
        let buy = ask.buying();
        let offered = if buy { photogen_io::start::polymaker().to_buy(&library.filaments) } else { Vec::new() };
        Ok(Self { ticket: 0, library: library.filaments.clone(), candidates, image, config, options, buy, offered })
    }

    /// Ranks the sets. This is the slow part, run off the screen's thread.
    pub fn run(&self) -> Result<Vec<Suggested>, String> {
        let params = EstimateParams::default();
        // What could be bought starts from more of the best sets than are shown.
        let shown = self.options.results;
        let options = SuggestOptions { results: if self.buy { shown.max(PURCHASE_SEEDS) } else { shown }, ..self.options.clone() };
        let found = suggest(&self.library, &self.candidates, &self.image, &self.config, &params, &options).map_err(|e| e.to_string())?;
        let member = |f: &Filament| Member { label: f.label(), name: f.name.clone(), color: f.color, measured: f.measured.is_some() };
        let mut list: Vec<Suggested> = found
            .iter()
            .take(shown)
            .map(|s| Suggested {
                set: s.filaments.iter().map(|&i| member(&self.library[i])).collect(),
                base: self.library[s.base].label(),
                score: s.mean_error,
                buy: None,
            })
            .collect();
        if self.buy {
            let advice = buying(&self.library, &self.candidates, &found, &self.offered, &self.image, &self.config, &params, &options, BOUGHT_SHOWN)
                .map_err(|e| e.to_string())?;
            let advised = |a: &Advice| {
                let imagined = a.filament.brand == IMAGINED;
                let new = match imagined {
                    true => Member { label: format!("A {}", a.filament.name), name: format!("a {}", a.filament.name), color: a.filament.color, measured: false },
                    false => member(&a.filament),
                };
                let mut set: Vec<Member> = a.purchase.with.iter().map(|&i| member(&self.library[i])).collect();
                let base = a.purchase.base.map_or(new.label.clone(), |i| self.library[i].label());
                let like = a.like.iter().map(|&i| format!("{} (TD {})", self.offered[i].label(), self.offered[i].td_mm)).collect();
                let buy = Bought { label: new.label.clone(), gain: a.gain, imagined, color: a.filament.color, td_mm: a.filament.td_mm, like };
                set.push(new);
                Suggested { set, base, score: a.purchase.mean_error, buy: Some(buy) }
            };
            list.extend(advice.imagined.iter().chain(&advice.real).map(advised));
        }
        Ok(list)
    }
}

/// A ranking and the inputs it was made from.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ranked<K> {
    pub key: K,
    pub result: Result<Vec<Suggested>, String>,
    pub seconds: f64,
}

/// When filament sets are ranked again: while the suggestions are open,
/// a moment after the image, crop, subject, library or options last
/// changed, one ranking at a time. A ranking cannot be stopped part way;
/// one whose inputs changed, or that ends after the suggestions were
/// closed, is let go and its result dropped.
#[derive(Clone, Debug)]
pub struct Suggesting<K> {
    pub ask: Ask,
    open: bool,
    /// What a ranking would be made from now, if one can be.
    wanted: Option<K>,
    changed_at: f64,
    running: Option<(u64, K)>,
    shown: Option<Ranked<K>>,
}

impl<K: Clone + PartialEq> Suggesting<K> {
    pub fn new(tools: usize) -> Self {
        Self { ask: Ask::new(tools), open: false, wanted: None, changed_at: 0.0, running: None, shown: None }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the suggestions; the first ranking starts at once.
    pub fn open(&mut self) {
        self.open = true;
        self.changed_at = f64::NEG_INFINITY;
    }

    /// Whether the inputs have been still long enough to rank them.
    fn settled(&self, now: f64) -> bool {
        now - self.changed_at >= DEBOUNCE_S
    }

    /// Closes them, letting go of what was ranked and of a ranking still
    /// running.
    pub fn close(&mut self) {
        self.open = false;
        self.shown = None;
    }

    /// What a ranking would be made from at `now`; `None` when none can be.
    pub fn want(&mut self, key: Option<K>, now: f64) {
        if key != self.wanted {
            self.wanted = key;
            self.changed_at = now;
        }
    }

    /// The inputs to rank now, if a ranking is due: the suggestions are
    /// open, none is running, what is shown is of other inputs, and they
    /// have been still for a moment.
    pub fn due(&self, now: f64) -> Option<K> {
        let wanted = self.wanted.as_ref()?;
        let done = self.shown.as_ref().is_some_and(|s| s.key == *wanted);
        (self.open && self.running.is_none() && !done && self.settled(now)).then(|| wanted.clone())
    }

    /// Seconds until a ranking will be due, for waking the screen then.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let wanted = self.wanted.as_ref()?;
        let done = self.shown.as_ref().is_some_and(|s| s.key == *wanted);
        (self.open && self.running.is_none() && !done).then(|| (self.changed_at + DEBOUNCE_S - now).clamp(0.0, DEBOUNCE_S))
    }

    pub fn start(&mut self, ticket: u64, key: K) {
        self.running = Some((ticket, key));
    }

    /// The ranking started with `ticket` ended. It is shown if the
    /// suggestions are still open and its inputs are still the wanted ones.
    pub fn arrived(&mut self, ticket: u64, result: Result<Vec<Suggested>, String>, seconds: f64) {
        let Some((_, key)) = self.running.take_if(|(t, _)| *t == ticket) else {
            return;
        };
        if self.open && self.wanted.as_ref() == Some(&key) {
            self.shown = Some(Ranked { key, result, seconds });
        }
    }

    /// Whether a ranking is running, wanted or not.
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the running ranking is of inputs that have since changed,
    /// so it will be let go when it ends.
    pub fn abandoned(&self) -> bool {
        self.running.as_ref().is_some_and(|(_, key)| self.wanted.as_ref() != Some(key))
    }

    pub fn shown(&self) -> Option<&Ranked<K>> {
        self.shown.as_ref()
    }

    /// Whether what is shown was ranked from inputs that have changed.
    pub fn stale(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| self.wanted.as_ref() != Some(&s.key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pictures::tests::{filaments, image, middle};

    #[test]
    fn rankings_follow_the_inputs_one_at_a_time_and_only_while_open() {
        let mut s = Suggesting::<u32>::new(4);
        s.want(Some(1), 0.0);
        assert_eq!(s.due(10.0), None, "nothing is ranked until the suggestions are opened");
        s.open();
        assert_eq!(s.due(10.0), Some(1), "opening ranks at once");
        s.start(7, 1);
        assert_eq!(s.due(10.0), None, "one at a time");
        s.arrived(7, Ok(Vec::new()), 1.0);
        assert_eq!(s.shown().map(|r| r.key), Some(1));
        assert_eq!(s.due(11.0), None, "what is shown is current");

        // A change waits a moment; a ranking of changed inputs is let go.
        s.want(Some(2), 12.0);
        assert!(s.stale());
        assert_eq!(s.due(12.1), None);
        assert_eq!(s.due(12.0 + DEBOUNCE_S + 0.01), Some(2));
        s.start(8, 2);
        s.want(Some(3), 13.0);
        assert!(s.abandoned());
        s.arrived(8, Ok(Vec::new()), 1.0);
        assert_eq!(s.shown().map(|r| r.key), Some(1), "the let-go ranking is not shown");
        assert_eq!(s.due(14.0), Some(3));

        // Closing lets go of the list and of a ranking still running.
        s.start(9, 3);
        s.close();
        s.arrived(9, Ok(Vec::new()), 1.0);
        assert!(s.shown().is_none() && !s.running());
        s.arrived(99, Ok(Vec::new()), 1.0);
        // With no inputs to rank, nothing is due.
        s.open();
        s.want(None, 20.0);
        assert_eq!(s.due(30.0), None);
    }

    fn library() -> Library {
        let mut filaments = filaments();
        filaments[3].owned = false;
        filaments[1].measured = Some(filaments[1].estimated_optics(&EstimateParams::default()));
        Library { filaments }
    }

    #[test]
    fn a_ranking_judges_what_would_be_printed() {
        let library = library();
        let image = Arc::new(image(60, 45));
        let settings = Settings { crop: Some([0.5, 0.0, 1.0, 1.0]), ..Settings::default() };
        let ask = Ask { set_size: 2, ..Ask::new(4) };
        let job = SuggestJob::new(&library, &ask, image.clone(), &settings, Some(&middle(60, 45))).unwrap();
        // Owned only: the unowned cyan is left out. The crop is judged, and
        // the mask only for a cutout.
        assert_eq!(job.candidates, [0, 1, 2]);
        assert_eq!(job.options.crop, Some([0.5, 0.0, 1.0, 1.0]));
        assert!(job.options.keep.is_none());
        let cut = Settings { cutout: true, ..settings.clone() };
        assert!(SuggestJob::new(&library, &ask, image.clone(), &cut, Some(&middle(60, 45))).unwrap().options.keep.is_some());

        // A required filament is a candidate even when not owned.
        let required = Ask { required: vec!["Test Cyan".into()], ..ask.clone() };
        let job = SuggestJob::new(&library, &required, image.clone(), &settings, None).unwrap();
        assert_eq!((job.candidates.clone(), job.options.required.clone()), (vec![0, 1, 2, 3], vec![3]));
        let found = job.run().unwrap();
        assert_eq!(found.len(), 3, "three sets of two hold the cyan");
        assert!(found.iter().all(|s| s.set.iter().any(|m| m.label == "Test Cyan")));
        assert!(found.windows(2).all(|w| w[0].score <= w[1].score));
        assert!(found.iter().all(|s| s.set.iter().any(|m| m.label == s.base)));
        // How many of a set are measured is there to weigh it by.
        let with_white = found.iter().find(|s| s.set.iter().any(|m| m.name == "White")).unwrap();
        assert_eq!(with_white.measured(), 1);

        let none_owned = Library { filaments: library.filaments.iter().map(|f| Filament { owned: false, ..f.clone() }).collect() };
        assert!(SuggestJob::new(&none_owned, &ask, image.clone(), &settings, None).is_err());
        // The core's refusals come back as words, not a panic.
        let too_many = Ask { set_size: 9, ..ask };
        assert!(SuggestJob::new(&library, &too_many, image, &settings, None).unwrap().run().is_err());
    }

    #[test]
    fn asking_what_to_buy_adds_sets_holding_one_filament_the_user_lacks() {
        let library = Library { filaments: filaments() };
        let image = Arc::new(image(60, 45));
        let settings = Settings::default();
        let plain = Ask { set_size: 2, ..Ask::new(4) };
        let asked = Ask { buy: true, ..plain.clone() };
        let job = SuggestJob::new(&library, &asked, image.clone(), &settings, None).unwrap();
        assert!(job.buy && !job.offered.is_empty() && job.offered.iter().all(|f| !f.owned));
        let list = job.run().unwrap();

        // Their own sets come first and are those of the plain question.
        let own: Vec<Suggested> = list.iter().filter(|s| s.buy.is_none()).cloned().collect();
        let unasked = SuggestJob::new(&library, &plain, image.clone(), &settings, None).unwrap();
        assert!(!unasked.buy && unasked.offered.is_empty());
        assert_eq!(own, unasked.run().unwrap());
        assert_eq!(list[..own.len()], own[..]);

        // Then kinds of filament to look for, then the maker's, each set
        // with one member that is not theirs and its gain on their best.
        let bought: Vec<&Suggested> = list[own.len()..].iter().collect();
        let imagined = bought.iter().take_while(|s| s.buy.as_ref().unwrap().imagined).count();
        assert!(imagined > 0 && bought.len() == imagined + BOUGHT_SHOWN, "{} and {imagined}", bought.len());
        assert!(bought[imagined..].iter().all(|s| !s.buy.as_ref().unwrap().imagined));
        for s in &bought {
            let b = s.buy.as_ref().unwrap();
            assert_eq!(s.set.len(), 2);
            assert_eq!(s.set.iter().filter(|m| m.label == b.label).count(), 1, "{}", b.label);
            assert!(library.filaments.iter().all(|f| f.label() != b.label));
            assert!((b.gain - (own[0].score - s.score)).abs() < 1e-6);
            assert_eq!(b.imagined, !b.like.is_empty());
        }
        assert!(bought[imagined..].windows(2).all(|w| w[0].score <= w[1].score));

        // It is asked of what they have: not with the whole library.
        let whole = Ask { owned_only: false, ..asked };
        assert!(!SuggestJob::new(&library, &whole, image, &settings, None).unwrap().buy);
    }
}
