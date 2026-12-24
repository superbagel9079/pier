//! Pier's look, as pier-interface draws it: a soft gradient behind everything, a thin rail of icons, cards with a
//! hairline, tints instead of frames, one corner radius, Segoe UI and Cascadia Mono, Lucide icons. Every screen draws
//! with egui's own widgets plus the few helpers here (icons, switch, dropdown, search field).

use super::icons;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Shadow, Stroke, TextStyle};
use pier::settings::{self, Backdrop, Gradient, Look, Settings};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// Pier's spacing scale, in points (zoomed with the text size). Gaps and paddings take one of these; a value between
/// two steps is a slip. Still to move to it (literals, see audit-report.md): add_space(10.0) ×20 → L or M,
/// add_space(14.0) ×8 → L or XL, add_space(18.0/20.0/22.0) → XL or XXL, add_space(7.0/30.0/40.0); margins (14,10),
/// (12,10), (10,6), (10,8), (12,5), (9,4), (12,14), (0,5), (16,10); the four dialogs' inner_margin(20) → XXL.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 24.0;
    pub const XXXL: f32 = 32.0;
}

/// Pier's type scale, in points before the text size setting: what `apply` gives egui's text styles, and the only
/// sizes a `FontId` should take. Still to move to it: 13 (panes, settings galleries) → SMALL or BODY, 11.5 and 9
/// (diagnostics, review gutter) → CODE or MICRO, 15 (projects) and body × 1.3 (Pi starting) → LARGE or TITLE.
pub mod text {
    /// Key caps, badges.
    pub const MICRO: f32 = 11.0;
    pub const SMALL: f32 = 12.0;
    pub const CODE: f32 = 13.0;
    pub const BODY: f32 = 14.0;
    /// The palette's field, Markdown's second-level headings.
    pub const LARGE: f32 = 16.0;
    pub const TITLE: f32 = 20.0;
}

/// A control's height (buttons, icon buttons, chips, tabs, fields); rows of a list are taller.
pub const CONTROL_H: f32 = 28.0;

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
    /// The colour the window is in, when it has one: a coloured accent, else the wallpaper's behind it. The states
    /// and the projects' marks take after it.
    pub mood: Option<Color32>,
}

/// The style the window draws with; set from the settings, read by every `Theme::of`.
static LOOK: AtomicU8 = AtomicU8::new(0);
/// The accent chosen in the settings, as 0xFFRRGGBB; 0: the theme's own.
static ACCENT: AtomicU32 = AtomicU32::new(0);
/// The accent is taken from the backdrop picture (the settings' "Picture"), as pywal and matugen do.
static FROM_PICTURE: AtomicBool = AtomicBool::new(false);
/// The backdrop is the picture: its colour is the window's mood when the accent has none.
static ON_PICTURE: AtomicBool = AtomicBool::new(false);
/// The picture's own colour as last read (0xFFRRGGBB; 0: none yet, or no colour in it), and the one the theme is
/// drawn with: they differ for a frame when a new picture is read, which then fades in.
static PICTURE_ACCENT: AtomicU32 = AtomicU32::new(0);
static PICTURE_ACCENT_DRAWN: AtomicU32 = AtomicU32::new(0);

/// The greys the picture goes from and to, darkest and lightest (0xFF00DDLL; 0: none read), as read and as drawn with.
static PICTURE_RANGE: AtomicU32 = AtomicU32::new(0);
static PICTURE_RANGE_DRAWN: AtomicU32 = AtomicU32::new(0);
/// The Intensity setting: how much of the picture shows, so what text is read against.
static INTENSITY: AtomicU8 = AtomicU8::new(0);

/// The backdrop picture's colour, found as it is read (`None`: grey, nothing to take), and its darkest and lightest
/// greys (`None`: no picture).
pub fn set_picture(rgb: Option<[u8; 3]>, range: Option<[u8; 2]>) {
    PICTURE_ACCENT.store(rgb.map_or(0, packed), Ordering::Relaxed);
    PICTURE_RANGE.store(range.map_or(0, |[d, l]| packed([0, d, l])), Ordering::Relaxed);
}

/// Whether the picture read last had a colour to take (`false` too before one is read).
pub fn picture_has_accent() -> bool {
    PICTURE_ACCENT.load(Ordering::Relaxed) != 0
}

