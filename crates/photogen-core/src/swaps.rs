//! Prints of more filaments than the printer holds at once, by changing
//! the filament in some of its tools partway up.
//!
//! A printer holds a few filaments at any one height, not in total. Where
//! the layers that need one set of filaments lie wholly below the layers
//! that need another, the print can pause between them while the user
//! puts other filaments in. Objects on levels give such prints: each
//! level's colors lie in the few layers just above its own height, so a
//! level standing clear of everything below it can have filaments of its
//! own ([`slabs`] says what it stands on, and whether the printer can hold
//! what every layer needs). Whatever the plan, [`Schedule::plan`] reads
//! the finished print layer by layer and says which filament each tool
//! holds from which layer, with as few pauses as there can be.

use std::ops::Range;

use crate::export::{EMPTY, PrintVolume};
use crate::printer::{Kind, Printer};

/// The layers one level's colors lie in, and the filaments they are made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// Layers above the base slab at which the level's sheet stands, with
    /// no texture: its colors start here at the lowest.
    pub rise: usize,
    /// The layer its colors end below at the highest, texture included.
    pub top: usize,
    /// The filaments its colors are made of.
    pub filaments: Vec<u8>,
    /// The filament of its slab: what lies directly under its colors.
    pub base: u8,
}

/// A layer that needs more filaments at once than the printer holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Crowded {
    /// Layers above the base slab; the slab itself is `None`.
    pub layer: Option<usize>,
    /// The filaments it needs.
    pub filaments: Vec<u8>,
}

/// What each level stands on: the filament of every layer under its colors.
#[derive(Clone, Debug, PartialEq)]
pub struct Slabs {
    /// For each band, the filament of each layer below its rise, bottom
    /// first.
    pub under: Vec<Vec<u8>>,
    /// For each band, the layer from which what it stands on is its own
    /// base's filament, up to its rise; its rise where none of it is.
    pub from: Vec<usize>,
}

fn insert(set: &mut Vec<u8>, filament: u8) {
    if !set.contains(&filament) {
        set.push(filament);
    }
}

/// Decides what each level stands on, the ground (`bands[0]`) first, on a
/// printer holding `tools` filaments, with the filaments `always` needed in
/// every layer (a cutout's border).
///
/// A level whose base is the print's stands on the print's base all the
/// way. A level with another base stands on what the level below it stands
/// on, and then on a slab of its own base from as low as the printer can
/// hold that filament beside what those layers already need: the thicker
/// the slab, the less of what is under it shows through. Fails with the
/// first layer that needs more filaments than the printer holds: levels
/// with different filaments whose colors share layers.
pub fn slabs(bands: &[Band], always: &[u8], tools: usize) -> Result<Slabs, Crowded> {
    let mut order: Vec<usize> = (0..bands.len()).collect();
    order.sort_by_key(|&i| bands[i].rise);
    let colors_at = |z: usize| {
        let mut set = always.to_vec();
        for band in bands.iter().filter(|b| b.rise <= z && z < b.top) {
            for &f in &band.filaments {
                insert(&mut set, f);
            }
        }
        set
    };
    let mut under: Vec<Vec<u8>> = vec![Vec::new(); bands.len()];
    let mut done: Vec<usize> = Vec::new();
    for &i in &order {
        let band = &bands[i];
        // What the level below stands on, and then that level's own base.
        let mut column: Vec<u8> = match done.last() {
            Some(&below) => (0..band.rise).map(|z| under[below].get(z).copied().unwrap_or(bands[below].base)).collect(),
            None => vec![band.base; band.rise],
        };
        for z in (0..band.rise).rev() {
            if column[z] == band.base {
                continue;
            }
            let mut needed = colors_at(z);
            for &k in &done {
                if let Some(&f) = under[k].get(z) {
                    insert(&mut needed, f);
                }
            }
            insert(&mut needed, band.base);
            if needed.len() > tools {
                break;
            }
            column[z] = band.base;
        }
        under[i] = column;
        done.push(i);
    }
    let highest = bands.iter().map(|b| b.top).max().unwrap_or(0);
    for z in 0..highest {
        let mut needed = colors_at(z);
        for column in &under {
            if let Some(&f) = column.get(z) {
                insert(&mut needed, f);
            }
        }
        if needed.len() > tools {
            needed.sort_unstable();
            return Err(Crowded { layer: Some(z), filaments: needed });
        }
    }
    let from = bands
        .iter()
        .zip(&under)
        .map(|(band, column)| column.iter().rposition(|&f| f != band.base).map_or(0, |z| z + 1))
        .collect();
    Ok(Slabs { under, from })
}

