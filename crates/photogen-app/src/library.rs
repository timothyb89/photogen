//! Changing the filament library from the screen: what may be changed,
//! where a change is written, and the change itself. The rules are the
//! command line's (`photogen library`): one filament per brand and name,
//! every filament checked, HueForge's files only ever read.

use std::path::PathBuf;

use photogen_core::color::{parse_hex, to_hex};
use photogen_core::filament::{Filament, Library};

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
            changed.filaments[at] = Filament { measured: library.filaments[at].measured, ..with.clone() };
        }
        Change::Remove { brand, name } => {
            changed.filaments.remove(find(brand, name)?);
        }
        Change::SetOwned { brand, name, owned } => changed.filaments[find(brand, name)?].owned = *owned,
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
            error: None,
        }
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
