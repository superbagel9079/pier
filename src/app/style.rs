//! Pier's look, as pier-interface draws it: a soft gradient behind everything, a thin rail of icons, cards with a
//! hairline, tints instead of frames, one corner radius, Segoe UI and Cascadia Mono, Lucide icons. Every screen draws
//! with egui's own widgets plus the few helpers here (icons, switch, dropdown, search field).

use super::icons;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Shadow, Stroke, TextStyle};
use pier::settings::{self, Dithering, Gradient, Look, Settings};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

/// The theme's colors and how boxes are drawn; everything else is mixed from them.
#[derive(Clone, PartialEq)]
pub struct Theme {
    pub bg: Color32,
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
    /// Links and file names.
    pub link: Color32,
    /// An ordinary button's tint at rest: the colour laid over the background and how much (`None`: flat).
    pub button: Option<(Color32, f32)>,
}

/// The style the window draws with; set from the settings, read by every `Theme::of`.
static LOOK: AtomicU8 = AtomicU8::new(0);
/// The accent chosen in the settings, as 0xFFRRGGBB; 0: the theme's own.
static ACCENT: AtomicU32 = AtomicU32::new(0);

/// Every look and its name, in `Look`'s order: `LOOK` holds an index into it.
pub const LOOKS: [(Look, &str); 12] = [
    (Look::Pier, "Pier"),
    (Look::Graphite, "Graphite"),
    (Look::Paper, "Paper"),
    (Look::Midnight, "Midnight"),
    (Look::Nord, "Nord"),
    (Look::Catppuccin, "Catppuccin"),
    (Look::Gruvbox, "Gruvbox"),
    (Look::TokyoNight, "Tokyo Night"),
    (Look::RosePine, "Rosé Pine"),
    (Look::Everforest, "Everforest"),
    (Look::Solarized, "Solarized"),
    (Look::Github, "GitHub"),
];

fn look() -> Look {
    LOOKS.get(usize::from(LOOK.load(Ordering::Relaxed))).map_or(Look::Pier, |l| l.0)
}

/// A change of theme under way: the colours it started from, and when.
struct Fade {
    from: Theme,
    start: std::time::Instant,
}

/// The theme's change, a quarter of a second: every colour goes from the old theme's to the new one's.
static FADE: std::sync::Mutex<Option<Fade>> = std::sync::Mutex::new(None);
const THEME_FADE: f32 = 0.25;
/// A new gradient comes in over the old one.
const GRADIENT_FADE: f32 = 0.4;

/// The gradient being replaced (the settings it was drawn with), and since when.
static GRADIENT_FROM: std::sync::Mutex<Option<(Settings, std::time::Instant)>> = std::sync::Mutex::new(None);

/// How far a change begun at `start` has come over `secs`, eased; `None` once over.
fn progress(start: std::time::Instant, secs: f32) -> Option<f32> {
    let p = start.elapsed().as_secs_f32() / super::motion::length(secs).max(f32::EPSILON);
    (p < 1.0).then(|| super::motion::ease_out(p))
}

impl Theme {
    /// The theme being drawn: the settings', or on its way there from the last one.
    pub fn of(dark: bool) -> Self {
        let t = Self::settled(dark);
        let fade = FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match fade.as_ref().and_then(|f| Some((&f.from, progress(f.start, THEME_FADE)?))) {
            Some((from, k)) => from.blend(&t, k),
            None => t,
        }
    }

    /// `self` on its way to `to`, `k` of the way (0 to 1).
    fn blend(&self, to: &Self, k: f32) -> Self {
        let m = |a: Color32, b: Color32| mix(a, b, k);
        let button = match (self.button, to.button) {
            (None, None) => None,
            (a, b) => {
                let (ac, aa) = a.unwrap_or((self.fg, 0.0));
                let (bc, ba) = b.unwrap_or((to.fg, 0.0));
                Some((m(ac, bc), aa + (ba - aa) * k))
            }
        };
        Self {
            bg: m(self.bg, to.bg),
            card: m(self.card, to.card),
            bubble: m(self.bubble, to.bubble),
            fg: m(self.fg, to.fg),
            dim: m(self.dim, to.dim),
            line: m(self.line, to.line),
            accent: m(self.accent, to.accent),
            primary: m(self.primary, to.primary),
            primary_fg: m(self.primary_fg, to.primary_fg),
            green: m(self.green, to.green),
            red: m(self.red, to.red),
            yellow: m(self.yellow, to.yellow),
            borders: if k < 0.5 { self.borders } else { to.borders },
            link: m(self.link, to.link),
            button,
        }
    }

    /// The settings' theme, as it will be once a change has finished.
    pub fn settled(dark: bool) -> Self {
        let mut t = Self::of_look(look(), dark);
        let accent = ACCENT.load(Ordering::Relaxed);
        if accent != 0 {
            let c = Color32::from_rgb((accent >> 16) as u8, (accent >> 8) as u8, accent as u8);
            (t.accent, t.link, t.button) = (c, c, Some((c, 0.16)));
            t.primary = t.tint(c, 0.38);
        }
        t
    }

