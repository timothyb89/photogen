//! Objects on levels: a print in which chosen objects, or parts of one,
//! each stand on a flat sheet of base at a height of their own, as layers
//! of cut paper do in a diorama, with the depth map's texture, if any, over
//! each sheet.
//!
//! Each object comes as a mask, in order, like sheets laid down one after
//! another: where two overlap, the later one lies on top. What no mask
//! covers is the ground. The colors are planned as for a level print and
//! ride on top of the raised base, so levels change no color.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use crate::color::{Lab, delta_e};
use crate::cutout::{self, SubjectMask, disc, morph};
use crate::plan::label_regions;
use crate::texture::{self, CLIFF_STRAIGHTENING_PASSES, DepthMap, EDGE_WEIGHT, Shaping, blur};

/// How far one chosen object stands above the ground.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Level {
    /// Height in mm of the object's sheet above the ground, rounded to
    /// whole layers.
    pub height_mm: f64,
    /// What the object is called where the levels are listed, such as
    /// "frog"; it changes nothing in the print.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Filaments of the object's own to plan its colors with, in place of
    /// the print's. The printer need not hold them beside the print's:
    /// where the object stands clear of everything below it, the print
    /// pauses under it for them to be put in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filaments: Option<OwnSet>,
}

impl Level {
    /// A level `height_mm` above the ground, with no name, planned with
    /// the print's filaments.
    pub fn at(height_mm: f64) -> Self {
        Self { height_mm, name: String::new(), filaments: None }
    }

    /// A level `height_mm` above the ground called `name`, planned with
    /// the print's filaments.
    pub fn named(height_mm: f64, name: impl Into<String>) -> Self {
        Self { height_mm, name: name.into(), filaments: None }
    }
}

/// The filaments one level's colors are planned with, as positions among
/// the filaments the planning job is given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnSet {
    /// The set, at most as many as the printer holds.
    pub filaments: Vec<usize>,
    /// Which of them makes the slab the level's colors lie on. Where it is
    /// not the print's base, the slab is as thick as the printer can make
    /// it under the level, and what shows through it is planned for.
    pub base: usize,
    /// Those of them never to be a stack's top layer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cover: Vec<usize>,
}

/// How many printed layers hold color on a print whose levels rise these
/// many layers (the ground's 0 among them) under stacks of `color_layers`.
/// Each level's colors lie in the printed layers just above its rise, so
/// levels within a stack of each other share printed layers, and levels
/// further apart each take printed layers of their own, which the layers
/// between them, holding the base alone, do not. Tool changes are made in
/// the layers that hold color, so this over `color_layers` is about how many
/// times the tool changes of a print without levels the levels cost, before
/// any texture spreads the colors further.
pub fn layers_with_color(rises: &[usize], color_layers: usize) -> usize {
    let mut rises = rises.to_vec();
    rises.sort_unstable();
    let (mut layers, mut covered) = (0, 0);
    for rise in rises {
        let top = rise + color_layers;
        layers += top.saturating_sub(rise.max(covered));
        covered = covered.max(top);
    }
    layers
}

/// In a map of levels, the pixels in no object.
pub const GROUND: u8 = 0;

/// In a map of levels, the pixels a cutout cuts away, which stand on no
/// level.
pub const OUTSIDE: u8 = u8::MAX;

/// The most objects a print can be given levels for: every other value of
/// a pixel's level is taken by the ground and by [`OUTSIDE`].
pub const MAX_LEVELS: usize = OUTSIDE as usize - 1;

/// How far, in pixels, either side of a line between two levels that line
/// may move to lie on the picture's own edge: as far as a mask's edge, or a
/// depth model's, is found to lie off the picture's
/// ([`cutout::DEPTH_RIM_PX`]). A strip of one object's color carried up or
/// down a cliff is what this saves.
pub const EDGE_PX: usize = cutout::DEPTH_RIM_PX;

/// Parts of a level narrower than this, in mm, join the levels round them:
/// three lines of a 0.4 mm nozzle, the narrowest part a cutout keeps by
/// default. A ridge or trench narrower prints as a sliver in each of its
/// layers.
pub const MIN_WIDTH_MM: f64 = 1.2;

/// What keeps each level printable, in pixels of the print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelRules {
    /// Parts of a level narrower than this join the levels around them: a
    /// ridge or trench this thin prints as a sliver in every layer.
    pub min_width_px: f64,
    /// Pieces of a level smaller than this join the level around them, and
    /// holes in one are filled, as a cutout's specks and pinholes are.
    pub speck_px: usize,
}

