//! Printable charts for measuring filament optics, and the fit that turns
//! measurements of one into absorption and scattering coefficients.
//!
//! A chart is a flat-topped block of square patches. Each patch is a column
//! of thin layers, bottom to top, over a base slab the whole chart shares.
//! The calibration chart built here prints every filament as a row of
//! patches of increasing thickness, once over a black backing and once over
//! a white one. How quickly each row stops showing its backing, and the
//! color it settles on, determine the filament's absorption and scattering.

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use crate::Error;
use crate::backlit::{BacklitKind, BacklitLayout, BacklitPatch};
use crate::color::Rgb;
use crate::export::{PrintVolume, VolumeLayer};
use crate::optics::{MAX_SPLIT, Optics, channel_rt};
use crate::raster::LinearImage;

/// What a patch is on the chart for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchKind {
    /// One filament at some thickness over a backing: what optics are
    /// fitted to.
    Step,
    /// One filament from the base up, repeated across the chart to show how
    /// the lighting varies.
    Reference,
    /// One filament from the base up, next to its tool number.
    Swatch,
    /// A few thin layers of mixed filaments, as flat prints stack them.
    Flat,
    /// Thicker slabs of different filaments, as relief prints stack them.
    Tall,
}

/// One square of a chart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub kind: PatchKind,
    /// Filament of each thin layer, bottom to top.
    pub stack: Vec<u8>,
    /// Left, top, right, bottom in pixels; right and bottom exclusive.
    pub rect_px: [usize; 4],
}

impl Patch {
    /// The stack as runs of one filament: `(filament, layers)`, bottom to
    /// top.
    pub fn runs(&self) -> Vec<(usize, usize)> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for &f in &self.stack {
            match runs.last_mut() {
                Some((filament, layers)) if *filament == f as usize => *layers += 1,
                _ => runs.push((f as usize, 1)),
            }
        }
        runs
    }

    /// The filament the patch consists of, if it is all one. Such patches
    /// look the same wherever they are on the chart.
    pub fn uniform(&self) -> Option<usize> {
        match self.runs().as_slice() {
            [(filament, _)] => Some(*filament),
            _ => None,
        }
    }
}

/// Where a chart's patches are and what they are made of: everything needed
/// to read the chart back from a photo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// Size of the chart in pixels.
    pub width: usize,
    pub height: usize,
    pub pixel_mm: f64,
    pub layer_height_mm: f64,
    pub base_thickness_mm: f64,
    /// Filament of the base slab under every patch.
    pub base: usize,
    pub patches: Vec<Patch>,
}

impl Layout {
    /// Number of filaments the chart is printed with, going by the highest
    /// one it uses.
    pub fn filaments(&self) -> usize {
        let highest = self.patches.iter().flat_map(|p| &p.stack).map(|&f| f as usize).max().unwrap_or(0);
        highest.max(self.base) + 1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub layout: Layout,
    pub volume: PrintVolume,
}

/// The thin layers of a chart while it is being drawn.
pub(crate) struct Canvas {
    pub width: usize,
    pub height: usize,
    layers: Vec<Vec<u8>>,
}

impl Canvas {
    /// A canvas of `depth` thin layers, all of one filament.
    pub fn new(width: usize, height: usize, depth: usize, filament: usize) -> Self {
        Self { width, height, layers: vec![vec![filament as u8; width * height]; depth] }
    }

    /// Sets a rectangle to `stack`, which has one entry per layer.
    pub fn fill(&mut self, rect_px: [usize; 4], stack: &[u8]) {
        let [left, top, right, bottom] = rect_px;
        for (cells, &filament) in self.layers.iter_mut().zip(stack) {
            for y in top..bottom {
                cells[y * self.width + left..y * self.width + right].fill(filament);
            }
        }
    }

