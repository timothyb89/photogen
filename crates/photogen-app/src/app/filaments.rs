//! The filament screen: sets suggested for the image, and the library's own
//! list, where filaments are added, changed, removed and brought in from
//! other libraries. HueForge's files are only read; a change is written to
//! the user's own library.

use photogen_core::filament::{Agreement, READINGS_TO_AGREE, Reading, Taken, agreement};
use photogen_core::recipe::StackConfig;

use super::*;
use crate::library::{self, Change, Form, LibraryFile, Target};
use crate::ui::{self, Kind, table::Column, theme::{self, color}};
use photogen_io::start::{Better, polymaker};
use crate::suggestions::{Ask, Bought, Member, SuggestJob, Suggested};
use photogen_core::suggest::WORTHWHILE_GAIN;

/// Everything a ranking of filament sets depends on, compared frame to frame
/// to tell when to rank again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SuggestKey {
    /// Loads of the image, its maps and the library.
    loads: [u64; 3],
    crop: Option<[f64; 4]>,
    cutout: bool,
    /// The level, by id, whose part of the picture is judged, for its own
    /// filaments; what the print's filaments print when none.
    level: Option<u64>,
    /// The levels in order, by id, and for the print's filaments whether
    /// each has filaments of its own: which part of the picture each set
    /// prints follows from them.
    levels: Vec<(u64, bool)>,
    config: StackConfig,
    ask: Ask,
}

/// Whether something said once has been said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Told {
    #[default]
    NotYet,
    /// In the form open now.
    Showing,
    Done,
}

/// What the add form says once, the first time a filament is added by
/// hand, and at more length on hovering it.
const VALUES_ARE_A_GUIDE: &str = "Values from a maker's page or HueForge's lists are a rough guide: on one printed sheet, \
    colors planned from them missed by 15.4 on average, against 2.3 for filaments measured from a printed chart.";
const VALUES_ARE_A_GUIDE_MORE: &str = "A color error of about 2 is just noticeable. To measure a filament, print a chart \
    (`photogen calibration`) and read its photo (`photogen calibrate`), from the command line for now.";

/// A step toward a first plan that a button can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NextStep {
    OpenImage,
    /// The set-up guide, which makes a first library.
    SetUp,
    Suggest,
}

/// The library window's state.
#[derive(Default)]
pub(super) struct Manage {
    pub(super) open: bool,
    pub(super) filter: String,
    /// The filament being added or changed.
    pub(super) form: Option<Form>,
    /// The filament whose removal waits to be confirmed, by brand and name.
    pub(super) removing: Option<(String, String)>,
    /// Whether an import brings in only the filaments marked as owned.
    pub(super) owned_only: bool,
    /// What the last change or import came to, and whether it failed.
    pub(super) said: Option<(bool, String)>,
    /// Whether the add form has said that typed-in values are a rough
    /// guide: it says so in the first one opened, once a run.
    pub(super) values_told: Told,
    /// The window offering filaments better colors and TDs, while open.
    pub(super) updating: Option<Updating>,
}

/// The window offering filaments better colors and TDs: which of them the
/// user has unticked, and why the last update was refused.
#[derive(Default)]
pub(super) struct Updating {
    /// By brand and name; every filament offered is ticked to begin with.
    pub(super) unticked: Vec<(String, String)>,
    pub(super) error: Option<String>,
}

impl Updating {
    fn ticked(&self, b: &Better) -> bool {
        !self.unticked.iter().any(|(brand, name)| *brand == b.brand && *name == b.name)
    }
}

/// Where a better value comes from, in words: the maker's published
/// values, naming the maker's filament where the library calls it
/// otherwise, or the filament's own TD1S readings.
pub(super) fn better_source(b: &Better) -> String {
    let maker = &polymaker().owner;
    let label = format!("{} {}", b.brand, b.name);
    match &b.published_as {
        Some(theirs) if theirs == label.trim() => format!("{maker}'s published values"),
        Some(theirs) => format!("{maker}'s published values for {theirs}"),
        None => format!("its TD1S readings ({maker} lists none)"),
    }
}

/// What taking `better` did, in words, for saying it was done.
fn updated_words(better: &[Better]) -> String {
    let maker = &polymaker().owner;
    let published = better.iter().filter(|b| b.published_as.is_some()).count();
    let metered = better.len() - published;
    let charted = better.iter().filter(|b| b.measured).count();
    let mut said = match better {
        [b] => {
            let to = match b.published_as {
                Some(_) => format!("{maker}'s published values"),
                None => "the settled TD of its TD1S readings".to_string(),
            };
            format!("Updated {} to {to}", format!("{} {}", b.brand, b.name).trim())
        }
        _ => {
            let mut parts = Vec::new();
            if published > 0 {
                parts.push(format!("{published} to {maker}'s published values"));
            }
            if metered > 0 {
                parts.push(format!("{metered} to the settled TD of {} TD1S readings", if metered == 1 { "its" } else { "their" }));
            }
            format!("Updated {} filaments: {}", better.len(), parts.join(" and "))
        }
    };
    match charted {
        0 => {}
        1 if better.len() == 1 => said += " (measured from a chart, it plans as before)",
        1 => said += " (the one measured from a chart plans as before)",
        n => said += &format!(" (the {n} measured from a chart plan as before)"),
    }
    said
}

/// A change or import being written.
pub(super) struct Saving {
    /// A filament renamed by the change: its old label, then its new.
    rename: Option<(String, String)>,
    /// What the change was, in words, for saying it was done.
    what: String,
    /// Whether the form that made the change closes once it is written.
    from_form: bool,
}

impl Saving {
    /// A write that is no form's change, said as `what` once done.
    pub(super) fn of(what: impl Into<String>) -> Self {
        Self { rename: None, what: what.into(), from_form: false }
    }
}

/// What is said of a maker's figures wherever they are shown, in a
/// sentence: whose they are, and that they are a weaker guide than a
/// measurement.
pub(super) fn makers_figures_short() -> String {
    let list = photogen_io::start::polymaker();
    format!(
        "The colors and TDs are {}'s own published figures, a weaker guide than a measurement; the {} marked measured \
         were measured by this project and plan with those measurements.",
        list.owner,
        list.filaments.iter().filter(|f| f.filament.measured.is_some()).count()
    )
}

/// The same at length, for hovering: where they came from, and how far to
/// trust them (docs/findings.md, 2026-12-09, "the texture sheet printed
/// and read").
pub(super) fn makers_figures_words() -> String {
    let list = photogen_io::start::polymaker();
    format!(
        "The colors and TDs are {}'s own published figures (its sheet {}, converted {}). A maker's figures are a \
         weaker guide than a measurement: on one printed sheet, colors planned from such values missed by 15.4 on \
         average, against 2.3 for filaments measured from a printed chart (about 2 is just noticeable). The {} marked \
         measured were measured by this project and plan with those measurements.",
        list.owner,
        list.source,
        list.converted,
        list.filaments.iter().filter(|f| f.filament.measured.is_some()).count()
    )
}

/// What the score of a ranking is, said on hovering the ranking's notice
/// and the score's heading.
const SCORE_CAVEAT: &str = "The mean color error over a thousand pixels picked evenly from the image at about a print's \
    detail (256 pixels on its long side), printed flat with no lightness fitting or smoothing. It runs lower than the \
    plan's color error for the same set, so compare sets by it rather than reading it as the print's.";

/// Said under a ranking that holds a set with unmeasured filaments.
const UNMEASURED: &str = "Sets with unmeasured filaments are less certain: their colors are estimated from color and TD.";

const BUY_HELP: &str = "Also try a filament you do not have in your best sets: each plain color of Polymaker's \
    published list, and colors and TDs no list holds. Shows which one would improve the print most.";

/// What the advice on buying is worth, in a line, and at length on hovering.
const BUY_CAVEAT: &str = "A loose guide: each is predicted from a published or imagined color and TD, not measured.";
const BUY_CAVEAT_MORE: &str = "Each is tried only in your best sets, in place of one of their filaments. Silk, sparkle, \
    marble, glow and fluorescent filaments are left out, as are kinds of filament you already have.";

/// The room kept under a window's list for the window's footer and the
/// status bar, so that the list ends above them.
const UNDER_LIST: f32 = theme::ROW * 4.0;

/// The narrowest a filament window is made to stand beside the left
/// column. With less room than this there, it opens over the column.
const NARROWEST: f32 = 480.0;

/// Which side of the screen a filament window opens at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// Beside the left column, where the filaments are chosen.
    Column,
    /// At the right edge, over the window it was opened from rather than
    /// over the column.
    Right,
}

/// Where a filament window opens the first time on a `screen` whose left
/// column is `left` wide: its width, at most `width`, and its top left
/// corner. It stands clear of the column while there is room for it
/// beside it, and fits on the screen either way.
pub(super) fn opening(screen: Rect, width: f32, left: f32, side: Side) -> (f32, Pos2) {
    let gap = theme::PAD * 2.0;
    let beside = screen.right() - (screen.left() + left) - 2.0 * gap;
    let width = match beside >= NARROWEST {
        true => width.min(beside),
        false => width.min(screen.width() - 2.0 * gap),
    };
    let x = match side {
        Side::Column => (screen.left() + left + gap).min(screen.right() - width - gap),
        Side::Right => screen.right() - width - gap,
    };
    // Below the toolbar and the heading of the pane under it.
    (width, pos2(x.max(screen.left() + gap), screen.top() + theme::HEADER * 2.0))
}

/// The shared frame of a window placed as [`opening`] says. Its height
/// follows what it holds; its list takes the room left on the screen.
fn placed<'a>(window: egui::Window<'a>, ctx: &egui::Context, width: f32, left: f32, side: Side) -> egui::Window<'a> {
    let (width, at) = opening(ctx.content_rect(), width, left, side);
    ui::window::place(window, ctx, width).default_pos(at).resizable([true, false])
}

/// The shared footer, held to the height of its rule and its row of
/// buttons. Given all the height left in a window, as a window that has
/// shrunk still has, it would set its buttons in the middle of it.
fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let height = theme::ROW + theme::PAD * 2.0;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui::window::footer(ui, add);
    });
}

/// The height a window's list may scroll in: down to the foot of the
/// screen, less the room for the window's footer, and never under a few
/// rows.
fn list_room(ui: &Ui) -> f32 {
    let room = ui.ctx().content_rect().bottom() - ui.cursor().top() - ui::table::HEADING - UNDER_LIST;
    room.max(ui::table::ROW * 4.0)
}

/// A list in a window, its rows scrolling under its headings in `room`
/// and the list no taller than its rows.
fn window_table<'a>(ui: &'a mut Ui, id: &str, room: f32) -> ui::table::TableBuilder<'a> {
    ui::table::table(ui, id).min_scrolled_height(room).max_scroll_height(room)
}

/// A number in a list, at the right of its column.
fn right(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(text)).inner
}

/// How wide `text` is in the font of controls.
fn text_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_string(), font, color::TEXT).size().x
}

/// One filament of a set as a list shows it.
struct Part {
    color: [u8; 3],
    text: egui::WidgetText,
    hover: String,
    /// How much of the room it takes beside the others, which take one.
    shares: f32,
}

/// The filaments of a set side by side in the room of their cell, each in
/// its share of it: its swatch, and its name cut short where its share
/// ends, the whole of it said on hovering. Each takes the same share in
/// every row, so the filaments of a list stand in columns.
fn parts(ui: &mut Ui, parts: Vec<Part>) {
    let total: f32 = parts.iter().map(|p| p.shares).sum();
    ui.add_space(theme::PAD);
    let room = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    for part in parts {
        let width = (room * part.shares / total - gap).max(0.0);
        ui.allocate_ui_with_layout(vec2(width, theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(width);
            swatch(ui, part.color);
            ui.add(egui::Label::new(part.text).truncate()).on_hover_text(part.hover);
        });
    }
}

/// A set's filaments with the base first, as a list of sets shows them,
/// and how each is said on hovering: its label, and whether it is the
/// base.
fn base_first(s: &Suggested) -> Vec<(&Member, String)> {
    let mut members: Vec<&Member> = s.set.iter().collect();
    members.sort_by_key(|m| m.label != s.base);
    members
        .into_iter()
        .map(|m| {
            let hover = if m.label == s.base { format!("{}, the base", m.label) } else { m.label.clone() };
            (m, hover)
        })
        .collect()
}

