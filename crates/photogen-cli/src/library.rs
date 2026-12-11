//! `photogen library`: keeping the user's own list of filaments, so that
//! the tool can be used without HueForge and HueForge's library is one
//! thing to bring filaments in from.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use photogen_core::color::{delta_e, linear_to_oklab, parse_hex, srgb8_to_linear, to_hex};
use photogen_core::filament::{Filament, Library};
use photogen_io::{hueforge_library_path, import_library, own_library_path, read_library, save_library};

use crate::td1s::{Listener, MeterArgs, words};

#[derive(Args)]
pub struct LibraryCommand {
    /// The library to change [default: your own, in photogen's settings]
    #[arg(long, global = true, value_name = "FILE")]
    file: Option<PathBuf>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Say where your own library is kept and what it holds
    Path,
    /// Bring filaments in from a HueForge library, or from another of
    /// photogen's. Filaments you already have keep their values
    Import {
        /// The library to bring in [default: HueForge's personal library]
        from: Option<PathBuf>,
        /// Bring in only the filaments marked as owned there
        #[arg(long)]
        owned_only: bool,
    },
    /// Add one filament
    Add {
        #[arg(long)]
        brand: String,
        #[arg(long)]
        name: String,
        /// Color of a solid sample, as #rrggbb
        #[arg(long)]
        color: String,
        /// Transmission distance in mm, as HueForge or a TD meter gives it
        #[arg(long)]
        td: f64,
        /// Polymer; sets printed together should share one
        #[arg(long, default_value = "PLA")]
        material: String,
        /// Record it without marking it as one you have
        #[arg(long)]
        not_owned: bool,
    },
    /// Change a filament's color, TD or material, or whether you have it
    Set {
        /// Any unambiguous part of "Brand Name"
        filament: String,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        td: Option<f64>,
        #[arg(long)]
        material: Option<String>,
        #[arg(long)]
        owned: Option<bool>,
    },
    /// Take a filament out of the library
    Remove {
        /// Any unambiguous part of "Brand Name"
        filament: String,
    },
    /// Read filaments with a BIQU AJAX TD1S, one after another: each
    /// reading is shown beside the filament's color and TD and kept with
    /// it, and taken as its color and TD only with --use
    Read {
        /// The filaments to read, in the order you will push them through
        /// the meter; each any unambiguous part of "Brand Name"
        #[arg(required = true)]
        filaments: Vec<String>,
        /// Take each reading as the filament's color and TD. Measured
        /// optics from calibration.json are still used for planning
        #[arg(long = "use")]
        take: bool,
        #[command(flatten)]
        meter: MeterArgs,
    },
}

/// The library at `path`, or an empty one if nothing is there yet.
fn open(path: &Path) -> Result<Library> {
    if path.exists() { read_library(path) } else { Ok(Library::default()) }
}

fn line(f: &Filament) -> String {
    let owned = if f.owned { "" } else { "  (not owned)" };
    format!("{}  {}  TD {}  {}{owned}{}", f.label(), to_hex(f.color), f.td_mm, f.material, crate::readings_words(f))
}

/// How far a reading's color is from the filament's, as 100 times their
/// Oklab distance (about 2 is just noticeable side by side).
fn color_difference(a: [u8; 3], b: [u8; 3]) -> f32 {
    let lab = |c| linear_to_oklab(srgb8_to_linear(c));
    delta_e(lab(a), lab(b))
}

