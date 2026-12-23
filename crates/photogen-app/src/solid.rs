//! The planned print as a solid that can be turned and looked at from any
//! side, as a slicer's preview shows it: every column standing at its
//! height, its top in the color the print should have there, its exposed
//! sides in the filament printed there, and nothing where the print is
//! absent.
//!
//! The print is a height field on a grid, so it is drawn without a depth
//! buffer: with a parallel projection, rows drawn from the far side to the
//! near one, and the runs of each row likewise, cover one another
//! correctly. The solid is built once per plan, with the level runs of a
//! row merged into one top whose colors come from a picture of the
//! prediction; each frame only projects its corners.
//!
//! Columns stand on the lattice of the print's pixels, except where a
//! cutout's outline is smoothed: there the corners of the pixels are moved
//! exactly as the export moves them (its `CornerShift`), each such pixel
//! built on its own as the export builds it, so that the outline, the
//! hole and the tab are the curves the slicer will show. Walls moved off
//! the lattice are lit and turned away by their own direction.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::epaint::Vertex;
use eframe::egui::{
    self, Color32, ColorImage, Mesh, Painter, PointerButton, Pos2, Rect, Response, Shape, TextureId, Ui, Vec2,
    pos2, vec2,
};
use photogen_core::color::{linear_to_srgb8, srgb8_to_linear};
use photogen_core::export::{CornerShift, EMPTY, PrintVolume};
use photogen_core::raster::LinearImage;

/// Light on the solid: from the upper left of the image and mostly from
/// above, as on the shaded surface picture.
const LIGHT: [f32; 3] = [-0.5, 0.5, 0.707];

/// How bright a side turned away from the light is, against a level top.
const AMBIENT: f32 = 0.4;

/// Rows below the prediction in the surface picture that repeat its last
/// row, so that a shrunk picture does not blend the white into the print.
const GAP_ROWS: usize = 2;

/// White rows below those, through which the sides take their colors.
const WHITE_ROWS: usize = 16;

/// Color of a side whose filament is not in the set: plainly wrong.
const UNKNOWN: [u8; 3] = [255, 0, 255];

/// The share of the pane the print fills when fitted.
const FIT_MARGIN: f32 = 0.92;

/// How far each drawn face reaches past its edges, in points, to close
/// the cracks between faces that meet along an edge without sharing its
/// corners.
const GROW: f32 = 0.5;

/// How far a drag of one point turns the print, in radians.
const RADIANS_PER_POINT: f32 = 0.008;

/// Magnification limits, relative to fitting the pane.
pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 200.0;

/// The most heights can be exaggerated.
pub const MAX_EXAGGERATION: f32 = 10.0;

/// Which way a face of a column looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
enum Facing {
    /// A column's top.
    Up,
    /// Toward the image's left edge.
    Left,
    /// Toward the image's right edge.
    Right,
    /// Toward the image's top edge.
    Back,
    /// Toward the image's bottom edge.
    Front,
    /// A wall the smoothed outline turned off the lattice's directions; its
    /// own direction is kept in [`Solid::turned`].
    Turned,
}

impl Facing {
    /// The directions of the lattice.
    const ALL: [Self; 5] = [Self::Up, Self::Left, Self::Right, Self::Back, Self::Front];

    fn normal(self) -> [f32; 3] {
        match self {
            Self::Up => [0.0, 0.0, 1.0],
            Self::Left => [-1.0, 0.0, 0.0],
            Self::Right => [1.0, 0.0, 0.0],
            Self::Back => [0.0, 1.0, 0.0],
            Self::Front => [0.0, -1.0, 0.0],
            Self::Turned => [0.0; 3],
        }
    }
}

/// How bright a face looking along `normal` is, a level top being 1, as
/// the shaded surface picture lights a slope.
fn shade(normal: [f32; 3]) -> f32 {
    let length = dot(LIGHT, LIGHT).sqrt();
    let toward_light = dot(normal, LIGHT) / length;
    let top = LIGHT[2] / length;
    (AMBIENT + (1.0 - AMBIENT) * (toward_light / top).max(0.0)).min(1.0)
}

/// Which way a wall from `a` to `b` on the plan looks: square to it, on
/// the side `facing` names. A wall on the lattice looks just as `facing`
/// says; one whose corners the outline moved is turned a little.
fn wall_normal(facing: Facing, a: [f32; 2], b: [f32; 2]) -> [f32; 3] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-9 {
        return facing.normal();
    }
    let normal = [dy / length, -dx / length, 0.0];
    if dot(normal, facing.normal()) < 0.0 { normal.map(|v| -v) } else { normal }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A planned print as columns ready to be drawn from any side.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Solid {
    /// Corners of the faces in mm: x toward the image's right and y toward
    /// its top, both from the centre of what is printed, and z up from the
    /// bed. Face
    /// `k` has corners `4k..4k + 4`.
    corners: Vec<[f32; 3]>,
    /// Where each corner is in [`Self::surface`].
    uvs: Vec<Pos2>,
    /// Each face's direction and color, lit.
    facings: Vec<Facing>,
    colors: Vec<Color32>,
    /// The faces facing [`Facing::Turned`], in order, with the direction
    /// each looks: only the walls of a smoothed outline, so that a print
    /// without one pays nothing for them.
    turned: Vec<(u32, [f32; 3])>,
    /// For each run of level columns in a row, its faces, top first.
    runs: Vec<[u32; 2]>,
    /// For each row of the image, from its top, its runs from the left.
    rows: Vec<[u32; 2]>,
    /// Width and depth of what is printed and the tallest column's height,
    /// in mm.
    pub size_mm: [f32; 3],
    /// The prediction, which colors the tops, with white below it, which
    /// the sides are drawn through.
    pub surface: ColorImage,
}

