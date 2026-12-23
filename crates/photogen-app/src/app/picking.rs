//! Picking the subject by clicking it: "Pick…" on the subject mask's row
//! opens a view of the photo within the crop in the middle, where a click
//! says "this is it", a right-click or Shift-click "not this", and what
//! the mask would keep shows as soon as the model answers: the rest of the
//! photo dimmed, and a line along the mask's edge. A brush paints parts in
//! and out by hand where the model will not be told. "Use" makes it the
//! subject mask, as a mask found or opened would be; what it was picked
//! with is kept, so that "Pick…" opens it again as it was left, and
//! "Touch up…" opens any mask to be added to or painted on.

use photogen_models::Choice;

use super::*;
use crate::maps::{ModelUse, step_words, subject_rect};
use crate::pick::{Drawn, ForLevel, Kept, PickJob, Picking, Sight, Target, Used, drawn};

/// How dark the photo is made where the mask would not keep it, of 255.
const VEIL: u8 = 120;

/// The brush's radius when the view first opens, and the least and most
/// it can be set to, as shares of the longer side of the part shown.
pub(super) const BRUSH: f32 = 0.02;
const BRUSH_RANGE: std::ops::RangeInclusive<f32> = 0.003..=0.15;

/// What the pointer does on the photo while picking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickTool {
    /// A click tells the model what the object is, or is not.
    #[default]
    Click,
    /// A drag paints the photo under it into the mask, or out of it.
    Brush,
}

/// What the model has said that a picture of the mask follows from: the
/// picking, and the model's answer and guess in use (none before it
/// answers).
type Answered = (u64, Option<(u64, usize)>);

/// The picture of what the mask would keep, drawn over the photo while
/// picking, and what it was made from, so that it is made again only when
/// that changes.
#[derive(Default)]
pub(super) struct PickShown {
    /// What the mask covers before the strokes, and what of the model's
    /// it follows from.
    covered: Option<(Answered, Option<SubjectMask>)>,
    /// The picture, for the picking, its count of edits and the width of
    /// the line along the edge.
    texture: Option<((u64, u64, usize), Option<TextureHandle>)>,
}

impl PickShown {
    /// The model's answer and guess the picture now shows, by picking.
    #[cfg(test)]
    pub(super) fn of(&self) -> Option<Answered> {
        self.covered.as_ref().map(|(key, _)| *key)
    }
}

/// What the picking view says for what is being picked.
struct PickWords {
    /// What the picking is for, above the buttons, when not plainly the
    /// subject.
    heading: Option<String>,
    /// What to click, as "the subject".
    what: &'static str,
    /// What "Use" does, and what "Cancel" leaves.
    used: String,
    cancelled: &'static str,
}

impl PickWords {
    /// Says how to mark the photo with `tool`, under the picking view's
    /// buttons.
    fn how(&self, tool: PickTool) -> String {
        match tool {
            PickTool::Click => format!("Click {}. Right-click, or Shift-click, what is not part of it. Ctrl+Z undoes a click.", self.what),
            PickTool::Brush => "Drag to paint the photo into the mask. Right-drag, or Shift-drag, paints it out. Ctrl+Z undoes a stroke.".to_string(),
        }
    }
}

/// What a button in the picking view asked for, done once drawing is over.
enum Asked {
    Undo,
    Clear,
    Step(isize),
    Use,
    Cancel,
    Stop,
    Again,
}

impl App {
    /// Opens the picking view for `target`, once the user has agreed to
    /// fetching the click model if it is not on this machine yet. The
    /// crop and the hole's placing give up the middle to it.
    pub fn pick(&mut self, target: Target) {
        let unavailable = self.host.why_no_model(ModelUse::Pick).is_some();
        if self.making.is_some() || self.picking.is_some() || self.image.is_none() || unavailable {
            return;
        }
        self.pick_target = target;
        if self.models_here(ModelUse::Pick) {
            self.start_picking();
        } else {
            self.asking_fetch = Some(ModelUse::Pick);
        }
    }

