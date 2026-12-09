//! Color conversions: sRGB transfer function, hex parsing, and Oklab.
//!
//! Everything optical is computed in linear sRGB; Oklab is used only to
//! measure perceptual distance between colors.

use crate::Error;

/// Linear-light sRGB triple.
pub type Rgb = [f32; 3];
/// Oklab triple (L, a, b). L is 0 for black and 1 for white.
pub type Lab = [f32; 3];

pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

pub fn srgb8_to_linear(c: [u8; 3]) -> Rgb {
    c.map(|v| srgb_to_linear(v as f32 / 255.0))
}

pub fn linear_to_srgb8(c: Rgb) -> [u8; 3] {
    c.map(|v| (linear_to_srgb(v) * 255.0).round() as u8)
}

/// Parses `#rrggbb` (the leading `#` is optional).
pub fn parse_hex(s: &str) -> Result<[u8; 3], Error> {
    let digits = s.trim().trim_start_matches('#');
    let bad = || Error::InvalidColor(s.to_string());
    if digits.len() != 6 || !digits.is_ascii() {
        return Err(bad());
    }
    let mut out = [0u8; 3];
    for (i, channel) in out.iter_mut().enumerate() {
        *channel = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

pub fn to_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn linear_to_oklab(c: Rgb) -> Lab {
    let [r, g, b] = c.map(|v| v.max(0.0));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn oklab_to_linear(c: Lab) -> Rgb {
    let l = (c[0] + 0.396_337_78 * c[1] + 0.215_803_76 * c[2]).powi(3);
    let m = (c[0] - 0.105_561_346 * c[1] - 0.063_854_17 * c[2]).powi(3);
    let s = (c[0] - 0.089_484_18 * c[1] - 1.291_485_5 * c[2]).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// A reflectance as someone looking at the print sees it, where
/// `black_level` is the reflectance the print's darkest tone has in common
/// with everything else on it.
///
/// Measured against white paper, even black filament reflects several
/// percent, most of it off the surface. Shown literally on a screen that is
/// a washed-out dark gray, but eyes and cameras take the darkest thing in
/// view for black: a print judged in the hand matched this rendering far
/// better than its measured colors.
pub fn as_viewed(reflectance: [f64; 3], black_level: f64) -> Rgb {
    reflectance.map(|v| ((v - black_level) / (1.0 - black_level)).max(0.0) as f32)
}

pub fn dist2(a: Lab, b: Lab) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// Oklab color difference scaled by 100, so roughly 2 is a just-noticeable
/// difference between adjacent flat patches.
pub fn delta_e(a: Lab, b: Lab) -> f32 {
    100.0 * dist2(a, b).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        assert_eq!(parse_hex("#08abFB").unwrap(), [0x08, 0xab, 0xfb]);
        assert_eq!(parse_hex("ffffff").unwrap(), [255, 255, 255]);
        assert_eq!(to_hex([8, 171, 251]), "#08abfb");
        assert!(parse_hex("#fff").is_err());
        assert!(parse_hex("#gggggg").is_err());
    }

    #[test]
    fn oklab_reference_points() {
        let white = linear_to_oklab([1.0, 1.0, 1.0]);
        assert!((white[0] - 1.0).abs() < 1e-3 && white[1].abs() < 1e-3 && white[2].abs() < 1e-3);
        assert_eq!(linear_to_oklab([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn oklab_round_trip() {
        for c in [[0.2, 0.5, 0.9], [1.0, 0.0, 0.0], [0.01, 0.02, 0.03]] {
            let back = oklab_to_linear(linear_to_oklab(c));
            for i in 0..3 {
                assert!((back[i] - c[i]).abs() < 1e-3, "{c:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn srgb_round_trip() {
        for v in [0u8, 1, 17, 128, 254, 255] {
            assert_eq!(linear_to_srgb8(srgb8_to_linear([v; 3])), [v; 3]);
        }
    }
}
