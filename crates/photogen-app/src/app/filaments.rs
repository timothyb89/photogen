//! The filament screen: sets suggested for the image, and the library's own
//! list, where filaments are added, changed, removed and brought in from
//! other libraries. HueForge's files are only read; a change is written to
//! the user's own library.

use photogen_core::filament::{READINGS_TO_AGREE, Taken, agreement};
use photogen_core::recipe::StackConfig;

use super::*;
use crate::library::{self, Change, Form, LibraryFile, Target};
use photogen_io::start::{Better, polymaker};
use crate::suggestions::{Ask, Bought, SuggestJob, Suggested};
use photogen_core::suggest::WORTHWHILE_GAIN;

/// Everything a ranking of filament sets depends on, compared frame to frame
/// to tell when to rank again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SuggestKey {
    /// Loads of the image, its maps and the library.
    loads: [u64; 3],
    crop: Option<[f64; 4]>,
    cutout: bool,
    /// The level, by id, whose part of the picture is judged, for its own
    /// filaments; what the print's filaments print when none.
    level: Option<u64>,
    /// The levels in order, by id, and for the print's filaments whether
    /// each has filaments of its own: which part of the picture each set
    /// prints follows from them.
    levels: Vec<(u64, bool)>,
    config: StackConfig,
    ask: Ask,
}

/// Whether something said once has been said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Told {
    #[default]
    NotYet,
    /// In the form open now.
    Showing,
    Done,
}

/// What the add form says once, the first time a filament is added by hand.
const VALUES_ARE_A_GUIDE: &str = "A color and TD from a maker's page or HueForge's lists are a rough guide. On one \
    printed sheet, colors planned from such values missed by 15.4 on average, against 2.3 for filaments measured from \
    a printed chart (about 2 is just noticeable). The tool plans with what it has; measuring a filament means printing \
    a chart (`photogen calibration`) and reading its photo (`photogen calibrate`), from the command line for now.";

/// A step toward a first plan that a button can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NextStep {
    OpenImage,
    /// The set-up guide, which makes a first library.
    SetUp,
    Suggest,
}

/// The library window's state.
#[derive(Default)]
pub(super) struct Manage {
    pub(super) open: bool,
    pub(super) filter: String,
    /// The filament being added or changed.
    pub(super) form: Option<Form>,
    /// The filament whose removal waits to be confirmed, by brand and name.
    pub(super) removing: Option<(String, String)>,
    /// Whether an import brings in only the filaments marked as owned.
    pub(super) owned_only: bool,
    /// What the last change or import came to, and whether it failed.
    pub(super) said: Option<(bool, String)>,
    /// Whether the add form has said that typed-in values are a rough
    /// guide: it says so in the first one opened, once a run.
    pub(super) values_told: Told,
    /// The window offering filaments better colors and TDs, while open.
    pub(super) updating: Option<Updating>,
}

/// The window offering filaments better colors and TDs: which of them the
/// user has unticked, and why the last update was refused.
#[derive(Default)]
pub(super) struct Updating {
    /// By brand and name; every filament offered is ticked to begin with.
    pub(super) unticked: Vec<(String, String)>,
    pub(super) error: Option<String>,
}

impl Updating {
    fn ticked(&self, b: &Better) -> bool {
        !self.unticked.iter().any(|(brand, name)| *brand == b.brand && *name == b.name)
    }
}

/// Where a better value comes from, in words: the maker's published
/// values, naming the maker's filament where the library calls it
/// otherwise, or the filament's own TD1S readings.
pub(super) fn better_source(b: &Better) -> String {
    let maker = &polymaker().owner;
    let label = format!("{} {}", b.brand, b.name);
    match &b.published_as {
        Some(theirs) if theirs == label.trim() => format!("{maker}'s published values"),
        Some(theirs) => format!("{maker}'s published values for {theirs}"),
        None => format!("its TD1S readings ({maker} lists none)"),
    }
}

/// What taking `better` did, in words, for saying it was done.
fn updated_words(better: &[Better]) -> String {
    let maker = &polymaker().owner;
    let published = better.iter().filter(|b| b.published_as.is_some()).count();
    let metered = better.len() - published;
    let charted = better.iter().filter(|b| b.measured).count();
    let mut said = match better {
        [b] => {
            let to = match b.published_as {
                Some(_) => format!("{maker}'s published values"),
                None => "the settled TD of its TD1S readings".to_string(),
            };
            format!("Updated {} to {to}", format!("{} {}", b.brand, b.name).trim())
        }
        _ => {
            let mut parts = Vec::new();
            if published > 0 {
                parts.push(format!("{published} to {maker}'s published values"));
            }
            if metered > 0 {
                parts.push(format!("{metered} to the settled TD of {} TD1S readings", if metered == 1 { "its" } else { "their" }));
            }
            format!("Updated {} filaments: {}", better.len(), parts.join(" and "))
        }
    };
    match charted {
        0 => {}
        1 if better.len() == 1 => said += " (measured from a chart, it plans as before)",
        1 => said += " (the one measured from a chart plans as before)",
        n => said += &format!(" (the {n} measured from a chart plan as before)"),
    }
    said
}

/// A change or import being written.
pub(super) struct Saving {
    /// A filament renamed by the change: its old label, then its new.
    rename: Option<(String, String)>,
    /// What the change was, in words, for saying it was done.
    what: String,
    /// Whether the form that made the change closes once it is written.
    from_form: bool,
}

impl Saving {
    /// A write that is no form's change, said as `what` once done.
    pub(super) fn of(what: impl Into<String>) -> Self {
        Self { rename: None, what: what.into(), from_form: false }
    }
}

/// What is said of a maker's figures wherever they are shown, in a
/// sentence: whose they are, and that they are a weaker guide than a
/// measurement.
pub(super) fn makers_figures_short() -> String {
    let list = photogen_io::start::polymaker();
    format!(
        "The colors and TDs are {}'s own published figures, a weaker guide than a measurement; the {} marked measured \
         were measured by this project and plan with those measurements.",
        list.owner,
        list.filaments.iter().filter(|f| f.filament.measured.is_some()).count()
    )
}

/// The same at length, for hovering: where they came from, and how far to
/// trust them (docs/findings.md, 2026-12-09, "the texture sheet printed
/// and read").
pub(super) fn makers_figures_words() -> String {
    let list = photogen_io::start::polymaker();
    format!(
        "The colors and TDs are {}'s own published figures (its sheet {}, converted {}). A maker's figures are a \
         weaker guide than a measurement: on one printed sheet, colors planned from such values missed by 15.4 on \
         average, against 2.3 for filaments measured from a printed chart (about 2 is just noticeable). The {} marked \
         measured were measured by this project and plan with those measurements.",
        list.owner,
        list.source,
        list.converted,
        list.filaments.iter().filter(|f| f.filament.measured.is_some()).count()
    )
}

/// What the screen says of each ranking, shown under the list.
const SCORE_CAVEAT: &str = "The score is the mean color error over a thousand pixels picked evenly from the image at about \
    a print's detail (256 pixels on its long side), printed flat with no lightness fitting or smoothing. It runs lower than the plan's color error for the same set, \
    so compare sets by it rather than reading it as the print's. \
    Sets resting on unmeasured filaments are less certain: their colors are estimated from the library's color and TD.";

const BUY_HELP: &str = "Also try, in your best sets, each plain color of Polymaker's published list that you do not have, \
    and colors and TDs that no list holds, to say which one filament would improve the print most \
    and what kind of filament to look for from any maker";

const BUY_CAVEAT: &str = "A loose guide. Each is the model's prediction from a published or imagined color and TD, not a measurement, \
    tried only in your best sets with one of their filaments given up for it. Silk, sparkle, marble, glow and fluorescent filaments \
    are left out, as are kinds of filament you already have.";

