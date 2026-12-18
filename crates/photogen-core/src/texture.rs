//! Shaping a print's surface by the scene's depth.
//!
//! The texture goes under the color, not in it: the base rises and falls
//! with a height field and each pixel's color stack rides on top. Over a
//! base that hides what is beneath it, a stack looks the same however thick
//! the base, so the colors are those of the level print.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{Lab, delta_e};
use crate::plan::{Plan, label_regions, neighbours};
use crate::raster::LinearImage;
use crate::recipe::EMPTY;

/// How near each point of a scene is to the camera, in any units: only the
/// order and the proportions matter. Larger is nearer.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthMap {
    pub width: usize,
    pub height: usize,
    /// Row-major, row 0 at the top.
    pub nearness: Vec<f32>,
}

/// The share of pixels ignored at each end when finding a depth map's
/// range, so a few stray values do not flatten everything else.
const RANGE_TRIM: f32 = 0.01;

/// Width, in pixels, of the blur a depth map gets before it is cut into
/// layers unless another is asked for: enough to keep a model's pixel noise
/// from becoming specks.
pub const BLUR_PX: f32 = 1.0;

/// How far, in pixels, a rise is looked for around each point to tell
/// whether the surface there is steep.
const STEEP_RADIUS_PX: usize = 2;

/// What crossing a color difference of one [`delta_e`] costs, in pixels of
/// distance, when a steep part is split along the picture's edges. A
/// strong edge (20 or more) outweighs the whole width of a steep part, the
/// grain within one thing (2 to 5) does not.
pub(crate) const EDGE_WEIGHT: f32 = 0.5;

/// Passes of a median over the steep parts once they are split, to
/// straighten the line of each cliff.
pub(crate) const CLIFF_STRAIGHTENING_PASSES: usize = 2;

/// What the steep parts of a height field become: where the surface rises
/// by more than a stack of color layers within a few pixels, as it does
/// at the boundary between near and far things.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Steep {
    /// A slope, a layer at a time, as the depth map gives it. A tall slope
    /// cuts every printed layer into stripes a pixel or two wide.
    Slope,
    /// One cliff half way across each steep part, so that the surface is
    /// level up to it on either side.
    Cliff,
    /// One cliff along the strongest edge in the picture within each steep
    /// part, so that a step lies where one thing meets another. The
    /// default, chosen by the user from a printed cutout.
    #[default]
    Edge,
}

/// How a depth map, already at the print's size, becomes a height field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaping {
    /// Layers the base rises under the nearest point of the scene.
    pub layers: usize,
    /// Bumps and pits of fewer pixels than this are levelled.
    pub min_island_px: usize,
    /// Width, in pixels, of the Gaussian blur that sets how gently the
    /// surface moves between heights; 0 for none.
    pub blur_px: f32,
    /// The surface rises in steps of this many layers, as terraces; 1 for
    /// every layer.
    pub step_layers: usize,
    /// What steep parts become.
    pub steep: Steep,
    /// A rise of more than this many layers within a few pixels makes the
    /// surface there steep: the color layers of one stack.
    pub steep_rise_layers: usize,
}

impl Shaping {
    /// A surface `layers` tall that follows the map as it is, smoothed by
    /// a pixel, its steep parts left as slopes.
    pub fn plain(layers: usize, min_island_px: usize) -> Self {
        Self { layers, min_island_px, blur_px: BLUR_PX, step_layers: 1, steep: Steep::Slope, steep_rise_layers: 5 }
    }

    /// The tallest the surface can rise, in layers: `layers`, or with
    /// terraces the nearest whole number of steps.
    pub fn top_layers(&self) -> usize {
        let step = self.step_layers.max(1);
        let steps = (self.layers as f64 / step as f64).round() as usize;
        if self.layers > 0 { steps.max(1) * step } else { 0 }
    }
}

impl DepthMap {
    pub fn new(width: usize, height: usize, nearness: Vec<f32>) -> Result<Self, Error> {
        if width == 0 || height == 0 || nearness.len() != width * height || nearness.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidPrint("a depth map needs one finite value for every pixel".into()));
        }
        Ok(Self { width, height, nearness })
    }

    /// The part of the map between these edges, given as fractions of its
    /// width and height, resampled to `width` by `height`: the map of a
    /// print that shows that part of the image.
    pub fn fitted(&self, crop: Option<[f64; 4]>, width: usize, height: usize) -> Self {
        let nearness = fit_values(&self.nearness, self.width, self.height, crop, width, height);
        Self { width, height, nearness }
    }
}

