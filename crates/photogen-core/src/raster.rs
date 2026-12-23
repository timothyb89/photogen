//! A minimal linear-light image buffer. Decoding and encoding files is left
//! to the caller so this crate stays free of I/O.

use crate::color::{Rgb, linear_to_srgb, linear_to_srgb8, srgb_to_linear, srgb8_to_linear};

#[derive(Clone, Debug, PartialEq)]
pub struct LinearImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Rgb>,
}

impl LinearImage {
    /// Builds an image from tightly packed 8-bit sRGB triples.
    pub fn from_srgb8(width: usize, height: usize, rgb: &[u8]) -> Self {
        assert_eq!(rgb.len(), width * height * 3, "buffer does not match dimensions");
        let pixels = rgb.as_chunks::<3>().0.iter().map(|&p| srgb8_to_linear(p)).collect();
        Self { width, height, pixels }
    }

    /// Builds an image from tightly packed 16-bit sRGB triples, keeping the
    /// precision that measuring dark patches in a photo needs.
    pub fn from_srgb16(width: usize, height: usize, rgb: &[u16]) -> Self {
        assert_eq!(rgb.len(), width * height * 3, "buffer does not match dimensions");
        let pixels =
            rgb.as_chunks::<3>().0.iter().map(|p| p.map(|v| srgb_to_linear(f32::from(v) / 65535.0))).collect();
        Self { width, height, pixels }
    }

    pub fn to_srgb8(&self) -> Vec<u8> {
        self.pixels.iter().flat_map(|&p| linear_to_srgb8(p)).collect()
    }

    /// The image as tightly packed 16-bit sRGB triples: what
    /// [`Self::from_srgb16`] reads back value for value, so a picture kept
    /// this way is planned from as it was.
    pub fn to_srgb16(&self) -> Vec<u16> {
        self.pixels.iter().flat_map(|p| p.map(|v| (linear_to_srgb(v) * 65535.0).round() as u16)).collect()
    }

    /// The part of the image from `left`, `top` up to but not including
    /// `right`, `bottom`.
    pub fn crop(&self, [left, top, right, bottom]: [usize; 4]) -> Self {
        assert!(left < right && top < bottom && right <= self.width && bottom <= self.height, "crop lies outside the image");
        let pixels = (top..bottom).flat_map(|y| self.pixels[y * self.width + left..y * self.width + right].iter().copied()).collect();
        Self { width: right - left, height: bottom - top, pixels }
    }

    /// Resamples to a new size. Shrinking averages every source pixel that
    /// falls in each destination pixel, in linear light, so fine detail turns
    /// into the correct average color rather than aliasing. Enlarging uses
    /// the nearest source pixel.
    pub fn resize(&self, width: usize, height: usize) -> Self {
        assert!(width > 0 && height > 0, "target size must be non-zero");
        let mut pixels = vec![[0.0f32; 3]; width * height];
        if width <= self.width && height <= self.height {
            let mut counts = vec![0u32; width * height];
            for y in 0..self.height {
                let ty = y * height / self.height;
                for x in 0..self.width {
                    let target = ty * width + x * width / self.width;
                    let source = self.pixels[y * self.width + x];
                    for c in 0..3 {
                        pixels[target][c] += source[c];
                    }
                    counts[target] += 1;
                }
            }
            for (pixel, &count) in pixels.iter_mut().zip(&counts) {
                for channel in pixel.iter_mut() {
                    *channel /= count as f32;
                }
            }
        } else {
            for y in 0..height {
                let sy = y * self.height / height;
                for x in 0..width {
                    pixels[y * width + x] = self.pixels[sy * self.width + x * self.width / width];
                }
            }
        }
        Self { width, height, pixels }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_bit_values_come_back_as_they_went_in() {
        let every: Vec<u16> = (0..=u16::MAX).flat_map(|v| [v, v, v]).collect();
        let image = LinearImage::from_srgb16(256, 256, &every);
        assert!(image.to_srgb16() == every);
        // A picture that was never one of 16-bit values becomes one that
        // stays as it is from then on.
        let soft = LinearImage { width: 2, height: 1, pixels: vec![[0.123_456_7, 0.000_012_3, 0.987_654_3], [0.5, 0.25, 1.0]] };
        let kept = LinearImage::from_srgb16(2, 1, &soft.to_srgb16());
        assert_eq!(LinearImage::from_srgb16(2, 1, &kept.to_srgb16()), kept);
    }

    #[test]
    fn sixteen_bit_input_matches_eight_bit_and_resolves_finer_steps() {
        let coarse = LinearImage::from_srgb8(2, 1, &[0, 128, 255, 10, 10, 10]);
        let fine = LinearImage::from_srgb16(2, 1, &[0, 128 * 257, 65535, 10 * 257, 10 * 257, 10 * 257 + 40]);
        for c in 0..3 {
            assert!((coarse.pixels[0][c] - fine.pixels[0][c]).abs() < 1e-6);
        }
        assert_eq!(coarse.pixels[1][0], fine.pixels[1][0]);
        assert!(fine.pixels[1][2] > coarse.pixels[1][2]);
    }

    #[test]
    fn shrinking_averages_in_linear_light() {
        // A black/white checkerboard averages to 50% linear, which is sRGB 188.
        let mut rgb = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                rgb.extend([if (x + y) % 2 == 0 { 255u8 } else { 0 }; 3]);
            }
        }
        let small = LinearImage::from_srgb8(4, 4, &rgb).resize(2, 2);
        assert_eq!(small.to_srgb8(), [188u8; 12]);
    }

    #[test]
    fn uneven_shrink_covers_every_pixel() {
        let image = LinearImage { width: 7, height: 5, pixels: vec![[0.25; 3]; 35] };
        let small = image.resize(3, 2);
        assert!(small.pixels.iter().all(|p| p.iter().all(|v| (v - 0.25).abs() < 1e-6)));
    }

    #[test]
    fn cropping_keeps_the_pixels_asked_for() {
        let pixels = (0..12).map(|i| [i as f32; 3]).collect();
        let image = LinearImage { width: 4, height: 3, pixels };
        let part = image.crop([1, 1, 3, 3]);
        assert_eq!((part.width, part.height), (2, 2));
        assert_eq!(part.pixels, [[5.0; 3], [6.0; 3], [9.0; 3], [10.0; 3]]);
        assert_eq!(image.crop([0, 0, 4, 3]), image);
    }

    #[test]
    fn enlarging_repeats_pixels() {
        let image = LinearImage { width: 2, height: 1, pixels: vec![[0.0; 3], [1.0; 3]] };
        let big = image.resize(4, 2);
        assert_eq!(big.pixels[0], [0.0; 3]);
        assert_eq!(big.pixels[1], [0.0; 3]);
        assert_eq!(big.pixels[2], [1.0; 3]);
        assert_eq!(big.pixels[7], [1.0; 3]);
    }
}