/// A row of a list of sets that names the group of rows under it, in the
/// column of the sets' filaments, saying more on hovering.
fn group_row(body: &mut ui::table::TableBody<'_>, columns: usize, text: &str, help: &str) {
    body.row(ui::table::ROW, |mut row| {
        for _ in 1..columns {
            row.col(|_| {});
        }
        row.col(|ui| {
            ui.add_space(theme::PAD);
            ui::table::heading_with_help(ui, text, help);
        });
    });
}

/// The ranked sets, one list: first, when asked, the sets holding a
/// filament the user does not have (the kinds of filament to look for,
/// then a maker's), each with what it gains on their best set; then the
/// sets of their own. Gives the place in `list` of a set whose Use was
/// clicked.
fn sets_table(ui: &mut Ui, list: &[Suggested], target: &Choice, for_level: bool, in_library: &dyn Fn(&str) -> bool, room: f32) -> Option<usize> {
    let maker = polymaker().owner.clone();
    let bought: Vec<(usize, &Suggested, &Bought)> =
        list.iter().enumerate().filter_map(|(at, s)| s.buy.as_ref().map(|b| (at, s, b))).collect();
    let buying = !bought.is_empty();
    let small = theme::small_font();
    let narrow = |ui: &Ui, heading: &str, widest: &str| {
        let heading = ui.painter().layout_no_wrap(heading.to_string(), small.clone(), color::TEXT).size().x;
        heading.max(text_width(ui, widest))
    };
    // A number's column is wider than its widest by a gap, which keeps it
    // apart from what stands at the left of the column after it.
    let use_width = text_width(ui, "In use") + 2.0 * ui.spacing().button_padding.x;
    let score_width = narrow(ui, "Score", "00.0") + theme::PAD;
    let gain_width = narrow(ui, "Gain", "+00.0") + theme::PAD;
    let measured_width = narrow(ui, "Measured", "0 of 0") + theme::PAD;
    let columns = if buying { 5 } else { 4 };

    let mut used = None;
    let mut table = window_table(ui, "suggested sets", room).column(Column::exact(use_width)).column(Column::exact(score_width));
    if buying {
        table = table.column(Column::exact(gain_width));
    }
    table = table.column(Column::exact(measured_width)).column(Column::remainder().clip(true));
    table
        .header(ui::table::HEADING, |mut row| {
            row.col(|_| {});
            row.col(|ui| heading_right(ui, "Score")).1.on_hover_text(SCORE_CAVEAT);
            if buying {
                row.col(|ui| heading_right(ui, "Gain"))
                    .1
                    .on_hover_text("How much lower the score is than your best set's. Below zero it is worse.");
            }
            row.col(|ui| heading_right(ui, "Measured"))
                .1
                .on_hover_text("How many of the set's filaments are measured from a printed chart.");
            row.col(|ui| {
                ui.add_space(theme::PAD);
                ui::table::heading(ui, "Filaments, the base first");
            });
        })
        .body(|mut body| {
            // What was asked about buying comes first: it is why the box was ticked.
            for imagined in [true, false] {
                let rows: Vec<&(usize, &Suggested, &Bought)> = bought.iter().filter(|(_, _, b)| b.imagined == imagined).collect();
                if rows.is_empty() {
                    continue;
                }
                let (text, help) = match imagined {
                    true => ("To look for, from any maker", "A color and TD no list holds, then the best set it would join, the base first."),
                    false => ("To buy from Polymaker's published list", "A filament of the maker's list, then the best set it would join, the base first."),
                };
                group_row(&mut body, columns, text, help);
                for &&(at, s, b) in &rows {
                    body.row(ui::table::ROW, |mut row| {
                        row.col(|ui| {
                            let can_use = s.set.iter().all(|m| in_library(&m.label));
                            let button = ui
                                .add_enabled(can_use, egui::Button::new("Use"))
                                .on_hover_text(match for_level {
                                    true => "Give the level these filaments of its own, and this base, to see the print predicted with them.",
                                    false => "Plan with these filaments and this base, to see the print predicted with them.",
                                })
                                .on_disabled_hover_text(match imagined {
                                    true => "Not a filament but a color and TD to look for. Add one you find to your library to plan with it.",
                                    false => "Not in your library. Add it there, without marking it as yours, to plan with it.",
                                })
                                .accessible_name(format!("Use the set with {}", b.label));
                            if button.clicked() {
                                used = Some(at);
                            }
                        });
                        row.col(|ui| {
                            right(ui, format!("{:.1}", s.score)).on_hover_text("The score of the best set found that holds it. Lower is better.");
                        });
                        row.col(|ui| {
                            right(ui, format!("{:+.1}", b.gain));
                        });
                        row.col(|_| {});
                        row.col(|ui| {
                            let what = s.set.iter().find(|m| m.label == b.label).map_or(b.label.as_str(), |m| m.name.as_str());
                            let values = format!("{}, TD {} mm", to_hex(b.color), b.td_mm);
                            let mut job = egui::text::LayoutJob::default();
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let format = |color| egui::TextFormat { font_id: font.clone(), color, valign: egui::Align::Center, ..Default::default() };
                            job.append(what, 0.0, format(color::STRONG));
                            job.append(&values, theme::PAD, format(color::WEAK));
                            let base = if s.base == b.label { ", the base" } else { "" };
                            let mut hover = format!("{}{base}: {values}", b.label);
                            if !b.like.is_empty() {
                                hover += &format!("\nNearest of {maker}'s: {}", b.like.join(", "));
                            }
                            // The one to buy first, with more room, then the set it
                            // would join.
                            let mut shown = vec![Part { color: b.color, text: job.into(), hover, shares: 2.0 }];
                            for (m, said) in base_first(s).into_iter().filter(|(m, _)| m.label != b.label) {
                                shown.push(Part { color: m.color, text: m.name.clone().into(), hover: said, shares: 1.0 });
                            }
                            parts(ui, shown);
                        });
                    });
                }
            }
            if buying {
                group_row(&mut body, columns, "Sets of your own filaments", "Sets of the filaments you have, best first.");
            }
            for (at, s) in list.iter().enumerate().filter(|(_, s)| s.buy.is_none()) {
                body.row(ui::table::ROW, |mut row| {
                    row.col(|ui| {
                        let in_use = target.chosen.len() == s.set.len()
                            && s.set.iter().all(|m| target.is_chosen(&m.label))
                            && target.is_base(&s.base);
                        let button = ui
                            .add_enabled(!in_use, egui::Button::new(if in_use { "In use" } else { "Use" }))
                            .on_hover_text(match for_level {
                                true => "Give the level these filaments of its own, and this base.",
                                false => "Print with these filaments and this base.",
                            })
                            .accessible_name(format!("Use set {}", at + 1));
                        if button.clicked() {
                            used = Some(at);
                        }
                    });
                    row.col(|ui| {
                        right(ui, format!("{:.1}", s.score));
                    });
                    if buying {
                        row.col(|_| {});
                    }
                    row.col(|ui| {
                        let measured = s.measured();
                        right(ui, format!("{measured} of {}", s.set.len())).on_hover_text(if measured < s.set.len() {
                            "Unmeasured filaments are estimated from the library's color and TD, so this set's score is less certain."
                        } else {
                            "Every filament in this set is measured."
                        });
                    });
                    row.col(|ui| {
                        let shown = base_first(s)
                            .into_iter()
                            .map(|(m, hover)| Part { color: m.color, text: m.name.clone().into(), hover, shares: 1.0 })
                            .collect();
                        parts(ui, shown);
                    });
                });
            }
        });
    used
}

/// `said` with each of `files` it names shown by the file's name, and
/// the whole of it, to show on hovering, when a name was shortened.
fn by_file_name<'a>(said: &str, files: impl Iterator<Item = &'a PathBuf>) -> (String, Option<String>) {
    let mut shown = said.to_string();
    for path in files {
        shown = shown.replace(&path.display().to_string(), &file_name(path));
    }
    let whole = (shown != said).then(|| said.to_string());
    (shown, whole)
}

/// The filaments the update window offers better values, one row each:
/// its tick and name, its color and TD as they are and as they would be,
/// and where the new values come from. Ticks changed are pushed onto
/// `ticks` by brand, name and whether ticked.
fn update_table(ui: &mut Ui, library: &Library, rows: &[(Better, bool)], ticks: &mut Vec<(String, String, bool)>) {
    let tick = ui.spacing().interact_size.y;
    let room = list_room(ui);
    window_table(ui, "update rows", room)
        .column(Column::remainder().at_least(theme::LABEL).clip(true))
        .column(Column::auto())
        .column(Column::auto())
        .column(Column::auto().at_most(theme::LABEL * 1.5).clip(true))
        .column(Column::exact(tick))
        .header(ui::table::HEADING, |mut row| {
            row.col(|ui| ui::table::heading(ui, "Filament"));
            row.col(|ui| ui::table::heading(ui, "Color"));
            row.col(|ui| heading_right(ui, "TD mm"));
            row.col(|ui| {
                ui.add_space(theme::PAD);
                ui::table::heading(ui, "From");
            })
            .1
            .on_hover_text(
                "Where the new values come from. A TD1S's color is never taken: it is the color of light through the strand.",
            );
            row.col(|_| {});
        })
        .body(|mut body| {
            for (b, ticked) in rows {
                let Some(f) = library.position(&b.brand, &b.name).map(|at| &library.filaments[at]) else {
                    continue;
                };
                body.row(ui::table::ROW, |mut row| {
                    row.col(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        let mut on = *ticked;
                        let tick = ui.checkbox(&mut on, f.label()).on_hover_text("Untick to leave its color and TD as they are.");
                        if tick.changed() {
                            ticks.push((b.brand.clone(), b.name.clone(), on));
                        }
                    });
                    // The colors as swatches, the old and the new, their
                    // values on hovering.
                    row.col(|ui| {
                        let (said, hover) = match b.color {
                            Some(new) => {
                                swatch(ui, f.color);
                                ui.label(RichText::new("→").color(color::WEAK));
                                swatch(ui, new);
                                (String::new(), format!("{} to {}", to_hex(f.color), to_hex(new)))
                            }
                            None => {
                                swatch(ui, f.color);
                                ("as it is".to_string(), format!("{}, as it is", to_hex(f.color)))
                            }
                        };
                        ui.label(RichText::new(said).color(color::WEAK));
                        ui.interact(ui.min_rect(), ui.scope_id().with("color"), Sense::hover()).on_hover_text(hover);
                    });
                    row.col(|ui| {
                        match b.td {
                            Some((td_mm, _)) => right(ui, format!("{} → {td_mm}", f.td_mm)),
                            None => right(ui, RichText::new(format!("{}, as it is", f.td_mm)).color(color::WEAK)),
                        };
                    });
                    row.col(|ui| {
                        let source = better_source(b);
                        ui.add_space(theme::PAD);
                        let from = ui.add(egui::Label::new(&source).truncate());
                        match &b.published_as {
                            Some(_) => from.on_hover_text(format!("{source}.\n\n{}", makers_figures_words())),
                            None => from.on_hover_text(format!(
                                "{source}: the median TD of the readings kept with it that agree. Their color is not taken: it is \
                                 the color of light through the strand."
                            )),
                        };
                    });
                    row.col(|ui| {
                        if b.measured {
                            measured_mark(ui);
                        }
                    });
                });
            }
        });
}

/// What the filament form shows of a TD1S reading taken while it is open:
/// the reading, and once it is kept with others how far they agree, with
/// what the settled value fills in.
fn form_reading(ui: &mut Ui, form: &mut Form, reading: &Reading, agreed: Option<Agreement>) {
    ui::prop::row(ui, "TD1S", "The last reading from the TD1S meter.", |ui| {
        swatch(ui, reading.color);
        ui.label(meter::reading_words(reading)).on_hover_text(format!("Taken {}; the meter sent {:?}", reading.taken, reading.line));
        let kept = match form.editing {
            None => "kept when saved",
            Some(_) => "kept with it",
        };
        ui.add(egui::Label::new(RichText::new(kept).color(color::WEAK)).truncate());
    });
    if reading.at_ceiling() {
        ui::prop::note(ui, Kind::Warning, "At the meter's ceiling, so suspect: it gives no TD above this.");
    }
    let Some(agreed) = agreed else {
        return;
    };
    ui::prop::row(ui, "Readings", "", |ui| {
        ui.label(meter::agreement_words(&agreed));
    });
    if !agreed.settled() {
        ui::prop::note(ui, Kind::Next, match form.editing {
            None => "Push it through again. The form is filled once they agree.",
            Some(_) => "Push it through again.",
        });
        return;
    }
    ui::prop::row(ui, "Settled on", "The median of the readings that agree.", |ui| {
        swatch(ui, agreed.color);
        ui.label(format!("TD {} mm, {}", agreed.td_mm, to_hex(agreed.color)));
    });
    if form.editing.is_none() {
        ui::prop::note(ui, Kind::Note, "Filled in above. The color is of light through the strand: type its published color if it has one.");
        return;
    }
    let td_in_form = form.td_mm == agreed.td_mm;
    let both_in_form = td_in_form && form.color == agreed.color;
    ui::prop::row(ui, "", "", |ui| {
        let td = ui
            .add_enabled(!td_in_form, egui::Button::new("Use its TD"))
            .on_hover_text("Put the settled TD in the form, the color as it is. Save keeps it.")
            .accessible_name("Use the settled TD1S value's TD in the form");
        if td.clicked() {
            form.fill_from(&agreed, Taken::Td);
        }
        let both = ui
            .add_enabled(!both_in_form, egui::Button::new("Use its color and TD"))
            .on_hover_text(
                "Put the settled color and TD in the form. Save keeps them. The meter's color is of light through the strand, \
                 paler or bluer than the printed filament: take it only where there is no published color.",
            )
            .accessible_name("Use the settled TD1S value's color and TD in the form");
        if both.clicked() {
            form.fill_from(&agreed, Taken::ColorAndTd);
        }
    });
}

