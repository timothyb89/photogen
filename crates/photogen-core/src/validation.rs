//! A printable chart for checking how well measured optics predict mixes.
//!
//! The calibration chart shows each filament alone over black and white.
//! What a print depends on is something it never shows: several filaments
//! stacked. This chart prints a spread of such stacks, chosen to cover the
//! colors the model says they make, so that a photo of it tests those
//! predictions directly.
//!
//! The layout also carries what reading a photo needs. A dark frame makes
//! the outline easy to find, white and black patches are repeated across
//! the grid to show the lighting and the glare, and a strip along the
//! bottom shows each tool's filament next to its number.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::calibration::{Canvas, Chart, Layout, Patch, PatchKind, PatchMeasurement, predict_patch};
use crate::color::{Lab, delta_e, dist2, linear_to_oklab};
use crate::optics::Optics;

#[derive(Clone, Debug, PartialEq)]
pub struct ValidationConfig {
    /// Patches across and down. Every third one in both directions is a
    /// white reference, so sizes of the form 3n + 1 put references in all
    /// four corners.
    pub columns: usize,
    pub rows: usize,
    /// Thin layers above the base.
    pub depth: usize,
    /// Layers in the stacks that imitate flat prints.
    pub flat_layers: usize,
    /// Tallest of the stacks that imitate relief prints, in layers.
    pub tall_layers: usize,
    /// Share of the mixed patches given to flat-style stacks.
    pub flat_share: f64,
    pub patch_px: usize,
    /// White border between the frame and the patches.
    pub margin_px: usize,
    /// Width of the dark frame around the chart.
    pub frame_px: usize,
    pub layer_height_mm: f64,
    pub base_thickness_mm: f64,
    pub pixel_mm: f64,
}

impl Default for ValidationConfig {
    fn default() -> Self {
        Self {
            columns: 13,
            rows: 7,
            depth: 20,
            flat_layers: 5,
            tall_layers: 16,
            flat_share: 0.6,
            patch_px: 20,
            margin_px: 5,
            frame_px: 5,
            layer_height_mm: 0.08,
            base_thickness_mm: 1.0,
            pixel_mm: 0.4,
        }
    }
}

/// Reflectance assumed for whatever the chart will lie on, when predicting
/// colors to choose patches by. It barely shows through the base.
const ASSUMED_BEHIND: f64 = 0.8;

/// Slab thicknesses, in layers, that relief-style stacks are built from.
const SLAB_LAYERS: [usize; 7] = [1, 2, 3, 4, 6, 8, 12];

/// Most slabs in a relief-style stack.
const MAX_SLABS: usize = 3;

/// More candidate stacks than this is taken as a sign of a mistake in the
/// request rather than worked through.
const MAX_CANDIDATES: usize = 400_000;

