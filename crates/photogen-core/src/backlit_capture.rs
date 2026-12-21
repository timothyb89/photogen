//! Reading a photo of the backlit chart, lit from behind in a dark room.
//!
//! The chart is a black plate, so it has no edge a photo shows. Its wells
//! are what is seen, and they place it: the lit squares in the photo are
//! matched to the wells of the chart's description. Each well's light is
//! then compared with the thin white reference wells around it, which say
//! how the panel's light varies from place to place, after taking off what
//! a well of black alone reads, which is light that came some other way.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::backlit::{BacklitKind, BacklitLayout, BacklitPatch};
use crate::calibration::{BacklitMeasurement, solve};
use crate::capture::{Projection, sample};
use crate::raster::LinearImage;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BacklitReadOptions {
    /// Share of a well's width that is read, about its middle: its edges
    /// lie in the shade of the walls.
    pub core: f64,
    /// A photo value at or above this is taken as cut off at white.
    pub overexposed: f32,
    /// A pixel counts as part of a lit well when it is at least this share
    /// of the photo's brightest wells. Where the walls between wells glow
    /// brighter than that, higher shares are tried as well.
    pub lit_fraction: f64,
}

impl Default for BacklitReadOptions {
    fn default() -> Self {
        Self { core: 0.5, overexposed: 0.98, lit_fraction: 0.004 }
    }
}

/// One well as the photo shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WellReading {
    /// Mean of the well's middle, in the photo's linear values.
    pub value: [f64; 3],
    /// How uneven the well's middle is: the standard deviation of its
    /// green over its mean. A bare LED seen through a clear well is high.
    pub spread: f64,
    /// Share of the well's middle that is cut off at white.
    pub overexposed: f64,
    /// The well's light as a share of what a reference well would show in
    /// its place.
    pub relative: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct BacklitReading {
    /// One per well of the layout, in its order.
    pub wells: Vec<WellReading>,
    /// Chart pixels to photo pixels.
    pub projection: Projection,
    /// Lit squares found in the photo, and how many of them were matched
    /// to a well.
    pub wells_seen: usize,
    pub wells_matched: usize,
    /// The middle distance, in photo pixels, between a matched square and
    /// where the fit puts its well.
    pub placement_px: f64,
    /// What a well of the plate's own filament alone reads: light that did
    /// not come through a well. Taken off every well.
    pub stray: [f64; 3],
    /// The brightest reference well over the dimmest, in green.
    pub reference_range: f64,
    /// How well the other reference wells predict each one: the standard
    /// deviation of the logarithm of measured over predicted green.
    pub reference_scatter: f64,
    /// Mean of the reference wells, stray light taken off.
    pub reference: [f64; 3],
}

/// A lit square in the photo.
struct Blob {
    centre: [f64; 2],
    area: usize,
}

