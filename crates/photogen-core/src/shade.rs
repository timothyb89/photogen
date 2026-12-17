//! Reducing a photo's shadows before it is planned.
//!
//! A hard shadow across a face is planned as what it is in the photo: a
//! dark patch, which prints as near-black stacks that hide the face. With a
//! picture of the scene's light (a shading map, which an intrinsic image
//! model makes) the photo can be shown under more even light: each pixel is
//! multiplied by a gain that takes away part of the shade it stands in. The
//! photo keeps its own detail and colors; only its light changes.

use crate::Error;
use crate::raster::LinearImage;

/// The share of a shading map's pixels that count as lit: the light at this
/// rank, from the darkest, is what shade is measured against.
const LIT_RANK: f32 = 0.75;

/// The darkest a shading map is taken to be, as a share of its lit level,
/// so that a black pixel in it does not ask for an endless gain.
const DARKEST: f32 = 1e-3;

/// The most any pixel is brightened: beyond this a deep shadow holds more
/// camera noise than picture.
const MOST_GAIN: f32 = 8.0;

/// The gain is smoothed over a window of the picture's longer side divided
/// by this, each way, following the photo's own edges: the light changes
/// across a face, and the grain of skin is not re-weighted pixel by pixel.
const SMOOTHING_DIVISOR: usize = 128;

/// How far the smoothing lets the gain follow the photo's edges, as the
/// variance of log luminance below which a neighbourhood counts as flat.
const EDGE_EPS: f64 = 0.05;

/// The photo with only `kept` of its shading, from 1 (as it is) to 0 (as
/// if evenly lit), where `shading` shows the light falling on each point of
/// the same view, at the same size: brighter where lit, darker in shade, in
/// any units, colored as the light is. `lit` is the light a well-lit part
/// of the scene gets ([`lit_level`], of the whole view's shading map even
/// when the picture is a crop of it, which may lie wholly in shade). Only
/// shade is lifted; what is lit stays as it is. `within`, a share from 0 to 1 for each pixel, keeps the
/// change to part of the picture, such as its subject: a shading map calls
/// the sky dark, and lifting that bleaches it.
pub fn reduce(
    image: &LinearImage,
    shading: &LinearImage,
    lit: [f32; 3],
    kept: f32,
    within: Option<&[f32]>,
) -> Result<LinearImage, Error> {
    let (width, height) = (image.width, image.height);
    if (shading.width, shading.height) != (width, height) || within.is_some_and(|w| w.len() != width * height) {
        return Err(Error::InvalidPrint("a shading map and its mask must be the size of the picture they light".into()));
    }
    if !(0.0..=1.0).contains(&kept) {
        return Err(Error::InvalidPrint("the shading kept is a share from 0 (none) to 1 (all)".into()));
    }
    if kept == 1.0 {
        return Ok(image.clone());
    }
    let guide: Vec<f64> = image.pixels.iter().map(|p| f64::from(luminance(*p).max(1e-3)).ln()).collect();
    let radius = (width.max(height) / SMOOTHING_DIVISOR).max(1);
    // How far below the lit level each pixel stands, as a logarithm: 0
    // where lit, negative in shade.
    let mut shade = [Vec::new(), Vec::new(), Vec::new()];
    for (c, channel) in shade.iter_mut().enumerate() {
        let raw: Vec<f64> =
            shading.pixels.iter().map(|p| f64::from((p[c] / lit[c]).clamp(DARKEST, 1.0)).ln()).collect();
        *channel = along_edges(&guide, &raw, width, height, radius);
    }
    let pixels = image
        .pixels
        .iter()
        .enumerate()
        .map(|(i, pixel)| {
            let share = within.map_or(1.0, |w| f64::from(w[i].clamp(0.0, 1.0)));
            std::array::from_fn(|c| {
                let gain = ((f64::from(kept) - 1.0) * share * shade[c][i].min(0.0)).exp() as f32;
                (pixel[c] * gain.min(MOST_GAIN)).min(1.0)
            })
        })
        .collect();
    Ok(LinearImage { width, height, pixels })
}

