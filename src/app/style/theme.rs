//! The window's colours: each look's, the accent and the picture's over them, all kept readable, and the change from
//! one theme to the next.

use super::backdrop::{GRADIENT_FROM, picture_share};
use super::tip::TRANSLUCENT_TIPS;
use crate::app::{motion, picture};
use eframe::egui::{self, Color32, CornerRadius, Shadow, Stroke};
use pier::settings::{self, Backdrop, Look, Settings};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

/// The theme's colors and how boxes are drawn; everything else is mixed from them.
#[derive(Clone, PartialEq)]
pub struct Theme {
    pub bg: Color32,
    /// Cards: the composer, settings groups, the right column's sections, your messages.
    pub card: Color32,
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
    /// Links and file names.
    pub link: Color32,
    /// An ordinary button's tint at rest: the colour laid over the background and how much.
    pub button: (Color32, f32),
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

fn from_hsl(h: f32, s: f32, l: f32) -> Color32 {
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

/// Hue `h` turned toward `to` by the short way round: `share` of the way, `most` degrees at most.
fn lean(h: f32, to: f32, share: f32, most: f32) -> f32 {
    let diff = (to - h + 540.0).rem_euclid(360.0) - 180.0;
    h + diff.signum() * (diff.abs() * share).min(most)
}

/// `c` turned a little toward `toward`'s hue (half the way, 20° at most), as Material's harmonize: a theme's green,
/// red and yellow stay what they say, and sit with its accent.
fn harmonize(c: Color32, toward: Color32) -> Color32 {
    let ((h, s, l), (to, ts, _)) = (to_hsl(c), to_hsl(toward));
    if ts < 0.15 {
        return c; // a grey accent has no hue to lean to
    }
    // The hue leans little, so a warning stays a warning, and the vividness goes halfway to the accent's: a muted
    // palette (a wallpaper's) gets muted states, not Pier's bright amber over it.
    let vivid = (s * 0.5 + ts * 0.5).clamp(0.35, s.max(0.35));
    from_hsl(lean(h, to, 0.5, 20.0), vivid, l)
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
    let h = if ts < 0.15 { h } else { lean(h, to, 0.3, 15.0) };
    // A grey theme keeps some colour, so marks still tell projects apart; a vivid one does not make them louder.
    let vivid = if ts < 0.15 { s.min(0.45) } else { s.min(ts.clamp(0.3, 0.6)) };
    from_hsl(h, vivid, if is_dark(t) { 0.5 } else { 0.42 })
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

/// The theme's change: every colour goes from the old theme's to the new one's.
static FADE: std::sync::Mutex<Option<Fade>> = std::sync::Mutex::new(None);

/// How far a change of colours begun at `start` has come; `None` once over.
pub(super) fn progress(start: std::time::Instant) -> Option<f32> {
    let p = start.elapsed().as_secs_f32() / motion::length(motion::THEME).max(f32::EPSILON);
    (p < 1.0).then(|| motion::eased(p))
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
fn contrast(a: Color32, b: Color32) -> f32 {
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
pub fn readable_on(c: Color32, toward: Color32, on: &[Color32]) -> Color32 {
    reaching(READABLE, c, toward, on)
}

/// `readable_on`, at another contrast.
fn reaching(least: f32, c: Color32, toward: Color32, on: &[Color32]) -> Color32 {
    let mut out = c;
    for step in 1..=20 {
        if on.iter().all(|b| contrast(out, *b) >= least) {
            break;
        }
        out = mix(c, toward, step as f32 / 20.0);
    }
    out
}

/// `code` coloured by kind of word for the languages egui knows, each colour readable where code is shown (egui's own
/// are too pale for a light theme, more so over a picture).
pub fn code(ui: &egui::Ui, code: &str, language: &str) -> egui::text::LayoutJob {
    use egui_extras::syntax_highlighting::{CodeTheme, highlight};
    let mut job = highlight(ui.ctx(), ui.style(), &CodeTheme::from_style(ui.style()), code, language);
    let t = theme(ui);
    let dark = is_dark(&t);
    // A handful of colours, thousands of words: each is worked out once per theme, for a diff colours line by line.
    thread_local!(static SEEN: std::cell::RefCell<std::collections::HashMap<[Color32; 4], Color32>> = Default::default());
    SEEN.with_borrow_mut(|seen| {
        if seen.len() > 1000 {
            seen.clear(); // a theme being tuned by hand
        }
        let mut kept: Vec<egui::text::LayoutSection> = Vec::with_capacity(job.sections.len());
        for mut section in std::mem::take(&mut job.sections) {
            let from = section.format.color;
            section.format.color = *seen
                .entry([from, t.bg, t.card, t.fg])
                .or_insert_with(|| readable_hue(from, dark, &[t.bg, t.card, mix(t.card, t.fg, 0.045)]));
            // Neighbours of one colour, and spaces, as one piece: each piece costs at every frame.
            let range = section.byte_range.start.0..section.byte_range.end.0;
            match kept.last_mut() {
                Some(last)
                    if last.byte_range.end == section.byte_range.start
                        && section.leading_space == 0.0
                        && (last.format == section.format || job.text[range].trim().is_empty()) =>
                {
                    last.byte_range.end = section.byte_range.end;
                }
                _ => kept.push(section),
            }
        }
        job.sections = kept;
    });
    job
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

impl Theme {
    /// Text, secondary text and links readable on the background and on cards (WCAG AA, 4.5:1): an editor's palette
    /// whose greys are too faint gets them a little nearer the text colour, the text a little nearer black or white.
    fn readable(self) -> Self {
        self.readable_over(&[])
    }

    /// `readable`, on `also` too.
    fn readable_over(mut self, also: &[Color32]) -> Self {
        let on = [&[self.bg, self.card], also].concat();
        let dark = is_dark(&self);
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
        match fade.as_ref().and_then(|f| Some((&f.from, progress(f.start)?))) {
            Some((from, k)) => from.blend(&t, k),
            None => t,
        }
    }

    /// `self` on its way to `to`, `k` of the way (0 to 1).
    fn blend(&self, to: &Self, k: f32) -> Self {
        let m = |a: Color32, b: Color32| mix(a, b, k);
        Self {
            bg: m(self.bg, to.bg),
            card: m(self.card, to.card),
            fg: m(self.fg, to.fg),
            dim: m(self.dim, to.dim),
            line: m(self.line, to.line),
            accent: m(self.accent, to.accent),
            primary: m(self.primary, to.primary),
            primary_fg: m(self.primary_fg, to.primary_fg),
            green: m(self.green, to.green),
            red: m(self.red, to.red),
            yellow: m(self.yellow, to.yellow),
            link: m(self.link, to.link),
            button: (m(self.button.0, to.button.0), egui::lerp(self.button.1..=to.button.1, k)),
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
            (t.accent, t.link, t.button) = (c, c, (c, 0.16));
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
    pub(super) fn over_picture(&self, intensity: u8) -> Option<(f32, Color32)> {
        let range = unpacked(PICTURE_RANGE_DRAWN.load(Ordering::Relaxed)).filter(|_| ON_PICTURE.load(Ordering::Relaxed))?;
        Some(self.over([range.g(), range.b()], intensity))
    }

    /// `over_picture`, for a picture going from one grey to another.
    fn over(&self, [darkest, lightest]: [u8; 2], intensity: u8) -> (f32, Color32) {
        let dark = is_dark(self);
        let hardest = Color32::from_gray(if dark { lightest } else { darkest });
        let mut share = picture_share(dark, intensity);
        let ink = if dark { Color32::WHITE } else { Color32::BLACK };
        while share > 0.05 && contrast(ink, mix(self.bg, hardest, share)) < PICTURE_ROOM {
            share -= 0.01;
        }
        (share, mix(self.bg, hardest, share))
    }

    /// A look's colors, without the accent chosen in the settings (the list of themes shows each look's own).
    pub fn of_look(look: Look, dark: bool) -> Self {
        let rgb = Color32::from_rgb;
        let [green, red, yellow] = pier_states(dark);
        // bg, field (cards, your messages), fg, dim, line, accent, link.
        let make = |bg: Color32, field, fg, dim, line, accent: Color32, link| {
            let mut t = Self {
                bg,
                card: field,
                fg,
                dim,
                line,
                accent,
                primary: bg,
                primary_fg: fg,
                green,
                red,
                yellow,
                link,
                // Buttons: every one an accent tint (16%), the main one of a place a stronger one (38%).
                button: (accent, 0.16),
                mood: None,
            };
            t.primary = t.tint(accent, 0.38);
            t.readable()
        };
        let mut t = match (look, dark) {
            // Pier dark and Pier light: the accent is the text colour.
            (Look::Pier, true) => make(
                rgb(20, 20, 20),
                rgb(27, 27, 27),
                rgb(236, 236, 236),
                // No darker: small grey text at 154 read as blurred on near-black.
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

/// Puts `color` behind the parts of `job` in `ranges` (bytes of its text, between two letters; in order, apart).
pub fn tint_words(job: &mut egui::text::LayoutJob, ranges: &[(usize, usize)], color: Color32) {
    let mut sections = Vec::new();
    for s in std::mem::take(&mut job.sections) {
        let (start, end): (usize, usize) = (s.byte_range.start.into(), s.byte_range.end.into());
        // Those in this piece only: a line can have a hundred of each.
        let ranges = &ranges[ranges.partition_point(|r| r.1 <= start)..];
        let ranges = &ranges[..ranges.partition_point(|r| r.0 < end)];
        let mut cuts = vec![start, end];
        cuts.extend(ranges.iter().flat_map(|&(a, b)| [a, b]).filter(|x| *x > start && *x < end));
        cuts.sort_unstable();
        cuts.dedup();
        for (k, w) in cuts.windows(2).enumerate() {
            let mut piece = s.clone();
            piece.byte_range = egui::text::ByteIndex(w[0])..egui::text::ByteIndex(w[1]);
            if k > 0 {
                piece.leading_space = 0.0;
            }
            if ranges.iter().any(|&(a, b)| w[0] >= a && w[1] <= b) {
                piece.format.background = color;
            }
            sections.push(piece);
        }
    }
    job.sections = sections;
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
    let (tint, rest) = t.button;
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

pub(super) fn is_dark(t: &Theme) -> bool {
    u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b()) <= 3 * 128
}

/// White or black, whichever reads better on `fill` (a red Delete button: white on a light theme's red read at 2.3:1).
pub fn ink_on(fill: Color32) -> Color32 {
    if contrast(Color32::WHITE, fill) >= contrast(Color32::BLACK, fill) { Color32::WHITE } else { Color32::BLACK }
}

fn set_both_visuals(ctx: &egui::Context, s: &Settings) {
    let radius = s.corners.radius();
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true, radius));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false, radius));
}

/// What the settings change in the look; cheap, called again on each change.
pub(super) fn apply_settings(ctx: &egui::Context, s: &Settings) {
    LOOK.store(s.look as u8, Ordering::Relaxed);
    ACCENT.store(s.accent.map_or(0, packed), Ordering::Relaxed);
    FROM_PICTURE.store(s.accent_from_picture, Ordering::Relaxed);
    ON_PICTURE.store(s.backdrop == Backdrop::Picture, Ordering::Relaxed);
    PICTURE_ACCENT_DRAWN.store(PICTURE_ACCENT.load(Ordering::Relaxed), Ordering::Relaxed);
    PICTURE_RANGE_DRAWN.store(PICTURE_RANGE.load(Ordering::Relaxed), Ordering::Relaxed);
    INTENSITY.store(s.gradient_intensity, Ordering::Relaxed);
    TRANSLUCENT_TIPS.store(s.translucent_tips, Ordering::Relaxed);
    set_both_visuals(ctx, s);
    ctx.set_theme(match s.theme {
        settings::Theme::System => egui::ThemePreference::System,
        settings::Theme::Dark => egui::ThemePreference::Dark,
        settings::Theme::Light => egui::ThemePreference::Light,
    });
    let zoom = f32::from(s.text_size.clamp(50, 300)) / 100.0;
    if zoom != ctx.zoom_factor() {
        ctx.set_zoom_factor(zoom);
    }
}

/// As `apply_settings`, for a change made in the settings: a new theme or accent comes in over the old one, a new
/// gradient over the last.
pub fn change_settings(ctx: &egui::Context, before: &Settings, s: &Settings) {
    let from = Theme::of(ctx.global_style().visuals.dark_mode);
    apply_settings(ctx, s);
    if motion::reduced() {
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
        let _ = picture::texture(ctx, s.backdrop_image.as_deref());
        let found = (PICTURE_ACCENT.load(Ordering::Relaxed), PICTURE_RANGE.load(Ordering::Relaxed));
        if found != (PICTURE_ACCENT_DRAWN.load(Ordering::Relaxed), PICTURE_RANGE_DRAWN.load(Ordering::Relaxed)) {
            let from = Theme::of(ctx.global_style().visuals.dark_mode);
            PICTURE_ACCENT_DRAWN.store(found.0, Ordering::Relaxed);
            PICTURE_RANGE_DRAWN.store(found.1, Ordering::Relaxed);
            if !motion::reduced() {
                *FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Fade { from, start: std::time::Instant::now() });
            } else {
                set_both_visuals(ctx, s);
            }
        }
    }
    let fading = GRADIENT_FROM.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_some_and(|g| progress(g.1).is_some());
    let mut fade = FADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(f) = fade.as_ref() else {
        if fading {
            ctx.request_repaint();
        }
        return false;
    };
    let over = progress(f.start).is_none();
    if over {
        *fade = None;
    }
    drop(fade);
    set_both_visuals(ctx, s);
    if !over || fading {
        ctx.request_repaint();
    }
    over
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
                for (name, c) in [("added", t.green), ("removed", t.red)] {
                    let (on, ink) = super::super::super::diff_view::changed_ink(&t, c);
                    let r = contrast(ink, on[0]).min(contrast(ink, on[1]));
                    assert!(r >= READABLE, "{look:?} ({}): a changed word, {name}, at {r:.2}:1", if dark { "dark" } else { "light" });
                }
                let r = contrast(t.primary_fg, t.primary);
                assert!(r >= READABLE - 0.05, "{look:?} ({}): a main button's text at {r:.2}:1", if dark { "dark" } else { "light" });
            }
        }
    }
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
    fn tints_mix_over_the_background() {
        let t = Theme::of(true);
        assert_eq!(t.tint(t.accent, 0.0), t.bg);
        assert_eq!(t.tint(t.accent, 1.0), t.accent);
        let half = t.tint(Color32::WHITE, 0.5);
        assert!(half.r() > t.bg.r() && half.r() < 255);
    }
}
