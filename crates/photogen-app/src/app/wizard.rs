//! The set-up guide: the printer a newcomer prints on, where their
//! filaments come from (HueForge's library, or Polymaker's published list
//! that ships with the tool), then which of them they have. It opens by
//! itself only on a first run, at the printer, and on purpose from the
//! library window, at the filaments; finishing makes the user's library, or
//! adds to the one they have without changing what is in it.

use photogen_core::filament::Filament;

use super::filaments::{Saving, makers_figures_short, makers_figures_words, swatch};
use super::*;
use super::printer::{foot, summary};
use crate::library::Target;
use crate::ui::{self, Kind, theme};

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
    /// Where the library made was kept.
    made_at: Option<PathBuf>,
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
                    "The guide cannot add to the library on screen. Go back to your library, then open the guide."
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
                self.wizard.made_at = Some(path);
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

    /// The guide's window: the step's heading and how far through the
    /// guide it is, what the step asks, and at its foot the buttons that
    /// go back and on.
    pub(super) fn wizard_window(&mut self, ctx: &egui::Context) {
        if !self.wizard.open {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 40.0);
        let window = ui::window::place(ui::window::window("Set up your printer and filaments", Some(&mut open)), ctx, WIDTH)
            .id(egui::Id::unique("set-up guide"))
            // As tall as its step, so that its buttons are always in view.
            .resizable(false)
            .min_width(width)
            .max_width(width)
            .max_height(screen.height() - 120.0);
        window.show(ctx, |ui| {
            step_heading(ui, self.wizard.step);
            match self.wizard.step {
                Step::Printer => self.wizard_printer(ui),
                Step::Source => self.wizard_source(ui),
                Step::Owned => self.wizard_owned(ui),
                Step::Done => self.wizard_done(ui),
            }
        });
        if !open {
            self.close_wizard();
        }
    }

    fn wizard_printer(&mut self, ui: &mut Ui) {
        ui::window::lead(
            ui,
            "Plans use as many filaments as your printer holds without a manual swap, and are sized for its bed and nozzle. \
             Choose your printer, or the nearest, and change what differs.",
        );
        self.printer_editor(ui);
        ui::notice(ui, Kind::Note, "The Printer button on the toolbar changes it later.");
        foot(ui, |ui| {
            if ui.add(ui::button::primary("Next")).on_hover_text("Choose where your filaments come from.").clicked() {
                self.wizard_go(Step::Source);
            }
        });
    }

    fn wizard_source(&mut self, ui: &mut Ui) {
        ui::window::lead(
            ui,
            "photogen plans from each filament's color and how much light gets through it, its TD (transmission \
             distance) in mm. Start from one of these lists, then tick the filaments you have.",
        );
        let busy = self.wizard.reading.is_some();
        let most = body_height(ui.ctx());
        egui::ScrollArea::vertical().id_salt("guide sources").max_height(most).auto_shrink([false, true]).show(ui, |ui| {
            let printer = summary(&self.settings.printer);
            ui::prop::row(ui, "Printer", "", |ui| ui.add(egui::Label::new(self.settings.printer.name.as_ref()).truncate()))
                .on_hover_text(printer);
            if self.adding_to_own() {
                ui::notice(ui, Kind::Note, "You have a library already. What you choose is added to it, and the filaments in it stay as they are.");
            }
            ui.add_space(theme::PAD);

            let hueforge = self.host.hueforge_library_path();
            let mut chose = None;
            let mut other = false;
            let help = "Choose from the filaments in your HueForge library, or in another library file.";
            match &hueforge {
                Some(path) => {
                    let (name, whole) = (file_name(path), path.display().to_string());
                    ui::file::row(ui, "HueForge", help, Some(&name), Some(&whole), "", |ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Use")).on_hover_text("Choose from the filaments in this library.").clicked() {
                            chose = Some(path.clone());
                        }
                        other = ui.add_enabled(!busy, egui::Button::new("Other file…")).on_hover_text("Choose from another library file.").clicked();
                    });
                }
                None => {
                    ui::file::row(ui, "HueForge", help, None, None, "not found", |ui| {
                        other = ui.add_enabled(!busy, egui::Button::new("Choose a file…")).on_hover_text("Choose a HueForge library file.").clicked();
                    });
                    row_note(
                        ui,
                        Kind::Note,
                        "HueForge keeps yours as personal_library.json in its Filaments folder, on Windows %APPDATA%\\HueForge\\Filaments.",
                    );
                }
            }
            row_note(ui, Kind::Note, "photogen only reads it. The filaments marked owned in it come ticked.");
            if let Some(path) = chose {
                self.wizard_choose_file(path);
            }
            if other {
                self.host.pick(FileKind::ChooseFrom);
            }
            ui.add_space(theme::PAD);

            let list = photogen_io::start::polymaker();
            let words = format!("Choose from {} filaments", list.filaments.len());
            let help = format!("Choose from {}'s published colors and TDs, which come with photogen.", list.owner);
            let polymaker = ui::prop::row(ui, &list.owner, &help, |ui| ui.add_enabled(!busy, egui::Button::new(words)).clicked());
            if polymaker {
                self.wizard_choose_polymaker();
            }
            let lines = format!(
                "Panchroma PLA in its finishes (the matte was PolyTerra), Panchroma CoPE and a matte PLA for production. \
                 {} product lines in all, from {}'s sheet {}.",
                list.lines().len(),
                list.owner,
                list.source,
            );
            row_note(ui, Kind::Note, &lines);
            row_note(ui, Kind::Note, &makers_figures_short()).on_hover_text(makers_figures_words());
            ui.add_space(theme::PAD);

            let by_hand = ui::prop::row(ui, "By hand", "", |ui| {
                ui.button("Add them by hand").on_hover_text("Close the guide and open your library, to add each filament yourself.").clicked()
            });
            if by_hand {
                self.close_wizard();
                if self.library_target().editable() {
                    self.open_library_window(true);
                }
            }
            let how = match self.host.can_read_meter() {
                true => "Type in each filament's color and TD, or read them with a TD1S meter plugged in by USB. \
                         The guide stays under Manage… in the Filaments panel.",
                false => "Type in each filament's color and TD. The guide stays under Manage… in the Filaments panel.",
            };
            row_note(ui, Kind::Note, how);
        });
        if let Some(path) = &self.wizard.reading {
            ui.add_space(theme::PAD / 2.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Reading {}…", file_name(path)));
            });
        }
        if let Some(e) = &self.wizard.error {
            ui::notice(ui, Kind::Error, e);
        }
        foot(ui, |ui| {
            if ui.add_enabled(!busy, egui::Button::new("Back")).on_hover_text("Go back to the printer.").clicked() {
                self.wizard_go(Step::Printer);
            }
        });
    }

    fn wizard_owned(&mut self, ui: &mut Ui) {
        let polymaker = self.wizard.source == Some(Source::Polymaker);
        let total = self.wizard.entries.len();
        let ticked = self.wizard.entries.iter().filter(|e| e.owned && !e.already).count();
        let already = self.wizard.entries.iter().filter(|e| e.already).count();
        ui::window::lead(ui, "Tick the filaments you have. Only those you have are offered for printing.");
        match &self.wizard.source {
            Some(Source::Polymaker) => {
                ui::notice(ui, Kind::Note, &makers_figures_short()).on_hover_text(makers_figures_words());
            }
            Some(Source::File(path)) => {
                let marked = self.wizard.entries.iter().filter(|e| e.filament.owned).count();
                let words = format!("From {}. {marked} of {total} come ticked, as they are marked owned there.", file_name(path));
                ui::notice(ui, Kind::Note, &words).on_hover_text(path.display().to_string());
            }
            None => {}
        }
        if already > 0 {
            ui::notice(ui, Kind::Note, &format!("{already} are in your library already and stay as they are."));
        }
        ui.add_space(theme::PAD / 2.0);

        let mut groups: Vec<String> = Vec::new();
        for e in &self.wizard.entries {
            if !groups.contains(&e.group) {
                groups.push(e.group.clone());
            }
        }
        let (group_word, all) = if polymaker { ("Product line", "All product lines") } else { ("Brand", "All brands") };
        let mut untick_shown = false;
        ui.horizontal(|ui| {
            let filter = egui::TextEdit::singleline(&mut self.wizard.filter).hint_text("Filter by name, line or brand").desired_width(200.0);
            ui.add(filter).accessible_name("Filter the filaments offered");
            let shown = self.wizard.group.clone().unwrap_or_else(|| all.into());
            egui::ComboBox::from_id_salt("guide group")
                .selected_text(shown)
                .width(220.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.wizard.group, None, all);
                    for g in &groups {
                        let count = self.wizard.entries.iter().filter(|e| e.group == *g).count();
                        ui.selectable_value(&mut self.wizard.group, Some(g.clone()), format!("{g} ({count})"));
                    }
                })
                .response
                .accessible_name(format!("{group_word} to show"));
            if ui::button::tool(ui, self.wizard.ticked_only, "Ticked only").on_hover_text("Show only the ticked filaments.").clicked() {
                self.wizard.ticked_only = !self.wizard.ticked_only;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                untick_shown = ui.button("Untick those shown").on_hover_text("Untick every filament the list shows now.").clicked();
            });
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
        let ticks = guide_table(ui, &self.wizard.entries, &shown, group_word, already > 0);
        if untick_shown {
            for &i in &shown {
                self.wizard.entries[i].owned = false;
            }
        }
        for (label, owned) in ticks {
            self.wizard_tick(&label, owned);
        }
        let ticked = if untick_shown { self.wizard.entries.iter().filter(|e| e.owned && !e.already).count() } else { ticked };
        ui.add_space(2.0);
        ui.label(RichText::new(format!("{} of {total} shown, {ticked} ticked", shown.len())).font(theme::small_font()).color(theme::color::WEAK));

        let adding = self.wizard.entries.iter().filter(|e| !e.already).count();
        if ticked == 0 && adding > 0 {
            ui::notice(ui, Kind::Warning, "Nothing is ticked. Until you tick the ones you have, here or later under Manage…, no filament is offered for printing.");
        }
        if let Some(e) = &self.wizard.error {
            ui::notice(ui, Kind::Error, e);
        }
        let busy = self.wizard.finishing || self.saving.is_some();
        foot(ui, |ui| {
            let words = match self.adding_to_own() {
                true => format!("Add {adding} to my library ({ticked} ticked)"),
                false => format!("Make my library ({ticked} ticked)"),
            };
            let finish = ui
                .add_enabled(!busy && adding > 0, ui::button::primary(&words))
                .on_hover_text("Add every filament offered to the library, with the ticked ones marked as yours. You can change the ticks later under Manage… in the Filaments panel.");
            if finish.clicked() {
                self.wizard_finish();
            }
            if ui.add_enabled(!busy, egui::Button::new("Back")).on_hover_text("Go back to where the filaments come from.").clicked() {
                self.wizard.step = Step::Source;
                self.wizard.error = None;
            }
            if busy {
                ui.spinner();
            }
        });
    }

    fn wizard_done(&mut self, ui: &mut Ui) {
        if let Some(made) = &self.wizard.made {
            ui::notice(ui, Kind::Done, &format!("It holds {made}."));
        }
        if let Some(path) = &self.wizard.made_at {
            let (name, whole) = (file_name(path), path.display().to_string());
            ui::file::row(ui, "Kept at", "Where the library is kept.", Some(&name), Some(&whole), "", |_| {});
        }
        ui::notice(
            ui,
            Kind::Note,
            "Change which you have, add more, or read them with a TD1S under Manage… in the Filaments panel. The guide is there too.",
        );
        let next = match self.image {
            None => "Open a photo to plan a print of it, or drop one on the window.",
            Some(_) => "Tick the filaments to print with on the left, or let Suggest… pick them.",
        };
        ui.add_space(theme::PAD / 2.0);
        ui::notice(ui, Kind::Next, next);
        foot(ui, |ui| {
            if self.image.is_none() {
                if ui.add(ui::button::primary("Open a photo…")).clicked() {
                    self.close_wizard();
                    self.host.pick(FileKind::Image);
                }
                if ui.button("Close").clicked() {
                    self.close_wizard();
                }
            } else if ui.add(ui::button::primary("Close")).clicked() {
                self.close_wizard();
            }
        });
    }
}

