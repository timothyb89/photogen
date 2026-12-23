//! Where a picture sits in its pane: fitted to the pane, or magnified
//! about a point. The source and the prediction share one view, so the same
//! part of the print shows in both. Positions are fractions of the picture,
//! so pictures of different resolutions (a photo, a plan) line up.

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// The most a printed pixel is magnified, in screen points.
pub const MAX_POINTS_PER_PIXEL: f32 = 64.0;

/// The least magnification, as a fraction of fitting the pane.
pub const MIN_SCALE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Magnification relative to fitting the pane: 1 fits.
    pub scale: f32,
    /// The point of the picture at the pane's centre, as fractions of its
    /// width and height.
    pub center: [f32; 2],
}

impl Default for View {
    fn default() -> Self {
        Self::FIT
    }
}

impl View {
    /// The whole picture, as large as fits the pane.
    pub const FIT: Self = Self { scale: 1.0, center: [0.5, 0.5] };

    pub fn is_fit(&self) -> bool {
        *self == Self::FIT
    }

    /// Where a picture of `size` pixels is drawn in `pane`.
    pub fn placement(&self, pane: Rect, size: [usize; 2]) -> Rect {
        let drawn = drawn_size(pane, size, self.scale);
        let min = pane.center() - vec2(self.center[0] * drawn.x, self.center[1] * drawn.y);
        Rect::from_min_size(min, drawn)
    }

    /// Screen points per pixel of a picture of `size` in `pane`.
    pub fn points_per_pixel(&self, pane: Rect, size: [usize; 2]) -> f32 {
        drawn_size(pane, size, self.scale).x / size[0].max(1) as f32
    }

    /// Magnifies by `factor` keeping the point of the picture under
    /// `cursor` where it is.
    pub fn zoom_about(&mut self, pane: Rect, size: [usize; 2], cursor: Pos2, factor: f32) {
        let fit_ppp = self.points_per_pixel(pane, size) / self.scale;
        let max_scale = (MAX_POINTS_PER_PIXEL / fit_ppp).max(1.0);
        let scale = (self.scale * factor).clamp(MIN_SCALE, max_scale);
        let before = drawn_size(pane, size, self.scale);
        let after = drawn_size(pane, size, scale);
        let offset = cursor - pane.center();
        let under = pos2(self.center[0] + offset.x / before.x, self.center[1] + offset.y / before.y);
        self.scale = scale;
        self.center = [under.x - offset.x / after.x, under.y - offset.y / after.y];
    }

    /// Moves the picture by `delta` screen points.
    pub fn pan(&mut self, pane: Rect, size: [usize; 2], delta: Vec2) {
        let drawn = drawn_size(pane, size, self.scale);
        self.center = [
            (self.center[0] - delta.x / drawn.x).clamp(0.0, 1.0),
            (self.center[1] - delta.y / drawn.y).clamp(0.0, 1.0),
        ];
    }
}

/// Side, in screen points, of one square of the checkerboard shown where
/// nothing is printed. It stays this size however far a picture is zoomed.
pub const CHECK_POINTS: f32 = 8.0;

/// The texture coordinates that cover `rect` with a two-by-two checkerboard
/// texture repeated, so that its squares are [`CHECK_POINTS`] wide and
/// fixed to the screen rather than to the picture.
pub fn checker_uv(rect: Rect) -> Rect {
    let tile = 2.0 * CHECK_POINTS;
    Rect::from_min_max((rect.min.to_vec2() / tile).to_pos2(), (rect.max.to_vec2() / tile).to_pos2())
}

/// Whether two panes show pictures of `size` pixels larger one above the
/// other than side by side in `area`, `gap` points apart, each pane giving
/// `header` points of its height to its header.
pub fn stacked(area: Rect, gap: f32, header: f32, size: [usize; 2]) -> bool {
    let beside = vec2((area.width() - gap) / 2.0, area.height() - header);
    let above = vec2(area.width(), (area.height() - gap) / 2.0 - header);
    let fit = |pane: Vec2| drawn_size(Rect::from_min_size(Pos2::ZERO, pane.max(Vec2::ZERO)), size, 1.0).x;
    fit(above) > fit(beside)
}

