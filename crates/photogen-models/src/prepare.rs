//! Turning a photo into what a model reads, and what it answers back into
//! a map the size of the photo. Nothing here touches a file or a model, so
//! it can be checked by hand.
//!
//! The models were trained on photos shrunk the way the Python imaging
//! library (Pillow) shrinks them, and the helpers in `tools/` that were the
//! first to run them do the same, so resizing follows Pillow's filters
//! (bicubic for depth and subject, bilinear for clicked objects): the same
//! weights, widened when shrinking so that every source pixel counts.

use photogen_core::color::linear_to_srgb;
use photogen_core::raster::LinearImage;

/// Per-channel mean and spread of the photos both models were trained on
/// (ImageNet's), which their inputs are measured against.
pub const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// A photo as the 0..1 sRGB values a camera's file holds, three per pixel,
/// row by row: what the models were trained on, rather than linear light.
pub fn srgb_values(image: &LinearImage) -> Vec<f32> {
    image.pixels.iter().flat_map(|p| p.map(linear_to_srgb)).collect()
}

/// Pillow's bicubic weight for a sample `x` pixels from the point wanted.
fn bicubic(x: f64) -> f64 {
    const A: f64 = -0.5;
    let x = x.abs();
    if x < 1.0 {
        ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * A
    } else {
        0.0
    }
}

/// Pillow's bilinear weight, a triangle one pixel each way.
fn bilinear(x: f64) -> f64 {
    (1.0 - x.abs()).max(0.0)
}

/// Which of Pillow's filters a photo is resized with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Bicubic,
    Bilinear,
}

impl Filter {
    fn weight(self, x: f64) -> f64 {
        match self {
            Filter::Bicubic => bicubic(x),
            Filter::Bilinear => bilinear(x),
        }
    }

    /// How far, in source pixels at the same scale, the filter reaches.
    fn support(self) -> f64 {
        match self {
            Filter::Bicubic => 2.0,
            Filter::Bilinear => 1.0,
        }
    }
}

/// For each of `to` output positions along one side, the first source
/// position it reads and the weights of the sources from there, as Pillow
/// works them out.
fn weights(from: usize, to: usize, filter: Filter) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f64 / to as f64;
    // Shrinking widens the filter so that it averages every source pixel.
    let stretch = scale.max(1.0);
    let support = filter.support() * stretch;
    (0..to)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            // Truncation, not flooring, as Pillow's C does.
            let first = ((center - support + 0.5) as i64).max(0) as usize;
            let last = ((center + support + 0.5) as i64).min(from as i64) as usize;
            let raw: Vec<f64> =
                (first..last).map(|x| filter.weight((x as f64 - center + 0.5) / stretch)).collect();
            let total: f64 = raw.iter().sum();
            let normal = if total == 0.0 { 1.0 } else { total };
            (first, raw.iter().map(|w| (w / normal) as f32).collect())
        })
        .collect()
}

/// Resamples `channels` interleaved values per pixel from `width` by
/// `height` to `to_width` by `to_height`, across and then down as Pillow
/// does. Values are not clamped, so a sharp edge may overshoot a little.
pub fn resize(
    values: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    to_width: usize,
    to_height: usize,
) -> Vec<f32> {
    resize_with(values, width, height, channels, to_width, to_height, Filter::Bicubic, &|v| v)
}

/// [`resize`] for a photo of 0..1 values held as whole 8-bit levels, as
/// Pillow resizes one: each pass ends rounded to the nearest level and held
/// to 0..1, so the model is fed what the reference helpers feed it.
pub fn resize_8bit(values: &[f32], width: usize, height: usize, to_width: usize, to_height: usize) -> Vec<f32> {
    resize_8bit_with(values, width, height, to_width, to_height, Filter::Bicubic)
}

/// [`resize_8bit`] with another of Pillow's filters.
pub fn resize_8bit_with(
    values: &[f32],
    width: usize,
    height: usize,
    to_width: usize,
    to_height: usize,
    filter: Filter,
) -> Vec<f32> {
    let level = |v: f32| (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) / 255.0;
    let whole: Vec<f32> = values.iter().map(|&v| level(v)).collect();
    resize_with(&whole, width, height, 3, to_width, to_height, filter, &level)
}

