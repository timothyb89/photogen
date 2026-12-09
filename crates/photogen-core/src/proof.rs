//! Checking a printed photo against its plan: where the references in its
//! frame are, what the model expects of every column of layers in it, and
//! what a photo shows each column to be.

use crate::calibration::{Layout, Patch, PatchKind, predict_patch};
use crate::color::{Rgb, as_viewed};
use crate::frame::PrintFile;
use crate::optics::Optics;
use crate::raster::LinearImage;
use crate::recipe::MAX_BLACK_LEVEL;

/// A reference patch runs this many times the band's width along it.
const REFERENCE_ASPECT: usize = 4;

/// How pictures of a print show where nothing is printed: white, as the
/// paper a cutout would lie on.
pub const PAPER: Rgb = [1.0; 3];

/// The print as a chart for reading a photo of it: one patch per tool
/// swatch, and reference patches spaced along the light band on every side
/// of the image. Without a frame it has no patches.
pub fn reading_layout(print: &PrintFile) -> Layout {
    let mut patches = Vec::new();
    let column_at = |x: usize, y: usize| print.column_of[y * print.width + x];
    let [left, top, right, bottom] = print.image_px;
    if left > 0 && top > 0 && right < print.width && bottom < print.height {
        // The band is whatever touches the image's left edge half-way up,
        // for as far outward as it continues.
        let middle = (top + bottom) / 2;
        let band = column_at(left - 1, middle);
        let width = (1..=left).take_while(|d| column_at(left - d, middle) == band).count();
        let length = REFERENCE_ASPECT * width;
        let along = |from: usize, to: usize| (from..to.saturating_sub(length - 1)).step_by(2 * length);
        let mut rects: Vec<[usize; 4]> = Vec::new();
        for x in along(left, right) {
            rects.push([x, top - width, x + length, top]);
            rects.push([x, bottom, x + length, bottom + width]);
        }
        for y in along(top, bottom) {
            rects.push([left - width, y, left, y + length]);
            rects.push([right, y, right + width, y + length]);
        }
        let all_band = |&[l, t, r, b]: &[usize; 4]| {
            r <= print.width && b <= print.height && (t..b).all(|y| (l..r).all(|x| column_at(x, y) == band))
        };
        let stack = &print.columns[band as usize];
        patches.extend(
            rects
                .iter()
                .filter(|rect| all_band(rect))
                .map(|&rect_px| Patch { kind: PatchKind::Reference, stack: stack.clone(), rect_px }),
        );
    }
    for &rect_px in &print.swatches_px {
        let stack = print.column(rect_px[0], rect_px[1]).to_vec();
        patches.push(Patch { kind: PatchKind::Swatch, stack, rect_px });
    }
    Layout { patches, ..dimensions(print) }
}

/// The reflectance `optics` predicts for each of the print's columns, lying
/// on a surface of reflectance `behind`. Where nothing is printed, the
/// surface itself shows.
pub fn expected(print: &PrintFile, optics: &[Optics], behind: f64) -> Vec<[f64; 3]> {
    let layout = dimensions(print);
    print
        .columns
        .iter()
        .enumerate()
        .map(|(c, column)| {
            if print.absent == Some(c as u32) {
                return [behind; 3];
            }
            let patch = Patch { kind: PatchKind::Flat, stack: column.clone(), rect_px: [0; 4] };
            predict_patch(optics, &layout, &patch, behind)
        })
        .collect()
}

/// How a print should look from above, frame and all, with its darkest
/// tone taken for black. Where nothing is printed it is white, as the
/// paper the print would lie on.
pub fn preview(print: &PrintFile, optics: &[Optics]) -> LinearImage {
    let reflectances = expected(print, optics, 0.0);
    let printed: Vec<[f64; 3]> =
        reflectances.iter().enumerate().filter(|&(c, _)| print.absent != Some(c as u32)).map(|(_, &r)| r).collect();
    let black = black_level(&printed);
    let mut colors: Vec<_> = reflectances.iter().map(|&r| as_viewed(r, black)).collect();
    if let Some(absent) = print.absent {
        colors[absent as usize] = PAPER;
    }
    LinearImage {
        width: print.width,
        height: print.height,
        pixels: print.column_of.iter().map(|&c| colors[c as usize]).collect(),
    }
}

