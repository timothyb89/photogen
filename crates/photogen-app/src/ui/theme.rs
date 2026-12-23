//! The screen's look: its sizes, colors and text, set once.
//!
//! The text is set in Inter (SIL Open Font License 1.1, its text in
//! `assets/fonts/Inter-LICENSE.txt` and in the notices shipped with the
//! app), with egui's own fonts behind it for symbols it lacks.

use eframe::egui;
use std::sync::Arc;

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Margin, Stroke, Style, TextStyle, Visuals, vec2};

/// The height of every control and of every row of a panel.
pub const ROW: f32 = 22.0;
/// The width of the column the labels of settings stand in.
pub const LABEL: f32 = 118.0;
/// The space between a panel's edge and what it holds.
pub const PAD: f32 = 8.0;
/// The height of a panel's heading.
pub const HEADER: f32 = 28.0;
/// The height of the heading of a section within a panel.
pub const SECTION: f32 = 24.0;
/// How round the corners of controls are.
pub const RADIUS: u8 = 4;
/// The size of the text of labels and controls.
pub const TEXT: f32 = 13.0;
/// The size of the text of notes and captions.
pub const SMALL: f32 = 11.5;

/// The screen's colors. Surfaces go from the darkest, behind the pictures,
/// to the lightest, a control under the pointer.
pub mod color {
    use eframe::egui::Color32;

    /// Behind the pictures, and inside fields that hold text.
    pub const WELL: Color32 = Color32::from_rgb(0x12, 0x13, 0x15);
    /// A panel.
    pub const PANEL: Color32 = Color32::from_rgb(0x1f, 0x20, 0x23);
    /// A panel's heading, the toolbar and the status bar.
    pub const HEADER: Color32 = Color32::from_rgb(0x29, 0x2a, 0x2e);
    /// A floating window.
    pub const WINDOW: Color32 = Color32::from_rgb(0x25, 0x26, 0x2a);
    /// A control at rest.
    pub const FIELD: Color32 = Color32::from_rgb(0x30, 0x32, 0x37);
    /// A control under the pointer.
    pub const FIELD_HOVER: Color32 = Color32::from_rgb(0x3b, 0x3e, 0x44);
    /// A control being pressed or dragged.
    pub const FIELD_ACTIVE: Color32 = Color32::from_rgb(0x47, 0x4a, 0x52);
    /// Every other row of a list: a little lighter than whatever it lies
    /// on, a panel or a window.
    pub const STRIPE: Color32 = Color32::from_rgba_premultiplied(7, 7, 8, 7);
    /// Lines between panels and around windows.
    pub const BORDER: Color32 = Color32::from_rgb(0x38, 0x3a, 0x40);
    /// Lines within a panel.
    pub const RULE: Color32 = Color32::from_rgb(0x2d, 0x2e, 0x33);

    /// Text.
    pub const TEXT: Color32 = Color32::from_rgb(0xd2, 0xd4, 0xd9);
    /// Text that matters less: labels of settings, units, notes.
    pub const WEAK: Color32 = Color32::from_rgb(0x93, 0x96, 0x9e);
    /// Headings, and text on a control under the pointer.
    pub const STRONG: Color32 = Color32::from_rgb(0xf1, 0xf2, 0xf4);

    /// What is chosen, and the one button a window is for.
    pub const ACCENT: Color32 = Color32::from_rgb(0x3d, 0x7d, 0xd8);
    /// The accent under text: the chosen one of several, the filled part
    /// of a number field.
    pub const ACCENT_FILL: Color32 = Color32::from_rgb(0x2c, 0x4f, 0x86);
    /// A warning.
    pub const WARN: Color32 = Color32::from_rgb(0xe6, 0xa4, 0x45);
    /// An error.
    pub const ERROR: Color32 = Color32::from_rgb(0xf0, 0x6a, 0x6e);
    /// Something done, or as it should be.
    pub const GOOD: Color32 = Color32::from_rgb(0x67, 0xbd, 0x80);
}

/// The family of the heavier text of headings.
pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// The font of a panel's or a section's heading.
pub fn heading_font() -> FontId {
    FontId::new(TEXT, strong())
}

/// The font of notes and captions.
pub fn small_font() -> FontId {
    FontId::proportional(SMALL)
}

