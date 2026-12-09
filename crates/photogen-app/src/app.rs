//! The planning screen: inputs on the left, the source beside the predicted
//! print in the middle, statistics and export on the right. It reaches files
//! and threads only through [`Host`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, Color32, Pos2, Rect, RichText, Sense, TextureFilter, TextureHandle, TextureOptions, Ui, pos2,
    vec2,
};
use photogen_core::filament::Library;
use photogen_core::job::{Maps, Mode, Order, Settings, base_fits_layers};
use photogen_core::printer::Printer;
use photogen_core::raster::LinearImage;
use serde::{Deserialize, Serialize};

use crate::choice::Choice;
use crate::host::{Event, ExportReport, ExportRequest, FileKind, Host, Job, Outcome};
use crate::pictures::{self, Picture};
use crate::report::{self, Report};
use crate::schedule::Schedule;
use crate::view::{self, View};

/// What the screen is started with, from the command line.
#[derive(Clone, Debug, Default)]
pub struct Startup {
    pub image: Option<PathBuf>,
    pub depth: Option<PathBuf>,
    pub library: Option<PathBuf>,
    pub calibration: Option<PathBuf>,
    /// Queries such as "charcoal black", resolved against the library.
    pub filaments: Vec<String>,
    pub settings: Option<Settings>,
}

/// What is kept between runs of the app.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub library: Option<PathBuf>,
    pub calibration: Option<PathBuf>,
    pub choice: Choice,
    pub settings: Settings,
}

/// Everything a plan depends on, compared frame to frame to tell when to
/// plan again.
#[derive(Clone, Debug, PartialEq)]
struct Inputs {
    image: u64,
    depth: u64,
    library: u64,
    chosen: Vec<String>,
    settings: Settings,
}

/// A plan on screen, with the pictures already sent to the graphics card.
struct Shown {
    outcome: Outcome,
    textures: HashMap<Picture, TextureHandle>,
    /// The printed layer last drawn, counted from 0 at the bottom.
    layer: Option<(usize, TextureHandle)>,
}

/// How the slicer must be set up for an exported plan.
#[derive(Clone, Debug, Default)]
struct Slicing {
    layer_height_mm: f64,
    first_layer_mm: f64,
    /// The filament for each tool, first tool first.
    labels: Vec<String>,
}

/// An export, as the command line reports it.
struct Exported {
    report: ExportReport,
    slicing: Slicing,
}

pub struct App {
    host: Box<dyn Host>,
    printer: Printer,

    image: Option<(PathBuf, Arc<LinearImage>)>,
    image_preview: Option<TextureHandle>,
    depth: Option<(PathBuf, Arc<Maps>)>,
    library_path: Option<PathBuf>,
    calibration_path: Option<PathBuf>,
    library: Option<Library>,
    library_error: Option<String>,
    unmatched: Vec<String>,
    /// Filaments named on the command line, waiting for the library.
    queries: Option<Vec<String>>,
    /// Base and covered filaments from a settings file, as positions in the
    /// set, waiting for the set.
    positions: Option<(usize, Vec<usize>)>,
    choice: Choice,
    settings: Settings,
    /// Counts loads, so that a new image or library plans again.
    loads: [u64; 3],

    schedule: Schedule,
    inputs: Option<Inputs>,
    shown: Option<Shown>,
    plan_error: Option<String>,

    view: View,
    left: Picture,
    right: Picture,
    layer: usize,
    framed: bool,
    /// The plan being exported, as the slicer needs to know it.
    exporting: Option<Slicing>,
    exported: Option<Result<Exported, String>>,
    /// Notes and errors from loading files, newest last.
    messages: Vec<(bool, String)>,
}

impl App {
    /// A screen for `printer`, restoring what was `remembered` and then
    /// taking what `startup` names.
    pub fn new(mut host: Box<dyn Host>, printer: Printer, remembered: Option<Remembered>, startup: Startup) -> Self {
        let had_memory = remembered.is_some();
        let remembered = remembered.unwrap_or_default();
        let library_path = startup.library.or(remembered.library);
        let calibration_path = match (startup.calibration, had_memory) {
            (Some(path), _) => Some(path),
            (None, true) => remembered.calibration,
            (None, false) => host.default_calibration(),
        };
        let positions = startup.settings.as_ref().map(|s| (s.base, s.cover.clone()));
        let settings = startup.settings.unwrap_or(remembered.settings);
        host.load_library(library_path.clone(), calibration_path.clone());
        if let Some(path) = startup.image {
            host.load_image(path);
        }
        if let Some(path) = startup.depth {
            host.load_depth(path);
        }
        Self {
            host,
            printer,
            image: None,
            image_preview: None,
            depth: None,
            library_path,
            calibration_path,
            library: None,
            library_error: None,
            unmatched: Vec::new(),
            queries: (!startup.filaments.is_empty()).then_some(startup.filaments),
            positions,
            choice: remembered.choice,
            settings,
            loads: [0; 3],
            schedule: Schedule::default(),
            inputs: None,
            shown: None,
            plan_error: None,
            view: View::FIT,
            left: Picture::Source,
            right: Picture::Predicted,
            layer: 0,
            framed: false,
            exporting: None,
            exported: None,
            messages: Vec::new(),
        }
    }