/// Digits 1 to 9 as 3 x 5 bitmaps, top row first, leftmost pixel in the
/// highest bit.
pub(crate) const DIGITS: [[u8; 5]; 9] = [
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Every way to fill `layers` layers from `filaments` filaments that uses
/// more than one of them.
fn flat_stacks(filaments: usize, layers: usize) -> Vec<Vec<u8>> {
    let mut stacks = Vec::new();
    let mut stack = vec![0u8; layers];
    loop {
        if stack.iter().any(|&f| f != stack[0]) {
            stacks.push(stack.clone());
        }
        let Some(digit) = stack.iter().position(|&f| (f as usize) + 1 < filaments) else { break };
        stack[digit] += 1;
        stack[..digit].fill(0);
    }
    stacks
}

/// Stacks of two or three slabs of different filaments, taller than
/// `shortest` layers and no taller than `tallest`, that do not start with
/// `backing` (which would only be more backing).
fn tall_stacks(filaments: usize, backing: usize, shortest: usize, tallest: usize) -> Vec<Vec<u8>> {
    fn extend(stack: &mut Vec<u8>, slabs: usize, filaments: usize, limits: [usize; 2], out: &mut Vec<Vec<u8>>) {
        if slabs >= 2 && stack.len() > limits[0] {
            out.push(stack.clone());
        }
        if slabs == MAX_SLABS {
            return;
        }
        let below = stack.last().copied();
        let height = stack.len();
        for f in (0..filaments as u8).filter(|&f| Some(f) != below) {
            for layers in SLAB_LAYERS.into_iter().filter(|&n| height + n <= limits[1]) {
                stack.resize(height + layers, f);
                extend(stack, slabs + 1, filaments, limits, out);
                stack.truncate(height);
            }
        }
    }
    let mut out = Vec::new();
    // Seeding the stack with the backing keeps it from being the first
    // slab; the seed is removed again below.
    let mut stack = vec![backing as u8];
    extend(&mut stack, 0, filaments, [shortest + 1, tallest + 1], &mut out);
    out.into_iter().map(|s| s[1..].to_vec()).collect()
}

/// Picks `count` of `candidates` that are as far as possible from `taken`
/// and from each other, one at a time, adding them to `taken`.
fn farthest(candidates: &[Lab], taken: &mut Vec<Lab>, count: usize) -> Vec<usize> {
    let mut nearest: Vec<f32> =
        candidates.iter().map(|&c| taken.iter().map(|&t| dist2(c, t)).fold(f32::MAX, f32::min)).collect();
    let mut picked = Vec::with_capacity(count);
    for _ in 0..count.min(candidates.len()) {
        let Some(best) = (0..candidates.len()).max_by(|&a, &b| nearest[a].total_cmp(&nearest[b]).then(b.cmp(&a)))
        else {
            break;
        };
        if nearest[best] <= 0.0 {
            break;
        }
        picked.push(best);
        taken.push(candidates[best]);
        for (distance, &c) in nearest.iter_mut().zip(candidates) {
            *distance = distance.min(dist2(c, candidates[best]));
        }
    }
    picked
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Lays out a validation chart for filaments with the given optics, of which
/// `black` and `white` (indices) serve as backings, references and frame.
pub fn chart(optics: &[Optics], black: usize, white: usize, config: &ValidationConfig) -> Result<Chart, Error> {
    let invalid = |why: &str| Err(Error::InvalidPrint(format!("validation chart: {why}")));
    let filaments = optics.len();
    if filaments > DIGITS.len() || black >= filaments || white >= filaments || black == white {
        return invalid("black and white must be two different filaments among 2-9");
    }
    if config.columns < 4 || config.rows < 4 || config.patch_px == 0 || config.frame_px == 0 {
        return invalid("the chart needs at least 4 x 4 patches, and a patch and frame size");
    }
    if config.flat_layers < 2 || config.flat_layers >= config.depth || config.tall_layers >= config.depth {
        return invalid("mixed stacks need at least 2 layers and must leave room for backing beneath them");
    }
    if !(config.layer_height_mm > 0.0 && config.base_thickness_mm > 0.0 && config.pixel_mm > 0.0) {
        return invalid("dimensions must be positive");
    }
    if (filaments as f64).powi(config.flat_layers as i32) > MAX_CANDIDATES as f64 {
        return invalid("too many filaments and layers to choose flat-style stacks from");
    }

    let edge = config.frame_px + config.margin_px;
    let patch = config.patch_px;
    let width = 2 * edge + config.columns * patch;
    // Below the grid, a strip as tall as a patch for the tool swatches.
    let strip_top = edge + config.rows * patch + config.margin_px;
    let height = strip_top + patch + edge;
    let glyph = (patch * 3 / 20).max(1);
    let entry = 3 * glyph + glyph + patch + 3 * glyph;
    if filaments * entry > config.columns * patch {
        return invalid("too many filaments for the tool strip; add columns");
    }

    let mut layout = Layout {
        width,
        height,
        pixel_mm: config.pixel_mm,
        layer_height_mm: config.layer_height_mm,
        base_thickness_mm: config.base_thickness_mm,
        base: white,
        patches: Vec::new(),
    };
    let on_backing = |backing: usize, top: &[u8]| -> Vec<u8> {
        let mut stack = vec![backing as u8; config.depth - top.len()];
        stack.extend_from_slice(top);
        stack
    };
    let color = |stack: &[u8]| -> Lab {
        let probe = Patch { kind: PatchKind::Flat, stack: stack.to_vec(), rect_px: [0; 4] };
        linear_to_oklab(predict_patch(optics, &layout, &probe, ASSUMED_BEHIND).map(|v| v as f32))
    };

    // The grid: references on a lattice, mixes everywhere else.
    let cells: Vec<(usize, usize)> = (0..config.rows).flat_map(|r| (0..config.columns).map(move |c| (r, c))).collect();
    let reference = |&(r, c): &(usize, usize)| match (r % 3, c % 3) {
        (0, 0) => Some(white),
        (1, 1) => Some(black),
        _ => None,
    };
    let free: Vec<(usize, usize)> = cells.iter().copied().filter(|cell| reference(cell).is_none()).collect();
    let flat_count = (free.len() as f64 * config.flat_share.clamp(0.0, 1.0)).round() as usize;

    let mut taken: Vec<Lab> = [white, black].iter().map(|&f| color(&on_backing(f, &[]))).collect();
    let mut mixes: Vec<(PatchKind, Vec<u8>)> = Vec::new();
    let flat: Vec<Vec<u8>> = [black, white]
        .iter()
        .flat_map(|&backing| flat_stacks(filaments, config.flat_layers).into_iter().map(move |top| (backing, top)))
        .map(|(backing, top)| on_backing(backing, &top))
        .collect();
    let colors: Vec<Lab> = flat.iter().map(|s| color(s)).collect();
    for i in farthest(&colors, &mut taken, flat_count) {
        mixes.push((PatchKind::Flat, flat[i].clone()));
    }
    let tall: Vec<Vec<u8>> = [black, white]
        .iter()
        .flat_map(|&backing| {
            tall_stacks(filaments, backing, config.flat_layers, config.tall_layers).into_iter().map(move |top| (backing, top))
        })
        .map(|(backing, top)| on_backing(backing, &top))
        .collect();
    if tall.len() > MAX_CANDIDATES {
        return invalid("too many filaments to choose relief-style stacks from");
    }
    let colors: Vec<Lab> = tall.iter().map(|s| color(s)).collect();
    for i in farthest(&colors, &mut taken, free.len() - mixes.len()) {
        mixes.push((PatchKind::Tall, tall[i].clone()));
    }

    // Spread the mixes over the free cells in a fixed scrambled order, so
    // that neither kind is bunched in one part of the chart where an error
    // in reading the light would fall on it alone.
    let mut stride = ((free.len() as f64 * 0.618) as usize).max(1);
    while gcd(stride, free.len()) != 1 {
        stride += 1;
    }
    let mut assigned: Vec<Option<(PatchKind, Vec<u8>)>> = vec![None; free.len()];
    for (i, mix) in mixes.into_iter().enumerate() {
        assigned[i * stride % free.len()] = Some(mix);
    }
    let mut assigned = assigned.into_iter();
    for cell in &cells {
        let (kind, stack) = match reference(cell) {
            Some(filament) => (PatchKind::Reference, on_backing(filament, &[])),
            // A cell left over when there are too few distinct mixes to go
            // round becomes one more white reference.
            None => assigned.next().flatten().unwrap_or((PatchKind::Reference, on_backing(white, &[]))),
        };
        let (left, top) = (edge + cell.1 * patch, edge + cell.0 * patch);
        layout.patches.push(Patch { kind, stack, rect_px: [left, top, left + patch, top + patch] });
    }

    let mut canvas = Canvas::new(width, height, config.depth, white);
    let solid = |filament: usize| vec![filament as u8; config.depth];
    let frame = config.frame_px;
    for rect in [[0, 0, width, frame], [0, height - frame, width, height], [0, 0, frame, height], [width - frame, 0, width, height]] {
        canvas.fill(rect, &solid(black));
    }
    // The tool strip: each tool's number, then a patch of its filament.
    for (tool, digit) in DIGITS.iter().enumerate().take(filaments) {
        let left = edge + tool * entry;
        let glyph_top = strip_top + (patch.saturating_sub(5 * glyph)) / 2;
        for (row, bits) in digit.iter().enumerate() {
            for column in (0..3).filter(|column| bits & (0b100 >> column) != 0) {
                let (x, y) = (left + column * glyph, glyph_top + row * glyph);
                canvas.fill([x, y, x + glyph, y + glyph], &solid(black));
            }
        }
        let swatch = left + 4 * glyph;
        layout.patches.push(Patch {
            kind: PatchKind::Swatch,
            stack: solid(tool),
            rect_px: [swatch, strip_top, swatch + patch, strip_top + patch],
        });
    }
    for patch in &layout.patches {
        canvas.fill(patch.rect_px, &patch.stack);
    }
    let volume = canvas.into_volume(&layout);
    Ok(Chart { layout, volume })
}

/// A chart's layout together with the filaments it was made for, as saved
/// next to the print file so that a photo of the print can be read later
/// whatever has happened to the library or the calibration since.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartFile {
    /// "Brand Name" of each filament, in tool order.
    pub filaments: Vec<String>,
    pub layout: Layout,
}

/// Whether a layout's patches fit its size and its list of filaments. A
/// chart's patches are all `level`, the same number of layers; patches read
/// from a printed photo need not be.
fn check_layout(filaments: &[String], layout: &Layout, level: bool) -> Result<(), String> {
    let depth = layout.patches.first().map_or(0, |p| p.stack.len());
    let sound = |p: &Patch| {
        let [left, top, right, bottom] = p.rect_px;
        (p.stack.len() == depth || !level)
            && p.stack.iter().all(|&f| (f as usize) < filaments.len())
            && left < right
            && top < bottom
            && right <= layout.width
            && bottom <= layout.height
    };
    if (level && depth == 0) || layout.base >= filaments.len() || !layout.patches.iter().all(sound) {
        return Err("patches do not fit the chart or its filaments".into());
    }
    if !(layout.pixel_mm > 0.0 && layout.layer_height_mm > 0.0 && layout.base_thickness_mm > 0.0) {
        return Err("dimensions must be positive".into());
    }
    Ok(())
}

impl ChartFile {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("plain data always serializes")
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        let invalid = |why: String| Error::InvalidPrint(format!("chart file: {why}"));
        let file: Self = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| invalid(e.to_string()))?;
        check_layout(&file.filaments, &file.layout, true).map_err(invalid)?;
        Ok(file)
    }
}

