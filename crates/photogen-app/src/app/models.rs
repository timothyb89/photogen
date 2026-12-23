//! Depth maps and subject masks made in the screen by the image models:
//! the buttons on the map rows, a run's progress and its stop, asking
//! before a model is first fetched, and saving what was made.

use photogen_models::Step;

use super::*;
use crate::maps::{Made, MapJob, MapKind, ModelUse, step_words};
use crate::pick::Target;

/// Where a depth map or subject mask on screen came from.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum MapSource {
    /// Opened from this file.
    File(PathBuf),
    /// Made here by a model: a subject mask within the crop then in force,
    /// found by the subject model or picked by clicking. Saved to a file,
    /// once it has been.
    Made { crop: Option<[f64; 4]>, saved: Option<PathBuf>, picked: bool },
}

/// A model run going on.
pub(super) struct Making {
    ticket: u64,
    kind: MapKind,
    /// The step it last reported.
    pub(super) step: Option<Step>,
    /// The crop the subject is looked for within.
    crop: Option<[f64; 4]>,
    /// Which image it was made of, by count of images opened.
    image: u64,
    stopping: bool,
}

/// What each row says it is doing when the subject model runs within a crop.
const FIND_HELP: &str = "Find the photo's subject with BiRefNet lite, run on this machine; it takes about half a minute. \
    It looks within the crop if one is set: cropping to the subject first gives a better mask, \
    since on a wider view the model may take in what the subject sits on or in";

const PICK_HELP: &str = "Pick the subject yourself by clicking it, with MobileSAM run on this machine: \
    a click says \"this is it\", a right-click or Shift-click \"not this\", and the mask shows at once; \
    a brush paints in or out what the model will not be told. \
    It looks within the crop if one is set. In a browser it is slower, and slower still on one thread";

const PICK_KEPT_HELP: &str = "This mask was picked here: the view opens with the clicks and strokes it was picked with, to go on from. ";

const MEND_HELP: &str = "Keep the mask as it is and add to it, by picking another part with clicks, \
    or mend it with the brush: paint parts in or out by hand";

/// What a shading map is and where one comes from, for its row.
const SHADING_HELP: &str = "A picture of the light falling on the scene: white where it is fully lit, darker in shade. \
     With one, hard shadows are lifted before planning. No model here makes it: \
     `uv run tools/shading_map.py PHOTO OUT.png` does, on a computer with Python";

const MAKE_HELP: &str = "Estimate how near each part of the photo is with Depth Anything V2 Small, run on this machine; \
    it takes a few seconds, longer in a browser. The whole photo is used, whatever the crop";

/// A button's help, with the host's remark on how the models run there.
fn with_note(help: &str, note: &Option<String>) -> String {
    match note {
        Some(note) => format!("{help}.\n\n{note}."),
        None => help.to_string(),
    }
}

impl App {
    /// Makes a depth map or finds the subject with a model, once the user
    /// has agreed to fetching the model if it is not on this machine yet.
    pub fn make_map(&mut self, kind: MapKind) {
        let unavailable = self.host.why_no_model(ModelUse::Map(kind)).is_some();
        if self.making.is_some() || self.picking.is_some() || self.image.is_none() || unavailable {
            return;
        }
        if self.models_here(ModelUse::Map(kind)) {
            self.start_map(kind);
        } else {
            self.asking_fetch = Some(ModelUse::Map(kind));
        }
    }

    /// Whether every model file `use` needs is on this machine already.
    pub(super) fn models_here(&self, model_use: ModelUse) -> bool {
        model_use.files().iter().all(|&file| self.host.model_state(file).cached)
    }

    /// The user's answer to fetching a model: fetch it and run, or not.
    pub fn answer_fetch(&mut self, yes: bool) {
        match self.asking_fetch.take() {
            Some(ModelUse::Map(kind)) if yes => self.start_map(kind),
            Some(ModelUse::Pick) if yes => self.start_picking(),
            _ => {}
        }
    }

    /// Whether the screen is asking before fetching a model, and for what.
    pub fn asking_fetch(&self) -> Option<ModelUse> {
        self.asking_fetch
    }

    fn start_map(&mut self, kind: MapKind) {
        let Some((_, image)) = &self.image else {
            return;
        };
        self.map_tickets += 1;
        let crop = match kind {
            MapKind::Subject => self.settings.crop,
            MapKind::Depth => None,
        };
        let job = MapJob { ticket: self.map_tickets, kind, image: image.clone(), crop };
        self.making = Some(Making { ticket: job.ticket, kind, step: None, crop, image: self.loads[0], stopping: false });
        self.map_said.remove(&kind);
        self.host.make_map(job);
    }