    pub fn remembered(&self) -> Remembered {
        Remembered {
            library: self.library_path.clone(),
            calibration: self.calibration_path.clone(),
            choice: self.choice.clone(),
            settings: self.settings.clone(),
        }
    }

    /// Whether a plan is on screen and made from the inputs as they are.
    pub fn planned_and_current(&self) -> bool {
        self.shown.is_some() && !self.schedule.stale() && !self.schedule.running() && self.plan_error.is_none()
    }

    pub fn plan_error(&self) -> Option<&str> {
        self.plan_error.as_deref()
    }

    pub fn report(&self) -> Option<&Report> {
        self.shown.as_ref().map(|s| &s.outcome.report)
    }

    /// Which picture each side shows.
    pub fn show_pictures(&mut self, left: Picture, right: Picture) {
        (self.left, self.right) = (left, right);
    }

    pub fn show_layer(&mut self, layer: usize) {
        self.layer = layer;
    }

    /// Which part of the pictures shows, and how magnified.
    pub fn set_view(&mut self, view: View) {
        self.view = view;
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    fn note(&mut self, error: bool, text: impl Into<String>) {
        self.messages.push((error, text.into()));
        let excess = self.messages.len().saturating_sub(4);
        self.messages.drain(..excess);
    }

    fn handle(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Picked(kind, path) => match kind {
                FileKind::Image => self.host.load_image(path),
                FileKind::Depth => self.host.load_depth(path),
                FileKind::Library => {
                    self.library_path = Some(path);
                    self.reload_library();
                }
                FileKind::Calibration => {
                    self.calibration_path = Some(path);
                    self.reload_library();
                }
                FileKind::Settings => self.host.load_settings(path),
            },
            Event::Image { path, image, preview } => {
                self.image_preview = Some(ctx.load_texture("image", preview, texture_options()));
                self.image = Some((path, image));
                self.loads[0] += 1;
                self.view = View::FIT;
            }
            Event::Depth { path, depth } => {
                self.depth = Some((path, Arc::new(Maps { depth: Some(depth), ..Maps::default() })));
                self.loads[1] += 1;
            }
            Event::Library { library, unmatched } => {
                self.unmatched = unmatched;
                self.library_error = None;
                if let Some(queries) = self.queries.take() {
                    match Choice::from_queries(&library, &queries, self.printer.tools) {
                        Ok(choice) => self.choice = choice,
                        Err(e) => self.note(true, format!("--filaments: {e}")),
                    }
                }
                self.library = Some(library);
                self.loads[2] += 1;
            }
            Event::LibraryFailed(e) => {
                // Planning with another library's optics would mislead, so
                // nothing is planned until one can be read.
                self.library = None;
                self.library_error = Some(capitalize(&e));
                self.loads[2] += 1;
            }
            Event::Settings(settings) => {
                self.choice.take_positions(settings.base, &settings.cover);
                self.settings = *settings;
            }
            Event::Planned { ticket, result } => {
                self.schedule.finished(ticket);
                match result {
                    Ok(outcome) => {
                        self.plan_error = None;
                        self.layer = self.layer.min(outcome.planned.plan.depth.saturating_sub(1));
                        let fits = |p: Picture| outcome.pictures.has(p);
                        if !fits(self.left) {
                            self.left = Picture::Source;
                        }
                        if !fits(self.right) {
                            self.right = Picture::Predicted;
                        }
                        self.shown = Some(Shown { outcome: *outcome, textures: HashMap::new(), layer: None });
                    }
                    Err(e) => self.plan_error = Some(e),
                }
            }
            Event::Exported(result) => {
                let slicing = self.exporting.take().unwrap_or_default();
                self.exported = Some(result.map(|report| Exported { report, slicing }));
            }
            Event::Failed(e) => self.note(true, e),
            Event::Note(text) => self.note(false, text),
        }
    }

    fn reload_library(&mut self) {
        self.host.load_library(self.library_path.clone(), self.calibration_path.clone());
    }

    /// What would be planned now, or why nothing can be.
    fn job_inputs(&mut self) -> Result<(Inputs, Job), String> {
        let Some((_, image)) = &self.image else {
            return Err("Open an image, or drop one on the window, to plan a print".into());
        };
        let Some(library) = &self.library else {
            return Err(match &self.library_error {
                Some(e) => e.clone(),
                None => "Reading the filament library…".into(),
            });
        };
        if let Some((base, cover)) = self.positions.take() {
            self.choice.take_positions(base, &cover);
        }
        let resolved = self.choice.resolve(library, self.settings.mode).map_err(|e| capitalize(&e))?;
        let maps = self.depth.as_ref().map_or_else(|| Arc::new(Maps::default()), |(_, maps)| maps.clone());
        let settings = resolved.settings(&self.settings, self.depth.is_some());
        let inputs = Inputs {
            image: self.loads[0],
            depth: self.loads[1],
            library: self.loads[2],
            chosen: self.choice.chosen.clone(),
            settings: settings.clone(),
        };
        Ok((inputs, Job { ticket: 0, image: image.clone(), maps, set: resolved.set, settings }))
    }

