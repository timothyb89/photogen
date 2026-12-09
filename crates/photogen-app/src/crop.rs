//! Choosing the part of the image to print by dragging a rectangle over it.
//! The rectangle is the same crop the settings hold: the image's left, top,
//! right and bottom edges as fractions of its width and height.

use eframe::egui::{Pos2, Rect, Vec2, pos2};

/// The whole image.
pub const WHOLE: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

/// The smallest a crop may be dragged to, as a fraction of the image's
/// width or height: small enough for any print, large enough to grab.
pub const SMALLEST: f64 = 0.02;

/// How near, in screen points, the pointer must be to an edge or corner to
/// take hold of it.
pub const GRAB_POINTS: f32 = 8.0;

/// What part of the rectangle a drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// The middle: the rectangle moves whole.
    Middle,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Handle {
    /// Which edges the handle moves: left, top, right, bottom.
    fn edges(self) -> [bool; 4] {
        match self {
            Self::Middle => [true; 4],
            Self::Left => [true, false, false, false],
            Self::Right => [false, false, true, false],
            Self::Top => [false, true, false, false],
            Self::Bottom => [false, false, false, true],
            Self::TopLeft => [true, true, false, false],
            Self::TopRight => [false, true, true, false],
            Self::BottomLeft => [true, false, false, true],
            Self::BottomRight => [false, false, true, true],
        }
    }
}

/// Where on screen the crop lies, for an image drawn at `image`.
pub fn on_screen(crop: [f64; 4], image: Rect) -> Rect {
    let at = |x: f64, y: f64| pos2(image.min.x + x as f32 * image.width(), image.min.y + y as f32 * image.height());
    Rect::from_min_max(at(crop[0], crop[1]), at(crop[2], crop[3]))
}

/// Which handle of a crop drawn at `rect` the pointer at `pos` takes hold
/// of: a corner before an edge, an edge before the middle. `None` outside.
pub fn hit(rect: Rect, pos: Pos2) -> Option<Handle> {
    let near = |a: f32, b: f32| (a - b).abs() <= GRAB_POINTS;
    let within = rect.expand(GRAB_POINTS).contains(pos);
    if !within {
        return None;
    }
    let (left, right) = (near(pos.x, rect.min.x), near(pos.x, rect.max.x));
    let (top, bottom) = (near(pos.y, rect.min.y), near(pos.y, rect.max.y));
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => Handle::TopLeft,
        (_, true, true, _) => Handle::TopRight,
        (true, _, _, true) => Handle::BottomLeft,
        (_, true, _, true) => Handle::BottomRight,
        (true, ..) => Handle::Left,
        (_, true, ..) => Handle::Right,
        (_, _, true, _) => Handle::Top,
        (.., true) => Handle::Bottom,
        _ if rect.contains(pos) => Handle::Middle,
        _ => return None,
    })
}

/// The crop `start` after dragging `handle` by `moved`, a fraction of the
/// image's width and height. It stays inside the image and no smaller than
/// [`SMALLEST`]. With `shape`, the crop keeps its width-to-height ratio,
/// measured in the image's pixels of `size`.
pub fn dragged(start: [f64; 4], handle: Handle, moved: Vec2, size: [usize; 2], shape: bool) -> [f64; 4] {
    let (dx, dy) = (f64::from(moved.x), f64::from(moved.y));
    let [mut left, mut top, mut right, mut bottom] = start;
    if handle == Handle::Middle {
        // Moved whole, as far as the image allows.
        let dx = dx.clamp(-left, 1.0 - right);
        let dy = dy.clamp(-top, 1.0 - bottom);
        return [left + dx, top + dy, right + dx, bottom + dy];
    }
    let [l, t, r, b] = handle.edges();
    if l {
        left = (left + dx).clamp(0.0, right - SMALLEST);
    }
    if r {
        right = (right + dx).clamp(left + SMALLEST, 1.0);
    }
    if t {
        top = (top + dy).clamp(0.0, bottom - SMALLEST);
    }
    if b {
        bottom = (bottom + dy).clamp(top + SMALLEST, 1.0);
    }
    if !shape {
        return [left, top, right, bottom];
    }
    // Held to its shape: the edge dragged sets the size, and the other
    // dimension follows, anchored on the side opposite the handle (centred
    // for a side edge), within the image.
    let (width, height) = (size[0].max(1) as f64, size[1].max(1) as f64);
    let ratio = ((start[2] - start[0]) * width) / ((start[3] - start[1]) * height);
    let horizontal = l || r;
    let (mut w, mut h) = (right - left, bottom - top);
    if horizontal {
        h = w * width / ratio / height;
    } else {
        w = h * height * ratio / width;
    }
    // Shrink both if the image is too small for the shape.
    let room_w = if l && !r { right } else if r && !l { 1.0 - left } else { 1.0 };
    let room_h = if t && !b { bottom } else if b && !t { 1.0 - top } else { 1.0 };
    let fit = (room_w / w).min(room_h / h).min(1.0);
    (w, h) = (w * fit, h * fit);
    let place = |low: f64, high: f64, grow_low: bool, grow_high: bool, span: f64| -> (f64, f64) {
        match (grow_low, grow_high) {
            (true, false) => (high - span, high),
            (false, true) => (low, low + span),
            _ => {
                let centre = ((low + high) / 2.0).clamp(span / 2.0, 1.0 - span / 2.0);
                (centre - span / 2.0, centre + span / 2.0)
            }
        }
    };
    (left, right) = place(start[0], start[2], l, r, w);
    (top, bottom) = place(start[1], start[3], t, b, h);
    [left, top, right, bottom]
}