fn packed([r, g, b]: [u8; 3]) -> u32 {
    0xFF00_0000 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

fn unpacked(c: u32) -> Option<Color32> {
    (c != 0).then(|| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

/// A colour's hue (0 to 360), saturation and lightness (0 to 1).
pub fn to_hsl(c: Color32) -> (f32, f32, f32) {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|x| f32::from(x) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
    let h = if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s.min(1.0), l)
}

pub fn from_hsl(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(to(r), to(g), to(b))
}

/// A picture's colour made an accent for the theme: vivid enough to read as one, light on a dark background, deep on
/// a light one (matugen's tones 80 and 40, about).
fn picture_accent(c: Color32, dark: bool) -> Color32 {
    let (h, s, _) = to_hsl(c);
    from_hsl(h, s.clamp(0.45, 0.8), if dark { 0.7 } else { 0.4 })
}

/// `c` turned a little toward `toward`'s hue (half the way, 15° at most), as Material's harmonize: a theme's green,
/// red and yellow stay what they say, and sit with its accent.
fn harmonize(c: Color32, toward: Color32) -> Color32 {
    let ((h, s, l), (to, ts, _)) = (to_hsl(c), to_hsl(toward));
    if ts < 0.15 {
        return c; // a grey accent has no hue to lean to
    }
    let diff = (to - h + 540.0).rem_euclid(360.0) - 180.0;
    // The hue leans (20 degrees at most, so a warning stays a warning), and the vividness goes halfway to the
    // accent's: a muted palette (a wallpaper's) gets muted states, not Pier's bright amber over it.
    let vivid = (s * 0.5 + ts * 0.5).clamp(0.35, s.max(0.35));
    from_hsl(h + diff.signum() * (diff.abs() * 0.5).min(20.0), vivid, l)
}

/// Pier's own green, red and yellow.
fn pier_states(dark: bool) -> [Color32; 3] {
    let rgb = Color32::from_rgb;
    if dark { [rgb(110, 190, 120), rgb(240, 110, 100), rgb(224, 170, 60)] } else { [rgb(40, 120, 40), rgb(200, 50, 45), rgb(170, 110, 0)] }
}

/// The attention colour from the window's `mood`: its hue, vivid enough to catch the eye, light on dark. A red or
/// green mood would read as a failure or a success: then it is the theme's `yellow`, leaned to the mood.
fn attention(mood: Color32, yellow: Color32, dark: bool) -> Color32 {
    let (h, s, _) = to_hsl(mood);
    let near = |to: f32| {
        let d = (h - to).rem_euclid(360.0);
        d.min(360.0 - d) < 35.0
    };
    if near(0.0) || near(120.0) {
        return harmonize(yellow, mood);
    }
    from_hsl(h, s.clamp(0.5, 0.8), if dark { 0.7 } else { 0.42 })
}

/// A project's mark colour as the theme draws it: the hue it was given, leaning to the accent, as vivid and as
/// light as the theme's own colours (so marks never shout over a quiet theme).
pub fn project_tone(c: [u8; 3], t: &Theme) -> Color32 {
    let (h, s, _) = to_hsl(Color32::from_rgb(c[0], c[1], c[2]));
    let (to, ts, _) = to_hsl(t.mood.unwrap_or(t.accent));
    let dark = u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b()) <= 3 * 128;
    let h = if ts < 0.15 {
        h
    } else {
        let diff = (to - h + 540.0).rem_euclid(360.0) - 180.0;
        h + diff.signum() * (diff.abs() * 0.3).min(15.0)
    };
    // A grey theme keeps some colour, so marks still tell projects apart; a vivid one does not make them louder.
    let vivid = if ts < 0.15 { s.min(0.45) } else { s.min(ts.clamp(0.3, 0.6)) };
    from_hsl(h, vivid, if dark { 0.5 } else { 0.42 })
}

/// Every look and its name, in `Look`'s order: `LOOK` holds an index into it.
pub const LOOKS: [(Look, &str); 18] = [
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
    (Look::Dracula, "Dracula"),
    (Look::OneDark, "One"),
    (Look::Kanagawa, "Kanagawa"),
    (Look::Ayu, "Ayu"),
    (Look::Monokai, "Monokai"),
    (Look::Flexoki, "Flexoki"),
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

/// A colour's relative luminance (WCAG 2).
fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// The contrast ratio of two colours (WCAG 2): 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// What text is read against: WCAG AA asks 4.5:1 for normal text.
const READABLE: f32 = 4.5;
/// What the main text keeps over the backdrop picture: more, so the secondary text, at `READABLE`, still reads as
/// fainter.
const OVER_PICTURE: f32 = 6.5;
/// How far white (black, in a light theme) stays from the picture's hardest part: room for both kinds of text.
const PICTURE_ROOM: f32 = 9.0;

/// `c`, moved toward `toward` just enough to read at `READABLE` on every one of `on`; its hue kept as far as it goes.
fn readable_on(c: Color32, toward: Color32, on: &[Color32]) -> Color32 {
    reaching(READABLE, c, toward, on)
}

/// `readable_on`, at another contrast.
fn reaching(least: f32, c: Color32, toward: Color32, on: &[Color32]) -> Color32 {
    let mut out = c;
    for step in 1..=20 {
        if on.iter().all(|b| contrast(out, *b) >= least) {
            break;
        }
        out = lerp_color(c, toward, step as f32 / 20.0);
    }
    out
}

/// `c` made lighter (over a dark background) or darker, just enough to read at `READABLE` on every one of `on`; its
/// hue and saturation kept, so a state colour still says its state (an amber, not a grey, for a light theme's yellow).
fn readable_hue(c: Color32, dark: bool, on: &[Color32]) -> Color32 {
    let (h, s, l) = to_hsl(c);
    let mut out = c;
    for step in 1..=50 {
        if on.iter().all(|b| contrast(out, *b) >= READABLE) {
            break;
        }
        let k = step as f32 / 50.0;
        out = from_hsl(h, s, if dark { l + (1.0 - l) * k } else { l * (1.0 - k) });
    }
    out
}

fn lerp_color(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

impl Theme {
    /// Text, secondary text and links readable on the background and on cards (WCAG AA, 4.5:1): an editor's palette
    /// whose greys are too faint gets them a little nearer the text colour, the text a little nearer black or white.
    fn readable(self) -> Self {
        self.readable_over(&[])
    }

    /// `readable`, on `also` too.
    fn readable_over(mut self, also: &[Color32]) -> Self {
        let on = [&[self.bg, self.card], also].concat();
        let dark = luminance(self.bg) < 0.2;
        let extreme = if dark { Color32::WHITE } else { Color32::BLACK };
        self.fg = reaching(OVER_PICTURE, readable_on(self.fg, extreme, &on), extreme, also);
        self.dim = readable_on(self.dim, self.fg, &on);
        self.link = readable_on(self.link, self.fg, &on);
        // The states are read as text too ("Signed in", an error, "Waiting for you"): as readable as the links, and
        // still green, red and yellow (moved toward the text, a light theme's yellow turned grey and lost its meaning).
        self.green = readable_hue(self.green, dark, &on);
        self.red = readable_hue(self.red, dark, &on);
        self.yellow = readable_hue(self.yellow, dark, &on);
        // A main button's text (Allow, Save all) on its fill.
        self.primary_fg = readable_on(self.primary_fg, ink_on(self.primary), &[self.primary]);
        self
    }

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
            mood: match (self.mood, to.mood) {
                (Some(a), Some(b)) => Some(m(a, b)),
                (_, b) => b,
            },
        }
    }

    /// The settings' theme, as it will be once a change has finished.
    pub fn settled(dark: bool) -> Self {
        // Asked a few hundred times a frame (every row, every tip) for the same answer: worked out once per change.
        type Key = (u8, u32, bool, bool, u32, u32, u8);
        thread_local! {
            static SETTLED: std::cell::RefCell<[Option<(Key, Theme)>; 2]> = const { std::cell::RefCell::new([None, None]) };
        }
        let key: Key = (
            LOOK.load(Ordering::Relaxed),
            ACCENT.load(Ordering::Relaxed),
            FROM_PICTURE.load(Ordering::Relaxed),
            ON_PICTURE.load(Ordering::Relaxed),
            PICTURE_ACCENT_DRAWN.load(Ordering::Relaxed),
            PICTURE_RANGE_DRAWN.load(Ordering::Relaxed),
            INTENSITY.load(Ordering::Relaxed),
        );
        SETTLED.with_borrow_mut(|kept| {
            let slot = &mut kept[usize::from(dark)];
            match slot {
                Some((k, t)) if *k == key => t.clone(),
                _ => slot.insert((key, Self::settled_now(dark))).1.clone(),
            }
        })
    }

    fn settled_now(dark: bool) -> Self {
        let mut t = Self::of_look(look(), dark);
        let chosen = if FROM_PICTURE.load(Ordering::Relaxed) {
            unpacked(PICTURE_ACCENT_DRAWN.load(Ordering::Relaxed)).map(|c| picture_accent(c, dark))
        } else {
            unpacked(ACCENT.load(Ordering::Relaxed))
        };
        if let Some(c) = chosen {
            (t.accent, t.link, t.button) = (c, c, Some((c, 0.16)));
            t.primary = t.tint(c, 0.38);
        }
        // The window's colour: its accent when that has one, else the wallpaper shown behind it.
        let coloured = |c: Color32| to_hsl(c).1 >= 0.15;
        let wallpaper = || ON_PICTURE.load(Ordering::Relaxed).then(|| unpacked(PICTURE_ACCENT_DRAWN.load(Ordering::Relaxed))).flatten();
        t.mood = Some(t.accent).filter(|c| coloured(*c)).or_else(|| wallpaper().map(|c| picture_accent(c, dark))).filter(|c| coloured(*c));
        // A palette with states of its own (Nord, Gruvbox...) keeps them unless an accent was chosen over it.
        let own_states = chosen.is_none() && states(look(), dark).is_some();
        if let Some(m) = t.mood.filter(|_| !own_states) {
            // Green and red keep their meaning and lean to it; the attention colour (waiting for you, not saved,
            // a changed file) is the mood itself, as light as a state reads.
            // Leaned once, from Pier's own (of_look has leaned them to the look's accent already).
            if states(look(), dark).is_none() {
                [t.green, t.red, t.yellow] = pier_states(dark);
            }
            (t.green, t.red) = (harmonize(t.green, m), harmonize(t.red, m));
            t.yellow = attention(m, t.yellow, dark);
        }
        let t = t.readable();
        match t.over_picture(INTENSITY.load(Ordering::Relaxed)) {
            Some((_, under)) => t.readable_over(&[under]),
            None => t,
        }
    }

    /// Over the backdrop picture: how much of it shows at `intensity`, and what is then hardest to read against, its
    /// lightest part (its darkest, in a light theme) through the veil. Held back when no text would stand
    /// out well there: a white cloud under grey words left them unseen. `None`: no picture.
    fn over_picture(&self, intensity: u8) -> Option<(f32, Color32)> {
        let range = unpacked(PICTURE_RANGE_DRAWN.load(Ordering::Relaxed)).filter(|_| ON_PICTURE.load(Ordering::Relaxed))?;
        Some(self.over([range.g(), range.b()], intensity))
    }

    /// `over_picture`, for a picture going from one grey to another.
    fn over(&self, [darkest, lightest]: [u8; 2], intensity: u8) -> (f32, Color32) {
        let dark = is_dark(self);
        let hardest = Color32::from_gray(if dark { lightest } else { darkest });
        let mut share = picture_share(dark, intensity);
        let ink = if dark { Color32::WHITE } else { Color32::BLACK };
        while share > 0.05 && contrast(ink, lerp_color(self.bg, hardest, share)) < PICTURE_ROOM {
            share -= 0.01;
        }
        (share, lerp_color(self.bg, hardest, share))
    }

    /// A look's colors, without the accent chosen in the settings (the theme gallery shows each look's own).
    pub fn of_look(look: Look, dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let [green, red, yellow] = pier_states(dark);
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
                mood: None,
            };
            // pier-interface's buttons: every one an accent tint (16%), the main one of a place a stronger one (38%).
            t.button = Some((accent, 0.16));
            t.primary = t.tint(accent, 0.38);
            t.readable()
        };
        let mut t = match (look, dark) {
            // pier-interface's Pier dark and Pier light (themes.js): the accent is the text colour.
            (Look::Pier, true) => make(
                rgb(20, 20, 20),
                rgb(27, 27, 27),
                rgb(236, 236, 236),
                // Brighter than pier-interface's 154: small grey text on near-black read as blurred.
                rgb(188, 188, 188),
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
            (Look::Dracula, true) => make(
                rgb(40, 42, 54),
                rgb(52, 55, 70),
                rgb(248, 248, 242),
                rgb(139, 148, 184),
                rgb(68, 71, 90),
                rgb(189, 147, 249),
                rgb(139, 233, 253),
            ),
            (Look::Dracula, false) => make(
                rgb(255, 251, 235),
                rgb(240, 236, 218),
                rgb(31, 31, 31),
                rgb(99, 93, 151),
                rgb(222, 218, 198),
                rgb(100, 74, 201),
                rgb(3, 106, 150),
            ),
            (Look::OneDark, true) => make(
                rgb(40, 44, 52),
                rgb(49, 54, 63),
                rgb(220, 223, 228),
                rgb(127, 132, 142),
                rgb(62, 68, 81),
                rgb(97, 175, 239),
                rgb(86, 182, 194),
            ),
            (Look::OneDark, false) => make(
                rgb(250, 250, 250),
                rgb(240, 240, 241),
                rgb(56, 58, 66),
                rgb(105, 108, 119),
                rgb(219, 219, 220),
                rgb(64, 120, 242),
                rgb(1, 132, 188),
            ),
            (Look::Kanagawa, true) => make(
                rgb(31, 31, 40),
                rgb(42, 42, 55),
                rgb(220, 215, 186),
                rgb(140, 138, 125),
                rgb(54, 54, 70),
                rgb(126, 156, 216),
                rgb(127, 180, 202),
            ),
            (Look::Kanagawa, false) => make(
                rgb(242, 236, 188),
                rgb(231, 219, 160),
                rgb(84, 84, 100),
                rgb(128, 127, 118),
                rgb(220, 213, 172),
                rgb(77, 105, 155),
                rgb(93, 87, 163),
            ),
            (Look::Ayu, true) => make(
                rgb(31, 36, 48),
                rgb(39, 45, 59),
                rgb(204, 202, 194),
                rgb(112, 122, 140),
                rgb(52, 60, 77),
                rgb(255, 204, 102),
                rgb(115, 208, 255),
            ),
            (Look::Ayu, false) => make(
                rgb(252, 252, 252),
                rgb(243, 244, 245),
                rgb(92, 97, 102),
                rgb(128, 135, 143),
                rgb(225, 228, 232),
                rgb(250, 141, 62),
                rgb(57, 158, 230),
            ),
            (Look::Monokai, true) => make(
                rgb(45, 42, 46),
                rgb(55, 52, 56),
                rgb(252, 252, 250),
                rgb(147, 146, 147),
                rgb(70, 67, 71),
                rgb(255, 216, 102),
                rgb(120, 220, 232),
            ),
            (Look::Monokai, false) => make(
                rgb(250, 244, 242),
                rgb(240, 233, 231),
                rgb(41, 36, 42),
                rgb(112, 106, 110),
                rgb(225, 217, 215),
                rgb(204, 122, 10),
                rgb(28, 140, 168),
            ),
            (Look::Flexoki, true) => make(
                rgb(16, 15, 15),
                rgb(28, 27, 26),
                rgb(206, 205, 195),
                rgb(135, 133, 128),
                rgb(40, 39, 38),
                rgb(67, 133, 190),
                rgb(58, 169, 159),
            ),
            (Look::Flexoki, false) => make(
                rgb(255, 252, 240),
                rgb(242, 240, 229),
                rgb(16, 15, 15),
                rgb(111, 110, 105),
                rgb(230, 228, 217),
                rgb(32, 94, 166),
                rgb(36, 131, 123),
            ),
        };
        // The palettes' own green, red and yellow, where they have them: a Nord or a Gruvbox in its own colours
        // throughout (a done dot, a failure, an edited file), not in Pier's.
        if let Some([g, r, y]) = states(look, dark) {
            (t.green, t.red, t.yellow) = (rgb(g[0], g[1], g[2]), rgb(r[0], r[1], r[2]), rgb(y[0], y[1], y[2]));
        } else {
            // No colours of its own: Pier's, leaning to the look's accent.
            (t.green, t.red, t.yellow) = (harmonize(t.green, t.accent), harmonize(t.red, t.accent), harmonize(t.yellow, t.accent));
        }
        t.readable() // the states just set read as text too
    }
    /// `color` laid over the background at `amount` (0 to 1), as an opaque color: the light tints of the design.
    pub fn tint(&self, color: Color32, amount: f32) -> Color32 {
        mix(self.bg, color, amount)
    }
    /// The text colour at `amount` (0 to 1) over whatever is behind, see-through: a hover's light over the gradient.
    /// Unlike `tint`, it never comes out darker than what it covers, even as it fades.
    pub fn wash(&self, amount: f32) -> Color32 {
        self.fg.gamma_multiply(amount.clamp(0.0, 1.0))
    }
}

