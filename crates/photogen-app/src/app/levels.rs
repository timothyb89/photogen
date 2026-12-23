//! Objects on levels in the planning screen: each chosen object, or part
//! of one, stands on a flat sheet of its own height, as cut paper in a
//! diorama. A level is made by clicking the object in the picking view, and
//! may be built from several picks; the list gives each a name and a
//! height, lays them down in order (a later one over an earlier one where
//! they overlap), and says what their heights cost in tool changes. The
//! levels go to the planning job as `Settings::levels` and `Maps::objects`,
//! as `simulate --level` gives them, and travel together, names, heights
//! and masks, in one levels file (`photogen_io::levels`).
//!
//! A level may have filaments of its own, in place of the print's: where
//! it stands clear of the colors of every level below it, the print pauses
//! under it for them to be put in. They are chosen by label, as the print's
//! are, travel by label in the levels file, and reach the planning job as
//! `simulate --levels` gives them: appended after the print's own, with
//! `Settings::print_set` saying how many are the print's.

use photogen_core::filament::Filament;
use photogen_core::levels::{Level, layers_with_color};
use photogen_io::levels::{SavedLevel, SavedSet};

use super::*;
use crate::host::LevelsOut;
use crate::pick::{ForLevel, Kept, Target};
use crate::pictures::level_color;
use crate::ui::icon::Icon;
use crate::ui::theme::{self, color};
use crate::ui::{self, Kind, NumberField, Section};

/// The tallest a level may be set, in mm.
pub(super) const MAX_LEVEL_MM: f64 = 10.0;

/// How far a new level stands above the highest one so far, in mm: the
/// height the frog's leaf and frog were first planned a step apart at.
const LEVEL_STEP_MM: f64 = 1.0;

/// How strong a level's tint is over the photo while picking, where its
/// mask is sure.
const PICKING_TINT_ALPHA: f32 = 110.0;

/// The longest side of a level's tint over the photo while picking.
const TINT_SIDE: usize = 512;

/// One object on a level of its own, as the screen keeps it.
pub(super) struct Row {
    /// Stays with the level as it is moved, so that a picking for it finds it.
    id: u64,
    name: String,
    height_mm: f64,
    /// The size of the whole image, as its PNG would read.
    mask: SubjectMask,
    /// The crop it was last picked within, if it was picked here.
    picked_within: Option<Option<[f64; 4]>>,
    /// What its mask was picked with, while it is the mask picked whole:
    /// "Pick again…" opens with it.
    pick: Option<Kept>,
    /// The file it was opened from.
    file: Option<PathBuf>,
    /// Its mask tinted in its color, for drawing over the photo while
    /// picking; made when first drawn.
    tint: Option<TextureHandle>,
    /// Its own filaments, by label, with its base and those never on top;
    /// none chosen when it is planned with the print's.
    own: Choice,
    /// Whether the panel offers its own filaments to choose, though none is
    /// chosen yet: until one is, it is planned with the print's.
    own_shown: bool,
}

impl Row {
    /// Its own filaments as a levels file holds them, if it has any.
    fn own_set(&self) -> Option<SavedSet> {
        let own = &self.own;
        (!own.chosen.is_empty()).then(|| SavedSet {
            filaments: own.chosen.clone(),
            base: own.chosen.iter().find(|label| own.is_base(label)).cloned(),
            cover: own.cover.iter().filter(|label| own.is_chosen(label)).cloned().collect(),
        })
    }
}

/// The levels on screen, bottom first.
#[derive(Default)]
pub(super) struct Levels {
    rows: Vec<Row>,
    next_id: u64,
    /// Shows the picture of the levels once a plan with them arrives.
    show_when_planned: bool,
    /// What the panel last said, and whether it was a failure.
    said: Option<(bool, String)>,
    /// The level whose details are shown under the list, by id. Not
    /// remembered between runs.
    selected: Option<u64>,
    /// Opens the selected level's filaments and scrolls them into view the
    /// next time the panel is drawn.
    reveal: bool,
}

impl Levels {
    /// The levels as the planning job takes them, as `simulate --levels`
    /// reads them from a levels file: each level's own filaments are found
    /// in `library` by label and appended to `set`, the print's own, where
    /// it does not have them, and named by their positions in it.
    pub(super) fn for_job(&self, library: &Library, set: &mut Vec<Filament>) -> Result<Vec<Level>, String> {
        // Only names, heights and filaments are read; a stand-in mask
        // spares copying each level's, the size of the photo, every frame.
        let blank = SubjectMask::new(1, 1, vec![0.0]).expect("a one-pixel mask is a mask");
        let saved: Vec<SavedLevel> = self
            .rows
            .iter()
            .map(|r| SavedLevel { filaments: r.own_set(), ..SavedLevel::new(r.name.clone(), r.height_mm, blank.clone()) })
            .collect();
        photogen_io::levels::with_filaments(&saved, library, set).map_err(|e| format!("{e:#}"))
    }

    /// Their masks, in the same order.
    pub(super) fn masks(&self) -> Vec<SubjectMask> {
        self.rows.iter().map(|r| r.mask.clone()).collect()
    }

    /// The levels in order, by id, each with whether it has filaments of
    /// its own where `own` asks; no level has where it does not.
    pub(super) fn sets(&self, own: bool) -> Vec<(u64, bool)> {
        self.rows.iter().map(|r| (r.id, own && !r.own.chosen.is_empty())).collect()
    }

    /// How much of every part of the picture is printed with the own
    /// filaments of the level `of`, by id, or with the print's when none,
    /// for suggestions to judge that part alone: `sets` are the levels as
    /// [`Self::sets`] gave them, and `within` the subject of a print cut
    /// out to it. None when the whole picture counts alike.
    pub(super) fn printed_by(&self, of: Option<u64>, sets: &[(u64, bool)], within: Option<&SubjectMask>) -> Option<SubjectMask> {
        let objects: Vec<(&SubjectMask, bool)> =
            sets.iter().filter_map(|&(id, own)| self.position(id).map(|i| (&self.rows[i].mask, own))).collect();
        let of = of.and_then(|id| sets.iter().filter(|(id, _)| self.position(*id).is_some()).position(|&(other, _)| other == id));
        photogen_core::levels::printed_by(&objects, of, within)
    }

    /// Whether any level has filaments of its own.
    pub(super) fn any_own(&self) -> bool {
        self.rows.iter().any(|r| !r.own.chosen.is_empty())
    }

    fn push(&mut self, name: String, height_mm: f64, mask: SubjectMask, picked_within: Option<Option<[f64; 4]>>, file: Option<PathBuf>) {
        self.next_id += 1;
        let height_mm = height_mm.clamp(0.0, MAX_LEVEL_MM);
        let own = Choice::default();
        self.rows.push(Row { id: self.next_id, name, height_mm, mask, picked_within, pick: None, file, tint: None, own, own_shown: false });
        // A level just made is the one the user works on next.
        self.selected = Some(self.next_id);
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.rows.iter().position(|r| r.id == id)
    }

    /// The selected level's place in the list: the first when the one
    /// selected is gone, none when there are no levels.
    fn selected_index(&self) -> Option<usize> {
        self.selected.and_then(|id| self.position(id)).or_else(|| (!self.rows.is_empty()).then_some(0))
    }

    /// A name for a new level not already taken.
    fn new_name(&self) -> String {
        (self.rows.len() + 1..).map(|n| format!("Level {n}")).find(|name| self.rows.iter().all(|r| &r.name != name)).expect("names run on")
    }

    /// The height a new level is given: a step above the highest so far.
    fn new_height(&self) -> f64 {
        self.rows.iter().map(|r| r.height_mm).fold(0.0, f64::max) + LEVEL_STEP_MM
    }
}

/// `mask` tinted in `color`, shrunk to fit `side` on its longest side, each
/// pixel's opacity how much of the mask it covers.
fn tint_image(mask: &SubjectMask, color: [u8; 3], side: usize) -> ColorImage {
    let scale = (side as f64 / mask.width.max(mask.height) as f64).min(1.0);
    let (w, h) = (((mask.width as f64 * scale).round() as usize).max(1), ((mask.height as f64 * scale).round() as usize).max(1));
    let (mut sums, mut counts) = (vec![0f32; w * h], vec![0u32; w * h]);
    for y in 0..mask.height {
        let row = y * h / mask.height * w;
        for x in 0..mask.width {
            let at = row + x * w / mask.width;
            sums[at] += mask.coverage[y * mask.width + x];
            counts[at] += 1;
        }
    }
    let pixels = sums
        .iter()
        .zip(&counts)
        .map(|(&s, &n)| Color32::from_rgba_unmultiplied(color[0], color[1], color[2], (s / n.max(1) as f32 * PICKING_TINT_ALPHA) as u8))
        .collect();
    ColorImage::new([w, h], pixels)
}

impl App {
    /// Opens the picking view to pick an object for a level: a new one, or
    /// one already there, to pick again or to add a part to.
    pub fn pick_level(&mut self, for_level: ForLevel) {
        self.pick(Target::Level(for_level));
    }

    /// How many levels there are.
    pub fn level_count(&self) -> usize {
        self.levels.rows.len()
    }

    /// The id of the level at `index`, bottom first, which stays with it as
    /// it moves.
    pub fn level_id(&self, index: usize) -> Option<u64> {
        self.levels.rows.get(index).map(|r| r.id)
    }

    /// Names the level at `index` and sets its height.
    pub fn set_level(&mut self, index: usize, name: &str, height_mm: f64) {
        if let Some(row) = self.levels.rows.get_mut(index) {
            row.name = name.to_string();
            row.height_mm = height_mm.clamp(0.0, MAX_LEVEL_MM);
        }
    }

    /// Lays the level at `index` down one place later, over the next, or
    /// one place earlier, under the one before.
    pub fn move_level(&mut self, index: usize, later: bool) {
        let to = if later { index + 1 } else { index.wrapping_sub(1) };
        if index < self.levels.rows.len() && to < self.levels.rows.len() {
            self.levels.rows.swap(index, to);
            self.rebuild_maps();
        }
    }

