//! Objects on levels in the planning screen: each chosen object, or part
//! of one, stands on a flat sheet of its own height, as cut paper in a
//! diorama. A level is made by clicking the object in the picking view, and
//! may be built from several picks; the list gives each a name and a
//! height, lays them down in order (a later one over an earlier one where
//! they overlap), and says what their heights cost in tool changes. The
//! levels go to the planning job as `Settings::levels` and `Maps::objects`,
//! as `simulate --level` gives them, and travel together, names, heights
//! and masks, in one levels file (`photogen_io::levels`).

use photogen_core::levels::{Level, layers_with_color};
use photogen_io::levels::SavedLevel;

use super::*;
use crate::host::LevelsOut;
use crate::pick::{ForLevel, Target};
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
    /// The file it was opened from.
    file: Option<PathBuf>,
    /// Its mask tinted in its color, for drawing over the photo while
    /// picking; made when first drawn.
    tint: Option<TextureHandle>,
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
}

impl Levels {
    /// The levels as the planning job takes them.
    pub(super) fn levels(&self) -> Vec<Level> {
        self.rows.iter().map(|r| Level { height_mm: r.height_mm, name: r.name.clone() }).collect()
    }

    /// Their masks, in the same order.
    pub(super) fn masks(&self) -> Vec<SubjectMask> {
        self.rows.iter().map(|r| r.mask.clone()).collect()
    }

    fn push(&mut self, name: String, height_mm: f64, mask: SubjectMask, picked_within: Option<Option<[f64; 4]>>, file: Option<PathBuf>) {
        self.next_id += 1;
        let height_mm = height_mm.clamp(0.0, MAX_LEVEL_MM);
        self.rows.push(Row { id: self.next_id, name, height_mm, mask, picked_within, file, tint: None });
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

/// The mask of one part and of another together: the more covered of the
/// two at every pixel.
fn joined(a: &SubjectMask, b: &SubjectMask) -> Option<SubjectMask> {
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    let coverage = a.coverage.iter().zip(&b.coverage).map(|(x, y)| x.max(*y)).collect();
    SubjectMask::new(a.width, a.height, coverage).ok()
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
        self.levels.rows.iter().map(|r| SavedLevel { name: r.name.clone(), height_mm: r.height_mm, mask: r.mask.clone() }).collect()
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

    /// Takes a mask picked for a level, within `crop`.
    pub(super) fn level_picked(&mut self, for_level: ForLevel, mask: SubjectMask, crop: Option<[f64; 4]>) {
        let picked = Some(crop);
        let at = match for_level {
            ForLevel::Replace(id) | ForLevel::Add(id) => self.levels.position(id),
            ForLevel::New => None,
        };
        match (for_level, at) {
            (ForLevel::Replace(_), Some(i)) => {
                let row = &mut self.levels.rows[i];
                (row.mask, row.picked_within, row.tint) = (mask, picked, None);
                self.levels.said = Some((false, format!("Picked {} again", row.name)));
            }
            (ForLevel::Add(_), Some(i)) => {
                let row = &mut self.levels.rows[i];
                match joined(&row.mask, &mask) {
                    Some(both) => {
                        (row.mask, row.picked_within, row.tint) = (both, picked, None);
                        self.levels.said = Some((false, format!("Added a part to {}", row.name)));
                    }
                    None => {
                        let said = format!("{}'s mask is of another size than the photo, so the part picked is a level of its own", row.name);
                        let (name, height) = (self.levels.new_name(), self.levels.new_height());
                        self.levels.push(name, height, mask, picked, None);
                        self.levels.said = Some((true, said));
                    }
                }
            }
            // A new level, or one for a level removed while picking.
            _ => {
                let (name, height) = (self.levels.new_name(), self.levels.new_height());
                self.levels.said = Some((false, format!("Picked a new level, {height:.2} mm up: name it and set its height in the list")));
                self.levels.push(name, height, mask, picked, None);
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
                if whole {
                    self.levels.rows.clear();
                }
                let count = levels.len();
                for level in levels {
                    self.levels.push(level.name, level.height_mm, level.mask, None, Some(path.clone()));
                }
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

    /// Levels never come in with settings: they travel with their masks in
    /// a levels file. Settings that bring some have them taken out, with a
    /// note saying so.
    pub(super) fn drop_levels_from_settings(&mut self) {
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
            if !self.levels.rows.is_empty()
                && ui
                    .button("Save…")
                    .on_hover_text("Write every level, with its name, height and mask, as one levels file, to open here again or plan with `photogen simulate --levels`")
                    .accessible_name("Save the levels as a levels file")
                    .clicked()
            {
                self.save_levels();
            }
        });
        if self.levels.rows.is_empty() {
            ui.weak("None. Pick an object to stand it on a level of its own.").on_hover_text(help);
        }
        if self.settings.mode != Mode::Flat && !self.levels.rows.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, "Left out in relief: a relief's height already carries its tones.");
        }
        let layer_mm = self.job_settings().layer_height_mm;
        let crop = self.settings.crop;
        let count = self.levels.rows.len();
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
                    button(ui, free, "Pick again…", "Pick this level's object again, in place of its mask", Asked::Again);
                    button(ui, free, "Add a part…", "Pick another object, or part, to stand on this same level", Asked::Add);
                    button(ui, true, "Save…", "Write this level's mask as a PNG, the form `photogen simulate --level MASK:MM` reads", Asked::Save);
                });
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
        if let Some((error, said)) = &self.levels.said {
            match error {
                true => ui.add(egui::Label::new(RichText::new(said).color(ui.visuals().error_fg_color)).wrap()),
                false => ui.weak(said),
            };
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
            None => {}
        }
    }

    /// Each level's tint over the photo while picking, in its color: all of
    /// them but the one being picked again.
    pub(super) fn level_tints(&mut self, ctx: &egui::Context) -> Vec<TextureHandle> {
        let hidden = match self.picking.as_ref().map(|p| p.target) {
            Some(Target::Level(ForLevel::Replace(id))) => Some(id),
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
}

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
        assert_eq!(job.settings.levels, [Level { height_mm: 1.04, name: "leaf".into() }, Level { height_mm: 2.0, name: "frog".into() }]);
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
    fn levels_open_from_a_file_save_as_one_and_relief_leaves_them_out() {
        let (ctx, mut app, calls) = started();
        let saved = |name: &str, height_mm, on: fn(usize, usize) -> bool| SavedLevel { name: name.into(), height_mm, mask: mask(60, 45, on) };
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
        let levels = (0..2).map(|i| SavedLevel { name: format!("{i}"), height_mm: 1.0, mask: mask(60, 45, |x, _| x < 30) }).collect();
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
}