/// A look's own green, red and yellow (its published palette's), `None` for Pier's neutral ones.
fn states(look: Look, dark: bool) -> Option<[[u8; 3]; 3]> {
    Some(match (look, dark) {
        // Warm: sage, brick and amber, as the paper and ink.
        (Look::Paper, true) => [[150, 186, 112], [230, 112, 92], [224, 172, 86]],
        (Look::Paper, false) => [[78, 122, 50], [184, 62, 40], [158, 104, 12]],
        // Nord's Aurora; light: Aurora a little deeper, to read on Snow Storm.
        (Look::Nord, true) => [[163, 190, 140], [191, 97, 106], [235, 203, 139]],
        (Look::Nord, false) => [[94, 128, 70], [171, 70, 80], [160, 120, 30]],
        // Mocha and Latte.
        (Look::Catppuccin, true) => [[166, 227, 161], [243, 139, 168], [249, 226, 175]],
        (Look::Catppuccin, false) => [[64, 160, 43], [210, 15, 57], [223, 142, 29]],
        (Look::Gruvbox, true) => [[184, 187, 38], [251, 73, 52], [250, 189, 47]],
        (Look::Gruvbox, false) => [[121, 116, 14], [157, 0, 6], [181, 118, 20]],
        // Night and Day.
        (Look::TokyoNight, true) => [[158, 206, 106], [247, 118, 142], [224, 175, 104]],
        (Look::TokyoNight, false) => [[88, 117, 57], [245, 42, 101], [140, 108, 62]],
        // Rosé Pine has no green: its foam and pine stand for it.
        (Look::RosePine, true) => [[156, 207, 216], [235, 111, 146], [246, 193, 119]],
        (Look::RosePine, false) => [[40, 105, 131], [180, 99, 122], [234, 157, 52]],
        (Look::Everforest, true) => [[167, 192, 128], [230, 126, 128], [219, 188, 127]],
        (Look::Everforest, false) => [[141, 161, 1], [248, 85, 82], [223, 160, 0]],
        (Look::Solarized, _) => [[133, 153, 0], [220, 50, 47], [181, 137, 0]],
        (Look::Github, true) => [[63, 185, 80], [248, 81, 73], [210, 153, 34]],
        (Look::Github, false) => [[26, 127, 55], [207, 34, 46], [154, 103, 0]],
        // Dracula and its light sibling, Alucard.
        (Look::Dracula, true) => [[80, 250, 123], [255, 85, 85], [241, 250, 140]],
        (Look::Dracula, false) => [[20, 113, 10], [203, 58, 42], [132, 110, 21]],
        // One Dark and One Light.
        (Look::OneDark, true) => [[152, 195, 121], [224, 108, 117], [229, 192, 123]],
        (Look::OneDark, false) => [[80, 161, 79], [228, 86, 73], [193, 132, 1]],
        // Wave and Lotus.
        (Look::Kanagawa, true) => [[152, 187, 108], [228, 104, 118], [230, 195, 132]],
        (Look::Kanagawa, false) => [[111, 137, 78], [200, 64, 83], [119, 113, 63]],
        // Mirage and Light.
        (Look::Ayu, true) => [[170, 217, 76], [255, 102, 102], [255, 213, 128]],
        (Look::Ayu, false) => [[134, 179, 0], [240, 113, 113], [242, 174, 73]],
        // Pro and its light filter; orange is its warning.
        (Look::Monokai, true) => [[169, 220, 118], [255, 97, 136], [252, 152, 103]],
        (Look::Monokai, false) => [[38, 157, 105], [225, 71, 106], [225, 96, 50]],
        (Look::Flexoki, true) => [[135, 154, 57], [209, 77, 65], [208, 162, 21]],
        (Look::Flexoki, false) => [[102, 128, 11], [175, 48, 41], [173, 131, 1]],
        (Look::Pier | Look::Graphite | Look::Midnight, _) => return None,
    })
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

/// How full a glyph's edges are drawn in light: coverage raised to this.
const TEXT_GAMMA: f32 = 0.8;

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
    // See-through, so it reads the same over every part of the background's gradient.
    v.selection.bg_fill = t.accent.gamma_multiply(0.28);
    v.selection.stroke = Stroke::new(1.0, t.fg);
    // The text cursor in the theme's accent, not egui's own blue.
    v.text_cursor.stroke = Stroke::new(2.0, t.accent);
    // In dark, egui's own curve: a fuller one (coverage^0.4) haloed every letter's edge and read as blurred on a 100 %
    // screen. In light, glyph edges a little fuller than egui's 1.0, so thin text doesn't come out grey.
    v.text_options.color_transfer_function = if dark {
        egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT
    } else {
        egui::epaint::FontColorTransferFunction::Gamma(TEXT_GAMMA)
    };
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
const CODE_FONTS: [(&str, &str); 7] = [
    ("Cascadia Mono", "CascadiaMono.ttf"),
    // No file of its own: the interface's.
    (SAME_AS_UI, ""),
    ("JetBrains Mono", "JetBrainsMono-Regular.ttf"),
    ("Cascadia Code", "CascadiaCode.ttf"),
    ("Consolas", "consola.ttf"),
    ("Lucida Console", "lucon.ttf"),
    ("Courier New", "cour.ttf"),
];

/// The code font that is the interface font: code in the same letters as the rest.
const SAME_AS_UI: &str = "Interface font";

/// JetBrains Mono comes with Pier (SIL Open Font License, assets/fonts/JetBrainsMono-OFL.txt).
const JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");

fn fonts_folder() -> std::path::PathBuf {
    std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts")
}

/// A font file in Windows' Fonts folder, or in the user's own (fonts installed "for me only", as JetBrains Mono often is).
fn font_file(file: &str) -> std::path::PathBuf {
    let system = fonts_folder().join(file);
    let mine = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Microsoft/Windows/Fonts").join(file));
    if let Some(mine) = mine.filter(|p| !system.is_file() && p.is_file()) {
        return mine;
    }
    // Not installed: the copy Pier brings, written once to its own folder (DirectWrite reads fonts from files).
    if file == "JetBrainsMono-Regular.ttf" && !system.is_file() {
        let ours =
            std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier/fonts").join(file);
        if !ours.is_file() {
            let _ = std::fs::create_dir_all(ours.with_file_name("")).and_then(|()| pier::files::write_atomic(&ours, JETBRAINS_MONO));
        }
        if ours.is_file() {
            return ours;
        }
    }
    system
}

/// The fonts of each list this PC has (interface, code); looked up once.
pub fn installed_fonts() -> &'static (Vec<&'static str>, Vec<&'static str>) {
    static FOUND: std::sync::OnceLock<(Vec<&str>, Vec<&str>)> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let has = |file: &str| font_file(file).is_file();
        (
            UI_FONTS.iter().filter(|f| has(f.1)).map(|f| f.0).collect(),
            CODE_FONTS.iter().filter(|f| f.0 == SAME_AS_UI || has(f.1)).map(|f| f.0).collect(),
        )
    })
}

