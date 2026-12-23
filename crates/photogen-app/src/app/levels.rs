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
    /// What the section last said, and whether it was a failure.
    said: Option<(bool, String)>,
    /// The level whose own filaments are being chosen, in a window.
    choosing: Option<u64>,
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
        self.rows.push(Row { id: self.next_id, name, height_mm, mask, picked_within, pick: None, file, tint: None, own });
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.rows.iter().position(|r| r.id == id)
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

    pub fn remove_level(&mut self, index: usize) {
        if index < self.levels.rows.len() {
            self.levels.rows.remove(index);
            self.rebuild_maps();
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
        self.levels.said = Some((false, format!("Added the subject mask as the level {name}, {height:.2} mm up: give it filaments of its own with \"Its own…\" on its row")));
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
                self.levels.said = Some((false, format!("Picked {} again", row.name)));
            }
            (ForLevel::Add(_), Some(i)) => {
                let row = &mut self.levels.rows[i];
                if mended {
                    (row.mask, row.picked_within, row.pick, row.tint) = (mask, picked, None, None);
                    self.levels.said = Some((false, format!("Touched up {}", row.name)));
                } else {
                    let said = format!("{}'s mask is of another size than the photo, so what was picked is a level of its own", row.name);
                    let (name, height) = (self.levels.new_name(), self.levels.new_height());
                    self.levels.push(name, height, mask, picked, None);
                    self.levels.said = Some((true, said));
                }
            }
            // A new level, or one for a level removed while picking.
            _ => {
                let (name, height) = (self.levels.new_name(), self.levels.new_height());
                self.levels.said = Some((false, format!("Picked a new level, {height:.2} mm up: name it and set its height in the list")));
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
                self.levels.said = Some((false, format!("Opened {what} from {}", file_name(&path))));
                self.levels.show_when_planned = true;
                self.rebuild_maps();
            }
            Event::LevelsSaved(result) => match result {
                Ok(path) => self.note(false, format!("Saved to {}", path.display())),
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
            self.note(false, format!("The settings named {count} level(s), left out: levels come with their masks from a levels file"));
        }
    }

    /// What the levels' heights cost in tool changes, in a sentence, and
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
        let apart = format!(
            "levels within {stack} layers ({:.2} mm) of each other share printed layers",
            stack as f64 * config.layer_height_mm
        );
        let texture = if settings.texture_mm > 0.0 && self.depth.is_some() { "; texture spreads them further" } else { "" };
        if with_color == stack {
            return Some((format!("Every level's colors lie in the same {stack} printed layers, so the levels add no tool changes{texture}."), false));
        }
        let times = with_color as f64 / stack as f64;
        Some((
            format!(
                "Colors lie in {with_color} printed layers instead of {stack}, so expect about {times:.1} times the tool changes \
                 of this print without levels; {apart}{texture}."
            ),
            times >= 2.0,
        ))
    }

    /// The levels' section, under the maps: the list, bottom first, with a
    /// name, height, color and ways to change each, and what the heights
    /// cost.
    pub(super) fn levels_section(&mut self, ui: &mut Ui) {
        // Wrapped within the part of the panel in view: a wide row above
        // (the cutout's) can make the panel's contents wider than it shows,
        // and a refusal or a height to raise to cut off at the edge would
        // not be read.
        let in_view = ui.clip_rect().right() - ui.cursor().left() - 4.0;
        ui.scope(|ui| {
            if in_view > 100.0 && in_view < ui.available_width() {
                ui.set_max_width(in_view);
            }
            self.levels_list(ui);
        });
    }

    fn levels_list(&mut self, ui: &mut Ui) {
        // The picture of the levels is shown once a plan with them is.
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
        let unavailable = self.host.why_no_model(ModelUse::Pick);
        let free = self.making.is_none() && self.picking.is_none() && self.image.is_some() && unavailable.is_none();
        let why_not = match (&unavailable, &self.image) {
            (Some(why), _) => capitalize(why),
            (_, None) => "Open an image first".to_string(),
            _ if self.making.is_some() => "One model runs at a time: wait for it, or stop it".to_string(),
            _ => "Picking now, in the middle".to_string(),
        };
        let help = "Stand chosen objects, or parts of one, on flat sheets of their own height, as cut paper: \
                    pick each by clicking it. They are laid down in order, a later one over an earlier one where they overlap. \
                    With a depth map, each gets the texture's height over its own range of depth";
        let mut asked: Option<(usize, Asked)> = None;
        ui.horizontal(|ui| {
            ui.label("Levels:").on_hover_text(help);
            let pick = ui
                .add_enabled(free, egui::Button::new("Pick a level…"))
                .on_hover_text("Click an object in the photo to stand it on a level of its own, over those already here")
                .on_disabled_hover_text(&why_not)
                .accessible_name("Pick a new level by clicking an object");
            if pick.clicked() {
                self.pick_level(ForLevel::New);
            }
            let open = ui
                .button("Open…")
                .on_hover_text("Open a levels file, which takes the place of the levels here, or one object's mask as one more level")
                .accessible_name("Open levels or a level's mask");
            if open.clicked() {
                self.host.pick(FileKind::Levels);
            }
            let subject = ui
                .add_enabled(self.mask.is_some(), egui::Button::new("Subject as a level"))
                .on_hover_text(
                    "Stand the subject mask (from \"Find\", \"Pick…\" or \"Open…\" above) on a level of its own, over those already here, \
                     whether or not the print is cut out to it; then give it filaments of its own with \"Its own…\" on its row",
                )
                .on_disabled_hover_text("Find, pick or open a subject mask first, in the Subject mask row above")
                .accessible_name("Add the subject mask as a level");
            if subject.clicked() {
                self.subject_as_level();
            }
            if !self.levels.rows.is_empty()
                && ui
                    .button("Save…")
                    .on_hover_text("Write every level, with its name, height, mask and any filaments of its own, as one levels file, to open here again or plan with `photogen simulate --levels`")
                    .accessible_name("Save the levels as a levels file")
                    .clicked()
            {
                self.save_levels();
            }
        });
        if self.levels.rows.is_empty() {
            ui.weak("None. Pick an object to stand it on a level of its own.").on_hover_text(help);
        }
        if !self.levels.rows.is_empty() {
            ui.checkbox(&mut self.settings.smooth_outline, "Smooth the levels' edges").on_hover_text(
                "Print the cliff round each level as a curve, by moving it up to half a pixel, instead of as a wall with a step at every pixel. \
                 The flat pictures here still show it in steps. A cutout's outline is smoothed or stepped with it",
            );
        }
        if self.settings.mode != Mode::Flat && !self.levels.rows.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, "Left out in relief: a relief's height already carries its tones.");
        }
        let layer_mm = self.job_settings().layer_height_mm;
        let crop = self.settings.crop;
        let count = self.levels.rows.len();
        // Where a level stands too low for the printer to hold its colors'
        // filaments beside those of the colors below it, the least height
        // that clears them.
        let least = if self.levels.any_own() { self.level_least_mm() } else { vec![None; count] };
        let low: Vec<Option<f64>> = least.iter().enumerate().map(|(i, mm)| mm.filter(|&mm| self.too_low(i, mm))).collect();
        let swatches: Vec<Vec<([u8; 3], String)>> = self.levels.rows.iter().map(|r| self.own_swatches(&r.own)).collect();
        let holder = self.settings.printer.holder();
        for (i, row) in self.levels.rows.iter_mut().enumerate() {
            let number = i + 1;
            ui.horizontal(|ui| {
                let [r, g, b] = level_color(number);
                let (swatch, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                ui.painter().rect_filled(swatch, 2.0, Color32::from_rgb(r, g, b));
                ui.add(egui::TextEdit::singleline(&mut row.name).desired_width(110.0))
                    .on_hover_text("What the level is called in the statistics and in a levels file")
                    .accessible_name(format!("Name of level {number}"));
                ui.add(egui::DragValue::new(&mut row.height_mm).range(0.0..=MAX_LEVEL_MM).speed(0.02).fixed_decimals(2).suffix(" mm"))
                    .on_hover_text("How far the level's sheet stands above the ground, in whole layers")
                    .accessible_name(format!("Height of level {number} in mm"));
                ui.weak(format!("{} layers", (row.height_mm / layer_mm).round().max(0.0)));
                let remove = ui
                    .add(egui::Button::new("Remove").small())
                    .on_hover_text("Take this level away; the ground takes its place")
                    .accessible_name(format!("Remove level {number}"));
                if remove.clicked() {
                    asked = Some((i, Asked::Remove));
                }
                if let Some(path) = &row.file {
                    ui.weak("(opened)").on_hover_text(path.display().to_string());
                }
            });
            ui.push_id(("level", row.id), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut button = |ui: &mut Ui, enabled: bool, words: &str, hover: &str, what: Asked| {
                        let response = ui
                            .add_enabled(enabled, egui::Button::new(words).small())
                            .on_hover_text(hover)
                            .accessible_name(format!("{words} level {number}"));
                        if response.clicked() {
                            asked = Some((i, what));
                        }
                    };
                    button(ui, i > 0, "Earlier", "Lay it down before the one above it in the list, so that one lies over it", Asked::Earlier);
                    button(ui, i + 1 < count, "Later", "Lay it down after the one below it in the list, so that it lies over that one", Asked::Later);
                    let again = match row.pick {
                        Some(_) => "Pick this level's object again, in place of its mask: the view opens with the clicks and strokes it was picked with",
                        None => "Pick this level's object again, in place of its mask",
                    };
                    button(ui, free, "Pick again…", again, Asked::Again);
                    button(
                        ui,
                        free,
                        "Touch up…",
                        "Keep its mask and add to it, by picking another object or part, or mend it with the brush: paint parts in or out by hand",
                        Asked::Add,
                    );
                    button(ui, true, "Save…", "Write this level's mask as a PNG, the form `photogen simulate --level MASK:MM` reads", Asked::Save);
                });
                // Its filaments: the print's, or its own, and the way to
                // choose them.
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Filaments:").on_hover_text("What its colors are planned with: the print's, or its own, the base making its slab");
                    if swatches[i].is_empty() {
                        ui.weak("the print's");
                    }
                    for (color, name) in &swatches[i] {
                        super::filaments::swatch(ui, *color);
                        ui.weak(name);
                    }
                    let words = if swatches[i].is_empty() { "Its own…" } else { "Change…" };
                    let choose = ui
                        .add(egui::Button::new(words).small())
                        .on_hover_text(format!(
                            "Plan this level's colors with filaments of its own, in place of the print's: where it stands clear of the colors \
                             below it, the print pauses there for them to be put in the {holder}s"
                        ))
                        .accessible_name(format!("Choose filaments of its own for level {number}"));
                    if choose.clicked() {
                        asked = Some((i, Asked::Filaments));
                    }
                });
                if let Some(mm) = low[i] {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("Too low: it stands clear of the colors below it from {mm:.2} mm"))
                            .on_hover_text(format!(
                                "Where its colors share printed layers with colors of other filaments, the {holder}s cannot hold them all at once. \
                                 From this height they lie above those, and the print can pause between them"
                            ));
                        let raise = ui
                            .add(egui::Button::new(format!("Raise to {mm:.2} mm")).small())
                            .on_hover_text("Set its height to the least at which it stands clear")
                            .accessible_name(format!("Raise level {number} to {mm:.2} mm"));
                        if raise.clicked() {
                            asked = Some((i, Asked::Raise(mm)));
                        }
                    });
                }
                if let Some(within) = row.picked_within
                    && within != crop
                {
                    ui.colored_label(ui.visuals().warn_fg_color, "Picked within a different crop")
                        .on_hover_text("Nothing outside the crop it was picked within is in its mask; picking it again within the new crop may fit it better");
                }
            });
        }
        if let Some((words, warn)) = self.level_cost_words() {
            let color = if warn { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
            ui.add(egui::Label::new(RichText::new(words).color(color)).wrap()).on_hover_text(
                "Tool changes happen in the printed layers that hold color. Each level's colors lie in the few layers just above it, \
                 so levels further apart than that each take layers of their own, and the layers between, holding the base alone, need none",
            );
        }
        // A refusal of levels with filaments of their own is said here too,
        // where the heights that would cure it are set, and in full.
        if self.levels.any_own()
            && let Some(error) = &self.plan_error
        {
            ui.add(egui::Label::new(RichText::new(format!("Cannot plan this: {error}")).color(ui.visuals().error_fg_color)).wrap());
        }
        if let Some((error, said)) = &self.levels.said {
            let color = if *error { ui.visuals().error_fg_color } else { ui.visuals().weak_text_color() };
            ui.add(egui::Label::new(RichText::new(said).color(color)).wrap());
        }
        match asked {
            Some((i, Asked::Earlier)) => self.move_level(i, false),
            Some((i, Asked::Later)) => self.move_level(i, true),
            Some((i, Asked::Again)) => {
                if let Some(id) = self.level_id(i) {
                    self.pick_level(ForLevel::Replace(id));
                }
            }
            Some((i, Asked::Add)) => {
                if let Some(id) = self.level_id(i) {
                    self.pick_level(ForLevel::Add(id));
                }
            }
            Some((i, Asked::Save)) => self.save_level_mask(i),
            Some((i, Asked::Remove)) => self.remove_level(i),
            Some((i, Asked::Filaments)) => self.choose_level_filaments(i),
            Some((i, Asked::Raise(mm))) => {
                if let Some(row) = self.levels.rows.get_mut(i) {
                    row.height_mm = mm.clamp(0.0, MAX_LEVEL_MM);
                }
            }
            None => {}
        }
    }

    /// The swatch and name of each of a level's own filaments, its base
    /// marked; a name the library does not have, as it is.
    fn own_swatches(&self, own: &Choice) -> Vec<([u8; 3], String)> {
        own.chosen
            .iter()
            .map(|label| {
                let found = self.library.as_ref().and_then(|l| l.filaments.iter().find(|f| f.label() == *label));
                let (color, name) = found.map_or(([128, 128, 128], label.clone()), |f| (f.color, f.name.clone()));
                (color, if own.is_base(label) { format!("{name} (base)") } else { name })
            })
            .collect()
    }

    /// Opens the window that chooses the own filaments of the level at
    /// `index`.
    pub fn choose_level_filaments(&mut self, index: usize) {
        let Some(id) = self.level_id(index) else { return };
        // Names opened before the library was read become its labels now.
        if let Some(row) = self.levels.rows.get(index) {
            let set = row.own_set();
            if let Some(set) = set {
                let own = self.own_choice(set);
                self.levels.rows[index].own = own;
            }
        }
        self.levels.choosing = Some(id);
    }

    /// Closes the window that chooses a level's own filaments.
    pub fn close_level_filaments(&mut self) {
        self.levels.choosing = None;
    }

    /// The window in which one level's own filaments are chosen from the
    /// library, as the print's are, with its base and those never on top.
    pub(super) fn level_filaments_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.levels.choosing else { return };
        let Some(index) = self.levels.position(id) else {
            self.levels.choosing = None;
            return;
        };
        let least = self.level_least_mm().get(index).copied().flatten().filter(|&mm| self.too_low(index, mm));
        let printer = self.settings.printer.clone();
        let tools = printer.filaments;
        let name = self.levels.rows[index].name.clone();
        let mut open = true;
        let mut asked = None;
        let mut raise = false;
        let mut suggest = false;
        let mut clear = false;
        egui::Window::new(format!("Filaments of {name}"))
            .id(egui::Id::unique(("level filaments", id)))
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .max_height(ctx.content_rect().height() - 140.0)
            .default_pos(ctx.content_rect().left_top() + vec2(self.left_width + 30.0, 90.0))
            .show(ctx, |ui| {
                ui.add(
                    egui::Label::new(format!(
                        "Plan this level's colors with filaments of its own, in place of the print's: up to {tools}, one per {} of the {}. \
                         The base makes the slab its colors lie on. Where it stands clear of the colors below it, the print pauses there \
                         for these to be put in; the export says what to change, and when.",
                        printer.holder(),
                        printer.name
                    ))
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    let ranks = ui
                        .add_enabled(self.image.is_some(), egui::Button::new("Suggest…"))
                        .on_hover_text("Rank sets of your filaments by how closely they would print this level's part of the picture")
                        .on_disabled_hover_text("Open an image to have filaments suggested for it")
                        .accessible_name(format!("Suggest filaments for {name}"));
                    suggest = ranks.clicked();
                    let own = !self.levels.rows[index].own.chosen.is_empty();
                    clear = ui
                        .add_enabled(own, egui::Button::new("Use the print's filaments"))
                        .on_hover_text("Plan this level with the print's filaments, as a level without its own is")
                        .accessible_name(format!("Plan {name} with the print's filaments"))
                        .clicked();
                });
                if self.levels.rows[index].own.chosen.is_empty() {
                    ui.weak("None chosen: it is planned with the print's filaments.");
                }
                if let Some(mm) = least {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("At its height its colors share printed layers with others: it stands clear from {mm:.2} mm"));
                        raise = ui.button(format!("Raise to {mm:.2} mm")).accessible_name(format!("Raise {name} to {mm:.2} mm")).clicked();
                    });
                }
                ui.separator();
                let Some(library) = &self.library else {
                    ui.weak("Reading the library…");
                    return;
                };
                egui::ScrollArea::vertical().id_salt(("level filaments", id)).show(ui, |ui| {
                    asked = choose_filaments(ui, library, &self.levels.rows[index].own, tools, None, true, &format!("{name}: "));
                });
            });
        let row = &mut self.levels.rows[index];
        if let Some(asked) = asked {
            asked.apply(&mut row.own, tools);
        }
        if clear {
            row.own = Choice::default();
        }
        if let Some(mm) = least.filter(|_| raise) {
            row.height_mm = mm.clamp(0.0, MAX_LEVEL_MM);
        }
        if suggest {
            self.open_level_suggestions(id);
        }
        if !open {
            self.levels.choosing = None;
        }
    }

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