    /// Reads answers, notices changed inputs and starts a plan when due.
    fn step(&mut self, ctx: &egui::Context) {
        for event in self.host.poll() {
            self.handle(ctx, event);
        }
        let now = ctx.input(|i| i.time);
        match self.job_inputs() {
            Ok((inputs, mut job)) => {
                if self.inputs.as_ref() != Some(&inputs) {
                    self.inputs = Some(inputs);
                    self.schedule.changed(now);
                    self.exported = None;
                }
                if self.schedule.due(now) {
                    job.ticket = self.schedule.start();
                    self.host.plan(job);
                }
            }
            Err(_) => {
                if self.inputs.take().is_some() {
                    self.schedule.changed(now);
                }
            }
        }
        if let Some(wait) = self.schedule.wait(now) {
            ctx.request_repaint_after_secs(wait as f32 + 0.01);
        }
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let reason = self.job_inputs().err();
            if self.schedule.running() {
                ui.spinner();
                ui.label("Planning…");
            } else if let Some(reason) = reason {
                ui.label(reason);
            } else if let Some(error) = &self.plan_error {
                ui.colored_label(ui.visuals().error_fg_color, format!("Cannot plan this: {error}"));
            } else if self.schedule.stale() || self.shown.is_none() {
                ui.label("Waiting for the controls to settle…");
            } else if let Some(shown) = &self.shown {
                ui.label(format!("Planned in {:.1} s", shown.outcome.seconds));
            }
            if let Some((error, text)) = self.messages.last() {
                ui.separator();
                if *error {
                    ui.colored_label(ui.visuals().error_fg_color, text);
                } else {
                    ui.label(text);
                }
            }
        });
    }

    fn inputs_panel(&mut self, ui: &mut Ui) {
        ui.heading("Image");
        ui.horizontal(|ui| {
            if ui.button("Open…").on_hover_text("Open a photo; or drop one on the window").clicked() {
                self.host.pick(FileKind::Image);
            }
            match &self.image {
                Some((path, image)) => {
                    ui.weak(format!("{} x {} px", image.width, image.height));
                    ui.add(egui::Label::new(file_name(path)).truncate()).on_hover_text(path.display().to_string());
                }
                None => {
                    ui.weak("none");
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Depth map:");
            if ui
                .button("Open…")
                .on_hover_text("A grayscale picture of the image in which lighter is nearer; flat prints then rise to follow the scene")
                .clicked()
            {
                self.host.pick(FileKind::Depth);
            }
            if let Some((path, _)) = &self.depth {
                let path = path.clone();
                if ui.button("Clear").clicked() {
                    self.depth = None;
                    self.loads[1] += 1;
                }
                ui.add(egui::Label::new(file_name(&path)).truncate()).on_hover_text(path.display().to_string());
            } else {
                ui.weak("none");
            }
        });

        ui.separator();
        ui.heading("Filaments");
        self.library_controls(ui);
        self.filament_list(ui);

        ui.separator();
        ui.horizontal(|ui| {
            ui.heading("Settings");
            if ui.small_button("Load…").on_hover_text("Load settings from a JSON file").clicked() {
                self.host.pick(FileKind::Settings);
            }
            if ui.small_button("Save…").on_hover_text("Save these settings as a JSON file").clicked() {
                let resolved = self.library.as_ref().and_then(|l| self.choice.resolve(l, self.settings.mode).ok());
                let settings = match resolved {
                    Some(resolved) => resolved.settings(&self.settings, self.depth.is_some()),
                    None => self.settings.clone(),
                };
                self.host.save_settings(&settings);
            }
            if ui.small_button("Defaults").on_hover_text("Put every setting back to its default").clicked() {
                self.settings = Settings::default();
            }
        });
        let has_depth = self.depth.is_some();
        let printer = self.printer;
        settings_controls(ui, &mut self.settings, has_depth, &printer);
    }

    fn library_controls(&mut self, ui: &mut Ui) {
        egui::Grid::new("library").num_columns(2).show(ui, |ui| {
            ui.label("Library:");
            ui.horizontal(|ui| {
                let name = self.library_path.as_deref().map_or("HueForge personal library".to_string(), file_name);
                ui.label(name).on_hover_text(
                    self.library_path.as_ref().map_or("HueForge's own personal library".into(), |p| p.display().to_string()),
                );
                if ui.small_button("Open…").on_hover_text("A HueForge filament library file").clicked() {
                    self.host.pick(FileKind::Library);
                }
                if self.library_path.is_some() && ui.small_button("HueForge's").clicked() {
                    self.library_path = None;
                    self.reload_library();
                }
            });
            ui.end_row();
            ui.label("Calibration:");
            ui.horizontal(|ui| {
                let name = self.calibration_path.as_deref().map_or("none".to_string(), file_name);
                ui.label(name).on_hover_text(
                    self.calibration_path
                        .as_ref()
                        .map_or("Filaments are estimated from color and TD".into(), |p| p.display().to_string()),
                );
                if ui
                    .small_button("Open…")
                    .on_hover_text("Measured filament optics to use in place of estimates from color and TD")
                    .clicked()
                {
                    self.host.pick(FileKind::Calibration);
                }
                if self.calibration_path.is_some() && ui.small_button("Clear").clicked() {
                    self.calibration_path = None;
                    self.reload_library();
                }
            });
            ui.end_row();
        });
        for label in self.unmatched.clone() {
            ui.weak(format!("Calibration for {label} matches no filament in the library"));
        }
    }

    fn filament_list(&mut self, ui: &mut Ui) {
        let Some(library) = &self.library else {
            match &self.library_error {
                Some(e) => ui.colored_label(ui.visuals().error_fg_color, e),
                None => ui.weak("Reading the library…"),
            };
            return;
        };
        let tools = self.printer.tools;
        let flat = self.settings.mode == Mode::Flat;
        ui.weak(format!(
            "Choose up to {tools}, one per tool of the {}. Tools are numbered in the order chosen.",
            self.printer.name
        ));
        let mut toggle = None;
        let mut base = None;
        let mut cover = None;
        egui::ScrollArea::vertical().id_salt("filaments").max_height(300.0).show(ui, |ui| {
            egui::Grid::new("filaments").num_columns(4).striped(true).show(ui, |ui| {
                ui.weak("Filament");
                ui.weak("TD mm");
                ui.weak("Base");
                ui.weak(if flat { "Never on top" } else { "" });
                ui.end_row();
                for f in library.filaments.iter().filter(|f| f.owned || self.choice.is_chosen(&f.label())) {
                    let label = f.label();
                    let chosen = self.choice.is_chosen(&label);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(f.color[0], f.color[1], f.color[2]));
                        let tool = self.choice.chosen.iter().position(|c| *c == label);
                        let mut on = chosen;
                        let full = !chosen && self.choice.chosen.len() >= tools;
                        let text = match tool {
                            Some(t) => format!("{} (tool {})", f.name, t + 1),
                            None => f.name.clone(),
                        };
                        let response = ui.add_enabled(!full, egui::Checkbox::new(&mut on, text));
                        let response = response.on_hover_text(report::describe(f));
                        if response.changed() {
                            toggle = Some(label.clone());
                        }
                        if f.measured.is_some() {
                            ui.label(RichText::new("measured").small().strong())
                                .on_hover_text("Measured from a printed chart; not estimated from color and TD");
                        }
                    });
                    ui.label(format!("{}", f.td_mm));
                    if chosen {
                        if ui.radio(self.choice.is_base(&label), "").on_hover_text("Makes the base slab").clicked() {
                            base = Some(label.clone());
                        }
                        if flat {
                            let mut covered = self.choice.is_covered(&label);
                            if ui
                                .checkbox(&mut covered, "")
                                .on_hover_text(
                                    "Never a stack's top layer. An opaque filament on top shows only its own matte surface; under a layer of a translucent one it keeps the depth of the rest of the print",
                                )
                                .changed()
                            {
                                cover = Some(label.clone());
                            }
                        } else {
                            ui.label("");
                        }
                    } else {
                        ui.label("");
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(label) = toggle {
            self.choice.toggle(&label, tools);
        }
        if let Some(label) = base {
            self.choice.set_base(&label);
        }
        if let Some(label) = cover {
            self.choice.toggle_cover(&label);
        }
    }

    /// Exports the plan on screen to `path`, or where the user says when it
    /// is `None`, with a frame if one is ticked.
    pub fn export(&mut self, path: Option<PathBuf>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let planned = &shown.outcome.planned;
        self.exporting = Some(Slicing {
            layer_height_mm: planned.config.layer_height_mm,
            first_layer_mm: planned.first_layer_mm,
            labels: shown.outcome.set.iter().map(|f| f.label()).collect(),
        });
        let request = ExportRequest {
            planned: planned.clone(),
            set: shown.outcome.set.clone(),
            title: self.image.as_ref().map(|(p, _)| file_stem(p)).unwrap_or_default(),
            framed: self.framed,
        };
        self.host.export(request, path);
    }

    /// Whether an export has finished, and its error if it failed.
    pub fn export_result(&self) -> Option<Result<(), &str>> {
        self.exported.as_ref().map(|e| e.as_ref().map(|_| ()).map_err(String::as_str))
    }

    pub fn set_framed(&mut self, framed: bool) {
        self.framed = framed;
    }

    fn statistics_panel(&mut self, ui: &mut Ui) {
        ui.heading("Export");
        let ready = self.planned_and_current();
        ui.horizontal(|ui| {
            let button = ui.add_enabled(ready, egui::Button::new("Export 3MF…"));
            let button = button.on_disabled_hover_text("Export once the plan is made from the current settings");
            if button.clicked() {
                self.export(None);
            }
            ui.checkbox(&mut self.framed, "Frame for photographing").on_hover_text(
                "Surround the print with a dark outline, a light band and a strip of tool swatches, so that a photo of it can be found, evenly lit and checked against the preview",
            );
        });
        match &self.exported {
            Some(Ok(e)) => {
                let [w, h, t] = e.report.size_mm;
                ui.label(format!(
                    "Wrote {} ({w:.0} x {h:.0} x {t:.2} mm, {:.1} MB)",
                    e.report.path.display(),
                    e.report.megabytes
                ));
                ui.label(format!(
                    "Slice with layer height {} mm, first layer height {} mm and 100% infill, and load:",
                    e.slicing.layer_height_mm, e.slicing.first_layer_mm
                ));
                for (i, label) in e.slicing.labels.iter().enumerate() {
                    ui.label(format!("    filament {}: {label}", i + 1));
                }
                ui.label(format!(
                    "Wrote {} (how the print should look from above) and {} (keep it: a photo of the print is compared with it)",
                    e.report.preview.display(),
                    e.report.description.display()
                ));
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("Export failed: {e}"));
            }
            None => {}
        }
        ui.separator();
        ui.heading("Statistics");
        let Some(shown) = &self.shown else {
            ui.weak("No plan yet.");
            return;
        };
        if self.schedule.stale() || self.plan_error.is_some() {
            ui.colored_label(ui.visuals().warn_fg_color, "From earlier settings: the current ones are not planned yet.");
        }
        let r = &shown.outcome.report;
        egui::ScrollArea::vertical().id_salt("statistics").show(ui, |ui| {
            // Keep text clear of the scroll bar.
            ui.set_max_width(ui.available_width() - 12.0);
            ui.label(&r.print);
            ui.label("Filaments:");
            for f in &r.filaments {
                ui.label(format!("    {f}"));
            }
            if let Some(texture) = &r.texture {
                ui.label(texture);
            }
            for line in &r.detail {
                ui.label(line);
            }
            ui.label(&r.black);
            ui.label(&r.stacks);
            ui.add_space(4.0);
            ui.label("Color error");
            egui::Grid::new("errors").num_columns(5).striped(true).show(ui, |ui| {
                for heading in ["vs", "mean", "median", "95% under", "worst"] {
                    ui.weak(heading);
                }
                ui.end_row();
                for (name, e) in &r.errors {
                    ui.label(*name);
                    for value in [e.mean, e.median, e.p95, e.max] {
                        ui.label(format!("{value:.1}"));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(&r.total);
            egui::CollapsingHeader::new(format!("Layers ({})", r.layers.len())).id_salt("layers").show(ui, |ui| {
                ui.label(&r.layers_heading);
                for l in &r.layers {
                    ui.label(format!("{}: {} regions, {} small; {}", l.number, l.regions, l.small, l.shares));
                }
            });
        });
    }

    fn pictures_panel(&mut self, ui: &mut Ui) {
        let available: Vec<Picture> = match &self.shown {
            Some(shown) => Picture::ALL.into_iter().filter(|&p| shown.outcome.pictures.has(p)).collect(),
            None => vec![Picture::Source],
        };
        let depth = self.shown.as_ref().map_or(0, |s| s.outcome.planned.plan.depth);
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            for (side, picture) in [("first", &mut self.left), ("second", &mut self.right)] {
                egui::ComboBox::new(side, "")
                    .selected_text(picture.name())
                    .show_ui(ui, |ui| {
                        for &p in &available {
                            ui.selectable_value(picture, p, p.name()).on_hover_text(p.help());
                        }
                    })
                    .response
                    .on_hover_text(format!("What the {side} picture shows"));
            }
            if ui.add_enabled(!self.view.is_fit(), egui::Button::new("Fit")).clicked() {
                self.view = View::FIT;
            }
            ui.weak("Scroll to zoom, drag to move, double-click to fit");
        });
        if (self.left == Picture::Layer || self.right == Picture::Layer) && depth > 0 {
            ui.horizontal(|ui| {
                let mut number = self.layer + 1;
                ui.label("Printed layer");
                ui.add(slider(&mut number, 1..=depth).text(format!("of {depth}, counted from the base up")));
                self.layer = number - 1;
            });
        }

        let textures = [self.texture(ui.ctx(), self.left), self.texture(ui.ctx(), self.right)];
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let size = textures.iter().flatten().next().map_or([3, 2], |t| t.resolution());
        let panes = view::arrange(area, 6.0, size);
        for (i, (pane, texture)) in panes.into_iter().zip(textures).enumerate() {
            let picture = if i == 0 { self.left } else { self.right };
            let response = ui.interact(pane, ui.scope_id().with(("pane", i)), Sense::click_and_drag());
            let painter = ui.painter_at(pane);
            painter.rect_filled(pane, 0.0, ui.visuals().extreme_bg_color);
            match &texture {
                Some(texture) => {
                    let size = texture.resolution();
                    if response.double_clicked() {
                        self.view = View::FIT;
                    }
                    if response.dragged() {
                        self.view.pan(pane, size, response.drag_delta());
                    }
                    if let Some(cursor) = response.hover_pos() {
                        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                        let factor = (scroll * 0.003).exp() * zoom;
                        if factor != 1.0 {
                            self.view.zoom_about(pane, size, cursor, factor);
                        }
                    }
                    let placed = self.view.placement(pane, size);
                    painter.image(texture.id(), placed, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                    let caption = match picture {
                        Picture::Layer => format!("Layer {} of {depth}", self.layer + 1),
                        p if self.shown.is_none() => format!("{} (not yet planned)", p.name()),
                        p => p.name().to_string(),
                    };
                    caption_at(&painter, pane, &caption);
                }
                None => {
                    let text = match picture {
                        Picture::Source => "No image",
                        _ => "No plan yet",
                    };
                    painter.text(pane.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(16.0), ui.visuals().weak_text_color());
                }
            }
        }
    }

    /// The texture of a picture of the plan on screen, sent to the
    /// graphics card the first time it is shown.
    fn texture(&mut self, ctx: &egui::Context, picture: Picture) -> Option<TextureHandle> {
        let Some(shown) = &mut self.shown else {
            return (picture == Picture::Source).then(|| self.image_preview.clone()).flatten();
        };
        if picture == Picture::Layer {
            let layer = self.layer.min(shown.outcome.planned.plan.depth.saturating_sub(1));
            if shown.layer.as_ref().is_none_or(|(l, _)| *l != layer) {
                let image = pictures::layer(&shown.outcome.planned.plan, layer, &shown.outcome.set);
                shown.layer = Some((layer, ctx.load_texture("layer", image, texture_options())));
            }
            return shown.layer.as_ref().map(|(_, t)| t.clone());
        }
        if let Some(texture) = shown.textures.get(&picture) {
            return Some(texture.clone());
        }
        let image = shown.outcome.pictures.get(picture)?.clone();
        let texture = ctx.load_texture(picture.name(), image, texture_options());
        shown.textures.insert(picture, texture.clone());
        Some(texture)
    }

    /// Draws the whole screen; what [`eframe::App::ui`] calls.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.step(&ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if let Some(path) = dropped.into_iter().next() {
            self.host.load_image(path);
        }

        egui::Panel::bottom("status").show(ui, |ui| self.status(ui));
        egui::Panel::left("inputs").default_size(390.0).size_range(300.0..=600.0).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("inputs").show(ui, |ui| self.inputs_panel(ui));
        });
        egui::Panel::right("statistics").default_size(400.0).size_range(280.0..=700.0).show(ui, |ui| {
            self.statistics_panel(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| self.pictures_panel(ui));

        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let screen = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(160));
            painter.text(screen.center(), egui::Align2::CENTER_CENTER, "Drop an image to plan it", egui::FontId::proportional(24.0), Color32::WHITE);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.remembered());
    }
}

/// One control per setting, each showing the value the core will use.
/// Controls that do not apply to the current mode are not shown.
fn settings_controls(ui: &mut Ui, s: &mut Settings, has_depth: bool, printer: &Printer) {
    let flat = s.mode == Mode::Flat;
    egui::Grid::new("settings").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Mode").on_hover_text(
            "Flat: a level top with color mixed through a few layers. Relief: height follows the image's tones, with a filament ramp per region",
        );
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.mode, Mode::Flat, "Flat");
            ui.radio_value(&mut s.mode, Mode::Relief, "Relief");
        });
        ui.end_row();

        ui.label("Printed width").on_hover_text("Printed width in mm");
        ui.add(slider(&mut s.width_mm, 10.0..=printer.bed_mm[0]).suffix(" mm").max_decimals(1));
        ui.end_row();

        ui.label("Pixel size").on_hover_text("Size of one printed pixel in mm; auto is the nozzle diameter");
        let in_force = s.pixel_in_force(printer);
        auto(ui, &mut s.pixel_mm, in_force, |ui, v| {
            ui.add(slider(v, 0.2..=1.2).suffix(" mm").max_decimals(2))
        });
        ui.end_row();

        ui.label("Crop").on_hover_text(
            "Print only part of the image: its left, top, right and bottom edges as fractions of the image's width and height",
        );
        ui.horizontal(|ui| {
            let mut cropped = s.crop.is_some();
            if ui.checkbox(&mut cropped, "").on_hover_text("Print only part of the image").changed() {
                s.crop = cropped.then_some([0.0, 0.0, 1.0, 1.0]);
            }
            let mut edges = s.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            ui.add_enabled_ui(cropped, |ui| {
                for (edge, name) in edges.iter_mut().zip(["left", "top", "right", "bottom"]) {
                    ui.add(egui::DragValue::new(edge).range(0.0..=1.0).speed(0.005).max_decimals(3))
                        .on_hover_text(name);
                }
            });
            if cropped {
                s.crop = Some(edges);
            }
        });
        ui.end_row();

        let layers_help = if flat { "Thin color layers above the base" } else { "The tallest a relief column may be, in layers" };
        ui.label(if flat { "Color layers" } else { "Relief layers" }).on_hover_text(layers_help);
        let in_force = s.stack_config().color_layers;
        let most = if flat { 12 } else { 60 };
        auto(ui, &mut s.layers, in_force, |ui, v| ui.add(slider(v, 1..=most)));
        ui.end_row();

        ui.label("Layer height").on_hover_text("Height of each color layer in mm");
        ui.add(slider(&mut s.layer_height_mm, 0.04..=0.32).suffix(" mm").step_by(0.01).max_decimals(2));
        ui.end_row();

        ui.label("Base thickness").on_hover_text("Thickness of the base slab in mm");
        ui.add(slider(&mut s.base_thickness_mm, 0.0..=3.0).suffix(" mm").step_by(0.02).max_decimals(2));
        ui.end_row();

        ui.label("First layer").on_hover_text("First layer height the slicer will use, in mm");
        ui.add(slider(&mut s.first_layer_mm, 0.08..=0.4).suffix(" mm").step_by(0.01).max_decimals(2));
        ui.end_row();

        if !base_fits_layers(s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm) {
            ui.label("");
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "A {} mm base is not a {} mm first layer plus whole {} mm layers, so it cannot be exported",
                    s.base_thickness_mm, s.first_layer_mm, s.layer_height_mm
                ),
            );
            ui.end_row();
        }

        ui.label("Fit lightness").on_hover_text("Compress the image's tones into what the filaments can print instead of clipping them");
        ui.checkbox(&mut s.fit_lightness, "compress tones to the printable range");
        ui.end_row();

        if flat {
            ui.label("Dither").on_hover_text("Error-diffusion strength from 0 (off) to 1");
            ui.add(slider(&mut s.dither, 0.0..=1.0));
            ui.end_row();

            ui.label("Order").on_hover_text("How filaments may be arranged within a stack");
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.order, Order::Free, "Free")
                    .on_hover_text("Any filament in any layer: the most colors, the most fragmented layers");
                ui.radio_value(&mut s.order, Order::Slabs, "Slabs")
                    .on_hover_text("Each filament forms one slab per pixel, in the best single order for the image");
            });
            ui.end_row();
        }

        ui.label("Smoothness").on_hover_text(
            "Color error traded for coherence: what a pixel accepts per layer to match a neighbour's stack when flat, or what a pixel of border between regions on different ramps costs in relief (0 = off)",
        );
        let in_force = s.smoothness_in_force();
        auto(ui, &mut s.smoothness, in_force, |ui, v| ui.add(slider(v, 0.0..=20.0).logarithmic(true).smallest_positive(0.05)));
        ui.end_row();

        ui.label("Smallest region").on_hover_text(
            "Absorb regions smaller than this area in mm²: of one filament in a layer when flat, of one ramp in relief (0 = off)",
        );
        let in_force = s.min_region_in_force();
        auto(ui, &mut s.min_region_mm2, in_force, |ui, v| {
            ui.add(slider(v, 0.0..=50.0).logarithmic(true).smallest_positive(0.1).suffix(" mm²"))
        });
        ui.end_row();

        if !flat {
            ui.label("Ramps").on_hover_text("How many filament ramps the image may be divided between");
            ui.add(slider(&mut s.ramps, 1..=pictures::RAMP_COLORS.len()));
            ui.end_row();

            ui.label("Height smoothness").on_hover_text("Color error a pixel accepts per layer of height closer to a neighbour");
            ui.add(slider(&mut s.height_smoothness, 0.0..=5.0));
            ui.end_row();
        }

        if flat && has_depth {
            ui.label("Texture height").on_hover_text(
                "How far the nearest point of the scene stands above the farthest, in mm. The base rises by this much under the colors, following the depth map. 0 leaves the print level",
            );
            ui.add(slider(&mut s.texture_mm, 0.0..=3.0).suffix(" mm").step_by(0.02).max_decimals(2));
            ui.end_row();
        }
    });
}