/// Which level every pixel of a print stands on, from the objects' masks
/// already at the print's size: [`GROUND`], or 1 for the first object, 2
/// for the second and so on, a later object lying over an earlier one.
///
/// Each mask is smoothed by a pixel and cut at one half, as a cutout's is.
/// Parts of a level narrower than the rules allow, and pieces and holes
/// smaller, join the levels around them. With a `guide`, the picture's
/// color at every pixel, each line between levels then moves, by up to
/// [`EDGE_PX`] either way, onto the strongest edge in the picture, as a
/// cliff of [`texture::Steep::Edge`] does. Pixels outside `within` (what a
/// cutout cuts away) are [`OUTSIDE`] and take no part.
pub fn assign(
    masks: &[SubjectMask],
    width: usize,
    height: usize,
    within: Option<&[bool]>,
    guide: Option<&[Lab]>,
    rules: &LevelRules,
) -> Vec<u8> {
    assert!(masks.len() <= MAX_LEVELS, "at most {MAX_LEVELS} levels");
    let mut labels = vec![GROUND; width * height];
    for (i, mask) in masks.iter().enumerate() {
        assert_eq!((mask.width, mask.height), (width, height), "a mask at the print's size");
        let smooth = blur(&mask.coverage, width, height, cutout::BLUR_PX);
        for (label, _) in labels.iter_mut().zip(&smooth).filter(|(_, c)| **c >= 0.5) {
            *label = i as u8 + 1;
        }
    }
    if let Some(within) = within {
        for (label, _) in labels.iter_mut().zip(within).filter(|(_, w)| !**w) {
            *label = OUTSIDE;
        }
    }
    tidy(&mut labels, width, height, rules);
    if let Some(guide) = guide {
        settle(&mut labels, width, height, guide);
        tidy(&mut labels, width, height, rules);
    }
    labels
}

/// The 8-connected neighbours of pixel `i`, with the distance to each.
fn around(i: usize, width: usize, height: usize) -> impl Iterator<Item = (usize, f32)> {
    let (x, y) = ((i % width) as isize, (i / width) as isize);
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)].into_iter().filter_map(move |(dx, dy)| {
        let (nx, ny) = (x + dx, y + dy);
        let inside = nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height;
        inside.then(|| (ny as usize * width + nx as usize, if dx != 0 && dy != 0 { std::f32::consts::SQRT_2 } else { 1.0 }))
    })
}

/// Rounds of tidying at most: each can leave a speck where a sliver it
/// removed met another, which the next takes.
const TIDY_ROUNDS: usize = 3;

/// Gives the pixels of every part of a level narrower than the rules allow,
/// and of every piece of one smaller, the level of the nearest pixel that
/// stays.
fn tidy(labels: &mut [u8], width: usize, height: usize, rules: &LevelRules) {
    let disc = disc(rules.min_width_px / 2.0);
    for _ in 0..TIDY_ROUNDS {
        let mut loose = vec![false; labels.len()];
        if disc.len() > 1 {
            let mut present: Vec<u8> = labels.iter().copied().filter(|&l| l != OUTSIDE).collect();
            present.sort_unstable();
            present.dedup();
            for level in present {
                let on: Vec<bool> = labels.iter().map(|&l| l == level).collect();
                // Opening by a disc as wide as the narrowest part allowed:
                // whatever the disc cannot pass through is too thin.
                let opened = morph(&morph(&on, width, height, &disc, true), width, height, &disc, false);
                for p in (0..on.len()).filter(|&p| on[p] && !opened[p]) {
                    loose[p] = true;
                }
            }
        }
        let (regions, sizes) = label_regions(labels, width, height);
        for p in (0..labels.len()).filter(|&p| labels[p] != OUTSIDE) {
            loose[p] |= sizes[regions[p] as usize] < rules.speck_px;
        }
        if !loose.contains(&true) {
            return;
        }
        let before = labels.to_vec();
        fill(labels, &loose, width, height, None);
        if labels == before.as_slice() {
            return;
        }
    }
}

