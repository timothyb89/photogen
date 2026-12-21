//! Plans a print that is looked at with a light behind it.
//!
//! Every pixel is a column that starts with a few layers of one filament,
//! the carrier (a white), which hides the light's own shape, and goes on
//! with more of it and then with the other filaments, each as one slab.
//! Columns differ in height. What a column shows is the light it passes,
//! against what the bare carrier layers pass, which the eye takes for
//! white: tone comes from how thick the column is and color from what is
//! in it. The print lies bed side to the light, so the carrier diffuses
//! the light before the colors and the colors stay sharp.

use std::collections::HashMap;

use crate::Error;
use crate::color::{Lab, Rgb, delta_e, linear_to_oklab};
use crate::export::{PrintVolume, VolumeLayer};
use crate::filament::Filament;
use crate::optics::{EstimateParams, LayerRt, Passage};
use crate::par::map_range;
use crate::raster::LinearImage;
use crate::recipe::EMPTY;

/// The most columns one set of filaments may offer. Five filaments in 28
/// layers make about 240,000.
const MOST_COLUMNS: u64 = 2_000_000;

/// How much of a color difference one layer that differs from a
/// neighbouring pixel's is worth, at a smoothness of 1.
const NEIGHBOUR_COST: f32 = 0.05;

/// How a rear-lit print is built and lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RearLitOptions {
    /// Height of the first layer, which the slicer prints thicker.
    pub first_layer_mm: f64,
    pub layer_height_mm: f64,
    /// Layers of the carrier under every pixel, the first layer among them:
    /// enough to hide the lamps behind the print.
    pub base_layers: usize,
    /// The tallest a column may be, in layers, the base among them.
    pub layers: usize,
    /// The share of the light a column turns back that the panel returns.
    pub panel_return: f64,
    /// How strongly a pixel is held to its neighbours' columns; 0 leaves
    /// every pixel its own nearest color.
    pub smoothness: f32,
    /// Columns whose colors fall in one Oklab cell of this size are one
    /// choice: the lowest of them.
    pub merge_distance: f32,
    /// Width of a frame of the darkest column around the picture, in pixels.
    pub border_px: usize,
    /// How much of a color difference (as [`delta_e`]) one layer of extra
    /// height is worth. Many columns show nearly the same color, some by
    /// thick white and some by thin color; this takes the lower, which
    /// prints faster, blurs less, and keeps neighbouring pixels alike.
    pub height_cost: f32,
    /// Regions of one filament in a layer smaller than this many pixels
    /// are given to a neighbouring filament, or to the air; 0 or 1 leaves
    /// every region.
    pub min_region_px: usize,
    /// How much of a color difference one layer of carrier more or fewer
    /// than the columns around a pixel hold is worth; 0 lets every pixel
    /// choose alone. A tone can be made of thick carrier or of thin
    /// carrier under more color, and the two do not print alike side by
    /// side: a narrow thick column loses light into its neighbours and
    /// shows as a dark speck.
    pub white_cost: f32,
    /// How far around a pixel, in pixels, its surroundings reach when
    /// their carrier is counted.
    pub white_window_px: usize,
}

impl Default for RearLitOptions {
    fn default() -> Self {
        Self {
            first_layer_mm: 0.2,
            layer_height_mm: 0.08,
            base_layers: 5,
            layers: 33,
            panel_return: 0.0,
            smoothness: 1.0,
            merge_distance: 0.004,
            border_px: 0,
            height_cost: 0.1,
            min_region_px: 0,
            white_cost: 1.0,
            white_window_px: 5,
        }
    }
}

impl RearLitOptions {
    /// Thickness of a column of `layers` layers.
    pub fn thickness_mm(&self, layers: usize) -> f64 {
        if layers == 0 { 0.0 } else { self.first_layer_mm + (layers - 1) as f64 * self.layer_height_mm }
    }
}

/// Predicts what any column of one filament set shows, lit from behind.
#[derive(Clone, Debug)]
pub struct RearLitModel {
    /// Each filament's first layer and its later ones, as each half of
    /// every channel has them.
    first: Vec<[LayerRt; 2]>,
    layers: Vec<[LayerRt; 2]>,
    /// What the bare base passes: the brightest thing on the print.
    white: [f64; 3],
    panel: [f64; 3],
}

impl RearLitModel {
    pub fn new(filaments: &[Filament], carrier: usize, options: &RearLitOptions, params: &EstimateParams) -> Self {
        let optics: Vec<_> = filaments.iter().map(|f| f.optics(params)).collect();
        let first = optics.iter().map(|o| o.layer_halves(options.first_layer_mm)).collect();
        let layers = optics.iter().map(|o| o.layer_halves(options.layer_height_mm)).collect();
        let mut model = Self { first, layers, white: [1.0; 3], panel: [options.panel_return; 3] };
        model.white = model.passes(&vec![carrier as u8; options.base_layers]);
        model
    }

    fn passage(&self, stack: &[u8]) -> Passage {
        let mut passage = Passage::clear();
        for (z, &f) in stack.iter().take_while(|&&f| f != EMPTY).enumerate() {
            let layer = if z == 0 { &self.first[f as usize] } else { &self.layers[f as usize] };
            passage = passage.topped_with(layer);
        }
        passage
    }

