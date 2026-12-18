//! Enumeration of the layer stacks a filament set can print, with the color
//! each one is predicted to show.

use std::collections::HashMap;

use crate::Error;
use crate::color::{Lab, Rgb, as_viewed, delta_e, dist2, linear_to_oklab};
use crate::filament::Filament;
use crate::optics::{EstimateParams, LayerRt};
use crate::par::map_range;

/// Geometry of the flat-stack print mode: an opaque-ish base slab, then a
/// fixed number of thin color layers where every pixel picks one filament per
/// layer. The top surface is flat.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StackConfig {
    pub layer_height_mm: f64,
    pub color_layers: usize,
    pub base_thickness_mm: f64,
    /// Reflectance of whatever is behind the print (0 = black).
    pub backing_reflectance: f64,
    /// Stacks whose predicted colors fall in the same Oklab cell of this size
    /// are merged, keeping the one with the fewest filament changes.
    pub merge_distance: f32,
}

impl Default for StackConfig {
    fn default() -> Self {
        Self {
            layer_height_mm: 0.08,
            color_layers: 5,
            base_thickness_mm: 1.0,
            backing_reflectance: 0.0,
            merge_distance: 0.005,
        }
    }
}

/// Marks a layer of a stack, or a cell of a print, that holds no material.
/// Within a stack, everything above the first empty layer is empty too.
pub const EMPTY: u8 = u8::MAX;

/// The most reflectance that is ever taken for black. A set whose darkest
/// stack reflects more than this has no dark filament, and nobody sees its
/// mid-gray as black.
pub(crate) const MAX_BLACK_LEVEL: f64 = 0.12;

/// Predicts the color of any stack of one filament set over its base.
///
/// Two kinds of color: [`reflectance`](Self::reflectance) is what a
/// calibrated photo of the print measures, and [`color`](Self::color) is how
/// the print looks, which is what a plan aims at and is judged by.
#[derive(Clone, Debug)]
pub struct StackModel {
    layers: Vec<LayerRt>,
    base_reflectance: [f64; 3],
    black_level: f64,
}

impl StackModel {
    pub fn new(filaments: &[Filament], base: usize, config: &StackConfig, params: &EstimateParams) -> Self {
        let optics: Vec<_> = filaments.iter().map(|f| f.optics(params)).collect();
        let layers: Vec<LayerRt> = optics.iter().map(|o| o.layer(config.layer_height_mm)).collect();
        let base_reflectance = optics[base].layer(config.base_thickness_mm).over([config.backing_reflectance; 3]);
        let all: Vec<usize> = (0..layers.len()).collect();
        let black_level = least_reflectance(&layers, &all, base_reflectance, config.color_layers);
        Self { layers, base_reflectance, black_level: black_level.clamp(0.0, MAX_BLACK_LEVEL) }
    }

    /// The least that any stack of up to `depth` layers of the filaments
    /// `allowed` reflects, in any channel, standing on something that
    /// reflects `under`: what a set of filaments on a slab of its own can
    /// print darkest.
    pub fn darkest(&self, allowed: &[usize], under: [f64; 3], depth: usize) -> f64 {
        least_reflectance(&self.layers, allowed, under, depth)
    }

