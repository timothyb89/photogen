//! The TD1S meter in the library window: where it is, and its readings.
//! A reading goes to the filament whose form is open, or else to the one
//! chosen in the list, and is kept with it at once; it becomes the
//! filament's color and TD only when the user says so. How the meter's
//! numbers relate to measured optics is not known yet, so nothing that
//! planning reads changes by itself.

use std::collections::VecDeque;

use photogen_core::filament::{Agreement, Reading, Taken};

use super::*;
use crate::host::{Found, MeterNews};
use crate::library::Change;

/// What the screen knows of the meter.
#[derive(Default)]
pub(super) struct MeterState {
    /// Whether the host is listening for it: while the library window is open.
    watching: bool,
    /// The port the user named; none to find the meter by its USB ids.
    pub(super) port: Option<String>,
    /// Where the host last found the meter, and the ports there are.
    found: Option<Found>,
    /// What the host is doing with the meter now.
    status: Option<Status>,
    /// The filament readings go to when no form is open, by brand and name.
    pub(super) target: Option<(String, String)>,
    /// The last reading, and the filament it was kept for, if any.
    pub(super) last: Option<(Reading, Option<(String, String)>)>,
    /// Readings to keep, each for a filament by brand and name, waiting for
    /// the library to be written and read back.
    waiting: VecDeque<(String, String, Reading)>,
    /// The last line that looked like a reading and did not read, and why.
    unreadable: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Listening(String),
    Lost { port: String, why: String },
}

/// A reading in words: `TD 3.7 mm, #7a2938`.
pub(super) fn reading_words(reading: &Reading) -> String {
    format!("TD {} mm, {}", reading.td_mm, to_hex(reading.color))
}

impl App {
    /// Listens for the meter while the library window is open, and keeps
    /// readings once the library is free to be written.
    pub(super) fn step_meter(&mut self) {
        let want = self.manage.open && self.host.can_read_meter();
        if want != self.meter.watching {
            self.meter.watching = want;
            match want {
                true => self.host.watch_meter(self.meter.port.clone()),
                false => {
                    self.host.stop_meter();
                    self.meter.status = None;
                }
            }
        }
        if self.saving.is_none() && !self.library_reloading
            && let Some((brand, name, reading)) = self.meter.waiting.pop_front()
            && let Err(e) = self.change_library(Change::Record { brand, name, reading })
        {
            self.manage.said = Some((true, e));
        }
    }

    /// Listens on `port`, or finds the meter by its USB ids when `None`.
    pub fn choose_meter_port(&mut self, port: Option<String>) {
        self.meter.port = port;
        if self.meter.watching {
            self.meter.status = None;
            self.host.watch_meter(self.meter.port.clone());
        }
    }

    /// Asks the user to choose the meter from the browser's list of ports,
    /// where the host lets them; it is then read as when found.
    pub fn choose_meter(&mut self) {
        if self.host.meter_chosen_by_hand() {
            self.meter.status = None;
            self.host.choose_meter();
        }
    }

    /// Readings from the meter go to the filament of this brand and name
    /// when no form is open.
    pub fn read_meter_into(&mut self, brand: &str, name: &str) {
        self.meter.target = Some((brand.to_string(), name.to_string()));
    }

    /// The last reading, and the label of the filament it was kept for.
    pub fn last_reading(&self) -> Option<(&Reading, Option<String>)> {
        self.meter.last.as_ref().map(|(r, f)| (r, f.as_ref().map(|(b, n)| format!("{b} {n}").trim().to_string())))
    }

    /// News of the meter from the host.
    pub(super) fn handle_meter(&mut self, news: MeterNews) {
        match news {
            MeterNews::Looked(found) => self.meter.found = Some(found),
            MeterNews::Listening(port) => self.meter.status = Some(Status::Listening(port)),
            MeterNews::Lost { port, why } => self.meter.status = Some(Status::Lost { port, why }),
            MeterNews::Unreadable { line, why } => self.meter.unreadable = Some((line, why)),
            MeterNews::Reading(reading) => self.take_meter_reading(reading),
        }
    }

    /// A reading goes to the open form, or to the filament chosen in the
    /// list, and is kept with it; with neither, it is shown and offered as
    /// a new filament.
    fn take_meter_reading(&mut self, reading: Reading) {
        self.meter.unreadable = None;
        let present = |key: &(String, String)| self.library.as_ref().is_some_and(|l| l.position(&key.0, &key.1).is_some());
        let goes_to = match &self.manage.form {
            Some(form) => form.editing.clone(),
            None => self.meter.target.clone().filter(present),
        };
        if let Some(form) = self.manage.form.as_mut() {
            form.take_reading(reading.clone());
        }
        if let Some((brand, name)) = &goes_to {
            self.meter.waiting.push_back((brand.clone(), name.clone(), reading.clone()));
        }
        self.meter.last = Some((reading, goes_to));
    }

