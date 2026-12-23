//! The printer: chosen from the templates or described, in a window the
//! toolbar opens at any time and in the set-up guide's first step. It is
//! part of the settings, so a saved settings file plans the same print
//! elsewhere and the next run starts with it.

use photogen_core::printer::{Kind, MEASURED_AT, MOST_FILAMENTS, NOZZLES_MM, TEMPLATES};

use super::*;
use crate::ui::{self, NumberField, theme};

/// What the template list shows for a printer that is none of them.
const YOUR_OWN: &str = "Your own";

impl App {
    /// The printer plans are made for.
    pub fn printer(&self) -> &Printer {
        &self.settings.printer
    }

    /// Plans for `printer` from now on; one that is none of the templates
    /// is kept as the user's own, to go back to after trying a template.
    pub fn set_printer(&mut self, printer: Printer) {
        if printer.template().is_none() {
            self.own_printer = Some(printer.clone());
        }
        // Suggested sets follow the filaments the printer holds.
        if printer.filaments != self.settings.printer.filaments {
            self.suggesting.ask.set_size = printer.filaments;
        }
        self.settings.set_printer(printer);
    }

    /// The printer the user last described, when it is none of the templates.
    pub fn own_printer(&self) -> Option<&Printer> {
        self.own_printer.as_ref()
    }

    /// Opens or closes the printer's window.
    pub fn set_printer_window(&mut self, open: bool) {
        self.printer_window = open;
    }

    /// The toolbar's button, naming the printer, that opens its window.
    pub(super) fn printer_button(&mut self, ui: &mut Ui) {
        let printer = &self.settings.printer;
        let words = format!("Printer: {}", printer.name);
        ui.toggle_value(&mut self.printer_window, words)
            .on_hover_text(format!("Plan for the {}. Click to choose another printer or describe yours.", summary(printer)));
    }

    /// The printer's window.
    pub(super) fn printer_window(&mut self, ctx: &egui::Context) {
        if !self.printer_window {
            return;
        }
        let (mut open, mut done) = (true, false);
        let window = ui::window::place(ui::window::window("Printer", Some(&mut open)), ctx, WIDTH).id(egui::Id::unique("printer window"));
        window.show(ctx, |ui| {
            ui::window::lead(ui, LEAD);
            self.printer_editor(ui);
            foot(ui, |ui| {
                done = ui.add(ui::button::primary("Done")).on_hover_text("Close this window. Changes are already in use.").clicked();
            });
        });
        if !open || done {
            self.printer_window = false;
        }
    }

    /// The template to start from and each of the printer's numbers, with
    /// what they mean for a plan; shared by the window and the guide.
    pub(super) fn printer_editor(&mut self, ui: &mut Ui) {
        let mut printer = self.settings.printer.clone();
        let own = self.own_printer.clone();
        ui::prop::row(ui, "Start from", START_HELP, |ui| {
            let shown = match printer.template() {
                Some(t) => t.printer.name.to_string(),
                None => format!("{YOUR_OWN}: {}", printer.name),
            };
            egui::ComboBox::from_id_salt("printer template")
                .selected_text(shown)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for t in &TEMPLATES {
                        let on = printer == t.printer;
                        if ui.selectable_label(on, t.printer.name.as_ref()).on_hover_text(summary(&t.printer)).clicked() {
                            printer = t.printer.clone();
                        }
                    }
                    if let Some(own) = &own {
                        let on = printer == *own;
                        let words = format!("{YOUR_OWN}: {}", own.name);
                        if ui.selectable_label(on, words).on_hover_text(summary(own)).clicked() {
                            printer = own.clone();
                        }
                    }
                })
                .response
                .accessible_name("Printer to start from");
        });

        ui::prop::row(ui, "Name", "", |ui| {
            let mut name = printer.name.to_string();
            let edit = egui::TextEdit::singleline(&mut name).desired_width(ui.available_width());
            if ui.add(edit).accessible_name("The printer's name").changed() {
                printer.name = name.into();
            }
        });

        let kinds = [(Kind::Toolchanger, "Toolchanger", TOOLCHANGER_HELP), (Kind::FedNozzle, "One nozzle", FED_HELP)];
        ui::prop::choice(ui, "Changes filament", KIND_HELP, &mut printer.kind, &kinds);

        ui::prop::row(ui, "Filaments held", HELD_HELP, |ui| {
            ui.add(NumberField::new(&mut printer.filaments, 1..=MOST_FILAMENTS)).accessible_name("Filaments the printer holds without a manual swap")
        });

        ui::prop::row(ui, "Bed", BED_HELP, |ui| {
            let by = ui.painter().layout_no_wrap("x".into(), egui::TextStyle::Body.resolve(ui.style()), theme::color::WEAK).size().x;
            let each = ((ui.available_width() - by - 2.0 * ui.spacing().item_spacing.x) / 2.0).max(40.0);
            let [width, depth] = &mut printer.bed_mm;
            fn field(value: &mut f64, each: f32) -> NumberField<'_> {
                NumberField::new(value, 20.0..=1000.0).suffix(" mm").decimals(0).width(each)
            }
            ui.add(field(width, each)).accessible_name("Bed width in mm");
            ui.label(RichText::new("x").color(theme::color::WEAK));
            ui.add(field(depth, each)).accessible_name("Bed depth in mm");
        });

        ui::prop::row(ui, "Nozzle", NOZZLE_HELP, |ui| {
            let names = NOZZLES_MM.map(|size| format!("{size}"));
            let sizes: Vec<_> = NOZZLES_MM.iter().zip(&names).map(|(&size, name)| (size, name.as_str(), "")).collect();
            ui::segmented::segmented_compact(ui, &mut printer.nozzle_mm, &sizes);
            let field = NumberField::new(&mut printer.nozzle_mm, 0.1..=2.0).suffix(" mm").fixed_decimals(2);
            ui.add(field).accessible_name("Nozzle diameter in mm");
        });

        if printer != self.settings.printer {
            self.set_printer(printer);
        }
        let printer = &self.settings.printer;
        ui.add_space(theme::PAD / 2.0);
        if let Some(t) = printer.template() {
            let words = format!("The numbers are {}'s published specification, with the nozzle it ships with.", maker(&t.printer));
            ui::notice(ui, ui::Kind::Note, &words).on_hover_text(format!("From {}", t.source));
        }
        // Every measurement was printed at one nozzle: another one plans
        // from the model alone.
        let kind = if printer.nozzle_mm != 0.4 { ui::Kind::Warning } else { ui::Kind::Note };
        ui::notice(ui, kind, &format!("{MEASURED_AT}. Plans at another nozzle or layer height are the model's predictions, untested by a print."));
        if let Some(note) = printer.changes_note() {
            ui::notice(ui, ui::Kind::Note, &format!("{note}."));
        }
    }
}