    /// Stops the model run going on.
    pub fn stop_making(&mut self) {
        if let Some(making) = &mut self.making {
            making.stopping = true;
            self.host.stop_map(making.ticket);
        }
    }

    /// Which map a model is making now.
    pub fn making(&self) -> Option<MapKind> {
        self.making.as_ref().map(|m| m.kind)
    }

    /// The step the model running now last reported.
    pub fn making_step(&self) -> Option<Step> {
        self.making.as_ref().and_then(|m| m.step)
    }

    /// The depth map and subject mask on screen, opened or made.
    pub fn maps_on_screen(&self) -> (Option<&DepthMap>, Option<&SubjectMask>) {
        (self.depth.as_ref().map(|(_, d)| d), self.mask.as_ref().map(|(_, m)| m))
    }

    /// Whether the depth map and subject mask on screen were made here.
    pub fn maps_made_here(&self) -> (bool, bool) {
        let made = |source: Option<&MapSource>| matches!(source, Some(MapSource::Made { .. }));
        (made(self.depth.as_ref().map(|(s, _)| s)), made(self.mask.as_ref().map(|(s, _)| s)))
    }

    /// Asks where to save a map made here, and saves it.
    pub fn save_made(&mut self, kind: MapKind) {
        let stem = self.image.as_ref().map_or("photo".into(), |(p, _)| file_stem(p));
        let made = match kind {
            MapKind::Depth => self.depth.as_ref().map(|(_, d)| (Made::Depth(d.clone()), format!("{stem}-depth.png"))),
            MapKind::Subject => self.mask.as_ref().map(|(_, m)| (Made::Mask(m.clone()), format!("{stem}-mask.png"))),
        };
        if let Some((made, name)) = made {
            self.host.save_map(made, name);
        }
    }

    /// Whether the subject mask was found here within a crop other than the
    /// one now set, so that it may no longer fit the subject as cropped.
    pub fn mask_stale(&self) -> bool {
        matches!(&self.mask, Some((MapSource::Made { crop, .. }, _)) if *crop != self.settings.crop)
    }

    /// What the row of `kind` last said of a run, and whether it was a failure.
    pub fn map_said(&self, kind: MapKind) -> Option<&(bool, String)> {
        self.map_said.get(&kind)
    }

    /// Answers about model runs.
    pub(super) fn handle_maps(&mut self, event: Event) {
        match event {
            Event::MapStep { ticket, step } => {
                if let Some(making) = self.making.as_mut().filter(|m| m.ticket == ticket) {
                    making.step = Some(step);
                }
            }
            Event::MapStopped { ticket } => {
                if let Some(making) = self.making.take_if(|m| m.ticket == ticket) {
                    self.map_said.insert(making.kind, (false, "Stopped".into()));
                }
            }
            Event::MapMade { ticket, result } => {
                let Some(making) = self.making.take_if(|m| m.ticket == ticket) else {
                    return;
                };
                let kind = making.kind;
                match result {
                    // Made of an image no longer on screen: of no use.
                    Ok(_) if making.image != self.loads[0] => {
                        self.map_said.insert(kind, (false, format!("The {} was made of another image, so was let go", kind.noun())));
                    }
                    Ok((made, seconds)) => {
                        self.map_said.insert(kind, (false, format!("Made in {seconds:.0} s")));
                        match made {
                            Made::Depth(depth) => {
                                self.set_depth(Some((MapSource::Made { crop: None, saved: None, picked: false }, depth)));
                            }
                            Made::Mask(mask) => {
                                self.set_mask(Some((MapSource::Made { crop: making.crop, saved: None, picked: false }, mask)));
                            }
                        }
                    }
                    Err(e) => {
                        self.map_said.insert(kind, (true, capitalize(&e)));
                    }
                }
            }
            Event::MapSaved { kind, result } => match result {
                Ok(path) => {
                    let source = match kind {
                        MapKind::Depth => self.depth.as_mut().map(|(s, _)| s),
                        MapKind::Subject => self.mask.as_mut().map(|(s, _)| s),
                    };
                    if let Some(MapSource::Made { saved, .. }) = source {
                        *saved = Some(path.clone());
                    }
                    self.note(false, format!("Saved the {} to {}", kind.noun(), path.display()));
                }
                Err(e) => {
                    self.map_said.insert(kind, (true, capitalize(&e)));
                }
            },
            _ => {}
        }
    }

