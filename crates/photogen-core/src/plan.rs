//! Turning an image into a per-pixel choice of layer stack, and measuring
//! how good and how printable the result is.

use std::collections::HashSet;

use crate::color::{Lab, delta_e, linear_to_oklab};
use crate::par::map_range;
use crate::raster::LinearImage;
use crate::recipe::{EMPTY, Palette, StackModel};
use crate::watch::{Stage, Watch, reached, unwatched};
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanOptions {
    /// Compress the image's lightness range into what the palette can print
    /// instead of clipping highlights and shadows. Colorfulness is left
    /// alone: each pixel then takes the nearest printable color, which on
    /// test photos looked better than hue-preserving chroma compression (the
    /// latter greyed out colors the palette could have approximated with a
    /// small shift in hue or lightness).
    pub fit_lightness: bool,
    /// Error-diffusion strength, 0 (off) to 1 (full Floyd–Steinberg).
    pub dither: f32,
    /// Color error, as [`delta_e`], a pixel will accept to match one more
    /// layer of one neighbour. 0 picks every pixel independently.
    pub smoothness: f32,
    /// Regions of one filament in one layer smaller than this many pixels
    /// are absorbed into a neighbouring filament. 0 keeps everything.
    pub min_region_px: usize,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self { fit_lightness: true, dither: 0.0, smoothness: 0.0, min_region_px: 0 }
    }
}

/// A filament for every pixel of every color layer of the print.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub width: usize,
    pub height: usize,
    /// Color layers per pixel.
    pub depth: usize,
    /// Filament indices: `depth` per pixel, bottom layer first, pixels
    /// row-major.
    pub stacks: Vec<u8>,
    /// The colors the planner aimed for, after any lightness fitting.
    pub target: Vec<Lab>,
}

/// Fraction of pixels ignored at each end when measuring an image's
/// lightness range, so a few specular pixels don't set the white point.
const RANGE_TRIM: f32 = 0.005;

/// How far into the printable range an out-of-range end of the image is
/// spread, as a multiple of how far it lies outside.
const KNEE: f32 = 1.0;

/// Bends the lightness of `target` into the printable range `[min, max]`.
///
/// Tones the filaments can print are left exactly as they are. Where the
/// image's shadows or highlights fall outside the range, that end alone is
/// compressed, gently at first and most at the extreme, into the nearest
/// part of the range (the toe and shoulder of a photographic print). Scaling
/// the whole range instead would keep shadows more distinct, but it shifts
/// every mid-tone, and an image whose shadows cannot be printed then comes
/// out looking overexposed throughout.
pub(crate) fn fit_lightness(target: &mut [Lab], [min, max]: [f32; 2]) {
    if target.is_empty() {
        return;
    }
    let mut lightness: Vec<f32> = target.iter().map(|lab| lab[0]).collect();
    lightness.sort_by(f32::total_cmp);
    let trim = ((lightness.len() as f32 * RANGE_TRIM) as usize).min(lightness.len() - 1);
    let (lo, hi) = (lightness[trim], lightness[lightness.len() - 1 - trim]);
    // An image lying wholly outside the printable range would collapse to a
    // single tone; leave it to be clipped instead.
    if hi - lo < 1e-6 || hi.clamp(min, max) - lo.clamp(min, max) < 1e-6 {
        return;
    }
    let centre = (min + max) / 2.0;
    // Each end: (the image's extreme, the limit it must fit within, and the
    // knee where compression starts, which is never past the middle).
    let dark = (lo < min).then(|| (lo, min, (min + KNEE * (min - lo)).min(centre)));
    let light = (hi > max).then(|| (hi, max, (max - KNEE * (hi - max)).max(centre)));
    // Maps the stretch from `extreme` to `knee` onto the one from `limit` to
    // `knee`, flat at the extreme and with no kink at the knee.
    let bend = |l: f32, (extreme, limit, knee): (f32, f32, f32)| {
        let t = ((l - extreme) / (knee - extreme)).clamp(0.0, 1.0);
        limit + (knee - limit) * t.powf((knee - extreme) / (knee - limit))
    };
    for lab in target {
        let l = lab[0];
        lab[0] = match (dark, light) {
            (Some(end), _) if l < end.2 => bend(l, end),
            (_, Some(end)) if l > end.2 => bend(l, end),
            _ => l,
        };
    }
}

