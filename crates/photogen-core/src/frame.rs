//! A surround that lets a photo of a finished print be found, evenly lit
//! and checked against its preview: a dark outline, a light band, and a
//! strip showing each tool's filament beside its number. Also the
//! description of a print that is saved beside its file, so the photo can
//! be compared with what was planned whatever changes afterwards, and a
//! way to lay several small prints out as one, so that one run of the
//! printer can try several ways of planning the same picture.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::color::{linear_to_oklab, srgb8_to_linear};
use crate::export::{EMPTY, PrintVolume, VolumeLayer};
use crate::filament::Filament;
use crate::validation::DIGITS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameConfig {
    /// Width of the dark outline, in pixels.
    pub outline_px: usize,
    /// Width of the light band between the outline and the image.
    pub band_px: usize,
    /// Side of each tool's swatch in the strip below the image.
    pub swatch_px: usize,
    /// Thin layers the surround is built up to. A relief print is mostly
    /// lower than its tallest point, and a surround that tall would wall
    /// the image in and shade its edges.
    pub layers: usize,
}

impl Default for FrameConfig {
    /// The frame at 0.4 mm pixels.
    fn default() -> Self {
        Self::for_pixel(0.4)
    }
}

/// Widths of the frame's outline and band, and the side of a swatch, in mm.
const OUTLINE_MM: f64 = 2.0;
const BAND_MM: f64 = 2.0;
const SWATCH_MM: f64 = 8.0;

impl FrameConfig {
    /// A frame of the same size on the print whatever the pixel: a finer
    /// nozzle draws it with more pixels, not narrower.
    pub fn for_pixel(pixel_mm: f64) -> Self {
        let px = |mm: f64| ((mm / pixel_mm).round() as usize).max(1);
        Self { outline_px: px(OUTLINE_MM), band_px: px(BAND_MM), swatch_px: px(SWATCH_MM), layers: 5 }
    }
}

/// The filaments a frame is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameFilaments {
    /// The base slab's filament, continued under the surround.
    pub base: usize,
    /// For the outline and the tool numbers.
    pub dark: usize,
    /// For the band.
    pub light: usize,
    /// How many tools the strip shows, starting from the first.
    pub count: usize,
}

/// How much one unit of Oklab chroma counts against a filament when the
/// darkest and lightest of a set are picked by lightness.
const NEUTRALITY_WEIGHT: f32 = 2.0;