    /// A look's colors, without the accent chosen in the settings (the theme gallery shows each look's own).
    pub fn of_look(look: Look, dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let (green, red, yellow) = if dark {
            (rgb(110, 190, 120), rgb(240, 110, 100), rgb(224, 170, 60))
        } else {
            (rgb(40, 120, 40), rgb(200, 50, 45), rgb(170, 110, 0))
        };
        // bg, field (cards, your messages), fg, dim, line, accent, link.
        let make = |bg: Color32, field, fg, dim, line, accent: Color32, link| {
            let mut t = Self {
                bg,
                card: field,
                bubble: field,
                fg,
                dim,
                line,
                accent,
                primary: bg,
                primary_fg: fg,
                green,
                red,
                yellow,
                borders: true,
                link,
                button: None,
            };
            // pier-interface's buttons: every one an accent tint (16%), the main one of a place a stronger one (38%).
            t.button = Some((accent, 0.16));
            t.primary = t.tint(accent, 0.38);
            t
        };
        match (look, dark) {
            // pier-interface's Pier dark and Pier light (themes.js): the accent is the text colour.
            (Look::Pier, true) => make(
                rgb(20, 20, 20),
                rgb(27, 27, 27),
                rgb(236, 236, 236),
                rgb(154, 154, 154),
                rgb(42, 42, 42),
                rgb(236, 236, 236),
                rgb(140, 196, 255),
            ),
            (Look::Pier, false) => make(
                rgb(251, 251, 250),
                rgb(255, 255, 255),
                rgb(28, 28, 28),
                rgb(100, 100, 100),
                rgb(226, 226, 223),
                rgb(28, 28, 28),
                rgb(11, 92, 173),
            ),
            // Neutral greys, a blue accent.
            (Look::Graphite, true) => make(
                rgb(31, 31, 31),
                rgb(37, 37, 37),
                rgb(230, 230, 230),
                rgb(150, 150, 150),
                rgb(52, 52, 52),
                rgb(110, 160, 245),
                rgb(110, 160, 245),
            ),
            (Look::Graphite, false) => make(
                rgb(250, 250, 250),
                rgb(255, 255, 255),
                rgb(28, 28, 28),
                rgb(110, 110, 110),
                rgb(222, 222, 222),
                rgb(40, 100, 210),
                rgb(40, 100, 210),
            ),
            // Warm paper and ink, a terracotta accent.
            (Look::Paper, true) => make(
                rgb(29, 27, 25),
                rgb(37, 35, 32),
                rgb(236, 232, 224),
                rgb(150, 143, 132),
                rgb(52, 49, 45),
                rgb(226, 130, 90),
                rgb(226, 150, 110),
            ),
            (Look::Paper, false) => make(
                rgb(251, 249, 245),
                rgb(255, 253, 249),
                rgb(43, 40, 36),
                rgb(128, 121, 110),
                rgb(229, 223, 212),
                rgb(184, 84, 44),
                rgb(170, 80, 40),
            ),
            // Blue-black like a night editor, one violet accent.
            (Look::Midnight, true) => make(
                rgb(15, 16, 20),
                rgb(21, 23, 28),
                rgb(226, 228, 236),
                rgb(132, 137, 152),
                rgb(36, 39, 47),
                rgb(150, 135, 250),
                rgb(160, 150, 255),
            ),
            (Look::Midnight, false) => make(
                rgb(247, 248, 252),
                rgb(255, 255, 255),
                rgb(26, 28, 38),
                rgb(108, 113, 130),
                rgb(223, 226, 236),
                rgb(100, 82, 230),
                rgb(100, 82, 230),
            ),
            // The editors' palettes, each with its light or dark sibling (Nord light: its Snow Storm).
            (Look::Nord, true) => make(
                rgb(46, 52, 64),
                rgb(59, 66, 82),
                rgb(236, 239, 244),
                rgb(154, 163, 181),
                rgb(67, 76, 94),
                rgb(136, 192, 208),
                rgb(136, 192, 208),
            ),
            (Look::Nord, false) => make(
                rgb(236, 239, 244),
                rgb(229, 233, 240),
                rgb(46, 52, 64),
                rgb(76, 86, 106),
                rgb(216, 222, 233),
                rgb(94, 129, 172),
                rgb(94, 129, 172),
            ),
            (Look::Catppuccin, true) => make(
                rgb(30, 30, 46),
                rgb(49, 50, 68),
                rgb(205, 214, 244),
                rgb(147, 153, 178),
                rgb(69, 71, 90),
                rgb(203, 166, 247),
                rgb(137, 180, 250),
            ),
            (Look::Catppuccin, false) => make(
                rgb(239, 241, 245),
                rgb(230, 233, 239),
                rgb(76, 79, 105),
                rgb(108, 111, 133),
                rgb(204, 208, 218),
                rgb(136, 57, 239),
                rgb(30, 102, 245),
            ),
            (Look::Gruvbox, true) => make(
                rgb(40, 40, 40),
                rgb(60, 56, 54),
                rgb(235, 219, 178),
                rgb(168, 153, 132),
                rgb(80, 73, 69),
                rgb(250, 189, 47),
                rgb(131, 165, 152),
            ),
            (Look::Gruvbox, false) => make(
                rgb(251, 241, 199),
                rgb(242, 229, 188),
                rgb(60, 56, 54),
                rgb(124, 111, 100),
                rgb(213, 196, 161),
                rgb(181, 118, 20),
                rgb(7, 102, 120),
            ),
            (Look::TokyoNight, true) => make(
                rgb(26, 27, 38),
                rgb(36, 40, 59),
                rgb(192, 202, 245),
                rgb(120, 124, 153),
                rgb(47, 51, 77),
                rgb(122, 162, 247),
                rgb(125, 207, 255),
            ),
            (Look::TokyoNight, false) => make(
                rgb(225, 226, 231),
                rgb(208, 213, 227),
                rgb(55, 96, 191),
                rgb(97, 114, 176),
                rgb(196, 200, 218),
                rgb(46, 125, 233),
                rgb(0, 113, 151),
            ),
            (Look::RosePine, true) => make(
                rgb(25, 23, 36),
                rgb(38, 35, 58),
                rgb(224, 222, 244),
                rgb(144, 140, 170),
                rgb(64, 61, 82),
                rgb(235, 188, 186),
                rgb(156, 207, 216),
            ),
            (Look::RosePine, false) => make(
                rgb(250, 244, 237),
                rgb(255, 250, 243),
                rgb(87, 82, 121),
                rgb(121, 117, 147),
                rgb(223, 218, 217),
                rgb(215, 130, 126),
                rgb(40, 105, 131),
            ),
            (Look::Everforest, true) => make(
                rgb(45, 53, 59),
                rgb(52, 63, 68),
                rgb(211, 198, 170),
                rgb(157, 169, 160),
                rgb(71, 82, 88),
                rgb(167, 192, 128),
                rgb(127, 187, 179),
            ),
            (Look::Everforest, false) => make(
                rgb(253, 246, 227),
                rgb(244, 240, 217),
                rgb(92, 106, 114),
                rgb(130, 145, 129),
                rgb(230, 226, 204),
                rgb(141, 161, 1),
                rgb(53, 167, 124),
            ),
            (Look::Solarized, true) => make(
                rgb(0, 43, 54),
                rgb(7, 54, 66),
                rgb(238, 232, 213),
                rgb(147, 161, 161),
                rgb(10, 66, 80),
                rgb(38, 139, 210),
                rgb(42, 161, 152),
            ),
            (Look::Solarized, false) => make(
                rgb(253, 246, 227),
                rgb(238, 232, 213),
                rgb(88, 110, 117),
                rgb(101, 123, 131),
                rgb(228, 221, 200),
                rgb(38, 139, 210),
                rgb(38, 139, 210),
            ),
            (Look::Github, true) => make(
                rgb(13, 17, 23),
                rgb(22, 27, 34),
                rgb(230, 237, 243),
                rgb(145, 152, 161),
                rgb(48, 54, 61),
                rgb(68, 147, 248),
                rgb(68, 147, 248),
            ),
            (Look::Github, false) => make(
                rgb(255, 255, 255),
                rgb(246, 248, 250),
                rgb(31, 35, 40),
                rgb(89, 99, 110),
                rgb(208, 215, 222),
                rgb(9, 105, 218),
                rgb(9, 105, 218),
            ),
        }
    }
    /// `color` laid over the background at `amount` (0 to 1), as an opaque color: the light tints of the design.
    pub fn tint(&self, color: Color32, amount: f32) -> Color32 {
        mix(self.bg, color, amount)
    }
}

/// `b` laid over `a` at `amount`.
pub fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * amount).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// The theme of the window being drawn.
pub fn theme(ui: &egui::Ui) -> Theme {
    Theme::of(ui.visuals().dark_mode)
}

/// How full a glyph's edges are drawn, in dark and in light: coverage raised to this.
const TEXT_GAMMA: (f32, f32) = (0.4, 0.8);

/// One radius for every box (buttons, fields, cards, menus), from the Corners setting.
fn visuals(dark: bool, radius: u8) -> egui::Visuals {
    let t = Theme::of(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let corner = CornerRadius::same(radius);
    v.panel_fill = t.bg;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0, t.line);
    v.window_corner_radius = corner;
    v.menu_corner_radius = corner;
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 40 }) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if dark { 100 } else { 30 }) };
    v.faint_bg_color = t.card;
    v.extreme_bg_color = t.tint(t.fg, 0.06);
    v.text_edit_bg_color = Some(t.card);
    v.code_bg_color = t.tint(t.fg, 0.08);
    v.hyperlink_color = t.link;
    v.error_fg_color = t.red;
    v.warn_fg_color = t.yellow;
    v.weak_text_color = Some(t.dim);
    // What is chosen (a conversation, a menu's current choice): a quiet tint, the text stays as it is (M2).
    v.selection.bg_fill = t.tint(t.accent, 0.22);
    v.selection.stroke = Stroke::new(1.0, t.fg);
    // The text cursor in the theme's accent, not egui's own blue.
    v.text_cursor.stroke = Stroke::new(2.0, t.accent);
    // Thin text came out greyer than titles of the same colour: a glyph's edges are drawn a little fuller (egui's own
    // curves are about 0.5 in dark and 1.0 in light).
    v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::Gamma(if dark { TEXT_GAMMA.0 } else { TEXT_GAMMA.1 });
    // What answers a click says so to the pointer (cursor.rs keeps Windows' habit: the arrow).
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.collapsing_header_frame = false;
    v.indent_has_left_vline = false;
    v.striped = false;
    v.button_frame = true;

    // Separators use the non-interactive stroke: a hairline. Controls have no border, only a tint (B1).
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.bg;
    w.noninteractive.weak_bg_fill = t.bg;
    w.noninteractive.bg_stroke = Stroke::new(1.0, t.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, t.fg);
    let (tint, rest) = t.button.unwrap_or((t.fg, 0.0));
    let states = [
        (&mut w.inactive, rest, 0.08),
        (&mut w.hovered, rest + 0.10, 0.12),
        (&mut w.active, rest + 0.16, 0.16),
        (&mut w.open, rest + 0.10, 0.12),
    ];
    for (state, button, neutral) in states {
        state.weak_bg_fill = t.tint(tint, button);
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

/// The family for semibold text (titles, Markdown's **strong**); it always exists, falling back to the regular fonts.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// The interface fonts Pier offers: name, file, its semibold's file (in Windows' Fonts folder).
const UI_FONTS: [(&str, &str, &str); 6] = [
    ("Segoe UI", "segoeui.ttf", "seguisb.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
    ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"),
    ("Tahoma", "tahoma.ttf", "tahomabd.ttf"),
    ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"),
];
/// The code fonts Pier offers: name, file.
const CODE_FONTS: [(&str, &str); 5] = [
    ("Cascadia Mono", "CascadiaMono.ttf"),
    ("Cascadia Code", "CascadiaCode.ttf"),
    ("Consolas", "consola.ttf"),
    ("Lucida Console", "lucon.ttf"),
    ("Courier New", "cour.ttf"),
];

fn fonts_folder() -> std::path::PathBuf {
    std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts")
}

/// The fonts of each list this PC has (interface, code); looked up once.
pub fn installed_fonts() -> &'static (Vec<&'static str>, Vec<&'static str>) {
    static FOUND: std::sync::OnceLock<(Vec<&str>, Vec<&str>)> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let has = |file: &str| fonts_folder().join(file).is_file();
        (UI_FONTS.iter().filter(|f| has(f.1)).map(|f| f.0).collect(), CODE_FONTS.iter().filter(|f| has(f.1)).map(|f| f.0).collect())
    })
}

