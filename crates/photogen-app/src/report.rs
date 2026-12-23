//! What `photogen simulate` prints about a plan, in its words, and the same
//! facts as values for the statistics panel to lay out: so a plan read on
//! the screen and one read on the command line say the same thing.

use photogen_core::color::to_hex;
use photogen_core::cutout::{Hang, Part};
use photogen_core::filament::Filament;
use photogen_core::job::{Detail, Planned, SMALL_REGION_MM2, Settings, border_in_force};
use photogen_core::levels::Level;
use photogen_core::plan::ErrorStats;
use photogen_core::rearlit_job::RearLitPrint;
use photogen_core::swaps::Sheet;

/// One printed layer's line of the layer table.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LayerLine {
    /// Counted from 1 at the bottom.
    pub number: usize,
    pub regions: usize,
    pub small: usize,
    /// Each filament's share of the layer, and the empty share, as "Name 40%".
    pub shares: String,
    /// The same shares as values: each filament printed in the layer, by
    /// its place among the print's filaments, with its share of the
    /// layer's pixels, 0 to 1.
    pub parts: Vec<(usize, f64)>,
    /// The share of the layer's pixels left empty, 0 to 1.
    pub empty: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Report {
    /// The few numbers worth seeing at a glance: the print's size, its
    /// color error against the source and its tool changes.
    pub headline: String,
    /// Print size, resolution, layers and base.
    pub print: String,
    /// The filaments, the base marked.
    pub filaments: Vec<String>,
    /// For a print with levels, each with its share of the picture, its
    /// height and the texture over it.
    pub levels: Option<String>,
    /// For each level with filaments of its own, what they are, how many
    /// colors they print and what its slab is made of and lies on.
    pub sets: Vec<String>,
    /// For a print with levels, the mean color error over each.
    pub level_errors: Option<String>,
    /// How far the base rises, when it follows a depth map or levels.
    pub texture: Option<String>,
    /// How much of the image a cutout keeps, in how many pieces, and its
    /// border.
    pub cutout: Option<String>,
    /// Where a cutout's hole or loop is, and how it is made.
    pub hang: Option<String>,
    /// For a tab thinner than holds a key ring: a few words, and the
    /// sentence `simulate` prints after "Warning:".
    pub tab_warning: Option<(String, String)>,
    /// Slab order, never-on-top and printable colors when flat; ramps and
    /// heights in relief.
    pub detail: Vec<String>,
    /// What is taken for black.
    pub black: String,
    pub stacks: String,
    /// Error against the source image and against the fitted target.
    pub errors: Vec<(String, ErrorStats)>,
    pub layers_heading: String,
    pub layers: Vec<LayerLine>,
    pub total: String,
    /// What the changes of filament cost beyond a toolchanger's, on a
    /// printer that feeds one nozzle.
    pub changes: Option<String>,
    /// For a print of more filaments than the printer holds, each pause
    /// for filaments to be changed: its height and what goes in where.
    pub pauses: Vec<String>,
    /// For a print that needs more filaments at once than the printer
    /// holds, so that no loading prints it, a sentence saying so.
    pub no_loading: Option<String>,
    /// What the sentences above say, as numbers, names and colors.
    pub facts: Facts,
}

/// What kind of print a plan is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    #[default]
    Flat,
    Relief,
    RearLit,
}

/// The facts of a plan as values, in the groups the statistics panel
/// shows them in. Each is the number a sentence of the report states.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Facts {
    pub kind: Kind,
    pub print: PrintFacts,
    pub filaments: Vec<FilamentFact>,
    pub color: ColorFacts,
    /// For a relief, its ramps and heights.
    pub relief: Option<ReliefFacts>,
    /// For a print lit from behind, the light it passes and its heights.
    pub rear_lit: Option<RearLitFacts>,
    /// For a print with levels, each, the ground first.
    pub levels: Vec<LevelFact>,
    /// For each level with filaments of its own, how they were planned.
    pub sets: Vec<SetFact>,
    pub texture: Option<TextureFacts>,
    pub cutout: Option<CutoutFacts>,
    /// For a cutout with a hole, loop or tab to hang it by.
    pub hang: Option<HangFacts>,
    pub work: WorkFacts,
    /// For a print that changes filaments partway up, each pause.
    pub pauses: Vec<PauseFact>,
}

/// The print's size, resolution and layers.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrintFacts {
    /// Width and depth in mm: for a cutout, the piece's own, not its
    /// rectangle's.
    pub size_mm: [f64; 2],
    /// Its height in all, base included, where texture, relief or a loop
    /// makes it more than the base and color layers; for a print lit from
    /// behind, always.
    pub height_mm: Option<f64>,
    /// The print's pixels across and down: for a cutout, the piece's.
    pub pixels: [usize; 2],
    pub pixel_mm: f64,
    /// For a cutout, the rectangle it is cut from, in mm.
    pub cut_from_mm: Option<[f64; 2]>,
    /// Color layers; for a relief or a print lit from behind, the most
    /// any column has.
    pub layers: usize,
    pub layer_mm: f64,
    pub base_mm: f64,
    /// For a print lit from behind, the filament its base is made of and
    /// the width of its frame.
    pub base_of: Option<String>,
    pub frame_mm: Option<f64>,
}

/// One of the filaments the print was planned with.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FilamentFact {
    pub name: String,
    /// Its brand and name, as the library labels it.
    pub label: String,
    pub color: [u8; 3],
    pub td_mm: f64,
    pub material: String,
    /// Whether its optics were measured from a printed chart.
    pub measured: bool,
    /// Whether it makes the base; for a print lit from behind, whether it
    /// is the carrier, toward the light.
    pub base: bool,
    /// For a print lit from behind, how many of its layers lie under a
    /// pixel on average.
    pub layers: Option<f64>,
}

/// How the print's colors are judged, and what they can be.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ColorFacts {
    /// For each of the report's color errors, in its order, a short name
    /// for what the print is compared with.
    pub against: Vec<String>,
    /// For a flat print, the distinct colors its filaments can print.
    pub colors: Option<usize>,
    /// For a flat print, the lightness of the darkest and lightest of them,
    /// as seen, 0 to 100.
    pub lightness: Option<[f64; 2]>,
    /// The share of light the print's darkest tone reflects, 0 to 1, which
    /// is taken for black. None for a print lit from behind.
    pub black: Option<f64>,
    /// Distinct stacks of filament the picture uses (columns, lit from
    /// behind).
    pub stacks: usize,
    /// For a flat print in slabs, the filaments bottom to top.
    pub slab_order: Option<Vec<String>>,
    /// The filaments never printed on top.
    pub never_on_top: Vec<String>,
}