/// How wide the guide opens, so that its list has room for its columns.
const WIDTH: f32 = 720.0;

/// What a measured filament's mark says when hovered.
const MEASURED_HELP: &str = "Measured from a printed chart by this project. Plans use those measurements.";

impl Step {
    /// Where the step stands in the guide, counted from one, and of how many.
    fn place(self) -> (usize, usize) {
        let n = match self {
            Self::Printer => 1,
            Self::Source => 2,
            Self::Owned => 3,
            Self::Done => 4,
        };
        (n, 4)
    }

    /// The step's heading.
    fn title(self) -> &'static str {
        match self {
            Self::Printer => "Your printer",
            Self::Source => "Where your filaments come from",
            Self::Owned => "The filaments you have",
            Self::Done => "Your library is ready",
        }
    }
}

/// The head of a step: its heading, and how far through the guide it is.
fn step_heading(ui: &mut Ui, step: Step) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(step.title()).font(theme::heading_font()).color(theme::color::STRONG));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (n, of) = step.place();
            ui.label(RichText::new(format!("Step {n} of {of}")).color(theme::color::WEAK));
        });
    });
    ui.add_space(2.0);
}

/// The most a step's choices may take before they scroll, so that the
/// guide's buttons stay on the screen.
fn body_height(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().height() - 300.0).max(160.0)
}