/// What the Filaments panel keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {}

/// What the Manage… button does, wherever it is.
const MANAGE_HELP: &str = "Add, change and remove filaments, or bring them in from another library.";

/// What the calibration row is for.
const CALIBRATION_HELP: &str = "Plan with filaments measured from a printed chart in place of estimates from their color and TD.";

/// What the columns of a list of filaments mean, said on hovering them.
const TD_HELP: &str = "How far light gets through the filament (its transmission distance), in mm.";
const BASE_HELP: &str = "Print the base slab in this filament.";
const COVER_HELP: &str = "Keep this filament out of the top layer. An opaque filament on top shows only its own matte \
    surface, and under a translucent layer it keeps the print's depth.";
const MEASURED_HELP: &str = "Planned from measurements of a printed chart, not estimated from color and TD.";

/// The filaments a list offers, as places in `library`: those chosen
/// first, in the order chosen, which is the order the printer's tools are
/// numbered in; then the others the user has, in the library's order. A
/// chosen filament the library no longer holds is left out.
pub(super) fn listed(library: &Library, choice: &Choice) -> (Vec<usize>, Vec<usize>) {
    let chosen = choice.chosen.iter().filter_map(|label| library.filaments.iter().position(|f| f.label() == *label)).collect();
    let rest = library
        .filaments
        .iter()
        .enumerate()
        .filter(|(_, f)| f.owned && !choice.is_chosen(&f.label()))
        .map(|(at, _)| at)
        .collect();
    (chosen, rest)
}

/// The mark of a filament measured from a printed chart.
fn measured_mark(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(theme::SMALL, theme::ROW), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "measured"));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), theme::SMALL / 4.0, color::GOOD);
    }
    response.on_hover_text(MEASURED_HELP)
}

/// A column's heading at the right of its column, as its numbers are.
fn heading_right(ui: &mut Ui, text: &str) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui::table::heading(ui, text));
}

/// The list [`choose_filaments`] shows: the chosen filaments first, in tool
/// order, and under a rule the others the user has. Each row is the tool
/// it goes in (when `numbered`), its swatch, tick and name, whether it was
/// measured, its TD, and once chosen whether it makes the base and, when
/// `flat`, whether it is never on top. The list does not scroll by itself:
/// the panel or window it is in does.
pub(super) fn filament_table(
    ui: &mut Ui,
    library: &Library,
    choice: &Choice,
    tools: usize,
    numbered: Option<&str>,
    flat: bool,
    named: &str,
) -> Option<Chose> {
    let (chosen, rest) = listed(library, choice);
    if chosen.is_empty() && rest.is_empty() {
        return None;
    }
    let filaments = &library.filaments;
    let td = |at: usize| format!("{}", filaments[at].td_mm);

    // The narrow columns are as wide as their headings or what they hold,
    // so the name has all the room that is left.
    let small = theme::small_font();
    let body = egui::TextStyle::Body.resolve(ui.style());
    let width = |text: &str, font: &egui::FontId| ui.painter().layout_no_wrap(text.to_string(), font.clone(), color::TEXT).size().x;
    // A tick or a round button with no words is one control's height wide.
    let tick = ui.spacing().interact_size.y;
    let holder = numbered.map(capitalize);
    let tool_width = holder.as_deref().map(|h| width(h, &small).max(width(&tools.to_string(), &body)));
    let td_width = chosen.iter().chain(&rest).map(|&at| width(&td(at), &body)).fold(width("TD mm", &small), f32::max);
    let base_width = width("Base", &small).max(tick);
    let cover_width = width("Never on top", &small).max(tick);
    let any_measured = chosen.iter().chain(&rest).any(|&at| filaments[at].measured.is_some());
    let centred = |ui: &mut Ui, column: f32| ui.add_space(((column - tick) / 2.0).max(0.0));

    let mut asked = None;
    let mut table = ui::table::table(ui, &format!("filaments {named}")).vscroll(false);
    if let Some(w) = tool_width {
        table = table.column(Column::exact(w));
    }
    table = table.column(Column::remainder().clip(true)).column(Column::exact(td_width)).column(Column::exact(base_width));
    if flat {
        table = table.column(Column::exact(cover_width));
    }
    table
        .header(ui::table::HEADING, |mut row| {
            if let (Some(holder), Some(tool)) = (&holder, numbered) {
                row.col(|ui| heading_right(ui, holder))
                    .1
                    .on_hover_text(format!("The {tool} each filament goes in, numbered in the order ticked."));
            }
            row.col(|ui| {
                ui::table::heading(ui, "Filament");
                if any_measured {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        measured_mark(ui);
                        ui::table::heading(ui, "measured");
                    });
                }
            });
            row.col(|ui| heading_right(ui, "TD mm")).1.on_hover_text(TD_HELP);
            row.col(|ui| ui::table::heading(ui, "Base")).1.on_hover_text(BASE_HELP);
            if flat {
                row.col(|ui| ui::table::heading(ui, "Never on top")).1.on_hover_text(COVER_HELP);
            }
        })
        .body(|mut body| {
            let rows = chosen.iter().map(|&at| (at, true)).chain(rest.iter().map(|&at| (at, false)));
            for (n, (at, is_chosen)) in rows.enumerate() {
                let f = &filaments[at];
                let label = f.label();
                let tool = choice.chosen.iter().position(|c| *c == label);
                body.row(ui::table::ROW, |mut row| {
                    // A rule between the chosen filaments and the rest.
                    row.set_overline(!is_chosen && n == chosen.len() && n > 0);
                    if tool_width.is_some() {
                        row.col(|ui| {
                            if let Some(t) = tool {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(format!("{}", t + 1)));
                            }
                        });
                    }
                    row.col(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if f.measured.is_some() {
                                measured_mark(ui);
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                swatch(ui, f.color);
                                let full = !is_chosen && choice.chosen.len() >= tools;
                                let spoken = match (tool, numbered) {
                                    (Some(t), Some(holder)) => format!("{} ({holder} {})", f.name, t + 1),
                                    _ => f.name.clone(),
                                };
                                let taken = format!("All {tools} are chosen. Untick one to choose this one.");
                                ui.add_enabled_ui(!full, |ui| {
                                    // A long name is cut short; hovering gives it whole.
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                    let mut on = is_chosen;
                                    let tick = ui
                                        .add(egui::Checkbox::new(&mut on, f.name.as_str()))
                                        .on_hover_text(report::describe(f))
                                        .on_disabled_hover_text(&taken)
                                        .accessible_name(spoken);
                                    if tick.changed() {
                                        asked = Some(Chose::Toggle(label.clone()));
                                    }
                                });
                            });
                        });
                    });
                    row.col(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(td(at)));
                    });
                    row.col(|ui| {
                        if is_chosen {
                            centred(ui, base_width);
                            let radio = ui.add(egui::RadioButton::new(choice.is_base(&label), ())).on_hover_text(BASE_HELP);
                            if radio.accessible_name(format!("{named}{} makes the base", f.name)).clicked() {
                                asked = Some(Chose::Base(label.clone()));
                            }
                        }
                    });
                    if flat {
                        row.col(|ui| {
                            if is_chosen {
                                centred(ui, cover_width);
                                let mut covered = choice.is_covered(&label);
                                if ui
                                    .add(egui::Checkbox::without_text(&mut covered))
                                    .on_hover_text(COVER_HELP)
                                    .accessible_name(format!("{named}{} never on top", f.name))
                                    .changed()
                                {
                                    asked = Some(Chose::Cover(label.clone()));
                                }
                            }
                        });
                    }
                });
            }
        });
    asked
}

impl App {
    /// The buttons in the Filaments panel's heading, from the right.
    pub(super) fn filaments_actions(&mut self, ui: &mut Ui) {
        if ui::button::quiet(ui, "Manage…").on_hover_text(MANAGE_HELP).clicked() {
            self.open_library_window(false);
        }
        // Sets are ranked from the filaments listed, for the image open.
        if self.library.is_some() && !self.no_library {
            let suggest = ui
                .add_enabled_ui(self.image.is_some(), |ui| ui::button::quiet(ui, "Suggest…"))
                .inner
                .on_hover_text("Rank sets of your filaments by how closely they print this image.")
                .on_disabled_hover_text("Open an image to have filaments suggested for it.");
            if suggest.clicked() {
                self.open_suggestions();
            }
        }
    }

    /// The Filaments panel: the library, the calibration and the filaments
    /// to print with.
    pub(super) fn filaments_panel(&mut self, ui: &mut Ui) {
        self.library_controls(ui);
        self.filament_list(ui);
    }

    /// The library and the calibration the filaments are planned from, each
    /// a file's row.
    pub(super) fn library_controls(&mut self, ui: &mut Ui) {
        let own = self.host.own_library_path();
        let (name, whole) =
            filaments::library_words(self.library_path.as_deref(), self.library_file.as_ref(), self.no_library, own.as_deref());
        let elsewhere = self.library_path.is_some();
        let (mut open, mut yours) = (false, false);
        ui::file::row(ui, "Library", "", Some(&name), Some(&whole), "", |ui| {
            open = ui
                .button("Open…")
                .on_hover_text("Plan from another library file, photogen's own or HueForge's.")
                .accessible_name("Open a filament library")
                .clicked();
            if elsewhere {
                yours = ui
                    .button("Yours")
                    .on_hover_text("Go back to your own library.")
                    .accessible_name("Go back to your own library")
                    .clicked();
            }
        });
        if open {
            self.host.pick(FileKind::Library);
        }
        if yours {
            self.library_path = None;
            self.reload_library();
        }

        let name = self.calibration_path.as_deref().map(file_name);
        let whole = self.calibration_path.as_ref().map(|p| p.display().to_string());
        let calibrated = self.calibration_path.is_some();
        let (mut open, mut clear) = (false, false);
        ui::file::row(ui, "Calibration", CALIBRATION_HELP, name.as_deref(), whole.as_deref(), "none", |ui| {
            open = ui.button("Open…").on_hover_text(CALIBRATION_HELP).accessible_name("Open a calibration").clicked();
            if calibrated {
                clear = ui
                    .button("Clear")
                    .on_hover_text("Estimate every filament from its color and TD again.")
                    .accessible_name("Clear the calibration")
                    .clicked();
            }
        });
        if open {
            self.host.pick(FileKind::Calibration);
        }
        if clear {
            self.calibration_path = None;
            self.reload_library();
        }
        for label in &self.unmatched {
            ui::prop::note(ui, Kind::Warning, &format!("The calibration's {label} matches no filament in the library, so it is not used."));
        }
    }

    /// The filaments to print with: what to do next, the list, and what is
    /// worth knowing about it.
    pub(super) fn filament_list(&mut self, ui: &mut Ui) {
        if self.no_library {
            self.first_run(ui);
            return;
        }
        if self.library.is_none() {
            match &self.library_error {
                Some(e) => ui::notice(ui, Kind::Error, e),
                None => ui::notice(ui, Kind::Note, "Reading the library…"),
            };
            return;
        }
        let printer = self.settings.printer.clone();
        let tools = printer.filaments;
        if self.choice.chosen.len() > tools {
            let words = format!(
                "{} filaments are chosen but the {} holds {tools}. Untick some, or give a level filaments of its own, \
                 put in at a pause in the print.",
                self.choice.chosen.len(),
                printer.name
            );
            ui::notice(ui, Kind::Warning, &words);
        }
        self.filaments_next_step(ui);
        let Some(library) = &self.library else {
            return;
        };
        let flat = self.settings.mode == Mode::Flat;
        let asked = choose_filaments(ui, library, &self.choice, tools, Some(printer.holder()), flat, "");
        if let Some(asked) = asked {
            asked.apply(&mut self.choice, tools);
        }
        self.filaments_notes(ui);
    }

