//! Pier's look: a few theme colors, tints instead of frames, one corner radius, the Windows fonts. Every screen draws
//! with egui's own widgets; this file only sets how they look, for the light and the dark theme.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Shadow, Stroke, TextStyle};
use pier::settings::{self, Look, Settings};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// The theme's colors and how boxes are drawn; everything else is mixed from them.
pub struct Theme {
    pub bg: Color32,
    /// The side panels.
    pub side: Color32,
    /// Cards: the composer, settings groups, the right column's sections.
    pub card: Color32,
    /// Your messages.
    pub bubble: Color32,
    pub fg: Color32,
    /// Secondary text.
    pub dim: Color32,
    /// Hairlines between rows, and card borders.
    pub line: Color32,
    pub accent: Color32,
    /// The main button of a place (Send, Start, Allow).
    pub primary: Color32,
    pub primary_fg: Color32,
    pub green: Color32,
    pub red: Color32,
    pub yellow: Color32,
    /// Cards get a hairline border.
    pub borders: bool,
    /// Buttons show only text until hovered (instead of a tint).
    pub flat_buttons: bool,
    /// Links and file names.
    pub link: Color32,
    /// An ordinary button's tint at rest: the colour laid over the background and how much (`None`: flat).
    pub button: Option<(Color32, f32)>,
}

/// The style the window draws with; set from the settings, read by every `Theme::of`.
static LOOK: AtomicU8 = AtomicU8::new(0);

fn look() -> Look {
    match LOOK.load(Ordering::Relaxed) {
        1 => Look::Graphite,
        2 => Look::Paper,
        3 => Look::Midnight,
        _ => Look::Pier,
    }
}

impl Theme {
    pub fn of(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let (green, red, yellow) = if dark {
            (rgb(110, 180, 110), rgb(235, 100, 95), rgb(214, 160, 50))
        } else {
            (rgb(40, 120, 40), rgb(200, 50, 45), rgb(170, 110, 0))
        };
        let base = |bg, side, card, bubble, fg, dim, line, accent, primary, primary_fg, borders, flat_buttons| Self {
            bg,
            side,
            card,
            bubble,
            fg,
            dim,
            line,
            accent,
            primary,
            primary_fg,
            green,
            red,
            yellow,
            borders,
            flat_buttons,
            link: accent,
            button: if flat_buttons { None } else { Some((fg, 0.07)) },
        };
        // pier-interface's themes (themes.js, Pier dark / Pier light) and its visual system: the accent is the text
        // colour, cards are a 6% tint, buttons a 16% tint, the main one 38%.
        let pier = |bg, side, fg, dim, line, link| {
            let mut t = base(bg, side, bg, side, fg, dim, line, fg, bg, fg, false, false);
            t.card = t.tint(fg, 0.06);
            t.primary = t.tint(fg, 0.38);
            t.link = link;
            t.button = Some((fg, 0.16));
            t
        };
        match (look(), dark) {
            (Look::Pier, true) => {
                pier(rgb(20, 20, 20), rgb(16, 16, 16), rgb(236, 236, 236), rgb(154, 154, 154), rgb(42, 42, 42), rgb(140, 196, 255))
            }
            (Look::Pier, false) => {
                pier(rgb(251, 251, 250), rgb(243, 243, 241), rgb(28, 28, 28), rgb(100, 100, 100), rgb(226, 226, 223), rgb(11, 92, 173))
            }
            // Close to pier-interface: greys only, the accent for links; flat buttons; hairlines around cards.
            (Look::Graphite, true) => base(
                rgb(31, 31, 31),
                rgb(24, 24, 24),
                rgb(27, 27, 27),
                rgb(17, 17, 17),
                rgb(230, 230, 230),
                rgb(150, 150, 150),
                rgb(50, 50, 50),
                rgb(110, 160, 245),
                rgb(88, 88, 88),
                rgb(245, 245, 245),
                true,
                true,
            ),
            (Look::Graphite, false) => base(
                rgb(250, 250, 250),
                rgb(241, 241, 241),
                rgb(255, 255, 255),
                rgb(236, 236, 236),
                rgb(28, 28, 28),
                rgb(110, 110, 110),
                rgb(222, 222, 222),
                rgb(40, 100, 210),
                rgb(45, 45, 45),
                rgb(250, 250, 250),
                true,
                true,
            ),
            // Warm paper and ink: cream, soft tinted cards without borders, a terracotta accent.
            (Look::Paper, true) => base(
                rgb(29, 27, 25),
                rgb(23, 22, 20),
                rgb(37, 35, 32),
                rgb(44, 41, 37),
                rgb(236, 232, 224),
                rgb(150, 143, 132),
                rgb(52, 49, 45),
                rgb(226, 130, 90),
                rgb(196, 98, 58),
                rgb(255, 248, 240),
                false,
                false,
            ),
            (Look::Paper, false) => base(
                rgb(251, 249, 245),
                rgb(243, 240, 233),
                rgb(244, 240, 232),
                rgb(236, 230, 219),
                rgb(43, 40, 36),
                rgb(128, 121, 110),
                rgb(229, 223, 212),
                rgb(184, 84, 44),
                rgb(184, 84, 44),
                rgb(255, 250, 244),
                false,
                false,
            ),
            // Blue-black like a night editor; one violet accent for what matters.
            (Look::Midnight, true) => base(
                rgb(15, 16, 20),
                rgb(11, 12, 15),
                rgb(21, 23, 28),
                rgb(30, 32, 44),
                rgb(226, 228, 236),
                rgb(132, 137, 152),
                rgb(36, 39, 47),
                rgb(150, 135, 250),
                rgb(112, 96, 230),
                rgb(250, 248, 255),
                true,
                true,
            ),
            (Look::Midnight, false) => base(
                rgb(247, 248, 252),
                rgb(237, 239, 246),
                rgb(255, 255, 255),
                rgb(232, 229, 252),
                rgb(26, 28, 38),
                rgb(108, 113, 130),
                rgb(223, 226, 236),
                rgb(100, 82, 230),
                rgb(100, 82, 230),
                rgb(255, 255, 255),
                true,
                true,
            ),
        }
    }
    /// `color` laid over the background at `amount` (0 to 1), as an opaque color: the light tints of the design.
    pub fn tint(&self, color: Color32, amount: f32) -> Color32 {
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
        Color32::from_rgb(mix(self.bg.r(), color.r()), mix(self.bg.g(), color.g()), mix(self.bg.b(), color.b()))
    }
}