fn luminance(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

/// The light a well-lit part of the scene gets, in each channel of its
/// shading map.
pub fn lit_level(shading: &LinearImage) -> [f32; 3] {
    std::array::from_fn(|c| {
        let mut values: Vec<f32> = shading.pixels.iter().map(|p| p[c]).collect();
        let rank = ((values.len() - 1) as f32 * LIT_RANK) as usize;
        let (_, level, _) = values.select_nth_unstable_by(rank, f32::total_cmp);
        level.max(f32::MIN_POSITIVE)
    })
}

/// `values` smoothed over windows of `radius` pixels each way, keeping the
/// edges `guide` has (a guided filter): within a flat part of the guide the
/// result is the window's mean, and across one of its edges the result
/// steps as the guide does.
fn along_edges(guide: &[f64], values: &[f64], width: usize, height: usize, radius: usize) -> Vec<f64> {
    let mean = |v: &[f64]| window_mean(v, width, height, radius);
    let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).collect::<Vec<_>>();
    let (guide_mean, value_mean) = (mean(guide), mean(values));
    let (guide_square, guide_value) = (mean(&product(guide, guide)), mean(&product(guide, values)));
    let mut slope = vec![0.0; guide.len()];
    let mut offset = vec![0.0; guide.len()];
    for i in 0..guide.len() {
        let variance = guide_square[i] - guide_mean[i] * guide_mean[i];
        slope[i] = (guide_value[i] - guide_mean[i] * value_mean[i]) / (variance + EDGE_EPS);
        offset[i] = value_mean[i] - slope[i] * guide_mean[i];
    }
    let (slope, offset) = (mean(&slope), mean(&offset));
    (0..guide.len()).map(|i| slope[i] * guide[i] + offset[i]).collect()
}

