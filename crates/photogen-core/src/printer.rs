//! Printer descriptions, the templates to start one from, and the
//! print-size arithmetic that depends on them.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::Error;

/// How a printer changes filament, which decides what each change costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Each filament on a toolhead of its own, with its own nozzle: a
    /// change parks one tool and picks up another.
    #[default]
    Toolchanger,
    /// One nozzle fed from a filament changer (an AMS and the like): a
    /// change pulls one filament back and purges the nozzle with the next.
    FedNozzle,
}

impl Kind {
    /// What a filament is held by on a printer of this kind, for labels.
    pub fn holder(self) -> &'static str {
        match self {
            Kind::Toolchanger => "tool",
            Kind::FedNozzle => "slot",
        }
    }
}

/// A printer as the planner sees it: how many filaments it holds without
/// a manual swap, its bed, its nozzle, and how it changes filament.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Printer {
    pub name: Cow<'static, str>,
    pub kind: Kind,
    /// Filaments available without a manual swap: one per toolhead, or
    /// the slots of the filament changers feeding the nozzle.
    pub filaments: usize,
    /// The printable area of the bed, width and depth, in mm.
    pub bed_mm: [f64; 2],
    /// The nozzle's diameter in mm: the narrowest line it prints, and the
    /// size of a printed pixel unless one is set.
    pub nozzle_mm: f64,
}

pub const SNAPMAKER_U1: Printer = Printer {
    name: Cow::Borrowed("Snapmaker U1"),
    kind: Kind::Toolchanger,
    filaments: 4,
    bed_mm: [270.0, 270.0],
    nozzle_mm: 0.4,
};

impl Default for Printer {
    /// The Snapmaker U1, which every measurement so far was printed on.
    fn default() -> Self {
        SNAPMAKER_U1
    }
}

/// A printer to start from, as its maker specifies it, with the short
/// name the command line knows it by and where its numbers came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub id: &'static str,
    pub printer: Printer,
    pub source: &'static str,
}

/// The printers offered to start from, the default first. Each one's
/// numbers are its maker's own published specification (see `source`),
/// with the nozzle it ships with and one filament changer where it takes
/// several.
pub const TEMPLATES: [Template; 5] = [
    Template { id: "u1", printer: SNAPMAKER_U1, source: "https://www.snapmaker.com/snapmaker-u1/specs" },
    Template {
        id: "x1c",
        printer: Printer {
            name: Cow::Borrowed("Bambu Lab X1C with one AMS"),
            kind: Kind::FedNozzle,
            filaments: 4,
            bed_mm: [256.0, 256.0],
            nozzle_mm: 0.4,
        },
        source: "https://public-cdn.bambulab.com/store/bambulab-X1-carbon-tech-specs.pdf; https://us.store.bambulab.com/products/ams-multicolor-printing",
    },
    Template {
        id: "p1s",
        printer: Printer {
            name: Cow::Borrowed("Bambu Lab P1S with one AMS"),
            kind: Kind::FedNozzle,
            filaments: 4,
            bed_mm: [256.0, 256.0],
            nozzle_mm: 0.4,
        },
        source: "https://us.store.bambulab.com/products/p1s; https://us.store.bambulab.com/products/ams-multicolor-printing",
    },
    Template {
        id: "a1",
        printer: Printer {
            name: Cow::Borrowed("Bambu Lab A1 with AMS lite"),
            kind: Kind::FedNozzle,
            filaments: 4,
            bed_mm: [256.0, 256.0],
            nozzle_mm: 0.4,
        },
        source: "https://bambulab.com/en/a1/tech-specs; https://us.store.bambulab.com/products/ams-lite",
    },
    Template {
        id: "xl5",
        printer: Printer {
            name: Cow::Borrowed("Prusa XL with five toolheads"),
            kind: Kind::Toolchanger,
            filaments: 5,
            bed_mm: [360.0, 360.0],
            nozzle_mm: 0.4,
        },
        source: "https://www.prusa3d.com/product/original-prusa-xl-semi-assembled-5-toolhead-3d-printer/; https://www.prusa3d.com/downloads/manual/prusa3d_manual_xl_1_06_en.pdf",
    },
];