/// The darkest and the lightest of a set of filaments, by library color.
/// Each should be neutral as well as dark or light, so that a saturated
/// yellow is not taken for white. `None` for an empty set.
pub fn neutral_extremes(set: &[Filament]) -> Option<(usize, usize)> {
    let lab: Vec<_> = set.iter().map(|f| linear_to_oklab(srgb8_to_linear(f.color))).collect();
    let chroma = |i: usize| lab[i][1].hypot(lab[i][2]);
    let whiteness = |i: &usize| lab[*i][0] - NEUTRALITY_WEIGHT * chroma(*i);
    let blackness = |i: &usize| -lab[*i][0] - NEUTRALITY_WEIGHT * chroma(*i);
    let best = |score: &dyn Fn(&usize) -> f32| (0..set.len()).max_by(|a, b| score(a).total_cmp(&score(b)));
    Some((best(&blackness)?, best(&whiteness)?))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Framed {
    pub volume: PrintVolume,
    /// Where the image sits in the framed print: left, top, right, bottom.
    pub image_px: [usize; 4],
    /// Each tool's swatch, in tool order.
    pub swatches_px: Vec<[usize; 4]>,
}

/// Surrounds a print with an outline, a band and a strip of tool swatches.
///
/// The first `base_layers` layers of `image` are its base slab, which the
/// surround continues; the rest are its thin layers.
pub fn frame(
    image: &PrintVolume,
    base_layers: usize,
    filaments: FrameFilaments,
    config: &FrameConfig,
) -> Result<Framed, Error> {
    let invalid = |why: &str| Err(Error::InvalidPrint(why.to_string()));
    let FrameFilaments { base, dark, light, count } = filaments;
    let thin = image.layers.len().saturating_sub(base_layers);
    if thin == 0 || config.layers == 0 {
        return invalid("a frame needs at least one thin layer to be drawn in");
    }
    if count == 0 || count > DIGITS.len() || base >= count || dark >= count || light >= count || dark == light {
        return invalid("a frame needs a dark and a light filament among one to nine tools");
    }
    if config.outline_px == 0 || config.band_px == 0 || config.swatch_px == 0 {
        return invalid("a frame's outline, band and swatches must have a size");
    }
    let raised = config.layers.min(thin);
    let edge = config.outline_px + config.band_px;
    let swatch = config.swatch_px;
    let glyph = (swatch * 3 / 20).max(1);
    let entry = 3 * glyph + glyph + swatch + 3 * glyph;
    if count * entry > image.width {
        return invalid("the print is too narrow for the strip of tool swatches");
    }
    let width = image.width + 2 * edge;
    let strip_top = edge + image.height + config.band_px;
    let height = strip_top + swatch + edge;
    let image_px = [edge, edge, edge + image.width, edge + image.height];

    // The surround seen from above, as a filament per pixel; `None` where
    // the image shows through.
    let mut plan: Vec<Option<u8>> = vec![Some(light as u8); width * height];
    let mut fill = |[left, top, right, bottom]: [usize; 4], value: Option<u8>| {
        for y in top..bottom {
            plan[y * width + left..y * width + right].fill(value);
        }
    };
    let outline = config.outline_px;
    for rect in [[0, 0, width, outline], [0, height - outline, width, height], [0, 0, outline, height], [width - outline, 0, width, height]] {
        fill(rect, Some(dark as u8));
    }
    fill(image_px, None);
    let mut swatches_px = Vec::with_capacity(count);
    for (tool, digit) in DIGITS.iter().enumerate().take(count) {
        let left = edge + tool * entry;
        let glyph_top = strip_top + swatch.saturating_sub(5 * glyph) / 2;
        for (row, bits) in digit.iter().enumerate() {
            for column in (0..3).filter(|column| bits & (0b100 >> column) != 0) {
                let (x, y) = (left + column * glyph, glyph_top + row * glyph);
                fill([x, y, x + glyph, y + glyph], Some(dark as u8));
            }
        }
        let rect = [left + 4 * glyph, strip_top, left + 4 * glyph + swatch, strip_top + swatch];
        fill(rect, Some(tool as u8));
        swatches_px.push(rect);
    }

    let layers = image
        .layers
        .iter()
        .enumerate()
        .map(|(z, layer)| {
            let cells = plan
                .iter()
                .enumerate()
                .map(|(i, around)| match around {
                    None => {
                        let (x, y) = (i % width - edge, i / width - edge);
                        layer.cells[y * image.width + x]
                    }
                    Some(_) if z < base_layers => base as u8,
                    Some(filament) if z - base_layers < raised => *filament,
                    Some(_) => EMPTY,
                })
                .collect();
            VolumeLayer { thickness_mm: layer.thickness_mm, cells }
        })
        .collect();
    Ok(Framed { volume: PrintVolume { width, height, pixel_mm: image.pixel_mm, layers }, image_px, swatches_px })
}

/// One of several prints laid out together in a [`sheet`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub name: String,
    /// Where it sits in the whole print: left, top, right, bottom.
    pub rect_px: [usize; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub volume: PrintVolume,
    /// Where each print sits, in the order given.
    pub panels_px: Vec<[usize; 4]>,
}

/// Lays prints out in rows of `columns`, left to right and top to bottom,
/// as one print on one base slab.
///
/// The prints must be unframed and agree on everything but their pictures:
/// filaments, pixel size, layer height and base. They are separated by
/// gutters as wide as the frame's band and built like it, of the `light`
/// filament, so that each is seen against the same surround; space left
/// over where prints differ in size is filled the same way.
pub fn sheet(prints: &[PrintFile], columns: usize, light: usize, config: &FrameConfig) -> Result<Sheet, Error> {
    let invalid = |why: &str| Err(Error::InvalidPrint(why.to_string()));
    let Some(first) = prints.first() else { return invalid("a sheet needs at least one print") };
    if columns == 0 || config.band_px == 0 || config.layers == 0 {
        return invalid("a sheet needs at least one column, and gutters with a size");
    }
    if light >= first.filaments.len() {
        return invalid("the gutters' filament is not one of the prints'");
    }
    for print in prints {
        let whole = print.image_px == [0, 0, print.width, print.height] && print.swatches_px.is_empty() && print.panels.is_empty();
        if !whole {
            return invalid("prints go on a sheet without frames of their own; export them without --frame");
        }
        if print.has_absent() {
            return invalid("a cutout cannot go on a sheet: the sheet's base would fill in what was cut away");
        }
        let alike = print.filaments == first.filaments
            && print.pixel_mm == first.pixel_mm
            && print.layer_height_mm == first.layer_height_mm
            && print.base_thickness_mm == first.base_thickness_mm
            && print.base == first.base;
        if !alike {
            return invalid("prints on one sheet must share filaments, pixel size, layer height and base");
        }
    }
    let gutter = config.band_px;
    let rows = prints.len().div_ceil(columns);
    let column_width = |c: usize| prints.iter().skip(c).step_by(columns).map(|p| p.width).max().unwrap_or(0);
    let row_height = |r: usize| prints.iter().skip(r * columns).take(columns).map(|p| p.height).max().unwrap_or(0);
    let lefts: Vec<usize> = (0..columns.min(prints.len())).scan(0, |x, c| { let left = *x; *x += column_width(c) + gutter; Some(left) }).collect();
    let tops: Vec<usize> = (0..rows).scan(0, |y, r| { let top = *y; *y += row_height(r) + gutter; Some(top) }).collect();
    let width = lefts.last().map_or(0, |&left| left + column_width(lefts.len() - 1));
    let height = tops.last().map_or(0, |&top| top + row_height(rows - 1));

    let thin = prints.iter().flat_map(|p| &p.columns).map(Vec::len).max().unwrap_or(0).max(1);
    let raised = config.layers.min(thin);
    let mut layers: Vec<VolumeLayer> = (0..thin)
        .map(|z| VolumeLayer {
            thickness_mm: first.layer_height_mm,
            cells: vec![if z < raised { light as u8 } else { EMPTY }; width * height],
        })
        .collect();
    let mut panels_px = Vec::with_capacity(prints.len());
    for (i, print) in prints.iter().enumerate() {
        let (left, top) = (lefts[i % columns], tops[i / columns]);
        panels_px.push([left, top, left + print.width, top + print.height]);
        for y in 0..print.height {
            for x in 0..print.width {
                let column = print.column(x, y);
                for (z, layer) in layers.iter_mut().enumerate() {
                    layer.cells[(top + y) * width + left + x] = column.get(z).copied().unwrap_or(EMPTY);
                }
            }
        }
    }
    if first.base_thickness_mm > 0.0 {
        layers.insert(0, VolumeLayer { thickness_mm: first.base_thickness_mm, cells: vec![first.base as u8; width * height] });
    }
    Ok(Sheet { volume: PrintVolume { width, height, pixel_mm: first.pixel_mm, layers }, panels_px })
}

/// What was printed, saved beside the print file: enough to predict the
/// print's color at every pixel with any set of measured filaments, and to
/// find the image and the tool swatches in a photo of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrintFile {
    /// "Brand Name" of each filament, in tool order.
    pub filaments: Vec<String>,
    pub width: usize,
    pub height: usize,
    pub pixel_mm: f64,
    pub layer_height_mm: f64,
    /// Zero when the print has no base slab.
    pub base_thickness_mm: f64,
    /// The base slab's filament.
    pub base: usize,
    /// Where the image sits in the print: left, top, right, bottom. The
    /// whole print when it has no frame.
    pub image_px: [usize; 4],
    /// Each tool's swatch in the frame's strip, in tool order; empty when
    /// the print has no frame.
    pub swatches_px: Vec<[usize; 4]>,
    /// The prints this one is a sheet of, if it is one; they lie within
    /// `image_px` and are judged separately.
    #[serde(default)]
    pub panels: Vec<Panel>,
    /// Every distinct column of thin layers in the print, bottom to top.
    pub columns: Vec<Vec<u8>>,
    /// Which of `columns` each pixel is, row by row from the top left.
    pub column_of: Vec<u32>,
    /// The column, empty, of pixels where nothing is printed, not even the
    /// base: those cut away around a cutout. Every other pixel stands on
    /// the base slab. `None` when the print covers its whole rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent: Option<u32>,
}

