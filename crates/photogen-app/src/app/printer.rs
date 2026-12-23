//! The printer: chosen from the templates or described, in a window the
//! toolbar opens at any time and in the set-up guide's first step. It is
//! part of the settings, so a saved settings file plans the same print
//! elsewhere and the next run starts with it.

use photogen_core::printer::{Kind, MEASURED_AT, MOST_FILAMENTS, NOZZLES_MM, TEMPLATES};

use super::*;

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
        let mut open = true;
        egui::Window::new("Printer")
            .id(egui::Id::unique("printer window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .pivot(egui::Align2::RIGHT_TOP)
            .default_pos(ctx.content_rect().right_top() + vec2(-20.0, 40.0))
            .show(ctx, |ui| {
                self.printer_editor(ui);
                ui.add_space(4.0);
                if ui.button("Close").clicked() {
                    self.printer_window = false;
                }
            });
        if !open {
            self.printer_window = false;
        }
    }

    /// The template to start from and each of the printer's numbers, with
    /// what they mean for a plan; shared by the window and the guide.
    pub(super) fn printer_editor(&mut self, ui: &mut Ui) {
        let mut printer = self.settings.printer.clone();
        let own = self.own_printer.clone();
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
        };
        egui::Grid::new("printer").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Printer").on_hover_text("A printer to start from, as its maker specifies it, or yours as you describe it");
            let shown = match printer.template() {
                Some(t) => t.printer.name.to_string(),
                None => format!("{YOUR_OWN}: {}", printer.name),
            };
            egui::ComboBox::from_id_salt("printer template")
                .selected_text(shown)
                .width(300.0)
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
            ui.end_row();

            ui.label("Name");
            let mut name = printer.name.to_string();
            if ui.add(egui::TextEdit::singleline(&mut name).desired_width(300.0)).accessible_name("The printer's name").changed() {
                printer.name = name.into();
            }
            ui.end_row();

            ui.label("Changes filament").on_hover_text("How the printer goes from one filament to the next");
            ui.vertical(|ui| {
                ui.radio_value(&mut printer.kind, Kind::Toolchanger, "With a toolhead for each filament")
                    .on_hover_text("A toolchanger, such as the Snapmaker U1 or the Prusa XL: each filament has its own nozzle");
                ui.radio_value(&mut printer.kind, Kind::FedNozzle, "Through one nozzle, fed by a filament changer")
                    .on_hover_text("An AMS and the like: one filament is pulled back and the nozzle purged with the next");
            });
            ui.end_row();

            ui.label("Filaments held").on_hover_text("How many filaments it holds without a manual swap: one a toolhead, or the slots of its filament changers");
            ui.add(egui::DragValue::new(&mut printer.filaments).range(1..=MOST_FILAMENTS))
                .accessible_name("Filaments the printer holds without a manual swap");
            ui.end_row();

            ui.label("Bed").on_hover_text("The printable area, width by depth, in mm: the largest print");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut printer.bed_mm[0]).range(20.0..=1000.0).suffix(" mm").max_decimals(0))
                    .accessible_name("Bed width in mm");
                ui.label("x");
                ui.add(egui::DragValue::new(&mut printer.bed_mm[1]).range(20.0..=1000.0).suffix(" mm").max_decimals(0))
                    .accessible_name("Bed depth in mm");
            });
            ui.end_row();

            ui.label("Nozzle").on_hover_text("Its diameter: the narrowest line it prints, and the size of a printed pixel unless one is set");
            ui.horizontal(|ui| {
                for size in NOZZLES_MM {
                    ui.selectable_value(&mut printer.nozzle_mm, size, format!("{size}"))
                        .accessible_name(format!("{size} mm nozzle"));
                }
                ui.label("or");
                ui.add(egui::DragValue::new(&mut printer.nozzle_mm).range(0.1..=2.0).speed(0.01).suffix(" mm").max_decimals(2))
                    .accessible_name("Nozzle diameter in mm");
            });
            ui.end_row();
        });
        if printer != self.settings.printer {
            self.set_printer(printer);
        }
        let printer = &self.settings.printer;
        if let Some(t) = printer.template() {
            weak(ui, &format!("The numbers are {}'s own published specification, with the nozzle it ships with: {}", maker(&t.printer), t.source));
        }
        let measured = format!("{MEASURED_AT}. Plans at another nozzle or layer height are the model's predictions, untested by a print.");
        let color = if printer.nozzle_mm != 0.4 { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
        ui.add(egui::Label::new(RichText::new(measured).color(color)).wrap());
        if let Some(note) = printer.changes_note() {
            ui.add(egui::Label::new(RichText::new(format!("{note}."))).wrap());
        }
    }
}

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
