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
use crate::ui::{self, Kind, theme};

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

    /// The meter's rows in the library window: where it is and its port,
    /// where readings go, and the last one beside the values it would
    /// replace.
    pub(super) fn meter_row(&mut self, ui: &mut Ui, editable: bool) {
        if !self.host.can_read_meter() {
            let why = self.host.why_no_meter();
            ui::prop::row(ui, "Meter", "", |ui| ui::notice::line(ui, Kind::Note, &why));
            return;
        }
        let (words, kind) = match (&self.meter.status, &self.meter.found) {
            (Some(Status::Listening(port)), _) => (format!("Listening on {port}"), Kind::Done),
            (Some(Status::Lost { port, why }), _) => (format!("{port} could not be read: {why}. Trying again."), Kind::Error),
            (None, Some(found)) if found.port.is_none() && self.meter.port.is_none() => {
                (format!("Not found: {}", found.note.as_deref().unwrap_or("it is not plugged in")), Kind::Note)
            }
            _ => ("Looking for it…".to_string(), Kind::Note),
        };
        let by_hand = self.host.meter_chosen_by_hand();
        let listening = matches!(self.meter.status, Some(Status::Listening(_)));
        let ports: Vec<String> = self.meter.found.as_ref().map_or_else(Vec::new, |f| f.ports.iter().map(|p| p.name.clone()).collect());
        let listed = self.meter.found.as_ref().map_or_else(|| "none yet".into(), Found::ports_in_words);
        let mut chosen = self.meter.port.clone();
        let mut choose = false;
        ui::prop::row(ui, "Meter", "", |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Where the user picks the meter from the browser's own list,
                // the list is the browser's, opened by this button.
                if by_hand {
                    choose = ui
                        .add_enabled(!listening, egui::Button::new("Choose the meter…"))
                        .on_hover_text("Choose the TD1S from the serial ports the browser lists. The browser remembers the choice.")
                        .clicked();
                } else {
                    egui::ComboBox::from_id_salt("meter port")
                        .width(theme::LABEL)
                        .selected_text(chosen.clone().unwrap_or_else(|| "found by USB ID".into()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut chosen, None, "Found by USB ID");
                            for port in ports {
                                ui.selectable_value(&mut chosen, Some(port.clone()), port);
                            }
                        })
                        .response
                        .on_hover_text(format!("The port the meter is read on. Serial ports here: {listed}."))
                        .accessible_name("The TD1S's port");
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui::notice::line(ui, kind, &words));
            });
        });
        if choose {
            self.choose_meter();
        }
        if !by_hand && chosen != self.meter.port {
            self.choose_meter_port(chosen);
        }

        let (kind, into) = match (&self.manage.form, &self.meter.target) {
            (Some(form), _) if form.editing.is_none() => (Kind::Note, "Readings fill the new filament's form.".to_string()),
            (Some(form), _) => (Kind::Note, format!("Readings go to {}, whose form is open.", form.title_label())),
            (None, Some((brand, name))) => (Kind::Note, format!("Readings go to {}.", format!("{brand} {name}").trim())),
            (None, None) => (Kind::Next, "Click the circle in a filament's TD1S column to send the readings to it.".into()),
        };
        ui::prop::note(ui, kind, &into);
        if let Some((line, why)) = &self.meter.unreadable {
            ui::prop::note(ui, Kind::Warning, &format!("Could not read a line from the meter ({why}): {line:?}"));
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
        let in_new_form = self.manage.form.as_ref().is_some_and(|f| f.editing.is_none());
        let mut add = false;
        ui::prop::row(ui, "Last reading", "", |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if goes_to.is_none() && !in_new_form {
                    add = ui
                        .add_enabled(editable, egui::Button::new("Add a filament with it…"))
                        .on_hover_text("Open the form for a new filament, filled in from this reading.")
                        .clicked();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    filaments::swatch(ui, reading.color);
                    ui.label(reading_words(&reading)).on_hover_text(format!("Taken {}. The meter sent {:?}.", reading.taken, reading.line));
                    let weak = |text: &str| RichText::new(text).color(theme::color::WEAK);
                    let whose = match (&goes_to, &now) {
                        (Some(_), Some(f)) => RichText::new(format!("for {}", f.label())),
                        (Some(_), None) => weak("for a filament no longer in the library"),
                        (None, _) if in_new_form => weak("in the new filament's form"),
                        (None, _) => weak("for no filament"),
                    };
                    ui.add(egui::Label::new(whose).truncate());
                });
            });
        });
        if add {
            let mut form = crate::library::Form::new_filament();
            form.take_reading(reading.clone());
            self.manage.form = Some(form);
        }
        if reading.at_ceiling() {
            ui::prop::note(ui, Kind::Warning, "This is the highest TD the meter gives, so the true TD may be higher. One reading of a TD 5.3 filament gave it.");
        }
        if let Some((agreed, Some(at))) = &agreed
            && agreed.set_aside.contains(at)
        {
            ui::prop::note(ui, Kind::Warning, "Set aside, since it disagrees with the others.");
        }
        let (Some(f), Some((agreed, _))) = (&now, &agreed) else {
            return;
        };
        let has_td = agreed.settled() && f.td_mm == agreed.td_mm;
        let has_both = has_td && f.color == agreed.color;
        // With its form open, the form's own buttons put it there.
        let free = editable && !busy && agreed.settled() && self.manage.form.is_none();
        let why_not = |has: bool, what: &str| match (agreed.settled(), self.manage.form.is_some()) {
            (false, _) => format!("Not settled: {} readings must agree, and {} do.", agreed.needed, agreed.agreeing.len()),
            (true, true) => "Use it in the open form, or close the form first.".to_string(),
            (true, false) if has => format!("Its {what} the settled value already."),
            (true, false) => "The library is being written.".to_string(),
        };
        let charted = match f.measured.is_some() {
            true => " It is measured from a chart, so planning keeps its measured optics either way.",
            false => "",
        };
        let mut used = None;
        ui::prop::row(ui, "Readings", "", |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The TD is the meter's sound number; its color is of light
                // through the strand, and is for a filament with none better.
                let both = ui
                    .add_enabled(free && !has_both, egui::Button::new(if has_both { "Color and TD in use" } else { "Use its color and TD" }))
                    .on_disabled_hover_text(why_not(has_both, "color and TD are"))
                    .on_hover_text(format!(
                        "Use the meter's color as well as its TD. The meter's color is of light through the strand, paler or bluer than \
                         the printed filament, so use it only when there is no published color.{charted}"
                    ))
                    .accessible_name(format!("Use the settled TD1S value as {}'s color and TD", f.label()));
                let td = ui
                    .add_enabled(free && !has_td, egui::Button::new(if has_td { "TD in use" } else { "Use its TD" }))
                    .on_disabled_hover_text(why_not(has_td, "TD is"))
                    .on_hover_text(format!(
                        "Use the median TD of the readings that agree as the filament's TD, and keep its color. The meter's TD \
                         agrees with filaments measured from charts.{charted}"
                    ))
                    .accessible_name(format!("Use the settled TD1S value as {}'s TD", f.label()));
                used = match (td.clicked(), both.clicked()) {
                    (true, _) => Some(Taken::Td),
                    (_, true) => Some(Taken::ColorAndTd),
                    _ => None,
                };
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(agreement_words(agreed)).truncate());
                });
            });
        });
        if agreed.settled() {
            ui::prop::row(ui, "Settled on", "The median of the readings that agree, and what the library holds now.", |ui| {
                filaments::swatch(ui, agreed.color);
                ui.label(format!("TD {} mm, {}", agreed.td_mm, to_hex(agreed.color)));
                ui.label(RichText::new("in the library").color(theme::color::WEAK));
                filaments::swatch(ui, f.color);
                ui.add(egui::Label::new(format!("TD {} mm, {}", f.td_mm, to_hex(f.color))).truncate());
            });
        } else {
            ui::prop::note(ui, Kind::Next, "Push the strand through again.");
        }
        if let Some(taken) = used {
            self.use_settled(taken);
        }
    }
}