/// Gives every `loose` pixel the level of the nearest pixel that is not,
/// distance measured across loose pixels, diagonals counting 1.4. With a
/// `guide`, crossing a difference in the picture's color costs distance
/// too, so that the line where two levels' claims meet follows the
/// strongest edge in the picture. Pixels [`OUTSIDE`] claim nothing.
fn fill(labels: &mut [u8], loose: &[bool], width: usize, height: usize, guide: Option<&[Lab]>) {
    let mut distance = vec![f32::INFINITY; labels.len()];
    let mut queue = BinaryHeap::new();
    for i in (0..labels.len()).filter(|&i| !loose[i] && labels[i] != OUTSIDE) {
        if around(i, width, height).any(|(n, _)| loose[n]) {
            distance[i] = 0.0;
            queue.push(Reverse((0u32, i)));
        }
    }
    while let Some(Reverse((bits, i))) = queue.pop() {
        let d = f32::from_bits(bits);
        if d > distance[i] {
            continue;
        }
        for (n, length) in around(i, width, height).filter(|&(n, _)| loose[n]) {
            let edge = guide.map_or(0.0, |colors| EDGE_WEIGHT * delta_e(colors[i], colors[n]));
            let through = d + length + edge;
            if through < distance[n] {
                distance[n] = through;
                labels[n] = labels[i];
                // Distances are never negative, so their bits sort as they do.
                queue.push(Reverse((through.to_bits(), n)));
            }
        }
    }
}

/// Moves each line between two levels onto the strongest edge in the
/// picture within [`EDGE_PX`] of it, then straightens it a little, so that
/// the grain of the picture does not make it ragged.
fn settle(labels: &mut [u8], width: usize, height: usize, guide: &[Lab]) {
    let differs = |a: u8, b: u8| a != b && a != OUTSIDE && b != OUTSIDE;
    let line: Vec<bool> =
        (0..labels.len()).map(|p| around(p, width, height).any(|(n, _)| differs(labels[p], labels[n]))).collect();
    let reach = EDGE_PX as isize - 1;
    let square: Vec<(isize, isize)> = (-reach..=reach).flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy))).collect();
    let band: Vec<bool> =
        morph(&line, width, height, &square, false).iter().zip(labels.iter()).map(|(&b, &l)| b && l != OUTSIDE).collect();
    fill(labels, &band, width, height, Some(guide));
    for _ in 0..CLIFF_STRAIGHTENING_PASSES {
        let before = labels.to_vec();
        for p in (0..labels.len()).filter(|&p| band[p]) {
            // The level most of the pixels round it stand on; on a tie, its own.
            let mut counts: Vec<(u8, usize)> = Vec::new();
            for level in around(p, width, height).map(|(n, _)| before[n]).chain([before[p]]).filter(|&l| l != OUTSIDE) {
                match counts.iter_mut().find(|(l, _)| *l == level) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((level, 1)),
                }
            }
            let own = counts.iter().find(|(l, _)| *l == before[p]).map_or(0, |&(_, n)| n);
            if let Some(&(level, n)) = counts.iter().max_by_key(|&&(_, n)| n)
                && n > own
            {
                labels[p] = level;
            }
        }
    }
}

/// How many layers the base rises under each pixel: the layers of the
/// level it stands on (`layers`, the ground's first), and with a depth map
/// and texture in `shaping`, the texture over that level. Each level's
/// texture spans its own nearest and farthest points, as a cutout's subject
/// does, so every object has the asked texture height to itself: its edge
/// is continued past its outline, and its outermost [`cutout::DEPTH_RIM_PX`]
/// pixels take the depth just inside them, before the map is shaped.
/// Pixels [`OUTSIDE`] do not rise.
pub fn rise(
    labels: &[u8],
    layers: &[usize],
    width: usize,
    height: usize,
    map: Option<&DepthMap>,
    guide: Option<&[Lab]>,
    shaping: &Shaping,
) -> Vec<u8> {
    let top = shaping.top_layers();
    let mut rise = vec![0u8; labels.len()];
    for (level, &lift) in layers.iter().enumerate() {
        let on: Vec<bool> = labels.iter().map(|&l| usize::from(l) == level).collect();
        if !on.contains(&true) {
            continue;
        }
        let texture = match map {
            Some(map) if top > 0 => {
                let filled = cutout::fill_depth_outside(map, &on);
                let mut texture = texture::shape(&filled, guide, Some(&on), shaping);
                texture::level_within(&mut texture, Some(&on), width, height, top, shaping.min_island_px, true);
                texture
            }
            _ => vec![0; labels.len()],
        };
        for p in (0..labels.len()).filter(|&p| on[p]) {
            rise[p] = u8::try_from(lift + usize::from(texture[p])).expect("a column within a layer count's reach");
        }
    }
    rise
}

