//! The middle of the screen: the two pictures of the plan, the crop being
//! drawn, the hole or loop being placed, and the next step in an empty pane.

use super::*;
use super::filaments::NextStep;

/// What the middle of the screen keeps of its own: how the user has arranged it. It is
/// remembered between runs; a field that should not be is marked
/// `#[serde(skip)]`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {}

impl App {
    pub(super) fn pictures_panel(&mut self, ui: &mut Ui) {
        let available: Vec<Picture> = match &self.shown {
            Some(shown) => Picture::ALL.into_iter().filter(|&p| shown.outcome.summary.pictures.has(p)).collect(),
            None => vec![Picture::Source],
        };
        let depth = self.shown.as_ref().map_or(0, |s| s.outcome.summary.cells.depth);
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
                    .on_hover_text(format!("What the {side} picture shows"))
                    .accessible_name(format!("What the {side} picture shows"));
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
                ui.add(slider(&mut number, 1..=depth).text(format!("of {depth}, counted from the base up")))
                    .accessible_name("Printed layer shown, counted from the base up");
                self.layer = number - 1;
            });
        }
        if self.left == Picture::Solid || self.right == Picture::Solid {
            ui.horizontal(|ui| solid::controls(ui, &mut self.orbit));
        }

        let textures = [self.texture(ui.ctx(), self.left), self.texture(ui.ctx(), self.right)];
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let size = textures.iter().flatten().next().map_or([3, 2], |t| t.resolution());
        let panes = view::arrange(area, 6.0, size);
        for (i, (pane, texture)) in panes.into_iter().zip(textures).enumerate() {
            let picture = if i == 0 { self.left } else { self.right };
            let response = ui
                .interact(pane, ui.scope_id().with(("pane", i)), Sense::click_and_drag())
                .accessible_name(format!("{} picture: scroll to zoom, drag to move, double-click to fit", picture.name()));
            let painter = ui.painter_at(pane);
            painter.rect_filled(pane, 0.0, ui.visuals().extreme_bg_color);
            match &texture {
                Some(texture) if picture == Picture::Solid => {
                    if let Some(shown) = &self.shown {
                        solid::show(ui, &response, &painter, &shown.outcome.summary.pictures.solid, texture.id(), &mut self.orbit);
                    }
                    caption_at(&painter, pane, &format!("3D, {}", self.orbit.scale_words()));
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
                    let caption = match picture {
                        Picture::Layer => format!("Layer {} of {depth}", self.layer + 1),
                        Picture::Source => picture.name().to_string(),
                        p if self.shown.is_none() => format!("{} (not yet planned)", p.name()),
                        // Until something is exported, the next step is said
                        // where the plan is seen.
                        Picture::Predicted if self.exported.is_none() && self.planned_and_current() => {
                            "Predicted print. Next: Export 3MF… (top left) makes the file for the slicer".to_string()
                        }
                        p => p.name().to_string(),
                    };
                    caption_at(&painter, pane, &caption);
                }
                None if self.shown.is_none() => self.next_step_pane(ui, pane, picture == Picture::Source),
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
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.button("Whole image").on_hover_text("Print the whole image").clicked() {
                self.crop_drag = None;
                self.settings.crop = None;
            }
            ui.checkbox(&mut self.crop_shape, "Keep its shape")
                .on_hover_text("Dragging an edge or corner keeps the crop's width to height, and so the print's");
            if ui.button("Done").on_hover_text("Back to the pictures").clicked() {
                self.set_cropping(false);
            }
            ui.weak("Drag the edges, corners or middle; double-click for the whole image. Planning waits until you let go.");
        });
        if self.settings.cutout && self.settings.fit_to_subject && self.mask.is_some() {
            ui.label("The print is sized by its subject: this is the area the subject is looked for in.");
        }
        let Some(texture) = self.image_preview.clone() else {
            ui.weak("Open an image to crop it.");
            return;
        };
        let area = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(area, Sense::click_and_drag())
            .accessible_name("Crop: drag its edges, corners or middle; double-click for the whole image");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.crop_shown(), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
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
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(width);
            if ui.button("Above the centre").on_hover_text("Straight above the subject's centre of area, so that the piece hangs straight").clicked() {
                self.settings.hang_at = None;
            }
            if ui.button("Done").on_hover_text("Back to the pictures").clicked() {
                self.set_placing(false);
            }
            ui.weak("Click near the outline where the piece should hang from; the hole or loop goes on the outline nearest the click.");
        });
        let Some(texture) = self.image_preview.clone() else {
            ui.weak("Open an image to place a hole or loop on it.");
            return;
        };
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, Sense::click()).accessible_name("Place the hole or loop: click near the outline");
        let image = View::FIT.placement(area.shrink(12.0), texture.resolution());
        let rect = crop::on_screen(self.settings.crop.unwrap_or(crop::WHOLE), image);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, ui.visuals().extreme_bg_color);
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

    /// The next step drawn in an empty picture pane, where the eye goes on a
    /// first run, with its button.
    pub(super) fn next_step_pane(&mut self, ui: &mut Ui, pane: Rect, source: bool) {
        let Some((text, step)) = self.next_step(source) else {
            return;
        };
        let inner = pane.shrink2(vec2((pane.width() * 0.12).min(80.0), 0.0));
        let mut taken = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Center)), |ui| {
            ui.add_space(inner.height() * 0.35);
            ui.add(egui::Label::new(RichText::new(text).size(16.0).color(ui.visuals().weak_text_color())).wrap());
            ui.add_space(8.0);
            let words = match step {
                Some(NextStep::OpenImage) => "Open an image…".to_string(),
                Some(NextStep::SetUp) => "Choose your filaments…".into(),
                Some(NextStep::Suggest) => "Suggest filaments…".into(),
                None => return,
            };
            if ui.add_enabled(self.saving.is_none(), egui::Button::new(RichText::new(words).size(15.0))).clicked() {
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

fn caption_at(painter: &egui::Painter, pane: Rect, text: &str) {
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let rect = Rect::from_min_size(pane.min + vec2(6.0, 6.0), galley.size() + vec2(8.0, 4.0));
    painter.rect_filled(rect, 3.0, Color32::from_black_alpha(150));
    painter.galley(rect.min + vec2(4.0, 2.0), galley, Color32::WHITE);
}