    /// The share of the panel's light a column passes, from its first layer
    /// up to its first [`EMPTY`] one.
    pub fn passes(&self, stack: &[u8]) -> [f64; 3] {
        self.passage(stack).over_panel(self.panel)
    }

    /// What the bare base passes.
    pub fn white(&self) -> [f64; 3] {
        self.white
    }

    /// The color a column shows lit from behind, with the bare base as white.
    pub fn seen(&self, stack: &[u8]) -> Rgb {
        let passed = self.passes(stack);
        std::array::from_fn(|c| (passed[c] / self.white[c]).max(0.0) as f32)
    }

    /// What a column reflects with the light off, lying over something that
    /// reflects `backing`.
    pub fn unlit(&self, stack: &[u8], backing: f64) -> Rgb {
        self.passage(stack).over_backing(backing).map(|v| v as f32)
    }
}

/// Every column a filament set offers above its base, with the color each
/// shows, darkest first.
#[derive(Clone, Debug)]
pub struct RearLitPalette {
    /// Layers a column may have above the base.
    free: usize,
    /// `free` filament indices per column, bottom first, [`EMPTY`] above.
    columns: Vec<u8>,
    heights: Vec<u8>,
    /// Layers of the carrier each column holds above the base.
    whites: Vec<u8>,
    pub linear: Vec<Rgb>,
    pub oklab: Vec<Lab>,
}

impl RearLitPalette {
    /// The columns of `order` (filament indices, bottom to top, each one
    /// slab of zero or more layers) above a base of the carrier, which is
    /// the first of `order`.
    pub fn build(model: &RearLitModel, order: &[usize], options: &RearLitOptions) -> Result<Self, Error> {
        let invalid = |why: &str| Error::InvalidStack(why.to_string());
        let count = model.layers.len();
        if order.is_empty() || order.iter().any(|&f| f >= count) || count >= EMPTY as usize {
            return Err(invalid("a rear-lit print needs its carrier and filaments among the set"));
        }
        if options.base_layers == 0 || options.layers < options.base_layers || options.layers > 255 {
            return Err(invalid("a rear-lit print needs a base of at least one layer and room for it"));
        }
        let free = options.layers - options.base_layers;
        // Ways to share `free` layers among the filaments and the air above.
        let ways = (1..=order.len() as u64).fold(1u64, |ways, i| ways.saturating_mul(free as u64 + i) / i);
        if ways > MOST_COLUMNS {
            return Err(invalid("too many filaments for a rear-lit print of this height"));
        }
        let base = vec![order[0] as u8; options.base_layers];
        let mut found = Found { model, order, free, cell: options.merge_distance.max(1e-6), cells: HashMap::new(), kept: Vec::new() };
        found.visit(0, model.passage(&base), &mut Vec::with_capacity(free));
        let mut kept = found.kept;
        kept.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
        let mut palette = Self { free, columns: Vec::new(), heights: Vec::new(), whites: Vec::new(), linear: Vec::new(), oklab: Vec::new() };
        for (column, linear, lab) in kept {
            palette.heights.push(column.len() as u8);
            palette.whites.push(column.iter().take_while(|&&f| f == order[0] as u8).count() as u8);
            palette.columns.extend(column.iter().copied().chain(std::iter::repeat(EMPTY)).take(free));
            palette.linear.push(linear);
            palette.oklab.push(lab);
        }
        Ok(palette)
    }

    pub fn len(&self) -> usize {
        self.oklab.len()
    }

    pub fn is_empty(&self) -> bool {
        self.oklab.is_empty()
    }

    /// A column's layers above the base, bottom first, [`EMPTY`] above.
    pub fn column(&self, index: usize) -> &[u8] {
        &self.columns[index * self.free..(index + 1) * self.free]
    }

    /// The column that shows the color nearest `target`, with each layer
    /// of its height counted as `height_cost` of color difference.
    pub fn nearest(&self, target: Lab, height_cost: f32) -> u32 {
        self.nearest_among(target, height_cost, None)
    }

    /// As [`Self::nearest`], with each layer of carrier a column holds
    /// more or fewer than `surroundings.0` counted as `surroundings.1` of
    /// color difference.
    fn nearest_among(&self, target: Lab, height_cost: f32, surroundings: Option<(u8, f32)>) -> u32 {
        let cost = |i: usize| {
            let apart = surroundings.map_or(0.0, |(carrier, each)| each * f32::from(self.whites[i].abs_diff(carrier)));
            delta_e(self.oklab[i], target) + height_cost * f32::from(self.heights[i]) + apart
        };
        // Columns are in order of lightness, so the search walks outward
        // from the target's and stops once lightness alone costs more than
        // the best found.
        let start = self.oklab.partition_point(|lab| lab[0] < target[0]);
        let mut best = (0u32, f32::INFINITY);
        let (mut down, mut up) = (start, start);
        loop {
            let mut moved = false;
            if down > 0 && 100.0 * (target[0] - self.oklab[down - 1][0]) < best.1 {
                down -= 1;
                moved = true;
                let c = cost(down);
                if c < best.1 {
                    best = (down as u32, c);
                }
            }
            if up < self.len() && 100.0 * (self.oklab[up][0] - target[0]) < best.1 {
                let c = cost(up);
                if c < best.1 {
                    best = (up as u32, c);
                }
                up += 1;
                moved = true;
            }
            if !moved {
                return best.0;
            }
        }
    }

