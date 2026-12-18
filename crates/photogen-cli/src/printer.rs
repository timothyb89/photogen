//! Choosing the printer a print is planned for: a template by name, with
//! its numbers changed where the user's printer differs.

use anyhow::{Result, bail};
use clap::Args;
use photogen_core::printer::{self, MEASURED_AT, NOZZLES_MM, Printer, TEMPLATES};

#[derive(Args, Clone, Debug, Default)]
pub struct PrinterArgs {
    /// The printer to plan for, by a template's short name or full name:
    /// u1 (Snapmaker U1), x1c (Bambu Lab X1C with one AMS), p1s (Bambu Lab
    /// P1S with one AMS), a1 (Bambu Lab A1 with AMS lite) or xl5 (Prusa XL
    /// with five toolheads). `photogen printers` lists their numbers
    /// [default: u1]
    #[arg(long, value_name = "NAME")]
    pub printer: Option<String>,
    /// The nozzle's diameter in mm, where it is not the one the printer
    /// ships with (0.2, 0.4, 0.6 and 0.8 are common)
    #[arg(long, value_name = "MM")]
    pub nozzle: Option<f64>,
    /// How many filaments the printer holds without a manual swap, where
    /// it differs from the template: more tools, or more filament changers
    #[arg(long, value_name = "N")]
    pub printer_filaments: Option<usize>,
    /// The printable area of the bed in mm, width by depth, where it
    /// differs from the template
    #[arg(long, value_name = "WxD")]
    pub bed: Option<String>,
}

impl PrinterArgs {
    /// The printer these flags describe.
    pub fn printer(&self) -> Result<Printer> {
        let name = self.printer.as_deref().unwrap_or("u1");
        let Some(template) = printer::template(name) else {
            let known: Vec<&str> = TEMPLATES.iter().map(|t| t.id).collect();
            bail!("no printer template is called {name:?}; the templates are {}", known.join(", "));
        };
        let mut printer = template.printer.clone();
        if let Some(nozzle) = self.nozzle {
            printer.nozzle_mm = nozzle;
        }
        // A printer whose bed or filaments differ is not the template any
        // more, and the messages that name it should not say it is.
        let mut changed = false;
        if let Some(filaments) = self.printer_filaments {
            changed |= filaments != printer.filaments;
            printer.filaments = filaments;
        }
        if let Some(bed) = &self.bed {
            let usage = || format!("--bed takes the width and depth in mm, such as 256x256, not {bed:?}");
            let sides: Vec<f64> = bed.split(['x', 'X']).map(|v| v.trim().parse()).collect::<Result<_, _>>().map_err(|_| anyhow::anyhow!(usage()))?;
            let &[width, depth] = sides.as_slice() else { bail!(usage()) };
            changed |= [width, depth] != printer.bed_mm;
            printer.bed_mm = [width, depth];
        }
        if changed {
            printer.name = format!("{} as described", printer.name).into();
        }
        printer.check()?;
        Ok(printer)
    }
}

/// A note for a set of the print's own of more filaments than the printer
/// holds: it prints only where no layer needs more of them at once.
pub fn note_swaps(count: usize, printer: &Printer) {
    if count > printer.filaments {
        println!(
            "note: {count} filaments but the {} holds {}: this prints only if no layer needs more than that at once \
             (a level can have filaments of its own, changed in at a pause: --level-filaments)",
            printer.name, printer.filaments
        );
    }
}

/// A note for a nozzle other than the one every measurement was made with.
pub fn note_nozzle(printer: &Printer) {
    if printer.nozzle_mm != 0.4 {
        println!("note: {MEASURED_AT}; at {} mm the predictions are untested", printer.nozzle_mm);
    }
}

/// Lists the templates with their numbers and where they came from.
pub fn list() {
    for t in &TEMPLATES {
        let p = &t.printer;
        let kind = match p.kind {
            printer::Kind::Toolchanger => format!("{} toolheads", p.filaments),
            printer::Kind::FedNozzle => format!("one nozzle fed with {} filaments", p.filaments),
        };
        println!(
            "{:<4} {}: {kind}, {:.0} x {:.0} mm bed, {} mm nozzle",
            t.id, p.name, p.bed_mm[0], p.bed_mm[1], p.nozzle_mm
        );
        println!("     from {}", t.source);
    }
    let common: Vec<String> = NOZZLES_MM.iter().map(|n| n.to_string()).collect();
    println!(
        "Change the nozzle with --nozzle ({} mm are common), the filaments held with --printer-filaments and the bed with --bed. {MEASURED_AT}.",
        common.join(", ")
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use photogen_core::printer::{Kind, SNAPMAKER_U1};

    fn args(printer: Option<&str>) -> PrinterArgs {
        PrinterArgs { printer: printer.map(str::to_string), ..PrinterArgs::default() }
    }

    #[test]
    fn no_flags_mean_the_u1_and_a_template_is_named_by_either_name() {
        assert_eq!(args(None).printer().unwrap(), SNAPMAKER_U1);
        let x1c = args(Some("X1C")).printer().unwrap();
        assert_eq!((x1c.kind, x1c.filaments, x1c.bed_mm), (Kind::FedNozzle, 4, [256.0, 256.0]));
        assert_eq!(args(Some("prusa xl with five toolheads")).printer().unwrap().filaments, 5);
        assert!(args(Some("ender")).printer().unwrap_err().to_string().contains("u1, x1c"));
    }

    #[test]
    fn numbers_given_change_the_template() {
        let swapped = PrinterArgs { nozzle: Some(0.2), ..args(Some("x1c")) }.printer().unwrap();
        assert_eq!((swapped.nozzle_mm, swapped.name.as_ref()), (0.2, "Bambu Lab X1C with one AMS"));
        let more = PrinterArgs { printer_filaments: Some(8), bed: Some("300x250".into()), ..args(Some("x1c")) };
        let more = more.printer().unwrap();
        assert_eq!((more.filaments, more.bed_mm), (8, [300.0, 250.0]));
        assert_eq!(more.name, "Bambu Lab X1C with one AMS as described");
        assert!(PrinterArgs { bed: Some("300".into()), ..args(None) }.printer().is_err());
        assert!(PrinterArgs { printer_filaments: Some(0), ..args(None) }.printer().is_err());
    }
}