impl Printer {
    /// The first layer's height, in mm, that slicers' profiles give this
    /// nozzle: half its diameter (0.2 mm at 0.4 mm, 0.1 mm at 0.2 mm). A
    /// layer cannot be as tall as the nozzle is wide.
    pub fn first_layer_mm(&self) -> f64 {
        (self.nozzle_mm * 50.0).round() / 100.0
    }
}

/// The nozzle sizes offered first; any other can be given.
pub const NOZZLES_MM: [f64; 4] = [0.2, 0.4, 0.6, 0.8];

/// The nozzle and layer height every measurement so far was printed at.
pub const MEASURED_AT: &str = "Every measurement so far was printed with a 0.4 mm nozzle and 0.08 mm layers";

/// The most filaments a printer is taken to hold: four filament changers
/// of four slots, the most any template's maker supports.
pub const MOST_FILAMENTS: usize = 16;

/// The template with this short name or full name, ignoring case.
pub fn template(name: &str) -> Option<&'static Template> {
    let name = name.trim();
    TEMPLATES.iter().find(|t| t.id.eq_ignore_ascii_case(name) || t.printer.name.eq_ignore_ascii_case(name))
}

/// Size of a print in pixels and millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintSize {
    pub width_px: usize,
    pub height_px: usize,
    pub pixel_mm: f64,
}

impl PrintSize {
    pub fn width_mm(&self) -> f64 {
        self.width_px as f64 * self.pixel_mm
    }

    pub fn height_mm(&self) -> f64 {
        self.height_px as f64 * self.pixel_mm
    }
}

impl Printer {
    /// Whether the description can be printed with: at least one
    /// filament and no more than [`MOST_FILAMENTS`], a bed and a nozzle.
    pub fn check(&self) -> Result<(), Error> {
        let bad = |why: &str| Err(Error::InvalidPrint(format!("the printer {why}")));
        if self.filaments == 0 || self.filaments > MOST_FILAMENTS {
            return bad(&format!("must hold 1 to {MOST_FILAMENTS} filaments, not {}", self.filaments));
        }
        if !self.bed_mm.iter().all(|&v| v.is_finite() && v > 0.0) {
            return bad("bed must have a positive width and depth");
        }
        if !(self.nozzle_mm.is_finite() && self.nozzle_mm > 0.0 && self.nozzle_mm <= 2.0) {
            return bad("nozzle must be over 0 and at most 2 mm");
        }
        Ok(())
    }

