//! Which filaments the print uses, which of them makes the base and which
//! must never be on top, and the settings the core is given for them. The
//! core takes the base and the covered filaments as positions in the set,
//! in the order the filaments were chosen.

use photogen_core::filament::{Filament, Library};
use photogen_core::job::{Mode, Settings};
use serde::{Deserialize, Serialize};

/// The filaments chosen, by label ("Brand Name"), so a choice survives
/// reloading the library or its calibration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// In the order chosen; the order the core numbers them in.
    pub chosen: Vec<String>,
    /// The base slab's filament; the first chosen when unset.
    pub base: Option<String>,
    /// Flat: filaments never to be a stack's top layer.
    pub cover: Vec<String>,
    /// Cutout: the border's filament; the core's choice, the lightest, when
    /// unset or no longer chosen.
    pub border: Option<String>,
}

/// A choice resolved against a library: what the core is given.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub set: Vec<Filament>,
    /// Position in `set` of the base filament.
    pub base: usize,
    /// Positions in `set` of the filaments never on top, in the set's order.
    pub cover: Vec<usize>,
    /// Position in `set` of the border's filament, if one is chosen.
    pub border: Option<usize>,
}

impl Choice {
    /// Resolves queries such as "charcoal black" against the library, in
    /// the order given, as the command line does.
    pub fn from_queries(library: &Library, queries: &[String], tools: usize) -> Result<Self, String> {
        let mut chosen: Vec<String> = Vec::new();
        for query in queries.iter().filter(|q| !q.trim().is_empty()) {
            let label = library.filaments[library.find(query).map_err(|e| e.to_string())?].label();
            if chosen.contains(&label) {
                return Err(format!("{label} is listed twice"));
            }
            chosen.push(label);
        }
        if chosen.len() > tools {
            return Err(format!("{} filaments but the printer has {tools} tools", chosen.len()));
        }
        Ok(Self { chosen, ..Self::default() })
    }

    pub fn is_chosen(&self, label: &str) -> bool {
        self.chosen.iter().any(|c| c == label)
    }

    pub fn is_base(&self, label: &str) -> bool {
        match &self.base {
            Some(base) if self.is_chosen(base) => base == label,
            _ => self.chosen.first().is_some_and(|first| first == label),
        }
    }

    pub fn is_covered(&self, label: &str) -> bool {
        self.cover.iter().any(|c| c == label)
    }

    /// Adds a filament at the end of the set if there is a tool free for
    /// it, or takes it out of the set (and off the base and cover lists).
    pub fn toggle(&mut self, label: &str, tools: usize) {
        if self.is_chosen(label) {
            self.chosen.retain(|c| c != label);
            self.cover.retain(|c| c != label);
            if self.base.as_deref() == Some(label) {
                self.base = None;
            }
            if self.border.as_deref() == Some(label) {
                self.border = None;
            }
        } else if self.chosen.len() < tools {
            self.chosen.push(label.to_string());
        }
    }

    pub fn set_base(&mut self, label: &str) {
        self.base = Some(label.to_string());
    }

    pub fn toggle_cover(&mut self, label: &str) {
        if self.is_covered(label) {
            self.cover.retain(|c| c != label);
        } else if self.is_chosen(label) {
            self.cover.push(label.to_string());
        }
    }

    /// Follows a filament whose brand or name changed from `old` to `new`.
    pub fn rename(&mut self, old: &str, new: &str) {
        for label in self.chosen.iter_mut().chain(self.cover.iter_mut()).chain(self.base.iter_mut()).chain(self.border.iter_mut()) {
            if label == old {
                *label = new.to_string();
            }
        }
    }

    /// Lets go of the filaments `library` no longer holds.
    pub fn forget_missing(&mut self, library: &Library) {
        let known = |label: &String| library.filaments.iter().any(|f| f.label() == *label);
        self.chosen.retain(known);
        self.cover.retain(known);
        self.base = self.base.take().filter(known);
        self.border = self.border.take().filter(known);
    }

    /// The set `labels`, `base` making its base, as a suggestion gives it.
    pub fn of_set(labels: Vec<String>, base: String) -> Self {
        Self { chosen: labels, base: Some(base), ..Self::default() }
    }

    /// The border's filament, if one is chosen and still in the set.
    pub fn border(&self) -> Option<&str> {
        self.border.as_deref().filter(|label| self.is_chosen(label))
    }

    /// Sets the border's filament; `None` leaves it to the core.
    pub fn set_border(&mut self, label: Option<&str>) {
        self.border = label.map(str::to_string);
    }