impl PrintFile {
    /// Describes `volume`, whose first layer is a base slab of filament
    /// `base` when `base_layers` is 1. Without a frame, pass the whole
    /// print as `image_px` and no swatches. A pixel with nothing in any of
    /// its layers, base included, is described as absent.
    pub fn new(
        filaments: Vec<String>,
        volume: &PrintVolume,
        base_layers: usize,
        base: usize,
        image_px: [usize; 4],
        swatches_px: Vec<[usize; 4]>,
    ) -> Self {
        let (slab, thin) = volume.layers.split_at(base_layers.min(volume.layers.len()));
        let mut columns: Vec<Vec<u8>> = Vec::new();
        let mut seen: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut absent = None;
        let column_of = (0..volume.width * volume.height)
            .map(|i| {
                let mut column: Vec<u8> = thin.iter().map(|layer| layer.cells[i]).collect();
                while column.last() == Some(&EMPTY) {
                    column.pop();
                }
                let unbased = !slab.is_empty() && slab.iter().all(|layer| layer.cells[i] == EMPTY);
                if unbased && column.is_empty() {
                    return *absent.get_or_insert_with(|| {
                        columns.push(Vec::new());
                        columns.len() as u32 - 1
                    });
                }
                *seen.entry(column).or_insert_with_key(|column| {
                    columns.push(column.clone());
                    columns.len() as u32 - 1
                })
            })
            .collect();
        Self {
            filaments,
            width: volume.width,
            height: volume.height,
            pixel_mm: volume.pixel_mm,
            layer_height_mm: thin.first().map_or(0.0, |layer| layer.thickness_mm),
            base_thickness_mm: slab.iter().map(|layer| layer.thickness_mm).sum(),
            base,
            image_px,
            swatches_px,
            panels: Vec::new(),
            columns,
            column_of,
            absent,
        }
    }