/// The part of a map of `width` by `height` values between the edges of
/// `crop`, given as fractions, resampled to `to_width` by `to_height`: what
/// a map beside the image holds for the print of that part of the image.
/// Shrinking averages, so a map's values become shares where they are
/// fractions of something.
pub(crate) fn fit_values(
    values: &[f32],
    width: usize,
    height: usize,
    crop: Option<[f64; 4]>,
    to_width: usize,
    to_height: usize,
) -> Vec<f32> {
    let image = LinearImage { width, height, pixels: values.iter().map(|&v| [v; 3]).collect() };
    let image = match crop {
        Some([left, top, right, bottom]) => {
            let px = |fraction: f64, size: usize| ((fraction * size as f64).round() as usize).min(size);
            let (l, t) = (px(left, width).min(width - 1), px(top, height).min(height - 1));
            image.crop([l, t, px(right, width).max(l + 1), px(bottom, height).max(t + 1)])
        }
        None => image,
    };
    image.resize(to_width, to_height).pixels.iter().map(|p| p[0]).collect()
}

/// A Gaussian blur of a map of `width` by `height` values, `sigma` pixels
/// wide, with the map's edges repeated beyond it.
pub(crate) fn blur(values: &[f32], width: usize, height: usize, sigma: f32) -> Vec<f32> {
    let radius = (3.0 * sigma).ceil() as isize;
    let kernel: Vec<f32> = (-radius..=radius).map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = kernel.iter().sum();
    // Edges repeat, so a map's border is not pulled toward zero.
    let pass = |source: &[f32], along_x: bool| -> Vec<f32> {
        (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as isize, (i / width) as isize);
                let sum: f32 = kernel
                    .iter()
                    .zip(-radius..=radius)
                    .map(|(&k, d)| {
                        let (sx, sy) = if along_x { (x + d, y) } else { (x, y + d) };
                        let (sx, sy) = (sx.clamp(0, width as isize - 1), sy.clamp(0, height as isize - 1));
                        k * source[sy as usize * width + sx as usize]
                    })
                    .sum();
                sum / total
            })
            .collect()
    };
    pass(&pass(values, true), false)
}

/// Levels bumps and pits of fewer than `min_px` pixels: first pits are
/// filled from the bottom up, then bumps are shaved from the top down, a
/// layer at a time, until what remains at every level is large enough to
/// print as more than a speck.
pub(crate) fn level_islands(heights: &mut [u8], width: usize, height: usize, depth: usize, min_px: usize) {
    level_within(heights, None, width, height, depth, min_px, true);
}

/// As [`level_islands`], counting only the pixels `within`: a bump or pit
/// is measured by the part of it that is printed, so one the outline of a
/// cutout cuts down to a speck is levelled too. With `fill_pits` false,
/// bumps alone are shaved, which never adds material.
pub(crate) fn level_within(
    heights: &mut [u8],
    within: Option<&[bool]>,
    width: usize,
    height: usize,
    depth: usize,
    min_px: usize,
    fill_pits: bool,
) {
    if min_px < 2 {
        return;
    }
    let counts = |p: usize| within.is_none_or(|within| within[p]);
    let pass = |heights: &mut [u8], level: u8, pits: bool| {
        let inside: Vec<u8> = heights.iter().enumerate().map(|(p, &h)| u8::from(counts(p) && (h < level) == pits)).collect();
        let (regions, sizes) = label_regions(&inside, width, height);
        for (p, &region) in regions.iter().enumerate() {
            if inside[p] == 1 && sizes[region as usize] < min_px {
                heights[p] = if pits { level } else { level - 1 };
            }
        }
    };
    if fill_pits {
        for level in 1..=depth as u8 {
            pass(heights, level, true);
        }
    }
    for level in (1..=depth as u8).rev() {
        pass(heights, level, false);
    }
}