/// The photo's lit squares: connected areas above the lit level that are
/// about as wide as they are tall and of about one size.
fn lit_squares(photo: &LinearImage, lit_fraction: f64) -> Vec<Blob> {
    let (w, h) = (photo.width, photo.height);
    let luminance: Vec<f32> = photo.pixels.iter().map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).collect();
    // Averaged over a few pixels, so that noise in a dim well does not
    // break it into pieces.
    let radius = (w.max(h) / 700).max(1);
    let blur = |values: &[f32], along_x: bool| -> Vec<f32> {
        let mut out = vec![0.0; values.len()];
        let (lines, length) = if along_x { (h, w) } else { (w, h) };
        let at = |line: usize, i: usize| if along_x { line * w + i } else { i * w + line };
        for line in 0..lines {
            let mut sum = 0.0;
            let mut count = 0usize;
            for i in 0..length.min(radius) {
                sum += values[at(line, i)];
                count += 1;
            }
            for i in 0..length {
                if i + radius < length {
                    sum += values[at(line, i + radius)];
                    count += 1;
                }
                if i > radius {
                    sum -= values[at(line, i - radius - 1)];
                    count -= 1;
                }
                out[at(line, i)] = sum / count as f32;
            }
        }
        out
    };
    let smooth = blur(&blur(&luminance, true), false);
    let mut sorted = smooth.clone();
    let top = sorted.len() - 1 - sorted.len() / 100;
    let (_, &mut bright, _) = sorted.select_nth_unstable_by(top, f32::total_cmp);
    let level = lit_fraction as f32 * bright;

    let mut seen = vec![false; w * h];
    let mut blobs = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if seen[start] || smooth[start] < level {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut area, mut sum_x, mut sum_y) = (0usize, 0.0, 0.0);
        let (mut left, mut right, mut top, mut bottom) = (w, 0, h, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            area += 1;
            sum_x += x as f64 + 0.5;
            sum_y += y as f64 + 0.5;
            (left, right, top, bottom) = (left.min(x), right.max(x), top.min(y), bottom.max(y));
            let mut visit = |j: usize| {
                if !seen[j] && smooth[j] >= level {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < w {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - w);
            }
            if y + 1 < h {
                visit(i + w);
            }
        }
        let (across, down) = ((right - left + 1) as f64, (bottom - top + 1) as f64);
        let square = (0.7..=1.4).contains(&(across / down)) && area as f64 > 0.6 * across * down;
        if area >= 30 && square {
            blobs.push(Blob { centre: [sum_x / area as f64, sum_y / area as f64], area });
        }
    }
    let mut areas: Vec<usize> = blobs.iter().map(|b| b.area).collect();
    areas.sort_unstable();
    let middle = areas.get(areas.len() / 2).copied().unwrap_or(0) as f64;
    blobs.retain(|b| (b.area as f64) > middle / 2.5 && (b.area as f64) < middle * 2.5);
    blobs
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The middle of each point's distance to its nearest neighbour.
fn pitch(points: &[[f64; 2]]) -> f64 {
    let mut nearest: Vec<f64> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            points.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &q)| distance(p, q)).fold(f64::INFINITY, f64::min)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    nearest[nearest.len() / 2]
}

/// For each lit square, the well whose place under `projection` is nearest,
/// if within `reach` photo pixels: `(well's centre in the chart, the
/// square's centre in the photo)`.
fn matches(projection: &Projection, centres: &[[f64; 2]], squares: &[Blob], reach: f64) -> Vec<([f64; 2], [f64; 2])> {
    let placed: Vec<[f64; 2]> = centres.iter().map(|c| projection.apply(c[0], c[1])).collect();
    squares
        .iter()
        .filter_map(|square| {
            let (well, far) = placed
                .iter()
                .map(|&p| distance(p, square.centre))
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            (far <= reach).then_some((centres[well], square.centre))
        })
        .collect()
}

/// Where the chart lies in the photo, from its lit wells. The chart is
/// taken to be the right way up and roughly square to the frame.
fn place(layout: &BacklitLayout, squares: &[Blob]) -> Result<(Projection, usize, f64), Error> {
    let lost = |why: &str| Error::InvalidCapture(format!("the chart's wells could not be found in the photo: {why}"));
    let centres: Vec<[f64; 2]> = layout
        .patches
        .iter()
        .map(|p| [(p.rect_px[0] + p.rect_px[2]) as f64 / 2.0, (p.rect_px[1] + p.rect_px[3]) as f64 / 2.0])
        .collect();
    if squares.len() < 8 || centres.len() < 8 {
        return Err(lost("fewer than eight lit squares of one size are in it"));
    }
    let found: Vec<[f64; 2]> = squares.iter().map(|b| b.centre).collect();
    let step = pitch(&found);
    let scale = step / pitch(&centres);
    // The shift under which the most squares fall on wells: one square is
    // tried as each well in turn.
    let reach = 0.3 * step;
    let mut best: Option<(usize, [f64; 2])> = None;
    for square in squares.iter().take(5) {
        for well in &centres {
            let shift = [square.centre[0] - scale * well[0], square.centre[1] - scale * well[1]];
            let hits = found
                .iter()
                .filter(|&&s| centres.iter().any(|c| distance([scale * c[0] + shift[0], scale * c[1] + shift[1]], s) <= reach))
                .count();
            if best.is_none_or(|(most, _)| hits > most) {
                best = Some((hits, shift));
            }
        }
    }
    let (_, shift) = best.ok_or_else(|| lost("no lit square is in it"))?;
    let (w, h) = (layout.width as f64, layout.height as f64);
    let corner = |x: f64, y: f64| [scale * x + shift[0], scale * y + shift[1]];
    let mut projection = Projection::from_corners(w, h, &[corner(0.0, 0.0), corner(w, 0.0), corner(w, h), corner(0.0, h)])?;
    for round in 0..6 {
        let pairs = matches(&projection, &centres, squares, if round < 2 { reach } else { 0.2 * step });
        if pairs.len() < 8 {
            return Err(lost("too few lit squares fall on the chart's wells"));
        }
        projection = Projection::from_points(&pairs)?;
    }
    let pairs = matches(&projection, &centres, squares, 0.2 * step);
    let mut off: Vec<f64> = pairs.iter().map(|&(c, s)| distance(projection.apply(c[0], c[1]), s)).collect();
    off.sort_by(f64::total_cmp);
    if pairs.len() * 2 < squares.len() {
        return Err(lost("most lit squares fall between the chart's wells"));
    }
    Ok((projection, pairs.len(), off[off.len() / 2]))
}

