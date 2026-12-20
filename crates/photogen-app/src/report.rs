//! What `photogen simulate` prints about a plan, in its words, for the
//! statistics panel: so a plan read on the screen and one read on the
//! command line say the same thing.

use photogen_core::color::to_hex;
use photogen_core::cutout::Part;
use photogen_core::filament::Filament;
use photogen_core::job::{Detail, Planned, SMALL_REGION_MM2, Settings, border_in_force};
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

impl Report {
    /// The report on `planned`, which was planned with `set` and `settings`.
    pub fn of(planned: &Planned, set: &[Filament], settings: &Settings) -> Self {
        let cover = &settings.cover;
        let Planned { size, config, plan, model, stats, .. } = planned;
        let name = |f: usize| set.get(f).map_or("?", |f| f.name.as_str());
        let layers = match &planned.detail {
            Detail::Flat { .. } => format!("{} color layers", config.color_layers),
            Detail::Relief { .. } => format!("relief of up to {} layers", config.color_layers),
        };
        // Where texture or relief makes the piece taller than its base and
        // color layers, its height in all, as the export gives it.
        let tall = planned.total_height_mm().map_or(String::new(), |t| format!(" x {t:.2}"));
        let print = match planned.piece_px() {
            // A cutout's size is the piece's, not its rectangle's.
            Some([left, top, right, bottom]) => format!(
                "Print: a piece {:.1} x {:.1}{tall} mm, {} x {} px at {} mm, cut from {:.0} x {:.0} mm; {layers} of {} mm on a {} mm base",
                (right - left) as f64 * size.pixel_mm,
                (bottom - top) as f64 * size.pixel_mm,
                right - left,
                bottom - top,
                size.pixel_mm,
                size.width_mm(),
                size.height_mm(),
                config.layer_height_mm,
                config.base_thickness_mm
            ),
            None => format!(
                "Print: {:.0} x {:.0}{tall} mm, {} x {} px at {} mm, {layers} of {} mm on a {} mm base",
                size.width_mm(),
                size.height_mm(),
                size.width_px,
                size.height_px,
                size.pixel_mm,
                config.layer_height_mm,
                config.base_thickness_mm
            ),
        };
        let piece = match planned.piece_px() {
            Some([left, top, right, bottom]) => format!(
                "a piece {:.1} x {:.1}{tall} mm",
                (right - left) as f64 * size.pixel_mm,
                (bottom - top) as f64 * size.pixel_mm
            ),
            None => format!("{:.0} x {:.0}{tall} mm", size.width_mm(), size.height_mm()),
        };
        let (pauses, no_loading) = pauses(planned, set, settings);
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
        let filaments = set
            .iter()
            .enumerate()
            .map(|(i, f)| format!("{}{}", describe(f), if i == planned.base { "  (base)" } else { "" }))
            .collect();
        let texture = planned.texture.as_ref().map(|rise| {
            let tallest = rise.iter().copied().max().unwrap_or(0);
            // Averaged over the subject alone when the rest is cut away.
            let subject: Vec<u8> = match &planned.cutout {
                Some(parts) => rise.iter().zip(parts).filter(|&(_, &p)| p == Part::Kept).map(|(&h, _)| h).collect(),
                None => rise.clone(),
            };
            let mean = subject.iter().map(|&h| f64::from(h)).sum::<f64>() / subject.len().max(1) as f64;
            format!(
                "{}: the base rises up to {tallest} layers ({:.2} mm) under the colors, {:.2} mm on average",
                if planned.levels.is_some() { "Levels and texture" } else { "Texture" },
                f64::from(tallest) * config.layer_height_mm,
                mean * config.layer_height_mm
            )
        });
        let cutout = planned.cutout_summary().map(|(share, pieces)| {
            let edge = if settings.border_mm > 0.0 {
                format!("with a {} mm border of {}", settings.border_mm, name(border_in_force(settings, set)))
            } else {
                "with no border".to_string()
            };
            format!(
                "Cutout: the subject is {:.1}% of the image, in {pieces} piece{}, {edge}; parts under {} mm wide dropped",
                100.0 * share,
                if pieces == 1 { "" } else { "s" },
                settings.cutout_min_width_mm
            )
        });

        let mut detail = Vec::new();
        match &planned.detail {
            Detail::Flat { colors, lightness: [dark, light], slab_order } => {
                if let Some(order) = slab_order {
                    let names: Vec<&str> = order.iter().map(|&f| name(f)).collect();
                    detail.push(format!("Slab order, bottom to top: {}", names.join(", ")));
                }
                if !cover.is_empty() {
                    let names: Vec<&str> = cover.iter().map(|&f| name(f)).collect();
                    detail.push(format!("Never on top: {}", names.join(", ")));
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
                detail.push("Ramps, bottom to top, up to the tallest column that uses each:".into());
                for (r, ramp) in ramps.iter().enumerate() {
                    let (members, tallest) = usage.ramps[r];
                    let tallest = usize::from(tallest);
                    let mut slabs: Vec<(u8, usize)> = Vec::new();
                    for &f in &ramp[..tallest.min(ramp.len())] {
                        match slabs.last_mut() {
                            Some((last, n)) if *last == f => *n += 1,
                            _ => slabs.push((f, 1)),
                        }
                    }
                    let text: Vec<String> = slabs.iter().map(|&(f, n)| format!("{n} x {}", name(usize::from(f)))).collect();
                    detail.push(format!(
                        "  {}: {:.0}% of the image; {}",
                        r + 1,
                        100.0 * members as f64 / usage.pixels.max(1) as f64,
                        if text.is_empty() { "bare base".to_string() } else { text.join(", ") }
                    ));
                }
                detail.push(format!(
                    "Relief height: mean {:.2} mm, tallest {:.2} mm above the base",
                    usage.mean_height * config.layer_height_mm,
                    f64::from(usage.tallest) * config.layer_height_mm
                ));
            }
        }

        let total_px = plan.width * plan.height;
        let layers = stats
            .layers
            .iter()
            .enumerate()
            .map(|(i, layer)| {
                let printed: usize = layer.pixels.iter().sum();
                let mut shares: Vec<String> = set
                    .iter()
                    .zip(&layer.pixels)
                    .filter(|&(_, &n)| n > 0)
                    .map(|(f, &n)| format!("{} {:.0}%", f.name, 100.0 * n as f64 / total_px as f64))
                    .collect();
                if printed < total_px {
                    shares.push(format!("empty {:.0}%", 100.0 * (total_px - printed) as f64 / total_px as f64));
                }
                LayerLine { number: i + 1, regions: layer.regions, small: layer.small_regions, shares: shares.join(", ") }
            })
            .collect();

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
                stats.regions(),
                stats.small_regions(),
                stats.tool_changes()
            ),
            changes: settings.printer.changes_note(),
            pauses,
            no_loading,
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
        let white = model.white();
        let (mean_mm, most_mm) = print.heights_mm();
        let mut detail = vec![
            format!(
                "The bare base passes {:.0}%, {:.0}% and {:.0}% of the light (red, green, blue); the frame, the darkest column, is {:.0} times darker in green",
                100.0 * white[0],
                100.0 * white[1],
                100.0 * white[2],
                print.contrast()
            ),
            format!("The picture stands {mean_mm:.2} mm on average and {most_mm:.2} mm at most"),
            "Mount it bed side toward the light".to_string(),
        ];
        let unmeasured: Vec<String> = set.iter().filter(|f| f.measured.is_none()).map(Filament::label).collect();
        if !unmeasured.is_empty() {
            detail.push(format!("No measured optics for {}: its colors here come from its library color and TD", unmeasured.join(", ")));
        }
        let total_px = plan.width * plan.height;
        let layers = layer_stats
            .iter()
            .enumerate()
            .map(|(i, layer)| {
                let printed: usize = layer.pixels.iter().sum();
                let mut shares: Vec<String> = set
                    .iter()
                    .zip(&layer.pixels)
                    .filter(|&(_, &n)| n > 0)
                    .map(|(f, &n)| format!("{} {:.0}%", f.name, 100.0 * n as f64 / total_px as f64))
                    .collect();
                if printed < total_px {
                    shares.push(format!("empty {:.0}%", 100.0 * (total_px - printed) as f64 / total_px as f64));
                }
                LayerLine { number: i + 1, regions: layer.regions, small: layer.small_regions, shares: shares.join(", ") }
            })
            .collect();
        let columns: std::collections::HashSet<&[u8]> = plan.stacks.chunks(plan.depth).collect();
        let holds = settings.printer.filaments;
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
/// prints it, from the sheet the export gives the person printing it; or,
/// where no loading prints it, a sentence saying so.
fn pauses(planned: &Planned, set: &[Filament], settings: &Settings) -> (Vec<String>, Option<String>) {
    match &planned.schedule {
        Some(schedule) if schedule.pauses() > 0 => {
            let labels: Vec<String> = set.iter().map(Filament::label).collect();
            let sheet = Sheet::of(schedule, &planned.volume(), &labels, &settings.printer, settings.first_layer_mm);
            (sheet.pause_lines(), None)
        }
        Some(_) => (Vec::new(), None),
        None => (
            Vec::new(),
            Some(format!(
                "No loading prints this: some layer needs more filaments at once than the {} holds. Choose no more for the print \
                 than it holds, and give a level filaments of its own (\"Its own…\" on its row of the levels) to change them at a pause.",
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
}
