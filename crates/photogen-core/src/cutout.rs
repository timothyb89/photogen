//! Printing only an image's subject, in the subject's outline: a magnet, an
//! ornament, a piece like a sticker.
//!
//! A mask beside the image says what is subject. Its outline is smoothed and
//! cleared of parts too thin to print or to survive handling, everything
//! outside it is left unprinted down to the bed, and an optional border of
//! one filament can run around it as a sticker's does.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::Rgb;
use crate::export::{CornerShift, MAX_CORNER_SHIFT};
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

/// One stroke of a round brush over a picture, to mend its mask by hand:
/// the model missed a part, or took in what is not the subject.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Where the brush went, as shares of the picture's width and height
    /// from its top left.
    pub points: Vec<[f32; 2]>,
    /// The brush's radius, as a share of the picture's longer side.
    pub radius: f32,
    /// Whether it paints the subject in, or out.
    pub keep: bool,
}

impl SubjectMask {
    /// Paints `strokes` over the mask, in the order made, a later one over
    /// an earlier: wholly kept, or wholly discarded, under the brush, its
    /// rim softened over a pixel. Values stay those an 8-bit file holds.
    pub fn paint(&mut self, strokes: &[Stroke]) {
        self.paint_within(strokes, [0.0, 0.0, 1.0, 1.0]);
    }

    /// [`SubjectMask::paint`] on a mask of only the part `part` (left, top,
    /// right, bottom, as shares) of the picture the strokes were made on.
    pub fn paint_within(&mut self, strokes: &[Stroke], part: [f64; 4]) {
        let (wide, high) = ((part[2] - part[0]).max(1e-9), (part[3] - part[1]).max(1e-9));
        // The mask's pixels to a whole picture's width and height.
        let (across, down) = (self.width as f64 / wide, self.height as f64 / high);
        for stroke in strokes {
            let radius = (f64::from(stroke.radius) * across.max(down)) as f32;
            let at = |[x, y]: [f32; 2]| [((f64::from(x) - part[0]) * across) as f32, ((f64::from(y) - part[1]) * down) as f32];
            let points: Vec<[f32; 2]> = stroke.points.iter().map(|&p| at(p)).collect();
            let Some(&first) = points.first() else { continue };
            // A dab where it starts, then each stretch it was drawn along.
            let ends = std::iter::once((first, first)).chain(points.windows(2).map(|pair| (pair[0], pair[1])));
            for (a, b) in ends {
                self.dab(a, b, radius, stroke.keep);
            }
        }
    }

    /// Paints everything within `radius` pixels of the line from `a` to `b`.
    fn dab(&mut self, a: [f32; 2], b: [f32; 2], radius: f32, keep: bool) {
        let reach = radius + 1.0;
        let low = |v: f32, limit: usize| ((v - reach).floor().max(0.0) as usize).min(limit);
        let high = |v: f32, limit: usize| ((v + reach).ceil().max(0.0) as usize).min(limit);
        let (left, right) = (low(a[0].min(b[0]), self.width), high(a[0].max(b[0]), self.width));
        let (top, bottom) = (low(a[1].min(b[1]), self.height), high(a[1].max(b[1]), self.height));
        let along = [b[0] - a[0], b[1] - a[1]];
        let length = along[0] * along[0] + along[1] * along[1];
        for y in top..bottom {
            for x in left..right {
                let p = [x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]];
                let t = if length > 0.0 { ((p[0] * along[0] + p[1] * along[1]) / length).clamp(0.0, 1.0) } else { 0.0 };
                let from = [p[0] - t * along[0], p[1] - t * along[1]];
                let under = (radius - (from[0] * from[0] + from[1] * from[1]).sqrt() + 0.5).clamp(0.0, 1.0);
                if under > 0.0 {
                    let under = (under * 255.0).round() / 255.0;
                    let value = &mut self.coverage[y * self.width + x];
                    *value = if keep { value.max(under) } else { value.min(1.0 - under) };
                }
            }
        }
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
    /// A loop joined to the outline to hang the piece by, printed in one
    /// filament from the base up.
    Loop,
}

/// Width, in pixels, of the blur a mask gets before it is cut at one half:
/// enough to round off the steps of a mask drawn pixel by pixel, or of one
/// made at a coarser resolution, so the outline prints as a smooth curve.
pub(crate) const BLUR_PX: f32 = 1.0;

/// Loose pieces and holes smaller than this, in mm², are dropped and filled.
/// A piece under 2 x 2 mm is a crumb that comes away with the brim or is
/// lost, and a hole that small closes up or strings when printed and reads
/// as a blemish, not as part of the outline.
pub const SPECK_MM2: f64 = 4.0;