/// The interface and code fonts the settings name, when Windows has them (Segoe UI and Cascadia Mono otherwise);
/// egui's fonts stay as fallbacks.
pub fn fonts(s: &Settings) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = fonts_folder();
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(bold(), proportional);
    let ui = UI_FONTS.iter().find(|f| f.0 == s.ui_font).unwrap_or(&UI_FONTS[0]);
    let code = CODE_FONTS.iter().find(|f| f.0 == s.code_font).unwrap_or(&CODE_FONTS[0]);
    for (name, file, family) in [
        ("ui", ui.1, FontFamily::Proportional),
        ("ui", ui.1, bold()),
        ("ui-semibold", ui.2, bold()),
        ("code", code.1, FontFamily::Monospace),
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
    egui_extras::install_image_loaders(ctx);
    ctx.set_fonts(fonts(settings));
    apply_settings(ctx, settings);
    ctx.all_styles_mut(|s| {
        use egui::FontId;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(20.0, bold())),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.window_margin = egui::Margin::same(16);
        s.spacing.menu_margin = egui::Margin::same(4);
        s.spacing.menu_spacing = 2.0;
        // Help comes a little sooner than egui's default; from one icon to the next it is already immediate.
        s.interaction.tooltip_delay = 0.3;
    });
}

/// A place for the backdrop on the window's background layer, taken first so that it lies under every panel;
/// `paint_background` fills it once the panels are laid out.
pub fn backdrop(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.ctx().layer_painter(egui::LayerId::background()).add(egui::Shape::Noop)
}

/// The window's backdrop: the background colour, and the gradient (pier-interface's) over `lit`, the whole window or
/// only the conversation when it does not go around, dithered if asked.
/// `see_through`: the window was made see-through when it opened, so the material shows under what is not opaque.
pub fn paint_background(ui: &egui::Ui, at: egui::layers::ShapeIdx, s: &Settings, lit: egui::Rect, see_through: bool) {
    let t = theme(ui);
    let window = ui.ctx().content_rect();
    // Over a material, the background and its gradient keep the Opacity setting's share; the cards stay opaque.
    let keep = if see_through && s.material.see_through() { f32::from(s.opacity.clamp(20, 100)) / 100.0 } else { 1.0 };
    // A new gradient comes in over the one it replaces.
    let old = GRADIENT_FROM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|(old, start)| Some((old.clone(), progress(*start, GRADIENT_FADE)?)));
    let mut shapes = vec![egui::Shape::rect_filled(window, 0, t.bg.gamma_multiply(keep))];
    let layers = match &old {
        Some((old, k)) => vec![(old, keep * (1.0 - k)), (s, keep * k)],
        None => vec![(s, keep)],
    };
    for (s, share) in layers {
        if s.dithering.visible() && s.gradient != Gradient::Off {
            shapes.push(dotted(ui.ctx(), &t, s, lit, share));
            continue;
        }
        let mut gradient = gradient_mesh(&t, s, lit, 48, 0.0);
        for v in &mut gradient.vertices {
            v.color = v.color.gamma_multiply(share);
        }
        if s.dithering == Dithering::Smooth && s.gradient != Gradient::Off {
            dither(ui.ctx(), &mut gradient, &t);
        }
        shapes.push(gradient.into());
    }
    ui.ctx().layer_painter(egui::LayerId::background()).set(at, egui::Shape::Vec(shapes));
}

/// The gradient's two colours: the theme's (its accent and its links' colour), or the two of the settings.
fn gradient_colors(t: &Theme, s: &Settings) -> (Color32, Color32) {
    let theirs = if t.link == t.accent { (t.accent, t.fg) } else { (t.accent, t.link) };
    s.gradient_colors.map_or(theirs, |[a, b]| (Color32::from_rgb(a[0], a[1], a[2]), Color32::from_rgb(b[0], b[1], b[2])))
}

/// `style`'s light at `(u, v)` (0 to 1 across and down the window): how much (0 to 1), and which of its two colours
/// (0: the first, 1: the second).
fn gradient_light(style: Gradient, u: f32, v: f32) -> (f32, f32) {
    let blob = |x: f32, y: f32, rx: f32, ry: f32| (-(((u - x) / rx).powi(2) + ((v - y) / ry).powi(2))).exp();
    let band = |d: f32, width: f32| (-(d / width).powi(2)).exp();
    match style {
        Gradient::Off => (0.0, 0.0),
        // Light at the top right and, a little less, at the bottom left; the other corners dark.
        Gradient::Aurora => (u * (1.0 - v) + 0.85 * (1.0 - u) * v, v),
        Gradient::Mesh => {
            let (a, b, c) = (blob(0.15, 0.2, 0.4, 0.45), blob(0.85, 0.3, 0.35, 0.4), blob(0.45, 0.95, 0.45, 0.35));
            ((a + b + c).min(1.0), (b + 0.5 * c) / (a + b + c + 1e-3))
        }
        Gradient::Linear => (1.0 - (u + v) / 2.0, u),
        Gradient::Glow => (blob(0.5, -0.05, 0.35, 0.3), u),
        Gradient::Dusk => (band(1.0 - v, 0.35), u),
        Gradient::Horizon => (band(u, 0.2).max(band(1.0 - u, 0.2)), v),
        Gradient::Halo => (blob(0.5, 0.42, 0.22, 0.16), u),
        Gradient::Corners => {
            let corner = |x, y| blob(x, y, 0.3, 0.35);
            (corner(0.0, 0.0).max(corner(1.0, 0.0)).max(corner(0.0, 1.0)).max(corner(1.0, 1.0)), u)
        }
        Gradient::Dawn => (band(v, 0.4) * (0.6 + 0.4 * band(u - 0.5, 0.45)), u),
        Gradient::Prism => ((band(u - v, 0.22) + 0.6 * band(u - v - 0.55, 0.12) + 0.6 * band(u - v + 0.55, 0.12)).min(1.0), v),
        Gradient::Tide => {
            let wave = 0.86 + 0.05 * (u * std::f32::consts::TAU * 1.2).sin();
            ((band(v - wave, 0.08) + 0.35 * band(1.0 - v, 0.12)).min(1.0), u)
        }
    }
}

/// The gradient over `rect` as a mesh of `n` × `n` cells, at least as strong as `least` (the gallery's small tiles
/// must show their style however faint the window's is).
pub fn gradient_mesh(t: &Theme, s: &Settings, rect: egui::Rect, n: usize, least: f32) -> egui::Mesh {
    let (first, second) = gradient_colors(t, s);
    let strength = gradient_strength(t, s).max(least);
    let mut mesh = egui::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let (amount, which) = gradient_light(s.gradient, u, v);
            let color = mix(t.bg, mix(first, second, which), (amount * strength).min(1.0));
            mesh.colored_vertex(rect.lerp_inside(egui::vec2(u, v)), color);
        }
    }
    let at = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    for j in 0..n {
        for i in 0..n {
            mesh.add_triangle(at(i, j), at(i + 1, j), at(i + 1, j + 1));
            mesh.add_triangle(at(i, j), at(i + 1, j + 1), at(i, j + 1));
        }
    }
    mesh
}

/// How much of its colours the gradient lays over the background at its lightest: the Intensity setting. A dark
/// background takes light; a light one would turn grey with as much, so it takes a quarter.
fn gradient_strength(t: &Theme, s: &Settings) -> f32 {
    let dark = u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b()) <= 3 * 128;
    f32::from(s.gradient_intensity) / 100.0 * if dark { 1.0 } else { 0.25 }
}

