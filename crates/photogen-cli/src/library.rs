//! `photogen library`: keeping the user's own list of filaments, so that
//! the tool can be used without HueForge and HueForge's library is one
//! thing to bring filaments in from.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use photogen_core::color::{parse_hex, to_hex};
use photogen_core::filament::{Filament, Library};
use photogen_io::{hueforge_library_path, own_library_path, read_library, save_library};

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
}

/// The library at `path`, or an empty one if nothing is there yet.
fn open(path: &Path) -> Result<Library> {
    if path.exists() { read_library(path) } else { Ok(Library::default()) }
}

fn line(f: &Filament) -> String {
    let owned = if f.owned { "" } else { "  (not owned)" };
    format!("{}  {}  TD {}  {}{owned}", f.label(), to_hex(f.color), f.td_mm, f.material)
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
            let theirs = read_library(&from)?;
            let mut mine = open(&path)?;
            let done = mine.import(&theirs, *owned_only);
            save_library(&mine, &path)?;
            println!(
                "Brought in {} filaments from {}; {} were already there and kept their values",
                done.added,
                from.display(),
                done.already_there
            );
            println!("{} now holds {} filaments", path.display(), mine.filaments.len());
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
    }
    Ok(())
}
