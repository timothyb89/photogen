//! Two-flux (Kubelka–Munk) model of a stack of printed layers.
//!
//! Each filament is described per color channel by an absorption coefficient
//! `k` and a scattering coefficient `s`, both per millimetre. From those, a
//! layer of any thickness has a diffuse reflectance and transmittance, and
//! layers compose exactly, so the model accounts for layer thickness, layer
//! order and whatever lies underneath.

/// Absorption and scattering per mm, for the three linear sRGB channels.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Optics {
    pub k: [f64; 3],
    pub s: [f64; 3],
    /// How unevenly each channel is absorbed across the colors it holds,
    /// between -[`MAX_SPLIT`] and [`MAX_SPLIT`]. A channel is a band of
    /// colors, and a filament seldom absorbs them all alike: light through
    /// a thick stack is mostly of the colors absorbed least, so more comes
    /// through than one absorption for the whole channel allows. Each
    /// channel is taken as two halves, absorbing `k (1 + split)` and
    /// `k (1 - split)`; the sign says which half absorbs more, so that two
    /// filaments which favor opposite halves darken each other faster.
    /// It counts only in what a stack passes lit from behind
    /// ([`Passage`]): thin layers seen from the front are within what one
    /// absorption per channel describes.
    #[serde(default)]
    pub split: [f64; 3],
}

/// The furthest a channel's two halves may differ from its mean absorption.
pub const MAX_SPLIT: f64 = 0.95;

/// Reflectance and transmittance of one layer of fixed thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerRt {
    pub r: [f64; 3],
    pub t: [f64; 3],
}

/// Reflectance and transmittance of a single channel of a layer `d` mm thick.
pub fn channel_rt(k: f64, s: f64, d: f64) -> (f64, f64) {
    if s <= 1e-12 {
        return (0.0, (-k * d).exp());
    }
    let q = k / s;
    if q < 1e-9 {
        // Pure scatterer: the general formula is 0/0 here.
        let x = s * d;
        return (x / (1.0 + x), 1.0 / (1.0 + x));
    }
    let a = 1.0 + q;
    let b = (a * a - 1.0).sqrt();
    let x = b * s * d;
    let tanh = x.tanh();
    let denom = a * tanh + b;
    // cosh overflows to infinity for very thick layers, giving t = 0.
    (tanh / denom, b / (x.cosh() * denom))
}

impl Optics {
    pub fn layer(&self, thickness_mm: f64) -> LayerRt {
        let mut out = LayerRt { r: [0.0; 3], t: [0.0; 3] };
        for c in 0..3 {
            (out.r[c], out.t[c]) = channel_rt(self.k[c], self.s[c], thickness_mm);
        }
        out
    }

    /// A layer as each half of every channel has it, for light passed
    /// through a stack: see [`Optics::split`].
    pub fn layer_halves(&self, thickness_mm: f64) -> [LayerRt; 2] {
        [1.0, -1.0].map(|sign| {
            let mut out = LayerRt { r: [0.0; 3], t: [0.0; 3] };
            for c in 0..3 {
                let split = self.split[c].clamp(-MAX_SPLIT, MAX_SPLIT);
                (out.r[c], out.t[c]) = channel_rt(self.k[c] * (1.0 + sign * split), self.s[c], thickness_mm);
            }
            out
        })
    }

    /// Reflectance of an infinitely thick sample.
    pub fn r_inf(&self) -> [f64; 3] {
        std::array::from_fn(|c| {
            if self.s[c] <= 1e-12 {
                return 0.0;
            }
            let a = 1.0 + self.k[c] / self.s[c];
            a - (a * a - 1.0).sqrt()
        })
    }
}

impl LayerRt {
    /// Reflectance seen from above when this layer sits on something with
    /// reflectance `backing`, including the light bouncing between the two.
    pub fn over(&self, backing: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|c| {
            self.r[c] + self.t[c] * self.t[c] * backing[c] / (1.0 - self.r[c] * backing[c])
        })
    }
}