/// The gradient over `rect` dithered as a pattern (Pixels, Halftone, Grain): each pixel or dot either the background
/// or an ink of the gradient's colour, as many lit as its light. Drawn once into a texture, one texel per pattern
/// pixel shown sharp, and again only when the window's size, the theme or the settings change.
fn dotted(ctx: &egui::Context, t: &Theme, s: &Settings, rect: egui::Rect, share: f32) -> egui::Shape {
    let ppp = ctx.pixels_per_point();
    // On the screen's pixels, so each pattern pixel is whole.
    let (left, top) = ((rect.left() * ppp).round(), (rect.top() * ppp).round());
    let (w, h) = (((rect.right() * ppp).round() - left).max(1.0) as usize, ((rect.bottom() * ppp).round() - top).max(1.0) as usize);
    let size = usize::from(s.dither_size.clamp(1, 8));
    let texel = if s.dithering == Dithering::Halftone { 1 } else { size };
    let (cols, rows) = (w.div_ceil(texel), h.div_ceil(texel));
    let (first, second) = gradient_colors(t, s);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (s.dithering as u8, s.gradient as u8, size, w, h, t.bg, first, second, s.gradient_intensity).hash(&mut hasher);
        hasher.finish()
    };
    // The last two drawn: a gradient and the one replacing it.
    let id = egui::Id::NULL.with("pier_dotted");
    let kept = ctx.data_mut(|d| d.get_temp::<Vec<(u64, egui::TextureHandle)>>(id)).unwrap_or_default();
    let texture = match kept.iter().find(|(k, _)| *k == key) {
        Some((_, texture)) => texture.clone(),
        None => {
            let image = dots(t, s, (w, h), texel, size);
            let texture = ctx.load_texture("dotted gradient", image, egui::TextureOptions::NEAREST);
            let mut kept = kept;
            kept.insert(0, (key, texture.clone()));
            kept.truncate(2);
            ctx.data_mut(|d| d.insert_temp(id, kept));
            texture
        }
    };
    let shown = egui::Rect::from_min_size(egui::pos2(left, top) / ppp, egui::vec2(w as f32, h as f32) / ppp);
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(w as f32 / (cols * texel) as f32, h as f32 / (rows * texel) as f32));
    egui::Shape::image(texture.id(), shown, uv, Color32::WHITE.gamma_multiply(share))
}

/// The pattern's pixels for a gradient `w` × `h` screen pixels, one per `texel` square; `size`: the pattern's pixel.
fn dots(t: &Theme, s: &Settings, (w, h): (usize, usize), texel: usize, size: usize) -> egui::ColorImage {
    let (first, second) = gradient_colors(t, s);
    let strength = gradient_strength(t, s);
    // The ink is stronger than the gradient (so it shows), and lit as much less often (so it is as bright overall);
    // never so strong that text over it is hard to read.
    let ink_share = (1.5 * strength).clamp(0.25, 0.45);
    let ink = |which: f32| mix(t.bg, mix(first, second, which), ink_share);
    let light = |x: f32, y: f32| {
        let (amount, which) = gradient_light(s.gradient, x / w as f32, y / h as f32);
        ((amount * strength).min(1.0) / ink_share, which)
    };
    let (cols, rows) = (w.div_ceil(texel), h.div_ceil(texel));
    let mut pixels = vec![Color32::TRANSPARENT; cols * rows];
    match s.dithering {
        Dithering::Halftone => {
            // Dots on a grid turned 45°, `period` apart, each as large as the light at its centre.
            let period = 4.0 * size as f32;
            let half = std::f32::consts::FRAC_1_SQRT_2;
            for y in 0..rows {
                for x in 0..cols {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let (a, b) = ((px - py) * half, (px + py) * half);
                    let (ca, cb) = (((a / period).floor() + 0.5) * period, ((b / period).floor() + 0.5) * period);
                    let (density, which) = light((ca + cb) * half, (cb - ca) * half);
                    let d2 = ((a - ca).powi(2) + (b - cb).powi(2)) / (period * period);
                    if density > std::f32::consts::PI * d2 {
                        pixels[y * cols + x] = ink(which);
                    }
                }
            }
        }
        _ => {
            for y in 0..rows {
                for x in 0..cols {
                    let (density, which) = light((x as f32 + 0.5) * texel as f32, (y as f32 + 0.5) * texel as f32);
                    let threshold = if s.dithering == Dithering::Pixels { bayer(x, y) } else { grain(x, y) };
                    if density > threshold {
                        pixels[y * cols + x] = ink(which);
                    }
                }
            }
        }
    }
    egui::ColorImage::new([cols, rows], pixels)
}

/// The ordered dither's threshold at a pixel (Bayer, 8 × 8), 0 to 1: each of 64 levels once in every 8 × 8 square.
fn bayer(x: usize, y: usize) -> f32 {
    let (x, y) = (x & 7, y & 7);
    let crossed = x ^ y;
    let mut rank = 0;
    for bit in 0..3 {
        rank |= ((crossed >> bit) & 1) << (5 - 2 * bit) | ((y >> bit) & 1) << (4 - 2 * bit);
    }
    (rank as f32 + 0.5) / 64.0
}

/// White noise at a pixel, 0 to 1: a hash, so the sand has no pattern at all.
fn grain(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65_536.0
}

/// Draws `mesh` (the gradient) through a tile of noise, one texel per screen pixel, so the rounding to 8 bits falls
/// either way from pixel to pixel and the gradient shows no bands. Each texel is white with an alpha just under one:
/// premultiplied, the blend gives the gradient's colour plus that small share of the background painted under it, a
/// noise added before the rounding and as large wherever the gradient is light or dark. It is worth about a colour
/// level and a half: a larger share of a dark background, a smaller of a light one.
fn dither(ctx: &egui::Context, mesh: &mut egui::Mesh, t: &Theme) {
    const SIZE: usize = 64;
    let level = (u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b())) as f32 / 3.0;
    let depth = dither_depth(level);
    let id = egui::Id::NULL.with(("dither", depth));
    let texture = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let pixels = (0..SIZE * SIZE)
            .map(|i| {
                let alpha = 255 - (noise(i % SIZE, i / SIZE) * f32::from(depth)).round() as u8;
                Color32::from_rgba_premultiplied(255, 255, 255, alpha)
            })
            .collect();
        let image = egui::ColorImage::new([SIZE, SIZE], pixels);
        let texture = ctx.load_texture("dither", image, egui::TextureOptions::NEAREST_REPEAT);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let texels = ctx.pixels_per_point() / SIZE as f32;
    mesh.texture_id = texture.id();
    for v in &mut mesh.vertices {
        v.uv = (v.pos.to_vec2() * texels).to_pos2();
    }
}

/// How far under opaque the dither's texels go, in 255ths, over a background of `level` (0 to 255): a colour level
/// and a half of it, at least one.
fn dither_depth(level: f32) -> u8 {
    (1.5 * 255.0 / level.max(8.0)).round().clamp(1.0, 24.0) as u8
}

/// Interleaved gradient noise (Jimenez, 2014) at a texel, 0 to 1: no pattern the eye picks up, unlike a Bayer matrix.
fn noise(x: usize, y: usize) -> f32 {
    (52.982_918_f32 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract()
}

/// A hairline down the right of `rect` (a column: the rail, the settings menu).
pub fn hairline_right(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, theme(ui).line));
}

/// A panel's frame: nothing drawn, the gradient shows through.
pub fn clear(margin: impl Into<egui::Margin>) -> egui::Frame {
    egui::Frame::NONE.inner_margin(margin)
}

/// A card: the composer, a settings group, a section of the right column.
pub fn card(ui: &egui::Ui) -> egui::Frame {
    let t = theme(ui);
    let stroke = if t.borders { Stroke::new(1.0, t.line) } else { Stroke::NONE };
    egui::Frame::new().fill(t.card).stroke(stroke).corner_radius(radius(ui)).inner_margin(16)
}

/// The Corners setting's radius.
pub fn radius(ui: &egui::Ui) -> u8 {
    ui.visuals().widgets.noninteractive.corner_radius.nw
}

/// The main button of a place: Start, Allow.
pub fn primary(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let t = theme(ui);
    egui::Button::new(RichText::new(text).color(t.primary_fg)).fill(t.primary)
}

/// A title in semibold.
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold())
}

/// An icon, sized; tint it with `.tint(color)`.
pub fn image(icon: icons::Icon, size: f32) -> egui::Image<'static> {
    egui::Image::from_bytes(icon.0, icon.1).fit_to_exact_size(egui::vec2(size, size))
}

/// Paints an icon centered in `rect`.
pub fn paint_icon(ui: &egui::Ui, icon: icons::Icon, rect: egui::Rect, size: f32, color: Color32) {
    image(icon, size).tint(color).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(size, size)));
}

/// A square icon button (28 px, a 16 px icon), quiet until hovered; `on` keeps it lit (a chosen view).
pub fn icon_button(ui: &mut egui::Ui, icon: icons::Icon, hint: &str, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    if ui.is_rect_visible(rect) {
        let t = theme(ui);
        let lit = hover_fade(ui, &response, enabled && response.hovered());
        if lit > 0.0 {
            ui.painter().rect_filled(rect, radius(ui), t.tint(t.fg, 0.08).gamma_multiply(lit));
        }
        let color = if !enabled {
            t.tint(t.dim, 0.5)
        } else if on {
            t.fg
        } else {
            mix(t.dim, t.fg, lit)
        };
        paint_icon(ui, icon, rect, 16.0, color);
    }
    response.tip(hint)
}