#[allow(clippy::too_many_arguments)]
fn resize_with(
    values: &[f32],
    width: usize,
    height: usize,
    channels: usize,
    to_width: usize,
    to_height: usize,
    filter: Filter,
    settle: &dyn Fn(f32) -> f32,
) -> Vec<f32> {
    assert_eq!(values.len(), width * height * channels, "buffer does not match dimensions");
    assert!(to_width > 0 && to_height > 0, "target size must be non-zero");
    let across = if to_width == width { None } else { Some(weights(width, to_width, filter)) };
    let wide: Vec<f32> = match &across {
        None => values.to_vec(),
        Some(across) => {
            let mut out = vec![0.0; height * to_width * channels];
            for y in 0..height {
                let row = &values[y * width * channels..(y + 1) * width * channels];
                for (x, (first, w)) in across.iter().enumerate() {
                    for c in 0..channels {
                        let sum: f32 = w.iter().enumerate().map(|(k, w)| w * row[(first + k) * channels + c]).sum();
                        out[(y * to_width + x) * channels + c] = settle(sum);
                    }
                }
            }
            out
        }
    };
    if to_height == height {
        return wide;
    }
    let down = weights(height, to_height, filter);
    let stride = to_width * channels;
    let mut out = vec![0.0; to_height * stride];
    for (y, (first, w)) in down.iter().enumerate() {
        let dest = &mut out[y * stride..(y + 1) * stride];
        for (k, w) in w.iter().enumerate() {
            let source = &wide[(first + k) * stride..(first + k + 1) * stride];
            for (d, s) in dest.iter_mut().zip(source) {
                *d += w * s;
            }
        }
    }
    for v in &mut out {
        *v = settle(*v);
    }
    out
}

/// The pixels `rect` (left, top, right, bottom) of `image` as 0..1 sRGB
/// values shrunk to `to_width` by `to_height` as whole 8-bit levels: the
/// same values as [`resize_8bit_with`] gives from [`srgb_values`] of the
/// cropped photo, made without copying the crop or holding the whole photo
/// as sRGB, and spread over the processors the system offers. For a large
/// photo this is several times quicker than the two steps apart.
pub fn srgb_8bit_shrunk(
    image: &LinearImage,
    rect: [usize; 4],
    to_width: usize,
    to_height: usize,
    filter: Filter,
) -> Vec<f32> {
    let [left, top, right, bottom] = rect;
    assert!(left < right && top < bottom && right <= image.width && bottom <= image.height, "rect lies outside the image");
    assert!(to_width > 0 && to_height > 0, "target size must be non-zero");
    let (width, height) = (right - left, bottom - top);
    let level = |v: f32| (v * 255.0 + 0.5).floor().clamp(0.0, 255.0) / 255.0;
    let across = (to_width != width).then(|| weights(width, to_width, filter));
    let out_width = if across.is_some() { to_width } else { width };
    // Across, row by row: each source row turned to 8-bit sRGB, then
    // resampled as `resize_with` does it, sum for sum.
    let wide = in_parallel(height, out_width * 3, &|y, out| {
        let start = (top + y) * image.width + left;
        let row: Vec<f32> = image.pixels[start..start + width].iter().flat_map(|p| p.map(|v| level(linear_to_srgb(v)))).collect();
        match &across {
            None => out.copy_from_slice(&row),
            Some(across) => {
                for (x, (first, w)) in across.iter().enumerate() {
                    for c in 0..3 {
                        let sum: f32 = w.iter().enumerate().map(|(k, w)| w * row[(first + k) * 3 + c]).sum();
                        out[x * 3 + c] = level(sum);
                    }
                }
            }
        }
    });
    if to_height == height {
        return wide;
    }
    let down = weights(height, to_height, filter);
    let stride = out_width * 3;
    in_parallel(to_height, stride, &|y, dest| {
        let (first, w) = &down[y];
        for (k, w) in w.iter().enumerate() {
            let source = &wide[(first + k) * stride..(first + k + 1) * stride];
            for (d, s) in dest.iter_mut().zip(source) {
                *d += w * s;
            }
        }
        for v in dest.iter_mut() {
            *v = level(*v);
        }
    })
}

/// `rows` rows of `stride` values, each filled by `fill` from zeros, the
/// rows shared out in bands over the processors the system offers (one,
/// with no thread started, where it offers none, as in a browser).
fn in_parallel(rows: usize, stride: usize, fill: &(dyn Fn(usize, &mut [f32]) + Sync)) -> Vec<f32> {
    let mut out = vec![0.0; rows * stride];
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(rows.max(1));
    if threads <= 1 || stride == 0 {
        for (y, row) in out.chunks_mut(stride.max(1)).enumerate() {
            fill(y, row);
        }
        return out;
    }
    let band = rows.div_ceil(threads);
    std::thread::scope(|scope| {
        for (b, chunk) in out.chunks_mut(band * stride).enumerate() {
            scope.spawn(move || {
                for (i, row) in chunk.chunks_mut(stride).enumerate() {
                    fill(b * band + i, row);
                }
            });
        }
    });
    out
}

