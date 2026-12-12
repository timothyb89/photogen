//! The set-up guide: the printer a newcomer prints on, where their
//! filaments come from (HueForge's library, or Polymaker's published list
//! that ships with the tool), then which of them they have. It opens by
//! itself only on a first run, at the printer, and on purpose from the
//! library window, at the filaments; finishing makes the user's library, or
//! adds to the one they have without changing what is in it.

use photogen_core::filament::Filament;

use super::filaments::{Saving, makers_figures_short, makers_figures_words, swatch};
use super::*;
use crate::library::Target;

/// Where the filaments offered come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Polymaker's published colors and TDs, shipped with the tool.
    Polymaker,
    /// A library file: HueForge's, or another of photogen's.
    File(PathBuf),
}

/// The guide's step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// Which printer the user prints on: a template, or described.
    Printer,
    /// Where the filaments come from.
    #[default]
    Source,
    /// Which of them the user has.
    Owned,
    /// The library is made; the next step is said.
    Done,
}

/// One filament offered, as the guide shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub filament: Filament,
    /// Its product line (Polymaker's) or brand (a file's), for narrowing the list.
    pub group: String,
    /// Other names to find it by, such as a product line's older name.
    pub also: Vec<String>,
    /// Whether the user has it: set only by the user's tick, or as they
    /// marked it in the file they chose.
    pub owned: bool,
    /// Already in the user's library, which is left as it is.
    pub already: bool,
}

/// The guide's state.
#[derive(Default)]
pub(super) struct Wizard {
    pub(super) open: bool,
    /// Whether it opens by itself once the library has been read: nothing
    /// was remembered from an earlier run and no library was named.
    pub(super) due: bool,
    step: Step,
    source: Option<Source>,
    /// A library file being read to choose from.
    reading: Option<PathBuf>,
    entries: Vec<Entry>,
    filter: String,
    /// The product line or brand shown; all when `None`.
    group: Option<String>,
    ticked_only: bool,
    error: Option<String>,
    /// The library is being written.
    finishing: bool,
    /// What was made, in words, once it is.
    made: Option<String>,
}

impl Wizard {
    /// The guide, closed, to open by itself once the library is read when
    /// this is a first run.
    pub(super) fn new(first_run: bool) -> Self {
        Self { due: first_run, ..Self::default() }
    }
}

impl App {
    /// Whether the set-up guide is open.
    pub fn wizard_open(&self) -> bool {
        self.wizard.open
    }

    /// The guide's step.
    pub fn wizard_step(&self) -> Step {
        self.wizard.step
    }

    /// What the guide says went wrong, if anything did.
    pub fn wizard_error(&self) -> Option<&str> {
        self.wizard.error.as_deref()
    }

    /// The filaments the guide offers, as it shows them.
    pub fn wizard_entries(&self) -> &[Entry] {
        &self.wizard.entries
    }

    /// Opens the set-up guide at its filaments; the printer is a step back.
    pub fn open_wizard(&mut self) {
        self.wizard = Wizard { open: true, ..Wizard::default() };
    }

    /// Goes to a step of the guide that needs nothing chosen in it first:
    /// the printer, or where the filaments come from.
    pub fn wizard_go(&mut self, step: Step) {
        if matches!(step, Step::Printer | Step::Source) {
            self.wizard.step = step;
            self.wizard.error = None;
        }
    }

    /// Closes the guide; nothing chosen in it is kept.
    pub fn close_wizard(&mut self) {
        self.wizard.open = false;
        self.wizard.due = false;
    }

    /// Whether the user's library is there already, to be added to.
    fn adding_to_own(&self) -> bool {
        matches!(self.library_target(), Target::Edit(_))
    }

    /// Offers `filaments`, from `source`, each in its group.
    fn offer(&mut self, source: Source, filaments: Vec<(Filament, String, Vec<String>)>) {
        let mine = self.library.as_ref().filter(|_| self.adding_to_own()).cloned().unwrap_or_default();
        self.wizard.entries = filaments
            .into_iter()
            .map(|(filament, group, also)| Entry {
                already: mine.position(&filament.brand, &filament.name).is_some(),
                owned: filament.owned,
                filament,
                group,
                also,
            })
            .collect();
        self.wizard.source = Some(source);
        self.wizard.step = Step::Owned;
        self.wizard.filter.clear();
        self.wizard.group = None;
        self.wizard.ticked_only = false;
        self.wizard.error = None;
    }