/// What a stack of layers does with light that reaches it from either
/// side: the share it passes, and the share it turns back from its top and
/// from its bottom. A print lit from behind is seen by what it passes; what
/// its bottom turns back goes to the light panel, which may return it.
///
/// Each channel is followed as two halves that a filament may absorb
/// unevenly ([`Optics::split`]); what is seen is their mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    halves: [Half; 2],
}

/// One half of every channel through a stack.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Half {
    t: [f64; 3],
    r_top: [f64; 3],
    r_bottom: [f64; 3],
}

impl Passage {
    /// No material at all: everything passes.
    pub fn clear() -> Self {
        Self { halves: [Half { t: [1.0; 3], r_top: [0.0; 3], r_bottom: [0.0; 3] }; 2] }
    }

    /// This stack with one more layer laid on top, including the light
    /// that bounces between the two. The layer is given as each half has
    /// it ([`Optics::layer_halves`]).
    pub fn topped_with(&self, layer: &[LayerRt; 2]) -> Self {
        let mut out = *self;
        for ((out, half), layer) in out.halves.iter_mut().zip(&self.halves).zip(layer) {
            for c in 0..3 {
                let between = 1.0 - layer.r[c] * half.r_top[c];
                out.t[c] = layer.t[c] * half.t[c] / between;
                out.r_top[c] = layer.r[c] + layer.t[c] * layer.t[c] * half.r_top[c] / between;
                out.r_bottom[c] = half.r_bottom[c] + half.t[c] * half.t[c] * layer.r[c] / between;
            }
        }
        out
    }

    fn mean(&self, of: impl Fn(&Half, usize) -> f64) -> [f64; 3] {
        std::array::from_fn(|c| 0.5 * (of(&self.halves[0], c) + of(&self.halves[1], c)))
    }

    /// The share of light the stack passes.
    pub fn t(&self) -> [f64; 3] {
        self.mean(|h, c| h.t[c])
    }

    /// The share of light from above that the stack turns back.
    pub fn r_top(&self) -> [f64; 3] {
        self.mean(|h, c| h.r_top[c])
    }

    /// The share of light from below that the stack turns back.
    pub fn r_bottom(&self) -> [f64; 3] {
        self.mean(|h, c| h.r_bottom[c])
    }

    /// The share of a panel's light seen through the stack when it lies
    /// over a panel that returns `panel` of what the stack turns back.
    pub fn over_panel(&self, panel: [f64; 3]) -> [f64; 3] {
        self.mean(|h, c| h.t[c] / (1.0 - h.r_bottom[c] * panel[c]))
    }

    /// What the stack turns back to light from above when it lies over
    /// something that reflects `backing`.
    pub fn over_backing(&self, backing: f64) -> [f64; 3] {
        self.mean(|h, c| h.r_top[c] + h.t[c] * h.t[c] * backing / (1.0 - h.r_bottom[c] * backing))
    }
}

/// How a filament's hex color and transmission distance (TD) are turned into
/// `k` and `s` when no measurement is available.
///
/// These are uncalibrated priors. The hex color is taken as the reflectance
/// of a thick sample, which fixes `k / s`. TD then fixes the scale: at a
/// thickness of `hiding_fraction × TD`, the difference between the layer
/// printed over white and over black has fallen to `hiding_contrast` in every
/// channel. Anchoring at a fraction of TD, where prints actually operate,
/// keeps both strongly absorbing and strongly scattering filaments plausible;
/// both constants should be replaced by per-filament calibration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimateParams {
    pub hiding_fraction: f64,
    pub hiding_contrast: f64,
    /// Thick-sample reflectance is clamped to this range. Real plastics are
    /// never perfectly black or white, and `k / s` diverges at the ends.
    pub reflectance_range: [f64; 2],
}

impl Default for EstimateParams {
    fn default() -> Self {
        Self { hiding_fraction: 0.1, hiding_contrast: 0.2, reflectance_range: [0.01, 0.96] }
    }
}

/// Contrast between a layer over ideal white and over ideal black.
fn hiding_contrast(k: f64, s: f64, d: f64) -> f64 {
    let (r, t) = channel_rt(k, s, d);
    t * t / (1.0 - r)
}