    /// Starts a picking: the photo within the crop is seen by the model.
    /// A mask picked before opens with what it was picked with.
    pub(super) fn start_picking(&mut self) {
        let Some((_, image)) = &self.image else {
            return;
        };
        let crop = self.settings.crop;
        let rect = match subject_rect(image, crop) {
            Ok(rect) => rect,
            Err(e) => {
                self.map_said.insert(MapKind::Subject, (true, capitalize(&e)));
                return;
            }
        };
        self.map_tickets += 1;
        let ticket = self.map_tickets;
        let size = (image.width, image.height);
        let job = PickJob { ticket, image: image.clone(), crop };
        let mut picking = Picking::new(self.pick_target, ticket, self.loads[0], size, crop, rect);
        if let Some(kept) = self.pick_kept_for(self.pick_target) {
            picking.resume(kept);
        }
        self.picking = Some(picking);
        self.pick_shown = PickShown::default();
        self.pick_tool = PickTool::Click;
        self.set_cropping(false);
        self.placing = false;
        self.map_said.remove(&MapKind::Subject);
        self.host.see_for_picking(job);
    }

    /// What the mask `target` picks again was picked with, if it was
    /// picked here and is still that mask.
    fn pick_kept_for(&self, target: Target) -> Option<&Kept> {
        match target {
            Target::Subject => self.pick_kept.as_ref().filter(|_| self.mask.is_some()),
            Target::Level(ForLevel::Replace(id)) => self.level_kept(id),
            _ => None,
        }
    }

    /// Whether "Pick…" opens the subject's mask as it was left, with its
    /// clicks and strokes, and not an empty view.
    pub fn subject_pick_kept(&self) -> bool {
        self.pick_kept_for(Target::Subject).is_some()
    }

    /// The mask already there that what is picked for `target` is laid
    /// over, when it is kept: the whole image's.
    fn mask_under(&self, target: Target) -> Option<&SubjectMask> {
        match target {
            Target::Mend => self.mask.as_ref().map(|(_, mask)| mask),
            Target::Level(ForLevel::Add(id)) => self.level_mask(id),
            _ => None,
        }
    }

    /// The picking going on, if the view is open.
    pub fn picking(&self) -> Option<&Picking> {
        self.picking.as_ref()
    }

    /// A click at (`x`, `y`), shares of the part of the photo shown: on the
    /// object, or with `object` false on something that is not part of it.
    pub fn pick_click(&mut self, x: f32, y: f32, object: bool) {
        if let Some(picking) = &mut self.picking {
            picking.click(x, y, object);
        }
    }

    /// A brush stroke through `points`, shares of the part of the photo
    /// shown, with the brush as it is set: painting the photo into the
    /// mask, or with `keep` false out of it.
    pub fn pick_stroke(&mut self, points: &[[f32; 2]], keep: bool) {
        let radius = self.pick_brush;
        if let Some(picking) = &mut self.picking
            && let Some((&[x, y], rest)) = points.split_first()
        {
            picking.stroke(x, y, radius, keep);
            for &[x, y] in rest {
                picking.stroke_to(x, y);
            }
            picking.end_stroke();
        }
    }

    /// Chooses what the pointer does on the photo while picking.
    pub fn set_pick_tool(&mut self, tool: PickTool) {
        self.pick_tool = tool;
    }

    /// Takes back the last click or stroke, or the clearing of them.
    pub fn pick_undo(&mut self) {
        if let Some(picking) = &mut self.picking {
            picking.undo();
        }
    }

    pub fn pick_clear(&mut self) {
        if let Some(picking) = &mut self.picking {
            picking.clear();
        }
    }

    /// Uses the next larger (`step` 1) or smaller (-1) of the model's guesses.
    pub fn pick_step(&mut self, step: isize) {
        if let Some(picking) = &mut self.picking {
            picking.step_guess(step);
        }
    }

    /// Makes what is picked the mask it is picked for: the guess in use,
    /// once it answers the clicks as they are, with the strokes over it.
    /// The view closes when the mask is made.
    pub fn use_pick(&mut self) {
        match self.picking.as_mut().and_then(Picking::take) {
            Some(Used::Guess(pick)) => self.host.make_picked(pick),
            Some(Used::Painted) => self.finish_pick(None),
            None => {}
        }
    }