/// Offsets within a disc of `radius` pixels, centre to centre.
pub(crate) fn disc(radius: f64) -> Vec<(isize, isize)> {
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
pub(crate) fn morph(kept: &[bool], width: usize, height: usize, offsets: &[(isize, isize)], all: bool) -> Vec<bool> {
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

/// What shapes a cutout's outline, in pixels of the print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineRules {
    /// Parts narrower than this are dropped.
    pub min_width_px: f64,
    /// Loose pieces and holes smaller than this are dropped and filled.
    pub speck_px: usize,
    /// Width of the border around the outline.
    pub border_px: f64,
}

/// Rounds of the search for a subject's bounds. Each finds the outline at
/// the scale the last one implied; the scale settles in two or three.
const BOUNDS_ROUNDS: usize = 3;

/// Bounds of a set of pixels: left, top, right and bottom, right and bottom
/// exclusive. `None` if there are none.
fn bounds(set: impl Iterator<Item = usize>, width: usize) -> Option<[usize; 4]> {
    set.fold(None, |b: Option<[usize; 4]>, i| {
        let (x, y) = (i % width, i / width);
        Some(match b {
            None => [x, y, x + 1, y + 1],
            Some([l, t, r, bottom]) => [l.min(x), t.min(y), r.max(x + 1), bottom.max(y + 1)],
        })
    })
}

/// The part of an image that a cutout of its subject fills, outline and
/// border, when that part is printed `width_px` wide: its left, top, right
/// and bottom edges as fractions of the image, found within `within`
/// (given the same way). `image_size` is the image's in pixels, for their
/// shape. `None` if the mask keeps nothing there.
///
/// The outline depends on the scale it is found at, and the scale on the
/// outline's extent, so the search starts from `within` printed at that
/// width and narrows to the piece, a few rounds over.
pub fn subject_bounds(
    mask: &SubjectMask,
    within: [f64; 4],
    image_size: (usize, usize),
    width_px: usize,
    rules: &OutlineRules,
) -> Option<[f64; 4]> {
    let (iw, ih) = (image_size.0 as f64, image_size.1 as f64);
    let mut region = within;
    let mut piece_px = (within[2] - within[0]) * iw;
    let mut found = None;
    for _ in 0..BOUNDS_ROUNDS {
        // Print pixels per image pixel, were the piece `width_px` wide.
        let scale = width_px as f64 / piece_px;
        let [l, t, r, b] = region;
        let (w, h) = ((((r - l) * iw * scale).round() as usize).max(1), (((b - t) * ih * scale).round() as usize).max(1));
        let kept = outline(&mask.fitted(Some(region), w, h), rules.min_width_px, rules.speck_px);
        let ring = border(&kept, w, h, rules.border_px);
        let [x0, y0, x1, y1] = bounds((0..w * h).filter(|&p| kept[p] || ring[p].is_some()), w)?;
        let (fx, fy) = (|x: usize| l + (r - l) * x as f64 / w as f64, |y: usize| t + (b - t) * y as f64 / h as f64);
        let piece = [fx(x0), fy(y0), fx(x1), fy(y1)];
        piece_px = (piece[2] - piece[0]) * iw;
        found = Some(piece);
        // Look next time within a margin wide enough for the border, and a
        // little more, at the scale this piece implies.
        let slack = (rules.border_px + 2.0) * piece_px / width_px as f64;
        region = [
            (piece[0] - slack / iw).max(within[0]),
            (piece[1] - slack / ih).max(within[1]),
            (piece[2] + slack / iw).min(within[2]),
            (piece[3] + slack / ih).min(within[3]),
        ];
    }
    found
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

/// The extent of what a cutout prints, subject and border: left, top,
/// right and bottom pixels, right and bottom exclusive.
pub fn piece_bounds(parts: &[Part], width: usize) -> Option<[usize; 4]> {
    bounds((0..parts.len()).filter(|&p| parts[p] != Part::Discarded), width)
}

/// Passes of smoothing a cutout's printed outline gets. Thirty straighten
/// staircases of steps one to three pixels long, take more than half the
/// jag out of those of eight, and leave a disc 2.5 pixels across within 4%
/// of its area (larger shapes within 1%).
const OUTLINE_PASSES: usize = 30;

/// How far each pass first takes a corner toward its neighbours' middle:
/// half way, which undoes a staircase of single steps in one pass.
const OUTLINE_STEP: f64 = 0.5;

/// How much of that move each corner then gives back, against how much of
/// its neighbours' moves it gives back (the HC smoothing of Vollmer,
/// Mencl and Müller, 1999). Taking corners toward their neighbours alone
/// shrinks every curve, a small piece by a quarter of its area in ten
/// passes; giving back what the neighbours moved undoes the shrinking and
/// keeps the smoothing.
const OUTLINE_GIVE_BACK: f64 = 0.5;

/// How the corners of a cutout's pixels move so that its printed outline
/// is a smooth curve instead of a staircase: along every line between what
/// is printed and what is cut away, and between the subject and its
/// border. Lines between colors within the subject stay where they are.
///
/// Corners on the image's edge stay put, so a subject cut off by the
/// edge keeps a straight side, and so do corners where more than two
/// lines meet. No corner moves more than [`MAX_CORNER_SHIFT`] along either
/// axis, so the printed edge lies within half a pixel of the pixel edge.
pub fn smooth_outline(parts: &[Part], width: usize, height: usize) -> CornerShift {
    smooth_edges(Some(parts), None, width, height)
}

/// As [`smooth_outline`], for the cliffs between levels as well: the lines
/// between pixels whose levels stand at different heights (`standing`, a
/// number for each pixel that differs where the heights do), which would
/// otherwise print as walls with a stair step at every pixel. With no
/// `parts` the whole print is the subject.
///
/// Where a cliff runs into a cutout's outline, the outline's corner moves
/// as it would with no cliff there, and the cliff's line ends on it.
pub fn smooth_edges(parts: Option<&[Part]>, standing: Option<&[usize]>, width: usize, height: usize) -> CornerShift {
    let across = width + 1;
    // A loop meets its border as one solid of one filament, so the line
    // between them is no line of the outline.
    let part = |x: usize, y: usize| match parts.map(|parts| parts[y * width + x]) {
        Some(Part::Loop) => Part::Border,
        Some(part) => part,
        None => Part::Kept,
    };
    let stands = |x: usize, y: usize| standing.map_or(0, |standing| standing[y * width + x]);
    // Each corner's neighbours along the outline, and along a cliff
    // between levels within one part.
    let corners = across * (height + 1);
    let (mut cut, mut cliff): (Vec<Vec<usize>>, Vec<Vec<usize>>) = (vec![Vec::new(); corners], vec![Vec::new(); corners]);
    let mut join = |[ax, ay]: [usize; 2], [bx, by]: [usize; 2], a: usize, b: usize| {
        let lines = if part(ax, ay) != part(bx, by) {
            &mut cut
        } else if stands(ax, ay) != stands(bx, by) {
            &mut cliff
        } else {
            return;
        };
        lines[a].push(b);
        lines[b].push(a);
    };
    for y in 1..height {
        for x in 0..width {
            join([x, y - 1], [x, y], y * across + x, y * across + x + 1);
        }
    }
    for y in 0..height {
        for x in 1..width {
            join([x - 1, y], [x, y], y * across + x, (y + 1) * across + x);
        }
    }
    let inside = |c: usize| {
        let (x, y) = (c % across, c / across);
        x > 0 && x < width && y > 0 && y < height
    };
    // The two corners a corner is smoothed between: its neighbours along
    // the outline if it is on it, along a cliff otherwise.
    let joined: Vec<Vec<usize>> = (0..corners)
        .map(|c| match (cut[c].len(), cliff[c].len()) {
            (2, _) => cut[c].clone(),
            (0, 2) => cliff[c].clone(),
            _ => Vec::new(),
        })
        .collect();
    let movable: Vec<usize> = (0..corners).filter(|&c| inside(c) && joined[c].len() == 2).collect();
    let lattice = |c: usize| [(c % across) as f64, (c / across) as f64];
    let mut outline = CornerShift::none(width, height);
    for _ in 0..OUTLINE_PASSES {
        let before = outline.shift.clone();
        let at = |c: usize| {
            let ([x, y], [dx, dy]) = (lattice(c), before[c]);
            [x + dx, y + dy]
        };
        // Each corner toward the middle of its neighbours...
        let mut toward = before.clone();
        for &c in &movable {
            let ([ax, ay], [bx, by], [x, y]) = (at(joined[c][0]), at(joined[c][1]), at(c));
            let [hx, hy] = lattice(c);
            toward[c] = [x + OUTLINE_STEP * ((ax + bx) / 2.0 - x) - hx, y + OUTLINE_STEP * ((ay + by) / 2.0 - y) - hy];
        }
        // ...then back by part of its own move and part of its neighbours'.
        let step: Vec<[f64; 2]> = toward.iter().zip(&before).map(|(t, b)| [t[0] - b[0], t[1] - b[1]]).collect();
        for &c in &movable {
            let (a, b) = (joined[c][0], joined[c][1]);
            let back = |i: usize| OUTLINE_GIVE_BACK * step[c][i] + (1.0 - OUTLINE_GIVE_BACK) * (step[a][i] + step[b][i]) / 2.0;
            outline.shift[c] = [0, 1].map(|i| (toward[c][i] - back(i)).clamp(-MAX_CORNER_SHIFT, MAX_CORNER_SHIFT));
        }
    }
    outline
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
/// (Continuing the subject's own colors past the outline instead left more
/// slivers along it once cut, on the frog.)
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

/// How many pixels of the subject next to its outline take the depth of the
/// subject just inside them. A depth model's edges are a pixel or two off
/// the picture's, so where the mask reaches past them its outermost pixels
/// carry the background's depth: a strip along the outline standing far
/// below the subject, which the border beside it would copy as a notch.
pub const DEPTH_RIM_PX: usize = 2;

/// The depth map to shape a cutout's surface by, already at the print's
/// size: the kept pixels as they are, except the [`DEPTH_RIM_PX`] next to
/// the outline, which continue the subject just inside them; those just
/// outside continuing the nearest kept one; and the rest at the subject's
/// mean nearness. The subject's own nearest and farthest points then set
/// the texture's range, as a crop's do.
pub fn fill_depth_outside(map: &DepthMap, kept: &[bool]) -> DepthMap {
    let values: Vec<f32> = map.nearness.iter().zip(kept).filter(|(_, k)| **k).map(|(&v, _)| v).collect();
    let mean = values.iter().sum::<f32>() / values.len().max(1) as f32;
    let inner = continue_rim(&map.nearness, kept, map.width, map.height, DEPTH_RIM_PX);
    let edge = border(kept, map.width, map.height, DEPTH_EDGE_PX);
    let nearness = (0..kept.len())
        .map(|p| match (kept[p], edge[p]) {
            (true, _) => inner[p],
            (false, Some(nearest)) => inner[nearest],
            (false, None) => mean,
        })
        .collect();
    DepthMap { nearness, ..map.clone() }
}

/// `values` with the kept pixels within `rim` steps of the outline given
/// the value of the nearest kept pixel one step further in. Parts of the
/// subject too thin to have pixels that far in keep their own values.
fn continue_rim(values: &[f32], kept: &[bool], width: usize, height: usize, rim: usize) -> Vec<f32> {
    use std::collections::VecDeque;
    let neighbours = |p: usize| crate::plan::neighbours(p, width, height);
    // Steps from the outline, counting the kept pixels beside it as one.
    let mut steps = vec![usize::MAX; kept.len()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for p in (0..kept.len()).filter(|&p| kept[p]) {
        let (x, y) = (p % width, p / width);
        let on_image_edge = x == 0 || y == 0 || x + 1 == width || y + 1 == height;
        if neighbours(p).any(|n| !kept[n]) || on_image_edge {
            steps[p] = 1;
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        for n in neighbours(p) {
            if kept[n] && steps[n] == usize::MAX {
                steps[n] = steps[p] + 1;
                queue.push_back(n);
            }
        }
    }
    // The ring just inside the rim hands its values outward to the rim.
    let mut out = values.to_vec();
    let mut reached = vec![false; kept.len()];
    let mut queue: VecDeque<usize> = (0..kept.len()).filter(|&p| kept[p] && steps[p] == rim + 1).collect();
    for &p in &queue {
        reached[p] = true;
    }
    while let Some(p) = queue.pop_front() {
        for n in neighbours(p) {
            if kept[n] && !reached[n] && steps[n] <= rim {
                reached[n] = true;
                out[n] = out[p];
                queue.push_back(n);
            }
        }
    }
    out
}

/// Empties every layer of the plan outside the kept pixels.
pub fn empty_outside(plan: &mut Plan, kept: &[bool]) {
    for (stack, _) in plan.stacks.chunks_exact_mut(plan.depth).zip(kept).filter(|(_, k)| !**k) {
        stack.fill(EMPTY);
    }
}

/// How tall a cutout's border stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderHeight {
    /// Rising and falling with the subject beside it, gently along its
    /// length, so that it has no step a fingernail or a thread could catch.
    #[default]
    Follow,
    /// One height all the way round.
    Level,
}

/// The steepest a following border may climb along its length, in layers
/// for every pixel it runs: after rounding to whole layers, neighbouring
/// pixels of it differ by at most two.
pub const BORDER_SLOPE_LAYERS: f32 = 1.5;

/// Passes of a mean over the border's neighbours that round the ends of
/// each of its ramps, about two pixels each way.
const BORDER_ROUNDING_PASSES: usize = 8;

/// How a cutout's border is shaped in height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderShape {
    pub height: BorderHeight,
    /// How much of the subject's rise the border takes: of the subject
    /// beside it when following, of the subject's highest point when level.
    /// 0 puts it at `floor`, 1 at the subject's height.
    pub rise: f64,
    /// Layers every column of the print has whatever its rise: a flat
    /// print's color layers, none in relief. A border's rise is counted
    /// from here.
    pub floor: usize,
}

/// Builds the border in the plan, of `filament` from the base up. Each
/// pixel of it aims at its nearest kept pixel's column, or the tallest
/// column when level, scaled as `shape` asks. A following border then
/// climbs and falls no faster than [`BORDER_SLOPE_LAYERS`] a pixel, its
/// ramps rounded at their ends: where the subject has a cliff at its
/// outline the border ramps across it, above the subject on one side and
/// below on the other for a short way. Beside a subject of one height it is
/// that height. The plan grows taller if the border stands above every
/// column.
pub fn build_border(plan: &mut Plan, border: &[Option<usize>], filament: u8, shape: &BorderShape) {
    let depth = plan.depth;
    let height_of = |p: usize| plan.stacks[p * depth..(p + 1) * depth].iter().take_while(|&&f| f != EMPTY).count();
    let floor = shape.floor as f32;
    let scaled = |tall: usize| floor + shape.rise as f32 * (tall as f32 - floor).max(0.0);
    let tallest = (0..border.len()).filter(|&p| border[p].is_none()).map(height_of).max().unwrap_or(0);
    let mut aim: Vec<f32> = border
        .iter()
        .map(|nearest| match (nearest, shape.height) {
            (None, _) => 0.0,
            (Some(kept), BorderHeight::Follow) => scaled(height_of(*kept)),
            (Some(_), BorderHeight::Level) => scaled(tallest),
        })
        .collect();
    if shape.height == BorderHeight::Follow {
        let inside: Vec<bool> = border.iter().map(Option::is_some).collect();
        aim = gentle(&aim, &inside, plan.width, plan.height);
    }
    let heights: Vec<usize> = aim.iter().map(|&h| h.round().max(0.0) as usize).collect();
    let needed = border.iter().zip(&heights).filter(|(n, _)| n.is_some()).map(|(_, &h)| h).max().unwrap_or(0);
    if needed > plan.depth {
        grow(plan, needed);
    }
    let depth = plan.depth;
    for (p, nearest) in border.iter().enumerate() {
        if nearest.is_some() {
            let column = &mut plan.stacks[p * depth..(p + 1) * depth];
            column[..heights[p]].fill(filament);
            column[heights[p]..].fill(EMPTY);
        }
    }
}

/// Adds empty layers to the top of every column, up to `depth`.
fn grow(plan: &mut Plan, depth: usize) {
    let mut stacks = vec![EMPTY; plan.width * plan.height * depth];
    for (to, from) in stacks.chunks_exact_mut(depth).zip(plan.stacks.chunks_exact(plan.depth)) {
        to[..from.len()].copy_from_slice(from);
    }
    (plan.stacks, plan.depth) = (stacks, depth);
}

/// The 8-connected neighbours of pixel `i` that are `inside`.
fn neighbours_within(i: usize, inside: &[bool], width: usize, height: usize) -> impl Iterator<Item = usize> + '_ {
    let (x, y) = ((i % width) as isize, (i / width) as isize);
    (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (dx, dy))).filter_map(move |(dx, dy)| {
        let (nx, ny) = (x + dx, y + dy);
        let on = (dx, dy) != (0, 0) && nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height;
        let n = ny as usize * width + nx as usize;
        (on && inside[n]).then_some(n)
    })
}

/// `values` over the pixels `inside` made to change by at most
/// [`BORDER_SLOPE_LAYERS`] from one pixel to the next, with the ends of
/// each ramp rounded. Where values step, the result ramps across the step,
/// centred on it.
fn gentle(values: &[f32], inside: &[bool], width: usize, height: usize) -> Vec<f32> {
    let limited = |values: &[f32]| {
        let below = slope_limited(values, inside, width, height, false);
        let above = slope_limited(values, inside, width, height, true);
        below.iter().zip(&above).map(|(a, b)| (a + b) / 2.0).collect::<Vec<f32>>()
    };
    let mut out = limited(values);
    for _ in 0..BORDER_ROUNDING_PASSES {
        let before = out.clone();
        for i in (0..out.len()).filter(|&i| inside[i]) {
            let (sum, count) = neighbours_within(i, inside, width, height).fold((before[i], 1.0), |(s, c), n| (s + before[n], c + 1.0));
            out[i] = sum / count;
        }
    }
    // Rounding can leave a pair a little steeper than the limit.
    limited(&out)
}

/// The largest function no greater than `values` (or with `above`, the
/// smallest no less) that changes by at most [`BORDER_SLOPE_LAYERS`] a
/// pixel within `inside`: each pixel's value spread to the others as a cone.
fn slope_limited(values: &[f32], inside: &[bool], width: usize, height: usize, above: bool) -> Vec<f32> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    // Worked as the lower envelope; the upper one is the lower one of the
    // values turned upside down.
    let sign = if above { -1.0 } else { 1.0 };
    let mut out: Vec<f32> = values.iter().map(|v| sign * v).collect();
    // Values are ordered through their bits, offset so that all are positive.
    let offset = out.iter().zip(inside).filter(|(_, i)| **i).map(|(&v, _)| v).fold(0.0f32, f32::min).abs() + 1.0;
    let key = |v: f32| (v + offset).to_bits();
    let mut queue: BinaryHeap<Reverse<(u32, usize)>> = (0..out.len()).filter(|&i| inside[i]).map(|i| Reverse((key(out[i]), i))).collect();
    while let Some(Reverse((bits, i))) = queue.pop() {
        if bits != key(out[i]) {
            continue;
        }
        let reach = out[i] + BORDER_SLOPE_LAYERS;
        for n in neighbours_within(i, inside, width, height) {
            if reach < out[n] {
                out[n] = reach;
                queue.push(Reverse((key(reach), n)));
            }
        }
    }
    out.iter().map(|v| sign * v).collect()
}

