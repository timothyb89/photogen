//! `photogen library`: keeping the user's own list of filaments, so that
//! the tool can be used without HueForge and HueForge's library is one
//! thing to bring filaments in from.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use photogen_core::color::{parse_hex, to_hex};
use photogen_core::filament::{Agreement, Filament, Library, READINGS_TO_AGREE, Reading, Taken, agreement, color_difference};
use photogen_io::start::{Better, MEASURED, Source, calibration_beside, polymaker};
use photogen_io::{hueforge_library_path, import_library, own_library_path, read_library, save_library};

use crate::td1s::{Listener, MeterArgs, Next, typed_lines, words};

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
    /// Bring filaments' colors and TDs up to a better source: the maker's
    /// published values, for the filaments of Polymaker's list, which
    /// ships with the tool, or the settled TD of TD1S readings where the
    /// maker lists no such filament. Says what would change; --apply
    /// changes it. Filaments measured from a chart keep planning with
    /// their measurements
    Update {
        /// Only these filaments, each any unambiguous part of "Brand
        /// Name" [default: every filament with a better value]
        filaments: Vec<String>,
        /// Write the changes to the library
        #[arg(long)]
        apply: bool,
    },
    /// Read filaments with a BIQU AJAX TD1S, one after another. Each spool
    /// is read until enough of its readings agree; every reading is kept,
    /// those that disagree set aside, and the median of those that agree
    /// becomes its TD only with --use-td, or its color and TD with --use
    Read {
        /// The filaments to read, in the order you will push them through
        /// the meter; each any unambiguous part of "Brand Name"
        #[arg(required = true)]
        filaments: Vec<String>,
        /// Take the settled TD, the median of the readings that agree, as
        /// each filament's TD, and leave its color as it is. The meter's TD
        /// agrees with filaments measured from charts. Measured optics from
        /// calibration.json are still used for planning
        #[arg(long = "use-td", conflicts_with = "take")]
        take_td: bool,
        /// Take the settled color as well as the TD. The meter gives the
        /// color of light through the strand, paler or bluer than the
        /// filament looks when printed: for filaments with no published
        /// color
        #[arg(long = "use")]
        take: bool,
        /// How many readings must agree before a filament is settled
        #[arg(long, value_name = "N", default_value_t = READINGS_TO_AGREE as u64, value_parser = clap::value_parser!(u64).range(2..))]
        agree: u64,
        #[command(flatten)]
        meter: MeterArgs,
    },
}

/// Where reading one filament stands after a reading, or a word typed.
#[derive(Debug, PartialEq)]
enum Step {
    /// Enough readings agree.
    Settled(Agreement),
    /// The user accepted what agrees so far.
    Accepted(Agreement),
    /// The user moved on without a value.
    Skipped,
    /// Another reading is wanted.
    More(Option<Agreement>),
}

/// What to do once `readings` are kept and `typed` was typed, if anything:
/// "s" skips, "a" accepts the largest group that agrees, however small.
fn step(readings: &[Reading], needed: usize, typed: Option<&str>) -> Step {
    let agreed = agreement(readings, needed);
    match (typed, agreed) {
        (Some("s" | "skip"), _) => Step::Skipped,
        (Some("a" | "accept"), Some(agreed)) => {
            Step::Accepted(Agreement { needed: agreed.agreeing.len(), ..agreed })
        }
        (_, Some(agreed)) if typed.is_none() && agreed.settled() => Step::Settled(agreed),
        (_, agreed) => Step::More(agreed),
    }
}

/// A settled or accepted value beside the filament's own.
fn beside(agreed: &Agreement, f: &Filament) -> String {
    format!(
        "TD {}  {}, the median of {} agreeing readings ({} set aside); library TD {}  {}  (TD {:+.2} mm, color differs by {:.1})",
        agreed.td_mm,
        to_hex(agreed.color),
        agreed.agreeing.len(),
        agreed.set_aside.len(),
        f.td_mm,
        to_hex(f.color),
        agreed.td_mm - f.td_mm,
        color_difference(agreed.color, f.color)
    )
}

/// The library at `path`, or an empty one if nothing is there yet.
fn open(path: &Path) -> Result<Library> {
    if path.exists() { read_library(path) } else { Ok(Library::default()) }
}

