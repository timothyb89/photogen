//! Luminance-first planning: a relief whose height carries the image's tones.
//!
//! Every pixel is a column that stops at its own height. What a column is
//! made of, layer by layer, is fixed by its ramp: a sequence of filament
//! slabs chosen so that the color seen from above gets steadily lighter (or
//! steadily darker) as the column grows. A pixel then only chooses how tall
//! to be, so within one ramp each printed layer is a contour of a smooth
//! field, which is what gives single-ramp prints their clean tonal detail.
//!
//! Color comes from letting different parts of the image use different
//! ramps. The planner picks the few ramps that together cover the image's
//! colors best, divides the image into regions by ramp along its own edges,
//! and sets heights.

use std::collections::HashMap;

use crate::Error;
use crate::color::{Lab, delta_e, dist2, linear_to_oklab};
use crate::filament::Filament;
use crate::optics::EstimateParams;
use crate::par::map_range;
use crate::plan::{Plan, fit_lightness, label_regions, neighbours};
use crate::raster::LinearImage;
use crate::recipe::{EMPTY, StackConfig, StackModel};
use crate::segment::{label_graph, superpixels};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefOptions {
    /// How many different ramps the image may be divided between. One gives
    /// a classic single-ramp print.
    pub ramps: usize,
    /// Most filament slabs in one ramp.
    pub max_slabs: usize,
    /// What a border between regions on different ramps costs, as color
    /// error ([`delta_e`]) per pixel of its length. Higher gives fewer,
    /// larger regions; zero lets every pixel take its best ramp.
    pub region_smoothness: f32,
    /// Size in pixels of the pieces the image is cut into along its edges
    /// before they are shared out between ramps.
    pub piece_px: usize,
    /// Color error a pixel accepts per layer of height closer to a neighbour
    /// on the same ramp.
    pub height_smoothness: f32,
    /// Regions of one ramp smaller than this many pixels join a neighbour.
    pub min_region_px: usize,
    /// Bumps and pits in the relief smaller than this many pixels are
    /// levelled, and specks of one filament this small within a layer take
    /// the filament around them, since each would be a separate dot to
    /// print in every layer it spans.
    pub min_island_px: usize,
    /// Compress the image's lightness range into what the filaments can
    /// print instead of clipping highlights and shadows.
    pub fit_lightness: bool,
}

impl Default for ReliefOptions {
    fn default() -> Self {
        Self {
            ramps: 3,
            max_slabs: 4,
            region_smoothness: 4.0,
            piece_px: 36,
            height_smoothness: 0.5,
            min_region_px: 25,
            min_island_px: 6,
            fit_lightness: true,
        }
    }
}

/// A planned relief print.
#[derive(Clone, Debug, PartialEq)]
pub struct Relief {
    /// The stacks to print. Each follows its pixel's ramp up to its height,
    /// except where a speck within a layer was given its surroundings'
    /// filament.
    pub plan: Plan,
    /// The ramps in use: a filament index per layer, bottom first.
    pub ramps: Vec<Vec<u8>>,
    /// Index into `ramps` for every pixel.
    pub ramp_of: Vec<u8>,
    /// Layers printed above the base at every pixel.
    pub heights: Vec<u8>,
}

/// Upper bound on ramps considered, to bound time and memory.
const MAX_CANDIDATES: usize = 60_000;

/// The image's colors are summarized by at most this many clusters when
/// choosing ramps.
const MAX_CLUSTERS: usize = 512;

/// Lightness may run this far against a ramp's overall direction from one
/// layer to the next before the ramp is rejected as not monotonic.
const LIGHTNESS_SLACK: f32 = 0.004;

/// Height differences beyond this many layers cost no more, so that real
/// edges in the image are not flattened.
const HEIGHT_TRUNCATION: i32 = 3;

const MAX_SWEEPS: usize = 10;

/// How squarely the image is cut into pieces: the color difference that
/// counts as much as a piece's width.
const PIECE_COMPACTNESS: f32 = 8.0;