/// Interleaved 0..1 sRGB values as a model's input: each channel measured
/// against the training photos' mean and spread, laid out channel by
/// channel (batch, channel, row, column).
pub fn normalised_planes(values: &[f32], mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let pixels = values.len() / 3;
    let mut out = vec![0.0; values.len()];
    for (i, p) in values.as_chunks::<3>().0.iter().enumerate() {
        for c in 0..3 {
            out[c * pixels + i] = (p[c] - mean[c]) / std[c];
        }
    }
    out
}

/// Python's `round`, which takes halves to the even neighbour, so that the
/// size chosen here is the one the reference helper chooses.
fn round_even(x: f64) -> f64 {
    x.round_ties_even()
}

/// The size the depth model sees a `width` by `height` photo at: shrunk so
/// that its shorter side is about `short_side` pixels, each side a whole
/// number of the model's 14-pixel patches.
pub fn depth_input_size(width: usize, height: usize, short_side: usize) -> (usize, usize) {
    const PATCH: f64 = 14.0;
    let scale = short_side as f64 / width.min(height) as f64;
    let side = |s: usize| (round_even(s as f64 * scale / PATCH) * PATCH).max(PATCH) as usize;
    (side(width), side(height))
}

/// Stretches values so that the smallest becomes 0 and the largest 1. All
/// equal, they become 0.
pub fn stretch(values: &mut [f32]) {
    let low = values.iter().copied().fold(f32::INFINITY, f32::min);
    let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (high - low).max(1e-9);
    for v in values {
        *v = (*v - low) / span;
    }
}

/// Turns a model's logits, any real numbers, into shares from 0 to 1.
pub fn sigmoid(values: &mut [f32]) {
    for v in values {
        *v = 1.0 / (1.0 + (-*v).exp());
    }
}

