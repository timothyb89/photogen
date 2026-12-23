//! Depth maps and subject masks made in the screen by the image models:
//! the buttons on the map rows, a run's progress and its stop, asking
//! before a model is first fetched, and saving what was made.

use photogen_models::Step;

use super::*;
use crate::maps::{Made, MapJob, MapKind, ModelUse, step_words};
use crate::pick::Target;
use crate::ui;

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

/// What finding the subject does, for its button.
const FIND_HELP: &str = "Find the subject with a model run on this machine, in about half a minute. \
    It looks within the crop, so crop close to the subject for a cleaner mask";

const PICK_HELP: &str = "Pick the subject by clicking it: click to take a part in, right-click or Shift-click to leave one out, \
    and paint by hand with the brush. It looks within the crop if one is set, and is slower in a browser";

const PICK_KEPT_HELP: &str = "Go on from the clicks and strokes this mask was picked with. ";

const MEND_HELP: &str = "Add to the mask by picking another part, or paint parts in or out with the brush";

/// What a shading map is for and where one comes from, for its row.
const SHADING_HELP: &str = "Lift hard shadows, given a picture of the light on the scene, white where fully lit. \
     Make one with `uv run tools/shading_map.py PHOTO OUT.png`";

const MAKE_HELP: &str = "Make a depth map with a model run on this machine, in a few seconds, longer in a browser. \
    It uses the whole photo, whatever the crop";

/// What the depth map's and the subject mask's rows are for.
const DEPTH_HELP: &str = "Let a flat print's surface rise and fall with the scene. Lighter is nearer";
const MASK_HELP: &str = "Cut the print to the subject's outline. White is the subject, black the rest";

/// A button's help, with the host's remark on how the models run there.
fn with_note(help: &str, note: &Option<String>) -> String {
    match note {
        Some(note) => format!("{help}.\n\n{note}."),
        None => help.to_string(),
    }
}

/// What a map's row was asked to do this frame, done once the row is drawn.
#[derive(Clone, Copy)]
enum Asked {
    Open,
    Make,
    Pick(Target),
    Save,
    Clear,
}

/// A button on a map's row that runs a model: whether it can now, what it
/// does, and why it cannot when it cannot.
#[derive(Clone)]
struct Action {
    free: bool,
    help: String,
    why_not: String,
}

impl Action {
    /// The button, saying `words` and known to a screen reader as `name`.
    /// Returns whether it was pressed.
    fn button(&self, ui: &mut Ui, words: &str, name: &str) -> bool {
        ui.add_enabled(self.free, egui::Button::new(words))
            .on_hover_text(&self.help)
            .on_disabled_hover_text(&self.why_not)
            .accessible_name(name)
            .clicked()
    }
}