/// A better value in a line: what the filament has, what it would take,
/// and from where.
fn better_words(b: &Better, library: &Library, maker: &str) -> String {
    let label = format!("{} {}", b.brand, b.name);
    let label = label.trim();
    let Some(f) = library.position(&b.brand, &b.name).map(|at| &library.filaments[at]) else {
        return label.to_string();
    };
    let mut changes = Vec::new();
    if let Some(color) = b.color {
        changes.push(format!("{} -> {}", to_hex(f.color), to_hex(color)));
    }
    if let Some((td_mm, _)) = b.td {
        changes.push(format!("TD {} -> {td_mm}", f.td_mm));
    }
    let from = match (&b.published_as, b.td) {
        (Some(theirs), _) if theirs == label => format!("{maker}'s published values"),
        (Some(theirs), _) => format!("{maker}'s published values for {theirs}"),
        (None, Some((_, Source::Meter))) => format!("its TD1S readings; {maker} lists no such filament"),
        (None, _) => String::new(),
    };
    let charted = if b.measured { "; measured from a chart, so plans stay as they are" } else { "" };
    format!("{label}: {}  ({from}{charted})", changes.join(", "))
}

fn line(f: &Filament) -> String {
    let owned = if f.owned { "" } else { "  (not owned)" };
    format!("{}  {}  TD {}  {}{owned}{}", f.label(), to_hex(f.color), f.td_mm, f.material, crate::readings_words(f))
}

/// Reads each of `queries` in turn with the meter until enough of its
/// readings agree, keeping every reading with the filament and saving
/// after each, so that stopping part way loses nothing read.
fn read(path: &Path, queries: &[String], take: Option<Taken>, needed: usize, meter: &MeterArgs) -> Result<()> {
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
    let typed = typed_lines();
    let mut settled = 0;
    for (n, query) in queries.iter().enumerate() {
        let at = mine.find(query)?;
        let f = &mine.filaments[at];
        let label = f.label();
        eprintln!(
            "[{}/{}] Push {label} through the meter (library: TD {}  {}); it is read until {needed} readings agree. \
             Type s and Enter to skip it, a and Enter to accept what agrees so far.",
            n + 1,
            queries.len(),
            f.td_mm,
            to_hex(f.color)
        );
        let done = loop {
            let (reading, word) = match listener.next_or_typed(Some(&typed)).with_context(|| format!("reading {label}"))? {
                Next::Reading(reading) => (Some(reading), None),
                Next::Typed(word) => (None, Some(word)),
            };
            let f = &mut mine.filaments[at];
            if let Some(reading) = &reading {
                f.record(reading.clone().taken(photogen_td1s::serial::now()));
                save_library(&mine, path)?;
            }
            let f = &mine.filaments[at];
            match step(&f.readings, needed, word.as_deref()) {
                Step::More(agreed) => {
                    if let Some(reading) = &reading {
                        let so_far = agreed.as_ref().map_or(0, |a| a.agreeing.len());
                        let aside = agreed.as_ref().map_or(Vec::new(), |a| a.set_aside.iter().map(|&i| words_of(&f.readings[i])).collect());
                        let aside = match aside.is_empty() {
                            true => String::new(),
                            false => format!("; set aside: {}", aside.join(", ")),
                        };
                        println!("{label}: read {}; {so_far} of {needed} agree{aside}. Push it through again.", words(reading));
                    } else if word.is_some() {
                        eprintln!("Type s to skip {label}, or a to accept what agrees so far.");
                    }
                }
                done => break done,
            }
        };
        let f = &mut mine.filaments[at];
        let agreed = match done {
            Step::Skipped => {
                println!("{label}: skipped; its {} readings are kept, none used", f.readings.len());
                continue;
            }
            Step::Settled(agreed) => {
                println!("{label}: settled on {}", beside(&agreed, f));
                agreed
            }
            Step::Accepted(agreed) => {
                println!("{label}: accepted by hand: {}", beside(&agreed, f));
                agreed
            }
            Step::More(_) => unreachable!("the loop ends only when reading is done"),
        };
        if agreed.td_mm >= photogen_core::filament::METER_CEILING_MM {
            println!("  note: TD {} is the meter's ceiling, which is suspect", agreed.td_mm);
        }
        settled += 1;
        if let Some(taken) = take {
            f.use_settled(agreed.needed, taken).with_context(|| format!("taking the settled value for {label}"))?;
            println!("  now {}", line(f));
            save_library(&mine, path)?;
        }
    }
    let kept = match take {
        Some(Taken::Td) => "and taken as their TD",
        Some(Taken::ColorAndTd) => "and taken as their color and TD",
        None => "and kept beside their values",
    };
    println!("{settled} of {} filaments settled {kept}, in {}", queries.len(), path.display());
    if take.is_none() && settled > 0 {
        println!("Pass --use-td to take each settled TD as its filament's, or --use to take its color too (the meter's color is of light through the strand).");
    }
    Ok(())
}

