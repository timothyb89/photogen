//! Choosing which filaments from a library reproduce a given image best.

use crate::Error;
use crate::color::{Lab, delta_e, linear_to_oklab};
use crate::cutout::SubjectMask;
use crate::filament::Filament;
use crate::optics::EstimateParams;
use crate::par::map_range;
use crate::raster::LinearImage;
use crate::recipe::{Palette, StackConfig};

#[derive(Clone, Debug, PartialEq)]
pub struct SuggestOptions {
    /// Filaments per set, normally the printer's tool count.
    pub set_size: usize,
    /// How many of the best sets to return.
    pub results: usize,
    /// Library indices every set must contain.
    pub required: Vec<usize>,
    /// At most this many pixels, squared, are judged: they are picked
    /// evenly from the image as a print holds it ([`DETAIL_PX`]).
    pub sample_size: usize,
    /// Judge only this part of the image: its left, top, right and bottom
    /// edges as fractions of the image's width and height.
    pub crop: Option<[f64; 4]>,
    /// Judge only what the set would print: the subject of a print cut out
    /// to it, or one set's part of a print whose objects have filaments of
    /// their own ([`crate::levels::printed_by`]). Each part of the image
    /// counts by how much of it this mask keeps.
    pub keep: Option<SubjectMask>,
}