/// The "…" button at the right of a row, and the menu of the row's rarer
/// actions it opens.
fn more_menu(ui: &mut Ui, name: &str, items: impl FnOnce(&mut Ui)) {
    let button = ui::button::icon(ui, ui::icon::Icon::More, name);
    egui::Popup::menu(&button).align(egui::RectAlign::BOTTOM_END).show(items);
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

    /// The rows for the depth map, the shading map and the subject mask,
    /// each with its file's name and what can be done with it, a run's
    /// progress under it while a model makes it, and what the run said.
    pub(super) fn map_rows(&mut self, ui: &mut Ui) {
        self.map_row(ui, MapKind::Depth, "Depth map", DEPTH_HELP);
        self.shading_row(ui);
        self.map_row(ui, MapKind::Subject, "Subject mask", MASK_HELP);
    }

    /// The shading map's row: its file, opened and cleared. No model here
    /// makes one; a helper outside the screen does. How much of the
    /// shading the print keeps is in the settings.
    fn shading_row(&mut self, ui: &mut Ui) {
        let name = self.shading.as_ref().map(|(path, _)| (file_name(path), path.display().to_string()));
        let (mut open, mut clear) = (false, false);
        let open_button = |ui: &mut Ui, words: &str| {
            ui.button(words).on_hover_text(SHADING_HELP).accessible_name("Open a shading map").clicked()
        };
        ui::file::row(ui, "Shading map", SHADING_HELP, name.as_ref().map(|n| n.0.as_str()), name.as_ref().map(|n| n.1.as_str()), "none", |ui| {
            if name.is_some() {
                more_menu(ui, "More for the shading map", |ui| {
                    open |= open_button(ui, "Open another…");
                    clear |= ui.button("Clear").on_hover_text("Plan without the shading map").accessible_name("Clear the shading map").clicked();
                });
            } else {
                open = open_button(ui, "Open…");
            }
        });
        if open {
            self.host.pick(FileKind::Shading);
        }
        if clear {
            self.set_shading(None);
        }
    }

    /// The row of a depth map or subject mask: where it came from, the
    /// buttons that open, make, find or pick it (those used most on the
    /// row, the rest in its menu), and under it a run's progress, what the
    /// run said, or that the mask was found within another crop.
    fn map_row(&mut self, ui: &mut Ui, kind: MapKind, what: &str, help: &str) {
        let noun = kind.noun();
        let source = match kind {
            MapKind::Depth => self.depth.as_ref().map(|(s, _)| s.clone()),
            MapKind::Subject => self.mask.as_ref().map(|(s, _)| s.clone()),
        };
        let note = self.host.model_note();
        let idle = self.making.is_none() && self.picking.is_none() && self.image.is_some();
        // Why a model cannot be run now, said on hovering over its button.
        let busy = |unavailable: &Option<String>| match (&self.making, &self.image) {
            _ if unavailable.is_some() => capitalize(unavailable.as_deref().unwrap_or_default()),
            (_, None) => "Open an image first".to_string(),
            (Some(m), _) => format!("Wait for the {} to be made, or stop it. One model runs at a time", m.kind.noun()),
            _ if self.picking.is_some() => "Finish picking first. One model runs at a time".to_string(),
            _ => String::new(),
        };
        let unavailable = self.host.why_no_model(ModelUse::Map(kind));
        let make = Action { free: idle && unavailable.is_none(), help: with_note(match kind {
            MapKind::Depth => MAKE_HELP,
            MapKind::Subject => FIND_HELP,
        }, &note), why_not: busy(&unavailable) };
        let unavailable = self.host.why_no_model(ModelUse::Pick);
        let pick_help = match self.subject_pick_kept() {
            true => format!("{PICK_KEPT_HELP}{PICK_HELP}"),
            false => PICK_HELP.to_string(),
        };
        let pick = Action { free: idle && unavailable.is_none(), help: with_note(&pick_help, &note), why_not: busy(&unavailable) };
        let mend = Action { help: with_note(MEND_HELP, &note), ..pick.clone() };
        let stale = kind == MapKind::Subject && self.mask_stale();
        let picked = matches!(source, Some(MapSource::Made { picked: true, .. }));

        // What the row names: the file, or where the map was made.
        let (name, whole) = match &source {
            None => (None, None),
            Some(MapSource::File(path)) => (Some(file_name(path)), Some(path.display().to_string())),
            Some(MapSource::Made { saved, crop, picked }) => {
                // The row names it shortly; hovering says the rest.
                let made = if *picked { "picked here" } else { "made here" };
                let within = if crop.is_some() { ", within the crop" } else { "" };
                match saved {
                    Some(path) => (Some(file_name(path)), Some(format!("{}{within}, saved to {}", capitalize(made), path.display()))),
                    None => (Some(made.to_string()), Some(format!("{}{within}. Save it from the row's menu to keep it as a PNG", capitalize(made)))),
                }
            }
        };

        let mut asked = None;
        ui::file::row(ui, what, help, name.as_deref(), whole.as_deref(), "none", |ui| {
            let open = |ui: &mut Ui, words: &str| ui.button(words).on_hover_text(help).accessible_name(format!("Open a {noun}")).clicked();
            let make_words = match (kind, source.is_some()) {
                (MapKind::Depth, false) => "Make",
                (MapKind::Depth, true) => "Make again",
                (MapKind::Subject, false) => "Find",
                (MapKind::Subject, true) => "Find again",
            };
            let make_name = match kind {
                MapKind::Depth => "Make a depth map",
                MapKind::Subject => "Find the subject",
            };
            let pick_words = if source.is_some() { "Pick again…" } else { "Pick…" };
            match (kind, &source) {
                (MapKind::Depth, None) => {
                    if make.button(ui, make_words, make_name) {
                        asked = Some(Asked::Make);
                    }
                    if open(ui, "Open…") {
                        asked = Some(Asked::Open);
                    }
                }
                (MapKind::Subject, None) => {
                    more_menu(ui, "More for the subject mask", |ui| {
                        if open(ui, "Open…") {
                            asked = Some(Asked::Open);
                        }
                    });
                    if make.button(ui, make_words, make_name) {
                        asked = Some(Asked::Make);
                    }
                    if pick.button(ui, pick_words, "Pick the subject by clicking it") {
                        asked = Some(Asked::Pick(Target::Subject));
                    }
                }
                (_, Some(source)) => {
                    let made = matches!(source, MapSource::Made { .. });
                    more_menu(ui, &format!("More for the {noun}"), |ui| {
                        if make.button(ui, make_words, make_name) {
                            asked = Some(Asked::Make);
                        }
                        if kind == MapKind::Subject {
                            if pick.button(ui, pick_words, "Pick the subject by clicking it") {
                                asked = Some(Asked::Pick(Target::Subject));
                            }
                            // On the row itself unless finding or picking
                            // again has its place there.
                            if stale && mend.button(ui, "Touch up…", "Touch up the subject mask") {
                                asked = Some(Asked::Pick(Target::Mend));
                            }
                        }
                        if open(ui, "Open another…") {
                            asked = Some(Asked::Open);
                        }
                        if made
                            && ui
                                .button("Save…")
                                .on_hover_text(format!("Save the {noun} as a PNG, to use again or touch up in another program"))
                                .accessible_name(format!("Save the {noun}"))
                                .clicked()
                        {
                            asked = Some(Asked::Save);
                        }
                        if ui.button("Clear").on_hover_text(format!("Plan without the {noun}")).accessible_name(format!("Clear the {noun}")).clicked() {
                            asked = Some(Asked::Clear);
                        }
                    });
                    // A mask found or picked within another crop is found
                    // or picked again; any other is touched up.
                    if kind == MapKind::Subject {
                        let again = match (stale, picked) {
                            (true, true) => pick.button(ui, "Pick again", "Pick the subject again within this crop").then_some(Asked::Pick(Target::Subject)),
                            (true, false) => make.button(ui, "Find again", "Find the subject again within this crop").then_some(Asked::Make),
                            (false, _) => mend.button(ui, "Touch up…", "Touch up the subject mask").then_some(Asked::Pick(Target::Mend)),
                        };
                        asked = again.or(asked);
                    }
                }
            }
        });

        // A run of the model making this map: how far it has got, and its stop.
        if let Some(making) = self.making.as_ref().filter(|m| m.kind == kind) {
            let stopping = making.stopping;
            let (words, share) = match making.step {
                Some(step) => step_words(kind.model().name, step),
                None => ("Starting…".to_string(), None),
            };
            let words = if stopping { "Stopping…".to_string() } else { words };
            let mut stop = false;
            ui::prop::row(ui, "", "", |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    stop = ui.add_enabled(!stopping, egui::Button::new("Stop")).accessible_name(format!("Stop making the {noun}")).clicked();
                    match share {
                        Some(share) if !stopping => {
                            let percent = format!("{:.0}%", share * 100.0);
                            let text = format!("{words}, {percent}");
                            // The share alone when the words do not fit in the bar.
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let room = ui.available_width() - 2.0 * ui.spacing().button_padding.x;
                            let fits = ui.painter().layout_no_wrap(text.clone(), font, ui::theme::color::TEXT).size().x <= room;
                            let shown = if fits { text.clone() } else { percent };
                            ui.add(egui::ProgressBar::new(share).text(shown).desired_width(ui.available_width()).desired_height(ui::theme::ROW))
                                .on_hover_text(text);
                        }
                        _ => {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.spinner();
                                ui.add(egui::Label::new(words.clone()).truncate()).on_hover_text(words);
                            });
                        }
                    }
                });
            });
            if stop {
                self.stop_making();
            }
        } else if let Some((error, said)) = self.map_said.get(&kind) {
            ui::prop::note(ui, if *error { ui::Kind::Error } else { ui::Kind::Note }, said);
        }
        if stale {
            let said = match picked {
                true => "Picked within another crop. Pick it again to fit this one.",
                false => "Found within another crop. Find it again to fit this one.",
            };
            ui::prop::note(ui, ui::Kind::Warning, said);
        }

        match asked {
            Some(Asked::Open) => self.host.pick(match kind {
                MapKind::Depth => FileKind::Depth,
                MapKind::Subject => FileKind::Mask,
            }),
            Some(Asked::Make) => self.make_map(kind),
            Some(Asked::Pick(target)) => self.pick(target),
            Some(Asked::Save) => self.save_made(kind),
            Some(Asked::Clear) => match kind {
                MapKind::Depth => self.set_depth(None),
                MapKind::Subject => self.set_mask(None),
            },
            None => {}
        }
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