    /// The printable block: the layers on a base slab of `layout.base`.
    pub fn into_volume(self, layout: &Layout) -> PrintVolume {
        let base = VolumeLayer {
            thickness_mm: layout.base_thickness_mm,
            cells: vec![layout.base as u8; self.width * self.height],
        };
        let thin = self.layers.into_iter().map(|cells| VolumeLayer { thickness_mm: layout.layer_height_mm, cells });
        PrintVolume {
            width: self.width,
            height: self.height,
            pixel_mm: layout.pixel_mm,
            layers: std::iter::once(base).chain(thin).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartConfig {
    /// Thicknesses to print for each filament, in layers. A bare patch of
    /// backing is always included as well.
    pub steps: Vec<usize>,
    /// Layers of backing left under the thickest step, enough for the black
    /// backing to be opaque.
    pub backing_layers: usize,
    pub patch_px: usize,
    /// Border of white around the patches.
    pub margin_px: usize,
    pub layer_height_mm: f64,
    pub base_thickness_mm: f64,
    pub pixel_mm: f64,
}

impl Default for ChartConfig {
    fn default() -> Self {
        Self {
            steps: vec![1, 2, 3, 4, 6, 8, 12, 16],
            backing_layers: 4,
            patch_px: 20,
            margin_px: 5,
            layer_height_mm: 0.08,
            base_thickness_mm: 1.0,
            pixel_mm: 0.4,
        }
    }
}

impl ChartConfig {
    /// Color layers above the base: the thickest step plus its backing.
    pub fn depth(&self) -> usize {
        self.steps.iter().max().copied().unwrap_or(0) + self.backing_layers
    }
}

/// Lays out a calibration chart for `filaments` filaments, of which `black`
/// and `white` (indices) serve as the two backings. Rows run filament by
/// filament, black backing then white; columns run from bare backing to the
/// thickest step. The backing shrinks as the step thickens, so the top of
/// the chart is flat and photographs evenly.
pub fn chart(filaments: usize, black: usize, white: usize, config: &ChartConfig) -> Result<Chart, Error> {
    let invalid = |why: &str| Err(Error::InvalidPrint(format!("calibration chart: {why}")));
    if filaments == 0 || filaments >= usize::from(u8::MAX) || black >= filaments || white >= filaments {
        return invalid("black and white must be among 1-254 filaments");
    }
    if black == white {
        return invalid("black and white backings must be different filaments");
    }
    if config.steps.is_empty() || config.steps.contains(&0) || config.patch_px == 0 {
        return invalid("steps and patch size must be positive");
    }
    if !(config.layer_height_mm > 0.0 && config.base_thickness_mm > 0.0 && config.pixel_mm > 0.0) {
        return invalid("dimensions must be positive");
    }

    let columns = config.steps.len() + 1;
    let depth = config.depth();
    let width = 2 * config.margin_px + columns * config.patch_px;
    let height = 2 * config.margin_px + 2 * filaments * config.patch_px;

    let mut patches = Vec::with_capacity(2 * filaments * columns);
    for filament in 0..filaments {
        for (half, backing) in [black, white].into_iter().enumerate() {
            let top = config.margin_px + (2 * filament + half) * config.patch_px;
            let thicknesses = std::iter::once(0).chain(config.steps.iter().copied());
            for (column, layers) in thicknesses.enumerate() {
                let left = config.margin_px + column * config.patch_px;
                let mut stack = vec![backing as u8; depth - layers];
                stack.resize(depth, filament as u8);
                patches.push(Patch {
                    kind: PatchKind::Step,
                    stack,
                    rect_px: [left, top, left + config.patch_px, top + config.patch_px],
                });
            }
        }
    }
    let layout = Layout {
        width,
        height,
        pixel_mm: config.pixel_mm,
        layer_height_mm: config.layer_height_mm,
        base_thickness_mm: config.base_thickness_mm,
        base: white,
        patches,
    };

    let mut canvas = Canvas::new(width, height, depth, white);
    for patch in &layout.patches {
        canvas.fill(patch.rect_px, &patch.stack);
    }
    let volume = canvas.into_volume(&layout);
    Ok(Chart { layout, volume })
}

/// A patch with the reflectance measured from a photo or scan of the print,
/// in linear sRGB.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchMeasurement {
    pub patch: Patch,
    pub reflectance: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpticsFit {
    /// Fitted optics per filament, in chart order.
    pub optics: Vec<Optics>,
    /// Root-mean-square difference between measured and fitted reflectance.
    pub rms_error: f64,
}

/// One photographed chart among several that are fitted together.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub layout: &'a Layout,
    /// Where each of the layout's filaments sits in the shared list of
    /// optics being fitted.
    pub filaments: &'a [usize],
    /// Reflectance of the surface the print lay on.
    pub behind: f64,
    pub measurements: &'a [PatchMeasurement],
}

/// A well of a backlit chart with the light it was measured to pass, as a
/// share of what the chart's reference well would pass in its place.
#[derive(Clone, Debug, PartialEq)]
pub struct BacklitMeasurement {
    pub patch: BacklitPatch,
    pub relative: [f64; 3],
}

/// One photographed backlit chart among the readings fitted together.
#[derive(Clone, Copy, Debug)]
pub struct BacklitChartReading<'a> {
    pub layout: &'a BacklitLayout,
    /// Where each of the layout's filaments sits in the shared list of
    /// optics being fitted.
    pub filaments: &'a [usize],
    /// Share of the light a well turns back that the panel behind it
    /// returns.
    pub panel_return: f64,
    pub measurements: &'a [BacklitMeasurement],
}

#[derive(Clone, Debug, PartialEq)]
pub struct JointFit {
    /// Fitted optics per filament, in the order of the shared list.
    pub optics: Vec<Optics>,
    /// Per reading and channel, the factor that brings its measurements
    /// onto the first reading's scale. Photos differ in how bright they
    /// make the same surface (the paper is not a dependable reference to
    /// better than a few percent), so every reading after the first gets
    /// its own.
    pub exposure: Vec<[f64; 3]>,
    /// Per reading, the root-mean-square difference between its scaled
    /// measurements and the fitted model.
    pub rms_error: Vec<f64>,
    /// Per backlit reading, the root-mean-square of the logarithm of
    /// measured over fitted light (0.1 is about 10%), each held off zero
    /// as the fit holds it.
    pub backlit_error: Vec<f64>,
}

/// Reflectance the model predicts for one channel of one patch: the base
/// over whatever is `behind` the print, then the patch's layers.
fn predict_channel(k: &[f64], s: &[f64], layout: &Layout, patch: &Patch, behind: f64) -> f64 {
    let base = (layout.base, layout.base_thickness_mm);
    let slabs = patch.runs().into_iter().map(|(f, layers)| (f, layers as f64 * layout.layer_height_mm));
    std::iter::once(base).chain(slabs).fold(behind, |below, (f, thickness)| {
        let (r, t) = channel_rt(k[f], s[f], thickness);
        r + t * t * below / (1.0 - r * below)
    })
}

/// Reflectance the model predicts for a patch of a chart lying on a surface
/// of reflectance `behind`.
pub fn predict_patch(optics: &[Optics], layout: &Layout, patch: &Patch, behind: f64) -> [f64; 3] {
    std::array::from_fn(|c| {
        let k: Vec<f64> = optics.iter().map(|o| o.k[c]).collect();
        let s: Vec<f64> = optics.iter().map(|o| o.s[c]).collect();
        predict_channel(&k, &s, layout, patch, behind)
    })
}

/// What the model predicts a chart looks like from above, pixel by pixel,
/// lying on a surface of reflectance `behind`.
pub fn predict_chart(optics: &[Optics], chart: &Chart, behind: f64) -> LinearImage {
    let (base, thin) = chart.volume.layers.split_first().expect("a chart has a base");
    let mut seen: HashMap<Vec<u8>, Rgb> = HashMap::new();
    let pixels = (0..base.cells.len())
        .map(|i| {
            let stack: Vec<u8> = thin.iter().map(|layer| layer.cells[i]).collect();
            *seen.entry(stack).or_insert_with_key(|stack| {
                let patch = Patch { kind: PatchKind::Step, stack: stack.clone(), rect_px: [0; 4] };
                predict_patch(optics, &chart.layout, &patch, behind).map(|v| v as f32)
            })
        })
        .collect();
    LinearImage { width: chart.volume.width, height: chart.volume.height, pixels }
}

/// How strongly the fit is held to its starting point: moving a coefficient
/// by a factor of e costs as much as this much reflectance error on one
/// patch. The chart cannot pin down every coefficient (one layer of an
/// opaque black shows only its final color, not how fast it got there), and
/// this keeps those at their prior instead of drifting.
const PRIOR_STRENGTH: f64 = 0.003;

/// How strongly a later reading's exposure is held to that of the first, in
/// the same terms. Any patches the readings have in common overwhelm it; it
/// only stops the exposure drifting when they share nothing.
const EXPOSURE_PRIOR: f64 = 0.02;

const MAX_FIT_ITERATIONS: usize = 200;

/// Solves `a x = b` by Gaussian elimination with partial pivoting.
pub(crate) fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let (above, below) = a.split_at_mut(col + 1);
        let pivot_row = &above[col];
        for (offset, row) in below.iter_mut().enumerate() {
            let factor = row[col] / pivot_row[col];
            for (value, &pivot_value) in row[col..].iter_mut().zip(&pivot_row[col..]) {
                *value -= factor * pivot_value;
            }
            b[col + 1 + offset] -= factor * b[col];
        }
    }
    for col in (0..n).rev() {
        for k in col + 1..n {
            b[col] -= a[col][k] * b[k];
        }
        b[col] /= a[col][col];
    }
    Some(b)
}