impl Default for SuggestOptions {
    fn default() -> Self {
        Self { set_size: 4, results: 5, required: Vec::new(), sample_size: 32, crop: None, keep: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// Library indices of the set.
    pub filaments: Vec<usize>,
    /// Library index of the best base filament for this set.
    pub base: usize,
    /// Mean color error over the part of the image that is judged, as
    /// [`delta_e`], with no lightness fitting, so sets that cannot reach
    /// the image's tones score worse.
    pub mean_error: f32,
}

/// The image is reduced to at most this many pixels on its long side
/// before pixels of it are picked to judge by: about what a print holds
/// (100 mm at a 0.4 mm nozzle is 250). Detail the size of a print's pixel
/// then counts, as the dark of eyes, glasses and straps does in a
/// portrait, where a picture shrunk to the sample's size has lost it and
/// flatters sets that print no dark.
pub const DETAIL_PX: usize = 256;

/// Upper bound on candidate sets, to keep the search to seconds.
const MAX_SETS: usize = 200_000;

/// The step, as a share of the whole, between one pixel picked to judge by
/// and the next: the golden ratio's, which spreads any number of picks
/// evenly.
const GOLDEN_STEP: f64 = 0.618_033_988_749_895;

/// Coarser merging than a final plan uses; ranking sets does not need it.
const SCORING_MERGE_DISTANCE: f32 = 0.02;

fn combinations(pool: &[usize], choose: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut current = Vec::with_capacity(choose);
    fn recurse(pool: &[usize], choose: usize, from: usize, current: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if current.len() == choose {
            out.push(current.clone());
            return;
        }
        let needed = choose - current.len();
        for i in from..=pool.len().saturating_sub(needed) {
            current.push(pool[i]);
            recurse(pool, choose, i + 1, current, out);
            current.pop();
        }
    }
    recurse(pool, choose, 0, &mut current, &mut out);
    out
}

fn binomial(n: usize, k: usize) -> usize {
    if k > n {
        return 0;
    }
    (0..k).fold(1usize, |acc, i| acc.saturating_mul(n - i) / (i + 1))
}

/// Ranks every `set_size`-filament subset of `candidates` (library indices)
/// by how closely its printable colors cover the image, trying each member
/// of a set as the base.
pub fn suggest(
    library: &[Filament],
    candidates: &[usize],
    image: &LinearImage,
    config: &StackConfig,
    params: &EstimateParams,
    options: &SuggestOptions,
) -> Result<Vec<Suggestion>, Error> {
    let free: Vec<usize> =
        candidates.iter().copied().filter(|i| !options.required.contains(i)).collect();
    let choose = options
        .set_size
        .checked_sub(options.required.len())
        .filter(|&n| n <= free.len() && options.set_size > 0)
        .ok_or_else(|| {
            Error::InvalidStack(format!(
                "cannot pick sets of {} from {} candidates with {} required",
                options.set_size,
                candidates.len(),
                options.required.len()
            ))
        })?;
    if binomial(free.len(), choose) > MAX_SETS {
        return Err(Error::InvalidStack(format!(
            "more than {MAX_SETS} candidate sets; narrow the library or require some filaments"
        )));
    }

    let scorer = Scorer::new(image, config, params, options)?;

    let sets: Vec<Vec<usize>> = combinations(&free, choose)
        .into_iter()
        .map(|mut set| {
            set.extend(&options.required);
            set.sort_unstable();
            set
        })
        .collect();

    let scored = map_range(sets.len(), |n| {
        let set = &sets[n];
        let filaments: Vec<Filament> = set.iter().map(|&i| library[i].clone()).collect();
        scorer.score(&filaments).map(|(base, mean)| (set[base], mean))
    });

    let mut suggestions: Vec<Suggestion> = sets
        .into_iter()
        .zip(scored)
        .filter_map(|(filaments, best)| {
            best.map(|(base, mean_error)| Suggestion { filaments, base, mean_error })
        })
        .collect();
    suggestions.sort_by(|a, b| a.mean_error.total_cmp(&b.mean_error));
    suggestions.truncate(options.results);
    Ok(suggestions)
}

/// The part of an image that sets are judged on, made ready once: pixels
/// picked from it, and how much each counts.
struct Scorer<'a> {
    targets: Vec<Lab>,
    weights: Vec<f32>,
    judged: f32,
    config: StackConfig,
    params: &'a EstimateParams,
}

impl<'a> Scorer<'a> {
    fn new(image: &LinearImage, config: &StackConfig, params: &'a EstimateParams, options: &SuggestOptions) -> Result<Self, Error> {
        let cropped;
        let image = match options.crop {
            Some(crop) => {
                cropped = image.crop(crate::job::crop_px(image, crop)?);
                &cropped
            }
            None => image,
        };
        let long_side = image.width.max(image.height).max(1);
        let scale = (DETAIL_PX as f32 / long_side as f32).min(1.0);
        let detail = image.resize(
            ((image.width as f32 * scale) as usize).max(1),
            ((image.height as f32 * scale) as usize).max(1),
        );
        // How much each pixel counts: all alike, or by the share of it
        // that is subject.
        let coverage: Vec<f32> = match &options.keep {
            Some(mask) => mask.fitted(options.crop, detail.width, detail.height).coverage,
            None => vec![1.0; detail.pixels.len()],
        };
        // The pixels judged are spread evenly over those that count, by a
        // sequence that falls into step with no row or column.
        let counted: Vec<usize> = (0..coverage.len()).filter(|&i| coverage[i] > 0.0).collect();
        let most = options.sample_size.max(1).pow(2);
        let picked: Vec<usize> = match counted.len() <= most {
            true => counted,
            false => (0..most).map(|n| counted[((n as f64 * GOLDEN_STEP).fract() * counted.len() as f64) as usize]).collect(),
        };
        let targets: Vec<Lab> = picked.iter().map(|&i| linear_to_oklab(detail.pixels[i])).collect();
        let weights: Vec<f32> = picked.iter().map(|&i| coverage[i]).collect();
        let judged: f32 = weights.iter().sum();
        if judged <= 0.0 {
            return Err(Error::InvalidPrint("these filaments print nothing of this part of the image: its masks leave none of it to judge".into()));
        }
        Ok(Self { targets, weights, judged, config: StackConfig { merge_distance: SCORING_MERGE_DISTANCE, ..*config }, params })
    }

