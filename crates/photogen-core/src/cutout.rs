//! Printing only an image's subject, in the subject's outline: a magnet, an
//! ornament, a piece like a sticker.
//!
//! A mask beside the image says what is subject. Its outline is smoothed and
//! cleared of parts too thin to print or to survive handling, everything
//! outside it is left unprinted down to the bed, and an optional border of
//! one filament can run around it as a sticker's does.

use crate::Error;
use crate::color::Rgb;
use crate::plan::{Plan, label_regions};
use crate::raster::LinearImage;
use crate::recipe::EMPTY;
use crate::texture::{DepthMap, blur, fit_values};

/// Which part of a scene is its subject: for every point, how much of it is
/// subject, from 0 (to be discarded) to 1 (to be kept).
#[derive(Clone, Debug, PartialEq)]
pub struct SubjectMask {
    pub width: usize,
    pub height: usize,
    /// Row-major, row 0 at the top.
    pub coverage: Vec<f32>,
}

impl SubjectMask {
    pub fn new(width: usize, height: usize, coverage: Vec<f32>) -> Result<Self, Error> {
        let valid = |v: &f32| (0.0..=1.0).contains(v);
        if width == 0 || height == 0 || coverage.len() != width * height || !coverage.iter().all(valid) {
            return Err(Error::InvalidPrint("a subject mask needs a value from 0 to 1 for every pixel".into()));
        }
        Ok(Self { width, height, coverage })
    }

    /// The part of the mask between these edges, given as fractions of its
    /// width and height, resampled to `width` by `height`: the mask of a
    /// print that shows that part of the image. Where several of the mask's
    /// pixels fall in one of the print's, its coverage is their share kept.
    pub fn fitted(&self, crop: Option<[f64; 4]>, width: usize, height: usize) -> Self {
        let coverage = fit_values(&self.coverage, self.width, self.height, crop, width, height);
        Self { width, height, coverage }
    }
}

/// What a pixel of a cutout print is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Outside the outline: nothing is printed, not even the base.
    Discarded,
    /// In the ring around the outline, printed in the border's filament.
    Border,
    /// The subject: printed as planned.
    Kept,
}

/// Width, in pixels, of the blur a mask gets before it is cut at one half:
/// enough to round off the steps of a mask drawn pixel by pixel, or of one
/// made at a coarser resolution, so the outline prints as a smooth curve.
const BLUR_PX: f32 = 1.0;

/// Loose pieces and holes smaller than this, in mm², are dropped and filled.
/// A piece under 2 x 2 mm is a crumb that comes away with the brim or is
/// lost, and a hole that small closes up or strings when printed and reads
/// as a blemish, not as part of the outline.
pub const SPECK_MM2: f64 = 4.0;

/// Offsets within a disc of `radius` pixels, centre to centre.
fn disc(radius: f64) -> Vec<(isize, isize)> {
    let reach = radius.floor() as isize;
    let mut offsets = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            if ((dx * dx + dy * dy) as f64) <= radius * radius {
                offsets.push((dx, dy));
            }
        }
    }
    offsets
}

/// Kept where every pixel (`all`) or any pixel (not `all`) within `offsets`
/// is kept. Beyond the edges the edge pixels repeat, so a subject cut off by
/// the image's edge is not worn away there.
fn morph(kept: &[bool], width: usize, height: usize, offsets: &[(isize, isize)], all: bool) -> Vec<bool> {
    (0..width * height)
        .map(|i| {
            let (x, y) = ((i % width) as isize, (i / width) as isize);
            let at = |&(dx, dy): &(isize, isize)| {
                let (sx, sy) = ((x + dx).clamp(0, width as isize - 1), (y + dy).clamp(0, height as isize - 1));
                kept[sy as usize * width + sx as usize]
            };
            if all { offsets.iter().all(at) } else { offsets.iter().any(at) }
        })
        .collect()
}

/// Turns regions of `kept` (`true`) or of discarded pixels (`false`)
/// smaller than `min_px` into the other.
fn drop_small(kept: &mut [bool], width: usize, height: usize, which: bool, min_px: usize) {
    let grid: Vec<u8> = kept.iter().map(|&k| u8::from(k)).collect();
    let (regions, sizes) = label_regions(&grid, width, height);
    for (p, &region) in regions.iter().enumerate() {
        if kept[p] == which && sizes[region as usize] < min_px {
            kept[p] = !which;
        }
    }
}