/// Estimates optics from a thick-sample color (linear sRGB) and a TD in mm.
pub fn estimate_optics(color: [f64; 3], td_mm: f64, params: &EstimateParams) -> Optics {
    let [lo, hi] = params.reflectance_range;
    let thickness = params.hiding_fraction * td_mm.max(1e-3);
    let mut optics = Optics { k: [0.0; 3], s: [0.0; 3], split: [0.0; 3] };
    for (c, &channel) in color.iter().enumerate() {
        let r_inf = channel.clamp(lo, hi);
        let k_over_s = (1.0 - r_inf) * (1.0 - r_inf) / (2.0 * r_inf);
        // Contrast falls monotonically from 1 as s grows; bisect on log(s).
        let (mut low, mut high) = (-14.0_f64, 14.0_f64);
        for _ in 0..60 {
            let mid = 0.5 * (low + high);
            let s = mid.exp();
            if hiding_contrast(k_over_s * s, s, thickness) > params.hiding_contrast {
                low = mid;
            } else {
                high = mid;
            }
        }
        let s = (0.5 * (low + high)).exp();
        optics.s[c] = s;
        optics.k[c] = k_over_s * s;
    }
    optics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn thin_layer_is_transparent_and_thick_layer_hides() {
        let optics = Optics { k: [0.5; 3], s: [4.0; 3], split: [0.0; 3] };
        let backing = [0.3, 0.6, 0.9];
        let thin = optics.layer(1e-9).over(backing);
        let thick = optics.layer(1e3).over(backing);
        let r_inf = optics.r_inf();
        for c in 0..3 {
            assert!(close(thin[c], backing[c], 1e-6));
            assert!(close(thick[c], r_inf[c], 1e-9));
        }
    }

    #[test]
    fn what_a_stack_passes_does_not_depend_on_which_way_up_it_is() {
        let (a, b) = (Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0], split: [0.0; 3] }, Optics { k: [5.0, 0.2, 1.0], s: [0.5, 4.0, 2.0], split: [0.0; 3] });
        let a_on_b = Passage::clear().topped_with(&b.layer_halves(0.4)).topped_with(&a.layer_halves(0.16));
        let b_on_a = Passage::clear().topped_with(&a.layer_halves(0.16)).topped_with(&b.layer_halves(0.4));
        for c in 0..3 {
            assert!(close(a_on_b.t()[c], b_on_a.t()[c], 1e-12));
            // Turned over, the top is the other's bottom.
            assert!(close(a_on_b.r_top()[c], b_on_a.r_bottom()[c], 1e-12));
            assert!(a_on_b.t()[c] + a_on_b.r_top()[c] <= 1.0 + 1e-12);
        }
        assert!(!close(a_on_b.r_top()[0], b_on_a.r_top()[0], 1e-3), "the two sides should look different lit from the front");
    }

    #[test]
    fn a_stack_passes_what_one_layer_of_its_whole_thickness_would() {
        let optics = Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0], split: [0.0; 3] };
        let built = (0..5).fold(Passage::clear(), |stack, _| stack.topped_with(&optics.layer_halves(0.08)));
        let whole = optics.layer(0.4);
        for c in 0..3 {
            assert!(close(built.t()[c], whole.t[c], 1e-12));
            assert!(close(built.r_top()[c], whole.r[c], 1e-12));
            assert!(close(built.r_bottom()[c], whole.r[c], 1e-12));
            // What it shows from the front over black is the same thing.
            assert!(close(built.r_top()[c], whole.over([0.0; 3])[c], 1e-12));
            assert!(close(built.over_backing(0.6)[c], whole.over([0.6; 3])[c], 1e-12));
        }
    }

    #[test]
    fn a_channel_absorbed_unevenly_passes_more_through_a_thick_stack_and_the_same_through_a_thin_one() {
        let even = Optics { k: [0.3, 0.3, 0.3], s: [5.0, 5.0, 5.0], split: [0.0; 3] };
        let uneven = Optics { split: [0.0, 0.7, -0.7], ..even };
        let through = |optics: &Optics, mm: f64| Passage::clear().topped_with(&optics.layer_halves(mm)).t();
        let (thin, thin_uneven) = (through(&even, 0.08), through(&uneven, 0.08));
        let (thick, thick_uneven) = (through(&even, 2.8), through(&uneven, 2.8));
        assert!(close(thick_uneven[0], thick[0], 1e-12), "a channel with no split is unchanged");
        for c in 1..3 {
            assert!((thin_uneven[c] / thin[c] - 1.0).abs() < 0.002, "{} {}", thin_uneven[c], thin[c]);
            assert!(thick_uneven[c] > 1.2 * thick[c], "{} {}", thick_uneven[c], thick[c]);
        }
        // Which half absorbs more does not matter to one filament alone,
        assert!(close(thick_uneven[1], thick_uneven[2], 1e-12));
        // but two filaments that favor opposite halves leave less light
        // than two that favor the same one.
        let other = |sign: f64| Optics { k: [2.0; 3], s: [0.5; 3], split: [0.0, sign * 0.7, 0.0] };
        let pair = |sign: f64| {
            Passage::clear().topped_with(&uneven.layer_halves(1.0)).topped_with(&other(sign).layer_halves(1.0)).t()[1]
        };
        assert!(pair(-1.0) < 0.8 * pair(1.0), "{} {}", pair(-1.0), pair(1.0));
    }

    #[test]
    fn a_panel_that_returns_light_brightens_a_stack_that_reflects() {
        let white = Passage::clear().topped_with(&Optics { k: [0.05; 3], s: [4.0; 3], split: [0.0; 3] }.layer_halves(0.4));
        let clear = Passage::clear().topped_with(&Optics { k: [1.0; 3], s: [0.0; 3], split: [0.0; 3] }.layer_halves(0.4));
        assert_eq!(white.over_panel([0.0; 3]), white.t());
        assert!(white.over_panel([0.8; 3])[0] > 1.5 * white.t()[0]);
        assert_eq!(clear.over_panel([0.8; 3]), clear.t());
    }

    #[test]
    fn energy_is_conserved() {
        for (k, s) in [(0.0, 5.0), (3.0, 0.0), (2.0, 7.0), (40.0, 0.2), (1e-12, 30.0)] {
            for d in [0.01, 0.08, 0.5, 5.0, 500.0] {
                let (r, t) = channel_rt(k, s, d);
                assert!(r >= 0.0 && t >= 0.0 && r + t <= 1.0 + 1e-12, "k={k} s={s} d={d}");
            }
        }
    }

    #[test]
    fn stacking_two_layers_equals_one_layer_of_double_thickness() {
        let optics = Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0], split: [0.0; 3] };
        let backing = [0.7, 0.2, 0.5];
        let twice = optics.layer(0.08).over(optics.layer(0.08).over(backing));
        let once = optics.layer(0.16).over(backing);
        for c in 0..3 {
            assert!(close(twice[c], once[c], 1e-12));
        }
    }

    #[test]
    fn estimate_reproduces_color_and_hiding_anchor() {
        let params = EstimateParams::default();
        let color = [0.02, 0.4, 0.9];
        let td = 5.0;
        let optics = estimate_optics(color, td, &params);
        let r_inf = optics.r_inf();
        for c in 0..3 {
            assert!(close(r_inf[c], color[c], 1e-9));
            let contrast = hiding_contrast(optics.k[c], optics.s[c], params.hiding_fraction * td);
            assert!(close(contrast, params.hiding_contrast, 1e-6));
        }
    }

    #[test]
    fn lower_td_hides_more() {
        let params = EstimateParams::default();
        let white = [1.0, 1.0, 1.0];
        let over_black = |td: f64| estimate_optics(white, td, &params).layer(0.08).over([0.0; 3])[1];
        assert!(over_black(1.0) > over_black(4.0));
        assert!(over_black(4.0) > over_black(16.0));
    }
}