/// What a photo of a printed chart measured, saved so that charts can be
/// fitted together later without their photos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReadingFile {
    /// "Brand Name" of each filament, in the chart's tool order.
    pub filaments: Vec<String>,
    pub layout: Layout,
    /// Reflectance the paper under the print was taken to have.
    pub paper_reflectance: f64,
    /// Measured reflectance of each of the layout's patches, in order.
    pub reflectance: Vec<[f64; 3]>,
}

impl ReadingFile {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("plain data always serializes")
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        let invalid = |why: String| Error::InvalidPrint(format!("reading file: {why}"));
        let file: Self = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| invalid(e.to_string()))?;
        check_layout(&file.filaments, &file.layout, false).map_err(invalid)?;
        if file.reflectance.len() != file.layout.patches.len() {
            return Err(invalid("one measurement is needed per patch".into()));
        }
        let finite = file.reflectance.iter().flatten().all(|v| v.is_finite()) && file.paper_reflectance.is_finite();
        if !finite {
            return Err(invalid("measurements must be numbers".into()));
        }
        Ok(file)
    }

    /// The measurements paired with their patches.
    pub fn measurements(&self) -> Vec<PatchMeasurement> {
        self.layout
            .patches
            .iter()
            .zip(&self.reflectance)
            .map(|(patch, &reflectance)| PatchMeasurement { patch: patch.clone(), reflectance })
            .collect()
    }
}