/// How much of every part of the picture one set of filaments prints, so
/// that sets can be ranked by the part they are for and no other: the set
/// of the object `of`, by its place among `objects`, or the print's own
/// when none.
///
/// `objects` are laid down in order, a later one lying over an earlier as
/// in [`assign`], and each says whether it is planned with filaments of its
/// own. An object's own set prints the object where no later one covers
/// it. The print's set prints the ground and every object without a set of
/// its own, where no object with one lies over them. `within`, the subject
/// of a print cut out to it, is all that is printed at all.
///
/// The mask is the size of the first of the object asked for, `within` and
/// the first object; the others are fitted to it. `None` when the whole
/// picture counts alike.
pub fn printed_by(objects: &[(&SubjectMask, bool)], of: Option<usize>, within: Option<&SubjectMask>) -> Option<SubjectMask> {
    if of.is_none() && within.is_none() && !objects.iter().any(|&(_, own)| own) {
        return None;
    }
    let lead = of.and_then(|i| objects.get(i)).map(|&(mask, _)| mask).or(within).or(objects.first().map(|&(mask, _)| mask))?;
    let (width, height) = (lead.width, lead.height);
    fn fit(mask: &SubjectMask, width: usize, height: usize) -> std::borrow::Cow<'_, SubjectMask> {
        match (mask.width, mask.height) == (width, height) {
            true => std::borrow::Cow::Borrowed(mask),
            false => std::borrow::Cow::Owned(mask.fitted(None, width, height)),
        }
    }
    let sized = |mask| fit(mask, width, height);
    let mut share = vec![if of.is_some() { 0.0 } else { 1.0 }; width * height];
    for (i, &(mask, own)) in objects.iter().enumerate() {
        // Nothing under the object asked for is its set's to print.
        if of.is_some_and(|of| i < of) {
            continue;
        }
        // What an object covers is printed with the set in question or is
        // lost to it, whatever lay there before.
        let gains = match of {
            Some(of) => i == of,
            None => !own,
        };
        for (share, &covered) in share.iter_mut().zip(&sized(mask).coverage) {
            *share = *share * (1.0 - covered) + if gains { covered } else { 0.0 };
        }
    }
    if let Some(within) = within {
        for (share, &kept) in share.iter_mut().zip(&sized(within).coverage) {
            *share *= kept;
        }
    }
    Some(SubjectMask { width, height, coverage: share.into_iter().map(|v| v.clamp(0.0, 1.0)).collect() })
}