    /// How much light the darkest plain tone of the filaments `allowed`
    /// reflects, standing `depth` layers deep on something that reflects
    /// `under`: the luminance of the darkest stack of one filament. Of
    /// several sets seen together, the one for which this is least prints
    /// what is taken for black.
    pub fn darkest_tone(&self, allowed: &[usize], under: [f64; 3], depth: usize) -> f64 {
        allowed
            .iter()
            .map(|&f| {
                let [r, g, b] = (0..depth).fold(under, |below, _| self.layers[f].over(below));
                0.2126 * r + 0.7152 * g + 0.0722 * b
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// What the base slab reflects, under every stack.
    pub fn base_reflectance(&self) -> [f64; 3] {
        self.base_reflectance
    }

    /// What `stack` reflects standing on the base slab, as
    /// [`reflectance`](Self::reflectance) gives it, in full precision: what
    /// lies under whatever is printed on top of it.
    pub fn under(&self, stack: &[u8]) -> [f64; 3] {
        self.stack_reflectance(stack)
    }

    /// The same filaments standing on something that reflects `under`
    /// instead of on the base slab, seen against the same black: a level's
    /// colors on a slab of its own filament.
    pub fn standing_on(&self, under: [f64; 3]) -> Self {
        Self { base_reflectance: under, ..self.clone() }
    }

    /// The same model with `level` taken for black, for a print whose
    /// darkest tone is another set's.
    pub fn with_black_level(&self, level: f64) -> Self {
        Self { black_level: level.clamp(0.0, MAX_BLACK_LEVEL), ..self.clone() }
    }

    /// The reflectance every stack shares, in every channel: what the
    /// darkest thing these filaments can print still reflects. Seen as black.
    pub fn black_level(&self) -> f64 {
        self.black_level
    }

    fn stack_reflectance(&self, stack: &[u8]) -> [f64; 3] {
        stack
            .iter()
            .take_while(|&&f| f != EMPTY)
            .fold(self.base_reflectance, |below, &f| self.layers[f as usize].over(below))
    }

    /// Reflectance from above, as measured against white paper, of a stack
    /// of filament indices, bottom first, up to its first [`EMPTY`] layer.
    pub fn reflectance(&self, stack: &[u8]) -> Rgb {
        self.stack_reflectance(stack).map(|v| v as f32)
    }

    /// The color a stack shows to someone looking at the print (see
    /// [`as_viewed`]).
    pub fn color(&self, stack: &[u8]) -> Rgb {
        as_viewed(self.stack_reflectance(stack), self.black_level)
    }

    /// Colors of a stack as it is built up: entry `h` is the color with only
    /// the first `h` layers printed, so entry 0 is the bare base.
    pub fn build_up(&self, stack: &[u8]) -> Vec<Rgb> {
        let mut reflectance = self.base_reflectance;
        let mut colors = vec![as_viewed(reflectance, self.black_level)];
        for &f in stack.iter().take_while(|&&f| f != EMPTY) {
            reflectance = self.layers[f as usize].over(reflectance);
            colors.push(as_viewed(reflectance, self.black_level));
        }
        colors
    }

    pub fn filament_count(&self) -> usize {
        self.layers.len()
    }
}

/// The least any stack of up to `depth` layers of the `allowed` layers
/// reflects in any channel, over `under`. A layer reflects less the darker
/// what lies under it, so in each channel the darkest stack of one height
/// is a layer on the darkest of the height below.
fn least_reflectance(layers: &[LayerRt], allowed: &[usize], under: [f64; 3], depth: usize) -> f64 {
    let least = |reflectance: [f64; 3]| reflectance.into_iter().fold(f64::INFINITY, f64::min);
    let mut darkest = under;
    let mut level = least(darkest);
    for _ in 0..depth {
        let over: Vec<[f64; 3]> = allowed.iter().map(|&f| layers[f].over(darkest)).collect();
        darkest = std::array::from_fn(|c| over.iter().map(|r| r[c]).fold(f64::INFINITY, f64::min));
        level = level.min(least(darkest));
    }
    level
}

/// Upper bound on stacks enumerated for one palette.
const MAX_STACKS: u64 = 1 << 24;

/// Largest filament set for which every stacking order is tried.
const MAX_ORDERED_FILAMENTS: usize = 6;

/// One filament set among those a model knows: what its stacks may hold.
#[derive(Clone, Copy, Debug)]
pub struct SetSpec<'a> {
    /// The set's filaments, as the model numbers them.
    pub allowed: &'a [usize],
    /// The filament directly under the set's stacks, of its base or slab:
    /// a stack that starts with it starts without a change of filament.
    pub base: usize,
    /// The set's filaments bottom to top, each as one contiguous slab of
    /// zero or more layers, when an order is imposed.
    pub order: Option<&'a [usize]>,
    /// Filaments that are never a stack's top layer.
    pub covered: &'a [usize],
}

/// The printable colors of one filament set, each with the stack that makes it.
#[derive(Clone, Debug)]
pub struct Palette {
    pub filaments: Vec<Filament>,
    /// Index into `filaments` of the base slab's filament.
    pub base: usize,
    pub config: StackConfig,
    pub model: StackModel,
    /// Filament indices, `config.color_layers` per recipe, bottom layer first.
    recipes: Vec<u8>,
    pub linear: Vec<Rgb>,
    pub oklab: Vec<Lab>,
}

struct Builder<'a> {
    layers: &'a [LayerRt],
    black_level: f64,
    base: u8,
    depth: usize,
    /// Position of each filament in the stacking order, when one is imposed.
    rank: Option<&'a [u8]>,
    /// Filaments that may not be a stack's top layer.
    covered: &'a [bool],
    /// Filaments a stack may hold at all.
    allowed: &'a [bool],
    cell: f32,
    cells: HashMap<[i32; 3], (u32, u8)>,
    recipes: Vec<u8>,
    linear: Vec<Rgb>,
    oklab: Vec<Lab>,
    stack: Vec<u8>,
}

impl Builder<'_> {
    fn visit(&mut self, below: [f64; 3], changes: u8) {
        if self.stack.len() == self.depth {
            self.emit(below, changes);
            return;
        }
        let under = self.stack.last().copied();
        let top = self.stack.len() + 1 == self.depth;
        for f in (0..self.layers.len() as u8).filter(|&f| self.allowed[f as usize]) {
            if let (Some(rank), Some(under)) = (self.rank, under)
                && rank[f as usize] < rank[under as usize]
            {
                continue;
            }
            if top && self.covered[f as usize] {
                continue;
            }
            let reflectance = self.layers[f as usize].over(below);
            self.stack.push(f);
            self.visit(reflectance, changes + u8::from(f != under.unwrap_or(self.base)));
            self.stack.pop();
        }
    }