/// How lit a control is under the pointer, 0 to 1: a hover's tint comes in over 80 ms instead of at once.
pub fn hover_fade(ui: &egui::Ui, response: &egui::Response, on: bool) -> f32 {
    super::motion::toggle(ui.ctx(), response.id.with("pier_hover"), on, 0.08, super::motion::ease_out)
}

/// A count drawn on an icon's corner (the waiting approvals on the rail).
pub fn badge(ui: &egui::Ui, rect: egui::Rect, count: usize) {
    if count == 0 {
        return;
    }
    let t = theme(ui);
    let text = if count > 9 { "9+".to_owned() } else { count.to_string() };
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::new(10.0, bold()), t.bg);
    let size = egui::vec2((galley.size().x + 6.0).max(14.0), 14.0);
    let spot = egui::Rect::from_min_size(egui::pos2(rect.right() - size.x + 2.0, rect.top() + 1.0), size);
    ui.painter().rect_filled(spot, 2, t.fg);
    ui.painter().galley(spot.center() - galley.size() / 2.0, galley, t.bg);
}

/// A project's mark: a small colored square with its first letter, the color picked from its name.
pub fn mark(ui: &mut egui::Ui, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    paint_project_mark(ui.painter(), rect, name, radius(ui).min(3));
    response
}

/// A project's mark painted in `rect` (16 px), with corners of `corner`.
pub fn paint_project_mark(painter: &egui::Painter, rect: egui::Rect, name: &str, corner: u8) {
    const COLORS: [(u8, u8, u8); 6] = [(124, 92, 255), (64, 140, 230), (40, 160, 120), (220, 130, 50), (210, 80, 120), (120, 120, 140)];
    let hash = name.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)));
    let (r, g, b) = COLORS[hash % COLORS.len()];
    painter.rect_filled(rect, corner, Color32::from_rgb(r, g, b));
    let letter = name.trim_start_matches(['~', '/', '\\', '.']).chars().next().unwrap_or('?').to_uppercase().to_string();
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::new(10.0, bold()), Color32::WHITE);
}

/// Quiet controls for a row of small pickers (the composer's model, thinking, mode): text only until hovered.
pub fn quiet(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke.color = v.weak_text_color();
    ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
}

/// A picker's label with its chevron: what menus and dropdowns show.
pub fn picked(text: impl Into<egui::WidgetText>, ui: &egui::Ui) -> (egui::WidgetText, egui::Image<'static>) {
    (text.into(), image(icons::CARET_DOWN, 10.0).tint(theme(ui).dim))
}

/// A dropdown (L1): a tinted box with the current choice and a chevron; its menu (`menu::choose`) checks the current
/// one, and has a filter when the list is long.
pub fn dropdown<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> egui::Response {
    dropdown_described(ui, value, options, &[])
}

/// A dropdown whose options each say what they do, in a line under them (same order as `options`).
pub fn dropdown_described<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    details: &[&str],
) -> egui::Response {
    let current = options.iter().find(|(v, _)| v == value).map_or("", |(_, l)| *l);
    let t = theme(ui);
    // The button takes the next id: its menu's is known before it is drawn, so the chevron turns as the menu opens.
    let id = ui.next_auto_id();
    let chevron = turned_chevron(ui, id, 14.0).tint(t.dim);
    let button = egui::Button::new((current, egui::Atom::grow(), chevron)).min_size(egui::vec2(184.0, 32.0)).fill(t.tint(t.accent, 0.10));
    super::menu::choose(ui, button, value, options, details)
}

/// The chevron of the button with id `id`: it turns over (160 ms) while that button's menu is open.
pub fn turned_chevron(ui: &egui::Ui, id: egui::Id, size: f32) -> egui::Image<'static> {
    let open = egui::Popup::is_id_open(ui.ctx(), id.with("popup"));
    let turn = super::motion::toggle(ui.ctx(), id.with("pier_chevron"), open, 0.16, super::motion::ease_out);
    let chevron = image(icons::CHEVRON_DOWN, size);
    if turn > 0.0 { chevron.rotate(turn * std::f32::consts::PI, egui::Vec2::splat(0.5)) } else { chevron }
}

/// A slider as pier-interface's: a thin line, the part up to the value lit, a round knob; arrows move it by one.
/// The knob grows under the pointer and more while held, with a halo; its value shows over it while it is dragged.
pub fn slider(ui: &mut egui::Ui, value: &mut u8, range: std::ops::RangeInclusive<u8>, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(184.0, 28.0), egui::Sense::click_and_drag());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    let track = rect.shrink2(egui::vec2(8.0, 0.0));
    let before = *value;
    if let Some(pointer) = response.interact_pointer_pos() {
        let at = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *value = (low + at * (high - low)).round() as u8;
    }
    if response.has_focus() {
        let step = ui.input(|i| i32::from(i.key_pressed(egui::Key::ArrowRight)) - i32::from(i.key_pressed(egui::Key::ArrowLeft)));
        *value = (i32::from(*value) + step).clamp(i32::from(*range.start()), i32::from(*range.end())) as u8;
    }
    if *value != before {
        response.mark_changed();
    }
    let shown = f64::from(*value);
    response.widget_info(|| egui::WidgetInfo::slider(true, shown, name));
    let t = theme(ui);
    let ctx = ui.ctx().clone();
    let held = response.dragged() || response.is_pointer_button_down_on();
    // Under the hand the knob follows it; a click or an arrow moves it there in 100 ms. Measured from the track, so a
    // scrolled page does not drag it behind.
    let along = (f32::from(*value) - low) / (high - low) * track.width();
    let along = if held { along } else { super::motion::glide(&ctx, response.id.with("pier_knob_x"), along, 0.1) };
    if held {
        super::motion::glide(&ctx, response.id.with("pier_knob_x"), along, 0.0);
    }
    let x = track.left() + along;
    let y = rect.center().y;
    let painter = ui.painter();
    painter.line_segment([egui::pos2(track.left(), y), egui::pos2(track.right(), y)], Stroke::new(2.0, t.tint(t.fg, 0.18)));
    painter.line_segment([egui::pos2(track.left(), y), egui::pos2(x, y)], Stroke::new(2.0, t.tint(t.fg, 0.55)));
    let size = if held {
        9.0
    } else if response.hovered() || response.has_focus() {
        8.0
    } else {
        7.0
    };
    let knob = super::motion::glide(&ctx, response.id.with("pier_knob"), size, 0.1);
    let halo = super::motion::toggle(&ctx, response.id.with("pier_halo"), held, 0.1, super::motion::ease_out);
    if halo > 0.0 {
        painter.circle_filled(egui::pos2(x, y), knob + 5.0 * halo, t.accent.gamma_multiply(0.25 * halo));
    }
    painter.circle_filled(egui::pos2(x, y), knob, t.fg);
    // The value over the knob while it is dragged, on top of everything (it reaches over the row above).
    let shown = super::motion::toggle(&ctx, response.id.with("pier_value"), held, 0.12, super::motion::ease_out);
    if shown > 0.0 {
        let mut painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, response.id.with("pier_value")));
        painter.multiply_opacity(shown);
        let galley = painter.layout_no_wrap(value.to_string(), egui::FontId::proportional(11.0), t.fg);
        let size = egui::vec2(galley.size().x + 12.0, 18.0);
        let bottom = y - 13.0 + 4.0 * (1.0 - shown);
        let bubble = egui::Rect::from_min_size(egui::pos2(x - size.x / 2.0, bottom - size.y), size);
        let fill = mix(mix(t.card, t.fg, 0.05), t.accent, 0.14);
        painter.rect_filled(bubble, radius(ui).min(4), fill);
        painter.galley(bubble.center() - galley.size() / 2.0, galley, t.fg);
    }
    response
}

/// A search field (R1): a tint with a magnifier, and `/` drawn as its key when `key` is true.
pub fn search(ui: &mut egui::Ui, text: &mut String, hint: &str, id: egui::Id, key: bool) -> egui::Response {
    let t = theme(ui);
    let width = ui.available_width();
    let frame = egui::Frame::new().fill(t.tint(t.accent, 0.08)).corner_radius(radius(ui)).inner_margin(egui::Margin::symmetric(8, 2));
    frame
        .show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(image(icons::SEARCH, 14.0).tint(t.dim));
                let room = ui.available_width() - if key { 22.0 } else { 0.0 };
                let edit = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .hint_text(hint)
                        .frame(egui::Frame::NONE)
                        .desired_width(room)
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin::symmetric(0, 5)),
                );
                if key {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_stroke(rect, 3, Stroke::new(1.0, t.tint(t.fg, 0.25)), egui::StrokeKind::Inside);
                    // Drawn, not typed: a glyph sits on its font's baseline, off the box's centre.
                    let c = rect.center();
                    ui.painter().line_segment([c + egui::vec2(2.0, -4.0), c + egui::vec2(-2.0, 4.0)], Stroke::new(1.2, t.dim));
                }
                edit
            })
            .inner
        })
        .inner
}