/// The lowest that level `level` of `bands` can stand, the others left
/// where they are, for the printer to hold what every layer needs and for
/// the level to have at least `slab` layers of its own base under its
/// colors where its base is not what it would otherwise stand on. `None`
/// when no height up to `limit` layers does.
pub fn least_rise(bands: &[Band], level: usize, always: &[u8], tools: usize, slab: usize, limit: usize) -> Option<usize> {
    let span = bands[level].top - bands[level].rise;
    (0..=limit).find(|&rise| {
        let mut moved = bands.to_vec();
        moved[level].rise = rise;
        moved[level].top = rise + span;
        slabs(&moved, always, tools).is_ok_and(|slabs| {
            let own = rise - slabs.from[level];
            let on_another = slabs.under[level].iter().any(|&f| f != bands[level].base);
            !on_another || own >= slab.min(rise)
        })
    })
}

/// The filaments in each layer of a print, base slab included, in order.
pub fn used(volume: &PrintVolume) -> Vec<Vec<u8>> {
    volume
        .layers
        .iter()
        .map(|layer| {
            let mut seen = [false; 256];
            for &f in &layer.cells {
                seen[usize::from(f)] = true;
            }
            (0..EMPTY).filter(|&f| seen[usize::from(f)]).collect()
        })
        .collect()
}

/// What the printer's tools hold from one layer until the next stage.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// The first layer printed with these filaments, counted as the print
    /// volume's layers are, the base slab first. Every stage after the
    /// first starts with a pause before this layer.
    pub from_layer: usize,
    /// The filament each tool holds, or nothing where the stage has no use
    /// for the tool.
    pub holds: Vec<Option<u8>>,
}

/// A filament to put in a tool at a pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub tool: usize,
    /// What the tool held until now, if anything.
    pub out: Option<u8>,
    pub put_in: u8,
}

/// The layers through which one filament stays in one tool: what one part
/// of the exported print is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holding {
    pub filament: u8,
    pub tool: usize,
    /// The print volume's layers, the base slab first.
    pub layers: Range<usize>,
    /// The stage it is first held in.
    pub stage: usize,
}

/// Which filament each tool holds through a print, in stages with a pause
/// between each and the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    pub stages: Vec<Stage>,
    /// How many layers the print has, the base slab one of them.
    pub layers: usize,
}