    fn emit(&mut self, reflectance: [f64; 3], changes: u8) {
        let linear = as_viewed(reflectance, self.black_level);
        let lab = linear_to_oklab(linear);
        let key = lab.map(|v| (v / self.cell).floor() as i32);
        match self.cells.get_mut(&key) {
            Some((index, best)) if changes < *best => {
                let i = *index as usize;
                self.recipes[i * self.depth..(i + 1) * self.depth].copy_from_slice(&self.stack);
                self.linear[i] = linear;
                self.oklab[i] = lab;
                *best = changes;
            }
            Some(_) => {}
            None => {
                self.cells.insert(key, (self.linear.len() as u32, changes));
                self.recipes.extend_from_slice(&self.stack);
                self.linear.push(linear);
                self.oklab.push(lab);
            }
        }
    }
}

/// Number of stacks of `depth` layers over `filaments` filaments: every
/// sequence when free, or every sequence respecting one order.
fn stack_count(filaments: usize, depth: usize, ordered: bool) -> u64 {
    if ordered {
        // Multisets of size `depth`: C(depth + filaments - 1, filaments - 1).
        (1..filaments as u64).fold(1u64, |acc, i| acc.saturating_mul(depth as u64 + i) / i)
    } else {
        (filaments as u64).checked_pow(depth as u32).unwrap_or(u64::MAX)
    }
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    fn recurse(current: &mut Vec<usize>, used: &mut [bool], out: &mut Vec<Vec<usize>>) {
        if current.len() == used.len() {
            out.push(current.clone());
            return;
        }
        for i in 0..used.len() {
            if !used[i] {
                used[i] = true;
                current.push(i);
                recurse(current, used, out);
                current.pop();
                used[i] = false;
            }
        }
    }
    let mut out = Vec::new();
    recurse(&mut Vec::with_capacity(n), &mut vec![false; n], &mut out);
    out
}

impl Palette {
    /// Every stack, in any filament order.
    pub fn build(
        filaments: &[Filament],
        base: usize,
        config: &StackConfig,
        params: &EstimateParams,
    ) -> Result<Self, Error> {
        Self::build_limited(filaments, base, config, params, None, &[])
    }

    /// Only stacks whose filaments appear in `order` (filament indices,
    /// bottom to top), each as one contiguous slab of zero or more layers.
    /// Neighbouring colors then differ by slab thickness rather than by
    /// arrangement, so each layer of a print forms larger, smoother regions.
    pub fn build_ordered(
        filaments: &[Filament],
        base: usize,
        config: &StackConfig,
        params: &EstimateParams,
        order: &[usize],
    ) -> Result<Self, Error> {
        Self::build_limited(filaments, base, config, params, Some(order), &[])
    }