/// A slider over `range` that leaves a value from outside it alone (from a
/// settings file, say) until the user moves it: the range is only for
/// dragging.
fn slider<Num: egui::emath::Numeric>(value: &mut Num, range: std::ops::RangeInclusive<Num>) -> egui::Slider<'_> {
    egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits)
}

/// A control for a setting the core fills in when it is unset: "auto"
/// shows the value in force and stores nothing; unticking it starts from
/// that value.
fn auto<T: Copy>(ui: &mut Ui, value: &mut Option<T>, in_force: T, control: impl FnOnce(&mut Ui, &mut T) -> egui::Response) {
    ui.horizontal(|ui| {
        let mut automatic = value.is_none();
        if ui.checkbox(&mut automatic, "auto").on_hover_text("Use the value the planner picks for this mode").changed() {
            *value = if automatic { None } else { Some(in_force) };
        }
        let mut shown = value.unwrap_or(in_force);
        ui.add_enabled_ui(!automatic, |ui| control(ui, &mut shown));
        if value.is_some() {
            *value = Some(shown);
        }
    });
}

fn caption_at(painter: &egui::Painter, pane: Rect, text: &str) {
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let rect = Rect::from_min_size(pane.min + vec2(6.0, 6.0), galley.size() + vec2(8.0, 4.0));
    painter.rect_filled(rect, 3.0, Color32::from_black_alpha(150));
    painter.galley(rect.min + vec2(4.0, 2.0), galley, Color32::WHITE);
}