/// How many layers the base rises under each pixel of a print, from a depth
/// map already at the print's size: none at the farthest point, `layers` at
/// the nearest. Bumps and pits of fewer than `min_island_px` pixels are
/// levelled.
pub fn heights(map: &DepthMap, layers: usize, min_island_px: usize) -> Vec<u8> {
    shape(map, None, None, &Shaping::plain(layers, min_island_px))
}

/// How many layers the base rises under each pixel of a print, from a depth
/// map already at the print's size, as `shaping` asks. `guide` is the
/// picture's color at every pixel, which [`Steep::Edge`] splits steep parts
/// along; without it they are split half way across. With `within`, the
/// pixels that are printed, the nearest and farthest of those alone set the
/// range, so a cutout's subject has the whole height to itself.
pub fn shape(map: &DepthMap, guide: Option<&[Lab]>, within: Option<&[bool]>, shaping: &Shaping) -> Vec<u8> {
    let (width, height) = (map.width, map.height);
    let step = shaping.step_layers.max(1);
    let top = shaping.top_layers();
    if top >= usize::from(EMPTY) {
        return shape(map, guide, within, &Shaping { layers: (usize::from(EMPTY) - 1) / step * step, ..*shaping });
    }
    let mut sorted: Vec<f32> = match within {
        Some(within) => map.nearness.iter().zip(within).filter(|(_, w)| **w).map(|(&v, _)| v).collect(),
        None => map.nearness.clone(),
    };
    if sorted.is_empty() {
        return vec![0; map.nearness.len()];
    }
    sorted.sort_by(f32::total_cmp);
    let at = |fraction: f32| sorted[((sorted.len() - 1) as f32 * fraction).round() as usize];
    let (far, near) = (at(RANGE_TRIM), at(1.0 - RANGE_TRIM));
    if top == 0 || near <= far {
        return vec![0; map.nearness.len()];
    }
    let level: Vec<f32> = map.nearness.iter().map(|&v| ((v - far) / (near - far)).clamp(0.0, 1.0)).collect();
    let mut level = if shaping.blur_px > 0.0 { blur(&level, width, height, shaping.blur_px) } else { level };
    if shaping.steep != Steep::Slope {
        let guide = guide.filter(|_| shaping.steep == Steep::Edge);
        let rise = shaping.steep_rise_layers as f32 / top as f32;
        level = split_steep(&level, width, height, rise, guide);
    }
    let steps = (top / step) as f32;
    let mut heights: Vec<u8> = level.iter().map(|&v| ((v * steps).round() as usize * step) as u8).collect();
    level_islands(&mut heights, width, height, top, shaping.min_island_px);
    heights
}

/// The largest and smallest value within `radius` of each point of a map,
/// in a square.
fn local_range(values: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let pass = |source: &[f32], along_x: bool, pick: fn(f32, f32) -> f32| -> Vec<f32> {
        (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let (at, size) = if along_x { (x, width) } else { (y, height) };
                (at.saturating_sub(radius)..(at + radius + 1).min(size))
                    .map(|a| if along_x { source[y * width + a] } else { source[a * width + x] })
                    .fold(source[i], pick)
            })
            .collect()
    };
    let most = pass(&pass(values, true, f32::max), false, f32::max);
    let least = pass(&pass(values, true, f32::min), false, f32::min);
    most.iter().zip(&least).map(|(a, b)| a - b).collect()
}

