//! A chart for measuring filaments by the light they pass.
//!
//! The chart is a black plate the size of a light panel's holder, with a
//! grid of square wells. Each well holds one stack of filaments from the
//! bed up and nothing above it, so that lit from behind a well shows what
//! that stack alone passes. The black walls between wells keep one
//! patch's light out of the next, and the black border covers the holder's
//! slots.
//!
//! Those walls also take light out of a thick well: light spreads sideways
//! in a thick stack, and what reaches a wall is lost, where in a picture a
//! column gets as much back from its neighbours. The thick chart holds
//! only thick stacks, in wells wide enough that their middles are far from
//! any wall.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::export::{PrintVolume, VolumeLayer};
use crate::optics::{Optics, Passage};
use crate::recipe::EMPTY;

/// What a well is on the chart for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BacklitKind {
    /// One filament alone at some thickness: what optics are fitted to.
    Alone,
    /// The same thin white everywhere on the chart, to show how the light
    /// varies from place to place.
    Reference,
    /// A filament on a thin white carrier, or white of several thicknesses
    /// under a filament, as a rear-lit print would stack them.
    Carried,
    /// A filament under white, beside the well that has it on white. Two
    /// slabs pass the same light either way up and send different light
    /// back to the panel; the first layer being thicker, these two differ
    /// a little in their slabs as well.
    Turned,
    /// Two colored filaments over a thin white carrier.
    Mixed,
}

/// One well of the chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BacklitPatch {
    pub kind: BacklitKind,
    /// Filament of each printed layer from the bed up. The first is the
    /// first layer, which is thicker than the rest. Above the last there is
    /// no material.
    pub stack: Vec<u8>,
    /// Left, top, right, bottom in pixels; right and bottom exclusive.
    pub rect_px: [usize; 4],
}

impl BacklitPatch {
    /// The stack as runs of one filament: `(filament, layers)`, from the
    /// bed up.
    pub fn runs(&self) -> Vec<(usize, usize)> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for &f in &self.stack {
            match runs.last_mut() {
                Some((filament, layers)) if *filament == f as usize => *layers += 1,
                _ => runs.push((f as usize, 1)),
            }
        }
        runs
    }
}

/// Where the chart's wells are and what is in them: everything needed to
/// read the chart back from a photo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BacklitLayout {
    /// Size of the chart in pixels.
    pub width: usize,
    pub height: usize,
    pub pixel_mm: f64,
    pub first_layer_mm: f64,
    pub layer_height_mm: f64,
    /// Printed layers in the plate, the first layer included.
    pub layers: usize,
    /// Filament of the plate: its border and the walls between wells.
    pub frame: usize,
    pub patches: Vec<BacklitPatch>,
}

impl BacklitLayout {
    /// How thick `layers` printed layers are, the first layer included.
    pub fn thickness_mm(&self, layers: usize) -> f64 {
        match layers {
            0 => 0.0,
            n => self.first_layer_mm + (n - 1) as f64 * self.layer_height_mm,
        }
    }