    /// Lays the level at `from` down at `to`, the levels between moving
    /// up or down a place to make room, as dragging its row does.
    pub fn move_level_to(&mut self, from: usize, to: usize) {
        let count = self.levels.rows.len();
        if from < count && to < count && from != to {
            let row = self.levels.rows.remove(from);
            self.levels.rows.insert(to, row);
            self.rebuild_maps();
        }
    }

    pub fn remove_level(&mut self, index: usize) {
        if index < self.levels.rows.len() {
            let row = self.levels.rows.remove(index);
            // The selection passes to the level that takes its place in the
            // list, or the one before it at the end.
            if self.levels.selected == Some(row.id) {
                let next = index.min(self.levels.rows.len().saturating_sub(1));
                self.levels.selected = self.levels.rows.get(next).map(|r| r.id);
            }
            self.rebuild_maps();
        }
    }

    /// The place in the list of the level whose details are shown, bottom
    /// first; none when there are no levels.
    pub fn selected_level(&self) -> Option<usize> {
        self.levels.selected_index()
    }

    /// Shows the details of the level at `index` under the list.
    pub fn select_level(&mut self, index: usize) {
        if let Some(row) = self.levels.rows.get(index) {
            self.levels.selected = Some(row.id);
        }
    }

    /// The levels on screen, bottom first, as a levels file holds them.
    pub fn levels_on_screen(&self) -> Vec<SavedLevel> {
        self.levels
            .rows
            .iter()
            .map(|r| SavedLevel { filaments: r.own_set(), ..SavedLevel::new(r.name.clone(), r.height_mm, r.mask.clone()) })
            .collect()
    }

    /// Gives the level at `index` filaments of its own, by label, `base`
    /// making its slab (the first when it is none of them); none plans it
    /// with the print's. At most as many are kept as the printer holds.
    pub fn set_level_filaments(&mut self, index: usize, labels: &[&str], base: Option<&str>) {
        let tools = self.settings.printer.filaments;
        if let Some(row) = self.levels.rows.get_mut(index) {
            row.own = Choice::default();
            for label in labels {
                row.own.toggle(label, tools);
            }
            if let Some(base) = base {
                row.own.set_base(base);
            }
        }
    }

    /// Adds the subject mask, the one the cutout uses, as one more level
    /// called "Subject", a step above the highest, whether or not the print
    /// is cut out: so that the subject found by "Find" can stand on a level
    /// of its own, with filaments of its own.
    pub fn subject_as_level(&mut self) {
        let Some((source, mask)) = &self.mask else { return };
        let (picked_within, file) = match source {
            MapSource::File(path) => (None, Some(path.clone())),
            MapSource::Made { crop, .. } => (Some(*crop), None),
        };
        let (mask, height) = (mask.clone(), self.levels.new_height());
        let name = match self.levels.rows.iter().any(|r| r.name == SUBJECT_LEVEL) {
            false => SUBJECT_LEVEL.to_string(),
            true => self.levels.new_name(),
        };
        self.levels.said = Some((false, format!("Added the subject as the level {name}, {height:.2} mm up. To give it separate filaments, choose Separate under Filaments below.")));
        self.levels.push(name, height, mask, picked_within, file);
        self.levels.show_when_planned = true;
        self.rebuild_maps();
    }

    /// The least height at which the level at `index` stands clear of the
    /// colors below it that it does not share filaments with, so that the
    /// printer holds what every layer needs, as the core works it out for
    /// the plan that would be made now; none when no plan can be made or no
    /// height up to the tallest print does.
    pub fn level_least_mm(&mut self) -> Vec<Option<f64>> {
        let count = self.levels.rows.len();
        match self.job_inputs() {
            Ok((_, job)) if job.settings.levels.len() == count => {
                (0..count).map(|i| job.settings.least_level_mm(&job.set, i)).collect()
            }
            _ => vec![None; count],
        }
    }

    /// Whether the level at `index` stands lower than `least_mm`, counted
    /// in the whole layers both are printed at.
    fn too_low(&self, index: usize, least_mm: f64) -> bool {
        let layer_mm = self.job_settings().layer_height_mm;
        let layers = |mm: f64| (mm / layer_mm).round();
        self.levels.rows.get(index).is_some_and(|r| layers(r.height_mm) < layers(least_mm))
    }

    /// Asks for a levels file, or a mask, to be read; it arrives as the
    /// screen polls.
    pub fn open_levels(&mut self, path: PathBuf) {
        self.host.load_levels(path);
    }

    /// Asks where to save every level, names, heights and masks, as one
    /// levels file, and saves it.
    pub fn save_levels(&mut self) {
        let stem = self.image.as_ref().map_or("photo".into(), |(p, _)| file_stem(p));
        self.host.save_levels(LevelsOut::File(self.levels_on_screen()), format!("{stem}-levels.json"));
    }

    /// Asks where to save the mask of the level at `index` as a PNG, the
    /// form `simulate --level` reads, and saves it.
    pub fn save_level_mask(&mut self, index: usize) {
        if let Some(row) = self.levels.rows.get(index) {
            let name: String = row.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
            self.host.save_levels(LevelsOut::Mask(row.mask.clone()), format!("{name}.png"));
        }
    }

    /// The name of the level a picking is for, if it is for one there.
    pub(super) fn level_name(&self, id: u64) -> Option<&str> {
        self.levels.position(id).map(|i| self.levels.rows[i].name.as_str())
    }

    /// What the level `id`'s mask was picked with, if it was picked whole
    /// here.
    pub(super) fn level_kept(&self, id: u64) -> Option<&Kept> {
        self.levels.position(id).and_then(|i| self.levels.rows[i].pick.as_ref())
    }

    /// The level `id`'s mask.
    pub(super) fn level_mask(&self, id: u64) -> Option<&SubjectMask> {
        self.levels.position(id).map(|i| &self.levels.rows[i].mask)
    }

    /// Takes a mask picked for a level, within `crop`: `mended` when it
    /// is the level's own with what was picked laid over it, and `kept`
    /// what it was picked with when it was picked whole.
    pub(super) fn level_picked(&mut self, for_level: ForLevel, mask: SubjectMask, crop: Option<[f64; 4]>, mended: bool, kept: Option<Kept>) {
        let picked = Some(crop);
        let at = match for_level {
            ForLevel::Replace(id) | ForLevel::Add(id) => self.levels.position(id),
            ForLevel::New => None,
        };
        match (for_level, at) {
            (ForLevel::Replace(_), Some(i)) => {
                let row = &mut self.levels.rows[i];
                (row.mask, row.picked_within, row.pick, row.tint) = (mask, picked, kept, None);
                self.levels.said = Some((false, format!("Picked {} again.", row.name)));
            }
            (ForLevel::Add(_), Some(i)) => {
                let row = &mut self.levels.rows[i];
                if mended {
                    (row.mask, row.picked_within, row.pick, row.tint) = (mask, picked, None, None);
                    self.levels.said = Some((false, format!("Touched up {}.", row.name)));
                } else {
                    let said = format!("{}'s mask is not the size of the photo, so the pick became a new level.", row.name);
                    let (name, height) = (self.levels.new_name(), self.levels.new_height());
                    self.levels.push(name, height, mask, picked, None);
                    self.levels.said = Some((true, said));
                }
            }
            // A new level, or one for a level removed while picking.
            _ => {
                let (name, height) = (self.levels.new_name(), self.levels.new_height());
                self.levels.said = Some((false, format!("Picked a new level, {height:.2} mm up. Name it and set its height below.")));
                self.levels.push(name, height, mask, picked, None);
                if let Some(row) = self.levels.rows.last_mut() {
                    row.pick = kept;
                }
            }
        }
        self.levels.show_when_planned = true;
        self.rebuild_maps();
    }

    /// Answers about levels read and written.
    pub(super) fn handle_levels(&mut self, event: Event) {
        match event {
            Event::Levels { path, levels } => {
                // A levels file is the whole set; a mask alone is one more.
                let whole = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
                let count = levels.len();
                self.take_levels(levels, &path, whole);
                let what = if count == 1 { "1 level".to_string() } else { format!("{count} levels") };
                self.levels.said = Some((false, format!("Opened {what} from {}.", file_name(&path))));
                self.levels.show_when_planned = true;
                self.rebuild_maps();
            }
            Event::LevelsSaved(result) => match result {
                Ok(path) => self.note(false, format!("Saved {}.", file_name(&path))),
                Err(e) => self.levels.said = Some((true, capitalize(&e))),
            },
            _ => {}
        }
    }

    /// Takes `levels` as read from the file at `path`, bottom first, in
    /// place of those on screen when they are the `whole` set, and after
    /// them otherwise.
    pub(super) fn take_levels(&mut self, levels: Vec<SavedLevel>, path: &Path, whole: bool) {
        if whole {
            self.levels.rows.clear();
            self.levels.said = None;
        }
        for level in levels {
            let own = level.filaments.map(|set| self.own_choice(set)).unwrap_or_default();
            self.levels.push(level.name, level.height_mm, level.mask, None, Some(path.to_path_buf()));
            if let Some(row) = self.levels.rows.last_mut() {
                row.own = own;
            }
        }
    }

    /// A level's own filaments from a levels file, as the screen chooses
    /// them: each name, which may be part of a label as on the command
    /// line, made the label it finds in the library, so that the list of
    /// filaments shows it chosen. A name the library does not have is kept
    /// as it is, and planning says so.
    fn own_choice(&self, set: SavedSet) -> Choice {
        let label = |query: String| match &self.library {
            Some(library) => library.find(&query).map_or(query, |i| library.filaments[i].label()),
            None => query,
        };
        Choice {
            chosen: set.filaments.into_iter().map(label).collect(),
            base: set.base.map(label),
            cover: set.cover.into_iter().map(label).collect(),
            border: None,
        }
    }

    /// Levels never come in with settings: they travel with their masks in
    /// a levels file. Settings that bring some have them taken out, with a
    /// note saying so, and with them how many of the filaments are the
    /// print's own, which the screen works out from the levels.
    pub(super) fn drop_levels_from_settings(&mut self) {
        self.settings.print_set = None;
        let count = self.settings.levels.len();
        if count > 0 {
            self.settings.levels.clear();
            self.note(false, format!("Left out {count} level(s) named in the settings. Open levels from a levels file, which holds their masks."));
        }
    }