impl Solid {
    /// The solid of `volume`, its tops in the colors of `predicted` and its
    /// sides in `filaments`, the sRGB color of each filament the volume
    /// names, with the corners of its pixels moved by `outline` as the
    /// export moves them.
    pub fn of(volume: &PrintVolume, predicted: &LinearImage, filaments: &[[u8; 3]], outline: Option<&CornerShift>) -> Self {
        let (width, height) = (volume.width, volume.height);
        assert_eq!((predicted.width, predicted.height), (width, height), "one predicted color per column");
        let pixel = volume.pixel_mm as f32;
        let outline = outline.filter(|o| (o.width, o.height) == (width, height) && o.shift.len() == (width + 1) * (height + 1));
        // How far each corner of the lattice moves, in pixels, right and
        // down; and the pixels with a moved corner, which stand alone.
        let moved = |x: usize, row: usize| outline.map_or([0.0; 2], |o| o.shift[row * (width + 1) + x]);
        let alone: Vec<bool> = match outline {
            None => Vec::new(),
            Some(_) => (0..width * height)
                .map(|i| {
                    let (x, row) = (i % width, i / width);
                    [(x, row), (x + 1, row), (x, row + 1), (x + 1, row + 1)].iter().any(|&(cx, cy)| moved(cx, cy) != [0.0; 2])
                })
                .collect(),
        };
        let alone = |i: usize| alone.get(i).copied().unwrap_or(false);
        // The height of each layer's top above the bed.
        let mut zs = vec![0.0f32];
        let mut z = 0.0f64;
        for layer in &volume.layers {
            z += layer.thickness_mm;
            zs.push(z as f32);
        }
        // How many layers each column stands, 0 where nothing is printed.
        let tops: Vec<usize> =
            (0..width * height).map(|i| volume.layers.iter().take_while(|l| l.cells[i] != EMPTY).count()).collect();
        let tallest = tops.iter().copied().max().unwrap_or(0);
        // What is printed, which for a cutout is less than the rectangle,
        // is what the view centres on and fits to the pane.
        let (mut xs, mut ys) = ([width, 0], [height, 0]);
        for i in (0..width * height).filter(|&i| tops[i] > 0) {
            let (x, row) = (i % width, i / width);
            (xs, ys) = ([xs[0].min(x), xs[1].max(x + 1)], [ys[0].min(row), ys[1].max(row + 1)]);
        }
        if xs[0] >= xs[1] {
            (xs, ys) = ([0, width], [0, height]);
        }
        let size_mm = [(xs[1] - xs[0]) as f32 * pixel, (ys[1] - ys[0]) as f32 * pixel, zs[tallest]];
        let centre = [(xs[0] + xs[1]) as f32 / 2.0 * pixel, (ys[0] + ys[1]) as f32 / 2.0 * pixel];
        // A corner of the lattice on the plan, moved as the export moves it.
        let corner = |x: usize, row: usize| {
            let [dx, dy] = moved(x, row);
            [(x as f64 + dx) as f32 * pixel - centre[0], centre[1] - (row as f64 + dy) as f32 * pixel]
        };
        let top_at = |x: isize, row: isize| {
            if x < 0 || row < 0 || x as usize >= width || row as usize >= height { 0 } else { tops[row as usize * width + x as usize] }
        };
        let cell = |i: usize, layer: usize| volume.layers[layer].cells[i];

        let surface = surface(predicted);
        let surface_rows = surface.height() as f32;
        let uv = |x: usize, row: usize| pos2(x as f32 / width.max(1) as f32, row as f32 / surface_rows);
        let white = pos2(0.5, (height + GAP_ROWS) as f32 / surface_rows + WHITE_ROWS as f32 / 2.0 / surface_rows);
        let sides: Vec<[Color32; 5]> = filaments.iter().map(|&color| Facing::ALL.map(|f| lit(color, f.normal()))).collect();
        let unknown = Facing::ALL.map(|f| lit(UNKNOWN, f.normal()));
        let side_color = |filament: u8, facing: Facing| sides.get(usize::from(filament)).unwrap_or(&unknown)[facing as usize];
        let turned_color = |filament: u8, normal: [f32; 3]| lit(filaments.get(usize::from(filament)).copied().unwrap_or(UNKNOWN), normal);

        let mut solid = Self {
            corners: Vec::new(),
            uvs: Vec::new(),
            facings: Vec::new(),
            colors: Vec::new(),
            turned: Vec::new(),
            runs: Vec::new(),
            rows: Vec::with_capacity(height),
            size_mm,
            surface: ColorImage::default(),
        };
        // An exposed side from `a` to `b` on the plan, standing on the layer
        // `from` and reaching column `i`'s top layer `to`, in bands of one
        // filament each.
        // A wall the outline moved off the lattice looks its own way.
        let side = |solid: &mut Self, facing: Facing, a: [f32; 2], b: [f32; 2], i: usize, from: usize, to: usize| {
            let normal = (a[0] != b[0] && a[1] != b[1]).then(|| wall_normal(facing, a, b));
            let mut start = from;
            while start < to {
                let filament = cell(i, start);
                let mut end = start + 1;
                while end < to && cell(i, end) == filament {
                    end += 1;
                }
                let (low, high) = (zs[start], zs[end]);
                let corners = [[a[0], a[1], low], [b[0], b[1], low], [b[0], b[1], high], [a[0], a[1], high]];
                match normal {
                    Some(normal) => {
                        solid.turned.push((solid.facings.len() as u32, normal));
                        solid.face(Facing::Turned, corners, [white; 4], turned_color(filament, normal));
                    }
                    None => solid.face(facing, corners, [white; 4], side_color(filament, facing)),
                }
                start = end;
            }
        };
        for row in 0..height {
            let first_run = solid.runs.len() as u32;
            let mut x0 = 0;
            while x0 < width {
                let top = tops[row * width + x0];
                let mut x1 = x0 + 1;
                // A pixel whose corners the outline moves is a run of its
                // own, as the export builds it alone.
                if !alone(row * width + x0) {
                    while x1 < width && tops[row * width + x1] == top && !alone(row * width + x1) {
                        x1 += 1;
                    }
                }
                if top > 0 {
                    let first_face = solid.facings.len() as u32;
                    let z = zs[top];
                    // The ends of the run, where the row steps down or ends.
                    for (facing, column, beside, edge) in
                        [(Facing::Left, x0, x0 as isize - 1, x0), (Facing::Right, x1 - 1, x1 as isize, x1)]
                    {
                        let below = top_at(beside, row as isize);
                        if below < top {
                            side(&mut solid, facing, corner(edge, row), corner(edge, row + 1), row * width + column, below, top);
                        }
                    }
                    // Its sides toward the rows above and below, in pieces
                    // that each stand on one height and show one set of
                    // bands.
                    for (facing, beside, edge) in [(Facing::Back, row as isize - 1, row), (Facing::Front, row as isize + 1, row + 1)] {
                        let mut xa = x0;
                        while xa < x1 {
                            let below = top_at(xa as isize, beside);
                            if below >= top {
                                xa += 1;
                                continue;
                            }
                            let i = row * width + xa;
                            let mut xb = xa + 1;
                            while xb < x1
                                && top_at(xb as isize, beside) == below
                                && (below..top).all(|l| cell(row * width + xb, l) == cell(i, l))
                            {
                                xb += 1;
                            }
                            side(&mut solid, facing, corner(xa, edge), corner(xb, edge), i, below, top);
                            xa = xb;
                        }
                    }
                    // The top last, so that it covers the sides' edges
                    // where faces are grown to close cracks.
                    let [a, b, c, d] = [corner(x0, row), corner(x1, row), corner(x1, row + 1), corner(x0, row + 1)];
                    solid.face(
                        Facing::Up,
                        [[a[0], a[1], z], [b[0], b[1], z], [c[0], c[1], z], [d[0], d[1], z]],
                        [uv(x0, row), uv(x1, row), uv(x1, row + 1), uv(x0, row + 1)],
                        Color32::WHITE,
                    );
                    solid.runs.push([first_face, solid.facings.len() as u32]);
                }
                x0 = x1;
            }
            solid.rows.push([first_run, solid.runs.len() as u32]);
        }
        solid.surface = surface;
        solid
    }