    /// The mean color error of the sample printed with `filaments`, and
    /// which of them, by its place among them, makes the best base. `None`
    /// when no base gives a printable set.
    fn score(&self, filaments: &[Filament]) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for base in 0..filaments.len() {
            let Ok(palette) = Palette::build(filaments, base, &self.config, self.params) else {
                continue;
            };
            let total: f32 = self
                .targets
                .iter()
                .zip(&self.weights)
                .filter(|&(_, &w)| w > 0.0)
                .map(|(&t, &w)| w * delta_e(palette.oklab[palette.nearest(t).0 as usize], t))
                .sum();
            let mean = total / self.judged;
            if best.is_none_or(|(_, e)| mean < e) {
                best = Some((base, mean));
            }
        }
        best
    }
}

/// A filament the user does not have, and the best set found that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Purchase {
    /// Which of the filaments offered it is.
    pub offered: usize,
    /// Library indices of the filaments it is printed with.
    pub with: Vec<usize>,
    /// Library index of the set's best base; `None` when the bought
    /// filament itself makes it.
    pub base: Option<usize>,
    /// Mean color error of that set, as a [`Suggestion`]'s.
    pub mean_error: f32,
}

/// How many of the best sets of the user's own filaments a filament to buy
/// is tried in. Trying it with every three of theirs would take as long
/// again for each filament offered.
pub const PURCHASE_SEEDS: usize = 12;

/// What each of `offered` would bring if bought: the best set found that
/// holds it, taking each of `seeds` (the best sets of the filaments the
/// user has, from [`suggest`] with the same options) and putting it in the
/// place of each member in turn, the required ones excepted. Best first,
/// one for each filament offered that prints in some set.
///
/// It is not a search of every set: a filament that would only shine
/// beside filaments in none of the seeds is judged below its worth.
pub fn purchases(
    library: &[Filament],
    seeds: &[Suggestion],
    offered: &[Filament],
    image: &LinearImage,
    config: &StackConfig,
    params: &EstimateParams,
    options: &SuggestOptions,
) -> Result<Vec<Purchase>, Error> {
    let scorer = Scorer::new(image, config, params, options)?;
    // Each set tried: the filament offered and those it is printed with.
    let mut tries: Vec<(usize, Vec<usize>)> = Vec::new();
    for seed in seeds.iter().take(PURCHASE_SEEDS) {
        for out in seed.filaments.iter().filter(|i| !options.required.contains(i)) {
            let with: Vec<usize> = seed.filaments.iter().copied().filter(|i| i != out).collect();
            tries.extend((0..offered.len()).map(|o| (o, with.clone())));
        }
    }
    tries.sort_unstable();
    tries.dedup();
    let scored = map_range(tries.len(), |n| {
        let (o, with) = &tries[n];
        let mut filaments: Vec<Filament> = with.iter().map(|&i| library[i].clone()).collect();
        filaments.push(offered[*o].clone());
        scorer.score(&filaments).map(|(base, mean)| (with.get(base).copied(), mean))
    });
    let mut best: Vec<Option<Purchase>> = vec![None; offered.len()];
    for ((o, with), scored) in tries.into_iter().zip(scored) {
        let Some((base, mean_error)) = scored else { continue };
        if best[o].as_ref().is_none_or(|b| mean_error < b.mean_error) {
            best[o] = Some(Purchase { offered: o, with, base, mean_error });
        }
    }
    let mut found: Vec<Purchase> = best.into_iter().flatten().collect();
    found.sort_by(|a, b| a.mean_error.total_cmp(&b.mean_error));
    Ok(found)
}

/// The brand of a filament that is nobody's product: a color and a TD to
/// look for, from [`imagined`].
pub const IMAGINED: &str = "Imagined";

/// Transmission distances, in mm, that imagined filaments are tried at:
/// one that hides what is under it in a few layers, one in between, and
/// one that tints.
const IMAGINED_TDS: [f64; 3] = [1.2, 4.0, 10.0];