/// What a cutout hangs by, so that it can be a keychain or an ornament.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hang {
    /// Nothing: the piece lies or stands.
    #[default]
    None,
    /// A round hole through the piece, base and all, inside its outline.
    Hole,
    /// A ring outside the outline, joined to it, of the border's filament
    /// (the base's when there is no border).
    Loop,
    /// The outline swelling out into a rounded bump that holds a hole, of
    /// the border's filament (the base's when there is no border), meeting
    /// the outline on either side in a fillet, with no neck and no corner.
    Tab,
}

/// How far, in mm, a tab's hole keeps from the subject: two lines of a
/// 0.4 mm nozzle, so the hole cuts only the border and the tab and never
/// the picture, while sitting as deep in the piece as that allows. The
/// deeper it sits, the more of the hole's rim is the piece's own body and
/// the less of it stands out to be broken.
pub const TAB_CLEAR_MM: f64 = 0.8;

/// The least wall, in mm, a hole leaves between itself and the outline:
/// three lines of a 0.4 mm nozzle, as wide as the narrowest part a cutout
/// keeps by default.
pub const HOLE_WALL_MM: f64 = 1.2;

/// The least height, in mm with the base, a loop stands where it is clear
/// of the piece: as thick as the default ring is wide, so that the ring is
/// as stiff across as along. A ring only as thick as a 0.6 mm base bends at
/// a touch and snaps.
pub const LOOP_MIN_HEIGHT_MM: f64 = 1.6;