/// A border between pieces whose mean colors differ by this much costs
/// about a third of one inside a flat area, down to `EDGE_FLOOR` of it for
/// the strongest edges, so that regions prefer to end where the image does.
const EDGE_CONTRAST: f32 = 6.0;
const EDGE_FLOOR: f32 = 0.2;

/// Weights for links between pixels side by side and diagonally, chosen so
/// that the links a line crosses add up to about its true length whichever
/// way it runs. With side-by-side links alone a diagonal border costs the
/// same as a staircase and comes out as one.
const SIDE_LINK: f32 = std::f32::consts::FRAC_PI_8;
const DIAGONAL_LINK: f32 = std::f32::consts::FRAC_PI_8 * std::f32::consts::FRAC_1_SQRT_2;

/// Every ramp of `depth` layers made of up to `max_slabs` slabs, each of a
/// different filament.
fn enumerate_ramps(filaments: usize, depth: usize, max_slabs: usize) -> Vec<Vec<u8>> {
    fn recurse(ramp: &mut Vec<u8>, used: &mut [bool], slabs_left: usize, depth: usize, out: &mut Vec<Vec<u8>>) {
        let start = ramp.len();
        for f in 0..used.len() {
            if used[f] {
                continue;
            }
            used[f] = true;
            // This slab runs to the top...
            ramp.resize(depth, f as u8);
            out.push(ramp.clone());
            // ...or stops short and another follows.
            if slabs_left > 1 {
                for end in start + 1..depth {
                    ramp.truncate(start);
                    ramp.resize(end, f as u8);
                    recurse(ramp, used, slabs_left - 1, depth, out);
                }
            }
            ramp.truncate(start);
            used[f] = false;
        }
    }
    let mut out = Vec::new();
    if depth > 0 && max_slabs > 0 {
        recurse(&mut Vec::with_capacity(depth), &mut vec![false; filaments], max_slabs, depth, &mut out);
    }
    out
}

fn ramp_count(filaments: usize, depth: usize, max_slabs: usize) -> usize {
    // Ordered choices of s filaments times ways to cut depth layers into s runs.
    let mut total = 0usize;
    let (mut orders, mut cuts) = (1usize, 1usize);
    for s in 1..=max_slabs.min(filaments).min(depth) {
        orders = orders.saturating_mul(filaments + 1 - s);
        if s > 1 {
            cuts = cuts.saturating_mul(depth + 1 - s) / (s - 1);
        }
        total = total.saturating_add(orders.saturating_mul(cuts));
    }
    total
}

fn is_monotonic(curve: &[Lab]) -> bool {
    let rising = curve.windows(2).all(|w| w[1][0] >= w[0][0] - LIGHTNESS_SLACK);
    let falling = curve.windows(2).all(|w| w[1][0] <= w[0][0] + LIGHTNESS_SLACK);
    rising || falling
}

/// Summarizes colors as weighted cluster centres: the means of the occupied
/// cells of an Oklab grid, coarsened until there are few enough.
fn clusters(colors: &[Lab]) -> Vec<(Lab, f32)> {
    let mut cell = 0.02f32;
    loop {
        let mut cells: HashMap<[i32; 3], ([f64; 3], u32)> = HashMap::new();
        for lab in colors {
            let entry = cells.entry(lab.map(|v| (v / cell).floor() as i32)).or_default();
            for (sum, &value) in entry.0.iter_mut().zip(lab) {
                *sum += f64::from(value);
            }
            entry.1 += 1;
        }
        if cells.len() <= MAX_CLUSTERS {
            let mut out: Vec<(Lab, f32)> =
                cells.values().map(|(sum, n)| (sum.map(|v| (v / f64::from(*n)) as f32), *n as f32)).collect();
            // Hash order is arbitrary; sort so results are reproducible.
            out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            return out;
        }
        cell *= 1.25;
    }
}