    /// Offers Polymaker's published list, none of it ticked.
    pub fn wizard_choose_polymaker(&mut self) {
        let list = photogen_io::start::polymaker();
        let offered = list.filaments.iter().map(|p| (p.filament.clone(), p.line.clone(), p.also_listed_under.clone())).collect();
        self.offer(Source::Polymaker, offered);
    }

    /// Reads the library at `path` to choose from; its filaments are
    /// offered once it is read, ticked as the file marks them owned.
    pub fn wizard_choose_file(&mut self, path: PathBuf) {
        self.wizard.reading = Some(path.clone());
        self.wizard.error = None;
        self.host.read_library_file(path);
    }

    /// A library file read for the guide, or why it could not be.
    pub(super) fn wizard_read(&mut self, path: PathBuf, result: Result<Library, String>) {
        if self.wizard.reading.as_ref() != Some(&path) {
            return;
        }
        self.wizard.reading = None;
        match result {
            Ok(mut library) => {
                // Shown with the measured mark where the project's
                // measurements name a filament, as planning will find them.
                let _ = library.apply_calibration(photogen_io::start::MEASURED);
                let offered = library.filaments.into_iter().map(|f| (f.clone(), f.brand.clone(), Vec::new())).collect();
                self.offer(Source::File(path), offered);
            }
            Err(e) => self.wizard.error = Some(capitalize(&e)),
        }
    }

    /// Narrows the list as its filter, group and "Ticked only" would.
    pub fn set_wizard_view(&mut self, filter: &str, group: Option<&str>, ticked_only: bool) {
        self.wizard.filter = filter.into();
        self.wizard.group = group.map(String::from);
        self.wizard.ticked_only = ticked_only;
    }

    /// Ticks or unticks the offered filament labelled `label`.
    pub fn wizard_tick(&mut self, label: &str, owned: bool) {
        for e in self.wizard.entries.iter_mut().filter(|e| e.filament.label() == label && !e.already) {
            e.owned = owned;
        }
    }

    /// The filaments the guide would write: every one offered that is not in
    /// the user's library already, marked owned as ticked.
    fn wizard_library(&self) -> Library {
        let filaments = self
            .wizard
            .entries
            .iter()
            .filter(|e| !e.already)
            .map(|e| Filament { owned: e.owned, measured: None, readings: Vec::new(), ..e.filament.clone() })
            .collect();
        Library { filaments }
    }

    /// Makes the user's library from what is offered and ticked, or adds it
    /// to the one they have, leaving every filament already there as it is.
    pub fn wizard_finish(&mut self) {
        if self.saving.is_some() || self.wizard.finishing {
            return;
        }
        let chosen = self.wizard_library();
        let owned = chosen.filaments.iter().filter(|f| f.owned).count();
        match self.library_target() {
            Target::Start { into } | Target::MakeOwn { into, .. } => {
                self.saving = Some(Saving::of(String::new()));
                self.host.start_library(chosen.clone(), into);
            }
            Target::Edit(path) => {
                let mut mine = self.library.clone().unwrap_or_default();
                let done = mine.import(&chosen, false);
                self.saving = Some(Saving::of(format!("Brought in {} filaments with the set-up guide", done.added)));
                self.host.save_library(mine, path);
            }
            Target::ReadOnly { .. } | Target::Nowhere => {
                self.wizard.error = Some(
                    "The library on screen is not one that can be changed here; open your own, or none, to use the guide"
                        .into(),
                );
                return;
            }
        }
        self.wizard.finishing = true;
        self.wizard.made = Some(format!("{} filaments, {owned} of them marked as yours", chosen.filaments.len()));
    }

