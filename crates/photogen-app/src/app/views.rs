//! The middle of the screen: the two views of the plan, each under a
//! header of its own that chooses its picture and holds its controls; the
//! crop being drawn; the hole or loop being placed; and the next step in
//! an empty view.

use super::*;
use super::filaments::NextStep;
use crate::ui::{self, icon::Icon, split::Split, theme::{self, color}};
use egui::{Align, Button, FontId, Frame, Layout, Margin, Stroke, UiBuilder};

/// What the middle of the screen keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// How the two views share the middle: automatic until the divider
    /// between them is dragged.
    pub split: Split,
    /// The view that fills the middle, if one does. Not remembered: the
    /// screen always opens on both views.
    #[serde(skip)]
    pub maximized: Option<usize>,
}

/// The space between the two views, the same as the margin round them.
const GAP: f32 = 6.0;

/// The pictures most looked at, in the order of their buttons in a view's
/// header.
pub(super) const COMMON: [Picture; 5] = [Picture::Source, Picture::Predicted, Picture::Solid, Picture::Layer, Picture::Errors];

/// The same pictures in the order they keep their buttons as a header
/// narrows: the print and 3D are the last to go into "More".
const KEPT: [Picture; 5] = [Picture::Predicted, Picture::Solid, Picture::Source, Picture::Layer, Picture::Errors];

/// What a segmented choice adds to the widest of its names to make each of
/// its buttons, as `ui::segmented::segmented_compact` does.
const SEGMENT: f32 = 18.0;

/// The width of the number fields over a picture: the printed layer and
/// how much the 3D view stretches heights.
const OVER_FIELD: f32 = 76.0;

/// What "Fit" says when hovered: how to look round a picture, and how to
/// come back.
const FIT_HELP: &str = "Show the whole picture. Scroll to zoom, drag to move, and double-click the picture to fit it again.";

/// The name of a picture on its button in a view's header.
pub(super) fn short_name(picture: Picture) -> &'static str {
    match picture {
        Picture::Source => "Source",
        Picture::Predicted => "Print",
        Picture::Solid => "3D",
        Picture::Layer => "Layers",
        Picture::Errors => "Error",
        other => other.name(),
    }
}

/// What hovering over a common picture's button says: its full name and
/// what it shows.
fn button_help(picture: Picture) -> String {
    let what = match picture {
        Picture::Source => "Show the photo as it is planned: cropped, and at the print's resolution.",
        Picture::Predicted => "Show how the finished print should look.",
        Picture::Solid => "Show the print as a solid. Drag to turn it and see its heights from any side.",
        Picture::Layer => "Show the filament printed in each cell of one layer, from the base up.",
        Picture::Errors => {
            return format!(
                "{}. Show how far the print's color is from the photo. Black is a match, white is {} or more off.",
                picture.name(),
                pictures::ERROR_FULL_SCALE
            );
        }
        other => return other.help(),
    };
    format!("{}. {what}", picture.name())
}

/// How a view's header offers the pictures.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Offer {
    /// These common pictures as buttons, in their header order, with a
    /// menu after them for the other pictures of the plan.
    Buttons { shown: Vec<Picture>, more: More },
    /// One drop-down of every picture, where the header is too narrow for
    /// two buttons and a menu.
    DropDown,
}

/// The menu of the pictures that have no button of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum More {
    /// Every picture of the plan has a button.
    None,
    /// A button that says "More".
    Words,
    /// A narrow button with the sign for more, where "More" does not fit.
    Sign,
}

/// How the pictures are offered in `room` points of a header. `available`
/// are those the plan has; a common picture it lacks is still offered, as
/// a button that cannot be pressed until there is a plan. `measure` gives
/// the width of a name in the header's text; `spacing` is the space
/// between controls and `padding` a button's on either side of its name.
/// A narrower header gives up the words "More" for its sign before it
/// gives up a button.
pub(super) fn offer(room: f32, available: &[Picture], measure: impl Fn(&str) -> f32, spacing: f32, padding: f32) -> Offer {
    for kept in (2..=KEPT.len()).rev() {
        let shown: Vec<Picture> = COMMON.into_iter().filter(|p| KEPT[..kept].contains(p)).collect();
        let others = available.iter().any(|p| !shown.contains(p));
        let (ready, waiting): (Vec<Picture>, Vec<Picture>) = shown.iter().partition(|p| available.contains(p));
        let group = |pictures: &[Picture]| {
            let widest = pictures.iter().map(|&p| measure(short_name(p))).fold(0.0, f32::max);
            (widest + SEGMENT) * pictures.len() as f32
        };
        let mut buttons = group(&ready) + group(&waiting);
        if !ready.is_empty() && !waiting.is_empty() {
            buttons += spacing;
        }
        let looks = if others {
            vec![(More::Words, spacing + measure("More") + 2.0 * padding), (More::Sign, spacing + theme::ROW)]
        } else {
            vec![(More::None, 0.0)]
        };
        if let Some((more, _)) = looks.into_iter().find(|(_, width)| buttons + width <= room) {
            return Offer::Buttons { shown, more };
        }
    }
    Offer::DropDown
}

