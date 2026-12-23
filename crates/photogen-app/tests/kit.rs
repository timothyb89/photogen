//! The shared components (`photogen_app::ui`) on a page of their own: how
//! they behave, checked, and how they look, saved as a picture.
#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;

use eframe::egui::{self, Ui, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use photogen_app::ui::{self, Kind, NumberField, Section, segmented, split::Split, theme};

/// A number field, which a screen reader knows by its row's label.
fn field<'h>(harness: &'h Harness<'_, Sample>, label: &'h str) -> egui_kittest::Node<'h> {
    harness.get_by_role_and_label(egui::Role::SpinButton, label)
}

/// What the sample page's controls hold.
struct Sample {
    open: bool,
    width: f64,
    layers: Option<usize>,
    smoothness: Option<f64>,
    dither: f64,
    fit: bool,
    cutout: bool,
    border: f64,
    mode: u8,
    order: u8,
    tab: u8,
    pane: u8,
    split: Split,
    rows: usize,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            open: true,
            width: 180.0,
            layers: None,
            smoothness: Some(1.0),
            dither: 0.3,
            fit: true,
            cutout: false,
            border: 1.2,
            mode: 0,
            order: 0,
            tab: 0,
            pane: 1,
            split: Split::default(),
            rows: 0,
        }
    }
}