    /// Whether some of the print's rectangle is left unprinted, base and
    /// all, as around a cutout.
    pub fn has_absent(&self) -> bool {
        self.absent.is_some_and(|absent| self.column_of.contains(&absent))
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("plain data always serializes")
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        let invalid = |why: String| Error::InvalidPrint(format!("print file: {why}"));
        let file: Self = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| invalid(e.to_string()))?;
        let within = |&[left, top, right, bottom]: &[usize; 4]| left < right && top < bottom && right <= file.width && bottom <= file.height;
        let known = |&f: &u8| (f as usize) < file.filaments.len();
        let sound = file.column_of.len() == file.width * file.height
            && file.column_of.iter().all(|&c| (c as usize) < file.columns.len())
            && file.columns.iter().flatten().all(known)
            && file.base < file.filaments.len()
            && within(&file.image_px)
            && file.swatches_px.iter().all(within)
            && file.panels.iter().all(|panel| within(&panel.rect_px))
            && file.absent.is_none_or(|absent| file.columns.get(absent as usize).is_some_and(Vec::is_empty));
        if !sound {
            return Err(invalid("its pixels, columns and filaments do not agree".into()));
        }
        if !(file.pixel_mm > 0.0 && file.layer_height_mm > 0.0 && file.base_thickness_mm >= 0.0) {
            return Err(invalid("dimensions must be positive".into()));
        }
        Ok(file)
    }

    /// The thin layers at pixel `(x, y)`, bottom to top.
    pub fn column(&self, x: usize, y: usize) -> &[u8] {
        &self.columns[self.column_of[y * self.width + x] as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_as_wide_on_the_print_whatever_the_pixel() {
        assert_eq!(FrameConfig::for_pixel(0.4), FrameConfig { outline_px: 5, band_px: 5, swatch_px: 20, layers: 5 });
        assert_eq!(FrameConfig::default(), FrameConfig::for_pixel(0.4));
        assert_eq!(FrameConfig::for_pixel(0.2), FrameConfig { outline_px: 10, band_px: 10, swatch_px: 40, layers: 5 });
        let coarse = FrameConfig::for_pixel(5.0);
        assert_eq!((coarse.outline_px, coarse.band_px, coarse.swatch_px), (1, 1, 2));
    }

    /// A 60 x 8 pixel print of two thin layers on a base: filament 2
    /// throughout, with one pixel of filament 3 that stops after one layer.
    fn print() -> PrintVolume {
        let (width, height) = (60, 8);
        let mut lower = vec![2u8; width * height];
        let mut upper = vec![2u8; width * height];
        lower[0] = 3;
        upper[0] = EMPTY;
        let layer = |thickness_mm, cells| VolumeLayer { thickness_mm, cells };
        PrintVolume {
            width,
            height,
            pixel_mm: 0.4,
            layers: vec![layer(1.0, vec![0; width * height]), layer(0.08, lower), layer(0.08, upper)],
        }
    }

    const FILAMENTS: FrameFilaments = FrameFilaments { base: 0, dark: 0, light: 1, count: 4 };
    const SMALL: FrameConfig = FrameConfig { outline_px: 2, band_px: 3, swatch_px: 7, layers: 1 };

    #[test]
    fn frame_surrounds_the_image_without_changing_it() {
        let image = print();
        let framed = frame(&image, 1, FILAMENTS, &SMALL).unwrap();
        let volume = &framed.volume;
        assert_eq!((volume.width, volume.height), (60 + 10, 8 + 5 + 3 + 7 + 5));
        assert_eq!(framed.image_px, [5, 5, 65, 13]);
        assert_eq!(volume.layers.len(), 3);
        let at = |z: usize, x: usize, y: usize| volume.layers[z].cells[y * volume.width + x];
        // The image, pixel for pixel.
        assert_eq!(image.layers.len(), 3);
        for (z, layer) in image.layers.iter().enumerate() {
            for y in 0..8 {
                for x in 0..60 {
                    assert_eq!(at(z, x + 5, y + 5), layer.cells[y * 60 + x]);
                }
            }
        }
        // Outline, band and swatches stand one layer high on the base.
        assert_eq!([at(0, 0, 0), at(1, 0, 0), at(2, 0, 0)], [0, 0, EMPTY]);
        assert_eq!([at(0, 3, 3), at(1, 3, 3), at(2, 3, 3)], [0, 1, EMPTY]);
        assert_eq!([at(1, 69, 10), at(1, 30, 27), at(1, 30, 25)], [0, 0, 1]);
        assert_eq!(framed.swatches_px.len(), 4);
        for (tool, &[left, top, right, bottom]) in framed.swatches_px.iter().enumerate() {
            assert_eq!((right - left, bottom - top), (7, 7));
            assert!(top >= 13 + 3 && bottom <= volume.height - 5 && left >= 5 && right <= 65);
            assert_eq!([at(0, left, top), at(1, left, top), at(1, right - 1, bottom - 1)], [0, tool as u8, tool as u8]);
        }
        // Each tool's number is drawn in the dark filament left of its swatch.
        let [left, top, _, bottom] = framed.swatches_px[2];
        let dark = (top..bottom).flat_map(|y| (left - 4..left).map(move |x| (x, y))).filter(|&(x, y)| at(1, x, y) == 0).count();
        assert_eq!(dark, 11);
    }

    #[test]
    fn frame_refuses_what_it_cannot_draw() {
        let image = print();
        assert!(frame(&image, 3, FILAMENTS, &SMALL).is_err());
        assert!(frame(&image, 1, FrameFilaments { light: 0, ..FILAMENTS }, &SMALL).is_err());
        assert!(frame(&image, 1, FrameFilaments { count: 10, ..FILAMENTS }, &SMALL).is_err());
        assert!(frame(&image, 1, FILAMENTS, &FrameConfig { swatch_px: 20, ..SMALL }).is_err());
        assert!(frame(&image, 1, FILAMENTS, &FrameConfig { band_px: 0, ..SMALL }).is_err());
    }

    #[test]
    fn print_file_holds_every_column_and_round_trips() {
        let framed = frame(&print(), 1, FILAMENTS, &SMALL).unwrap();
        let names: Vec<String> = ["A K", "A W", "A C", "A Y"].map(String::from).to_vec();
        let file = PrintFile::new(names, &framed.volume, 1, 0, framed.image_px, framed.swatches_px.clone());
        assert_eq!((file.base_thickness_mm, file.layer_height_mm, file.pixel_mm), (1.0, 0.08, 0.4));
        // Outline, band, the two image columns, and the cyan and yellow
        // swatches (black's and white's match the outline and the band).
        let mut columns = file.columns.clone();
        columns.sort();
        assert_eq!(columns, [vec![0], vec![1], vec![2], vec![2, 2], vec![3]]);
        assert_eq!(file.column(0, 0), [0]);
        assert_eq!(file.column(5, 5), [3]);
        assert_eq!(file.column(6, 5), [2, 2]);
        let [left, top, ..] = file.swatches_px[3];
        assert_eq!(file.column(left, top), [3]);

        assert_eq!(PrintFile::from_json(&file.to_json()).unwrap(), file);
        let mut short = file.clone();
        short.column_of.pop();
        assert!(PrintFile::from_json(&short.to_json()).is_err());
        let mut unknown = file.clone();
        unknown.filaments.truncate(3);
        assert!(PrintFile::from_json(&unknown.to_json()).is_err());
        let mut outside = file.clone();
        outside.image_px[2] = 999;
        assert!(PrintFile::from_json(&outside.to_json()).is_err());
        // A file written before sheets existed has no panels.
        let old = file.to_json().replace("\"panels\":[],", "");
        assert_eq!(PrintFile::from_json(&old).unwrap(), file);
        let mut panelled = file.clone();
        panelled.panels.push(Panel { name: "all".into(), rect_px: file.image_px });
        assert_eq!(PrintFile::from_json(&panelled.to_json()).unwrap(), panelled);
        panelled.panels[0].rect_px[3] = 999;
        assert!(PrintFile::from_json(&panelled.to_json()).is_err());
    }

    #[test]
    fn a_description_says_where_nothing_is_printed() {
        // The print of two layers, with its right-hand two columns of pixels
        // cut away through the base, and a column of bare base beside them.
        let mut volume = print();
        for layer in &mut volume.layers {
            for y in 0..volume.height {
                layer.cells[y * 60 + 58..y * 60 + 60].fill(EMPTY);
            }
        }
        for layer in &mut volume.layers[1..] {
            for y in 0..volume.height {
                layer.cells[y * 60 + 57] = EMPTY;
            }
        }
        let names: Vec<String> = ["A K", "A W", "A C", "A Y"].map(String::from).to_vec();
        let file = PrintFile::new(names.clone(), &volume, 1, 0, [0, 0, 60, 8], Vec::new());
        let absent = file.absent.expect("some of it is absent");
        assert!(file.has_absent());
        assert_eq!((file.column_of[59], file.column_of[58]), (absent, absent));
        // Bare base and nothing at all are told apart, though both have no thin layers.
        assert_ne!(file.column_of[57], absent);
        assert!(file.column(57, 0).is_empty() && file.column(59, 0).is_empty());
        assert_eq!(file.column(5, 3), [2, 2]);
        assert_eq!(PrintFile::from_json(&file.to_json()).unwrap(), file);
        let mut wrong = file.clone();
        wrong.absent = Some(file.column_of[5]);
        assert!(PrintFile::from_json(&wrong.to_json()).is_err(), "an absent column has no layers");
        wrong.absent = Some(99);
        assert!(PrintFile::from_json(&wrong.to_json()).is_err());

        // A whole print says nothing of absence, so its file is as it was
        // before cutouts, and a file from before them still loads.
        let whole = PrintFile::new(names, &print(), 1, 0, [0, 0, 60, 8], Vec::new());
        assert!(whole.absent.is_none() && !whole.has_absent());
        assert!(!whole.to_json().contains("absent"));
        assert_eq!(PrintFile::from_json(&whole.to_json()).unwrap(), whole);

        // A sheet would lay its base under what was cut away.
        let error = sheet(&[file], 1, 1, &SMALL).unwrap_err().to_string();
        assert!(error.contains("cutout"), "{error}");
    }

    /// An unframed print of one stack throughout, on a 0.6 mm base.
    fn plain(width: usize, height: usize, stack: &[u8]) -> PrintFile {
        let layer = |thickness_mm, filament: u8| VolumeLayer { thickness_mm, cells: vec![filament; width * height] };
        let mut layers = vec![layer(0.6, 0)];
        layers.extend(stack.iter().map(|&f| layer(0.08, f)));
        let volume = PrintVolume { width, height, pixel_mm: 0.4, layers };
        let names = ["A K", "A W", "A C", "A Y"].map(String::from).to_vec();
        PrintFile::new(names, &volume, 1, 0, [0, 0, width, height], Vec::new())
    }

    #[test]
    fn sheet_lays_prints_out_in_rows_between_gutters() {
        // Three prints, two to a row: one two layers high, one four, and a
        // smaller one of a single layer.
        let prints = [plain(12, 4, &[2, 2]), plain(12, 4, &[3, 3, 3, 3]), plain(4, 3, &[2])];
        let config = FrameConfig { band_px: 2, layers: 3, ..SMALL };
        let sheet = sheet(&prints, 2, 1, &config).unwrap();
        let volume = &sheet.volume;
        assert_eq!((volume.width, volume.height, volume.layers.len()), (12 + 2 + 12, 4 + 2 + 3, 1 + 4));
        assert_eq!(sheet.panels_px, [[0, 0, 12, 4], [14, 0, 26, 4], [0, 6, 4, 9]]);
        assert_eq!((volume.layers[0].thickness_mm, volume.layers[1].thickness_mm), (0.6, 0.08));
        let column = |x: usize, y: usize| -> Vec<u8> { volume.layers.iter().map(|l| l.cells[y * volume.width + x]).collect() };
        // Each print as it was, on the shared base.
        assert_eq!(column(11, 3), [0, 2, 2, EMPTY, EMPTY]);
        assert_eq!(column(14, 0), [0, 3, 3, 3, 3]);
        assert_eq!(column(3, 8), [0, 2, EMPTY, EMPTY, EMPTY]);
        // Gutters, and the space the smaller print leaves, are light
        // filament as high as a frame's band.
        for (x, y) in [(12, 0), (13, 8), (3, 5), (4, 6), (11, 8), (25, 8)] {
            assert_eq!(column(x, y), [0, 1, 1, 1, EMPTY], "at {x},{y}");
        }
        // The sheet can be framed and described like any print.
        let two_tools = FrameFilaments { count: 2, ..FILAMENTS };
        let framed = frame(volume, 1, two_tools, &FrameConfig { swatch_px: 2, ..config }).unwrap();
        assert_eq!(framed.image_px, [4, 4, 30, 13]);

        assert!(super::sheet(&[], 2, 1, &config).is_err());
        assert!(super::sheet(&prints, 0, 1, &config).is_err());
        assert!(super::sheet(&prints, 2, 4, &config).is_err());
        let mut thicker = plain(6, 4, &[2]);
        thicker.base_thickness_mm = 1.0;
        assert!(super::sheet(&[prints[0].clone(), thicker], 2, 1, &config).is_err());
        let names = prints[0].filaments.clone();
        let framed_print = PrintFile::new(names, &framed.volume, 1, 0, framed.image_px, framed.swatches_px);
        assert!(super::sheet(&[framed_print], 1, 1, &config).is_err());
    }
}