/// How much a backlit well counts against a front-lit patch: a well whose
/// light is off by a factor of e counts as much as this much reflectance
/// error on one patch. Wells read to about 10% and patches to about 0.01,
/// so this lets the two kinds pull about evenly.
const BACKLIT_STRENGTH: f64 = 0.1;

/// Light below this share of a reference well's is within what stray light
/// and the camera's dark level leave uncertain; it is added to both sides
/// before they are compared, so that near-black wells cannot dominate.
const BACKLIT_FLOOR: f64 = 0.005;

/// How strongly a filament seen only from behind keeps the balance of
/// absorption to scattering it started with, in the same terms as
/// [`BACKLIT_STRENGTH`]. The light a stack passes says how fast a filament
/// dims it and almost nothing about how much it turns back, so without
/// this the color the filament shows from the front drifts anywhere.
const UNSEEN_BALANCE: f64 = 0.03;

/// What one channel of a backlit well is predicted to show over the
/// panel: the mean of the channel's two halves, which each filament
/// absorbs as its `split` says (see [`Optics::split`]).
fn pass_channel(k: &[f64], s: &[f64], split: &[f64], layout: &BacklitLayout, patch: &BacklitPatch, panel_return: f64) -> f64 {
    let half = |sign: f64| {
        let mut below = 0;
        let (mut t, mut r_top, mut r_bottom) = (1.0, 0.0, 0.0);
        for (f, layers) in patch.runs() {
            let thickness = layout.thickness_mm(below + layers) - layout.thickness_mm(below);
            below += layers;
            let (r, through) = channel_rt(k[f] * (1.0 + sign * split[f].clamp(-MAX_SPLIT, MAX_SPLIT)), s[f], thickness);
            let between = 1.0 - r * r_top;
            (t, r_top, r_bottom) = (through * t / between, r + through * through * r_top / between, r_bottom + t * t * r / between);
        }
        t / (1.0 - r_bottom * panel_return)
    };
    0.5 * (half(1.0) + half(-1.0))
}

/// The well every other well of a backlit chart is measured against.
fn reference_well(layout: &BacklitLayout) -> Option<&BacklitPatch> {
    layout.patches.iter().find(|p| p.kind == BacklitKind::Reference)
}

/// One backlit reading's wells for one channel: the logarithm of what the
/// model has each pass, as a share of the reference well, over what was
/// measured. `k` and `s` are per filament of the shared list.
fn backlit_errors<'a>(
    k: &[f64],
    s: &[f64],
    split: &[f64],
    reading: &'a BacklitChartReading,
    channel: usize,
) -> impl Iterator<Item = f64> + 'a {
    let k: Vec<f64> = reading.filaments.iter().map(|&f| k[f]).collect();
    let s: Vec<f64> = reading.filaments.iter().map(|&f| s[f]).collect();
    let split: Vec<f64> = reading.filaments.iter().map(|&f| split[f]).collect();
    let reference = reference_well(reading.layout).expect("checked before fitting");
    let white = pass_channel(&k, &s, &split, reading.layout, reference, reading.panel_return);
    reading.measurements.iter().map(move |m| {
        let predicted = pass_channel(&k, &s, &split, reading.layout, &m.patch, reading.panel_return) / white;
        ((predicted + BACKLIT_FLOOR) / (m.relative[channel].max(0.0) + BACKLIT_FLOOR)).ln()
    })
}

/// One reading's patches as the model has them for one channel, less the
/// measurements scaled by `exposure`. `k` and `s` are per filament of the
/// shared list.
fn channel_errors<'a>(
    k: &[f64],
    s: &[f64],
    reading: &'a Reading,
    exposure: f64,
    channel: usize,
) -> impl Iterator<Item = f64> + 'a {
    let k: Vec<f64> = reading.filaments.iter().map(|&f| k[f]).collect();
    let s: Vec<f64> = reading.filaments.iter().map(|&f| s[f]).collect();
    reading.measurements.iter().map(move |m| {
        predict_channel(&k, &s, reading.layout, &m.patch, reading.behind) - exposure * m.reflectance[channel]
    })
}