/// A notice about the row above it, in the column the rows' controls stand
/// in. Returns it, to say more on hovering.
fn row_note(ui: &mut Ui, kind: Kind, text: &str) -> egui::Response {
    let indent = theme::LABEL.min(ui.available_width() * 0.45) + ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        ui::notice(ui, kind, text)
    })
    .inner
}

/// The list of filaments offered, those at `shown` in `entries`: whether
/// the user has each, its swatch and name, its group, its TD and, with
/// `already`, whether it is in their library already. Its headings stay
/// while it scrolls. Returns the ticks changed, by label.
fn guide_table(ui: &mut Ui, entries: &[Entry], shown: &[usize], group_word: &str, already: bool) -> Vec<(String, bool)> {
    let small = theme::small_font();
    let body = egui::TextStyle::Body.resolve(ui.style());
    let width = |text: &str, font: &egui::FontId| ui.painter().layout_no_wrap(text.to_string(), font.clone(), theme::color::TEXT).size().x;
    let tick = ui.spacing().interact_size.y;
    let have_width = width("Have", &small).max(tick);
    let td_width = shown.iter().map(|&i| width(&format!("{}", entries[i].filament.td_mm), &body)).fold(width("TD mm", &small), f32::max);
    let status_width = width("in your library", &small) + theme::PAD;
    let any_measured = shown.iter().any(|&i| entries[i].filament.measured.is_some());
    // The list takes what room the screen leaves under the guide's other
    // parts, and no more than shows a long list comfortably.
    let height = (ui.ctx().content_rect().height() - 420.0).clamp(120.0, 460.0);

    let mut ticks = Vec::new();
    let mut table = ui::table::table(ui, "guide list")
        .max_scroll_height(height)
        .min_scrolled_height(height)
        .column(ui::table::Column::exact(have_width))
        .column(ui::table::Column::remainder().clip(true))
        .column(ui::table::Column::exact(theme::LABEL + 40.0).clip(true))
        .column(ui::table::Column::exact(td_width));
    if already {
        table = table.column(ui::table::Column::exact(status_width));
    }
    table
        .header(ui::table::HEADING, |mut row| {
            row.col(|ui| ui::table::heading(ui, "Have"));
            row.col(|ui| {
                ui::table::heading(ui, "Filament");
                if any_measured {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        measured_mark(ui);
                        ui::table::heading(ui, "measured");
                    });
                }
            });
            row.col(|ui| ui::table::heading(ui, group_word));
            row.col(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui::table::heading(ui, "TD mm"));
            });
            if already {
                row.col(|_| {});
            }
        })
        .body(|body| {
            body.rows(ui::table::ROW, shown.len(), |mut row| {
                let e = &entries[shown[row.index()]];
                let label = e.filament.label();
                row.col(|ui| {
                    ui.add_space(((have_width - tick) / 2.0).max(0.0));
                    let mut owned = e.owned;
                    let response = ui
                        .add_enabled(!e.already, egui::Checkbox::without_text(&mut owned))
                        .on_hover_text("Tick it if you have this filament.")
                        .on_disabled_hover_text("Already in your library. It stays as it is.")
                        .accessible_name(format!("I have {label}"));
                    if response.changed() {
                        ticks.push((label.clone(), owned));
                    }
                });
                row.col(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if e.filament.measured.is_some() {
                            measured_mark(ui);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            swatch(ui, e.filament.color);
                            ui.add(egui::Label::new(label.as_str()).truncate()).on_hover_text(to_hex(e.filament.color));
                        });
                    });
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(RichText::new(&e.group).color(theme::color::WEAK)).truncate());
                });
                row.col(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(format!("{}", e.filament.td_mm)));
                });
                if already {
                    row.col(|ui| {
                        if e.already {
                            ui.add_space(theme::PAD);
                            ui.label(RichText::new("in your library").font(theme::small_font()).color(theme::color::WEAK));
                        }
                    });
                }
            });
        });
    ticks
}