/// One radius for every box (buttons, fields, cards, menus), from the Corners setting.
fn visuals(dark: bool, radius: u8) -> egui::Visuals {
    let t = Theme::of(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let corner = CornerRadius::same(radius);
    v.panel_fill = t.bg;
    v.window_fill = t.side;
    v.window_stroke = Stroke::NONE;
    v.window_corner_radius = CornerRadius::same(radius + 2);
    v.menu_corner_radius = corner;
    v.window_shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 40 }) };
    v.popup_shadow = Shadow { offset: [0, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(if dark { 90 } else { 30 }) };
    v.faint_bg_color = t.card;
    v.extreme_bg_color = t.tint(t.fg, 0.06);
    v.text_edit_bg_color = Some(t.card);
    v.code_bg_color = t.tint(t.fg, 0.07);
    v.hyperlink_color = t.link;
    v.error_fg_color = t.red;
    v.warn_fg_color = t.yellow;
    v.weak_text_color = Some(t.dim);
    // What is selected (a conversation, a choice): a quiet tint, the text stays readable.
    let (fill, text) = match look() {
        Look::Pier => (t.tint(t.fg, 0.14), t.fg),
        Look::Graphite => (t.tint(t.fg, 0.11), t.fg),
        Look::Paper => (t.tint(t.accent, 0.16), t.accent),
        Look::Midnight => (t.tint(t.accent, 0.22), t.fg),
    };
    v.selection.bg_fill = fill;
    v.selection.stroke = Stroke::new(1.0, text);
    v.collapsing_header_frame = false;
    v.indent_has_left_vline = false;
    v.striped = false;

    // Separators use the non-interactive stroke: a hairline. Controls have no border, only a tint.
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.bg;
    w.noninteractive.weak_bg_fill = t.bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0, t.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, t.fg);
    // Buttons are neutral: flat (text only until hovered) or a light tint, never the accent.
    let rest = if t.flat_buttons { Color32::TRANSPARENT } else { t.tint(t.fg, 0.07) };
    let states = [
        (&mut w.inactive, None, 0.08),
        (&mut w.hovered, Some(0.10), 0.12),
        (&mut w.active, Some(0.15), 0.16),
        (&mut w.open, Some(0.10), 0.12),
    ];
    for (state, button, neutral) in states {
        state.weak_bg_fill = button.map_or(rest, |a| t.tint(t.fg, a));
        state.bg_fill = t.tint(t.fg, neutral);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, t.fg);
        state.expansion = 0.0;
    }
    for state in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.corner_radius = corner;
    }
    v
}