/// A smooth surface through values at places: `1, x, y, x², xy, y²`, or
/// their mean where there are too few to bend a surface through.
fn surface(places: &[[f64; 2]], values: &[f64]) -> impl Fn([f64; 2]) -> f64 + use<> {
    let terms = |[x, y]: [f64; 2]| [1.0, x, y, x * x, x * y, y * y];
    let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
    let mut fitted = None;
    if places.len() >= 10 {
        let mut normal = vec![vec![0.0; 6]; 6];
        let mut right = vec![0.0; 6];
        for (&place, &value) in places.iter().zip(values) {
            let t = terms(place);
            for i in 0..6 {
                right[i] += t[i] * value;
                for j in 0..6 {
                    normal[i][j] += t[i] * t[j];
                }
            }
        }
        fitted = solve(normal, right);
    }
    move |place| match &fitted {
        Some(c) => terms(place).iter().zip(c).map(|(t, c)| t * c).sum(),
        None => mean,
    }
}

/// Reads a photo of the backlit chart described by `layout`.
///
/// The photo is linear, taken in a dark room with the chart lit from
/// behind, the chart's first row at the top. Where several exposures were
/// joined, values cut off in every one of them are at 1.
pub fn read_backlit(photo: &LinearImage, layout: &BacklitLayout, options: &BacklitReadOptions) -> Result<BacklitReading, Error> {
    // Light that spreads from wide lit wells can lift the walls between
    // them above the lit level, joining the wells into one area. The level
    // that parts the most wells is the one the chart is placed by.
    let mut squares = Vec::new();
    for raise in [1.0, 3.0, 10.0, 30.0, 100.0] {
        let level = options.lit_fraction * raise;
        if level > 0.5 && raise > 1.0 {
            break;
        }
        let found = lit_squares(photo, level);
        if found.len() > squares.len() {
            squares = found;
        }
    }
    let (projection, wells_matched, placement_px) = place(layout, &squares)?;

    const SAMPLES: usize = 16;
    let mut wells = Vec::with_capacity(layout.patches.len());
    for patch in &layout.patches {
        let [l, t, r, b] = patch.rect_px.map(|v| v as f64);
        let (mut sum, mut squared, mut cut, mut count) = ([0.0; 3], 0.0, 0usize, 0usize);
        for j in 0..SAMPLES {
            for i in 0..SAMPLES {
                let along = |from: f64, to: f64, k: usize| {
                    let share = 0.5 + options.core * ((k as f64 + 0.5) / SAMPLES as f64 - 0.5);
                    from + (to - from) * share
                };
                let place = projection.apply(along(l, r, i), along(t, b, j));
                let Some(pixel) = sample(photo, place) else { continue };
                for c in 0..3 {
                    sum[c] += pixel[c] as f64;
                }
                squared += (pixel[1] as f64).powi(2);
                cut += usize::from(pixel.iter().any(|&v| v >= options.overexposed));
                count += 1;
            }
        }
        if count < SAMPLES * SAMPLES / 2 {
            return Err(Error::InvalidCapture("part of the chart lies outside the photo".into()));
        }
        let n = count as f64;
        let value = sum.map(|v| v / n);
        let variance = (squared / n - value[1] * value[1]).max(0.0);
        wells.push(WellReading {
            value,
            spread: variance.sqrt() / value[1].max(1e-9),
            overexposed: cut as f64 / n,
            relative: [0.0; 3],
        });
    }

    // Light that did not come through a well: what the thickest well of
    // the plate's own filament reads.
    let plate = layout.frame as u8;
    let of_plate = |p: &BacklitPatch| p.kind == BacklitKind::Alone && p.stack.iter().all(|&f| f == plate);
    let thickest = layout.patches.iter().filter(|p| of_plate(p)).map(|p| p.stack.len()).max();
    let dark: Vec<[f64; 3]> = layout
        .patches
        .iter()
        .zip(&wells)
        .filter(|(p, _)| of_plate(p) && Some(p.stack.len()) == thickest)
        .map(|(_, w)| w.value)
        .collect();
    let stray: [f64; 3] = std::array::from_fn(|c| dark.iter().map(|v| v[c]).sum::<f64>() / dark.len().max(1) as f64);

    // The panel's light from place to place, by the reference wells.
    let at = |p: &BacklitPatch| {
        let x = (p.rect_px[0] + p.rect_px[2]) as f64 / 2.0 / layout.width as f64 - 0.5;
        let y = (p.rect_px[1] + p.rect_px[3]) as f64 / 2.0 / layout.height as f64 - 0.5;
        [x, y]
    };
    let references: Vec<([f64; 2], [f64; 3])> = layout
        .patches
        .iter()
        .zip(&wells)
        .filter(|(p, w)| p.kind == BacklitKind::Reference && w.overexposed <= 0.02)
        .map(|(p, w)| (at(p), std::array::from_fn(|c| (w.value[c] - stray[c]).max(1e-9))))
        .collect();
    if references.len() < 3 {
        return Err(Error::InvalidCapture(
            "fewer than three of the chart's reference wells can be read: the photo is too bright for them, or it is not this chart".into(),
        ));
    }
    let places: Vec<[f64; 2]> = references.iter().map(|r| r.0).collect();
    let light: [_; 3] = std::array::from_fn(|c| {
        let logs: Vec<f64> = references.iter().map(|r| r.1[c].ln()).collect();
        surface(&places, &logs)
    });
    for (patch, well) in layout.patches.iter().zip(&mut wells) {
        well.relative = std::array::from_fn(|c| (well.value[c] - stray[c]) / light[c](at(patch)).exp());
    }

    // How far the reference wells can be trusted: each against a surface
    // through the others. A chart of few, wide wells has too few for
    // that: a surface through ten of eleven swings wildly at the one left
    // out. There the wells are held against the surface through them all,
    // allowing for the freedom it used up in passing near them.
    const SURFACE_TERMS: usize = 6;
    let green: Vec<f64> = references.iter().map(|r| r.1[1].ln()).collect();
    let reference_scatter = if references.len() > 2 * SURFACE_TERMS {
        let mut squared = 0.0;
        for i in 0..references.len() {
            let others = |values: &[f64]| -> Vec<f64> { values.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &v)| v).collect() };
            let rest: Vec<[f64; 2]> = places.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &p)| p).collect();
            squared += (green[i] - surface(&rest, &others(&green))(places[i])).powi(2);
        }
        (squared / references.len() as f64).sqrt()
    } else {
        let through_all = surface(&places, &green);
        let squared: f64 = places.iter().zip(&green).map(|(&p, &v)| (v - through_all(p)).powi(2)).sum();
        let free = if references.len() >= 10 { references.len() - SURFACE_TERMS } else { references.len() - 1 };
        (squared / free.max(1) as f64).sqrt()
    };
    if reference_scatter > 0.3 {
        return Err(Error::InvalidCapture(
            "the chart's reference wells do not agree with one another: the photo may show the chart upside down, or another chart".into(),
        ));
    }
    let brightest = green.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let dimmest = green.iter().copied().fold(f64::INFINITY, f64::min);
    let reference = std::array::from_fn(|c| references.iter().map(|r| r.1[c]).sum::<f64>() / references.len() as f64);

    Ok(BacklitReading {
        wells,
        projection,
        wells_seen: squares.len(),
        wells_matched,
        placement_px,
        stray,
        reference_range: (brightest - dimmest).exp(),
        reference_scatter,
        reference,
    })
}