/// Largest error, per Oklab axis, carried from one pixel to its neighbours.
/// Without a bound, colors far outside the gamut accumulate error forever
/// and smear across the image.
const MAX_CARRIED_ERROR: f32 = 0.08;

fn dither(target: &[Lab], width: usize, height: usize, palette: &Palette, strength: f32) -> Vec<u32> {
    let mut recipes = vec![0u32; width * height];
    let mut current = vec![[0.0f32; 3]; width + 2];
    let mut next = vec![[0.0f32; 3]; width + 2];
    for y in 0..height {
        let leftward = y % 2 == 1;
        for step in 0..width {
            let x = if leftward { width - 1 - step } else { step };
            let ahead = if leftward { x } else { x + 2 };
            let behind = if leftward { x + 2 } else { x };
            let wanted: Lab = std::array::from_fn(|c| target[y * width + x][c] + current[x + 1][c]);
            let (index, _) = palette.nearest(wanted);
            recipes[y * width + x] = index;
            let printed = palette.oklab[index as usize];
            for c in 0..3 {
                let error = ((wanted[c] - printed[c]) * strength)
                    .clamp(-MAX_CARRIED_ERROR, MAX_CARRIED_ERROR);
                current[ahead][c] += error * 7.0 / 16.0;
                next[behind][c] += error * 3.0 / 16.0;
                next[x + 1][c] += error * 5.0 / 16.0;
                next[ahead][c] += error * 1.0 / 16.0;
            }
        }
        std::mem::swap(&mut current, &mut next);
        next.fill([0.0; 3]);
    }
    recipes
}

pub(crate) fn neighbours(i: usize, width: usize, height: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % width, i / width);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < width).then(|| i + 1),
        (y > 0).then(|| i - width),
        (y + 1 < height).then(|| i + width),
    ]
    .into_iter()
    .flatten()
}

/// Sweeps of the smoothing pass before giving up on convergence.
const MAX_SMOOTHING_SWEEPS: usize = 16;

/// Palettes up to this size get a precomputed table of layer differences.
const MAX_TABLED_RECIPES: usize = 4096;

/// Trades color accuracy for agreement between neighbouring stacks.
///
/// Minimizes, over the choice of recipe per pixel, color error plus
/// `smoothness` for every layer in which two adjacent pixels differ. Each
/// pixel in turn takes its best recipe given its neighbours (iterated
/// conditional modes), alternating between the two colors of a checkerboard
/// so that a half-sweep can run in parallel with a well-defined result.
fn smooth(recipes: &mut [u32], target: &[Lab], width: usize, height: usize, palette: &Palette, smoothness: f32) {
    let count = palette.len();
    let table: Option<Vec<u8>> = (count <= MAX_TABLED_RECIPES).then(|| {
        (0..count * count).map(|i| palette.layers_differing(i / count, i % count)).collect()
    });
    let differing = |a: usize, b: usize| match &table {
        Some(table) => table[a * count + b],
        None => palette.layers_differing(a, b),
    };

    for _ in 0..MAX_SMOOTHING_SWEEPS {
        let mut changed = 0;
        for parity in 0..2 {
            let current: &[u32] = recipes;
            let updates = map_range(current.len(), |i| {
                if (i % width + i / width) % 2 != parity {
                    return current[i];
                }
                let cost = |recipe: usize, limit: f32| {
                    let mut cost = delta_e(palette.oklab[recipe], target[i]);
                    for n in neighbours(i, width, height) {
                        if cost >= limit {
                            break;
                        }
                        cost += smoothness * f32::from(differing(recipe, current[n] as usize));
                    }
                    cost
                };
                let mut best = (current[i], cost(current[i] as usize, f32::INFINITY));
                for recipe in 0..count {
                    let c = cost(recipe, best.1);
                    if c < best.1 {
                        best = (recipe as u32, c);
                    }
                }
                best.0
            });
            changed += updates.iter().zip(recipes.iter()).filter(|(a, b)| a != b).count();
            recipes.copy_from_slice(&updates);
        }
        if changed * 1000 < recipes.len() {
            break;
        }
    }
}