    /// What may be done with the library on screen.
    pub fn library_target(&self) -> Target {
        if self.library.is_none() && !self.no_library {
            // Not read yet, or unreadable: nothing to change.
            return Target::Nowhere;
        }
        let file = if self.no_library { None } else { self.library_file.as_ref() };
        Target::of(file, self.library_path.is_some(), self.host.own_library_path())
    }

    /// The library on screen, for tests and screenshots.
    pub fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// Changes the library as `change` says and writes it where it belongs:
    /// the user's own file, made from HueForge's on the first change when
    /// that is what was read. The library on screen follows once written.
    pub fn change_library(&mut self, change: Change) -> Result<(), String> {
        let target = self.library_target();
        let start = match &target {
            Target::Edit(_) => self.library.clone().unwrap_or_default(),
            Target::MakeOwn { .. } => library::made_own(self.library.as_ref().unwrap_or(&Library::default()), false),
            Target::Start { .. } => Library::default(),
            Target::ReadOnly { .. } => {
                return Err("This library is only read here: bring its filaments into your own library to change them".into());
            }
            Target::Nowhere => return Err(self.nowhere()),
        };
        let changed = library::apply(&start, &change).map_err(|e| capitalize(&e))?;
        let named = |brand: &str, name: &str| format!("{brand} {name}").trim().to_string();
        let (what, rename) = match &change {
            Change::Add(f) => (format!("Added {}", f.label()), None),
            Change::Replace { brand, name, with } => {
                let old = named(brand, name);
                (format!("Changed {}", with.label()), (old != with.label()).then(|| (old, with.label())))
            }
            Change::Remove { brand, name } => (format!("Removed {}", named(brand, name)), None),
            Change::SetOwned { brand, name, owned } => {
                let mark = if *owned { "owned" } else { "not owned" };
                (format!("Marked {} as {mark}", named(brand, name)), None)
            }
            Change::Record { brand, name, reading } => {
                (format!("Kept the TD1S reading ({}) with {}", meter::reading_words(reading), named(brand, name)), None)
            }
            Change::TakeBetter(better) => (updated_words(better), None),
            Change::UseSettled { brand, name, taken } => {
                let settled = changed.filaments.iter().find(|f| f.brand == *brand && f.name == *name);
                let said = match (taken, settled) {
                    (Taken::Td, Some(f)) => format!("TD (TD {} mm), its color as it was", f.td_mm),
                    (Taken::ColorAndTd, Some(f)) => format!("color and TD (TD {} mm, {})", f.td_mm, to_hex(f.color)),
                    (Taken::Td, None) => "TD".to_string(),
                    (Taken::ColorAndTd, None) => "color and TD".to_string(),
                };
                (format!("{} now has the settled TD1S {said}", named(brand, name)), None)
            }
        };
        let from_form = self.manage.form.is_some() && matches!(change, Change::Add(_) | Change::Replace { .. });
        let path = target.writes_to().cloned().expect("an editable library has somewhere to be written");
        self.saving = Some(Saving { rename, what, from_form });
        self.host.save_library(changed, path);
        Ok(())
    }

    /// Brings the filaments of the library at `from` into the user's own,
    /// or into the photogen library on screen, making it if need be.
    pub fn import_library(&mut self, from: PathBuf, owned_only: bool) {
        let target = self.library_target();
        let into = match (&target, self.host.own_library_path()) {
            // A library that is unreadable or not read yet: into the user's own.
            (Target::Nowhere, Some(own)) if self.library_error.is_none() => own,
            (Target::Nowhere, _) => {
                let why = self.nowhere();
                self.manage.said = Some((true, why));
                return;
            }
            (target, _) => target.writes_to().cloned().expect("only Nowhere has nowhere"),
        };
        self.manage.open = true;
        self.saving = Some(Saving { rename: None, what: file_name(&from), from_form: false });
        self.host.import_library(from, into, owned_only);
    }

    /// Makes the user's own library from the HueForge library on screen:
    /// all of it, or only the filaments marked as owned.
    pub fn make_library_own(&mut self, owned_only: bool) {
        if let Target::MakeOwn { from, .. } | Target::ReadOnly { from, .. } = self.library_target() {
            self.import_library(from, owned_only);
        }
    }

    /// Why the library cannot be changed now.
    fn nowhere(&self) -> String {
        match (&self.library_error, self.library.is_some() || self.no_library) {
            (Some(e), _) => format!("The library could not be read, so it cannot be changed: {e}"),
            (None, false) => "The library is still being read".into(),
            (None, true) => "Your settings folder cannot be found, so there is nowhere to keep a library".into(),
        }
    }

    /// Opens the library window, at the form for a new filament if `adding`.
    pub fn open_library_window(&mut self, adding: bool) {
        self.manage.open = true;
        if adding {
            self.manage.form = Some(Form::new_filament());
        }
    }

    /// The colors and TDs the filaments of the library on screen could take
    /// from a better source, for those that would change.
    fn better_values(&self) -> Vec<Better> {
        self.library.as_ref().map_or_else(Vec::new, |library| polymaker().better_values(library))
    }

    /// Opens the window offering the library's filaments better colors
    /// and TDs, every one ticked.
    pub fn open_update_values(&mut self) {
        self.manage.open = true;
        self.manage.updating = Some(Updating::default());
    }

    /// What the update window offers now, each with whether it is ticked;
    /// empty when it is closed.
    pub fn update_rows(&self) -> Vec<(Better, bool)> {
        let Some(updating) = &self.manage.updating else {
            return Vec::new();
        };
        self.better_values()
            .into_iter()
            .map(|b| {
                let on = updating.ticked(&b);
                (b, on)
            })
            .collect()
    }

    /// Ticks or unticks the filament of this brand and name in the update
    /// window.
    pub fn tick_update(&mut self, brand: &str, name: &str, ticked: bool) {
        if let Some(updating) = self.manage.updating.as_mut() {
            updating.unticked.retain(|(b, n)| !(b == brand && n == name));
            if !ticked {
                updating.unticked.push((brand.to_string(), name.to_string()));
            }
        }
    }

    /// Gives the ticked filaments of the update window their better values,
    /// in one change, and closes it; a refusal is shown in it.
    pub fn take_updates(&mut self) {
        let chosen: Vec<Better> = self.update_rows().into_iter().filter(|(_, on)| *on).map(|(b, _)| b).collect();
        match self.change_library(Change::TakeBetter(chosen)) {
            Ok(()) => self.manage.updating = None,
            Err(e) => {
                if let Some(updating) = self.manage.updating.as_mut() {
                    updating.error = Some(e);
                }
            }
        }
    }

    /// Opens the form to change the filament labelled `label`.
    pub fn edit_filament(&mut self, label: &str) {
        let found = self.library.as_ref().and_then(|l| l.filaments.iter().find(|f| f.label() == label));
        if let Some(f) = found {
            self.manage.open = true;
            self.manage.form = Some(Form::editing(f));
        }
    }

    /// Answers about the library: read, missing, written or brought in.
    pub(super) fn handle_library(&mut self, event: Event) {
        let own = self.host.own_library_path();
        // A library written to the user's own file is read as theirs, with no
        // file named; any other is named.
        let reading = |path: PathBuf| (Some(&path) != own.as_ref()).then_some(path);
        match event {
            Event::Library { library, unmatched, file } => {
                self.wizard_first_read(matches!(file, LibraryFile::Own(_)));
                self.unmatched = unmatched;
                self.library_error = None;
                self.no_library = false;
                if let Some(queries) = self.queries.take() {
                    match Choice::from_queries(&library, &queries, self.settings.printer.filaments) {
                        Ok(choice) => self.choice = choice,
                        Err(e) => self.note(true, format!("--filaments: {e}")),
                    }
                }
                if std::mem::take(&mut self.forget_missing) {
                    self.choice.forget_missing(&library);
                }
                // A library changed only in its meter readings plans as it
                // did, so it is not planned or ranked again.
                let same = self.library.as_ref().is_some_and(|old| old.same_for_planning(&library));
                self.library = Some(library);
                self.library_file = Some(file);
                self.library_reloading = false;
                if !same {
                    self.loads[2] += 1;
                }
            }
            Event::NoLibrary => {
                self.wizard_first_read(false);
                self.library_reloading = false;
                self.library = None;
                self.library_file = None;
                self.library_error = None;
                self.no_library = true;
                self.loads[2] += 1;
            }
            Event::LibrarySaved(result) => {
                let saving = self.saving.take();
                self.wizard_written(result.clone());
                match result {
                    Ok(path) => {
                        if let Some(Saving { rename, what, from_form }) = saving {
                            if let Some((old, new)) = rename {
                                self.choice.rename(&old, &new);
                            }
                            if from_form {
                                self.manage.form = None;
                            }
                            self.manage.said = Some((false, format!("{what}; saved to {}", path.display())));
                        }
                        self.manage.removing = None;
                        self.library_path = reading(path);
                        self.forget_missing = true;
                        self.reload_library();
                    }
                    Err(e) => self.refused(saving.is_some_and(|s| s.from_form), e),
                }
            }
            Event::LibraryImported(result) => {
                let from = self.saving.take().map(|s| s.what).unwrap_or_default();
                match result {
                    Ok((done, into)) => {
                        let mut said = format!("Brought in {} filaments from {from}", done.added);
                        if done.already_there > 0 {
                            said += &format!("; {} were already there and kept their values", done.already_there);
                        }
                        self.note(false, said.clone());
                        self.manage.said = Some((false, format!("{said}. Saved to {}", into.display())));
                        self.library_path = reading(into);
                        self.forget_missing = true;
                        self.reload_library();
                    }
                    Err(e) => self.refused(false, e),
                }
            }
            Event::LibraryStarted(result) => {
                self.saving = None;
                self.wizard_written(result.as_ref().map(|started| started.library.clone()).map_err(String::clone));
                match result {
                    Ok(started) => {
                        // The project's measured optics are used unless a
                        // calibration was chosen already.
                        if self.calibration_path.is_none() {
                            self.calibration_path = Some(started.calibration.clone());
                        }
                        let kept = match started.calibration_written {
                            true => format!("its measurements in {}", started.calibration.display()),
                            false => format!("the calibration already at {} left as it was", started.calibration.display()),
                        };
                        let said = format!("Made your library at {}, with {kept}", started.library.display());
                        self.note(false, said.clone());
                        self.manage.said = Some((false, said));
                        self.library_path = reading(started.library);
                        self.reload_library();
                    }
                    Err(e) => self.refused(false, e),
                }
            }
            _ => {}
        }
    }

    /// Shows why a change was not written: on the form that made it, or in
    /// the library window.
    fn refused(&mut self, on_form: bool, e: String) {
        let e = capitalize(&e);
        match self.manage.form.as_mut() {
            Some(form) if on_form => form.error = Some(e.clone()),
            _ => self.manage.said = Some((true, e.clone())),
        }
        self.note(true, e);
    }

    /// What a ranking would be made from now, if one can be.
    fn suggest_key(&self) -> Option<SuggestKey> {
        self.image.as_ref()?;
        self.library.as_ref()?;
        let level = self.suggest_for.filter(|&id| self.level_parts(id).is_some());
        Some(SuggestKey {
            loads: self.loads,
            crop: self.settings.crop,
            cutout: self.is_cutout(),
            level,
            levels: self.levels.sets(level.is_none() && self.settings.mode != Mode::RearLit),
            config: Settings { mode: Mode::Flat, ..self.settings.clone() }.stack_config(),
            ask: self.suggesting.ask.clone(),
        })
    }

    /// What suggestions are for: a level's own filaments, by its id and
    /// name, while that level is there, or the print's.
    fn suggest_target(&self) -> (Option<(u64, &str)>, &Choice) {
        match self.suggest_for.and_then(|id| self.level_parts(id).map(|(name, _, own)| (id, name, own))) {
            Some((id, name, own)) => (Some((id, name)), own),
            None => (None, &self.choice),
        }
    }