/// The sets that hold a filament the user does not have, under the sets of
/// their own: first the kinds of filament to look for, then a maker's
/// filaments, each with what it gains on their best set. Gives the place in
/// `list` of a set whose "Use" was clicked.
fn bought_rows(ui: &mut Ui, list: &[Suggested], best: Option<f32>, for_level: bool, in_library: &dyn Fn(&str) -> bool) -> Option<usize> {
    let bought: Vec<(usize, &Suggested, &Bought)> =
        list.iter().enumerate().filter_map(|(at, s)| s.buy.as_ref().map(|b| (at, s, b))).collect();
    if bought.is_empty() {
        return None;
    }
    let mut used = None;
    ui.label(RichText::new("What could be bought").strong());
    // Judged as it is shown, to one decimal place.
    let most = bought.iter().map(|(_, _, b)| (b.gain * 10.0).round() / 10.0).fold(f32::MIN, f32::max);
    if most < WORTHWHILE_GAIN {
        ui.add(
            egui::Label::new(format!(
                "No one filament would visibly improve on your best set{}: the most gained is {most:.1}, and under {WORTHWHILE_GAIN} is within what this ranking can tell apart.",
                best.map_or(String::new(), |b| format!(" ({b:.1})")),
            ))
            .wrap(),
        );
    }
    ui.add(egui::Label::new(RichText::new(BUY_CAVEAT).weak()).wrap());
    ui.add_space(4.0);
    for imagined in [true, false] {
        let rows: Vec<&(usize, &Suggested, &Bought)> = bought.iter().filter(|(_, _, b)| b.imagined == imagined).collect();
        if rows.is_empty() {
            continue;
        }
        ui.weak(match imagined {
            true => "A kind of filament to look for, from any maker:",
            false => "From Polymaker's published list:",
        });
        egui::Grid::new(("bought", imagined)).num_columns(4).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("");
            ui.weak("Score").on_hover_text("Mean color error of the best set found that holds it; lower is better");
            ui.weak("Gain").on_hover_text("How much lower that is than your best set's score; under zero it is worse");
            ui.weak(if imagined { "What to look for, and the set it joins" } else { "What to buy, and the set it joins" });
            ui.end_row();
            for (at, s, b) in rows {
                let can_use = s.set.iter().all(|m| in_library(&m.label));
                let button = ui
                    .add_enabled(can_use, egui::Button::new("Use"))
                    .on_hover_text(match for_level {
                        true => "Give the level these filaments of its own, and this base, to see the print predicted with them",
                        false => "Plan with these filaments and this base, to see the print predicted with them",
                    })
                    .on_disabled_hover_text(match imagined {
                        true => "Not a filament: a color and TD to look for. Add one you find to your library to plan with it",
                        false => "Not in your library: add it there, without marking it as yours, to plan with it",
                    })
                    .accessible_name(format!("Use the set with {}", b.label));
                if button.clicked() {
                    used = Some(*at);
                }
                ui.label(format!("{:.1}", s.score));
                ui.label(format!("{:+.1}", b.gain));
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        swatch(ui, b.color);
                        let what = s.set.iter().find(|m| m.label == b.label).map_or(b.label.as_str(), |m| m.name.as_str());
                        let base = if s.base == b.label { " (base)" } else { "" };
                        ui.add(egui::Label::new(RichText::new(format!("{what}{base}")).strong()).extend())
                            .on_hover_text(format!("{}: {}, TD {} mm", b.label, to_hex(b.color), b.td_mm));
                        ui.weak(format!("{}, TD {} mm", to_hex(b.color), b.td_mm));
                        ui.add_space(6.0);
                        ui.weak("with");
                        for m in s.set.iter().filter(|m| m.label != b.label) {
                            swatch(ui, m.color);
                            let name = if m.label == s.base { format!("{} (base)", m.name) } else { m.name.clone() };
                            ui.add(egui::Label::new(name).extend()).on_hover_text(&m.label);
                            ui.add_space(6.0);
                        }
                    });
                    if !b.like.is_empty() {
                        ui.weak(format!("Nearest of Polymaker's: {}", b.like.join(", ")));
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(6.0);
    }
    used
}

/// What the Filaments panel keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {}

impl App {
    /// The buttons in the Filaments panel's heading, from the right.
    pub(super) fn filaments_actions(&mut self, _ui: &mut Ui) {}

    /// The Filaments panel: the library, the calibration and the filaments
    /// to print with.
    pub(super) fn filaments_panel(&mut self, ui: &mut Ui) {
        self.library_controls(ui);
        self.filament_list(ui);
    }

    pub(super) fn library_controls(&mut self, ui: &mut Ui) {
        egui::Grid::new("library").num_columns(2).show(ui, |ui| {
            ui.label("Library:");
            ui.horizontal(|ui| {
                let own = self.host.own_library_path();
                let (name, help) = filaments::library_words(
                    self.library_path.as_deref(),
                    self.library_file.as_ref(),
                    self.no_library,
                    own.as_deref(),
                );
                ui.add(egui::Label::new(name).truncate()).on_hover_text(help);
                if ui.small_button("Open…").on_hover_text("A filament library file: photogen's own or HueForge's").clicked() {
                    self.host.pick(FileKind::Library);
                }
                if self.library_path.is_some() && ui.small_button("Yours").on_hover_text("Go back to your own library").clicked() {
                    self.library_path = None;
                    self.reload_library();
                }
                if ui
                    .small_button("Manage…")
                    .on_hover_text("Add, change and remove filaments, or bring them in from another library")
                    .clicked()
                {
                    self.open_library_window(false);
                }
            });
            ui.end_row();
            ui.label("Calibration:");
            ui.horizontal(|ui| {
                let name = self.calibration_path.as_deref().map_or("none".to_string(), file_name);
                ui.label(name).on_hover_text(
                    self.calibration_path
                        .as_ref()
                        .map_or("Filaments are estimated from color and TD".into(), |p| p.display().to_string()),
                );
                if ui
                    .small_button("Open…")
                    .on_hover_text("Measured filament optics to use in place of estimates from color and TD")
                    .clicked()
                {
                    self.host.pick(FileKind::Calibration);
                }
                if self.calibration_path.is_some() && ui.small_button("Clear").clicked() {
                    self.calibration_path = None;
                    self.reload_library();
                }
            });
            ui.end_row();
        });
        for label in self.unmatched.clone() {
            ui.weak(format!("Calibration for {label} matches no filament in the library"));
        }
    }