impl App {
    /// The pictures the plan on screen has, or the photo alone before
    /// there is one.
    fn available_pictures(&self) -> Vec<Picture> {
        match &self.shown {
            Some(shown) => Picture::ALL.into_iter().filter(|&p| shown.outcome.summary.pictures.has(p)).collect(),
            None => vec![Picture::Source],
        }
    }

    pub(super) fn pictures_panel(&mut self, ui: &mut Ui) {
        let available = self.available_pictures();
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let size = [self.left, self.right]
            .into_iter()
            .find_map(|picture| self.texture(ui.ctx(), picture))
            .map_or([3, 2], |t| t.resolution());
        let panes = match self.panels.views.maximized {
            Some(i) => vec![(i.min(1), area)],
            None => {
                let stacked = view::stacked(area, GAP, theme::HEADER, size);
                let [first, second] = self.panels.views.split.show(ui, area, GAP, stacked);
                vec![(0, first), (1, second)]
            }
        };
        for (i, pane) in panes {
            let (header, picture) = pane.split_top_bottom_at_y(pane.top() + theme::HEADER);
            let named = self.view_header(ui, i, header, &available);
            self.view_picture(ui, i, picture, named);
        }
    }

    fn picture_of(&self, i: usize) -> Picture {
        if i == 0 { self.left } else { self.right }
    }