    /// Layers in which two columns differ.
    fn differing(&self, a: usize, b: usize) -> u32 {
        self.column(a).iter().zip(self.column(b)).filter(|(x, y)| x != y).count() as u32
    }
}

type Kept = (Vec<u8>, Rgb, Lab);

struct Found<'a> {
    model: &'a RearLitModel,
    order: &'a [usize],
    free: usize,
    cell: f32,
    cells: HashMap<[i32; 3], usize>,
    kept: Vec<Kept>,
}

impl Found<'_> {
    fn visit(&mut self, position: usize, below: Passage, column: &mut Vec<u8>) {
        if position == self.order.len() {
            let passed = below.over_panel(self.model.panel);
            let linear: Rgb = std::array::from_fn(|c| (passed[c] / self.model.white[c]).max(0.0) as f32);
            let lab = linear_to_oklab(linear);
            let cell = lab.map(|v| (v / self.cell).floor() as i32);
            match self.cells.get(&cell) {
                Some(&at) if self.kept[at].0.len() <= column.len() => {}
                Some(&at) => self.kept[at] = (column.clone(), linear, lab),
                None => {
                    self.cells.insert(cell, self.kept.len());
                    self.kept.push((column.clone(), linear, lab));
                }
            }
            return;
        }
        let f = self.order[position];
        let before = column.len();
        let mut passage = below;
        loop {
            self.visit(position + 1, passage, column);
            if column.len() == self.free {
                break;
            }
            column.push(f as u8);
            passage = passage.topped_with(&self.model.layers[f]);
        }
        column.truncate(before);
    }
}

/// A column for every pixel of a rear-lit print.
#[derive(Clone, Debug, PartialEq)]
pub struct RearLitPlan {
    pub width: usize,
    pub height: usize,
    /// Layers per pixel, the base among them.
    pub depth: usize,
    /// Filament indices: `depth` per pixel from the bed up, [`EMPTY`] above
    /// a column's top, pixels row-major.
    pub stacks: Vec<u8>,
    /// Width of the frame around the picture, in pixels.
    pub border_px: usize,
    /// The colors aimed for, for the picture's pixels only, row-major.
    pub target: Vec<Lab>,
}

/// Fraction of pixels left out at each end when finding the picture's
/// darkest and lightest tones.
const TONE_OUTLIERS: f64 = 0.005;

/// Plans `image` for the filaments `order` (the carrier first, then the
/// rest bottom to top) of the set `model` was made for.
pub fn plan(image: &LinearImage, model: &RearLitModel, order: &[usize], options: &RearLitOptions) -> Result<RearLitPlan, Error> {
    let palette = RearLitPalette::build(model, order, options)?;
    let (w, h) = (image.width, image.height);
    if w == 0 || h == 0 {
        return Err(Error::InvalidStack("the picture is empty".to_string()));
    }

    // The picture is exposed so that its lightest tone is the bare base.
    // If its darkest tone then falls below the darkest column, the whole
    // range is drawn in to fit.
    let source: Vec<Lab> = image.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
    let mut tones: Vec<f32> = source.iter().map(|lab| lab[0]).collect();
    tones.sort_by(f32::total_cmp);
    let at = |share: f64| tones[((tones.len() - 1) as f64 * share).round() as usize];
    let (low, high) = (at(TONE_OUTLIERS), at(1.0 - TONE_OUTLIERS));
    let reach = [palette.oklab[0][0], palette.oklab[palette.len() - 1][0]];
    let gain = if high > 1e-4 { reach[1] / high } else { 1.0 };
    let scale = if high - low > 1e-4 { ((reach[1] - reach[0]) / ((high - low) * gain)).min(1.0) } else { 1.0 };
    let target: Vec<Lab> = source
        .iter()
        .map(|lab| [(reach[1] - (high - lab[0]) * gain * scale).clamp(reach[0], reach[1]), lab[1] * gain * scale, lab[2] * gain * scale])
        .collect();

    let mut nearest = map_range(target.len(), |i| palette.nearest(target[i], options.height_cost));
    if options.white_cost > 0.0 && options.white_window_px > 0 {
        // Each pixel chooses again, drawn toward the carrier that most
        // of the columns around it hold; twice, since the first round
        // changes what the surroundings hold.
        for _ in 0..2 {
            let whites: Vec<u8> = nearest.iter().map(|&column| palette.whites[column as usize]).collect();
            let around = middle_around(&whites, w, h, options.white_window_px);
            nearest = map_range(target.len(), |i| palette.nearest_among(target[i], options.height_cost, Some((around[i], options.white_cost))));
        }
    }
    let mut chosen = nearest.clone();
    if options.smoothness > 0.0 {
        let weight = options.smoothness * NEIGHBOUR_COST;
        for _ in 0..3 {
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let around: Vec<usize> = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)]
                        .into_iter()
                        .flatten()
                        .collect();
                    let cost = |column: u32| {
                        let apart: u32 = around.iter().map(|&n| palette.differing(column as usize, chosen[n] as usize)).sum();
                        delta_e(palette.oklab[column as usize], target[i]) + weight * apart as f32
                    };
                    let mut best = (chosen[i], cost(chosen[i]));
                    for candidate in std::iter::once(nearest[i]).chain(around.iter().map(|&n| chosen[n])) {
                        let c = cost(candidate);
                        if c < best.1 {
                            best = (candidate, c);
                        }
                    }
                    chosen[i] = best.0;
                }
            }
        }
    }

    let border = options.border_px;
    let (width, height) = (w + 2 * border, h + 2 * border);
    let depth = options.layers;
    let base = vec![order[0] as u8; options.base_layers];
    // Columns are darkest first, so the frame is the first of them.
    let frame: Vec<u8> = base.iter().chain(palette.column(0)).copied().collect();
    let mut stacks = Vec::with_capacity(width * height * depth);
    for y in 0..height {
        for x in 0..width {
            let inside = x >= border && x < border + w && y >= border && y < border + h;
            if inside {
                stacks.extend_from_slice(&base);
                stacks.extend_from_slice(palette.column(chosen[(y - border) * w + x - border] as usize));
            } else {
                stacks.extend_from_slice(&frame);
            }
        }
    }
    let mut plan = RearLitPlan { width, height, depth, stacks, border_px: border, target };
    if options.min_region_px > 1 {
        plan.absorb_small_regions(model, options.min_region_px);
    }
    Ok(plan)
}