    /// What the levels' heights cost in tool changes, in words, and
    /// whether it is worth a warning: levels further apart than a stack of
    /// color layers put their colors in printed layers of their own.
    pub fn level_cost_words(&self) -> Option<(String, bool)> {
        if self.levels.rows.is_empty() {
            return None;
        }
        let settings = self.job_settings();
        let config = settings.stack_config();
        let stack = config.color_layers.max(1);
        let layers = |mm: f64| (mm / config.layer_height_mm).round().max(0.0) as usize;
        let rises: Vec<usize> = std::iter::once(0).chain(self.levels.rows.iter().map(|r| layers(r.height_mm))).collect();
        let with_color = layers_with_color(&rises, stack);
        let texture = if settings.texture_mm > 0.0 && self.depth.is_some() { " Texture spreads the colors over more layers." } else { "" };
        if with_color == stack {
            return Some((format!("Every level's colors lie in the same {stack} printed layers, so the levels add no tool changes.{texture}"), false));
        }
        let times = with_color as f64 / stack as f64;
        let apart = stack as f64 * config.layer_height_mm;
        Some((
            format!(
                "Colors lie in {with_color} printed layers instead of {stack}, so expect about {times:.1} times the tool changes. \
                 Levels within {apart:.2} mm of each other share layers.{texture}"
            ),
            times >= 2.0,
        ))
    }

    /// The Levels panel: what can be done with all the levels, the list of
    /// them, bottom first, what they cost and what stops them printing as
    /// asked, then the selected level's details and its filaments.
    pub(super) fn levels_section(&mut self, ui: &mut Ui) {
        self.show_levels_when_planned();
        let unavailable = self.host.why_no_model(ModelUse::Pick);
        let free = self.making.is_none() && self.picking.is_none() && self.image.is_some() && unavailable.is_none();
        let why_not = match (&unavailable, &self.image) {
            (Some(why), _) => capitalize(why),
            (_, None) => "Open a photo first.".to_string(),
            _ if self.making.is_some() => "Wait for the model to finish, or stop it. Only one model runs at a time.".to_string(),
            _ => "Finish picking first. Only one model runs at a time.".to_string(),
        };
        self.levels_actions(ui, free, &why_not);
        if self.levels.rows.is_empty() {
            ui::notice(ui, Kind::Next, "Pick an object in the photo to make it a level.");
            self.levels_said(ui);
            return;
        }
        // Where a level stands too low for the printer to hold its colors'
        // filaments beside those of the colors below it, the least height
        // that clears them.
        let count = self.levels.rows.len();
        let least = if self.levels.any_own() { self.level_least_mm() } else { vec![None; count] };
        let low: Vec<Option<f64>> = least.iter().enumerate().map(|(i, mm)| mm.filter(|&mm| self.too_low(i, mm))).collect();
        let selected = self.levels.selected_index();
        let mut asked = None;
        self.levels_list(ui, selected, &low, &mut asked);
        ui.add_space(ui.spacing().item_spacing.y);
        ui::prop::toggle(
            ui,
            "Smooth edges",
            "Print the edges of levels, and a cutout's outline, as smooth curves instead of pixel steps. \
             The flat pictures here still show the steps.",
            &mut self.settings.smooth_outline,
        )
        .accessible_name("Smooth the levels' edges");
        self.levels_notices(ui);
        if let Some(i) = selected {
            self.level_details(ui, i, free, &why_not, low[i], &mut asked);
            self.level_filaments(ui, i, &mut asked);
        }
        self.answer_levels(asked);
    }

    /// Shows the picture of the levels once a plan with them is made.
    fn show_levels_when_planned(&mut self) {
        if self.levels.show_when_planned
            && let Some(shown) = &self.shown
            && shown.outcome.summary.pictures.has(Picture::Levels)
            && self.planned_and_current()
        {
            self.levels.show_when_planned = false;
            if self.left != Picture::Levels && self.right != Picture::Levels {
                self.left = Picture::Levels;
            }
        }
    }