/// The mean of each pixel's window of `radius` pixels each way, cut off at
/// the picture's edges.
fn window_mean(values: &[f64], width: usize, height: usize, radius: usize) -> Vec<f64> {
    // Sums of everything above and to the left of each point.
    let mut sums = vec![0.0; (width + 1) * (height + 1)];
    for y in 0..height {
        let mut row = 0.0;
        for x in 0..width {
            row += values[y * width + x];
            sums[(y + 1) * (width + 1) + x + 1] = sums[y * (width + 1) + x + 1] + row;
        }
    }
    let mut means = vec![0.0; values.len()];
    for y in 0..height {
        let (top, bottom) = (y.saturating_sub(radius), (y + radius + 1).min(height));
        for x in 0..width {
            let (left, right) = (x.saturating_sub(radius), (x + radius + 1).min(width));
            let at = |x: usize, y: usize| sums[y * (width + 1) + x];
            let total = at(right, bottom) - at(left, bottom) - at(right, top) + at(left, top);
            means[y * width + x] = total / ((right - left) * (bottom - top)) as f64;
        }
    }
    means
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one gray wall with a darker thing in its middle, lit
    /// from the left: the right half stands in a shadow a quarter as bright.
    fn scene(width: usize, height: usize) -> (LinearImage, LinearImage) {
        let mut photo = Vec::new();
        let mut light = Vec::new();
        for i in 0..width * height {
            let (x, y) = (i % width, i / width);
            let dark_thing = (width / 8..width / 4).contains(&x) && (height / 4..height / 2).contains(&y);
            let surface = if dark_thing { 0.05 } else { 0.6 };
            let lit = if x < width / 2 { 0.8 } else { 0.2 };
            photo.push([surface * lit; 3]);
            light.push([lit; 3]);
        }
        (LinearImage { width, height, pixels: photo }, LinearImage { width, height, pixels: light })
    }

    #[test]
    fn shade_is_lifted_and_what_is_lit_stays() {
        let (photo, light) = scene(64, 48);
        let even = reduce(&photo, &light, lit_level(&light), 0.0, None).unwrap();
        let at = |image: &LinearImage, x: usize, y: usize| image.pixels[y * 64 + x][0];
        // Deep in the shadow the wall comes up to what it is in the light.
        assert!((at(&even, 56, 24) - at(&photo, 4, 40)).abs() < 0.02, "{}", at(&even, 56, 24));
        // The lit wall is unchanged, and so is the dark thing standing in
        // the light: it is dark, not shaded.
        assert_eq!(at(&even, 4, 40), at(&photo, 4, 40));
        assert_eq!(at(&even, 12, 16), at(&photo, 12, 16));
        // Half the shading kept lifts the shadow half way, as light is seen.
        let half = reduce(&photo, &light, lit_level(&light), 0.5, None).unwrap();
        let expected = at(&photo, 56, 24) * 2.0;
        assert!((at(&half, 56, 24) - expected).abs() < 0.02, "{} against {expected}", at(&half, 56, 24));
    }

    #[test]
    fn all_of_the_shading_kept_changes_nothing() {
        let (photo, light) = scene(32, 24);
        assert_eq!(reduce(&photo, &light, lit_level(&light), 1.0, None).unwrap(), photo);
    }

    #[test]
    fn the_change_stays_within_its_mask() {
        let (photo, light) = scene(64, 48);
        // Only the lower half of the picture is the subject.
        let within: Vec<f32> = (0..64 * 48).map(|i| if i / 64 >= 24 { 1.0 } else { 0.0 }).collect();
        let even = reduce(&photo, &light, lit_level(&light), 0.0, Some(&within)).unwrap();
        assert_eq!(even.pixels[8 * 64 + 56], photo.pixels[8 * 64 + 56], "shade outside the subject is left");
        assert!(even.pixels[40 * 64 + 56][0] > 3.0 * photo.pixels[40 * 64 + 56][0], "shade on the subject is lifted");
    }

    #[test]
    fn colored_shade_is_evened_in_color_too() {
        // Shade under a blue sky: a quarter of the red and half of the blue.
        let (photo, mut light) = scene(64, 48);
        let mut photo = photo;
        for (pixel, light) in photo.pixels.iter_mut().zip(&mut light.pixels) {
            if light[0] < 0.5 {
                *light = [0.2, 0.3, 0.4];
                *pixel = [0.6 * 0.2, 0.6 * 0.3, 0.6 * 0.4];
            }
        }
        let even = reduce(&photo, &light, lit_level(&light), 0.0, None).unwrap();
        let shaded = even.pixels[24 * 64 + 56];
        assert!((shaded[0] - shaded[2]).abs() < 0.02, "the wall is gray again: {shaded:?}");
    }

    #[test]
    fn the_gain_does_not_follow_the_shading_maps_own_grain() {
        // A shading map with pixel noise the photo does not have must not
        // print that noise onto an even wall.
        let (photo, mut light) = scene(64, 48);
        for (i, pixel) in light.pixels.iter_mut().enumerate() {
            let noise = if i % 2 == 0 { 1.15 } else { 0.85 };
            *pixel = pixel.map(|v| v * noise);
        }
        let even = reduce(&photo, &light, lit_level(&light), 0.0, None).unwrap();
        let row = &even.pixels[40 * 64 + 40..40 * 64 + 60];
        let (low, high) = row.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[0]), h.max(p[0])));
        assert!(high / low < 1.05, "{low} to {high}");
    }

    #[test]
    fn maps_of_another_size_and_shares_out_of_range_are_refused() {
        let (photo, light) = scene(32, 24);
        let (_, other) = scene(16, 12);
        assert!(reduce(&photo, &other, lit_level(&light), 0.5, None).is_err());
        assert!(reduce(&photo, &light, lit_level(&light), 1.5, None).is_err());
        assert!(reduce(&photo, &light, lit_level(&light), 0.5, Some(&[1.0; 3])).is_err());
    }
}