    /// A view's header: buttons for the common pictures and "More" for
    /// the rest at the left; at the right the button that fits the picture
    /// again and the one that makes the view fill the middle.
    /// Double-clicking it fills the middle too, or gives the other view
    /// back. Returns whether the header names the picture shown, on a
    /// button or in its drop-down.
    fn view_header(&mut self, ui: &mut Ui, i: usize, rect: Rect, available: &[Picture]) -> bool {
        let background = ui.interact(rect, ui.scope_id().with(("view header", i)), Sense::click());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, color::HEADER);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, color::BORDER));

        let inner = rect.shrink2(vec2(theme::PAD - 2.0, (theme::HEADER - theme::ROW) / 2.0));
        let (spacing, padding) = (ui.spacing().item_spacing.x, ui.spacing().button_padding.x);
        let measure = |text: &str| painter.layout_no_wrap(text.to_string(), FontId::proportional(theme::TEXT), color::TEXT).size().x;
        // Room for "Fit" is kept in the 3D view too, which has none, so
        // that a view offers the same buttons whichever picture it shows.
        let fit = measure("Fit") + 2.0 * padding;
        // Where the drop-down would not have room to name its picture,
        // "Fit" goes first, then the button that fills the middle; the
        // picture's double-click and the header's do their work.
        let least = measure("Layers") + 2.0 * padding + ui.spacing().icon_width + spacing;
        let (mut has_fit, mut has_maximize) = (true, true);
        let mut room = inner.width() - theme::ROW - fit - 3.0 * spacing;
        if room < least {
            has_fit = false;
            room = inner.width() - theme::ROW - 2.0 * spacing;
        }
        if room < least {
            has_maximize = false;
            room = inner.width();
        }
        let offered = offer(room, available, measure, spacing, padding);

        let mut picture = self.picture_of(i);
        let left = Rect::from_min_size(inner.min, vec2(room.max(0.0), inner.height()));
        ui.scope_builder(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.shrink_clip_rect(left);
            choose_picture(ui, i, &mut picture, &offered, available, room);
        });
        if picture != self.picture_of(i) {
            if i == 0 {
                self.left = picture;
            } else {
                self.right = picture;
            }
            ui.ctx().request_repaint();
        }

        let maximized = self.panels.views.maximized.is_some();
        let mut toggle = background.double_clicked();
        ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), |ui| {
            let name = if maximized { "Show both views" } else { "Fill the middle with this view" };
            if has_maximize {
                toggle |= ui::button::icon(ui, Icon::Maximize, name).clicked();
            }
            if has_fit
                && picture != Picture::Solid
                && ui.add_enabled(!self.view.is_fit(), Button::new("Fit")).on_hover_text(FIT_HELP).on_disabled_hover_text(FIT_HELP).clicked()
            {
                self.view = View::FIT;
            }
        });
        if toggle {
            self.panels.views.maximized = if maximized { None } else { Some(i) };
            ui.ctx().request_repaint();
        }
        match offered {
            Offer::Buttons { shown, .. } => shown.contains(&picture),
            Offer::DropDown => true,
        }
    }

    /// A view's picture in `pane`, which zooms, pans and fits with the
    /// other view's, or turns on its own when it is the 3D one. The
    /// printed layer and the 3D view's controls stand over the picture;
    /// over another, its name, unless the header already says it (`named`).
    fn view_picture(&mut self, ui: &mut Ui, i: usize, pane: Rect, named: bool) {
        let picture = self.picture_of(i);
        let texture = self.texture(ui.ctx(), picture);
        let depth = self.shown.as_ref().map_or(0, |s| s.outcome.summary.cells.depth);
        let response = ui
            .interact(pane, ui.scope_id().with(("pane", i)), Sense::click_and_drag())
            .accessible_name(format!("{} picture: scroll to zoom, drag to move, double-click to fit", picture.name()));
        let painter = ui.painter_at(pane);
        painter.rect_filled(pane, 0.0, color::WELL);
        match &texture {
            Some(texture) if picture == Picture::Solid => {
                if let Some(shown) = &self.shown {
                    solid::show(ui, &response, &painter, &shown.outcome.summary.pictures.solid, texture.id(), &mut self.orbit);
                }
                over_picture(ui, pane, |ui| solid::controls(ui, &mut self.orbit));
            }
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
                // Where nothing is printed the picture is clear, and the
                // checkerboard behind it shows through.
                if picture != Picture::Source {
                    let behind = placed.intersect(pane);
                    let checker = self.checker(ui.ctx());
                    painter.image(checker.id(), behind, view::checker_uv(behind), Color32::WHITE);
                }
                painter.image(texture.id(), placed, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                if picture == Picture::Layer && depth > 0 {
                    over_picture(ui, pane, |ui| {
                        let mut number = self.layer.min(depth - 1) + 1;
                        let of = format!(" of {depth}");
                        let help = "Show one printed layer, counted from the base up.";
                        ui.weak("Layer").on_hover_text(help);
                        ui.add(ui::NumberField::new(&mut number, 1..=depth).suffix(&of).width(OVER_FIELD))
                            .on_hover_text(help)
                            .accessible_name("Printed layer shown, counted from the base up");
                        self.layer = number - 1;
                    });
                } else if !named {
                    caption_at(&painter, pane, picture.name());
                }
            }
            None if self.shown.is_none() => self.next_step_pane(ui, pane, picture == Picture::Source),
            None => {
                let text = match picture {
                    Picture::Source => "No image".to_string(),
                    other => format!("This print has no {} picture", other.name().to_lowercase()),
                };
                painter.text(pane.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(theme::TEXT), color::WEAK);
            }
        }
    }

    /// Two grays, two by two, repeated behind pictures where nothing is
    /// printed, as transparency is usually shown.
    fn checker(&mut self, ctx: &egui::Context) -> TextureHandle {
        self.checker
            .get_or_insert_with(|| {
                let (light, dark) = (Color32::from_gray(150), Color32::from_gray(110));
                let image = ColorImage::new([2, 2], vec![light, dark, dark, light]);
                let options = TextureOptions {
                    magnification: TextureFilter::Nearest,
                    minification: TextureFilter::Nearest,
                    wrap_mode: TextureWrapMode::Repeat,
                    mipmap_mode: None,
                };
                ctx.load_texture("checkerboard", image, options)
            })
            .clone()
    }

    /// The middle while choosing the crop: the whole image, the crop on it
    /// as a rectangle to drag by its edges, corners or middle, and what is
    /// left out dimmed.
    pub(super) fn crop_panel(&mut self, ui: &mut Ui) {
        let [left, right] = strip(ui, "Crop");
        in_rect(ui, left, Layout::left_to_right(Align::Center), |ui| {
            if ui.button("Whole image").on_hover_text("Print the whole image. Double-clicking the image does the same.").clicked() {
                self.crop_drag = None;
                self.settings.crop = None;
            }
            ui.checkbox(&mut self.crop_shape, "Keep its shape")
                .on_hover_text("Keep the crop's width to height, and so the print's, while dragging an edge or corner.");
        });
        in_rect(ui, right, Layout::right_to_left(Align::Center), |ui| {
            if ui.add(ui::button::primary("Done")).on_hover_text("Go back to the pictures of the plan.").clicked() {
                self.set_cropping(false);
            }
        });
        if self.settings.cutout && self.settings.fit_to_subject && self.mask.is_some() {
            below_strip(ui, |ui| {
                ui::notice(ui, ui::Kind::Note, "The print is sized by its subject. The crop sets where the subject is looked for.");
            });
        }
        let area = ui.available_rect_before_wrap();
        let Some(texture) = self.image_preview.clone() else {
            empty_well(ui, area, "Open an image to crop it.");
            return;
        };
        let response = ui
            .allocate_rect(area, Sense::click_and_drag())
            .accessible_name("Crop: drag its edges, corners or middle; double-click for the whole image");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.crop_shown(), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, color::WELL);
        painter.image(texture.id(), image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        // What is left out, dimmed: above, below, left and right of the crop.
        let dim = Color32::from_black_alpha(170);
        for outside in [
            Rect::from_min_max(image.min, pos2(image.max.x, rect.min.y)),
            Rect::from_min_max(pos2(image.min.x, rect.max.y), image.max),
            Rect::from_min_max(pos2(image.min.x, rect.min.y), pos2(rect.min.x, rect.max.y)),
            Rect::from_min_max(pos2(rect.max.x, rect.min.y), pos2(image.max.x, rect.max.y)),
        ] {
            painter.rect_filled(outside, 0.0, dim);
        }
        painter.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Middle);
        for corner in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
            painter.rect_filled(Rect::from_center_size(corner, vec2(9.0, 9.0)), 1.0, Color32::WHITE);
        }
        caption_at(&painter, area, "Drag the edges, corners or middle. Planning waits until you let go.");

        if let Some(pos) = response.hover_pos()
            && let Some(handle) = crop::hit(rect, pos)
        {
            ui.ctx().set_cursor_icon(match handle {
                Handle::Middle => CursorIcon::Move,
                Handle::Left | Handle::Right => CursorIcon::ResizeHorizontal,
                Handle::Top | Handle::Bottom => CursorIcon::ResizeVertical,
                Handle::TopLeft | Handle::BottomRight => CursorIcon::ResizeNwSe,
                Handle::TopRight | Handle::BottomLeft => CursorIcon::ResizeNeSw,
            });
        }
        if response.double_clicked() {
            self.crop_drag = None;
            self.settings.crop = None;
        } else if response.drag_started() {
            let held = response.interact_pointer_pos().and_then(|pos| crop::hit(rect, pos));
            if let Some(handle) = held {
                self.begin_crop_drag(handle);
            }
        } else if response.dragged()
            && let Some(moved) = response.total_drag_delta()
        {
            self.move_crop_drag(moved / image.size());
        }
        if response.drag_stopped() {
            self.end_crop_drag();
        }
    }

    /// The middle while placing a cutout's hole or loop: the whole image,
    /// the crop dimmed around it, and a mark where it was asked for. A
    /// click puts it on the outline nearest the point clicked.
    pub(super) fn place_panel(&mut self, ui: &mut Ui) {
        let [left, right] = strip(ui, "Hole or loop");
        in_rect(ui, left, Layout::left_to_right(Align::Center), |ui| {
            if ui.button("Above the centre").on_hover_text("Put it straight above the subject's centre, so that the piece hangs level.").clicked() {
                self.settings.hang_at = None;
            }
        });
        in_rect(ui, right, Layout::right_to_left(Align::Center), |ui| {
            if ui.add(ui::button::primary("Done")).on_hover_text("Go back to the pictures of the plan.").clicked() {
                self.set_placing(false);
            }
        });
        let area = ui.available_rect_before_wrap();
        let Some(texture) = self.image_preview.clone() else {
            empty_well(ui, area, "Open an image to place a hole or loop on it.");
            return;
        };
        let response = ui.allocate_rect(area, Sense::click()).accessible_name("Place the hole or loop: click near the outline");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.settings.crop.unwrap_or(crop::WHOLE), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, color::WELL);
        painter.image(texture.id(), image, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let dim = Color32::from_black_alpha(120);
        for outside in [
            Rect::from_min_max(image.min, pos2(image.max.x, rect.min.y)),
            Rect::from_min_max(pos2(image.min.x, rect.max.y), image.max),
            Rect::from_min_max(pos2(image.min.x, rect.min.y), pos2(rect.min.x, rect.max.y)),
            Rect::from_min_max(pos2(rect.max.x, rect.min.y), pos2(image.max.x, rect.max.y)),
        ] {
            painter.rect_filled(outside, 0.0, dim);
        }
        if let Some([x, y]) = self.settings.hang_at {
            let at = pos2(image.min.x + x as f32 * image.width(), image.min.y + y as f32 * image.height());
            painter.circle_stroke(at, 9.0, egui::Stroke::new(3.0, Color32::BLACK));
            painter.circle_stroke(at, 9.0, egui::Stroke::new(1.5, Color32::WHITE));
        }
        caption_at(&painter, area, "Click near the outline where the piece should hang from.");
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let at = (pos - image.min) / image.size();
            self.place_hang([f64::from(at.x), f64::from(at.y)]);
        }
    }

    /// The texture of a picture of the plan on screen, sent to the
    /// graphics card the first time it is shown.
    fn texture(&mut self, ctx: &egui::Context, picture: Picture) -> Option<TextureHandle> {
        let Some(shown) = &mut self.shown else {
            return (picture == Picture::Source).then(|| self.image_preview.clone()).flatten();
        };
        if picture == Picture::Layer {
            let layer = self.layer.min(shown.outcome.summary.cells.depth.saturating_sub(1));
            if shown.layer.as_ref().is_none_or(|(l, _)| *l != layer) {
                let image = pictures::layer(&shown.outcome.summary.cells, layer, &shown.outcome.set);
                shown.layer = Some((layer, ctx.load_texture("layer", image, texture_options())));
            }
            return shown.layer.as_ref().map(|(_, t)| t.clone());
        }
        if let Some(texture) = shown.textures.get(&picture) {
            return Some(texture.clone());
        }
        let image = shown.outcome.summary.pictures.get(picture)?.clone();
        let texture = ctx.load_texture(picture.name(), image, texture_options());
        shown.textures.insert(picture, texture.clone());
        Some(texture)
    }

    /// The next step drawn in an empty view, where the eye goes on a first
    /// run, with its button.
    pub(super) fn next_step_pane(&mut self, ui: &mut Ui, pane: Rect, source: bool) {
        let Some((text, step)) = self.next_step(source) else {
            return;
        };
        let inner = pane.shrink2(vec2((pane.width() * 0.12).min(80.0), 0.0));
        let mut taken = None;
        ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Center)), |ui| {
            ui.add_space(inner.height() * 0.35);
            ui.add(egui::Label::new(RichText::new(text).color(color::WEAK)).wrap());
            ui.add_space(theme::PAD);
            let words = match step {
                Some(NextStep::OpenImage) => "Open an image…",
                Some(NextStep::SetUp) => "Choose your filaments…",
                Some(NextStep::Suggest) => "Suggest filaments…",
                None => return,
            };
            if ui.add_enabled(self.saving.is_none(), ui::button::primary(words)).clicked() {
                taken = step;
            }
        });
        match taken {
            Some(NextStep::OpenImage) => self.host.pick(FileKind::Image),
            Some(NextStep::SetUp) => self.open_wizard(),
            Some(NextStep::Suggest) => self.open_suggestions(),
            None => {}
        }
    }
}

