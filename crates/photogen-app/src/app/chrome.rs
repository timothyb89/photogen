//! The screen's chrome: the toolbar along the top, the status bar along
//! the bottom and the window that reports an export.

use super::filaments::NextStep;
use super::*;
use crate::library::Target as LibraryTarget;
use crate::ui::{self, Kind, Section, theme};

/// What the Open button does.
const OPEN_HELP: &str = "Open a photo to plan a print of it, or a 3MF exported from here to continue working on it. \
                         You can also drop either on the window.";

/// What the Export button does.
const EXPORT_HELP: &str = "Write the 3MF for the slicer, with a preview and a description beside it. \
                           The 3MF opens here again to continue working on the print.";

/// Why Export cannot be pressed yet.
const EXPORT_WAITS: &str = "Wait until the current settings are planned.";

/// What the box that frames an exported print does.
const FRAME_HELP: &str = "Surround the print with a dark outline, a light band and a swatch of each tool. \
                          photogen can then find a photo of the print, check its lighting and compare it with the preview.";

/// What the box that keeps the photo in an exported file does.
const PICTURES_HELP: &str = "Keep the photo, its depth map and its shading map in the 3MF, so that it opens here again by itself. \
                             Untick for a smaller file to share. It names them instead, and opens once the photo is beside it.";

/// Why a print lit from behind has no frame, for the disabled frame box.
const OWN_FRAME_WHEN_REAR_LIT: &str = "Off for a rear-lit print, which has its own dark frame for the holder's slots to cover.";
/// Why a cutout has no frame, for the disabled frame box.
const NO_FRAME_FOR_CUTOUT: &str = "Off for a cutout, where the frame would be a loose ring around a loose piece.";

/// The next step once a plan of the current settings is shown.
const EXPORT_NEXT: &str = "Next: Export…";

/// What the toolbar and the status bar keep of their own. Nothing yet: the
/// export's options are the app's (`framed`, `leave_out_pictures`), since
/// the export reads them. A field added here is remembered between runs
/// unless marked `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {}

/// What the left of the status bar says of the plan.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PlanState {
    /// A plan is being stopped: at the user's word when `held`, otherwise
    /// because the settings it was made from have changed.
    Stopping { held: bool },
    /// A plan runs; the words say how far it has got.
    Planning(String),
    /// Nothing can be planned until the user does what the words say, and
    /// the step a button in the bar takes, if the toolbar has none for it.
    Next(String, Option<NextStep>),
    /// Nothing can be planned, for this reason, said as a note or an error.
    Cannot(Kind, String),
    /// The plan of the current settings failed.
    Failed(String),
    /// The user stopped planning; nothing is planned until a setting changes.
    Held,
    /// The settings are changing; a plan starts once they settle.
    Settling,
    /// The plan of the current settings is shown, made in `seconds`;
    /// `exported` once its file has been written.
    Planned { seconds: f64, exported: bool },
}

impl PlanState {
    /// What the status bar gives as the next step, if there is one.
    pub(super) fn next(&self) -> Option<&str> {
        match self {
            Self::Next(words, _) => Some(words),
            Self::Planned { exported: false, .. } => Some(EXPORT_NEXT),
            _ => None,
        }
    }
}

impl App {
    /// The state of the plan, as the left of the status bar says it.
    pub(super) fn plan_state(&mut self) -> PlanState {
        let reason = self.job_inputs().err();
        if self.schedule.stopping() {
            PlanState::Stopping { held: self.schedule.held() }
        } else if self.schedule.running() {
            PlanState::Planning(self.planning_words())
        } else if let Some(reason) = reason {
            self.cannot_plan(reason)
        } else if let Some(error) = &self.plan_error {
            PlanState::Failed(error.clone())
        } else if self.schedule.held() {
            PlanState::Held
        } else if let Some(shown) = self.shown.as_ref().filter(|_| !self.schedule.stale()) {
            PlanState::Planned { seconds: shown.outcome.seconds, exported: matches!(self.exported, Some(Ok(_))) }
        } else {
            PlanState::Settling
        }
    }