/// Best height on a ramp's color curve for a target, and its color error.
fn closest_height(curve: &[Lab], target: Lab) -> (u8, f32) {
    let mut best = (0u8, f32::INFINITY);
    for (h, &lab) in curve.iter().enumerate() {
        let error = delta_e(lab, target);
        if error < best.1 {
            best = (h as u8, error);
        }
    }
    best
}

/// Picks up to `count` curves that together leave the clusters the least
/// color error, each cluster using whichever picked curve suits it best.
///
/// Picks are first made greedily, each the curve that most improves on those
/// before it. Greedy alone tends to open with a compromise that half-serves
/// two groups of colors, so each pick is then reconsidered against every
/// alternative, with the others held fixed, until no swap helps.
fn select(curves: &[Vec<Lab>], clusters: &[(Lab, f32)], count: usize) -> Vec<usize> {
    let costs: Vec<Vec<f32>> =
        map_range(curves.len(), |r| clusters.iter().map(|&(lab, _)| closest_height(&curves[r], lab).1).collect());
    // Total error if `r` joined curves that already achieve `others`.
    let with = |r: usize, others: &[f32]| -> f64 {
        clusters.iter().zip(&costs[r]).zip(others).map(|((&(_, w), &c), &o)| f64::from(w * c.min(o))).sum()
    };
    let best_addition = |others: &[f32]| {
        let totals = map_range(curves.len(), |r| with(r, others));
        totals.into_iter().enumerate().min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let achieved = |picked: &[usize], skip: Option<usize>| {
        let mut best = vec![f32::INFINITY; clusters.len()];
        for (slot, &r) in picked.iter().enumerate() {
            if Some(slot) != skip {
                for (b, &c) in best.iter_mut().zip(&costs[r]) {
                    *b = b.min(c);
                }
            }
        }
        best
    };

    let mut picked: Vec<usize> = Vec::new();
    let mut total = f64::INFINITY;
    while picked.len() < count {
        let Some((r, least)) = best_addition(&achieved(&picked, None)) else { break };
        // Stop when another ramp no longer helps.
        if least >= total * (1.0 - 1e-6) {
            break;
        }
        total = least;
        picked.push(r);
    }
    for _ in 0..MAX_SWEEPS {
        let mut swapped = false;
        for slot in 0..picked.len() {
            if let Some((r, least)) = best_addition(&achieved(&picked, Some(slot)))
                && least < total * (1.0 - 1e-6)
            {
                picked[slot] = r;
                total = least;
                swapped = true;
            }
        }
        if !swapped {
            break;
        }
    }
    picked
}

/// Divides the image between the chosen ramps. The image is cut into
/// pieces along its edges and the pieces are shared out to minimize color
/// error plus `smoothness` per pixel of border between ramps (less across
/// strong edges). Regions smaller than `min_px` are then absorbed.
///
/// `error` holds each pixel's color error on each ramp.
fn assign_ramps(target: &[Lab], error: &[f32], ramps: usize, width: usize, options: &ReliefOptions) -> Vec<u8> {
    let (pixels, height) = (target.len(), target.len() / width.max(1));
    let (smoothness, min_px) = (options.region_smoothness, options.min_region_px);
    let best = |p: usize| (0..ramps).min_by(|&a, &b| error[p * ramps + a].total_cmp(&error[p * ramps + b])).unwrap_or(0) as u8;
    if ramps < 2 {
        return vec![0; pixels];
    }
    let ease = |a: Lab, b: Lab| {
        let contrast = 100.0 * dist2(a, b).sqrt() / EDGE_CONTRAST;
        EDGE_FLOOR + (1.0 - EDGE_FLOOR) * (-contrast * contrast).exp()
    };
    let mut labels: Vec<u8> = if smoothness > 0.0 {
        // Coarsely first, piece by piece, which settles where the regions
        // are; then pixel by pixel from there, which settles their outlines.
        let pieces = superpixels(target, width, height, options.piece_px, PIECE_COMPACTNESS);
        let mut cost = vec![0.0f32; pieces.count * ramps];
        let mut color = vec![([0.0f32; 3], 0u32); pieces.count];
        for (p, &piece) in pieces.piece_of.iter().enumerate() {
            let piece = piece as usize;
            for k in 0..ramps {
                cost[piece * ramps + k] += error[p * ramps + k];
            }
            for (sum, v) in color[piece].0.iter_mut().zip(target[p]) {
                *sum += v;
            }
            color[piece].1 += 1;
        }
        let mean = |piece: u32| -> Lab { color[piece as usize].0.map(|v| v / color[piece as usize].1 as f32) };
        let borders: Vec<(u32, u32, f32)> = pieces
            .borders()
            .into_iter()
            .map(|(a, b, length)| (a, b, smoothness * length as f32 * ease(mean(a), mean(b))))
            .collect();
        let chosen = label_graph(&cost, ramps, &borders, None);
        let coarse: Vec<u8> = pieces.piece_of.iter().map(|&piece| chosen[piece as usize]).collect();

        let mut links: Vec<(u32, u32, f32)> = Vec::with_capacity(4 * pixels);
        for p in 0..pixels {
            let (x, y) = (p % width, p / width);
            let around = [
                (x + 1 < width).then(|| (p + 1, SIDE_LINK)),
                (y + 1 < height).then(|| (p + width, SIDE_LINK)),
                (x + 1 < width && y + 1 < height).then(|| (p + width + 1, DIAGONAL_LINK)),
                (x > 0 && y + 1 < height).then(|| (p + width - 1, DIAGONAL_LINK)),
            ];
            for (n, link) in around.into_iter().flatten() {
                links.push((p as u32, n as u32, smoothness * link * ease(target[p], target[n])));
            }
        }
        label_graph(error, ramps, &links, Some(&coarse))
    } else {
        (0..pixels).map(best).collect()
    };
    for _ in 0..MAX_SWEEPS {
        let (regions, sizes) = label_regions(&labels, width, height);
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
        for (p, &region) in regions.iter().enumerate() {
            if sizes[region as usize] < min_px {
                members[region as usize].push(p);
            }
        }
        let mut absorbed = false;
        for region in members.iter().filter(|m| !m.is_empty()) {
            let own = labels[region[0]];
            let mut bordering: Vec<u8> = region
                .iter()
                .flat_map(|&p| neighbours(p, width, height))
                .map(|n| labels[n])
                .filter(|&k| k != own)
                .collect();
            bordering.sort_unstable();
            bordering.dedup();
            let total = |k: u8| region.iter().map(|&p| error[p * ramps + k as usize]).sum::<f32>();
            if let Some(&k) = bordering.iter().min_by(|&&a, &&b| total(a).total_cmp(&total(b))) {
                for &p in region {
                    labels[p] = k;
                }
                absorbed = true;
            }
        }
        if !absorbed {
            break;
        }
    }
    labels
}

/// Sets every pixel's height: the best color match on its ramp, pulled
/// toward the heights of neighbours on the same ramp.
fn assign_heights(
    target: &[Lab],
    curves: &[Vec<Lab>],
    ramp_of: &[u8],
    width: usize,
    height: usize,
    smoothness: f32,
) -> Vec<u8> {
    let mut heights: Vec<u8> =
        map_range(target.len(), |p| closest_height(&curves[ramp_of[p] as usize], target[p]).0);
    if smoothness <= 0.0 {
        return heights;
    }
    for _ in 0..MAX_SWEEPS {
        let mut changed = 0;
        for p in 0..target.len() {
            let curve = &curves[ramp_of[p] as usize];
            let mut best = (heights[p], f32::INFINITY);
            for (h, &lab) in curve.iter().enumerate() {
                let mut cost = delta_e(lab, target[p]);
                for n in neighbours(p, width, height) {
                    if ramp_of[n] == ramp_of[p] {
                        let step = (h as i32 - i32::from(heights[n])).abs().min(HEIGHT_TRUNCATION);
                        cost += smoothness * step as f32;
                    }
                }
                if cost < best.1 {
                    best = (h as u8, cost);
                }
            }
            if best.0 != heights[p] {
                heights[p] = best.0;
                changed += 1;
            }
        }
        if changed * 1000 < target.len() {
            break;
        }
    }
    // A pixel standing two or more layers clear of every neighbour on its
    // ramp is a spike or pit one nozzle-width across, which cannot print
    // cleanly: level it with its neighbours.
    let settled = heights.clone();
    for p in 0..target.len() {
        let mut around: Vec<u8> =
            neighbours(p, width, height).filter(|&n| ramp_of[n] == ramp_of[p]).map(|n| settled[n]).collect();
        if around.len() >= 2 && around.iter().all(|&h| settled[p].abs_diff(h) >= 2) {
            around.sort_unstable();
            heights[p] = around[around.len() / 2];
        }
    }
    heights
}

/// Levels bumps and pits of fewer than `min_px` pixels: first pits are
/// filled from the bottom up, then bumps are shaved from the top down, a
/// layer at a time, until what remains at every level is large enough to
/// print as more than a speck.
fn level_islands(heights: &mut [u8], width: usize, height: usize, depth: usize, min_px: usize) {
    if min_px < 2 {
        return;
    }
    let pass = |heights: &mut [u8], level: u8, pits: bool| {
        let inside: Vec<u8> = heights.iter().map(|&h| u8::from((h < level) == pits)).collect();
        let (regions, sizes) = label_regions(&inside, width, height);
        for (p, &region) in regions.iter().enumerate() {
            if inside[p] == 1 && sizes[region as usize] < min_px {
                heights[p] = if pits { level } else { level - 1 };
            }
        }
    };
    for level in 1..=depth as u8 {
        pass(heights, level, true);
    }
    for level in (1..=depth as u8).rev() {
        pass(heights, level, false);
    }
}

/// Plans a relief print of `image`, which must already be at print
/// resolution. `config.color_layers` is the tallest a column may be.
pub fn plan_relief(
    image: &LinearImage,
    filaments: &[Filament],
    base: usize,
    config: &StackConfig,
    params: &EstimateParams,
    options: &ReliefOptions,
) -> Result<(Relief, StackModel), Error> {
    let depth = config.color_layers;
    if filaments.is_empty() || base >= filaments.len() || filaments.len() >= usize::from(EMPTY) {
        return Err(Error::InvalidStack("need 1-254 filaments and a base among them".into()));
    }
    if depth == 0 || depth >= usize::from(u8::MAX) || options.ramps == 0 || options.ramps > usize::from(u8::MAX) {
        return Err(Error::InvalidStack("relief needs 1-254 layers and 1-255 ramps".into()));
    }
    let candidates = ramp_count(filaments.len(), depth, options.max_slabs);
    if candidates == 0 || candidates > MAX_CANDIDATES {
        return Err(Error::InvalidStack(format!(
            "{} filaments in up to {} slabs over {depth} layers gives {candidates} ramps; \
             the limit is {MAX_CANDIDATES}, so use fewer layers or slabs",
            filaments.len(),
            options.max_slabs
        )));
    }

    let model = StackModel::new(filaments, base, config, params);
    let all = enumerate_ramps(filaments.len(), depth, options.max_slabs);
    let all_curves: Vec<Vec<Lab>> =
        map_range(all.len(), |r| model.build_up(&all[r]).into_iter().map(linear_to_oklab).collect());
    // A ramp that starts with more of the base's own filament only makes
    // every column taller for the same colors, so those are left out. The
    // rest are tried simplest first, so that ties go to the fewest slabs.
    let slabs = |ramp: &[u8]| 1 + ramp.windows(2).filter(|w| w[0] != w[1]).count();
    let mut usable: Vec<usize> = (0..all.len())
        .filter(|&r| is_monotonic(&all_curves[r]) && (all[r][0] as usize != base || filaments.len() == 1))
        .collect();
    usable.sort_by_key(|&r| slabs(&all[r]));
    let curves: Vec<Vec<Lab>> = usable.iter().map(|&r| all_curves[r].clone()).collect();

    let mut target: Vec<Lab> = image.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
    if options.fit_lightness {
        let range = curves.iter().flatten().fold([f32::INFINITY, f32::NEG_INFINITY], |acc, lab| {
            [acc[0].min(lab[0]), acc[1].max(lab[0])]
        });
        fit_lightness(&mut target, range);
    }

    let picked = select(&curves, &clusters(&target), options.ramps);
    let ramps: Vec<Vec<u8>> = picked.iter().map(|&r| all[usable[r]].clone()).collect();
    let curves: Vec<Vec<Lab>> = picked.iter().map(|&r| curves[r].clone()).collect();

    let count = ramps.len();
    let error: Vec<f32> =
        map_range(target.len() * count, |i| closest_height(&curves[i % count], target[i / count]).1);
    let ramp_of = assign_ramps(&target, &error, count, image.width, options);
    let mut heights = assign_heights(&target, &curves, &ramp_of, image.width, image.height, options.height_smoothness);
    level_islands(&mut heights, image.width, image.height, depth, options.min_island_px);

    let mut stacks = vec![EMPTY; target.len() * depth];
    for (p, (&ramp, &h)) in ramp_of.iter().zip(&heights).enumerate() {
        let h = usize::from(h);
        stacks[p * depth..p * depth + h].copy_from_slice(&ramps[ramp as usize][..h]);
    }
    let mut plan = Plan { width: image.width, height: image.height, depth, stacks, target };
    // Where regions on different ramps meet, a layer can still hold slivers
    // of one filament in another; those take the neighbouring filament.
    plan.remove_small_regions(&model, options.min_island_px);
    Ok((Relief { plan, ramps, ramp_of, heights }, model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::srgb8_to_linear;
    use crate::recipe::tests::filament;

    fn set() -> Vec<Filament> {
        vec![
            filament("Black", [20, 20, 20], 0.3),
            filament("White", [240, 240, 240], 4.0),
            filament("Red", [200, 30, 30], 2.0),
            filament("Blue", [20, 60, 200], 2.0),
        ]
    }

    fn config(layers: usize) -> StackConfig {
        StackConfig { color_layers: layers, ..StackConfig::default() }
    }

    fn sharp() -> ReliefOptions {
        ReliefOptions {
            region_smoothness: 0.0,
            height_smoothness: 0.0,
            min_region_px: 0,
            min_island_px: 0,
            fit_lightness: false,
            ..Default::default()
        }
    }

    #[test]
    fn ramps_are_enumerated_without_repeats() {
        let mut ramps = enumerate_ramps(2, 3, 2);
        ramps.sort();
        assert_eq!(ramps, [[0, 0, 0], [0, 0, 1], [0, 1, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]]);
        assert_eq!(ramp_count(2, 3, 2), 6);
        for (f, d, s) in [(4, 12, 4), (4, 20, 3), (3, 5, 4), (5, 6, 1), (4, 2, 4)] {
            let ramps = enumerate_ramps(f, d, s);
            assert_eq!(ramps.len(), ramp_count(f, d, s), "{f} filaments, {d} layers, {s} slabs");
            let mut unique = ramps.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), ramps.len());
        }
        assert_eq!(ramp_count(4, 20, 4), 4 + 12 * 19 + 24 * 171 + 24 * 969);
    }

    #[test]
    fn monotonic_means_lightness_never_turns_around() {
        let l = |values: &[f32]| values.iter().map(|&v| [v, 0.0, 0.0]).collect::<Vec<Lab>>();
        assert!(is_monotonic(&l(&[0.2, 0.4, 0.4, 0.9])));
        assert!(is_monotonic(&l(&[0.9, 0.5, 0.1])));
        assert!(is_monotonic(&l(&[0.2, 0.4, 0.399, 0.9])));
        assert!(!is_monotonic(&l(&[0.2, 0.6, 0.4, 0.9])));
    }

    #[test]
    fn a_gray_ramp_becomes_a_staircase_of_one_ramp() {
        // Left to right, dark to light, in colors a white-on-black ramp makes.
        let filaments = set();
        let config = config(12);
        let model = StackModel::new(&filaments, 0, &config, &Default::default());
        let pixels = model.build_up(&[1; 12]);
        let image = LinearImage { width: pixels.len(), height: 1, pixels };
        let (relief, _) =
            plan_relief(&image, &filaments, 0, &config, &Default::default(), &ReliefOptions { ramps: 1, ..sharp() }).unwrap();
        assert_eq!(relief.ramps, [vec![1u8; 12]]);
        assert_eq!(relief.heights, (0..=12).collect::<Vec<u8>>());
        for (p, stack) in relief.plan.stacks.as_chunks::<12>().0.iter().enumerate() {
            assert!(stack[..p].iter().all(|&f| f == 1) && stack[p..].iter().all(|&f| f == EMPTY));
        }
        assert_eq!(relief.plan.predicted(&model).pixels, image.pixels);
    }

    #[test]
    fn differently_colored_halves_get_their_own_ramps() {
        let filaments = set();
        let config = config(8);
        let model = StackModel::new(&filaments, 0, &config, &Default::default());
        // Left half builds up red on the black base, right half blue.
        let (red, blue) = (model.build_up(&[2; 8]), model.build_up(&[3; 8]));
        let width = 12;
        let mut pixels = Vec::new();
        for y in 0..9 {
            for x in 0..width {
                pixels.push(if x < width / 2 { red[y] } else { blue[y] });
            }
        }
        let image = LinearImage { width, height: 9, pixels };
        let options = ReliefOptions { ramps: 2, ..ReliefOptions::default() };
        let (relief, model) = plan_relief(&image, &filaments, 0, &config, &Default::default(), &ReliefOptions { fit_lightness: false, ..options }).unwrap();
        assert_eq!(relief.ramps.len(), 2);
        // The top row is bare base on both sides, so either ramp suits it;
        // below it the halves must differ.
        let left = relief.ramp_of[width];
        let right = relief.ramp_of[2 * width - 1];
        assert_ne!(left, right);
        for (p, &ramp) in relief.ramp_of.iter().enumerate().skip(width) {
            assert_eq!(ramp, if p % width < width / 2 { left } else { right });
        }
        assert!(relief.ramps[left as usize].contains(&2) && !relief.ramps[left as usize].contains(&3));
        assert!(relief.ramps[right as usize].contains(&3) && !relief.ramps[right as usize].contains(&2));
        // Rows get taller down the image, the same on both sides.
        assert!(relief.heights[..width].iter().all(|&h| h == 0));
        assert!(relief.heights[8 * width..].iter().all(|&h| h == 8));
        let predicted = relief.plan.predicted_lab(&model);
        let worst = predicted.iter().zip(&relief.plan.target).map(|(&a, &b)| delta_e(a, b)).fold(0.0, f32::max);
        assert!(worst < 1.0, "worst error {worst}");
    }

    #[test]
    fn stray_pixels_join_the_surrounding_region_and_height() {
        let filaments = set();
        let config = config(8);
        let model = StackModel::new(&filaments, 0, &config, &Default::default());
        let (red, blue) = (model.build_up(&[2; 8]), model.build_up(&[3; 8]));
        // A red field at height 4 with one blue pixel and one taller pixel,
        // beside a blue field so that both ramps are worth having.
        let width = 14;
        let mut pixels = Vec::new();
        for _ in 0..7 {
            for x in 0..width {
                pixels.push(if x < 7 { red[4] } else { blue[4] });
            }
        }
        pixels[3 * width + 3] = blue[4];
        pixels[5 * width + 2] = red[5];
        let image = LinearImage { width, height: 7, pixels };
        let base = ReliefOptions { ramps: 2, fit_lightness: false, ..ReliefOptions::default() };
        let (kept, _) = plan_relief(&image, &filaments, 0, &config, &Default::default(), &ReliefOptions { ramps: 2, ..sharp() }).unwrap();
        assert_ne!(kept.ramp_of[3 * width + 3], kept.ramp_of[0]);
        assert_eq!(kept.heights[5 * width + 2], 5);
        let (smoothed, _) = plan_relief(&image, &filaments, 0, &config, &Default::default(), &base).unwrap();
        assert!(smoothed.ramp_of.iter().enumerate().all(|(p, &r)| r == smoothed.ramp_of[if p % width < 7 { 0 } else { width - 1 }]));
        assert!(smoothed.heights.iter().all(|&h| h == 4));
    }

    #[test]
    fn specks_of_height_are_levelled_but_real_features_kept() {
        // A plateau at height 3 with a one-pixel pit, a one-pixel spike and
        // a 3 x 3 raised block.
        let (width, height) = (10, 6);
        let mut heights = vec![3u8; width * height];
        heights[width + 1] = 0;
        heights[4 * width + 2] = 6;
        for y in 1..4 {
            for x in 5..8 {
                heights[y * width + x] = 5;
            }
        }
        let mut levelled = heights.clone();
        level_islands(&mut levelled, width, height, 8, 4);
        heights[width + 1] = 3;
        heights[4 * width + 2] = 3;
        assert_eq!(levelled, heights);
        // Asking for nothing changes nothing.
        let mut untouched = vec![3, 0, 3, 3];
        level_islands(&mut untouched, 4, 1, 8, 0);
        assert_eq!(untouched, [3, 0, 3, 3]);
    }

    #[test]
    fn regions_are_coherent_where_two_ramps_suit_almost_equally() {
        // An even gray image. The left edge clearly suits ramp 0 and the
        // right edge ramp 1; in the wide band between, each pixel prefers
        // one or the other slightly, at random.
        let (width, height) = (36, 18);
        let coin = |p: usize| (p as u32).wrapping_mul(2_654_435_761) >> 16 & 1 == 0;
        let target = vec![[0.5, 0.0, 0.0]; width * height];
        let mut error = Vec::new();
        for p in 0..width * height {
            error.extend(match p % width {
                0..8 => [0.0, 10.0],
                28.. => [10.0, 0.0],
                _ if coin(p) => [1.0, 2.0],
                _ => [2.0, 1.0],
            });
        }
        // Regions, and how often the ramp changes along the rows.
        let outcome = |region_smoothness: f32| {
            let options = ReliefOptions { region_smoothness, min_region_px: 0, ..Default::default() };
            let ramp_of = assign_ramps(&target, &error, 2, width, &options);
            let changes = ramp_of.chunks(width).map(|row| row.windows(2).filter(|w| w[0] != w[1]).count()).sum::<usize>();
            (label_regions(&ramp_of, width, height).1.len(), changes)
        };
        let ragged = outcome(0.0);
        assert!(ragged.0 > 50 && ragged.1 > 5 * height, "{ragged:?}");
        let coherent = outcome(ReliefOptions::default().region_smoothness);
        assert_eq!(coherent, (2, height));
    }

    #[test]
    fn extra_ramps_are_not_used_when_they_do_not_help() {
        let filaments = set();
        let image = LinearImage { width: 4, height: 4, pixels: vec![srgb8_to_linear([20, 20, 20]); 16] };
        let (relief, _) = plan_relief(&image, &filaments, 0, &config(6), &Default::default(), &ReliefOptions { ramps: 5, ..sharp() }).unwrap();
        assert!(relief.ramps.len() < 5);
    }

    #[test]
    fn rejects_requests_that_are_too_large_or_empty() {
        let filaments = set();
        let image = LinearImage { width: 1, height: 1, pixels: vec![[0.5; 3]] };
        let plan = |layers, options: ReliefOptions| plan_relief(&image, &filaments, 0, &config(layers), &Default::default(), &options);
        assert!(plan(60, ReliefOptions::default()).is_err());
        assert!(plan(0, ReliefOptions::default()).is_err());
        assert!(plan(8, ReliefOptions { ramps: 0, ..Default::default() }).is_err());
        assert!(plan_relief(&image, &filaments, 9, &config(8), &Default::default(), &Default::default()).is_err());
    }
}