    /// Closes the picking view with what was picked made the mask it was
    /// picked for: the model's `guess` at the whole image's size, if it
    /// had a say, over the mask already there when that is kept, with the
    /// strokes painted over both.
    fn finish_pick(&mut self, guess: Option<SubjectMask>) {
        let Some(picking) = self.picking.take() else {
            return;
        };
        // Strokes alone do not wait for the model to see the photo.
        if matches!(picking.sight, Sight::Seeing { .. }) {
            self.host.stop_seeing(picking.ticket());
        }
        self.pick_shown = PickShown::default();
        let (target, crop, (width, height)) = (picking.target, picking.crop(), picking.size());
        let mut mask = guess.unwrap_or_else(|| SubjectMask { width, height, coverage: vec![0.0; width * height] });
        // A mask of another size than the photo cannot be laid under it.
        let mut mended = false;
        if let Some(under) = self.mask_under(target).filter(|under| (under.width, under.height) == (mask.width, mask.height)) {
            for (value, under) in mask.coverage.iter_mut().zip(&under.coverage) {
                *value = value.max(*under);
            }
            mended = true;
        }
        mask.paint(&picking.marks().strokes);
        // What a mask laid over another was picked with would not make
        // it again; such a mask is touched up from what it is.
        let kept = (!target.mends()).then(|| picking.keep());
        match target {
            Target::Subject | Target::Mend => {
                self.set_mask(Some((MapSource::Made { crop, saved: None, picked: true }, mask)));
                self.pick_kept = kept;
                let said = if target == Target::Mend { "Touched up" } else { "Picked" };
                self.map_said.insert(MapKind::Subject, (false, said.into()));
            }
            Target::Level(for_level) => self.level_picked(for_level, mask, crop, mended, kept),
        }
    }

    /// Closes the picking view and leaves the masks as they were.
    pub fn cancel_picking(&mut self) {
        if let Some(picking) = self.picking.take()
            && matches!(picking.sight, Sight::Seeing { .. })
        {
            self.host.stop_seeing(picking.ticket());
        }
        self.pick_shown = PickShown::default();
    }

    /// How long the model took to answer the last clicks, in seconds.
    pub fn pick_seconds(&self) -> Option<f64> {
        self.pick_seconds
    }

    /// Makes the map and picks the subject asked for at start-up, one after
    /// the other, once the image is in: as the buttons would, so that a
    /// page driven by its address runs the models as a person would.
    pub(super) fn step_asked_at_start(&mut self) {
        if self.image.is_none() || self.making.is_some() || self.asking_fetch.is_some() {
            return;
        }
        if let Some(kind) = self.make_pending.take() {
            return self.make_map(kind);
        }
        let Some(([x, y], begun)) = self.pick_pending else {
            return;
        };
        let Some(picking) = &self.picking else {
            if begun {
                // Ended without a mask: nothing more is asked.
                self.pick_pending = None;
            } else {
                self.pick_pending = Some(([x, y], true));
                self.pick(Target::Subject);
            }
            return;
        };
        if !matches!(picking.sight, Sight::Ready(_)) {
            return;
        }
        if picking.clicks().is_empty() {
            self.pick_click(x, y, true);
        } else if picking.current() && picking.shown().is_some() {
            self.pick_pending = None;
            self.use_pick();
        }
    }

    /// Follows the image and crop under the picking, and asks the model
    /// about clicks it has not answered.
    pub(super) fn step_picking(&mut self) {
        let Some(picking) = &mut self.picking else {
            return;
        };
        if picking.image() != self.loads[0] {
            self.cancel_picking();
            self.map_said.insert(MapKind::Subject, (false, "Another image was opened, so picking was ended".into()));
            return;
        }
        // A crop changed underneath, but not one still being dragged: the
        // photo is seen again within it, the clicks inside it kept.
        if picking.crop() != self.settings.crop && self.crop_drag.is_none() {
            let Some((_, image)) = &self.image else {
                return;
            };
            let crop = self.settings.crop;
            let Ok(rect) = subject_rect(image, crop) else {
                return;
            };
            if matches!(picking.sight, Sight::Seeing { .. }) {
                self.host.stop_seeing(picking.ticket());
            }
            self.map_tickets += 1;
            picking.recrop(self.map_tickets, crop, rect);
            self.pick_shown = PickShown::default();
            self.host.see_for_picking(PickJob { ticket: self.map_tickets, image: image.clone(), crop });
        }
        if let Some(ask) = picking.next_request() {
            self.host.answer_clicks(picking.ticket(), ask.request, ask.clicks, ask.before);
        }
    }