impl Schedule {
    /// Plans what `tools` tools hold for a print whose layers need the
    /// filaments `used`, bottom first, pausing as few times as can be.
    ///
    /// Each stage runs from its pause up through as many layers as the
    /// tools can hold the filaments of together, so no plan has fewer
    /// pauses. A filament numbered below `tools` goes in the tool of its
    /// own number where that is free, so that a print of no more filaments
    /// than tools is loaded in the order they were given; at a pause the
    /// filament that leaves is one the stage does not use, the one needed
    /// again latest. Fails with the first layer that alone needs more
    /// filaments than there are tools.
    pub fn plan(used: &[Vec<u8>], tools: usize) -> Result<Self, Crowded> {
        let mut stages: Vec<Stage> = Vec::new();
        let mut holds: Vec<Option<u8>> = vec![None; tools];
        let mut z = 0;
        while z < used.len() {
            let mut needed: Vec<u8> = Vec::new();
            let mut end = z;
            while end < used.len() {
                let mut with = needed.clone();
                for &f in &used[end] {
                    insert(&mut with, f);
                }
                if with.len() > tools {
                    break;
                }
                needed = with;
                end += 1;
            }
            if end == z {
                return Err(Crowded { layer: z.checked_sub(1), filaments: used[z].clone() });
            }
            // The layer each filament is next needed in from the end of
            // this stage; never, for one that is not.
            let next_use = |f: u8| (end..used.len()).find(|&layer| used[layer].contains(&f)).unwrap_or(usize::MAX);
            let mut missing: Vec<u8> = needed.iter().copied().filter(|f| !holds.contains(&Some(*f))).collect();
            // Those with a tool of their own number first, so that none of
            // them finds it taken by another newcomer.
            missing.sort_by_key(|&f| (usize::from(f) >= tools, f));
            for f in missing {
                let free = |tool: usize| holds[tool].is_none_or(|held| !needed.contains(&held));
                let own = usize::from(f);
                let tool = if own < tools && holds[own].is_none() {
                    own
                } else if let Some(empty) = (0..tools).find(|&t| holds[t].is_none()) {
                    empty
                } else {
                    (0..tools)
                        .filter(|&t| free(t))
                        .max_by_key(|&t| (holds[t].map_or(usize::MAX, next_use), std::cmp::Reverse(t)))
                        .expect("fewer filaments needed than tools leaves one to give up")
                };
                holds[tool] = Some(f);
            }
            stages.push(Stage { from_layer: z, holds: holds.clone() });
            z = end;
        }
        Ok(Self { stages, layers: used.len() })
    }

    /// Whether the print is loaded once, each filament in the tool of its
    /// own number: as a print with no more filaments than tools always is.
    pub fn as_given(&self) -> bool {
        self.stages.len() <= 1
            && self.stages.iter().all(|stage| stage.holds.iter().enumerate().all(|(tool, held)| held.is_none_or(|f| usize::from(f) == tool)))
    }

    /// How many times the print pauses for filaments to be changed.
    pub fn pauses(&self) -> usize {
        self.stages.len().saturating_sub(1)
    }

    /// The filaments to put in at the pause before `stage`; none for the
    /// first, which is how the printer is loaded to start with.
    pub fn changes(&self, stage: usize) -> Vec<Change> {
        let Some(before) = stage.checked_sub(1).and_then(|s| self.stages.get(s)) else { return Vec::new() };
        let Some(now) = self.stages.get(stage) else { return Vec::new() };
        (0..now.holds.len())
            .filter_map(|tool| match (before.holds[tool], now.holds[tool]) {
                (out, Some(put_in)) if out != Some(put_in) => Some(Change { tool, out, put_in }),
                _ => None,
            })
            .collect()
    }

    /// Every stretch of layers through which a filament stays in one tool,
    /// by filament and then from the bottom. A filament that is in one tool
    /// for the whole print has one, covering every layer.
    pub fn holdings(&self) -> Vec<Holding> {
        let mut holdings: Vec<Holding> = Vec::new();
        for (s, stage) in self.stages.iter().enumerate() {
            let until = self.stages.get(s + 1).map_or(self.layers, |next| next.from_layer);
            for (tool, held) in stage.holds.iter().enumerate() {
                let Some(filament) = *held else { continue };
                match holdings.iter_mut().find(|h| h.filament == filament && h.tool == tool && h.layers.end == stage.from_layer) {
                    Some(holding) => holding.layers.end = until,
                    None => holdings.push(Holding { filament, tool, layers: stage.from_layer..until, stage: s }),
                }
            }
        }
        // A filament in one tool throughout is held from the first layer
        // to the last, whenever it was first needed.
        for i in 0..holdings.len() {
            let alone = holdings.iter().filter(|h| h.filament == holdings[i].filament).count() == 1;
            let kept = self.stages[holdings[i].stage..].iter().all(|stage| stage.holds[holdings[i].tool] == Some(holdings[i].filament));
            let free_before = self.stages[..holdings[i].stage].iter().all(|stage| stage.holds[holdings[i].tool].is_none());
            if alone && kept && free_before {
                holdings[i].layers = 0..self.layers;
                holdings[i].stage = 0;
            }
        }
        holdings.sort_by_key(|h| (h.filament, h.layers.start));
        holdings
    }