/// Filaments nobody need make, spread over the colors and TDs a filament
/// could have, to learn what kind of filament an image is short of: twelve
/// hues, each dark, middling and light at full strength and at half, four
/// greys from black to white, each at three TDs. Each is named for what to
/// look for ("high-TD red"), and several share a name.
pub fn imagined() -> Vec<Filament> {
    let mut colors: Vec<Lab> = [0.2, 0.5, 0.8, 0.97].iter().map(|&l| [l, 0.0, 0.0]).collect();
    for step in 0..12 {
        let hue = (step as f32 * 30.0).to_radians();
        for (lightness, strength) in [(0.45, 0.9), (0.65, 0.9), (0.85, 0.9), (0.45, 0.45), (0.7, 0.45)] {
            let chroma = strength * most_chroma(lightness, hue);
            colors.push([lightness, chroma * hue.cos(), chroma * hue.sin()]);
        }
    }
    let mut filaments = Vec::with_capacity(colors.len() * IMAGINED_TDS.len());
    for lab in colors {
        let color = crate::color::linear_to_srgb8(crate::color::oklab_to_linear(lab));
        for td_mm in IMAGINED_TDS {
            filaments.push(Filament {
                brand: IMAGINED.into(),
                name: describe(color, td_mm),
                material: String::new(),
                color,
                td_mm,
                owned: false,
                measured: None,
                readings: Vec::new(),
            });
        }
    }
    filaments
}

/// The strongest color of this lightness and hue that a screen can show.
fn most_chroma(lightness: f32, hue: f32) -> f32 {
    let shown = |chroma: f32| {
        crate::color::oklab_to_linear([lightness, chroma * hue.cos(), chroma * hue.sin()]).iter().all(|&c| (0.0..=1.0).contains(&c))
    };
    let (mut low, mut high) = (0.0f32, 0.4f32);
    for _ in 0..16 {
        let middle = (low + high) / 2.0;
        if shown(middle) { low = middle } else { high = middle }
    }
    low
}

/// A filament's kind in a few words, to search a shop by: how far light
/// goes through it and its color, as "high-TD red" or "low-TD light grey".
pub fn describe(color: [u8; 3], td_mm: f64) -> String {
    let [lightness, a, b] = linear_to_oklab(crate::color::srgb8_to_linear(color));
    let chroma = a.hypot(b);
    let hue = b.atan2(a).to_degrees().rem_euclid(360.0);
    let name = if chroma < 0.035 {
        match lightness {
            l if l < 0.35 => "black",
            l if l < 0.7 => "grey",
            l if l < 0.9 => "light grey",
            _ => "white",
        }
        .to_string()
    } else {
        // Dark, weak oranges and yellows are what is called brown.
        let brown = (35.0..115.0).contains(&hue) && lightness < 0.62 && chroma < 0.14;
        let hue_name = match hue {
            h if !(10.0..345.0).contains(&h) => "pink",
            h if h < 40.0 => "red",
            h if h < 75.0 => "orange",
            h if h < 115.0 => "yellow",
            h if h < 165.0 => "green",
            h if h < 215.0 => "teal",
            h if h < 280.0 => "blue",
            h if h < 320.0 => "purple",
            _ => "magenta",
        };
        match (brown, lightness) {
            (true, l) if l < 0.45 => "dark brown".to_string(),
            (true, _) => "brown".to_string(),
            (false, l) if l < 0.5 => format!("dark {hue_name}"),
            (false, l) if l > 0.8 => format!("light {hue_name}"),
            (false, _) => hue_name.to_string(),
        }
    };
    let through = match td_mm {
        td if td < 2.5 => "low-TD",
        td if td < 7.0 => "medium-TD",
        _ => "high-TD",
    };
    format!("{through} {name}")
}