/// One patch as measured and as the model predicts it.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchResult {
    pub patch: Patch,
    /// Measured reflectance, after anchoring.
    pub measured: [f64; 3],
    pub predicted: [f64; 3],
    /// Color difference between the two.
    pub delta_e: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Validation {
    /// Factor applied to each channel of every measurement so that the
    /// chart's white references match the model. It takes out differences
    /// in exposure and white balance between this photo and the one the
    /// optics were measured from, which say nothing about mixing.
    pub anchor: [f64; 3],
    pub results: Vec<PatchResult>,
}

fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The factor per channel that brings the measured references of the
/// chart's base filament onto what `optics` predicts for them.
pub fn anchor(optics: &[Optics], layout: &Layout, measurements: &[PatchMeasurement], behind: f64) -> [f64; 3] {
    std::array::from_fn(|c| {
        let ratios: Vec<f64> = measurements
            .iter()
            .filter(|m| m.patch.kind == PatchKind::Reference && m.patch.uniform() == Some(layout.base))
            .filter(|m| m.reflectance[c] > 0.0)
            .map(|m| predict_patch(optics, layout, &m.patch, behind)[c] / m.reflectance[c])
            .collect();
        middle(ratios).unwrap_or(1.0)
    })
}

/// Compares every measured patch with what `optics` predicts for it, the
/// measurements first scaled by `anchor`.
pub fn validate(
    optics: &[Optics],
    layout: &Layout,
    measurements: &[PatchMeasurement],
    behind: f64,
    anchor: [f64; 3],
) -> Validation {
    let lab = |v: [f64; 3]| linear_to_oklab(v.map(|c| c.max(0.0) as f32));
    let results = measurements
        .iter()
        .map(|m| {
            let measured: [f64; 3] = std::array::from_fn(|c| m.reflectance[c] * anchor[c]);
            let predicted = predict_patch(optics, layout, &m.patch, behind);
            PatchResult { patch: m.patch.clone(), measured, predicted, delta_e: delta_e(lab(measured), lab(predicted)) }
        })
        .collect();
    Validation { anchor, results }
}