    /// The tool that holds `filament` while `layer` is printed.
    pub fn tool_of(&self, filament: u8, layer: usize) -> Option<usize> {
        let stage = self.stages.iter().rev().find(|stage| stage.from_layer <= layer)?;
        stage.holds.iter().position(|&held| held == Some(filament))
    }
}

/// Where the slicer reads pauses from in a 3MF: the file Bambu Studio,
/// OrcaSlicer and their forks keep a plate's pauses and color changes in.
pub const PAUSES_PATH: &str = "Metadata/custom_gcode_per_layer.xml";

/// One pause of a print, as the person printing it needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pause {
    /// How high the print stands when it pauses, in mm.
    pub height_mm: f64,
    /// The top, in mm, of the first layer printed after it: the height the
    /// slicer shows for the layer a pause is added to.
    pub next_top_mm: f64,
    /// The slicer's number for that layer, the first layer being 1.
    pub layer_number: usize,
    /// The filaments to change: the tool, what comes out and what goes in.
    pub changes: Vec<(usize, Option<String>, String)>,
}

/// What to load, and what to change at each pause, for a print whose tools
/// change filament or are not loaded in the order its filaments were
/// given: the sheet the person printing it follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub printer: Printer,
    /// The filament each tool starts with, by tool.
    pub start: Vec<(usize, String)>,
    pub pauses: Vec<Pause>,
    /// How many filaments the print uses in all.
    pub filaments: usize,
}

impl Sheet {
    /// The sheet for `schedule` over `volume`, whose filaments are called
    /// `labels`, sliced with a first layer of `first_layer_mm`.
    pub fn of(schedule: &Schedule, volume: &PrintVolume, labels: &[String], printer: &Printer, first_layer_mm: f64) -> Self {
        let mut heights = vec![0.0];
        for layer in &volume.layers {
            heights.push(heights[heights.len() - 1] + layer.thickness_mm);
        }
        let label = |f: u8| labels.get(usize::from(f)).cloned().unwrap_or_else(|| format!("filament {}", f + 1));
        let start = schedule.stages.first().map_or_else(Vec::new, |stage| {
            stage.holds.iter().enumerate().filter_map(|(tool, held)| held.map(|f| (tool, label(f)))).collect()
        });
        let pauses = (1..schedule.stages.len())
            .map(|s| {
                let from = schedule.stages[s].from_layer;
                let (height_mm, next_top_mm) = (heights[from], heights[from + 1]);
                let thin = next_top_mm - height_mm;
                // The first layer, then whole layers up to the pause.
                let below = if height_mm <= 1e-9 { 0 } else { 1 + ((height_mm - first_layer_mm) / thin).round().max(0.0) as usize };
                let changes = schedule.changes(s).into_iter().map(|c| (c.tool, c.out.map(label), label(c.put_in))).collect();
                Pause { height_mm, next_top_mm, layer_number: below + 1, changes }
            })
            .collect();
        let mut used: Vec<u8> = schedule.stages.iter().flat_map(|stage| stage.holds.iter().flatten().copied()).collect();
        used.sort_unstable();
        used.dedup();
        Self { printer: printer.clone(), start, pauses, filaments: used.len() }
    }