fn drawn_size(pane: Rect, [width, height]: [usize; 2], scale: f32) -> Vec2 {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let fit = (pane.width() / width).min(pane.height() / height);
    vec2(width, height) * fit * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 400.0))
    }

    #[test]
    fn a_fitted_picture_fills_the_pane_one_way_and_is_centred_the_other() {
        let placed = View::FIT.placement(pane(), [450, 300]);
        assert_eq!(placed.width(), 400.0);
        assert!((placed.height() - 400.0 * 300.0 / 450.0).abs() < 1e-3);
        assert_eq!(placed.center(), pane().center());
        // A tall picture fills the height instead.
        let tall = View::FIT.placement(pane(), [100, 200]);
        assert_eq!((tall.width(), tall.height()), (200.0, 400.0));
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let size = [450, 300];
        let mut view = View::FIT;
        let cursor = pos2(180.0, 200.0);
        let before = view.placement(pane(), size);
        let fraction = (cursor - before.min) / before.size();
        view.zoom_about(pane(), size, cursor, 3.0);
        let after = view.placement(pane(), size);
        assert!((after.width() - 3.0 * before.width()).abs() < 1e-3);
        let fraction_after = (cursor - after.min) / after.size();
        assert!((fraction - fraction_after).length() < 1e-5, "{fraction:?} {fraction_after:?}");
        assert!(!view.is_fit());
    }

    #[test]
    fn magnification_stops_at_a_readable_pixel_and_at_a_quarter_of_fitting() {
        let size = [450, 300];
        let mut view = View::FIT;
        view.zoom_about(pane(), size, pane().center(), 1e6);
        assert!((view.points_per_pixel(pane(), size) - MAX_POINTS_PER_PIXEL).abs() < 1e-3);
        view.zoom_about(pane(), size, pane().center(), 1e-9);
        assert_eq!(view.scale, MIN_SCALE);
    }

    #[test]
    fn panning_moves_the_picture_with_the_pointer_and_not_off_the_pane() {
        let size = [400, 400];
        let mut view = View { scale: 2.0, center: [0.5, 0.5] };
        let before = view.placement(pane(), size);
        view.pan(pane(), size, vec2(40.0, -20.0));
        let after = view.placement(pane(), size);
        assert!(((after.min - before.min) - vec2(40.0, -20.0)).length() < 1e-3);
        // The centre of the pane always shows some part of the picture.
        view.pan(pane(), size, vec2(1e5, 1e5));
        assert_eq!(view.center, [0.0, 0.0]);
    }

    #[test]
    fn wide_pictures_go_one_above_the_other_in_a_tall_area_and_beside_in_a_wide_one() {
        let tall = Rect::from_min_size(pos2(10.0, 20.0), vec2(800.0, 900.0));
        assert!(stacked(tall, 6.0, 0.0, [450, 300]));
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 500.0));
        assert!(!stacked(wide, 6.0, 0.0, [450, 300]));
        // Tall pictures go beside each other where wide ones would not.
        assert!(!stacked(tall, 6.0, 0.0, [300, 450]));
    }

    #[test]
    fn the_headers_count_against_stacking_the_panes() {
        // A stacked pair gives two headers' height out of the area's
        // height, the pair side by side only one.
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 560.0));
        assert!(stacked(area, 6.0, 0.0, [300, 100]));
        assert!(!stacked(area, 6.0, 200.0, [300, 100]), "with headers that tall, stacked panes keep little room for the picture");
        // Even pictures alike either way go side by side.
        let square = Rect::from_min_size(pos2(0.0, 0.0), vec2(806.0, 806.0));
        assert!(!stacked(square, 6.0, 0.0, [100, 100]));
    }

    #[test]
    fn the_checkerboard_keeps_its_size_and_place_on_screen() {
        let small = Rect::from_min_max(pos2(32.0, 16.0), pos2(64.0, 48.0));
        let uv = checker_uv(small);
        // Two squares per texture repeat: 32 points is two repeats.
        assert_eq!(uv.size(), vec2(2.0, 2.0));
        assert_eq!(uv.min, pos2(2.0, 1.0));
        // A picture zoomed to twice the size covers twice the repeats, so the
        // squares stay the same size; the same screen point has the same
        // coordinate, so they stay in place.
        let big = Rect::from_min_max(pos2(32.0, 16.0), pos2(96.0, 80.0));
        assert_eq!(checker_uv(big).size(), vec2(4.0, 4.0));
        assert_eq!(checker_uv(big).min, uv.min);
    }

    #[test]
    fn pictures_of_different_resolutions_line_up() {
        let mut view = View::FIT;
        view.zoom_about(pane(), [450, 300], pos2(150.0, 120.0), 4.0);
        let photo = view.placement(pane(), [4500, 3000]);
        let plan = view.placement(pane(), [450, 300]);
        assert!((photo.min - plan.min).length() < 1e-2 && (photo.max - plan.max).length() < 1e-2);
    }
}
