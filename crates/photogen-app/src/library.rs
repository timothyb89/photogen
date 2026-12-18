//! Changing the filament library from the screen: what may be changed,
//! where a change is written, and the change itself. The rules are the
//! command line's (`photogen library`): one filament per brand and name,
//! every filament checked, HueForge's files only ever read.

use std::path::PathBuf;

use photogen_core::color::{parse_hex, to_hex};
use photogen_core::filament::{Agreement, Filament, Library, READINGS_TO_AGREE, Reading, Taken, agreement};
use photogen_io::start::Better;

/// Where the library on screen came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryFile {
    /// One of photogen's own files, which the screen may change.
    Own(PathBuf),
    /// Another library, HueForge's; only read.
    Other(PathBuf),
}

/// What the screen may do with the library it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Change the file it came from, one of photogen's own.
    Edit(PathBuf),
    /// It is HueForge's, read because the user has no library of their
    /// own yet: the first change makes theirs at `into` from it.
    MakeOwn { from: PathBuf, into: PathBuf },
    /// It is a file that is not photogen's, opened on purpose: it can be
    /// brought into the user's own library at `into`, not changed.
    ReadOnly { from: PathBuf, into: PathBuf },
    /// There is no library at all: the user's own starts at `into`.
    Start { into: PathBuf },
    /// Nowhere to write: the user's settings folder cannot be found.
    Nowhere,
}

impl Target {
    /// What the screen may do with `file`, read because it was `opened` on
    /// purpose (or as the default), when the user's own library belongs at
    /// `own`. `file` is `None` when there was nothing to read.
    pub fn of(file: Option<&LibraryFile>, opened: bool, own: Option<PathBuf>) -> Self {
        match (file, own) {
            (Some(LibraryFile::Own(path)), _) => Self::Edit(path.clone()),
            (Some(LibraryFile::Other(from)), Some(into)) if opened => Self::ReadOnly { from: from.clone(), into },
            (Some(LibraryFile::Other(from)), Some(into)) => Self::MakeOwn { from: from.clone(), into },
            (None, Some(into)) => Self::Start { into },
            (_, None) => Self::Nowhere,
        }
    }

    /// Whether the library on screen can be changed, directly or by first
    /// making the user's own from it.
    pub fn editable(&self) -> bool {
        matches!(self, Self::Edit(_) | Self::MakeOwn { .. } | Self::Start { .. })
    }

    /// The file a change is written to.
    pub fn writes_to(&self) -> Option<&PathBuf> {
        match self {
            Self::Edit(path) => Some(path),
            Self::MakeOwn { into, .. } | Self::Start { into } | Self::ReadOnly { into, .. } => Some(into),
            Self::Nowhere => None,
        }
    }
}

/// One change to a library.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Add(Filament),
    /// The filament of this brand and name becomes `with`.
    Replace { brand: String, name: String, with: Filament },
    Remove { brand: String, name: String },
    SetOwned { brand: String, name: String, owned: bool },
    /// Keeps a TD1S reading with the filament, its color and TD as they are.
    Record { brand: String, name: String, reading: Reading },
    /// Takes the settled value of the filament's TD1S readings, the median
    /// of those that agree, as its TD, or as its color and TD; refused
    /// until enough agree.
    UseSettled { brand: String, name: String, taken: Taken },
    /// Gives each of these filaments the color and TD offered it from a
    /// better source, the maker's published values or its settled TD1S
    /// readings: all of them, or none when one is refused.
    TakeBetter(Vec<Better>),
}