/// The left part of a view's header: the picture buttons and "More", or
/// the drop-down where they do not fit. `i` tells the two views apart.
fn choose_picture(ui: &mut Ui, i: usize, picture: &mut Picture, offered: &Offer, available: &[Picture], room: f32) {
    match offered {
        Offer::Buttons { shown, more } => {
            let (ready, waiting): (Vec<Picture>, Vec<Picture>) = shown.iter().partition(|p| available.contains(p));
            let helps: Vec<String> = shown.iter().map(|&p| button_help(p)).collect();
            let choices = |pictures: &[Picture]| -> Vec<ui::segmented::Choice<'_, Picture>> {
                pictures
                    .iter()
                    .map(|&p| (p, short_name(p), helps[shown.iter().position(|&s| s == p).unwrap_or(0)].as_str()))
                    .collect()
            };
            ui.push_id(("pictures", i), |ui| {
                if !ready.is_empty() {
                    ui::segmented::segmented_compact(ui, picture, &choices(&ready));
                }
                if !waiting.is_empty() {
                    let group = ui.add_enabled_ui(false, |ui| ui::segmented::segmented_compact(ui, picture, &choices(&waiting)));
                    ui.interact(group.response.rect, ui.scope_id().with("waiting"), Sense::hover())
                        .on_hover_text("Plan the print to see these pictures.");
                }
            });
            let others: Vec<Picture> = available.iter().copied().filter(|p| !shown.contains(p)).collect();
            let list = |ui: &mut Ui, picture: &mut Picture| {
                for &p in &others {
                    ui.selectable_value(picture, p, p.name()).on_hover_text(p.help());
                }
            };
            const MORE_HELP: &str = "Show another picture of the plan.";
            match more {
                More::None => {}
                More::Words => {
                    let button = Button::selectable(others.contains(picture), "More");
                    let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| list(ui, picture));
                    response.on_hover_text(MORE_HELP);
                }
                More::Sign => {
                    let response = ui::button::icon(ui, Icon::More, MORE_HELP);
                    egui::Popup::menu(&response).show(|ui| list(ui, picture));
                }
            }
        }
        Offer::DropDown => {
            let side = if i == 0 { "first" } else { "second" };
            egui::ComboBox::new(("view picture", i), "")
                .width(room.max(0.0))
                .selected_text(short_name(*picture))
                .show_ui(ui, |ui| {
                    for &p in available {
                        ui.selectable_value(picture, p, p.name()).on_hover_text(p.help());
                    }
                })
                .response
                .on_hover_text("Choose the picture this view shows.")
                .accessible_name(format!("What the {side} picture shows"));
        }
    }
}