    fn face(&mut self, facing: Facing, corners: [[f32; 3]; 4], uvs: [Pos2; 4], color: Color32) {
        self.corners.extend(corners);
        self.uvs.extend(uvs);
        self.facings.push(facing);
        self.colors.push(color);
    }

    /// How many faces the solid has, each two triangles.
    pub fn faces(&self) -> usize {
        self.facings.len()
    }

    /// The runs of level columns in the order they are drawn for `camera`:
    /// the far side first, so that nearer columns cover what they hide.
    pub fn draw_order(&self, camera: &Camera) -> Vec<u32> {
        let (top_first, left_first) = camera.far_first();
        let mut order = Vec::with_capacity(self.runs.len());
        let rows = self.rows.len();
        for k in 0..rows {
            let [start, end] = self.rows[if top_first { k } else { rows - 1 - k }];
            if left_first {
                order.extend(start..end);
            } else {
                order.extend((start..end).rev());
            }
        }
        order
    }

    /// The triangles of the solid seen by `orbit` in `pane`, far ones
    /// first, textured by `surface`, the graphics card's copy of
    /// [`Self::surface`].
    pub fn mesh(&self, orbit: &Orbit, pane: Rect, surface: TextureId) -> Mesh {
        let projection = Projection::new(self, orbit, pane);
        let seen = Facing::ALL.map(|f| projection.sees(f));
        let mut mesh = Mesh::with_texture(surface);
        mesh.reserve_vertices(self.corners.len() / 2);
        mesh.reserve_triangles(self.facings.len());
        for run in self.draw_order(&orbit.camera) {
            let [start, end] = self.runs[run as usize];
            for face in start as usize..end as usize {
                // A wall the outline turned is seen by its own direction.
                let visible = match self.facings[face] {
                    Facing::Turned => self.turned_normal(face).is_some_and(|n| projection.sees_normal(n)),
                    facing => seen[facing as usize],
                };
                if !visible {
                    continue;
                }
                let first = mesh.vertices.len() as u32;
                let color = self.colors[face];
                let corners = grown([0, 1, 2, 3].map(|k| projection.point(self.corners[4 * face + k])));
                for (k, pos) in corners.into_iter().enumerate() {
                    mesh.vertices.push(Vertex { pos, uv: self.uvs[4 * face + k], color });
                }
                mesh.indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
            }
        }
        mesh
    }

    /// The direction a wall the outline turned looks.
    fn turned_normal(&self, face: usize) -> Option<[f32; 3]> {
        let at = self.turned.binary_search_by_key(&(face as u32), |&(f, _)| f).ok()?;
        Some(self.turned[at].1)
    }
}