    /// Why nothing can be planned, given `reason` from the inputs: a next
    /// step where the user has one to take, otherwise the reason itself.
    fn cannot_plan(&self, reason: String) -> PlanState {
        if self.image.is_none() {
            return PlanState::Next("Next: open a photo with Open…, or drop one on the window.".into(), None);
        }
        if self.library.is_none() {
            if self.library_error.is_some() {
                return PlanState::Cannot(Kind::Error, reason);
            }
            if self.no_library {
                let guide = matches!(self.library_target(), LibraryTarget::Start { .. });
                return PlanState::Next("Next: choose your filaments, or add your own on the left.".into(), guide.then_some(NextStep::SetUp));
            }
            return PlanState::Cannot(Kind::Note, reason);
        }
        if self.choice.chosen.is_empty() {
            let words = format!("Next: tick up to {} filaments on the left.", self.settings.printer.filaments);
            return PlanState::Next(words, Some(NextStep::Suggest));
        }
        PlanState::Cannot(Kind::Error, reason)
    }

    /// The status bar: the plan's state at the left, the print's headline
    /// after it, and the latest message at the right. Each has its own
    /// place, and text too long for it is shortened, whole on hover.
    pub(super) fn status(&mut self, ui: &mut Ui) {
        let state = self.plan_state();
        let bar = ui.available_rect_before_wrap();
        let bar = Rect::from_min_size(bar.min, vec2(bar.width(), theme::ROW));
        let gap = 2.0 * theme::PAD;

        let headline = match &state {
            PlanState::Planned { .. } => self.shown.as_ref().map(|shown| headline_said(&shown.outcome.summary.report)),
            _ => None,
        };
        let messages = self.said();
        let width = |text: &str, font: egui::FontId| ui.painter().layout_no_wrap(text.to_string(), font, theme::color::TEXT).size().x;
        let head_width = headline.as_ref().map_or(0.0, |(text, ..)| width(text, egui::TextStyle::Body.resolve(ui.style())));
        let message_width = messages.first().map_or(0.0, |(_, text)| MARK + ui.spacing().item_spacing.x + width(text, theme::small_font()) + 1.0);

        // The plan's state starts at the left and the headline 30% of the
        // way across, whatever either says; the message keeps what room
        // the headline leaves, and at least some of it.
        let (left, middle, right) = if headline.is_some() {
            let left = (bar.width() * 0.3).round();
            let room = bar.width() - left - gap;
            let right = message_width.min((room - head_width - gap).max(room * 0.35));
            let middle = room - right - if right > 0.0 { gap } else { 0.0 };
            (left, middle, right)
        } else {
            let right = message_width.min(bar.width() * 0.45);
            (bar.width() - right - if right > 0.0 { gap } else { 0.0 }, 0.0, right)
        };
        let at = |x: f32, w: f32| Rect::from_min_size(bar.min + vec2(x, 0.0), vec2(w.max(0.0), bar.height()));
        let place = |ui: &mut Ui, rect: Rect| ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));

        let mut left_ui = place(ui, at(0.0, left));
        self.plan_said(&mut left_ui, &state);

        if let Some((text, hover, warn)) = headline {
            let mut middle_ui = place(ui, at(left + gap, middle));
            let ink = if warn { theme::color::WARN } else { theme::color::TEXT };
            let label = egui::Label::new(RichText::new(&text).color(ink)).truncate().show_tooltip_when_elided(false);
            middle_ui.add(label).on_hover_text(hover);
        }

        if let Some((kind, text)) = messages.first() {
            let rect = at(bar.width() - right, right);
            let mut right_ui = place(ui, rect);
            let latest = egui::Label::new(RichText::new(text).font(theme::small_font()).color(ink(*kind)));
            notice_mark(&mut right_ui, *kind);
            right_ui.add(latest.truncate().selectable(false).show_tooltip_when_elided(false));
            // Hovering shows every message kept, newest first.
            let earlier = ui.interact(rect, ui.scope_id().with("messages"), Sense::hover());
            earlier.on_hover_ui(|ui| {
                for (kind, text) in &messages {
                    ui::notice(ui, *kind, text);
                }
            });
        }
        ui.advance_cursor_after_rect(bar);
    }

    /// What the status bar has to say beside the plan, newest first: the
    /// host's note on how it plans, then the messages from loading files.
    fn said(&self) -> Vec<(Kind, String)> {
        let kept = self.messages.iter().rev().map(|(error, text)| (if *error { Kind::Error } else { Kind::Note }, text.clone()));
        let mut said: Vec<_> = kept.collect();
        if let Some(note) = self.host.planning_note() {
            said.insert(0, (Kind::Warning, note));
        }
        said
    }

    /// The left of the status bar: the plan's state, and the next step
    /// with the button that takes it.
    fn plan_said(&mut self, ui: &mut Ui, state: &PlanState) {
        match state {
            PlanState::Stopping { held } => {
                ui.spinner();
                ui.label(if *held { "Stopping…" } else { "Stopping the plan of earlier settings…" });
            }
            PlanState::Planning(words) => {
                if ui.button("Stop").on_hover_text("Stop planning. Change any setting to plan again.").clicked() {
                    self.stop_planning();
                }
                ui.spinner();
                ui.add(egui::Label::new(words.as_str()).truncate());
            }
            PlanState::Next(words, step) => {
                if let Some(step) = step {
                    let (name, help) = match step {
                        NextStep::SetUp => ("Choose filaments…", "Make your library from HueForge's or Polymaker's list of filaments."),
                        NextStep::Suggest => ("Suggest…", "Rank sets of your filaments by how closely they print this photo."),
                        NextStep::OpenImage => ("Open…", OPEN_HELP),
                    };
                    let take = ui.add_enabled(self.saving.is_none(), egui::Button::new(name)).on_hover_text(help);
                    if take.clicked() {
                        match step {
                            NextStep::SetUp => self.open_wizard(),
                            NextStep::Suggest => self.open_suggestions(),
                            NextStep::OpenImage => self.host.pick(FileKind::Image),
                        }
                    }
                }
                notice_line(ui, Kind::Next, words);
            }
            PlanState::Cannot(kind, reason) => {
                notice_line(ui, *kind, reason);
            }
            PlanState::Failed(error) => {
                notice_line(ui, Kind::Error, &format!("Cannot plan this print: {error}"));
            }
            PlanState::Held => {
                ui.add(egui::Label::new("Stopped. Change any setting to plan again.").truncate());
            }
            PlanState::Settling => {
                ui.add(egui::Label::new("Waiting for the settings to settle…").truncate());
            }
            PlanState::Planned { seconds, .. } => {
                ui.label(format!("Planned in {seconds:.1} s"));
                if let Some(next) = state.next() {
                    ui.add_space(theme::PAD);
                    notice_line(ui, Kind::Next, next).on_hover_text("Write the 3MF for the slicer with Export… at the top left.");
                }
            }
        }
    }

    /// The toolbar along the top, commands only: opening, exporting with
    /// its options in a menu beside it, the crop tool, and at the right
    /// the printer and the dock's two views.
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let open = ui.button("Open…").on_hover_text(OPEN_HELP).accessible_name("Open an image or a print");
            if open.clicked() {
                self.host.pick(FileKind::Image);
            }
            ui.separator();
            let ready = self.planned_and_current();
            let export = if ready { ui::button::primary("Export…") } else { egui::Button::new("Export…") };
            let export = ui.add_enabled(ready, export).on_hover_text(EXPORT_HELP).on_disabled_hover_text(EXPORT_WAITS);
            if export.clicked() {
                self.export(None);
            }
            self.export_menu(ui);
            ui.separator();
            let crop = ui
                .add_enabled_ui(self.image.is_some(), |ui| ui::button::tool(ui, self.cropping, "Crop"))
                .inner
                .on_hover_text("Drag a rectangle over the photo to choose the part to print.");
            if crop.clicked() {
                self.set_cropping(!self.cropping);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.dock_buttons(ui);
                ui.separator();
                self.printer_button(ui);
            });
        });
    }

    /// The menu beside Export: what the 3MF holds, and the last export's
    /// report. An option that does not apply to this print is greyed, with
    /// the reason on hover.
    fn export_menu(&mut self, ui: &mut Ui) {
        let button = ui::button::icon(ui, ui::icon::Icon::Menu, "Export options");
        let menu = egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        menu.show(|ui| {
            let rear_lit = self.settings.mode == Mode::RearLit;
            let cutout = self.is_cutout() && !rear_lit;
            let applies = !cutout && !rear_lit;
            let mut framed = self.framed && applies;
            ui.add_enabled(applies, egui::Checkbox::new(&mut framed, "Frame for photographing"))
                .on_hover_text(FRAME_HELP)
                .on_disabled_hover_text(if rear_lit { OWN_FRAME_WHEN_REAR_LIT } else { NO_FRAME_FOR_CUTOUT });
            if applies {
                self.framed = framed;
            }
            let mut pictures = !self.leave_out_pictures;
            ui.checkbox(&mut pictures, "Keep the photo in the file").on_hover_text(PICTURES_HELP);
            self.leave_out_pictures = !pictures;
            ui.separator();
            let last = ui
                .add_enabled(self.exported.is_some(), egui::Button::new("Show the last export…"))
                .on_hover_text("Show what the last export wrote and how to slice it.")
                .on_disabled_hover_text("Nothing is exported from the current settings yet.");
            if last.clicked() {
                self.export_window = true;
                ui.close();
            }
        });
    }

    /// What the last export wrote and how to slice it, in a window of its
    /// own: the file and its size, the slicer's settings, the filaments to
    /// load (or the sheet of changes, for a print that pauses), the files
    /// written beside it and what the 3MF keeps.
    pub(super) fn export_report(&mut self, ctx: &egui::Context) {
        let mut open = self.export_window;
        let mut close = false;
        let holder = self.settings.printer.holder();
        let window = ui::window::place(ui::window::window("Export", Some(&mut open)), ctx, 520.0);
        window.show(ctx, |ui| {
            match &self.exported {
                Some(Ok(e)) => exported_report(ui, e, holder),
                Some(Err(e)) => {
                    ui::notice(ui, Kind::Error, &format!("Export failed: {e}"));
                }
                None => {}
            }
            let path = match &self.exported {
                Some(Ok(e)) => Some(e.report.path.display().to_string()),
                _ => None,
            };
            ui::window::footer(ui, |ui| {
                if ui.add(ui::button::primary("Close")).clicked() {
                    close = true;
                }
                if let Some(path) = path
                    && ui.button("Copy path").on_hover_text("Copy the 3MF's full path, to open it in the slicer.").clicked()
                {
                    ui.ctx().copy_text(path);
                }
            });
        });
        self.export_window = open && !close;
    }
}