/// Fits one color channel. Parameters are ln k then ln s for every
/// filament, then the ln exposure of every reading after the first; `start`
/// holds the first two groups. Each filament's `split` is held as given.
fn fit_channel(start: &[f64], split: &[f64], channel: usize, readings: &[Reading], backlit: &[BacklitChartReading]) -> Vec<f64> {
    let filaments = start.len() / 2;
    // Filaments some front-lit chart shows.
    let front_lit: Vec<usize> = readings.iter().flat_map(|r| r.filaments.iter().copied()).collect();
    let residuals = |x: &[f64]| -> Vec<f64> {
        let (optics, exposures) = x.split_at(2 * filaments);
        let k: Vec<f64> = optics[..filaments].iter().map(|v| v.exp()).collect();
        let s: Vec<f64> = optics[filaments..].iter().map(|v| v.exp()).collect();
        let mut out = Vec::new();
        for (i, reading) in readings.iter().enumerate() {
            let exposure = if i == 0 { 1.0 } else { exposures[i - 1].exp() };
            out.extend(channel_errors(&k, &s, reading, exposure, channel));
        }
        for reading in backlit {
            out.extend(backlit_errors(&k, &s, split, reading, channel).map(|e| BACKLIT_STRENGTH * e));
        }
        for f in (0..filaments).filter(|f| !front_lit.contains(f)) {
            let balance = |x: &[f64]| x[f] - x[filaments + f];
            out.push(UNSEEN_BALANCE * (balance(optics) - balance(start)));
        }
        out.extend(optics.iter().zip(start).map(|(v, v0)| PRIOR_STRENGTH * (v - v0)));
        out.extend(exposures.iter().map(|v| EXPOSURE_PRIOR * v));
        out
    };
    let mut x = start.to_vec();
    x.resize(2 * filaments + readings.len().saturating_sub(1), 0.0);
    minimise(x, &residuals)
}

/// The `x` near `start` that makes the sum of squared `residuals` least:
/// Levenberg-Marquardt with a finite-difference Jacobian.
fn minimise(start: Vec<f64>, residuals: &dyn Fn(&[f64]) -> Vec<f64>) -> Vec<f64> {
    let cost = |r: &[f64]| r.iter().map(|v| v * v).sum::<f64>();
    let mut x = start;
    let mut r = residuals(&x);
    let mut damping = 1e-3;
    for _ in 0..MAX_FIT_ITERATIONS {
        let n = x.len();
        let jacobian: Vec<Vec<f64>> = (0..n)
            .map(|j| {
                let mut shifted = x.clone();
                shifted[j] += 1e-5;
                residuals(&shifted).iter().zip(&r).map(|(a, b)| (a - b) / 1e-5).collect()
            })
            .collect();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(p, q)| p * q).sum::<f64>();
        let gradient: Vec<f64> = jacobian.iter().map(|column| -dot(column, &r)).collect();
        let mut improved = false;
        while damping < 1e12 {
            let normal: Vec<Vec<f64>> = (0..n)
                .map(|i| {
                    (0..n)
                        .map(|j| {
                            let v = dot(&jacobian[i], &jacobian[j]);
                            if i == j { v * (1.0 + damping) + 1e-12 } else { v }
                        })
                        .collect()
                })
                .collect();
            let Some(step) = solve(normal, gradient.clone()) else { break };
            let candidate: Vec<f64> = x.iter().zip(&step).map(|(a, b)| a + b).collect();
            let candidate_r = residuals(&candidate);
            if cost(&candidate_r) < cost(&r) {
                let gain = cost(&r) - cost(&candidate_r);
                x = candidate;
                r = candidate_r;
                damping = (damping / 3.0).max(1e-9);
                improved = gain > 1e-14;
                break;
            }
            damping *= 4.0;
        }
        if !improved {
            break;
        }
    }
    x
}

/// Fits every filament's absorption and scattering to a measured chart.
///
/// `initial` is the starting estimate per filament (for instance from color
/// and transmission distance) and `behind` the reflectance of the surface
/// the print lay on.
pub fn fit_optics(
    initial: &[Optics],
    layout: &Layout,
    behind: f64,
    measurements: &[PatchMeasurement],
) -> OpticsFit {
    let filaments: Vec<usize> = (0..initial.len()).collect();
    let reading = Reading { layout, filaments: &filaments, behind, measurements };
    let fit = fit_optics_together(initial, &[reading]).expect("every filament of the chart has optics");
    OpticsFit { optics: fit.optics, rms_error: fit.rms_error[0] }
}

/// Fits one set of optics to several measured charts at once, so that what
/// one chart leaves loosely determined (how a clear filament looks over
/// black, say) is settled by another.
///
/// The first reading sets the brightness scale. Filaments that appear in no
/// reading keep their `initial` optics.
pub fn fit_optics_together(initial: &[Optics], readings: &[Reading]) -> Result<JointFit, Error> {
    fit_optics_with_backlit(initial, readings, &[])
}

/// As [`fit_optics_together`], with charts photographed lit from behind
/// among the readings. A front-lit patch says what a stack turns back and
/// a backlit well what it passes; a filament's absorption and scattering
/// are told apart much better by both than by either.
pub fn fit_optics_with_backlit(
    initial: &[Optics],
    readings: &[Reading],
    backlit: &[BacklitChartReading],
) -> Result<JointFit, Error> {
    let unknown = || Error::InvalidCapture("a reading uses a filament that has no optics to fit".into());
    for reading in backlit {
        let used = reading.layout.patches.iter().flat_map(|p| &p.stack).map(|&f| f as usize + 1).max().unwrap_or(0);
        if reading.filaments.len() < used || reading.filaments.iter().any(|&f| f >= initial.len()) {
            return Err(unknown());
        }
        if reference_well(reading.layout).is_none() {
            return Err(Error::InvalidCapture("a backlit chart has no reference well to measure against".into()));
        }
        if !(0.0..1.0).contains(&reading.panel_return) {
            return Err(Error::InvalidCapture("a panel returns between none and all of the light it is sent".into()));
        }
    }
    for reading in readings {
        let known = reading.filaments.iter().all(|&f| f < initial.len());
        let used = reading.layout.filaments().max(reading.layout.base + 1);
        if !known || reading.filaments.len() < used {
            return Err(Error::InvalidCapture("a reading uses a filament that has no optics to fit".into()));
        }
    }
    let count = initial.len();
    let mut optics = initial.to_vec();
    let mut exposure = vec![[1.0; 3]; readings.len()];
    let mut squared_error = vec![0.0; readings.len()];
    let mut backlit_squared = vec![0.0; backlit.len()];
    for c in 0..3 {
        // Keep the logarithms finite for coefficients that start at zero.
        let ln = |v: f64| v.max(1e-9).ln();
        let start: Vec<f64> =
            initial.iter().map(|o| ln(o.k[c])).chain(initial.iter().map(|o| ln(o.s[c]))).collect();
        let split: Vec<f64> = initial.iter().map(|o| o.split[c]).collect();
        let x = fit_channel(&start, &split, c, readings, backlit);
        for (f, o) in optics.iter_mut().enumerate() {
            o.k[c] = x[f].exp();
            o.s[c] = x[count + f].exp();
        }
        let k: Vec<f64> = optics.iter().map(|o| o.k[c]).collect();
        let s: Vec<f64> = optics.iter().map(|o| o.s[c]).collect();
        let fitted = readings.iter().zip(&mut exposure).zip(&mut squared_error);
        for (i, ((reading, exposure), squared_error)) in fitted.enumerate() {
            if i > 0 {
                exposure[c] = x[2 * count + i - 1].exp();
            }
            *squared_error += channel_errors(&k, &s, reading, exposure[c], c).map(|e| e * e).sum::<f64>();
        }
        for (reading, squared) in backlit.iter().zip(&mut backlit_squared) {
            *squared += backlit_errors(&k, &s, &split, reading, c).map(|e| e * e).sum::<f64>();
        }
    }
    let rms_error = readings
        .iter()
        .zip(&squared_error)
        .map(|(reading, total)| (total / (3 * reading.measurements.len()).max(1) as f64).sqrt())
        .collect();
    let backlit_error = backlit
        .iter()
        .zip(&backlit_squared)
        .map(|(reading, total)| (total / (3 * reading.measurements.len()).max(1) as f64).sqrt())
        .collect();
    Ok(JointFit { optics, exposure, rms_error, backlit_error })
}