/// What a button on a level's row asked for, done once drawing is over.
enum Asked {
    Earlier,
    Later,
    Again,
    Add,
    Save,
    Remove,
    Filaments,
    /// To the least height, in mm, at which it stands clear.
    Raise(f64),
}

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
    fn the_image_panel_grows_to_show_the_levels_made() {
        let (ctx, mut app, calls) = started();
        with_click_model(&calls);
        for step in 0..3 {
            frame(&ctx, &mut app, f64::from(step) * 0.01);
        }
        // With nothing remembered, the panel is as tall as what it holds.
        let (image, filaments) = (app.image_height.unwrap(), app.filaments_height.unwrap());
        let held = app.image_content.unwrap();
        assert!(image >= held && image < held + 40.0, "{image} for {held}");

        pick(&ctx, &mut app, &calls, 0.1, ForLevel::New, mask(60, 45, |x, _| x < 30));
        pick(&ctx, &mut app, &calls, 0.2, ForLevel::New, mask(60, 45, |x, y| (20..40).contains(&x) && (10..35).contains(&y)));
        for step in 0..3 {
            frame(&ctx, &mut app, 1.0 + f64::from(step) * 0.01);
        }
        // Two levels of two lines each and the sentence on their cost are
        // all in view, and the Filaments panel gave the room.
        let (taller, less) = (app.image_height.unwrap(), app.filaments_height.unwrap());
        let held = app.image_content.unwrap();
        assert!(taller > image + 80.0 && taller >= held, "{image} then {taller} for {held}");
        assert!((taller + less - image - filaments).abs() < 2.0, "{image}+{filaments} then {taller}+{less}");

        // Removed, the room goes back, but for the line saying so.
        app.remove_level(1);
        app.remove_level(0);
        for step in 0..3 {
            frame(&ctx, &mut app, 2.0 + f64::from(step) * 0.01);
        }
        let (back, more) = (app.image_height.unwrap(), app.filaments_height.unwrap());
        assert!((back - image).abs() < 30.0 && (back + more - image - filaments).abs() < 2.0, "{image}+{filaments} then {taller}+{less} then {back}+{more}, holding {:?}", app.image_content);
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
        assert_eq!(app.judged_words(), "the whole image, leaving out frog, which has filaments of its own");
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
        assert_eq!(app.judged_words(), "the whole image");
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