/// What the TD1S meter is, said on hovering its section.
pub(super) const METER_HELP: &str = "A BIQU AJAX TD1S filament meter on USB. Push a strand through it to read its TD and color.";

/// How far a filament's readings agree, in words: `6 agree, 2 set aside`
/// once they settle, or `2 of the 3 needed agree, 1 set aside`.
pub(super) fn agreement_words(agreed: &Agreement) -> String {
    let aside = match agreed.set_aside.len() {
        0 => String::new(),
        n => format!(", {n} set aside"),
    };
    let have = agreed.agreeing.len().min(agreed.needed);
    match agreed.settled() {
        true => format!("{} agree{aside}", agreed.agreeing.len()),
        false => format!("{have} of the {} needed agree{aside}", agreed.needed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_far_readings_agree_is_said_in_a_few_words() {
        let agreed = |agreeing: usize, needed: usize, aside: usize| Agreement {
            agreeing: (0..agreeing).collect(),
            set_aside: (agreeing..agreeing + aside).collect(),
            needed,
            td_mm: 3.9,
            color: [236, 232, 220],
        };
        assert_eq!(agreement_words(&agreed(4, 3, 1)), "4 agree, 1 set aside");
        assert_eq!(agreement_words(&agreed(3, 3, 0)), "3 agree");
        assert_eq!(agreement_words(&agreed(2, 3, 1)), "2 of the 3 needed agree, 1 set aside");
    }
}