    /// The library the guide asked for was written to `result`, or not.
    pub(super) fn wizard_written(&mut self, result: Result<PathBuf, String>) {
        if !std::mem::take(&mut self.wizard.finishing) {
            return;
        }
        match result {
            Ok(path) => {
                let made = self.wizard.made.take().unwrap_or_default();
                self.wizard.made = Some(format!("{made}, kept at {}.", path.display()));
                self.wizard.step = Step::Done;
            }
            Err(e) => {
                self.wizard.made = None;
                self.wizard.error = Some(capitalize(&e));
            }
        }
    }

    /// Decides, once the library has first been read, whether this is a
    /// first run that the guide opens for: nothing remembered, no library
    /// named, and none of the user's own (`own`).
    pub(super) fn wizard_first_read(&mut self, own: bool) {
        if std::mem::take(&mut self.wizard.due) && !own {
            self.open_wizard();
            self.wizard.step = Step::Printer;
        }
    }

    /// The guide's window.
    pub(super) fn wizard_window(&mut self, ctx: &egui::Context) {
        if !self.wizard.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Set up your printer and filaments")
            .id(egui::Id::unique("set-up guide"))
            .open(&mut open)
            .collapsible(false)
            // Sized to what it holds, so that its buttons are always in view.
            .resizable(false)
            .min_width(760.0)
            .max_width(760.0)
            .max_height(ctx.content_rect().height() - 120.0)
            .pivot(egui::Align2::CENTER_TOP)
            .default_pos(ctx.content_rect().center_top() + vec2(0.0, 60.0))
            .show(ctx, |ui| match self.wizard.step {
                Step::Printer => self.wizard_printer(ui),
                Step::Source => self.wizard_source(ui),
                Step::Owned => self.wizard_owned(ui),
                Step::Done => self.wizard_done(ui),
            });
        if !open {
            self.close_wizard();
        }
    }