    /// What a ranking made now is judged by, in words: the part of the
    /// picture the filaments it is for would print.
    pub fn judged_words(&self) -> String {
        let (level, _) = self.suggest_target();
        let levels = self.levels.sets(level.is_none() && self.settings.mode != Mode::RearLit);
        match (level, self.is_cutout(), self.settings.crop.is_some()) {
            (Some((id, name)), _, crop) => {
                let within = if crop { " within the crop" } else { "" };
                let under = match levels.iter().skip_while(|&&(other, _)| other != id).count() > 1 {
                    true => ", where no later level lies over it",
                    false => "",
                };
                format!("{name}'s part of the picture{within}{under}")
            }
            (None, cutout, crop) => {
                let all = match (cutout, crop) {
                    (true, true) => "the subject within the crop",
                    (true, false) => "the subject, as the cutout prints it",
                    (false, true) => "the crop",
                    (false, false) => "the whole image",
                };
                let own: Vec<&str> = levels.iter().filter(|&&(_, own)| own).filter_map(|&(id, _)| self.level_parts(id)).map(|(name, ..)| name).collect();
                match own.len() {
                    0 => all.into(),
                    1 => format!("{all}, leaving out {}, which has filaments of its own", own[0]),
                    _ => format!("{all}, leaving out {}, which have filaments of their own", own.join(" and ")),
                }
            }
        }
    }

    /// Starts a ranking of filament sets when one is due.
    pub(super) fn step_suggestions(&mut self, ctx: &egui::Context, now: f64) {
        let chosen = self.suggest_target().1.chosen.clone();
        self.suggesting.ask.required.retain(|label| chosen.contains(label));
        self.suggesting.ask.set_size = self.suggesting.ask.set_size.clamp(1, self.settings.printer.filaments);
        let key = self.suggest_key();
        self.suggesting.want(key, now);
        if let (Some(key), Some((_, image)), Some(library)) = (self.suggesting.due(now), &self.image, &self.library) {
            self.suggest_tickets += 1;
            let ticket = self.suggest_tickets;
            self.suggesting.start(ticket, key.clone());
            // Each set is judged by the part of the picture it prints, as
            // a cutout's subject is: a level's own by that level where no
            // later one lies over it, the print's by what is left to it.
            let subject = self.mask.as_ref().filter(|_| key.cutout).map(|(_, m)| m);
            let share = self.levels.printed_by(key.level, &key.levels, subject);
            let settings = Settings { cutout: share.is_some(), ..self.settings.clone() };
            match SuggestJob::new(library, &key.ask, image.clone(), &settings, share.as_ref()) {
                Ok(job) => self.host.suggest(SuggestJob { ticket, ..job }),
                // Nothing to rank: said at once, as a ranking's error would be.
                Err(e) => self.suggesting.arrived(ticket, Err(e), 0.0),
            }
        }
        if let Some(wait) = self.suggesting.wait(now) {
            ctx.request_repaint_after_secs(wait as f32 + 0.01);
        }
    }

    /// Whether the suggestions also say what could be bought; they are
    /// ranked again when this changes.
    pub fn ask_what_to_buy(&mut self, ask: bool) {
        self.suggesting.ask.buy = ask;
    }

    /// Opens the suggestions for the print's filaments, which rank sets for
    /// the image at once.
    pub fn open_suggestions(&mut self) {
        self.suggest_for = None;
        self.suggesting.open();
    }

    /// Opens the suggestions for the own filaments of the level `id`, which
    /// rank sets for its part of the picture at once.
    pub fn open_level_suggestions(&mut self, id: u64) {
        self.suggest_for = Some(id);
        self.suggesting.open();
    }

    /// The suggested sets on screen, best first.
    pub fn suggestions(&self) -> Option<&[Suggested]> {
        self.suggesting.shown().and_then(|r| r.result.as_deref().ok())
    }

    /// How long the ranking on screen took, in seconds, once there is one.
    pub fn suggestion_seconds(&self) -> Option<f64> {
        self.suggesting.shown().filter(|_| !self.suggesting.stale()).map(|r| r.seconds)
    }

    /// Closes the suggestions, the library window and that of a level's
    /// own filaments.
    pub fn close_windows(&mut self) {
        self.suggesting.close();
        self.manage.open = false;
        self.manage.form = None;
        self.manage.removing = None;
        self.manage.updating = None;
        self.close_level_filaments();
    }

    /// Prints with the suggested set at `at`: its filaments, in library
    /// order, with its base.
    pub fn use_suggestion(&mut self, at: usize) {
        let Some(s) = self.suggestions().and_then(|list| list.get(at)) else { return };
        let choice = Choice::of_set(s.set.iter().map(|m| m.label.clone()).collect(), s.base.clone());
        match self.suggest_target().0.map(|(id, _)| id) {
            Some(id) => {
                if let Some(own) = self.level_own_mut(id) {
                    *own = choice;
                }
            }
            None => self.choice = choice,
        }
    }

    /// The suggestions window: what is ranked and how, then the sets, best
    /// first, under what could be bought when that is asked.
    pub(super) fn suggestions_window(&mut self, ctx: &egui::Context) {
        let mut open = self.suggesting.is_open();
        let mut used = None;
        let mut close = false;
        let title = match self.suggest_target().0 {
            Some((_, name)) => format!("Suggested filaments for {name}"),
            None => "Suggested filaments".to_string(),
        };
        let window = ui::window::window(&title, Some(&mut open)).id(egui::Id::unique("suggested filaments"));
        placed(window, ctx, 760.0, self.left_width, Side::Column).show(ctx, |ui| {
            used = self.suggestions_contents(ui);
            footer(ui, |ui| close = ui.add(ui::button::primary("Close")).clicked());
        });
        if let Some(at) = used {
            self.use_suggestion(at);
        }
        if !open || close {
            self.suggesting.close();
        }
    }