/// What the darkest of a print's columns still reflects in its darkest
/// channel, given the reflectance of each: the level someone looking at the
/// print takes for black (see [`as_viewed`](crate::color::as_viewed)).
pub fn black_level(reflectances: &[[f64; 3]]) -> f64 {
    let least = reflectances.iter().flatten().copied().fold(f64::INFINITY, f64::min);
    if least.is_finite() { least.clamp(0.0, MAX_BLACK_LEVEL) } else { 0.0 }
}

/// The print's dimensions as a layout with no patches.
fn dimensions(print: &PrintFile) -> Layout {
    Layout {
        width: print.width,
        height: print.height,
        pixel_mm: print.pixel_mm,
        layer_height_mm: print.layer_height_mm,
        base_thickness_mm: print.base_thickness_mm,
        base: print.base,
        patches: Vec::new(),
    }
}

/// What a photo shows one of the print's columns of layers to be.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnReading {
    /// Index into the print's `columns`.
    pub column: usize,
    /// Pixels the measurement rests on: those of this column in the image
    /// with nothing else within `inset` pixels.
    pub pixels: usize,
    /// One of those pixels, for pointing at an example.
    pub example_px: [usize; 2],
    pub reflectance: [f64; 3],
}

/// Measures every column that covers enough of the part of the print
/// `within` (left, top, right, bottom), from `seen`: a photo of the print
/// flattened onto its pixel grid as reflectance.
///
/// Only pixels at least `inset` from any different column count, because
/// light bleeds sideways between neighbours and the photo is never placed
/// to the pixel. Columns with fewer than `min_px` such pixels are left out.
/// Each channel is the mean of the middle half of its values.
pub fn read_columns(print: &PrintFile, seen: &LinearImage, within: [usize; 4], inset: usize, min_px: usize) -> Vec<ColumnReading> {
    assert_eq!((seen.width, seen.height), (print.width, print.height), "the photo must be flattened onto the print's grid");
    let [left, top, right, bottom] = within;
    let column_at = |x: usize, y: usize| print.column_of[y * print.width + x];
    let mut values: Vec<[Vec<f32>; 3]> = vec![Default::default(); print.columns.len()];
    let mut example = vec![[0, 0]; print.columns.len()];
    for y in top + inset..bottom.saturating_sub(inset) {
        for x in left + inset..right.saturating_sub(inset) {
            let column = column_at(x, y);
            let alone = (y - inset..=y + inset).all(|ny| (x - inset..=x + inset).all(|nx| column_at(nx, ny) == column));
            if alone {
                let pixel = seen.pixels[y * seen.width + x];
                for c in 0..3 {
                    values[column as usize][c].push(pixel[c]);
                }
                example[column as usize] = [x, y];
            }
        }
    }
    let middle_mean = |values: &mut Vec<f32>| {
        values.sort_by(f32::total_cmp);
        let middle = &values[values.len() / 4..(values.len() * 3).div_ceil(4)];
        middle.iter().map(|&v| f64::from(v)).sum::<f64>() / middle.len() as f64
    };
    values
        .iter_mut()
        .enumerate()
        .filter(|(_, channels)| channels[0].len() >= min_px.max(1))
        .map(|(column, channels)| ColumnReading {
            column,
            pixels: channels[0].len(),
            example_px: example[column],
            reflectance: std::array::from_fn(|c| middle_mean(&mut channels[c])),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{EMPTY, PrintVolume, VolumeLayer};
    use crate::frame::{FrameConfig, FrameFilaments, frame};
    use crate::optics::{EstimateParams, estimate_optics};

    /// A framed 60 x 24 pixel print of two thin layers on a black base: the
    /// left half white over white, the right half cyan over yellow, with a
    /// 3 x 3 block of bare base in the middle of the left half.
    fn print() -> PrintFile {
        let (width, height) = (60, 24);
        let mut lower = vec![1u8; width * height];
        let mut upper = vec![1u8; width * height];
        for y in 0..height {
            for x in width / 2..width {
                (lower[y * width + x], upper[y * width + x]) = (3, 2);
            }
        }
        for y in 10..13 {
            for x in 10..13 {
                (lower[y * width + x], upper[y * width + x]) = (EMPTY, EMPTY);
            }
        }
        let layer = |thickness_mm, cells| VolumeLayer { thickness_mm, cells };
        let image = PrintVolume {
            width,
            height,
            pixel_mm: 0.4,
            layers: vec![layer(0.6, vec![0; width * height]), layer(0.08, lower), layer(0.08, upper)],
        };
        let filaments = FrameFilaments { base: 0, dark: 0, light: 1, count: 4 };
        let config = FrameConfig { outline_px: 2, band_px: 3, swatch_px: 7, layers: 2 };
        let framed = frame(&image, 1, filaments, &config).unwrap();
        let names = ["A K", "A W", "A C", "A Y"].map(String::from).to_vec();
        PrintFile::new(names, &framed.volume, 1, 0, framed.image_px, framed.swatches_px)
    }

    fn optics() -> Vec<Optics> {
        [([0.012, 0.012, 0.012], 0.3), ([0.78, 0.72, 0.70], 2.5), ([0.01, 0.41, 0.96], 5.3), ([0.92, 1.0, 0.08], 9.2)]
            .iter()
            .map(|&(color, td): &([f64; 3], f64)| estimate_optics(color, td, &EstimateParams::default()))
            .collect()
    }

    #[test]
    fn layout_has_references_on_every_side_and_a_swatch_per_tool() {
        let print = print();
        let layout = reading_layout(&print);
        let references: Vec<&Patch> = layout.patches.iter().filter(|p| p.kind == PatchKind::Reference).collect();
        let [left, top, right, bottom] = print.image_px;
        for (side, on_side) in [
            ("above", &(|p: &Patch| p.rect_px[3] == top) as &dyn Fn(&Patch) -> bool),
            ("below", &|p: &Patch| p.rect_px[1] == bottom),
            ("left", &|p: &Patch| p.rect_px[2] == left),
            ("right", &|p: &Patch| p.rect_px[0] == right),
        ] {
            assert!(references.iter().any(|p| on_side(p)), "no reference {side} the image");
        }
        for patch in &references {
            assert_eq!((patch.stack.as_slice(), patch.uniform()), (&[1u8, 1][..], Some(1)));
            let [l, t, r, b] = patch.rect_px;
            assert_eq!((r - l).min(b - t), 3);
            assert_eq!((r - l).max(b - t), 12);
        }
        let swatches: Vec<&Patch> = layout.patches.iter().filter(|p| p.kind == PatchKind::Swatch).collect();
        assert_eq!(swatches.len(), 4);
        for (tool, swatch) in swatches.iter().enumerate() {
            assert_eq!(swatch.uniform(), Some(tool));
        }
        assert_eq!((layout.base, layout.base_thickness_mm, layout.layer_height_mm), (0, 0.6, 0.08));

        // A print with no frame has nothing to read by.
        let bare = PrintFile { image_px: [0, 0, print.width, print.height], swatches_px: Vec::new(), ..print };
        assert!(reading_layout(&bare).patches.is_empty());
    }

    #[test]
    fn columns_are_read_away_from_their_edges() {
        let print = print();
        let optics = optics();
        let colors = expected(&print, &optics, 0.85);
        // A photo that shows exactly what is expected, except that every
        // pixel next to a different column is smeared to mid-gray.
        let column_at = |x: usize, y: usize| print.column_of[y * print.width + x];
        let pixels = (0..print.width * print.height)
            .map(|i| {
                let (x, y) = (i % print.width, i / print.width);
                let edge = (y.saturating_sub(1)..=(y + 1).min(print.height - 1))
                    .any(|ny| (x.saturating_sub(1)..=(x + 1).min(print.width - 1)).any(|nx| column_at(nx, ny) != column_at(x, y)));
                if edge { [0.5; 3] } else { colors[column_at(x, y) as usize].map(|v| v as f32) }
            })
            .collect();
        let seen = LinearImage { width: print.width, height: print.height, pixels };

        let readings = read_columns(&print, &seen, print.image_px, 1, 1);
        // White over white, cyan over yellow, and the centre of the bare block.
        assert_eq!(readings.len(), 3);
        for reading in &readings {
            let want = colors[reading.column];
            for c in 0..3 {
                assert!((reading.reflectance[c] - want[c]).abs() < 1e-6, "{reading:?} vs {want:?}");
            }
            let [x, y] = reading.example_px;
            assert_eq!(column_at(x, y) as usize, reading.column);
        }
        let bare = readings.iter().find(|r| print.columns[r.column].is_empty()).unwrap();
        assert_eq!(bare.pixels, 1);
        // The bare block is too small to count when more pixels are asked for.
        assert_eq!(read_columns(&print, &seen, print.image_px, 1, 2).len(), 2);
        // Only the part asked for is read: the left half holds no cyan over yellow.
        let [left, top, right, bottom] = print.image_px;
        let half = read_columns(&print, &seen, [left, top, (left + right) / 2, bottom], 1, 1);
        assert_eq!(half.len(), 2);
        assert!(half.iter().all(|r| print.columns[r.column] != [3, 2]));
        // The bare base is dark and the white stack light.
        assert!(colors[bare.column][1] < 0.1);
        // The print's black is the least that any of its columns reflects
        // in any channel: no more than the bare base does.
        let black = black_level(&colors);
        assert!(black > 0.0 && colors.iter().flatten().all(|&v| v >= black));
        assert!(colors[bare.column].iter().all(|&v| v - black < 0.01));
        assert_eq!((black_level(&[]), black_level(&[[0.5, 0.6, 0.7]])), (0.0, MAX_BLACK_LEVEL));
    }

    #[test]
    fn where_nothing_is_printed_the_paper_shows() {
        // A white stack on a black base, with its left column cut away.
        let (width, height) = (4, 2);
        let mut base = vec![0u8; width * height];
        let mut thin = vec![1u8; width * height];
        for y in 0..height {
            (base[y * width], thin[y * width]) = (EMPTY, EMPTY);
        }
        let layer = |thickness_mm, cells| VolumeLayer { thickness_mm, cells };
        let volume = PrintVolume { width, height, pixel_mm: 0.4, layers: vec![layer(0.6, base), layer(0.08, thin)] };
        let names = ["A K", "A W", "A C", "A Y"].map(String::from).to_vec();
        let print = PrintFile::new(names, &volume, 1, 0, [0, 0, width, height], Vec::new());
        let absent = print.absent.unwrap() as usize;
        let colors = expected(&print, &optics(), 0.85);
        assert_eq!(colors[absent], [0.85; 3]);
        let shown = preview(&print, &optics());
        assert_eq!((shown.pixels[0], shown.pixels[width]), (PAPER, PAPER));
        // The white stack is judged against the print's own darkest, not the paper.
        let whole = PrintFile::new(print.filaments.clone(), &PrintVolume { layers: vec![layer(0.6, vec![0; 8]), layer(0.08, vec![1; 8])], ..volume }, 1, 0, [0, 0, width, height], Vec::new());
        assert_eq!(shown.pixels[1], preview(&whole, &optics()).pixels[1]);
    }
}