/// Pictures are smoothed when shrunk and shown as blocks when magnified:
/// a printed pixel is one nozzle wide, and it should be seen as one.
fn texture_options() -> TextureOptions {
    TextureOptions {
        magnification: TextureFilter::Nearest,
        minification: TextureFilter::Linear,
        mipmap_mode: Some(TextureFilter::Linear),
        ..TextureOptions::LINEAR
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::pictures::tests::{filaments, image};
    use photogen_core::printer::SNAPMAKER_U1;

    /// What the screen asked of the machine, and answers waiting for it.
    #[derive(Default)]
    struct Calls {
        libraries: Vec<(Option<PathBuf>, Option<PathBuf>)>,
        images: Vec<PathBuf>,
        jobs: Vec<Job>,
        answers: Vec<Event>,
    }

    struct Fake(Rc<RefCell<Calls>>);

    impl Host for Fake {
        fn pick(&mut self, _: FileKind) {}
        fn load_image(&mut self, path: PathBuf) {
            self.0.borrow_mut().images.push(path);
        }
        fn load_depth(&mut self, _: PathBuf) {}
        fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
            self.0.borrow_mut().libraries.push((library, calibration));
        }
        fn load_settings(&mut self, _: PathBuf) {}
        fn save_settings(&mut self, _: &Settings) {}
        fn default_calibration(&self) -> Option<PathBuf> {
            Some("calibration.json".into())
        }
        fn plan(&mut self, job: Job) {
            self.0.borrow_mut().jobs.push(job);
        }
        fn export(&mut self, _: ExportRequest, _: Option<PathBuf>) {}
        fn poll(&mut self) -> Vec<Event> {
            std::mem::take(&mut self.0.borrow_mut().answers)
        }
    }

    fn frame(ctx: &egui::Context, app: &mut App, time: f64) {
        let input = egui::RawInput { time: Some(time), ..Default::default() };
        let _ = ctx.run_ui(input, |ui| app.show(ui));
    }

    fn answer(calls: &Rc<RefCell<Calls>>, event: Event) {
        calls.borrow_mut().answers.push(event);
    }

    /// A screen started with an image and filaments, both read.
    fn started() -> (egui::Context, App, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let startup = Startup {
            image: Some("frog.jpg".into()),
            filaments: vec!["cyan".into(), "test black".into()],
            ..Startup::default()
        };
        let app = App::new(Box::new(Fake(calls.clone())), SNAPMAKER_U1, None, startup);
        {
            let calls = calls.borrow();
            // HueForge's library, with the calibration found beside the app.
            assert_eq!(calls.libraries, [(None, Some("calibration.json".into()))]);
            assert_eq!(calls.images, [PathBuf::from("frog.jpg")]);
        }
        let image = image(60, 45);
        answer(&calls, Event::Library { library: Library { filaments: filaments() }, unmatched: Vec::new() });
        answer(&calls, Event::Image { path: "frog.jpg".into(), preview: pictures::color_image(&image), image: Arc::new(image) });
        (egui::Context::default(), app, calls)
    }

    #[test]
    fn a_plan_starts_once_the_inputs_are_still_and_one_runs_at_a_time() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 0.2);
        assert!(calls.borrow().jobs.is_empty(), "waits for the inputs to settle");
        frame(&ctx, &mut app, 0.5);
        let first = calls.borrow().jobs[0].clone();
        // The set in the order the filaments were named, the first the base.
        let names: Vec<&str> = first.set.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Cyan", "Black"]);
        assert_eq!((first.settings.base, first.settings.cover.clone()), (0, vec![]));

        // A change while it runs waits for it to finish.
        app.settings_mut().width_mm = 16.0;
        app.choice.set_base("Test Black");
        app.choice.toggle_cover("Test Cyan");
        frame(&ctx, &mut app, 0.6);
        frame(&ctx, &mut app, 2.0);
        assert_eq!(calls.borrow().jobs.len(), 1);

        let outcome = Outcome::plan(&Job { settings: Settings { width_mm: 16.0, ..first.settings.clone() }, ..first.clone() }, &SNAPMAKER_U1);
        answer(&calls, Event::Planned { ticket: first.ticket, result: outcome.map(Box::new) });
        frame(&ctx, &mut app, 2.1);
        assert!(app.report().is_some() && !app.planned_and_current(), "shown, but from earlier settings");
        let second = calls.borrow().jobs[1].clone();
        assert_eq!((second.settings.base, second.settings.cover.clone(), second.settings.width_mm), (1, vec![0], 16.0));

        // An error is shown, not a panic, and nothing more is planned.
        answer(&calls, Event::Planned { ticket: second.ticket, result: Err("too tall".into()) });
        frame(&ctx, &mut app, 2.2);
        frame(&ctx, &mut app, 5.0);
        assert_eq!(app.plan_error(), Some("too tall"));
        assert_eq!(calls.borrow().jobs.len(), 2);
    }

    #[test]
    fn texture_and_cover_are_left_out_where_they_cannot_apply() {
        let (ctx, mut app, calls) = started();
        app.settings_mut().texture_mm = 0.8;
        app.settings_mut().mode = Mode::Relief;
        app.choice.toggle_cover("Test Black");
        frame(&ctx, &mut app, 0.0);
        frame(&ctx, &mut app, 1.0);
        let job = calls.borrow().jobs[0].clone();
        assert_eq!((job.settings.texture_mm, job.settings.cover.len()), (0.0, 0));
        // What the screen keeps is untouched, for switching back.
        assert_eq!(app.remembered().settings.texture_mm, 0.8);
    }

    #[test]
    fn nothing_is_planned_without_filaments_and_a_bad_library_says_why() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        app.choice = Choice::default();
        frame(&ctx, &mut app, 1.0);
        assert_eq!(app.job_inputs().err().as_deref(), Some("Choose the filaments to print with"));
        assert!(calls.borrow().jobs.is_empty());
        answer(&calls, Event::LibraryFailed("reading calibration: not json".into()));
        frame(&ctx, &mut app, 1.1);
        assert_eq!(app.job_inputs().err().as_deref(), Some("Reading calibration: not json"));
    }
}