/// Those of `offered` most like a filament of this color and TD, nearest
/// first: real filaments to look at for an imagined one. Color counts
/// most: a TD ten times as far or a tenth counts as a clearly different
/// shade does, since makers' lists hold few TDs between the opaque and
/// the translucent.
pub fn most_like(offered: &[Filament], color: [u8; 3], td_mm: f64, count: usize) -> Vec<usize> {
    let lab = |c: [u8; 3]| linear_to_oklab(crate::color::srgb8_to_linear(c));
    let wanted = lab(color);
    let far = |f: &Filament| delta_e(lab(f.color), wanted) + 4.0 * (f.td_mm / td_mm).ln().abs() as f32;
    let mut order: Vec<usize> = (0..offered.len()).filter(|&i| offered[i].td_mm > 0.0).collect();
    order.sort_by(|&a, &b| far(&offered[a]).total_cmp(&far(&offered[b])));
    order.truncate(count);
    order
}

/// A filament to buy, or a kind of filament to look for, and what it
/// would bring.
#[derive(Clone, Debug, PartialEq)]
pub struct Advice {
    pub filament: Filament,
    /// The best set found that holds it; `offered` is its place among the
    /// filaments offered, or among [`imagined`]'s.
    pub purchase: Purchase,
    /// How much lower that set's mean color error is than the best set of
    /// the user's own filaments; under zero when it is worse.
    pub gain: f32,
    /// For an imagined filament: the filaments offered that are most like
    /// it, by their place among those offered.
    pub like: Vec<usize>,
}

/// What could be bought for an image.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Buying {
    /// The filaments offered that bring most, best first.
    pub real: Vec<Advice>,
    /// The kinds of filament that would bring most, were there such a
    /// filament: the best of each description, best first.
    pub imagined: Vec<Advice>,
}

/// A gain in mean color error under this is no reason to buy a filament:
/// a difference that small between two sets is within what the small
/// sample and the makers' figures can tell apart.
pub const WORTHWHILE_GAIN: f32 = 0.5;

/// How many kinds of imagined filament are told of.
const IMAGINED_SHOWN: usize = 3;

