//! Reading a calibration chart back from a photo.
//!
//! The photo is expected to show the chart from above, lying on white paper
//! that extends past it on every side. The paper does two jobs: its
//! brightness around the chart shows how the lighting varies across the
//! frame, and its known reflectance turns pixel values into reflectances.
//! Inside the chart, patches printed identically (bare light backing, in
//! every row that has it) show how the lighting varies where there is no
//! paper to go by.

use crate::Error;
use crate::calibration::{Layout, PatchMeasurement, solve};
use crate::color::Rgb;
use crate::raster::LinearImage;

/// Where the chart's outer corners appear in the photo, in pixels: top-left,
/// top-right, bottom-right, bottom-left of the chart as laid out (its first
/// row at the top), whichever way up it was photographed.
pub type Corners = [[f64; 2]; 4];

/// Maps chart coordinates (in chart pixels) to photo coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    h: [f64; 8],
}

impl Projection {
    /// The perspective mapping that takes a `width` x `height` rectangle's
    /// corners onto `corners`.
    pub fn from_corners(width: f64, height: f64, corners: &Corners) -> Result<Self, Error> {
        let from = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
        let mut a = Vec::with_capacity(8);
        let mut b = Vec::with_capacity(8);
        for ([x, y], [u, v]) in from.into_iter().zip(*corners) {
            a.push(vec![x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y]);
            b.push(u);
            a.push(vec![0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y]);
            b.push(v);
        }
        let h = solve(a, b).ok_or_else(|| Error::InvalidCapture("the chart corners do not form a quadrilateral".into()))?;
        Ok(Self { h: h.try_into().expect("eight unknowns") })
    }

