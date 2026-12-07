//! Pier's look: a few theme colors, tints instead of frames, one corner radius, the Windows fonts. Every screen draws
//! with egui's own widgets; this file only sets how they look, for the light and the dark theme.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Shadow, Stroke, TextStyle};
use pier::settings::{self, Settings};
use std::sync::Arc;

/// The theme's colors; everything else is mixed from them.
pub struct Theme {
    pub bg: Color32,
    /// The side panels.
    pub side: Color32,
    pub fg: Color32,
    /// Secondary text.
    pub dim: Color32,
    /// Hairlines between rows.
    pub line: Color32,
    pub accent: Color32,
    pub green: Color32,
    pub red: Color32,
    pub yellow: Color32,
}

impl Theme {
    pub fn of(dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        if dark {
            Self {
                bg: rgb(30, 30, 31),
                side: rgb(24, 24, 25),
                fg: rgb(228, 228, 228),
                dim: rgb(140, 140, 142),
                line: rgb(44, 44, 46),
                accent: rgb(122, 162, 247),
                green: rgb(110, 180, 110),
                red: rgb(235, 100, 95),
                yellow: rgb(210, 153, 34),
            }
        } else {
            Self {
                bg: rgb(251, 251, 251),
                side: rgb(243, 243, 244),
                fg: rgb(30, 30, 30),
                dim: rgb(110, 110, 112),
                line: rgb(227, 227, 229),
                accent: rgb(59, 111, 214),
                green: rgb(40, 120, 40),
                red: rgb(200, 50, 45),
                yellow: rgb(170, 110, 0),
            }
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
    v.faint_bg_color = t.tint(t.fg, 0.05);
    v.extreme_bg_color = t.tint(t.fg, 0.06);
    v.text_edit_bg_color = Some(t.tint(t.fg, 0.06));
    v.code_bg_color = t.tint(t.fg, 0.09);
    v.hyperlink_color = t.accent;
    v.error_fg_color = t.red;
    v.warn_fg_color = t.yellow;
    v.weak_text_color = Some(t.dim);
    v.selection.bg_fill = t.tint(t.accent, 0.35);
    v.selection.stroke = Stroke::new(1.0, t.accent);
    v.collapsing_header_frame = false;
    v.indent_has_left_vline = false;
    v.striped = false;

    // Separators use the non-interactive stroke: a hairline. Controls have no border, only a tint.
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.bg;
    w.noninteractive.weak_bg_fill = t.bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0, t.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, t.fg);
    let states = [(&mut w.inactive, 0.16, 0.08), (&mut w.hovered, 0.28, 0.12), (&mut w.active, 0.40, 0.16), (&mut w.open, 0.28, 0.12)];
    for (state, accent, neutral) in states {
        state.weak_bg_fill = t.tint(t.accent, accent);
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

/// What the settings change in the look; cheap, called again on each change.
pub fn apply_settings(ctx: &egui::Context, s: &Settings) {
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