/// Labels the 4-connected regions of equal value in a row-major grid.
/// Returns a region index per cell and the size of each region.
pub fn label_regions(grid: &[u8], width: usize, height: usize) -> (Vec<u32>, Vec<usize>) {
    let mut labels = vec![u32::MAX; grid.len()];
    let mut sizes = Vec::new();
    let mut pending = Vec::new();
    for start in 0..grid.len() {
        if labels[start] != u32::MAX {
            continue;
        }
        let label = sizes.len() as u32;
        labels[start] = label;
        pending.push(start);
        let mut size = 0;
        while let Some(i) = pending.pop() {
            size += 1;
            for n in neighbours(i, width, height) {
                if labels[n] == u32::MAX && grid[n] == grid[start] {
                    labels[n] = label;
                    pending.push(n);
                }
            }
        }
        sizes.push(size);
    }
    (labels, sizes)
}

/// Passes of small-region removal per layer. Absorbing a region can leave a
/// neighbour newly isolated, and a small region beside one absorbed waits a
/// pass, so one pass is not always enough.
const MAX_CLEANUP_PASSES: usize = 64;

impl Plan {
    fn stack(&self, pixel: usize) -> &[u8] {
        &self.stacks[pixel * self.depth..(pixel + 1) * self.depth]
    }

    /// Filament index at every pixel of one color layer (0 = lowest).
    pub fn layer(&self, layer: usize) -> Vec<u8> {
        self.stacks.iter().skip(layer).step_by(self.depth).copied().collect()
    }

    /// The colors the model predicts the finished print will show to
    /// someone looking at it.
    pub fn predicted_lab(&self, model: &StackModel) -> Vec<Lab> {
        map_range(self.width * self.height, |i| linear_to_oklab(model.color(self.stack(i))))
    }

    /// The image the model predicts the finished print will show to someone
    /// looking at it.
    pub fn predicted(&self, model: &StackModel) -> LinearImage {
        LinearImage {
            width: self.width,
            height: self.height,
            pixels: map_range(self.width * self.height, |i| model.color(self.stack(i))),
        }
    }

    /// The image a calibrated photo of the finished print is predicted to
    /// show: its reflectance, as measured against white paper.
    pub fn measured(&self, model: &StackModel) -> LinearImage {
        LinearImage {
            width: self.width,
            height: self.height,
            pixels: map_range(self.width * self.height, |i| model.reflectance(self.stack(i))),
        }
    }

    /// Absorbs every region smaller than `min_px` into whichever filament
    /// bordering it costs the least color error, one layer at a time. Empty
    /// space is left alone and nothing is turned into it, so columns keep
    /// their heights.
    pub(crate) fn remove_small_regions(&mut self, model: &StackModel, min_px: usize) {
        self.absorb_small_regions(model, min_px, &Absorb::default());
    }

    /// As [`remove_small_regions`](Self::remove_small_regions), within
    /// `limits`: a region stays as it is where absorbing it would break one.
    pub(crate) fn absorb_small_regions(&mut self, model: &StackModel, min_px: usize, limits: &Absorb) {
        let mut stack = vec![0u8; self.depth];
        for layer in 0..self.depth {
            for _ in 0..MAX_CLEANUP_PASSES {
                let mut grid = self.layer(layer);
                let (labels, sizes) = label_regions(&grid, self.width, self.height);
                // Pixels given another filament in this pass. A small region
                // beside one waits for the next pass and is judged as what
                // it has become part of; two small neighbours would
                // otherwise each take the other's filament and both stay.
                let mut changed = vec![false; grid.len()];
                let mut members: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
                for (i, &label) in labels.iter().enumerate() {
                    if sizes[label as usize] < min_px {
                        members[label as usize].push(i);
                    }
                }
                let mut absorbed = false;
                for pixels in members.iter().filter(|m| !m.is_empty()) {
                    let own = grid[pixels[0]];
                    if own == EMPTY {
                        continue;
                    }
                    if pixels.iter().any(|&i| neighbours(i, self.width, self.height).any(|n| changed[n])) {
                        continue;
                    }
                    let on_top = pixels.iter().any(|&i| self.stack(i).get(layer + 1).is_none_or(|&f| f == EMPTY));
                    let mut candidates: Vec<u8> = pixels
                        .iter()
                        .flat_map(|&i| neighbours(i, self.width, self.height))
                        .map(|n| grid[n])
                        .filter(|&f| f != own && f != EMPTY)
                        .filter(|&f| !(on_top && limits.never_on_top.contains(&usize::from(f))))
                        .collect();
                    candidates.sort_unstable();
                    candidates.dedup();
                    let mut best: Option<(u8, f32)> = None;
                    for &filament in &candidates {
                        let mut error = 0.0;
                        for &i in pixels {
                            stack.copy_from_slice(self.stack(i));
                            stack[layer] = filament;
                            error += delta_e(linear_to_oklab(model.color(&stack)), self.target[i]);
                        }
                        if best.is_none_or(|(_, least)| error < least) {
                            best = Some((filament, error));
                        }
                    }
                    let affordable = |error: f32| {
                        if limits.max_added_error.is_infinite() {
                            return true;
                        }
                        let now: f32 =
                            pixels.iter().map(|&i| delta_e(linear_to_oklab(model.color(self.stack(i))), self.target[i])).sum();
                        error - now <= limits.max_added_error * pixels.len() as f32
                    };
                    if let Some((filament, _)) = best.filter(|&(_, error)| affordable(error)) {
                        for &i in pixels {
                            self.stacks[i * self.depth + layer] = filament;
                            grid[i] = filament;
                            changed[i] = true;
                        }
                        absorbed = true;
                    }
                }
                if !absorbed {
                    break;
                }
            }
        }
    }
}