    /// The stacks allowed by an `order` as in
    /// [`build_ordered`](Self::build_ordered), if one is given, whose top
    /// layer is none of the filaments in `covered`. A filament that hides
    /// what is under it, on top, shows its own surface and nothing of the
    /// print's depth; covering it trades its plain color for that depth.
    pub fn build_limited(
        filaments: &[Filament],
        base: usize,
        config: &StackConfig,
        params: &EstimateParams,
        order: Option<&[usize]>,
        covered: &[usize],
    ) -> Result<Self, Error> {
        if filaments.is_empty() || base >= filaments.len() || filaments.len() >= u8::MAX as usize {
            return Err(Error::InvalidStack("need 1-254 filaments and a base among them".into()));
        }
        let model = StackModel::new(filaments, base, config, params);
        let all: Vec<usize> = (0..filaments.len()).collect();
        Self::build_on(filaments, model, config, &SetSpec { allowed: &all, base, order, covered })
    }

    /// The stacks of the filaments `set` allows, of those `model` knows,
    /// standing on whatever the model takes for its base: the palette of
    /// one set among several in a print, on a slab of its own. Stacks are
    /// numbered as the model numbers its filaments, so that plans made with
    /// different sets of one model can be put together.
    pub fn build_on(filaments: &[Filament], model: StackModel, config: &StackConfig, set: &SetSpec) -> Result<Self, Error> {
        let count = model.filament_count();
        let invalid = |why: &str| Error::InvalidStack(why.to_string());
        if filaments.len() != count || count == 0 || count >= u8::MAX as usize || set.base >= count {
            return Err(invalid("need 1-254 filaments and a base among them"));
        }
        let mut allowed = vec![false; count];
        for &f in set.allowed {
            *allowed.get_mut(f).ok_or_else(|| invalid("a set's filament is not one of the print's"))? = true;
        }
        let allowed_count = allowed.iter().filter(|&&a| a).count();
        if allowed_count == 0 {
            return Err(invalid("a set needs at least one filament"));
        }
        let rank = match set.order {
            Some(order) => {
                let mut rank = vec![u8::MAX; count];
                for (position, &f) in order.iter().enumerate() {
                    if f >= count || !allowed[f] || rank[f] != u8::MAX {
                        return Err(invalid("order must list every filament once"));
                    }
                    rank[f] = position as u8;
                }
                if order.len() != allowed_count {
                    return Err(invalid("order must list every filament once"));
                }
                Some(rank)
            }
            None => None,
        };
        let mut is_covered = vec![false; count];
        for &f in set.covered {
            *is_covered.get_mut(f).ok_or_else(|| invalid("a covered filament is not one of the set"))? = true;
        }
        let palette = Self::build_inner(filaments, set.base, config, model, &allowed, rank.as_deref(), &is_covered)?;
        if palette.is_empty() {
            return Err(invalid("no stack is left once those filaments are kept off the top"));
        }
        Ok(palette)
    }

    /// Tries every stacking order and returns the palette, with its order,
    /// that reproduces `targets` with the lowest mean color error. Filaments
    /// in `covered` are never a stack's top layer.
    pub fn build_best_ordered(
        filaments: &[Filament],
        base: usize,
        config: &StackConfig,
        params: &EstimateParams,
        targets: &[Lab],
        covered: &[usize],
    ) -> Result<(Self, Vec<usize>), Error> {
        if filaments.is_empty() || base >= filaments.len() || filaments.len() >= u8::MAX as usize {
            return Err(Error::InvalidStack("need 1-254 filaments and a base among them".into()));
        }
        let model = StackModel::new(filaments, base, config, params);
        let all: Vec<usize> = (0..filaments.len()).collect();
        Self::build_best_ordered_on(filaments, model, config, &SetSpec { allowed: &all, base, order: None, covered }, targets)
    }