/// The body of the export's window for an export that was written.
fn exported_report(ui: &mut Ui, e: &Exported, holder: &str) {
    let [w, h, t] = e.report.size_mm;
    let name = file_name(&e.report.path);
    let wrote = format!("Wrote {name}: {w:.0} x {h:.0} x {t:.2} mm, {:.1} MB", e.report.megabytes);
    ui::notice(ui, Kind::Done, &wrote).on_hover_text(e.report.path.display().to_string());
    ui.add_space(theme::PAD);

    Section::new("export slicer", "Slice with").show(ui, |ui| {
        ui::prop::row(ui, "Layer height", "", |ui| ui.label(format!("{} mm", e.slicing.layer_height_mm)));
        ui::prop::row(ui, "First layer", "", |ui| ui.label(format!("{} mm", e.slicing.first_layer_mm)));
        ui::prop::row(ui, "Infill", "", |ui| ui.label("100%"));
    });

    match &e.report.sheet {
        // A print that pauses is loaded as its sheet says, not in the
        // order the filaments were given.
        Some((text, path)) => {
            Section::new("export sheet", "Filament changes").show(ui, |ui| {
                let words = format!("It pauses for filaments to be changed. Follow this sheet, also written to {}.", file_name(path));
                ui::notice(ui, Kind::Next, &words).on_hover_text(path.display().to_string());
                let copy = ui.button("Copy").on_hover_text("Copy the sheet as text.").accessible_name("Copy the filament changes");
                if copy.clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                let most = (ui.ctx().content_rect().height() * 0.35).min(360.0);
                egui::ScrollArea::vertical().id_salt("sheet").max_height(most).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
                });
            });
        }
        None => {
            Section::new("export load", "Load").show(ui, |ui| {
                ui::table::table(ui, "export filaments")
                    .vscroll(false)
                    .column(ui::table::Column::auto().at_least(theme::LABEL))
                    .column(ui::table::Column::remainder().clip(true))
                    .header(ui::table::HEADING, |mut row| {
                        row.col(|ui| ui::table::heading(ui, "Slicer filament"));
                        row.col(|ui| ui::table::heading(ui, &format!("Filament, by {holder}")));
                    })
                    .body(|mut body| {
                        for (i, label) in e.slicing.labels.iter().enumerate() {
                            body.row(ui::table::ROW, |mut row| {
                                row.col(|ui| {
                                    ui.label(format!("{}", i + 1));
                                });
                                row.col(|ui| {
                                    ui.add(egui::Label::new(label.as_str()).truncate());
                                });
                            });
                        }
                    });
            });
        }
    }

    Section::new("export beside", "Beside it").show(ui, |ui| match (&e.report.preview, &e.report.description) {
        (Some(preview), description) => {
            let whole = preview.display().to_string();
            let help = if description.is_some() { "How the print should look from above." } else { "How the print should look." };
            ui::file::row(ui, "Preview", help, Some(&file_name(preview)), Some(&whole), "none", |_| {});
            if let Some(description) = description {
                let whole = description.display().to_string();
                let help = "What was planned, which the 3MF holds too.";
                ui::file::row(ui, "Description", help, Some(&file_name(description)), Some(&whole), "none", |_| {});
                ui::notice(ui, Kind::Note, "Compare a photo of the print with either, to check it.");
            }
        }
        (None, _) => {
            ui::notice(ui, Kind::Note, "Only the 3MF is written here. It holds what was planned, to compare a photo of the print with.");
        }
    });

    if e.report.project {
        Section::new("export kept", "The 3MF keeps").show(ui, |ui| {
            if e.slicing.left_out.is_empty() {
                ui::notice(ui, Kind::Note, "The photo, its maps, the levels, the filaments with their values as they are now and every setting.");
                ui::notice(ui, Kind::Note, "Open it here again to continue this print or to see what it was made from.");
                ui::notice(ui, Kind::Note, "Anyone given the file is given the photo with it.");
            } else {
                ui::notice(ui, Kind::Note, "Every setting, the filaments with their values as they are now, the masks and the levels.");
                let named = format!(
                    "It names {} but does not hold them. Keep those files to continue the print. Opened here again, the 3MF finds them beside it or asks for the photo.",
                    e.slicing.left_out.join(", ")
                );
                ui::notice(ui, Kind::Note, &named);
            }
        });
    }
}