    /// Answers about seeing the photo and about clicks.
    pub(super) fn handle_picking(&mut self, event: Event) {
        let ticket = match &event {
            Event::PickStep { ticket, .. }
            | Event::PickSeen { ticket, .. }
            | Event::PickStopped { ticket }
            | Event::PickAnswered { ticket, .. }
            | Event::PickMade { ticket, .. } => *ticket,
            _ => return,
        };
        let Some(picking) = self.picking.as_mut().filter(|p| p.ticket() == ticket) else {
            return;
        };
        match event {
            Event::PickStep { step, .. } => {
                if let Sight::Seeing { step: last, .. } = &mut picking.sight {
                    *last = Some(step);
                }
            }
            Event::PickSeen { result, .. } => {
                picking.sight = match result {
                    Ok(seconds) => Sight::Ready(seconds),
                    Err(e) => Sight::Failed(capitalize(&e)),
                };
            }
            Event::PickStopped { .. } => picking.sight = Sight::Stopped,
            Event::PickAnswered { request, result, .. } => {
                let result = result.map(|(answer, seconds)| {
                    self.pick_seconds = Some(seconds);
                    answer
                });
                picking.answered(ticket, request, result.map_err(|e| capitalize(&e)));
            }
            Event::PickMade { result, .. } => match result {
                Ok(mask) => self.finish_pick(Some(mask)),
                Err(e) => picking.not_made(capitalize(&e)),
            },
            _ => {}
        }
    }

    /// What the picking view says for `target`.
    fn pick_words(&self, target: Target) -> PickWords {
        let named = |id: u64| self.level_name(id).map(str::to_string);
        match target {
            Target::Subject => PickWords {
                heading: None,
                what: "the subject",
                used: "Make this the subject mask, and the print a cutout of it".into(),
                cancelled: "Close, leaving the subject mask as it was",
            },
            Target::Mend => PickWords {
                heading: Some("Touching up the subject mask: what it has is kept, with what you pick or paint added, or painted out.".into()),
                what: "what to add",
                used: "Make this the subject mask".into(),
                cancelled: "Close, leaving the subject mask as it was",
            },
            Target::Level(for_level) => {
                let (heading, what, used) = match (for_level, named_of(for_level).and_then(named)) {
                    (ForLevel::Replace(_), Some(name)) => {
                        (format!("Picking {name} again, in place of its mask."), "the object", format!("Make this {name}'s mask, in place of the one it had"))
                    }
                    (ForLevel::Add(_), Some(name)) => (
                        format!("Touching up {name}: what it has is kept, with what you pick or paint added, or painted out."),
                        "what to add",
                        format!("Make this {name}'s mask"),
                    ),
                    _ => (
                        "Picking a new level; the levels already made are tinted in their colors.".to_string(),
                        "the object",
                        "Stand this on a level of its own, over the levels already made".to_string(),
                    ),
                };
                PickWords { heading: Some(heading), what, used, cancelled: "Close, leaving the levels as they were" }
            }
        }
    }