    /// The rows for the depth map and the subject mask, each with what it
    /// is, ways to open, make, clear and save it, and a run's progress, with
    /// the shading map's rows between them: the subject mask comes last so
    /// that the cutout's controls stand under it.
    pub(super) fn map_rows(&mut self, ui: &mut Ui) {
        egui::Grid::new("maps").num_columns(2).show(ui, |ui| {
            let depth_help = "A grayscale picture of the image in which lighter is nearer; flat prints then rise to follow the scene";
            self.map_row(ui, MapKind::Depth, "Depth map", depth_help);
            ui.end_row();
            self.shading_rows(ui);
            let mask_help = "A grayscale picture of the image, white where the subject is and black elsewhere; the print is then cut to the subject's outline";
            self.map_row(ui, MapKind::Subject, "Subject mask", mask_help);
            ui.end_row();
        });
    }

    /// The rows for the shading map: what it is, ways to open and clear it
    /// and, with one open, how much of the scene's shading the print keeps.
    /// No model here makes one; a helper outside the screen does.
    fn shading_rows(&mut self, ui: &mut Ui) {
        ui.label("Shading map:").on_hover_text(SHADING_HELP);
        ui.horizontal(|ui| {
            if ui.button("Open…").on_hover_text(SHADING_HELP).accessible_name("Open a shading map").clicked() {
                self.host.pick(FileKind::Shading);
            }
            if self.shading.is_some() && ui.button("Clear").accessible_name("Clear the shading map").clicked() {
                self.set_shading(None);
            }
            match &self.shading {
                None => {
                    ui.weak("none");
                }
                Some((path, _)) => {
                    ui.add(egui::Label::new(file_name(path)).truncate()).on_hover_text(path.display().to_string());
                }
            }
        });
        ui.end_row();
        if self.shading.is_none() {
            return;
        }
        {
            let has_mask = self.mask.is_some();
            let s = &mut self.settings;
            ui.label("");
            let mut percent = (s.shading_kept * 100.0).round();
            let kept = ui
                .add(egui::Slider::new(&mut percent, 0.0..=100.0).step_by(5.0).suffix("%").text("of the shading kept"))
                .on_hover_text(
                    "How much of the scene's shading the print keeps: 100% is the photo as it is, 0% as if evenly lit. \
                     Less lifts hard shadows, which otherwise print as dark patches, across a face for one; \
                     near 0% faces turn pale and lose their form",
                );
            if kept.changed() {
                s.shading_kept = percent / 100.0;
            }
            ui.end_row();
            ui.label("");
            let mut subject_only = has_mask && !s.shade_everywhere;
            let only = ui
                .add_enabled(has_mask, egui::Checkbox::new(&mut subject_only, "Lift shade on the subject only"))
                .on_hover_text(
                    "Lift shade only where the subject mask is white. A shading map calls the sky dark, and lifting that bleaches it",
                )
                .on_disabled_hover_text("With a subject mask, shade can be lifted on the subject alone, leaving the sky as it is");
            if only.changed() {
                s.shade_everywhere = !subject_only;
            }
            ui.end_row();
        }
    }