    /// The panel's actions on all the levels: the two ways to make one, and
    /// the files of levels in a menu.
    fn levels_actions(&mut self, ui: &mut Ui, free: bool, why_not: &str) {
        let none = self.levels.rows.is_empty();
        ui.horizontal(|ui| {
            // With no levels yet, picking one is what the panel is for.
            let words = "Pick a level…";
            let button = if none && free { ui::button::primary(words) } else { egui::Button::new(words) };
            let pick = ui
                .add_enabled(free, button)
                .on_hover_text("Make a level by clicking an object in the photo. It lies over the levels already here.")
                .on_disabled_hover_text(why_not)
                .accessible_name("Pick a new level by clicking an object");
            if pick.clicked() {
                self.pick_level(ForLevel::New);
            }
            let subject = ui
                .add_enabled(self.mask.is_some(), egui::Button::new("Subject as a level"))
                .on_hover_text("Make the subject mask a level, whether or not the print is cut out to it.")
                .on_disabled_hover_text("Find, pick or open a subject mask in the Image panel first.")
                .accessible_name("Add the subject mask as a level");
            if subject.clicked() {
                self.subject_as_level();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let more = ui::button::icon(ui, Icon::More, "Open or save levels");
                egui::Popup::menu(&more).show(|ui| {
                    let open = ui
                        .button("Open levels or a mask…")
                        .on_hover_text("Open a levels file to replace these levels, or a mask to add as a level.")
                        .accessible_name("Open levels or a level's mask");
                    if open.clicked() {
                        self.host.pick(FileKind::Levels);
                    }
                    let save = ui
                        .add_enabled(!none, egui::Button::new("Save the levels…"))
                        .on_hover_text(
                            "Save every level, with its name, height, mask and filaments, in one file. \
                             Open it here again, or plan it with `photogen simulate --levels`.",
                        )
                        .on_disabled_hover_text("Make a level first.")
                        .accessible_name("Save the levels as a levels file");
                    if save.clicked() {
                        self.save_levels();
                    }
                });
            });
        });
    }

    /// The levels, one row each, bottom first: its color, its name, any
    /// filaments of its own, its height and its layers, the selected one
    /// marked. Clicking a row selects it; dragging it lays the level down
    /// at another place, over those before it and under those after.
    fn levels_list(&self, ui: &mut Ui, selected: Option<usize>, low: &[Option<f64>], asked: &mut Option<Asked>) {
        let layer_mm = self.job_settings().layer_height_mm;
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = theme::small_font();
        let measure = |text: &str, font: &egui::FontId| ui.painter().layout_no_wrap(text.to_string(), font.clone(), color::TEXT).size().x;
        // The columns, from the right: layers, then height, then the name
        // in what is left after the level's color.
        let inset = theme::PAD / 2.0;
        let gap = theme::PAD;
        let chip = theme::SMALL;
        let dot = (theme::SMALL * 0.7).round();
        let layers_width = measure("Layers", &small).max(measure("000", &body));
        let height_width = measure("Height", &small).max(measure("10.00 mm", &body));
        let width = ui.available_width();
        let dragging = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).map(|d| d.0);

        ui.scope(|ui| {
            // The rows touch, as the lines of one table.
            ui.spacing_mut().item_spacing.y = 0.0;
            let (head, _) = ui.allocate_exact_size(vec2(width, ui::table::HEADING), Sense::hover());
            let layers_right = head.right() - inset;
            let height_right = layers_right - layers_width - gap;
            let name_left = head.left() + inset + chip + gap;
            let name_right = height_right - height_width - gap;
            if ui.is_rect_visible(head) {
                let painter = ui.painter();
                let y = head.center().y;
                painter.text(pos2(name_left, y), egui::Align2::LEFT_CENTER, "Level", small.clone(), color::WEAK);
                painter.text(pos2(height_right, y), egui::Align2::RIGHT_CENTER, "Height", small.clone(), color::WEAK);
                painter.text(pos2(layers_right, y), egui::Align2::RIGHT_CENTER, "Layers", small.clone(), color::WEAK);
            }
            for (i, row) in self.levels.rows.iter().enumerate() {
                let number = i + 1;
                let chosen = selected == Some(i);
                let (rect, response) = ui.allocate_exact_size(vec2(width, ui::table::ROW), Sense::click_and_drag());
                let label = format!("Level {number}: {}, {:.2} mm", row.name, row.height_mm);
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, chosen, &label));
                response.dnd_set_drag_payload(Dragged(i));
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    let radius = egui::CornerRadius::same(theme::RADIUS);
                    let fill = match () {
                        _ if chosen => Some(color::ACCENT_FILL),
                        _ if dragging == Some(i) || (dragging.is_none() && response.hovered()) => Some(color::FIELD),
                        _ if i % 2 == 1 => Some(color::STRIPE),
                        _ => None,
                    };
                    if let Some(fill) = fill {
                        painter.rect_filled(rect, radius, fill);
                    }
                    let y = rect.center().y;
                    let [r, g, b] = level_color(number);
                    let swatch = Rect::from_center_size(pos2(rect.left() + inset + chip / 2.0, y), vec2(chip, chip));
                    painter.rect_filled(swatch, egui::CornerRadius::same(2), Color32::from_rgb(r, g, b));
                    let ink = if chosen { color::STRONG } else { color::TEXT };
                    // Its own filaments' colors, and a mark where it stands
                    // too low for them, at the end of its name.
                    let mut end = name_right;
                    if low[i].is_some() {
                        let at = pos2(end - dot / 2.0, y);
                        let up = [at + vec2(0.0, -dot / 2.0), at + vec2(dot / 2.0, dot / 2.0 - 1.0), at + vec2(-dot / 2.0, dot / 2.0 - 1.0)];
                        painter.add(egui::Shape::convex_polygon(up.to_vec(), color::WARN, egui::Stroke::NONE));
                        end -= dot + gap / 2.0;
                    }
                    for c in self.own_colors(&row.own).iter().rev() {
                        let at = Rect::from_center_size(pos2(end - dot / 2.0, y), vec2(dot, dot));
                        painter.rect_filled(at, egui::CornerRadius::same(2), Color32::from_rgb(c[0], c[1], c[2]));
                        end -= dot + 2.0;
                    }
                    let mut job = egui::text::LayoutJob::simple_singleline(row.name.clone(), body.clone(), ink);
                    job.wrap = egui::text::TextWrapping::truncate_at_width((end - gap / 2.0 - name_left).max(0.0));
                    let galley = painter.layout_job(job);
                    painter.galley(pos2(name_left, y - galley.size().y / 2.0), galley, ink);
                    painter.text(pos2(height_right, y), egui::Align2::RIGHT_CENTER, format!("{:.2} mm", row.height_mm), body.clone(), ink);
                    let layers = if layer_mm > 0.0 { (row.height_mm / layer_mm).round().max(0.0) } else { 0.0 };
                    painter.text(pos2(layers_right, y), egui::Align2::RIGHT_CENTER, format!("{layers}"), body.clone(), color::WEAK);
                }
                let response = match low[i] {
                    Some(mm) => response.on_hover_text(format!("Too low for separate filaments. Raise it to {mm:.2} mm to clear the colors below.")),
                    None => response,
                };
                if response.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if response.clicked() || response.drag_started() {
                    *asked = Some(Asked::Select(i));
                }
                // Held over this row, the dragged one goes before it from
                // its upper half and after it from its lower half.
                let to = |from: usize| {
                    let pointer = ui.ctx().pointer_interact_pos()?;
                    let before = pointer.y < rect.center().y;
                    let slot = if before { i } else { i + 1 };
                    let to = if slot > from { slot - 1 } else { slot };
                    Some((to, if before { rect.top() } else { rect.bottom() }))
                };
                if let Some(from) = response.dnd_hover_payload::<Dragged>()
                    && let Some((to, y)) = to(from.0)
                    && to != from.0
                {
                    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(2.0, color::ACCENT));
                }
                if let Some(from) = response.dnd_release_payload::<Dragged>()
                    && let Some((to, _)) = to(from.0)
                    && to != from.0
                {
                    *asked = Some(Asked::MoveTo(from.0, to));
                }
            }
        });
    }

    /// What the panel says of all the levels: that this mode leaves them
    /// out, what their heights cost, a refusal to plan them, and what was
    /// last done.
    fn levels_notices(&self, ui: &mut Ui) {
        if self.settings.mode != Mode::Flat {
            ui::notice(ui, Kind::Warning, "Only flat prints have levels. This print leaves them out.");
        } else if let Some((words, warn)) = self.level_cost_words() {
            ui::notice(ui, if warn { Kind::Warning } else { Kind::Note }, &words)
                .on_hover_text("Tool changes happen in the layers that hold color. Levels far apart each need separate color layers.");
        }
        // A refusal of levels with filaments of their own is said here too,
        // where the heights that would cure it are set, and in full.
        if self.levels.any_own()
            && let Some(error) = &self.plan_error
        {
            ui::notice(ui, Kind::Error, &format!("Cannot plan this print: {error}"));
        }
        self.levels_said(ui);
    }

    /// What was last done to the levels, or what failed.
    fn levels_said(&self, ui: &mut Ui) {
        if let Some((error, said)) = &self.levels.said {
            ui::notice(ui, if *error { Kind::Error } else { Kind::Done }, said);
        }
    }

    /// The level at `index`, selected: its name, height and place in the
    /// order, where its mask came from, and what can be done with it.
    /// `low` is the least height that clears the colors below it, where it
    /// stands lower.
    fn level_details(&mut self, ui: &mut Ui, index: usize, free: bool, why_not: &str, low: Option<f64>, asked: &mut Option<Asked>) {
        let layer_mm = self.job_settings().layer_height_mm;
        let crop = self.settings.crop;
        let holder = self.settings.printer.holder().to_string();
        let count = self.levels.rows.len();
        let number = index + 1;
        let body = egui::TextStyle::Body.resolve(ui.style());
        let layers_width = ui.painter().layout_no_wrap("000 layers".to_string(), body, color::TEXT).size().x;
        let row = &mut self.levels.rows[index];
        let title = if row.name.trim().is_empty() { format!("Level {number}") } else { row.name.clone() };
        let id = row.id;
        ui.add_space(ui.spacing().item_spacing.y);
        Section::new("level", &title).show(ui, |ui| {
            ui.push_id(("level", id), |ui| {
                ui::prop::row(ui, "Name", "Name the level for the statistics and the levels file.", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut row.name).desired_width(f32::INFINITY)).accessible_name(format!("Name of level {number}"));
                });
                ui::prop::row(ui, "Height", "Raise the level this far above the ground, in whole layers.", |ui| {
                    let layers = if layer_mm > 0.0 { (row.height_mm / layer_mm).round().max(0.0) } else { 0.0 };
                    let words = if layers == 1.0 { "1 layer".to_string() } else { format!("{layers} layers") };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_sized([layers_width, theme::ROW], egui::Label::new(RichText::new(words).color(color::WEAK)).selectable(false));
                        let mut field = NumberField::new(&mut row.height_mm, 0.0..=MAX_LEVEL_MM).suffix(" mm").decimals(2);
                        if layer_mm > 0.0 {
                            field = field.step(layer_mm);
                        }
                        ui.add(field).accessible_name(format!("Height of level {number} in mm"));
                    });
                });
                if let Some(mm) = low {
                    ui::prop::note(ui, Kind::Warning, "Too low for separate filaments.");
                    ui::prop::row(ui, "", "", |ui| {
                        let raise = ui
                            .button(format!("Raise to {mm:.2} mm"))
                            .on_hover_text(format!(
                                "Set the lowest height that clears the colors below. Any lower, and its colors share layers with more filaments than the {holder}s hold."
                            ))
                            .accessible_name(format!("Raise level {number} to {mm:.2} mm"));
                        if raise.clicked() {
                            *asked = Some(Asked::Raise(index, mm));
                        }
                    });
                }
                ui::prop::row(ui, "Order", "Later levels lie over earlier ones where they overlap. You can also drag a row of the list.", |ui| {
                    ui.add_enabled_ui(index > 0, |ui| {
                        let up = ui::button::icon(ui, Icon::Up, "Move earlier, under the level before it").accessible_name(format!("Earlier level {number}"));
                        if up.clicked() {
                            *asked = Some(Asked::Earlier(index));
                        }
                    });
                    ui.add_enabled_ui(index + 1 < count, |ui| {
                        let down = ui::button::icon(ui, Icon::Down, "Move later, over the level after it").accessible_name(format!("Later level {number}"));
                        if down.clicked() {
                            *asked = Some(Asked::Later(index));
                        }
                    });
                    ui.add(egui::Label::new(RichText::new(format!("{number} of {count}")).color(color::WEAK)).selectable(false));
                });
                let (name, whole) = match &row.file {
                    Some(path) => (Some(file_name(path)), Some(path.display().to_string())),
                    None => (None, None),
                };
                ui::file::row(ui, "Mask", "", name.as_deref(), whole.as_deref(), "made here", |ui| {
                    let save = ui
                        .button("Save…")
                        .on_hover_text("Save this level's mask as a PNG, for `photogen simulate --level MASK:MM`.")
                        .accessible_name(format!("Save… level {number}"));
                    if save.clicked() {
                        *asked = Some(Asked::Save(index));
                    }
                });
                if let Some(within) = row.picked_within
                    && within != crop
                {
                    ui::prop::note(ui, Kind::Warning, "Picked within another crop. Pick it again to fit this one.");
                }
                ui.horizontal(|ui| {
                    let again = match row.pick {
                        Some(_) => "Pick this level's object again, in place of its mask. The view opens with the clicks and strokes it was picked with.",
                        None => "Pick this level's object again, in place of its mask.",
                    };
                    let response = ui
                        .add_enabled(free, egui::Button::new("Pick again…"))
                        .on_hover_text(again)
                        .on_disabled_hover_text(why_not)
                        .accessible_name(format!("Pick again… level {number}"));
                    if response.clicked() {
                        *asked = Some(Asked::Again(index));
                    }
                    let response = ui
                        .add_enabled(free, egui::Button::new("Touch up…"))
                        .on_hover_text("Add another object or part to this level's mask, or paint parts in or out with the brush.")
                        .on_disabled_hover_text(why_not)
                        .accessible_name(format!("Touch up… level {number}"));
                    if response.clicked() {
                        *asked = Some(Asked::Add(index));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let remove = ui.button("Remove").on_hover_text("Delete this level.").accessible_name(format!("Remove level {number}"));
                        if remove.clicked() {
                            *asked = Some(Asked::Remove(index));
                        }
                    });
                });
            });
        });
    }

    /// The selected level's filaments: the print's, or its own, chosen from
    /// the library as the print's are, with its base and those never on top.
    fn level_filaments(&mut self, ui: &mut Ui, index: usize, asked: &mut Option<Asked>) {
        let tools = self.settings.printer.filaments;
        let holder = self.settings.printer.holder().to_string();
        // Asked for from elsewhere, the section opens, and is scrolled to
        // below.
        let reveal = std::mem::take(&mut self.levels.reveal);
        if reveal {
            let id = ui.make_persistent_id(("section", "level filaments"));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
            state.set_open(true);
            state.store(ui.ctx());
        }
        let top = ui.cursor().top();
        let row = &self.levels.rows[index];
        let mut own = row.own_shown || !row.own.chosen.is_empty();
        let mut chose = None;
        Section::new("level filaments", "Filaments").show(ui, |ui| {
            let choices = [
                (false, "Shared", "Print this level with the filaments chosen in the Filaments panel."),
                (true, "Separate", "Print this level with a separate set of filaments, loaded at a pause."),
            ];
            if ui::prop::choice(ui, "Print with", "", &mut own, &choices) {
                *asked = Some(Asked::Own(index, own));
            }
            if !own {
                return;
            }
            ui::notice(
                ui,
                Kind::Note,
                &format!(
                    "Choose up to {tools}, one per {holder}, and the one that makes its base. \
                     The print pauses to load them where this level clears the colors below."
                ),
            );
            let suggest = ui
                .add_enabled(self.image.is_some(), egui::Button::new("Suggest…"))
                .on_hover_text("Rank sets of your filaments by how well they print this level.")
                .on_disabled_hover_text("Open a photo first.")
                .accessible_name(format!("Suggest filaments for {}", row.name));
            if suggest.clicked() {
                *asked = Some(Asked::Suggest(index));
            }
            if row.own.chosen.is_empty() {
                ui::notice(ui, Kind::Next, "Tick its filaments below. Until then, it prints with the shared filaments.");
            }
            match &self.library {
                Some(library) => chose = choose_filaments(ui, library, &row.own, tools, None, true, &format!("{}: ", row.name)),
                None => {
                    ui::notice(ui, Kind::Note, "Reading the library…");
                }
            }
        });
        if reveal {
            let shown = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top());
            ui.scroll_to_rect(shown, None);
        }
        if let Some(chose) = chose {
            chose.apply(&mut self.levels.rows[index].own, tools);
        }
    }

    /// Does what the panel was asked, once it is drawn.
    fn answer_levels(&mut self, asked: Option<Asked>) {
        let Some(asked) = asked else { return };
        match asked {
            Asked::Select(i) => self.select_level(i),
            Asked::MoveTo(from, to) => {
                self.select_level(from);
                self.move_level_to(from, to);
            }
            Asked::Earlier(i) => self.move_level(i, false),
            Asked::Later(i) => self.move_level(i, true),
            Asked::Again(i) => {
                if let Some(id) = self.level_id(i) {
                    self.pick_level(ForLevel::Replace(id));
                }
            }
            Asked::Add(i) => {
                if let Some(id) = self.level_id(i) {
                    self.pick_level(ForLevel::Add(id));
                }
            }
            Asked::Save(i) => self.save_level_mask(i),
            Asked::Remove(i) => self.remove_level(i),
            Asked::Raise(i, mm) => {
                if let Some(row) = self.levels.rows.get_mut(i) {
                    row.height_mm = mm.clamp(0.0, MAX_LEVEL_MM);
                }
            }
            Asked::Own(i, true) => {
                self.own_labels(i);
                if let Some(row) = self.levels.rows.get_mut(i) {
                    row.own_shown = true;
                }
            }
            Asked::Own(i, false) => {
                if let Some(row) = self.levels.rows.get_mut(i) {
                    (row.own, row.own_shown) = (Choice::default(), false);
                }
            }
            Asked::Suggest(i) => {
                if let Some(id) = self.level_id(i) {
                    self.open_level_suggestions(id);
                }
            }
        }
    }

    /// The colors of a level's own filaments, in the order chosen; gray for
    /// a name the library does not have.
    fn own_colors(&self, own: &Choice) -> Vec<[u8; 3]> {
        own.chosen
            .iter()
            .map(|label| self.library.as_ref().and_then(|l| l.filaments.iter().find(|f| f.label() == *label)).map_or([128, 128, 128], |f| f.color))
            .collect()
    }

    /// Makes the names of the own filaments of the level at `index`, as a
    /// levels file opened before the library was read gave them, the
    /// library's labels, so that its list shows them chosen.
    fn own_labels(&mut self, index: usize) {
        if let Some(set) = self.levels.rows.get(index).and_then(Row::own_set) {
            let own = self.own_choice(set);
            self.levels.rows[index].own = own;
        }
    }

    /// Shows the own filaments of the level at `index` to choose: the level
    /// is selected, the dock opens on the levels, and its filaments are
    /// offered and scrolled into view.
    pub fn choose_level_filaments(&mut self, index: usize) {
        let Some(id) = self.level_id(index) else { return };
        self.own_labels(index);
        self.levels.rows[index].own_shown = true;
        self.levels.selected = Some(id);
        self.levels.reveal = true;
        self.dock = Some(Dock::Levels);
    }

    /// Shows each level's filaments as they are planned: one with none of
    /// its own chosen shows the print's again.
    pub fn close_level_filaments(&mut self) {
        self.levels.reveal = false;
        for row in &mut self.levels.rows {
            row.own_shown = false;
        }
    }

    /// Drawn with the screen's floating windows every frame. A level's own
    /// filaments are chosen in the Levels panel, so there is no window to
    /// draw.
    pub(super) fn level_filaments_window(&mut self, _ctx: &egui::Context) {}

    /// The name and mask of a level, and its own filaments, by its id.
    pub(super) fn level_parts(&self, id: u64) -> Option<(&str, &SubjectMask, &Choice)> {
        self.levels.position(id).map(|i| {
            let row = &self.levels.rows[i];
            (row.name.as_str(), &row.mask, &row.own)
        })
    }

    /// The own filaments of the level `id`, to change.
    pub(super) fn level_own_mut(&mut self, id: u64) -> Option<&mut Choice> {
        self.levels.position(id).map(|i| &mut self.levels.rows[i].own)
    }

    /// Each level's tint over the photo while picking, in its color: all of
    /// them but the one being picked again or touched up, which shows as
    /// what the mask would keep.
    pub(super) fn level_tints(&mut self, ctx: &egui::Context) -> Vec<TextureHandle> {
        let hidden = match self.picking.as_ref().map(|p| p.target) {
            Some(Target::Level(ForLevel::Replace(id) | ForLevel::Add(id))) => Some(id),
            _ => None,
        };
        let mut tints = Vec::new();
        for (i, row) in self.levels.rows.iter_mut().enumerate() {
            if Some(row.id) == hidden {
                continue;
            }
            let tint = row.tint.get_or_insert_with(|| {
                ctx.load_texture(format!("level tint {}", row.id), tint_image(&row.mask, level_color(i + 1), TINT_SIDE), TextureOptions::LINEAR)
            });
            tints.push(tint.clone());
        }
        tints
    }
}