/// Reads each of `queries` in turn with the meter and keeps the reading
/// with the filament, saving after each so that stopping part way loses
/// nothing read.
fn read(path: &Path, queries: &[String], take: bool, meter: &MeterArgs) -> Result<()> {
    let mut mine = open(path)?;
    // Every name is checked before the first strand goes in.
    for query in queries {
        mine.find(query).with_context(|| match path.exists() {
            true => format!("in {}", path.display()),
            false => format!(
                "{} is not made yet; bring your filaments in first with `photogen library import`",
                path.display()
            ),
        })?;
    }
    let mut listener = Listener::open(meter)?;
    for (n, query) in queries.iter().enumerate() {
        let at = mine.find(query)?;
        let f = &mine.filaments[at];
        let label = f.label();
        eprintln!(
            "[{}/{}] Push {label} through the meter (library: TD {}  {})…",
            n + 1,
            queries.len(),
            f.td_mm,
            to_hex(f.color)
        );
        let reading = listener.next().with_context(|| format!("reading {label}"))?;
        let taken = reading.clone().taken(photogen_td1s::serial::now());
        let f = &mut mine.filaments[at];
        println!(
            "{label}: read {}; library {}  (TD {:+.2} mm, color differs by {:.1})",
            words(&reading),
            format_args!("TD {}  {}", f.td_mm, to_hex(f.color)),
            reading.td_mm - f.td_mm,
            color_difference(reading.color, f.color)
        );
        if take {
            f.take_reading(&taken).with_context(|| format!("taking the reading as {label}'s color and TD"))?;
            println!("  now {}", line(f));
        } else {
            f.record(taken);
        }
        save_library(&mine, path)?;
    }
    let kept = if take { "kept and taken as the filaments' color and TD" } else { "kept beside the filaments' values" };
    println!("{} readings {kept}, in {}", queries.len(), path.display());
    if !take {
        println!("Pass --use to take a reading as a filament's color and TD.");
    }
    Ok(())
}

pub fn run(command: &LibraryCommand) -> Result<()> {
    let path = match &command.file {
        Some(path) => path.clone(),
        None => own_library_path()?,
    };
    match &command.action {
        Action::Path => {
            if path.exists() {
                let library = read_library(&path)?;
                let owned = library.filaments.iter().filter(|f| f.owned).count();
                println!("{}: {} filaments, {owned} owned", path.display(), library.filaments.len());
            } else {
                println!("{}: not made yet", path.display());
            }
        }
        Action::Import { from, owned_only } => {
            let from = match from {
                Some(from) => from.clone(),
                None => hueforge_library_path()?,
            };
            let done = import_library(&from, &path, *owned_only)?;
            println!(
                "Brought in {} filaments from {}; {} were already there and kept their values",
                done.added,
                from.display(),
                done.already_there
            );
            println!("{} now holds {} filaments", path.display(), read_library(&path)?.filaments.len());
        }
        Action::Add { brand, name, color, td, material, not_owned } => {
            let mut mine = open(&path)?;
            let filament = Filament {
                brand: brand.trim().to_string(),
                name: name.trim().to_string(),
                material: material.trim().to_string(),
                color: parse_hex(color)?,
                td_mm: *td,
                owned: !not_owned,
                measured: None,
                readings: Vec::new(),
            };
            let added = line(&filament);
            mine.add(filament)?;
            save_library(&mine, &path)?;
            println!("Added {added}");
        }
        Action::Set { filament, color, td, material, owned } => {
            if color.is_none() && td.is_none() && material.is_none() && owned.is_none() {
                bail!("nothing to change: give --color, --td, --material or --owned");
            }
            let mut mine = open(&path)?;
            let index = mine.find(filament)?;
            let f = &mut mine.filaments[index];
            if let Some(color) = color {
                f.color = parse_hex(color)?;
            }
            if let Some(td) = td {
                f.td_mm = *td;
            }
            if let Some(material) = material {
                f.material = material.trim().to_string();
            }
            if let Some(owned) = owned {
                f.owned = *owned;
            }
            f.check()?;
            let changed = line(f);
            save_library(&mine, &path)?;
            println!("Now {changed}");
        }
        Action::Remove { filament } => {
            let mut mine = open(&path)?;
            let index = mine.find(filament)?;
            let removed = mine.filaments.remove(index);
            save_library(&mine, &path).with_context(|| format!("removing {}", removed.label()))?;
            println!("Removed {}", removed.label());
        }
        Action::Read { filaments, take, meter } => read(&path, filaments, *take, meter)?,
    }
    Ok(())
}