/// `library` after `change`, or why the change is refused.
pub fn apply(library: &Library, change: &Change) -> Result<Library, String> {
    let mut changed = library.clone();
    let find = |brand: &str, name: &str| {
        library.position(brand, name).ok_or_else(|| format!("the library has no {}", label(brand, name)))
    };
    match change {
        Change::Add(filament) => changed.add(filament.clone()).map_err(|e| e.to_string())?,
        Change::Replace { brand, name, with } => {
            let at = find(brand, name)?;
            with.check().map_err(|e| e.to_string())?;
            if let Some(other) = library.position(&with.brand, &with.name)
                && other != at
            {
                return Err(format!("the library already has {}", with.label()));
            }
            // Measured optics belong to the calibration, which finds the
            // filament by brand and name again when the library is reloaded.
            // Its readings stay with it, with any the form brought.
            let old = &library.filaments[at];
            let mut readings = old.readings.clone();
            readings.extend(with.readings.iter().filter(|r| !old.readings.contains(r)).cloned());
            changed.filaments[at] = Filament { measured: old.measured, readings, ..with.clone() };
        }
        Change::Remove { brand, name } => {
            changed.filaments.remove(find(brand, name)?);
        }
        Change::SetOwned { brand, name, owned } => changed.filaments[find(brand, name)?].owned = *owned,
        Change::Record { brand, name, reading } => changed.filaments[find(brand, name)?].record(reading.clone()),
        Change::UseSettled { brand, name, taken } => {
            changed.filaments[find(brand, name)?].use_settled(READINGS_TO_AGREE, *taken).map_err(|e| e.to_string())?;
        }
        Change::TakeBetter(better) => {
            if better.is_empty() {
                return Err("no filament was chosen to update".into());
            }
            for b in better {
                b.take(&mut changed).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(changed)
}

fn label(brand: &str, name: &str) -> String {
    format!("{brand} {name}").trim().to_string()
}

/// A library made the user's own from another: all of it, or only the
/// filaments marked as owned there.
pub fn made_own(from: &Library, owned_only: bool) -> Library {
    let mut own = Library::default();
    own.import(from, owned_only);
    own
}

/// The fields of the form that adds or changes a filament, as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// The brand and name of the filament being changed; none when adding.
    pub editing: Option<(String, String)>,
    pub brand: String,
    pub name: String,
    pub material: String,
    pub color: [u8; 3],
    /// The color as typed, `#rrggbb`; it follows the picker and sets it
    /// when it reads as a color.
    pub hex: String,
    pub td_mm: f64,
    pub owned: bool,
    /// TD1S readings to keep with the filament when it is saved: those that
    /// filled a new filament's form.
    pub readings: Vec<Reading>,
    /// The last TD1S reading taken while the form was open, shown beside
    /// its values. For a filament being changed it is already kept.
    pub offered: Option<Reading>,
    /// Why the last attempt to save it was refused.
    pub error: Option<String>,
}

impl Form {
    /// An empty form for a new filament, owned and of PLA.
    pub fn new_filament() -> Self {
        Self {
            editing: None,
            brand: String::new(),
            name: String::new(),
            material: "PLA".into(),
            color: [128, 128, 128],
            hex: to_hex([128, 128, 128]),
            td_mm: 1.0,
            owned: true,
            readings: Vec::new(),
            offered: None,
            error: None,
        }
    }

    /// A form holding `f`, to change it.
    pub fn editing(f: &Filament) -> Self {
        Self {
            editing: Some((f.brand.clone(), f.name.clone())),
            brand: f.brand.clone(),
            name: f.name.clone(),
            material: f.material.clone(),
            color: f.color,
            hex: to_hex(f.color),
            td_mm: f.td_mm,
            owned: f.owned,
            readings: Vec::new(),
            offered: None,
            error: None,
        }
    }

    /// The label of the filament being changed, or of the one being added.
    pub fn title_label(&self) -> String {
        match &self.editing {
            Some((brand, name)) => label(brand, name),
            None => label(&self.brand, &self.name),
        }
    }

    /// Fills the TD, and the color too when `taken` says so, from the
    /// settled value of TD1S readings.
    pub fn fill_from(&mut self, settled: &Agreement, taken: Taken) {
        if taken == Taken::ColorAndTd {
            self.color = settled.color;
            self.hex = to_hex(settled.color);
        }
        self.td_mm = settled.td_mm;
    }

    /// A TD1S reading taken while the form is open. A new filament's form
    /// keeps it, to go with the filament once saved, and is filled once
    /// enough of its readings agree, never from one alone; a changed
    /// filament's form shows it, the reading being kept with it at once.
    pub fn take_reading(&mut self, reading: Reading) {
        if self.editing.is_none() {
            self.readings.push(reading.clone());
            if let Some(settled) = agreement(&self.readings, READINGS_TO_AGREE).filter(Agreement::settled) {
                self.fill_from(&settled, Taken::ColorAndTd);
            }
        }
        self.offered = Some(reading);
    }

    /// Takes the typed hex color when it reads as one.
    pub fn take_hex(&mut self) {
        if let Ok(color) = parse_hex(self.hex.trim()) {
            self.color = color;
        }
    }

    /// The filament the form describes.
    pub fn filament(&self) -> Filament {
        Filament {
            brand: self.brand.trim().to_string(),
            name: self.name.trim().to_string(),
            material: self.material.trim().to_string(),
            color: self.color,
            td_mm: self.td_mm,
            owned: self.owned,
            measured: None,
            readings: self.readings.clone(),
        }
    }

    /// The change saving the form makes.
    pub fn change(&self) -> Change {
        match &self.editing {
            Some((brand, name)) => Change::Replace { brand: brand.clone(), name: name.clone(), with: self.filament() },
            None => Change::Add(self.filament()),
        }
    }
}

/// Whether `f` matches what the user typed in the filter: every word in
/// its brand, name or material, letter case aside.
pub fn matches(f: &Filament, filter: &str) -> bool {
    let text = format!("{} {} {}", f.brand, f.name, f.material).to_lowercase();
    filter.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filament(brand: &str, name: &str, owned: bool) -> Filament {
        Filament {
            brand: brand.into(),
            name: name.into(),
            material: "PLA".into(),
            color: [10, 20, 30],
            td_mm: 1.5,
            owned,
            measured: None,
            readings: Vec::new(),
        }
    }

    fn library() -> Library {
        Library { filaments: vec![filament("Acme", "Black", true), filament("Acme", "White", false)] }
    }

    #[test]
    fn a_library_is_changed_only_where_it_is_the_users_own() {
        let own = Some(PathBuf::from("mine.json"));
        let theirs = LibraryFile::Other("hueforge.json".into());
        assert_eq!(Target::of(Some(&LibraryFile::Own("a.json".into())), true, own.clone()), Target::Edit("a.json".into()));
        // HueForge's, read because there is no library of one's own: the
        // first change makes one.
        let fallback = Target::of(Some(&theirs), false, own.clone());
        assert_eq!(fallback, Target::MakeOwn { from: "hueforge.json".into(), into: "mine.json".into() });
        assert!(fallback.editable());
        // Opened on purpose, it is only read, and can be brought in.
        let opened = Target::of(Some(&theirs), true, own.clone());
        assert!(!opened.editable());
        assert_eq!(opened.writes_to(), Some(&PathBuf::from("mine.json")));
        assert_eq!(Target::of(None, false, own), Target::Start { into: "mine.json".into() });
        assert_eq!(Target::of(None, false, None), Target::Nowhere);
    }

    #[test]
    fn changes_follow_the_command_lines_rules() {
        let library = library();
        let added = apply(&library, &Change::Add(filament("Acme", "Red", true))).unwrap();
        assert_eq!(added.filaments.len(), 3);
        // One filament per brand and name, letter case aside.
        assert!(apply(&library, &Change::Add(filament("acme", "black", true))).is_err());
        assert!(apply(&library, &Change::Add(Filament { td_mm: 0.0, ..filament("Acme", "Glass", true) })).is_err());

        let renamed = Change::Replace { brand: "Acme".into(), name: "White".into(), with: filament("Acme", "Snow", true) };
        let renamed = apply(&library, &renamed).unwrap();
        assert_eq!((renamed.filaments[1].name.as_str(), renamed.filaments[1].owned), ("Snow", true));
        let clash = Change::Replace { brand: "Acme".into(), name: "White".into(), with: filament("Acme", "Black", true) };
        assert!(apply(&library, &clash).is_err());
        // Changing a filament's own values keeps its name free for it.
        let same = Change::Replace { brand: "Acme".into(), name: "White".into(), with: filament("Acme", "White", true) };
        assert!(apply(&library, &same).is_ok());

        let removed = apply(&library, &Change::Remove { brand: "Acme".into(), name: "Black".into() }).unwrap();
        assert_eq!(removed.filaments.len(), 1);
        let owned = apply(&library, &Change::SetOwned { brand: "acme".into(), name: "white".into(), owned: true }).unwrap();
        assert!(owned.filaments[1].owned);
        assert!(apply(&library, &Change::Remove { brand: "Acme".into(), name: "Teal".into() }).is_err());
    }

    #[test]
    fn a_reading_is_kept_and_taken_only_as_asked() {
        let library = library();
        let reading = Reading { td_mm: 3.7, color: [0x7a, 0x29, 0x38], taken: "2026-12-10T14:03:05Z".into(), line: "1,,,,3.7,7A2938".into() };
        let (brand, name) = ("Acme".to_string(), "White".to_string());
        let kept = apply(&library, &Change::Record { brand: brand.clone(), name: name.clone(), reading: reading.clone() }).unwrap();
        assert_eq!((kept.filaments[1].color, kept.filaments[1].readings.len()), ([10, 20, 30], 1));
        assert!(kept.same_for_planning(&library));
        // One reading is not enough to use; three that agree are.
        let use_it = Change::UseSettled { brand: brand.clone(), name: name.clone(), taken: Taken::ColorAndTd };
        let use_td = Change::UseSettled { brand: brand.clone(), name: name.clone(), taken: Taken::Td };
        assert!(apply(&kept, &use_it).is_err() && apply(&kept, &use_td).is_err());
        let mut more = kept.clone();
        for (td_mm, color) in [(3.8, [0x7b, 0x29, 0x38]), (11.1, [0x66, 0x5e, 0x96]), (3.7, [0x7a, 0x2a, 0x39])] {
            more.filaments[1].record(Reading { td_mm, color, ..reading.clone() });
        }
        let used = apply(&more, &use_td).unwrap();
        assert_eq!((used.filaments[1].color, used.filaments[1].td_mm, used.filaments[1].readings.len()), ([10, 20, 30], 3.7, 4));
        let used = apply(&more, &use_it).unwrap();
        assert_eq!((used.filaments[1].color, used.filaments[1].td_mm, used.filaments[1].readings.len()), ([0x7a, 0x29, 0x38], 3.7, 4));
        assert!(apply(&kept, &Change::Record { brand: "Acme".into(), name: "Teal".into(), reading: reading.clone() }).is_err());

        // A new filament's form is filled only once three readings agree.
        let mut form = Form::new_filament();
        form.take_reading(reading.clone());
        form.take_reading(Reading { td_mm: 11.1, color: [0x66, 0x5e, 0x96], ..reading.clone() });
        form.take_reading(Reading { td_mm: 3.8, ..reading.clone() });
        assert_eq!((form.color, form.td_mm), ([128; 3], 1.0), "not from one reading, nor two");
        form.take_reading(Reading { td_mm: 3.7, color: [0x7b, 0x29, 0x38], ..reading.clone() });
        assert_eq!((form.color, form.td_mm, form.readings.len()), ([0x7a, 0x29, 0x38], 3.7, 4));
    }

    #[test]
    fn better_values_are_taken_as_offered_all_or_none() {
        use photogen_io::start::Source;
        let library = library();
        let better = |name: &str, color: Option<[u8; 3]>, td: Option<(f64, Source)>| Better {
            brand: "Acme".into(),
            name: name.into(),
            color,
            td,
            published_as: None,
            measured: false,
        };
        let both = better("Black", Some([1, 2, 3]), Some((0.4, Source::Published)));
        let td_only = better("White", None, Some((4.2, Source::Meter)));
        let taken = apply(&library, &Change::TakeBetter(vec![both.clone(), td_only.clone()])).unwrap();
        let values = |l: &Library, at: usize| (l.filaments[at].color, l.filaments[at].td_mm);
        assert_eq!(values(&taken, 0), ([1, 2, 3], 0.4));
        // A TD alone leaves the color as it was.
        assert_eq!(values(&taken, 1), ([10, 20, 30], 4.2));
        assert_eq!(taken.filaments[1].owned, library.filaments[1].owned);
        // Only what is asked: the other filament is as it was.
        let one = apply(&library, &Change::TakeBetter(vec![td_only.clone()])).unwrap();
        assert_eq!((values(&one, 0), values(&one, 1)), (values(&library, 0), ([10, 20, 30], 4.2)));
        // A filament that is gone, or a TD no plan could use, refuses the
        // whole change, the others with it.
        let gone = better("Teal", None, Some((2.0, Source::Published)));
        let refused = apply(&library, &Change::TakeBetter(vec![both.clone(), gone])).unwrap_err();
        assert!(refused.contains("no Acme Teal"), "{refused}");
        assert!(apply(&library, &Change::TakeBetter(vec![better("White", None, Some((0.0, Source::Meter))), both])).is_err());
        assert!(apply(&library, &Change::TakeBetter(Vec::new())).is_err());
    }

    #[test]
    fn a_library_made_ones_own_takes_all_or_the_owned() {
        let library = library();
        assert_eq!(made_own(&library, false), library);
        assert_eq!(made_own(&library, true).filaments.len(), 1);
    }

    #[test]
    fn the_form_reads_its_color_from_hex_and_names_its_change() {
        let mut form = Form::editing(&filament("Acme", "White", false));
        assert_eq!(form.hex, "#0a141e");
        form.hex = "#ff8000".into();
        form.take_hex();
        assert_eq!(form.color, [255, 128, 0]);
        form.hex = "orange".into();
        form.take_hex();
        assert_eq!(form.color, [255, 128, 0], "what does not read as a color is not taken");
        form.name = " Orange ".into();
        let Change::Replace { name, with, .. } = form.change() else { panic!("editing replaces") };
        assert_eq!((name.as_str(), with.name.as_str()), ("White", "Orange"));
        assert!(matches!(Form::new_filament().change(), Change::Add(_)));
        assert!(matches(&filament("Polymaker", "Cotton White", true), "cotton pla"));
        assert!(!matches(&filament("Polymaker", "Cotton White", true), "black"));
    }
}
