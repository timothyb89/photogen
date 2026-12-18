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
}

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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    pub t: [f64; 3],
    pub r_top: [f64; 3],
    pub r_bottom: [f64; 3],
}

impl Passage {
    /// No material at all: everything passes.
    pub fn clear() -> Self {
        Self { t: [1.0; 3], r_top: [0.0; 3], r_bottom: [0.0; 3] }
    }

    /// This stack with one more layer laid on top, including the light
    /// that bounces between the two.
    pub fn topped_with(&self, layer: &LayerRt) -> Self {
        let mut out = *self;
        for c in 0..3 {
            let between = 1.0 - layer.r[c] * self.r_top[c];
            out.t[c] = layer.t[c] * self.t[c] / between;
            out.r_top[c] = layer.r[c] + layer.t[c] * layer.t[c] * self.r_top[c] / between;
            out.r_bottom[c] = self.r_bottom[c] + self.t[c] * self.t[c] * layer.r[c] / between;
        }
        out
    }

    /// The share of a panel's light seen through the stack when it lies
    /// over a panel that returns `panel` of what the stack turns back.
    pub fn over_panel(&self, panel: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|c| self.t[c] / (1.0 - self.r_bottom[c] * panel[c]))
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
    let mut optics = Optics { k: [0.0; 3], s: [0.0; 3] };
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
        let optics = Optics { k: [0.5; 3], s: [4.0; 3] };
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
        let (a, b) = (Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0] }, Optics { k: [5.0, 0.2, 1.0], s: [0.5, 4.0, 2.0] });
        let a_on_b = Passage::clear().topped_with(&b.layer(0.4)).topped_with(&a.layer(0.16));
        let b_on_a = Passage::clear().topped_with(&a.layer(0.16)).topped_with(&b.layer(0.4));
        for c in 0..3 {
            assert!(close(a_on_b.t[c], b_on_a.t[c], 1e-12));
            // Turned over, the top is the other's bottom.
            assert!(close(a_on_b.r_top[c], b_on_a.r_bottom[c], 1e-12));
            assert!(a_on_b.t[c] + a_on_b.r_top[c] <= 1.0 + 1e-12);
        }
        assert!(!close(a_on_b.r_top[0], b_on_a.r_top[0], 1e-3), "the two sides should look different lit from the front");
    }

    #[test]
    fn a_stack_passes_what_one_layer_of_its_whole_thickness_would() {
        let optics = Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0] };
        let built = (0..5).fold(Passage::clear(), |stack, _| stack.topped_with(&optics.layer(0.08)));
        let whole = optics.layer(0.4);
        for c in 0..3 {
            assert!(close(built.t[c], whole.t[c], 1e-12));
            assert!(close(built.r_top[c], whole.r[c], 1e-12));
            assert!(close(built.r_bottom[c], whole.r[c], 1e-12));
            // What it shows from the front over black is the same thing.
            assert!(close(built.r_top[c], whole.over([0.0; 3])[c], 1e-12));
        }
    }

    #[test]
    fn a_panel_that_returns_light_brightens_a_stack_that_reflects() {
        let white = Passage::clear().topped_with(&Optics { k: [0.05; 3], s: [4.0; 3] }.layer(0.4));
        let clear = Passage::clear().topped_with(&Optics { k: [1.0; 3], s: [0.0; 3] }.layer(0.4));
        assert_eq!(white.over_panel([0.0; 3]), white.t);
        assert!(white.over_panel([0.8; 3])[0] > 1.5 * white.t[0]);
        assert_eq!(clear.over_panel([0.8; 3]), clear.t);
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
        let optics = Optics { k: [0.8, 2.0, 0.1], s: [3.0, 1.0, 9.0] };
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