    /// Takes the settled value of the last reading's filament, the median
    /// of its readings that agree, as its TD, or as its color and TD.
    /// Refused, and said, until enough agree.
    pub fn use_settled(&mut self, taken: Taken) {
        let Some((_, Some((brand, name)))) = self.meter.last.clone() else {
            return;
        };
        if let Err(e) = self.change_library(Change::UseSettled { brand, name, taken }) {
            self.manage.said = Some((true, e));
        }
    }

    /// The meter's row in the library window: where it is, where readings
    /// go, and the last one beside the values it would replace.
    pub(super) fn meter_row(&mut self, ui: &mut Ui, editable: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("TD1S").on_hover_text(
                "A BIQU AJAX TD1S filament meter, on USB: push a strand through it and its TD and color come here",
            );
            if !self.host.can_read_meter() {
                ui.add(egui::Label::new(RichText::new(self.host.why_no_meter()).weak()).wrap());
                return;
            }
            let (words, error) = match (&self.meter.status, &self.meter.found) {
                (Some(Status::Listening(port)), _) => (format!("listening on {port}"), false),
                (Some(Status::Lost { port, why }), _) => (format!("{port} could not be read: {why}; trying again"), true),
                (None, Some(found)) if found.port.is_none() && self.meter.port.is_none() => {
                    (format!("not found: {}", found.note.as_deref().unwrap_or("it is not plugged in")), false)
                }
                _ => ("looking for it…".to_string(), false),
            };
            match error {
                true => ui.colored_label(ui.visuals().error_fg_color, words),
                false => ui.label(words),
            };
            // Where the user picks the meter from the browser's own list, the
            // list is the browser's, opened by this button.
            if self.host.meter_chosen_by_hand() {
                let listening = matches!(self.meter.status, Some(Status::Listening(_)));
                let button = ui
                    .add_enabled(!listening, egui::Button::new("Choose the meter…"))
                    .on_hover_text("The browser lists the serial ports it may open; choose the TD1S. It remembers the choice");
                if button.clicked() {
                    self.choose_meter();
                }
                return;
            }
            let ports: Vec<String> = self.meter.found.as_ref().map_or_else(Vec::new, |f| f.ports.iter().map(|p| p.name.clone()).collect());
            let listed = self.meter.found.as_ref().map_or_else(|| "none yet".into(), Found::ports_in_words);
            let mut chosen = self.meter.port.clone();
            egui::ComboBox::from_id_salt("meter port")
                .selected_text(chosen.clone().unwrap_or_else(|| "found by USB ids".into()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "Found by USB ids");
                    for port in ports {
                        ui.selectable_value(&mut chosen, Some(port.clone()), port);
                    }
                })
                .response
                .on_hover_text(format!("The meter's port. Serial ports here: {listed}"))
                .accessible_name("The TD1S's port");
            if chosen != self.meter.port {
                self.choose_meter_port(chosen);
            }
        });
        if !self.host.can_read_meter() {
            return;
        }
        let into = match (&self.manage.form, &self.meter.target) {
            (Some(form), _) if form.editing.is_none() => "Readings fill the new filament's form.".to_string(),
            (Some(form), _) => format!("Readings go to {}, whose form is open.", form.title_label()),
            (None, Some((brand, name))) => format!("Readings go to {}.", format!("{brand} {name}").trim()),
            (None, None) => "Choose a filament with the circle by its name, and its readings are kept with it.".into(),
        };
        ui.weak(into);
        if let Some((line, why)) = &self.meter.unreadable {
            ui.colored_label(ui.visuals().warn_fg_color, format!("A line from the meter did not read, as {why}: {line:?}"));
        }
        let Some((reading, goes_to)) = self.meter.last.clone() else {
            return;
        };
        let now = goes_to.as_ref().and_then(|(b, n)| {
            let library = self.library.as_ref()?;
            library.position(b, n).map(|at| library.filaments[at].clone())
        });
        let busy = self.saving.is_some();
        // How the filament's kept readings agree, once this one is kept
        // with them.
        let agreed = now.as_ref().and_then(|f| f.agreement().map(|a| (a, f.readings.iter().position(|r| *r == reading))));
        let mut used = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Last reading:");
            filaments::swatch(ui, reading.color);
            ui.label(reading_words(&reading)).on_hover_text(format!("Taken {}; the meter sent {:?}", reading.taken, reading.line));
            if reading.at_ceiling() {
                ui.colored_label(ui.visuals().warn_fg_color, "the meter's ceiling: suspect")
                    .on_hover_text("The meter gives no TD above this; one reading of a TD 5.3 filament gave it");
            }
            match (&goes_to, &now) {
                (Some(_), Some(f)) => {
                    ui.label(format!("for {}.", f.label()));
                    if let Some((agreed, Some(at))) = &agreed
                        && agreed.set_aside.contains(at)
                    {
                        ui.colored_label(ui.visuals().warn_fg_color, "Set aside: it disagrees with the others.");
                    }
                }
                (Some(_), None) => {
                    ui.weak("for a filament that is no longer in the library.");
                }
                (None, _) if self.manage.form.as_ref().is_some_and(|f| f.editing.is_none()) => {
                    ui.weak("in the new filament's form.");
                }
                (None, _) => {
                    ui.weak("for no filament.");
                    if ui.add_enabled(editable, egui::Button::new("Add a filament with it…")).clicked() {
                        let mut form = crate::library::Form::new_filament();
                        form.take_reading(reading.clone());
                        self.manage.form = Some(form);
                    }
                }
            }
        });
        let (Some(f), Some((agreed, _))) = (&now, &agreed) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(agreement_words(agreed));
            if agreed.settled() {
                filaments::swatch(ui, agreed.color);
                ui.label(format!("TD {} mm, {}; it has", agreed.td_mm, to_hex(agreed.color)));
                filaments::swatch(ui, f.color);
                ui.label(format!("TD {} mm, {}.", f.td_mm, to_hex(f.color)));
            } else {
                ui.weak("Push it through again.");
            }
            let has_td = agreed.settled() && f.td_mm == agreed.td_mm;
            let has_both = has_td && f.color == agreed.color;
            // With its form open, the form's own buttons put it there.
            let free = editable && !busy && agreed.settled() && self.manage.form.is_none();
            let why_not = |has: bool, what: &str| match (agreed.settled(), self.manage.form.is_some()) {
                (false, _) => format!("Not settled: {} readings must agree, and {} do", agreed.needed, agreed.agreeing.len()),
                (true, true) => "Use it in the open form, or close the form first".to_string(),
                (true, false) if has => format!("Its {what} the settled value already"),
                (true, false) => "The library is being written".to_string(),
            };
            let charted = match f.measured.is_some() {
                true => " It is measured from a chart, and planning keeps using its measured optics either way.",
                false => "",
            };
            // The TD is the meter's sound number; its color is of light
            // through the strand, and is for a filament with none better.
            let td = ui
                .add_enabled(free && !has_td, egui::Button::new(if has_td { "TD in use" } else { "Use its TD" }))
                .on_disabled_hover_text(why_not(has_td, "TD is"))
                .on_hover_text(format!(
                    "Take the median TD of the readings that agree as the filament's TD, and leave its color as it is. \
                     The meter's TD agrees with filaments measured from charts.{charted}"
                ))
                .accessible_name(format!("Use the settled TD1S value as {}'s TD", f.label()));
            let both = ui
                .add_enabled(free && !has_both, egui::Button::new(if has_both { "Color and TD in use" } else { "Use its color and TD" }))
                .on_disabled_hover_text(why_not(has_both, "color and TD are"))
                .on_hover_text(format!(
                    "Take the meter's color as well as its TD. The meter gives the color of light through the strand, which is \
                     paler or bluer than the filament looks when printed: worth taking only where the filament has no \
                     published color.{charted}"
                ))
                .accessible_name(format!("Use the settled TD1S value as {}'s color and TD", f.label()));
            used = match (td.clicked(), both.clicked()) {
                (true, _) => Some(Taken::Td),
                (_, true) => Some(Taken::ColorAndTd),
                _ => None,
            };
        });
        if let Some(taken) = used {
            self.use_settled(taken);
        }
    }
}

/// How far a filament's readings agree, in words: `6 readings agree; 2
/// set aside. Settled on`, or `2 of 3 readings agree; 1 set aside.`
pub(super) fn agreement_words(agreed: &Agreement) -> String {
    let aside = match agreed.set_aside.len() {
        0 => String::new(),
        n => format!("; {n} set aside"),
    };
    let have = agreed.agreeing.len().min(agreed.needed);
    match agreed.settled() {
        true => format!("{} readings agree{aside}. Settled on", agreed.agreeing.len()),
        false => format!("{have} of {} readings agree{aside}.", agreed.needed),
    }
}