    /// The perspective mapping that best takes each first point onto its
    /// second, for four pairs or more: `(chart, photo)`.
    pub fn from_points(pairs: &[([f64; 2], [f64; 2])]) -> Result<Self, Error> {
        let degenerate = || Error::InvalidCapture("the matched points do not fix where the chart lies".into());
        if pairs.len() < 4 {
            return Err(degenerate());
        }
        // Both sides are brought to about one unit, so that the products
        // below stay well within what the solver can tell apart.
        let largest = |side: usize| {
            let each = pairs.iter().flat_map(|p| if side == 0 { p.0 } else { p.1 });
            each.map(f64::abs).fold(1.0, f64::max)
        };
        let (a, b) = (largest(0), largest(1));
        let mut normal = vec![vec![0.0; 8]; 8];
        let mut right = vec![0.0; 8];
        for &([x, y], [u, v]) in pairs {
            let (x, y, u, v) = (x / a, y / a, u / b, v / b);
            for (row, target) in [([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u), ([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y], v)] {
                for i in 0..8 {
                    right[i] += row[i] * target;
                    for j in 0..8 {
                        normal[i][j] += row[i] * row[j];
                    }
                }
            }
        }
        let h = solve(normal, right).ok_or_else(degenerate)?;
        if h.iter().any(|v| !v.is_finite()) {
            return Err(degenerate());
        }
        let scale = [b / a, b / a, b, b / a, b / a, b, 1.0 / a, 1.0 / a];
        Ok(Self { h: std::array::from_fn(|i| h[i] * scale[i]) })
    }

    /// The mapping back from photo coordinates to chart coordinates.
    pub fn inverse(&self) -> Self {
        let h = &self.h;
        let m = [[h[0], h[1], h[2]], [h[3], h[4], h[5]], [h[6], h[7], 1.0]];
        let cofactor = |r: usize, c: usize| {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
        };
        // The adjugate is the inverse up to scale, which a projection ignores;
        // dividing by its last entry restores the form with a final 1.
        let scale = cofactor(2, 2);
        let entry = |i: usize| cofactor(i % 3, i / 3) / scale;
        Self { h: std::array::from_fn(entry) }
    }

    pub fn apply(&self, x: f64, y: f64) -> [f64; 2] {
        let h = &self.h;
        let w = h[6] * x + h[7] * y + 1.0;
        [(h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w]
    }
}

/// Bilinear sample of an image at a fractional pixel position, where pixel
/// centres are at half-integers. `None` outside the image.
pub(crate) fn sample(image: &LinearImage, position: [f64; 2]) -> Option<Rgb> {
    let (x, y) = (position[0] - 0.5, position[1] - 0.5);
    if !(x >= 0.0 && y >= 0.0 && x <= (image.width - 1) as f64 && y <= (image.height - 1) as f64) {
        return None;
    }
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(image.width - 1), (y0 + 1).min(image.height - 1));
    let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let at = |x: usize, y: usize| image.pixels[y * image.width + x];
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    Some(std::array::from_fn(|i| {
        (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy
    }))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptureOptions {
    /// Reflectance assumed for the paper the chart lies on.
    pub paper_reflectance: f64,
    /// The band of paper used as the lighting reference starts and ends this
    /// far outside the chart's edge, in mm. It starts clear of the shadow the
    /// print casts.
    pub paper_band_mm: [f64; 2],
    /// Fraction of each patch's width, centred, that is sampled. The rest is
    /// skipped because light bleeds sideways between neighbouring patches.
    pub patch_core: f64,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self { paper_reflectance: 0.85, paper_band_mm: [8.0, 16.0], patch_core: 0.5 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartReading {
    pub measurements: Vec<PatchMeasurement>,
    /// Ratio of the dimmest to the brightest lighting across the chart: 1 is
    /// perfectly even.
    pub evenness: f64,
    /// Typical pixel-to-pixel variation within a patch, as a fraction of
    /// paper white. High values mean texture, glare or a misplaced grid.
    pub patch_noise: f64,
    /// The paper reflectance the measurements are scaled by. Lower than the
    /// one asked for when that would make a patch brighter than any real
    /// surface, which means the paper is darker than assumed.
    pub paper_reflectance: f64,
    /// Patches with parts at the photo's maximum brightness. Their true
    /// brightness is lost, so they read too dark, and when they are the
    /// white references every other patch reads too bright.
    pub overexposed_patches: usize,
    /// Share of the paper samples at the photo's maximum brightness.
    pub overexposed_paper: f64,
    /// The light the measurements were corrected for.
    pub light: Light,
}

/// How brightly each part of a chart was lit in a photo, on the scale that
/// turns the photo's values into reflectance.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    lighting: Lighting,
    /// Reflectance of a surface as bright as the lighting model's unit.
    scale: f64,
}

/// Photo samples averaged per side of a chart pixel when a whole photo is
/// flattened.
const FLATTEN_SAMPLES: usize = 3;

impl Light {
    /// The photo resampled onto the chart's own pixel grid as reflectance:
    /// what `read_chart` measures for patches, for every pixel. Pixels the
    /// photo does not cover are black.
    pub fn flatten(&self, photo: &LinearImage, corners: &Corners, layout: &Layout) -> Result<LinearImage, Error> {
        let projection = Projection::from_corners(layout.width as f64, layout.height as f64, corners)?;
        let n = FLATTEN_SAMPLES;
        let mut pixels = Vec::with_capacity(layout.width * layout.height);
        for y in 0..layout.height {
            for x in 0..layout.width {
                let mut sum = [0.0f32; 3];
                let mut count = 0;
                for iy in 0..n {
                    for ix in 0..n {
                        let position = [x as f64 + (ix as f64 + 0.5) / n as f64, y as f64 + (iy as f64 + 0.5) / n as f64];
                        if let Some(value) = sample(photo, projection.apply(position[0], position[1])) {
                            for c in 0..3 {
                                sum[c] += value[c];
                            }
                            count += 1;
                        }
                    }
                }
                let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                pixels.push(std::array::from_fn(|c| {
                    if count == 0 { 0.0 } else { (f64::from(sum[c]) / f64::from(count) / self.lighting.at(c, cx, cy) * self.scale) as f32 }
                }));
            }
        }
        Ok(LinearImage { width: layout.width, height: layout.height, pixels })
    }
}

/// A photo cannot record anything brighter than this (1 is the file's
/// maximum); values at it have been cut off.
const CEILING: f32 = 0.999;
/// A patch counts as overexposed when more than this share of it is cut
/// off, which leaves room for a glint of glare.
const OVEREXPOSED_SHARE: f64 = 0.02;

/// Sample positions per side within a patch, at least and at most; in
/// between, about one per photo pixel, so a sharp, noisy photo is averaged
/// rather than sparsely sampled.
const PATCH_SAMPLES: [usize; 2] = [12, 48];
/// Sample positions along each side of the paper band.
const BAND_SAMPLES: usize = 40;

/// Paper samples that differ from the fitted lighting by more than this
/// factor are taken to be shadow or something lying on the paper, and
/// ignored.
const PAPER_OUTLIER: f64 = 0.85;

/// No patch is allowed to measure brighter than this. Plastic that seems to
/// is being compared with paper darker than assumed.
const MAX_REFLECTANCE: f64 = 0.98;

/// A first, rough model of the light: a quadratic surface through the
/// paper's green channel. It serves to weed out paper samples that are in
/// shadow or covered, and to tell which patches of the chart are bright.
struct RoughLight {
    centre: [f64; 2],
    scale: f64,
    coefficients: [f64; 6],
}

impl RoughLight {
    fn terms(&self, position: [f64; 2]) -> [f64; 6] {
        let (x, y) = ((position[0] - self.centre[0]) / self.scale, (position[1] - self.centre[1]) / self.scale);
        [1.0, x, y, x * x, x * y, y * y]
    }

    fn at(&self, position: [f64; 2]) -> f64 {
        self.terms(position).iter().zip(&self.coefficients).map(|(t, c)| t * c).sum()
    }

    fn refit(&mut self, paper: &[([f64; 2], Rgb)]) -> Option<()> {
        let mut a = vec![vec![0.0; 6]; 6];
        let mut b = vec![0.0; 6];
        for &(position, value) in paper {
            let row = self.terms(position);
            for i in 0..6 {
                for j in 0..6 {
                    a[i][j] += row[i] * row[j];
                }
                b[i] += row[i] * f64::from(value[1]);
            }
        }
        self.coefficients = solve(a, b)?.try_into().expect("six unknowns");
        Some(())
    }

    /// Fits the surface to paper samples around a `width` x `height` chart,
    /// dropping from `paper` the samples that turn out not to be evenly lit
    /// paper.
    fn fit(width: f64, height: f64, paper: &mut Vec<([f64; 2], Rgb)>) -> Option<Self> {
        let mut light = Self { centre: [width / 2.0, height / 2.0], scale: width.max(height), coefficients: [0.0; 6] };
        for _ in 0..3 {
            light.refit(paper)?;
            paper.retain(|&(p, v)| {
                let ratio = f64::from(v[1]) / light.at(p);
                ratio > PAPER_OUTLIER && ratio < 1.0 / PAPER_OUTLIER && v.iter().all(|&c| c > 0.0)
            });
        }
        light.refit(paper)?;
        Some(light)
    }
}

/// Something of constant reflectance seen at a known place: paper, or a
/// patch of the chart that is printed identically in several places.
struct Reference {
    position: [f64; 2],
    value: [f64; 3],
    /// Which set of identical patches this is one of; `None` for paper. The
    /// reflectance of each set relative to paper is unknown and fitted.
    group: Option<usize>,
}

/// How much a patch of the chart counts for against one paper sample: it is
/// the average of far more pixels.
const REFERENCE_WEIGHT: f64 = 10.0;

/// How far the lighting surface may stray from its samples to stay smooth.
const SMOOTHING: f64 = 1e-3;

/// A set of identical patches is used as a lighting reference only if it
/// reflects at least this much, relative to paper, in every channel: dark
/// patches show glare more than they show the light.
const REFERENCE_MIN: f64 = 0.5;

/// How the light falls across the chart, per channel: a smooth surface (a
/// quadratic trend plus a thin-plate spline, through the logarithm of the
/// brightness) fitted to the paper around the chart and to the identical
/// patches within it. Desk lighting pools under lamps and is crossed by soft
/// shadows, which neither a plane nor a quadratic follows closely enough.
#[derive(Clone, Debug, PartialEq)]
struct Lighting {
    scale: f64,
    knots: Vec<[f64; 2]>,
    weights: [Vec<f64>; 3],
    trend: [[f64; 6]; 3],
}

impl Lighting {
    fn kernel(a: [f64; 2], b: [f64; 2]) -> f64 {
        let r2 = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
        if r2 > 0.0 { 0.5 * r2 * r2.ln() } else { 0.0 }
    }

    fn trend_terms([x, y]: [f64; 2]) -> [f64; 6] {
        [1.0, x, y, x * x, x * y, y * y]
    }

    fn fit(scale: f64, references: &[Reference]) -> Option<Self> {
        let n = references.len();
        let groups = references.iter().filter_map(|r| r.group).max().map_or(0, |g| g + 1);
        let knots: Vec<[f64; 2]> = references.iter().map(|r| r.position.map(|v| v / scale)).collect();
        // Unknowns: a spline weight per reference, the trend, and each
        // group's brightness relative to paper.
        let size = n + 6 + groups;
        let mut matrix = vec![vec![0.0; size]; size];
        for i in 0..n {
            for j in 0..n {
                matrix[i][j] = Self::kernel(knots[i], knots[j]);
            }
            let weight = if references[i].group.is_some() { REFERENCE_WEIGHT } else { 1.0 };
            matrix[i][i] += SMOOTHING / weight;
            let mut side: Vec<(usize, f64)> =
                Self::trend_terms(knots[i]).iter().enumerate().map(|(t, &v)| (n + t, v)).collect();
            side.extend(references[i].group.map(|g| (n + 6 + g, 1.0)));
            for (column, value) in side {
                matrix[i][column] = value;
                matrix[column][i] = value;
            }
        }
        let mut weights: [Vec<f64>; 3] = Default::default();
        let mut trend = [[0.0; 6]; 3];
        for c in 0..3 {
            let mut target = vec![0.0; size];
            for (t, r) in target.iter_mut().zip(references) {
                *t = r.value[c].ln();
            }
            let solution = solve(matrix.clone(), target)?;
            weights[c] = solution[..n].to_vec();
            trend[c].copy_from_slice(&solution[n..n + 6]);
        }
        Some(Self { scale, knots, weights, trend })
    }

    fn at(&self, channel: usize, x: f64, y: f64) -> f64 {
        let position = [x / self.scale, y / self.scale];
        let trend: f64 = Self::trend_terms(position).iter().zip(&self.trend[channel]).map(|(t, c)| t * c).sum();
        let spline: f64 =
            self.knots.iter().zip(&self.weights[channel]).map(|(&k, w)| w * Self::kernel(position, k)).sum();
        (trend + spline).exp()
    }
}

/// Mean of the middle half of the values, which shrugs off specks and glints.
fn interquartile_mean(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    let quarter = values.len() / 4;
    let middle = &values[quarter..values.len() - quarter];
    middle.iter().sum::<f32>() / middle.len() as f32
}

/// Measures the reflectance of every patch of a chart in a photo of it.
pub fn read_chart(
    photo: &LinearImage,
    corners: &Corners,
    layout: &Layout,
    options: &CaptureOptions,
) -> Result<ChartReading, Error> {
    let invalid = |why: &str| Error::InvalidCapture(why.to_string());
    let (width, height) = (layout.width as f64, layout.height as f64);
    let projection = Projection::from_corners(width, height, corners)?;

    // Photo pixels per chart pixel, to decide how densely to sample.
    let (origin, step) = (projection.apply(width / 2.0, height / 2.0), projection.apply(width / 2.0 + 1.0, height / 2.0));
    let resolution = (step[0] - origin[0]).hypot(step[1] - origin[1]);

    // The paper, sampled in a band around the chart. Each sample averages
    // one chart pixel's worth of photo.
    let [near, far] = options.paper_band_mm.map(|mm| mm / layout.pixel_mm);
    let spread = (resolution.ceil() as usize).clamp(1, 8);
    let paper_at = |position: [f64; 2]| -> Option<Rgb> {
        let mut sum = [0.0f32; 3];
        for iy in 0..spread {
            for ix in 0..spread {
                let x = position[0] - 0.5 + (ix as f64 + 0.5) / spread as f64;
                let y = position[1] - 0.5 + (iy as f64 + 0.5) / spread as f64;
                let value = sample(photo, projection.apply(x, y))?;
                for c in 0..3 {
                    sum[c] += value[c];
                }
            }
        }
        Some(sum.map(|v| v / (spread * spread) as f32))
    };
    let mut paper: Vec<([f64; 2], Rgb)> = Vec::new();
    for step in 0..BAND_SAMPLES {
        let t = (step as f64 + 0.5) / BAND_SAMPLES as f64;
        for depth in [0.25, 0.5, 0.75] {
            let out = near + (far - near) * depth;
            let along_x = -far + t * (width + 2.0 * far);
            let along_y = -far + t * (height + 2.0 * far);
            for position in [[along_x, -out], [along_x, height + out], [-out, along_y], [width + out, along_y]] {
                if let Some(value) = paper_at(position) {
                    paper.push((position, value));
                }
            }
        }
    }
    if paper.is_empty() {
        return Err(invalid("no paper is visible around the chart"));
    }
    let cut_off = |value: &Rgb| value.iter().any(|&v| v >= CEILING);
    let overexposed_paper = paper.iter().filter(|(_, v)| cut_off(v)).count() as f64 / paper.len() as f64;
    let no_model = || invalid("could not model the lighting from the paper");
    let rough = RoughLight::fit(width, height, &mut paper).ok_or_else(no_model)?;
    // Paper must be seen on all sides, or the lighting is an extrapolation.
    let sides = [
        paper.iter().any(|(p, _)| p[1] < 0.0),
        paper.iter().any(|(p, _)| p[1] > height),
        paper.iter().any(|(p, _)| p[0] < 0.0),
        paper.iter().any(|(p, _)| p[0] > width),
    ];
    if sides.contains(&false) {
        return Err(invalid("white paper must be visible on all four sides of the chart"));
    }

    // Every patch, sampled over its core: positions within the core as
    // fractions, and the light that reached the camera from each.
    struct Sampled {
        core: [f64; 4],
        samples: Vec<([f64; 2], Rgb)>,
        mean: [f64; 3],
    }
    let mut sampled = Vec::with_capacity(layout.patches.len());
    let mut overexposed_patches = 0;
    for patch in &layout.patches {
        let [left, top, right, bottom] = patch.rect_px.map(|v| v as f64);
        let inset = 0.5 * (1.0 - options.patch_core);
        let core = [
            left + inset * (right - left),
            top + inset * (bottom - top),
            right - inset * (right - left),
            bottom - inset * (bottom - top),
        ];
        let count = ((core[2] - core[0]) * resolution).ceil() as usize;
        let count = count.clamp(PATCH_SAMPLES[0], PATCH_SAMPLES[1]);
        let mut samples = Vec::with_capacity(count * count);
        for iy in 0..count {
            for ix in 0..count {
                let (fx, fy) = ((ix as f64 + 0.5) / count as f64, (iy as f64 + 0.5) / count as f64);
                let (x, y) = (core[0] + fx * (core[2] - core[0]), core[1] + fy * (core[3] - core[1]));
                let value = sample(photo, projection.apply(x, y))
                    .ok_or_else(|| invalid("part of the chart lies outside the photo"))?;
                samples.push(([fx, fy], value));
            }
        }
        let mean = std::array::from_fn(|c| {
            let mut values: Vec<f32> = samples.iter().map(|(_, v)| v[c]).collect();
            f64::from(interquartile_mean(&mut values))
        });
        let cut = samples.iter().filter(|(_, v)| cut_off(v)).count();
        if cut as f64 > OVEREXPOSED_SHARE * samples.len() as f64 {
            overexposed_patches += 1;
        }
        sampled.push(Sampled { core, samples, mean });
    }
    let centre = |s: &Sampled| [(s.core[0] + s.core[2]) / 2.0, (s.core[1] + s.core[3]) / 2.0];

    // Lighting: the paper, plus each bright filament's identical patches.
    let mut references: Vec<Reference> =
        paper.iter().map(|&(position, value)| Reference { position, value: value.map(f64::from), group: None }).collect();
    let mut groups = 0;
    for filament in 0..layout.filaments() {
        let members: Vec<&Sampled> = layout
            .patches
            .iter()
            .zip(&sampled)
            .filter(|(patch, _)| patch.uniform() == Some(filament))
            .map(|(_, s)| s)
            .collect();
        let mut dimmest: Vec<f64> = members
            .iter()
            .map(|s| s.mean.iter().fold(f64::MAX, |lo, &v| lo.min(v)) / rough.at(centre(s)))
            .collect();
        dimmest.sort_by(f64::total_cmp);
        if members.len() < 2 || dimmest[dimmest.len() / 2] < REFERENCE_MIN {
            continue;
        }
        references.extend(
            members.iter().map(|s| Reference { position: centre(s), value: s.mean, group: Some(groups) }),
        );
        groups += 1;
    }
    let light = Lighting::fit(width.max(height), &references).ok_or_else(no_model)?;

    const GRID: usize = 8;
    let (mut dimmest, mut brightest) = (f64::MAX, f64::MIN);
    for iy in 0..=GRID {
        for ix in 0..=GRID {
            let value = light.at(1, width * ix as f64 / GRID as f64, height * iy as f64 / GRID as f64);
            dimmest = dimmest.min(value);
            brightest = brightest.max(value);
        }
    }

    let mut measurements = Vec::with_capacity(layout.patches.len());
    let mut noise = Vec::with_capacity(layout.patches.len());
    for (patch, s) in layout.patches.iter().zip(&sampled) {
        // The light changes little across one patch: take it at the core's
        // corners and interpolate.
        let [left, top, right, bottom] = s.core;
        let corner_light: [[f64; 4]; 3] = std::array::from_fn(|c| {
            [light.at(c, left, top), light.at(c, right, top), light.at(c, left, bottom), light.at(c, right, bottom)]
        });
        let mut channels: [Vec<f32>; 3] = Default::default();
        for &([fx, fy], value) in &s.samples {
            for c in 0..3 {
                let [a, b, d, e] = corner_light[c];
                let here = (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (d * (1.0 - fx) + e * fx) * fy;
                channels[c].push(value[c] / here as f32);
            }
        }
        let green = &mut channels[1];
        green.sort_by(f32::total_cmp);
        noise.push(green[green.len() * 3 / 4] - green[green.len() / 4]);
        let relative = channels.map(|mut values| interquartile_mean(&mut values));
        measurements.push(PatchMeasurement {
            patch: patch.clone(),
            reflectance: relative.map(|v| f64::from(v) * options.paper_reflectance),
        });
    }
    noise.sort_by(f32::total_cmp);

    let peak = measurements.iter().flat_map(|m| m.reflectance).fold(0.0, f64::max);
    let correction = if peak > MAX_REFLECTANCE { MAX_REFLECTANCE / peak } else { 1.0 };
    for m in &mut measurements {
        m.reflectance = m.reflectance.map(|v| v * correction);
    }
    Ok(ChartReading {
        measurements,
        evenness: dimmest / brightest,
        patch_noise: f64::from(noise[noise.len() / 2]),
        paper_reflectance: options.paper_reflectance * correction,
        overexposed_patches,
        overexposed_paper,
        light: Light { lighting: light, scale: options.paper_reflectance * correction },
    })
}

/// The photo resampled onto the chart's own pixel grid at `scale` photo
/// samples per chart pixel, for checking that the corners were placed well.
pub fn rectify(photo: &LinearImage, corners: &Corners, layout: &Layout, scale: usize) -> Result<LinearImage, Error> {
    let (width, height) = (layout.width * scale, layout.height * scale);
    let projection = Projection::from_corners(layout.width as f64, layout.height as f64, corners)?;
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let position = projection.apply((x as f64 + 0.5) / scale as f64, (y as f64 + 0.5) / scale as f64);
            pixels.push(sample(photo, position).unwrap_or([0.0; 3]));
        }
    }
    Ok(LinearImage { width, height, pixels })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::calibration::{Chart, ChartConfig, Patch, chart, fit_optics, predict_chart, predict_patch};
    use crate::optics::{EstimateParams, Optics, estimate_optics};

    pub(crate) fn filaments(params: &EstimateParams, tint: f64) -> Vec<Optics> {
        [([0.78, 0.72, 0.70], 2.5), ([0.012, 0.012, 0.012], 0.3), ([0.01, 0.41, 0.96], 5.3), ([0.92, 1.0, 0.08], 9.2)]
            .iter()
            .map(|&(color, td): &([f64; 3], f64)| estimate_optics(color.map(|c| (c * tint).min(1.0)), td, params))
            .collect()
    }

    pub(crate) const PAPER: f64 = 0.85;
    pub(crate) const CORNERS: Corners = [[210.0, 150.0], [640.0, 170.0], [625.0, 560.0], [190.0, 535.0]];

    /// A synthetic photo of a chart on paper: seen at an angle, lit unevenly
    /// (brighter toward the top right), with the camera exposure unknown.
    pub(crate) fn photograph(chart: &Chart, optics: &[Optics]) -> LinearImage {
        photograph_lit(chart, optics, |x, y| 0.6 * (1.0 + 0.25 * x - 0.2 * y))
    }

    /// As `photograph`, with the light given as a function of position in
    /// the frame, each coordinate running 0 to 1.
    pub(crate) fn photograph_lit(chart: &Chart, optics: &[Optics], light: impl Fn(f64, f64) -> f64) -> LinearImage {
        let (width, height) = (840, 700);
        let layout = &chart.layout;
        let to_chart = Projection::from_corners(layout.width as f64, layout.height as f64, &CORNERS).unwrap().inverse();
        let top = predict_chart(optics, chart, PAPER);
        let mut pixels = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let [cx, cy] = to_chart.apply(x as f64 + 0.5, y as f64 + 0.5);
                let inside = cx >= 0.0 && cy >= 0.0 && cx < layout.width as f64 && cy < layout.height as f64;
                let reflectance =
                    if inside { top.pixels[cy as usize * top.width + cx as usize] } else { [PAPER as f32; 3] };
                let light = light(x as f64 / width as f64, y as f64 / height as f64) as f32;
                pixels.push(reflectance.map(|r| r * light));
            }
        }
        LinearImage { width, height, pixels }
    }

    #[test]
    fn projection_maps_corners_and_centre() {
        let p = Projection::from_corners(10.0, 5.0, &[[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]]).unwrap();
        assert!((p.apply(5.0, 2.5)[0] - 10.0).abs() < 1e-9 && (p.apply(5.0, 2.5)[1] - 5.0).abs() < 1e-9);
        let skewed = Projection::from_corners(10.0, 5.0, &CORNERS).unwrap();
        for (from, to) in [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]].iter().zip(CORNERS) {
            let got = skewed.apply(from[0], from[1]);
            assert!((got[0] - to[0]).abs() < 1e-6 && (got[1] - to[1]).abs() < 1e-6);
        }
        let back = skewed.inverse().apply(CORNERS[2][0], CORNERS[2][1]);
        assert!((back[0] - 10.0).abs() < 1e-6 && (back[1] - 5.0).abs() < 1e-6);
        let flat = [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0], [3.0, 3.0]];
        assert!(Projection::from_corners(10.0, 5.0, &flat).is_err());
    }

    #[test]
    fn sampling_interpolates_between_pixel_centres() {
        let image = LinearImage { width: 2, height: 1, pixels: vec![[0.0; 3], [1.0; 3]] };
        assert_eq!(sample(&image, [0.5, 0.5]), Some([0.0; 3]));
        assert_eq!(sample(&image, [1.0, 0.5]), Some([0.5; 3]));
        assert_eq!(sample(&image, [1.5, 0.5]), Some([1.0; 3]));
        assert_eq!(sample(&image, [0.2, 0.5]), None);
    }

    #[test]
    fn reads_reflectances_through_perspective_and_uneven_light() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let truth = filaments(&EstimateParams::default(), 1.0);
        let photo = photograph(&chart, &truth);
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        assert_eq!(reading.measurements.len(), chart.layout.patches.len());
        for m in &reading.measurements {
            let want = predict_patch(&truth, &chart.layout, &m.patch, PAPER);
            for (got, want) in m.reflectance.iter().zip(want) {
                assert!((got - want).abs() < 0.004, "{:?}: {got} vs {want}", m.patch);
            }
        }
        assert!(reading.evenness > 0.75 && reading.evenness < 0.95, "evenness {}", reading.evenness);
        assert!(reading.patch_noise < 0.01);
    }

    #[test]
    fn corrects_light_that_pools_under_a_lamp() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let truth = filaments(&EstimateParams::default(), 1.0);
        // Brightest above the chart's top edge, a third dimmer at its bottom.
        let pooled = |x: f64, y: f64| 0.7 * (1.0 - 0.9 * ((x - 0.55).powi(2) + (y - 0.15).powi(2)));
        let photo = photograph_lit(&chart, &truth, pooled);
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        // Light this uneven is only known where there is something to read
        // it from. Next to a white patch or the paper the reading is within
        // 1% of the truth; a few rows from either it drifts by up to 2.5%.
        for m in &reading.measurements {
            let want = predict_patch(&truth, &chart.layout, &m.patch, PAPER);
            let limit = if m.patch.uniform() == Some(0) { 0.01 } else { 0.025 };
            for (got, want) in m.reflectance.iter().zip(want) {
                assert!((got / want - 1.0).abs() < limit, "{:?}: {got} vs {want}", m.patch);
            }
        }
        // Identical patches agree far more closely than that.
        let whites: Vec<f64> =
            reading.measurements.iter().filter(|m| m.patch.uniform() == Some(0)).map(|m| m.reflectance[1]).collect();
        let (lo, hi) = whites.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(whites.len() == 12 && hi - lo < 0.002, "whites {whites:?}");
        assert!(reading.evenness < 0.8, "evenness {}", reading.evenness);
        assert_eq!(reading.paper_reflectance, PAPER);
    }

    #[test]
    fn paper_darker_than_assumed_is_noticed() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let photo = photograph(&chart, &filaments(&EstimateParams::default(), 1.0));
        // Taking the paper for a perfect reflector would put the white
        // filament above 1.
        let options = CaptureOptions { paper_reflectance: 1.25, ..CaptureOptions::default() };
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &options).unwrap();
        let peak = reading.measurements.iter().flat_map(|m| m.reflectance).fold(0.0, f64::max);
        assert!((peak - MAX_REFLECTANCE).abs() < 1e-9, "peak {peak}");
        assert!(reading.paper_reflectance < 1.2 && reading.paper_reflectance > PAPER);
    }

    #[test]
    fn flattening_gives_every_pixel_the_reflectance_its_patch_measures() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let truth = filaments(&EstimateParams::default(), 1.0);
        let photo = photograph(&chart, &truth);
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        let flat = reading.light.flatten(&photo, &CORNERS, &chart.layout).unwrap();
        assert_eq!((flat.width, flat.height), (chart.layout.width, chart.layout.height));
        for m in &reading.measurements {
            let [left, top, right, bottom] = m.patch.rect_px;
            let centre = flat.pixels[(top + bottom) / 2 * flat.width + (left + right) / 2];
            for c in 0..3 {
                assert!((f64::from(centre[c]) - m.reflectance[c]).abs() < 0.005, "{:?}: {centre:?} vs {:?}", m.patch.stack, m.reflectance);
            }
        }
    }

    #[test]
    fn overexposure_is_reported() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let mut photo = photograph(&chart, &filaments(&EstimateParams::default(), 1.0));
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        assert_eq!((reading.overexposed_patches, reading.overexposed_paper), (0, 0.0));

        // The same scene exposed so that the paper and the white patches in
        // the brighter half of the frame are cut off at the file's maximum.
        for pixel in &mut photo.pixels {
            *pixel = pixel.map(|v| (v * 1.9).min(1.0));
        }
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        let whites = chart.layout.patches.iter().filter(|p| p.uniform() == Some(0)).count();
        assert!(reading.overexposed_patches > 0 && reading.overexposed_patches <= whites + 8, "{}", reading.overexposed_patches);
        assert!(reading.overexposed_paper > 0.1 && reading.overexposed_paper < 1.0, "{}", reading.overexposed_paper);
    }

    #[test]
    fn photo_to_fit_recovers_unknown_filaments() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let truth = filaments(&EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() }, 0.85);
        let initial = filaments(&EstimateParams::default(), 1.0);
        let photo = photograph(&chart, &truth);
        let reading = read_chart(&photo, &CORNERS, &chart.layout, &CaptureOptions::default()).unwrap();
        let fit = fit_optics(&initial, &chart.layout, PAPER, &reading.measurements);
        assert!(fit.rms_error < 0.004, "rms {}", fit.rms_error);
        for patch in &chart.layout.patches {
            let (want, got) =
                (predict_patch(&truth, &chart.layout, patch, PAPER), predict_patch(&fit.optics, &chart.layout, patch, PAPER));
            for c in 0..3 {
                assert!((got[c] - want[c]).abs() < 0.01);
            }
        }
    }

    #[test]
    fn missing_paper_or_cropped_chart_is_an_error() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let photo = photograph(&chart, &filaments(&EstimateParams::default(), 1.0));
        // Corners claiming the chart fills the frame leave no paper around it.
        let full = [[0.0, 0.0], [840.0, 0.0], [840.0, 700.0], [0.0, 700.0]];
        assert!(read_chart(&photo, &full, &chart.layout, &CaptureOptions::default()).is_err());
        // Paper on three sides only.
        let edge = [[400.0, 150.0], [838.0, 150.0], [838.0, 560.0], [400.0, 560.0]];
        assert!(read_chart(&photo, &edge, &chart.layout, &CaptureOptions::default()).is_err());
    }

    #[test]
    fn rectified_photo_matches_chart_layout() {
        let chart = chart(4, 1, 0, &ChartConfig::default()).unwrap();
        let photo = photograph(&chart, &filaments(&EstimateParams::default(), 1.0));
        let flat = rectify(&photo, &CORNERS, &chart.layout, 2).unwrap();
        assert_eq!((flat.width, flat.height), (chart.volume.width * 2, chart.volume.height * 2));
        // The bare black patch is dark and the bare white one below it light.
        let centre = |p: &Patch| {
            let (x, y) = (p.rect_px[0] + p.rect_px[2], p.rect_px[1] + p.rect_px[3]);
            flat.pixels[y * flat.width + x][1]
        };
        let columns = ChartConfig::default().steps.len() + 1;
        assert!(centre(&chart.layout.patches[0]) < 0.05);
        assert!(centre(&chart.layout.patches[columns]) > 0.3);
    }
}