/// Segoe UI Emoji's size and shift (of the font size) beside the text.
const EMOJI_TWEAK: (f32, f32) = (0.9, 0.22);

/// The interface and code fonts the settings name, when Windows has them (Segoe UI and Cascadia Mono otherwise);
/// Windows' fonts hinted as Windows does: each horizontal stroke snapped to a whole row of pixels. egui's default
/// (symmetric rendering) left the bars of an E across two rows at 135 %, and every letter looked blurred.
fn crisp() -> egui::epaint::text::FontTweak {
    use egui::epaint::text::{HintingTarget, SmoothHinting};
    egui::epaint::text::FontTweak {
        hinting_target: HintingTarget::Smooth(SmoothHinting { light: true, symmetric_rendering: false, preserve_linear_metrics: false }),
        ..Default::default()
    }
}

/// egui's fonts stay as fallbacks.
pub fn fonts(s: &Settings) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = fonts_folder();
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(bold(), proportional);
    let ui = UI_FONTS.iter().find(|f| f.0 == s.ui_font).unwrap_or(&UI_FONTS[0]);
    let code = CODE_FONTS.iter().find(|f| f.0 == s.code_font).unwrap_or(&CODE_FONTS[0]);
    let mut files = Vec::new();
    for (name, file, family) in [
        ("ui", ui.1, FontFamily::Proportional),
        ("ui", ui.1, bold()),
        ("ui-semibold", ui.2, bold()),
        ("code", if code.0 == SAME_AS_UI { ui.1 } else { code.1 }, FontFamily::Monospace),
    ] {
        if !fonts.font_data.contains_key(name)
            && let Ok(bytes) = std::fs::read(font_file(file))
        {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes).tweak(crisp())));
        }
        if fonts.font_data.contains_key(name) {
            fonts.families.entry(family).or_default().insert(0, name.into());
            files.push((name.to_owned(), font_file(file)));
        }
    }
    // Windows draws these (sub-pixel text): the same files, under the same names.
    #[cfg(windows)]
    super::dwrite::use_fonts(files);
    #[cfg(not(windows))]
    drop(files);
    // Colour emoji from Windows' own font, set on the text's line: found on its own it sat off the line.
    if let Ok(bytes) = std::fs::read(windows.join("seguiemj.ttf")) {
        let tweak = egui::epaint::text::FontTweak { scale: EMOJI_TWEAK.0, y_offset_factor: EMOJI_TWEAK.1, ..Default::default() };
        fonts.font_data.insert("emoji".into(), Arc::new(FontData::from_owned(bytes).tweak(tweak)));
        for family in [FontFamily::Proportional, FontFamily::Monospace, bold()] {
            fonts.families.entry(family).or_default().push("emoji".into());
        }
    }
    fonts
}

/// Sets Pier's look on `ctx`, for both themes, and what the settings choose: theme, text size, corners.
pub fn apply(ctx: &egui::Context, settings: &Settings) {
    egui_extras::install_image_loaders(ctx);
    // Tried before egui's: Pier's icons, drawn for their size.
    if !ctx.is_loader_installed("pier::icons::Loader") {
        ctx.add_image_loader(std::sync::Arc::new(super::icons::Loader::default()));
    }
    ctx.set_fonts(fonts(settings));
    apply_settings(ctx, settings);
    ctx.all_styles_mut(|s| {
        use egui::FontId;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(text::TITLE, bold())),
            (TextStyle::Body, FontId::proportional(text::BODY)),
            (TextStyle::Button, FontId::proportional(text::BODY)),
            (TextStyle::Small, FontId::proportional(text::SMALL)),
            (TextStyle::Monospace, FontId::monospace(text::CODE)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(space::M, space::S);
        s.spacing.button_padding = egui::vec2(space::L, space::S);
        s.spacing.interact_size.y = CONTROL_H;
        s.spacing.window_margin = egui::Margin::same(space::XL as i8);
        s.spacing.menu_margin = egui::Margin::same(space::XS as i8);
        s.spacing.menu_spacing = space::XXS;
        s.spacing.scroll = scroll_style();
        // Help comes a little sooner than egui's default; from one icon to the next it is already immediate.
        s.interaction.tooltip_delay = 0.3;
    });
}

/// A place for the backdrop on the window's background layer, taken first so that it lies under every panel;
/// `paint_background` fills it once the panels are laid out.
pub fn backdrop(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.ctx().layer_painter(egui::LayerId::background()).add(egui::Shape::Noop)
}

/// The window's backdrop: the background colour, and over `lit` (the whole window, or only the conversation when it
/// does not go around) the gradient (pier-interface's, dithered and drifting if asked) or the picture.
/// `see_through`: the window was made see-through when it opened, so the material shows under what is not opaque.
pub fn paint_background(ui: &egui::Ui, at: egui::layers::ShapeIdx, s: &Settings, lit: egui::Rect, see_through: bool) {
    let t = theme(ui);
    let window = ui.ctx().content_rect();
    // Over a material, the background and its gradient keep the Opacity setting's share; the cards stay opaque.
    // Only a gradient goes over a see-through window: a picture covers what lies behind anyway.
    let keep = if see_through && s.material.see_through() && s.backdrop == Backdrop::Gradient {
        f32::from(s.opacity.clamp(20, 100)) / 100.0
    } else {
        1.0
    };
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
    let ctx = ui.ctx();
    for (layer, (s, share)) in layers.into_iter().enumerate() {
        // The picture once read; the gradient meanwhile.
        if s.backdrop == Backdrop::Picture
            && let Some(texture) = super::picture::texture(ctx, s.backdrop_image.as_deref())
        {
            // Windows' wallpaper: the part of it behind the window, as if Pier were a pane of frosted glass on the desktop.
            let behind = s.backdrop_image.is_none().then(|| super::picture::behind_window(texture.size())).flatten();
            let shown =
                t.over_picture(s.gradient_intensity).map_or_else(|| picture_share(is_dark(&t), s.gradient_intensity), |(shown, _)| shown);
            let tint = Color32::WHITE.gamma_multiply(share * shown);
            shapes.push(match behind {
                Some(uv) => {
                    // `lit` may be only part of the window (the conversation): its part of the window's share.
                    let f = |p: egui::Pos2| {
                        egui::pos2(
                            uv.left() + uv.width() * (p.x - window.left()) / window.width().max(1.0),
                            uv.top() + uv.height() * (p.y - window.top()) / window.height().max(1.0),
                        )
                    };
                    egui::Shape::image(texture.id(), lit, egui::Rect::from_min_max(f(lit.min), f(lit.max)), tint)
                }
                None => picture(&texture, lit, tint),
            });
            continue;
        }
        let drifting = s.gradient_drift && s.gradient != Gradient::Off && !super::motion::reduced();
        let time = drifting.then(|| {
            // A tenth of a second is under a pixel of the light's way: the light moves in tenths.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            ctx.input(|i| (i.time * 10.0).floor() / 10.0)
        });
        let dithered = s.dither && s.gradient != Gradient::Off;
        // 129 × 129 points: built again only when something it shows changes, not at each frame of a scroll.
        let key = GradientKey {
            lit,
            time,
            share,
            ppp: ctx.pixels_per_point(),
            colors: [t.bg, t.accent, t.link, t.fg],
            gradient: (s.gradient, s.gradient_intensity, s.gradient_colors, dithered),
        };
        let id = egui::Id::NULL.with(("gradient mesh", layer));
        let kept = ctx.data(|d| d.get_temp::<(GradientKey, Arc<egui::Mesh>)>(id)).filter(|(k, _)| *k == key);
        let gradient = kept.map_or_else(
            || {
                // Cells of a dozen pixels or so: the bends between their straight blends stay under what the eye catches.
                let mut gradient = gradient_mesh_at(&t, s, lit, 128, 0.0, time);
                for v in &mut gradient.vertices {
                    v.color = v.color.gamma_multiply(share);
                }
                if dithered {
                    dither(ctx, &mut gradient, &t);
                }
                let gradient = Arc::new(gradient);
                ctx.data_mut(|d| d.insert_temp(id, (key, gradient.clone())));
                gradient
            },
            |(_, gradient)| gradient,
        );
        shapes.push(gradient.into());
    }
    ctx.layer_painter(egui::LayerId::background()).set(at, egui::Shape::Vec(shapes));
}