/// Controls laid over the top left of a picture, on a ground of their own,
/// where they belong to that picture alone and move nothing else.
fn over_picture<R>(ui: &mut Ui, pane: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = pane.shrink(GAP);
    ui.scope_builder(UiBuilder::new().max_rect(room).layout(Layout::left_to_right(Align::Min)), |ui| {
        Frame::NONE
            .fill(color::HEADER)
            .corner_radius(theme::RADIUS)
            .inner_margin(Margin::symmetric(theme::PAD as i8 - 2, 3))
            .show(ui, |ui| ui.horizontal_wrapped(add).inner)
            .inner
    })
    .inner
}

/// The strip over a whole-image view, in the look of the views' headers,
/// with its `title` at the left. Returns the room after the title and the
/// room at the right, for the view's buttons and the one that ends it.
fn strip(ui: &mut Ui, title: &str) -> [Rect; 2] {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::HEADER), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::HEADER);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, color::BORDER));
    let inner = rect.shrink2(vec2(theme::PAD, (theme::HEADER - theme::ROW) / 2.0));
    let title = painter.text(egui::pos2(inner.left(), rect.center().y), egui::Align2::LEFT_CENTER, title, theme::heading_font(), color::STRONG);
    let left = inner.with_min_x(title.right() + 2.0 * theme::PAD);
    [left, inner]
}