/// A projected face, a parallelogram, grown by [`GROW`] along each of its
/// sides: where one long top meets several short ones, their edges do not
/// quite meet on the screen, and the background would show through the
/// print in dots.
fn grown([a, b, c, d]: [Pos2; 4]) -> [Pos2; 4] {
    let unit = |v: Vec2| if v.length_sq() > 1e-12 { v.normalized() * GROW } else { Vec2::ZERO };
    let (along, across) = (unit(b - a), unit(d - a));
    [a - along - across, b + along - across, c + along + across, d - along + across]
}

/// The prediction in sRGB, its last row repeated, then white.
fn surface(predicted: &LinearImage) -> ColorImage {
    let (width, height) = (predicted.width, predicted.height);
    let mut rgb = predicted.to_srgb8();
    let last = rgb[height.saturating_sub(1) * width * 3..].to_vec();
    for _ in 0..GAP_ROWS {
        rgb.extend_from_slice(&last);
    }
    let rows = height + GAP_ROWS + WHITE_ROWS;
    rgb.resize(width * rows * 3, 255);
    ColorImage::from_rgb([width, rows], &rgb)
}

/// A filament's color as a side looking along `normal` shows it.
fn lit(color: [u8; 3], normal: [f32; 3]) -> Color32 {
    let shade = shade(normal);
    let [r, g, b] = linear_to_srgb8(srgb8_to_linear(color).map(|c| c * shade));
    Color32::from_rgb(r, g, b)
}

/// Where the eye is, looking at the print's centre from far away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// How far the eye has gone round the print, in radians: 0 in front of
    /// the image's bottom edge, positive toward its left edge.
    pub turn: f32,
    /// How high the eye is, in radians: 0 level with the bed, π/2 straight
    /// above, where the print looks as the flat pictures show it.
    pub tilt: f32,
    /// Magnification relative to fitting the pane.
    pub zoom: f32,
    /// How far the print is moved from the pane's centre, in points.
    pub shift: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self::START
    }
}

impl Camera {
    /// The first view: from in front and a little to the left, above, so
    /// that the tops, the steps and the print's front and left sides show.
    pub const START: Self = Self { turn: 0.45, tilt: 0.85, zoom: 1.0, shift: Vec2::ZERO };

    /// Directions on the screen and into it: right, up and forward.
    fn axes(&self) -> [[f32; 3]; 3] {
        let (sin_turn, cos_turn) = self.turn.sin_cos();
        let (sin_tilt, cos_tilt) = self.tilt.sin_cos();
        [
            [cos_turn, -sin_turn, 0.0],
            [sin_turn * sin_tilt, cos_turn * sin_tilt, cos_tilt],
            [sin_turn * cos_tilt, cos_turn * cos_tilt, -sin_tilt],
        ]
    }

    /// Whether the far side is the image's top edge, and whether it is its
    /// left edge: where drawing starts.
    pub fn far_first(&self) -> (bool, bool) {
        let (sin_turn, cos_turn) = self.turn.sin_cos();
        (cos_turn >= 0.0, sin_turn <= 0.0)
    }

    /// Turns the print as a drag of `delta` points pulls it: sideways round
    /// its upright, and up or down between level and straight above.
    pub fn turn_by(&mut self, delta: Vec2) {
        self.turn = (self.turn + delta.x * RADIANS_PER_POINT).rem_euclid(std::f32::consts::TAU);
        self.tilt = (self.tilt + delta.y * RADIANS_PER_POINT).clamp(0.0, FRAC_PI_2);
    }

    /// Magnifies by `factor`, keeping what is under `cursor` there.
    pub fn zoom_about(&mut self, pane: Rect, cursor: Pos2, factor: f32) {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let from_centre = cursor - (pane.center() + self.shift);
        self.shift = cursor - pane.center() - from_centre * (zoom / self.zoom);
        self.zoom = zoom;
    }
}

/// How the solid is looked at: from where, and with its heights stretched
/// by how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    pub camera: Camera,
    /// How many times taller than true the print is drawn: 1 is true scale.
    pub exaggeration: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self { camera: Camera::START, exaggeration: 1.0 }
    }
}

impl Orbit {
    /// What the drawing's height scale is, in words.
    pub fn scale_words(&self) -> String {
        if self.exaggeration <= 1.0 {
            "heights at true scale".into()
        } else {
            format!("heights {:.1} times true", self.exaggeration)
        }
    }
}

/// From the solid's millimetres to the pane's points, for one view.
#[derive(Clone, Copy, Debug)]
pub struct Projection {
    axes: [[f32; 3]; 3],
    /// Where the centre of the print's footprint lands.
    pub origin: Pos2,
    /// Points per mm.
    pub scale: f32,
    exaggeration: f32,
}

impl Projection {
    /// The projection of `solid` for `orbit` in `pane`. At a zoom of 1 the
    /// footprint, seen from the first view, fills the pane; the print turns
    /// about the centre of its footprint on the bed, so stretching heights
    /// moves nothing else.
    pub fn new(solid: &Solid, orbit: &Orbit, pane: Rect) -> Self {
        let [right, up, _] = Camera::START.axes();
        let [width, depth, _] = solid.size_mm;
        let across = right[0].abs() * width + right[1].abs() * depth;
        let tall = up[0].abs() * width + up[1].abs() * depth;
        let fit = (pane.width() / across.max(1e-3)).min(pane.height() / tall.max(1e-3)) * FIT_MARGIN;
        Self {
            axes: orbit.camera.axes(),
            origin: pane.center() + orbit.camera.shift,
            scale: fit * orbit.camera.zoom,
            exaggeration: orbit.exaggeration,
        }
    }

