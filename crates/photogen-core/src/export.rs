//! Turning a planned print into meshes and a 3MF file a slicer can open.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use std::ops::Range;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::Error;
use crate::plan::Plan;
pub use crate::recipe::EMPTY;
use crate::recipe::StackConfig;

/// One printed layer: a filament index, or [`EMPTY`], for every pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeLayer {
    pub thickness_mm: f64,
    /// Row-major, with row 0 at the top of the image.
    pub cells: Vec<u8>,
}

/// The whole print as a grid of filament choices, bottom layer first.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintVolume {
    pub width: usize,
    pub height: usize,
    pub pixel_mm: f64,
    pub layers: Vec<VolumeLayer>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// Enclosed volume, positive when triangles wind counter-clockwise seen
    /// from outside.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.vertices[i as usize]);
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }

    fn push_box(&mut self, min: [f64; 3], max: [f64; 3]) {
        let first = self.vertices.len() as u32;
        for z in [min[2], max[2]] {
            self.vertices.extend([[min[0], min[1], z], [max[0], min[1], z], [max[0], max[1], z], [min[0], max[1], z]]);
        }
        const FACES: [[u32; 3]; 12] = [
            [0, 2, 1], [0, 3, 2], // bottom
            [4, 5, 6], [4, 6, 7], // top
            [0, 1, 5], [0, 5, 4], // front
            [1, 2, 6], [1, 6, 5], // right
            [2, 3, 7], [2, 7, 6], // back
            [3, 0, 4], [3, 4, 7], // left
        ];
        self.triangles.extend(FACES.iter().map(|f| f.map(|i| first + i)));
    }

    /// A column standing on a four-sided footprint, its corners
    /// counter-clockwise seen from above, from height `z[0]` to `z[1]`.
    /// The footprint need not be convex: top and bottom are cut along
    /// whichever diagonal leaves both halves facing the right way.
    fn push_prism(&mut self, corners: [[f64; 2]; 4], z: [f64; 2]) {
        let first = self.vertices.len() as u32;
        for z in z {
            self.vertices.extend(corners.map(|[x, y]| [x, y, z]));
        }
        let area = |a: usize, b: usize, c: usize| {
            let ([ax, ay], [bx, by], [cx, cy]) = (corners[a], corners[b], corners[c]);
            (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        };
        let across_0_2 = area(0, 1, 2) > 0.0 && area(0, 2, 3) > 0.0;
        let caps: [[u32; 3]; 4] = if across_0_2 {
            [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]
        } else {
            [[0, 3, 1], [1, 3, 2], [4, 5, 7], [5, 6, 7]]
        };
        const SIDES: [[u32; 3]; 8] = [[0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
        self.triangles.extend(caps.iter().chain(&SIDES).map(|f| f.map(|i| first + i)));
    }
}

/// The most a corner of the pixel grid may move along either axis, in
/// pixels: under half, so that no pixel's footprint folds over.
pub const MAX_CORNER_SHIFT: f64 = 0.45;

/// How far each corner of a print's pixel grid is moved when it is made
/// into meshes, the same at every height and for every filament, so that a
/// cut outline can be a smooth curve while every part stays closed and
/// meets its neighbours exactly. What a corner touches still prints as
/// planned; only the shape of its pixels' footprints changes.
#[derive(Clone, Debug, PartialEq)]
pub struct CornerShift {
    /// Pixels across and down; the grid has one more corner each way.
    pub width: usize,
    pub height: usize,
    /// For every corner, row by row from the top left, how far it moves
    /// right and down, in pixels, each within [`MAX_CORNER_SHIFT`].
    pub shift: Vec<[f64; 2]>,
}

impl CornerShift {
    /// No corner moved.
    pub fn none(width: usize, height: usize) -> Self {
        Self { width, height, shift: vec![[0.0; 2]; (width + 1) * (height + 1)] }
    }

    fn at(&self, x: usize, y: usize) -> [f64; 2] {
        self.shift[y * (self.width + 1) + x]
    }

    /// The same moves for a print of `width` by `height` pixels that holds
    /// this one with its top left pixel at `(left, top)`, as a framed print
    /// holds its image: the corners around it stay where they are.
    pub fn set_in(&self, width: usize, height: usize, left: usize, top: usize) -> Self {
        assert!(left + self.width <= width && top + self.height <= height, "the print it is set in holds it");
        let mut around = Self::none(width, height);
        for y in 0..=self.height {
            for x in 0..=self.width {
                around.shift[(top + y) * (width + 1) + left + x] = self.at(x, y);
            }
        }
        around
    }

    /// Whether any corner of pixel `(x, y)` moves.
    fn touches_moved(&self, x: usize, y: usize) -> bool {
        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].iter().any(|&(cx, cy)| self.at(cx, cy) != [0.0; 2])
    }
}

/// A box of one filament in pixel and layer units; upper bounds exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Cuboid {
    x: [usize; 2],
    y: [usize; 2],
    z: [usize; 2],
}