/// The family for bold text (Markdown's **strong**); it always exists, falling back to the regular fonts.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Segoe UI (and its bold) and Cascadia Mono when Windows has them (it does from Windows 11); egui's fonts stay as
/// fallbacks.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(bold(), proportional);
    for (name, file, family) in [
        ("segoe", "segoeui.ttf", FontFamily::Proportional),
        ("segoe", "segoeui.ttf", bold()),
        ("segoe-bold", "segoeuib.ttf", bold()),
        ("cascadia", "CascadiaMono.ttf", FontFamily::Monospace),
    ] {
        if !fonts.font_data.contains_key(name)
            && let Ok(bytes) = std::fs::read(windows.join(file))
        {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        }
        if fonts.font_data.contains_key(name) {
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    }
    fonts
}

/// Sets Pier's look on `ctx`, for both themes, and what the settings choose: theme, text size, corners.
pub fn apply(ctx: &egui::Context, settings: &Settings) {
    ctx.set_fonts(fonts());
    apply_settings(ctx, settings);
    ctx.all_styles_mut(|s| {
        use egui::FontId;
        s.text_styles = [
            (TextStyle::Heading, FontId::proportional(20.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = egui::Margin::same(12);
        s.spacing.menu_margin = egui::Margin::same(6);
    });
}

/// A card: the composer, a settings group, a section of the right column.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    let t = Theme::of(ui.visuals().dark_mode);
    let radius = ui.visuals().widgets.noninteractive.corner_radius.nw.saturating_add(2);
    let stroke = if t.borders { Stroke::new(1.0, t.line) } else { Stroke::NONE };
    egui::Frame::new().fill(t.card).stroke(stroke).corner_radius(radius).inner_margin(12)
}

/// The main button of a place: Send, Start, Allow.
pub fn primary(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let t = Theme::of(ui.visuals().dark_mode);
    egui::Button::new(egui::RichText::new(text).color(t.primary_fg)).fill(t.primary)
}

/// A yes / no switch (pier-interface's): a 36x20 outlined track with a knob; on, the outline and knob take the accent
/// and the track its tint. `name` is what screen readers say.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, name: &str) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), value, name));
    if ui.is_rect_visible(rect) {
        let t = Theme::of(ui.visuals().dark_mode);
        let how_on = ui.ctx().animate_bool_responsive(response.id, value);
        let hover = if response.hovered() { 0.1 } else { 0.0 };
        let edge = if value { t.accent } else { t.tint(t.fg, 0.30 + hover) };
        let fill = if value { t.tint(t.accent, 0.16 + hover) } else { Color32::TRANSPARENT };
        let radius = (f32::from(ui.visuals().widgets.noninteractive.corner_radius.nw) * 1.25).min(10.0);
        ui.painter().rect(rect, radius, fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        let knob = egui::Rect::from_center_size(
            egui::pos2(egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), how_on), rect.center().y),
            egui::vec2(12.0, 12.0),
        );
        let knob_color = if value { t.accent } else { t.tint(t.fg, 0.45) };
        ui.painter().rect_filled(knob, (radius - 4.0).max(0.0), knob_color);
    }
    response
}

/// What the settings change in the look; cheap, called again on each change.
pub fn apply_settings(ctx: &egui::Context, s: &Settings) {
    LOOK.store(s.look as u8, Ordering::Relaxed);
    let radius = s.corners.radius();
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true, radius));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false, radius));
    ctx.set_theme(match s.theme {
        settings::Theme::System => egui::ThemePreference::System,
        settings::Theme::Dark => egui::ThemePreference::Dark,
        settings::Theme::Light => egui::ThemePreference::Light,
    });
    ctx.set_zoom_factor(f32::from(s.text_size.clamp(50, 300)) / 100.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tints_mix_over_the_background() {
        let t = Theme::of(true);
        assert_eq!(t.tint(t.accent, 0.0), t.bg);
        assert_eq!(t.tint(t.accent, 1.0), t.accent);
        let half = t.tint(Color32::WHITE, 0.5);
        assert!(half.r() > t.bg.r() && half.r() < 255);
    }
}