/// The foot of a window, as [`ui::window::footer`] draws it, kept to the
/// height of its buttons: given all the height left, a window that
/// fits what it holds would keep the height of whatever it last held.
pub(super) fn foot(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let height = 14.0 + theme::ROW;
    ui.allocate_ui(vec2(ui.available_width(), height), |ui| ui::window::footer(ui, add));
}

/// How wide the printer's window opens.
const WIDTH: f32 = 460.0;

/// What the printer's window is for.
const LEAD: &str = "Plans use as many filaments as the printer holds without a manual swap, and are sized for its bed and nozzle. \
    Start from a printer like yours and change what differs.";

const START_HELP: &str = "Fill in a printer as its maker specifies it, or the one you described before.";
const KIND_HELP: &str = "Choose how the printer goes from one filament to the next. It decides what each change costs.";
const TOOLCHANGER_HELP: &str = "Each filament has its own toolhead, as on the Snapmaker U1 or the Prusa XL.";
const FED_HELP: &str = "One nozzle is fed by a filament changer, such as an AMS. Each change pulls one filament back and purges the nozzle with the next.";
const HELD_HELP: &str = "Set how many filaments the printer holds without a manual swap. That is one per toolhead, or the slots of its filament changers.";
const BED_HELP: &str = "Set the printable area, width by depth. A print larger than this is not planned.";
const NOZZLE_HELP: &str = "Set the nozzle's diameter. It is the narrowest line printed, and a printed pixel's size unless Pixel size is set.";

/// A printer's numbers in a line.
pub(super) fn summary(printer: &Printer) -> String {
    let holds = match printer.kind {
        Kind::Toolchanger => format!("{} toolheads", printer.filaments),
        Kind::FedNozzle => format!("{} filaments through one nozzle", printer.filaments),
    };
    format!(
        "{}: {holds}, a {:.0} x {:.0} mm bed, a {} mm nozzle",
        printer.name, printer.bed_mm[0], printer.bed_mm[1], printer.nozzle_mm
    )
}

/// The maker named at the start of a template's name.
fn maker(printer: &Printer) -> &str {
    let name = printer.name.as_ref();
    ["Snapmaker", "Bambu Lab", "Prusa"].into_iter().find(|m| name.starts_with(m)).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::super::tests::started;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_printers_window_changes_how_it_feeds_and_its_nozzle_and_done_closes_it() {
        let (_, app, _) = started();
        let mut harness = Harness::builder().with_size(vec2(1024.0, 700.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(3);
        harness.state_mut().set_printer_window(true);
        harness.run_steps(3);
        assert_eq!(harness.state().printer().kind, Kind::Toolchanger);
        harness.get_by_label("One nozzle").click();
        harness.run_steps(2);
        harness.get_by_label("0.6").click();
        harness.run_steps(2);
        let printer = harness.state().printer().clone();
        assert_eq!((printer.kind, printer.nozzle_mm), (Kind::FedNozzle, 0.6));
        assert!(harness.query_by_label_contains("feeds one nozzle").is_some(), "a fed nozzle says what its changes cost");
        assert!(harness.get_by_label("Done").rect().bottom() <= 700.0);
        harness.get_by_label("Done").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("Start from").is_none(), "closed");
    }
}