/// A photographed backlit chart's readings as a file, for fitting later
/// together with other charts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BacklitReadingFile {
    /// "Brand Name" of each filament, in the chart's tool order.
    pub filaments: Vec<String>,
    pub layout: BacklitLayout,
    /// Each well's light as a share of a reference well's in its place, in
    /// the layout's order.
    pub relative: Vec<[f64; 3]>,
    /// Share of each well's middle that was cut off at white.
    pub overexposed: Vec<f64>,
    /// How uneven each well's middle was.
    pub spread: Vec<f64>,
}

impl BacklitReadingFile {
    pub fn new(filaments: Vec<String>, layout: &BacklitLayout, reading: &BacklitReading) -> Self {
        Self {
            filaments,
            layout: layout.clone(),
            relative: reading.wells.iter().map(|w| w.relative).collect(),
            overexposed: reading.wells.iter().map(|w| w.overexposed).collect(),
            spread: reading.wells.iter().map(|w| w.spread).collect(),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("plain data always serializes")
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        let invalid = |why: String| Error::InvalidPrint(format!("backlit reading file: {why}"));
        let file: Self = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| invalid(e.to_string()))?;
        let wells = file.layout.patches.len();
        if [file.relative.len(), file.overexposed.len(), file.spread.len()] != [wells; 3] {
            return Err(invalid("one measurement is needed per well".into()));
        }
        let used = file.layout.patches.iter().flat_map(|p| &p.stack).map(|&f| f as usize + 1).max().unwrap_or(0);
        if file.filaments.len() < used.max(file.layout.frame + 1) {
            return Err(invalid("the chart uses more filaments than are named".into()));
        }
        if !file.relative.iter().flatten().chain(&file.overexposed).chain(&file.spread).all(|v| v.is_finite()) {
            return Err(invalid("measurements must be numbers".into()));
        }
        Ok(file)
    }