/// Everything the window's gradient mesh is made from.
#[derive(Clone, PartialEq)]
struct GradientKey {
    lit: egui::Rect,
    time: Option<f64>,
    share: f32,
    ppp: f32,
    colors: [Color32; 4],
    gradient: (Gradient, u8, Option<[[u8; 3]; 2]>, bool),
}

/// How much of the picture shows through the theme's veil: from the Intensity setting, less over a light background
/// (a picture lit up to white turns grey).
fn picture_share(dark: bool, intensity: u8) -> f32 {
    let amount = f32::from(intensity) / 100.0;
    if dark { (0.1 + 1.2 * amount).min(0.85) } else { (0.08 + 0.8 * amount).min(0.6) }
}

/// `texture` over `rect`, covering it: cut to its proportions, centred.
fn picture(texture: &egui::TextureHandle, rect: egui::Rect, tint: Color32) -> egui::Shape {
    let [w, h] = texture.size();
    let (image, area) = (w as f32 / h.max(1) as f32, rect.aspect_ratio());
    let uv = if image > area {
        let part = area / image;
        egui::Rect::from_min_max(egui::pos2((1.0 - part) / 2.0, 0.0), egui::pos2((1.0 + part) / 2.0, 1.0))
    } else {
        let part = image / area;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - part) / 2.0), egui::pos2(1.0, (1.0 + part) / 2.0))
    };
    egui::Shape::image(texture.id(), rect, uv, tint)
}

fn is_dark(t: &Theme) -> bool {
    u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b()) <= 3 * 128
}

/// Where the light at `(u, v)` has drifted to `time` seconds in: the window's plane bent by two slow waves (47 and
/// 59 seconds), not at all at the start; a few hundredths of the window at most.
fn drift(u: f32, v: f32, time: f64) -> (f32, f32) {
    use std::f64::consts::TAU;
    let (a, b) = ((time / 47.0).fract() * TAU, (time / 59.0).fract() * TAU);
    let (a, b) = (a as f32, b as f32);
    let du = 0.06 * ((a + 2.0 * v).sin() - (2.0 * v).sin());
    let dv = 0.05 * ((b + 1.7 * u).sin() - (1.7 * u).sin());
    (u + du, v + dv)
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
    gradient_mesh_at(t, s, rect, n, least, None)
}

/// The gradient as `gradient_mesh` draws it, its light drifted to `time` seconds in if given.
fn gradient_mesh_at(t: &Theme, s: &Settings, rect: egui::Rect, n: usize, least: f32, time: Option<f64>) -> egui::Mesh {
    let (first, second) = gradient_colors(t, s);
    // A dark background takes light; a light one would turn grey with as much, so it takes a quarter.
    let strength = (f32::from(s.gradient_intensity) / 100.0 * if is_dark(t) { 1.0 } else { 0.25 }).max(least);
    let mut mesh = egui::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let (lu, lv) = time.map_or((u, v), |time| drift(u, v, time));
            let (amount, which) = gradient_light(s.gradient, lu, lv);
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

/// A pixel's own noise, 0 to 1, with no pattern across or down (a hash of its place): for textures drawn one texel a
/// pixel and wider than a tile (the veil, the picture), where the interleaved noise's slow drift down a column showed
/// as stripes.
pub fn white_noise(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ 0x9E37_79B9;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Interleaved gradient noise (Jimenez, 2014) at a texel, 0 to 1: no pattern the eye picks up, unlike a Bayer matrix.
fn noise(x: usize, y: usize) -> f32 {
    (52.982_918_f32 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract()
}

/// egui's scroll bars, kept for the pointer (drag the handle, click the track) but drawn invisible: `scroll_rail`
/// draws Pier's over them.
fn scroll_style() -> egui::style::ScrollStyle {
    let mut s = egui::style::ScrollStyle::floating();
    s.bar_width = 10.0;
    s.floating_width = 10.0;
    s.floating_allocated_width = 0.0;
    s.handle_min_length = 32.0;
    s.bar_inner_margin = 2.0;
    s.bar_outer_margin = 0.0;
    s.dormant_background_opacity = 0.0;
    s.active_background_opacity = 0.0;
    s.interact_background_opacity = 0.0;
    s.dormant_handle_opacity = 0.0;
    s.active_handle_opacity = 0.0;
    s.interact_handle_opacity = 0.0;
    s
}

/// `area` shown with Pier's scroll bar on the axes it scrolls (`[across, down]`); scrolling down, its content fades
/// out at an edge with more beyond instead of being cut.
pub fn scrolled<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    axes: [bool; 2],
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let mark = paint_mark(ui);
    let out = area.show(ui, add);
    if axes[1] {
        fade_scrolled(ui, mark, &out, EDGE_FADE);
    }
    scroll_rail(ui, &out, axes);
    out
}

/// How far content fades out at a scrolled edge with more beyond (points).
pub const EDGE_FADE: f32 = 24.0;

/// How long the rail stays after the content last moved (seconds).
const RAIL_LINGER: f64 = 0.9;

/// Pier's scroll bar over a scroll area that has just been shown, on the axes it scrolls (`[across, down]`): a slim
/// pill in the theme's accent, there only while you scroll or point at the area. Pointed at, it widens on a faint
/// track, and lights up fully while dragged.
pub fn scroll_rail<R>(ui: &egui::Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, axes: [bool; 2]) {
    scroll_rail_in(ui, out, axes, out.inner_rect);
}

/// `scroll_rail` along the edges of `view`, a rect around the area (a panel with margins: the rail at its very edge).
pub fn scroll_rail_in<R>(ui: &egui::Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, axes: [bool; 2], view: egui::Rect) {
    let t = theme(ui);
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let pointer = ctx.pointer_hover_pos();
    let down = ctx.input(|i| i.pointer.primary_down());
    // When the content last moved: the rail shows a while after.
    let moved_id = out.id.with("pier_rail_moved");
    let (last, at): (egui::Vec2, f64) = ctx.data(|d| d.get_temp(moved_id)).unwrap_or((out.state.clamped_offset(), f64::MIN));
    let at = if (last - out.state.clamped_offset()).length() > 0.5 { now } else { at };
    ctx.data_mut(|d| d.insert_temp(moved_id, (out.state.clamped_offset(), at)));
    let recent = now - at < RAIL_LINGER;
    if recent {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(RAIL_LINGER));
    }
    for d in 0..2 {
        let (content, size) = (out.content_size[d], out.inner_rect.size()[d]);
        if !axes[d] || content <= size + 1.0 {
            continue;
        }
        // The track, along the area's far edge, short of its ends.
        let along = if d == 1 { view.y_range() } else { view.x_range() };
        let track = egui::Rangef::new(along.min + 4.0, along.max - 4.0);
        let near = |p: egui::Pos2| view.contains(p) && if d == 1 { p.x > view.right() - 14.0 } else { p.y > view.bottom() - 14.0 };
        let on_bar = pointer.is_some_and(near);
        let over = pointer.is_some_and(|p| view.contains(p));
        let id = out.id.with(("pier_rail", d));
        let wide = ctx.animate_bool_with_time(id.with("wide"), on_bar, 0.15);
        let target = if on_bar {
            1.0
        } else if recent {
            0.8
        } else if over {
            0.45
        } else {
            0.0
        };
        let shown = ctx.animate_value_with_time(id.with("shown"), target, 0.2);
        if shown <= 0.0 {
            continue;
        }
        let len = (track.span() * size / content).clamp(32.0_f32.min(track.span()), track.span());
        let max = (content - size).max(1.0);
        let start = track.min + (track.span() - len) * (out.state.clamped_offset()[d] / max).clamp(0.0, 1.0);
        let width = 3.0 + 3.0 * wide;
        // Close against the area's edge.
        let edge = 1.0 + width / 2.0;
        let rect = |from: f32, to: f32| {
            if d == 1 {
                egui::Rect::from_x_y_ranges(view.right() - edge - width / 2.0..=view.right() - edge + width / 2.0, from..=to)
            } else {
                egui::Rect::from_x_y_ranges(from..=to, view.bottom() - edge - width / 2.0..=view.bottom() - edge + width / 2.0)
            }
        };
        let painter = ui.painter().with_clip_rect(view);
        if wide > 0.0 {
            painter.rect_filled(rect(track.min, track.max), CornerRadius::same(4), t.wash(0.06 * wide * shown));
        }
        let dragging = down && on_bar;
        let color = mix(mix(t.dim, t.accent, 0.55), t.accent, if dragging { 1.0 } else { wide });
        painter.rect_filled(rect(start, start + len), CornerRadius::same(4), color.gamma_multiply(shown));
    }
}

/// A message on a band of its colour (`t.yellow` a warning, `t.red` an error): the alert icon, the words, then
/// `actions` (buttons) at the right. Every warning and error in Pier looks the same this way.
pub fn notice<R>(ui: &mut egui::Ui, color: Color32, text: &str, actions: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let t = theme(ui);
    egui::Frame::new()
        .fill(t.tint(color, 0.12))
        .stroke(Stroke::new(1.0, t.tint(color, 0.28)))
        .corner_radius(radius(ui))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
                // A success says so by its icon too, not by its green alone.
                let icon = if color == t.green { icons::CHECK } else { icons::CIRCLE_ALERT };
                ui.add(image(icon, 16.0).tint(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let r = actions(ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(text).color(t.fg)).wrap());
                    });
                    r
                })
                .inner
            })
            .inner
        })
        .inner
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