const MODES: [segmented::Choice<'static, u8>; 3] = [(0, "Flat", "A level top"), (1, "Relief", "Height follows tone"), (2, "Rear-lit", "For a light panel")];

/// A left column as the screen's is built: a panel that is as tall as its
/// rows, and one whose rows scroll under its heading.
fn column(ui: &mut Ui, s: &mut Sample) {
    ui::panel::header(ui, "Image", Some(&mut s.open), |ui| {
        ui::button::icon(ui, ui::icon::Icon::More, "More for the image");
    });
    if s.open {
        ui::panel::fixed(ui, |ui| {
            let name = "White-lipped_tree_frog_(Nyctimystes_infrafrenatus)_Daintree.jpg";
            ui::file::row(ui, "Photo", "The photo to print", Some(name), Some("C:/photos/frog.jpg"), "none", |ui| {
                let _ = ui.button("Open…");
            });
            ui::file::row(ui, "Depth map", "How near each part of the photo is", None, None, "none", |ui| {
                let _ = ui.button("Make");
                let _ = ui.button("Open…");
            });
        });
    }
    ui::panel::header(ui, "Settings", None, |ui| {
        ui::button::quiet(ui, "Defaults");
        ui::button::quiet(ui, "Save…");
        ui::button::quiet(ui, "Load…");
    });
    ui::panel::body(ui, "settings", |ui| {
        Section::new("print", "Print").show(ui, |ui| {
            ui::prop::choice(ui, "Mode", "How the print carries the picture", &mut s.mode, &MODES);
            ui::prop::number(ui, "Printed width", "Width of the finished print", &mut s.width, 10.0..=270.0, |f| f.suffix(" mm").decimals(1));
            ui::prop::number_auto(ui, "Color layers", "Thin color layers above the base", &mut s.layers, 5, 1..=12, |f| f);
        });
        Section::new("color", "Color").show(ui, |ui| {
            ui::prop::toggle(ui, "Fit tones", "Squeeze the photo's tones into what the filaments print", &mut s.fit);
            ui::prop::number(ui, "Dither", "Mix neighbouring colors", &mut s.dither, 0.0..=1.0, |f| f);
            ui::prop::choice(ui, "Order", "How filaments are arranged in a stack", &mut s.order, &[(0, "Free", ""), (1, "Slabs", "")]);
            ui::prop::number_auto(ui, "Smoothness", "Color error traded for cleaner layers", &mut s.smoothness, 1.0, 0.0..=20.0, |f| {
                f.logarithmic(0.05)
            });
            ui::prop::note(ui, Kind::Warning, "A 0.30 mm layer is too tall for a 0.2 mm nozzle");
        });
        Section::new("cutout", "Cutout").switch(&mut s.cutout).help("Print only the subject").show(ui, |ui| {
            ui::prop::number(ui, "Border", "Width of the border round the subject", &mut s.border, 0.0..=5.0, |f| f.suffix(" mm"));
        });
        Section::new("more", "Texture").default_open(false).show(ui, |ui| {
            ui.label("folded away");
        });
        ui::notice(ui, Kind::Next, "Open an image, then tick the filaments to print with.");
        ui::notice(ui, Kind::Note, "6 of these are planned from published values, a weaker guide than a measurement.");
        ui::notice(ui, Kind::Error, "Cannot plan this: the base is thinner than the first layer.");
        ui::notice(ui, Kind::Done, "Exported frog.3mf");
        for row in 0..s.rows {
            ui.label(format!("row {row}"));
        }
        ui.add_enabled_ui(false, |ui| {
            ui::prop::number(ui, "Hole", "", &mut s.border, 0.0..=5.0, |f| f.suffix(" mm"));
            ui::prop::choice(ui, "Hang by", "", &mut s.order, &[(0, "Nothing", ""), (1, "A hole", ""), (2, "A loop", "")]);
        });
    });
}

fn page(ui: &mut Ui, s: &mut Sample) {
    theme::install(ui.ctx());
    egui::Panel::left("column").default_size(380.0).frame(ui::panel::frame()).show(ui, |ui| column(ui, s));
    egui::Panel::right("dock").default_size(300.0).frame(ui::panel::frame()).show(ui, |ui| {
        segmented::tabs(ui, &mut s.tab, &[(0, "Levels", ""), (1, "Statistics", "")]);
        ui::panel::body(ui, "dock", |ui| {
            ui.horizontal(|ui| {
                let _ = ui.add(ui::button::primary("Export…"));
                let _ = ui.button("Open…");
                ui::button::tool(ui, true, "Crop");
                ui::button::icon(ui, ui::icon::Icon::Plus, "Add a level");
                ui::button::icon(ui, ui::icon::Icon::Close, "Remove");
            });
            ui::table::table(ui, "list")
                .column(ui::table::Column::auto().at_least(90.0))
                .column(ui::table::Column::remainder())
                .header(ui::table::HEADING, |mut row| {
                    row.col(|ui| ui::table::heading(ui, "Level"));
                    row.col(|ui| ui::table::heading(ui, "Height"));
                })
                .body(|mut body| {
                    for (name, height) in [("Subject", "0.40 mm"), ("Leaf", "0.80 mm"), ("Sky", "1.20 mm")] {
                        body.row(ui::table::ROW, |mut row| {
                            row.col(|ui| {
                                ui.label(name);
                            });
                            row.col(|ui| {
                                ui.label(height);
                            });
                        });
                    }
                });
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(theme::color::PANEL).inner_margin(6)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let panes = [(0, "Source", ""), (1, "Print", ""), (2, "3D", ""), (3, "Layers", ""), (4, "Error", "")];
            segmented::segmented_compact(ui, &mut s.pane, &panes);
            ui.add(NumberField::new(&mut s.width, 10.0..=270.0).suffix(" mm").width(90.0));
        });
        let area = ui.available_rect_before_wrap();
        for pane in s.split.show(ui, area, 6.0, false) {
            ui.painter().rect_filled(pane, 2.0, theme::color::WELL);
        }
    });
}

fn harness(size: [f32; 2], sample: Sample) -> Harness<'static, Sample> {
    Harness::builder().with_size(vec2(size[0], size[1])).build_ui_state(page, sample)
}

#[test]
fn a_panels_heading_stays_while_its_rows_scroll() {
    let mut harness = harness([1000.0, 500.0], Sample { rows: 60, ..Sample::default() });
    harness.run();
    let heading = harness.get_by_label("Settings").rect();
    assert!(harness.get_by_label("row 0").rect().top() > heading.bottom());
    harness.get_by_label("row 59").scroll_to_me();
    harness.run();
    assert_eq!(harness.get_by_label("Settings").rect(), heading, "the heading has not moved");
    let last = harness.get_by_label("row 59").rect();
    assert!(last.top() > heading.bottom() && last.bottom() <= 500.0, "the last row is in view, under the heading: {last:?}");
    assert!(harness.get_by_label("row 0").rect().bottom() < heading.bottom(), "the first rows have scrolled away under it");
}

#[test]
fn every_rows_control_starts_at_the_same_place() {
    let mut harness = harness([1000.0, 900.0], Sample::default());
    harness.run();
    let left = |name: &str| field(&harness, name).rect().left();
    let column = left("Printed width");
    for name in ["Color layers", "Dither", "Smoothness"] {
        assert_eq!(left(name), column, "{name}");
    }
    let width = |name: &str| field(&harness, name).rect().width();
    assert_eq!(width("Printed width"), width("Dither"), "plain number fields are one width");
    assert_eq!(width("Color layers"), width("Smoothness"), "and so are those with Auto");
}