/// A kept reading in words, as [`words`] gives one heard.
fn words_of(r: &Reading) -> String {
    let suspect = if r.at_ceiling() { " (ceiling)" } else { "" };
    format!("TD {} {}{suspect}", r.td_mm, to_hex(r.color))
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
        Action::Update { filaments, apply } => {
            let mut mine = open(&path)?;
            let asked: Vec<usize> = filaments.iter().map(|q| mine.find(q)).collect::<Result<_, _>>()?;
            // The filaments measured from charts are found in the maker's
            // list by their measurements, whatever a library calls them.
            let beside = calibration_beside(&path);
            let measured = match beside.exists() {
                true => std::fs::read_to_string(&beside).with_context(|| format!("reading {}", beside.display()))?,
                false => MEASURED.to_string(),
            };
            mine.apply_calibration(&measured)?;
            let list = polymaker();
            let wanted = |b: &Better| asked.is_empty() || asked.iter().any(|&at| mine.position(&b.brand, &b.name) == Some(at));
            let better: Vec<Better> = list.better_values(&mine).into_iter().filter(wanted).collect();
            if better.is_empty() {
                println!(
                    "Nothing to change: {} already {} {}'s published values where it lists them, and no TD1S reading gives a TD where it does not",
                    if asked.is_empty() { "the library's filaments".to_string() } else { "these".to_string() },
                    if asked.len() == 1 { "has" } else { "have" },
                    list.owner
                );
                return Ok(());
            }
            for b in &better {
                println!("{}", better_words(b, &mine, &list.owner));
                if *apply {
                    b.take(&mut mine)?;
                }
            }
            let count = match better.len() {
                1 => "1 filament".to_string(),
                n => format!("{n} filaments"),
            };
            if *apply {
                save_library(&mine, &path)?;
                println!("Changed {count} in {}", path.display());
            } else {
                println!("{count} would change in {}. Pass --apply to change them, with names to change only some.", path.display());
            }
        }
        Action::Read { filaments, take_td, take, agree, meter } => {
            let taken = match (take_td, take) {
                (true, _) => Some(Taken::Td),
                (_, true) => Some(Taken::ColorAndTd),
                _ => None,
            };
            read(&path, filaments, taken, *agree as usize, meter)?
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(td_mm: f64, hex: &str) -> Reading {
        Reading { td_mm, color: parse_hex(hex).unwrap(), taken: String::new(), line: hex.into() }
    }

    #[test]
    fn a_spool_is_read_until_enough_agree_or_the_user_says() {
        let mut readings = vec![reading(11.1, "665E96"), reading(5.3, "2B74F9")];
        assert!(matches!(step(&readings, 3, None), Step::More(Some(a)) if a.agreeing.len() == 1));
        readings.push(reading(5.4, "2A73F6"));
        assert!(matches!(step(&readings, 3, None), Step::More(Some(a)) if a.agreeing == [1, 2]));
        // Accepted by hand: what agrees so far, however few.
        let Step::Accepted(accepted) = step(&readings, 3, Some("a")) else { panic!() };
        assert_eq!((accepted.agreeing.as_slice(), accepted.needed, accepted.td_mm), (&[1, 2][..], 2, 5.3));
        assert_eq!(step(&readings, 3, Some("s")), Step::Skipped);
        assert!(matches!(step(&readings, 3, Some("what")), Step::More(_)));
        assert_eq!(step(&[], 3, Some("a")), Step::More(None), "nothing to accept yet");
        readings.push(reading(5.3, "2A71F2"));
        let Step::Settled(settled) = step(&readings, 3, None) else { panic!() };
        assert_eq!((settled.set_aside.as_slice(), settled.td_mm), (&[0][..], 5.3));
    }
}
