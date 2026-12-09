//! Shaping a print's surface by the scene's depth.
//!
//! The texture goes under the color, not in it: the base rises and falls
//! with a height field and each pixel's color stack rides on top. Over a
//! base that hides what is beneath it, a stack looks the same however thick
//! the base, so the colors are those of the level print.

use crate::Error;
use crate::plan::{Plan, label_regions};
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
/// layers: enough to keep a model's pixel noise from becoming specks.
const BLUR_PX: f32 = 1.0;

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
    let layers = layers.min(usize::from(EMPTY) - 1);
    let mut sorted = map.nearness.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |fraction: f32| sorted[((sorted.len() - 1) as f32 * fraction).round() as usize];
    let (far, near) = (at(RANGE_TRIM), at(1.0 - RANGE_TRIM));
    if layers == 0 || near <= far {
        return vec![0; map.nearness.len()];
    }
    let level: Vec<f32> = map.nearness.iter().map(|&v| ((v - far) / (near - far)).clamp(0.0, 1.0)).collect();
    let mut heights: Vec<u8> = blur(&level, map.width, map.height, BLUR_PX)
        .iter()
        .map(|&v| (v * layers as f32).round() as u8)
        .collect();
    level_islands(&mut heights, map.width, map.height, layers, min_island_px);
    heights
}

/// The plan of the same print with its base raised by `heights` layers
/// under each pixel: every stack starts with that many layers of the base's
/// filament and is otherwise unchanged. The plan is as deep as its tallest
/// column, with empty space above the shorter ones.
pub fn raise(plan: &Plan, heights: &[u8], base: u8) -> Plan {
    assert_eq!(heights.len(), plan.width * plan.height, "one height per pixel");
    let depth = plan.depth + usize::from(heights.iter().copied().max().unwrap_or(0));
    assert!(depth < usize::from(EMPTY), "a column can be at most {} layers tall", EMPTY - 1);
    let mut stacks = vec![EMPTY; heights.len() * depth];
    for (p, &h) in heights.iter().enumerate() {
        let column = &mut stacks[p * depth..(p + 1) * depth];
        let rise = usize::from(h);
        column[..rise].fill(base);
        column[rise..rise + plan.depth].copy_from_slice(&plan.stacks[p * plan.depth..(p + 1) * plan.depth]);
    }
    Plan { width: plan.width, height: plan.height, depth, stacks, target: plan.target.clone() }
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