/// The levels of a planned print: which each pixel stands on, and how many
/// layers each rises.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelMap {
    /// For every pixel, [`GROUND`], an object's level from 1, or
    /// [`OUTSIDE`].
    pub labels: Vec<u8>,
    /// Layers each level rises above the ground, the ground's (0) first.
    pub layers: Vec<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(width: usize, height: usize, on: impl Fn(usize, usize) -> bool) -> SubjectMask {
        SubjectMask::new(width, height, (0..width * height).map(|i| if on(i % width, i / width) { 1.0 } else { 0.0 }).collect()).unwrap()
    }

    const RULES: LevelRules = LevelRules { min_width_px: 3.0, speck_px: 6 };

    fn at(labels: &[u8], width: usize, x: usize, y: usize) -> u8 {
        labels[y * width + x]
    }

    #[test]
    fn a_later_object_lies_over_an_earlier_one() {
        let (width, height) = (40, 30);
        let left = mask(width, height, |x, y| (5..25).contains(&x) && (5..25).contains(&y));
        let right = mask(width, height, |x, y| (15..35).contains(&x) && (5..25).contains(&y));
        let labels = assign(&[left.clone(), right.clone()], width, height, None, None, &RULES);
        assert_eq!([at(&labels, width, 10, 15), at(&labels, width, 20, 15), at(&labels, width, 30, 15), at(&labels, width, 2, 2)], [1, 2, 2, GROUND]);
        // Laid down the other way round, the first lies on top.
        let labels = assign(&[right, left], width, height, None, None, &RULES);
        assert_eq!([at(&labels, width, 10, 15), at(&labels, width, 20, 15), at(&labels, width, 30, 15)], [2, 2, 1]);
        // A soft edge is cut at one half.
        let soft = SubjectMask::new(4, 1, vec![0.2, 0.45, 0.55, 0.9]).unwrap();
        let rules = LevelRules { min_width_px: 0.0, speck_px: 0 };
        assert_eq!(assign(&[soft], 4, 1, None, None, &rules)[3], 1);
    }

    /// A leaf with a frog sitting half on it, in a row of four parts:
    /// ground, leaf, leaf under frog, frog.
    #[test]
    fn a_set_is_judged_by_the_part_of_the_picture_it_prints() {
        let leaf = SubjectMask::new(4, 1, vec![0.0, 1.0, 1.0, 0.0]).unwrap();
        let frog = SubjectMask::new(4, 1, vec![0.0, 0.0, 1.0, 1.0]).unwrap();
        let share = |objects: &[(&SubjectMask, bool)], of, within| printed_by(objects, of, within).map(|m| m.coverage);
        // The leaf's own set prints the leaf where the frog does not sit,
        // the frog's the whole frog, whichever of them have sets of their own.
        for own in [false, true] {
            assert_eq!(share(&[(&leaf, true), (&frog, own)], Some(0), None), Some(vec![0.0, 1.0, 0.0, 0.0]));
            assert_eq!(share(&[(&leaf, own), (&frog, true)], Some(1), None), Some(vec![0.0, 0.0, 1.0, 1.0]));
        }
        // The print's set prints the ground and what has no set of its own:
        // the frog over a leaf with one, but not a leaf under a frog with one.
        assert_eq!(share(&[(&leaf, false), (&frog, false)], None, None), None);
        assert_eq!(share(&[(&leaf, true), (&frog, true)], None, None), Some(vec![1.0, 0.0, 0.0, 0.0]));
        assert_eq!(share(&[(&leaf, true), (&frog, false)], None, None), Some(vec![1.0, 0.0, 1.0, 1.0]));
        assert_eq!(share(&[(&leaf, false), (&frog, true)], None, None), Some(vec![1.0, 1.0, 0.0, 0.0]));
        // A print cut out prints its subject alone, and a soft edge counts
        // by its share.
        let subject = SubjectMask::new(4, 1, vec![0.5, 1.0, 1.0, 0.0]).unwrap();
        assert_eq!(share(&[], None, Some(&subject)), Some(subject.coverage.clone()));
        assert_eq!(share(&[(&frog, true)], None, Some(&subject)), Some(vec![0.5, 1.0, 0.0, 0.0]));
        assert_eq!(share(&[(&leaf, true), (&frog, true)], Some(1), Some(&subject)), Some(vec![0.0, 0.0, 1.0, 0.0]));
        // A mask of another size is fitted to the first.
        let coarse = SubjectMask::new(2, 1, vec![0.0, 1.0]).unwrap();
        assert_eq!(share(&[(&leaf, true), (&coarse, true)], Some(0), None), Some(vec![0.0, 1.0, 0.0, 0.0]));
        // An object that is not there has nothing printed with its set.
        assert_eq!(share(&[(&leaf, true)], Some(3), None), Some(vec![0.0; 4]));
    }

    #[test]
    fn slivers_specks_and_pinholes_join_the_levels_round_them() {
        let (width, height) = (40, 30);
        // A block with a 2 x 2 pinhole and a spur two pixels wide, a speck
        // apart from it, and a second block a pixel's gap of ground away.
        let first = mask(width, height, |x, y| {
            let block = (4..18).contains(&x) && (4..24).contains(&y) && !((10..12).contains(&x) && (10..12).contains(&y));
            let spur = (18..26).contains(&x) && (5..7).contains(&y);
            let speck = (30..32).contains(&x) && (2..4).contains(&y);
            block || spur || speck
        });
        let second = mask(width, height, |x, y| (19..36).contains(&x) && (10..24).contains(&y));
        let labels = assign(&[first, second], width, height, None, None, &RULES);
        assert_eq!(at(&labels, width, 10, 10), 1, "the pinhole is filled");
        assert_eq!(at(&labels, width, 22, 5), GROUND, "the spur is too thin");
        assert_eq!(at(&labels, width, 30, 2), GROUND, "the speck goes");
        // The gap between the blocks is a trench too thin to print: it
        // goes to the levels either side of it.
        assert!((10..23).all(|y| at(&labels, width, 18, y) != GROUND), "{:?}", (10..23).map(|y| at(&labels, width, 18, y)).collect::<Vec<_>>());
        assert_eq!((at(&labels, width, 8, 15), at(&labels, width, 30, 15)), (1, 2));
    }

    #[test]
    fn a_line_between_levels_moves_onto_the_pictures_edge() {
        // The picture changes from one thing to another after column 21,
        // with a grain a fifth as strong as the edge; the mask stops two
        // columns short of it.
        let (width, height) = (40, 12);
        let grain = |x: usize, y: usize| if (x + y).is_multiple_of(2) { 0.0 } else { 0.04 };
        let picture: Vec<Lab> = (0..width * height).map(|i| [if i % width < 22 { 0.3 } else { 0.7 } + grain(i % width, i / width), 0.0, 0.0]).collect();
        let object = mask(width, height, |x, _| x >= 20);
        let objects = [object];
        let without = assign(&objects, width, height, None, None, &RULES);
        let with = assign(&objects, width, height, None, Some(&picture), &RULES);
        for y in 0..height {
            let row = |labels: &[u8]| labels[y * width..(y + 1) * width].iter().position(|&l| l == 1);
            assert_eq!((row(&without), row(&with)), (Some(20), Some(22)), "row {y}");
        }
        // Edges further off than the strip it may move in are not reached.
        let far = mask(width, height, |x, _| x >= 16);
        let labels = assign(&[far], width, height, None, Some(&picture), &RULES);
        for y in 0..height {
            let first = labels[y * width..(y + 1) * width].iter().position(|&l| l == 1).unwrap();
            assert!((14..=18).contains(&first), "row {y}: {first}");
        }
    }

    #[test]
    fn what_a_cutout_cuts_away_is_on_no_level() {
        let (width, height) = (30, 20);
        let within: Vec<bool> = (0..width * height).map(|p| p % width < 20).collect();
        // The object ends a pixel short of the cut: that pixel of ground is
        // a sliver, and joins it.
        let object = mask(width, height, |x, y| (4..19).contains(&x) && (4..16).contains(&y));
        let labels = assign(&[object], width, height, Some(&within), None, &RULES);
        assert!((0..width * height).all(|p| (labels[p] == OUTSIDE) == !within[p]));
        assert_eq!((at(&labels, width, 19, 10), at(&labels, width, 2, 10)), (1, GROUND));
    }

    #[test]
    fn each_level_has_the_texture_height_to_itself() {
        // Two objects side by side on a ground, each with a depth of its
        // own: the left one barely varies, the right one spans ten times
        // as much, and the ground varies most of all.
        let (width, height) = (60, 20);
        let first = mask(width, height, |x, y| (5..25).contains(&x) && (4..16).contains(&y));
        let second = mask(width, height, |x, y| (35..55).contains(&x) && (4..16).contains(&y));
        let labels = assign(&[first, second], width, height, None, None, &RULES);
        let nearness = (0..width * height)
            .map(|p| {
                let x = (p % width) as f32;
                match labels[p] {
                    1 => 10.0 + 0.01 * x,
                    2 => 20.0 + 0.1 * x,
                    _ => -x,
                }
            })
            .collect();
        let map = DepthMap::new(width, height, nearness).unwrap();
        let shaping = Shaping::plain(10, 0);
        let rise = rise(&labels, &[0, 12, 25], width, height, Some(&map), None, &shaping);
        let span = |level: u8| {
            let on: Vec<u8> = (0..rise.len()).filter(|&p| labels[p] == level).map(|p| rise[p]).collect();
            (*on.iter().min().unwrap(), *on.iter().max().unwrap())
        };
        assert_eq!((span(GROUND), span(1), span(2)), ((0, 10), (12, 22), (25, 35)));
        // Without texture, every level is flat.
        let flat = super::rise(&labels, &[0, 12, 25], width, height, Some(&map), None, &Shaping::plain(0, 0));
        assert!((0..flat.len()).all(|p| usize::from(flat[p]) == [0, 12, 25][usize::from(labels[p])]));
        assert_eq!(flat, super::rise(&labels, &[0, 12, 25], width, height, None, None, &shaping));
    }

    #[test]
    fn levels_a_stack_apart_hold_color_in_layers_of_their_own() {
        // The frog's leaf at 1 mm and frog at 2 mm: three bands of five.
        assert_eq!(layers_with_color(&[0, 13, 25], 5), 15);
        // Within a stack of each other, levels share printed layers.
        assert_eq!(layers_with_color(&[0, 3], 5), 8);
        assert_eq!(layers_with_color(&[4, 0, 0, 2], 5), 9);
        // No levels, or every level on the ground: the stack alone.
        assert_eq!(layers_with_color(&[0], 5), 5);
        assert_eq!(layers_with_color(&[0, 0], 5), 5);
    }
}