/// How unevenly filaments absorb each channel, fitted to backlit charts.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitFit {
    /// The optics given, with the `split` of every filament the charts
    /// show fitted. Absorption and scattering are as given.
    pub optics: Vec<Optics>,
    /// Per backlit reading, the root-mean-square of the logarithm of
    /// measured over predicted light, as [`JointFit::backlit_error`]
    /// counts it, before the fit
    pub error_before: Vec<f64>,
    /// and after it.
    pub error: Vec<f64>,
}

/// How strongly a filament's split is held at none where the wells say
/// nothing about it, against a well off by a factor of e counting as 1.
const SPLIT_PRIOR: f64 = 0.02;

/// Fits how unevenly each filament absorbs each channel
/// ([`Optics::split`]) to charts photographed lit from behind, holding
/// every filament's absorption and scattering as given.
///
/// Thin stacks, seen from the front or lit from behind, settle a
/// filament's absorption and scattering and say next to nothing about its
/// split; wells a couple of millimetres thick say little else. So this is
/// run after those are measured, and leaves all that they predict from the
/// front as it was. Filaments no chart shows keep the split they have.
///
/// Which half of a channel is which is a convention: the reference wells'
/// filament is taken to absorb the first half more.
pub fn fit_splits(optics: &[Optics], backlit: &[BacklitChartReading]) -> Result<SplitFit, Error> {
    // The checks a joint fit makes of its backlit readings.
    fit_optics_with_backlit(optics, &[], &[]).map(|_| ())?;
    for reading in backlit {
        let used = reading.layout.patches.iter().flat_map(|p| &p.stack).map(|&f| f as usize + 1).max().unwrap_or(0);
        if reading.filaments.len() < used || reading.filaments.iter().any(|&f| f >= optics.len()) {
            return Err(Error::InvalidCapture("a reading uses a filament that has no optics to fit".into()));
        }
        if reference_well(reading.layout).is_none() {
            return Err(Error::InvalidCapture("a backlit chart has no reference well to measure against".into()));
        }
        if !(0.0..1.0).contains(&reading.panel_return) {
            return Err(Error::InvalidCapture("a panel returns between none and all of the light it is sent".into()));
        }
    }
    // Filaments some well holds, and the one the reference wells are of.
    let mut shown: Vec<usize> = backlit
        .iter()
        .flat_map(|r| r.layout.patches.iter().flat_map(|p| p.stack.iter().map(|&f| r.filaments[f as usize])))
        .collect();
    shown.sort_unstable();
    shown.dedup();
    let reference: Option<usize> =
        backlit.first().and_then(|r| reference_well(r.layout).and_then(|p| p.stack.first().map(|&f| r.filaments[f as usize])));

    let mut fitted = optics.to_vec();
    let mut before = vec![0.0; backlit.len()];
    let mut after = vec![0.0; backlit.len()];
    for c in 0..3 {
        let k: Vec<f64> = optics.iter().map(|o| o.k[c]).collect();
        let s: Vec<f64> = optics.iter().map(|o| o.s[c]).collect();
        let held: Vec<f64> = optics.iter().map(|o| o.split[c]).collect();
        let splits = |x: &[f64]| -> Vec<f64> {
            let mut split = held.clone();
            for (&f, v) in shown.iter().zip(x) {
                split[f] = MAX_SPLIT * v.tanh();
            }
            split
        };
        let residuals = |x: &[f64]| -> Vec<f64> {
            let split = splits(x);
            let mut out: Vec<f64> = backlit.iter().flat_map(|reading| backlit_errors(&k, &s, &split, reading, c).collect::<Vec<_>>()).collect();
            out.extend(x.iter().map(|v| SPLIT_PRIOR * v));
            out
        };
        let cost = |x: &[f64]| residuals(x).iter().map(|v| v * v).sum::<f64>();
        // Which half each filament favors cannot be found by small steps
        // from none, so the fit is started from each filament in turn
        // favoring the other half than the rest, and from all alike.
        let mut best: Option<(f64, Vec<f64>)> = None;
        for odd in 0..=shown.len() {
            for size in [0.3, 1.0] {
                let start: Vec<f64> = (0..shown.len()).map(|i| if i + 1 == odd { -size } else { size }).collect();
                let x = minimise(start, &residuals);
                let reached = cost(&x);
                if best.as_ref().is_none_or(|(least, _)| reached < *least) {
                    best = Some((reached, x));
                }
            }
        }
        let mut split = splits(&best.map(|(_, x)| x).unwrap_or_default());
        if reference.is_some_and(|f| split[f] < 0.0) {
            for &f in &shown {
                split[f] = -split[f];
            }
        }
        for (o, v) in fitted.iter_mut().zip(&split) {
            o.split[c] = *v;
        }
        for (i, reading) in backlit.iter().enumerate() {
            before[i] += backlit_errors(&k, &s, &held, reading, c).map(|e| e * e).sum::<f64>();
            after[i] += backlit_errors(&k, &s, &split, reading, c).map(|e| e * e).sum::<f64>();
        }
    }
    let rms = |totals: Vec<f64>| -> Vec<f64> {
        backlit.iter().zip(totals).map(|(r, total)| (total / (3 * r.measurements.len()).max(1) as f64).sqrt()).collect()
    };
    Ok(SplitFit { optics: fitted, error_before: rms(before), error: rms(after) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> ChartConfig {
        ChartConfig { steps: vec![1, 3], backing_layers: 2, patch_px: 2, margin_px: 1, ..Default::default() }
    }

    #[test]
    fn layout_covers_every_filament_on_both_backings() {
        let chart = chart(3, 1, 0, &small()).unwrap();
        let layout = &chart.layout;
        assert_eq!(layout.patches.len(), 3 * 2 * 3);
        assert_eq!((layout.width, layout.height), (2 + 3 * 2, 2 + 6 * 2));
        assert_eq!((layout.base, layout.filaments()), (0, 3));
        assert_eq!(chart.volume.layers.len(), 1 + 5);
        let first = &layout.patches[0];
        assert_eq!((first.runs(), first.uniform(), first.rect_px), (vec![(1, 5)], Some(1), [1, 1, 3, 3]));
        let last = &layout.patches[17];
        assert_eq!((last.runs(), last.uniform(), last.rect_px), (vec![(0, 2), (2, 3)], None, [5, 11, 7, 13]));
    }

    #[test]
    fn each_patch_is_backing_topped_by_the_right_thickness() {
        let chart = chart(3, 1, 0, &small()).unwrap();
        let width = chart.volume.width;
        for patch in &chart.layout.patches {
            let cell = (patch.rect_px[3] - 1) * width + patch.rect_px[2] - 1;
            let column: Vec<u8> = chart.volume.layers[1..].iter().map(|l| l.cells[cell]).collect();
            assert_eq!(column, patch.stack, "{patch:?}");
        }
        // The margin and the base are white throughout.
        assert!(chart.volume.layers.iter().all(|l| l.cells[0] == 0));
        assert!(chart.volume.layers[0].cells.iter().all(|&f| f == 0));
    }

    /// Deterministic pseudo-noise in -1..1.
    fn noise(seed: usize) -> f64 {
        let x = (seed as f64 * 12.9898).sin() * 43758.5453;
        2.0 * (x - x.floor()) - 1.0
    }

    /// White, black, cyan and yellow filaments, as `(color, TD)`.
    const SET: [([f64; 3], f64); 4] =
        [([0.78, 0.72, 0.70], 2.5), ([0.012, 0.012, 0.012], 0.3), ([0.01, 0.41, 0.96], 5.3), ([0.92, 1.0, 0.08], 9.2)];

    fn optics_with(params: &crate::optics::EstimateParams, tint: f64) -> Vec<Optics> {
        SET.iter()
            .map(|&(color, td)| crate::optics::estimate_optics(color.map(|c| (c * tint).min(1.0)), td, params))
            .collect()
    }

    #[test]
    fn solver_handles_pivoting() {
        let x = solve(vec![vec![0.0, 2.0], vec![3.0, 1.0]], vec![4.0, 5.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
    }

    #[test]
    fn fit_recovers_filaments_that_differ_from_their_estimates() {
        use crate::optics::EstimateParams;
        // The "real" filaments hide faster and are darker than the estimate
        // made from color and TD, which is where the fit starts.
        let truth = optics_with(&EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() }, 0.85);
        let initial = optics_with(&EstimateParams::default(), 1.0);
        let config = ChartConfig::default();
        let (white, black, behind) = (0, 1, 0.8);
        let layout = chart(4, black, white, &config).unwrap().layout;
        let measurements: Vec<PatchMeasurement> = layout
            .patches
            .iter()
            .enumerate()
            .map(|(i, patch)| {
                let clean = predict_patch(&truth, &layout, patch, behind);
                let reflectance = std::array::from_fn(|c| clean[c] + 0.003 * noise(3 * i + c));
                PatchMeasurement { patch: patch.clone(), reflectance }
            })
            .collect();

        // With nothing measured, the fit stays at its starting point.
        let unmeasured = fit_optics(&initial, &layout, behind, &[]);
        for (fitted, start) in unmeasured.optics.iter().zip(&initial) {
            for c in 0..3 {
                assert!((fitted.k[c] / start.k[c] - 1.0).abs() < 1e-9);
                assert!((fitted.s[c] / start.s[c] - 1.0).abs() < 1e-9);
            }
        }
        let fit = fit_optics(&initial, &layout, behind, &measurements);
        assert!(fit.rms_error < 0.004, "rms {}", fit.rms_error);

        // What matters is predicting stacks the chart never printed: here
        // thin cyan over yellow over white, and yellow over black.
        let stack = |optics: &[Optics], layers: &[(usize, f64)]| -> [f64; 3] {
            std::array::from_fn(|c| {
                layers.iter().fold(behind, |below, &(f, thickness)| {
                    let (r, t) = channel_rt(optics[f].k[c], optics[f].s[c], thickness);
                    r + t * t * below / (1.0 - r * below)
                })
            })
        };
        let unseen: [&[(usize, f64)]; 3] = [
            &[(0, 1.0), (3, 0.16), (2, 0.16)],
            &[(0, 1.0), (1, 0.08), (3, 0.24), (0, 0.08)],
            &[(0, 1.0), (2, 0.4)],
        ];
        for layers in unseen {
            let (want, start, got) = (stack(&truth, layers), stack(&initial, layers), stack(&fit.optics, layers));
            for c in 0..3 {
                assert!((got[c] - want[c]).abs() < 0.015, "{layers:?} channel {c}: {} vs {}", got[c], want[c]);
            }
            let error = |v: [f64; 3]| (0..3).map(|c| (v[c] - want[c]).abs()).fold(0.0, f64::max);
            assert!(error(got) < 0.5 * error(start), "{layers:?}: fit did not improve on the estimate");
        }
    }

    #[test]
    fn a_backlit_chart_fitted_with_a_front_lit_one_predicts_what_stacks_pass() {
        use crate::backlit::{self, BacklitConfig};
        use crate::optics::EstimateParams;
        let truth = optics_with(&EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() }, 0.85);
        let initial = optics_with(&EstimateParams::default(), 1.0);
        let (white, black, behind, panel) = (0, 1, 0.8, 0.4);
        let front = chart(4, black, white, &ChartConfig::default()).unwrap().layout;
        let front_measured: Vec<PatchMeasurement> = front
            .patches
            .iter()
            .enumerate()
            .map(|(i, patch)| {
                let clean = predict_patch(&truth, &front, patch, behind);
                PatchMeasurement { patch: patch.clone(), reflectance: std::array::from_fn(|c| clean[c] + 0.003 * noise(3 * i + c)) }
            })
            .collect();
        let back = backlit::chart(4, black, white, &BacklitConfig::default()).unwrap().layout;
        let passes = |optics: &[Optics], patch: &BacklitPatch| -> [f64; 3] { back.passage(optics, patch).over_panel([panel; 3]) };
        let reference = reference_well(&back).unwrap().clone();
        let back_measured: Vec<BacklitMeasurement> = back
            .patches
            .iter()
            .enumerate()
            .filter(|(_, patch)| patch.kind != BacklitKind::Reference)
            .map(|(i, patch)| {
                let (clean, white) = (passes(&truth, patch), passes(&truth, &reference));
                let relative = std::array::from_fn(|c| clean[c] / white[c] * (1.0 + 0.03 * noise(7 * i + c)));
                BacklitMeasurement { patch: patch.clone(), relative }
            })
            .collect();
        let filaments = [0, 1, 2, 3];
        let front_reading = Reading { layout: &front, filaments: &filaments, behind, measurements: &front_measured };
        let back_reading = BacklitChartReading { layout: &back, filaments: &filaments, panel_return: panel, measurements: &back_measured };

        // How far a set of optics is from the truth in what the chart's
        // wells pass, as the fit counts it.
        let miss = |optics: &[Optics]| -> f64 {
            let terms = back_measured.iter().flat_map(|m| {
                let (got, want, white_got, white_want) =
                    (passes(optics, &m.patch), passes(&truth, &m.patch), passes(optics, &reference), passes(&truth, &reference));
                (0..3).map(move |c| ((got[c] / white_got[c] + BACKLIT_FLOOR) / (want[c] / white_want[c] + BACKLIT_FLOOR)).ln().powi(2))
            });
            (terms.sum::<f64>() / (3 * back_measured.len()) as f64).sqrt()
        };
        let front_only = fit_optics_together(&initial, &[front_reading]).unwrap();
        assert!(front_only.backlit_error.is_empty());
        let both = fit_optics_with_backlit(&initial, &[front_reading], &[back_reading]).unwrap();
        assert!(both.backlit_error[0] < 0.05, "{:?}", both.backlit_error);
        assert!(both.rms_error[0] < 0.006, "{:?}", both.rms_error);
        assert!(miss(&both.optics) < 0.03, "{}", miss(&both.optics));
        assert!(miss(&both.optics) < 0.5 * miss(&front_only.optics), "{} {}", miss(&both.optics), miss(&front_only.optics));
        assert!(miss(&both.optics) < 0.2 * miss(&initial));

        // A backlit chart alone is a reading too, and what it cannot be
        // fitted with is refused.
        let alone = fit_optics_with_backlit(&initial, &[], &[back_reading]).unwrap();
        assert!(alone.backlit_error[0] < 0.06 && alone.rms_error.is_empty(), "{:?}", alone.backlit_error);
        // Seen only from behind, and passing what it was expected to, a
        // filament keeps the color it was taken to show from the front:
        // noise in the wells does not move it.
        let as_expected: Vec<BacklitMeasurement> = back_measured
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let (clean, white) = (passes(&initial, &m.patch), passes(&initial, &reference));
                BacklitMeasurement { patch: m.patch.clone(), relative: std::array::from_fn(|c| clean[c] / white[c] * (1.0 + 0.05 * noise(5 * i + c))) }
            })
            .collect();
        let held = fit_optics_with_backlit(&initial, &[], &[BacklitChartReading { measurements: &as_expected, ..back_reading }]).unwrap();
        for (fitted, start) in held.optics.iter().zip(&initial) {
            for c in 0..3 {
                let drift = ((fitted.k[c] / fitted.s[c]) / (start.k[c] / start.s[c])).ln().abs();
                assert!(drift < 0.15, "channel {c}: balance moved by e^{drift}");
            }
        }
        let short = BacklitChartReading { filaments: &filaments[..2], ..back_reading };
        assert!(fit_optics_with_backlit(&initial, &[], &[short]).is_err());
        let mirror = BacklitChartReading { panel_return: 1.0, ..back_reading };
        assert!(fit_optics_with_backlit(&initial, &[], &[mirror]).is_err());
    }

    #[test]
    fn uneven_absorption_is_found_from_thick_wells_with_the_rest_held() {
        use crate::backlit::{self, BacklitConfig, BacklitSet};
        use crate::optics::EstimateParams;
        // Even optics, as thin stacks would have measured them; in truth
        // white and the second color absorb green more in one half and
        // the first color in the other.
        let even = optics_with(&EstimateParams::default(), 1.0);
        let mut truth = even.clone();
        truth[0].split = [0.0, 0.6, 0.0];
        truth[2].split = [0.0, -0.5, 0.0];
        truth[3].split = [0.0, 0.7, 0.3];
        let (white, black) = (0, 1);
        let config = BacklitConfig { set: BacklitSet::Thick, patch_px: 40, ..BacklitConfig::default() };
        let layout = backlit::chart(4, black, white, &config).unwrap().layout;
        let reference = reference_well(&layout).unwrap().clone();
        let passes = |optics: &[Optics], patch: &BacklitPatch| layout.passage(optics, patch).over_panel([0.0; 3]);
        let measured: Vec<BacklitMeasurement> = layout
            .patches
            .iter()
            .enumerate()
            .filter(|(_, patch)| patch.kind != BacklitKind::Reference)
            .map(|(i, patch)| {
                let (clean, white) = (passes(&truth, patch), passes(&truth, &reference));
                BacklitMeasurement { patch: patch.clone(), relative: std::array::from_fn(|c| clean[c] / white[c] * (1.0 + 0.03 * noise(7 * i + c))) }
            })
            .collect();
        let filaments = [0, 1, 2, 3];
        let reading = BacklitChartReading { layout: &layout, filaments: &filaments, panel_return: 0.0, measurements: &measured };
        let fit = fit_splits(&even, &[reading]).unwrap();
        assert!(fit.error[0] < 0.5 * fit.error_before[0], "{:?} {:?}", fit.error, fit.error_before);
        for (fitted, start) in fit.optics.iter().zip(&even) {
            assert_eq!((fitted.k, fitted.s), (start.k, start.s));
        }
        // The reference wells' filament favors the first half, by
        // convention, and the first color the other. (The second color
        // absorbs too little green for its wells to say.)
        let green = |f: usize| fit.optics[f].split[1];
        assert!((green(0) - 0.6).abs() < 0.1 && (green(2) + 0.5).abs() < 0.1, "{:?}", fit.optics.iter().map(|o| o.split).collect::<Vec<_>>());
        // The thickest white well is predicted far better.
        let thick = layout.patches.iter().filter(|p| p.stack.iter().all(|&f| f == 0)).max_by_key(|p| p.stack.len()).unwrap();
        let share = |optics: &[Optics]| passes(optics, thick)[1] / passes(optics, &reference)[1];
        assert!((share(&fit.optics) / share(&truth)).ln().abs() < 0.1, "{} {}", share(&fit.optics), share(&truth));
        assert!((share(&even) / share(&truth)).ln().abs() > 0.2);
        // With nothing to go on, nothing moves.
        assert_eq!(fit_splits(&truth, &[]).unwrap().optics, truth);
    }

    #[test]
    fn charts_fitted_together_share_optics_across_order_and_exposure() {
        use crate::optics::EstimateParams;
        let truth = optics_with(&EstimateParams { hiding_fraction: 0.06, hiding_contrast: 0.3, ..Default::default() }, 0.85);
        let initial = optics_with(&EstimateParams::default(), 1.0);
        let (white, black) = (0, 1);
        let steps = chart(4, black, white, &ChartConfig::default()).unwrap().layout;
        let measure = |layout: &Layout, optics: &[Optics], behind: f64, gain: f64| -> Vec<PatchMeasurement> {
            layout
                .patches
                .iter()
                .enumerate()
                .map(|(i, patch)| {
                    let clean = predict_patch(optics, layout, patch, behind);
                    let reflectance = std::array::from_fn(|c| gain * (clean[c] + 0.002 * noise(3 * i + c)));
                    PatchMeasurement { patch: patch.clone(), reflectance }
                })
                .collect()
        };
        let first = measure(&steps, &truth, 0.8, 1.0);

        // A second chart of mixed stacks, printed with the tools in another
        // order (its filament 0 is the shared list's 3, and so on), lying on
        // a different surface and photographed a tenth too bright.
        let order = [3, 2, 1, 0];
        let stacks: [&[u8]; 6] = [
            &[2, 2, 2, 2, 0, 1], // black, then yellow, then cyan
            &[2, 2, 2, 1, 1, 0],
            &[3, 3, 3, 3, 1, 0],
            &[3, 3, 3, 0, 0, 1],
            &[3, 3, 3, 3, 3, 3],
            &[2, 2, 2, 2, 3, 0],
        ];
        let patches = stacks
            .iter()
            .map(|stack| Patch { kind: PatchKind::Flat, stack: stack.to_vec(), rect_px: [0, 0, 1, 1] })
            .collect();
        let mixes = Layout { base: 3, patches, ..steps.clone() };
        let reordered: Vec<Optics> = order.iter().map(|&f| truth[f]).collect();
        let second = measure(&mixes, &reordered, 0.6, 1.1);

        let identity = [0, 1, 2, 3];
        let readings = [
            Reading { layout: &steps, filaments: &identity, behind: 0.8, measurements: &first },
            Reading { layout: &mixes, filaments: &order, behind: 0.6, measurements: &second },
        ];
        let fit = fit_optics_together(&initial, &readings).unwrap();
        assert!(fit.rms_error.iter().all(|&e| e < 0.004), "{:?}", fit.rms_error);
        assert_eq!(fit.exposure[0], [1.0; 3]);
        for c in 0..3 {
            assert!((fit.exposure[1][c] * 1.1 - 1.0).abs() < 0.01, "{:?}", fit.exposure[1]);
        }
        // The fitted optics predict the second chart as it really is.
        let fitted: Vec<Optics> = order.iter().map(|&f| fit.optics[f]).collect();
        for patch in &mixes.patches {
            let (want, got) = (predict_patch(&reordered, &mixes, patch, 0.6), predict_patch(&fitted, &mixes, patch, 0.6));
            for c in 0..3 {
                assert!((got[c] - want[c]).abs() < 0.01, "{:?} channel {c}: {} vs {}", patch.stack, got[c], want[c]);
            }
        }

        // A reading that names a filament outside the shared list is refused.
        let outside = [0, 1, 2, 4];
        let bad = [Reading { layout: &steps, filaments: &outside, behind: 0.8, measurements: &first }];
        assert!(fit_optics_together(&initial, &bad).is_err());
    }

    #[test]
    fn rejects_bad_requests() {
        assert!(chart(2, 0, 0, &small()).is_err());
        assert!(chart(2, 0, 2, &small()).is_err());
        assert!(chart(2, 0, 1, &ChartConfig { steps: vec![], ..small() }).is_err());
        assert!(chart(2, 0, 1, &ChartConfig { steps: vec![0], ..small() }).is_err());
    }
}