/// `body` in the conversation's column: as wide as the reading column at most, centred in what is left.
pub fn in_column<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let room = ui.available_width();
    let width = room.min(super::transcript_view::COLUMN);
    let rect = egui::Rect::from_min_size(egui::pos2(ui.cursor().left() + (room - width) / 2.0, ui.cursor().top()), egui::vec2(width, 0.0));
    let child = ui.scope_builder(egui::UiBuilder::new().max_rect(rect.with_max_y(ui.max_rect().bottom())), |ui| {
        ui.set_width(width);
        body(ui)
    });
    child.inner
}

/// The Corners setting's radius.
pub fn radius(ui: &egui::Ui) -> u8 {
    ui.visuals().widgets.noninteractive.corner_radius.nw
}

/// The main button of a place: Start, Allow.
/// Add it right away: its hover is read from the widget that takes the next id.
pub fn primary(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let t = theme(ui);
    // A set fill replaces egui's hover and press: they are mixed into it here instead.
    let (lit, pressed) = next_lit(ui);
    let fill = mix(mix(t.primary, t.accent, 0.22 * lit), t.bg, 0.18 * pressed);
    egui::Button::new(RichText::new(text).color(t.primary_fg)).fill(fill)
}

/// `primary` with text laid out by the caller (coloured `primary_fg` there).
pub fn primary_with(ui: &egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    let t = theme(ui);
    let (lit, pressed) = next_lit(ui);
    let fill = mix(mix(t.primary, t.accent, 0.22 * lit), t.bg, 0.18 * pressed);
    egui::Button::new(text.into()).fill(fill)
}

/// How lit (hover, faded in) and pressed the widget about to be added is, from its response on the last frame: for
/// buttons given a fill, which egui then draws the same in every state.
pub fn next_lit(ui: &egui::Ui) -> (f32, f32) {
    let id = ui.next_auto_id();
    let r = ui.ctx().read_response(id);
    let hovered = r.as_ref().is_some_and(|r| r.hovered() && r.enabled());
    let pressed = r.as_ref().is_some_and(|r| r.is_pointer_button_down_on() && r.enabled());
    let lit = super::motion::hover(ui.ctx(), id.with("pier_lit"), hovered);
    (lit, if pressed { 1.0 } else { 0.0 })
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

/// Pi at work: an arc going round a faint ring in `rect`, drawn as lines (sharp at any size and scale) and at the
/// screen's own rate, so it turns smoothly. Its length breathes as it goes, so it reads as alive rather than as a
/// turning picture. Still, a quarter arc, when Animations are off.
pub fn spinner(ui: &egui::Ui, rect: egui::Rect, size: f32, color: Color32) {
    use std::f32::consts::TAU;
    let (start, sweep) = if super::motion::reduced() {
        (-TAU / 4.0, TAU / 4.0)
    } else {
        ui.ctx().request_repaint();
        let t = ui.input(|i| i.time) as f32;
        // A turn in 0.9 s, the arc between a tenth and nearly three quarters of the ring every 1.6 s.
        let breath = 0.5 - 0.5 * (t * TAU / 1.6).cos();
        let sweep = TAU * (0.1 + 0.6 * breath);
        (t * TAU / 0.9 + 0.5 * TAU * breath - TAU / 4.0, sweep)
    };
    let ppp = ui.ctx().pixels_per_point();
    let width = ((size / 8.0) * ppp).round().max(1.5) / ppp;
    let radius = size / 2.0 - width / 2.0 - 0.5;
    let center = rect.center();
    let painter = ui.painter();
    painter.circle_stroke(center, radius, egui::Stroke::new(width, color.gamma_multiply(0.18)));
    let steps = ((sweep * radius * ppp) / 1.5).ceil().clamp(8.0, 96.0) as usize;
    let points: Vec<egui::Pos2> =
        (0..=steps).map(|k| center + radius * egui::Vec2::angled(start + sweep * k as f32 / steps as f32)).collect();
    painter.add(egui::Shape::line(points.clone(), egui::Stroke::new(width, color)));
    // Round ends.
    for p in [points[0], points[points.len() - 1]] {
        painter.circle_filled(p, width / 2.0, color);
    }
}

/// How far down a galley its first line's baseline is.
pub fn baseline(g: &egui::Galley) -> f32 {
    g.rows.first().and_then(|r| r.glyphs.first().map(|glyph| r.pos.y + glyph.pos.y)).unwrap_or(g.size().y)
}

/// `spinner` as a widget of its own, `size` square.
pub fn spinning(ui: &mut egui::Ui, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    spinner(ui, rect, size, color);
    response
}

/// A square icon button (28 px, a 16 px icon), quiet until hovered; `on` keeps it lit (a chosen view).
pub fn icon_button(ui: &mut egui::Ui, icon: icons::Icon, hint: &str, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    icon_button_in(ui, rect, response, icon, hint, on)
}

/// An icon button's look, at rest, that takes no pointer: where a button would light up under a pointer that has
/// not moved toward it.
pub fn icon_still(ui: &mut egui::Ui, icon: icons::Icon) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
    let t = theme(ui);
    paint_icon(ui, icon, rect, 16.0, t.dim);
}

/// As `icon_button`, in `rect`, already sensed (`response`): a button that reaches past its row's edge, as Copy
/// under an answer does to line its icon up with the text, without moving the row.
pub fn icon_button_in(
    ui: &egui::Ui,
    rect: egui::Rect,
    response: egui::Response,
    icon: icons::Icon,
    hint: &str,
    on: bool,
) -> egui::Response {
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    if ui.is_rect_visible(rect) {
        let t = theme(ui);
        let lit = hover_fade(ui, &response, enabled && response.hovered());
        if lit > 0.0 {
            ui.painter().rect_filled(rect, radius(ui), t.wash(0.08 * lit));
        }
        let color = if !enabled {
            t.tint(t.dim, 0.5)
        } else if on {
            t.fg
        } else {
            mix(t.dim, t.fg, lit)
        };
        paint_icon(ui, icon, rect, 16.0, color);
        focus_ring(ui, &response, rect);
    }
    response.tip(hint)
}

/// White or black, whichever reads better on `fill` (a red Delete button: white on a light theme's red read at 2.3:1).
pub fn ink_on(fill: Color32) -> Color32 {
    if contrast(Color32::WHITE, fill) >= contrast(Color32::BLACK, fill) { Color32::WHITE } else { Color32::BLACK }
}

/// Where Tab is, for the keyboard: a ring around a hand-drawn control that has the focus. The mouse never gives these
/// the focus, so nothing changes for a click. Readable (4.5:1) on the background, whatever the theme's accent.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
    if response.has_focus() {
        let t = theme(ui);
        let ring = readable_on(t.accent, t.fg, &[t.bg, t.card]);
        ui.painter().rect_stroke(rect, radius(ui), Stroke::new(1.5, ring), egui::StrokeKind::Inside);
    }
}

/// At the end of each frame: the field with the keyboard and whether a menu is open. egui takes the focus off a field
/// and closes a menu on Escape before Pier sees the key, so asking then says "nothing".
pub fn remember_keys(ctx: &egui::Context) {
    let kept = (ctx.memory(|m| m.focused()), egui::Popup::is_any_open(ctx));
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("keys before"), kept));
}

/// The field that had the keyboard when this frame's keys were pressed, and whether a menu was open.
pub fn keys_before(ctx: &egui::Context) -> (Option<egui::Id>, bool) {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with("keys before"))).unwrap_or_default()
}

/// Escape pressed for what is under it: no field nor menu had it.
pub fn escape(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape)) && keys_before(ctx) == (None, false)
}