/// How far, in pixels, the search for a place for a hole or loop moves at
/// a time along its line.
const MARCH_PX: f64 = 0.25;

/// Where a cutout's hole or loop is, in pixels of the print: x to the
/// right and y down, a pixel's centre at whole numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Hanging {
    pub kind: Hang,
    /// The point of the outline it hangs from.
    pub attach: [f64; 2],
    /// The centre of the hole, or of the loop's opening.
    pub centre: [f64; 2],
    /// The diameter of the hole, or of the loop's opening.
    pub hole_px: f64,
    /// For a hole, the narrowest wall it leaves to the outline; for a loop,
    /// the width of its ring.
    pub wall_px: f64,
    /// For a hole: whether there was no room for it on the line from its
    /// place on the outline toward the subject's centre of area, so that it
    /// went to the nearest place with room instead.
    pub moved: bool,
    /// The pixels it takes: cut away for a hole, printed for a loop. A
    /// loop's may lie beyond the print's edges until the print grows to
    /// hold them.
    pub pixels: Vec<[isize; 2]>,
    /// For a loop, how many layers above the base it stands where it is
    /// clear of the piece; 0 for a hole.
    pub layers: usize,
}

impl Hanging {
    /// The same, with the print grown by `left` and `top` pixels.
    pub fn moved_by(mut self, left: usize, top: usize) -> Self {
        let (dx, dy) = (left as f64, top as f64);
        self.attach = [self.attach[0] + dx, self.attach[1] + dy];
        self.centre = [self.centre[0] + dx, self.centre[1] + dy];
        for pixel in &mut self.pixels {
            *pixel = [pixel[0] + left as isize, pixel[1] + top as isize];
        }
        self
    }
}