/// The crop as the settings keep it: none for the whole image.
pub fn setting(crop: [f64; 4]) -> Option<[f64; 4]> {
    let whole = crop.iter().zip(WHOLE).all(|(a, b)| (a - b).abs() < 1e-9);
    (!whole).then_some(crop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn close(a: [f64; 4], b: [f64; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
    }

    #[test]
    fn a_corner_is_taken_before_an_edge_and_an_edge_before_the_middle() {
        let rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        assert_eq!(hit(rect, pos2(102.0, 97.0)), Some(Handle::TopLeft));
        assert_eq!(hit(rect, pos2(298.0, 205.0)), Some(Handle::BottomRight));
        assert_eq!(hit(rect, pos2(200.0, 101.0)), Some(Handle::Top));
        assert_eq!(hit(rect, pos2(95.0, 150.0)), Some(Handle::Left));
        assert_eq!(hit(rect, pos2(200.0, 150.0)), Some(Handle::Middle));
        assert_eq!(hit(rect, pos2(50.0, 150.0)), None);
        // The crop's screen rectangle is its fractions of the drawn image.
        let image = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 200.0));
        assert_eq!(on_screen([0.25, 0.5, 0.75, 1.0], image), Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0)));
    }

    #[test]
    fn dragging_moves_the_edges_held_and_stays_in_the_image() {
        let start = [0.2, 0.2, 0.8, 0.8];
        assert!(close(dragged(start, Handle::Left, vec2(0.1, 0.3), [100, 100], false), [0.3, 0.2, 0.8, 0.8]));
        assert!(close(dragged(start, Handle::BottomRight, vec2(0.5, -0.1), [100, 100], false), [0.2, 0.2, 1.0, 0.7]));
        // The middle moves whole, and stops at the image's edge.
        assert!(close(dragged(start, Handle::Middle, vec2(0.5, -0.1), [100, 100], false), [0.4, 0.1, 1.0, 0.7]));
        // An edge cannot cross its opposite.
        let crossed = dragged(start, Handle::Right, vec2(-0.9, 0.0), [100, 100], false);
        assert!(close(crossed, [0.2, 0.2, 0.2 + SMALLEST, 0.8]));
    }

    #[test]
    fn a_crop_held_to_its_shape_keeps_its_ratio_in_pixels() {
        // A 3:2 image, cropped to its middle: 300 x 200 px of 600 x 400.
        let size = [600, 400];
        let start = [0.25, 0.25, 0.75, 0.75];
        let ratio = |c: [f64; 4]| (c[2] - c[0]) * 600.0 / ((c[3] - c[1]) * 400.0);
        for (handle, moved) in [
            (Handle::Right, vec2(0.1, 0.0)),
            (Handle::Bottom, vec2(0.0, -0.2)),
            (Handle::TopLeft, vec2(-0.1, 0.05)),
            (Handle::BottomRight, vec2(0.6, 0.6)),
        ] {
            let crop = dragged(start, handle, moved, size, true);
            assert!((ratio(crop) - 1.5).abs() < 1e-6, "{handle:?} {crop:?}");
            assert!(crop[0] >= 0.0 && crop[1] >= 0.0 && crop[2] <= 1.0 && crop[3] <= 1.0, "{handle:?} {crop:?}");
        }
        // The corner opposite the one dragged stays put.
        let crop = dragged(start, Handle::BottomRight, vec2(0.1, 0.0), size, true);
        assert!((crop[0] - 0.25).abs() < 1e-9 && (crop[1] - 0.25).abs() < 1e-9);
    }

    #[test]
    fn the_whole_image_is_kept_as_no_crop() {
        assert_eq!(setting(WHOLE), None);
        assert_eq!(setting([0.1, 0.0, 1.0, 1.0]), Some([0.1, 0.0, 1.0, 1.0]));
    }
}