    /// Whether a well's reading is fit to measure by: not a reference, not
    /// cut off at white, and not so uneven that a bare LED shows through.
    pub fn usable(&self, well: usize) -> bool {
        self.layout.patches[well].kind != BacklitKind::Reference && self.overexposed[well] <= 0.02 && self.spread[well] <= MOST_SPREAD
    }

    /// The wells that are fit to measure by, with their patches.
    pub fn measurements(&self) -> Vec<BacklitMeasurement> {
        (0..self.layout.patches.len())
            .filter(|&i| self.usable(i))
            .map(|i| BacklitMeasurement { patch: self.layout.patches[i].clone(), relative: self.relative[i] })
            .collect()
    }
}

/// A well more uneven than this is left out of a fit: the light in it is
/// not one stack's.
pub const MOST_SPREAD: f64 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlit::{BacklitConfig, BacklitSet, chart};
    use crate::optics::{EstimateParams, Optics, estimate_optics};

    /// Black, white, cyan and yellow. The black passes nothing even as one
    /// layer, so that its well reads only stray light.
    fn optics() -> Vec<Optics> {
        let params = EstimateParams::default();
        let black = Optics { k: [80.0; 3], s: [1.0; 3], split: [0.0; 3] };
        let rest = [([0.78, 0.72, 0.70], 2.5), ([0.01, 0.41, 0.96], 5.3), ([0.92, 1.0, 0.08], 9.2)];
        std::iter::once(black).chain(rest.iter().map(|&(color, td)| estimate_optics(color, td, &params))).collect()
    }

    /// The chart as a camera would see it lit from behind: each well shows
    /// what its stack passes under light that is brighter to one side,
    /// with a little stray light everywhere, and the photo is larger than
    /// the chart, shifted and slightly keystoned.
    fn photographed(layout: &BacklitLayout, optics: &[Optics], stray: f32, flip: bool) -> LinearImage {
        let (w, h) = (layout.width * 3 + 120, layout.height * 3 + 90);
        let (cw, ch) = (layout.width as f64, layout.height as f64);
        let corners = [[50.0, 40.0], [w as f64 - 62.0, 46.0], [w as f64 - 50.0, h as f64 - 38.0], [58.0, h as f64 - 44.0]];
        let back = Projection::from_corners(cw, ch, &corners).unwrap().inverse();
        let passes: Vec<[f64; 3]> = layout.patches.iter().map(|p| layout.passage(optics, p).t()).collect();
        let pixels = (0..w * h)
            .map(|i| {
                let (x, y) = if flip { (w - 1 - i % w, h - 1 - i / w) } else { (i % w, i / w) };
                let [u, v] = back.apply(x as f64 + 0.5, y as f64 + 0.5);
                let well = layout.patches.iter().position(|p| {
                    u >= p.rect_px[0] as f64 && u < p.rect_px[2] as f64 && v >= p.rect_px[1] as f64 && v < p.rect_px[3] as f64
                });
                let light = 1.6 * (1.0 + 0.5 * (u / cw - 0.5) - 0.3 * (v / ch - 0.5).powi(2));
                match well {
                    Some(well) => passes[well].map(|t| (t * light) as f32 + stray),
                    None => [stray; 3],
                }
            })
            .collect();
        LinearImage { width: w, height: h, pixels }
    }

    #[test]
    fn a_photo_of_the_chart_reads_back_what_each_well_passes() {
        let chart = chart(4, 0, 1, &BacklitConfig::default()).unwrap();
        let layout = &chart.layout;
        let optics = optics();
        let photo = photographed(layout, &optics, 0.0005, false);
        let reading = read_backlit(&photo, layout, &BacklitReadOptions::default()).unwrap();
        assert!(reading.placement_px < 1.0, "{}", reading.placement_px);
        assert!(reading.wells_matched + 6 >= reading.wells_seen && reading.wells_matched > 80, "{reading:?}");
        assert!(reading.reference_scatter < 0.01 && reading.reference_range > 1.3, "{}", reading.reference_scatter);
        assert!(reading.stray.iter().all(|&v| (v - 0.0005).abs() < 0.0002), "{:?}", reading.stray);
        let reference = layout.patches.iter().find(|p| p.kind == BacklitKind::Reference).unwrap();
        let white = layout.passage(&optics, reference).t();
        for (patch, well) in layout.patches.iter().zip(&reading.wells) {
            let passed = layout.passage(&optics, patch).t();
            for c in 0..3 {
                let expected = passed[c] / white[c];
                assert!((well.relative[c] - expected).abs() < 0.02 * expected + 0.002, "{patch:?} {:?} {expected}", well.relative);
            }
        }
    }

    #[test]
    fn the_thick_chart_is_read_from_the_middles_of_its_wide_wells() {
        let config = BacklitConfig { set: BacklitSet::Thick, patch_px: 40, ..BacklitConfig::default() };
        let chart = chart(4, 0, 1, &config).unwrap();
        let layout = &chart.layout;
        let optics = optics();
        let photo = photographed(layout, &optics, 0.0005, false);
        // A quarter of each well's width, as for a check that its middle
        // is clear of the walls' shade.
        let reading = read_backlit(&photo, layout, &BacklitReadOptions { core: 0.25, ..BacklitReadOptions::default() }).unwrap();
        assert!(reading.placement_px < 1.0, "{}", reading.placement_px);
        assert!(reading.stray.iter().all(|&v| (v - 0.0005).abs() < 0.0002), "{:?}", reading.stray);
        let reference = layout.patches.iter().find(|p| p.kind == BacklitKind::Reference).unwrap();
        let white = layout.passage(&optics, reference).t();
        for (patch, well) in layout.patches.iter().zip(&reading.wells) {
            let passed = layout.passage(&optics, patch).t();
            for c in 0..3 {
                let expected = passed[c] / white[c];
                assert!((well.relative[c] - expected).abs() < 0.02 * expected + 0.002, "{patch:?} {:?} {expected}", well.relative);
            }
        }
    }

    #[test]
    fn a_chart_whose_walls_glow_is_still_placed_by_its_wells() {
        let config = BacklitConfig { set: BacklitSet::Thick, patch_px: 40, ..BacklitConfig::default() };
        let chart = chart(4, 0, 1, &config).unwrap();
        let layout = &chart.layout;
        // Stray light over the whole plate at 2% of the light behind it:
        // well above the usual lit level, so that level alone sees the
        // chart as one lit area.
        let photo = photographed(layout, &optics(), 0.02, false);
        assert!(lit_squares(&photo, BacklitReadOptions::default().lit_fraction).len() < 8);
        let reading = read_backlit(&photo, layout, &BacklitReadOptions::default()).unwrap();
        assert!(reading.placement_px < 1.0, "{}", reading.placement_px);
        assert!(reading.wells_matched >= 11, "{}", reading.wells_matched);
    }

    #[test]
    fn eleven_reference_wells_that_differ_a_little_are_not_taken_for_another_chart() {
        let config = BacklitConfig { set: BacklitSet::Thick, patch_px: 40, ..BacklitConfig::default() };
        let chart = chart(4, 0, 1, &config).unwrap();
        let layout = &chart.layout;
        let mut photo = photographed(layout, &optics(), 0.0005, false);
        // The light falls off toward the edges, and every other reference
        // well is 15% brighter, as an LED showing through one would make it.
        let (w, h) = (photo.width as f32, photo.height as f32);
        for (i, pixel) in photo.pixels.iter_mut().enumerate() {
            let (x, y) = ((i % photo.width) as f32 / w - 0.5, (i / photo.width) as f32 / h - 0.5);
            *pixel = pixel.map(|v| v * (1.0 - 1.2 * (x * x + y * y)));
        }
        let mut odd = false;
        for patch in layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference) {
            odd = !odd;
            if odd {
                // The well as the photo shows it, three photo pixels to
                // one of the chart's, a little askew.
                let [l, t, r, b] = patch.rect_px.map(|v| v * 3);
                for y in t + 40..b + 46 {
                    for x in l + 50..r + 70 {
                        let pixel = &mut photo.pixels[y * photo.width + x];
                        *pixel = pixel.map(|v| v * 1.15);
                    }
                }
            }
        }
        let reading = read_backlit(&photo, layout, &BacklitReadOptions::default()).unwrap();
        assert!(reading.reference_scatter > 0.03 && reading.reference_scatter < 0.2, "{}", reading.reference_scatter);
    }

    #[test]
    fn a_reading_goes_to_a_file_and_back_without_its_unusable_wells() {
        let chart = chart(4, 0, 1, &BacklitConfig::default()).unwrap();
        let layout = &chart.layout;
        let mut photo = photographed(layout, &optics(), 0.0, false);
        // Thin clear wells cut off at white, as a short exposure would be
        // needed to hold.
        for pixel in &mut photo.pixels {
            *pixel = pixel.map(|v| v.min(1.0));
        }
        let reading = read_backlit(&photo, layout, &BacklitReadOptions::default()).unwrap();
        let names = ["Black", "White", "Cyan", "Yellow"].map(String::from).to_vec();
        let file = BacklitReadingFile::new(names.clone(), layout, &reading);
        let back = BacklitReadingFile::from_json(&file.to_json()).unwrap();
        assert_eq!((&back.filaments, &back.layout), (&file.filaments, &file.layout));
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        assert!(close(back.relative.as_flattened(), file.relative.as_flattened()));
        assert!(close(&back.overexposed, &file.overexposed) && close(&back.spread, &file.spread));
        let cut = reading.wells.iter().filter(|w| w.overexposed > 0.02).count();
        let references = layout.patches.iter().filter(|p| p.kind == BacklitKind::Reference).count();
        assert!(cut > 0, "the test's light should cut some wells off");
        assert_eq!(back.measurements().len(), layout.patches.len() - references - cut);
        let short = BacklitReadingFile { filaments: names[..2].to_vec(), ..file };
        assert!(BacklitReadingFile::from_json(&short.to_json()).is_err());
    }

    #[test]
    fn a_photo_that_is_not_the_chart_is_refused() {
        let chart = chart(4, 0, 1, &BacklitConfig::default()).unwrap();
        let layout = &chart.layout;
        let dark = LinearImage { width: 300, height: 200, pixels: vec![[0.001; 3]; 300 * 200] };
        assert!(read_backlit(&dark, layout, &BacklitReadOptions::default()).is_err());
        let upside_down = photographed(layout, &optics(), 0.0005, true);
        assert!(read_backlit(&upside_down, layout, &BacklitReadOptions::default()).is_err());
    }
}