/// How lit a control is under the pointer, 0 to 1: a hover's tint fades in, and out a little slower.
pub fn hover_fade(ui: &egui::Ui, response: &egui::Response, on: bool) -> f32 {
    super::motion::hover(ui.ctx(), response.id.with("pier_hover"), on)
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

/// The colours a project's mark is picked among.
pub const PROJECT_COLORS: [[u8; 3]; 8] =
    [[124, 92, 255], [64, 140, 230], [40, 160, 120], [220, 130, 50], [210, 80, 120], [120, 120, 140], [200, 70, 60], [150, 160, 50]];

/// The icons a project may show instead of its letter: key (as kept), icon, what it says.
pub const PROJECT_ICONS: &[(&str, icons::Icon, &str)] = &[
    ("code", icons::FILE_CODE, "Code"),
    ("text", icons::FILE_TEXT, "Writing"),
    ("terminal", icons::TERMINAL, "Scripts"),
    ("cpu", icons::CPU, "Hardware"),
    ("branch", icons::GIT_BRANCH, "Repository"),
    ("zap", icons::ZAP, "Automation"),
    ("palette", icons::PALETTE, "Design"),
    ("bulb", icons::LIGHTBULB, "Ideas"),
    ("globe", icons::GLOBE, "Website"),
    ("database", icons::DATABASE, "Data"),
    ("server", icons::SERVER, "Server"),
    ("phone", icons::SMARTPHONE, "Mobile app"),
    ("game", icons::GAMEPAD_2, "Game"),
    ("music", icons::MUSIC, "Music"),
    ("camera", icons::CAMERA, "Photo"),
    ("film", icons::FILM, "Video"),
    ("book", icons::BOOK_OPEN, "Docs"),
    ("flask", icons::FLASK_CONICAL, "Experiment"),
    ("rocket", icons::ROCKET, "Launch"),
    ("bot", icons::BOT, "Bot"),
    ("brain", icons::BRAIN, "AI"),
    ("chart", icons::CHART_LINE, "Analytics"),
    ("cloud", icons::CLOUD, "Cloud"),
    ("lock", icons::LOCK, "Security"),
    ("cart", icons::SHOPPING_CART, "Shop"),
    ("briefcase", icons::BRIEFCASE, "Work"),
    ("school", icons::GRADUATION_CAP, "Learning"),
    ("puzzle", icons::PUZZLE, "Plugin"),
    ("package", icons::PACKAGE, "Library"),
    ("wrench", icons::WRENCH, "Tools"),
    ("pen", icons::PEN_TOOL, "Drawing"),
    ("house", icons::HOUSE, "Home"),
    ("map", icons::MAP, "Maps"),
    ("leaf", icons::LEAF, "Nature"),
    ("heart", icons::HEART, "Personal"),
    ("star", icons::STAR, "Favourite"),
    ("coffee", icons::COFFEE, "Side project"),
];

/// A mark for `name` with no look of its own (Pi's), painted in `rect`, with corners of `corner`.
pub fn paint_project_mark(painter: &egui::Painter, rect: egui::Rect, name: &str, corner: u8) {
    paint_project_mark_as(painter, rect, name, corner, None, None, None);
}

/// `folder`'s mark, as the user set it (its name, icon and colour), painted in `rect`.
pub fn paint_folder_mark(painter: &egui::Painter, rect: egui::Rect, folder: &std::path::Path, corner: u8) {
    let name = super::folder_name(folder);
    let look = pier::projects::look_of(folder);
    let picture = look.as_ref().and_then(pier::projects::Look::picture_path);
    paint_project_mark_as(
        painter,
        rect,
        &name,
        corner,
        look.as_ref().and_then(|l| l.color),
        look.as_ref().and_then(|l| l.icon.as_deref()),
        picture.as_deref(),
    );
}

/// A project's colour: the one it was given, else one picked from its name.
pub fn project_color(name: &str, given: Option<[u8; 3]>, t: &Theme) -> Color32 {
    let hash = name.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)));
    project_tone(given.unwrap_or(PROJECT_COLORS[hash % 6]), t)
}

/// A mark as `paint_project_mark` draws it, its colour and icon given (the settings' preview of a change).
pub fn paint_project_mark_as(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    corner: u8,
    color: Option<[u8; 3]>,
    icon: Option<&str>,
    picture: Option<&std::path::Path>,
) {
    // The user's picture, filling the mark: over the colour and the icon.
    if let Some(texture) = picture.and_then(|p| project_picture(painter.ctx(), p)) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.add(egui::epaint::RectShape::filled(rect, corner, Color32::WHITE).with_texture(texture.id(), uv));
        return;
    }
    let t = Theme::of(painter.ctx().global_style().visuals.dark_mode);
    painter.rect_filled(rect, corner, project_color(name, color, &t));
    if let Some((_, icon, _)) = icon.and_then(|k| PROJECT_ICONS.iter().find(|(key, ..)| *key == k)) {
        let size = egui::vec2(rect.width(), rect.width()) * 0.7;
        // Through the image loader (a painter has no `Ui` to paint an `Image` with); drawn once it is ready.
        if let Ok(egui::load::TexturePoll::Ready { texture }) = image(*icon, size.x).load_for_size(painter.ctx(), size) {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id, egui::Rect::from_center_size(rect.center(), size), uv, Color32::WHITE);
        }
        return;
    }
    let letter = name.trim_start_matches(['~', '/', '\\', '.']).chars().next().unwrap_or('?').to_uppercase().to_string();
    let font = egui::FontId::new(rect.height() * 0.625, bold());
    // Centred on the letter's ink, not on its line (which keeps room below for descenders and sets a capital off).
    let galley = painter.layout_no_wrap(letter, font, Color32::WHITE);
    let ink = galley.rows.first().map(|r| r.visuals.mesh_bounds).filter(|b| b.is_positive());
    let middle = ink.map_or(galley.rect.center(), |b| b.center());
    // To a pixel of the screen, not a point: at 150 %, a point is a pixel and a half.
    let px = painter.ctx().pixels_per_point();
    painter.galley(((rect.center() - middle.to_vec2()).to_vec2() * px).round().to_pos2() / px, galley, Color32::WHITE);
}

/// A project's picture as a texture, read once (a small PNG `import_picture` made); `None` when it can't be read.
fn project_picture(ctx: &egui::Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::NULL.with(("project picture", path));
    if let Some(found) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return found;
    }
    let texture = image::open(path).ok().map(|i| {
        let rgba = i.to_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        ctx.load_texture("project picture", image, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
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
    let (lit, pressed) = next_lit(ui);
    let fill = t.tint(t.accent, 0.10 + 0.08 * lit + 0.06 * pressed);
    let button = egui::Button::new((current, egui::Atom::grow(), chevron)).min_size(egui::vec2(184.0, 32.0)).fill(fill);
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
        let galley = painter.layout_no_wrap(value.to_string(), egui::FontId::proportional(text::MICRO), t.fg);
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
            // An option not chosen brightens and takes a faint tint under the pointer.
            let (hover, _) = next_lit(ui);
            let text = RichText::new(label).color(mix(t.dim, t.fg, lit.max(0.7 * hover)));
            let fill = if on { Color32::TRANSPARENT } else { t.wash(0.06 * hover) };
            let r = ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(0.0, 26.0)));
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
            focus_ring(ui, &r, r.rect);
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
        // On whole physical pixels, the knob as far from the top as from the bottom: at 125 % or 150 % the track
        // fell between pixels, its outline blurred and the knob sat a pixel low.
        let ppp = ctx.pixels_per_point();
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ppp);
        let height = (rect.height() * ppp).round();
        let side = height - 2.0 * ((height - 12.0 * ppp) / 2.0).round();
        let gap = (height - side) / 2.0 / ppp;
        // Its outline a whole number of pixels thick: 1.5 at 150 % left half a grey line.
        ui.painter().rect(rect, r, fill, Stroke::new(ppp.round().max(1.0) / ppp, edge), egui::StrokeKind::Inside);
        let side = side / ppp;
        let left = egui::lerp((rect.left() + gap)..=(rect.right() - gap - side), how_on);
        let left = if how_on == 0.0 || how_on == 1.0 { left } else { (left * ppp).round() / ppp };
        let knob = egui::Rect::from_min_size(egui::pos2(left, rect.top() + gap), egui::vec2(side, side));
        let knob_color = mix(t.tint(t.fg, 0.5), t.accent, tint);
        ui.painter().rect_filled(knob, (r - 4.0).max(0.0), knob_color);
        focus_ring(ui, &response, rect.expand(2.0));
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
    ACCENT.store(s.accent.map_or(0, packed), Ordering::Relaxed);
    FROM_PICTURE.store(s.accent_from_picture, Ordering::Relaxed);
    ON_PICTURE.store(s.backdrop == Backdrop::Picture, Ordering::Relaxed);
    PICTURE_ACCENT_DRAWN.store(PICTURE_ACCENT.load(Ordering::Relaxed), Ordering::Relaxed);
    PICTURE_RANGE_DRAWN.store(PICTURE_RANGE.load(Ordering::Relaxed), Ordering::Relaxed);
    INTENSITY.store(s.gradient_intensity, Ordering::Relaxed);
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
    if (before.gradient, before.gradient_colors, before.backdrop) != (s.gradient, s.gradient_colors, s.backdrop) {
        *GRADIENT_FROM.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((before.clone(), std::time::Instant::now()));
    }
}