    /// The layout as the file kept beside a printed chart, and back.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a layout holds nothing that cannot be written")
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        serde_json::from_str(json).map_err(|e| Error::InvalidPrint(format!("not a backlit chart's description: {e}")))
    }

    /// What a well's stack passes and turns back, by the filaments' optics.
    pub fn passage(&self, optics: &[Optics], patch: &BacklitPatch) -> Passage {
        let mut below = 0;
        patch.runs().into_iter().fold(Passage::clear(), |stack, (filament, layers)| {
            let thickness = self.thickness_mm(below + layers) - self.thickness_mm(below);
            below += layers;
            stack.topped_with(&optics[filament].layer_halves(thickness))
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BacklitChart {
    pub layout: BacklitLayout,
    pub volume: PrintVolume,
}

/// Which stacks a chart holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BacklitSet {
    /// Each filament alone from one layer to the plate's thickness, and
    /// thin stacks on white: what optics are fitted to.
    #[default]
    Stepped,
    /// Only stacks as tall as a rear-lit print's dark parts, few enough
    /// to be given wide wells.
    Thick,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BacklitConfig {
    pub set: BacklitSet,
    /// The holder's opening. The chart is made no larger, and up to a pixel
    /// smaller each way.
    pub width_mm: f64,
    pub height_mm: f64,
    /// The holder's slot. The plate is the most whole layers that fit.
    pub thickness_mm: f64,
    pub pixel_mm: f64,
    pub first_layer_mm: f64,
    pub layer_height_mm: f64,
    /// Side of each well.
    pub patch_px: usize,
    /// Width of the black walls between wells.
    pub wall_px: usize,
    /// The least black border around the wells: what the holder's slots
    /// cover, and some to spare for finding the chart's edge.
    pub border_mm: f64,
}

impl Default for BacklitConfig {
    fn default() -> Self {
        Self {
            set: BacklitSet::Stepped,
            width_mm: 144.5,
            height_mm: 96.5,
            thickness_mm: 2.8,
            pixel_mm: 0.4,
            first_layer_mm: 0.2,
            layer_height_mm: 0.08,
            patch_px: 20,
            wall_px: 4,
            border_mm: 6.0,
        }
    }
}

/// Layers of one filament alone that are worth a well each, the first
/// layer included: close together where thin, where most of the light is
/// lost, and up to the plate's whole thickness.
const ALONE: [usize; 8] = [1, 2, 3, 5, 7, 11, 17, 25];
/// Layers of thin white that carry other filaments, and of the white
/// reference wells.
const CARRIER: usize = 3;
const REFERENCE: usize = 5;
/// The fewest reference wells a chart may have and still show how the
/// light varies across it.
const FEWEST_REFERENCES: usize = 8;

/// The stacks to measure, as runs of `(filament, layers)` from the bed up,
/// for `filaments` filaments of which `black` is the plate's.
/// The thick chart's stacks: white alone from about a millimetre up, each
/// color on the base a rear-lit print stands on and on thick white, two
/// colors together, and the plate itself for the stray light.
fn thick_stacks(colors: &[usize], black: usize, white: usize, depth: usize) -> Vec<(BacklitKind, Vec<(usize, usize)>)> {
    use BacklitKind::*;
    let base = REFERENCE.min(depth);
    let mut out: Vec<_> = [11, 17, 25].into_iter().filter(|&n| n < depth).chain([depth]).map(|n| (Alone, vec![(white, n)])).collect();
    out.push((Alone, vec![(black, depth)]));
    for &f in colors {
        out.extend([8, 16].map(|n| (Carried, vec![(white, base), (f, n)])));
        out.push((Carried, vec![(white, base), (f, depth - base)]));
        out.extend([17, 25].map(|n| (Carried, vec![(white, n), (f, 8)])));
    }
    for (i, &under) in colors.iter().enumerate() {
        for &over in &colors[i + 1..] {
            out.push((Mixed, vec![(white, base), (under, (depth - base) / 2), (over, (depth - base) / 2)]));
            out.push((Mixed, vec![(white, 17), (under, 8), (over, 8)]));
        }
    }
    out
}

fn stacks(set: BacklitSet, filaments: usize, black: usize, white: usize, depth: usize) -> Vec<(BacklitKind, Vec<(usize, usize)>)> {
    use BacklitKind::*;
    let colors: Vec<usize> = (0..filaments).filter(|&f| f != black && f != white).collect();
    let fits = |runs: &Vec<(usize, usize)>| runs.iter().all(|r| r.1 > 0) && runs.iter().map(|r| r.1).sum::<usize>() <= depth;
    if set == BacklitSet::Thick {
        let mut out = thick_stacks(&colors, black, white, depth);
        out.retain(|(_, runs)| fits(runs));
        return out;
    }
    let mut out = Vec::new();
    for f in std::iter::once(white).chain(colors.iter().copied()) {
        let steps = ALONE.iter().copied().filter(|&n| n < depth).chain([depth]);
        out.extend(steps.map(|n| (Alone, vec![(f, n)])));
    }
    // Black passes too little to step: alone as the chart's zero, and a
    // layer or two on the carrier.
    out.push((Alone, vec![(black, 1)]));
    out.extend([1, 2].map(|n| (Carried, vec![(white, CARRIER), (black, n)])));
    for &f in &colors {
        out.extend([1, 2, 4, 8, 16].map(|n| (Carried, vec![(white, CARRIER), (f, n)])));
        out.extend([5, 11, 17, 25].map(|n| (Carried, vec![(white, n), (f, 4)])));
        for n in [4, 8] {
            out.push((Carried, vec![(white, 1 + n), (f, n)]));
            out.push((Turned, vec![(f, n), (white, 1 + n)]));
        }
    }
    for &under in &colors {
        for &over in colors.iter().filter(|&&f| f != under) {
            out.extend([(2, 2), (4, 4), (8, 8), (2, 8), (8, 2)].map(|(a, b)| (Mixed, vec![(white, CARRIER), (under, a), (over, b)])));
        }
    }
    out.retain(|(_, runs)| fits(runs));
    out
}

/// The chart for `filaments` filaments: `black` makes the plate and
/// `white` the carrier and the reference wells.
pub fn chart(filaments: usize, black: usize, white: usize, config: &BacklitConfig) -> Result<BacklitChart, Error> {
    let invalid = |message: &str| Err(Error::InvalidPrint(message.to_string()));
    if black >= filaments || white >= filaments || black == white {
        return invalid("the chart's black and white must be two of its filaments");
    }
    if config.patch_px == 0 || config.wall_px == 0 || config.pixel_mm <= 0.0 || config.layer_height_mm <= 0.0 {
        return invalid("the chart's wells, walls, pixels and layers must have a size");
    }
    if config.thickness_mm < config.first_layer_mm {
        return invalid("the chart is thinner than its first layer");
    }
    // A hair's allowance, so that a size that is a whole number of pixels
    // or layers is not rounded down by arithmetic.
    let whole = |length: f64, unit: f64| (length / unit + 1e-9).floor() as usize;
    let (width, height) = (whole(config.width_mm, config.pixel_mm), whole(config.height_mm, config.pixel_mm));
    let depth = 1 + whole(config.thickness_mm - config.first_layer_mm, config.layer_height_mm);
    let border = (config.border_mm / config.pixel_mm).ceil() as usize;
    let pitch = config.patch_px + config.wall_px;
    let across = |side: usize| side.saturating_sub(2 * border + config.wall_px) / pitch;
    let (columns, rows) = (across(width), across(height));

    let stacks = stacks(config.set, filaments, black, white, depth);
    let wells = columns * rows;
    if wells < stacks.len() + FEWEST_REFERENCES {
        return Err(Error::InvalidPrint(format!(
            "a chart of this size holds {wells} patches, and {filaments} filaments need {}: use fewer filaments at a time",
            stacks.len() + FEWEST_REFERENCES
        )));
    }
    let references = wells - stacks.len();
    let (left, top) = ((width - columns * pitch - config.wall_px) / 2, (height - rows * pitch - config.wall_px) / 2);

    let mut layers = vec![vec![black as u8; width * height]; depth];
    let mut patches = Vec::with_capacity(wells);
    let mut stacks = stacks.into_iter();
    for well in 0..wells {
        // Reference wells are spread evenly through the grid.
        let reference = (well + 1) * references / wells != well * references / wells;
        let (kind, runs) = match reference {
            true => (BacklitKind::Reference, vec![(white, REFERENCE.min(depth))]),
            false => stacks.next().expect("one stack for each well that is not a reference"),
        };
        let stack: Vec<u8> = runs.iter().flat_map(|&(f, n)| std::iter::repeat_n(f as u8, n)).collect();
        let x = left + config.wall_px + (well % columns) * pitch;
        let y = top + config.wall_px + (well / columns) * pitch;
        let rect_px = [x, y, x + config.patch_px, y + config.patch_px];
        for (z, cells) in layers.iter_mut().enumerate() {
            let filament = stack.get(z).copied().unwrap_or(EMPTY);
            for row in y..y + config.patch_px {
                cells[row * width + x..row * width + x + config.patch_px].fill(filament);
            }
        }
        patches.push(BacklitPatch { kind, stack, rect_px });
    }

    let layout = BacklitLayout {
        width,
        height,
        pixel_mm: config.pixel_mm,
        first_layer_mm: config.first_layer_mm,
        layer_height_mm: config.layer_height_mm,
        layers: depth,
        frame: black,
        patches,
    };
    let volume = PrintVolume {
        width,
        height,
        pixel_mm: config.pixel_mm,
        layers: layers
            .into_iter()
            .enumerate()
            .map(|(z, cells)| VolumeLayer { thickness_mm: if z == 0 { config.first_layer_mm } else { config.layer_height_mm }, cells })
            .collect(),
    };
    Ok(BacklitChart { layout, volume })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: usize = 0;
    const WHITE: usize = 1;

    fn made() -> BacklitChart {
        chart(4, BLACK, WHITE, &BacklitConfig::default()).unwrap()
    }

    #[test]
    fn the_chart_fits_the_holder_with_a_black_border_the_slots_can_cover() {
        let BacklitChart { layout, volume } = made();
        let config = BacklitConfig::default();
        let (width_mm, height_mm) = (layout.width as f64 * layout.pixel_mm, layout.height as f64 * layout.pixel_mm);
        assert!(width_mm <= config.width_mm && width_mm > config.width_mm - layout.pixel_mm);
        assert!(height_mm <= config.height_mm && height_mm > config.height_mm - layout.pixel_mm);
        assert!(volume.thickness_mm() <= config.thickness_mm + 1e-9 && volume.thickness_mm() > config.thickness_mm - config.layer_height_mm);
        assert!((volume.thickness_mm() - layout.thickness_mm(layout.layers)).abs() < 1e-9);
        for patch in &layout.patches {
            let [left, top, right, bottom] = patch.rect_px;
            let least = [left, top, layout.width - right, layout.height - bottom].into_iter().min().unwrap();
            assert!(least as f64 * layout.pixel_mm >= config.border_mm);
        }
    }

    #[test]
    fn each_well_holds_its_stack_and_nothing_above_it_in_a_black_plate() {
        let BacklitChart { layout, volume } = made();
        let mut well = vec![None; layout.width * layout.height];
        for (index, patch) in layout.patches.iter().enumerate() {
            let [left, top, right, bottom] = patch.rect_px;
            for y in top..bottom {
                for x in left..right {
                    assert_eq!(well[y * layout.width + x].replace(index), None, "wells overlap");
                }
            }
        }
        for (z, layer) in volume.layers.iter().enumerate() {
            for (cell, well) in layer.cells.iter().zip(&well) {
                let expected = match well {
                    Some(index) => layout.patches[*index].stack.get(z).copied().unwrap_or(EMPTY),
                    None => BLACK as u8,
                };
                assert_eq!(*cell, expected);
            }
        }
        assert_eq!(BacklitLayout::from_json(&layout.to_json()).unwrap(), layout);
        assert!(BacklitLayout::from_json("{}").is_err());
        // Wells do not touch: a wall of the plate stands between any two.
        let [_, _, right, _] = layout.patches[0].rect_px;
        assert!(layout.patches[1].rect_px[0] >= right + BacklitConfig::default().wall_px);
    }

    #[test]
    fn every_filament_is_stepped_alone_and_references_are_spread_over_the_chart() {
        let BacklitChart { layout, .. } = made();
        for filament in [WHITE, 2, 3] {
            let alone: Vec<usize> = layout
                .patches
                .iter()
                .filter(|p| p.kind == BacklitKind::Alone && p.runs()[0].0 == filament)
                .map(|p| p.stack.len())
                .collect();
            assert_eq!(alone, [1, 2, 3, 5, 7, 11, 17, 25, layout.layers]);
        }
        let references: Vec<&BacklitPatch> = layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference).collect();
        assert!(references.len() >= FEWEST_REFERENCES);
        assert!(references.iter().all(|p| p.runs() == [(WHITE, REFERENCE)]));
        // Some in each quarter of the chart.
        for (right, low) in [(false, false), (true, false), (false, true), (true, true)] {
            let here = references.iter().filter(|p| (p.rect_px[0] > layout.width / 2) == right && (p.rect_px[1] > layout.height / 2) == low);
            assert!(here.count() >= 2);
        }
        // Every stack is of the chart's filaments and no taller than the plate.
        assert!(layout.patches.iter().all(|p| p.stack.len() <= layout.layers && p.stack.iter().all(|&f| f < 4)));
    }

    #[test]
    fn a_filament_is_tried_under_white_as_well_as_on_it() {
        let BacklitChart { layout, .. } = made();
        let optics = [
            Optics { k: [50.0; 3], s: [5.0; 3], split: [0.0; 3] },
            Optics { k: [0.3; 3], s: [5.0; 3], split: [0.0; 3] },
            Optics { k: [3.0, 0.9, 0.1], s: [0.4, 0.7, 0.6], split: [0.0; 3] },
            Optics { k: [0.02, 0.2, 8.0], s: [0.5, 0.6, 1.0], split: [0.0; 3] },
        ];
        let mut pairs = 0;
        for (index, turned) in layout.patches.iter().enumerate().filter(|(_, p)| p.kind == BacklitKind::Turned) {
            // The well before a turned one, references aside, holds as many layers of each the other way up, less one.
            let straight = layout.patches[..index].iter().rev().find(|p| p.kind != BacklitKind::Reference).unwrap();
            let [(color, layers), (WHITE, over)] = turned.runs()[..] else { panic!("{:?}", turned.runs()) };
            assert_eq!(straight.runs(), [(WHITE, over), (color, layers)]);
            let (a, b) = (layout.passage(&optics, straight), layout.passage(&optics, turned));
            for c in 0..3 {
                assert!((a.t()[c] - b.t()[c]).abs() < 0.1, "nearly the same slabs pass nearly the same light");
            }
            assert!((a.r_bottom()[1] - b.r_bottom()[1]).abs() > 0.05);
            pairs += 1;
        }
        assert_eq!(pairs, 4);
        // A well of one filament passes what a layer of its thickness does.
        let alone = layout.patches.iter().find(|p| p.runs() == [(2, 5)]).unwrap();
        assert_eq!(layout.passage(&optics, alone).t(), optics[2].layer(0.2 + 4.0 * 0.08).t);
    }

    #[test]
    fn the_thick_chart_holds_only_thick_stacks_in_wide_wells() {
        let config = BacklitConfig { set: BacklitSet::Thick, patch_px: 40, ..BacklitConfig::default() };
        let BacklitChart { layout, .. } = chart(4, BLACK, WHITE, &config).unwrap();
        let references = layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference).count();
        assert!(references >= FEWEST_REFERENCES);
        for patch in layout.patches.iter().filter(|p| p.kind != BacklitKind::Reference) {
            assert!(layout.thickness_mm(patch.stack.len()) >= 1.0, "{:?}", patch.runs());
            assert_eq!(patch.rect_px[2] - patch.rect_px[0], 40);
        }
        let has = |runs: &[(usize, usize)]| layout.patches.iter().any(|p| p.runs() == runs);
        // White alone to the plate's thickness, a color to the top of the
        // base a print stands on, a color on thick white, both colors
        // together, and the plate itself, which shows the stray light.
        assert!(has(&[(WHITE, 33)]) && has(&[(WHITE, 5), (2, 28)]) && has(&[(WHITE, 25), (3, 8)]));
        assert!(has(&[(WHITE, 5), (2, 14), (3, 14)]) && has(&[(BLACK, 33)]));
        assert!(!has(&[(WHITE, 5), (3, 14), (2, 14)]), "two colors pass the same light in either order");
    }

    #[test]
    fn a_chart_too_small_for_its_filaments_is_refused() {
        let error = chart(6, BLACK, WHITE, &BacklitConfig::default()).unwrap_err();
        assert!(error.to_string().contains("use fewer filaments"), "{error}");
        assert!(chart(4, BLACK, BLACK, &BacklitConfig::default()).is_err());
    }
}