/// Makes each steep part of a surface a cliff: every point where the
/// surface rises by more than `rise` within a few pixels takes the height
/// of the nearest point that is not steep, so the surface stays level up
/// to the line where the two sides' claims meet. With a `guide`, crossing
/// a difference in the picture's color counts as distance too, so that
/// line follows the strongest edge in the picture. The line is then
/// straightened a little, so the grain of the picture does not make it
/// ragged.
fn split_steep(level: &[f32], width: usize, height: usize, rise: f32, guide: Option<&[Lab]>) -> Vec<f32> {
    let steep: Vec<bool> = local_range(level, width, height, STEEP_RADIUS_PX).iter().map(|&r| r > rise).collect();
    let mut out = level.to_vec();
    let mut distance = vec![f32::INFINITY; level.len()];
    let mut queue = BinaryHeap::new();
    let around = |i: usize| {
        let (x, y) = ((i % width) as isize, (i / width) as isize);
        [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)].into_iter().filter_map(move |(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            let inside = nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height;
            inside.then(|| (ny as usize * width + nx as usize, if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 }))
        })
    };
    // Every point that is not steep and touches a steep one claims it.
    for i in (0..level.len()).filter(|&i| !steep[i]) {
        if around(i).any(|(n, _)| steep[n]) {
            distance[i] = 0.0;
            queue.push(Reverse((0u32, i)));
        }
    }
    while let Some(Reverse((bits, i))) = queue.pop() {
        let d = f32::from_bits(bits);
        if d > distance[i] {
            continue;
        }
        for (n, length) in around(i).filter(|&(n, _)| steep[n]) {
            let edge = guide.map_or(0.0, |colors| EDGE_WEIGHT * delta_e(colors[i], colors[n]));
            let through = d + length + edge;
            if through < distance[n] {
                distance[n] = through;
                out[n] = out[i];
                // Distances are never negative, so their bits sort as they do.
                queue.push(Reverse((through.to_bits(), n)));
            }
        }
    }
    // Each steep point takes the middle of the heights around it, which
    // files off teeth a pixel or two deep along the cliff.
    for _ in 0..CLIFF_STRAIGHTENING_PASSES {
        let before = out.clone();
        for i in (0..level.len()).filter(|&i| steep[i]) {
            let mut near: Vec<f32> = around(i).map(|(n, _)| before[n]).chain([before[i]]).collect();
            near.sort_by(f32::total_cmp);
            out[i] = near[near.len() / 2];
        }
    }
    out
}

/// The plan of the same print with its base raised by `heights` layers
/// under each pixel: every stack starts with that many layers of the base's
/// filament and is otherwise unchanged. The plan is as deep as its tallest
/// column, with empty space above the shorter ones.
pub fn raise(plan: &Plan, heights: &[u8], base: u8) -> Plan {
    raise_on(plan, heights, &|_, _| base)
}

/// As [`raise`], with what each pixel is raised on given by `under`: the
/// filament of pixel `p`'s layer `z`, counted from the base slab. A level
/// with filaments of its own stands on a slab of its own base.
pub fn raise_on(plan: &Plan, heights: &[u8], under: &dyn Fn(usize, usize) -> u8) -> Plan {
    assert_eq!(heights.len(), plan.width * plan.height, "one height per pixel");
    let depth = plan.depth + usize::from(heights.iter().copied().max().unwrap_or(0));
    assert!(depth < usize::from(EMPTY), "a column can be at most {} layers tall", EMPTY - 1);
    let mut stacks = vec![EMPTY; heights.len() * depth];
    for (p, &h) in heights.iter().enumerate() {
        let column = &mut stacks[p * depth..(p + 1) * depth];
        let rise = usize::from(h);
        for (z, cell) in column[..rise].iter_mut().enumerate() {
            *cell = under(p, z);
        }
        column[rise..rise + plan.depth].copy_from_slice(&plan.stacks[p * plan.depth..(p + 1) * plan.depth]);
    }
    Plan { width: plan.width, height: plan.height, depth, stacks, target: plan.target.clone() }
}

/// How the steps of a textured print lie against the picture: whether the
/// surface changes height where the picture changes from one thing to
/// another, or carries one thing's color up or down a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepEdges {
    /// Pairs of neighbouring pixels whose heights differ by the step asked
    /// about or more.
    pub steps: usize,
    /// Of those, the pairs whose colors in the picture differ by the edge
    /// asked about or more: a step on an edge.
    pub on_edge: usize,
    /// Of the others, those that touch a pixel beside an edge or lie one
    /// pixel from one: a strip of one thing's color a pixel or two wide
    /// carried up or down the step.
    pub near_edge: usize,
    /// For the steps not on an edge, the mean distance in pixels to the
    /// nearest pixel beside one; 0 for a step that touches one.
    pub mean_off_px: f64,
    /// Of all neighbouring pairs, the share that are edges: how often a
    /// step would lie on one by chance.
    pub edge_share: f64,
}