/// Brings a single-channel map at the model's resolution to the photo's,
/// keeping it within 0..1 where resampling overshoots at sharp edges.
pub fn to_photo_size(map: &[f32], width: usize, height: usize, to_width: usize, to_height: usize) -> Vec<f32> {
    let mut full = resize(map, width, height, 1, to_width, to_height);
    for v in &mut full {
        *v = v.clamp(0.0, 1.0);
    }
    full
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn bicubic_weights_match_pillows_kernel() {
        // a = -0.5: 1 at the sample itself, 0 at whole steps away, and
        // 0.5625 / -0.0625 half a step and a step and a half away.
        assert_eq!(bicubic(0.0), 1.0);
        assert_eq!(bicubic(1.0), 0.0);
        assert_eq!(bicubic(2.0), 0.0);
        assert!((bicubic(0.5) - 0.5625).abs() < 1e-12);
        assert!((bicubic(-1.5) + 0.0625).abs() < 1e-12);
    }

    #[test]
    fn doubling_takes_quarter_steps_with_known_weights() {
        // Enlarging 2 pixels to 4: output 1's center, at 0.75 in source
        // pixels, lies a quarter pixel from source 0's center (0.5) and
        // three quarters from source 1's (1.5); the sources beyond fall
        // outside. bicubic(0.25) = 0.8671875, bicubic(0.75) = 0.2265625,
        // total 1.09375.
        let w = weights(2, 4, Filter::Bicubic);
        assert_eq!(w[1].0, 0);
        assert_eq!(w[1].1.len(), 2);
        assert!(close(w[1].1[0], 0.8671875 / 1.09375));
        assert!(close(w[1].1[1], 0.2265625 / 1.09375));
        let out = resize(&[0.0, 1.0], 2, 1, 1, 4, 1);
        assert!(close(out[1], 0.2265625 / 1.09375));
        // Mirror images of each other.
        assert!(close(out[0], 1.0 - out[3]) && close(out[1], 1.0 - out[2]));
    }

    #[test]
    fn halving_averages_neighbouring_pairs_evenly() {
        // Shrinking 4 to 2 widens the filter twofold. Output 0's center is
        // at 1.0, so sources 0 and 1 lie a quarter of a widened step away
        // (0.8671875 each), source 2 three quarters (0.2265625) and source 3
        // one and a quarter (-0.0703125).
        let w = weights(4, 2, Filter::Bicubic);
        assert_eq!(w[0].0, 0);
        let total = 2.0 * 0.8671875 + 0.2265625 - 0.0703125;
        assert!(close(w[0].1[0], (0.8671875 / total) as f32));
        assert!(close(w[0].1[2], (0.2265625 / total) as f32));
        // A flat picture stays flat through any resize.
        let flat = vec![0.3; 7 * 5 * 3];
        for v in resize(&flat, 7, 5, 3, 3, 11) {
            assert!(close(v, 0.3));
        }
    }

    #[test]
    fn shrinking_a_part_in_one_pass_gives_the_two_steps_values_exactly() {
        // A photo of uneven values, so that every weight and rounding shows.
        let (width, height) = (97, 61);
        let rgb: Vec<u8> = (0..width * height * 3).map(|i| ((i * 7919 + i / 3 * 31) % 256) as u8).collect();
        let image = LinearImage::from_srgb8(width, height, &rgb);
        for (rect, to) in [
            ([0, 0, 97, 61], (40, 25)),
            ([10, 5, 90, 50], (33, 17)),
            // Across only, down only, and neither.
            ([3, 2, 80, 60], (20, 58)),
            ([3, 2, 80, 60], (77, 9)),
            ([3, 2, 80, 60], (77, 58)),
            // Enlarged, as a small crop is to the click model's side.
            ([50, 30, 60, 36], (64, 38)),
        ] {
            for filter in [Filter::Bilinear, Filter::Bicubic] {
                let part = image.crop(rect);
                let apart = resize_8bit_with(&srgb_values(&part), part.width, part.height, to.0, to.1, filter);
                let together = srgb_8bit_shrunk(&image, rect, to.0, to.1, filter);
                assert_eq!(apart, together, "{rect:?} to {to:?} with {filter:?}");
            }
        }
    }

    #[test]
    fn same_size_is_untouched() {
        let values: Vec<f32> = (0..12).map(|v| v as f32).collect();
        assert_eq!(resize(&values, 2, 2, 3, 2, 2), values);
    }

    #[test]
    fn channels_are_resized_apart() {
        // Red rises, green falls, blue stays: each keeps its own course.
        let values = [0.0, 1.0, 0.5, 1.0, 0.0, 0.5];
        let out = resize(&values, 2, 1, 3, 4, 1);
        for x in 0..4 {
            assert!(close(out[x * 3] + out[x * 3 + 1], 1.0));
            assert!(close(out[x * 3 + 2], 0.5));
        }
    }

    #[test]
    fn inputs_are_normalised_plane_by_plane() {
        // Two pixels: mid grey and white. Red of grey is (0.5-0.485)/0.229.
        let planes = normalised_planes(&[0.5, 0.5, 0.5, 1.0, 1.0, 1.0], IMAGENET_MEAN, IMAGENET_STD);
        assert!(close(planes[0], (0.5 - 0.485) / 0.229));
        assert!(close(planes[1], (1.0 - 0.485) / 0.229));
        assert!(close(planes[2], (0.5 - 0.456) / 0.224));
        assert!(close(planes[5], (1.0 - 0.406) / 0.225));
    }

    #[test]
    fn srgb_values_undo_linear_light() {
        let image = LinearImage::from_srgb8(1, 1, &[255, 128, 0]);
        let values = srgb_values(&image);
        assert!(close(values[0], 1.0));
        assert!((values[1] - 128.0 / 255.0).abs() < 1e-5);
        assert!(close(values[2], 0.0));
    }

    #[test]
    fn depth_size_follows_the_reference_helper() {
        // The frog: 5221 x 3480 at 518 is 777.2 x 518, 55.5 and 37 patches;
        // 55.5 rounds to the even 56.
        assert_eq!(depth_input_size(5221, 3480, 518), (784, 518));
        // 54.5 patches round down to the even 54.
        assert_eq!(depth_input_size(763, 518, 518), (756, 518));
        // Asked for a tiny size, each side keeps at least one patch.
        assert_eq!(depth_input_size(5221, 3480, 5), (14, 14));
    }

    #[test]
    fn outputs_are_stretched_or_squashed_into_shares() {
        let mut depth = [2.0, 4.0, 3.0];
        stretch(&mut depth);
        assert_eq!(depth, [0.0, 1.0, 0.5]);
        let mut flat = [5.0, 5.0];
        stretch(&mut flat);
        assert_eq!(flat, [0.0, 0.0]);
        let mut logits = [0.0, 100.0, -100.0, 2.0f32.ln()];
        sigmoid(&mut logits);
        assert!(close(logits[0], 0.5) && close(logits[1], 1.0) && close(logits[2], 0.0));
        assert!(close(logits[3], 2.0 / 3.0));
    }

    #[test]
    fn maps_at_photo_size_stay_within_shares() {
        // A hard step overshoots under bicubic; the map is held to 0..1.
        let map = [0.0, 0.0, 1.0, 1.0];
        let full = to_photo_size(&map, 4, 1, 16, 3);
        assert_eq!(full.len(), 48);
        assert!(full.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(close(full[0], 0.0) && close(full[15], 1.0));
        // Bicubic overshoots a hard step, so something was held back.
        let free = resize(&map, 4, 1, 1, 16, 3);
        assert!(free.iter().any(|v| !(0.0..=1.0).contains(v)));
    }
}