    /// Where a point of the solid lands on the screen.
    pub fn point(&self, [x, y, z]: [f32; 3]) -> Pos2 {
        let p = [x, y, z * self.exaggeration];
        let [right, up, _] = self.axes;
        self.origin + vec2(dot(p, right), -dot(p, up)) * self.scale
    }

    /// How far a point of the solid is from the eye, along the view, up to
    /// a constant: larger is farther.
    pub fn depth(&self, [x, y, z]: [f32; 3]) -> f32 {
        dot([x, y, z * self.exaggeration], self.axes[2])
    }

    /// Whether faces looking this way are turned toward the eye.
    fn sees(&self, facing: Facing) -> bool {
        self.sees_normal(facing.normal())
    }

    /// Whether a face looking along `normal` is turned toward the eye.
    fn sees_normal(&self, normal: [f32; 3]) -> bool {
        dot(normal, self.axes[2]) < -1e-4
    }
}

/// Draws `solid` in `pane` and turns, moves and magnifies it as the pointer
/// asks: drag to turn, drag with the other button to move, scroll to zoom,
/// double-click to go back to the first view. `surface` is the graphics
/// card's copy of the solid's surface picture.
pub fn show(ui: &Ui, response: &Response, painter: &Painter, solid: &Solid, surface: TextureId, orbit: &mut Orbit) {
    let pane = response.rect;
    if response.double_clicked() {
        orbit.camera = Camera::START;
    }
    if response.dragged_by(PointerButton::Primary) {
        orbit.camera.turn_by(response.drag_delta());
    }
    if response.dragged_by(PointerButton::Secondary) || response.dragged_by(PointerButton::Middle) {
        orbit.camera.shift += response.drag_delta();
    }
    if let Some(cursor) = response.hover_pos() {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = (scroll * 0.003).exp() * zoom;
        if factor != 1.0 {
            orbit.camera.zoom_about(pane, cursor, factor);
        }
    }
    painter.add(Shape::mesh(solid.mesh(orbit, pane, surface)));
}

/// The controls that stand over the 3D view: how much its heights are
/// stretched, to make low steps easy to see, and going back to the first
/// view, whose hover says how to look round the print.
pub fn controls(ui: &mut Ui, orbit: &mut Orbit) {
    const HEIGHT: &str = "Draw the heights this many times taller than true, to see low steps. 1 is true scale.";
    const FRONT: &str = "Turn the print back to the first view. Drag to turn, right-drag to move, scroll to zoom.";
    ui.weak("Height").on_hover_text(HEIGHT);
    ui.add(crate::ui::NumberField::new(&mut orbit.exaggeration, 1.0..=MAX_EXAGGERATION).step(0.5).decimals(1).suffix(" ×").width(EXAGGERATION_FIELD))
        .on_hover_text(HEIGHT)
        .accessible_name("Height exaggeration of the 3D view");
    let moved = orbit.camera != Camera::START;
    if ui.add_enabled(moved, egui::Button::new("Front view")).on_hover_text(FRONT).on_disabled_hover_text(FRONT).clicked() {
        orbit.camera = Camera::START;
    }
}

/// The width of the field that stretches the 3D view's heights.
const EXAGGERATION_FIELD: f32 = 76.0;

#[cfg(test)]
mod tests {
    use super::*;
    use photogen_core::export::VolumeLayer;

    const PIXEL: f64 = 0.4;
    const COLORS: [[u8; 3]; 3] = [[20, 20, 20], [240, 240, 240], [20, 160, 230]];

    /// A volume of a 1 mm base of filament 0 and color layers of 0.08 mm,
    /// each column `tops[i]` layers tall in all, filled with filament 1
    /// above the base.
    fn volume(width: usize, height: usize, tops: &[usize]) -> PrintVolume {
        let tallest = tops.iter().copied().max().unwrap_or(0);
        let layers = (0..tallest)
            .map(|l| VolumeLayer {
                thickness_mm: if l == 0 { 1.0 } else { 0.08 },
                cells: tops.iter().map(|&t| if l >= t { EMPTY } else { u8::from(l > 0) }).collect(),
            })
            .collect();
        PrintVolume { width, height, pixel_mm: PIXEL, layers }
    }

    fn colors(width: usize, height: usize) -> LinearImage {
        let pixels = (0..width * height).map(|i| srgb8_to_linear([(i * 37 % 256) as u8, (i * 91 % 256) as u8, 128])).collect();
        LinearImage { width, height, pixels }
    }

    fn solid(width: usize, height: usize, tops: &[usize]) -> Solid {
        Solid::of(&volume(width, height, tops), &colors(width, height), &COLORS, None)
    }