#[test]
fn a_folded_panel_and_a_switched_off_section_show_their_headings_alone() {
    let mut harness = harness([1000.0, 900.0], Sample::default());
    harness.run();
    assert!(harness.query_by_role_and_label(egui::Role::SpinButton, "Border").is_none(), "the cutout is off, so its rows are not there");
    harness.get_by_label("Cutout on").click();
    harness.run();
    assert!(harness.state().cutout);
    assert!(harness.query_by_role_and_label(egui::Role::SpinButton, "Border").is_some(), "switched on, the section opens");

    assert!(harness.query_by_label("Photo").is_some());
    harness.get_by_label("Image panel").click();
    harness.run();
    assert!(!harness.state().open);
    assert!(harness.query_by_label("Photo").is_none(), "folded, the panel is its heading");
}

#[test]
fn a_section_opens_and_shuts_at_a_click_on_its_heading() {
    let mut harness = harness([1000.0, 900.0], Sample::default());
    harness.run();
    assert!(harness.query_by_label("folded away").is_none(), "it starts shut");
    harness.get_by_label("Texture section").click();
    harness.run();
    assert!(harness.query_by_label("folded away").is_some(), "a click opens it");
    harness.get_by_label("Texture section").click();
    harness.run();
    assert!(harness.query_by_label("folded away").is_none(), "and another shuts it");
}

#[test]
fn a_number_field_is_dragged_typed_and_handed_back_to_the_planner() {
    let mut harness = harness([1000.0, 900.0], Sample::default());
    harness.run();
    // Dragged across a third of its width, it moves a third of its range.
    let dither = field(&harness, "Dither").rect();
    let at = dither.left_center() + vec2(dither.width() * 0.3, 0.0);
    let to = at + vec2(dither.width() / 3.0, 0.0);
    harness.drag_at(at);
    harness.run();
    harness.hover_at(to);
    harness.run();
    harness.drop_at(to);
    harness.run();
    let dither = harness.state().dither;
    assert!((dither - (0.3 + 1.0 / 3.0)).abs() < 0.03, "dither is {dither}");

    // Moving a field the planner was choosing makes the choice the user's;
    // "Auto" hands it back.
    assert_eq!(harness.state().layers, None);
    field(&harness, "Color layers").set_value_accesskit(7.0);
    harness.run();
    assert_eq!(harness.state().layers, Some(7));
    harness.get_by_label("Color layers: let the planner choose").click();
    harness.run();
    assert_eq!(harness.state().layers, None);
}

#[test]
fn one_of_a_few_is_chosen_by_pressing_it() {
    let mut harness = harness([1000.0, 900.0], Sample::default());
    harness.run();
    harness.get_by_label("Relief").click();
    harness.run();
    assert_eq!(harness.state().mode, 1);
    harness.get_by_label("Statistics").click();
    harness.run();
    assert_eq!(harness.state().tab, 1);
}

#[test]
fn the_divider_between_two_panes_is_dragged_and_given_back() {
    let mut harness = harness([1000.0, 500.0], Sample::default());
    harness.run();
    assert_eq!(harness.state().split.chosen, None);
    let divider = harness.get_by_label("Divider between the two views").rect();
    let to = divider.center() - vec2(60.0, 0.0);
    harness.drag_at(divider.center());
    harness.run();
    harness.hover_at(to);
    harness.run();
    harness.drop_at(to);
    harness.run();
    let (share, stacked) = harness.state().split.chosen.expect("dragged, the split is the user's");
    assert!(!stacked);
    assert!(share < 0.45, "the first pane is narrower: {share}");
    let moved = harness.get_by_label("Divider between the two views").rect();
    assert!((moved.center().x - (divider.center().x - 60.0)).abs() < 2.0);
}

/// The sample page as a picture, to judge the look by: `out/ui/kit.png`.
#[test]
#[ignore = "draws with the graphics card; run by hand to look at the components"]
fn picture() {
    let sample = Sample { cutout: true, ..Sample::default() };
    let mut harness = Harness::builder().with_size(vec2(1100.0, 760.0)).wgpu().build_ui_state(page, sample);
    harness.run();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/ui");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kit.png");
    harness.render().expect("the page renders").save(&path).unwrap();
    println!("wrote {}", path.display());
}
