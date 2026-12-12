//! Picking the subject by clicking it: "Pick…" on the subject mask's row
//! opens a view of the photo within the crop in the middle, where a click
//! says "this is it", a right-click or Shift-click "not this", and the
//! model's guess shows over the photo as a tint as soon as it answers.
//! "Use" makes it the subject mask, as a mask found or opened would be.

use photogen_models::{Choice, objects::LOW_SIDE, objects::SIDE, objects::fitted_size};

use super::*;
use crate::maps::{ModelUse, step_words, subject_rect};
use crate::pick::{ForLevel, PickJob, Picking, Sight, Target};

/// The tint over what the guess in use takes in, and how strong it is
/// where the model is sure.
const TINT: [u8; 3] = [40, 150, 255];
const TINT_ALPHA: f32 = 130.0;

/// What the picking view says for what is being picked.
struct PickWords {
    /// What the picking is for, above the buttons, when it is a level.
    heading: Option<String>,
    /// What to click, as "the subject".
    what: &'static str,
    /// What "Use" does, and what "Cancel" leaves.
    used: String,
    cancelled: &'static str,
}

impl PickWords {
    /// Says how to click, under the picking view's buttons.
    fn how(&self) -> String {
        format!("Click {}. Right-click, or Shift-click, what is not part of it. Ctrl+Z undoes a click.", self.what)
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
        self.picking = Some(Picking::new(self.pick_target, ticket, self.loads[0], size, crop, rect));
        self.pick_tint = None;
        self.set_cropping(false);
        self.placing = false;
        self.map_said.remove(&MapKind::Subject);
        self.host.see_for_picking(job);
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

    /// Takes back the last click, or the clearing of them.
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

    /// Makes the guess in use the mask it is picked for, once it answers
    /// the clicks as they are; the view closes when the mask arrives.
    pub fn use_pick(&mut self) {
        if let Some(pick) = self.picking.as_mut().and_then(Picking::take) {
            self.host.make_picked(pick);
        }
    }

    /// Closes the picking view and leaves the masks as they were.
    pub fn cancel_picking(&mut self) {
        if let Some(picking) = self.picking.take()
            && matches!(picking.sight, Sight::Seeing { .. })
        {
            self.host.stop_seeing(picking.ticket());
        }
        self.pick_tint = None;
    }

    /// How long the model took to answer the last clicks, in seconds.
    pub fn pick_seconds(&self) -> Option<f64> {
        self.pick_seconds
    }

    /// Follows the image and crop under the picking, and asks the model
    /// about clicks it has not answered.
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
            self.pick_tint = None;
            self.host.see_for_picking(PickJob { ticket: self.map_tickets, image: image.clone(), crop });
        }
        if let Some((request, clicks)) = picking.next_request() {
            self.host.answer_clicks(picking.ticket(), request, clicks);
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
                Ok(mask) => {
                    let (target, crop) = (picking.target, picking.crop());
                    self.picking = None;
                    self.pick_tint = None;
                    match target {
                        Target::Subject => {
                            self.set_mask(Some((MapSource::Made { crop, saved: None, picked: true }, mask)));
                            self.map_said.insert(MapKind::Subject, (false, "Picked".into()));
                        }
                        Target::Level(for_level) => self.level_picked(for_level, mask, crop),
                    }
                }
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
            Target::Level(for_level) => {
                let (heading, used) = match (for_level, named_of(for_level).and_then(named)) {
                    (ForLevel::Replace(_), Some(name)) => {
                        (format!("Picking {name} again: its mask is not shown."), format!("Make this {name}'s mask, in place of the one it had"))
                    }
                    (ForLevel::Add(_), Some(name)) => {
                        (format!("Adding a part to {name}, which is tinted in its color."), format!("Add this to {name}, to stand on the same level"))
                    }
                    _ => (
                        "Picking a new level; the levels already made are tinted in their colors.".to_string(),
                        "Stand this on a level of its own, over the levels already made".to_string(),
                    ),
                };
                PickWords { heading: Some(heading), what: "the object", used, cancelled: "Close, leaving the levels as they were" }
            }
        }
    }

    /// The middle while picking: buttons, what the model is doing, and the
    /// photo within the crop with the clicks and the guess in use over it.
    pub(super) fn pick_panel(&mut self, ui: &mut Ui) {
        let Some(picking) = &self.picking else {
            return;
        };
        let words = self.pick_words(picking.target);
        let mut asked = None;
        let width = ui.available_width();
        if let Some(heading) = &words.heading {
            ui.strong(heading);
        }
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.add_enabled(picking.can_undo(), egui::Button::new("Undo")).on_hover_text("Take back the last click (Ctrl+Z)").clicked() {
                asked = Some(Asked::Undo);
            }
            let any = !picking.clicks().is_empty() && !picking.using();
            if ui.add_enabled(any, egui::Button::new("Clear")).on_hover_text("Take every click away; Undo brings them back").clicked() {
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
            let usable = picking.current() && !picking.answering() && !picking.using();
            let use_why = match picking.using() {
                true => "Bringing it to the photo's size…".to_string(),
                false => format!("Click {}, and wait for the model's answer", words.what),
            };
            if ui.add_enabled(usable, egui::Button::new("Use")).on_hover_text(&words.used).on_disabled_hover_text(use_why).clicked() {
                asked = Some(Asked::Use);
            }
            if ui.button("Cancel").on_hover_text(words.cancelled).clicked() {
                asked = Some(Asked::Cancel);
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
                        None if !picking.clicks().is_empty() && !picking.has_object_click() => {
                            ui.label(format!("Click on {} itself too: \"not\" points only say what to leave out.", words.what));
                        }
                        None => {
                            ui.weak(words.how());
                        }
                    }
                }
            }
        });
        if self.settings.crop.is_some() {
            ui.weak(format!("Picking within the crop. Cropping close to {} first helps the model.", words.what));
        }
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

    /// The photo within the crop, the guess in use tinted over it and the
    /// clicks marked; clicks on it are taken.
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
        let what = self.pick_words(picking.target).what;
        let area = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(area, Sense::click())
            .accessible_name(format!("The photo: click {what}; right-click or Shift-click what is not part of it"));
        let image = View::FIT.placement(area.shrink(12.0), picking.part_size());
        let [l, t, r, b] = picking.part();
        let uv = Rect::from_min_max(pos2(l as f32, t as f32), pos2(r as f32, b as f32));
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
        painter.image(texture.id(), image, uv, Color32::WHITE);
        for tint in &level_tints {
            painter.image(tint.id(), image, uv, Color32::WHITE);
        }

        // The tint, from the model's own low mask: its cells cover the
        // photo seen and a little past its right and bottom edges.
        if let Some((request, answer, guess)) = picking.shown() {
            let key = (picking.ticket(), request, guess);
            if self.pick_tint.as_ref().is_none_or(|(k, _)| *k != key) {
                let preview = answer.preview(guess);
                let pixels = preview
                    .shares
                    .iter()
                    .map(|&s| Color32::from_rgba_unmultiplied(TINT[0], TINT[1], TINT[2], (s * TINT_ALPHA) as u8))
                    .collect();
                let tint = ColorImage::new([preview.width, preview.height], pixels);
                let texture = ui.ctx().load_texture("pick tint", tint, TextureOptions::LINEAR);
                self.pick_tint = Some((key, texture));
            }
            if let Some((_, tint)) = &self.pick_tint {
                let (fit_width, fit_height) = fitted_size(answer.size().0, answer.size().1);
                let [cells_x, cells_y] = tint.resolution();
                let cell = (SIDE / LOW_SIDE) as f32;
                let covered = vec2(cells_x as f32 * cell / fit_width as f32, cells_y as f32 * cell / fit_height as f32);
                let over = Rect::from_min_size(image.min, image.size() * covered);
                ui.painter_at(image).image(tint.id(), over, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
            }
        }

        for click in picking.clicks_in_part() {
            let at = image.min + vec2(click.x, click.y) * image.size();
            let (fill, mark) = if click.object { (Color32::from_rgb(40, 190, 80), "+") } else { (Color32::from_rgb(220, 50, 50), "−") };
            painter.circle(at, 8.0, fill, egui::Stroke::new(2.0, Color32::WHITE));
            painter.text(at, egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(15.0), Color32::WHITE);
        }

        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        let at = |pos: Pos2| {
            let share = (pos - image.min) / image.size();
            ((0.0..=1.0).contains(&share.x) && (0.0..=1.0).contains(&share.y)).then_some(share)
        };
        let shift = ui.input(|i| i.modifiers.shift);
        let clicked = if response.clicked() {
            Some(!shift)
        } else if response.secondary_clicked() {
            Some(false)
        } else {
            None
        };
        if let Some(object) = clicked
            && let Some(share) = response.interact_pointer_pos().and_then(at)
        {
            self.pick_click(share.x, share.y, object);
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