/// pier-interface's segmented choice (Square / Slight / Round): the options side by side on a light tint, the chosen
/// one on a stronger one.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> egui::Response {
    let t = theme(ui);
    // The tint goes behind once the options' size is known; a Frame here would stretch to the whole row.
    let behind = ui.painter().add(egui::Shape::Noop);
    // The chosen option sits INSET in from every side of the tint, its corners concentric with the tint's.
    const INSET: f32 = 3.0;
    let outer = radius(ui);
    let inner = super::menu::inner_radius(outer, INSET as u8);
    // The chosen one's tint, painted once the options are placed: it slides to a new choice instead of jumping.
    let pill = ui.painter().add(egui::Shape::Noop);
    let id = ui.next_auto_id().with("pier_segmented");
    let ctx = ui.ctx().clone();
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding = egui::vec2(12.0, 4.0);
        let w = &mut ui.visuals_mut().widgets;
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            state.corner_radius = CornerRadius::same(inner);
        }
        // With the spacing that follows it, INSET from the edge to the first option (and from the last).
        let edge = INSET - ui.spacing().item_spacing.x;
        ui.add_space(edge);
        let mut order: Vec<_> = options.iter().collect();
        // A right-to-left row (a setting's control) lays out the last first.
        if ui.layout().prefer_right_to_left() {
            order.reverse();
        }
        let mut span = egui::Rect::NOTHING;
        let mut chosen = None;
        for (i, &&(v, label)) in order.iter().enumerate() {
            let on = *value == v;
            // The text brightens as its option is chosen, as the tint arrives.
            let lit = super::motion::toggle(&ctx, id.with(i), on, 0.2, super::motion::ease_out);
            let text = RichText::new(label).color(mix(t.dim, t.fg, lit));
            let r = ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).min_size(egui::vec2(0.0, 26.0)));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
            span = span.union(r.rect);
            if on {
                chosen = Some(r.rect);
            }
            if r.clicked() {
                *value = v;
            }
        }
        ui.add_space(edge);
        (span, chosen)
    });
    let (span, chosen) = row.inner;
    // The tint from the options themselves, INSET out on every side: the same room above, below and at the ends.
    ui.painter().set(behind, egui::Shape::rect_filled(span.expand(INSET), outer, t.tint(t.accent, 0.08)));
    if let Some(on) = chosen {
        // Measured from the row's start, so scrolling the page does not make it trail.
        let left = super::motion::glide(&ctx, id.with("left"), on.left() - span.left(), 0.2);
        let right = super::motion::glide(&ctx, id.with("right"), on.right() - span.left(), 0.2);
        let rect = egui::Rect::from_x_y_ranges(span.left() + left..=span.left() + right, on.y_range());
        // As strong as a main button: a light tint was lost on some themes' fields.
        ui.painter().set(pill, egui::Shape::rect_filled(rect, inner, t.primary));
    }
    row.response
}

/// A yes / no switch (S5): an outlined track with a knob; on, the outline and knob take the accent and the track its
/// tint. `name` is what screen readers say.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let value = *on;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), value, name));
    if ui.is_rect_visible(rect) {
        let t = theme(ui);
        let ctx = ui.ctx();
        // The knob slides over 180 ms and a little past, back; the colours change over the same time.
        let how_on = super::motion::toggle(ctx, response.id, value, 0.18, super::motion::spring);
        let tint = super::motion::toggle(ctx, response.id.with("pier_tint"), value, 0.18, super::motion::ease_out);
        let hover = 0.1 * hover_fade(ui, &response, response.hovered());
        let edge = mix(t.tint(t.fg, 0.35 + hover), t.accent, tint);
        let fill = t.tint(t.accent, 0.20 + hover).gamma_multiply(tint);
        let r = (f32::from(radius(ui)) * 1.25).min(10.0);
        ui.painter().rect(rect, r, fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        let knob = egui::Rect::from_center_size(
            egui::pos2(egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), how_on), rect.center().y),
            egui::vec2(12.0, 12.0),
        );
        let knob_color = mix(t.tint(t.fg, 0.5), t.accent, tint);
        ui.painter().rect_filled(knob, (r - 4.0).max(0.0), knob_color);
    }
    response
}

/// A hairline across the available width.
pub fn hairline(ui: &mut egui::Ui) {
    let t = theme(ui);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, t.line));
}

/// A hairline along the bottom of `rect` (a bar at the top: the head, the tabs).
pub fn hairline_under(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme(ui).line));
}

/// What the settings change in the look; cheap, called again on each change.
pub fn apply_settings(ctx: &egui::Context, s: &Settings) {
    LOOK.store(s.look as u8, Ordering::Relaxed);
    let accent = s.accent.map_or(0, |[r, g, b]| 0xFF00_0000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b));
    ACCENT.store(accent, Ordering::Relaxed);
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

/// As `apply_settings`, for a change made in the settings: a new theme or accent comes in over the old one, a new
/// gradient over the last.
pub fn change_settings(ctx: &egui::Context, before: &Settings, s: &Settings) {
    let from = Theme::of(ctx.global_style().visuals.dark_mode);
    apply_settings(ctx, s);
    if super::motion::reduced() {
        return;
    }
    let to = Theme::settled(ctx.theme() == egui::Theme::Dark);
    if from != to {
        *FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Fade { from, start: std::time::Instant::now() });
    }
    if (before.gradient, before.gradient_colors) != (s.gradient, s.gradient_colors) {
        *GRADIENT_FROM.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((before.clone(), std::time::Instant::now()));
    }
}

/// Once a frame: while a theme or gradient change is under way, its next step. `true` when a theme change has just
/// ended (what was set once from the theme, the window's own background, is set again).
pub fn tick(ctx: &egui::Context, s: &Settings) -> bool {
    let fading = GRADIENT_FROM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|g| progress(g.1, GRADIENT_FADE).is_some());
    let mut fade = FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(f) = fade.as_ref() else {
        if fading {
            ctx.request_repaint();
        }
        return false;
    };
    let over = progress(f.start, THEME_FADE).is_none();
    if over {
        *fade = None;
    }
    drop(fade);
    let radius = s.corners.radius();
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true, radius));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false, radius));
    if !over || fading {
        ctx.request_repaint();
    }
    over
}

/// A state as a chip (Failed, Blocked): the word on a tint of its colour, as tall as the word.
/// `text` on one line; past `width` it fades out (over any background) instead of ending in "…". Paint it clipped to
/// nothing: the glyphs past `width` are transparent.
pub fn faded(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    if galley.size().x <= width {
        return galley;
    }
    let fade = 28.0_f32.min(width / 2.0);
    let start = width - fade;
    for placed in &mut Arc::make_mut(&mut galley).rows {
        let x0 = placed.pos.x;
        for v in &mut Arc::make_mut(&mut placed.row).visuals.mesh.vertices {
            let f = (1.0 - (x0 + v.pos.x - start) / fade).clamp(0.0, 1.0);
            v.color = v.color.gamma_multiply(f);
        }
    }
    galley
}

/// Hover help as Pier draws it, in place of egui's tooltip: beside the widget (right of the rail's icons, under or over
/// the rest, at the pointer along a wide row) with a point towards it; a shortcut at the end of the text, as in
/// "New conversation (Ctrl+T)", drawn as keys; a text on two lines as a title and a grey detail.
pub trait Tip {
    fn tip(self, text: impl AsRef<str>) -> Self;
}

impl Tip for egui::Response {
    fn tip(self, text: impl AsRef<str>) -> Self {
        show_tip(&self, text.as_ref());
        self
    }
}

/// Where the help goes relative to the widget, and how far: room for the point.
const TIP_GAP: f32 = 9.0;
const TIP_POINT: f32 = 6.0;
const TIP_WIDTH: f32 = 280.0;
/// A first line longer than this is not a title: the help is read as plain text.
const TIP_TITLE_MAX: usize = 48;