impl PrintVolume {
    /// The volume of a planned print: its base slab, then its color layers.
    pub fn from_plan(plan: &Plan, base: usize, config: &StackConfig, pixel_mm: f64) -> Self {
        let mut layers = Vec::with_capacity(plan.depth + 1);
        if config.base_thickness_mm > 0.0 {
            layers.push(VolumeLayer {
                thickness_mm: config.base_thickness_mm,
                cells: vec![base as u8; plan.width * plan.height],
            });
        }
        for layer in 0..plan.depth {
            layers.push(VolumeLayer {
                thickness_mm: config.layer_height_mm,
                cells: plan.layer(layer),
            });
        }
        Self { width: plan.width, height: plan.height, pixel_mm, layers }
    }

    pub fn thickness_mm(&self) -> f64 {
        self.layers.iter().map(|l| l.thickness_mm).sum()
    }

    /// Covers one filament's cells with boxes: runs along each row, merged
    /// down rows and then up layers wherever the footprint repeats exactly.
    /// Pixels for which `alone` is true are left out, to be built a pixel
    /// at a time. Only the layers `within` are covered.
    fn cuboids(&self, filament: u8, within: &Range<usize>, alone: &dyn Fn(usize, usize) -> bool) -> Vec<Cuboid> {
        let mut done = Vec::new();
        let mut below: HashMap<([usize; 2], [usize; 2]), usize> = HashMap::new();
        for (z, layer) in self.layers.iter().enumerate().filter(|(z, _)| within.contains(z)) {
            let mut rects: Vec<([usize; 2], [usize; 2])> = Vec::new();
            let mut open: HashMap<[usize; 2], usize> = HashMap::new();
            for y in 0..self.height {
                let row = &layer.cells[y * self.width..(y + 1) * self.width];
                let mut still_open = HashMap::new();
                let mut x = 0;
                while x < self.width {
                    if row[x] != filament || alone(x, y) {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < self.width && row[x] == filament && !alone(x, y) {
                        x += 1;
                    }
                    let span = [start, x];
                    let index = match open.get(&span) {
                        Some(&index) => {
                            rects[index].1[1] = y + 1;
                            index
                        }
                        None => {
                            rects.push((span, [y, y + 1]));
                            rects.len() - 1
                        }
                    };
                    still_open.insert(span, index);
                }
                open = still_open;
            }
            let mut here = HashMap::with_capacity(rects.len());
            for (x, y) in rects {
                let index = match below.get(&(x, y)) {
                    Some(&index) => index,
                    None => {
                        done.push(Cuboid { x, y, z: [z, z] });
                        done.len() - 1
                    }
                };
                done[index].z[1] = z + 1;
                here.insert((x, y), index);
            }
            below = here;
        }
        done
    }

    /// A closed mesh of everything printed in one filament, in millimetres
    /// with the image upright when viewed from above. Empty if unused.
    pub fn mesh(&self, filament: u8) -> Mesh {
        self.mesh_with(filament, None)
    }

    /// As [`mesh`](Self::mesh), with the corners of the pixel grid moved by
    /// `shift`. Pixels with a moved corner are built one at a time, so no
    /// longer box runs past a moved corner and leaves a gap or an overlap
    /// beside it; layers above one another still merge.
    pub fn mesh_with(&self, filament: u8, shift: Option<&CornerShift>) -> Mesh {
        self.mesh_within(filament, 0..self.layers.len(), shift)
    }

    /// As [`mesh_with`](Self::mesh_with), of what is printed in the layers
    /// `within` alone, the base slab being layer 0: the part of a filament
    /// that one tool prints, where the filament in a tool is changed
    /// partway up.
    pub fn mesh_within(&self, filament: u8, within: Range<usize>, shift: Option<&CornerShift>) -> Mesh {
        if let Some(shift) = shift {
            assert_eq!((shift.width, shift.height), (self.width, self.height), "one shift per corner of the print");
        }
        let alone = |x: usize, y: usize| shift.is_some_and(|shift| shift.touches_moved(x, y));
        let mut heights = vec![0.0];
        for layer in &self.layers {
            heights.push(heights[heights.len() - 1] + layer.thickness_mm);
        }
        let mut mesh = Mesh::default();
        for c in self.cuboids(filament, &within, &alone) {
            let y = [self.height - c.y[1], self.height - c.y[0]];
            mesh.push_box(
                [c.x[0] as f64 * self.pixel_mm, y[0] as f64 * self.pixel_mm, heights[c.z[0]]],
                [c.x[1] as f64 * self.pixel_mm, y[1] as f64 * self.pixel_mm, heights[c.z[1]]],
            );
        }
        let Some(shift) = shift else { return mesh };
        // A corner in millimetres, seen from above with the image upright.
        let corner = |x: usize, y: usize| {
            let [dx, dy] = shift.at(x, y);
            [(x as f64 + dx) * self.pixel_mm, (self.height as f64 - (y as f64 + dy)) * self.pixel_mm]
        };
        for y in 0..self.height {
            for x in (0..self.width).filter(|&x| alone(x, y)) {
                let footprint = [corner(x, y + 1), corner(x + 1, y + 1), corner(x + 1, y), corner(x, y)];
                let top = within.end.min(self.layers.len());
                let mut z = within.start;
                while z < top {
                    if self.layers[z].cells[y * self.width + x] != filament {
                        z += 1;
                        continue;
                    }
                    let start = z;
                    while z < top && self.layers[z].cells[y * self.width + x] == filament {
                        z += 1;
                    }
                    mesh.push_prism(footprint, [heights[start], heights[z]]);
                }
            }
        }
        mesh
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Coordinates are written to a tenth of a micron.
fn coordinate(v: f64) -> String {
    let text = format!("{v:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
 <Default Extension="config" ContentType="application/xml"/>
 <Default Extension="xml" ContentType="application/xml"/>
 <Default Extension="json" ContentType="application/json"/>
 <Default Extension="png" ContentType="image/png"/>
 <Default Extension="jpg" ContentType="image/jpeg"/>
 <Default Extension="jpeg" ContentType="image/jpeg"/>
 <Default Extension="webp" ContentType="image/webp"/>
</Types>
"#;

const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

/// Writes a 3MF holding one object made of a part per filament.
///
/// `names` labels the filaments by index; part `i` is assigned to extruder
/// `i + 1`. The assignment travels in `Metadata/model_settings.config`, the
/// per-part settings file read by Bambu Studio, OrcaSlicer and their forks;
/// other software sees a plain multi-part 3MF.
pub fn write_3mf(volume: &PrintVolume, names: &[String], title: &str) -> Result<Vec<u8>, Error> {
    write_3mf_with(volume, names, title, None)
}

/// As [`write_3mf`], with the corners of the pixel grid moved by `shift`
/// (see [`PrintVolume::mesh_with`]).
pub fn write_3mf_with(volume: &PrintVolume, names: &[String], title: &str, shift: Option<&CornerShift>) -> Result<Vec<u8>, Error> {
    write_3mf_parts(volume, &whole_parts(volume, names), title, shift, &[])
}

/// The parts of a print loaded once: one for each filament, through every
/// layer, in the tool of its number.
pub fn whole_parts(volume: &PrintVolume, names: &[String]) -> Vec<PartSpec> {
    names
        .iter()
        .enumerate()
        .map(|(filament, name)| PartSpec { filament: filament as u8, layers: 0..volume.layers.len(), name: name.clone(), extruder: filament + 1 })
        .collect()
}

/// One part of an exported print: what one tool prints of one filament.
#[derive(Clone, Debug, PartialEq)]
pub struct PartSpec {
    pub filament: u8,
    /// The layers of the print it is made from, the base slab being layer
    /// 0: all of them, unless the filament is in its tool for only part of
    /// the print.
    pub layers: Range<usize>,
    /// What the slicer shows the part as.
    pub name: String,
    /// The slicer's number for the tool that prints it, from 1.
    pub extruder: usize,
}

/// A file to put in the 3MF beside the model: its path in the archive and
/// what it holds.
pub type Extra<'a> = (&'a str, &'a [u8]);

/// The folder of a 3MF that holds what photogen keeps of a print for
/// itself: what was planned, and what it was planned from. A slicer reads
/// the model and passes these by.
pub const OWN_FOLDER: &str = "photogen/";

/// Where a 3MF holds the description of the print in it
/// ([`crate::frame::PrintFile`]): each pixel's column of filaments, as it
/// was planned, which a photo of the print is later compared with.
pub const DESCRIPTION_PATH: &str = "photogen/print.json";

/// Writes a 3MF holding one object made of `parts`, each assigned to its
/// extruder as [`write_3mf`] says, with `extras` beside the model. Parts
/// with nothing in them are left out.
pub fn write_3mf_parts(
    volume: &PrintVolume,
    parts: &[PartSpec],
    title: &str,
    shift: Option<&CornerShift>,
    extras: &[Extra],
) -> Result<Vec<u8>, Error> {
    let failed = |e: &dyn std::fmt::Display| Error::Export(e.to_string());
    let mut model = String::from(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<model unit=\"millimeter\" xml:lang=\"en-US\" ",
        "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
        " <metadata name=\"Application\">photogen</metadata>\n",
        " <resources>\n",
    ));
    let mut settings = String::new();
    let mut components = String::new();
    for (index, part) in parts.iter().enumerate() {
        let mesh = volume.mesh_within(part.filament, part.layers.clone(), shift);
        if mesh.triangles.is_empty() {
            continue;
        }
        let id = index + 1;
        let extruder = part.extruder;
        let name = xml_escape(&part.name);
        let _ = writeln!(model, "  <object id=\"{id}\" type=\"model\" name=\"{name}\">\n   <mesh>\n    <vertices>");
        for v in &mesh.vertices {
            let [x, y, z] = v.map(coordinate);
            let _ = writeln!(model, "     <vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>");
        }
        model.push_str("    </vertices>\n    <triangles>\n");
        for [a, b, c] in &mesh.triangles {
            let _ = writeln!(model, "     <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
        }
        model.push_str("    </triangles>\n   </mesh>\n  </object>\n");
        let _ = writeln!(components, "    <component objectid=\"{id}\"/>");
        let _ = writeln!(
            settings,
            "    <part id=\"{id}\" subtype=\"normal_part\">\n      <metadata key=\"name\" value=\"{name}\"/>\n      \
             <metadata key=\"extruder\" value=\"{extruder}\"/>\n    </part>"
        );
    }
    if components.is_empty() {
        return Err(Error::Export("the print is empty".into()));
    }
    let assembly = parts.len() + 1;
    let title = xml_escape(title);
    let _ = write!(
        model,
        "  <object id=\"{assembly}\" type=\"model\" name=\"{title}\">\n   <components>\n{components}   </components>\n  \
         </object>\n </resources>\n <build>\n  <item objectid=\"{assembly}\"/>\n </build>\n</model>\n"
    );
    let settings = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n  <object id=\"{assembly}\">\n    \
         <metadata key=\"name\" value=\"{title}\"/>\n{settings}  </object>\n</config>\n"
    );

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    // Named as made on one kind of system whatever this one is, so that the
    // same print gives the same file from Windows, elsewhere or a browser.
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).system(zip::System::Unix);
    let files = [
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", RELATIONSHIPS.as_bytes()),
        ("3D/3dmodel.model", model.as_bytes()),
        ("Metadata/model_settings.config", settings.as_bytes()),
    ];
    for (path, content) in files.into_iter().chain(extras.iter().copied()) {
        zip.start_file(path, options).map_err(|e| failed(&e))?;
        zip.write_all(content).map_err(|e| failed(&e))?;
    }
    Ok(zip.finish().map_err(|e| failed(&e))?.into_inner())
}

/// Every edge of a closed, consistently wound mesh is used once in each
/// direction.
#[cfg(test)]
pub(crate) fn is_closed(mesh: &Mesh) -> bool {
    let mut edges: HashMap<([i64; 3], [i64; 3]), i32> = HashMap::new();
    let key = |v: [f64; 3]| v.map(|c| (c * 1e6).round() as i64);
    for t in &mesh.triangles {
        for i in 0..3 {
            let (a, b) = (key(mesh.vertices[t[i] as usize]), key(mesh.vertices[t[(i + 1) % 3] as usize]));
            *edges.entry((a, b)).or_default() += 1;
            *edges.entry((b, a)).or_default() -= 1;
        }
    }
    edges.values().all(|&n| n == 0)
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    fn volume(width: usize, layers: &[(f64, &[u8])]) -> PrintVolume {
        PrintVolume {
            width,
            height: layers[0].1.len() / width,
            pixel_mm: 0.5,
            layers: layers
                .iter()
                .map(|&(thickness_mm, cells)| VolumeLayer { thickness_mm, cells: cells.to_vec() })
                .collect(),
        }
    }

    #[test]
    fn mesh_volume_matches_cell_count() {
        // Filament 0 forms an L in the first layer and a single cell above it.
        let v = volume(3, &[(1.0, &[0, 1, 1, 0, 0, 1]), (0.25, &[0, 1, 1, EMPTY, EMPTY, EMPTY])]);
        let cell = 0.5 * 0.5;
        let zero = v.mesh(0);
        assert!((zero.volume() - cell * (3.0 * 1.0 + 0.25)).abs() < 1e-12);
        assert!(is_closed(&zero));
        let one = v.mesh(1);
        assert!((one.volume() - cell * (3.0 * 1.0 + 2.0 * 0.25)).abs() < 1e-12);
        assert!(is_closed(&one));
        assert!(v.mesh(2).triangles.is_empty());
        assert!((v.thickness_mm() - 1.25).abs() < 1e-12);
    }

    #[test]
    fn identical_footprints_merge_into_one_box() {
        let v = volume(2, &[(1.0, &[0, 0, 0, 0]), (0.1, &[0, 0, 0, 0]), (0.1, &[0, 0, 0, 1])]);
        assert_eq!(v.cuboids(0, &(0..3), &|_, _| false), [
            Cuboid { x: [0, 2], y: [0, 2], z: [0, 2] },
            Cuboid { x: [0, 2], y: [0, 1], z: [2, 3] },
            Cuboid { x: [0, 1], y: [1, 2], z: [2, 3] },
        ]);
        assert_eq!(v.mesh(0).triangles.len(), 36);
    }

    #[test]
    fn image_is_upright_seen_from_above() {
        // Filament 1 is the top-right pixel of a 2x2 image.
        let v = volume(2, &[(1.0, &[0, 1, 0, 0])]);
        let mesh = v.mesh(1);
        let min = mesh.vertices.iter().fold([f64::MAX; 3], |a, v| [a[0].min(v[0]), a[1].min(v[1]), a[2].min(v[2])]);
        assert_eq!(min, [0.5, 0.5, 0.0]);
    }

    #[test]
    fn archive_holds_parts_and_extruder_assignments() {
        let v = volume(2, &[(1.0, &[0, 0, 2, 2])]);
        let names = ["White".to_string(), "Unused".to_string(), "Black & \"blue\"".to_string()];
        let bytes = write_3mf(&v, &names, "test").unwrap();
        // Every part is recorded as made on the same kind of system,
        // whichever this is, so the file is the same from any of them.
        let entries: Vec<usize> = (0..bytes.len() - 4).filter(|&i| bytes[i..i + 4] == *b"PK\x01\x02").collect();
        assert_eq!(entries.len(), 4);
        assert!(entries.iter().all(|&i| bytes[i + 5] == zip::System::Unix as u8));
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut read = |path: &str| {
            let mut text = String::new();
            archive.by_name(path).unwrap().read_to_string(&mut text).unwrap();
            text
        };
        let model = read("3D/3dmodel.model");
        assert_eq!(model.matches("<object ").count(), 3);
        assert_eq!(model.matches("<triangle ").count(), 24);
        assert!(model.contains("name=\"Black &amp; &quot;blue&quot;\""));
        assert!(model.contains("<component objectid=\"1\"/>\n    <component objectid=\"3\"/>"));
        assert!(model.contains("<item objectid=\"4\"/>"));
        assert!(model.contains("<vertex x=\"1\" y=\"0.5\" z=\"1\"/>"));
        let settings = read("Metadata/model_settings.config");
        assert!(settings.contains("<object id=\"4\">"));
        assert!(settings.contains("<part id=\"3\" subtype=\"normal_part\">"));
        assert!(settings.contains("<metadata key=\"extruder\" value=\"3\"/>"));
        assert!(!settings.contains("Unused"));
        assert!(read("[Content_Types].xml").contains("3dmanufacturing-3dmodel+xml"));
        assert!(read("_rels/.rels").contains("/3D/3dmodel.model"));
    }

    use crate::cutout::{Part, smooth_edges, smooth_outline};

    /// Signed area seen from above of a horizontal triangle, or `None` for
    /// one that is not horizontal.
    fn area_from_above(mesh: &Mesh, t: &[u32; 3]) -> Option<(f64, f64)> {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
        (a[2] == b[2] && b[2] == c[2]).then(|| (a[2], ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0))
    }

    #[test]
    fn a_prism_on_a_bent_footprint_is_closed_and_faces_outward() {
        // A dart: the fourth corner pushed in past the first-to-third diagonal.
        let footprint = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.7, 0.3]];
        let mut mesh = Mesh::default();
        mesh.push_prism(footprint, [0.0, 0.5]);
        assert!(is_closed(&mesh));
        let shoelace: f64 = (0..4).map(|i| { let ([ax, ay], [bx, by]) = (footprint[i], footprint[(i + 1) % 4]); ax * by - bx * ay }).sum::<f64>() / 2.0;
        assert!((mesh.volume() - shoelace * 0.5).abs() < 1e-12);
        for t in &mesh.triangles {
            if let Some((z, area)) = area_from_above(&mesh, t) {
                assert!(if z > 0.0 { area > 0.0 } else { area < 0.0 }, "a cap faces the wrong way at {z}: {area}");
            }
        }
    }

    /// The corners of pixel `(x, y)` as the mesh places them, counter-clockwise from above.
    fn footprint(v: &PrintVolume, shift: &CornerShift, x: usize, y: usize) -> [[f64; 2]; 4] {
        let corner = |cx: usize, cy: usize| {
            let [dx, dy] = shift.shift[cy * (v.width + 1) + cx];
            [(cx as f64 + dx) * v.pixel_mm, (v.height as f64 - (cy as f64 + dy)) * v.pixel_mm]
        };
        [corner(x, y + 1), corner(x + 1, y + 1), corner(x + 1, y), corner(x, y)]
    }

    /// A blob of two filaments in one layer on a base, cut out of a 16 x 12
    /// print, with its outline smoothed.
    fn smoothed_blob() -> (PrintVolume, CornerShift, Vec<bool>) {
        let (width, height) = (16, 12);
        let printed: Vec<bool> = (0..width * height)
            .map(|p| {
                let (x, y) = ((p % width) as f64 - 7.5, (p / width) as f64 - 5.5);
                x * x / 36.0 + y * y / 16.0 < 1.0
            })
            .collect();
        let base: Vec<u8> = printed.iter().map(|&k| if k { 0 } else { EMPTY }).collect();
        let top: Vec<u8> = (0..width * height).map(|p| if !printed[p] { EMPTY } else if p % width < 8 { 1 } else { 2 }).collect();
        let v = PrintVolume { width, height, pixel_mm: 0.4, layers: vec![VolumeLayer { thickness_mm: 1.0, cells: base }, VolumeLayer { thickness_mm: 0.08, cells: top }] };
        let parts: Vec<Part> = printed.iter().map(|&k| if k { Part::Kept } else { Part::Discarded }).collect();
        let shift = smooth_outline(&parts, width, height);
        (v, shift, printed)
    }

    #[test]
    fn a_smoothed_outline_keeps_every_part_closed_and_the_parts_tiling() {
        let (v, shift, printed) = smoothed_blob();
        assert!(shift.shift.iter().any(|&s| s != [0.0; 2]), "the outline moved");
        assert!(shift.shift.iter().flatten().all(|d| d.abs() <= MAX_CORNER_SHIFT));
        let meshes: Vec<Mesh> = (0..3).map(|f| v.mesh_with(f, Some(&shift))).collect();
        for mesh in &meshes {
            assert!(is_closed(mesh));
            // Caps at the very bottom face down and those at the very top face up.
            for t in &mesh.triangles {
                if let Some((z, area)) = area_from_above(mesh, t) {
                    if z == 0.0 {
                        assert!(area < 0.0);
                    } else if (z - 1.08).abs() < 1e-9 {
                        assert!(area > 0.0);
                    }
                }
            }
        }
        // The parts fill the smoothed outline once over: the base is its
        // prism, and the two filaments above it share it between them.
        let mut outline = 0.0;
        for (p, _) in printed.iter().enumerate().filter(|&(_, &k)| k) {
            let (x, y) = (p % v.width, p / v.width);
            let corners = footprint(&v, &shift, x, y);
            let beyond = [(0isize, 1isize), (1, 0), (0, -1), (-1, 0)];
            for (side, (dx, dy)) in beyond.iter().enumerate() {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                let outside = nx < 0 || ny < 0 || nx >= v.width as isize || ny >= v.height as isize || !printed[ny as usize * v.width + nx as usize];
                if outside {
                    let ([ax, ay], [bx, by]) = (corners[side], corners[(side + 1) % 4]);
                    outline += (ax * by - bx * ay) / 2.0;
                }
            }
        }
        assert!((meshes[0].volume() - outline * 1.0).abs() < 1e-9, "{} {}", meshes[0].volume(), outline);
        assert!((meshes[1].volume() + meshes[2].volume() - outline * 0.08).abs() < 1e-9);
        // And hardly differ in volume from the pixels.
        let pixels = printed.iter().filter(|&&k| k).count() as f64 * 0.16;
        assert!((outline - pixels).abs() < 0.02 * pixels, "{outline} {pixels}");
    }

    #[test]
    fn a_staircase_outline_comes_out_nearly_straight() {
        // Printed to the right of the diagonal of a 24 x 24 print.
        let n = 24;
        let printed: Vec<bool> = (0..n * n).map(|p| p % n > p / n).collect();
        let parts: Vec<Part> = printed.iter().map(|&k| if k { Part::Kept } else { Part::Discarded }).collect();
        let shift = smooth_outline(&parts, n, n);
        // The staircase's corners lie on two lines, x = y and x = y + 1;
        // the straight edge it stands for runs half way between.
        let off = |cx: usize, cy: usize, [dx, dy]: [f64; 2]| ((cx as f64 + dx) - (cy as f64 + dy) - 0.5).abs() / 2f64.sqrt();
        let mut before: f64 = 0.0;
        let mut after: f64 = 0.0;
        for k in 6..n - 6 {
            for (cx, cy) in [(k, k), (k + 1, k)] {
                before = before.max(off(cx, cy, [0.0; 2]));
                after = after.max(off(cx, cy, shift.shift[cy * (n + 1) + cx]));
            }
        }
        assert!((before - 0.354).abs() < 0.001);
        assert!(after < 0.02, "{after}");
        // Corners on the print's edge stay where they are.
        for c in 0..=n {
            for corner in [c, n * (n + 1) + c, c * (n + 1), c * (n + 1) + n] {
                assert_eq!(shift.shift[corner], [0.0; 2]);
            }
        }
    }

    #[test]
    fn a_cliff_between_levels_is_smoothed_and_gives_way_to_an_outline() {
        // A level to the right of the diagonal of a 24 x 24 print: its
        // cliff is smoothed as the outline of the same shape would be.
        let n = 24;
        let raised = |p: usize| p % n > p / n;
        let standing: Vec<usize> = (0..n * n).map(|p| if raised(p) { 10 } else { 0 }).collect();
        let as_outline: Vec<Part> = (0..n * n).map(|p| if raised(p) { Part::Kept } else { Part::Discarded }).collect();
        let cliff = smooth_edges(None, Some(&standing), n, n);
        assert!(cliff.shift.iter().any(|&s| s != [0.0; 2]));
        assert_eq!(cliff, smooth_outline(&as_outline, n, n));
        // Levels at one height, or no levels, have nothing to smooth.
        assert_eq!(smooth_edges(None, Some(&vec![10; n * n]), n, n), CornerShift::none(n, n));
        assert_eq!(smooth_edges(None, None, n, n), CornerShift::none(n, n));

        // The same cliff across a disc cut out of the print: the disc's
        // outline moves as it does with no cliff, where the cliff meets it
        // too, and the cliff within the disc is smoothed.
        let disc: Vec<Part> = (0..n * n)
            .map(|p| {
                let (x, y) = ((p % n) as f64 - 11.5, (p / n) as f64 - 11.5);
                if x * x + y * y < 81.0 { Part::Kept } else { Part::Discarded }
            })
            .collect();
        let alone = smooth_outline(&disc, n, n);
        let both = smooth_edges(Some(&disc), Some(&standing), n, n);
        let kept = |x: usize, y: usize| disc[y * n + x] == Part::Kept;
        let mut within = 0;
        for cy in 1..n {
            for cx in 1..n {
                let around = [kept(cx - 1, cy - 1), kept(cx, cy - 1), kept(cx - 1, cy), kept(cx, cy)];
                let c = cy * (n + 1) + cx;
                if around.contains(&true) && around.contains(&false) {
                    assert_eq!(both.shift[c], alone.shift[c], "the outline at {cx}, {cy}");
                } else if around == [true; 4] && both.shift[c] != [0.0; 2] {
                    assert_eq!(alone.shift[c], [0.0; 2]);
                    within += 1;
                }
            }
        }
        assert!(within > 10, "{within}");

        // Printed with the level ten layers up, every part is closed and
        // the parts fill the print once over.
        let layer = |thickness_mm: f64, cell: &dyn Fn(usize) -> u8| VolumeLayer { thickness_mm, cells: (0..n * n).map(cell).collect() };
        let mut layers = vec![layer(1.0, &|_| 0)];
        layers.extend((0..11).map(|z| layer(0.08, &|p| if raised(p) { if z < 10 { 0 } else { 1 } } else if z == 0 { 2 } else { EMPTY })));
        let v = PrintVolume { width: n, height: n, pixel_mm: 0.4, layers };
        let meshes: Vec<Mesh> = (0..3).map(|f| v.mesh_with(f, Some(&cliff))).collect();
        assert!(meshes.iter().all(is_closed));
        let stepped: f64 = (0..3).map(|f| v.mesh(f).volume()).sum();
        let smooth: f64 = meshes.iter().map(Mesh::volume).sum();
        // The whole print loses or gains only what the cliff's move takes
        // from one level and gives the other, ten layers tall.
        assert!((smooth - stepped).abs() < 0.01 * stepped, "{smooth} {stepped}");
        assert_ne!(meshes[1], v.mesh(1));

        // Set in a larger print, as in a frame, the same corners move.
        let framed = cliff.set_in(n + 7, n + 5, 3, 2);
        assert_eq!((framed.width, framed.height), (n + 7, n + 5));
        for cy in 0..=n {
            for cx in 0..=n {
                assert_eq!(framed.shift[(cy + 2) * (n + 8) + cx + 3], cliff.shift[cy * (n + 1) + cx]);
            }
        }
        assert_eq!(framed.shift.iter().filter(|&&s| s != [0.0; 2]).count(), cliff.shift.iter().filter(|&&s| s != [0.0; 2]).count());
    }

    #[test]
    fn an_unmoved_grid_makes_the_same_mesh() {
        let (v, ..) = smoothed_blob();
        let still = CornerShift::none(v.width, v.height);
        for f in 0..3 {
            assert_eq!(v.mesh_with(f, Some(&still)), v.mesh(f));
            assert_eq!(v.mesh_with(f, None), v.mesh(f));
        }
        let names = ["A".to_string(), "B".to_string(), "C".to_string()];
        assert_eq!(write_3mf_with(&v, &names, "t", None).unwrap(), write_3mf(&v, &names, "t").unwrap());
    }

    #[test]
    fn empty_prints_are_rejected() {
        let v = volume(1, &[(1.0, &[EMPTY])]);
        assert!(write_3mf(&v, &["White".to_string()], "test").is_err());
    }
}
