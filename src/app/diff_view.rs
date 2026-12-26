//! A unified diff drawn line by line: the code in its own colours, on green where it is added and red where it goes.

use super::style;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32};
use pier::session::diff::{LineKind, changed_words, classify, partner};
use std::path::Path;

const LINE_MAX: usize = 10_000;

/// The language of the file a diff's header names (`+++ b/src/main.rs`), if the line is one.
fn header_language(line: &str) -> Option<Option<&'static str>> {
    let path = line.strip_prefix("+++ ")?.split('\t').next()?;
    Some(super::files_view::language(Path::new(path)))
}

/// How much green or red is behind an added or removed line, and once more behind the words it changes.
const GROUND: f32 = 0.13;
const CHANGED: f32 = 0.25;

/// What is behind the changed words of a line in `c` (green or red), on the page and on a card, and the colour they read
/// in: a red or a blue word of code would not on that ground, nor the text's own in every theme.
pub(super) fn changed_ink(t: &style::Theme, c: Color32) -> ([Color32; 2], Color32) {
    let on = [t.bg, t.card].map(|under| style::mix(style::mix(under, c, GROUND), c, CHANGED));
    (on, style::readable_on(t.fg, style::ink_on(on[1]), &on))
}

/// A line's ground: green, red, a hint of grey where the diff jumps.
pub(super) fn ground(t: &style::Theme, kind: LineKind) -> Color32 {
    match kind {
        LineKind::Added => t.green.gamma_multiply(GROUND),
        LineKind::Removed => t.red.gamma_multiply(GROUND),
        LineKind::Hunk => t.wash(0.03),
        _ => Color32::TRANSPARENT,
    }
}

/// The words a line of a diff changes in the one it replaces (`lines[i]`, signs included), as byte ranges of the line.
pub(super) fn changed<'a>(ui: &egui::Ui, line: impl Fn(usize) -> Option<(LineKind, &'a str)>, i: usize) -> Vec<(usize, usize)> {
    #[derive(Default)]
    struct Words;
    impl egui::cache::ComputerMut<(&str, &str), [Vec<(usize, usize)>; 2]> for Words {
        fn compute(&mut self, (old, new): (&str, &str)) -> [Vec<(usize, usize)>; 2] {
            changed_words(old, new).map(|r| r.into_iter().map(|(a, b)| (a + 1, b + 1)).collect())
        }
    }
    let code = |k: usize| line(k).and_then(|(_, text)| text.get(1..));
    let Some(other) = partner(|k| line(k).map(|(kind, _)| kind), i) else { return vec![] };
    let (Some(old), Some(new)) = (code(i.min(other)), code(i.max(other))) else { return vec![] };
    // Kept while the line is in sight.
    let side = usize::from(i > other);
    ui.memory_mut(|m| m.caches.cache::<egui::cache::FrameCache<_, Words>>().get((old, new))[side].clone())
}

/// `text` (a diff's line with its sign, maybe cut) as shown: the sign in green or red, the code coloured by `language`,
/// the `changed` words on a stronger ground.
// shortcut: each line is coloured alone, so the inside of a comment over several lines reads as code; colour whole hunks
// if it bothers.
pub(super) fn line_job(ui: &egui::Ui, kind: LineKind, text: &str, language: Option<&str>, changed: &[(usize, usize)]) -> LayoutJob {
    let t = style::theme(ui);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let plain = |color| TextFormat::simple(font.clone(), color);
    let sign = match kind {
        LineKind::Added => t.green,
        LineKind::Removed => t.red,
        LineKind::Context => t.fg,
        LineKind::Hunk | LineKind::Note | LineKind::Header => {
            return LayoutJob::single_section(text.to_owned(), plain(t.dim));
        }
    };
    let mut job = LayoutJob::default();
    // An empty context line may come without its space.
    let (first, code) = text.split_at_checked(1).unwrap_or((" ", text));
    job.append(first, 0.0, plain(sign));
    match language {
        Some(language) if !code.trim().is_empty() => {
            let coloured = style::code(ui, code, language);
            for s in &coloured.sections {
                job.append(&coloured.text[s.byte_range.start.0..s.byte_range.end.0], s.leading_space, s.format.clone());
            }
        }
        _ => job.append(code, 0.0, plain(t.fg)),
    }
    if !changed.is_empty() {
        let inside = |x: usize| text.floor_char_boundary(x);
        let changed: Vec<_> = changed.iter().map(|&(a, b)| (inside(a), inside(b))).filter(|(a, b)| a < b).collect();
        let tint = sign.gamma_multiply(CHANGED);
        style::tint_words(&mut job, &changed, tint);
        let (_, ink) = changed_ink(&t, sign);
        job.sections.iter_mut().filter(|s| s.format.background == tint).for_each(|s| s.format.color = ink);
    }
    job
}

/// Scrolls past `max_height`; only the visible lines are laid out, so a long diff costs little per frame.
/// `id`: distinct per diff on screen, so each keeps its own scroll position.
pub fn show(ui: &mut egui::Ui, id: impl egui::AsIdSalt, diff: &str, max_height: f32) {
    let mut lines = classify(diff);
    let mut language = lines.iter().find_map(|(_, l)| header_language(l)).flatten();
    // One file, even in several patches: whoever shows its diff names it already.
    let mut files = lines.iter().filter(|(kind, l)| *kind == LineKind::Header && l.starts_with("+++ ")).map(|(_, l)| l);
    let first = files.next();
    if files.all(|f| Some(f) == first) {
        lines.retain(|(kind, _)| *kind != LineKind::Header);
    }
    let t = style::theme(ui);
    let row_height = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
    let mark = style::paint_mark(ui);
    let out = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.spacing_mut().interact_size.y = 0.0; // a row as high as its band, not as a button
            // Its lines up to `max_height`, not the room left under it in the page, which scrolls: there may be none.
            let area = egui::ScrollArea::both().id_salt(id).max_height(max_height).min_scrolled_height(max_height);
            let area = area.auto_shrink([false, true]);
            area.show_rows(ui, row_height, lines.len(), |ui, range| {
                if let Some(before) = lines[..range.start].iter().rev().find_map(|(_, l)| header_language(l)) {
                    language = before;
                }
                for i in range {
                    let (kind, line) = &lines[i];
                    if let Some(l) = header_language(line).filter(|_| *kind == LineKind::Header) {
                        language = l;
                    }
                    // A minified file on one line: its end is counted, not laid out.
                    let shown = match line.char_indices().nth(LINE_MAX) {
                        Some((i, _)) => format!("{}… ({} more letters)", &line[..i], line[i..].chars().count()),
                        None => (*line).to_owned(),
                    };
                    let changed = changed(ui, |k| lines.get(k).copied(), i);
                    let top = ui.cursor().top();
                    let band = egui::Rect::from_x_y_ranges(ui.clip_rect().x_range(), top..=top + row_height);
                    ui.painter().rect_filled(band, 0, ground(&t, *kind));
                    // One line a row, never wrapped: the rows are counted at one height, and the area scrolls sideways.
                    let label = egui::Label::new(line_job(ui, *kind, &shown, language, &changed)).wrap_mode(egui::TextWrapMode::Extend);
                    ui.horizontal(|ui| {
                        ui.set_height(row_height);
                        ui.add(label);
                    });
                }
            })
        })
        .inner;
    style::fade_scrolled(ui, mark, &out, style::EDGE_FADE);
    style::scroll_rail(ui, &out, [true, true]);
}