/// The outline a print is cut to, from a mask already at the print's size:
/// whether each pixel is kept. The mask is smoothed and cut at one half;
/// parts narrower than `min_width_px` are dropped, since they would not
/// print or would snap off; then loose pieces smaller than `speck_px` are
/// dropped and holes smaller than it filled. More than one piece may remain.
pub fn outline(mask: &SubjectMask, min_width_px: f64, speck_px: usize) -> Vec<bool> {
    let (width, height) = (mask.width, mask.height);
    let smooth = blur(&mask.coverage, width, height, BLUR_PX);
    let mut kept: Vec<bool> = smooth.iter().map(|&c| c >= 0.5).collect();
    // Opening by a disc as wide as the narrowest part allowed: whatever the
    // disc cannot pass through is too thin.
    let disc = disc(min_width_px / 2.0);
    if disc.len() > 1 {
        kept = morph(&morph(&kept, width, height, &disc, true), width, height, &disc, false);
    }
    drop_small(&mut kept, width, height, true, speck_px);
    drop_small(&mut kept, width, height, false, speck_px);
    kept
}

/// The ring `width_px` wide around the kept pixels, measured from their
/// outline: for every pixel in it, the nearest kept pixel; `None` for the
/// rest. The ring stops at the image's edges.
pub fn border(kept: &[bool], width: usize, height: usize, width_px: f64) -> Vec<Option<usize>> {
    if width_px <= 0.0 {
        return vec![None; kept.len()];
    }
    let mut nearest: Vec<Option<(usize, isize)>> = vec![None; kept.len()];
    // The outline lies half a pixel beyond the centres of the kept pixels.
    let disc = disc(width_px + 0.5);
    // The kept pixel nearest any discarded one has a discarded neighbour, so
    // only those on the outline need be looked from.
    let edge = |i: usize| kept[i] && crate::plan::neighbours(i, width, height).any(|n| !kept[n]);
    for from in (0..kept.len()).filter(|&i| edge(i)) {
        let (x, y) = ((from % width) as isize, (from / width) as isize);
        for &(dx, dy) in &disc {
            let (tx, ty) = (x + dx, y + dy);
            if tx < 0 || ty < 0 || tx >= width as isize || ty >= height as isize {
                continue;
            }
            let to = ty as usize * width + tx as usize;
            let distance = dx * dx + dy * dy;
            if !kept[to] && nearest[to].is_none_or(|(_, d)| distance < d) {
                nearest[to] = Some((from, distance));
            }
        }
    }
    nearest.iter().map(|n| n.map(|(from, _)| from)).collect()
}

/// What each pixel of a cutout is, from its kept pixels and its border.
pub fn parts(kept: &[bool], border: &[Option<usize>]) -> Vec<Part> {
    kept.iter()
        .zip(border)
        .map(|(&k, b)| match (k, b) {
            (true, _) => Part::Kept,
            (false, Some(_)) => Part::Border,
            (false, None) => Part::Discarded,
        })
        .collect()
}

/// Separate pieces a cutout prints as: groups of printed pixels joined
/// edge to edge.
pub fn pieces(parts: &[Part], width: usize, height: usize) -> usize {
    let grid: Vec<u8> = parts.iter().map(|&p| u8::from(p != Part::Discarded)).collect();
    let (regions, sizes) = label_regions(&grid, width, height);
    let mut printed = vec![false; sizes.len()];
    for (&region, &g) in regions.iter().zip(&grid) {
        printed[region as usize] |= g == 1;
    }
    printed.iter().filter(|&&p| p).count()
}

/// The image to plan a cutout from: the kept pixels as they are, and the
/// discarded ones in the kept pixels' mean color, so that what is cut away
/// neither stretches the tones fitted to the subject nor colors its edges.
pub fn fill_outside(image: &LinearImage, kept: &[bool]) -> LinearImage {
    let count = kept.iter().filter(|&&k| k).count().max(1) as f32;
    let mut mean: Rgb = [0.0; 3];
    for (pixel, _) in image.pixels.iter().zip(kept).filter(|(_, k)| **k) {
        for c in 0..3 {
            mean[c] += pixel[c] / count;
        }
    }
    let pixels = image.pixels.iter().zip(kept).map(|(&p, &k)| if k { p } else { mean }).collect();
    LinearImage { width: image.width, height: image.height, pixels }
}

/// How far beyond the outline, in pixels, a depth map is continued from
/// the subject's edge: farther than the blur a depth map gets before it is
/// cut into layers reaches, so the subject's edge is blurred only with
/// itself.
const DEPTH_EDGE_PX: f64 = 4.0;