/// The middle value of `values` (a `w` by `h` picture, row by row) in the
/// square reaching `reach` pixels each way from every pixel.
fn middle_around(values: &[u8], w: usize, h: usize, reach: usize) -> Vec<u8> {
    let mut out = vec![0u8; values.len()];
    for y in 0..h {
        let rows = y.saturating_sub(reach)..(y + reach + 1).min(h);
        let mut counts = [0u32; 256];
        let mut held = 0u32;
        let column = |x: usize, counts: &mut [u32; 256], held: &mut u32, add: bool| {
            for r in rows.clone() {
                let v = values[r * w + x] as usize;
                if add {
                    counts[v] += 1;
                    *held += 1;
                } else {
                    counts[v] -= 1;
                    *held -= 1;
                }
            }
        };
        for x in 0..reach.min(w) {
            column(x, &mut counts, &mut held, true);
        }
        for x in 0..w {
            if x + reach < w {
                column(x + reach, &mut counts, &mut held, true);
            }
            if x > reach {
                column(x - reach - 1, &mut counts, &mut held, false);
            }
            let mut below = 0;
            for (value, &count) in counts.iter().enumerate() {
                below += count;
                if below * 2 > held {
                    out[y * w + x] = value as u8;
                    break;
                }
            }
        }
    }
    out
}

/// Times one layer is gone over for small regions: absorbing one can leave
/// a neighbour small.
const CLEANUP_PASSES: usize = 24;

/// Times the whole print is gone over giving the pixels of small regions
/// a neighbour's column, before what is left is settled a layer at a time.
const COLUMN_PASSES: usize = 40;

impl RearLitPlan {
    pub fn stack(&self, x: usize, y: usize) -> &[u8] {
        let i = y * self.width + x;
        &self.stacks[i * self.depth..(i + 1) * self.depth]
    }

    /// The print's layers, the bed's first.
    pub fn volume(&self, options: &RearLitOptions, pixel_mm: f64) -> PrintVolume {
        let layers = (0..self.depth)
            .map(|z| VolumeLayer {
                thickness_mm: if z == 0 { options.first_layer_mm } else { options.layer_height_mm },
                cells: self.stacks.iter().skip(z).step_by(self.depth).copied().collect(),
            })
            .collect();
        PrintVolume { width: self.width, height: self.height, pixel_mm, layers }
    }