    /// As [`build_on`](Self::build_on), trying every stacking order of the
    /// set's filaments and returning the palette, with its order, that
    /// reproduces `targets` with the lowest mean color error.
    pub fn build_best_ordered_on(
        filaments: &[Filament],
        model: StackModel,
        config: &StackConfig,
        set: &SetSpec,
        targets: &[Lab],
    ) -> Result<(Self, Vec<usize>), Error> {
        if set.allowed.len() > MAX_ORDERED_FILAMENTS {
            return Err(Error::InvalidStack(format!(
                "searching stacking orders supports at most {MAX_ORDERED_FILAMENTS} filaments"
            )));
        }
        let orders: Vec<Vec<usize>> =
            permutations(set.allowed.len()).into_iter().map(|order| order.into_iter().map(|i| set.allowed[i]).collect()).collect();
        let scored = map_range(orders.len(), |i| {
            let palette = match Self::build_on(filaments, model.clone(), config, &SetSpec { order: Some(&orders[i]), ..*set }) {
                Ok(palette) => palette,
                // An order that ends on a covered filament may leave nothing.
                Err(_) if !set.covered.is_empty() => return Ok(None),
                Err(error) => return Err(error),
            };
            let total: f32 =
                targets.iter().map(|&t| delta_e(palette.oklab[palette.nearest(t).0 as usize], t)).sum();
            Ok(Some((palette, total)))
        });
        let mut best: Option<(Self, f32, usize)> = None;
        for (i, result) in scored.into_iter().enumerate() {
            let Some((palette, total)) = result? else { continue };
            if best.as_ref().is_none_or(|(_, least, _)| total < *least) {
                best = Some((palette, total, i));
            }
        }
        let (palette, _, i) = best.ok_or_else(|| Error::InvalidStack("no stacking order leaves a stack to print".into()))?;
        Ok((palette, orders[i].clone()))
    }

    fn build_inner(
        filaments: &[Filament],
        base: usize,
        config: &StackConfig,
        model: StackModel,
        allowed: &[bool],
        rank: Option<&[u8]>,
        covered: &[bool],
    ) -> Result<Self, Error> {
        if !(config.layer_height_mm > 0.0 && config.base_thickness_mm >= 0.0) {
            return Err(Error::InvalidStack("layer height must be positive".into()));
        }
        let allowed_count = allowed.iter().filter(|&&a| a).count();
        let stacks = stack_count(allowed_count, config.color_layers, rank.is_some());
        if config.color_layers == 0 || config.color_layers > u8::MAX as usize || stacks > MAX_STACKS {
            return Err(Error::InvalidStack(format!(
                "{} filaments over {} layers is outside the supported 1 to {MAX_STACKS} stacks",
                allowed_count,
                config.color_layers
            )));
        }

        let mut builder = Builder {
            layers: &model.layers,
            black_level: model.black_level,
            base: base as u8,
            depth: config.color_layers,
            rank,
            covered,
            allowed,
            cell: config.merge_distance.max(1e-6),
            cells: HashMap::new(),
            recipes: Vec::new(),
            linear: Vec::new(),
            oklab: Vec::new(),
            stack: Vec::with_capacity(config.color_layers),
        };
        builder.visit(model.base_reflectance, 0);
        let Builder { recipes, linear, oklab, .. } = builder;

        Ok(Self { filaments: filaments.to_vec(), base, config: *config, model, recipes, linear, oklab })
    }

    pub fn len(&self) -> usize {
        self.oklab.len()
    }

    pub fn is_empty(&self) -> bool {
        self.oklab.is_empty()
    }

    /// Filament index for each color layer of a recipe, bottom layer first.
    pub fn recipe(&self, index: usize) -> &[u8] {
        let n = self.config.color_layers;
        &self.recipes[index * n..(index + 1) * n]
    }

    /// Number of layers in which two recipes use different filaments.
    pub fn layers_differing(&self, a: usize, b: usize) -> u8 {
        self.recipe(a).iter().zip(self.recipe(b)).filter(|(x, y)| x != y).count() as u8
    }

    /// Closest printable color to `target`: its index and squared distance.
    pub fn nearest(&self, target: Lab) -> (u32, f32) {
        let mut best = (0u32, f32::INFINITY);
        for (i, &lab) in self.oklab.iter().enumerate() {
            let d = dist2(lab, target);
            if d < best.1 {
                best = (i as u32, d);
            }
        }
        best
    }