/// A file's name without its folder, as the window shows it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// The print's headline as the status bar shows it, what hovering over it
/// says, and whether it warns (no loading of the filaments prints it).
fn headline_said(report: &Report) -> (String, String, bool) {
    // The numbers worth seeing without opening the statistics.
    let mut hover = format!("{}\n\nThe print's size, its color error against the photo and its tool changes.", report.headline);
    if let Some(changes) = &report.changes {
        hover = format!("{hover}\n{changes}");
    }
    // Where it pauses for filaments to be changed, when and what.
    for line in report.pauses.iter().chain(&report.no_loading) {
        hover = format!("{hover}\n{line}");
    }
    (report.headline.clone(), hover, report.no_loading.is_some())
}

/// The width of the mark `ui::notice` draws before its text.
const MARK: f32 = 8.0;

/// A notice on one line, as the status bar needs: the mark of `kind` and
/// `text`, shortened to the room there is, whole on hover.
fn notice_line(ui: &mut Ui, kind: Kind, text: &str) -> egui::Response {
    notice_mark(ui, kind);
    ui.add(egui::Label::new(RichText::new(text).font(theme::small_font()).color(ink(kind))).truncate().selectable(false))
}

/// The mark of a notice of `kind`, centred on the row as the text beside
/// it is. It is `ui::notice`'s own, drawn with no text beside it.
fn notice_mark(ui: &mut Ui, kind: Kind) {
    let (rect, _) = ui.allocate_exact_size(vec2(MARK, theme::ROW), Sense::hover());
    let height = theme::SMALL + 6.0;
    let mark = Rect::from_min_size(pos2(rect.left(), rect.center().y - height / 2.0), vec2(MARK * 3.0, height));
    let mut mark_ui = ui.new_child(egui::UiBuilder::new().max_rect(mark).layout(egui::Layout::left_to_right(egui::Align::Min)));
    ui::notice(&mut mark_ui, kind, "");
}