    /// Leaves no region of one filament in a layer smaller than `min_px`
    /// pixels, and no pit that small.
    ///
    /// First, each pixel of a small region takes the whole column of a
    /// pixel beside the region, the one whose color is nearest what the
    /// pixel should show: a neighbour's column is a color chosen for a
    /// picture much like this pixel's, where a change to one layer alone
    /// would tint the pixel. What that leaves is settled a layer at a
    /// time, from the bed up: a small region goes to a filament beside it,
    /// or to the air, whichever leaves its pixels nearest their colors,
    /// and a pixel given to the air loses what stood above it, so every
    /// column stays solid. The frame is left as it is.
    fn absorb_small_regions(&mut self, model: &RearLitModel, min_px: usize) {
        let (w, h, depth, border) = (self.width, self.height, self.depth, self.border_px);
        let inner = w - 2 * border;
        let framed = |i: usize| {
            let (x, y) = (i % w, i / w);
            !(x >= border && x < w - border && y >= border && y < h - border)
        };
        let around = |i: usize| {
            let (x, y) = (i % w, i / w);
            [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten()
        };
        // What each pixel shows now, and what it should show: the
        // picture's color, or for the frame what it shows now.
        let mut shown: Vec<Lab> = map_range(w * h, |i| linear_to_oklab(model.seen(&self.stacks[i * depth..(i + 1) * depth])));
        let aim: Vec<Lab> = (0..w * h).map(|i| if framed(i) { shown[i] } else { self.target[(i / w - border) * inner + i % w - border] }).collect();

        for _ in 0..COLUMN_PASSES {
            let mut changed = false;
            for z in 1..depth {
                let cells: Vec<u8> = self.stacks.iter().skip(z).step_by(depth).copied().collect();
                let (labels, sizes) = crate::plan::label_regions(&cells, w, h);
                if sizes.iter().all(|&size| size >= min_px) {
                    continue;
                }
                let mut members: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
                for (i, &label) in labels.iter().enumerate() {
                    if sizes[label as usize] < min_px {
                        members[label as usize].push(i);
                    }
                }
                for pixels in members.iter().filter(|m| !m.is_empty()) {
                    let label = labels[pixels[0]];
                    let mut beside: Vec<usize> = pixels.iter().flat_map(|&i| around(i)).filter(|&n| labels[n] != label).collect();
                    beside.sort_unstable();
                    beside.dedup();
                    for &i in pixels.iter().filter(|&&i| !framed(i)) {
                        let nearest = beside.iter().copied().min_by(|&a, &b| delta_e(shown[a], aim[i]).total_cmp(&delta_e(shown[b], aim[i])));
                        if let Some(n) = nearest {
                            self.stacks.copy_within(n * depth..(n + 1) * depth, i * depth);
                            shown[i] = shown[n];
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let mut column = vec![EMPTY; depth];
        for z in 1..depth {
            for _ in 0..CLEANUP_PASSES {
                let cells: Vec<u8> = self.stacks.iter().skip(z).step_by(depth).copied().collect();
                let (labels, sizes) = crate::plan::label_regions(&cells, w, h);
                if sizes.iter().all(|&size| size >= min_px) {
                    break;
                }
                let mut members: Vec<Vec<usize>> = sizes.iter().map(|&size| if size < min_px { Vec::with_capacity(size) } else { Vec::new() }).collect();
                for (i, &label) in labels.iter().enumerate() {
                    if sizes[label as usize] < min_px {
                        members[label as usize].push(i);
                    }
                }
                let mut changed = false;
                for pixels in members.iter().filter(|m| !m.is_empty()) {
                    let own = self.stacks[pixels[0] * depth + z];
                    // A pit is filled only where it has a floor, and the
                    // frame keeps its column.
                    if pixels.iter().any(|&i| framed(i) || (own == EMPTY && self.stacks[i * depth + z - 1] == EMPTY)) {
                        continue;
                    }
                    let mut beside: Vec<u8> = Vec::new();
                    for &i in pixels {
                        for n in around(i) {
                            let f = self.stacks[n * depth + z];
                            if f != own && !beside.contains(&f) {
                                beside.push(f);
                            }
                        }
                    }
                    let mut best: Option<(u8, f32)> = None;
                    for &f in &beside {
                        let mut error = 0.0;
                        for &i in pixels {
                            column.copy_from_slice(&self.stacks[i * depth..(i + 1) * depth]);
                            column[z] = f;
                            if f == EMPTY {
                                column[z..].fill(EMPTY);
                            }
                            error += delta_e(linear_to_oklab(model.seen(&column)), aim[i]);
                        }
                        if best.is_none_or(|(_, least)| error < least) {
                            best = Some((f, error));
                        }
                    }
                    if let Some((f, _)) = best {
                        for &i in pixels {
                            self.stacks[i * depth + z] = f;
                            if f == EMPTY {
                                self.stacks[i * depth + z..(i + 1) * depth].fill(EMPTY);
                            }
                        }
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
    }

    /// What the printer has to do: over all layers, how many separate
    /// regions of one filament there are, how many of them are smaller
    /// than `small_px` pixels, and how many times a layer calls for a
    /// filament (each a change of tool).
    pub fn work(&self, small_px: usize) -> (usize, usize, usize) {
        let (mut regions, mut small, mut uses) = (0, 0, 0);
        for z in 0..self.depth {
            let cells: Vec<u8> = self.stacks.iter().skip(z).step_by(self.depth).copied().collect();
            let (labels, sizes) = crate::plan::label_regions(&cells, self.width, self.height);
            let mut filament = vec![EMPTY; sizes.len()];
            for (&label, &cell) in labels.iter().zip(&cells) {
                filament[label as usize] = cell;
            }
            let mut used = [false; 256];
            for (&f, &size) in filament.iter().zip(&sizes).filter(|(f, _)| **f != EMPTY) {
                regions += 1;
                small += usize::from(size < small_px);
                used[f as usize] = true;
            }
            uses += used.iter().filter(|&&u| u).count();
        }
        (regions, small, uses)
    }

    /// Each layer from the bed up: the pixels it gives each of `filaments`
    /// filaments, its separate regions of one filament, and how many of
    /// them are smaller than `small_px` pixels.
    pub fn layer_stats(&self, filaments: usize, small_px: usize) -> Vec<crate::plan::LayerStats> {
        (0..self.depth)
            .map(|z| {
                let cells: Vec<u8> = self.stacks.iter().skip(z).step_by(self.depth).copied().collect();
                let (labels, sizes) = crate::plan::label_regions(&cells, self.width, self.height);
                let mut filament = vec![EMPTY; sizes.len()];
                let mut pixels = vec![0; filaments];
                for (&label, &cell) in labels.iter().zip(&cells) {
                    filament[label as usize] = cell;
                    if let Some(count) = pixels.get_mut(cell as usize) {
                        *count += 1;
                    }
                }
                let printed = || filament.iter().zip(&sizes).filter(|(f, _)| **f != EMPTY);
                crate::plan::LayerStats { pixels, regions: printed().count(), small_regions: printed().filter(|(_, size)| **size < small_px).count() }
            })
            .collect()
    }

    /// How many layers stand at each pixel.
    pub fn heights(&self) -> Vec<u8> {
        self.stacks.chunks(self.depth).map(|s| s.iter().take_while(|&&f| f != EMPTY).count() as u8).collect()
    }

    /// The print as it is predicted to look lit from behind.
    pub fn lit(&self, model: &RearLitModel) -> LinearImage {
        let pixels = map_range(self.width * self.height, |i| model.seen(&self.stacks[i * self.depth..(i + 1) * self.depth]));
        LinearImage { width: self.width, height: self.height, pixels }
    }

    /// The print as it is predicted to look with the light off, over
    /// something that reflects `backing`.
    pub fn unlit(&self, model: &RearLitModel, backing: f64) -> LinearImage {
        let pixels = map_range(self.width * self.height, |i| model.unlit(&self.stacks[i * self.depth..(i + 1) * self.depth], backing));
        LinearImage { width: self.width, height: self.height, pixels }
    }

    /// Mean and 95th-percentile color difference between what the picture's
    /// pixels are predicted to show and what was aimed for.
    pub fn error(&self, model: &RearLitModel) -> (f32, f32) {
        let b = self.border_px;
        let w = self.width - 2 * b;
        let mut errors: Vec<f32> = self
            .target
            .iter()
            .enumerate()
            .map(|(i, &aim)| delta_e(linear_to_oklab(model.seen(self.stack(b + i % w, b + i / w))), aim))
            .collect();
        errors.sort_by(f32::total_cmp);
        let mean = errors.iter().sum::<f32>() / errors.len() as f32;
        (mean, errors[(errors.len() - 1) * 95 / 100])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::tests::filament;

    fn set() -> Vec<Filament> {
        vec![
            filament("White", [240, 240, 240], 4.0),
            filament("Cyan", [0, 160, 240], 2.0),
            filament("Magenta", [220, 40, 140], 2.0),
            filament("Yellow", [250, 240, 40], 3.0),
        ]
    }

    fn options() -> RearLitOptions {
        RearLitOptions { layers: 17, ..RearLitOptions::default() }
    }

    fn model(options: &RearLitOptions) -> RearLitModel {
        RearLitModel::new(&set(), 0, options, &EstimateParams::default())
    }

    fn flat(width: usize, height: usize, color: Rgb) -> LinearImage {
        LinearImage { width, height, pixels: vec![color; width * height] }
    }

    #[test]
    fn the_bare_base_is_white_and_more_layers_pass_less() {
        let options = options();
        let model = model(&options);
        let base = vec![0u8; options.base_layers];
        assert_eq!(model.seen(&base), [1.0; 3]);
        let mut taller = base.clone();
        let mut last = model.passes(&base);
        for f in [0u8, 1, 2, 3, 3, 0] {
            taller.push(f);
            let now = model.passes(&taller);
            assert!((0..3).all(|c| now[c] < last[c]), "a layer of {f} must dim every channel");
            last = now;
        }
        // Layers above a column's top are not there.
        let mut padded = taller.clone();
        padded.extend([EMPTY, 1, 1]);
        assert_eq!(model.passes(&padded), model.passes(&taller));
    }

    #[test]
    fn columns_are_slabs_in_order_within_the_height_and_the_lowest_of_a_color() {
        let options = options();
        let model = model(&options);
        let palette = RearLitPalette::build(&model, &[0, 1, 2, 3], &options).unwrap();
        let free = options.layers - options.base_layers;
        assert!(palette.len() > 100);
        let mut bare = false;
        for i in 0..palette.len() {
            let column = palette.column(i);
            assert_eq!(column.len(), free);
            let filled: Vec<u8> = column.iter().copied().take_while(|&f| f != EMPTY).collect();
            assert!(column[filled.len()..].iter().all(|&f| f == EMPTY), "nothing stands on air");
            assert!(filled.windows(2).all(|w| w[0] <= w[1]), "each filament is one slab, in order");
            bare |= filled.is_empty();
            if i > 0 {
                assert!(palette.oklab[i - 1][0] <= palette.oklab[i][0], "darkest first");
            }
        }
        assert!(bare, "the bare base is one of the columns");
        assert_eq!(palette.linear[palette.nearest([1.0, 0.0, 0.0], 0.03) as usize], [1.0; 3]);
        // A coarser merge keeps fewer columns and still the bare base.
        let coarse = RearLitPalette::build(&model, &[0, 1, 2, 3], &RearLitOptions { merge_distance: 0.05, ..options }).unwrap();
        assert!(coarse.len() < palette.len());
        assert!((0..coarse.len()).any(|i| coarse.column(i)[0] == EMPTY));
    }

    #[test]
    fn white_prints_as_the_bare_base_and_a_ramp_passes_less_as_it_darkens() {
        let options = options();
        let model = model(&options);
        let ramp = LinearImage { width: 16, height: 2, pixels: (0..32).map(|i| [1.0 - (i % 16) as f32 / 15.0; 3]).collect() };
        let plan = plan(&ramp, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, ..options }).unwrap();
        assert_eq!(plan.heights()[0] as usize, options.base_layers);
        let lit = plan.lit(&model);
        let light = |x: usize| lit.pixels[x].iter().sum::<f32>();
        assert!((0..15).all(|x| light(x + 1) <= light(x) + 1e-6), "a darker pixel passes no more light");
        assert!(light(15) < 0.2 * light(0));
        let (mean, _) = plan.error(&model);
        assert!(mean < 3.0, "a grey ramp is within reach: {mean}");
    }

    #[test]
    fn a_colored_picture_uses_the_filament_that_takes_the_other_colors() {
        let options = options();
        let model = model(&options);
        // Half white and half yellow: the yellow half holds yellow filament.
        let mut image = flat(8, 4, [1.0, 1.0, 1.0]);
        for y in 0..4 {
            for x in 4..8 {
                image.pixels[y * 8 + x] = [0.9, 0.8, 0.05];
            }
        }
        let plan = plan(&image, &model, &[0, 1, 2, 3], &options).unwrap();
        assert!(plan.stack(6, 2).contains(&3));
        assert!(!plan.stack(1, 2).contains(&3));
    }

    #[test]
    fn a_stray_pixel_takes_its_neighbours_column_when_held_to_them() {
        let options = options();
        let model = model(&options);
        let mut image = flat(9, 9, [0.5, 0.5, 0.5]);
        image.pixels[0] = [1.0; 3];
        image.pixels[80] = [0.0; 3];
        image.pixels[40] = [0.4, 0.5, 0.5];
        let options = RearLitOptions { white_cost: 0.0, ..options };
        let free = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, ..options }).unwrap();
        let held = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 4.0, ..options }).unwrap();
        assert_ne!(free.stack(4, 4), free.stack(4, 3));
        assert_eq!(held.stack(4, 4), held.stack(4, 3));
        // The picture's real extremes are kept.
        assert_ne!(held.stack(0, 0), held.stack(4, 3));
        assert_ne!(held.stack(8, 8), held.stack(4, 3));
    }

    #[test]
    fn a_frame_of_the_darkest_column_surrounds_the_picture_in_the_volume() {
        let options = RearLitOptions { border_px: 3, ..options() };
        let model = model(&options);
        let plan = plan(&flat(6, 4, [1.0; 3]), &model, &[0, 1, 2, 3], &options).unwrap();
        assert_eq!((plan.width, plan.height), (12, 10));
        let frame = plan.stack(0, 0).to_vec();
        let inside = plan.stack(5, 5).to_vec();
        assert!(model.passes(&frame).iter().sum::<f64>() < 0.2 * model.passes(&inside).iter().sum::<f64>());
        assert_eq!(plan.stack(11, 9), &frame[..]);
        assert_eq!(plan.target.len(), 24);
        // The base is one region a layer; above it only the frame stands,
        // one ring a layer where it has material, and none of it is small.
        let (regions, small, uses) = plan.work(4);
        let frame_layers = frame.iter().filter(|&&f| f != EMPTY).count();
        assert_eq!((regions, small), (frame_layers, 0));
        assert_eq!(uses, frame_layers);
        let volume = plan.volume(&options, 0.4);
        assert_eq!(volume.layers.len(), options.layers);
        assert!((volume.layers[0].thickness_mm - 0.2).abs() < 1e-12);
        assert!((volume.thickness_mm() - options.thickness_mm(options.layers)).abs() < 1e-9);
        assert_eq!(volume.layers[0].cells, vec![0u8; 120]);
        // Above the base the picture is air and the frame is not.
        let top = &volume.layers[options.layers - 1].cells;
        assert_eq!(top[5 * 12 + 5], EMPTY);
        assert_ne!(top[0], EMPTY);
    }

    #[test]
    fn small_regions_are_absorbed_and_columns_stay_solid() {
        let options = options();
        let model = model(&options);
        // A picture of blocks with specks: every third pixel is off its block's color.
        let image = LinearImage {
            width: 30,
            height: 24,
            pixels: (0..30 * 24)
                .map(|i| {
                    let (x, y) = (i % 30, i / 30);
                    let block = [[0.9, 0.9, 0.9], [0.5, 0.2, 0.2], [0.1, 0.3, 0.6], [0.3, 0.5, 0.1]][(x / 15) + 2 * (y / 12)];
                    if (x * 7 + y * 13) % 3 == 0 { [block[2], block[0], block[1]] } else { block }
                })
                .collect(),
        };
        let rough = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, ..options }).unwrap();
        let clean = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, min_region_px: 6, ..options }).unwrap();
        let (rough_regions, rough_small, _) = rough.work(6);
        let (regions, small, _) = clean.work(6);
        assert!(rough_small > 100, "the picture must be speckled to begin with: {rough_small}");
        assert_eq!(small, 0);
        assert!(regions * 10 < rough_regions);
        for stack in clean.stacks.chunks(clean.depth) {
            let top = stack.iter().take_while(|&&f| f != EMPTY).count();
            assert!(top >= options.base_layers && stack[top..].iter().all(|&f| f == EMPTY), "nothing stands on air, and the base stays");
        }
        // The blocks keep their colors: a speck's loss is local.
        let (rough_error, _) = rough.error(&model);
        let (error, _) = clean.error(&model);
        assert!(error > rough_error && error < 25.0, "{rough_error} then {error}");
        // Without a least region size nothing is changed.
        assert_eq!(plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, min_region_px: 1, ..options }).unwrap(), rough);
    }