    /// Lowest and highest Oklab lightness the palette can print.
    pub fn lightness_range(&self) -> [f32; 2] {
        self.oklab.iter().fold([f32::INFINITY, f32::NEG_INFINITY], |acc, lab| {
            [acc[0].min(lab[0]), acc[1].max(lab[0])]
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn filament(name: &str, color: [u8; 3], td_mm: f64) -> Filament {
        Filament {
            brand: "Test".into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
            readings: Vec::new(),
        }
    }

    fn black_and_white() -> Vec<Filament> {
        vec![filament("White", [240, 240, 240], 4.0), filament("Black", [20, 20, 20], 0.3)]
    }

    fn exact() -> StackConfig {
        StackConfig { merge_distance: 0.0, color_layers: 4, ..StackConfig::default() }
    }

    #[test]
    fn enumerates_every_stack_when_not_merging() {
        let palette = Palette::build(&black_and_white(), 0, &exact(), &Default::default()).unwrap();
        assert_eq!(palette.len(), 16);
        assert_eq!(palette.recipe(0), [0, 0, 0, 0]);
        assert_eq!(palette.recipe(15), [1, 1, 1, 1]);
        assert_eq!(palette.layers_differing(0, 15), 4);
        assert_eq!(palette.layers_differing(0, 1), 1);
    }

    #[test]
    fn model_agrees_with_enumerated_colors() {
        let palette = Palette::build(&black_and_white(), 0, &exact(), &Default::default()).unwrap();
        for i in 0..palette.len() {
            assert_eq!(palette.model.color(palette.recipe(i)), palette.linear[i]);
        }
    }

    #[test]
    fn build_up_lists_the_color_at_every_height() {
        let model = StackModel::new(&black_and_white(), 0, &exact(), &Default::default());
        let colors = model.build_up(&[1, 0, 0, EMPTY]);
        assert_eq!(colors, [model.color(&[]), model.color(&[1]), model.color(&[1, 0]), model.color(&[1, 0, 0])]);
        assert_eq!(model.color(&[1, EMPTY, 0]), model.color(&[1]));
    }

    #[test]
    fn colors_are_shown_with_the_darkest_stack_as_black() {
        let set = black_and_white();
        let config = exact();
        let model = StackModel::new(&set, 0, &config, &Default::default());
        // Black filament still reflects a little; that much is common to
        // every stack and is not seen.
        let black = model.reflectance(&[1, 1, 1, 1]);
        let level = model.black_level();
        assert!(level > 0.005 && level < 0.02, "{level}");
        assert!(black.iter().all(|&v| f64::from(v) >= level - 1e-9));
        assert!(model.color(&[1, 1, 1, 1]).iter().all(|&v| v < 1e-3));
        for stack in [&[0u8, 0, 0, 0][..], &[0, 1], &[1, 0, 0, EMPTY], &[]] {
            let (measured, seen) = (model.reflectance(stack), model.color(stack));
            for c in 0..3 {
                let want = (f64::from(measured[c]) - level) / (1.0 - level);
                assert!((f64::from(seen[c]) - want).abs() < 1e-6, "{stack:?}");
            }
        }
        // On a white base the black level is that of black filament at the
        // print's full height, not thicker.
        let thin = StackConfig { color_layers: 1, layer_height_mm: 0.04, ..config };
        let on_white = StackModel::new(&set, 0, &thin, &Default::default());
        assert!((on_white.black_level() - f64::from(on_white.reflectance(&[1])[0])).abs() < 1e-6);
        assert!(on_white.black_level() > level);
        // With no dark filament, the lightest "black" is not taken for one.
        let pale = [filament("White", [240, 240, 240], 4.0), filament("Gray", [200, 200, 200], 2.0)];
        let model = StackModel::new(&pale, 0, &config, &Default::default());
        assert_eq!(model.black_level(), MAX_BLACK_LEVEL);
        assert!(model.color(&[1, 1, 1, 1])[1] > 0.4);
    }

    #[test]
    fn covered_filaments_are_never_the_top_layer() {
        let set = black_and_white();
        let all = Palette::build(&set, 0, &exact(), &Default::default()).unwrap();
        let covered = Palette::build_limited(&set, 0, &exact(), &Default::default(), None, &[0]).unwrap();
        assert_eq!((all.len(), covered.len()), (16, 8));
        assert!((0..covered.len()).all(|i| covered.recipe(i)[3] == 1));
        // The covered filament is still used underneath.
        assert!((0..covered.len()).any(|i| covered.recipe(i)[..3] == [0, 0, 0]));
        // With a stacking order as well: white may only lie under black.
        let ordered = Palette::build_limited(&set, 0, &exact(), &Default::default(), Some(&[0, 1]), &[0]).unwrap();
        let recipes: Vec<_> = (0..ordered.len()).map(|i| ordered.recipe(i)).collect();
        assert_eq!(recipes, [[0, 0, 0, 1], [0, 0, 1, 1], [0, 1, 1, 1], [1, 1, 1, 1]]);
        // An order that needs the covered filament on top leaves only the
        // stack without it; the search for the best order copes.
        let (best, order) =
            Palette::build_best_ordered(&set, 0, &exact(), &Default::default(), &[[0.9, 0.0, 0.0]], &[0]).unwrap();
        assert_eq!(order, [0, 1]);
        assert_eq!(best.len(), 4);
        assert!(Palette::build_limited(&set, 0, &exact(), &Default::default(), None, &[0, 1]).is_err());
        assert!(Palette::build_limited(&set, 0, &exact(), &Default::default(), None, &[2]).is_err());
    }

    #[test]
    fn burying_black_deeper_gives_lighter_grays() {
        let palette = Palette::build(&black_and_white(), 0, &exact(), &Default::default()).unwrap();
        let lightness = |recipe: [u8; 4]| linear_to_oklab(palette.model.color(&recipe))[0];
        assert!(lightness([1, 1, 1, 1]) < lightness([1, 0, 0, 0]));
        assert!(lightness([1, 0, 0, 0]) < lightness([0, 0, 0, 0]));
        assert!(lightness([0, 0, 0, 1]) < lightness([1, 0, 0, 0]));
    }

    #[test]
    fn ordered_palettes_keep_each_filament_in_one_slab() {
        let set = black_and_white();
        let white_under_black = Palette::build_ordered(&set, 0, &exact(), &Default::default(), &[0, 1]).unwrap();
        let recipes: Vec<_> = (0..white_under_black.len()).map(|i| white_under_black.recipe(i)).collect();
        assert_eq!(recipes, [[0, 0, 0, 0], [0, 0, 0, 1], [0, 0, 1, 1], [0, 1, 1, 1], [1, 1, 1, 1]]);
        let black_under_white = Palette::build_ordered(&set, 0, &exact(), &Default::default(), &[1, 0]).unwrap();
        assert_eq!(black_under_white.recipe(1), [1, 0, 0, 0]);
        assert!(Palette::build_ordered(&set, 0, &exact(), &Default::default(), &[0, 0]).is_err());
        assert!(Palette::build_ordered(&set, 0, &exact(), &Default::default(), &[0]).is_err());
    }

    #[test]
    fn best_order_buries_black_for_light_grays() {
        let set = black_and_white();
        let config = exact();
        let model = StackModel::new(&set, 0, &config, &Default::default());
        // Only reachable with black underneath white.
        let targets = [linear_to_oklab(model.color(&[1, 0, 0, 0])), linear_to_oklab(model.color(&[1, 1, 0, 0]))];
        let (palette, order) =
            Palette::build_best_ordered(&set, 0, &config, &Default::default(), &targets, &[]).unwrap();
        assert_eq!(order, [1, 0]);
        assert_eq!(palette.len(), 5);
    }

    #[test]
    fn stack_counts() {
        assert_eq!(stack_count(4, 5, false), 1024);
        assert_eq!(stack_count(4, 5, true), 56);
        assert_eq!(stack_count(1, 9, true), 1);
        assert_eq!(permutations(3).len(), 6);
    }

    #[test]
    fn merging_keeps_the_stack_with_fewest_changes() {
        let twins = vec![filament("A", [200, 60, 60], 2.0), filament("B", [200, 60, 60], 2.0)];
        let config = StackConfig { color_layers: 3, ..StackConfig::default() };
        let palette = Palette::build(&twins, 0, &config, &Default::default()).unwrap();
        assert_eq!(palette.len(), 1);
        assert_eq!(palette.recipe(0), [0, 0, 0]);
    }

    #[test]
    fn nearest_finds_exact_entries() {
        let palette = Palette::build(&black_and_white(), 0, &exact(), &Default::default()).unwrap();
        for i in 0..palette.len() {
            let (found, d) = palette.nearest(palette.oklab[i]);
            assert_eq!(d, 0.0);
            assert_eq!(palette.oklab[found as usize], palette.oklab[i]);
        }
    }

    #[test]
    fn rejects_oversized_or_empty_requests() {
        let set = black_and_white();
        let too_deep = StackConfig { color_layers: 40, ..StackConfig::default() };
        assert!(Palette::build(&set, 0, &too_deep, &Default::default()).is_err());
        let no_layers = StackConfig { color_layers: 0, ..StackConfig::default() };
        assert!(Palette::build(&set, 0, &no_layers, &Default::default()).is_err());
        assert!(Palette::build(&set, 2, &StackConfig::default(), &Default::default()).is_err());
    }
}