/// The help's parts: its text, an optional detail (after the first line), the keys of a shortcut it ends with.
fn tip_parts(text: &str) -> (String, Option<String>, Vec<String>) {
    let (first, rest) = match text.split_once('\n') {
        Some((a, b)) => (a, Some(b.trim().to_owned()).filter(|b| !b.is_empty())),
        None => (text, None),
    };
    let first = first.trim();
    let named = ["Enter", "Escape", "Esc", "Tab", "Space", "Backspace", "Delete", "Up", "Down", "Left", "Right", "Home", "End"];
    let keys_of = |s: &str| -> Option<Vec<String>> {
        let parts: Vec<&str> = if s.ends_with("++") { vec![s.trim_end_matches("++"), "+"] } else { s.split('+').collect() };
        let modifier = |k: &str| matches!(k, "Ctrl" | "Alt" | "Shift");
        let key = |k: &str| named.contains(&k) || k.chars().count() == 1 || (k.starts_with('F') && k[1..].parse::<u8>().is_ok());
        let ok = match parts.as_slice() {
            [one] => named.contains(one),
            [mods @ .., last] => mods.iter().all(|m| modifier(m)) && key(last),
            [] => false,
        };
        ok.then(|| parts.iter().map(|k| (*k).to_owned()).collect())
    };
    // The whole text a shortcut ("Escape"), or one in brackets at the end, before an optional full stop.
    if let Some(keys) = keys_of(first) {
        return (String::new(), rest, keys);
    }
    let trimmed = first.strip_suffix('.').unwrap_or(first);
    if let Some(open) = trimmed.rfind(" (")
        && let Some(inner) = trimmed[open + 2..].strip_suffix(')')
        && let Some(keys) = keys_of(inner)
    {
        let stop = if trimmed.len() < first.len() { "." } else { "" };
        return (format!("{}{stop}", &trimmed[..open]), rest, keys);
    }
    (first.to_owned(), rest, vec![])
}

/// The help last shown: for which widget, on which pass, since when, when last, and whether it slid in.
#[derive(Clone, Copy)]
struct TipSeen {
    id: egui::Id,
    pass: u64,
    since: f64,
    at: f64,
    slides: bool,
}

fn tip_key() -> egui::Id {
    egui::Id::NULL.with("pier_tip_seen")
}

fn show_tip(response: &egui::Response, text: &str) {
    let ctx = &response.ctx;
    // What egui's own on_hover_text does for screen readers: the help names an icon-only button.
    if ctx.has_accesskit_node(response.id) {
        ctx.accesskit_node_builder(response.id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
            if node.role() != egui::accesskit::Role::Label && node.labelled_by().is_empty() && node.label().is_none_or(str::is_empty) {
                node.set_label(text);
            }
        });
    }
    // It comes in from 4 px further out (with egui's fade); from one icon to the next it is simply there.
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let seen = ctx.data(|d| d.get_temp::<TipSeen>(tip_key()));
    let (since, slides) = match seen {
        Some(s) if s.id == response.id && s.pass + 1 >= pass => (s.since, s.slides),
        Some(s) if now - s.at < 0.5 => (now, false),
        _ => (now, true),
    };
    // Every widget with help asks on every frame: only a help that shows asks for the next frame.
    let length = super::motion::length(0.12);
    let arrived = if slides && length > 0.0 { super::motion::ease_out((now - since) as f32 / length) } else { 1.0 };
    let mut tip = egui::containers::Tooltip::for_enabled(response).gap(TIP_GAP + 4.0 * (1.0 - arrived)).width(TIP_WIDTH);
    let rect = response.rect;
    // In the rail, to the right; along a wide row, where the pointer is; elsewhere centred under (or over) it.
    let anchor = match ctx.input(|i| i.pointer.hover_pos()) {
        Some(p) if rect.width() > 160.0 => egui::Rect::from_x_y_ranges(p.x..=p.x, rect.y_range()),
        _ => rect,
    };
    const BESIDE: [egui::RectAlign; 3] = [egui::RectAlign::RIGHT, egui::RectAlign::BOTTOM, egui::RectAlign::TOP];
    const UNDER: [egui::RectAlign; 4] = [egui::RectAlign::BOTTOM, egui::RectAlign::TOP, egui::RectAlign::RIGHT, egui::RectAlign::LEFT];
    let aligns: &'static [egui::RectAlign] = if rect.right() <= 56.0 { &BESIDE } else { &UNDER };
    let dark = ctx.global_style().visuals.dark_mode;
    let t = Theme::of(dark);
    // The theme's card lit with its accent, as what is chosen is: every theme shows in it, the neutral ones too.
    let fill = mix(if dark { mix(t.card, t.fg, 0.05) } else { t.card }, t.accent, if dark { 0.14 } else { 0.08 });
    // A neutral edge: the colour is in the fill only.
    let edge = Stroke::new(1.0, if dark { mix(fill, t.fg, 0.07) } else { t.line });
    // The Corners setting's radius, as every box.
    let corner = ctx.global_style().visuals.widgets.noninteractive.corner_radius;
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(edge)
        .corner_radius(corner)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .shadow(Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 36 }) });
    tip.popup = tip.popup.anchor(anchor).align(aligns[0]).align_alternatives(aligns).frame(frame);
    let (main, detail, keys) = tip_parts(text);
    let shown = tip.show(|ui| {
        ui.set_max_width(TIP_WIDTH);
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 3.0);
        let small = TextStyle::Small.resolve(ui.style());
        let titled = detail.is_some() && main.chars().count() <= TIP_TITLE_MAX;
        ui.horizontal(|ui| {
            if !main.is_empty() {
                let text = if titled { strong(&main) } else { RichText::new(&main) };
                ui.add(egui::Label::new(text.font(small.clone()).color(t.fg)).wrap());
            }
            if !keys.is_empty() {
                ui.spacing_mut().item_spacing.x = 3.0;
                for k in &keys {
                    let g = ui.painter().layout_no_wrap(k.clone(), egui::FontId::proportional(11.0), t.dim);
                    let (r, _) = ui.allocate_exact_size(egui::vec2((g.size().x + 10.0).max(18.0), 18.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, corner.nw.min(4), mix(fill, t.accent, 0.22));
                    ui.painter().galley(r.center() - g.size() / 2.0, g, t.dim);
                }
            }
        });
        if let Some(detail) = &detail {
            ui.add(egui::Label::new(RichText::new(detail).font(small).color(t.dim)).wrap());
        }
        // How the box shows: its first pass is only measured (invisible), then egui fades it in.
        if ui.is_visible() { ui.opacity() } else { 0.0 }
    });
    if shown.is_some() {
        ctx.data_mut(|d| d.insert_temp(tip_key(), TipSeen { id: response.id, pass, since, at: now, slides }));
        if arrived < 1.0 {
            ctx.request_repaint();
        }
    }
    // The point, from whichever side the help ended up on, towards the widget.
    if let Some(shown) = shown {
        let b = shown.response.rect;
        let room = 6.0 + TIP_POINT;
        let (tip_at, base) = if b.left() >= anchor.right() - 0.5 {
            let y = anchor.center().y.clamp(b.top() + room, b.bottom() - room);
            (egui::pos2(b.left() - TIP_POINT, y), [egui::pos2(b.left(), y - TIP_POINT), egui::pos2(b.left(), y + TIP_POINT)])
        } else if b.right() <= anchor.left() + 0.5 {
            let y = anchor.center().y.clamp(b.top() + room, b.bottom() - room);
            (egui::pos2(b.right() + TIP_POINT, y), [egui::pos2(b.right(), y - TIP_POINT), egui::pos2(b.right(), y + TIP_POINT)])
        } else if b.top() >= anchor.bottom() - 0.5 {
            let x = anchor.center().x.clamp(b.left() + room, b.right() - room);
            (egui::pos2(x, b.top() - TIP_POINT), [egui::pos2(x - TIP_POINT, b.top()), egui::pos2(x + TIP_POINT, b.top())])
        } else {
            let x = anchor.center().x.clamp(b.left() + room, b.right() - room);
            (egui::pos2(x, b.bottom() + TIP_POINT), [egui::pos2(x - TIP_POINT, b.bottom()), egui::pos2(x + TIP_POINT, b.bottom())])
        };
        // The point shows as its box does: never alone, before the box is placed and faded in.
        let mut painter = ctx.layer_painter(shown.response.layer_id);
        painter.multiply_opacity(shown.inner);
        // Half a pixel into the box, so its border does not show across the point's base.
        let inset = (base[0].lerp(base[1], 0.5) - tip_at).normalized();
        painter.add(egui::Shape::convex_polygon(vec![base[0] + inset, tip_at, base[1] + inset], fill, Stroke::NONE));
        painter.line_segment([base[0], tip_at], edge);
        painter.line_segment([tip_at, base[1]], edge);
    }
}

/// Where a scroll area's content starts in its layer: pass it to `fade_scrolled` once the area is shown.
pub fn paint_mark(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx())
}