/// The depth map to shape a cutout's surface by, already at the print's
/// size: the kept pixels as they are, those just outside continuing the
/// nearest kept one, and the rest at the subject's mean nearness. The
/// subject's own nearest and farthest points then set the texture's range,
/// as a crop's do.
pub fn fill_depth_outside(map: &DepthMap, kept: &[bool]) -> DepthMap {
    let values: Vec<f32> = map.nearness.iter().zip(kept).filter(|(_, k)| **k).map(|(&v, _)| v).collect();
    let mean = values.iter().sum::<f32>() / values.len().max(1) as f32;
    let edge = border(kept, map.width, map.height, DEPTH_EDGE_PX);
    let nearness = (0..kept.len())
        .map(|p| match (kept[p], edge[p]) {
            (true, _) => map.nearness[p],
            (false, Some(nearest)) => map.nearness[nearest],
            (false, None) => mean,
        })
        .collect();
    DepthMap { nearness, ..map.clone() }
}

/// Empties every layer of the plan outside the kept pixels.
pub fn empty_outside(plan: &mut Plan, kept: &[bool]) {
    for (stack, _) in plan.stacks.chunks_exact_mut(plan.depth).zip(kept).filter(|(_, k)| !**k) {
        stack.fill(EMPTY);
    }
}