/// Measures how the steps of a print raised by `rise` lie against the
/// picture's `colors`: neighbouring pixels whose heights differ by
/// `min_step` layers or more, and whether their colors differ by
/// `min_edge` ([`delta_e`]) or more. Only pixels `within` count, where
/// given.
pub fn step_edges(
    rise: &[u8],
    colors: &[Lab],
    width: usize,
    height: usize,
    min_step: u8,
    min_edge: f32,
    within: Option<&[bool]>,
) -> StepEdges {
    assert_eq!((rise.len(), colors.len()), (width * height, width * height), "a height and a color per pixel");
    let counts = |p: usize| within.is_none_or(|w| w[p]);
    let is_edge = |p: usize, q: usize| delta_e(colors[p], colors[q]) >= min_edge;
    let pairs = (0..width * height).flat_map(|p| {
        let right = (p % width + 1 < width).then_some(p + 1);
        let down = (p / width + 1 < height).then_some(p + width);
        [right, down].into_iter().flatten().map(move |q| (p, q))
    });
    let pairs: Vec<(usize, usize)> = pairs.filter(|&(p, q)| counts(p) && counts(q)).collect();
    let mut beside = vec![false; width * height];
    let mut changes = 0;
    for &(p, q) in &pairs {
        if is_edge(p, q) {
            (beside[p], beside[q]) = (true, true);
            changes += 1;
        }
    }
    // Distance in pixels, stepping sideways, to the nearest pixel beside a
    // change of color.
    let mut distance = vec![usize::MAX; width * height];
    let mut queue: VecDeque<usize> = (0..width * height).filter(|&p| beside[p]).collect();
    for &p in &queue {
        distance[p] = 0;
    }
    while let Some(p) = queue.pop_front() {
        for n in neighbours(p, width, height) {
            if distance[n] == usize::MAX {
                distance[n] = distance[p] + 1;
                queue.push_back(n);
            }
        }
    }
    let (mut steps, mut on_edge, mut near_edge, mut off) = (0, 0, 0, 0usize);
    for &(p, q) in &pairs {
        if rise[p].abs_diff(rise[q]) >= min_step {
            steps += 1;
            if is_edge(p, q) {
                on_edge += 1;
            } else {
                let away = distance[p].min(distance[q]).min(width + height);
                near_edge += usize::from(away <= 1);
                off += away;
            }
        }
    }
    StepEdges {
        steps,
        on_edge,
        near_edge,
        mean_off_px: if steps > on_edge { off as f64 / (steps - on_edge) as f64 } else { 0.0 },
        edge_share: changes as f64 / pairs.len().max(1) as f64,
    }
}

/// Direction the light comes from in a shaded preview: the upper left, and
/// mostly from above.
const LIGHT: [f32; 3] = [-0.5, -0.5, 0.707];