    fn pane() -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(300.0, 200.0))
    }

    fn looking(turn: f32, tilt: f32) -> Orbit {
        Orbit { camera: Camera { turn, tilt, ..Camera::START }, exaggeration: 1.0 }
    }

    fn close(a: Pos2, b: Pos2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn a_column_top_lands_where_the_camera_says() {
        let solid = solid(3, 2, &[2; 6]);
        assert_eq!(solid.size_mm.map(|v| (v * 100.0).round()), [120.0, 80.0, 108.0]);
        // From straight above, the image reads as on the flat pictures: its
        // top-left corner is up and to the left of the centre.
        let above = Projection::new(&solid, &looking(0.0, FRAC_PI_2), pane());
        assert!(close(above.origin, pane().center()));
        let corner = above.point([-0.6, 0.4, 1.08]);
        assert!(close(corner, pane().center() + vec2(-0.6, -0.4) * above.scale), "{corner:?}");
        // From in front and level with the bed, a column's top stands its
        // height above its foot.
        let level = Projection::new(&solid, &looking(0.0, 0.0), pane());
        let (foot, top) = (level.point([0.2, -0.4, 0.0]), level.point([0.2, -0.4, 1.08]));
        assert!(close(top, foot - vec2(0.0, 1.08 * level.scale)));
        // From the image's left edge and above, its top edge is on the left
        // and its left edge at the bottom.
        let left = Projection::new(&solid, &looking(FRAC_PI_2, FRAC_PI_2), pane());
        let corner = left.point([-0.6, 0.4, 1.08]);
        assert!(close(corner, pane().center() + vec2(-0.4, 0.6) * left.scale), "{corner:?}");
    }

    #[test]
    fn nothing_is_drawn_where_nothing_is_printed() {
        let empty = solid(4, 3, &[0; 12]);
        assert_eq!(empty.faces(), 0);
        assert!(empty.mesh(&Orbit::default(), pane(), TextureId::default()).indices.is_empty());

        // A ring around a hole: no top over the hole, and the sides of the
        // hole go down to the bed.
        let mut tops = [2; 9];
        tops[4] = 0;
        let ring = solid(3, 3, &tops);
        let tops_area: f32 = (0..ring.faces())
            .filter(|&f| ring.facings[f] == Facing::Up)
            .map(|f| (ring.corners[4 * f + 1][0] - ring.corners[4 * f][0]) * (ring.corners[4 * f][1] - ring.corners[4 * f + 3][1]))
            .sum();
        assert!((tops_area - 8.0 * 0.16).abs() < 1e-4, "{tops_area}");
        let inside = |f: usize| ring.corners[4 * f..4 * f + 4].iter().all(|c| c[0].abs() <= 0.2 + 1e-4 && c[1].abs() <= 0.2 + 1e-4);
        let hole: Vec<usize> = (0..ring.faces()).filter(|&f| inside(f)).collect();
        assert_eq!(hole.len(), 8, "four sides, each a base band and a color band");
        assert!(hole.iter().all(|&f| ring.facings[f] != Facing::Up));
        assert!(hole.iter().any(|&f| ring.corners[4 * f][2] == 0.0));

        // A piece in the corner of its rectangle, as a cutout leaves it, is
        // what the view centres on and fits.
        let mut tops = [0; 12];
        (tops[2], tops[3], tops[6], tops[7]) = (2, 2, 2, 2);
        let piece = solid(4, 3, &tops);
        assert_eq!(piece.size_mm[..2], [0.8, 0.8]);
        let (low, high) = piece.corners.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(low, high), c| {
            ([low[0].min(c[0]), low[1].min(c[1])], [high[0].max(c[0]), high[1].max(c[1])])
        });
        assert!(low.iter().chain(&high).all(|v| (v.abs() - 0.4).abs() < 1e-5), "{low:?} {high:?}");
    }

    #[test]
    fn far_columns_are_drawn_before_near_ones_from_every_side() {
        // A checkerboard of heights, so that every column is its own run.
        let (width, height) = (5, 4);
        let tops: Vec<usize> = (0..width * height).map(|i| 2 + (i % width + i / width) % 2).collect();
        let solid = solid(width, height, &tops);
        assert_eq!(solid.runs.len(), width * height);
        let centre = |run: u32| {
            let top = solid.runs[run as usize][1] as usize - 1;
            assert_eq!(solid.facings[top], Facing::Up);
            let c = &solid.corners[4 * top..4 * top + 4];
            [(c[0][0] + c[2][0]) / 2.0, (c[0][1] + c[2][1]) / 2.0]
        };
        for turn in [0.3f32, 1.2, 2.0, 3.0, 3.6, 4.4, 5.0, 6.0] {
            let camera = Camera { turn, ..Camera::START };
            let order = solid.draw_order(&camera);
            assert_eq!(order.len(), width * height);
            let forward = [turn.sin(), turn.cos()];
            for (i, &a) in order.iter().enumerate() {
                for &b in &order[i + 1..] {
                    let ([xa, ya], [xb, yb]) = (centre(a), centre(b));
                    // A column drawn later is never behind an earlier one,
                    // where a line of sight could pass the earlier first.
                    let behind = (xb - xa) * forward[0] >= 0.0 && (yb - ya) * forward[1] >= 0.0;
                    assert!(!behind, "turn {turn}: run {b} at {:?} drawn after run {a} at {:?}", centre(b), centre(a));
                }
            }
            // The first column drawn is the farthest from the eye.
            let projection = Projection::new(&solid, &Orbit { camera, exaggeration: 1.0 }, pane());
            let depth = |run: u32| {
                let [x, y] = centre(run);
                projection.depth([x, y, 0.0])
            };
            assert!(order.iter().all(|&r| depth(r) <= depth(order[0]) + 1e-5), "turn {turn}");
        }
    }

    #[test]
    fn a_level_print_needs_few_faces_whatever_its_colors() {
        for (width, height) in [(60, 40), (450, 40)] {
            let solid = solid(width, height, &vec![3; width * height]);
            // A top and two ends for each row, and the first row's back and
            // the last row's front; the ends and edges in two bands, base
            // and color.
            assert_eq!(solid.faces(), 5 * height + 4);
            let mesh = solid.mesh(&Orbit::default(), pane(), TextureId::default());
            assert!(mesh.indices.len() / 3 <= 2 * solid.faces());
            assert!(mesh.is_valid());
        }
    }

    #[test]
    fn faces_are_drawn_a_little_larger_to_close_cracks() {
        let square = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0)];
        let [a, b, c, d] = grown(square);
        assert!(close(a, pos2(-GROW, -GROW)) && close(c, pos2(10.0 + GROW, 10.0 + GROW)));
        assert!(close(b, pos2(10.0 + GROW, -GROW)) && close(d, pos2(-GROW, 10.0 + GROW)));
        // A face seen edge-on grows only along its length.
        let edge = grown([pos2(0.0, 0.0), pos2(4.0, 0.0), pos2(4.0, 0.0), pos2(0.0, 0.0)]);
        assert!(close(edge[0], pos2(-GROW, 0.0)) && close(edge[1], pos2(4.0 + GROW, 0.0)));
    }

    #[test]
    fn stretching_heights_moves_only_heights() {
        let solid = solid(3, 2, &[2, 3, 4, 2, 3, 4]);
        let true_scale = looking(0.0, FRAC_PI_2);
        let stretched = Orbit { exaggeration: 4.0, ..true_scale };
        let (a, b) = (Projection::new(&solid, &true_scale, pane()), Projection::new(&solid, &stretched, pane()));
        // From above, heights do not show: nothing moves.
        for &corner in &solid.corners {
            assert!(close(a.point(corner), b.point(corner)));
        }
        // From the side, a point's height above the bed is four times as
        // tall, and its place along the bed is unchanged.
        let side = looking(0.0, 0.0);
        let (a, b) = (Projection::new(&solid, &side, pane()), Projection::new(&solid, &Orbit { exaggeration: 4.0, ..side }, pane()));
        for &[x, y, z] in &solid.corners {
            let (foot, top_a, top_b) = (a.point([x, y, 0.0]), a.point([x, y, z]), b.point([x, y, z]));
            assert!((top_b.x - top_a.x).abs() < 1e-4);
            assert!(((foot.y - top_b.y) - 4.0 * (foot.y - top_a.y)).abs() < 1e-3);
        }
    }

    #[test]
    fn tops_take_the_predicted_colors_and_sides_their_filaments() {
        let solid = solid(2, 1, &[2, 3]);
        let [r, g, b] = linear_to_srgb8(colors(2, 1).pixels[1]);
        // The second column's top samples the second pixel of the surface.
        let top = (0..solid.faces()).filter(|&f| solid.facings[f] == Facing::Up).nth(1).unwrap();
        let uv = solid.uvs[4 * top];
        let [w, h] = solid.surface.resolution();
        let texel = solid.surface.pixels()[(uv.y * h as f32) as usize * w + (uv.x * w as f32 + 0.5) as usize];
        assert_eq!(texel, Color32::from_rgb(r, g, b));
        assert_eq!(solid.colors[top], Color32::WHITE);
        // Sides sample white and carry their filament, darker when turned
        // from the light.
        let white = solid.uvs[4 * (top - 1)];
        assert_ne!(solid.facings[top - 1], Facing::Up);
        assert_eq!(solid.surface.pixels()[(white.y * h as f32) as usize * w], Color32::WHITE);
        let right = (0..solid.faces()).find(|&f| solid.facings[f] == Facing::Right && solid.corners[4 * f][2] >= 1.0).unwrap();
        assert_eq!(solid.colors[right], lit(COLORS[1], Facing::Right.normal()));
        assert!(lit(COLORS[1], Facing::Right.normal()).r() < lit(COLORS[1], Facing::Left.normal()).r());
        assert!(shade(Facing::Left.normal()) < 1.0 && shade(Facing::Up.normal()) == 1.0);
    }

    #[test]
    fn turning_stops_at_level_and_straight_above_and_zoom_keeps_the_cursor() {
        let mut camera = Camera::START;
        camera.turn_by(vec2(0.0, 1e4));
        assert_eq!(camera.tilt, FRAC_PI_2);
        camera.turn_by(vec2(0.0, -1e4));
        assert_eq!(camera.tilt, 0.0);
        let solid = solid(3, 2, &[2; 6]);
        let cursor = pos2(70.0, 90.0);
        let orbit = Orbit { camera, exaggeration: 1.0 };
        let before = Projection::new(&solid, &orbit, pane());
        let under = (cursor - before.origin) / before.scale;
        let mut zoomed = orbit;
        zoomed.camera.zoom_about(pane(), cursor, 3.0);
        let after = Projection::new(&solid, &zoomed, pane());
        assert!(((cursor - after.origin) / after.scale - under).length() < 1e-4);
        assert!((after.scale / before.scale - 3.0).abs() < 1e-4);
    }

    /// A disc 9 pixels across in a 13 x 11 print, its outline's corners
    /// moved toward a circle as a smoothed cutout's are, within the limit.
    fn rounded() -> (PrintVolume, CornerShift) {
        let (width, height) = (13, 11);
        let inside = |x: f64, y: f64| (x - 6.5).powi(2) + (y - 5.5).powi(2) <= 20.25;
        let tops: Vec<usize> = (0..width * height).map(|i| if inside((i % width) as f64 + 0.5, (i / width) as f64 + 0.5) { 3 } else { 0 }).collect();
        let mut shift = CornerShift::none(width, height);
        for y in 0..=height {
            for x in 0..=width {
                // Corners on the outline move toward the circle of radius 4.5.
                let pixels = [(x, y), (x.wrapping_sub(1), y), (x, y.wrapping_sub(1)), (x.wrapping_sub(1), y.wrapping_sub(1))];
                let printed = pixels.iter().filter(|&&(px, py)| px < width && py < height && tops[py * width + px] > 0).count();
                if printed == 0 || printed == 4 {
                    continue;
                }
                let (dx, dy) = (x as f64 - 6.5, y as f64 - 5.5);
                let r = (dx * dx + dy * dy).sqrt();
                let to = (4.5 - r) / r.max(1e-9);
                shift.shift[y * (width + 1) + x] = [(dx * to).clamp(-0.45, 0.45), (dy * to).clamp(-0.45, 0.45)];
            }
        }
        (volume(width, height, &tops), shift)
    }

    #[test]
    fn a_smoothed_outline_is_drawn_where_the_export_puts_it() {
        let (volume, shift) = rounded();
        let (width, height) = (volume.width, volume.height);
        let solid = Solid::of(&volume, &colors(width, height), &COLORS, Some(&shift));
        // The corners on the plan of the solid, in the export's terms: mm
        // from the print's lower left, y up.
        let printed: Vec<usize> = (0..width * height).filter(|&i| volume.layers[0].cells[i] != EMPTY).collect();
        let (y0, y1) = (printed.iter().map(|i| i / width).min().unwrap(), printed.iter().map(|i| i / width).max().unwrap() + 1);
        let (x0, x1) = (printed.iter().map(|i| i % width).min().unwrap(), printed.iter().map(|i| i % width).max().unwrap() + 1);
        let centre = [(x0 + x1) as f64 / 2.0 * PIXEL, (y0 + y1) as f64 / 2.0 * PIXEL];
        let key = |x: f64, y: f64| ((x * 1e3).round() as i64, (y * 1e3).round() as i64);
        let drawn: std::collections::BTreeSet<_> = solid
            .corners
            .iter()
            .map(|c| key(f64::from(c[0]) + centre[0], height as f64 * PIXEL - centre[1] + f64::from(c[1])))
            .collect();
        // Every corner of the export's meshes, of every filament.
        let mut exported = std::collections::BTreeSet::new();
        for filament in 0..2 {
            for v in volume.mesh_with(filament, Some(&shift)).vertices {
                exported.insert(key(v[0], v[1]));
            }
        }
        // The outline's moved corners are where the export has them, and
        // the solid has no corner the export does not.
        let moved: Vec<_> = (0..=height)
            .flat_map(|y| (0..=width).map(move |x| (x, y)))
            .filter(|&(x, y)| shift.shift[y * (width + 1) + x] != [0.0; 2])
            .map(|(x, y)| {
                let [dx, dy] = shift.shift[y * (width + 1) + x];
                key((x as f64 + dx) * PIXEL, (height as f64 - (y as f64 + dy)) * PIXEL)
            })
            .collect();
        assert!(moved.len() > 20);
        for corner in &moved {
            assert!(drawn.contains(corner) && exported.contains(corner), "{corner:?}");
        }
        assert!(drawn.is_subset(&exported), "{:?}", drawn.difference(&exported).collect::<Vec<_>>());
    }

    #[test]
    fn walls_the_outline_turns_are_seen_and_lit_by_their_own_direction() {
        let (volume, shift) = rounded();
        let (width, height) = (volume.width, volume.height);
        let solid = Solid::of(&volume, &colors(width, height), &COLORS, Some(&shift));
        // Every wall off the lattice's directions is a turned one, with a
        // level direction square to it, and every turned one is off them.
        let off = |f: usize| {
            let (a, b) = (solid.corners[4 * f], solid.corners[4 * f + 1]);
            solid.facings[f] != Facing::Up && a[0] != b[0] && a[1] != b[1]
        };
        let turned: Vec<usize> = (0..solid.faces()).filter(|&f| solid.facings[f] == Facing::Turned).collect();
        assert!(!turned.is_empty());
        assert_eq!(turned, (0..solid.faces()).filter(|&f| off(f)).collect::<Vec<_>>());
        for &f in &turned {
            let n = solid.turned_normal(f).unwrap();
            let (a, b) = (solid.corners[4 * f], solid.corners[4 * f + 1]);
            assert!(n[2] == 0.0 && (dot(n, n) - 1.0).abs() < 1e-5 && dot(n, [b[0] - a[0], b[1] - a[1], 0.0]).abs() < 1e-5);
        }
        // From straight in front, a wall of the disc's lower left that looks
        // left and toward the front is seen, though a left wall on the
        // lattice would not be; drawn, it is in the mesh.
        let orbit = looking(0.0, 0.3);
        let front = Projection::new(&solid, &orbit, pane());
        assert!(!front.sees(Facing::Left));
        let seen = turned.iter().filter(|&&f| {
            let n = solid.turned_normal(f).unwrap();
            n[0] < -0.1 && front.sees_normal(n)
        });
        assert!(seen.count() > 0);
        let drawn = solid.mesh(&orbit, pane(), TextureId::default()).indices.len() / 6;
        let lattice = (0..solid.faces()).filter(|&f| solid.facings[f] != Facing::Turned && front.sees(solid.facings[f])).count();
        let turned_seen = turned.iter().filter(|&&f| front.sees_normal(solid.turned_normal(f).unwrap())).count();
        assert_eq!(drawn, lattice + turned_seen);
        // A turned wall is lit by its own direction.
        let between = wall_normal(Facing::Left, [0.0, 0.0], [-1.0, -1.0]);
        assert!((dot(between, [-1.0, 0.0, 0.0]) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert!(between[1] > 0.0, "and toward the back: {between:?}");
        let shades = [shade(Facing::Left.normal()), shade(between), shade(Facing::Back.normal())];
        // Turned square to the light, from the upper left, it is brighter
        // than a wall looking left or back.
        assert!(shades[1] > shades[0].max(shades[2]), "{shades:?}");
        // With no outline, nothing is turned and runs merge as before.
        let plain = Solid::of(&volume, &colors(width, height), &COLORS, None);
        assert!(plain.faces() < solid.faces() && plain.turned.is_empty());
        assert!((0..plain.faces()).all(|f| plain.facings[f] != Facing::Turned));
    }
}