/// Builds the border in the plan: each pixel of it is `filament` as many
/// layers high as the column of its nearest kept pixel, so the border meets
/// the subject level whether the print is flat, textured or in relief.
pub fn build_border(plan: &mut Plan, border: &[Option<usize>], filament: u8) {
    let depth = plan.depth;
    let height_of = |stacks: &[u8], p: usize| stacks[p * depth..(p + 1) * depth].iter().take_while(|&&f| f != EMPTY).count();
    for (p, nearest) in border.iter().enumerate() {
        if let Some(&kept) = nearest.as_ref() {
            let tall = height_of(&plan.stacks, kept);
            let column = &mut plan.stacks[p * depth..(p + 1) * depth];
            column[..tall].fill(filament);
            column[tall..].fill(EMPTY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(width: usize, height: usize, keep: impl Fn(usize, usize) -> bool) -> SubjectMask {
        let coverage = (0..width * height).map(|i| if keep(i % width, i / width) { 1.0 } else { 0.0 }).collect();
        SubjectMask::new(width, height, coverage).unwrap()
    }

    fn count(kept: &[bool]) -> usize {
        kept.iter().filter(|&&k| k).count()
    }

    #[test]
    fn a_mask_holds_a_share_for_every_pixel() {
        assert!(SubjectMask::new(2, 2, vec![0.0; 3]).is_err());
        assert!(SubjectMask::new(2, 1, vec![0.0, 1.5]).is_err());
        assert!(SubjectMask::new(2, 1, vec![0.0, f32::NAN]).is_err());
        assert!(SubjectMask::new(0, 1, vec![]).is_err());
        // Shrinking it gives the share kept; a crop takes its own part.
        let half = mask(8, 4, |x, _| x >= 6);
        assert_eq!(half.fitted(None, 2, 1).coverage, [0.0, 0.5]);
        assert_eq!(half.fitted(Some([0.5, 0.0, 1.0, 1.0]), 2, 1).coverage, [0.0, 1.0]);
    }

    #[test]
    fn the_outline_is_smooth_and_keeps_what_is_wide_enough() {
        // A 20 x 20 block with a spur two pixels wide, a stair-step edge and
        // a 3 x 3 pinhole, and apart from it a 3 x 3 speck.
        let scene = mask(40, 30, |x, y| {
            let block = (5..25).contains(&x) && (5..25).contains(&y) && !((14..17).contains(&x) && (13..16).contains(&y));
            let spur = (25..35).contains(&x) && (10..12).contains(&y);
            let speck = (31..34).contains(&x) && (22..25).contains(&y);
            let steps = (5..25).contains(&y) && x == 4 && y % 2 == 0;
            block || spur || speck || steps
        });
        let kept = outline(&scene, 3.0, 6);
        let at = |x: usize, y: usize| kept[y * 40 + x];
        assert!(at(10, 10) && at(6, 6) && at(23, 23));
        assert!(at(15, 14), "the pinhole is filled");
        assert!(!at(30, 10) && !at(30, 11), "the spur is too thin");
        assert!(!at(32, 23), "the speck goes");
        // Every other pixel standing out by one is smoothed into a straight edge.
        assert!((6..24).all(|y| at(4, y) == at(4, 6)), "{:?}", (6..24).map(|y| at(4, y)).collect::<Vec<_>>());
        // The block keeps its size, within a pixel of rounding at the corners.
        assert!((380..=420).contains(&count(&kept)), "{}", count(&kept));

        // With no minimum width, the size of specks and pinholes alone decides.
        let small = outline(&scene, 0.0, 6);
        assert!(!small[23 * 40 + 32] && small[14 * 40 + 15]);
        let smaller = outline(&scene, 0.0, 4);
        assert!(smaller[23 * 40 + 32] && !smaller[14 * 40 + 15]);

        // A line three pixels wide survives a minimum of three and goes at four.
        let line = mask(30, 11, |x, y| (3..27).contains(&x) && (4..7).contains(&y));
        assert!(count(&outline(&line, 3.0, 4)) > 60);
        assert_eq!(count(&outline(&line, 4.0, 4)), 0);
        // Two pieces apart stay two pieces.
        let pair = mask(30, 10, |x, y| (2..10).contains(&y) && ((2..10).contains(&x) || (18..26).contains(&x)));
        let kept = outline(&pair, 3.0, 4);
        assert_eq!(pieces(&parts(&kept, &vec![None; kept.len()]), 30, 10), 2);
    }

    #[test]
    fn the_border_is_a_ring_as_tall_as_its_neighbour() {
        // A 10 x 10 subject in a 30 x 30 picture, its left half two layers
        // tall and its right half four.
        let (width, height) = (30, 30);
        let kept: Vec<bool> = (0..width * height).map(|i| (10..20).contains(&(i % width)) && (10..20).contains(&(i / width))).collect();
        let ring = border(&kept, width, height, 3.0);
        let in_ring = |x: usize, y: usize| ring[y * width + x].is_some();
        // Three pixels out from each straight side, and no farther.
        for d in 1..=3 {
            assert!(in_ring(10 - d, 15) && in_ring(19 + d, 15) && in_ring(15, 10 - d) && in_ring(15, 19 + d));
        }
        assert!(!in_ring(6, 15) && !in_ring(23, 15) && !in_ring(15, 6) && !in_ring(15, 23));
        // Rounded at the corners: diagonally out by two each way is 2.8 away.
        assert!(in_ring(8, 8) && !in_ring(7, 7));
        assert!(!in_ring(15, 15) && !in_ring(0, 0));

        let mut plan = Plan { width, height, depth: 5, stacks: vec![EMPTY; width * height * 5], target: vec![[0.0; 3]; width * height] };
        for p in (0..width * height).filter(|&p| kept[p]) {
            let tall = if p % width < 15 { 2 } else { 4 };
            plan.stacks[p * 5..p * 5 + tall].fill(3);
        }
        build_border(&mut plan, &ring, 1);
        let column = |x: usize, y: usize| plan.stacks[(y * width + x) * 5..(y * width + x + 1) * 5].to_vec();
        assert_eq!(column(8, 15), [1, 1, EMPTY, EMPTY, EMPTY]);
        assert_eq!(column(22, 15), [1, 1, 1, 1, EMPTY]);
        assert_eq!(column(15, 15), [3, 3, 3, 3, EMPTY]);
        assert_eq!(column(2, 2), [EMPTY; 5]);
        let parts = parts(&kept, &ring);
        assert_eq!(parts[15 * width + 8], Part::Border);
        assert_eq!(pieces(&parts, width, height), 1);
        assert!(border(&kept, width, height, 0.0).iter().all(Option::is_none));
    }

    #[test]
    fn what_is_cut_away_takes_the_subjects_mean_color() {
        let image = LinearImage { width: 3, height: 1, pixels: vec![[0.2; 3], [0.4; 3], [0.9; 3]] };
        let filled = fill_outside(&image, &[true, true, false]);
        assert_eq!(filled.pixels[..2], image.pixels[..2]);
        assert!(filled.pixels[2].iter().all(|&v| (v - 0.3).abs() < 1e-6));

        let mut plan = Plan { width: 2, height: 1, depth: 2, stacks: vec![0, 1, 2, 3], target: vec![[0.0; 3]; 2] };
        empty_outside(&mut plan, &[true, false]);
        assert_eq!(plan.stacks, [0, 1, EMPTY, EMPTY]);
    }
}