    fn suggestions_contents(&mut self, ui: &mut Ui) -> Option<usize> {
        let tools = self.settings.printer.filaments;
        let printer = self.settings.printer.name.clone();
        let owned_only = self.suggesting.ask.owned_only;
        let pool = self.library.as_ref().map_or(0, |l| {
            l.filaments.iter().filter(|f| !owned_only || f.owned || self.suggesting.ask.required.contains(&f.label())).count()
        });
        let (level, target) = self.suggest_target();
        let judged = self.judged_words();
        let target = target.clone();
        let for_level = level.is_some();
        let layers = self.suggest_key().map_or(5, |k| k.config.color_layers);
        let mut lead = format!(
            "Ranks sets of {} from {pool} filaments by how closely they print {judged}, as a flat print of {layers} layers.",
            self.suggesting.ask.set_size
        );
        if for_level {
            lead += " Use gives the level these filaments of its own.";
        }
        ui::window::lead(ui, &lead);

        let ask = &mut self.suggesting.ask;
        ui::prop::toggle(ui, "Owned only", "Rank only the filaments you have, and any that must be in every set.", &mut ask.owned_only);
        let owned_only = ask.owned_only;
        ui::prop::row(ui, "What could I buy?", "", |ui| {
            ui.add_enabled(owned_only, egui::Checkbox::without_text(&mut ask.buy))
                .on_hover_text(BUY_HELP)
                .on_disabled_hover_text("Tick Owned only first: this asks what to add to the filaments you have.")
                .accessible_name("What could I buy?");
        });
        let help = format!("Rank sets of this many filaments. The {printer} holds {tools}.");
        ui::prop::number(ui, "Filaments per set", &help, &mut ask.set_size, 1..=tools, |f| f);
        if !target.chosen.is_empty() {
            ui::prop::row(ui, "In every set", "Make every set hold these, from the filaments chosen now.", |ui| {
                let required: Vec<&String> = target.chosen.iter().filter(|label| ask.required.contains(label)).collect();
                let all = required.iter().map(|l| l.as_str()).collect::<Vec<_>>().join(", ");
                let summary = match required.len() {
                    0 => "None".to_string(),
                    n if text_width(ui, &all) + theme::ROW * 2.0 > ui.available_width() => format!("{n} of the {} chosen", target.chosen.len()),
                    _ => all,
                };
                let button = ui.button(summary).on_hover_text("Choose which of the filaments chosen now every set must hold.");
                let button = button.accessible_name("Filaments in every set");
                egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    for label in target.chosen.clone() {
                        let mut on = ask.required.contains(&label);
                        if ui.checkbox(&mut on, &label).accessible_name(format!("{label} in every set")).changed() {
                            match on {
                                true => ask.required.push(label),
                                false => ask.required.retain(|l| *l != label),
                            }
                        }
                    }
                });
            });
        }
        ui.add_space(theme::PAD / 2.0);

        if self.image.is_none() {
            ui::notice(ui, Kind::Next, "Open an image to have filaments suggested for it.");
            return None;
        }
        if self.library.is_none() {
            ui::notice(ui, Kind::Note, "There is no filament library to choose from yet.");
            return None;
        }
        let working = match (self.suggesting.abandoned(), self.suggesting.running()) {
            (true, _) => Some("Finishing a ranking of earlier inputs, then ranking these…"),
            (false, true) => Some("Ranking every set…"),
            (false, false) => None,
        };
        if let Some(words) = working {
            ui.horizontal(|ui| {
                ui.spinner();
                ui::notice(ui, Kind::Note, words);
            });
        }
        let ranked = self.suggesting.shown()?;
        let stale = self.suggesting.stale();
        let list = match &ranked.result {
            Err(e) => {
                ui::notice(ui, Kind::Error, &capitalize(e));
                return None;
            }
            Ok(list) if list.is_empty() => {
                ui::notice(ui, Kind::Warning, "No set of these filaments can be printed.");
                return None;
            }
            Ok(list) => list,
        };
        if !stale {
            let words = format!("Ranked in {:.1} s. A lower score prints closer to the image.", ranked.seconds);
            ui::notice(ui, Kind::Done, &words).on_hover_text(SCORE_CAVEAT);
        }
        if list.iter().any(|s| s.buy.is_none() && s.measured() < s.set.len()) {
            ui::notice(ui, Kind::Note, UNMEASURED);
        }
        let best = list.iter().find(|s| s.buy.is_none()).map(|s| s.score);
        let bought: Vec<f32> = list.iter().filter_map(|s| s.buy.as_ref().map(|b| b.gain)).collect();
        if !bought.is_empty() {
            // Judged as it is shown, to one decimal place.
            let most = bought.iter().map(|gain| (gain * 10.0).round() / 10.0).fold(f32::MIN, f32::max);
            if most < WORTHWHILE_GAIN {
                let words = format!(
                    "No one filament would visibly improve on your best set{}. The most gained is {most:.1}, and under \
                     {WORTHWHILE_GAIN} this ranking cannot tell sets apart.",
                    best.map_or(String::new(), |b| format!(" ({b:.1})")),
                );
                ui::notice(ui, Kind::Note, &words);
            }
            ui::notice(ui, Kind::Note, BUY_CAVEAT).on_hover_text(BUY_CAVEAT_MORE);
        }
        ui.add_space(theme::PAD / 2.0);
        let room = list_room(ui);
        let in_library = |label: &str| self.library.as_ref().is_some_and(|l| l.filaments.iter().any(|f| f.label() == label));
        ui.add_enabled_ui(!stale, |ui| sets_table(ui, list, &target, for_level, &in_library, room)).inner
    }

    /// The first-run offer in the Filaments panel, when there is no library
    /// at all: three ways to start one, each a button and what it does.
    pub(super) fn first_run(&mut self, ui: &mut Ui) {
        ui::notice(
            ui,
            Kind::Next,
            "No filaments yet. photogen plans from each filament's color and TD (how far light gets through it, in mm), \
             so start a library of the ones you print with.",
        );
        let busy = self.saving.is_some();
        ui.add_space(theme::PAD / 2.0);
        let guide = ui
            .add_enabled(!busy, egui::Button::new(RichText::new("Choose your filaments…").strong()))
            .on_hover_text("Open the set-up guide.");
        if guide.clicked() {
            self.open_wizard();
        }
        ui::notice(ui, Kind::Note, "Bring in HueForge's library or pick from Polymaker's published list, then tick the ones you have.");
        ui.add_space(theme::PAD / 2.0);
        if ui
            .add_enabled(!busy, egui::Button::new("Import a library file…"))
            .on_hover_text("HueForge's personal_library.json or one of its vendor files, or another photogen library.")
            .clicked()
        {
            self.host.pick(FileKind::ImportLibrary);
        }
        ui::notice(ui, Kind::Note, "Bring in a HueForge or photogen library file, with the filaments you marked as owned there.");
        ui.add_space(theme::PAD / 2.0);
        if ui.add_enabled(!busy, egui::Button::new("Add a filament by hand…")).clicked() {
            self.open_library_window(true);
        }
        let by_hand = match self.host.can_read_meter() {
            true => "Type in a color and TD from the maker's page or HueForge's lists, or read them with a TD1S meter \
                     plugged in by USB.",
            false => "Type in a color and TD from the maker's page or HueForge's lists.",
        };
        ui::notice(ui, Kind::Note, by_hand);
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Making your library…");
            });
        }
    }

    /// What stands between the screen and a first plan, in words, with the
    /// button that takes the step when there is one; `None` once a plan can
    /// be made. The source pane speaks for the image, the other for the rest.
    pub(super) fn next_step(&self, source: bool) -> Option<(String, Option<NextStep>)> {
        if source {
            return self.image.is_none().then(|| {
                ("No image yet. Open a photo to plan a print of it, or drop one on the window.".into(), Some(NextStep::OpenImage))
            });
        }
        if self.shown.is_some() {
            return None;
        }
        if self.no_library {
            let start = matches!(self.library_target(), Target::Start { .. });
            let text = "No filaments yet. Choose your filaments: from HueForge's library or Polymaker's published list, \
                        or add your own on the left.";
            return Some((text.into(), start.then_some(NextStep::SetUp)));
        }
        if let Some(e) = &self.library_error {
            return Some((e.clone(), None));
        }
        if self.library.is_none() {
            return Some(("Reading the filament library…".into(), None));
        }
        if self.image.is_none() {
            return Some(("Open an image to plan a print of it.".into(), None));
        }
        if self.choice.chosen.is_empty() {
            let text = format!(
                "Choose the filaments to print with: tick up to {} on the left, or let Suggest… rank sets of them by how \
                 closely they print this image.",
                self.settings.printer.filaments
            );
            return Some((text, Some(NextStep::Suggest)));
        }
        if let Some(e) = &self.plan_error {
            return Some((format!("This print cannot be planned: {e}"), None));
        }
        Some(("Planning… The prediction appears here.".into(), None))
    }

    /// The next step toward a first plan in words, as an empty picture pane
    /// says it: for the image when `source`, otherwise for the rest.
    pub fn next_step_words(&self, source: bool) -> Option<String> {
        self.next_step(source).map(|(words, _)| words)
    }

    /// The next step toward a plan, over the list of filaments: none marked
    /// as the user's, or none chosen.
    pub(super) fn filaments_next_step(&self, ui: &mut Ui) {
        let Some(library) = &self.library else {
            return;
        };
        let text = if !library.filaments.iter().any(|f| f.owned) {
            "No filament in the library is marked as yours. Mark the ones you have under Manage… to list them here."
        } else if !self.choice.chosen.is_empty() {
            return;
        } else if self.image.is_none() {
            "Open an image above, then tick the filaments to print with or let Suggest… pick them."
        } else {
            "Tick the filaments to print with, or let Suggest… rank sets of them for this image."
        };
        ui::notice(ui, Kind::Next, text);
    }

    /// What is worth knowing about the list, under it: how many filaments
    /// the printer takes, or how many of its tools are used, and which are
    /// planned from a maker's figures.
    pub(super) fn filaments_notes(&self, ui: &mut Ui) {
        let Some(library) = &self.library else {
            return;
        };
        let printer = &self.settings.printer;
        let tools = printer.filaments;
        let holder = printer.holder();
        let chosen = self.choice.chosen.len();
        let owned = library.filaments.iter().filter(|f| f.owned).count();
        if owned == 0 {
            return;
        }
        if chosen > 0 && chosen < tools.min(owned) {
            ui::notice(ui, Kind::Note, &format!("{chosen} of {tools} {holder}s used. More filaments give the print more colors to mix."));
        } else {
            ui::notice(ui, Kind::Note, &format!("Tick up to {tools}, one per {holder} of the {}.", printer.name))
                .on_hover_text("Change the printer with Printer in the toolbar.");
        }
        // Owned filaments planned from a maker's figures say whose they are.
        let published = photogen_io::start::polymaker();
        let makers = library.filaments.iter().filter(|f| f.owned && f.measured.is_none() && published.holds(f)).count();
        if makers > 0 {
            let words = format!("{makers} of these use {}'s published color and TD, a rougher guide than a measurement.", published.owner);
            ui::notice(ui, Kind::Note, &words).on_hover_text(makers_figures_words());
        }
    }

    /// The library window: which library it is and what is said of it, the
    /// TD1S meter, then the filaments under a filter, and at its foot what
    /// adds to them or changes their values.
    pub(super) fn library_window(&mut self, ctx: &egui::Context) {
        let mut open = self.manage.open;
        let window = ui::window::window("Filament library", Some(&mut open));
        placed(window, ctx, 760.0, self.left_width, Side::Column).show(ctx, |ui| self.library_contents(ui));
        self.manage.open = open;
        if !open {
            self.manage.form = None;
            self.manage.removing = None;
            self.manage.updating = None;
        }
        self.form_window(ctx);
        self.update_window(ctx);
    }

    fn library_contents(&mut self, ui: &mut Ui) {
        let target = self.library_target();
        let busy = self.saving.is_some();
        ui::window::lead(ui, MANAGE_HELP);
        self.library_file(ui, &target, busy);

        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui::notice(ui, Kind::Note, "Saving the library…");
            });
        } else if let Some((error, said)) = &self.manage.said {
            let files = [self.library_path.clone(), self.host.own_library_path(), self.calibration_path.clone()];
            let (shown, whole) = by_file_name(said, files.iter().flatten());
            let said = ui::notice(ui, if *error { Kind::Error } else { Kind::Done }, &shown);
            if let Some(whole) = whole {
                said.on_hover_text(whole);
            }
        }

        ui.add_space(theme::PAD / 2.0);
        ui::Section::new("library meter", "TD1S meter").help(meter::METER_HELP).show(ui, |ui| self.meter_row(ui, target.editable()));

        if let Some((brand, name)) = self.manage.removing.clone() {
            let label = format!("{brand} {name}").trim().to_string();
            let (mut remove, mut keep) = (false, false);
            ui::prop::row(ui, "Remove", "", |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    keep = ui.button("Keep").on_hover_text("Leave it in the library.").clicked();
                    remove = ui.add_enabled(!busy, egui::Button::new("Remove")).accessible_name(format!("Remove {label}")).clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui::notice::line(ui, Kind::Warning, &format!("Remove {label}?"));
                    });
                });
            });
            if remove {
                let change = Change::Remove { brand: brand.clone(), name: name.clone() };
                if let Err(e) = self.change_library(change) {
                    self.manage.said = Some((true, e));
                }
            }
            if keep {
                self.manage.removing = None;
            }
        }

        if self.library.is_some() {
            self.library_list(ui, &target, busy);
        }
        self.library_footer(ui, &target, busy);
    }

    /// The library's own row: which file it is, and bringing filaments in
    /// and out; under it what is said of a library that is not the user's
    /// own, or of none.
    fn library_file(&mut self, ui: &mut Ui, target: &Target, busy: bool) {
        // HueForge's own, unless it is what is on screen, which has its own offer.
        let hueforge = self.host.hueforge_library_path().filter(|path| match target {
            Target::MakeOwn { from, .. } | Target::ReadOnly { from, .. } => from != path,
            _ => true,
        });
        let whole = |p: &Path| p.display().to_string();
        let (name, path) = match target {
            Target::Edit(path) => (Some(file_name(path)), Some(whole(path))),
            Target::MakeOwn { from, .. } => (Some("HueForge's personal library".to_string()), Some(whole(from))),
            Target::ReadOnly { from, .. } => (Some(file_name(from)), Some(whole(from))),
            Target::Start { .. } | Target::Nowhere => (None, None),
        };
        let (mut import, mut export, mut theirs) = (false, false, false);
        let has_library = self.library.is_some();
        let owned_only = &mut self.manage.owned_only;
        ui::file::row(ui, "Library", "", name.as_deref(), path.as_deref(), "none yet", |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let more = ui::button::icon(ui, ui::icon::Icon::More, "More ways to bring filaments in or out");
                egui::Popup::menu(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    if let Some(path) = &hueforge {
                        theirs = ui
                            .button("Import HueForge's own")
                            .on_hover_text(format!("Bring in the filaments of HueForge's personal library, {}.", path.display()))
                            .clicked();
                    }
                    if has_library {
                        export = ui
                            .button("Export a copy…")
                            .on_hover_text("Save this library as one of photogen's own files, to keep or take to another machine.")
                            .clicked();
                    }
                    ui.separator();
                    ui.checkbox(owned_only, "Owned only")
                        .on_hover_text("Bring in only the filaments marked as owned in the library they come from.");
                });
                import = ui
                    .button("Import…")
                    .on_hover_text("Bring in filaments from a library file, HueForge's or photogen's.")
                    .clicked();
            });
        });
        if import {
            self.host.pick(FileKind::ImportLibrary);
        }
        if export && let Some(library) = self.library.clone() {
            self.host.export_library(library);
        }
        if theirs && let Some(path) = hueforge {
            self.import_library(path, self.manage.owned_only);
        }

        let kept = |into: &Path| (file_name(into), whole(into));
        match target {
            Target::Edit(_) => {}
            Target::MakeOwn { into, .. } => {
                let (name, path) = kept(into);
                let words = format!("photogen only reads HueForge's library. Your first change makes your own from all of it, in {name}.");
                ui::notice(ui, Kind::Note, &words).on_hover_text(path);
            }
            Target::ReadOnly { from, into } => {
                let (name, path) = kept(into);
                let words = format!(
                    "{} is not one of photogen's libraries, so it is only read. Bring its filaments into your own, {name}, to change them.",
                    file_name(from)
                );
                ui::notice(ui, Kind::Note, &words).on_hover_text(path);
            }
            Target::Start { into } => {
                let (name, path) = kept(into);
                let words = format!(
                    "No filaments yet. Choose them with the set-up guide, add them one by one, or import a library file. Your library will be kept in {name}."
                );
                ui::notice(ui, Kind::Next, &words).on_hover_text(path);
            }
            Target::Nowhere => {
                ui::notice(ui, Kind::Error, &self.nowhere());
            }
        }
    }

    /// The filaments of the library under a filter, one row each.
    fn library_list(&mut self, ui: &mut Ui, target: &Target, busy: bool) {
        let Some(library) = &self.library else {
            return;
        };
        ui.add_space(theme::PAD / 2.0);
        let filter = &mut self.manage.filter;
        let shown = library.filaments.iter().filter(|f| library::matches(f, filter)).count();
        let owned = library.filaments.iter().filter(|f| f.owned).count();
        ui::prop::row(ui, "Filter", "Show only the filaments whose brand, name or material holds these words.", |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{shown} of {} shown, {owned} owned", library.filaments.len())).color(color::WEAK));
                ui.add(egui::TextEdit::singleline(filter).hint_text("brand, name or material").desired_width(ui.available_width()))
                    .accessible_name("Filter the filaments");
            });
        });
        let filter = self.manage.filter.clone();
        let editable = target.editable() && !busy;
        let can_read = self.host.can_read_meter();
        let published = photogen_io::start::polymaker();
        let mut change = None;
        let mut edit = None;
        let mut remove = None;
        let mut read_into = None;

        let small = theme::small_font();
        let heading_width = |ui: &Ui, text: &str| ui.painter().layout_no_wrap(text.to_string(), small.clone(), color::TEXT).size().x;
        let tick = ui.spacing().interact_size.y;
        let shown: Vec<&photogen_core::filament::Filament> = library.filaments.iter().filter(|f| library::matches(f, &filter)).collect();
        // The TD's column is wider than its widest by a gap, which keeps it
        // apart from the material at its left.
        let td_width = shown.iter().map(|f| text_width(ui, &f.td_mm.to_string())).fold(heading_width(ui, "TD mm"), f32::max) + theme::PAD;
        let owned_width = heading_width(ui, "Owned").max(tick) + theme::PAD;
        let edit_width = text_width(ui, "Edit…") + 2.0 * ui.spacing().button_padding.x;
        let any_measured = shown.iter().any(|f| f.measured.is_some());
        let room = list_room(ui);
        window_table(ui, "library list", room)
            .column(Column::auto().at_most(theme::LABEL).clip(true))
            .column(Column::remainder().at_least(theme::LABEL / 2.0).clip(true))
            .column(Column::auto().at_most(theme::LABEL / 2.0).clip(true))
            .column(Column::exact(td_width))
            .column(Column::exact(owned_width))
            .column(Column::auto())
            .column(Column::exact(edit_width))
            .column(Column::exact(theme::ROW))
            .header(ui::table::HEADING, |mut row| {
                row.col(|ui| ui::table::heading(ui, "Brand"));
                row.col(|ui| {
                    ui::table::heading(ui, "Name");
                    if any_measured {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            measured_mark(ui);
                            ui::table::heading(ui, "measured");
                        });
                    }
                });
                row.col(|ui| ui::table::heading(ui, "Material"));
                row.col(|ui| heading_right(ui, "TD mm")).1.on_hover_text(TD_HELP);
                row.col(|ui| {
                    ui.add_space(theme::PAD);
                    ui::table::heading(ui, "Owned");
                })
                .1
                .on_hover_text("Tick the filaments you have. Only those are offered for printing.");
                row.col(|ui| {
                    ui.add_space(theme::PAD);
                    ui::table::heading(ui, "TD1S");
                })
                .1
                .on_hover_text(
                    "Readings from a TD1S meter kept with each filament. Choose a filament with its circle to keep the meter's \
                     readings with it.",
                );
                row.col(|_| {});
                row.col(|_| {});
            })
            .body(|mut body| {
                for f in shown {
                    let label = f.label();
                    body.row(ui::table::ROW, |mut row| {
                        row.col(|ui| {
                            ui.label(&f.brand).on_hover_text(&f.brand);
                        });
                        row.col(|ui| {
                            // Whose values it plans with, at the right: measured
                            // from a chart, or the maker's published figures.
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if f.measured.is_some() {
                                    measured_mark(ui);
                                } else if published.holds(f) {
                                    let makers = RichText::new("maker's").font(theme::small_font()).color(color::WEAK);
                                    ui.add(egui::Label::new(makers).selectable(false)).on_hover_text(makers_figures_words());
                                }
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    swatch(ui, f.color);
                                    ui.add(egui::Label::new(&f.name).truncate()).on_hover_text(format!("{}, {}", f.name, to_hex(f.color)));
                                });
                            });
                        });
                        row.col(|ui| {
                            ui.label(&f.material);
                        });
                        row.col(|ui| {
                            right(ui, f.td_mm.to_string());
                        });
                        row.col(|ui| {
                            ui.add_space(theme::PAD + ((owned_width - theme::PAD - tick) / 2.0).max(0.0));
                            let mut owned = f.owned;
                            let tick = ui
                                .add_enabled(editable, egui::Checkbox::without_text(&mut owned))
                                .on_hover_text("Whether you have this filament. Only those you have are offered for printing.")
                                .accessible_name(format!("{label} owned"));
                            if tick.changed() {
                                change = Some(Change::SetOwned { brand: f.brand.clone(), name: f.name.clone(), owned });
                            }
                        });
                        row.col(|ui| {
                            ui.add_space(theme::PAD);
                            if can_read {
                                let chosen = self.meter.target.as_ref().is_some_and(|(b, n)| *b == f.brand && *n == f.name);
                                let radio = ui
                                    .add_enabled(target.editable(), egui::RadioButton::new(chosen, ""))
                                    .on_hover_text("Keep the TD1S's readings with this filament.")
                                    .accessible_name(format!("Read the TD1S into {label}"));
                                if radio.clicked() {
                                    read_into = Some((f.brand.clone(), f.name.clone()));
                                }
                            }
                            if let Some(agreed) = f.agreement() {
                                let all: Vec<String> = f
                                    .readings
                                    .iter()
                                    .enumerate()
                                    .map(|(i, r)| {
                                        let mark = if agreed.set_aside.contains(&i) { "  (set aside)" } else { "" };
                                        let ceiling = if r.at_ceiling() { "  (the meter's ceiling)" } else { "" };
                                        format!("{}: {}{mark}{ceiling}", r.taken, meter::reading_words(r))
                                    })
                                    .collect();
                                // Agreeing of all, and a tick once settled: "3/5 ✓".
                                let count = format!("{}/{}", agreed.agreeing.len(), f.readings.len());
                                let (count, ink) = match agreed.settled() {
                                    true => (format!("{count} ✓"), color::GOOD),
                                    false => (count, color::WEAK),
                                };
                                let settled = match agreed.settled() {
                                    true => format!("settled on TD {} mm, {}", agreed.td_mm, to_hex(agreed.color)),
                                    false => format!("not settled: {} must agree", agreed.needed),
                                };
                                ui.label(RichText::new(count).font(theme::small_font()).color(ink)).on_hover_text(format!(
                                    "TD1S readings: {} of {} agree, {settled}.\n{}",
                                    agreed.agreeing.len(),
                                    f.readings.len(),
                                    all.join("\n")
                                ));
                            }
                        });
                        row.col(|ui| {
                            let button = ui.add_enabled_ui(editable, |ui| ui::button::quiet(ui, "Edit…")).inner;
                            if button.on_hover_text("Change its values.").accessible_name(format!("Edit {label}")).clicked() {
                                edit = Some(f.clone());
                            }
                        });
                        row.col(|ui| {
                            let name = format!("Remove {label}…");
                            if ui.add_enabled_ui(editable, |ui| ui::button::icon(ui, ui::icon::Icon::Close, &name)).inner.clicked() {
                                remove = Some((f.brand.clone(), f.name.clone()));
                            }
                        });
                    });
                }
            });
        if let Some(change) = change
            && let Err(e) = self.change_library(change)
        {
            self.manage.said = Some((true, e));
        }
        if let Some(f) = edit {
            self.manage.form = Some(Form::editing(&f));
        }
        if remove.is_some() {
            self.manage.removing = remove;
        }
        if let Some((brand, name)) = read_into {
            self.read_meter_into(&brand, &name);
        }
    }

    /// The library window's foot: making the user's own library from one
    /// only read, adding a filament, updating values and the set-up guide.
    fn library_footer(&mut self, ui: &mut Ui, target: &Target, busy: bool) {
        let better = self.better_values().len();
        let maker = polymaker().owner.clone();
        let why_no_update = match target {
            Target::ReadOnly { .. } => "This library is only read here. Bring its filaments into your own library to change them.".to_string(),
            Target::Nowhere => self.nowhere(),
            _ if better == 0 => format!(
                "Nothing to update. Every filament {maker} lists already has its published color and TD, and no TD1S readings \
                 settle on a new TD for any other."
            ),
            _ => "The library is being saved.".to_string(),
        };
        let make_own = match target {
            Target::MakeOwn { .. } => Some("Make my library from this"),
            Target::ReadOnly { .. } => Some("Bring into my library"),
            _ => None,
        };
        let (mut own, mut add, mut update, mut guide) = (false, false, false, false);
        footer(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let add_button = |ui: &mut Ui, primary: bool| {
                    let button = match primary {
                        true => ui::button::primary("Add filament…"),
                        false => egui::Button::new("Add filament…"),
                    };
                    ui.add_enabled(target.editable(), button).on_hover_text("Type in a filament's color and TD.").clicked()
                };
                match make_own {
                    Some(words) => {
                        own = ui
                            .add(ui::button::primary(words))
                            .on_hover_text("Copy these filaments into your own library, which you can then change.")
                            .clicked();
                        add = add_button(ui, false);
                    }
                    None => add = add_button(ui, true),
                }
                update = ui
                    .add_enabled(target.editable() && better > 0, egui::Button::new("Update values…"))
                    .on_hover_text(format!(
                        "Bring colors and TDs up to {maker}'s published values, or to the TD a filament's TD1S readings settle \
                         on where {maker} lists none. You choose which."
                    ))
                    .on_disabled_hover_text(&why_no_update)
                    .clicked();
                guide = ui
                    .add_enabled(target.editable(), egui::Button::new("Set-up guide…"))
                    .on_hover_text(
                        "Choose filaments from HueForge's library or Polymaker's published list, and mark the ones you have. \
                         Filaments already in your library are left as they are.",
                    )
                    .clicked();
            });
        });
        if own {
            self.make_library_own(self.manage.owned_only);
        }
        if add {
            self.manage.form = Some(Form::new_filament());
        }
        if update {
            self.open_update_values();
        }
        if guide {
            self.open_wizard();
        }
    }

    /// The window offering the library's filaments better colors and TDs,
    /// one row each, to tick and take in one change.
    fn update_window(&mut self, ctx: &egui::Context) {
        if self.manage.updating.is_none() {
            return;
        }
        let rows = self.update_rows();
        let Some(library) = self.library.clone() else {
            return;
        };
        let maker = polymaker().owner.clone();
        let busy = self.saving.is_some();
        let make_own = matches!(self.library_target(), Target::MakeOwn { .. });
        let error = self.manage.updating.as_ref().and_then(|u| u.error.clone());
        let mut open = true;
        let mut ticks = Vec::new();
        let mut take = false;
        let mut cancel = false;
        let window = ui::window::window("Update filament values", Some(&mut open)).id(egui::Id::unique("update filament values"));
        placed(window, ctx, 720.0, self.left_width, Side::Right).show(ctx, |ui| {
            ui::window::lead(
                ui,
                &format!(
                    "Gives filaments {maker}'s published color and TD where {maker} lists them, or the TD their TD1S readings \
                     settle on where it does not."
                ),
            );
            if rows.is_empty() {
                ui::notice(
                    ui,
                    Kind::Note,
                    &format!(
                        "Nothing to update. Every filament {maker} lists already has its published color and TD, and no TD1S \
                         readings settle on a new TD for any other."
                    ),
                );
            } else {
                ui::notice(ui, Kind::Note, "Untick any value you typed in by hand and want to keep: it looks the same here as one from a library.");
                if rows.iter().any(|(b, _)| b.measured) {
                    ui::notice(ui, Kind::Note, "Filaments marked measured keep planning from their chart: only their swatch and listed TD change.");
                }
                if make_own {
                    ui::notice(ui, Kind::Note, "Updating makes your own library from HueForge's, which is left as it is.");
                }
                ui.add_space(theme::PAD / 2.0);
                update_table(ui, &library, &rows, &mut ticks);
            }
            if let Some(e) = &error {
                ui::notice(ui, Kind::Error, e);
            }
            footer(ui, |ui| {
                let count = rows.iter().filter(|(_, on)| *on).count();
                if !rows.is_empty() {
                    let words = match count {
                        1 => "Update 1 filament".to_string(),
                        n => format!("Update {n} filaments"),
                    };
                    take = ui
                        .add_enabled(count > 0 && !busy, ui::button::primary(&words))
                        .on_hover_text("Give the ticked filaments these values, in one change to your library.")
                        .on_disabled_hover_text(match busy {
                            true => "The library is being saved.",
                            false => "Tick the filaments to update.",
                        })
                        .clicked();
                }
                cancel = ui.button("Cancel").on_hover_text("Close, changing nothing.").clicked();
                if busy {
                    ui.spinner();
                }
            });
        });
        for (brand, name, on) in ticks {
            self.tick_update(&brand, &name, on);
        }
        if take {
            self.take_updates();
        }
        if !open || cancel {
            self.manage.updating = None;
        }
    }

    /// The form adding or changing one filament, in a window of its own.
    fn form_window(&mut self, ctx: &egui::Context) {
        let adding = self.manage.form.as_ref().is_some_and(|f| f.editing.is_none());
        if self.manage.values_told == Told::Showing && !adding {
            self.manage.values_told = Told::Done;
        }
        let Some(form) = &self.manage.form else {
            return;
        };
        let title = match &form.editing {
            Some((brand, name)) => format!("Change {}", format!("{brand} {name}").trim()),
            None => "Add a filament".into(),
        };
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        let busy = self.saving.is_some();
        let measured = form.editing.as_ref().is_some_and(|(brand, name)| {
            self.library.as_ref().and_then(|l| l.position(brand, name).map(|at| l.filaments[at].measured.is_some())) == Some(true)
        });
        // How the TD1S readings kept with the filament being changed agree.
        let kept = form.editing.as_ref().and_then(|(brand, name)| {
            let library = self.library.as_ref()?;
            library.filaments[library.position(brand, name)?].agreement()
        });
        let lead = match (&form.editing, self.host.can_read_meter()) {
            (Some(_), _) => "Changes what the library holds for this filament.",
            (None, true) => "Adds a filament from its color and TD, from the maker's page or HueForge's lists, or read with a TD1S meter.",
            (None, false) => "Adds a filament from its color and TD, from the maker's page or HueForge's lists.",
        };
        let mut notes = Vec::new();
        if measured {
            notes.push((Kind::Warning, "Renaming it leaves its measured optics behind: the calibration file keeps them by brand and name.", ""));
        }
        if matches!(self.library_target(), Target::MakeOwn { .. }) {
            notes.push((Kind::Note, "Saving makes your own library from HueForge's, which is left as it is.", ""));
        }
        // Said once a run, in the first form that adds a filament by hand.
        if form.editing.is_none() && self.manage.values_told != Told::Done {
            self.manage.values_told = Told::Showing;
            notes.push((Kind::Note, VALUES_ARE_A_GUIDE, VALUES_ARE_A_GUIDE_MORE));
        }
        let window = ui::window::window(&title, Some(&mut open)).id(egui::Id::unique("filament form"));
        placed(window, ctx, 460.0, self.left_width, Side::Right).show(ctx, |ui| {
            let Some(form) = self.manage.form.as_mut() else {
                return;
            };
            ui::window::lead(ui, lead);
            let text = |ui: &mut Ui, value: &mut String, name: &str, hint: &str| {
                ui::prop::row(ui, name, "", |ui| {
                    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(ui.available_width())).accessible_name(name);
                });
            };
            text(ui, &mut form.brand, "Brand", "maker, such as Polymaker");
            text(ui, &mut form.name, "Name", "color name, such as Cotton White");
            text(ui, &mut form.material, "Material", "PLA");
            ui::prop::row(ui, "Color", "The color of a thick, solid sample.", |ui| {
                let picked = egui::color_picker::color_edit_button_srgb(ui, &mut form.color)
                    .on_hover_text("Pick the color.")
                    .accessible_name("Pick the color");
                if picked.changed() {
                    form.hex = to_hex(form.color);
                }
                let typed = ui
                    .add(egui::TextEdit::singleline(&mut form.hex).hint_text("#rrggbb").desired_width(ui.available_width()))
                    .on_hover_text("The color as #rrggbb.")
                    .accessible_name("Color as #rrggbb");
                if typed.changed() {
                    form.take_hex();
                }
            });
            let td_help = "How thick a layer must be to hide what is under it, as the maker, HueForge or a TD meter gives it.";
            ui::prop::row(ui, "TD", td_help, |ui| {
                ui.add(ui::NumberField::new(&mut form.td_mm, 0.05..=100.0).suffix(" mm").decimals(2).logarithmic(0.05))
                    .accessible_name("Transmission distance in mm");
            });
            ui::prop::row(ui, "Owned", "Offer this filament for printing and in suggestions.", |ui| {
                ui.add(egui::Checkbox::without_text(&mut form.owned)).accessible_name("I have this filament");
            });
            if let Some(reading) = form.offered.clone() {
                // How the readings agree: the form's own for a new
                // filament, the kept ones for a filament being changed.
                let agreed = match form.editing {
                    None => agreement(&form.readings, READINGS_TO_AGREE),
                    Some(_) => kept.clone(),
                };
                form_reading(ui, form, &reading, agreed);
            }
            for (kind, note, more) in &notes {
                let said = ui::notice(ui, *kind, note);
                if !more.is_empty() {
                    said.on_hover_text(*more);
                }
            }
            if let Some(e) = &form.error {
                ui::notice(ui, Kind::Error, e);
            }
            footer(ui, |ui| {
                save = ui.add_enabled(!busy, ui::button::primary("Save")).clicked();
                cancel = ui.button("Cancel").on_hover_text("Close the form, changing nothing.").clicked();
                if busy {
                    ui.spinner();
                }
            });
        });
        if save && let Some(form) = &self.manage.form {
            let change = form.change();
            if let Err(e) = self.change_library(change)
                && let Some(form) = self.manage.form.as_mut()
            {
                form.error = Some(e);
            }
        }
        if !open || cancel {
            self.manage.form = None;
        }
    }
}