/// One ramp of a relief.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RampFact {
    /// Its share of the image, 0 to 1.
    pub share: f64,
    /// Its filaments bottom to top, each with its layers, up to the
    /// tallest column that uses it; none for bare base.
    pub slabs: Vec<(String, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReliefFacts {
    pub ramps: Vec<RampFact>,
    /// The image's mean and tallest heights above the base, in mm.
    pub mean_mm: f64,
    pub tallest_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RearLitFacts {
    /// The share of red, green and blue light the bare base passes, 0 to 1.
    pub passes: [f64; 3],
    /// How many times darker in green the frame, the darkest column, is
    /// than the bare base.
    pub contrast: f64,
    /// The picture's mean and greatest heights, in mm.
    pub mean_mm: f64,
    pub most_mm: f64,
    /// The filaments with no measured optics, by label.
    pub unmeasured: Vec<String>,
}

/// One level of a print with levels.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LevelFact {
    /// Its name as the user gave it, "" for none; the ground's is "".
    pub name: String,
    /// Its share of the picture (of the subject, in a cutout), 0 to 1.
    pub share: f64,
    /// Layers it rises above the ground, and as mm.
    pub layers: usize,
    pub height_mm: f64,
    /// The most texture rises over it, in mm, where it does.
    pub texture_mm: Option<f64>,
    /// The mean color error against the source image over it, for fewer
    /// than a dozen levels.
    pub error: Option<f32>,
}

/// How a level with filaments of its own was planned.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SetFact {
    /// The level's name, or its place ("level 2").
    pub level: String,
    pub filaments: Vec<String>,
    /// Distinct colors they print on its slab, and the lightness of the
    /// darkest and lightest, as seen, 0 to 100.
    pub colors: usize,
    pub lightness: [f64; 2],
    /// The filament its slab is made of.
    pub base: String,
    /// Where its slab lies on another filament: how thick it is and how
    /// it looks. None where its base is the print's.
    pub slab: Option<SlabFact>,
    /// With slabs, its filaments bottom to top.
    pub slab_order: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SlabFact {
    pub mm: f64,
    /// The filament under it.
    pub over: String,
    /// How light the bare slab is, as seen, and how light a whole base of
    /// its filament would be, 0 to 100.
    pub lightness: f64,
    pub whole: f64,
}

/// How far the base rises under the colors, levels and texture together.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TextureFacts {
    /// Whether the print has levels as well as, or in place of, texture.
    pub levels: bool,
    pub tallest_layers: usize,
    pub tallest_mm: f64,
    /// Averaged over the subject alone in a cutout.
    pub mean_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CutoutFacts {
    /// The subject's share of the image, 0 to 1.
    pub share: f64,
    pub pieces: usize,
    pub border_mm: f64,
    /// The filament of its border, where it has one.
    pub border_of: Option<String>,
    /// Parts narrower than this are dropped, in mm.
    pub min_width_mm: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HangFacts {
    pub kind: Hang,
    /// The centre of its hole or opening, in mm from the piece's left and
    /// top.
    pub at_mm: [f64; 2],
    /// The diameter of the hole, or of the loop's opening, in mm.
    pub hole_mm: f64,
    /// For a hole, the narrowest wall to the outline; for a loop, the
    /// width of its ring; for a tab, the tab round the hole; in mm.
    pub wall_mm: f64,
    /// For a hole, whether there was no room on the line toward the
    /// subject's centre, so that it is at the nearest place with room.
    pub moved: bool,
    /// For a loop or a tab, how tall it stands with the base, in mm, and
    /// in layers on the base.
    pub stands_mm: f64,
    pub layers: usize,
}

/// The work of printing it: tool changes and regions.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorkFacts {
    /// One for each filament printed in each layer: in the color layers,
    /// except lit from behind, where it is every layer.
    pub tool_changes: usize,
    pub regions: usize,
    /// Regions under [`SMALL_REGION_MM2`].
    pub small: usize,
}

/// One pause for filaments to be changed.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PauseFact {
    /// How tall the print stands when it pauses, in mm.
    pub height_mm: f64,
    /// Each change by the slicer's filament number (from 1): what comes
    /// out, if anything, and what goes in.
    pub changes: Vec<(usize, Option<String>, String)>,
}

/// Errors as the command line words them.
pub fn error_line(name: &str, e: &ErrorStats) -> String {
    format!(
        "Color error vs {name}: mean {:.1}, median {:.1}, 95% under {:.1}, worst {:.1}",
        e.mean, e.median, e.p95, e.max
    )
}

/// A filament as the command line lists it.
pub fn describe(f: &Filament) -> String {
    let source = if f.measured.is_some() { "  measured" } else { "" };
    format!("{}  {}  TD {}  {}{source}", f.label(), to_hex(f.color), f.td_mm, f.material)
}

/// A filament's facts, before its part in the print is known.
fn filament_fact(f: &Filament) -> FilamentFact {
    FilamentFact {
        name: f.name.clone(),
        label: f.label(),
        color: f.color,
        td_mm: f.td_mm,
        material: f.material.clone(),
        measured: f.measured.is_some(),
        ..FilamentFact::default()
    }
}

/// One printed layer of `layers` (counted from 0), with `pixels` of each of
/// the filaments `set` and `total_px` pixels in all.
fn layer_line(i: usize, set: &[Filament], pixels: &[usize], regions: usize, small: usize, total_px: usize) -> LayerLine {
    let printed: usize = pixels.iter().sum();
    let share = |n: usize| n as f64 / total_px as f64;
    let parts: Vec<(usize, f64)> =
        pixels.iter().enumerate().take(set.len()).filter(|&(_, &n)| n > 0).map(|(f, &n)| (f, share(n))).collect();
    let empty = if printed < total_px { share(total_px - printed) } else { 0.0 };
    let mut shares: Vec<String> = parts.iter().map(|&(f, s)| format!("{} {:.0}%", set[f].name, 100.0 * s)).collect();
    if printed < total_px {
        shares.push(format!("empty {:.0}%", 100.0 * empty));
    }
    LayerLine { number: i + 1, regions, small, shares: shares.join(", "), parts, empty }
}

/// What a level is called in the report: its name, or its place among the
/// levels, the ground being 0.
fn level_called(levels: &[Level], level: usize) -> String {
    match level.checked_sub(1).and_then(|i| levels.get(i)) {
        None => "the ground".to_string(),
        Some(named) if !named.name.is_empty() => named.name.clone(),
        Some(_) => format!("level {level}"),
    }
}