/// What absorbing a small region into its surroundings may not do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Absorb<'a> {
    /// Filaments that may not become a column's top layer.
    pub never_on_top: &'a [usize],
    /// The most color error, as [`delta_e`] per pixel of the region, that
    /// absorbing it may add.
    pub max_added_error: f32,
}

impl Default for Absorb<'_> {
    fn default() -> Self {
        Self { never_on_top: &[], max_added_error: f32::INFINITY }
    }
}

/// Chooses a stack for every pixel of `image`, which must already be at
/// print resolution (one pixel per extrusion width).
pub fn plan(image: &LinearImage, palette: &Palette, options: &PlanOptions) -> Plan {
    plan_watched(image, palette, options, &unwatched).expect("an unwatched run is never stopped")
}

/// As [`plan`], reporting to `watch` as it goes and stopping if it says so.
pub fn plan_watched(
    image: &LinearImage,
    palette: &Palette,
    options: &PlanOptions,
    watch: Watch,
) -> Result<Plan, Error> {
    reached(watch, Stage::Stacks)?;
    let mut target: Vec<Lab> = image.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
    if options.fit_lightness {
        fit_lightness(&mut target, palette.lightness_range());
    }
    let mut recipes = if options.dither > 0.0 {
        dither(&target, image.width, image.height, palette, options.dither.min(1.0))
    } else {
        map_range(target.len(), |i| palette.nearest(target[i]).0)
    };
    if options.smoothness > 0.0 {
        reached(watch, Stage::Stacks)?;
        smooth(&mut recipes, &target, image.width, image.height, palette, options.smoothness);
    }
    reached(watch, Stage::Tidying)?;
    let mut plan = Plan {
        width: image.width,
        height: image.height,
        depth: palette.config.color_layers,
        stacks: recipes.iter().flat_map(|&r| palette.recipe(r as usize).iter().copied()).collect(),
        target,
    };
    if options.min_region_px > 1 {
        plan.remove_small_regions(&palette.model, options.min_region_px);
    }
    Ok(plan)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerStats {
    /// Pixels printed with each filament of the palette.
    pub pixels: Vec<usize>,
    /// Separate connected regions across all filaments, not counting empty space.
    pub regions: usize,
    /// Regions smaller than the requested minimum area.
    pub small_regions: usize,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ErrorStats {
    pub mean: f32,
    pub median: f32,
    pub p95: f32,
    pub max: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanStats {
    /// Color error against the source image, as [`delta_e`].
    pub vs_source: ErrorStats,
    /// Color error against the lightness-fitted target.
    pub vs_target: ErrorStats,
    /// Distinct stacks in the plan.
    pub stacks_used: usize,
    /// One entry per color layer, lowest first.
    pub layers: Vec<LayerStats>,
}

impl PlanStats {
    /// Tool pickups needed for the color layers: one per filament present in
    /// each layer.
    pub fn tool_changes(&self) -> usize {
        self.layers.iter().map(|l| l.pixels.iter().filter(|&&n| n > 0).count()).sum()
    }

    pub fn regions(&self) -> usize {
        self.layers.iter().map(|l| l.regions).sum()
    }

    pub fn small_regions(&self) -> usize {
        self.layers.iter().map(|l| l.small_regions).sum()
    }
}

pub(crate) fn error_stats(mut errors: Vec<f32>) -> ErrorStats {
    if errors.is_empty() {
        return ErrorStats { mean: 0.0, median: 0.0, p95: 0.0, max: 0.0 };
    }
    errors.sort_by(f32::total_cmp);
    let at = |fraction: f32| errors[((errors.len() - 1) as f32 * fraction) as usize];
    ErrorStats {
        mean: errors.iter().sum::<f32>() / errors.len() as f32,
        median: at(0.5),
        p95: at(0.95),
        max: errors[errors.len() - 1],
    }
}

/// Per-pixel color error between two images in Oklab, as [`delta_e`].
pub fn pixel_errors(predicted: &[Lab], reference: &[Lab]) -> Vec<f32> {
    predicted.iter().zip(reference).map(|(&a, &b)| delta_e(a, b)).collect()
}

/// Measures a plan. `source` is the image the plan was made from, and
/// regions smaller than `min_region_px` pixels count as small.
pub fn stats(plan: &Plan, model: &StackModel, source: &LinearImage, min_region_px: usize) -> PlanStats {
    stats_judging(plan, model, source, min_region_px, None)
}

/// As [`stats`], with color error and the stacks used counted only where
/// `judged` is true: the pixels that carry the image. Layers count every
/// printed pixel, since every one of them costs printing.
pub fn stats_within(plan: &Plan, model: &StackModel, source: &LinearImage, min_region_px: usize, judged: &[bool]) -> PlanStats {
    assert_eq!(judged.len(), plan.width * plan.height, "one judgement per pixel");
    stats_judging(plan, model, source, min_region_px, Some(judged))
}

fn stats_judging(
    plan: &Plan,
    model: &StackModel,
    source: &LinearImage,
    min_region_px: usize,
    judged: Option<&[bool]>,
) -> PlanStats {
    let counts = |i: usize| judged.is_none_or(|judged| judged[i]);
    let source_lab: Vec<Lab> = source.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
    let predicted = plan.predicted_lab(model);
    let distinct: HashSet<&[u8]> =
        plan.stacks.chunks_exact(plan.depth).enumerate().filter(|&(i, _)| counts(i)).map(|(_, s)| s).collect();
    let only_judged = |errors: Vec<f32>| -> Vec<f32> {
        match judged {
            None => errors,
            Some(_) => errors.into_iter().enumerate().filter(|&(i, _)| counts(i)).map(|(_, e)| e).collect(),
        }
    };
    let layers = (0..plan.depth)
        .map(|layer| {
            let grid = plan.layer(layer);
            let mut pixels = vec![0usize; model.filament_count()];
            let (labels, sizes) = label_regions(&grid, plan.width, plan.height);
            let mut printed = vec![false; sizes.len()];
            for (&f, &label) in grid.iter().zip(&labels) {
                if f != EMPTY {
                    pixels[f as usize] += 1;
                    printed[label as usize] = true;
                }
            }
            let sizes: Vec<usize> = sizes.into_iter().zip(printed).filter(|&(_, p)| p).map(|(s, _)| s).collect();
            LayerStats {
                pixels,
                regions: sizes.len(),
                small_regions: sizes.iter().filter(|&&s| s < min_region_px).count(),
            }
        })
        .collect();
    PlanStats {
        vs_source: error_stats(only_judged(pixel_errors(&predicted, &source_lab))),
        vs_target: error_stats(only_judged(pixel_errors(&predicted, &plan.target))),
        stacks_used: distinct.len(),
        layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::StackConfig;
    use crate::recipe::tests::filament;

    fn palette() -> Palette {
        let set = [filament("White", [240, 240, 240], 4.0), filament("Black", [20, 20, 20], 0.3)];
        Palette::build(&set, 0, &StackConfig::default(), &Default::default()).unwrap()
    }

    fn image_of(palette: &Palette, indices: &[usize], width: usize) -> LinearImage {
        LinearImage {
            width,
            height: indices.len() / width,
            pixels: indices.iter().map(|&i| palette.linear[i]).collect(),
        }
    }

    fn exact() -> PlanOptions {
        PlanOptions { fit_lightness: false, ..PlanOptions::default() }
    }

    /// A row of nine white pixels, two layers deep, whose middle pixel has
    /// black on top and is meant to look `wanted`.
    fn dotted(model: &StackModel, wanted: &[u8]) -> Plan {
        let color = |stack: &[u8]| linear_to_oklab(model.color(stack));
        let mut target = vec![color(&[0, 0]); 9];
        target[4] = color(wanted);
        let mut stacks = vec![0; 18];
        stacks[9] = 1;
        Plan { width: 9, height: 1, depth: 2, stacks, target }
    }

    #[test]
    fn a_speck_is_absorbed_unless_that_costs_too_much_color() {
        let model = palette().model;
        let with_dot = dotted(&model, &[0, 0]).stacks;
        assert_ne!(with_dot, vec![0; 18]);

        // Asked to be black, the dot is still a speck: it stays when the
        // color it would cost is more than allowed, and goes by default.
        let mut plan = dotted(&model, &[0, 1]);
        plan.absorb_small_regions(&model, 3, &Absorb { max_added_error: 5.0, ..Absorb::default() });
        assert_eq!(plan.stacks, with_dot);
        plan.remove_small_regions(&model, 3);
        assert_eq!(plan.stacks, vec![0; 18]);

        // Where the dot was never wanted, losing it costs nothing.
        let mut plan = dotted(&model, &[0, 0]);
        plan.absorb_small_regions(&model, 3, &Absorb { max_added_error: 0.0, ..Absorb::default() });
        assert_eq!(plan.stacks, vec![0; 18]);
    }

    /// Two specks side by side, each of which would rather be the other's
    /// filament than the field's: they must not trade places and both stay.
    #[test]
    fn two_specks_side_by_side_do_not_trade_places() {
        let set = [filament("White", [240, 240, 240], 4.0), filament("Black", [20, 20, 20], 0.3), filament("Red", [200, 30, 30], 1.5)];
        let model = Palette::build(&set, 0, &StackConfig::default(), &Default::default()).unwrap().model;
        let (width, height) = (6, 3);
        // A field of filament 0 asked to be as it is, but for two pixels
        // of filaments 1 and 2 in the middle, each asked to be the other.
        let mut stacks = vec![0u8; width * height];
        let target = |f: u8| linear_to_oklab(model.color(&[f]));
        let mut wanted = vec![target(0); width * height];
        (stacks[8], stacks[9]) = (1, 2);
        (wanted[8], wanted[9]) = (target(2), target(1));
        let mut plan = Plan { width, height, depth: 1, stacks, target: wanted };
        plan.remove_small_regions(&model, 3);
        let (_, sizes) = label_regions(&plan.layer(0), width, height);
        assert!(sizes.iter().all(|&size| size >= 3), "{:?} leaves regions of {sizes:?}", plan.stacks);
    }

    #[test]
    fn absorbing_never_puts_a_covered_filament_on_top() {
        let model = palette().model;
        // White may not be on top, and white is all there is around the dot.
        let mut plan = dotted(&model, &[0, 0]);
        let with_dot = plan.stacks.clone();
        plan.absorb_small_regions(&model, 3, &Absorb { never_on_top: &[0], ..Absorb::default() });
        assert_eq!(plan.stacks, with_dot);

        // Under another layer the same change is allowed.
        let mut plan = Plan { depth: 3, stacks: [0, 0, 1].repeat(9), ..dotted(&model, &[0, 0]) };
        plan.stacks[4 * 3 + 1] = 1;
        plan.target = vec![linear_to_oklab(model.color(&[0, 0, 1])); 9];
        plan.absorb_small_regions(&model, 3, &Absorb { never_on_top: &[0], ..Absorb::default() });
        assert_eq!(plan.stacks, [0, 0, 1].repeat(9));
    }

    #[test]
    fn printable_colors_are_reproduced_exactly() {
        let palette = palette();
        let last = palette.len() - 1;
        let image = image_of(&palette, &[0, last, last, 0], 2);
        let plan = plan(&image, &palette, &exact());
        assert_eq!(plan.stack(0), palette.recipe(0));
        assert_eq!(plan.stack(1), palette.recipe(last));
        assert_eq!(plan.layer(0), [palette.recipe(0)[0], palette.recipe(last)[0], palette.recipe(last)[0], palette.recipe(0)[0]]);
        let stats = stats(&plan, &palette.model, &image, 2);
        assert!(stats.vs_source.max < 1e-3);
        assert_eq!(stats.stacks_used, 2);
        assert_eq!(plan.predicted(&palette.model).pixels, image.pixels);
    }

    #[test]
    fn lightness_fit_keeps_out_of_range_tones_distinct() {
        let palette = palette();
        // Three distinct tones lighter than any stack can print, plus a
        // mid-gray. (The darkest stack is seen as black, so no tone is too
        // dark to print.)
        let pixels: Vec<_> = [1.0, 0.98, 0.96, 0.2].iter().map(|&v| [v; 3]).collect();
        let image = LinearImage { width: 4, height: 1, pixels };
        let clipped = plan(&image, &palette, &exact());
        assert!((1..3).all(|i| clipped.stack(i) == clipped.stack(0)));
        let fitted = plan(&image, &palette, &PlanOptions::default());
        let [min, max] = palette.lightness_range();
        assert!(min < 0.2, "black is not shown as black: {min}");
        assert!((fitted.target[0][0] - max).abs() < 1e-6);
        assert!(fitted.target[0][0] > fitted.target[1][0]);
        assert!(fitted.target[1][0] > fitted.target[2][0]);
    }

    #[test]
    fn lightness_fit_bends_only_the_end_that_is_out_of_range() {
        // Printable lightness 0.4 to 0.9; the image runs from 0.2 to 0.8.
        let tones = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let mut target: Vec<Lab> = tones.iter().map(|&l| [l, 0.1, -0.1]).collect();
        fit_lightness(&mut target, [0.4, 0.9]);
        let fitted: Vec<f32> = target.iter().map(|lab| lab[0]).collect();
        // The darkest tone lands on the limit, order is kept, and from the
        // knee (as far inside the range as the image went outside) upward
        // nothing moves.
        assert!((fitted[0] - 0.4).abs() < 1e-6);
        assert!(fitted.windows(2).all(|w| w[0] < w[1]), "{fitted:?}");
        assert_eq!(fitted[4..], tones[4..]);
        assert!(fitted[3] > 0.5 && fitted[3] < 0.56, "{fitted:?}");
        assert!(target.iter().all(|lab| lab[1] == 0.1 && lab[2] == -0.1));

        // An image inside the range is untouched; one far outside at both
        // ends still fits, and keeps its middle.
        let mut inside: Vec<Lab> = vec![[0.5, 0.0, 0.0], [0.7, 0.0, 0.0]];
        fit_lightness(&mut inside, [0.4, 0.9]);
        assert_eq!(inside, [[0.5, 0.0, 0.0], [0.7, 0.0, 0.0]]);
        let mut wide: Vec<Lab> = [0.0, 0.3, 0.65, 0.9, 1.0].iter().map(|&l| [l, 0.0, 0.0]).collect();
        fit_lightness(&mut wide, [0.4, 0.9]);
        let fitted: Vec<f32> = wide.iter().map(|lab| lab[0]).collect();
        assert!((fitted[0] - 0.4).abs() < 1e-6 && (fitted[4] - 0.9).abs() < 1e-6, "{fitted:?}");
        assert!(fitted.windows(2).all(|w| w[0] < w[1]) && fitted[2] == 0.65, "{fitted:?}");
    }

    #[test]
    fn dithering_approximates_an_unprintable_tone_on_average() {
        let palette = palette();
        let lab = &palette.oklab;
        // Midway between two neighbouring printable grays.
        let mut by_lightness: Vec<usize> = (0..palette.len()).collect();
        by_lightness.sort_by(|&a, &b| lab[a][0].total_cmp(&lab[b][0]));
        let (a, b) = (by_lightness[by_lightness.len() / 2], by_lightness[by_lightness.len() / 2 + 1]);
        let wanted = 0.5 * (lab[a][0] + lab[b][0]);
        let target = vec![[wanted, 0.0, 0.0]; 32 * 32];
        let recipes = dither(&target, 32, 32, &palette, 1.0);
        let mean = recipes.iter().map(|&i| lab[i as usize][0]).sum::<f32>() / recipes.len() as f32;
        assert!((mean - wanted).abs() < 0.1 * (lab[b][0] - lab[a][0]).abs().max(1e-3));
        assert!(recipes.iter().any(|&r| r != recipes[0]));
    }

    /// A 9x9 image of one color with a single pixel of a slightly different one.
    fn speck(palette: &Palette) -> (LinearImage, usize, usize) {
        let lab = &palette.oklab;
        let field = 0;
        // The closest other color to the field's.
        let odd = (1..palette.len())
            .min_by(|&a, &b| delta_e(lab[a], lab[field]).total_cmp(&delta_e(lab[b], lab[field])))
            .unwrap();
        let mut indices = vec![field; 81];
        indices[40] = odd;
        (image_of(palette, &indices, 9), field, odd)
    }

    #[test]
    fn smoothing_removes_a_speck_only_when_cheap_enough() {
        let palette = palette();
        let (image, field, odd) = speck(&palette);
        let error = delta_e(palette.oklab[field], palette.oklab[odd]);
        let layers = f32::from(palette.layers_differing(field, odd));
        // Matching all four neighbours saves 4 * layers * smoothness.
        let threshold = error / (4.0 * layers);
        let keep = plan(&image, &palette, &PlanOptions { smoothness: threshold * 0.9, ..exact() });
        assert_eq!(keep.stack(40), palette.recipe(odd));
        let flatten = plan(&image, &palette, &PlanOptions { smoothness: threshold * 1.1, ..exact() });
        assert_eq!(flatten.stack(40), palette.recipe(field));
        assert!(flatten.stacks.chunks_exact(flatten.depth).all(|s| s == palette.recipe(field)));
    }

    #[test]
    fn small_regions_are_absorbed_layer_by_layer() {
        let palette = palette();
        let (image, field, _) = speck(&palette);
        let cleaned = plan(&image, &palette, &PlanOptions { min_region_px: 2, ..exact() });
        assert!(cleaned.stacks.chunks_exact(cleaned.depth).all(|s| s == palette.recipe(field)));
        let stats = stats(&cleaned, &palette.model, &image, 2);
        assert_eq!((stats.regions(), stats.small_regions()), (palette.config.color_layers, 0));
        let kept = plan(&image, &palette, &PlanOptions { min_region_px: 1, ..exact() });
        assert_ne!(kept.stack(40), palette.recipe(field));
    }

    #[test]
    fn empty_space_is_not_printed_or_counted() {
        let palette = palette();
        let model = &palette.model;
        // Two pixels: one full-height stack of white, one a single layer of black.
        let mut stacks = vec![0u8; 5];
        stacks.extend([1, EMPTY, EMPTY, EMPTY, EMPTY]);
        let plan = Plan { width: 2, height: 1, depth: 5, stacks, target: vec![[0.5, 0.0, 0.0]; 2] };
        assert_eq!(plan.predicted(model).pixels[1], model.color(&[1]));
        let image = LinearImage { width: 2, height: 1, pixels: vec![[0.2; 3]; 2] };
        let stats = stats(&plan, model, &image, 1);
        assert_eq!(stats.layers[0].pixels, [1, 1]);
        assert_eq!(stats.layers[1].pixels, [1, 0]);
        assert_eq!(stats.regions(), 2 + 4);
        assert_eq!(stats.tool_changes(), 2 + 4);
        assert_eq!(stats.stacks_used, 2);
    }

    #[test]
    fn cleanup_neither_fills_empty_space_nor_creates_it() {
        let palette = palette();
        // A row of five columns, two layers deep: white, then black on top
        // except a lone white pixel in the middle of the top layer, and the
        // last column one layer tall.
        let mut stacks = vec![0, 1, 0, 1, 0, 0, 0, 1, 0, EMPTY];
        let target = vec![[0.5, 0.0, 0.0]; 5];
        let mut plan = Plan { width: 5, height: 1, depth: 2, stacks: stacks.clone(), target };
        plan.remove_small_regions(&palette.model, 2);
        // The lone white pixel joins the black around it; the empty space
        // stays empty and the short column beside it stays short.
        stacks[5] = 1;
        assert_eq!(plan.stacks, stacks);
    }

    #[test]
    fn regions_are_labelled_by_connectivity() {
        // 1 1 0
        // 0 1 0
        // 1 0 0
        let grid = [1, 1, 0, 0, 1, 0, 1, 0, 0];
        let (labels, sizes) = label_regions(&grid, 3, 3);
        assert_eq!(labels, [0, 0, 1, 2, 0, 1, 3, 1, 1]);
        assert_eq!(sizes, [3, 4, 1, 1]);
    }

    #[test]
    fn tool_changes_count_filaments_per_layer() {
        let palette = palette();
        let all_white = (0..palette.len()).find(|&i| palette.recipe(i).iter().all(|&f| f == 0)).unwrap();
        let image = image_of(&palette, &[all_white; 4], 2);
        let plan = plan(&image, &palette, &exact());
        let stats = stats(&plan, &palette.model, &image, 2);
        assert_eq!(stats.tool_changes(), palette.config.color_layers);
        assert!(stats.layers.iter().all(|l| l.regions == 1 && l.small_regions == 0));
    }
}