/// A small square of a filament's color.
pub(super) fn swatch(ui: &mut Ui, color: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(color[0], color[1], color[2]));
}

/// The library's kind, in words for its row on the main screen: its name and
/// what to say of it on hover.
pub(super) fn library_words(path: Option<&Path>, file: Option<&LibraryFile>, none: bool, own: Option<&Path>) -> (String, String) {
    match (path, file) {
        (Some(path), _) => (file_name(path), path.display().to_string()),
        (None, _) if none => (
            "none yet".into(),
            "There is no filament library yet: add filaments, or bring them in from a library file".into(),
        ),
        (None, Some(LibraryFile::Other(path))) => (
            "HueForge's personal library".into(),
            format!(
                "{}. You have no library of your own yet, so HueForge's is read; photogen never changes it. \
                 Manage… makes your own from it",
                path.display()
            ),
        ),
        (None, _) => (
            "your library".into(),
            own.map_or("Your own filament library".into(), |p| format!("Your own filament library, {}", p.display())),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use photogen_core::filament::Filament;

    /// A library of five, all but Yellow marked as the user's.
    fn library() -> Library {
        let filament = |name: &str| Filament {
            brand: "Acme".into(),
            name: name.into(),
            material: "PLA".into(),
            color: [128, 128, 128],
            td_mm: 1.5,
            owned: name != "Yellow",
            measured: None,
            readings: Vec::new(),
        };
        let names = ["Black", "White of a very long and wordy name indeed", "Yellow", "Cyan", "Magenta"];
        Library { filaments: names.map(filament).to_vec() }
    }

    /// Cyan, Black and Yellow, chosen in that order.
    fn choice() -> Choice {
        let mut choice = Choice::default();
        for label in ["Acme Cyan", "Acme Black", "Acme Yellow"] {
            choice.toggle(label, 4);
        }
        choice
    }

    #[test]
    fn the_chosen_come_first_in_tool_order_then_the_rest_in_the_librarys() {
        let library = library();
        let mut choice = choice();
        // A filament the library no longer holds has no row.
        choice.chosen.push("Acme Gone".into());
        let (chosen, rest) = listed(&library, &choice);
        let names = |at: &[usize]| at.iter().map(|&i| library.filaments[i].name.as_str()).collect::<Vec<_>>();
        // Yellow is not the user's, but it is listed because it is chosen.
        assert_eq!(names(&chosen), ["Cyan", "Black", "Yellow"]);
        assert_eq!(names(&rest), ["White of a very long and wordy name indeed", "Magenta"]);

        let (chosen, rest) = listed(&library, &Choice::default());
        assert!(chosen.is_empty());
        assert_eq!(names(&rest), ["Black", "White of a very long and wordy name indeed", "Cyan", "Magenta"]);
    }

    struct Page {
        library: Library,
        choice: Choice,
        numbered: bool,
    }

    fn page(ui: &mut Ui, page: &mut Page) {
        theme::install(ui.ctx());
        let numbered = page.numbered.then_some("tool");
        ui::panel::body(ui, "list", |ui| {
            if let Some(asked) = choose_filaments(ui, &page.library, &page.choice, 4, numbered, true, "") {
                asked.apply(&mut page.choice, 4);
            }
        });
    }

    fn harness(numbered: bool) -> Harness<'static, Page> {
        let mut harness = Harness::builder()
            .with_size(vec2(320.0, 400.0))
            .build_ui_state(page, Page { library: library(), choice: choice(), numbered });
        harness.run();
        harness
    }

    #[test]
    fn a_320_point_panel_lists_the_chosen_first_in_tool_order_and_holds_every_column() {
        let mut harness = harness(true);
        let rect = |name: &str| harness.get_by_label(name).rect();
        let rows = ["Cyan (tool 1)", "Black (tool 2)", "Yellow (tool 3)", "White of a very long and wordy name indeed", "Magenta"];
        for pair in rows.windows(2) {
            assert!(rect(pair[0]).top() < rect(pair[1]).top(), "{} is listed before {}", pair[0], pair[1]);
        }
        // Every control is inside the panel, and the long name is cut short
        // of the columns beside it.
        for name in ["Black makes the base", "Black never on top"] {
            assert!(rect(name).right() <= 320.0, "{name} at {:?}", rect(name));
        }
        assert!(rect("White of a very long and wordy name indeed").right() < rect("Black makes the base").left());
        // Only the chosen have a base and a cover to choose.
        assert!(harness.query_by_label("Magenta makes the base").is_none());

        // Ticking a filament gives it the next tool; it moves up among the chosen.
        harness.get_by_label("Magenta").click();
        harness.run();
        assert_eq!(harness.state().choice.chosen.last().map(String::as_str), Some("Acme Magenta"));
        harness.run();
        assert!(harness.get_by_label("Magenta (tool 4)").rect().top() < harness.get_by_label("White of a very long and wordy name indeed").rect().top());
        harness.get_by_label("Black never on top").click();
        harness.run();
        harness.get_by_label("Black makes the base").click();
        harness.run();
        let choice = &harness.state().choice;
        assert!(choice.is_covered("Acme Black") && choice.is_base("Acme Black"));
    }

    #[test]
    fn a_levels_list_is_in_the_same_order_and_unnumbered() {
        let harness = harness(false);
        let top = |name: &str| harness.get_by_label(name).rect().top();
        assert!(top("Cyan") < top("Black") && top("Black") < top("Yellow") && top("Yellow") < top("Magenta"));
        assert!(harness.query_by_label("Cyan (tool 1)").is_none());
    }
}

#[cfg(test)]
mod window_tests {
    use super::super::tests::{answer, own_library, started};
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use photogen_core::filament::Filament;

    /// A library of `n` filaments, every one the user's.
    fn many(n: usize) -> Vec<Filament> {
        (0..n)
            .map(|i| Filament {
                brand: "Acme".into(),
                name: format!("Shade {i}"),
                material: "PLA".into(),
                color: [(i * 4) as u8, 128, 128],
                td_mm: 1.5,
                owned: true,
                measured: None,
                readings: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn a_filament_window_opens_beside_the_left_column_while_there_is_room() {
        let column = 450.0;
        let screen = |w: f32, h: f32| Rect::from_min_size(Pos2::ZERO, vec2(w, h));

        // Room for all of it.
        let (width, at) = opening(screen(1600.0, 1000.0), 760.0, column, Side::Column);
        assert_eq!(width, 760.0);
        assert!(at.x > column && at.x + width < 1600.0, "{at:?}");

        // Narrowed to the room beside the column, and on the screen.
        let (width, at) = opening(screen(1024.0, 700.0), 760.0, column, Side::Column);
        assert!((NARROWEST..760.0).contains(&width), "{width}");
        assert!(at.x > column && at.x + width < 1024.0, "{at:?} {width}");

        // At the right edge, clear of the column.
        let (width, at) = opening(screen(1024.0, 700.0), 460.0, column, Side::Right);
        assert_eq!(width, 460.0);
        assert!(at.x > column && (1024.0 - (at.x + width)) <= theme::PAD * 2.0, "{at:?}");

        // No room beside it: over the column, but still on the screen.
        let (width, at) = opening(screen(800.0, 600.0), 760.0, column, Side::Column);
        assert!(at.x < column && at.x >= 0.0 && at.x + width <= 800.0, "{at:?} {width}");
    }

    #[test]
    fn the_library_window_fits_a_small_screen_beside_the_column_and_keeps_its_headings_while_its_rows_scroll() {
        let (_, app, calls) = started();
        answer(&calls, own_library(many(60)));
        let mut harness = Harness::builder().with_size(vec2(1024.0, 700.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(2);
        harness.state_mut().open_library_window(false);
        harness.run_steps(4);

        let column = harness.state().left_width;
        let filter = harness.get_by_label("Filter the filaments").rect();
        assert!(filter.left() > column, "the window stands beside the column: {filter:?}");
        let heading = harness.get_by_label("Brand").rect();
        assert!(harness.get_by_label("Edit Acme Shade 0").rect().top() >= heading.bottom());

        let last = "Edit Acme Shade 59";
        harness.get_by_label(last).scroll_to_me();
        harness.run_steps(3);
        assert_eq!(harness.get_by_label("Brand").rect(), heading, "the headings have not moved");
        let row = harness.get_by_label(last).rect();
        assert!(row.top() >= heading.bottom() && row.bottom() <= 700.0, "the last row is in view, under them: {row:?}");
        let add = harness.get_by_label("Add filament…").rect();
        assert!(add.top() > row.bottom() && add.bottom() <= 700.0, "the footer is under the list, on the screen: {add:?}");
    }

    #[test]
    fn the_suggestions_window_closes_from_its_footer() {
        let (_, app, _) = started();
        let mut harness = Harness::builder().with_size(vec2(1024.0, 700.0)).build_ui_state(|ui, app: &mut App| app.show(ui), app);
        harness.run_steps(2);
        harness.state_mut().open_suggestions();
        harness.run_steps(3);
        assert!(harness.state().suggesting.is_open());
        assert!(harness.get_by_role_and_label(egui::Role::SpinButton, "Filaments per set").rect().left() > harness.state().left_width);
        harness.get_by_label("Close").click();
        harness.run_steps(2);
        assert!(!harness.state().suggesting.is_open());
    }
}