    /// The middle while picking: buttons, what the model is doing, and the
    /// photo within the crop with the marks and what the mask would keep.
    pub(super) fn pick_panel(&mut self, ui: &mut Ui) {
        let Some(picking) = &self.picking else {
            return;
        };
        let words = self.pick_words(picking.target);
        let mut asked = None;
        let (mut tool, mut brush) = (self.pick_tool, self.pick_brush);
        let width = ui.available_width();
        if let Some(heading) = &words.heading {
            ui.strong(heading);
        }
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.add_enabled(picking.can_undo(), egui::Button::new("Undo")).on_hover_text("Take back the last click or stroke (Ctrl+Z)").clicked() {
                asked = Some(Asked::Undo);
            }
            let any = !picking.marks().is_empty() && !picking.using();
            if ui.add_enabled(any, egui::Button::new("Clear")).on_hover_text("Take every click and stroke away; Undo brings them back").clicked() {
                asked = Some(Asked::Clear);
            }
            ui.separator();
            if ui.add_enabled(picking.can_step(-1), egui::Button::new("Smaller")).on_hover_text("The model's next smaller guess at what was meant: a part rather than the whole").clicked() {
                asked = Some(Asked::Step(-1));
            }
            if ui.add_enabled(picking.can_step(1), egui::Button::new("Larger")).on_hover_text("The model's next larger guess at what was meant: the whole rather than a part").clicked() {
                asked = Some(Asked::Step(1));
            }
            ui.label(guess_words(picking));
            ui.separator();
            let use_why = match picking.using() {
                true => "Bringing it to the photo's size…".to_string(),
                false => format!("Click {}, and wait for the model's answer; or paint with the brush", words.what),
            };
            if ui.add_enabled(picking.usable(), egui::Button::new("Use")).on_hover_text(&words.used).on_disabled_hover_text(use_why).clicked() {
                asked = Some(Asked::Use);
            }
            if ui.button("Cancel").on_hover_text(words.cancelled).clicked() {
                asked = Some(Asked::Cancel);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            ui.selectable_value(&mut tool, PickTool::Click, "Click")
                .on_hover_text("Tell the model what the object is with clicks: it answers each with the whole mask, corrected");
            ui.selectable_value(&mut tool, PickTool::Brush, "Brush")
                .on_hover_text("Paint parts of the photo into the mask or out of it by hand, over whatever the model answers: for what it will not be told");
            if tool == PickTool::Brush {
                let mut percent = brush * 100.0;
                let range = BRUSH_RANGE.start() * 100.0..=BRUSH_RANGE.end() * 100.0;
                let slider = egui::Slider::new(&mut percent, range).logarithmic(true).fixed_decimals(1).suffix("%").text("brush");
                ui.add(slider).on_hover_text("The brush's radius, as a share of the longer side of what is shown");
                brush = (percent / 100.0).clamp(*BRUSH_RANGE.start(), *BRUSH_RANGE.end());
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            match &picking.sight {
                Sight::Seeing { step, stopping } => {
                    if ui.add_enabled(!stopping, egui::Button::new("Stop")).accessible_name("Stop seeing the photo").clicked() {
                        asked = Some(Asked::Stop);
                    }
                    let (words, share) = match step {
                        _ if *stopping => ("Stopping…".to_string(), None),
                        Some(step) => step_words("MobileSAM", *step),
                        None => ("Starting…".to_string(), None),
                    };
                    match share {
                        Some(share) => {
                            let text = format!("Seeing the photo: {words}, {:.0}%", share * 100.0);
                            ui.add(egui::ProgressBar::new(share).text(text).desired_width(ui.available_width().min(420.0)));
                        }
                        None => {
                            ui.spinner();
                            ui.label(format!("Seeing the photo: {words}"));
                        }
                    }
                }
                Sight::Stopped | Sight::Failed(_) => {
                    match &picking.sight {
                        Sight::Failed(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                        _ => ui.label("Stopped before the photo was seen."),
                    };
                    if ui.button("Try again").clicked() {
                        asked = Some(Asked::Again);
                    }
                }
                Sight::Ready(_) => {
                    if picking.answering() || picking.using() {
                        ui.spinner();
                    }
                    match picking.failure() {
                        Some(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        None if tool == PickTool::Click && !picking.clicks().is_empty() && !picking.has_object_click() => {
                            ui.label(format!("Click on {} itself too: \"not\" points only say what to leave out.", words.what));
                        }
                        None => {
                            ui.weak(words.how(tool));
                        }
                    }
                }
            }
        });
        if self.settings.crop.is_some() {
            ui.weak(format!("Picking within the crop. Cropping close to {} first helps the model.", words.what));
        }
        (self.pick_tool, self.pick_brush) = (tool, brush);
        self.pick_picture(ui);
        match asked {
            Some(Asked::Undo) => self.pick_undo(),
            Some(Asked::Clear) => self.pick_clear(),
            Some(Asked::Step(step)) => self.pick_step(step),
            Some(Asked::Use) => self.use_pick(),
            Some(Asked::Cancel) => self.cancel_picking(),
            Some(Asked::Stop) => {
                if let Some(picking) = &mut self.picking
                    && let Sight::Seeing { stopping, .. } = &mut picking.sight
                {
                    *stopping = true;
                    self.host.stop_seeing(picking.ticket());
                }
            }
            Some(Asked::Again) => {
                let target = self.pick_target;
                self.cancel_picking();
                self.pick(target);
            }
            None => {}
        }
    }

    /// The picture of what the mask would keep, `rim` of its pixels to
    /// each side of the line along its edge: made again when the model
    /// answers, another guess is used or a mark changes. None while there
    /// is nothing to show.
    fn shown_picture(&mut self, ctx: &egui::Context, rim: usize) -> Option<TextureHandle> {
        let picking = self.picking.as_ref()?;
        let answer = picking.shown().map(|(request, _, guess)| (request, guess));
        let covered_for = (picking.ticket(), answer);
        if self.pick_shown.covered.as_ref().is_none_or(|(key, _)| *key != covered_for) {
            let covered = picking.covered(self.mask_under(picking.target));
            self.pick_shown.covered = Some((covered_for, covered));
            self.pick_shown.texture = None;
        }
        let texture_for = (picking.ticket(), picking.edits(), rim);
        if self.pick_shown.texture.as_ref().is_none_or(|(key, _)| *key != texture_for) {
            let covered = self.pick_shown.covered.as_ref().and_then(|(_, covered)| covered.as_ref());
            let texture = picking.kept(covered).map(|kept| {
                let (width, height) = picking.picture_size();
                let pixels = drawn(&kept, width, rim)
                    .into_iter()
                    .map(|how| match how {
                        Drawn::Inside => Color32::TRANSPARENT,
                        Drawn::Outside => Color32::from_black_alpha(VEIL),
                        Drawn::RimInside => Color32::WHITE,
                        Drawn::RimOutside => Color32::BLACK,
                    })
                    .collect();
                ctx.load_texture("pick shown", ColorImage::new([width, height], pixels), TextureOptions::LINEAR)
            });
            self.pick_shown.texture = Some((texture_for, texture));
        }
        self.pick_shown.texture.as_ref().and_then(|(_, texture)| texture.clone())
    }

    /// The photo within the crop, dimmed where the mask would not keep it,
    /// with a line along the mask's edge and the clicks marked; clicks and
    /// strokes on it are taken.
    fn pick_picture(&mut self, ui: &mut Ui) {
        let Some(texture) = self.image_preview.clone() else {
            return;
        };
        // The levels already made, each in its color, when picking for one.
        let level_tints = match self.picking.as_ref().map(|p| p.target) {
            Some(Target::Level(_)) => self.level_tints(ui.ctx()),
            _ => Vec::new(),
        };
        let Some(picking) = &self.picking else {
            return;
        };
        let (tool, brush) = (self.pick_tool, self.pick_brush);
        let what = self.pick_words(picking.target).what;
        let area = ui.available_rect_before_wrap();
        let (sense, name) = match tool {
            PickTool::Click => (Sense::click(), format!("The photo: click {what}; right-click or Shift-click what is not part of it")),
            PickTool::Brush => (Sense::drag(), "The photo: drag to paint it into the mask; right-drag or Shift-drag to paint it out".to_string()),
        };
        let response = ui.allocate_rect(area, sense).accessible_name(name);
        let image = View::FIT.placement(area.shrink(12.0), picking.part_size());
        let [l, t, r, b] = picking.part();
        let uv = Rect::from_min_max(pos2(l as f32, t as f32), pos2(r as f32, b as f32));
        let part_size = picking.part_size();
        let picture_width = picking.picture_size().0;
        let clicks = picking.clicks_in_part();
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
        painter.image(texture.id(), image, uv, Color32::WHITE);
        for tint in &level_tints {
            painter.image(tint.id(), image, uv, Color32::WHITE);
        }

        // What the mask would keep, as "Use" would make it: its edge a
        // line about a point and a half wide to each side on the screen.
        let rim = ((1.5 * picture_width as f32 / image.width().max(1.0)).ceil() as usize).clamp(1, 8);
        if let Some(shown) = self.shown_picture(ui.ctx(), rim) {
            ui.painter_at(image).image(shown.id(), image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }

        for click in clicks {
            let at = image.min + vec2(click.x, click.y) * image.size();
            let (fill, mark) = if click.object { (Color32::from_rgb(40, 190, 80), "+") } else { (Color32::from_rgb(220, 50, 50), "−") };
            painter.circle(at, 8.0, fill, egui::Stroke::new(2.0, Color32::WHITE));
            painter.text(at, egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(15.0), Color32::WHITE);
        }

        let at = |pos: Pos2| (pos - image.min) / image.size();
        let on = |share: Vec2| (0.0..=1.0).contains(&share.x) && (0.0..=1.0).contains(&share.y);
        let shift = ui.input(|i| i.modifiers.shift);
        match tool {
            PickTool::Click => {
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
                let clicked = if response.clicked() {
                    Some(!shift)
                } else if response.secondary_clicked() {
                    Some(false)
                } else {
                    None
                };
                if let Some(object) = clicked
                    && let Some(share) = response.interact_pointer_pos().map(at).filter(|&share| on(share))
                {
                    self.pick_click(share.x, share.y, object);
                }
            }
            PickTool::Brush => {
                // The brush as a ring where it would paint.
                let radius = brush * part_size[0].max(part_size[1]) as f32 * image.width() / part_size[0].max(1) as f32;
                if let Some(pos) = response.hover_pos().or(response.interact_pointer_pos()) {
                    ui.ctx().set_cursor_icon(CursorIcon::None);
                    painter.circle_stroke(pos, radius, egui::Stroke::new(3.0, Color32::BLACK));
                    painter.circle_stroke(pos, radius, egui::Stroke::new(1.5, Color32::WHITE));
                }
                let pos = response.interact_pointer_pos().map(at);
                if let Some(picking) = &mut self.picking {
                    if response.drag_started()
                        && let Some(share) = pos.filter(|&share| on(share))
                    {
                        let out = shift || response.dragged_by(egui::PointerButton::Secondary);
                        picking.stroke(share.x, share.y, brush, !out);
                    } else if response.dragged()
                        && let Some(share) = pos
                    {
                        picking.stroke_to(share.x, share.y);
                    }
                    if response.drag_stopped() {
                        picking.end_stroke();
                    }
                }
            }
        }
        let undo = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
        if ui.ctx().memory(|m| m.focused().is_none()) && ui.input_mut(|i| i.consume_shortcut(&undo)) {
            self.pick_undo();
        }
    }
}

/// The level a picking for `for_level` is about, if one already there.
fn named_of(for_level: ForLevel) -> Option<u64> {
    match for_level {
        ForLevel::New => None,
        ForLevel::Replace(id) | ForLevel::Add(id) => Some(id),
    }
}

/// Which of the model's guesses is in use, by size, and how sure it is.
fn guess_words(picking: &Picking) -> String {
    let Some((_, answer, guess)) = picking.shown() else {
        return "No guess yet".into();
    };
    let Some((sizes, at)) = picking.sizes() else {
        return "No guess yet".into();
    };
    let whose = match picking.choice() {
        Choice::Auto => "the model's choice",
        Choice::Guess(_) => "your choice",
    };
    format!(
        "Size {} of {}: about {:.0}% of the picture, confidence {:.2}, {whose}",
        at + 1,
        sizes.len(),
        picking.share(guess).unwrap_or(0.0) * 100.0,
        answer.guesses[guess].confidence
    )
}