    #[test]
    fn the_middle_of_a_pixels_surroundings_ignores_a_speck_and_keeps_an_edge() {
        // Left half 2, right half 9, with one 7 in the left half.
        let (w, h) = (12, 8);
        let mut values: Vec<u8> = (0..w * h).map(|i| if i % w < 6 { 2 } else { 9 }).collect();
        values[3 * w + 2] = 7;
        let middle = middle_around(&values, w, h, 2);
        assert_eq!(middle[3 * w + 2], 2);
        assert!((0..h).all(|y| middle[y * w] == 2 && middle[y * w + 3] == 2 && middle[y * w + 8] == 9 && middle[y * w + 11] == 9));
    }

    #[test]
    fn side_by_side_columns_hold_alike_carrier_when_asked() {
        let options = options();
        let model = model(&options);
        let palette = RearLitPalette::build(&model, &[0, 1, 2, 3], &options).unwrap();
        // Two columns that show nearly one tone: one of thick carrier
        // alone, the other of color on the bare base.
        let thick = (0..palette.len()).filter(|&i| palette.whites[i] >= 6 && palette.heights[i] == palette.whites[i]).collect::<Vec<_>>();
        let thin = (0..palette.len()).filter(|&i| palette.whites[i] == 0).collect::<Vec<_>>();
        let (a, b) = thick
            .iter()
            .flat_map(|&a| thin.iter().map(move |&b| (a, b)))
            .min_by(|x, y| delta_e(palette.oklab[x.0], palette.oklab[x.1]).total_cmp(&delta_e(palette.oklab[y.0], palette.oklab[y.1])))
            .unwrap();
        assert!(delta_e(palette.oklab[a], palette.oklab[b]) < 4.0, "the set must offer one tone both ways");
        // A field of the thin column's color with pixels of the thick
        // one's scattered through it, and a strip of white to hold the
        // picture's range.
        let (w, h) = (30, 20);
        let speck = |x: usize, y: usize| x >= 6 && x % 5 == 2 && y % 4 == 1;
        let image = LinearImage {
            width: w,
            height: h,
            pixels: (0..w * h)
                .map(|i| match (i % w, i / w) {
                    (x, _) if x < 3 => [1.0; 3],
                    (x, y) if speck(x, y) => palette.linear[a],
                    _ => palette.linear[b],
                })
                .collect(),
        };
        let carrier = |plan: &RearLitPlan, x: usize, y: usize| plan.stack(x, y).iter().take_while(|&&f| f == 0).count();
        // Layers of carrier by which the specks stand apart from the pixel to their left, at most.
        let apart = |plan: &RearLitPlan| (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| speck(x, y)).map(|(x, y)| carrier(plan, x, y).abs_diff(carrier(plan, x - 1, y))).max().unwrap();
        let alone = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, white_cost: 0.0, ..options }).unwrap();
        let held = plan(&image, &model, &[0, 1, 2, 3], &RearLitOptions { smoothness: 0.0, white_cost: 1.0, white_window_px: 3, ..options }).unwrap();
        assert!(apart(&alone) >= 6, "left alone, a speck is a column of thick carrier: {}", apart(&alone));
        assert!(apart(&held) <= 1, "{}", apart(&held));
        // The tone is kept: the specks' color was nearly the field's.
        let (error, _) = held.error(&model);
        assert!(error < 1.0, "{error}");
    }

    #[test]
    fn too_many_filaments_or_no_room_is_refused() {
        let options = RearLitOptions::default();
        let model = model(&options);
        assert!(RearLitPalette::build(&model, &[0, 7], &options).is_err());
        assert!(RearLitPalette::build(&model, &[0, 1], &RearLitOptions { layers: 3, ..options }).is_err());
        assert!(RearLitPalette::build(&model, &[0, 1, 2, 3, 1, 2, 3, 1, 2], &options).is_err());
    }
}