/// A row under a whole-image view's strip, for a note about it.
fn below_strip(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let pad = theme::PAD as i8;
    Frame::NONE.inner_margin(Margin { left: pad, right: pad, top: 4, bottom: 4 }).show(ui, add);
}

/// Lays out `add` within `rect`.
fn in_rect<R>(ui: &mut Ui, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), add).inner
}

/// A whole-image view with no image yet: the dark ground and what to do.
fn empty_well(ui: &mut Ui, area: Rect, text: &str) {
    ui.allocate_rect(area, Sense::hover());
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, color::WELL);
    painter.text(area.center(), egui::Align2::CENTER_CENTER, text, FontId::proportional(theme::TEXT), color::WEAK);
}

/// A small, quiet name or instruction at the top left of a picture.
fn caption_at(painter: &egui::Painter, pane: Rect, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), theme::small_font(), color::TEXT);
    let rect = Rect::from_min_size(pane.min + vec2(GAP, GAP), galley.size() + vec2(8.0, 4.0));
    painter.rect_filled(rect, f32::from(theme::RADIUS), Color32::from_black_alpha(140));
    painter.galley(rect.min + vec2(4.0, 2.0), galley, color::TEXT);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answer, frame, planned, started};
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// A name's width in a header, near enough: seven points a letter.
    fn letters(text: &str) -> f32 {
        7.0 * text.chars().count() as f32
    }

    fn planned_pictures() -> Vec<Picture> {
        let mut all = Picture::ALL.to_vec();
        all.retain(|p| *p != Picture::Measured);
        all
    }

    #[test]
    fn a_narrowing_header_keeps_the_print_and_3d_to_the_last_then_offers_a_drop_down() {
        let available = planned_pictures();
        let buttons = |room: f32| match offer(room, &available, letters, 6.0, 8.0) {
            Offer::Buttons { shown, more } => Some((shown, more)),
            Offer::DropDown => None,
        };
        // Five buttons of 60 points and "More" of 44, 6 apart: 350.
        assert_eq!(buttons(350.0).unwrap(), (COMMON.to_vec(), More::Words));
        // The sign for more is a row's height square: 300 + 6 + 22.
        assert_eq!(buttons(328.0).unwrap(), (COMMON.to_vec(), More::Sign));
        let four = vec![Picture::Source, Picture::Predicted, Picture::Solid, Picture::Layer];
        assert_eq!(buttons(327.0).unwrap(), (four, More::Words));
        assert_eq!(buttons(236.0).unwrap().0, [Picture::Source, Picture::Predicted, Picture::Solid]);
        // Two buttons are as wide as "Print": 53 each.
        assert_eq!(buttons(156.0).unwrap(), (vec![Picture::Predicted, Picture::Solid], More::Words));
        assert_eq!(buttons(134.0).unwrap(), (vec![Picture::Predicted, Picture::Solid], More::Sign));
        assert_eq!(buttons(133.0), None);
    }

    #[test]
    fn before_a_plan_the_common_pictures_wait_and_there_is_no_more() {
        // Source alone is ready; the four others are one group, drawn
        // greyed: 60 + 6 + 4 x 60.
        let offered = offer(306.0, &[Picture::Source], letters, 6.0, 8.0);
        assert_eq!(offered, Offer::Buttons { shown: COMMON.to_vec(), more: More::None });
        let offered = offer(305.0, &[Picture::Source], letters, 6.0, 8.0);
        assert_eq!(offered, Offer::Buttons { shown: COMMON[..4].to_vec(), more: More::None }, "Error waits for a plan, so a menu would be empty");
    }

    #[test]
    fn every_common_picture_has_a_short_name_and_says_what_it_shows() {
        for picture in COMMON {
            assert!(short_name(picture).len() <= 6, "{picture:?}");
            let help = button_help(picture);
            assert!(help.starts_with(picture.name()) && help.contains(". Show "), "{help}");
        }
        assert_eq!(short_name(Picture::Height), Picture::Height.name());
    }

    #[test]
    fn the_split_is_remembered_and_a_maximized_view_is_not() {
        let (ctx, mut app, _) = started();
        frame(&ctx, &mut app, 0.0);
        assert_eq!(app.panels.views.split.chosen, None, "automatic until dragged");
        app.panels.views.split = Split { chosen: Some((0.3, true)) };
        app.panels.views.maximized = Some(1);
        // Kept as the desktop keeps it between runs.
        let kept = serde_json::to_string(&app.remembered()).unwrap();
        let again: Remembered = serde_json::from_str(&kept).unwrap();
        assert_eq!(again.panels.views.split.chosen, Some((0.3, true)));
        assert_eq!(again.panels.views.maximized, None, "the screen opens on both views");
        // A memory from before the views kept anything opens automatic.
        let old: Remembered = serde_json::from_str(r#"{"settings": {}, "panels": {"views": {}}}"#).unwrap();
        assert_eq!(old.panels.views.split.chosen, None);
    }

    fn screen(app: App, size: [f32; 2]) -> Harness<'static, App> {
        Harness::builder().with_size(vec2(size[0], size[1])).build_ui_state(|ui, app: &mut App| app.show(ui), app)
    }

    fn pane(harness: &Harness<'_, App>, name: &str) -> Rect {
        harness.get_by_label_contains(&format!("{name} picture")).rect()
    }

    /// Clicks `count` times at `at` within one frame, as quick as a
    /// double-click needs.
    fn clicks_at(harness: &mut Harness<'_, App>, count: usize, at: Pos2) {
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let events = &mut harness.input_mut().events;
        events.push(egui::Event::PointerMoved(at));
        for _ in 0..count {
            events.extend([press(true), press(false)]);
        }
        harness.step();
    }

    #[test]
    fn the_divider_is_dragged_and_double_clicked_back_to_automatic() {
        let (_, app, _) = started();
        let mut harness = screen(app, [1280.0, 800.0]);
        harness.run_steps(3);
        let divider = harness.get_by_label("Divider between the two views").rect();
        let before = pane(&harness, "Source");
        // The photo is wider than tall, so the views are one above the other.
        assert!(divider.width() > divider.height(), "{divider:?}");
        let to = divider.center() + vec2(0.0, 80.0);
        harness.drag_at(divider.center());
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.drop_at(to);
        harness.run_steps(2);
        let (share, stacked) = harness.state().panels.views.split.chosen.expect("dragged, the split is the user's");
        assert!(stacked && share > 0.55, "{share}");
        assert!(pane(&harness, "Source").height() > before.height() + 60.0);
        assert_eq!(harness.state().remembered().panels.views.split.chosen, Some((share, stacked)));

        let divider = harness.get_by_label("Divider between the two views").rect();
        harness.get_by_label("Divider between the two views").hover();
        harness.run_steps(2);
        clicks_at(&mut harness, 2, divider.center());
        harness.run_steps(2);
        assert_eq!(harness.state().panels.views.split.chosen, None, "double-clicked, the split is automatic again");
        assert_eq!(pane(&harness, "Source"), before);
    }

    #[test]
    fn a_view_fills_the_middle_and_gives_the_other_back() {
        let (_, app, _) = started();
        let mut harness = screen(app, [1280.0, 800.0]);
        harness.run_steps(3);
        let first = pane(&harness, "Source");
        let maximize = harness.get_all_by_label("Fill the middle with this view").map(|n| n.rect()).collect::<Vec<_>>();
        assert_eq!(maximize.len(), 2, "each view has its own");
        let second = maximize.into_iter().max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        clicks_at(&mut harness, 1, second.center());
        harness.run_steps(2);
        assert_eq!(harness.state().panels.views.maximized, Some(1));
        assert!(harness.query_by_label_contains("Source picture").is_none(), "the first view is gone");
        assert!(harness.query_by_label("Divider between the two views").is_none());
        let filled = pane(&harness, "Predicted print");
        assert!(filled.height() > first.height() * 1.8, "{filled:?}");
        harness.get_by_label("Show both views").click();
        harness.run_steps(2);
        assert_eq!(harness.state().panels.views.maximized, None);
        assert_eq!(pane(&harness, "Source"), first);

        // A double-click on a header's empty part does the same.
        let header = first.translate(vec2(0.0, -theme::HEADER));
        let empty = egui::pos2(header.center().x + header.width() * 0.3, header.top() + theme::HEADER / 2.0);
        clicks_at(&mut harness, 2, empty);
        harness.run_steps(2);
        assert_eq!(harness.state().panels.views.maximized, Some(0));
        clicks_at(&mut harness, 2, empty);
        harness.run_steps(2);
        assert_eq!(harness.state().panels.views.maximized, None);
    }

    #[test]
    fn a_views_own_controls_move_neither_view_and_its_buttons_choose_its_picture() {
        let (_, app, calls) = started();
        let mut harness = screen(app, [1280.0, 800.0]);
        harness.run_steps(4);
        let job = calls.borrow().jobs.last().cloned().expect("planned");
        answer(&calls, planned(&job));
        harness.run_steps(3);
        assert!(harness.state().planned_and_current());
        let (first, second) = (pane(&harness, "Source"), pane(&harness, "Predicted print"));

        // The second view's 3D button, then the first's Layers button.
        let lowest = |harness: &Harness<'_, App>, name: &str, last: bool| {
            let mut rects: Vec<Rect> = harness.get_all_by_label(name).map(|n| n.rect()).collect();
            rects.sort_by(|a, b| a.top().total_cmp(&b.top()));
            if last { *rects.last().unwrap() } else { rects[0] }
        };
        let at = lowest(&harness, "3D", true).center();
        clicks_at(&mut harness, 1, at);
        harness.run_steps(2);
        assert_eq!(harness.state().right, Picture::Solid);
        let at = lowest(&harness, "Layers", false).center();
        clicks_at(&mut harness, 1, at);
        harness.run_steps(2);
        assert_eq!(harness.state().left, Picture::Layer);
        harness.run_steps(2);
        assert!(harness.query_by_label("Printed layer shown, counted from the base up").is_some());
        assert!(harness.query_by_label("Height exaggeration of the 3D view").is_some());
        assert_eq!(pane(&harness, "Printed layers"), first, "the layer's controls stand over its picture");
        assert_eq!(pane(&harness, "3D"), second, "and the 3D view's over its own");
    }
}