fn distance([ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    (ax - bx).hypot(ay - by)
}

/// The mean position of the pixels in `set`; `None` if there are none.
fn centre_of(set: &[bool], width: usize) -> Option<[f64; 2]> {
    let (mut count, mut x, mut y) = (0.0, 0.0, 0.0);
    for p in (0..set.len()).filter(|&p| set[p]) {
        (count, x, y) = (count + 1.0, x + (p % width) as f64, y + (p / width) as f64);
    }
    (count > 0.0).then(|| [x / count, y / count])
}

/// Whether the pixel nearest `point` is printed; nothing is beyond the
/// print's edges.
fn printed_at(printed: &[bool], width: usize, height: usize, [x, y]: [f64; 2]) -> bool {
    let (x, y) = (x.round(), y.round());
    x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64 && printed[y as usize * width + x as usize]
}

/// Printed pixels on the outline: beside one that is not printed, or on
/// the print's edge.
fn outline_points(printed: &[bool], width: usize, height: usize) -> Vec<[f64; 2]> {
    (0..printed.len())
        .filter(|&p| printed[p])
        .filter(|&p| {
            let (x, y) = (p % width, p / width);
            x == 0 || y == 0 || x + 1 == width || y + 1 == height || crate::plan::neighbours(p, width, height).any(|n| !printed[n])
        })
        .map(|p| [(p % width) as f64, (p / width) as f64])
        .collect()
}

/// Where a hole or loop hangs from: a point on the outline of what is
/// `printed`, and the direction out of the piece there. By default the
/// outermost printed pixel straight above the centre of area of what is
/// `kept`, the direction straight up, so that the piece hangs straight.
/// Asked for `at`, the outline pixel nearest it, the direction from the
/// centre of area through it.
fn attachment(printed: &[bool], kept: &[bool], width: usize, height: usize, at: Option<[f64; 2]>) -> Option<([f64; 2], [f64; 2])> {
    const UP: [f64; 2] = [0.0, -1.0];
    let centre = centre_of(kept, width)?;
    let outline = outline_points(printed, width, height);
    let nearest = |to: [f64; 2]| outline.iter().copied().min_by(|a, b| distance(*a, to).total_cmp(&distance(*b, to)));
    match at {
        None => {
            let x = (centre[0].round().max(0.0) as usize).min(width - 1);
            let attach = match (0..height).find(|&y| printed[y * width + x]) {
                Some(y) => [x as f64, y as f64],
                None => nearest([centre[0], -1.0])?,
            };
            Some((attach, UP))
        }
        Some(at) => {
            let attach = nearest(at)?;
            let (dx, dy) = (attach[0] - centre[0], attach[1] - centre[1]);
            let length = dx.hypot(dy);
            Some((attach, if length > 1e-9 { [dx / length, dy / length] } else { UP }))
        }
    }
}

/// Places a hole `hole_px` across in the `printed` piece, with at least
/// `wall_px` of the piece between it and the outline: on the line from
/// its place on the outline (see [`attachment`]) toward the centre of area
/// of what is `kept`, as near the outline as that wall allows, or if the
/// piece has no room on that line, at the nearest place that has.
///
/// `Err` holds the most room the piece has anywhere, from a centre to the
/// outline, when no place has enough.
pub fn place_hole(
    printed: &[bool],
    kept: &[bool],
    width: usize,
    height: usize,
    at: Option<[f64; 2]>,
    hole_px: f64,
    wall_px: f64,
) -> Result<Hanging, f64> {
    let (attach, out) = attachment(printed, kept, width, height, at).ok_or(0.0)?;
    // What is not printed beside the piece, beyond the print's edges too.
    let mut outside: Vec<[f64; 2]> = Vec::new();
    for p in 0..printed.len() {
        let (x, y) = ((p % width) as f64, (p / width) as f64);
        if !printed[p] {
            if neighbours_within(p, printed, width, height).next().is_some() {
                outside.push([x, y]);
            }
            continue;
        }
        for (beyond, point) in [(x == 0.0, [-1.0, y]), (y == 0.0, [x, -1.0]), (p % width + 1 == width, [x + 1.0, y]), (p / width + 1 == height, [x, y + 1.0])] {
            if beyond {
                outside.push(point);
            }
        }
    }
    // From a centre to the outline, which lies half a pixel short of the
    // nearest pixel not printed.
    let room = |c: [f64; 2]| outside.iter().map(|&o| distance(o, c)).fold(f64::INFINITY, f64::min) - 0.5;
    let radius = hole_px / 2.0;
    let needed = radius + wall_px;
    // Centred on a pixel, so that its pixels are a disc as even as they
    // can be, and come out as round as the outline is smoothed.
    let inward = (0..)
        .map(|step| step as f64 * MARCH_PX)
        .map(|t| [(attach[0] - t * out[0]).round(), (attach[1] - t * out[1]).round()])
        .take_while(|&c| printed_at(printed, width, height, c))
        .find(|&c| room(c) >= needed);
    let (centre, moved) = match inward {
        Some(centre) => (centre, false),
        None => {
            let mut places: Vec<[f64; 2]> =
                (0..printed.len()).filter(|&p| printed[p]).map(|p| [(p % width) as f64, (p / width) as f64]).collect();
            places.sort_by(|a, b| distance(*a, attach).total_cmp(&distance(*b, attach)));
            match places.iter().copied().find(|&c| room(c) >= needed) {
                Some(centre) => (centre, true),
                None => return Err(places.iter().map(|&c| room(c)).fold(0.0, f64::max)),
            }
        }
    };
    let pixels = (0..printed.len())
        .map(|p| [(p % width) as isize, (p / width) as isize])
        .filter(|&[x, y]| distance([x as f64, y as f64], centre) <= radius)
        .collect();
    Ok(Hanging { kind: Hang::Hole, attach, centre, hole_px, wall_px: room(centre) - radius, moved, pixels, layers: 0 })
}

/// Places a loop outside the `printed` piece: a ring `ring_px` wide around
/// an opening `hole_px` across, standing out from its place on the outline
/// (see [`attachment`]) just far enough that the opening clears the piece
/// by half the ring's width, so the other half of the ring lies over the
/// piece and the two are one solid. Its pixels are those of the ring not
/// already printed, and may lie beyond the print's edges. `None` if
/// nothing is kept.
pub fn place_loop(
    printed: &[bool],
    kept: &[bool],
    width: usize,
    height: usize,
    at: Option<[f64; 2]>,
    hole_px: f64,
    ring_px: f64,
) -> Option<Hanging> {
    let (attach, out) = attachment(printed, kept, width, height, at)?;
    let edge = outline_points(printed, width, height);
    // From a centre to the piece, whose outline lies half a pixel beyond
    // its outermost pixels.
    let room = |c: [f64; 2]| {
        if printed_at(printed, width, height, c) {
            return 0.0;
        }
        edge.iter().map(|&e| distance(e, c)).fold(f64::INFINITY, f64::min) - 0.5
    };
    let (inner, outer) = (hole_px / 2.0, hole_px / 2.0 + ring_px);
    let needed = inner + ring_px / 2.0;
    let limit = (width + height) as f64 + 2.0 * outer;
    let centre = (0..)
        .map(|step| step as f64 * MARCH_PX)
        .take_while(|&t| t <= limit)
        // Centred on a pixel, as a hole is.
        .map(|t| [(attach[0] + t * out[0]).round(), (attach[1] + t * out[1]).round()])
        .find(|&c| room(c) >= needed)?;
    let span = |c: f64| (c - outer).floor() as isize..=(c + outer).ceil() as isize;
    let mut pixels = Vec::new();
    for y in span(centre[1]) {
        for x in span(centre[0]) {
            let d = distance([x as f64, y as f64], centre);
            if (inner..=outer).contains(&d) && !printed_at(printed, width, height, [x as f64, y as f64]) {
                pixels.push([x, y]);
            }
        }
    }
    Some(Hanging { kind: Hang::Loop, attach, centre, hole_px, wall_px: ring_px, moved: false, pixels, layers: 0 })
}

/// Places a tab on the `printed` piece: a disc `wall_px` wider all round
/// than a hole `hole_px` across, its centre on the line through its place
/// on the outline (see [`attachment`]) as deep in the piece as keeps the
/// hole `clear_px` from what is `kept`, joined to the outline by fillets
/// of radius `blend_px`. The fillets come from closing the piece and disc
/// together (growing by `blend_px`, then shrinking by as much) near the
/// disc alone, which rounds the two corners where the disc meets the
/// outline so that the outline's direction runs on through them.
///
/// Its pixels are those of the disc and fillets not already printed, and
/// may lie beyond the print's edges; the hole is not cut from them. `None`
/// if nothing is kept.
#[allow(clippy::too_many_arguments)]
pub fn place_tab(
    printed: &[bool],
    kept: &[bool],
    width: usize,
    height: usize,
    at: Option<[f64; 2]>,
    hole_px: f64,
    wall_px: f64,
    blend_px: f64,
    clear_px: f64,
) -> Option<Hanging> {
    let (attach, out) = attachment(printed, kept, width, height, at)?;
    let subject_edge = outline_points(kept, width, height);
    let radius = hole_px / 2.0;
    // From a centre to the subject's outline, half a pixel beyond its
    // outermost pixels.
    let room = |c: [f64; 2]| {
        if printed_at(kept, width, height, c) {
            return 0.0;
        }
        subject_edge.iter().map(|&e| distance(e, c)).fold(f64::INFINITY, f64::min) - 0.5
    };
    // From just inside the subject, past any border, outward to the first
    // place the hole keeps clear of it; centred on a pixel, as a hole is.
    let border = (0..)
        .map(|s| [attach[0] - f64::from(s) * out[0], attach[1] - f64::from(s) * out[1]])
        .take_while(|&c| printed_at(printed, width, height, c) && !printed_at(kept, width, height, c))
        .count();
    let start = -(border as f64) - 1.0;
    let limit = (width + height) as f64;
    let centre = (0..)
        .map(|step| start + step as f64 * MARCH_PX)
        .take_while(|&t| t <= limit)
        .map(|t| [(attach[0] + t * out[0]).round(), (attach[1] + t * out[1]).round()])
        .find(|&c| room(c) >= radius + clear_px)?;
    let outer = radius + wall_px;
    // The piece and disc closed together, on a window round the disc wide
    // enough that the growing and shrinking never reach its edge; outside
    // the print nothing is printed.
    let reach = (outer + 4.0 * blend_px).ceil() as isize + 2;
    let [cx, cy] = centre.map(|v| v as isize);
    let side = (2 * reach + 1) as usize;
    let at_window = |i: usize| [cx - reach + (i % side) as isize, cy - reach + (i / side) as isize];
    let from_centre = |[x, y]: [isize; 2]| distance([x as f64, y as f64], centre);
    let solid: Vec<bool> = (0..side * side)
        .map(|i| {
            let p = at_window(i);
            from_centre(p) <= outer || printed_at(printed, width, height, p.map(|v| v as f64))
        })
        .collect();
    let blend = disc(blend_px);
    let spread = |grid: &[bool], all: bool| -> Vec<bool> {
        (0..side * side)
            .map(|i| {
                let (x, y) = ((i % side) as isize, (i / side) as isize);
                let at = |&(dx, dy): &(isize, isize)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= 0 && ny >= 0 && nx < side as isize && ny < side as isize && grid[ny as usize * side + nx as usize]
                };
                if all { blend.iter().all(at) } else { blend.iter().any(at) }
            })
            .collect()
    };
    let closed = spread(&spread(&solid, false), true);
    let pixels = (0..side * side)
        .filter(|&i| {
            let p = at_window(i);
            let near = from_centre(p) <= outer + 2.0 * blend_px;
            let added = solid[i] || (closed[i] && near);
            added && !printed_at(printed, width, height, p.map(|v| v as f64))
        })
        .map(at_window)
        .collect();
    Some(Hanging { kind: Hang::Tab, attach, centre, hole_px, wall_px, moved: false, pixels, layers: 0 })
}

/// Builds a cutout's loop, its pixels marked [`Part::Loop`] in `parts`, in
/// the plan, of `filament` from the base up. Where it is clear of the piece
/// it stands `min_layers` tall, or as tall as the tallest column of the
/// piece beside it if that is taller. From each column of the piece it
/// touches it climbs to that height no faster than a following border does
/// along its length ([`BORDER_SLOPE_LAYERS`]), the ends of the climb
/// rounded, so that it meets the piece without a step. The plan grows
/// taller if the loop stands above every column. Returns the loop's height
/// where it is clear, in layers.
pub fn build_loop(plan: &mut Plan, parts: &[Part], filament: u8, min_layers: usize) -> usize {
    let (width, height, depth) = (plan.width, plan.height, plan.depth);
    let column = |p: usize| plan.stacks[p * depth..(p + 1) * depth].iter().take_while(|&&f| f != EMPTY).count();
    let ring: Vec<bool> = parts.iter().map(|&p| p == Part::Loop).collect();
    // The piece's pixels beside the loop: where the two join.
    let joins: Vec<bool> = (0..parts.len())
        .map(|p| !ring[p] && parts[p] != Part::Discarded && neighbours_within(p, &ring, width, height).next().is_some())
        .collect();
    let top = (0..parts.len()).filter(|&p| joins[p]).map(column).max().unwrap_or(0).max(min_layers);
    let piece: Vec<f32> = (0..parts.len()).map(|p| if joins[p] { column(p) as f32 } else { 0.0 }).collect();
    let inside: Vec<bool> = ring.iter().zip(&joins).map(|(&r, &j)| r || j).collect();
    // The highest surface no higher than the loop's top that climbs from
    // every column it joins no faster than the limit; the piece stays as
    // it is.
    let climb = |values: &[f32]| {
        let mut out = slope_limited(values, &inside, width, height, false);
        for p in (0..out.len()).filter(|&p| joins[p]) {
            out[p] = piece[p];
        }
        out
    };
    let start: Vec<f32> = (0..parts.len()).map(|p| if ring[p] { top as f32 } else { piece[p] }).collect();
    let mut aim = climb(&start);
    for _ in 0..BORDER_ROUNDING_PASSES {
        let before = aim.clone();
        for p in (0..aim.len()).filter(|&p| ring[p]) {
            let (sum, count) = neighbours_within(p, &inside, width, height).fold((before[p], 1.0), |(s, c), n| (s + before[n], c + 1.0));
            aim[p] = sum / count;
        }
    }
    let aim = climb(&aim);
    let heights: Vec<usize> = aim.iter().map(|&h| h.round().max(0.0) as usize).collect();
    let needed = (0..parts.len()).filter(|&p| ring[p]).map(|p| heights[p]).max().unwrap_or(0);
    if needed > plan.depth {
        grow(plan, needed);
    }
    let depth = plan.depth;
    for p in (0..parts.len()).filter(|&p| ring[p]) {
        let column = &mut plan.stacks[p * depth..(p + 1) * depth];
        column[..heights[p]].fill(filament);
        column[heights[p]..].fill(EMPTY);
    }
    top
}