/// What the panel was asked to do, with the place in the list of the level
/// it was asked of, done once drawing is over.
enum Asked {
    Select(usize),
    /// From one place to another, by dragging its row.
    MoveTo(usize, usize),
    Earlier(usize),
    Later(usize),
    Again(usize),
    Add(usize),
    Save(usize),
    Remove(usize),
    /// To the least height, in mm, at which it stands clear.
    Raise(usize, f64),
    /// With filaments of its own, or the print's.
    Own(usize, bool),
    Suggest(usize),
}

/// The place in the list of the level whose row is being dragged.
struct Dragged(usize);

/// What a level made from the subject mask is called.
const SUBJECT_LEVEL: &str = "Subject";

#[cfg(test)]
mod tests {
    use super::super::tests::{Calls, answer, frame, planned, started};
    use super::*;
    use crate::pick::Sight;

    fn mask(width: usize, height: usize, on: impl Fn(usize, usize) -> bool) -> SubjectMask {
        SubjectMask::new(width, height, (0..width * height).map(|i| if on(i % width, i / width) { 1.0 } else { 0.0 }).collect()).unwrap()
    }

    /// Picks for `for_level` as the host would answer: the photo seen, a
    /// click answered, and `mask` made from the guess used.
    fn pick(ctx: &egui::Context, app: &mut App, calls: &std::rc::Rc<std::cell::RefCell<Calls>>, time: f64, for_level: ForLevel, mask: SubjectMask) {
        app.pick_level(for_level);
        let ticket = app.picking().expect("the picking view opened").ticket();
        answer(calls, Event::PickSeen { ticket, result: Ok(0.5) });
        frame(ctx, app, time);
        assert!(matches!(app.picking().unwrap().sight, Sight::Ready(_)));
        app.pick_click(0.5, 0.5, true);
        frame(ctx, app, time + 0.01);
        let (_, request, _) = calls.borrow().pick_asks.last().cloned().expect("the click asked about");
        let answer_to = crate::pick::tests::answer(&[0.3, 0.1, 0.4, 0.6], &[0.9, 0.8, 0.95, 0.7], 1);
        answer(calls, Event::PickAnswered { ticket, request, result: Ok((answer_to, 0.05)) });
        frame(ctx, app, time + 0.02);
        app.use_pick();
        assert!(calls.borrow().pick_uses.last().is_some_and(|u| u.ticket == ticket));
        answer(calls, Event::PickMade { ticket, result: Ok(mask) });
        frame(ctx, app, time + 0.03);
        assert!(app.picking().is_none(), "the view closes when the mask arrives");
    }

    fn with_click_model(calls: &std::rc::Rc<std::cell::RefCell<Calls>>) {
        calls.borrow_mut().cached = vec![&photogen_models::OBJECT_ENCODER, &photogen_models::OBJECT_DECODER];
    }

    #[test]
    fn levels_picked_by_clicking_are_planned_in_order_with_their_names_and_heights() {
        let (ctx, mut app, calls) = started();
        with_click_model(&calls);
        frame(&ctx, &mut app, 0.0);
        let left = mask(60, 45, |x, _| x < 30);
        let middle = mask(60, 45, |x, y| (20..40).contains(&x) && (10..35).contains(&y));
        pick(&ctx, &mut app, &calls, 0.1, ForLevel::New, left.clone());
        pick(&ctx, &mut app, &calls, 0.2, ForLevel::New, middle.clone());
        assert_eq!(app.level_count(), 2);
        // Each new level a step above the last, under a name of its own.
        let on_screen = app.levels_on_screen();
        assert_eq!(on_screen.iter().map(|l| (l.name.as_str(), l.height_mm)).collect::<Vec<_>>(), [("Level 1", 1.0), ("Level 2", 2.0)]);
        app.set_level(0, "leaf", 1.04);
        app.set_level(1, "frog", 2.0);

        frame(&ctx, &mut app, 1.0);
        frame(&ctx, &mut app, 1.5);
        let job = calls.borrow().jobs.last().cloned().expect("planned");
        assert_eq!(job.settings.levels, [Level::named(1.04, "leaf"), Level::named(2.0, "frog")]);
        assert_eq!(job.maps.objects, [left.clone(), middle.clone()]);
        // The screen's own settings carry no levels: they are not saved
        // or remembered with them.
        assert!(app.remembered().settings.levels.is_empty());

        // Planned as any plan: the statistics name the levels, and the
        // picture of them is shown once the plan arrives.
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.6);
        frame(&ctx, &mut app, 1.7);
        let report = app.report().unwrap();
        assert!(report.levels.as_ref().unwrap().contains("; leaf ") && report.levels.as_ref().unwrap().contains("; frog "));
        assert_eq!(app.left, Picture::Levels);