    /// Takes the base, covered and border filaments from positions in the
    /// set, as a saved settings file holds them.
    pub fn take_positions(&mut self, settings: &Settings) {
        if let Some(label) = self.chosen.get(settings.base) {
            self.base = Some(label.clone());
        }
        self.cover = settings.cover.iter().filter_map(|&i| self.chosen.get(i).cloned()).collect();
        self.border = settings.border_filament.and_then(|i| self.chosen.get(i).cloned());
    }

    /// The filaments of the set from `library`, with the base and covered
    /// filaments as positions in it. Covering applies only to flat prints.
    pub fn resolve(&self, library: &Library, mode: Mode) -> Result<Resolved, String> {
        if self.chosen.is_empty() {
            return Err("choose the filaments to print with".into());
        }
        let set = self
            .chosen
            .iter()
            .map(|label| {
                library
                    .filaments
                    .iter()
                    .find(|f| f.label() == *label)
                    .cloned()
                    .ok_or_else(|| format!("{label} is not in the library"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let base = self.chosen.iter().position(|c| self.is_base(c)).unwrap_or(0);
        let cover = match mode {
            Mode::Flat => (0..self.chosen.len()).filter(|&i| self.is_covered(&self.chosen[i])).collect(),
            Mode::Relief | Mode::RearLit => Vec::new(),
        };
        let border = self.border().and_then(|label| self.chosen.iter().position(|c| c == label));
        Ok(Resolved { set, base, cover, border })
    }
}

impl Resolved {
    /// The settings a plan is made with: the screen's, with this set's base,
    /// cover and border, texture only where it can be made, on a flat print
    /// with a depth map, a cutout only with a subject mask, the print
    /// sized by its subject only when it is cut out, and shadows lifted
    /// only with a shading map. A print lit from behind is never cut out
    /// or textured; its shadows are lifted as any print's.
    pub fn settings(&self, settings: &Settings, has_depth: bool, has_mask: bool, has_shading: bool) -> Settings {
        let textured = has_depth && settings.mode == Mode::Flat;
        let has_mask = has_mask && settings.mode != Mode::RearLit;
        Settings {
            shading_kept: if has_shading { settings.shading_kept } else { 1.0 },
            base: self.base,
            cover: self.cover.clone(),
            border_filament: self.border,
            texture_mm: if textured { settings.texture_mm } else { 0.0 },
            cutout: settings.cutout && has_mask,
            fit_to_subject: settings.fit_to_subject && settings.cutout && has_mask,
            ..settings.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        let filament = |name: &str| Filament {
            brand: "Acme".into(),
            name: name.into(),
            material: "PLA".into(),
            color: [128, 128, 128],
            td_mm: 1.0,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        Library { filaments: ["Black", "White", "Yellow", "Cyan", "Magenta"].map(filament).to_vec() }
    }

    fn queries(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn queries_resolve_in_the_order_given() {
        let library = library();
        let choice = Choice::from_queries(&library, &queries(&["cyan", "acme black", "white"]), 4).unwrap();
        assert_eq!(choice.chosen, ["Acme Cyan", "Acme Black", "Acme White"]);
        let resolved = choice.resolve(&library, Mode::Flat).unwrap();
        assert_eq!(resolved.set.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Cyan", "Black", "White"]);
        // The first chosen is the base until another is picked.
        assert_eq!(resolved.base, 0);

        assert!(Choice::from_queries(&library, &queries(&["black", "Acme Black"]), 4).is_err(), "twice");
        assert!(Choice::from_queries(&library, &queries(&["teal"]), 4).is_err(), "not there");
        assert!(Choice::from_queries(&library, &queries(&["black", "white", "yellow", "cyan", "magenta"]), 4).is_err());
    }

    #[test]
    fn base_and_cover_are_positions_in_the_set_as_chosen() {
        let library = library();
        let mut choice = Choice::default();
        for name in ["Acme Yellow", "Acme Black", "Acme White", "Acme Cyan"] {
            choice.toggle(name, 4);
        }
        // A fifth filament has no tool.
        choice.toggle("Acme Magenta", 4);
        assert_eq!(choice.chosen.len(), 4);

        choice.set_base("Acme Black");
        choice.toggle_cover("Acme Cyan");
        choice.toggle_cover("Acme White");
        let resolved = choice.resolve(&library, Mode::Flat).unwrap();
        assert_eq!((resolved.base, resolved.cover.clone()), (1, vec![2, 3]));
        // Relief covers nothing.
        assert!(choice.resolve(&library, Mode::Relief).unwrap().cover.is_empty());
        assert!(choice.resolve(&library, Mode::RearLit).unwrap().cover.is_empty());

        // Taking the base out of the set falls back to the first chosen, and
        // positions after it move down.
        choice.toggle("Acme Black", 4);
        let resolved = choice.resolve(&library, Mode::Flat).unwrap();
        assert_eq!((resolved.base, resolved.cover), (0, vec![1, 2]));
        assert!(choice.is_base("Acme Yellow"));

        let saved = Settings { base: 2, cover: vec![0, 7], border_filament: Some(1), ..Settings::default() };
        choice.take_positions(&saved);
        assert_eq!((choice.base.as_deref(), choice.cover.clone()), (Some("Acme Cyan"), vec!["Acme Yellow".to_string()]));
        assert_eq!(choice.border(), Some("Acme White"));
    }

    #[test]
    fn the_border_is_a_position_in_the_set_or_left_to_the_core() {
        let library = library();
        let mut choice = Choice::from_queries(&library, &queries(&["black", "white", "yellow"]), 4).unwrap();
        assert_eq!(choice.resolve(&library, Mode::Flat).unwrap().border, None);
        choice.set_border(Some("Acme Yellow"));
        assert_eq!(choice.resolve(&library, Mode::Flat).unwrap().border, Some(2));
        // Taking it out of the set leaves the border to the core again.
        choice.toggle("Acme Yellow", 4);
        assert_eq!(choice.resolve(&library, Mode::Flat).unwrap().border, None);
        choice.set_border(Some("Acme Black"));
        choice.set_border(None);
        assert_eq!(choice.border(), None);
    }

    #[test]
    fn a_choice_follows_its_filaments_through_changes_to_the_library() {
        let mut library = library();
        let mut choice = Choice::from_queries(&library, &queries(&["black", "white", "yellow"]), 4).unwrap();
        choice.set_base("Acme White");
        choice.toggle_cover("Acme White");
        choice.rename("Acme White", "Acme Snow");
        assert_eq!(choice.chosen, ["Acme Black", "Acme Snow", "Acme Yellow"]);
        assert!(choice.is_base("Acme Snow") && choice.is_covered("Acme Snow"));
        library.filaments[1].name = "Snow".into();
        library.filaments.remove(2);
        choice.forget_missing(&library);
        assert_eq!(choice.chosen, ["Acme Black", "Acme Snow"]);
        assert!(choice.resolve(&library, Mode::Flat).is_ok());
    }

    #[test]
    fn a_choice_the_library_cannot_meet_is_an_error_not_a_panic() {
        let choice = Choice { chosen: vec!["Other Teal".into()], ..Choice::default() };
        assert!(choice.resolve(&library(), Mode::Flat).is_err());
        assert!(Choice::default().resolve(&library(), Mode::Flat).is_err());
    }

    #[test]
    fn texture_and_cutout_are_asked_for_only_where_they_can_be_made() {
        let resolved = Resolved { set: library().filaments, base: 2, cover: vec![1], border: Some(3) };
        let settings = Settings { texture_mm: 0.8, cutout: true, ..Settings::default() };
        let planned = resolved.settings(&settings, true, true, false);
        assert_eq!((planned.base, planned.cover.clone(), planned.texture_mm), (2, vec![1], 0.8));
        assert_eq!((planned.cutout, planned.border_filament), (true, Some(3)));
        assert_eq!(resolved.settings(&settings, false, true, false).texture_mm, 0.0);
        assert!(!resolved.settings(&settings, true, false, false).cutout, "no mask");
        // A print is sized by its subject only when it is cut to it.
        let fitted = Settings { fit_to_subject: true, ..settings.clone() };
        assert!(resolved.settings(&fitted, true, true, false).fit_to_subject);
        assert!(!resolved.settings(&fitted, true, false, false).fit_to_subject, "no mask");
        assert!(!resolved.settings(&Settings { cutout: false, ..fitted }, true, true, false).fit_to_subject);
        let relief = Settings { mode: Mode::Relief, ..settings };
        assert_eq!(resolved.settings(&relief, true, true, false).texture_mm, 0.0);
        // A print lit from behind is not cut out or textured, and has
        // its shadows lifted as any print.
        let rear = Settings { mode: Mode::RearLit, shading_kept: 0.3, fit_to_subject: true, ..relief.clone() };
        let alone = resolved.settings(&rear, true, true, true);
        assert_eq!((alone.cutout, alone.fit_to_subject, alone.texture_mm, alone.shading_kept), (false, false, 0.0, 0.3));
        assert_eq!(resolved.settings(&rear, true, true, false).shading_kept, 1.0);
        // Shadows are lifted only when there is a shading map to lift them by.
        let lifted = Settings { shading_kept: 0.3, ..Settings::default() };
        assert_eq!(resolved.settings(&lifted, false, false, true).shading_kept, 0.3);
        assert_eq!(resolved.settings(&lifted, true, true, false).shading_kept, 1.0);
    }
}