/// The fonts: Inter for text and headings, egui's own behind it.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let inter = FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"));
    let semibold = FontData::from_static(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"));
    fonts.font_data.insert("Inter".into(), Arc::new(inter));
    fonts.font_data.insert("Inter SemiBold".into(), Arc::new(semibold));
    let mut behind = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".into());
    behind.insert(0, "Inter SemiBold".into());
    fonts.families.insert(strong(), behind);
    fonts
}

/// The style every part of the screen is drawn in.
pub fn style() -> Style {
    let mut style = Style { visuals: Visuals::dark(), ..Style::default() };

    style.text_styles = [
        (TextStyle::Small, FontId::proportional(SMALL)),
        (TextStyle::Body, FontId::proportional(TEXT)),
        (TextStyle::Button, FontId::proportional(TEXT)),
        (TextStyle::Heading, FontId::new(15.0, strong())),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ]
    .into();

    let s = &mut style.spacing;
    s.item_spacing = vec2(6.0, 4.0);
    s.button_padding = vec2(8.0, 3.0);
    s.interact_size = vec2(40.0, ROW);
    s.indent = 14.0;
    s.icon_width = 15.0;
    s.icon_width_inner = 9.0;
    s.icon_spacing = 6.0;
    s.window_margin = Margin::same(10);
    s.menu_margin = Margin::same(6);
    s.slider_width = 120.0;
    s.combo_width = 80.0;
    s.tooltip_width = 380.0;

    let v = &mut style.visuals;
    let radius = CornerRadius::same(RADIUS);
    v.panel_fill = color::PANEL;
    v.window_fill = color::WINDOW;
    v.window_stroke = Stroke::new(1.0, color::BORDER);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = color::WELL;
    v.faint_bg_color = color::STRIPE;
    v.weak_text_color = Some(color::WEAK);
    v.hyperlink_color = color::ACCENT;
    v.warn_fg_color = color::WARN;
    v.error_fg_color = color::ERROR;
    v.selection.bg_fill = color::ACCENT_FILL;
    v.selection.stroke = Stroke::new(1.0, color::STRONG);
    v.slider_trailing_fill = true;
    v.indent_has_left_vline = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = color::PANEL;
    w.noninteractive.weak_bg_fill = color::PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, color::BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, color::TEXT);
    w.noninteractive.corner_radius = radius;

    w.inactive.bg_fill = color::FIELD;
    w.inactive.weak_bg_fill = color::FIELD;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, color::TEXT);
    w.inactive.corner_radius = radius;
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = color::FIELD_HOVER;
    w.hovered.weak_bg_fill = color::FIELD_HOVER;
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.0, color::STRONG);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = color::FIELD_ACTIVE;
    w.active.weak_bg_fill = color::FIELD_ACTIVE;
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0, color::STRONG);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;

    w.open.bg_fill = color::FIELD_HOVER;
    w.open.weak_bg_fill = color::FIELD_HOVER;
    w.open.bg_stroke = Stroke::NONE;
    w.open.fg_stroke = Stroke::new(1.0, color::STRONG);
    w.open.corner_radius = radius;
    w.open.expansion = 0.0;

    style
}

/// Gives the screen its fonts and style. Asked for on every frame; done
/// the first time a window is drawn.
pub fn install(ctx: &Context) {
    let done = Id::unique("photogen theme installed");
    if ctx.data(|d| d.get_temp::<bool>(done).unwrap_or(false)) {
        return;
    }
    ctx.set_fonts(fonts());
    let style = style();
    ctx.all_styles_mut(|s| *s = style.clone());
    ctx.set_theme(egui::Theme::Dark);
    ctx.data_mut(|d| d.insert_temp(done, true));
}

/// A color between two, `t` of the way from the first to the second.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_headings_are_set_in_inter_with_eguis_fonts_behind() {
        let fonts = fonts();
        let text = &fonts.families[&FontFamily::Proportional];
        assert_eq!(text[0], "Inter");
        assert!(text.len() > 1, "symbols Inter lacks come from egui's fonts");
        let headings = &fonts.families[&strong()];
        assert_eq!(headings[0], "Inter SemiBold");
        assert_eq!(&headings[1..], &text[1..]);
    }

    #[test]
    fn every_control_is_one_row_high() {
        let style = style();
        assert_eq!(style.spacing.interact_size.y, ROW);
        for visuals in [&style.visuals.widgets.inactive, &style.visuals.widgets.hovered, &style.visuals.widgets.active] {
            assert_eq!(visuals.expansion, 0.0, "a control does not grow under the pointer and push its row");
        }
    }
}