/// The color of a notice's text, as `ui::notice` gives it.
fn ink(kind: Kind) -> Color32 {
    match kind {
        Kind::Next | Kind::Done => theme::color::TEXT,
        other => other.color(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answer, frame, planned, started};
    use super::*;

    fn exported(path: &str) -> Event {
        let report = ExportReport {
            path: path.into(),
            size_mm: [16.0, 12.0, 1.4],
            megabytes: 0.2,
            preview: Some("out/frog.preview.png".into()),
            description: Some("out/frog.print.json".into()),
            project: true,
            sheet: None,
        };
        Event::Exported(Ok(report))
    }

    #[test]
    fn the_status_bar_says_the_next_step_until_the_plan_is_exported() {
        let (ctx, mut app, calls) = started();

        frame(&ctx, &mut app, 0.0);

        // No image: open one.
        let image = app.image.take();
        let state = app.plan_state();
        assert_eq!(state.next(), Some("Next: open a photo with Open…, or drop one on the window."));
        assert!(matches!(state, PlanState::Next(_, None)), "the toolbar's Open… takes this step");
        app.image = image;

        // No filaments chosen: choose them, or let Suggest… do it.
        let choice = std::mem::take(&mut app.choice);
        let state = app.plan_state();
        let words = format!("Next: tick up to {} filaments on the left.", app.settings.printer.filaments);
        assert_eq!(state.next(), Some(words.as_str()));
        assert!(matches!(state, PlanState::Next(_, Some(NextStep::Suggest))));
        app.choice = choice;

        // Planning is no step of the user's.
        frame(&ctx, &mut app, 0.5);
        frame(&ctx, &mut app, 1.0);
        assert!(matches!(app.plan_state(), PlanState::Planning(_)));
        assert_eq!(app.plan_state().next(), None);

        // Planned and not yet exported: export it.
        let job = calls.borrow().jobs.last().unwrap().clone();
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 1.1);
        let state = app.plan_state();
        assert!(matches!(state, PlanState::Planned { exported: false, .. }), "{state:?}");
        assert_eq!(state.next(), Some("Next: Export…"));

        // Exported: nothing more to do, and the report is drawn.
        app.export(Some("out/frog.3mf".into()));
        answer(&calls, exported("out/frog.3mf"));
        frame(&ctx, &mut app, 1.2);
        assert!(app.export_window);
        assert!(matches!(app.plan_state(), PlanState::Planned { exported: true, .. }));
        assert_eq!(app.plan_state().next(), None);

        // A change makes a new plan, which is not exported yet.
        app.settings_mut().dither = 0.5;
        frame(&ctx, &mut app, 1.3);
        assert_eq!(app.plan_state(), PlanState::Settling);
        frame(&ctx, &mut app, 2.0);
        let job = calls.borrow().jobs.last().unwrap().clone();
        answer(&calls, planned(&job));
        frame(&ctx, &mut app, 2.1);
        assert_eq!(app.plan_state().next(), Some("Next: Export…"));
    }

    #[test]
    fn a_library_that_cannot_be_read_and_a_failed_plan_are_errors_not_steps() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs.last().unwrap().clone();
        answer(&calls, Event::Planned { ticket: job.ticket, result: Err("too tall".into()) });
        frame(&ctx, &mut app, 1.1);
        assert_eq!(app.plan_state(), PlanState::Failed("too tall".into()));
        assert_eq!(app.plan_state().next(), None);

        answer(&calls, Event::LibraryFailed("reading calibration: not json".into()));
        frame(&ctx, &mut app, 1.2);
        assert_eq!(app.plan_state(), PlanState::Cannot(Kind::Error, "Reading calibration: not json".into()));
    }

    #[test]
    fn the_status_bar_keeps_the_earlier_messages_newest_first() {
        let (ctx, mut app, calls) = started();
        answer(&calls, Event::Note("Read frog-depth.png".into()));
        answer(&calls, Event::Failed("frog-mask.png: not an image".into()));
        frame(&ctx, &mut app, 0.0);
        let said = app.said();
        assert_eq!(said[0], (Kind::Error, "frog-mask.png: not an image".to_string()));
        assert_eq!(said[1], (Kind::Note, "Read frog-depth.png".to_string()));
    }
}