/// The mark of a filament measured by this project, as the Filaments
/// panel draws it.
fn measured_mark(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(theme::SMALL, theme::ROW), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "measured"));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), theme::SMALL / 4.0, theme::color::GOOD);
    }
    response.on_hover_text(MEASURED_HELP)
}

#[cfg(test)]
mod tests {
    use super::super::tests::started;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn screen(app: App, size: [f32; 2]) -> Harness<'static, App> {
        Harness::builder().with_size(vec2(size[0], size[1])).build_ui_state(|ui, app: &mut App| app.show(ui), app)
    }

    #[test]
    fn in_a_small_window_the_guides_buttons_and_list_headings_stay_in_view_while_the_list_scrolls() {
        let (_, app, _) = started();
        let mut harness = screen(app, [1024.0, 700.0]);
        harness.run_steps(3);
        harness.state_mut().open_wizard();
        harness.state_mut().wizard_choose_polymaker();
        harness.run_steps(6);
        assert!(harness.query_by_label("Step 3 of 4").is_some());
        let heading = harness.get_by_label("Have").rect();
        let finish = harness.get_by_label_contains("to my library").rect();
        assert!(finish.bottom() <= 700.0, "the button that ends the guide is on the screen: {finish:?}");
        let first = harness.get_all_by_label_contains("I have Panchroma").map(|n| n.rect()).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        assert!(first.top() >= heading.bottom(), "the first row is under the headings");
        let last = harness.state().wizard_entries().last().unwrap().filament.label();
        assert!(harness.query_by_label(&format!("I have {last}")).is_none(), "a long list is not all drawn at once");
        for _ in 0..40 {
            harness.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Page, delta: vec2(0.0, -1.0), modifiers: egui::Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown });
            harness.hover_at(first.center());
            harness.step();
        }
        harness.run_steps(3);
        let shown = harness.get_by_label(&format!("I have {last}")).rect();
        assert!(shown.top() >= heading.bottom() && shown.bottom() <= finish.top(), "scrolled to the last row, under the headings: {shown:?}");
        assert_eq!(harness.get_by_label("Have").rect(), heading, "the headings have not moved");
        assert_eq!(harness.get_by_label_contains("to my library").rect(), finish, "nor has the button");
    }

    #[test]
    fn each_step_says_where_it_stands_and_the_guide_shrinks_to_a_shorter_step() {
        let (_, app, _) = started();
        let mut harness = screen(app, [1024.0, 700.0]);
        harness.run_steps(3);
        harness.state_mut().open_wizard();
        harness.state_mut().wizard_go(Step::Printer);
        harness.run_steps(4);
        assert!(harness.query_by_label("Step 1 of 4").is_some());
        assert!(harness.query_by_label("Next").is_some());
        harness.state_mut().wizard_go(Step::Source);
        harness.run_steps(4);
        assert!(harness.query_by_label("Step 2 of 4").is_some());
        let short = harness.get_by_label("Back").rect();
        harness.state_mut().wizard_choose_polymaker();
        harness.run_steps(4);
        let tall = harness.get_by_label("Back").rect();
        assert!(tall.top() > short.top() + 40.0, "the list makes the guide taller: {short:?}, {tall:?}");
        harness.get_by_label("Back").click();
        harness.run_steps(6);
        assert_eq!(harness.state().wizard_step(), Step::Source);
        let again = harness.get_by_label("Back").rect();
        assert!((again.top() - short.top()).abs() < 1.0, "and shorter again without it: {short:?}, {again:?}");
    }
}