impl Report {
    /// The report on `planned`, which was planned with `set` and `settings`.
    pub fn of(planned: &Planned, set: &[Filament], settings: &Settings) -> Self {
        let cover = &settings.cover;
        let Planned { size, config, plan, model, stats, .. } = planned;
        let name = |f: usize| set.get(f).map_or("?", |f| f.name.as_str());
        let mm = |layers: usize| layers as f64 * config.layer_height_mm;
        let kind = match &planned.detail {
            Detail::Flat { .. } => Kind::Flat,
            Detail::Relief { .. } => Kind::Relief,
        };
        let layers = match kind {
            Kind::Relief => format!("relief of up to {} layers", config.color_layers),
            _ => format!("{} color layers", config.color_layers),
        };
        // Where texture or relief makes the piece taller than its base and
        // color layers, its height in all, as the export gives it.
        let height_mm = planned.total_height_mm();
        let tall = height_mm.map_or(String::new(), |t| format!(" x {t:.2}"));
        // A cutout's size is the piece's, not its rectangle's.
        let piece_px = planned.piece_px();
        let (size_mm, pixels) = match piece_px {
            Some([left, top, right, bottom]) => {
                ([(right - left) as f64 * size.pixel_mm, (bottom - top) as f64 * size.pixel_mm], [right - left, bottom - top])
            }
            None => ([size.width_mm(), size.height_mm()], [size.width_px, size.height_px]),
        };
        let print_facts = PrintFacts {
            size_mm,
            height_mm,
            pixels,
            pixel_mm: size.pixel_mm,
            cut_from_mm: piece_px.map(|_| [size.width_mm(), size.height_mm()]),
            layers: config.color_layers,
            layer_mm: config.layer_height_mm,
            base_mm: config.base_thickness_mm,
            base_of: None,
            frame_mm: None,
        };
        let print = match piece_px {
            Some(_) => format!(
                "Print: a piece {:.1} x {:.1}{tall} mm, {} x {} px at {} mm, cut from {:.0} x {:.0} mm; {layers} of {} mm on a {} mm base",
                size_mm[0],
                size_mm[1],
                pixels[0],
                pixels[1],
                size.pixel_mm,
                size.width_mm(),
                size.height_mm(),
                config.layer_height_mm,
                config.base_thickness_mm
            ),
            None => format!(
                "Print: {:.0} x {:.0}{tall} mm, {} x {} px at {} mm, {layers} of {} mm on a {} mm base",
                size_mm[0], size_mm[1], pixels[0], pixels[1], size.pixel_mm, config.layer_height_mm, config.base_thickness_mm
            ),
        };
        let piece = match piece_px {
            Some(_) => format!("a piece {:.1} x {:.1}{tall} mm", size_mm[0], size_mm[1]),
            None => format!("{:.0} x {:.0}{tall} mm", size_mm[0], size_mm[1]),
        };
        let (pauses, pause_facts, no_loading) = pauses(planned, set, settings);
        let stops = match (&planned.schedule, pauses.len()) {
            (None, _) => format!("; more filaments at once than the {} holds", settings.printer.name),
            (Some(_), 0) => String::new(),
            (Some(_), 1) => "; pauses once to change filaments".into(),
            (Some(_), n) => format!("; pauses {n} times to change filaments"),
        };
        let headline = format!(
            "{piece}; color error {:.1} mean, 95% under {:.1}; {} tool changes{stops}",
            stats.vs_source.mean,
            stats.vs_source.p95,
            stats.tool_changes()
        );
        let filament_facts: Vec<FilamentFact> =
            set.iter().enumerate().map(|(i, f)| FilamentFact { base: i == planned.base, ..filament_fact(f) }).collect();
        let filaments = set
            .iter()
            .enumerate()
            .map(|(i, f)| format!("{}{}", describe(f), if i == planned.base { "  (base)" } else { "" }))
            .collect();
        let texture_facts = planned.texture.as_ref().map(|rise| {
            let tallest = rise.iter().copied().max().unwrap_or(0);
            // Averaged over the subject alone when the rest is cut away.
            let subject: Vec<u8> = match &planned.cutout {
                Some(parts) => rise.iter().zip(parts).filter(|&(_, &p)| p == Part::Kept).map(|(&h, _)| h).collect(),
                None => rise.clone(),
            };
            let mean = subject.iter().map(|&h| f64::from(h)).sum::<f64>() / subject.len().max(1) as f64;
            TextureFacts {
                levels: planned.levels.is_some(),
                tallest_layers: usize::from(tallest),
                tallest_mm: f64::from(tallest) * config.layer_height_mm,
                mean_mm: mean * config.layer_height_mm,
            }
        });
        let texture = texture_facts.as_ref().map(|t| {
            format!(
                "{}: the base rises up to {} layers ({:.2} mm) under the colors, {:.2} mm on average",
                if t.levels { "Levels and texture" } else { "Texture" },
                t.tallest_layers,
                t.tallest_mm,
                t.mean_mm
            )
        });
        let cutout_facts = planned.cutout_summary().map(|(share, pieces)| CutoutFacts {
            share,
            pieces,
            border_mm: settings.border_mm,
            border_of: (settings.border_mm > 0.0).then(|| name(border_in_force(settings, set)).to_string()),
            min_width_mm: settings.cutout_min_width_mm,
        });
        let cutout = cutout_facts.as_ref().map(|c| {
            let edge = match &c.border_of {
                Some(of) => format!("with a {} mm border of {of}", c.border_mm),
                None => "with no border".to_string(),
            };
            format!(
                "Cutout: the subject is {:.1}% of the image, in {} piece{}, {edge}; parts under {} mm wide dropped",
                100.0 * c.share,
                c.pieces,
                if c.pieces == 1 { "" } else { "s" },
                c.min_width_mm
            )
        });

        let mut color_facts = ColorFacts {
            against: vec!["Photo".into(), "Target".into()],
            black: Some(model.black_level()),
            stacks: stats.stacks_used,
            never_on_top: cover.iter().map(|&f| name(f).to_string()).collect(),
            ..ColorFacts::default()
        };
        let mut relief_facts = None;
        let mut detail = Vec::new();
        match &planned.detail {
            Detail::Flat { colors, lightness: [dark, light], slab_order } => {
                color_facts.colors = Some(*colors);
                color_facts.lightness = Some([f64::from(dark * 100.0), f64::from(light * 100.0)]);
                color_facts.slab_order = slab_order.as_ref().map(|order| order.iter().map(|&f| name(f).to_string()).collect());
                if let Some(order) = &color_facts.slab_order {
                    detail.push(format!("Slab order, bottom to top: {}", order.join(", ")));
                }
                if !cover.is_empty() {
                    detail.push(format!("Never on top: {}", color_facts.never_on_top.join(", ")));
                }
                detail.push(format!(
                    "Printable colors: {colors} distinct, lightness {:.0}-{:.0} of 100 as seen",
                    dark * 100.0,
                    light * 100.0
                ));
            }
            Detail::Relief { ramps, .. } => {
                // Counted over the image alone: a cutout's subject.
                let usage = planned.relief_use().expect("a relief");
                let ramps: Vec<RampFact> = ramps
                    .iter()
                    .enumerate()
                    .map(|(r, ramp)| {
                        let (members, tallest) = usage.ramps[r];
                        let tallest = usize::from(tallest);
                        let mut slabs: Vec<(u8, usize)> = Vec::new();
                        for &f in &ramp[..tallest.min(ramp.len())] {
                            match slabs.last_mut() {
                                Some((last, n)) if *last == f => *n += 1,
                                _ => slabs.push((f, 1)),
                            }
                        }
                        let slabs = slabs.iter().map(|&(f, n)| (name(usize::from(f)).to_string(), n)).collect();
                        RampFact { share: members as f64 / usage.pixels.max(1) as f64, slabs }
                    })
                    .collect();
                detail.push("Ramps, bottom to top, up to the tallest column that uses each:".into());
                for (r, ramp) in ramps.iter().enumerate() {
                    let text: Vec<String> = ramp.slabs.iter().map(|(f, n)| format!("{n} x {f}")).collect();
                    detail.push(format!(
                        "  {}: {:.0}% of the image; {}",
                        r + 1,
                        100.0 * ramp.share,
                        if text.is_empty() { "bare base".to_string() } else { text.join(", ") }
                    ));
                }
                let relief = ReliefFacts {
                    ramps,
                    mean_mm: usage.mean_height * config.layer_height_mm,
                    tallest_mm: f64::from(usage.tallest) * config.layer_height_mm,
                };
                detail.push(format!("Relief height: mean {:.2} mm, tallest {:.2} mm above the base", relief.mean_mm, relief.tallest_mm));
                relief_facts = Some(relief);
            }
        }

        let total_px = plan.width * plan.height;
        let layers = stats
            .layers
            .iter()
            .enumerate()
            .map(|(i, layer)| layer_line(i, set, &layer.pixels, layer.regions, layer.small_regions, total_px))
            .collect();

        // The levels' errors are given for fewer than a dozen, as `simulate`
        // gives them.
        let errors_by_level = planned.level_errors().filter(|_| settings.levels.len() < 12);
        let level_facts = planned.level_use().map_or_else(Vec::new, |uses| {
            uses.iter()
                .enumerate()
                .map(|(i, used)| LevelFact {
                    name: i.checked_sub(1).and_then(|l| settings.levels.get(l)).map_or(String::new(), |l| l.name.clone()),
                    share: used.share,
                    layers: used.layers,
                    height_mm: mm(used.layers),
                    texture_mm: (used.texture > 0).then(|| mm(used.texture)),
                    error: errors_by_level.as_ref().and_then(|e| e.get(i).copied()),
                })
                .collect()
        });
        let set_facts = planned
            .sets
            .iter()
            .map(|s| SetFact {
                level: level_called(&settings.levels, s.level),
                filaments: s.filaments.iter().map(|&f| name(f).to_string()).collect(),
                colors: s.colors,
                lightness: [f64::from(100.0 * s.lightness[0]), f64::from(100.0 * s.lightness[1])],
                base: name(s.base).to_string(),
                slab: s.stands_on.map(|below| SlabFact {
                    mm: mm(s.slab_layers),
                    over: name(below).to_string(),
                    lightness: f64::from(100.0 * s.slab_lightness),
                    whole: f64::from(100.0 * s.base_lightness),
                }),
                slab_order: s.slab_order.as_ref().map(|order| order.iter().map(|&f| name(f).to_string()).collect()),
            })
            .collect();
        let hang_facts = planned.hang.as_ref().filter(|h| h.kind != Hang::None).map(|hang| {
            let px = |px: f64| px * size.pixel_mm;
            let [left, top, ..] = piece_px.unwrap_or([0; 4]);
            HangFacts {
                kind: hang.kind,
                at_mm: [px(hang.centre[0] + 0.5 - left as f64), px(hang.centre[1] + 0.5 - top as f64)],
                hole_mm: px(hang.hole_px),
                wall_mm: px(hang.wall_px),
                moved: hang.moved,
                stands_mm: config.base_thickness_mm + hang.layers as f64 * config.layer_height_mm,
                layers: hang.layers,
            }
        });

        let facts = Facts {
            kind,
            print: print_facts,
            filaments: filament_facts,
            color: color_facts,
            relief: relief_facts,
            rear_lit: None,
            levels: level_facts,
            sets: set_facts,
            texture: texture_facts,
            cutout: cutout_facts,
            hang: hang_facts,
            work: WorkFacts { tool_changes: stats.tool_changes(), regions: stats.regions(), small: stats.small_regions() },
            pauses: pause_facts,
        };

        Self {
            headline,
            print,
            filaments,
            levels: planned.levels_line(&settings.levels),
            sets: planned.sets_lines(&settings.levels, set),
            level_errors: level_errors(planned, settings),
            texture,
            cutout,
            hang: planned.hang_words(),
            tab_warning: planned.tab_warning().map(|w| (w.short, w.words)),
            detail,
            black: format!(
                "Colors are judged as the print is seen: the {:.1}% that its darkest tone reflects is taken for black",
                100.0 * model.black_level()
            ),
            stacks: format!("Distinct stacks used by this image: {}", stats.stacks_used),
            errors: vec![("source image".into(), stats.vs_source.clone()), ("fitted target".into(), stats.vs_target.clone())],
            layers_heading: format!("Layers, bottom to top (regions under {SMALL_REGION_MM2} mm² count as small):"),
            layers,
            total: format!(
                "Total: {} regions, {} small; {} tool changes in color layers",
                facts.work.regions, facts.work.small, facts.work.tool_changes
            ),
            changes: settings.printer.changes_note(),
            pauses,
            no_loading,
            facts,
        }
    }