    fn wizard_printer(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Which printer do you print on?").heading());
        ui.add(
            egui::Label::new(
                "photogen plans for as many filaments as your printer holds without a manual swap, for its bed and for \
                 its nozzle. Choose your printer, or the nearest, and change what differs; the Printer button at the top \
                 of the screen changes it later.",
            )
            .wrap(),
        );
        ui.add_space(6.0);
        self.printer_editor(ui);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Next: your filaments").strong()).clicked() {
                self.wizard_go(Step::Source);
            }
        });
    }

    fn wizard_source(&mut self, ui: &mut Ui) {
        let wrapped = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(text).wrap());
        };
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
        };
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("Printing on the {}.", self.settings.printer.name));
            if ui.small_button("Change the printer…").on_hover_text("Back to the guide's first step").clicked() {
                self.wizard_go(Step::Printer);
            }
        });
        ui.label(RichText::new("Where do your filaments come from?").heading());
        wrapped(
            ui,
            "photogen plans a print from the filaments you will print it with: each one's color, and how much light gets \
             through it (its TD, transmission distance, in mm). Start from one of these, then tick the filaments you have.",
        );
        if self.adding_to_own() {
            weak(ui, "You have a library already: what you choose here is added to it, and the filaments in it are left as they are.");
        }
        let busy = self.wizard.reading.is_some();
        ui.add_space(8.0);
        ui.label(RichText::new("From HueForge").strong());
        let hueforge = self.host.hueforge_library_path();
        ui.horizontal_wrapped(|ui| {
            if let Some(path) = hueforge.clone() {
                let button = ui
                    .add_enabled(!busy, egui::Button::new("Use HueForge's filament library"))
                    .on_hover_text(path.display().to_string());
                if button.clicked() {
                    self.wizard_choose_file(path);
                }
            }
            let words = if hueforge.is_some() { "Another library file…" } else { "Choose a HueForge library file…" };
            if ui.add_enabled(!busy, egui::Button::new(words)).clicked() {
                self.host.pick(FileKind::ChooseFrom);
            }
        });
        match &hueforge {
            Some(path) => weak(ui, &format!("Found at {}. It is only read; the filaments you marked as owned there come ticked.", path.display())),
            None => weak(
                ui,
                "HueForge keeps yours as personal_library.json in its Filaments folder (on Windows, \
                 %APPDATA%\\HueForge\\Filaments). It is only read; the filaments you marked as owned there come ticked.",
            ),
        }
        ui.add_space(8.0);
        let list = photogen_io::start::polymaker();
        ui.label(RichText::new(format!("From {}'s published list", list.owner)).strong());
        let words = format!("Choose from {}'s {} filaments", list.owner, list.filaments.len());
        if ui.add_enabled(!busy, egui::Button::new(words)).clicked() {
            self.wizard_choose_polymaker();
        }
        let lines = format!(
            "{} product lines: Panchroma PLA in its finishes (the matte was PolyTerra), Panchroma CoPE and a matte PLA \
             for production, from {}'s sheet {}. {}",
            list.lines().len(),
            list.owner,
            list.source,
            makers_figures_short()
        );
        ui.add(egui::Label::new(RichText::new(lines).weak()).wrap()).on_hover_text(makers_figures_words());
        ui.add_space(8.0);
        ui.label(RichText::new("Neither").strong());
        if ui.button("Add my filaments by hand instead").clicked() {
            self.close_wizard();
            if self.library_target().editable() {
                self.open_library_window(true);
            }
        }
        let by_hand = match self.host.can_read_meter() {
            true => "Type in each one's color and TD, or read them with a TD1S meter plugged in by USB. This guide stays \
                     under Manage… in the Filaments section.",
            false => "Type in each one's color and TD. This guide stays under Manage… in the Filaments section.",
        };
        weak(ui, by_hand);
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the library…");
            });
        }
        if let Some(e) = &self.wizard.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    fn wizard_owned(&mut self, ui: &mut Ui) {
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
        };
        let polymaker = self.wizard.source == Some(Source::Polymaker);
        ui.label(RichText::new("Which of these do you have?").heading());
        let total = self.wizard.entries.len();
        let ticked = self.wizard.entries.iter().filter(|e| e.owned && !e.already).count();
        let already = self.wizard.entries.iter().filter(|e| e.already).count();
        match &self.wizard.source {
            Some(Source::Polymaker) => {
                weak(ui, "Tick the filaments you have; none is ticked to begin with. Only those you have are offered for printing.");
                ui.add(egui::Label::new(RichText::new(makers_figures_short()).weak()).wrap())
                    .on_hover_text(makers_figures_words());
            }
            Some(Source::File(path)) => {
                let marked = self.wizard.entries.iter().filter(|e| e.filament.owned).count();
                weak(
                    ui,
                    &format!(
                        "From {}. They come ticked as they were marked owned there ({marked} of {total}): check them, \
                         ticking what you have and unticking what you do not.",
                        file_name(path)
                    ),
                );
            }
            None => {}
        }
        if already > 0 {
            weak(ui, &format!("{already} are in your library already and are left as they are."));
        }
        ui.add_space(4.0);
        let mut groups: Vec<String> = Vec::new();
        for e in &self.wizard.entries {
            if !groups.contains(&e.group) {
                groups.push(e.group.clone());
            }
        }
        let group_word = if polymaker { "Product line" } else { "Brand" };
        ui.horizontal_wrapped(|ui| {
            ui.label("Filter:");
            ui.add(egui::TextEdit::singleline(&mut self.wizard.filter).hint_text("name, line or brand").desired_width(180.0))
                .accessible_name("Filter the filaments offered");
            ui.label(format!("{group_word}:"));
            let shown = self.wizard.group.clone().unwrap_or_else(|| "All".into());
            egui::ComboBox::from_id_salt("guide group").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.wizard.group, None, "All");
                for g in &groups {
                    let count = self.wizard.entries.iter().filter(|e| e.group == *g).count();
                    ui.selectable_value(&mut self.wizard.group, Some(g.clone()), format!("{g} ({count})"));
                }
            })
            .response
            .accessible_name(format!("{group_word} to show"));
            ui.checkbox(&mut self.wizard.ticked_only, "Ticked only");
        });
        let filter = self.wizard.filter.trim().to_lowercase();
        let shows = |e: &Entry| {
            let words = [e.group.as_str(), e.filament.brand.as_str(), e.filament.name.as_str(), e.filament.material.as_str()];
            (filter.is_empty()
                || words.iter().any(|w| w.to_lowercase().contains(&filter))
                || e.also.iter().any(|w| w.to_lowercase().contains(&filter))
                || e.filament.label().to_lowercase().contains(&filter))
                && self.wizard.group.as_ref().is_none_or(|g| e.group == *g)
                && (!self.wizard.ticked_only || e.owned)
        };
        let shown: Vec<usize> = (0..total).filter(|&i| shows(&self.wizard.entries[i])).collect();
        let mut untick_shown = false;
        ui.horizontal(|ui| {
            ui.weak(format!("{} shown of {total}; {ticked} ticked", shown.len()));
            if ui.small_button("Untick those shown").clicked() {
                untick_shown = true;
            }
        });
        let mut ticks = Vec::new();
        let list_height = (ui.ctx().content_rect().height() - 420.0).clamp(160.0, 460.0);
        egui::ScrollArea::vertical().id_salt("guide list").max_height(list_height).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("guide list").num_columns(6).striped(true).spacing([10.0, 3.0]).show(ui, |ui| {
                for heading in ["Have", "", "Filament", group_word, "TD mm", ""] {
                    ui.weak(heading);
                }
                ui.end_row();
                for &i in &shown {
                    let e = &self.wizard.entries[i];
                    let label = e.filament.label();
                    let mut owned = e.owned;
                    let tick = ui
                        .add_enabled(!e.already, egui::Checkbox::without_text(&mut owned))
                        .on_hover_text("Whether you have this filament")
                        .on_disabled_hover_text("In your library already, which is left as it is")
                        .accessible_name(format!("I have {label}"));
                    if tick.changed() {
                        ticks.push((label.clone(), owned));
                    }
                    swatch(ui, e.filament.color);
                    ui.label(&label).on_hover_text(to_hex(e.filament.color));
                    ui.weak(&e.group);
                    ui.label(format!("{}", e.filament.td_mm));
                    if e.already {
                        ui.weak("in your library");
                    } else if e.filament.measured.is_some() {
                        ui.label(RichText::new("measured").small().strong())
                            .on_hover_text("Measured from a printed chart by this project: planned with those measurements");
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
        });
        if untick_shown {
            for &i in &shown {
                self.wizard.entries[i].owned = false;
            }
        }
        for (label, owned) in ticks {
            self.wizard_tick(&label, owned);
        }
        ui.separator();
        let adding = self.wizard.entries.iter().filter(|e| !e.already).count();
        let busy = self.wizard.finishing || self.saving.is_some();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Back")).clicked() {
                self.wizard.step = Step::Source;
                self.wizard.error = None;
            }
            let words = match self.adding_to_own() {
                true => format!("Add {adding} to my library ({ticked} ticked)"),
                false => format!("Make my library ({ticked} ticked)"),
            };
            let finish = ui
                .add_enabled(!busy && adding > 0, egui::Button::new(RichText::new(words).strong()))
                .on_hover_text("Every filament listed goes in, the ticked ones marked as yours; tick or untick them later under Manage…");
            if finish.clicked() {
                self.wizard_finish();
            }
            if busy {
                ui.spinner();
            }
        });
        if ticked == 0 && adding > 0 {
            weak(ui, "None is ticked: nothing will be offered for printing until you tick the ones you have, here or later under Manage….");
        }
        if let Some(e) = &self.wizard.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    fn wizard_done(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Your library is made").heading());
        if let Some(made) = &self.wizard.made {
            ui.add(egui::Label::new(format!("It holds {made}")).wrap());
        }
        ui.add(
            egui::Label::new(
                RichText::new(
                    "Change which you have, add more, or read them with a TD1S under Manage… in the Filaments section. \
                     The set-up guide is there too.",
                )
                .weak(),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        let next = match self.image {
            None => "Next: open an image to plan a print of it, or drop one on the window.",
            Some(_) => "Next: tick the filaments to print with on the left, or let Suggest… pick them.",
        };
        ui.add(egui::Label::new(RichText::new(next).strong()).wrap());
        ui.horizontal(|ui| {
            if self.image.is_none() && ui.button(RichText::new("Open an image…").strong()).clicked() {
                self.close_wizard();
                self.host.pick(FileKind::Image);
            }
            if ui.button("Close").clicked() {
                self.close_wizard();
            }
        });
    }
}