    fn map_row(&mut self, ui: &mut Ui, kind: MapKind, what: &str, help: &str) {
        ui.label(format!("{what}:")).on_hover_text(help);
        let noun = kind.noun();
        let source = match kind {
            MapKind::Depth => self.depth.as_ref().map(|(s, _)| s.clone()),
            MapKind::Subject => self.mask.as_ref().map(|(s, _)| s.clone()),
        };
        // How "Touch up…" stands, under the subject mask's row once there
        // is a mask: whether it can be used, and what it says if not.
        let mut mend = None;
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                if ui.button("Open…").on_hover_text(help).accessible_name(format!("Open a {noun}")).clicked() {
                    self.host.pick(match kind {
                        MapKind::Depth => FileKind::Depth,
                        MapKind::Subject => FileKind::Mask,
                    });
                }
                let (words, make_help) = match kind {
                    MapKind::Depth => ("Make", MAKE_HELP),
                    MapKind::Subject => ("Find", FIND_HELP),
                };
                let note = self.host.model_note();
                let unavailable = self.host.why_no_model(ModelUse::Map(kind));
                let idle = self.making.is_none() && self.picking.is_none() && self.image.is_some();
                let why_not = match (&self.making, &self.image) {
                    _ if unavailable.is_some() => capitalize(unavailable.as_deref().unwrap_or_default()),
                    (_, None) => "Open an image first".to_string(),
                    (Some(m), _) => format!("One model runs at a time: wait for the {} or stop it", m.kind.noun()),
                    _ if self.picking.is_some() => "One model runs at a time: finish picking first".to_string(),
                    _ => String::new(),
                };
                let make = ui
                    .add_enabled(idle && unavailable.is_none(), egui::Button::new(words))
                    .on_hover_text(with_note(make_help, &note))
                    .on_disabled_hover_text(why_not)
                    .accessible_name(match kind {
                        MapKind::Depth => "Make a depth map",
                        MapKind::Subject => "Find the subject",
                    });
                if make.clicked() {
                    self.make_map(kind);
                }
                if kind == MapKind::Subject {
                    let unavailable = self.host.why_no_model(ModelUse::Pick);
                    let why_not = match (&self.making, &self.image) {
                        _ if unavailable.is_some() => capitalize(unavailable.as_deref().unwrap_or_default()),
                        (_, None) => "Open an image first".to_string(),
                        (Some(m), _) => format!("One model runs at a time: wait for the {} or stop it", m.kind.noun()),
                        _ => "Picking now, in the middle".to_string(),
                    };
                    let help = match self.subject_pick_kept() {
                        true => format!("{PICK_KEPT_HELP}{PICK_HELP}"),
                        false => PICK_HELP.to_string(),
                    };
                    let pick = ui
                        .add_enabled(idle && unavailable.is_none(), egui::Button::new("Pick…"))
                        .on_hover_text(with_note(&help, &note))
                        .on_disabled_hover_text(&why_not)
                        .accessible_name("Pick the subject by clicking it");
                    if pick.clicked() {
                        self.pick(Target::Subject);
                    }
                    if source.is_some() {
                        mend = Some((idle && unavailable.is_none(), with_note(MEND_HELP, &note), why_not));
                    }
                }
                if source.is_some() && ui.button("Clear").accessible_name(format!("Clear the {noun}")).clicked() {
                    match kind {
                        MapKind::Depth => self.set_depth(None),
                        MapKind::Subject => self.set_mask(None),
                    }
                }
                match &source {
                    None => {
                        ui.weak("none");
                    }
                    Some(MapSource::File(path)) => {
                        ui.add(egui::Label::new(file_name(path)).truncate()).on_hover_text(path.display().to_string());
                    }
                    Some(MapSource::Made { saved, crop, picked }) => {
                        if ui.button("Save…").on_hover_text(format!("Write the {noun} as a PNG, to use again or touch up elsewhere")).accessible_name(format!("Save the {noun}")).clicked() {
                            self.save_made(kind);
                        }
                        let made = match (kind, crop, picked) {
                            (MapKind::Subject, Some(_), true) => "picked here, within the crop",
                            (MapKind::Subject, None, true) => "picked here",
                            (MapKind::Subject, Some(_), false) => "made here, within the crop",
                            _ => "made here",
                        };
                        let shown = match saved {
                            Some(path) => format!("{made}; saved as {}", file_name(path)),
                            None => made.to_string(),
                        };
                        let hover = saved.as_ref().map_or_else(|| "Not saved: Save… writes it as a PNG".to_string(), |p| p.display().to_string());
                        ui.add(egui::Label::new(shown).truncate()).on_hover_text(hover);
                    }
                }
            });
            if let Some((free, help, why_not)) = mend {
                let touch_up = ui
                    .add_enabled(free, egui::Button::new("Touch up…"))
                    .on_hover_text(help)
                    .on_disabled_hover_text(why_not)
                    .accessible_name("Touch up the subject mask");
                if touch_up.clicked() {
                    self.pick(Target::Mend);
                }
            }
            if let Some(making) = self.making.as_ref().filter(|m| m.kind == kind) {
                let stopping = making.stopping;
                let (words, share) = match making.step {
                    Some(step) => step_words(kind.model().name, step),
                    None => ("Starting…".to_string(), None),
                };
                ui.horizontal(|ui| {
                    if ui.add_enabled(!stopping, egui::Button::new("Stop")).accessible_name(format!("Stop making the {noun}")).clicked() {
                        self.stop_making();
                    }
                    let words = if stopping { "Stopping…".to_string() } else { words };
                    match share {
                        Some(share) if !stopping => {
                            let text = format!("{words}, {:.0}%", share * 100.0);
                            ui.add(egui::ProgressBar::new(share).text(text.clone()).desired_width(ui.available_width()))
                                .on_hover_text(text);
                        }
                        _ => {
                            ui.spinner();
                            ui.add(egui::Label::new(words.clone()).truncate()).on_hover_text(words);
                        }
                    }
                });
            } else if let Some((error, said)) = self.map_said.get(&kind) {
                match error {
                    true => ui.add(egui::Label::new(RichText::new(said).color(ui.visuals().error_fg_color)).wrap()),
                    false => ui.weak(said),
                };
            }
            if kind == MapKind::Subject && self.mask_stale() {
                let picked = matches!(source, Some(MapSource::Made { picked: true, .. }));
                ui.horizontal_wrapped(|ui| {
                    let free = self.making.is_none() && self.picking.is_none();
                    if picked {
                        ui.label(RichText::new("Picked within a different crop").color(ui.visuals().warn_fg_color))
                            .on_hover_text("The crop has changed since the subject was picked; picking it again within the new crop may fit it better");
                        if ui.add_enabled(free, egui::Button::new("Pick again")).on_hover_text(PICK_HELP).clicked() {
                            self.pick(Target::Subject);
                        }
                    } else {
                        ui.label(RichText::new("Found within a different crop").color(ui.visuals().warn_fg_color))
                            .on_hover_text("The crop has changed since the subject was found; finding it again within the new crop may fit it better");
                        let free = free && self.host.why_no_model(ModelUse::Map(MapKind::Subject)).is_none();
                        if ui.add_enabled(free, egui::Button::new("Find again")).on_hover_text(FIND_HELP).clicked() {
                            self.make_map(MapKind::Subject);
                        }
                    }
                });
            }
        });
    }

    /// Asks before a model is first fetched: what, how big, from where and
    /// where it will be kept.
    pub(super) fn fetch_window(&mut self, ctx: &egui::Context) {
        let Some(model_use) = self.asking_fetch else {
            return;
        };
        // Only what is missing is fetched, and so named.
        let missing: Vec<_> =
            model_use.files().iter().map(|&file| self.host.model_state(file)).filter(|state| !state.cached).collect();
        // Every file was handed over by hand while asking: nothing is left
        // to fetch, so it runs.
        if missing.is_empty() {
            self.answer_fetch(true);
            return;
        }
        let takes_files = self.host.takes_model_files();
        let mut take = None;
        let megabytes = missing.iter().map(|s| s.model.size).sum::<u64>() as f64 / 1e6;
        let mut answer = None;
        let mut open = true;
        egui::Window::new("Fetch a model?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .default_pos(ctx.content_rect().center() - vec2(280.0, 150.0))
            .show(ctx, |ui| {
                let what = model_use.doing();
                let described: Vec<String> = missing
                    .iter()
                    .map(|s| format!("{}, a model file of {:.0} MB published under the {} licence", s.model.name, s.model.size as f64 / 1e6, s.model.licence))
                    .collect();
                let them = if missing.len() == 1 { "It is" } else { "They are" };
                ui.add(
                    egui::Label::new(format!(
                        "{what} needs {}. {them} fetched once from Hugging Face and kept where shown, for next time. \
                         The photo never leaves this machine.",
                        described.join(", and ")
                    ))
                    .wrap(),
                );
                ui.add_space(4.0);
                egui::Grid::new("fetch").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    for state in &missing {
                        if missing.len() > 1 {
                            ui.strong(state.model.name);
                            ui.end_row();
                        }
                        ui.weak("From");
                        ui.add(egui::Label::new(state.model.url()).wrap());
                        ui.end_row();
                        ui.weak("Kept at");
                        match &state.path {
                            Some(path) => ui.add(egui::Label::new(path.display().to_string()).wrap()),
                            None => ui.colored_label(
                                ui.visuals().error_fg_color,
                                "No folder can be found to keep it in; set PHOTOGEN_MODELS to one",
                            ),
                        };
                        ui.end_row();
                        if takes_files {
                            ui.weak("Or");
                            if ui
                                .button("Pick the file…")
                                .on_hover_text("Use a copy downloaded from the address above; it is checked before it is kept")
                                .accessible_name(format!("Pick a downloaded copy of {}", state.model.name))
                                .clicked()
                            {
                                take = Some(state.model);
                            }
                            ui.end_row();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("Fetch {megabytes:.0} MB and run")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Not now").clicked() {
                        answer = Some(false);
                    }
                });
            });
        if !open {
            answer = Some(false);
        }
        if let Some(model) = take {
            self.host.take_model_file(model);
        }
        if let Some(yes) = answer {
            self.answer_fetch(yes);
        }
    }
}