    /// The report on a print made to be lit from behind, planned with `set`
    /// and `settings`, in the words `photogen rearlit` prints.
    pub fn of_rear_lit(print: &RearLitPrint, set: &[Filament], settings: &Settings) -> Self {
        let RearLitPrint { plan, model, options, pixel_mm, .. } = print;
        let stats = print.error_stats();
        let (width_mm, height_mm) = (plan.width as f64 * pixel_mm, plan.height as f64 * pixel_mm);
        let thickness_mm = options.thickness_mm(options.layers);
        let base_mm = options.thickness_mm(options.base_layers);
        let small_px = ((SMALL_REGION_MM2 / (pixel_mm * pixel_mm)).round() as usize).max(1);
        let layer_stats = plan.layer_stats(set.len(), small_px);
        let changes: usize = layer_stats.iter().map(|l| l.pixels.iter().filter(|&&n| n > 0).count()).sum();
        let (regions, small) = layer_stats.iter().fold((0, 0), |(r, s), l| (r + l.regions, s + l.small_regions));
        let carrier = set.get(print.carrier).map_or("?", |f| f.name.as_str());
        let average = print.layers_of(set.len());
        let filaments = set
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let role = if i == print.carrier { "  (carrier, toward the light)" } else { "" };
                format!("{}{role}: {:.1} layers under a pixel on average", describe(f), average[i])
            })
            .collect();
        let filament_facts = set
            .iter()
            .enumerate()
            .map(|(i, f)| FilamentFact { base: i == print.carrier, layers: Some(average[i]), ..filament_fact(f) })
            .collect();
        let white = model.white();
        let (mean_mm, most_mm) = print.heights_mm();
        let unmeasured: Vec<String> = set.iter().filter(|f| f.measured.is_none()).map(Filament::label).collect();
        let rear_lit = RearLitFacts { passes: white, contrast: print.contrast(), mean_mm, most_mm, unmeasured };
        let mut detail = vec![
            format!(
                "The bare base passes {:.0}%, {:.0}% and {:.0}% of the light (red, green, blue); the frame, the darkest column, is {:.0} times darker in green",
                100.0 * rear_lit.passes[0],
                100.0 * rear_lit.passes[1],
                100.0 * rear_lit.passes[2],
                rear_lit.contrast
            ),
            format!("The picture stands {:.2} mm on average and {:.2} mm at most", rear_lit.mean_mm, rear_lit.most_mm),
            "Mount it bed side toward the light".to_string(),
        ];
        if !rear_lit.unmeasured.is_empty() {
            detail.push(format!(
                "No measured optics for {}: its colors here come from its library color and TD",
                rear_lit.unmeasured.join(", ")
            ));
        }
        let total_px = plan.width * plan.height;
        let layers = layer_stats
            .iter()
            .enumerate()
            .map(|(i, layer)| layer_line(i, set, &layer.pixels, layer.regions, layer.small_regions, total_px))
            .collect();
        let columns: std::collections::HashSet<&[u8]> = plan.stacks.chunks(plan.depth).collect();
        let holds = settings.printer.filaments;
        let facts = Facts {
            kind: Kind::RearLit,
            print: PrintFacts {
                size_mm: [width_mm, height_mm],
                height_mm: Some(thickness_mm),
                pixels: [plan.width, plan.height],
                pixel_mm: *pixel_mm,
                cut_from_mm: None,
                layers: options.layers,
                layer_mm: options.layer_height_mm,
                base_mm,
                base_of: Some(carrier.to_string()),
                frame_mm: Some(settings.rear_lit.frame_mm),
            },
            filaments: filament_facts,
            color: ColorFacts { against: vec!["Picture".into()], stacks: columns.len(), ..ColorFacts::default() },
            rear_lit: Some(rear_lit),
            work: WorkFacts { tool_changes: changes, regions, small },
            ..Facts::default()
        };
        Self {
            headline: format!(
                "{width_mm:.0} x {height_mm:.0} x {thickness_mm:.2} mm, lit from behind; color error {:.1} mean, 95% under {:.1}; {changes} tool changes",
                stats.mean, stats.p95
            ),
            print: format!(
                "Print: {width_mm:.0} x {height_mm:.0} x {thickness_mm:.2} mm to be lit from behind, {} x {} px at {pixel_mm} mm, up to {} layers of {} mm on a {base_mm:.2} mm base of {carrier}, in a {} mm frame",
                plan.width, plan.height, options.layers, options.layer_height_mm, settings.rear_lit.frame_mm
            ),
            filaments,
            levels: None,
            sets: Vec::new(),
            level_errors: None,
            texture: None,
            cutout: None,
            hang: None,
            tab_warning: None,
            detail,
            black: "Colors are judged lit from behind: the bare base is taken for white, and the picture's tones are fitted to the light the columns pass".into(),
            stacks: format!("Distinct columns used by this image: {}", columns.len()),
            errors: vec![("picture fitted to the light".into(), stats)],
            layers_heading: format!("Layers, bottom to top (regions under {SMALL_REGION_MM2} mm² count as small):"),
            layers,
            total: format!("Total: {regions} regions, {small} small; {changes} tool changes"),
            changes: settings.printer.changes_note(),
            pauses: Vec::new(),
            no_loading: (set.len() > holds).then(|| {
                format!(
                    "This print uses {} filaments and the {} holds {holds} at once; a print lit from behind is exported without pauses for changing them",
                    set.len(),
                    settings.printer.name
                )
            }),
            facts,
        }
    }

    /// The whole report as the command line prints it, line by line.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.print.clone(), "Filaments:".into()];
        lines.extend(self.filaments.iter().map(|f| format!("  {f}")));
        lines.extend(self.levels.clone());
        lines.extend(self.sets.iter().cloned());
        lines.extend(self.level_errors.clone());
        lines.extend(self.texture.clone());
        lines.extend(self.cutout.clone());
        lines.extend(self.hang.clone());
        lines.extend(self.tab_warning.as_ref().map(|(_, words)| format!("Warning: {words}")));
        lines.extend(self.detail.iter().cloned());
        lines.push(self.black.clone());
        lines.push(self.stacks.clone());
        lines.extend(self.errors.iter().map(|(name, e)| error_line(name, e)));
        lines.push(self.layers_heading.clone());
        lines.extend(
            self.layers.iter().map(|l| format!("  {}: {} regions, {} small; {}", l.number, l.regions, l.small, l.shares)),
        );
        lines.push(self.total.clone());
        lines.extend(self.changes.clone());
        lines.extend(self.pauses.iter().cloned());
        lines.extend(self.no_loading.clone());
        lines
    }
}