    pub(super) fn filament_list(&mut self, ui: &mut Ui) {
        if self.no_library {
            self.first_run(ui);
            return;
        }
        if self.library.is_none() {
            match &self.library_error {
                Some(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                None => ui.weak("Reading the library…"),
            };
            return;
        }
        let printer = self.settings.printer.clone();
        let tools = printer.filaments;
        ui.horizontal(|ui| {
            let suggest = ui
                .add_enabled(self.image.is_some(), egui::Button::new("Suggest…"))
                .on_hover_text("Rank sets of your filaments by how closely they would print this image")
                .on_disabled_hover_text("Open an image to have filaments suggested for it");
            if suggest.clicked() {
                self.open_suggestions();
            }
            let holder = printer.holder();
            let words = format!(
                "Choose up to {tools}, one per {holder} of the {}. {}s are numbered in the order chosen.",
                printer.name,
                capitalize(holder)
            );
            ui.add(egui::Label::new(RichText::new(words).weak()).wrap())
                .on_hover_text("The printer is chosen with the Printer button at the top right");
        });
        if self.choice.chosen.len() > tools {
            let words = format!(
                "{} filaments are chosen but the {} holds {tools}: untick some. A level can have filaments of its own \
                 instead (\"Its own…\" on its row of the levels), put in at a pause in the print.",
                self.choice.chosen.len(),
                printer.name
            );
            ui.add(egui::Label::new(RichText::new(words).color(ui.visuals().warn_fg_color)).wrap());
        }
        self.filaments_next_step(ui);
        let Some(library) = &self.library else {
            return;
        };
        let flat = self.settings.mode == Mode::Flat;
        let asked = choose_filaments(ui, library, &self.choice, tools, Some(printer.holder()), flat, "");
        if let Some(asked) = asked {
            asked.apply(&mut self.choice, tools);
        }
    }

    /// What may be done with the library on screen.
    pub fn library_target(&self) -> Target {
        if self.library.is_none() && !self.no_library {
            // Not read yet, or unreadable: nothing to change.
            return Target::Nowhere;
        }
        let file = if self.no_library { None } else { self.library_file.as_ref() };
        Target::of(file, self.library_path.is_some(), self.host.own_library_path())
    }

    /// The library on screen, for tests and screenshots.
    pub fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// Changes the library as `change` says and writes it where it belongs:
    /// the user's own file, made from HueForge's on the first change when
    /// that is what was read. The library on screen follows once written.
    pub fn change_library(&mut self, change: Change) -> Result<(), String> {
        let target = self.library_target();
        let start = match &target {
            Target::Edit(_) => self.library.clone().unwrap_or_default(),
            Target::MakeOwn { .. } => library::made_own(self.library.as_ref().unwrap_or(&Library::default()), false),
            Target::Start { .. } => Library::default(),
            Target::ReadOnly { .. } => {
                return Err("This library is only read here: bring its filaments into your own library to change them".into());
            }
            Target::Nowhere => return Err(self.nowhere()),
        };
        let changed = library::apply(&start, &change).map_err(|e| capitalize(&e))?;
        let named = |brand: &str, name: &str| format!("{brand} {name}").trim().to_string();
        let (what, rename) = match &change {
            Change::Add(f) => (format!("Added {}", f.label()), None),
            Change::Replace { brand, name, with } => {
                let old = named(brand, name);
                (format!("Changed {}", with.label()), (old != with.label()).then(|| (old, with.label())))
            }
            Change::Remove { brand, name } => (format!("Removed {}", named(brand, name)), None),
            Change::SetOwned { brand, name, owned } => {
                let mark = if *owned { "owned" } else { "not owned" };
                (format!("Marked {} as {mark}", named(brand, name)), None)
            }
            Change::Record { brand, name, reading } => {
                (format!("Kept the TD1S reading ({}) with {}", meter::reading_words(reading), named(brand, name)), None)
            }
            Change::TakeBetter(better) => (updated_words(better), None),
            Change::UseSettled { brand, name, taken } => {
                let settled = changed.filaments.iter().find(|f| f.brand == *brand && f.name == *name);
                let said = match (taken, settled) {
                    (Taken::Td, Some(f)) => format!("TD (TD {} mm), its color as it was", f.td_mm),
                    (Taken::ColorAndTd, Some(f)) => format!("color and TD (TD {} mm, {})", f.td_mm, to_hex(f.color)),
                    (Taken::Td, None) => "TD".to_string(),
                    (Taken::ColorAndTd, None) => "color and TD".to_string(),
                };
                (format!("{} now has the settled TD1S {said}", named(brand, name)), None)
            }
        };
        let from_form = self.manage.form.is_some() && matches!(change, Change::Add(_) | Change::Replace { .. });
        let path = target.writes_to().cloned().expect("an editable library has somewhere to be written");
        self.saving = Some(Saving { rename, what, from_form });
        self.host.save_library(changed, path);
        Ok(())
    }

    /// Brings the filaments of the library at `from` into the user's own,
    /// or into the photogen library on screen, making it if need be.
    pub fn import_library(&mut self, from: PathBuf, owned_only: bool) {
        let target = self.library_target();
        let into = match (&target, self.host.own_library_path()) {
            // A library that is unreadable or not read yet: into the user's own.
            (Target::Nowhere, Some(own)) if self.library_error.is_none() => own,
            (Target::Nowhere, _) => {
                let why = self.nowhere();
                self.manage.said = Some((true, why));
                return;
            }
            (target, _) => target.writes_to().cloned().expect("only Nowhere has nowhere"),
        };
        self.manage.open = true;
        self.saving = Some(Saving { rename: None, what: file_name(&from), from_form: false });
        self.host.import_library(from, into, owned_only);
    }

    /// Makes the user's own library from the HueForge library on screen:
    /// all of it, or only the filaments marked as owned.
    pub fn make_library_own(&mut self, owned_only: bool) {
        if let Target::MakeOwn { from, .. } | Target::ReadOnly { from, .. } = self.library_target() {
            self.import_library(from, owned_only);
        }
    }

    /// Why the library cannot be changed now.
    fn nowhere(&self) -> String {
        match (&self.library_error, self.library.is_some() || self.no_library) {
            (Some(e), _) => format!("The library could not be read, so it cannot be changed: {e}"),
            (None, false) => "The library is still being read".into(),
            (None, true) => "Your settings folder cannot be found, so there is nowhere to keep a library".into(),
        }
    }

    /// Opens the library window, at the form for a new filament if `adding`.
    pub fn open_library_window(&mut self, adding: bool) {
        self.manage.open = true;
        if adding {
            self.manage.form = Some(Form::new_filament());
        }
    }

    /// The colors and TDs the filaments of the library on screen could take
    /// from a better source, for those that would change.
    fn better_values(&self) -> Vec<Better> {
        self.library.as_ref().map_or_else(Vec::new, |library| polymaker().better_values(library))
    }

    /// Opens the window offering the library's filaments better colors
    /// and TDs, every one ticked.
    pub fn open_update_values(&mut self) {
        self.manage.open = true;
        self.manage.updating = Some(Updating::default());
    }

    /// What the update window offers now, each with whether it is ticked;
    /// empty when it is closed.
    pub fn update_rows(&self) -> Vec<(Better, bool)> {
        let Some(updating) = &self.manage.updating else {
            return Vec::new();
        };
        self.better_values()
            .into_iter()
            .map(|b| {
                let on = updating.ticked(&b);
                (b, on)
            })
            .collect()
    }

    /// Ticks or unticks the filament of this brand and name in the update
    /// window.
    pub fn tick_update(&mut self, brand: &str, name: &str, ticked: bool) {
        if let Some(updating) = self.manage.updating.as_mut() {
            updating.unticked.retain(|(b, n)| !(b == brand && n == name));
            if !ticked {
                updating.unticked.push((brand.to_string(), name.to_string()));
            }
        }
    }

    /// Gives the ticked filaments of the update window their better values,
    /// in one change, and closes it; a refusal is shown in it.
    pub fn take_updates(&mut self) {
        let chosen: Vec<Better> = self.update_rows().into_iter().filter(|(_, on)| *on).map(|(b, _)| b).collect();
        match self.change_library(Change::TakeBetter(chosen)) {
            Ok(()) => self.manage.updating = None,
            Err(e) => {
                if let Some(updating) = self.manage.updating.as_mut() {
                    updating.error = Some(e);
                }
            }
        }
    }

    /// Opens the form to change the filament labelled `label`.
    pub fn edit_filament(&mut self, label: &str) {
        let found = self.library.as_ref().and_then(|l| l.filaments.iter().find(|f| f.label() == label));
        if let Some(f) = found {
            self.manage.open = true;
            self.manage.form = Some(Form::editing(f));
        }
    }

    /// Answers about the library: read, missing, written or brought in.
    pub(super) fn handle_library(&mut self, event: Event) {
        let own = self.host.own_library_path();
        // A library written to the user's own file is read as theirs, with no
        // file named; any other is named.
        let reading = |path: PathBuf| (Some(&path) != own.as_ref()).then_some(path);
        match event {
            Event::Library { library, unmatched, file } => {
                self.wizard_first_read(matches!(file, LibraryFile::Own(_)));
                self.unmatched = unmatched;
                self.library_error = None;
                self.no_library = false;
                if let Some(queries) = self.queries.take() {
                    match Choice::from_queries(&library, &queries, self.settings.printer.filaments) {
                        Ok(choice) => self.choice = choice,
                        Err(e) => self.note(true, format!("--filaments: {e}")),
                    }
                }
                if std::mem::take(&mut self.forget_missing) {
                    self.choice.forget_missing(&library);
                }
                // A library changed only in its meter readings plans as it
                // did, so it is not planned or ranked again.
                let same = self.library.as_ref().is_some_and(|old| old.same_for_planning(&library));
                self.library = Some(library);
                self.library_file = Some(file);
                self.library_reloading = false;
                if !same {
                    self.loads[2] += 1;
                }
            }
            Event::NoLibrary => {
                self.wizard_first_read(false);
                self.library_reloading = false;
                self.library = None;
                self.library_file = None;
                self.library_error = None;
                self.no_library = true;
                self.loads[2] += 1;
            }
            Event::LibrarySaved(result) => {
                let saving = self.saving.take();
                self.wizard_written(result.clone());
                match result {
                    Ok(path) => {
                        if let Some(Saving { rename, what, from_form }) = saving {
                            if let Some((old, new)) = rename {
                                self.choice.rename(&old, &new);
                            }
                            if from_form {
                                self.manage.form = None;
                            }
                            self.manage.said = Some((false, format!("{what}; saved to {}", path.display())));
                        }
                        self.manage.removing = None;
                        self.library_path = reading(path);
                        self.forget_missing = true;
                        self.reload_library();
                    }
                    Err(e) => self.refused(saving.is_some_and(|s| s.from_form), e),
                }
            }
            Event::LibraryImported(result) => {
                let from = self.saving.take().map(|s| s.what).unwrap_or_default();
                match result {
                    Ok((done, into)) => {
                        let mut said = format!("Brought in {} filaments from {from}", done.added);
                        if done.already_there > 0 {
                            said += &format!("; {} were already there and kept their values", done.already_there);
                        }
                        self.note(false, said.clone());
                        self.manage.said = Some((false, format!("{said}. Saved to {}", into.display())));
                        self.library_path = reading(into);
                        self.forget_missing = true;
                        self.reload_library();
                    }
                    Err(e) => self.refused(false, e),
                }
            }
            Event::LibraryStarted(result) => {
                self.saving = None;
                self.wizard_written(result.as_ref().map(|started| started.library.clone()).map_err(String::clone));
                match result {
                    Ok(started) => {
                        // The project's measured optics are used unless a
                        // calibration was chosen already.
                        if self.calibration_path.is_none() {
                            self.calibration_path = Some(started.calibration.clone());
                        }
                        let kept = match started.calibration_written {
                            true => format!("its measurements in {}", started.calibration.display()),
                            false => format!("the calibration already at {} left as it was", started.calibration.display()),
                        };
                        let said = format!("Made your library at {}, with {kept}", started.library.display());
                        self.note(false, said.clone());
                        self.manage.said = Some((false, said));
                        self.library_path = reading(started.library);
                        self.reload_library();
                    }
                    Err(e) => self.refused(false, e),
                }
            }
            _ => {}
        }
    }

    /// Shows why a change was not written: on the form that made it, or in
    /// the library window.
    fn refused(&mut self, on_form: bool, e: String) {
        let e = capitalize(&e);
        match self.manage.form.as_mut() {
            Some(form) if on_form => form.error = Some(e.clone()),
            _ => self.manage.said = Some((true, e.clone())),
        }
        self.note(true, e);
    }

    /// What a ranking would be made from now, if one can be.
    fn suggest_key(&self) -> Option<SuggestKey> {
        self.image.as_ref()?;
        self.library.as_ref()?;
        let level = self.suggest_for.filter(|&id| self.level_parts(id).is_some());
        Some(SuggestKey {
            loads: self.loads,
            crop: self.settings.crop,
            cutout: self.is_cutout(),
            level,
            levels: self.levels.sets(level.is_none() && self.settings.mode != Mode::RearLit),
            config: Settings { mode: Mode::Flat, ..self.settings.clone() }.stack_config(),
            ask: self.suggesting.ask.clone(),
        })
    }

    /// What suggestions are for: a level's own filaments, by its id and
    /// name, while that level is there, or the print's.
    fn suggest_target(&self) -> (Option<(u64, &str)>, &Choice) {
        match self.suggest_for.and_then(|id| self.level_parts(id).map(|(name, _, own)| (id, name, own))) {
            Some((id, name, own)) => (Some((id, name)), own),
            None => (None, &self.choice),
        }
    }

    /// What a ranking made now is judged by, in words: the part of the
    /// picture the filaments it is for would print.
    pub fn judged_words(&self) -> String {
        let (level, _) = self.suggest_target();
        let levels = self.levels.sets(level.is_none() && self.settings.mode != Mode::RearLit);
        match (level, self.is_cutout(), self.settings.crop.is_some()) {
            (Some((id, name)), _, crop) => {
                let within = if crop { " within the crop" } else { "" };
                let under = match levels.iter().skip_while(|&&(other, _)| other != id).count() > 1 {
                    true => ", where no later level lies over it",
                    false => "",
                };
                format!("{name}'s part of the picture{within}{under}")
            }
            (None, cutout, crop) => {
                let all = match (cutout, crop) {
                    (true, true) => "the subject within the crop",
                    (true, false) => "the subject, as the cutout prints it",
                    (false, true) => "the crop",
                    (false, false) => "the whole image",
                };
                let own: Vec<&str> = levels.iter().filter(|&&(_, own)| own).filter_map(|&(id, _)| self.level_parts(id)).map(|(name, ..)| name).collect();
                match own.len() {
                    0 => all.into(),
                    1 => format!("{all}, leaving out {}, which has filaments of its own", own[0]),
                    _ => format!("{all}, leaving out {}, which have filaments of their own", own.join(" and ")),
                }
            }
        }
    }

    /// Starts a ranking of filament sets when one is due.
    pub(super) fn step_suggestions(&mut self, ctx: &egui::Context, now: f64) {
        let chosen = self.suggest_target().1.chosen.clone();
        self.suggesting.ask.required.retain(|label| chosen.contains(label));
        self.suggesting.ask.set_size = self.suggesting.ask.set_size.clamp(1, self.settings.printer.filaments);
        let key = self.suggest_key();
        self.suggesting.want(key, now);
        if let (Some(key), Some((_, image)), Some(library)) = (self.suggesting.due(now), &self.image, &self.library) {
            self.suggest_tickets += 1;
            let ticket = self.suggest_tickets;
            self.suggesting.start(ticket, key.clone());
            // Each set is judged by the part of the picture it prints, as
            // a cutout's subject is: a level's own by that level where no
            // later one lies over it, the print's by what is left to it.
            let subject = self.mask.as_ref().filter(|_| key.cutout).map(|(_, m)| m);
            let share = self.levels.printed_by(key.level, &key.levels, subject);
            let settings = Settings { cutout: share.is_some(), ..self.settings.clone() };
            match SuggestJob::new(library, &key.ask, image.clone(), &settings, share.as_ref()) {
                Ok(job) => self.host.suggest(SuggestJob { ticket, ..job }),
                // Nothing to rank: said at once, as a ranking's error would be.
                Err(e) => self.suggesting.arrived(ticket, Err(e), 0.0),
            }
        }
        if let Some(wait) = self.suggesting.wait(now) {
            ctx.request_repaint_after_secs(wait as f32 + 0.01);
        }
    }

    /// Whether the suggestions also say what could be bought; they are
    /// ranked again when this changes.
    pub fn ask_what_to_buy(&mut self, ask: bool) {
        self.suggesting.ask.buy = ask;
    }

    /// Opens the suggestions for the print's filaments, which rank sets for
    /// the image at once.
    pub fn open_suggestions(&mut self) {
        self.suggest_for = None;
        self.suggesting.open();
    }

    /// Opens the suggestions for the own filaments of the level `id`, which
    /// rank sets for its part of the picture at once.
    pub fn open_level_suggestions(&mut self, id: u64) {
        self.suggest_for = Some(id);
        self.suggesting.open();
    }

    /// The suggested sets on screen, best first.
    pub fn suggestions(&self) -> Option<&[Suggested]> {
        self.suggesting.shown().and_then(|r| r.result.as_deref().ok())
    }

    /// How long the ranking on screen took, in seconds, once there is one.
    pub fn suggestion_seconds(&self) -> Option<f64> {
        self.suggesting.shown().filter(|_| !self.suggesting.stale()).map(|r| r.seconds)
    }

    /// Closes the suggestions, the library window and that of a level's
    /// own filaments.
    pub fn close_windows(&mut self) {
        self.suggesting.close();
        self.manage.open = false;
        self.manage.form = None;
        self.manage.removing = None;
        self.manage.updating = None;
        self.close_level_filaments();
    }

    /// Prints with the suggested set at `at`: its filaments, in library
    /// order, with its base.
    pub fn use_suggestion(&mut self, at: usize) {
        let Some(s) = self.suggestions().and_then(|list| list.get(at)) else { return };
        let choice = Choice::of_set(s.set.iter().map(|m| m.label.clone()).collect(), s.base.clone());
        match self.suggest_target().0.map(|(id, _)| id) {
            Some(id) => {
                if let Some(own) = self.level_own_mut(id) {
                    *own = choice;
                }
            }
            None => self.choice = choice,
        }
    }

    /// The suggestions window: the options, then the best sets.
    pub(super) fn suggestions_window(&mut self, ctx: &egui::Context) {
        let mut open = self.suggesting.is_open();
        let mut used = None;
        let title = match self.suggest_target().0 {
            Some((_, name)) => format!("Suggested filaments for {name}"),
            None => "Suggested filaments".to_string(),
        };
        egui::Window::new(title)
            .id(egui::Id::unique("suggested filaments"))
            .open(&mut open)
            .default_width(900.0)
            .max_height(ctx.content_rect().height() - 140.0)
            .default_pos(ctx.content_rect().left_top() + vec2(self.left_width + 30.0, 70.0))
            .show(ctx, |ui| used = self.suggestions_contents(ui));
        if let Some(at) = used {
            self.use_suggestion(at);
        }
        if !open {
            self.suggesting.close();
        }
    }

    fn suggestions_contents(&mut self, ui: &mut Ui) -> Option<usize> {
        let tools = self.settings.printer.filaments;
        let owned_only = self.suggesting.ask.owned_only;
        let pool = self.library.as_ref().map_or(0, |l| {
            l.filaments.iter().filter(|f| !owned_only || f.owned || self.suggesting.ask.required.contains(&f.label())).count()
        });
        let (level, target) = self.suggest_target();
        let judged = self.judged_words();
        let target = target.clone();
        let for_level = level.is_some();
        ui.add(
            egui::Label::new(format!(
                "Sets of {} from {pool} filaments, ranked by how closely they print {judged}, as a flat print of {} layers.{}",
                self.suggesting.ask.set_size,
                self.suggest_key().map_or(5, |k| k.config.color_layers),
                if for_level { " \"Use\" gives the level these filaments of its own." } else { "" },
            ))
            .wrap(),
        );
        ui.horizontal(|ui| {
            let ask = &mut self.suggesting.ask;
            ui.checkbox(&mut ask.owned_only, "Owned only")
                .on_hover_text("Consider only the filaments marked as ones you have, and any that must be in every set");
            let owned_only = ask.owned_only;
            ui.add_enabled(owned_only, egui::Checkbox::new(&mut ask.buy, "What could I buy?"))
                .on_hover_text(BUY_HELP)
                .on_disabled_hover_text("Asked of the filaments you have: tick \"Owned only\"");
            ui.separator();
            ui.label("Filaments per set:");
            ui.add(egui::DragValue::new(&mut ask.set_size).range(1..=tools))
                .on_hover_text(format!("Normally as many as the printer holds; the {} holds {tools}", self.settings.printer.name))
                .accessible_name("Filaments per set");
        });
        if !target.chosen.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("In every set:").on_hover_text("Filaments every suggested set must hold, from those chosen now");
                for label in target.chosen.clone() {
                    let ask = &mut self.suggesting.ask;
                    let mut on = ask.required.contains(&label);
                    if ui.checkbox(&mut on, &label).accessible_name(format!("{label} in every set")).changed() {
                        match on {
                            true => ask.required.push(label),
                            false => ask.required.retain(|l| *l != label),
                        }
                    }
                }
            });
        }
        ui.separator();

        if self.image.is_none() {
            ui.weak("Open an image to have filaments suggested for it.");
            return None;
        }
        if self.library.is_none() {
            ui.weak("There is no filament library to choose from yet.");
            return None;
        }
        if self.suggesting.abandoned() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Finishing a ranking of earlier inputs, then ranking these…");
            });
        } else if self.suggesting.running() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Ranking every set…");
            });
        }
        let ranked = self.suggesting.shown()?;
        let stale = self.suggesting.stale();
        let mut used = None;
        match &ranked.result {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, capitalize(e));
            }
            Ok(list) if list.is_empty() => {
                ui.weak("No set of these filaments can be printed.");
            }
            Ok(list) => {
                if !stale {
                    ui.weak(format!("Ranked in {:.1} s.", ranked.seconds));
                }
                ui.add(egui::Label::new(RichText::new(SCORE_CAVEAT).weak()).wrap());
                ui.add_space(4.0);
                ui.add_enabled_ui(!stale, |ui| {
                    egui::ScrollArea::both().id_salt("suggested").auto_shrink([false, true]).show(ui, |ui| {
                        // What was asked about buying comes first: it is why the box was ticked.
                        let in_library = |label: &str| self.library.as_ref().is_some_and(|l| l.filaments.iter().any(|f| f.label() == label));
                        let best = list.iter().find(|s| s.buy.is_none()).map(|s| s.score);
                        if let Some(at) = bought_rows(ui, list, best, for_level, &in_library) {
                            used = Some(at);
                        }
                        if list.iter().any(|s| s.buy.is_some()) {
                            ui.add_space(6.0);
                            ui.label(RichText::new("Sets of your own filaments").strong());
                        }
                        egui::Grid::new("suggested").num_columns(4).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.label("");
                            ui.weak("Score").on_hover_text("Mean color error over the sample; lower is better");
                            ui.weak("Measured");
                            ui.weak("Filaments, the base marked");
                            ui.end_row();
                            for (at, s) in list.iter().enumerate().filter(|(_, s)| s.buy.is_none()) {
                                let in_use = target.chosen.len() == s.set.len()
                                    && s.set.iter().all(|m| target.is_chosen(&m.label))
                                    && target.is_base(&s.base);
                                let button = ui
                                    .add_enabled(!in_use, egui::Button::new(if in_use { "In use" } else { "Use" }))
                                    .on_hover_text(match for_level {
                                        true => "Give the level these filaments of its own, and this base",
                                        false => "Print with these filaments and this base",
                                    })
                                    .accessible_name(format!("Use set {}", at + 1));
                                if button.clicked() {
                                    used = Some(at);
                                }
                                ui.label(format!("{:.1}", s.score));
                                let measured = s.measured();
                                ui.label(format!("{measured} of {}", s.set.len())).on_hover_text(if measured < s.set.len() {
                                    "Unmeasured filaments are estimated from the library's color and TD, so this set's score is less certain"
                                } else {
                                    "Every filament in this set is measured"
                                });
                                ui.horizontal(|ui| {
                                    for m in &s.set {
                                        swatch(ui, m.color);
                                        let name = if m.label == s.base { format!("{} (base)", m.name) } else { m.name.clone() };
                                        ui.add(egui::Label::new(name).extend()).on_hover_text(&m.label);
                                        ui.add_space(6.0);
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                });
            }
        }
        used
    }

    /// The first-run offer in the filaments section, when there is no
    /// library at all.
    pub(super) fn first_run(&mut self, ui: &mut Ui) {
        let wrapped = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(text).wrap());
        };
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
        };
        ui.label(RichText::new("No filaments yet").strong());
        wrapped(
            ui,
            "photogen plans a print from the filaments you will print it with: each one's color, and how much light \
             gets through it (its TD, transmission distance, in mm). Start your filament library one of these ways:",
        );
        let busy = self.saving.is_some();
        ui.add_space(4.0);
        let guide = ui
            .add_enabled(!busy, egui::Button::new(RichText::new("Choose your filaments…").strong()))
            .on_hover_text("From HueForge's library, or from Polymaker's published colors and TDs, then mark the ones you have");
        if guide.clicked() {
            self.open_wizard();
        }
        weak(ui, "The set-up guide: bring in HueForge's library, or choose from Polymaker's published list, then tick the filaments you have.");
        ui.add_space(4.0);
        if ui
            .add_enabled(!busy, egui::Button::new("Import a library file…"))
            .on_hover_text("A HueForge library (personal_library.json, or one of its vendor files), or another of photogen's")
            .clicked()
        {
            self.host.pick(FileKind::ImportLibrary);
        }
        weak(ui, "If you use HueForge, bring in its filament library; the filaments you marked as owned there come with it.");
        ui.add_space(4.0);
        if ui.add_enabled(!busy, egui::Button::new("Add a filament by hand…")).clicked() {
            self.open_library_window(true);
        }
        let by_hand = match self.host.can_read_meter() {
            true => "Type in its color and TD from the maker's page or HueForge's lists, or read them with a TD1S meter \
                     plugged in by USB.",
            false => "Type in its color and TD from the maker's page or HueForge's lists.",
        };
        weak(ui, by_hand);
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Making your library…");
            });
        }
    }

    /// What stands between the screen and a first plan, in words, with the
    /// button that takes the step when there is one; `None` once a plan can
    /// be made. The source pane speaks for the image, the other for the rest.
    pub(super) fn next_step(&self, source: bool) -> Option<(String, Option<NextStep>)> {
        if source {
            return self.image.is_none().then(|| {
                ("No image yet. Open a photo to plan a print of it, or drop one on the window.".into(), Some(NextStep::OpenImage))
            });
        }
        if self.shown.is_some() {
            return None;
        }
        if self.no_library {
            let start = matches!(self.library_target(), Target::Start { .. });
            let text = "No filaments yet. Choose your filaments: from HueForge's library or Polymaker's published list, \
                        or add your own on the left.";
            return Some((text.into(), start.then_some(NextStep::SetUp)));
        }
        if let Some(e) = &self.library_error {
            return Some((e.clone(), None));
        }
        if self.library.is_none() {
            return Some(("Reading the filament library…".into(), None));
        }
        if self.image.is_none() {
            return Some(("Open an image to plan a print of it.".into(), None));
        }
        if self.choice.chosen.is_empty() {
            let text = format!(
                "Choose the filaments to print with: tick up to {} on the left, or let Suggest… rank sets of them by how \
                 closely they print this image.",
                self.settings.printer.filaments
            );
            return Some((text, Some(NextStep::Suggest)));
        }
        if let Some(e) = &self.plan_error {
            return Some((format!("This print cannot be planned: {e}"), None));
        }
        Some(("Planning… The prediction appears here.".into(), None))
    }

    /// The next step toward a first plan in words, as an empty picture pane
    /// says it: for the image when `source`, otherwise for the rest.
    pub fn next_step_words(&self, source: bool) -> Option<String> {
        self.next_step(source).map(|(words, _)| words)
    }

    /// The next step toward a plan, where the filaments are listed: none
    /// owned, none chosen, or fewer than the tools could print.
    pub(super) fn filaments_next_step(&self, ui: &mut Ui) {
        let Some(library) = &self.library else {
            return;
        };
        // Owned filaments planned from a maker's figures say whose they are.
        let published = photogen_io::start::polymaker();
        let makers = library.filaments.iter().filter(|f| f.owned && f.measured.is_none() && published.holds(f)).count();
        if makers > 0 {
            let words = format!(
                "{makers} of these are planned from {}'s published color and TD, a weaker guide than a measurement.",
                published.owner
            );
            ui.add(egui::Label::new(RichText::new(words).weak()).wrap()).on_hover_text(makers_figures_words());
        }
        let tools = self.settings.printer.filaments;
        let holder = self.settings.printer.holder();
        let chosen = self.choice.chosen.len();
        let text = if !library.filaments.iter().any(|f| f.owned) {
            "None of these filaments is marked as one you have, so none is offered. Tick the ones you have under Manage…"
                .to_string()
        } else if chosen == 0 && self.image.is_none() {
            "Next: open an image above. Then tick the filaments to print with, or let Suggest… pick them.".to_string()
        } else if chosen == 0 {
            format!(
                "Next: tick up to {tools} filaments to print with, one per {holder}, or press Suggest… to rank sets of \
                 them by how closely they print this image."
            )
        } else if chosen < tools.min(library.filaments.iter().filter(|f| f.owned).count()) {
            format!("{chosen} of {tools} {holder}s used: more filaments give more colors to mix.")
        } else {
            return;
        };
        ui.add(egui::Label::new(RichText::new(text).color(ui.visuals().warn_fg_color)).wrap());
    }

    /// The library window: what can be done with the library, then the
    /// filaments, with a filter.
    pub(super) fn library_window(&mut self, ctx: &egui::Context) {
        let mut open = self.manage.open;
        egui::Window::new("Filament library")
            .open(&mut open)
            .default_width(760.0)
            .default_height(620.0)
            .default_pos(ctx.content_rect().left_top() + vec2(self.left_width + 30.0, 70.0))
            .show(ctx, |ui| self.library_contents(ui));
        self.manage.open = open;
        if !open {
            self.manage.form = None;
            self.manage.removing = None;
            self.manage.updating = None;
        }
        self.form_window(ctx);
        self.update_window(ctx);
    }

    fn library_contents(&mut self, ui: &mut Ui) {
        let target = self.library_target();
        let busy = self.saving.is_some();
        // HueForge's own, unless it is what is on screen, which has its own offer.
        let hueforge = self.host.hueforge_library_path().filter(|path| match &target {
            Target::MakeOwn { from, .. } | Target::ReadOnly { from, .. } => from != path,
            _ => true,
        });
        let shown_path = |p: &Path| p.display().to_string();
        let better = self.better_values().len();
        let maker = &polymaker().owner;
        let why_no_update = match &target {
            Target::ReadOnly { .. } => "This library is only read here: bring its filaments into your own library to change them".to_string(),
            Target::Nowhere => self.nowhere(),
            _ if better == 0 => format!(
                "Nothing to update: every filament already has {maker}'s published color and TD where {maker} lists it, \
                 and no TD1S readings settle on a TD for one it does not list"
            ),
            _ => "The library is being saved".to_string(),
        };
        match &target {
            Target::Edit(path) => {
                ui.label(format!("Your library, kept at {}.", shown_path(path)));
            }
            Target::MakeOwn { into, .. } => {
                ui.add(
                    egui::Label::new(format!(
                        "You have no library of your own yet, so this is HueForge's personal library, which photogen only reads. \
                         Your first change makes your own from all of it, kept at {}.",
                        shown_path(into)
                    ))
                    .wrap(),
                );
            }
            Target::ReadOnly { from, into } => {
                ui.add(
                    egui::Label::new(format!(
                        "{} is not one of photogen's libraries, so it is only read here. \
                         Bring its filaments into your own library ({}) to change them.",
                        file_name(from),
                        shown_path(into)
                    ))
                    .wrap(),
                );
            }
            Target::Start { into } => {
                ui.add(
                    egui::Label::new(format!(
                        "There are no filaments yet. Choose them with the set-up guide, add your own one by one, or \
                         bring them in from a library file; your library will be kept at {}.",
                        shown_path(into)
                    ))
                    .wrap(),
                );
            }
            Target::Nowhere => {
                ui.colored_label(ui.visuals().error_fg_color, self.nowhere());
            }
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                if matches!(target, Target::MakeOwn { .. } | Target::ReadOnly { .. }) {
                    let words = match target {
                        Target::MakeOwn { .. } => "Make my library from this",
                        _ => "Bring into my library",
                    };
                    if ui.button(words).on_hover_text("Copy these filaments into your own library, which you can then change").clicked() {
                        self.make_library_own(self.manage.owned_only);
                    }
                }
                if ui
                    .add_enabled(target.editable(), egui::Button::new("Set-up guide…"))
                    .on_hover_text(
                        "Choose filaments from HueForge's library or Polymaker's published list, and mark the ones you \
                         have; filaments already in your library are left as they are",
                    )
                    .clicked()
                {
                    self.open_wizard();
                }
                if ui
                    .add_enabled(target.editable(), egui::Button::new("Add filament…"))
                    .on_hover_text("Type in a filament's color and TD")
                    .clicked()
                {
                    self.manage.form = Some(Form::new_filament());
                }
                if ui
                    .add_enabled(target.editable() && better > 0, egui::Button::new("Update values…"))
                    .on_hover_text(format!(
                        "Bring filaments' colors and TDs up to {maker}'s published values, or to the TD their TD1S readings \
                         settle on where {maker} lists none; you choose which"
                    ))
                    .on_disabled_hover_text(&why_no_update)
                    .clicked()
                {
                    self.open_update_values();
                }
                if ui.button("Import…").on_hover_text("Bring filaments in from a library file: HueForge's or photogen's").clicked() {
                    self.host.pick(FileKind::ImportLibrary);
                }
                if let Some(library) = self.library.clone()
                    && ui
                        .button("Export a copy…")
                        .on_hover_text("Write this library as one of photogen's own files, to keep or take to another machine")
                        .clicked()
                {
                    self.host.export_library(library);
                }
                if let Some(path) = hueforge.clone()
                    && ui
                        .button("Import HueForge's own")
                        .on_hover_text(format!("Bring filaments in from HueForge's personal library, {}", path.display()))
                        .clicked()
                {
                    self.import_library(path, self.manage.owned_only);
                }
                ui.checkbox(&mut self.manage.owned_only, "Owned only")
                    .on_hover_text("Bring in only the filaments marked as owned in the library they come from");
            });
        });
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Saving the library…");
            });
        } else if let Some((error, said)) = &self.manage.said {
            match error {
                true => ui.colored_label(ui.visuals().error_fg_color, said),
                false => ui.label(said),
            };
        }

        ui.separator();
        self.meter_row(ui, target.editable());

        if let Some((brand, name)) = self.manage.removing.clone() {
            let label = format!("{brand} {name}").trim().to_string();
            ui.horizontal(|ui| {
                ui.label(format!("Remove {label} from the library?"));
                if ui.add_enabled(!busy, egui::Button::new("Remove")).accessible_name(format!("Remove {label}")).clicked() {
                    let change = Change::Remove { brand: brand.clone(), name: name.clone() };
                    if let Err(e) = self.change_library(change) {
                        self.manage.said = Some((true, e));
                    }
                }
                if ui.button("Keep").clicked() {
                    self.manage.removing = None;
                }
            });
        }

        ui.separator();
        let Some(library) = &self.library else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.add(egui::TextEdit::singleline(&mut self.manage.filter).hint_text("brand, name or material").desired_width(240.0))
                .accessible_name("Filter the filaments");
            let shown = library.filaments.iter().filter(|f| library::matches(f, &self.manage.filter)).count();
            let owned = library.filaments.iter().filter(|f| f.owned).count();
            ui.weak(format!("{shown} shown of {}; {owned} owned", library.filaments.len()));
        });
        let editable = target.editable() && !busy;
        let can_read = self.host.can_read_meter();
        let published = photogen_io::start::polymaker();
        let mut change = None;
        let mut edit = None;
        let mut remove = None;
        let mut read_into = None;
        egui::ScrollArea::vertical().id_salt("library list").auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("library list").num_columns(10).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                for heading in ["", "Brand", "Name", "Material", "TD mm", "Owned", "", "TD1S", "", ""] {
                    match heading {
                        "TD1S" => ui.weak(heading).on_hover_text(
                            "Readings from a TD1S meter kept with each filament; choose a filament with its circle \
                             and the meter's readings are kept with it",
                        ),
                        _ => ui.weak(heading),
                    };
                }
                ui.end_row();
                for f in library.filaments.iter().filter(|f| library::matches(f, &self.manage.filter)) {
                    let label = f.label();
                    swatch(ui, f.color);
                    ui.label(&f.brand);
                    ui.label(&f.name).on_hover_text(to_hex(f.color));
                    ui.label(&f.material);
                    ui.label(format!("{}", f.td_mm));
                    let mut owned = f.owned;
                    let tick = ui
                        .add_enabled(editable, egui::Checkbox::without_text(&mut owned))
                        .on_hover_text("Whether you have this filament; only those you have are offered for printing")
                        .accessible_name(format!("{label} owned"));
                    if tick.changed() {
                        change = Some(Change::SetOwned { brand: f.brand.clone(), name: f.name.clone(), owned });
                    }
                    if f.measured.is_some() {
                        ui.label(RichText::new("measured").small().strong())
                            .on_hover_text("Measured from a printed chart; not estimated from color and TD");
                    } else if published.holds(f) {
                        ui.label(RichText::new("maker's").small().weak()).on_hover_text(makers_figures_words());
                    } else {
                        ui.label("");
                    }
                    ui.horizontal(|ui| {
                        if can_read {
                            let chosen = self.meter.target.as_ref().is_some_and(|(b, n)| *b == f.brand && *n == f.name);
                            let radio = ui
                                .add_enabled(target.editable(), egui::RadioButton::new(chosen, ""))
                                .on_hover_text("Keep the TD1S's readings with this filament")
                                .accessible_name(format!("Read the TD1S into {label}"));
                            if radio.clicked() {
                                read_into = Some((f.brand.clone(), f.name.clone()));
                            }
                        }
                        if let Some(agreed) = f.agreement() {
                            let all: Vec<String> = f
                                .readings
                                .iter()
                                .enumerate()
                                .map(|(i, r)| {
                                    let mark = if agreed.set_aside.contains(&i) { "  (set aside)" } else { "" };
                                    let ceiling = if r.at_ceiling() { "  (the meter's ceiling)" } else { "" };
                                    format!("{}: {}{mark}{ceiling}", r.taken, meter::reading_words(r))
                                })
                                .collect();
                            // Agreeing of all, and whether settled: "3/5 settled".
                            let mark = if agreed.settled() { " settled" } else { "" };
                            let count = format!("{}/{}{mark}", agreed.agreeing.len(), f.readings.len());
                            let settled = match agreed.settled() {
                                true => format!("settled on TD {} mm, {}", agreed.td_mm, to_hex(agreed.color)),
                                false => format!("not settled: {} must agree", agreed.needed),
                            };
                            ui.label(RichText::new(count).small()).on_hover_text(format!(
                                "TD1S readings: {} of {} agree, {settled}.\n{}",
                                agreed.agreeing.len(),
                                f.readings.len(),
                                all.join("\n")
                            ));
                        }
                    });
                    if ui.add_enabled(editable, egui::Button::new("Edit…").small()).accessible_name(format!("Edit {label}")).clicked() {
                        edit = Some(f.clone());
                    }
                    if ui.add_enabled(editable, egui::Button::new("Remove…").small()).accessible_name(format!("Remove {label}…")).clicked() {
                        remove = Some((f.brand.clone(), f.name.clone()));
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(change) = change
            && let Err(e) = self.change_library(change)
        {
            self.manage.said = Some((true, e));
        }
        if let Some(f) = edit {
            self.manage.form = Some(Form::editing(&f));
        }
        if remove.is_some() {
            self.manage.removing = remove;
        }
        if let Some((brand, name)) = read_into {
            self.read_meter_into(&brand, &name);
        }
    }

    /// The window offering the library's filaments better colors and TDs,
    /// one row each, to tick and take in one change.
    fn update_window(&mut self, ctx: &egui::Context) {
        if self.manage.updating.is_none() {
            return;
        }
        let rows = self.update_rows();
        let Some(library) = self.library.clone() else {
            return;
        };
        let maker = polymaker().owner.clone();
        let busy = self.saving.is_some();
        let make_own = matches!(self.library_target(), Target::MakeOwn { .. });
        let mut open = true;
        let mut ticks = Vec::new();
        let mut take = false;
        let mut cancel = false;
        egui::Window::new("Update filament values")
            .id(egui::Id::unique("update filament values"))
            .open(&mut open)
            .collapsible(false)
            .default_width(820.0)
            .max_height(ctx.content_rect().height() - 140.0)
            .default_pos(ctx.content_rect().center() - vec2(410.0, 220.0))
            .show(ctx, |ui| {
                let wrapped = |ui: &mut Ui, text: String| {
                    ui.add(egui::Label::new(text).wrap());
                };
                let weak = |ui: &mut Ui, text: &str| {
                    ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
                };
                if rows.is_empty() {
                    wrapped(
                        ui,
                        format!(
                            "Nothing to update: every filament already has {maker}'s published color and TD where {maker} \
                             lists it, and no TD1S readings settle on a TD for one it does not list."
                        ),
                    );
                } else {
                    wrapped(
                        ui,
                        format!(
                            "These filaments could take a color and TD from a better source: {maker}'s published values where \
                             {maker} lists the filament, or the TD its TD1S readings settle on where it does not. A TD1S's \
                             color is of light through the strand, so it is never taken. A value typed in by hand looks the \
                             same here as one that came with a library: untick any you want to keep."
                        ),
                    );
                    if rows.iter().any(|(b, _)| b.measured) {
                        weak(
                            ui,
                            "Filaments marked measured plan with their measurements from a printed chart, so their plans stay \
                             as they are; only their swatch and listed TD change.",
                        );
                    }
                    if make_own {
                        weak(ui, "Updating makes your own library from HueForge's; HueForge's file is not changed.");
                    }
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().id_salt("update rows").max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                        egui::Grid::new("update rows").num_columns(5).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                            ui.weak("Filament");
                            ui.weak("Color");
                            ui.weak("TD mm");
                            ui.weak("From");
                            ui.weak("");
                            ui.end_row();
                            for (b, ticked) in &rows {
                                let Some(f) = library.position(&b.brand, &b.name).map(|at| &library.filaments[at]) else {
                                    continue;
                                };
                                let label = f.label();
                                let mut on = *ticked;
                                let tick = ui.checkbox(&mut on, &label).on_hover_text("Untick to leave its color and TD as they are");
                                if tick.changed() {
                                    ticks.push((b.brand.clone(), b.name.clone(), on));
                                }
                                ui.horizontal(|ui| {
                                    swatch(ui, f.color);
                                    match b.color {
                                        Some(new) => {
                                            ui.label(to_hex(f.color));
                                            ui.weak("to");
                                            swatch(ui, new);
                                            ui.label(to_hex(new));
                                        }
                                        None => {
                                            ui.weak(format!("{}, as it is", to_hex(f.color)));
                                        }
                                    }
                                });
                                match b.td {
                                    Some((td_mm, _)) => ui.label(format!("{} to {td_mm}", f.td_mm)),
                                    None => ui.weak(format!("{}, as it is", f.td_mm)),
                                };
                                let from = ui.label(better_source(b));
                                match &b.published_as {
                                    Some(_) => from.on_hover_text(makers_figures_words()),
                                    None => from.on_hover_text(
                                        "The median of the TD1S readings kept with it that agree. Their color is not taken: \
                                         it is the color of light through the strand",
                                    ),
                                };
                                if b.measured {
                                    ui.label(RichText::new("measured").small().strong()).on_hover_text(
                                        "Measured from a printed chart: it plans with its measured optics, so plans stay as \
                                         they are; only its swatch and listed TD change",
                                    );
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });
                    });
                }
                if let Some(e) = self.manage.updating.as_ref().and_then(|u| u.error.as_ref()) {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let count = rows.iter().filter(|(_, on)| *on).count();
                    if !rows.is_empty() {
                        let words = match count {
                            1 => "Update 1 filament".to_string(),
                            n => format!("Update {n} filaments"),
                        };
                        take = ui
                            .add_enabled(count > 0 && !busy, egui::Button::new(words))
                            .on_hover_text("Give the ticked filaments these values, in one change to your library")
                            .on_disabled_hover_text(match busy {
                                true => "The library is being saved",
                                false => "Tick the filaments to update",
                            })
                            .clicked();
                    }
                    cancel = ui.button("Cancel").on_hover_text("Close, changing nothing").clicked();
                    if busy {
                        ui.spinner();
                    }
                });
            });
        for (brand, name, on) in ticks {
            self.tick_update(&brand, &name, on);
        }
        if take {
            self.take_updates();
        }
        if !open || cancel {
            self.manage.updating = None;
        }
    }

    /// The form adding or changing one filament, in a window of its own.
    fn form_window(&mut self, ctx: &egui::Context) {
        let adding = self.manage.form.as_ref().is_some_and(|f| f.editing.is_none());
        if self.manage.values_told == Told::Showing && !adding {
            self.manage.values_told = Told::Done;
        }
        let Some(form) = &self.manage.form else {
            return;
        };
        let title = match &form.editing {
            Some((brand, name)) => format!("Change {}", format!("{brand} {name}").trim()),
            None => "Add a filament".into(),
        };
        let mut open = true;
        let mut save = false;
        let busy = self.saving.is_some();
        let measured = form.editing.as_ref().is_some_and(|(brand, name)| {
            self.library.as_ref().and_then(|l| l.position(brand, name).map(|at| l.filaments[at].measured.is_some())) == Some(true)
        });
        // How the TD1S readings kept with the filament being changed agree.
        let kept = form.editing.as_ref().and_then(|(brand, name)| {
            let library = self.library.as_ref()?;
            library.filaments[library.position(brand, name)?].agreement()
        });
        let mut notes = Vec::new();
        if measured {
            notes.push("Its measured optics are kept in the calibration file by brand and name: renaming it leaves them behind.");
        }
        if matches!(self.library_target(), Target::MakeOwn { .. }) {
            notes.push("Saving makes your own library from HueForge's; HueForge's file is not changed.");
        }
        if form.editing.is_none() {
            notes.push(
                "Color is that of a thick piece of the filament; TD (transmission distance) is how thick a layer must \
                 be before it hides what is under it. Both come from the maker's page, HueForge's filament lists, or a \
                 TD1S meter.",
            );
        }
        // Said once a run, in the first form that adds a filament by hand.
        if form.editing.is_none() && self.manage.values_told != Told::Done {
            self.manage.values_told = Told::Showing;
            notes.push(VALUES_ARE_A_GUIDE);
        }
        egui::Window::new(title)
            .id(egui::Id::unique("filament form"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - vec2(200.0, 160.0))
            .show(ctx, |ui| {
                let Some(form) = self.manage.form.as_mut() else {
                    return;
                };
                egui::Grid::new("filament form grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    let text = |ui: &mut Ui, value: &mut String, name: &str, hint: &str| {
                        ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(240.0)).accessible_name(name);
                    };
                    ui.label("Brand");
                    text(ui, &mut form.brand, "Brand", "maker, such as Polymaker");
                    ui.end_row();
                    ui.label("Name");
                    text(ui, &mut form.name, "Name", "color name, such as Cotton White");
                    ui.end_row();
                    ui.label("Material");
                    text(ui, &mut form.material, "Material", "PLA");
                    ui.end_row();
                    ui.label("Color").on_hover_text("The color of a thick, solid sample");
                    ui.horizontal(|ui| {
                        let picked = egui::color_picker::color_edit_button_srgb(ui, &mut form.color)
                            .on_hover_text("Pick the color")
                            .accessible_name("Pick the color");
                        if picked.changed() {
                            form.hex = to_hex(form.color);
                        }
                        let typed = ui
                            .add(egui::TextEdit::singleline(&mut form.hex).hint_text("#rrggbb").desired_width(90.0))
                            .on_hover_text("The color as #rrggbb")
                            .accessible_name("Color as #rrggbb");
                        if typed.changed() {
                            form.take_hex();
                        }
                    });
                    ui.end_row();
                    ui.label("TD").on_hover_text(
                        "Transmission distance in mm, as the maker, HueForge or a TD meter gives it: \
                         how thick a layer must be before it hides what is under it",
                    );
                    ui.add(egui::DragValue::new(&mut form.td_mm).range(0.05..=100.0).speed(0.05).max_decimals(2).suffix(" mm"))
                        .accessible_name("Transmission distance in mm");
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut form.owned, "I have this filament")
                        .on_hover_text("Only filaments you have are offered for printing and suggested");
                    ui.end_row();
                });
                if let Some(reading) = form.offered.clone() {
                    // How the readings agree: the form's own for a new
                    // filament, the kept ones for a filament being changed.
                    let agreed = match form.editing {
                        None => agreement(&form.readings, READINGS_TO_AGREE),
                        Some(_) => kept.clone(),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label("TD1S:");
                        swatch(ui, reading.color);
                        ui.label(meter::reading_words(&reading))
                            .on_hover_text(format!("Taken {}; the meter sent {:?}", reading.taken, reading.line));
                        if reading.at_ceiling() {
                            ui.colored_label(ui.visuals().warn_fg_color, "the meter's ceiling: suspect");
                        }
                        ui.weak(match form.editing {
                            None => "kept with the filament when it is saved.",
                            Some(_) => "kept with it.",
                        });
                    });
                    if let Some(agreed) = agreed {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(meter::agreement_words(&agreed));
                            if !agreed.settled() {
                                ui.weak(match form.editing {
                                    None => "The form is filled once they do.",
                                    Some(_) => "Push it through again.",
                                });
                                return;
                            }
                            swatch(ui, agreed.color);
                            ui.label(format!("TD {} mm, {}.", agreed.td_mm, to_hex(agreed.color)));
                            let td_in_form = form.td_mm == agreed.td_mm;
                            let both_in_form = td_in_form && form.color == agreed.color;
                            if form.editing.is_some() {
                                let td = ui
                                    .add_enabled(!td_in_form, egui::Button::new("Use its TD"))
                                    .on_hover_text("Put the settled TD in the form, the color as it is; Save keeps it")
                                    .accessible_name("Use the settled TD1S value's TD in the form");
                                if td.clicked() {
                                    form.fill_from(&agreed, Taken::Td);
                                }
                                let both = ui
                                    .add_enabled(!both_in_form, egui::Button::new("Use its color and TD"))
                                    .on_hover_text(
                                        "Put the settled color and TD in the form; Save keeps them. The meter gives the color of light \
                                         through the strand, paler or bluer than the filament looks when printed: worth taking only \
                                         where there is no published color",
                                    )
                                    .accessible_name("Use the settled TD1S value's color and TD in the form");
                                if both.clicked() {
                                    form.fill_from(&agreed, Taken::ColorAndTd);
                                }
                            } else {
                                ui.weak("Filled in above. The color is of light through the strand: type its published color if it has one.");
                            }
                        });
                    }
                }
                for note in &notes {
                    ui.add(egui::Label::new(RichText::new(*note).weak()).wrap());
                }
                if let Some(e) = &form.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                ui.horizontal(|ui| {
                    save = ui.add_enabled(!busy, egui::Button::new("Save")).clicked();
                    if busy {
                        ui.spinner();
                    }
                });
            });
        if save && let Some(form) = &self.manage.form {
            let change = form.change();
            if let Err(e) = self.change_library(change)
                && let Some(form) = self.manage.form.as_mut()
            {
                form.error = Some(e);
            }
        }
        if !open {
            self.manage.form = None;
        }
    }
}

/// A small square of a filament's color.
pub(super) fn swatch(ui: &mut Ui, color: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
}

/// The library's kind, in words for its row on the main screen: its name and
/// what to say of it on hover.
pub(super) fn library_words(path: Option<&Path>, file: Option<&LibraryFile>, none: bool, own: Option<&Path>) -> (String, String) {
    match (path, file) {
        (Some(path), _) => (file_name(path), path.display().to_string()),
        (None, _) if none => (
            "none yet".into(),
            "There is no filament library yet: add filaments, or bring them in from a library file".into(),
        ),
        (None, Some(LibraryFile::Other(path))) => (
            "HueForge's personal library".into(),
            format!(
                "{}. You have no library of your own yet, so HueForge's is read; photogen never changes it. \
                 Manage… makes your own from it",
                path.display()
            ),
        ),
        (None, _) => (
            "your library".into(),
            own.map_or("Your own filament library".into(), |p| format!("Your own filament library, {}", p.display())),
        ),
    }
}