/// A picture of a print's colors with its surface lit from the upper left,
/// so that the texture shows. `heights` is each pixel's height in mm and
/// `pixel_mm` the size of a pixel. A level surface comes out unchanged.
pub fn shaded(image: &LinearImage, heights_mm: &[f32], pixel_mm: f64) -> LinearImage {
    assert_eq!(heights_mm.len(), image.width * image.height, "one height per pixel");
    let (width, height) = (image.width, image.height);
    let at = |x: usize, y: usize| heights_mm[y * width + x];
    let pixels = (0..width * height)
        .map(|i| {
            let (x, y) = (i % width, i / width);
            let (left, right) = (x.saturating_sub(1), (x + 1).min(width - 1));
            let (up, down) = (y.saturating_sub(1), (y + 1).min(height - 1));
            let span = |a: usize, b: usize| ((b - a).max(1) as f32) * pixel_mm as f32;
            let slope_x = (at(right, y) - at(left, y)) / span(left, right);
            let slope_y = (at(x, down) - at(x, up)) / span(up, down);
            let length = (slope_x * slope_x + slope_y * slope_y + 1.0).sqrt();
            let facing = (-slope_x * LIGHT[0] - slope_y * LIGHT[1] + LIGHT[2]) / length;
            let light = (facing / LIGHT[2]).max(0.0);
            image.pixels[i].map(|c| (c * light).min(1.0))
        })
        .collect();
    LinearImage { width, height, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::linear_to_oklab;

    fn map(width: usize, height: usize, value: impl Fn(usize, usize) -> f32) -> DepthMap {
        DepthMap::new(width, height, (0..width * height).map(|i| value(i % width, i / width)).collect()).unwrap()
    }

    #[test]
    fn a_map_must_cover_its_pixels_with_finite_values() {
        assert!(DepthMap::new(2, 2, vec![0.0; 3]).is_err());
        assert!(DepthMap::new(2, 1, vec![0.0, f32::NAN]).is_err());
        assert!(DepthMap::new(0, 1, vec![]).is_err());
    }

    #[test]
    fn a_map_is_cropped_and_resampled_with_its_image() {
        let whole = map(40, 20, |x, _| x as f32);
        let right_half = whole.fitted(Some([0.5, 0.0, 1.0, 1.0]), 10, 10);
        assert_eq!((right_half.width, right_half.height), (10, 10));
        // Columns 20 to 39, two to a pixel.
        assert_eq!(right_half.nearness[0], 20.5);
        assert_eq!(right_half.nearness[9], 38.5);
        assert_eq!(whole.fitted(None, 40, 20), whole);
    }

    #[test]
    fn heights_run_from_none_at_the_farthest_to_all_at_the_nearest() {
        let ramp = map(60, 20, |x, _| 5.0 + 0.1 * x as f32);
        let heights = heights(&ramp, 6, 0);
        assert_eq!((heights[0], heights[59]), (0, 6));
        // Nearer is never lower, and no step is more than a layer.
        for row in heights.chunks(60) {
            assert!(row.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1), "{row:?}");
        }
    }

    #[test]
    fn a_scene_with_no_depth_stays_level() {
        assert!(heights(&map(8, 8, |_, _| 3.0), 10, 0).iter().all(|&h| h == 0));
        assert!(heights(&map(8, 8, |x, _| x as f32), 0, 0).iter().all(|&h| h == 0));
    }

    /// Far on the left, near on the right, with a soft step between them
    /// at `at` a few pixels wide, and a gentle rise along each side.
    fn soft_step(width: usize, height: usize, at: f32) -> DepthMap {
        map(width, height, |x, y| 1.0 / (1.0 + (-(x as f32 - at) / 1.2).exp()) + 0.002 * y as f32)
    }

    fn row(heights: &[u8], width: usize, y: usize) -> &[u8] {
        &heights[y * width..(y + 1) * width]
    }

    #[test]
    fn the_plain_shaping_is_the_texture_as_it_was() {
        let scene = soft_step(40, 10, 20.0);
        assert_eq!(shape(&scene, None, None, &Shaping::plain(30, 7)), heights(&scene, 30, 7));
        assert_eq!(Shaping::plain(30, 7).top_layers(), 30);
    }

    #[test]
    fn a_steep_rise_becomes_one_cliff_and_a_gentle_one_stays() {
        let (width, height) = (40, 10);
        let scene = soft_step(width, height, 20.0);
        let plain = Shaping::plain(40, 0);
        let slope = shape(&scene, None, None, &plain);
        let cliff = shape(&scene, None, None, &Shaping { steep: Steep::Cliff, ..plain });
        // As a slope the step passes through many heights a pixel or two
        // wide; as a cliff the surface keeps its level up to one step.
        let distinct = |row: &[u8]| {
            let mut seen = row.to_vec();
            seen.dedup();
            seen.len()
        };
        assert!(distinct(row(&slope, width, 5)) > 10, "{:?}", row(&slope, width, 5));
        let edge = row(&cliff, width, 5);
        assert!(edge.windows(2).filter(|w| w[1] > w[0] + 5).count() == 1, "{edge:?}");
        assert!(edge.windows(2).all(|w| w[1] >= w[0] && (w[1] - w[0] <= 2 || w[1] - w[0] > 30)), "{edge:?}");
        let step = edge.windows(2).position(|w| w[1] > w[0] + 5).unwrap();
        assert!((18..=21).contains(&step), "half way across: {edge:?}");

        // A gentle rise, here all of the scene, is not steep anywhere.
        let gentle = map(width, height, |x, _| x as f32);
        assert_eq!(shape(&gentle, None, None, &Shaping { steep: Steep::Cliff, ..plain }), shape(&gentle, None, None, &plain));
    }

    #[test]
    fn a_cliff_follows_the_edge_in_the_picture() {
        let (width, height) = (40, 10);
        let scene = soft_step(width, height, 20.0);
        // The picture changes from one thing to the other two pixels to the
        // right of where the depth map puts the step, and each thing has a
        // grain of its own a fifth as strong as the edge.
        let grain = |x: usize, y: usize| if (x + y).is_multiple_of(2) { 0.0 } else { 0.04 };
        let picture: Vec<Lab> =
            (0..width * height).map(|i| [if i % width < 22 { 0.3 } else { 0.7 } + grain(i % width, i / width), 0.0, 0.0]).collect();
        let shaping = Shaping { steep: Steep::Edge, ..Shaping::plain(40, 0) };
        let heights = shape(&scene, Some(&picture), None, &shaping);
        for y in 0..height {
            let edge = row(&heights, width, y);
            let step = edge.windows(2).position(|w| w[1] > w[0] + 5).unwrap();
            assert_eq!(step, 21, "on the picture's edge, not its grain: {edge:?}");
            // Either side of the cliff is as level as the map: the grain
            // is not printed into the height.
            assert!(edge[..=step].windows(2).all(|w| w[1].abs_diff(w[0]) <= 1), "{edge:?}");
        }
        // Without a picture the same shaping splits the steep part half way.
        let middle = shape(&scene, None, None, &shaping);
        assert_eq!(middle, shape(&scene, None, None, &Shaping { steep: Steep::Cliff, ..shaping }));
    }

    #[test]
    fn a_surface_with_no_steep_part_ignores_the_picture() {
        // A gentle rise of ten layers over 64 pixels, under a picture of
        // the strongest checks.
        let (width, height) = (64, 8);
        let picture: Vec<Lab> = (0..width * height).map(|i| [if (i % width + i / width) % 2 == 0 { 0.0 } else { 1.0 }, 0.0, 0.0]).collect();
        let scene = map(width, height, |x, _| x as f32);
        let plain = Shaping::plain(10, 0);
        let edge = shape(&scene, Some(&picture), None, &Shaping { steep: Steep::Edge, ..plain });
        assert_eq!(edge, shape(&scene, None, None, &plain));
    }

    #[test]
    fn terraces_rise_in_whole_steps() {
        let ramp = map(60, 4, |x, _| x as f32);
        let shaping = Shaping { step_layers: 5, ..Shaping::plain(38, 0) };
        assert_eq!(shaping.top_layers(), 40);
        let heights = shape(&ramp, None, None, &shaping);
        assert!(heights.iter().all(|h| h % 5 == 0));
        assert_eq!((heights[0], heights.iter().copied().max().unwrap()), (0, 40));
        let mut levels = heights[..60].to_vec();
        levels.dedup();
        assert_eq!(levels, [0, 5, 10, 15, 20, 25, 30, 35, 40]);
    }

    #[test]
    fn more_smoothing_spreads_a_step_wider() {
        let (width, height) = (60, 4);
        let sharp = map(width, height, |x, _| if x < 30 { 0.0 } else { 1.0 });
        let ramp_width = |blur_px: f32| {
            let heights = shape(&sharp, None, None, &Shaping { blur_px, ..Shaping::plain(20, 0) });
            row(&heights, width, 1).iter().filter(|&&h| h > 0 && h < 20).count()
        };
        assert_eq!(ramp_width(0.0), 0);
        assert!(ramp_width(BLUR_PX) < ramp_width(4.0), "{} {}", ramp_width(BLUR_PX), ramp_width(4.0));
    }

    #[test]
    fn steps_are_measured_against_the_edges_of_the_picture() {
        // A row of 16 pixels with steps of four layers after pixels 3 and
        // 11, and edges in the picture after pixels 3 and 13: the first
        // step is on an edge, the second two pixels short of one.
        let (width, height) = (16, 1);
        let rise: Vec<u8> = (0..16).map(|x| if x < 4 { 0 } else if x < 12 { 4 } else { 8 }).collect();
        let colors: Vec<Lab> = (0..16).map(|x| [if (4..14).contains(&x) { 0.6 } else { 0.2 }, 0.0, 0.0]).collect();
        let edges = step_edges(&rise, &colors, width, height, 3, 10.0, None);
        assert_eq!((edges.steps, edges.on_edge, edges.near_edge), (2, 1, 1));
        // Pixel 12 is a pixel from pixel 13, beside the edge.
        assert_eq!(edges.mean_off_px, 1.0);
        assert!((edges.edge_share - 2.0 / 15.0).abs() < 1e-9);
        // Steps of fewer layers are not counted, nor pixels left out.
        assert_eq!(step_edges(&rise, &colors, width, height, 5, 10.0, None).steps, 0);
        let left: Vec<bool> = (0..16).map(|x| x < 8).collect();
        assert_eq!(step_edges(&rise, &colors, width, height, 3, 10.0, Some(&left)).steps, 1);
    }

    #[test]
    fn specks_are_levelled_and_larger_shapes_kept() {
        // A far plain with a near block of 10 x 10 and a near point.
        let scene = map(40, 20, |x, y| {
            let big = (5..15).contains(&x) && (5..15).contains(&y);
            let small = (x, y) == (30, 9);
            if big || small { 1.0 } else { 0.0 }
        });
        let kept = heights(&scene, 4, 7);
        assert_eq!(kept[10 * 40 + 10], 4);
        assert_eq!(kept[9 * 40 + 30], 0);
        assert!(heights(&scene, 4, 0)[9 * 40 + 30] > 0);
    }

    #[test]
    fn a_bump_cut_down_to_a_speck_is_levelled_within_what_is_printed() {
        // A ridge two layers up along the left of a 10 x 4 field, three
        // pixels wide; all but its last column is cut away.
        let (width, height) = (10, 4);
        let mut heights: Vec<u8> = (0..width * height).map(|p| if p % width < 3 { 3 } else { 1 }).collect();
        let within: Vec<bool> = (0..width * height).map(|p| p % width >= 2).collect();
        let whole = heights.clone();
        level_islands(&mut heights, width, height, 4, 6);
        assert_eq!(heights, whole, "across the whole field the ridge is large enough");
        // Within the printed part it is four pixels, and goes; with pits
        // left alone, a low strip cut short stays.
        level_within(&mut heights, Some(&within), width, height, 4, 6, false);
        assert!((0..height).all(|y| heights[y * width + 2] == 1));
        let mut low: Vec<u8> = (0..width * height).map(|p| if p % width < 3 { 0 } else { 2 }).collect();
        let before = low.clone();
        level_within(&mut low, Some(&within), width, height, 4, 6, false);
        assert_eq!(low, before);
        level_within(&mut low, Some(&within), width, height, 4, 6, true);
        assert!((0..height).all(|y| low[y * width + 2] == 2));
    }

    #[test]
    fn raising_puts_base_under_each_stack_and_keeps_its_color() {
        use crate::optics::EstimateParams;
        use crate::recipe::tests::filament;
        use crate::recipe::{StackConfig, StackModel};

        let set = [filament("Black", [20, 20, 20], 0.3), filament("White", [240, 240, 240], 4.0), filament("Blue", [20, 60, 200], 2.0)];
        let model = StackModel::new(&set, 0, &StackConfig { color_layers: 2, ..StackConfig::default() }, &EstimateParams::default());
        let flat = Plan { width: 3, height: 1, depth: 2, stacks: vec![1, 2, 2, 1, 0, 1], target: vec![[0.0; 3]; 3] };
        let raised = raise(&flat, &[0, 3, 1], 0);
        assert_eq!(raised.depth, 5);
        assert_eq!(raised.stacks, [1, 2, EMPTY, EMPTY, EMPTY, 0, 0, 0, 2, 1, 0, 0, 1, EMPTY, EMPTY]);
        // The base hides what is under it, so more of it changes nothing.
        for (before, after) in flat.predicted_lab(&model).iter().zip(raised.predicted_lab(&model)) {
            assert!(crate::color::delta_e(*before, after) < 0.05, "{before:?} {after:?}");
        }
        assert_eq!(raise(&flat, &[0, 0, 0], 0), flat);
    }

    #[test]
    fn shading_lights_slopes_that_face_the_upper_left() {
        let image = LinearImage { width: 9, height: 3, pixels: vec![[0.4; 3]; 27] };
        // A ridge along the middle column.
        let heights: Vec<f32> = (0..27).map(|i| 0.4 - 0.1 * ((i % 9) as f32 - 4.0).abs()).collect();
        let lit = shaded(&image, &heights, 0.4);
        let lightness = |x: usize| linear_to_oklab(lit.pixels[9 + x])[0];
        assert!(lightness(2) > lightness(6), "the left slope faces the light");
        assert_eq!(shaded(&image, &[0.3; 27], 0.4), image);
    }
}