    /// The template this printer is, unchanged, if it is one.
    pub fn template(&self) -> Option<&'static Template> {
        TEMPLATES.iter().find(|t| t.printer == *self)
    }

    /// What a filament is held by on this printer, for labels: "tool" or
    /// "slot".
    pub fn holder(&self) -> &'static str {
        self.kind.holder()
    }

    /// A sentence to say beside a plan's changes of filament on a printer
    /// whose changes cost more than a toolchanger's, or none. It names no
    /// time or amount: none has been measured.
    pub fn changes_note(&self) -> Option<String> {
        match self.kind {
            Kind::Toolchanger => None,
            Kind::FedNozzle => Some(format!(
                "The {} feeds one nozzle, so each change of filament also purges filament and takes time, more than a toolchanger's; nothing has been printed on such a printer yet",
                self.name
            )),
        }
    }

    /// Print resolution for an image of the given aspect ratio printed
    /// `width_mm` wide, at one pixel per `pixel_mm` (normally the nozzle
    /// diameter, since a printed line cannot be narrower).
    pub fn print_size(
        &self,
        image_width: usize,
        image_height: usize,
        width_mm: f64,
        pixel_mm: f64,
    ) -> Result<PrintSize, Error> {
        if image_width == 0 || image_height == 0 || !(width_mm > 0.0 && pixel_mm > 0.0) {
            return Err(Error::InvalidPrint("image and print dimensions must be positive".into()));
        }
        let width_px = ((width_mm / pixel_mm).round() as usize).max(1);
        let height_px =
            ((width_px as f64 * image_height as f64 / image_width as f64).round() as usize).max(1);
        let size = PrintSize { width_px, height_px, pixel_mm };
        if size.width_mm() > self.bed_mm[0] || size.height_mm() > self.bed_mm[1] {
            return Err(Error::InvalidPrint(format!(
                "{:.0} x {:.0} mm does not fit the {} bed ({:.0} x {:.0} mm)",
                size.width_mm(),
                size.height_mm(),
                self.name,
                self.bed_mm[0],
                self.bed_mm[1]
            )));
        }
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_size_follows_aspect_ratio() {
        let size = SNAPMAKER_U1.print_size(6000, 4000, 180.0, 0.4).unwrap();
        assert_eq!((size.width_px, size.height_px), (450, 300));
        assert!((size.height_mm() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn oversized_prints_are_rejected() {
        assert!(SNAPMAKER_U1.print_size(4000, 6000, 200.0, 0.4).is_err());
        assert!(SNAPMAKER_U1.print_size(100, 100, 0.0, 0.4).is_err());
        // The same print fits a larger bed.
        assert!(template("xl5").unwrap().printer.print_size(4000, 6000, 200.0, 0.4).is_ok());
    }

    #[test]
    fn the_u1_is_the_default_and_the_first_template() {
        assert_eq!(Printer::default(), SNAPMAKER_U1);
        assert_eq!(TEMPLATES[0].printer, SNAPMAKER_U1);
        assert_eq!(SNAPMAKER_U1.template().map(|t| t.id), Some("u1"));
        for t in &TEMPLATES {
            t.printer.check().unwrap();
            assert!(t.source.starts_with("https://"), "{}", t.id);
            assert_eq!(template(t.id), Some(t));
            assert_eq!(template(&t.printer.name.to_uppercase()), Some(t));
        }
        assert!(template("ender").is_none());
    }

    #[test]
    fn a_printer_reads_and_writes_as_json_and_a_missing_field_is_the_u1s() {
        let x1c = template("x1c").unwrap().printer.clone();
        let json = serde_json::to_string(&x1c).unwrap();
        assert!(json.contains(r#""kind":"fed_nozzle""#), "{json}");
        assert_eq!(serde_json::from_str::<Printer>(&json).unwrap(), x1c);
        let described: Printer = serde_json::from_str(r#"{"name": "Mine", "nozzle_mm": 0.6}"#).unwrap();
        assert_eq!(described, Printer { name: "Mine".into(), nozzle_mm: 0.6, ..SNAPMAKER_U1 });
        assert!(described.template().is_none());
    }

    #[test]
    fn descriptions_that_cannot_print_are_refused() {
        assert!(Printer { filaments: 0, ..SNAPMAKER_U1 }.check().is_err());
        assert!(Printer { filaments: MOST_FILAMENTS + 1, ..SNAPMAKER_U1 }.check().is_err());
        assert!(Printer { bed_mm: [0.0, 200.0], ..SNAPMAKER_U1 }.check().is_err());
        assert!(Printer { nozzle_mm: f64::NAN, ..SNAPMAKER_U1 }.check().is_err());
        assert!(Printer { nozzle_mm: 0.25, filaments: 16, ..SNAPMAKER_U1 }.check().is_ok());
    }

    #[test]
    fn only_a_fed_nozzle_is_told_its_changes_cost_more() {
        assert!(SNAPMAKER_U1.changes_note().is_none());
        let x1c = &template("x1c").unwrap().printer;
        let note = x1c.changes_note().unwrap();
        assert!(note.contains("purges") && note.contains("nothing has been printed"), "{note}");
        let unnamed = note.replace(&*x1c.name, "");
        assert!(!unnamed.chars().any(|c| c.is_ascii_digit()), "no invented numbers: {note}");
    }
}