/// Fades a vertical scroll area's content out over `size` px at its top and bottom edges, where there is more beyond,
/// as `faded` does for a long title: by transparency, so the backdrop (a gradient) shows through instead of a band of
/// flat colour. `from` is `paint_mark` taken just before the area.
pub fn fade_scrolled<R>(ui: &egui::Ui, from: egui::layers::ShapeIdx, area: &egui::scroll_area::ScrollAreaOutput<R>, size: f32) {
    let rect = area.inner_rect;
    let hidden_below = (area.content_size.y - rect.height() - area.state.clamped_offset().y).max(0.0);
    // Each edge eases in over the first `size` px scrolled, so the first line is never faded at rest.
    let top = (area.state.clamped_offset().y / size).clamp(0.0, 1.0);
    let bottom = (hidden_below / size).clamp(0.0, 1.0);
    if top == 0.0 && bottom == 0.0 {
        return;
    }
    // The opacity as a function of y: 1 inside, down to 1 - strength at an edge; straight between these heights.
    let cuts = [rect.top(), rect.top() + size, rect.bottom() - size, rect.bottom()];
    let alpha = |y: f32| {
        let from_top = egui::remap_clamp(y, cuts[0]..=cuts[1], (1.0 - top)..=1.0);
        let from_bottom = egui::remap_clamp(y, cuts[2]..=cuts[3], 1.0..=(1.0 - bottom));
        from_top.min(from_bottom)
    };
    let ctx = ui.ctx();
    let pixels_per_point = ctx.pixels_per_point();
    let options = ctx.tessellation_options(|o| *o);
    let font_size = ctx.fonts(|f| f.font_image_size());
    ctx.graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        let end = list.next_idx().0;
        for i in from.0..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |clipped| {
                let bounds = clipped.shape.visual_bounding_rect();
                let near_edge = (top > 0.0 && bounds.top() < cuts[1]) || (bottom > 0.0 && bounds.bottom() > cuts[2]);
                if !near_edge || matches!(clipped.shape, egui::Shape::Noop | egui::Shape::Callback(_) | egui::Shape::Vec(_)) {
                    return;
                }
                let shape = std::mem::replace(&mut clipped.shape, egui::Shape::Noop);
                let mut mesh = egui::Mesh::default();
                egui::epaint::Tessellator::new(pixels_per_point, options, font_size, vec![]).tessellate_shape(shape, &mut mesh);
                // Cut the triangles where the opacity bends, so it is exact once set at the corners.
                for y in cuts {
                    mesh = cut_at(&mesh, y);
                }
                for v in &mut mesh.vertices {
                    v.color = v.color.gamma_multiply(alpha(v.pos.y));
                }
                clipped.shape = egui::Shape::mesh(mesh);
            });
        }
    });
}

/// `mesh` with every triangle that crosses the line at `y` split on it, the new corners interpolated.
fn cut_at(mesh: &egui::Mesh, y: f32) -> egui::Mesh {
    use egui::epaint::Vertex;
    let mix = |a: &Vertex, b: &Vertex| {
        let f = (y - a.pos.y) / (b.pos.y - a.pos.y);
        let c = |x: u8, z: u8| (f32::from(x) + (f32::from(z) - f32::from(x)) * f).round() as u8;
        let (ca, cb) = (a.color, b.color);
        Vertex {
            pos: egui::pos2(a.pos.x + (b.pos.x - a.pos.x) * f, y),
            uv: a.uv + (b.uv - a.uv) * f,
            color: Color32::from_rgba_premultiplied(c(ca.r(), cb.r()), c(ca.g(), cb.g()), c(ca.b(), cb.b()), c(ca.a(), cb.a())),
        }
    };
    let mut out = egui::Mesh { texture_id: mesh.texture_id, ..Default::default() };
    let push = |out: &mut egui::Mesh, tri: [Vertex; 3]| {
        let at = out.vertices.len() as u32;
        out.vertices.extend(tri);
        out.add_triangle(at, at + 1, at + 2);
    };
    for tri in mesh.indices.as_chunks::<3>().0 {
        let v = [mesh.vertices[tri[0] as usize], mesh.vertices[tri[1] as usize], mesh.vertices[tri[2] as usize]];
        let above: Vec<usize> = (0..3).filter(|&i| v[i].pos.y < y).collect();
        if above.is_empty() || above.len() == 3 {
            push(&mut out, v);
            continue;
        }
        // The corner alone on its side, then the other two in winding order.
        let lone = if above.len() == 1 { above[0] } else { (0..3).find(|i| !above.contains(i)).unwrap_or(0) };
        let (a, b, c) = (v[lone], v[(lone + 1) % 3], v[(lone + 2) % 3]);
        let (ab, ac) = (mix(&a, &b), mix(&a, &c));
        push(&mut out, [a, ab, ac]);
        push(&mut out, [ab, b, c]);
        push(&mut out, [ab, c, ac]);
    }
    out
}

pub fn chip(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let t = theme(ui);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), TextStyle::Small.resolve(ui.style()), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + egui::vec2(12.0, 4.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, radius(ui).min(4), t.tint(color, 0.16));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Text an extension wrote (a notice, a status) as Pier shows it: without colour emoji, as Pier's icons are
/// monochrome, and with plain separators instead of em dashes.
pub fn plain(text: &str) -> String {
    let pictograph = |c: char| matches!(u32::from(c), 0x1F000..=0x1FAFF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200D | 0x20E3);
    let kept: String = text.chars().filter(|c| !pictograph(*c)).collect();
    let kept = kept.replace(" — ", ", ").replace('—', "-");
    kept.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hint_splits_into_text_detail_and_keys() {
        let keys = |k: &[&str]| k.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(tip_parts("New conversation (Ctrl+T)"), ("New conversation".into(), None, keys(&["Ctrl", "T"])));
        assert_eq!(tip_parts("Settings (Ctrl+,)"), ("Settings".into(), None, keys(&["Ctrl", ","])));
        assert_eq!(tip_parts("Escape"), (String::new(), None, keys(&["Escape"])));
        assert_eq!(tip_parts("Stops Pi's run (Escape)"), ("Stops Pi's run".into(), None, keys(&["Escape"])));
        // A full stop after the keys stays with the text; the second line is the detail.
        let detail = Some("Edit the list from the mode menu.".to_owned());
        assert_eq!(
            tip_parts("Adds it to the list (Alt+A).\nEdit the list from the mode menu."),
            ("Adds it to the list.".into(), detail, keys(&["Alt", "A"]))
        );
        // Brackets that are not keys stay as they are.
        assert_eq!(tip_parts("Close (stops its Pi)"), ("Close (stops its Pi)".into(), None, vec![]));
        assert_eq!(tip_parts("Model (a)"), ("Model (a)".into(), None, vec![]));
    }

    #[test]
    fn a_long_title_fades_out() {
        egui::__run_test_ui(|ui| {
            let g = faded(ui, &"a long title ".repeat(10), egui::FontId::proportional(14.0), Color32::WHITE, 60.0);
            let alphas: Vec<u8> = g.rows[0].row.visuals.mesh.vertices.iter().map(|v| v.color.a()).collect();
            assert_eq!(alphas[0], 255);
            assert_eq!(alphas.last(), Some(&0));
        });
    }

    #[test]
    fn the_ordered_pattern_holds_each_of_its_64_levels_once() {
        let mut ranks: Vec<u32> = (0..8).flat_map(|y| (0..8).map(move |x| (super::bayer(x, y) * 64.0) as u32)).collect();
        ranks.sort_unstable();
        assert_eq!(ranks, (0..64).collect::<Vec<_>>());
        // Neighbours are far apart in rank: no clumps.
        assert!((super::bayer(0, 0) - super::bayer(1, 0)).abs() >= 0.5);
    }

    #[test]
    fn the_dither_is_a_level_and_a_half_over_any_background() {
        for level in [20.0, 60.0, 128.0, 240.0] {
            let added = level * f32::from(super::dither_depth(level)) / 255.0;
            assert!((1.0..=2.0).contains(&added), "{level}: {added}");
        }
        let all: Vec<f32> = (0..64).flat_map(|y| (0..64).map(move |x| super::noise(x, y))).collect();
        assert!(all.iter().all(|n| (0.0..1.0).contains(n)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((0.45..0.55).contains(&mean), "{mean}");
    }

    #[test]
    fn tints_mix_over_the_background() {
        let t = Theme::of(true);
        assert_eq!(t.tint(t.accent, 0.0), t.bg);
        assert_eq!(t.tint(t.accent, 1.0), t.accent);
        let half = t.tint(Color32::WHITE, 0.5);
        assert!(half.r() > t.bg.r() && half.r() < 255);
    }

    #[test]
    fn plain_drops_emoji_and_em_dashes() {
        assert_eq!(super::plain("\u{2702}\u{fe0f} OFF (Agentic auto)"), "OFF (Agentic auto)");
        assert_eq!(super::plain("pruner loaded — pruning OFF | model: default"), "pruner loaded, pruning OFF | model: default");
        assert_eq!(super::plain("[\u{23f0} —]"), "[ -]");
        assert_eq!(super::plain("\u{1f4b5} $0.0000"), "$0.0000");
        assert_eq!(super::plain("two\nlines"), "two\nlines");
    }
}