/// What could be bought to print `image` better than the best of `seeds`
/// does: the `shown` best of the filaments `offered`, and the kinds of
/// filament, whoever makes them, that would bring most ([`imagined`]),
/// each with the filaments offered that come nearest it.
///
/// A kind the user has already, going by the description of each of the
/// `candidates` their sets were made from, is not told of: where the model
/// prefers an imagined black to their own, what is missing is a
/// measurement of theirs, not a filament.
#[allow(clippy::too_many_arguments)]
pub fn buying(
    library: &[Filament],
    candidates: &[usize],
    seeds: &[Suggestion],
    offered: &[Filament],
    image: &LinearImage,
    config: &StackConfig,
    params: &EstimateParams,
    options: &SuggestOptions,
    shown: usize,
) -> Result<Buying, Error> {
    let Some(owned) = seeds.first().map(|s| s.mean_error) else {
        return Ok(Buying::default());
    };
    let advice = |from: &[Filament], purchase: Purchase, like: Vec<usize>| Advice {
        filament: from[purchase.offered].clone(),
        gain: owned - purchase.mean_error,
        purchase,
        like,
    };
    let real = purchases(library, seeds, offered, image, config, params, options)?
        .into_iter()
        .take(shown)
        .map(|p| advice(offered, p, Vec::new()))
        .collect();
    let had: Vec<String> = candidates.iter().map(|&i| describe(library[i].color, library[i].td_mm)).collect();
    let kinds: Vec<Filament> = imagined().into_iter().filter(|kind| !had.contains(&kind.name)).collect();
    let mut told: Vec<Advice> = Vec::new();
    for p in purchases(library, seeds, &kinds, image, config, params, options)? {
        let kind = &kinds[p.offered];
        if told.len() < IMAGINED_SHOWN && !told.iter().any(|a| a.filament.name == kind.name) {
            let like = most_like(offered, kind.color, kind.td_mm, 2);
            told.push(advice(&kinds, p, like));
        }
    }
    Ok(Buying { real, imagined: told })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Vec<Filament> {
        let filament = |name: &str, color, td_mm| Filament {
            brand: "Test".into(),
            name: name.into(),
            material: "PLA".into(),
            color,
            td_mm,
            owned: true,
            measured: None,
            readings: Vec::new(),
        };
        vec![
            filament("White", [240, 240, 240], 4.0),
            filament("Black", [20, 20, 20], 0.3),
            filament("Red", [200, 30, 30], 1.5),
            filament("Blue", [20, 60, 200], 1.5),
            filament("Green", [30, 160, 60], 1.5),
        ]
    }

    #[test]
    fn combinations_enumerate_all_subsets() {
        assert_eq!(combinations(&[3, 5, 8], 2), [[3, 5], [3, 8], [5, 8]]);
        assert_eq!(combinations(&[1, 2], 0), [Vec::<usize>::new()]);
        assert_eq!(binomial(21, 4), 5985);
        assert_eq!(binomial(3, 5), 0);
    }

    #[test]
    fn picks_filaments_matching_the_image() {
        let library = library();
        // Half red, half blue.
        let red = crate::color::srgb8_to_linear([200, 30, 30]);
        let blue = crate::color::srgb8_to_linear([20, 60, 200]);
        let image = LinearImage { width: 2, height: 1, pixels: vec![red, blue] };
        let options = SuggestOptions { set_size: 2, results: 3, ..Default::default() };
        let all: Vec<usize> = (0..library.len()).collect();
        let found = suggest(&library, &all, &image, &Default::default(), &Default::default(), &options)
            .unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].filaments, [2, 3]);
        assert!(found[0].mean_error <= found[1].mean_error);
    }

    /// A red subject on a blue ground: judged whole, the best single
    /// filament is blue; judged by its subject, or by a crop to it, red.
    #[test]
    fn judges_only_the_subject_or_the_crop() {
        let library = library();
        let red = crate::color::srgb8_to_linear([200, 30, 30]);
        let blue = crate::color::srgb8_to_linear([20, 60, 200]);
        let image = LinearImage { width: 4, height: 1, pixels: vec![red, blue, blue, blue] };
        let all: Vec<usize> = (0..library.len()).collect();
        let best = |options: SuggestOptions| {
            let options = SuggestOptions { set_size: 1, results: 1, ..options };
            suggest(&library, &all, &image, &Default::default(), &Default::default(), &options).unwrap()[0].clone()
        };
        assert_eq!(best(SuggestOptions::default()).filaments, [3]);
        let keep = SubjectMask::new(4, 1, vec![1.0, 0.0, 0.0, 0.0]).unwrap();
        let subject = best(SuggestOptions { keep: Some(keep), ..Default::default() });
        assert_eq!(subject.filaments, [2]);
        let crop = best(SuggestOptions { crop: Some([0.0, 0.0, 0.25, 1.0]), ..Default::default() });
        assert_eq!(crop.filaments, [2]);
        assert!((subject.mean_error - crop.mean_error).abs() < 1e-6);

        let nothing = SubjectMask::new(4, 1, vec![0.0; 4]).unwrap();
        let options = SuggestOptions { set_size: 1, keep: Some(nothing), ..Default::default() };
        assert!(suggest(&library, &all, &image, &Default::default(), &Default::default(), &options).is_err());
    }

    /// Two pictures of the same colors, two fifths black and the rest
    /// white: one in halves, one in lines a pixel wide. A print holds the
    /// lines, so white alone prints either as badly; shrunk to the sample's
    /// size the lines would be an even gray that white prints well.
    #[test]
    fn detail_the_size_of_a_prints_pixel_counts_as_large_areas_do() {
        let library = library();
        let white = crate::color::srgb8_to_linear([240, 240, 240]);
        let black = crate::color::srgb8_to_linear([20, 20, 20]);
        let side = DETAIL_PX;
        let picture = |dark: &dyn Fn(usize, usize) -> bool| LinearImage {
            width: side,
            height: side,
            pixels: (0..side * side).map(|i| if dark(i % side, i / side) { black } else { white }).collect(),
        };
        let halves = picture(&|x, _| x < side * 2 / 5);
        let lines = picture(&|x, y| (x + 2 * y) % 5 < 2);
        let white_alone = |image: &LinearImage| {
            let options = SuggestOptions { set_size: 1, results: 1, ..Default::default() };
            suggest(&library, &[0], image, &Default::default(), &Default::default(), &options).unwrap()[0].mean_error
        };
        let (halves, lines) = (white_alone(&halves), white_alone(&lines));
        assert!(halves > 20.0, "two fifths of the picture is black: {halves}");
        assert!((lines - halves).abs() < 0.1 * halves, "lines {lines}, halves {halves}");

        // No more pixels are judged than the sample holds, each counting
        // by the mask's share of it, and none that the mask leaves out.
        let image = picture(&|x, _| x < side / 2);
        let left = SubjectMask::new(2, 1, vec![1.0, 0.0]).unwrap();
        let options = SuggestOptions { keep: Some(left), ..Default::default() };
        let params = EstimateParams::default();
        let scorer = Scorer::new(&image, &Default::default(), &params, &options).unwrap();
        assert_eq!(scorer.targets.len(), options.sample_size.pow(2));
        assert!(scorer.targets.iter().all(|t| t[0] < 0.5), "only the dark half is kept");
        assert_eq!(scorer.judged, scorer.targets.len() as f32);
    }

    #[test]
    fn required_filaments_appear_in_every_set() {
        let library = library();
        let image = LinearImage { width: 1, height: 1, pixels: vec![[0.5, 0.1, 0.1]] };
        let options = SuggestOptions { set_size: 3, results: 10, required: vec![0], ..Default::default() };
        let all: Vec<usize> = (0..library.len()).collect();
        let found = suggest(&library, &all, &image, &Default::default(), &Default::default(), &options)
            .unwrap();
        assert_eq!(found.len(), 6);
        assert!(found.iter().all(|s| s.filaments.contains(&0) && s.filaments.contains(&s.base)));
    }

    #[test]
    fn rejects_impossible_set_sizes() {
        let library = library();
        let image = LinearImage { width: 1, height: 1, pixels: vec![[0.5; 3]] };
        let options = SuggestOptions { set_size: 9, ..Default::default() };
        let all: Vec<usize> = (0..library.len()).collect();
        assert!(
            suggest(&library, &all, &image, &Default::default(), &Default::default(), &options).is_err()
        );
    }

    /// An image half red, half green, and a user with white, black, red and
    /// blue: of what is offered, green is what to buy, with red beside it.
    #[test]
    fn the_filament_the_image_is_short_of_is_the_one_to_buy() {
        let mut library = library();
        let green = library.remove(4);
        let yellow = Filament { name: "Yellow".into(), color: [240, 220, 40], ..green.clone() };
        let red = crate::color::srgb8_to_linear([200, 30, 30]);
        let image = LinearImage { width: 2, height: 1, pixels: vec![red, crate::color::srgb8_to_linear(green.color)] };
        let options = SuggestOptions { set_size: 2, results: PURCHASE_SEEDS, ..Default::default() };
        let all: Vec<usize> = (0..library.len()).collect();
        let (config, params) = (StackConfig::default(), EstimateParams::default());
        let seeds = suggest(&library, &all, &image, &config, &params, &options).unwrap();
        let offered = [yellow, green];
        let found = purchases(&library, &seeds, &offered, &image, &config, &params, &options).unwrap();
        assert_eq!(found.len(), 2, "one for each filament offered");
        assert_eq!((found[0].offered, found[0].with.as_slice()), (1, &[2][..]));
        assert!(found[0].mean_error < seeds[0].mean_error && found[0].mean_error <= found[1].mean_error);
        assert!(found[0].base.is_none_or(|b| b == 2));

        // The same as advice: what is offered, and the kinds to look for,
        // green among them with the offered green named as like it.
        let advice = buying(&library, &all, &seeds, &offered, &image, &config, &params, &options, 1).unwrap();
        assert_eq!(advice.real.len(), 1);
        assert_eq!((advice.real[0].filament.name.as_str(), advice.real[0].gain), ("Green", seeds[0].mean_error - found[0].mean_error));
        assert!(advice.real[0].gain > WORTHWHILE_GAIN);
        assert_eq!(advice.imagined.len(), 3);
        let green = advice.imagined.iter().find(|a| a.filament.name.ends_with("green")).expect("a green is looked for");
        assert_eq!((green.filament.brand.as_str(), green.like[0]), (IMAGINED, 1));
        assert!(advice.imagined.windows(2).all(|w| w[0].gain >= w[1].gain && w[0].filament.name != w[1].filament.name));
        assert_eq!(buying(&library, &all, &[], &offered, &image, &config, &params, &options, 1).unwrap(), Buying::default());
        // A kind they have is not told of: with a green of their own, no
        // green of its description is.
        let mut with_green = library.clone();
        with_green.push(offered[1].clone());
        let theirs = describe(offered[1].color, offered[1].td_mm);
        let everything: Vec<usize> = (0..with_green.len()).collect();
        let advice = buying(&with_green, &everything, &seeds, &offered, &image, &config, &params, &options, 1).unwrap();
        assert!(advice.imagined.iter().all(|a| a.filament.name != theirs), "{theirs}");

        // A required filament is never the one given up for the new one.
        let options = SuggestOptions { required: vec![1], ..options };
        let seeds = suggest(&library, &all, &image, &config, &params, &options).unwrap();
        let found = purchases(&library, &seeds, &offered, &image, &config, &params, &options).unwrap();
        assert!(found.iter().all(|p| p.with == [1]));
    }

    #[test]
    fn imagined_filaments_cover_hues_and_tds_and_are_named_for_what_to_look_for() {
        let all = imagined();
        assert_eq!(all.len(), (4 + 12 * 5) * 3);
        assert!(all.iter().all(|f| f.brand == IMAGINED && f.td_mm > 0.0 && f.name == describe(f.color, f.td_mm)));
        let names: std::collections::HashSet<&str> = all.iter().map(|f| f.name.as_str()).collect();
        for name in ["low-TD black", "high-TD white", "medium-TD red", "high-TD yellow", "low-TD dark blue", "medium-TD brown", "high-TD light green"] {
            assert!(names.contains(name), "{name} is missing from {names:?}");
        }
        assert_eq!(describe([200, 30, 30], 8.0), "high-TD red");
        assert_eq!(describe([20, 60, 200], 1.0), "low-TD dark blue");
        assert_eq!(describe([120, 80, 50], 4.0), "medium-TD brown");
        assert_eq!(describe([128, 128, 128], 0.5), "low-TD grey");
        assert_eq!(describe([249, 237, 61], 14.0), "high-TD light yellow");
    }

    #[test]
    fn the_real_filaments_most_like_an_imagined_one_match_its_color_then_its_td() {
        let library = library();
        assert_eq!(most_like(&library, [210, 40, 40], 1.5, 2)[0], 2);
        let clear_red = Filament { name: "Clear Red".into(), td_mm: 9.0, ..library[2].clone() };
        let offered = [library[2].clone(), clear_red, library[3].clone()];
        assert_eq!(most_like(&offered, [200, 30, 30], 10.0, 2), [1, 0]);
    }
}