/// Tools whose swatch looks like another tool's filament, as
/// `(tool, looks like)`: a sign that the filaments were loaded in a
/// different order from the one the chart was made for.
pub fn misplaced_tools(optics: &[Optics], layout: &Layout, validation: &Validation, behind: f64) -> Vec<(usize, usize)> {
    let lab = |v: [f64; 3]| linear_to_oklab(v.map(|c| c.max(0.0) as f32));
    let swatches: Vec<&PatchResult> = validation.results.iter().filter(|r| r.patch.kind == PatchKind::Swatch).collect();
    let expected: Vec<Lab> = (0..optics.len())
        .map(|f| {
            let depth = swatches.first().map_or(1, |s| s.patch.stack.len());
            let probe = Patch { kind: PatchKind::Swatch, stack: vec![f as u8; depth], rect_px: [0; 4] };
            lab(predict_patch(optics, layout, &probe, behind))
        })
        .collect();
    let mut misplaced = Vec::new();
    for swatch in swatches {
        let Some(tool) = swatch.patch.uniform() else { continue };
        let seen = lab(swatch.measured);
        let nearest = (0..expected.len()).min_by(|&a, &b| dist2(seen, expected[a]).total_cmp(&dist2(seen, expected[b])));
        // Only a clearly better match counts: filaments of similar color
        // are not told apart by a small margin.
        if let Some(other) = nearest.filter(|&o| o != tool && 4.0 * dist2(seen, expected[o]) < dist2(seen, expected[tool])) {
            misplaced.push((tool, other));
        }
    }
    misplaced
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::tests::{CORNERS, PAPER, filaments, photograph};
    use crate::capture::{CaptureOptions, read_chart};
    use crate::optics::EstimateParams;

    fn set() -> Vec<Optics> {
        filaments(&EstimateParams::default(), 1.0)
    }

    #[test]
    fn flat_stacks_are_every_mixed_filling() {
        let stacks = flat_stacks(3, 2);
        assert_eq!(stacks.len(), 9 - 3);
        assert!(stacks.contains(&vec![2, 0]) && stacks.contains(&vec![0, 2]) && !stacks.contains(&vec![1, 1]));
    }

    #[test]
    fn tall_stacks_are_slabs_within_the_height_limits() {
        let stacks = tall_stacks(3, 0, 5, 16);
        assert!(!stacks.is_empty());
        for stack in &stacks {
            let patch = Patch { kind: PatchKind::Tall, stack: stack.clone(), rect_px: [0; 4] };
            let runs = patch.runs();
            assert!(stack.len() > 5 && stack.len() <= 16, "{stack:?}");
            assert!((2..=MAX_SLABS).contains(&runs.len()), "{stack:?}");
            assert!(runs[0].0 != 0 && runs.iter().all(|r| SLAB_LAYERS.contains(&r.1)), "{stack:?}");
        }
        assert!(stacks.contains(&[vec![1; 4], vec![2; 8]].concat()));
        let mut unique = stacks.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), stacks.len());
    }

    #[test]
    fn farthest_points_spread_out_and_skip_duplicates() {
        let candidates: Vec<Lab> = [0.1, 0.5, 0.52, 0.9, 0.1].iter().map(|&l| [l, 0.0, 0.0]).collect();
        let mut taken = vec![[0.0, 0.0, 0.0]];
        assert_eq!(farthest(&candidates, &mut taken, 2), [3, 1]);
        assert_eq!(taken.len(), 3);
        // Asking for more than there are distinct colors stops early.
        assert_eq!(farthest(&candidates, &mut vec![[0.0; 3]], 9).len(), 4);
    }

    #[test]
    fn layout_has_references_mixes_frame_and_swatches() {
        let config = ValidationConfig::default();
        let chart = chart(&set(), 1, 0, &config).unwrap();
        let layout = &chart.layout;
        assert_eq!((layout.width, layout.height), (280, 185));
        let count = |kind| layout.patches.iter().filter(|p| p.kind == kind).count();
        assert_eq!(count(PatchKind::Reference), 15 + 8);
        assert_eq!(count(PatchKind::Flat), 41);
        assert_eq!(count(PatchKind::Tall), 27);
        assert_eq!(count(PatchKind::Swatch), 4);
        // White references sit in all four corners of the grid.
        for (row, column) in [(0, 0), (0, 12), (6, 0), (6, 12)] {
            let patch = &layout.patches[row * 13 + column];
            assert_eq!((patch.kind, patch.uniform()), (PatchKind::Reference, Some(0)));
        }
        // No mix is printed twice, and each is a real mix.
        let mut mixes: Vec<&Vec<u8>> =
            layout.patches.iter().filter(|p| matches!(p.kind, PatchKind::Flat | PatchKind::Tall)).map(|p| &p.stack).collect();
        assert!(mixes.iter().all(|s| s.len() == 20));
        mixes.sort();
        mixes.dedup();
        assert_eq!(mixes.len(), 68);
        // Both kinds reach the top and bottom halves of the grid.
        for kind in [PatchKind::Flat, PatchKind::Tall] {
            let rows: Vec<usize> = layout.patches.iter().filter(|p| p.kind == kind).map(|p| p.rect_px[1]).collect();
            assert!(rows.iter().any(|&y| y < 60) && rows.iter().any(|&y| y > 110), "{kind:?}");
        }

        // The volume matches the patches, is framed in black over a white
        // base, and has the tool numbers drawn in black.
        let column = |x: usize, y: usize| -> Vec<u8> { chart.volume.layers[1..].iter().map(|l| l.cells[y * 280 + x]).collect() };
        for patch in &layout.patches {
            assert_eq!(column(patch.rect_px[0], patch.rect_px[1]), patch.stack);
        }
        assert!(chart.volume.layers[0].cells.iter().all(|&f| f == 0));
        for (x, y) in [(0, 0), (279, 184), (2, 90), (140, 182)] {
            assert_eq!(column(x, y), vec![1; 20]);
        }
        assert_eq!(column(7, 7), vec![0; 20]);
        let strip: Vec<u8> = (10..22).map(|x| chart.volume.layers[20].cells[162 * 280 + x]).collect();
        assert!(strip.contains(&1) && strip.contains(&0), "{strip:?}");
    }

    #[test]
    fn rejects_bad_requests() {
        let config = ValidationConfig::default();
        assert!(chart(&set(), 0, 0, &config).is_err());
        assert!(chart(&set(), 0, 4, &config).is_err());
        assert!(chart(&set(), 1, 0, &ValidationConfig { columns: 3, ..config.clone() }).is_err());
        assert!(chart(&set(), 1, 0, &ValidationConfig { flat_layers: 20, ..config.clone() }).is_err());
        let many: Vec<Optics> = set().into_iter().cycle().take(8).collect();
        assert!(chart(&many, 1, 0, &ValidationConfig { columns: 7, ..config }).is_err());
    }

    #[test]
    fn chart_file_round_trips_and_rejects_nonsense() {
        let chart = chart(&set(), 1, 0, &ValidationConfig::default()).unwrap();
        let file = ChartFile { filaments: ["A W", "A K", "A C", "A Y"].map(String::from).to_vec(), layout: chart.layout };
        assert_eq!(ChartFile::from_json(&file.to_json()).unwrap(), file);
        let mut short = file.clone();
        short.filaments.pop();
        assert!(ChartFile::from_json(&short.to_json()).is_err());
        let mut outside = file.clone();
        outside.layout.patches[0].rect_px[2] = 9999;
        assert!(ChartFile::from_json(&outside.to_json()).is_err());
        assert!(ChartFile::from_json("{}").is_err());
    }

    #[test]
    fn reading_file_round_trips_and_needs_a_measurement_per_patch() {
        let chart = chart(&set(), 1, 0, &ValidationConfig::default()).unwrap();
        let reflectance: Vec<[f64; 3]> = (0..chart.layout.patches.len()).map(|i| [i as f64 / 100.0, 0.5, 0.25]).collect();
        let file = ReadingFile {
            filaments: ["A W", "A K", "A C", "A Y"].map(String::from).to_vec(),
            layout: chart.layout,
            paper_reflectance: 0.84,
            reflectance,
        };
        let back = ReadingFile::from_json(&file.to_json()).unwrap();
        assert_eq!(back, file);
        let measurements = back.measurements();
        assert_eq!(measurements.len(), file.layout.patches.len());
        assert_eq!((&measurements[3].patch, measurements[3].reflectance), (&file.layout.patches[3], [0.03, 0.5, 0.25]));
        let mut short = file.clone();
        short.reflectance.pop();
        assert!(ReadingFile::from_json(&short.to_json()).is_err());
        let mut unknown = file.clone();
        unknown.filaments.truncate(2);
        assert!(ReadingFile::from_json(&unknown.to_json()).is_err());
        // Patches read from a printed photo differ in height, down to bare base.
        let mut uneven = file.clone();
        uneven.layout.patches[0].stack.truncate(3);
        uneven.layout.patches[1].stack.clear();
        assert_eq!(ReadingFile::from_json(&uneven.to_json()).unwrap(), uneven);
    }

    #[test]
    fn a_photo_of_the_chart_validates_the_optics_it_was_printed_with() {
        let truth = set();
        let chart = chart(&truth, 1, 0, &ValidationConfig::default()).unwrap();
        let layout = &chart.layout;
        let reading = read_chart(&photograph(&chart, &truth), &CORNERS, layout, &CaptureOptions::default()).unwrap();

        let exact = validate(&truth, layout, &reading.measurements, PAPER, anchor(&truth, layout, &reading.measurements, PAPER));
        assert!(exact.anchor.iter().all(|a| (a - 1.0).abs() < 0.01), "{:?}", exact.anchor);
        let worst = exact.results.iter().map(|r| r.delta_e).fold(0.0, f32::max);
        assert!(worst < 1.0, "worst {worst}");
        assert!(misplaced_tools(&truth, layout, &exact, PAPER).is_empty());

        // Optics that hide faster than the truth predict the mixes badly.
        let wrong = filaments(&EstimateParams { hiding_fraction: 0.05, hiding_contrast: 0.3, ..Default::default() }, 1.0);
        let off = validate(&wrong, layout, &reading.measurements, PAPER, anchor(&wrong, layout, &reading.measurements, PAPER));
        let mean = |v: &Validation| {
            let mixes: Vec<f32> =
                v.results.iter().filter(|r| matches!(r.patch.kind, PatchKind::Flat | PatchKind::Tall)).map(|r| r.delta_e).collect();
            mixes.iter().sum::<f32>() / mixes.len() as f32
        };
        assert!(mean(&off) > 5.0 * mean(&exact).max(0.2), "{} vs {}", mean(&off), mean(&exact));

        // Cyan and yellow loaded the wrong way round is noticed.
        let swapped = [truth[0], truth[1], truth[3], truth[2]];
        let seen = validate(&swapped, layout, &reading.measurements, PAPER, exact.anchor);
        assert_eq!(misplaced_tools(&swapped, layout, &seen, PAPER), [(2, 3), (3, 2)]);
    }
}
