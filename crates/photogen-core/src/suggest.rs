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
    /// The image is reduced to at most this many pixels on its long side
    /// before scoring.
    pub sample_size: usize,
    /// Judge only this part of the image: its left, top, right and bottom
    /// edges as fractions of the image's width and height.
    pub crop: Option<[f64; 4]>,
    /// Judge only the image's subject, for a print cut out to it: each part
    /// of the image counts by how much of it this mask keeps.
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

/// Upper bound on candidate sets, to keep the search to seconds.
const MAX_SETS: usize = 200_000;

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

    let cropped;
    let image = match options.crop {
        Some(crop) => {
            cropped = image.crop(crate::job::crop_px(image, crop)?);
            &cropped
        }
        None => image,
    };
    let long_side = image.width.max(image.height).max(1);
    let scale = (options.sample_size as f32 / long_side as f32).min(1.0);
    let sample = image.resize(
        ((image.width as f32 * scale) as usize).max(1),
        ((image.height as f32 * scale) as usize).max(1),
    );
    let targets: Vec<Lab> = sample.pixels.iter().map(|&p| linear_to_oklab(p)).collect();
    // How much each sampled pixel counts: all alike, or by the share of it
    // that is subject.
    let weights: Vec<f32> = match &options.keep {
        Some(mask) => mask.fitted(options.crop, sample.width, sample.height).coverage,
        None => vec![1.0; targets.len()],
    };
    let judged: f32 = weights.iter().sum();
    if judged <= 0.0 {
        return Err(Error::InvalidPrint("the subject mask keeps nothing of this part of the image".into()));
    }
    let config = StackConfig { merge_distance: SCORING_MERGE_DISTANCE, ..*config };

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
        let mut best: Option<(usize, f32)> = None;
        for (base, &base_index) in set.iter().enumerate() {
            let Ok(palette) = Palette::build(&filaments, base, &config, params) else {
                continue;
            };
            let total: f32 = targets
                .iter()
                .zip(&weights)
                .filter(|&(_, &w)| w > 0.0)
                .map(|(&t, &w)| w * delta_e(palette.oklab[palette.nearest(t).0 as usize], t))
                .sum();
            let mean = total / judged;
            if best.is_none_or(|(_, e)| mean < e) {
                best = Some((base_index, mean));
            }
        }
        best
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
}