/// Once a frame: while a theme or gradient change is under way, its next step. `true` when a theme change has just
/// ended (what was set once from the theme, the window's own background, is set again).
pub fn tick(ctx: &egui::Context, s: &Settings) -> bool {
    // The accent from the picture: read even when the backdrop is the gradient; once its colour is found (or
    // changes, as the wallpaper does), the theme fades to it.
    if s.accent_from_picture || s.backdrop == Backdrop::Picture {
        let _ = super::picture::texture(ctx, s.backdrop_image.as_deref());
        let found = (PICTURE_ACCENT.load(Ordering::Relaxed), PICTURE_RANGE.load(Ordering::Relaxed));
        if found != (PICTURE_ACCENT_DRAWN.load(Ordering::Relaxed), PICTURE_RANGE_DRAWN.load(Ordering::Relaxed)) {
            let from = Theme::of(ctx.global_style().visuals.dark_mode);
            PICTURE_ACCENT_DRAWN.store(found.0, Ordering::Relaxed);
            PICTURE_RANGE_DRAWN.store(found.1, Ordering::Relaxed);
            if !super::motion::reduced() {
                *FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Fade { from, start: std::time::Instant::now() });
            } else {
                let radius = s.corners.radius();
                ctx.set_visuals_of(egui::Theme::Dark, visuals(true, radius));
                ctx.set_visuals_of(egui::Theme::Light, visuals(false, radius));
            }
        }
    }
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
    /// Along a wide row: where the pointer was when the help came, which it stays under.
    x: Option<f32>,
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
    // Asked by every widget with help at every frame: only one under the pointer (or whose tip is open) can show it,
    // as egui's own Tooltip decides; the rest stop here, before the theme, the frame and the text are worked out.
    if !(response.contains_pointer() || response.is_tooltip_open() || ctx.memory(|m| m.everything_is_visible())) {
        return;
    }
    // It comes in from 4 px further out (with egui's fade); from one icon to the next it is simply there.
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let seen = ctx.data(|d| d.get_temp::<TipSeen>(tip_key()));
    let same = seen.filter(|s| s.id == response.id && s.pass + 1 >= pass);
    let (since, slides) = match seen {
        Some(s) if same.is_some() => (s.since, s.slides),
        Some(s) if now - s.at < 0.5 => (now, false),
        _ => (now, true),
    };
    // Every widget with help asks on every frame: only a help that shows asks for the next frame.
    let length = super::motion::length(0.12);
    let arrived = if slides && length > 0.0 { super::motion::ease_out((now - since) as f32 / length) } else { 1.0 };
    // A disabled widget says why too (Allow while it arms, Queue for after).
    let tip = if response.enabled() {
        egui::containers::Tooltip::for_enabled(response)
    } else {
        egui::containers::Tooltip::for_disabled(response)
    };
    let mut tip = tip.gap(TIP_GAP + 4.0 * (1.0 - arrived)).width(TIP_WIDTH);
    let rect = response.rect;
    // In the rail, to the right; along a row wider than 400 points, where the pointer was when it came (it stays there
    // while the pointer moves on the row); elsewhere centred under (or over) it.
    let x = match same.and_then(|s| s.x) {
        Some(x) => Some(x),
        // Wider than a button can be: a settings row, a card across the page.
        None => ctx.input(|i| i.pointer.hover_pos()).map(|p| p.x).filter(|_| rect.width() > 400.0),
    };
    let anchor = match x {
        Some(x) => egui::Rect::from_x_y_ranges(x..=x, rect.y_range()),
        None => rect,
    };
    const BESIDE: [egui::RectAlign; 3] = [egui::RectAlign::RIGHT, egui::RectAlign::BOTTOM, egui::RectAlign::TOP];
    const UNDER: [egui::RectAlign; 4] = [egui::RectAlign::BOTTOM, egui::RectAlign::TOP, egui::RectAlign::RIGHT, egui::RectAlign::LEFT];
    const OVER: [egui::RectAlign; 4] = [egui::RectAlign::TOP, egui::RectAlign::BOTTOM, egui::RectAlign::RIGHT, egui::RectAlign::LEFT];
    // Near the window's foot (the composer, the column's last line) the help opens upwards: under, it had no room and
    // was pushed back over its own widget.
    let low = rect.bottom() > ctx.content_rect().bottom() - 120.0;
    let aligns: &'static [egui::RectAlign] = if rect.right() <= 56.0 {
        &BESIDE
    } else if low {
        &OVER
    } else {
        &UNDER
    };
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
                    let g = ui.painter().layout_no_wrap(k.clone(), egui::FontId::proportional(text::MICRO), t.dim);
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
        ctx.data_mut(|d| d.insert_temp(tip_key(), TipSeen { id: response.id, pass, since, at: now, slides, x }));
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
                let mut tessellator = egui::epaint::Tessellator::new(pixels_per_point, options, font_size, vec![]);
                // Only what shows: a file's text is one shape of thousands of lines, its hidden ones left out.
                tessellator.set_clip_rect(clipped.clip_rect);
                tessellator.tessellate_shape(shape, &mut mesh);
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
    fn colours_go_to_hsl_and_back_and_lean_toward_the_accent() {
        for c in [Color32::from_rgb(242, 104, 92), Color32::from_rgb(20, 200, 90), Color32::from_rgb(40, 40, 200), Color32::GRAY] {
            let (h, s, l) = to_hsl(c);
            let back = from_hsl(h, s, l);
            assert!((i16::from(back.r()) - i16::from(c.r())).abs() <= 1 && (i16::from(back.b()) - i16::from(c.b())).abs() <= 1, "{c:?}");
        }
        // A green leans toward a blue accent, 20° at most, and stays a green.
        let green = Color32::from_rgb(110, 190, 120);
        let (h0, _, _) = to_hsl(green);
        let (h1, _, _) = to_hsl(harmonize(green, Color32::from_rgb(60, 120, 250)));
        assert!(h1 > h0 && h1 - h0 <= 20.5, "{h0} → {h1}");
        // Pier's bright amber over a muted teal (a wallpaper's): as quiet as the teal, still an amber.
        let amber = Color32::from_rgb(224, 170, 60);
        let (ha, sa, _) = to_hsl(amber);
        let (hm, sm, _) = to_hsl(harmonize(amber, Color32::from_rgb(90, 150, 150)));
        assert!(sm < sa - 0.15 && sm >= 0.34 && (hm - ha).abs() <= 20.5, "{sa} → {sm}, {ha} → {hm}");
        // A grey accent moves nothing.
        assert_eq!(harmonize(green, Color32::GRAY), green);
        // The picture's colour, light on dark and deep on light.
        let (_, _, dark) = to_hsl(picture_accent(Color32::from_rgb(200, 80, 40), true));
        let (_, _, light) = to_hsl(picture_accent(Color32::from_rgb(200, 80, 40), false));
        assert!(dark > 0.65 && light < 0.45);
    }

    #[test]
    fn the_light_drifts_a_little_from_where_it_starts() {
        assert_eq!(drift(0.3, 0.7, 0.0), (0.3, 0.7), "at the start, where the style puts it");
        for time in [5.0, 20.0, 40.0, 1e6] {
            let (u, v) = drift(0.3, 0.7, time);
            assert!((u - 0.3).abs() <= 0.12 && (v - 0.7).abs() <= 0.1, "{time} s: ({u}, {v})");
        }
        assert_ne!(drift(0.3, 0.7, 20.0), (0.3, 0.7), "it moves");
    }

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

#[cfg(test)]
mod contrast_tests {
    use super::*;
    use pier::settings::Look::*;

    const LOOKS_TESTED: [Look; 18] = [
        Pier, Graphite, Paper, Midnight, Nord, Catppuccin, Gruvbox, TokyoNight, RosePine, Everforest, Solarized, Github, Dracula, OneDark,
        Kanagawa, Ayu, Monokai, Flexoki,
    ];

    /// The user's wallpaper had white clouds, and Flexoki's greys were lost on them.
    #[test]
    fn text_reads_over_any_picture_in_every_look() {
        for look in LOOKS_TESTED {
            for dark in [true, false] {
                let t = Theme::of_look(look, dark);
                let (share, under) = t.over([0, 255], 100);
                assert!(share > 0.1, "{look:?}: the picture still shows ({share})");
                let t = t.readable_over(&[under]);
                for (name, c) in
                    [("text", t.fg), ("grey", t.dim), ("links", t.link), ("green", t.green), ("red", t.red), ("yellow", t.yellow)]
                {
                    let r = contrast(c, under);
                    let least = if name == "text" { OVER_PICTURE } else { READABLE };
                    assert!(r >= least - 0.05, "{look:?} ({}): {name} at {r:.2}:1", if dark { "dark" } else { "light" });
                }
                // A picture already dark (light, in a light theme) is not held back.
                let calm = if dark { [0, 20] } else { [235, 255] };
                assert_eq!(t.over(calm, 60).0, picture_share(dark, 60), "{look:?}");
            }
        }
    }

    #[test]
    fn every_look_reads_at_aa() {
        for look in LOOKS_TESTED {
            for dark in [true, false] {
                let t = Theme::of_look(look, dark);
                let states = [("green", t.green), ("red", t.red), ("yellow", t.yellow)];
                for (name, c) in [("text", t.fg), ("secondary text", t.dim), ("links", t.link)].into_iter().chain(states) {
                    for (on, b) in [("background", t.bg), ("cards", t.card)] {
                        let r = contrast(c, b);
                        assert!(r >= READABLE - 0.05, "{look:?} ({}): {name} on {on} at {r:.2}:1", if dark { "dark" } else { "light" });
                    }
                }
                let r = contrast(t.primary_fg, t.primary);
                assert!(r >= READABLE - 0.05, "{look:?} ({}): a main button's text at {r:.2}:1", if dark { "dark" } else { "light" });
            }
        }
    }
}