    /// What holds a filament on this printer, in the sheet's words.
    fn place(&self) -> &'static str {
        match self.printer.kind {
            Kind::Toolchanger => "toolhead",
            Kind::FedNozzle => "slot",
        }
    }

    /// The pauses as the slicer reads them from a 3MF ([`PAUSES_PATH`]):
    /// each at the top of the first layer printed after it, since the
    /// slicer pauses before the layer whose top it is given.
    pub fn pauses_xml(&self) -> String {
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<custom_gcodes_per_layer>\n<plate>\n<plate_info id=\"1\"/>\n");
        for pause in &self.pauses {
            let what: Vec<String> = pause.changes.iter().map(|(tool, _, put_in)| format!("{}: {put_in}", tool + 1)).collect();
            let message = format!("Change filament, by the slicer's filament numbers. {}", what.join("; "))
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;");
            xml.push_str(&format!(
                "<layer top_z=\"{:.4}\" type=\"1\" extruder=\"1\" color=\"\" extra=\"{message}\" gcode=\"\"/>\n",
                pause.next_top_mm
            ));
        }
        xml.push_str("<mode value=\"MultiExtruder\"/>\n</plate>\n</custom_gcodes_per_layer>\n");
        xml
    }

    /// One line for each pause, as a plan's report gives them: its height
    /// and what changes, by the slicer's filament numbers.
    pub fn pause_lines(&self) -> Vec<String> {
        self.pauses
            .iter()
            .enumerate()
            .map(|(i, pause)| {
                let changes: Vec<String> = pause
                    .changes
                    .iter()
                    .map(|(tool, out, put_in)| match out {
                        Some(out) => format!("{} from {out} to {put_in}", tool + 1),
                        None => format!("{} takes {put_in}", tool + 1),
                    })
                    .collect();
                format!(
                    "Pause {} of {}, with the print {:.2} mm tall, by the slicer's filament numbers: {}",
                    i + 1,
                    self.pauses.len(),
                    pause.height_mm,
                    changes.join("; ")
                )
            })
            .collect()
    }

    /// The sheet as plain text, to print with the plan and to keep beside
    /// the exported file. Filaments are called by the slicer's numbers for
    /// them, which each part's name carries too: which toolhead or slot
    /// each number prints from is chosen when the print is sent, and need
    /// not be the one of the same number.
    pub fn text(&self) -> String {
        let place = self.place();
        let times = |n: usize| if n == 1 { "once".to_string() } else { format!("{n} times") };
        let mapping = format!(
            "The numbers below are the slicer's filament numbers, which each part's name carries too. Which {place} each \
             one prints from is yours to choose when you send the print, where the printer has you match the slicer's \
             filaments to its {place}s: any {place} will do for any number"
        );
        let mut text = match self.pauses.len() {
            0 => format!(
                "Loading this print\n\n\
                 Its filaments are not numbered in the slicer in the order they were given. {mapping}.\n\n\
                 In the slicer, each with its filament's profile:\n"
            ),
            pauses => format!(
                "Changing filaments during this print\n\n\
                 It uses {} filaments and the {} holds {}, so it pauses {} for you to change some of them.\n\n\
                 {mapping}. Note which {place} you gave each, since every change below is made at the {place} its \
                 number was given.\n\n\
                 To start with, in the slicer, each with its filament's profile, and loaded in the {place} you give it:\n",
                self.filaments,
                self.printer.name,
                self.printer.filaments,
                times(pauses)
            ),
        };
        for (tool, label) in &self.start {
            text.push_str(&format!("  filament {}: {label}\n", tool + 1));
        }
        if self.pauses.is_empty() {
            text.push_str("\nEach part of the file is named for its filament and its number in the slicer.\n");
            return text;
        }
        for (i, pause) in self.pauses.iter().enumerate() {
            text.push_str(&format!(
                "\nPause {}, with the print {:.2} mm tall, before layer {} (the layer whose top is at {:.2} mm):\n",
                i + 1,
                pause.height_mm,
                pause.layer_number,
                pause.next_top_mm
            ));
            for (tool, out, put_in) in &pause.changes {
                match out {
                    Some(out) => text.push_str(&format!("  filament {}: take out {out}, put in {put_in}\n", tool + 1)),
                    None => text.push_str(&format!("  filament {}: put in {put_in}\n", tool + 1)),
                }
            }
            text.push_str(&format!("  Each at the {place} its number was given. Leave the others as they are, then resume.\n"));
        }
        text.push_str(
            "\nIn the slicer:\n\
             - The file carries the pauses for Snapmaker Orca and OrcaSlicer, which read them when the file is opened as a \
             project (File > Open Project, or dropped on an empty plate), not when it is imported as geometry only. \
             Bambu Studio leaves them out of a file it did not write.\n\
             - After slicing, look for each pause on the preview's vertical layer slider. Where one is missing, move the \
             slider to the layer whose height is given above as its top, right-click the slider's handle (or its +) and \
             choose \"Add pause\". The print pauses before that layer.\n\
             - Each part is named for its filament, its number in the slicer and the pause it starts or ends at. Two \
             parts with one number are what is printed with it before and after a pause.\n\
             - Keep the prime tower on: the first lines printed after a change go there.\n",
        );
        text.push_str(match self.printer.kind {
            Kind::Toolchanger => {
                "\nAt the printer:\n\
                 - At each pause, unload and load the toolheads those numbers were given, from the printer's own \
                 screen, and let the loading run until the new color comes out clean. Then resume.\n\
                 - The printer has to keep the match between the slicer's numbers and its toolheads through the pause. \
                 On the Snapmaker U1, users report that \"Auto Mapping Filament\" should be off so that toolheads are \
                 not matched again when a spool changes.\n\
                 - The slicer does not know a filament was changed, so it shows the first one's color for both, and \
                 uses its temperatures: change between filaments that print alike.\n\
                 - On the Snapmaker U1, by its firmware's configuration, a pause parks the head, keeps the bed hot and \
                 lets the nozzles cool, and resuming heats them again; users report unloading and loading while paused \
                 from the screen's filament page. One print of this project's has been through it on a U1: it paused \
                 where planned, its toolheads were unloaded and loaded while paused, and the match held afterwards.\n"
            }
            Kind::FedNozzle => {
                "\nAt the printer:\n\
                 - A printer that feeds one nozzle from a filament changer has to let you change the spool in a slot \
                 while it is paused, and keep the match between the slicer's numbers and its slots. Users of Bambu \
                 Lab's printers report that loading and unloading are not offered during a pause, and that the amount \
                 purged at the next change is the one worked out for the slot's first filament. This has not been \
                 tried by this project: try it on a small print first.\n"
            }
        });
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(rise: usize, filaments: &[u8], base: u8) -> Band {
        Band { rise, top: rise + 5, filaments: filaments.to_vec(), base }
    }

    #[test]
    fn a_level_clear_of_the_ground_stands_on_a_slab_of_its_own_base() {
        // The ground's four filaments fill the printer through its five
        // color layers; the level's own base can only come in above them.
        let bands = [band(0, &[0, 1, 2, 3], 0), band(12, &[4, 5, 6, 7], 4)];
        let slabs = slabs(&bands, &[], 4).unwrap();
        assert_eq!(slabs.from, [0, 5]);
        assert_eq!(slabs.under[1], [0, 0, 0, 0, 0, 4, 4, 4, 4, 4, 4, 4]);
        assert!(slabs.under[0].is_empty());
        // With the print's own base it stands on that all the way.
        let shared = [band(0, &[0, 1, 2, 3], 0), band(12, &[0, 5, 6, 7], 0)];
        assert_eq!(super::slabs(&shared, &[], 4).unwrap().under[1], [0; 12]);
        // A ground of three filaments leaves a tool for the level's base
        // from the first layer.
        let room = [band(0, &[0, 1, 2], 0), band(12, &[4, 5, 6, 7], 4)];
        assert_eq!(super::slabs(&room, &[], 4).unwrap().from, [0, 0]);
    }

    #[test]
    fn levels_whose_colors_share_layers_must_fit_the_printer_together() {
        // Three layers up, the level's colors start among the ground's.
        let bands = [band(0, &[0, 1, 2, 3], 0), band(3, &[0, 1, 4, 5], 0)];
        assert_eq!(slabs(&bands, &[], 4), Err(Crowded { layer: Some(3), filaments: vec![0, 1, 2, 3, 4, 5] }));
        assert!(slabs(&bands, &[], 6).is_ok());
        // Sharing all but one filament, and the ground using three, they fit.
        let close = [band(0, &[0, 1, 2], 0), band(3, &[0, 1, 4], 0)];
        assert!(slabs(&close, &[], 4).is_ok());
        // A border's filament is needed in every layer.
        assert!(slabs(&close, &[7], 4).is_err());
        // The least the level can stand: clear of the ground's five layers,
        // and with three layers of slab where its base is its own.
        assert_eq!(least_rise(&bands, 1, &[], 4, 0, 100), Some(5));
        let own = [band(0, &[0, 1, 2, 3], 0), band(3, &[4, 5, 6, 7], 4)];
        assert_eq!(least_rise(&own, 1, &[], 4, 3, 100), Some(8));
        assert_eq!(least_rise(&own, 1, &[], 4, 0, 100), Some(5));
        assert_eq!(least_rise(&own, 1, &[], 3, 0, 100), None);
    }

    #[test]
    fn a_third_level_stands_on_what_the_one_below_it_does() {
        let bands = [band(0, &[0, 1, 2, 3], 0), band(10, &[4, 5, 6, 7], 4), band(20, &[8, 9, 10, 11], 8)];
        let slabs = slabs(&bands, &[], 4).unwrap();
        // The print's base, then the second level's from where it could
        // come in, then its own above the second level's colors.
        let column: Vec<u8> = [vec![0; 5], vec![4; 10], vec![8; 5]].concat();
        assert_eq!(slabs.under[2], column);
        assert_eq!(slabs.from, [0, 5, 15]);
    }

    #[test]
    fn a_print_within_its_tools_is_loaded_once_in_the_order_given() {
        let used = vec![vec![0], vec![0, 2, 3], vec![1, 3]];
        let schedule = Schedule::plan(&used, 4).unwrap();
        assert_eq!(schedule.stages, [Stage { from_layer: 0, holds: vec![Some(0), Some(1), Some(2), Some(3)] }]);
        assert_eq!((schedule.pauses(), schedule.changes(0), schedule.changes(1)), (0, vec![], vec![]));
        let holdings = schedule.holdings();
        assert_eq!(holdings.len(), 4);
        assert!(holdings.iter().enumerate().all(|(i, h)| (h.filament, h.tool, h.layers.clone()) == (i as u8, i, 0..3)));
        // A filament that is never used takes no tool.
        let three = Schedule::plan(&[vec![0, 1, 3]], 4).unwrap();
        assert_eq!(three.stages[0].holds, [Some(0), Some(1), None, Some(3)]);
    }

    #[test]
    fn one_pause_changes_the_tools_the_next_stage_needs() {
        // The base slab, the ground's colors, then a level's slab of its
        // own base and its colors, which keep the ground's white.
        let mut used = vec![vec![0]];
        used.extend(vec![vec![0, 1, 2, 3]; 5]);
        used.extend(vec![vec![4]; 3]);
        used.extend(vec![vec![1, 4, 5, 6]; 5]);
        let schedule = Schedule::plan(&used, 4).unwrap();
        assert_eq!(schedule.pauses(), 1);
        // The pause comes before the first layer the tools as loaded
        // cannot print, and everything the rest needs goes in at once.
        assert_eq!(schedule.stages[1].from_layer, 6);
        assert_eq!(schedule.stages[1].holds, [Some(4), Some(1), Some(5), Some(6)]);
        let change = |tool, out, put_in| Change { tool, out: Some(out), put_in };
        assert_eq!(schedule.changes(1), [change(0, 0, 4), change(2, 2, 5), change(3, 3, 6)]);
        // The white stays in its tool for the whole print; the others are
        // each held below the pause or above it.
        let held: Vec<(u8, usize, Range<usize>)> = schedule.holdings().into_iter().map(|h| (h.filament, h.tool, h.layers)).collect();
        assert_eq!(held, [(0, 0, 0..6), (1, 1, 0..14), (2, 2, 0..6), (3, 3, 0..6), (4, 0, 6..14), (5, 2, 6..14), (6, 3, 6..14)]);
        assert_eq!(schedule.tool_of(4, 7), Some(0));

        // The sheet for it: a 1 mm base, then 0.08 mm layers on a 0.2 mm
        // first layer, so the pause is with the print 1.40 mm tall, before
        // the slicer's seventeenth layer.
        let layers = used
            .iter()
            .enumerate()
            .map(|(z, filaments)| crate::export::VolumeLayer { thickness_mm: if z == 0 { 1.0 } else { 0.08 }, cells: filaments.clone() })
            .collect();
        let volume = PrintVolume { width: 4, height: 1, pixel_mm: 0.4, layers };
        let labels: Vec<String> = ["Black", "White", "Yellow", "Cyan", "Red <1>", "Blue", "Green"].map(String::from).to_vec();
        let sheet = Sheet::of(&schedule, &volume, &labels, &Printer::default(), 0.2);
        assert_eq!(sheet.filaments, 7);
        assert_eq!(sheet.start, [(0, "Black".to_string()), (1, "White".into()), (2, "Yellow".into()), (3, "Cyan".into())]);
        let [pause] = sheet.pauses.as_slice() else { panic!("one pause") };
        assert!((pause.height_mm - 1.4).abs() < 1e-9 && (pause.next_top_mm - 1.48).abs() < 1e-9);
        assert_eq!(pause.layer_number, 17);
        assert_eq!(pause.changes[0], (0, Some("Black".to_string()), "Red <1>".to_string()));
        let xml = sheet.pauses_xml();
        assert!(xml.contains(r#"<layer top_z="1.4800" type="1" extruder="1" color="" extra="Change filament, by the slicer's filament numbers. 1: Red &lt;1&gt;; 3: Blue; 4: Green" gcode=""/>"#), "{xml}");
        let text = sheet.text();
        assert!(text.contains("It uses 7 filaments and the Snapmaker U1 holds 4, so it pauses once"), "{text}");
        assert!(text.contains("  filament 2: White\n"));
        assert!(text.contains("Pause 1, with the print 1.40 mm tall, before layer 17 (the layer whose top is at 1.48 mm):\n  filament 1: take out Black, put in Red <1>\n"));
        // The numbers are the slicer's, and the toolhead for each is the
        // user's to choose when sending the print.
        assert!(text.contains("Which toolhead each one prints from is yours to choose when you send the print"), "{text}");
        assert!(text.contains("  Each at the toolhead its number was given. Leave the others as they are, then resume.\n"), "{text}");
        assert_eq!(sheet.pause_lines(), ["Pause 1 of 1, with the print 1.40 mm tall, by the slicer's filament numbers: 1 from Black to Red <1>; 3 from Yellow to Blue; 4 from Cyan to Green"]);
        let fed = Sheet { printer: Printer { kind: Kind::FedNozzle, ..Printer::default() }, ..sheet.clone() };
        assert!(fed.text().contains("Each at the slot its number was given."));

        // A print that never pauses, with a filament in a tool that is not
        // of its number, still has to be loaded as its sheet says.
        let used = vec![vec![0], vec![0, 1, 5]];
        let once = Schedule::plan(&used, 4).unwrap();
        assert!(once.pauses() == 0 && !once.as_given());
        let volume = PrintVolume { layers: volume.layers[..2].to_vec(), ..volume };
        let text = Sheet::of(&once, &volume, &labels, &Printer::default(), 0.2).text();
        assert!(text.starts_with("Loading this print") && !text.contains("Pause") && !text.contains("At the printer"), "{text}");
        assert!(text.contains("  filament 3: Blue\n"), "{text}");
        assert_eq!(schedule.tool_of(2, 7), None);
    }

    #[test]
    fn a_filament_that_changes_tools_is_held_in_stretches() {
        let used = vec![vec![0, 1], vec![2, 3], vec![0, 1], vec![4, 5]];
        let schedule = Schedule::plan(&used, 2).unwrap();
        assert_eq!(schedule.pauses(), 3);
        let of = |f: u8| -> Vec<(usize, Range<usize>)> {
            schedule.holdings().into_iter().filter(|h| h.filament == f).map(|h| (h.tool, h.layers)).collect()
        };
        assert_eq!(of(0), [(0, 0..1), (0, 2..3)]);
        assert_eq!(of(4), [(0, 3..4)]);
        // More filaments in one layer than tools cannot be scheduled.
        assert_eq!(Schedule::plan(&[vec![0], vec![0, 1, 2]], 2), Err(Crowded { layer: Some(0), filaments: vec![0, 1, 2] }));
        assert_eq!(Schedule::plan(&[vec![0, 1, 2]], 2).unwrap_err().layer, None);
    }
}