/// Builds a tab, its pixels marked [`Part::Loop`] in `parts`, as part of
/// the border it swells from, of `filament` (the border's) from the base
/// up. Its top is plain, one height all across: half way between the
/// lowest and highest border columns it touches, which beside a level
/// border, or any border on a level piece, is the border's own height; or
/// `min_layers` if the user asked for a tab at least that tall. The border
/// then climbs or falls to it on either side no faster than a following
/// border does along its length ([`BORDER_SLOPE_LAYERS`]); where it already
/// stands at the tab's height it is left alone. The subject is left as it
/// was, and nothing of the tab's height comes from the subject's surface or
/// the depth map. The plan grows taller if the tab stands above every
/// column. Returns the tab's height, in layers.
pub fn build_tab(plan: &mut Plan, parts: &[Part], filament: u8, min_layers: usize) -> usize {
    let (width, height, depth) = (plan.width, plan.height, plan.depth);
    let column = |p: usize| plan.stacks[p * depth..(p + 1) * depth].iter().take_while(|&&f| f != EMPTY).count();
    let tab: Vec<bool> = parts.iter().map(|&p| p == Part::Loop).collect();
    let beside: Vec<usize> = (0..parts.len())
        .filter(|&p| parts[p] == Part::Border && neighbours_within(p, &tab, width, height).next().is_some())
        .map(column)
        .collect();
    // Half way between the lowest and highest of the border it touches, so
    // that where the subject steps under the join the border rises on one
    // side and falls on the other, each by half the step.
    let (low, high) = (beside.iter().copied().min().unwrap_or(0), beside.iter().copied().max().unwrap_or(0));
    let middle = (low + high).div_ceil(2);
    let top = middle.max(min_layers);
    // Within how far of the tab's top the border must stand to meet it
    // gently: cones falling and rising from the top across the border, no
    // steeper than the limit.
    let inside: Vec<bool> = (0..parts.len()).map(|p| tab[p] || parts[p] == Part::Border).collect();
    let cone = |far: f32, above: bool| {
        let start: Vec<f32> = (0..parts.len()).map(|p| if tab[p] { top as f32 } else { far }).collect();
        slope_limited(&start, &inside, width, height, above)
    };
    let (lowest, highest) = (cone(0.0, true), cone((2 * plan.depth.max(top)) as f32, false));
    let shaped: Vec<usize> = (0..parts.len())
        .map(|p| match parts[p] {
            Part::Loop => top,
            Part::Border => {
                let (low, high) = (lowest[p].round().max(0.0) as usize, highest[p].round().max(0.0) as usize);
                column(p).clamp(low, high.max(low))
            }
            _ => column(p),
        })
        .collect();
    let raised = shaped;
    let needed = top.max(raised.iter().copied().max().unwrap_or(0));
    if needed > plan.depth {
        grow(plan, needed);
    }
    let depth = plan.depth;
    for p in (0..parts.len()).filter(|&p| tab[p] || parts[p] == Part::Border) {
        let column = &mut plan.stacks[p * depth..(p + 1) * depth];
        column[..raised[p]].fill(filament);
        column[raised[p]..].fill(EMPTY);
    }
    top
}

impl Hanging {
    /// Moves the corners along the hole's edge, a tab's hole, or the loop's
    /// opening and its ring's outer edge, onto their circles, within
    /// [`MAX_CORNER_SHIFT`], so that they print round rather than as the
    /// smoothed outline of a disc of pixels. Corners where more than two
    /// lines of the outline meet stay where they are, as the smoothing
    /// leaves them.
    pub fn round_outline(&self, outline: &mut CornerShift, parts: &[Part]) {
        let (width, height) = (outline.width, outline.height);
        let kind = |x: usize, y: usize| match parts[y * width + x] {
            Part::Loop => Part::Border,
            part => part,
        };
        // The centre on the grid of corners, where a pixel's centre lies
        // half way between two corners.
        let [cx, cy] = [self.centre[0] + 0.5, self.centre[1] + 0.5];
        let mut circles = vec![self.hole_px / 2.0];
        // A ring's outer edge. A tab's crown is left to the outline's own
        // smoothing: moved onto its circle, its last corner stood a step
        // off the fillet beside it.
        if self.kind == Hang::Loop {
            circles.push(self.hole_px / 2.0 + self.wall_px);
        }
        for y in 1..height {
            for x in 1..width {
                let [tl, tr, bl, br] = [kind(x - 1, y - 1), kind(x, y - 1), kind(x - 1, y), kind(x, y)];
                let lines = [tl != tr, bl != br, tl != bl, tr != br].iter().filter(|&&l| l).count();
                let around = [tl, tr, bl, br];
                let cut_edge = around.contains(&Part::Discarded) && around.iter().any(|&p| p != Part::Discarded);
                if lines != 2 || !cut_edge {
                    continue;
                }
                let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                let d = dx.hypot(dy);
                // The circle this corner lies on, if any: one that passes
                // between the centres of the pixels round it.
                let centres = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(ox, oy)| (dx + ox).hypot(dy + oy));
                let on = circles.iter().copied().find(|&r| centres.iter().any(|&c| c <= r) && centres.iter().any(|&c| c > r));
                if let Some(r) = on
                    && d > 0.0
                {
                    let shift = [dx * (r / d - 1.0), dy * (r / d - 1.0)];
                    outline.shift[y * (width + 1) + x] = shift.map(|s| s.clamp(-MAX_CORNER_SHIFT, MAX_CORNER_SHIFT));
                }
            }
        }
    }
}