        // Laid down the other way round, the masks go in that order.
        app.move_level(1, false);
        frame(&ctx, &mut app, 2.0);
        frame(&ctx, &mut app, 2.5);
        let job = calls.borrow().jobs.last().cloned().unwrap();
        assert_eq!(job.settings.levels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["frog", "leaf"]);
        assert_eq!(job.maps.objects, [middle, left.clone()]);
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 2.6);
        // Removed, the ground takes its place.
        app.remove_level(0);
        frame(&ctx, &mut app, 3.0);
        frame(&ctx, &mut app, 3.5);
        let job = calls.borrow().jobs.last().cloned().unwrap();
        assert_eq!((job.settings.levels.len(), job.maps.objects.clone()), (1, vec![left]));
    }

    #[test]
    fn a_level_made_opens_the_levels_beside_the_pictures() {
        let (ctx, mut app, calls) = started();
        with_click_model(&calls);
        for step in 0..3 {
            frame(&ctx, &mut app, f64::from(step) * 0.01);
        }
        assert_eq!(app.dock(), None);
        pick(&ctx, &mut app, &calls, 0.1, ForLevel::New, mask(60, 45, |x, _| x < 30));
        frame(&ctx, &mut app, 1.0);
        assert_eq!(app.dock(), Some(Dock::Levels), "its row and what can be done with it are in view");
        // Closed, the dock stays closed while the levels are as they were.
        app.set_levels_open(false);
        frame(&ctx, &mut app, 1.1);
        frame(&ctx, &mut app, 1.2);
        assert_eq!(app.dock(), None);
        // Another level opens it again, on the levels though it last showed the statistics.
        app.set_statistics_open(true);
        frame(&ctx, &mut app, 1.3);
        pick(&ctx, &mut app, &calls, 1.4, ForLevel::New, mask(60, 45, |x, y| (20..40).contains(&x) && (10..35).contains(&y)));
        frame(&ctx, &mut app, 2.0);
        assert_eq!(app.dock(), Some(Dock::Levels));
    }

    #[test]
    fn a_level_is_built_from_several_picks_and_picked_again_in_place() {
        let (ctx, mut app, calls) = started();
        with_click_model(&calls);
        frame(&ctx, &mut app, 0.0);
        let left = mask(60, 45, |x, _| x < 20);
        let right = mask(60, 45, |x, _| x >= 40);
        pick(&ctx, &mut app, &calls, 0.1, ForLevel::New, left.clone());
        let id = app.level_id(0).unwrap();
        pick(&ctx, &mut app, &calls, 0.2, ForLevel::Add(id), right.clone());
        assert_eq!(app.level_count(), 1, "a part added is the same level");
        let both = &app.levels_on_screen()[0].mask;
        assert!((0..60 * 45).all(|p| both.coverage[p] == left.coverage[p].max(right.coverage[p])));
        // Picked again, the new mask takes the old one's place.
        pick(&ctx, &mut app, &calls, 0.3, ForLevel::Replace(id), right.clone());
        assert_eq!(app.levels_on_screen()[0].mask, right);
        assert_eq!(app.level_count(), 1);
        // A picking for a level removed meanwhile makes a level of its own.
        app.remove_level(0);
        pick(&ctx, &mut app, &calls, 0.4, ForLevel::Add(id), left);
        assert_eq!(app.level_count(), 1);
    }

    #[test]
    fn a_level_picked_whole_opens_again_as_it_was_left_and_is_touched_up_with_the_brush() {
        let (ctx, mut app, calls) = started();
        with_click_model(&calls);
        frame(&ctx, &mut app, 0.0);
        let left = mask(60, 45, |x, _| x < 20);
        pick(&ctx, &mut app, &calls, 0.1, ForLevel::New, left.clone());
        let id = app.level_id(0).unwrap();
        // Picked again, the view has the click it was picked with and the
        // model's answer to it.
        app.pick_level(ForLevel::Replace(id));
        let ticket = app.picking().unwrap().ticket();
        answer(&calls, Event::PickSeen { ticket, result: Ok(0.0) });
        frame(&ctx, &mut app, 0.2);
        let asked = calls.borrow().pick_asks.len();
        assert!(app.picking().unwrap().clicks().len() == 1 && app.picking().unwrap().current());
        frame(&ctx, &mut app, 0.3);
        assert_eq!(calls.borrow().pick_asks.len(), asked, "nothing is asked again");
        app.cancel_picking();

        // Touched up with the brush alone: what it has stays, a part is
        // painted in and a part out, a brush of six pixels.
        app.pick_level(ForLevel::Add(id));
        assert!(app.picking().unwrap().marks().is_empty());
        app.pick_brush = 0.1;
        app.pick_stroke(&[[0.8, 0.5]], true);
        app.pick_stroke(&[[0.1, 0.5]], false);
        app.use_pick();
        assert!(app.picking().is_none());
        let touched = &app.levels_on_screen()[0].mask;
        let at = |x: usize, y: usize| touched.coverage[y * 60 + x];
        assert_eq!((at(48, 22), at(6, 22), at(6, 5), at(30, 5)), (1.0, 0.0, 1.0, 0.0));
        assert_eq!(app.level_count(), 1);
        // It is no longer what the click alone made: picking it again
        // starts afresh.
        assert!(app.level_kept(id).is_none());
        app.pick_level(ForLevel::Replace(id));
        assert!(app.picking().unwrap().marks().is_empty());
    }

    #[test]
    fn levels_open_from_a_file_save_as_one_and_relief_leaves_them_out() {
        let (ctx, mut app, calls) = started();
        let saved = |name: &str, height_mm, on: fn(usize, usize) -> bool| SavedLevel::new(name, height_mm, mask(60, 45, on));
        let levels = vec![saved("leaf", 1.0, |x, _| x < 30), saved("frog", 2.0, |x, _| x >= 30)];
        app.open_levels("frog-levels.json".into());
        assert_eq!(calls.borrow().level_loads, [PathBuf::from("frog-levels.json")]);
        answer(&calls, Event::Levels { path: "frog-levels.json".into(), levels: levels.clone() });
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.levels_on_screen(), levels);
        // A mask alone is one level more; a levels file takes the place of
        // what is there.
        answer(&calls, Event::Levels { path: "stone.png".into(), levels: vec![saved("stone", 1.0, |_, y| y < 5)] });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.level_count(), 3);
        answer(&calls, Event::Levels { path: "frog-levels.json".into(), levels: levels.clone() });
        frame(&ctx, &mut app, 0.2);
        assert_eq!(app.levels_on_screen(), levels);

        // Saved as one levels file named after the photo, and each mask alone.
        app.save_levels();
        app.save_level_mask(1);
        {
            let calls = calls.borrow();
            assert_eq!(calls.level_saves[0], (LevelsOut::File(levels.clone()), "frog-levels.json".to_string()));
            assert_eq!(calls.level_saves[1], (LevelsOut::Mask(levels[1].mask.clone()), "frog.png".to_string()));
        }

        // Settings brought in with levels have them taken out, said so.
        let loaded = Settings { levels: vec![Level::at(3.0)], ..Settings::default() };
        answer(&calls, Event::Settings(Box::new(loaded)));
        frame(&ctx, &mut app, 0.3);
        assert!(app.settings.levels.is_empty() && app.level_count() == 2);

        // In relief the levels are left out, and the print plans.
        app.settings_mut().mode = Mode::Relief;
        frame(&ctx, &mut app, 0.35);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs.last().cloned().unwrap();
        assert_eq!(job.settings.mode, Mode::Relief);
        assert!(job.settings.levels.is_empty());
    }

    #[test]
    fn the_tool_changes_levels_cost_are_said_where_their_heights_are_set() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        assert!(app.level_cost_words().is_none());
        let levels = (0..2).map(|i| SavedLevel::new(format!("{i}"), 1.0, mask(60, 45, |x, _| x < 30))).collect();
        answer(&calls, Event::Levels { path: "levels.json".into(), levels });
        frame(&ctx, &mut app, 0.1);
        // The frog's heights: 1 and 2 mm, three bands of five layers.
        app.set_level(0, "leaf", 1.0);
        app.set_level(1, "frog", 2.0);
        let (words, warn) = app.level_cost_words().unwrap();
        assert!(words.starts_with("Colors lie in 15 printed layers instead of 5, so expect about 3.0 times the tool changes"), "{words}");
        assert!(warn);
        // Within a stack of each other, they share printed layers.
        app.set_level(0, "leaf", 0.16);
        app.set_level(1, "frog", 0.32);
        let (words, warn) = app.level_cost_words().unwrap();
        assert!(words.starts_with("Colors lie in 9 printed layers instead of 5, so expect about 1.8 times"), "{words}");
        assert!(!warn);
        app.set_level(0, "leaf", 0.0);
        app.set_level(1, "frog", 0.0);
        assert!(app.level_cost_words().unwrap().0.contains("add no tool changes"));
    }

    /// A screen whose library also has red and blue, printing with cyan
    /// and black as `started` does.
    fn started_with_six() -> (egui::Context, App, std::rc::Rc<std::cell::RefCell<Calls>>) {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        answer(&calls, super::super::tests::own_library(crate::report::tests::six()));
        frame(&ctx, &mut app, 0.05);
        (ctx, app, calls)
    }

    /// The job planned once the screen has settled after `time`.
    fn job_after(ctx: &egui::Context, app: &mut App, calls: &std::rc::Rc<std::cell::RefCell<Calls>>, time: f64) -> crate::host::Job {
        frame(ctx, app, time);
        frame(ctx, app, time + 0.5);
        calls.borrow().jobs.last().cloned().expect("planned")
    }

    #[test]
    fn a_level_with_filaments_of_its_own_is_planned_as_simulate_plans_its_levels_file() {
        let (ctx, mut app, calls) = started_with_six();
        // A levels file whose level names its filaments as the command line
        // would, by parts of their labels, red making its slab.
        let own = SavedSet { filaments: vec!["white".into(), "Test Red".into(), "blue".into()], base: Some("red".into()), cover: Vec::new() };
        let opened = SavedLevel { filaments: Some(own), ..SavedLevel::new("top", 0.96, crate::pictures::tests::middle(60, 45)) };
        answer(&calls, Event::Levels { path: "own-levels.json".into(), levels: vec![opened] });
        let job = job_after(&ctx, &mut app, &calls, 1.0);

        // On screen, and saved, by whole labels.
        let on_screen = app.levels_on_screen();
        let labels = |names: &[&str]| names.iter().map(|n| format!("Test {n}")).collect::<Vec<_>>();
        assert_eq!(
            on_screen[0].filaments,
            Some(SavedSet { filaments: labels(&["White", "Red", "Blue"]), base: Some("Test Red".into()), cover: Vec::new() })
        );

        // What `simulate --levels FILE --filaments cyan,"test black"` makes
        // of the saved file: the print's two, then the level's three.
        let library = Library { filaments: crate::report::tests::six() };
        let saved = photogen_io::levels::levels_from_json(&photogen_io::levels::levels_json(&on_screen)).unwrap();
        let mut set: Vec<_> = ["cyan", "test black"].iter().map(|q| library.filaments[library.find(q).unwrap()].clone()).collect();
        let levels = photogen_io::levels::with_filaments(&saved, &library, &mut set).unwrap();
        assert_eq!(job.set, set);
        assert_eq!(job.set.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Cyan", "Black", "White", "Red", "Blue"]);
        assert_eq!(job.settings.levels, levels);
        assert_eq!(job.settings.print_set, Some(2));
        let objects: Vec<SubjectMask> = saved.into_iter().map(|l| l.mask).collect();
        assert_eq!(job.maps.objects, objects);

        // Planned, it pauses once, and the statistics say so; exported, the
        // file is the one the same job makes beside the screen.
        let result = planned(&job);
        answer(&calls, result);
        frame(&ctx, &mut app, 1.6);
        let report = app.report().unwrap().clone();
        assert!(report.sets[0].starts_with("Filaments of top: White, Red, Blue; "), "{:?}", report.sets);
        assert!(report.level_errors.as_ref().unwrap().starts_with("Mean color error vs source image by level: the ground "));
        assert_eq!(report.pauses.len(), 1, "{:?}", report.lines());
        let outcome = app.outcome().unwrap();
        let mine = outcome.planned.as_ref().unwrap().export(&outcome.set, "frog", false).unwrap();
        let small = Settings { width_mm: 16.0, ..job.settings.clone() };
        let theirs = photogen_core::job::run(&job.image, &job.maps, &set, &small).unwrap().export(&set, "frog", false).unwrap();
        assert_eq!(mine.threemf, theirs.threemf);
        assert!(mine.sheet.is_some());

        // The same print's filaments with no level of its own make the job
        // they always made: the print's two alone.
        app.set_level_filaments(0, &[], None);
        let plain = job_after(&ctx, &mut app, &calls, 3.0);
        assert_eq!(plain.set.len(), 2);
        assert_eq!((plain.settings.print_set, plain.settings.levels[0].filaments.clone()), (None, None));
        assert!(app.levels_on_screen()[0].filaments.is_none());
    }

    #[test]
    fn suggestions_for_a_level_judge_its_part_of_the_picture_and_give_it_their_set() {
        let (ctx, mut app, calls) = started_with_six();
        let top = crate::pictures::tests::middle(60, 45);
        answer(&calls, Event::Levels { path: "top.png".into(), levels: vec![SavedLevel::new("top", 1.0, top.clone())] });
        frame(&ctx, &mut app, 0.1);
        app.set_level_filaments(0, &["Test Red"], None);
        app.choose_level_filaments(0);
        app.open_level_suggestions(app.level_id(0).unwrap());
        frame(&ctx, &mut app, 0.2);
        frame(&ctx, &mut app, 0.25 + crate::schedule::DEBOUNCE_S);
        // Judged by the level's mask, though the print is not cut out, and
        // with the level's own filaments, not the print's, to require.
        let job = calls.borrow().suggestions.last().cloned().expect("ranked");
        assert_eq!(job.options.keep.as_ref(), Some(&top));
        app.suggesting.ask.required = vec!["Test Red".into(), "Test Cyan".into()];
        frame(&ctx, &mut app, 0.7);
        assert_eq!(app.suggesting.ask.required, ["Test Red"], "cyan is the print's, not the level's");
        answer(&calls, Event::Suggested { ticket: job.ticket, result: Ok(vec![super::super::tests::suggested(&["White", "Red", "Blue"], "Red", 2.0)]), seconds: 0.1 });
        frame(&ctx, &mut app, 0.8);
        frame(&ctx, &mut app, 1.5);
        let job = calls.borrow().suggestions.last().cloned().unwrap();
        answer(&calls, Event::Suggested { ticket: job.ticket, result: Ok(vec![super::super::tests::suggested(&["White", "Red", "Blue"], "Red", 2.0)]), seconds: 0.1 });
        frame(&ctx, &mut app, 1.6);
        assert_eq!(app.suggestions().map(<[_]>::len), Some(1));
        // Used, the set is the level's own; the print keeps its own.
        app.use_suggestion(0);
        let own = app.levels_on_screen()[0].filaments.clone().unwrap();
        assert_eq!((own.filaments.len(), own.base.as_deref()), (3, Some("Test Red")));
        assert_eq!(app.choice.chosen, ["Test Cyan", "Test Black"]);
        // The print's own suggestions judge what the level's set does not
        // print, and the whole picture once the level is planned with the
        // print's filaments again.
        app.open_suggestions();
        frame(&ctx, &mut app, 3.0);
        frame(&ctx, &mut app, 4.0);
        let rest: Vec<f32> = top.coverage.iter().map(|c| 1.0 - c).collect();
        let job = calls.borrow().suggestions.last().cloned().unwrap();
        assert!(job.options.keep.as_ref().is_some_and(|m| m.coverage == rest), "the level's part is left out");
        answer(&calls, Event::Suggested { ticket: job.ticket, result: Ok(Vec::new()), seconds: 0.1 });
        app.set_level_filaments(0, &[], None);
        frame(&ctx, &mut app, 5.0);
        frame(&ctx, &mut app, 6.0);
        assert!(calls.borrow().suggestions.last().unwrap().options.keep.is_none());
    }

    /// The names of the levels on screen, bottom first.
    fn names(app: &App) -> Vec<String> {
        app.levels_on_screen().into_iter().map(|l| l.name).collect()
    }

    /// A level of `name` 1 mm up over the left half of the picture.
    fn level(name: &str) -> SavedLevel {
        SavedLevel::new(name, 1.0, mask(60, 45, |x, _| x < 30))
    }

    #[test]
    fn a_level_made_is_selected_and_the_selection_stays_with_it_as_it_moves() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.selected_level(), None);
        answer(&calls, Event::Levels { path: "levels.json".into(), levels: vec![level("ground"), level("leaf"), level("frog")] });
        frame(&ctx, &mut app, 0.1);
        assert_eq!(app.selected_level(), Some(2), "the last level opened is selected");
        // Moved, by a button or by dragging, it stays selected.
        app.select_level(0);
        app.move_level(0, true);
        assert_eq!((names(&app), app.selected_level()), (vec!["leaf".into(), "ground".into(), "frog".into()], Some(1)));
        app.move_level_to(1, 2);
        assert_eq!((names(&app), app.selected_level()), (vec!["leaf".into(), "frog".into(), "ground".into()], Some(2)));
        // Removed, the selection passes to the level that takes its place,
        // or to the one before it at the end of the list.
        app.remove_level(2);
        assert_eq!(app.selected_level(), Some(1));
        app.select_level(0);
        app.remove_level(0);
        assert_eq!((names(&app), app.selected_level()), (vec!["frog".into()], Some(0)));
        // A mask opened as one more level is selected.
        answer(&calls, Event::Levels { path: "stone.png".into(), levels: vec![level("stone")] });
        frame(&ctx, &mut app, 0.2);
        assert_eq!(app.selected_level(), Some(1));
        app.remove_level(1);
        app.remove_level(0);
        assert_eq!(app.selected_level(), None);
    }

    /// The screen started as `started` starts it, with red and blue in its
    /// library too, and the levels `levels` opened, in a window to be
    /// driven with the pointer.
    fn screen_with(levels: Vec<SavedLevel>) -> egui_kittest::Harness<'static, App> {
        let (_, app, calls) = started();
        answer(&calls, super::super::tests::own_library(crate::report::tests::six()));
        let mut harness = egui_kittest::Harness::builder().with_size(vec2(1600.0, 1000.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(2);
        answer(&calls, Event::Levels { path: "levels.json".into(), levels });
        harness.run_steps(3);
        assert_eq!(harness.state().dock(), Some(Dock::Levels));
        harness
    }

    #[test]
    fn clicking_a_row_selects_its_level_and_dragging_it_lays_it_down_elsewhere() {
        use egui_kittest::kittest::Queryable;
        let mut harness = screen_with(vec![level("leaf"), level("frog"), level("top")]);
        assert_eq!(harness.state().selected_level(), Some(2));
        harness.get_by_label("Level 1: leaf, 1.00 mm").click();
        harness.run_steps(2);
        assert_eq!(harness.state().selected_level(), Some(0));
        assert!(harness.query_by_label("Name of level 1").is_some(), "the leaf's details are under the list");
        assert!(harness.query_by_label("Name of level 3").is_none(), "and no other level's");

        // The top level dragged from the foot of the list over the upper
        // half of the first row is laid down first, and selected.
        let from = harness.get_by_label("Level 3: top, 1.00 mm").rect().center();
        let first = harness.get_by_label("Level 1: leaf, 1.00 mm").rect();
        let to = pos2(first.center().x, first.top() + 3.0);
        harness.hover_at(from);
        harness.drag_at(from);
        harness.step();
        for step in 1..=10 {
            harness.hover_at(from.lerp(to, step as f32 / 10.0));
            harness.step();
        }
        harness.drop_at(to);
        harness.run_steps(2);
        assert_eq!(names(harness.state()), ["top", "leaf", "frog"]);
        assert_eq!(harness.state().selected_level(), Some(0));

        // Its buttons move it a place at a time.
        harness.get_by_label("Later level 1").click();
        harness.run_steps(2);
        assert_eq!(names(harness.state()), ["leaf", "top", "frog"]);
        assert_eq!(harness.state().selected_level(), Some(1));
        harness.get_by_label("Earlier level 2").click();
        harness.run_steps(2);
        assert_eq!(names(harness.state()), ["top", "leaf", "frog"]);
    }

    #[test]
    fn a_levels_own_filaments_are_chosen_in_the_dock() {
        use egui_kittest::kittest::Queryable;
        let mut harness = screen_with(vec![level("top")]);
        let tick = "Tick its filaments below. Until then, it prints with the shared filaments.";
        assert!(harness.query_by_label(tick).is_none(), "planned with the print's, no list is shown");
        // Switched to its own, the list is in the dock; until one is ticked
        // the level is planned with the print's.
        harness.get_by_label("Separate").click();
        harness.run_steps(2);
        assert!(harness.query_by_label(tick).is_some());
        assert!(harness.state().levels_on_screen()[0].filaments.is_none());
        // Chosen in the dock, the base is the level's own.
        harness.state_mut().set_level_filaments(0, &["Test Red", "Test Blue"], None);
        harness.run_steps(2);
        harness.get_by_label("top: Blue makes the base").click();
        harness.run_steps(2);
        let own = harness.state().levels_on_screen()[0].filaments.clone().expect("its own");
        assert_eq!((own.filaments, own.base.as_deref()), (vec!["Test Red".to_string(), "Test Blue".to_string()], Some("Test Blue")));
        // The print's again.
        harness.get_by_label("Shared").click();
        harness.run_steps(2);
        assert!(harness.state().levels_on_screen()[0].filaments.is_none());
        assert!(harness.query_by_label(tick).is_none());

        // Asked for from elsewhere, the level's filaments open in the dock,
        // on the levels though it showed the statistics, and no window opens.
        harness.state_mut().set_statistics_open(true);
        harness.run_steps(2);
        harness.state_mut().choose_level_filaments(0);
        harness.run_steps(3);
        assert_eq!(harness.state().dock(), Some(Dock::Levels));
        assert!(harness.query_by_label(tick).is_some());
        assert!(harness.query_by_label("Filaments of top").is_none());
        harness.state_mut().close_level_filaments();
        harness.run_steps(2);
        assert!(harness.query_by_label(tick).is_none());
    }

    /// The Levels panel drawn, to be looked at: empty, then with four
    /// levels, one with a long name and one with filaments of its own that
    /// stands too low for them, its filaments open; each in a dock of the
    /// default width and dragged to its narrowest. Saved in
    /// `out/ui/levels/`.
    #[test]
    #[ignore = "draws pictures to look at; run it by name"]
    fn pictures_of_the_panel() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/ui/levels");
        std::fs::create_dir_all(&dir).unwrap();
        for narrow in [false, true] {
            let (_, app, calls) = started();
            answer(&calls, super::super::tests::own_library(crate::report::tests::six()));
            let mut harness = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).wgpu().build_ui_state(|ui, app: &mut App| app.show(ui), app);
            harness.run_steps(2);
            harness.state_mut().set_levels_open(true);
            harness.run_steps(2);
            if narrow {
                // The dock, the rightmost panel, made as narrow as it goes.
                use egui_kittest::kittest::Queryable;
                for _ in 0..4 {
                    let edges = harness.get_all_by_label("Resize panel").collect::<Vec<_>>();
                    let dock = edges.into_iter().max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).expect("the dock's edge");
                    dock.decrement_accesskit();
                    harness.run_steps(2);
                }
            }
            let width = if narrow { "narrow" } else { "default" };
            let save = |harness: &mut egui_kittest::Harness<'_, App>, name: &str| {
                let path = dir.join(format!("{name}-{width}.png"));
                harness.render().expect("drawn").save(&path).unwrap();
                println!("wrote {}", path.display());
            };
            save(&mut harness, "empty");
            let mut stone = level("the stone at the back of the pond, behind the reeds");
            stone.height_mm = 0.4;
            answer(&calls, Event::Levels { path: "levels.json".into(), levels: vec![stone, level("leaf"), level("frog"), level("eye")] });
            harness.run_steps(3);
            let app = harness.state_mut();
            app.set_level(1, "leaf", 1.04);
            app.set_level(2, "frog", 0.24);
            app.set_level(3, "eye", 2.4);
            app.set_level_filaments(2, &["Test White", "Test Red", "Test Blue"], Some("Test Red"));
            app.select_level(1);
            harness.run_steps(4);
            save(&mut harness, "list");
            harness.state_mut().choose_level_filaments(2);
            harness.run_steps(6);
            save(&mut harness, "own");
        }
    }

    /// A leaf in the middle of the picture and a frog over its left half.
    #[test]
    fn suggestions_judge_each_set_by_what_it_prints_where_levels_overlap() {
        let (ctx, mut app, calls) = started_with_six();
        let leaf = crate::pictures::tests::middle(60, 45);
        let frog = SubjectMask::new(60, 45, (0..60 * 45).map(|i| if i % 60 < 30 { 1.0 } else { 0.0 }).collect()).unwrap();
        let levels = vec![SavedLevel::new("leaf", 1.0, leaf.clone()), SavedLevel::new("frog", 2.0, frog.clone())];
        answer(&calls, Event::Levels { path: "both.png".into(), levels });
        frame(&ctx, &mut app, 0.1);
        // The part of the picture the ranking asked for next judges, which
        // is then answered so that the one after it can start.
        let mut asked = 0;
        let mut judged = |app: &mut App, from: f64| {
            frame(&ctx, app, from);
            frame(&ctx, app, from + 1.0);
            let job = calls.borrow().suggestions.last().cloned().expect("ranked");
            assert!(job.ticket > asked, "ranked again");
            asked = job.ticket;
            answer(&calls, Event::Suggested { ticket: job.ticket, result: Ok(Vec::new()), seconds: 0.1 });
            frame(&ctx, app, from + 1.1);
            job.options.keep.map(|m| m.coverage)
        };
        let shares = |share: &dyn Fn(f32, f32) -> f32| Some(leaf.coverage.iter().zip(&frog.coverage).map(|(&l, &f)| share(l, f)).collect::<Vec<f32>>());
        // With filaments of its own for the frog alone, the print's print
        // the ground and the leaf beside it.
        app.set_level_filaments(1, &["Test Red"], None);
        app.open_suggestions();
        assert!(judged(&mut app, 1.0) == shares(&|_, frog| 1.0 - frog));
        assert_eq!(app.judged_words(), "the whole photo, leaving out frog, which has separate filaments");
        // With some for the leaf too, the ground alone.
        app.set_level_filaments(0, &["Test Cyan"], None);
        assert!(judged(&mut app, 3.0) == shares(&|leaf, frog| (1.0 - leaf) * (1.0 - frog)));
        // The leaf's own print the leaf where the frog does not sit on it.
        app.open_level_suggestions(app.level_id(0).unwrap());
        assert!(judged(&mut app, 5.0) == shares(&|leaf, frog| leaf * (1.0 - frog)));
        assert_eq!(app.judged_words(), "leaf's part of the picture, where no later level lies over it");
        // A rear-lit print has no levels: its filaments print all of it.
        app.open_suggestions();
        app.settings.mode = Mode::RearLit;
        assert!(judged(&mut app, 7.0).is_none());
        assert_eq!(app.judged_words(), "the whole photo");
    }

    #[test]
    fn the_subject_stands_on_a_level_whose_least_height_is_offered() {
        let (ctx, mut app, calls) = started_with_six();
        assert!(app.level_count() == 0);
        app.subject_as_level();
        assert_eq!(app.level_count(), 0, "no subject mask, no level");
        let subject = crate::pictures::tests::middle(60, 45);
        answer(&calls, Event::Mask { path: "frog-mask.png".into(), mask: subject.clone() });
        frame(&ctx, &mut app, 0.1);
        // The print is cut out to it, and stays so once it is a level too.
        assert!(app.settings.cutout);
        app.subject_as_level();
        let on_screen = app.levels_on_screen();
        assert_eq!((on_screen[0].name.as_str(), on_screen[0].height_mm, &on_screen[0].mask), ("Subject", 1.0, &subject));
        assert!(app.settings.cutout);
        // Not cut out, it is still a level.
        app.settings_mut().cutout = false;
        app.set_level(0, "Subject", 0.24);
        app.set_level_filaments(0, &["Test White", "Test Red", "Test Blue"], Some("Test Red"));
        let job = job_after(&ctx, &mut app, &calls, 1.0);
        assert!(!job.settings.cutout);
        assert_eq!(job.maps.objects, [subject]);
        assert_eq!(job.settings.levels[0].filaments.as_ref().map(|own| (own.filaments.clone(), own.base)), Some((vec![2, 3, 4], 3)));

        // Three layers up its colors would lie among the ground's, six
        // filaments at once: the least height that clears them is offered,
        // as the core works it out, and taken.
        let least = app.level_least_mm()[0].expect("a height clears it");
        assert_eq!(Some(least), job.settings.least_level_mm(&job.set, 0));
        assert!(least > 0.24 && app.too_low(0, least));
        // Planned as it stands, it is refused, with the height that clears it.
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.6);
        let refused = app.plan_error().expect("refused").to_string();
        assert!(refused.ends_with(&format!("Subject would stand clear at {least:.2} mm")), "{refused}");
        app.set_level(0, "Subject", least);
        assert!(!app.too_low(0, least));
        let raised = job_after(&ctx, &mut app, &calls, 3.0);
        answer(&calls, planned(&raised));
        frame(&ctx, &mut app, 3.6);
        assert!(app.plan_error().is_none() && app.planned_and_current());
        assert_eq!(app.report().unwrap().pauses.len(), 1);
    }
}