/// For a print with levels, the mean color error over each, the ground
/// first, as `simulate` prints it: for fewer than a dozen levels, past
/// which the line would say little.
fn level_errors(planned: &Planned, settings: &Settings) -> Option<String> {
    let errors = planned.level_errors().filter(|_| settings.levels.len() < 12)?;
    let named: Vec<String> = errors
        .iter()
        .enumerate()
        .map(|(i, e)| match i.checked_sub(1).map(|l| settings.levels[l].name.as_str()) {
            None => format!("the ground {e:.1}"),
            Some("") => format!("level {i} {e:.1}"),
            Some(name) => format!("{name} {e:.1}"),
        })
        .collect();
    Some(format!("Mean color error vs source image by level: {}", named.join("; ")))
}

/// Each pause of a print that changes filaments partway up, as `simulate`
/// prints it and as values, from the sheet the export gives the person
/// printing it; or, where no loading prints it, a sentence saying so.
fn pauses(planned: &Planned, set: &[Filament], settings: &Settings) -> (Vec<String>, Vec<PauseFact>, Option<String>) {
    match &planned.schedule {
        Some(schedule) if schedule.pauses() > 0 => {
            let labels: Vec<String> = set.iter().map(Filament::label).collect();
            let sheet = Sheet::of(schedule, &planned.volume(), &labels, &settings.printer, settings.first_layer_mm);
            let facts = sheet
                .pauses
                .iter()
                .map(|p| PauseFact {
                    height_mm: p.height_mm,
                    changes: p.changes.iter().map(|(tool, out, put_in)| (tool + 1, out.clone(), put_in.clone())).collect(),
                })
                .collect();
            (sheet.pause_lines(), facts, None)
        }
        Some(_) => (Vec::new(), Vec::new(), None),
        None => (
            Vec::new(),
            Vec::new(),
            Some(format!(
                "No loading prints this: some layer needs more filaments at once than the {} holds. Choose no more for the print \
                 than it holds, and give a level filaments of its own (\"Its own\" under its Filaments, in Levels) to change them at a pause.",
                settings.printer.name
            )),
        ),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pictures::tests::{filaments, image};
    use photogen_core::job::{Maps, Mode, Order, run};

    #[test]
    fn a_flat_report_says_what_the_command_line_says() {
        let set = filaments();
        let settings = Settings { width_mm: 16.0, order: Order::Slabs, cover: vec![0], ..Settings::default() };
        let planned = run(&image(120, 90), &Maps::default(), &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        assert_eq!(report.print, "Print: 16 x 12 mm, 40 x 30 px at 0.4 mm, 5 color layers of 0.08 mm on a 1 mm base");
        let e = &planned.stats.vs_source;
        assert_eq!(
            report.headline,
            format!(
                "16 x 12 mm; color error {:.1} mean, 95% under {:.1}; {} tool changes",
                e.mean,
                e.p95,
                planned.stats.tool_changes()
            )
        );
        assert!(report.filaments[0].starts_with("Test Black  #141414  TD 0.3  PLA") && report.filaments[0].ends_with("(base)"));
        assert!(report.detail[0].starts_with("Slab order, bottom to top: "));
        assert_eq!(report.detail[1], "Never on top: Black");
        assert!(report.detail[2].starts_with("Printable colors: "));
        assert_eq!(report.stacks, format!("Distinct stacks used by this image: {}", planned.stats.stacks_used));
        let e = &planned.stats.vs_source;
        assert_eq!(
            error_line(&report.errors[0].0, &report.errors[0].1),
            format!("Color error vs source image: mean {:.1}, median {:.1}, 95% under {:.1}, worst {:.1}", e.mean, e.median, e.p95, e.max)
        );
        assert_eq!(report.layers.len(), 5);
        // Every layer of a level print is full, so its shares make the whole.
        assert!(report.layers.iter().all(|l| !l.shares.contains("empty")));
        assert_eq!(
            report.total,
            format!(
                "Total: {} regions, {} small; {} tool changes in color layers",
                planned.stats.regions(),
                planned.stats.small_regions(),
                planned.stats.tool_changes()
            )
        );
        assert!(report.texture.is_none() && report.cutout.is_none());
        assert_eq!(report.lines().len(), 2 + 4 + 3 + 2 + 2 + 1 + 5 + 1);
    }

    #[test]
    fn a_relief_report_lists_its_ramps_and_heights() {
        let set = filaments();
        let settings = Settings { width_mm: 16.0, mode: Mode::Relief, layers: Some(8), ramps: 2, ..Settings::default() };
        let planned = run(&image(60, 45), &Maps::default(), &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        assert!(report.print.contains("relief of up to 8 layers"));
        assert_eq!(report.detail[0], "Ramps, bottom to top, up to the tallest column that uses each:");
        assert!(report.detail[1].starts_with("  1: ") && report.detail[1].contains("% of the image; "));
        assert!(report.detail.last().unwrap().starts_with("Relief height: mean "));
        // Relief columns stop at different heights, so upper layers are partly empty.
        assert!(report.layers.last().unwrap().shares.contains("empty"));
    }

    #[test]
    fn a_report_on_levels_names_each_as_the_command_line_does() {
        use photogen_core::levels::Level;
        let set = filaments();
        let maps = Maps { objects: vec![crate::pictures::tests::middle(120, 90)], ..Maps::default() };
        let levels = vec![Level::named(1.0, "leaf")];
        let settings = Settings { width_mm: 32.0, levels, ..Settings::default() };
        let planned = run(&image(120, 90), &maps, &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        let line = report.levels.clone().unwrap();
        assert_eq!(Some(&line), planned.levels_line(&settings.levels).as_ref());
        assert!(line.contains("; leaf ") && line.contains(" at 1.04 mm (13 layers)"), "{line}");
        assert!(report.texture.as_ref().unwrap().starts_with("Levels and texture: the base rises up to 13 layers"));
        // The color error over each, by name.
        let errors = planned.level_errors().unwrap();
        assert_eq!(
            report.level_errors.as_deref(),
            Some(format!("Mean color error vs source image by level: the ground {:.1}; leaf {:.1}", errors[0], errors[1]).as_str())
        );
        // Said before the texture, as `simulate` prints them; with no
        // filaments of its own, nothing of sets or pauses.
        let lines = report.lines();
        let at = |start: &str| lines.iter().position(|l| l.starts_with(start)).unwrap();
        assert_eq!(at("Levels, bottom first") + 1, at("Mean color error vs source image by level"));
        assert_eq!(at("Mean color error vs source image by level") + 1, at("Levels and texture"));
        assert!(report.sets.is_empty() && report.pauses.is_empty() && report.no_loading.is_none());
        assert!(report.headline.ends_with(" tool changes"), "{}", report.headline);
        // Without levels there is no such line.
        let plain = Settings { levels: Vec::new(), ..settings };
        let planned = run(&image(120, 90), &maps, &set, &plain).unwrap();
        assert!(Report::of(&planned, &set, &plain).levels.is_none());
        assert!(Report::of(&planned, &set, &plain).level_errors.is_none());
    }

    /// The test filaments and two more, red and blue, for a level of its own.
    pub(crate) fn six() -> Vec<Filament> {
        let mut set = filaments();
        for (name, color) in [("Red", [200, 30, 30]), ("Blue", [30, 60, 200])] {
            set.push(Filament { name: name.into(), color, td_mm: 2.0, ..set[0].clone() });
        }
        set
    }

    /// The middle of the picture on a level 0.96 mm up, planned with White,
    /// Red and Blue on a slab of Red, on a print whose own filaments are
    /// the first four, as the core's own test of such a level has it.
    pub(crate) fn own_level() -> (Maps, Settings) {
        use photogen_core::levels::{Level, OwnSet};
        let maps = Maps { objects: vec![crate::pictures::tests::middle(120, 90)], ..Maps::default() };
        let own = OwnSet { filaments: vec![1, 4, 5], base: 4, cover: Vec::new() };
        let level = Level { filaments: Some(own), ..Level::named(0.96, "top") };
        (maps, Settings { width_mm: 16.0, levels: vec![level], print_set: Some(4), ..Settings::default() })
    }

    #[test]
    fn a_report_on_a_level_with_filaments_of_its_own_says_what_simulate_says_of_its_set_and_pauses() {
        let (set, (maps, settings)) = (six(), own_level());
        let planned = run(&image(120, 90), &maps, &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        assert_eq!(report.sets, planned.sets_lines(&settings.levels, &set));
        assert!(report.sets[0].starts_with("Filaments of top: White, Red, Blue; "), "{:?}", report.sets);
        // Every filament the job was given is listed, as `simulate` lists them.
        assert_eq!(report.filaments.len(), 6);
        // One pause, as the sheet the export gives says it.
        let schedule = planned.schedule.as_ref().unwrap();
        assert_eq!(schedule.pauses(), 1);
        let [pause] = report.pauses.as_slice() else { panic!("one pause: {:?}", report.pauses) };
        let labels: Vec<String> = set.iter().map(Filament::label).collect();
        let sheet = Sheet::of(schedule, &planned.volume(), &labels, &settings.printer, settings.first_layer_mm);
        assert_eq!(std::slice::from_ref(pause), sheet.pause_lines());
        assert!(pause.starts_with("Pause 1 of 1, with the print 1.40 mm tall, by the slicer's filament numbers: 1 from "), "{pause}");
        assert!(pause.contains(" to Test Red") && pause.contains(" to Test Blue"), "{pause}");
        assert!(report.headline.ends_with("; pauses once to change filaments"), "{}", report.headline);
        // In `simulate`'s order: the sets and the errors by level after the
        // levels, the pauses last.
        let lines = report.lines();
        let at = |start: &str| lines.iter().position(|l| l.starts_with(start)).unwrap();
        assert_eq!(at("Levels, bottom first") + 1, at("Filaments of top"));
        assert_eq!(at("Filaments of top") + 1, at("Mean color error vs source image by level"));
        assert_eq!(lines.last(), Some(pause));

        // Six filaments at once on four tools: no loading prints it, and
        // the report says so instead of listing pauses.
        let crowded = Settings { levels: Vec::new(), print_set: None, ..settings };
        let planned = run(&image(120, 90), &Maps::default(), &set, &crowded).unwrap();
        let report = Report::of(&planned, &set, &crowded);
        assert!(report.pauses.is_empty());
        assert!(report.no_loading.as_ref().unwrap().starts_with("No loading prints this: some layer needs more filaments at once than the Snapmaker U1 holds"));
        assert!(report.headline.ends_with("; more filaments at once than the Snapmaker U1 holds"), "{}", report.headline);
    }

    #[test]
    fn a_cutout_report_says_how_much_is_kept_and_its_border() {
        let set = filaments();
        let maps = Maps { keep: Some(crate::pictures::tests::middle(120, 90)), ..Maps::default() };
        let settings = Settings { width_mm: 32.0, cutout: true, border_mm: 1.2, ..Settings::default() };
        let planned = run(&image(120, 90), &maps, &set, &settings).unwrap();
        let (share, _) = planned.cutout_summary().unwrap();
        let report = Report::of(&planned, &set, &settings);
        // The lightest neutral filament makes the border when none is named.
        assert_eq!(
            report.cutout.as_deref(),
            Some(
                format!(
                    "Cutout: the subject is {:.1}% of the image, in 1 piece, with a 1.2 mm border of White; parts under 1.2 mm wide dropped",
                    100.0 * share
                )
                .as_str()
            )
        );
        // At a glance, the piece's own size.
        assert!(report.headline.starts_with("a piece "), "{}", report.headline);
        let named = Settings { border_filament: Some(2), ..settings.clone() };
        assert!(Report::of(&planned, &set, &named).cutout.unwrap().contains("border of Yellow"));
        let bare = Settings { border_mm: 0.0, ..settings.clone() };
        assert!(Report::of(&planned, &set, &bare).cutout.unwrap().contains(", with no border;"));
        assert!(report.tab_warning.is_none());

        // A tab as thin as a 1.0 mm piece is warned of, as `simulate` says it.
        let thin = Settings { hang: photogen_core::cutout::Hang::Tab, base_thickness_mm: 0.6, ..settings };
        let planned = run(&image(120, 90), &maps, &set, &thin).unwrap();
        let report = Report::of(&planned, &set, &thin);
        let (short, words) = report.tab_warning.clone().unwrap();
        assert_eq!(short, "1.00 mm tall: thin");
        assert!(report.lines().contains(&format!("Warning: {words}")));
    }

    /// The report said again from its facts alone, line by line as
    /// [`Report::lines`] says it; the lines with no facts of their own (the
    /// warnings and notes) are taken from the report as they are.
    fn said_by_facts(r: &Report) -> Vec<String> {
        let f = &r.facts;
        let p = &f.print;
        let mut lines = Vec::new();
        let tall = p.height_mm.map_or(String::new(), |t| format!(" x {t:.2}"));
        lines.push(match (f.kind, p.cut_from_mm) {
            (Kind::RearLit, _) => format!(
                "Print: {:.0} x {:.0}{tall} mm to be lit from behind, {} x {} px at {} mm, up to {} layers of {} mm on a {:.2} mm base of {}, in a {} mm frame",
                p.size_mm[0],
                p.size_mm[1],
                p.pixels[0],
                p.pixels[1],
                p.pixel_mm,
                p.layers,
                p.layer_mm,
                p.base_mm,
                p.base_of.as_deref().unwrap(),
                p.frame_mm.unwrap()
            ),
            (kind, cut) => {
                let layers = match kind {
                    Kind::Relief => format!("relief of up to {} layers", p.layers),
                    _ => format!("{} color layers", p.layers),
                };
                match cut {
                    Some([w, h]) => format!(
                        "Print: a piece {:.1} x {:.1}{tall} mm, {} x {} px at {} mm, cut from {w:.0} x {h:.0} mm; {layers} of {} mm on a {} mm base",
                        p.size_mm[0], p.size_mm[1], p.pixels[0], p.pixels[1], p.pixel_mm, p.layer_mm, p.base_mm
                    ),
                    None => format!(
                        "Print: {:.0} x {:.0}{tall} mm, {} x {} px at {} mm, {layers} of {} mm on a {} mm base",
                        p.size_mm[0], p.size_mm[1], p.pixels[0], p.pixels[1], p.pixel_mm, p.layer_mm, p.base_mm
                    ),
                }
            }
        });
        lines.push("Filaments:".into());
        for fil in &f.filaments {
            let measured = if fil.measured { "  measured" } else { "" };
            let line = format!("  {}  {}  TD {}  {}{measured}", fil.label, to_hex(fil.color), fil.td_mm, fil.material);
            lines.push(match fil.layers {
                Some(layers) => {
                    let role = if fil.base { "  (carrier, toward the light)" } else { "" };
                    format!("{line}{role}: {layers:.1} layers under a pixel on average")
                }
                None => format!("{line}{}", if fil.base { "  (base)" } else { "" }),
            });
        }
        let called = |i: usize, name: &str| match (i, name) {
            (0, _) => "the ground".to_string(),
            (_, "") => format!("level {i}"),
            (_, name) => name.to_string(),
        };
        if !f.levels.is_empty() {
            let named: Vec<String> = f
                .levels
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let texture = l.texture_mm.map_or(String::new(), |t| format!(", texture up to {t:.2} mm over it"));
                    format!("{} {:.1}% at {:.2} mm ({} layers){texture}", called(i, &l.name), 100.0 * l.share, l.height_mm, l.layers)
                })
                .collect();
            let of = if f.cutout.is_some() { "subject" } else { "picture" };
            lines.push(format!("Levels, bottom first, with their share of the {of}: {}", named.join("; ")));
        }
        for s in &f.sets {
            let slab = match &s.slab {
                Some(slab) => format!(
                    "on a {:.2} mm slab of {} over {}, lightness {:.0} of 100 as seen where a whole base of it is {:.0}",
                    slab.mm, s.base, slab.over, slab.lightness, slab.whole
                ),
                None => format!("on the print's base of {}", s.base),
            };
            let order = s.slab_order.as_ref().map_or(String::new(), |o| format!("; slab order, bottom to top: {}", o.join(", ")));
            lines.push(format!(
                "Filaments of {}: {}; {} colors, lightness {:.0}-{:.0} of 100 as seen, {slab}{order}",
                s.level,
                s.filaments.join(", "),
                s.colors,
                s.lightness[0],
                s.lightness[1]
            ));
        }
        if f.levels.iter().any(|l| l.error.is_some()) {
            let named: Vec<String> = f.levels.iter().enumerate().map(|(i, l)| format!("{} {:.1}", called(i, &l.name), l.error.unwrap())).collect();
            lines.push(format!("Mean color error vs source image by level: {}", named.join("; ")));
        }
        if let Some(t) = &f.texture {
            let what = if t.levels { "Levels and texture" } else { "Texture" };
            lines.push(format!(
                "{what}: the base rises up to {} layers ({:.2} mm) under the colors, {:.2} mm on average",
                t.tallest_layers, t.tallest_mm, t.mean_mm
            ));
        }
        if let Some(c) = &f.cutout {
            let edge = c.border_of.as_ref().map_or("with no border".to_string(), |of| format!("with a {} mm border of {of}", c.border_mm));
            let s = if c.pieces == 1 { "" } else { "s" };
            lines.push(format!(
                "Cutout: the subject is {:.1}% of the image, in {} piece{s}, {edge}; parts under {} mm wide dropped",
                100.0 * c.share,
                c.pieces,
                c.min_width_mm
            ));
        }
        if let Some(h) = &f.hang {
            let at = format!("centred {:.1} mm from the piece's left and {:.1} mm from its top", h.at_mm[0], h.at_mm[1]);
            lines.push(match h.kind {
                Hang::Hole => format!(
                    "Hangs by a {:.1} mm hole, {at}, with {:.1} mm of wall to the outline at its narrowest{}",
                    h.hole_mm,
                    h.wall_mm,
                    if h.moved { "; there was no room on the line from its place toward the subject's centre, so it is at the nearest place with room" } else { "" }
                ),
                Hang::Loop => format!(
                    "Hangs by a loop: a {:.1} mm ring round a {:.1} mm opening, {at}, standing {:.2} mm ({} layers on the base) where clear of the piece",
                    h.wall_mm, h.hole_mm, h.stands_mm, h.layers
                ),
                _ => format!(
                    "Hangs by a tab: the outline swells round a {:.1} mm hole, {at}, with {:.1} mm of tab round the hole, its top standing {:.2} mm ({} layers on the base)",
                    h.hole_mm, h.wall_mm, h.stands_mm, h.layers
                ),
            });
        }
        lines.extend(r.tab_warning.as_ref().map(|(_, words)| format!("Warning: {words}")));
        let c = &f.color;
        if let Some(order) = &c.slab_order {
            lines.push(format!("Slab order, bottom to top: {}", order.join(", ")));
        }
        if f.kind == Kind::Flat && !c.never_on_top.is_empty() {
            lines.push(format!("Never on top: {}", c.never_on_top.join(", ")));
        }
        if let (Some(colors), Some([dark, light])) = (c.colors, c.lightness) {
            lines.push(format!("Printable colors: {colors} distinct, lightness {dark:.0}-{light:.0} of 100 as seen"));
        }
        if let Some(relief) = &f.relief {
            lines.push("Ramps, bottom to top, up to the tallest column that uses each:".into());
            for (i, ramp) in relief.ramps.iter().enumerate() {
                let slabs: Vec<String> = ramp.slabs.iter().map(|(name, n)| format!("{n} x {name}")).collect();
                let slabs = if slabs.is_empty() { "bare base".to_string() } else { slabs.join(", ") };
                lines.push(format!("  {}: {:.0}% of the image; {slabs}", i + 1, 100.0 * ramp.share));
            }
            lines.push(format!("Relief height: mean {:.2} mm, tallest {:.2} mm above the base", relief.mean_mm, relief.tallest_mm));
        }
        if let Some(lit) = &f.rear_lit {
            let [red, green, blue] = lit.passes.map(|p| 100.0 * p);
            lines.push(format!(
                "The bare base passes {red:.0}%, {green:.0}% and {blue:.0}% of the light (red, green, blue); the frame, the darkest column, is {:.0} times darker in green",
                lit.contrast
            ));
            lines.push(format!("The picture stands {:.2} mm on average and {:.2} mm at most", lit.mean_mm, lit.most_mm));
            lines.push("Mount it bed side toward the light".into());
            if !lit.unmeasured.is_empty() {
                lines.push(format!("No measured optics for {}: its colors here come from its library color and TD", lit.unmeasured.join(", ")));
            }
        }
        lines.push(match c.black {
            Some(black) => format!(
                "Colors are judged as the print is seen: the {:.1}% that its darkest tone reflects is taken for black",
                100.0 * black
            ),
            None => r.black.clone(),
        });
        let stacks = if f.kind == Kind::RearLit { "columns" } else { "stacks" };
        lines.push(format!("Distinct {stacks} used by this image: {}", c.stacks));
        assert_eq!(c.against.len(), r.errors.len(), "a short name for each color error");
        lines.extend(r.errors.iter().map(|(name, e)| error_line(name, e)));
        lines.push(format!("Layers, bottom to top (regions under {SMALL_REGION_MM2} mm² count as small):"));
        for l in &r.layers {
            let mut shares: Vec<String> = l.parts.iter().map(|&(fil, s)| format!("{} {:.0}%", f.filaments[fil].name, 100.0 * s)).collect();
            if l.empty > 0.0 {
                shares.push(format!("empty {:.0}%", 100.0 * l.empty));
            }
            lines.push(format!("  {}: {} regions, {} small; {}", l.number, l.regions, l.small, shares.join(", ")));
        }
        let w = &f.work;
        let within = if f.kind == Kind::RearLit { "" } else { " in color layers" };
        lines.push(format!("Total: {} regions, {} small; {} tool changes{within}", w.regions, w.small, w.tool_changes));
        lines.extend(r.changes.clone());
        for (i, pause) in f.pauses.iter().enumerate() {
            let changes: Vec<String> = pause
                .changes
                .iter()
                .map(|(number, out, put_in)| match out {
                    Some(out) => format!("{number} from {out} to {put_in}"),
                    None => format!("{number} takes {put_in}"),
                })
                .collect();
            lines.push(format!(
                "Pause {} of {}, with the print {:.2} mm tall, by the slicer's filament numbers: {}",
                i + 1,
                f.pauses.len(),
                pause.height_mm,
                changes.join("; ")
            ));
        }
        lines.extend(r.no_loading.clone());
        lines
    }

    #[test]
    fn the_facts_are_the_numbers_the_sentences_say_for_every_kind_of_print() {
        let set = filaments();
        let check = |report: &Report| assert_eq!(said_by_facts(report), report.lines());

        // Flat, in slabs with one never on top; no levels, texture or cutout.
        let settings = Settings { width_mm: 16.0, order: Order::Slabs, cover: vec![0], ..Settings::default() };
        let planned = run(&image(120, 90), &Maps::default(), &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        check(&report);
        let f = &report.facts;
        assert_eq!(f.kind, Kind::Flat);
        assert_eq!((f.print.size_mm, f.print.pixels, f.print.height_mm), ([16.0, 12.0], [40, 30], None));
        assert!(f.levels.is_empty() && f.sets.is_empty() && f.texture.is_none() && f.cutout.is_none() && f.pauses.is_empty());
        assert_eq!(f.work.tool_changes, planned.stats.tool_changes());
        assert_eq!(f.color.against, ["Photo", "Target"]);
        assert!(f.filaments[0].base && !f.filaments[1].base);

        // A relief.
        let settings = Settings { width_mm: 16.0, mode: Mode::Relief, layers: Some(8), ramps: 2, ..Settings::default() };
        let planned = run(&image(60, 45), &Maps::default(), &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        check(&report);
        assert_eq!((report.facts.kind, report.facts.relief.as_ref().unwrap().ramps.len()), (Kind::Relief, 2));

        // With one level, and the same without it.
        use photogen_core::levels::Level;
        let maps = Maps { objects: vec![crate::pictures::tests::middle(120, 90)], ..Maps::default() };
        let settings = Settings { width_mm: 32.0, levels: vec![Level::named(1.0, "leaf")], ..Settings::default() };
        let planned = run(&image(120, 90), &maps, &set, &settings).unwrap();
        let report = Report::of(&planned, &set, &settings);
        check(&report);
        let levels = &report.facts.levels;
        assert_eq!(levels.len(), 2);
        assert_eq!((levels[1].name.as_str(), levels[1].layers), ("leaf", 13));
        assert_eq!(levels.iter().map(|l| l.error.unwrap()).collect::<Vec<_>>(), planned.level_errors().unwrap());
        assert!(report.facts.texture.as_ref().unwrap().levels);
        let plain = Settings { levels: Vec::new(), ..settings };
        let planned = run(&image(120, 90), &maps, &set, &plain).unwrap();
        let report = Report::of(&planned, &set, &plain);
        check(&report);
        assert!(report.facts.levels.is_empty());

        // A level with filaments of its own, which pauses once.
        let (six, (maps, settings)) = (six(), own_level());
        let planned = run(&image(120, 90), &maps, &six, &settings).unwrap();
        let report = Report::of(&planned, &six, &settings);
        check(&report);
        assert_eq!(report.facts.sets[0].level, "top");
        assert_eq!(report.facts.pauses.len(), 1);

        // A cutout, with a border and without, hung each way.
        let maps = Maps { keep: Some(crate::pictures::tests::middle(120, 90)), ..Maps::default() };
        let settings = Settings { width_mm: 32.0, cutout: true, border_mm: 1.2, ..Settings::default() };
        for settings in [settings.clone(), Settings { border_mm: 0.0, ..settings.clone() }] {
            let planned = run(&image(120, 90), &maps, &set, &settings).unwrap();
            let report = Report::of(&planned, &set, &settings);
            check(&report);
            assert_eq!(report.facts.cutout.as_ref().unwrap().border_of.is_some(), settings.border_mm > 0.0);
            assert_eq!(report.facts.print.cut_from_mm, Some([32.0, 24.0]));
        }
        for hang in [Hang::Hole, Hang::Loop, Hang::Tab] {
            let hung = Settings { hang, base_thickness_mm: 0.6, ..settings.clone() };
            let planned = run(&image(120, 90), &maps, &set, &hung).unwrap();
            let report = Report::of(&planned, &set, &hung);
            check(&report);
            assert_eq!(report.facts.hang.as_ref().map(|h| h.kind), Some(hang));
        }

        // A print lit from behind.
        use photogen_core::rearlit_job::RearLitSettings;
        let rear_lit = RearLitSettings { opening_mm: [24.0, 16.0], thickness_mm: 1.5, frame_mm: 2.0, ..RearLitSettings::default() };
        let settings = Settings { mode: Mode::RearLit, base: 1, rear_lit, ..Settings::default() };
        let print = photogen_core::rearlit_job::run(&image(60, 45), &Maps::default(), &set, &settings, &photogen_core::watch::unwatched).unwrap();
        let report = Report::of_rear_lit(&print, &set, &settings);
        check(&report);
        let f = &report.facts;
        assert_eq!((f.kind, f.print.base_of.as_deref(), f.color.against.len()), (Kind::RearLit, Some("White"), 1));
        assert!(f.filaments[1].base && f.filaments.iter().all(|fil| fil.layers.is_some()));
        assert!(f.color.black.is_none() && f.rear_lit.is_some());
    }
}