/// Each entry of a `border` that points at a pixel no longer `kept` (one a
/// hole has taken) pointed at the nearest kept pixel instead, so that the
/// border there takes its height from the subject beside the hole.
pub fn repoint(border: &mut [Option<usize>], kept: &[bool], width: usize, height: usize) {
    let edge: Vec<usize> = (0..kept.len())
        .filter(|&p| kept[p] && crate::plan::neighbours(p, width, height).any(|n| !kept[n]))
        .collect();
    let at = |p: usize| [(p % width) as f64, (p / width) as f64];
    for (p, nearest) in border.iter_mut().enumerate() {
        if let Some(n) = *nearest
            && !kept[n]
        {
            *nearest = edge.iter().copied().min_by(|&a, &b| distance(at(a), at(p)).total_cmp(&distance(at(b), at(p))));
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
    fn brush_strokes_paint_the_subject_in_and_out_in_the_order_made() {
        // A picture twice as wide as high, its left half the subject.
        let mut painted = mask(40, 20, |x, _| x < 20);
        let stroke = |points: &[[f32; 2]], keep| Stroke { points: points.to_vec(), radius: 0.1, keep };
        // A stroke along the middle, four pixels to either side (a tenth
        // of the longer side), paints the right half in under it; a dab
        // then takes a round bite out of the left, over the stroke.
        painted.paint(&[stroke(&[[0.25, 0.5], [0.75, 0.5]], true), stroke(&[[0.25, 0.5]], false)]);
        let at = |x: usize, y: usize| painted.coverage[y * 40 + x];
        assert_eq!((at(25, 10), at(25, 7), at(25, 13)), (1.0, 1.0, 1.0));
        assert_eq!((at(25, 4), at(25, 15), at(36, 10)), (0.0, 0.0, 0.0), "outside the brush");
        assert_eq!((at(32, 10), at(35, 10), at(33, 13)), (1.0, 0.0, 0.0), "a round end");
        assert_eq!((at(10, 10), at(10, 7), at(7, 10), at(12, 11)), (0.0, 0.0, 0.0, 0.0), "the bite");
        assert_eq!((at(10, 3), at(3, 10), at(14, 10)), (1.0, 1.0, 1.0), "the left half round the bite");
        // The rim is soft over a pixel, in steps an 8-bit file holds.
        let mut dab = mask(40, 20, |_, _| false);
        dab.paint(&[Stroke { points: vec![[0.5, 0.5]], radius: 0.08, keep: true }]);
        let rim: Vec<f32> = dab.coverage.iter().copied().filter(|&c| c > 0.0 && c < 1.0).collect();
        assert!(!rim.is_empty() && rim.iter().all(|c| ((c * 255.0).round() / 255.0 - c).abs() < 1e-6), "{rim:?}");
        let area: f32 = dab.coverage.iter().sum();
        assert!((area - std::f32::consts::PI * 3.2 * 3.2).abs() < 1.5, "{area}");

        // On a mask of the right half of the picture only, the same strokes
        // land where they do on the whole.
        let mut part = mask(20, 20, |_, _| false);
        part.paint_within(&[stroke(&[[0.25, 0.5], [0.75, 0.5]], true)], [0.5, 0.0, 1.0, 1.0]);
        let mut whole = mask(40, 20, |_, _| false);
        whole.paint(&[stroke(&[[0.25, 0.5], [0.75, 0.5]], true)]);
        for y in 0..20 {
            assert_eq!(part.coverage[y * 20..(y + 1) * 20], whole.coverage[y * 40 + 20..(y + 1) * 40]);
        }
        // A stroke with no points paints nothing.
        let before = whole.clone();
        whole.paint(&[stroke(&[], false)]);
        assert!(whole == before);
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
        build_border(&mut plan, &ring, 1, &FOLLOWING);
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

    const FOLLOWING: BorderShape = BorderShape { height: BorderHeight::Follow, rise: 1.0, floor: 0 };

    /// An 80 x 10 subject in a 100 x 30 picture, each column `tall(x)`
    /// layers of filament 3, with a border three pixels wide, built as
    /// `shape` asks.
    fn bordered(tall: impl Fn(usize) -> usize, depth: usize, shape: &BorderShape) -> (Plan, Vec<Option<usize>>) {
        let (width, height) = (100, 30);
        let kept: Vec<bool> = (0..width * height).map(|i| (10..90).contains(&(i % width)) && (10..20).contains(&(i / width))).collect();
        let ring = border(&kept, width, height, 3.0);
        let mut plan = Plan { width, height, depth, stacks: vec![EMPTY; width * height * depth], target: vec![[0.0; 3]; width * height] };
        for p in (0..width * height).filter(|&p| kept[p]) {
            plan.stacks[p * depth..p * depth + tall(p % width)].fill(3);
        }
        build_border(&mut plan, &ring, 1, shape);
        (plan, ring)
    }

    fn column_height(plan: &Plan, p: usize) -> usize {
        plan.stacks[p * plan.depth..(p + 1) * plan.depth].iter().take_while(|&&f| f != EMPTY).count()
    }

    #[test]
    fn a_following_border_ramps_gently_across_a_cliff_at_the_outline() {
        // The subject's left half stands 5 layers and its right half 45:
        // a cliff of 40 layers meets the outline at the top and bottom.
        let (plan, ring) = bordered(|x| if x < 50 { 5 } else { 45 }, 50, &FOLLOWING);
        let (width, height) = (plan.width, plan.height);
        let mut steepest = 0;
        for p in (0..width * height).filter(|&p| ring[p].is_some()) {
            let (x, y) = (p % width, p / width);
            for (nx, ny) in [(x + 1, y), (x, y + 1), (x + 1, y + 1), (x.wrapping_sub(1), y + 1)] {
                if nx < width && ny < height && ring[ny * width + nx].is_some() {
                    steepest = steepest.max(column_height(&plan, p).abs_diff(column_height(&plan, ny * width + nx)));
                }
            }
        }
        assert!(steepest <= 2, "a step of {steepest} layers");
        // Far from the cliff the border stands as the subject beside it.
        assert_eq!(column_height(&plan, 15 * width + 8), 5);
        assert_eq!(column_height(&plan, 15 * width + 91), 45);
        // Along the top it climbs through the heights between, above the
        // subject on the low side and below it on the high side.
        let top: Vec<usize> = (10..90).map(|x| column_height(&plan, 8 * width + x)).collect();
        assert!(top.windows(2).all(|w| w[1] >= w[0]), "{top:?}");
        assert!(top[39] > 5 && top[40] < 45, "{top:?}");
    }

    #[test]
    fn beside_a_subject_of_one_height_the_border_is_that_height() {
        for rise in [0.0, 0.5, 1.0, 1.5] {
            let shape = BorderShape { rise, floor: 5, ..FOLLOWING };
            let (plan, ring) = bordered(|_| 5, 5, &shape);
            assert!((0..ring.len()).filter(|&p| ring[p].is_some()).all(|p| column_height(&plan, p) == 5));
        }
        let (plan, ring) = bordered(|_| 17, 20, &FOLLOWING);
        assert!((0..ring.len()).filter(|&p| ring[p].is_some()).all(|p| column_height(&plan, p) == 17));
        assert_eq!(plan.depth, 20);
    }

    #[test]
    fn a_borders_rise_is_a_share_of_the_subjects_and_level_is_one_height() {
        // Color layers of 5 under a rise of 0 on the left and 20 on the right.
        let tall = |x: usize| if x < 50 { 5 } else { 25 };
        let border_at = |plan: &Plan, x: usize| column_height(plan, 15 * plan.width + x);
        let half = BorderShape { rise: 0.5, floor: 5, ..FOLLOWING };
        let (plan, _) = bordered(tall, 30, &half);
        assert_eq!((border_at(&plan, 8), border_at(&plan, 91)), (5, 15));
        let none = BorderShape { rise: 0.0, ..half };
        let (plan, ring) = bordered(tall, 30, &none);
        assert!((0..ring.len()).filter(|&p| ring[p].is_some()).all(|p| column_height(&plan, p) == 5));

        let level = BorderShape { height: BorderHeight::Level, rise: 1.0, floor: 5 };
        let (plan, ring) = bordered(tall, 30, &level);
        assert!((0..ring.len()).filter(|&p| ring[p].is_some()).all(|p| column_height(&plan, p) == 25));
        // Standing proud of the subject, as a lip, the plan grows to hold it.
        let lip = BorderShape { rise: 1.5, ..level };
        let (plan, ring) = bordered(tall, 25, &lip);
        assert_eq!(plan.depth, 35);
        assert!((0..ring.len()).filter(|&p| ring[p].is_some()).all(|p| column_height(&plan, p) == 35));
        assert_eq!(column_height(&plan, 15 * plan.width + 60), 25, "the subject is kept");
    }

    fn shape(width: usize, height: usize, keep: impl Fn(usize, usize) -> bool) -> Vec<bool> {
        (0..width * height).map(|p| keep(p % width, p / width)).collect()
    }

    #[test]
    fn a_hole_keeps_its_wall_and_goes_where_there_is_room() {
        // An arch: a bar three pixels deep over two legs 14 wide. Straight
        // above the centre there is only the bar, too thin for a hole 4
        // across with walls of 2, so the hole goes to the nearest place with
        // room, at the top of a leg.
        let (width, height) = (60, 40);
        let arch = shape(width, height, |x, y| (10..50).contains(&x) && (5..35).contains(&y) && (y < 8 || !(24..36).contains(&x)));
        let hole = place_hole(&arch, &arch, width, height, None, 4.0, 2.0).unwrap();
        assert_eq!(hole.attach, [30.0, 5.0]);
        assert!(hole.moved && hole.wall_px >= 2.0, "{hole:?}");
        let [x, y] = hole.centre;
        assert!((x < 24.0 || x >= 36.0) && y < 14.0, "{:?}", hole.centre);
        for &[px, py] in &hole.pixels {
            assert!(arch[py as usize * width + px as usize]);
        }
        // On a plain block it goes straight down from the top, as near the
        // outline as the wall allows: the outline half a pixel above row 5,
        // then 2 of wall and 2 of radius, rounded to the next pixel.
        let block = shape(width, height, |x, y| (10..50).contains(&x) && (5..35).contains(&y));
        let hole = place_hole(&block, &block, width, height, None, 4.0, 2.0).unwrap();
        assert!(!hole.moved && hole.centre == [30.0, 9.0] && (hole.wall_px - 2.5).abs() < 1e-9, "{hole:?}");
        assert_eq!(hole.pixels.len(), 13);
        // Asked for on the left side, it goes in from there.
        let left = place_hole(&block, &block, width, height, Some([2.0, 20.0]), 4.0, 2.0).unwrap();
        assert_eq!((left.attach, left.centre), ([10.0, 20.0], [14.0, 20.0]));
        // The print's edges are outline too.
        let edge = shape(width, height, |x, y| x < 40 && (5..35).contains(&y));
        let near = place_hole(&edge, &edge, width, height, Some([0.0, 20.0]), 4.0, 2.0).unwrap();
        assert_eq!(near.centre, [4.0, 20.0]);
        // A bar too thin anywhere is refused, with the room it has.
        let bar = shape(width, height, |x, y| (10..50).contains(&x) && (5..10).contains(&y));
        assert_eq!(place_hole(&bar, &bar, width, height, None, 4.0, 2.0), Err(2.5));
    }

    #[test]
    fn a_loop_overlaps_the_piece_and_climbs_from_it_gently() {
        // A block 40 x 10 whose columns climb from 5 layers on the left to
        // 25 on the right, two layers every four pixels, then stand.
        let (width, height) = (60, 40);
        let block = shape(width, height, |x, y| (10..50).contains(&x) && (20..30).contains(&y));
        let ring = place_loop(&block, &block, width, height, None, 4.0, 4.0).unwrap();
        // Above the centre, the opening clear of the piece by half the
        // ring's width: its centre 2 + 2 from the outline, half a pixel above row 20.
        assert_eq!((ring.attach, ring.centre), ([30.0, 20.0], [30.0, 15.0]));
        let mut parts: Vec<Part> = block.iter().map(|&k| if k { Part::Kept } else { Part::Discarded }).collect();
        for &[x, y] in &ring.pixels {
            assert!(!block[y as usize * width + x as usize]);
            parts[y as usize * width + x as usize] = Part::Loop;
        }
        assert_eq!(pieces(&parts, width, height), 1);
        let depth = 30;
        let mut plan = Plan { width, height, depth, stacks: vec![EMPTY; width * height * depth], target: vec![[0.0; 3]; width * height] };
        for p in (0..width * height).filter(|&p| block[p]) {
            let tall = 5 + 2 * ((p % width).saturating_sub(10) / 4).min(10);
            plan.stacks[p * depth..p * depth + tall].fill(3);
        }
        let joined = (0..width * height).filter(|&p| block[p] && neighbours_within(p, &ring_of(&parts), width, height).next().is_some());
        let tallest = joined.map(|p| column_height(&plan, p)).max().unwrap();
        // Standing as tall as the tallest column it joins, being more than the least asked.
        assert_eq!(build_loop(&mut plan, &parts, 1, 8), tallest);
        let in_loop: Vec<usize> = (0..parts.len()).filter(|&p| parts[p] == Part::Loop).collect();
        assert_eq!(in_loop.iter().map(|&p| column_height(&plan, p)).max(), Some(tallest));
        assert!(in_loop.iter().all(|&p| plan.stacks[p * depth] == 1));
        for &p in &in_loop {
            for n in neighbours_within(p, &parts.iter().map(|&q| q != Part::Discarded).collect::<Vec<_>>(), width, height) {
                assert!(column_height(&plan, p).abs_diff(column_height(&plan, n)) <= 2, "{p} {n}");
            }
        }
        // Over a lower piece it stands at the least asked, and grows the plan to hold it.
        let mut low = Plan { width, height, depth: 5, stacks: vec![EMPTY; width * height * 5], target: vec![[0.0; 3]; width * height] };
        for p in (0..width * height).filter(|&p| block[p]) {
            low.stacks[p * 5..p * 5 + 5].fill(3);
        }
        assert_eq!(build_loop(&mut low, &parts, 1, 13), 13);
        assert_eq!(low.depth, 13);
        let far = 9 * width + 30;
        assert_eq!((parts[far], column_height(&low, far)), (Part::Loop, 13));
    }

    fn ring_of(parts: &[Part]) -> Vec<bool> {
        parts.iter().map(|&p| p == Part::Loop).collect()
    }

    #[test]
    fn a_border_beside_a_hole_follows_the_subject_beside_the_hole() {
        let (width, height) = (20, 10);
        let kept = shape(width, height, |x, y| (5..15).contains(&x) && (2..8).contains(&y));
        let mut ring = border(&kept, width, height, 2.0);
        // A hole takes the top middle of the subject.
        let cut = shape(width, height, |x, y| kept[y * width + x] && !((8..12).contains(&x) && y < 4));
        repoint(&mut ring, &cut, width, height);
        for (p, nearest) in ring.iter().enumerate() {
            if let Some(n) = nearest {
                assert!(cut[*n], "pixel {p} points at {n}");
            }
        }
        assert_eq!(ring[width + 9], Some(2 * width + 7), "to the subject beside the hole");
    }

    #[test]
    fn what_is_cut_away_takes_the_subjects_mean_color_and_continues_its_depth() {
        // Two kept pixels, then six cut away. Their color is the subject's
        // mean; their depth continues the subject's edge for four pixels,
        // and is its mean beyond.
        let mut pixels = vec![[0.9; 3]; 8];
        (pixels[0], pixels[1]) = ([0.2; 3], [0.4; 3]);
        let image = LinearImage { width: 8, height: 1, pixels };
        let kept = [true, true, false, false, false, false, false, false];
        let filled = fill_outside(&image, &kept);
        assert_eq!(filled.pixels[..2], [[0.2; 3], [0.4; 3]]);
        assert!(filled.pixels[2..].iter().flatten().all(|&v| (v - 0.3).abs() < 1e-6));
        let depth = DepthMap::new(8, 1, vec![1.0, 3.0, 9.0, 9.0, 9.0, 9.0, 9.0, 9.0]).unwrap();
        assert_eq!(fill_depth_outside(&depth, &kept).nearness, [1.0, 3.0, 3.0, 3.0, 3.0, 3.0, 2.0, 2.0]);

        let mut plan = Plan { width: 2, height: 1, depth: 2, stacks: vec![0, 1, 2, 3], target: vec![[0.0; 3]; 2] };
        empty_outside(&mut plan, &[true, false]);
        assert_eq!(plan.stacks, [0, 1, EMPTY, EMPTY]);
    }

    #[test]
    fn the_subjects_outermost_pixels_take_the_depth_just_inside_them() {
        // A subject 12 x 8 in a field 20 x 16, near (1.0) except where the
        // depth model's edge falls short: along a stretch of its top edge
        // the outermost two rows carry the background's depth (0.0).
        let (width, height) = (20, 16);
        let kept: Vec<bool> = (0..width * height).map(|p| (4..16).contains(&(p % width)) && (4..12).contains(&(p / width))).collect();
        let nearness = (0..width * height)
            .map(|p| {
                let (x, y) = (p % width, p / width);
                if kept[p] && !((6..12).contains(&x) && y < 6) { 1.0 } else { 0.0 }
            })
            .collect();
        let filled = fill_depth_outside(&DepthMap::new(width, height, nearness).unwrap(), &kept);
        // The notch is gone: the rim and what continues it outside stand as
        // the subject does.
        for (p, &v) in filled.nearness.iter().enumerate() {
            let (x, y) = (p % width, p / width);
            if (3..17).contains(&x) && (1..15).contains(&y) {
                assert_eq!(v, 1.0, "at {x}, {y}");
            }
        }
        // A subject too thin to have an inside keeps its own depth.
        let thin: Vec<bool> = (0..width).map(|x| (5..15).contains(&x)).collect();
        let line = DepthMap::new(width, 1, (0..width).map(|x| x as f32).collect()).unwrap();
        assert_eq!(fill_depth_outside(&line, &thin).nearness[5..15], line.nearness[5..15]);
    }
}
