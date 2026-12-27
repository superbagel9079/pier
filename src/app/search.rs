//! Ctrl+F in a conversation or an open file: a small bar at the top right, the matches tinted wherever they are
//! written, Enter / Shift+Enter from one to the next, Escape closes it.

use super::{icons, style};
use eframe::egui::{self, Color32, text::LayoutJob};
use pier::session::transcript::{Entry, Kind};

/// The search of one conversation or file, by its id as the panes know it: open or not, what is looked for, which match
/// is the current one.
#[derive(Clone, Default)]
pub struct Find {
    pub open: bool,
    pub query: String,
    pub current: usize,
    /// Set when the current match changed: it is scrolled to once.
    pub jump: bool,
    /// Its field is to take the keyboard: at the second frame, as egui draws a new area unusable at its first.
    focus: bool,
}

fn id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("find", tab_id))
}

/// Opens the bar, or goes back to its field.
pub fn open(ctx: &egui::Context, tab_id: u64) {
    set(ctx, tab_id, Find { open: true, focus: true, ..get(ctx, tab_id) });
}

fn query_id() -> egui::Id {
    egui::Id::NULL.with("find_query_now")
}

pub fn get(ctx: &egui::Context, tab_id: u64) -> Find {
    ctx.data(|d| d.get_temp(id(tab_id))).unwrap_or_default()
}

fn keys_id() -> egui::Id {
    egui::Id::NULL.with("find_keys_to")
}

/// Side by side: which pane Ctrl+F opens in (the one under the pointer); `None`: the only one shown.
pub fn keys_to(ctx: &egui::Context, tab_id: Option<u64>) {
    ctx.data_mut(|d| d.insert_temp(keys_id(), tab_id));
}

/// The conversation is drawn: text drawn after it (a file, the right column) is not tinted by its search.
pub fn drawn(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(query_id(), String::new()));
}

pub fn set(ctx: &egui::Context, tab_id: u64, find: Find) {
    // What the text being drawn this frame tints, read by `mark` (one conversation is drawn at a time).
    let now = if find.open { find.query.trim().to_lowercase() } else { String::new() };
    ctx.data_mut(|d| {
        d.insert_temp(query_id(), now);
        d.insert_temp(id(tab_id), find);
    });
}

/// The entries a search finds: where the words are, as the conversation writes them.
pub fn matches(entries: &[Entry], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.kind, Kind::User | Kind::Assistant | Kind::Thinking | Kind::Tool | Kind::Notice | Kind::Error))
        .filter(|(_, e)| {
            let text = if e.kind == Kind::User { super::transcript_view::as_written(e).0 } else { &e.text };
            text.to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

/// What the search last found in a conversation: its words, the entries' count and the last one's length (what
/// grows as Pi writes), and the matches.
type Found = (String, usize, usize, Vec<usize>);

/// `matches`, walked again only when the words or the conversation changed.
pub fn matches_cached(ctx: &egui::Context, tab_id: u64, entries: &[Entry], query: &str) -> Vec<usize> {
    let key = egui::Id::NULL.with(("find_found", tab_id));
    // Every entry's length, not just the last's: a tool's result grows, a reloaded session has as many entries.
    let (len, last) = (entries.len(), entries.iter().fold(0usize, |h, e| h.wrapping_mul(31).wrapping_add(e.text.len())));
    if let Some((q, n, l, found)) = ctx.data(|d| d.get_temp::<Found>(key))
        && q == query
        && n == len
        && l == last
    {
        return found;
    }
    let found = matches(entries, query);
    ctx.data_mut(|d| d.insert_temp::<Found>(key, (query.to_owned(), len, last, found.clone())));
    found
}

/// Ctrl+F, for this one: opens its bar, or goes back to the bar's field. True when it was pressed.
pub fn opened(ctx: &egui::Context, tab_id: u64) -> bool {
    let ours = ctx.data(|d| d.get_temp::<Option<u64>>(keys_id())).flatten().is_none_or(|to| to == tab_id) && !style::covered(ctx);
    let pressed = ours && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
    if pressed {
        open(ctx, tab_id);
    }
    pressed
}

/// Draws the bar when it is open; returns the search as it stands this frame. `hint`: what its field says when empty.
/// `from_last`: new words start at their last match, not the first. `count`: looks for the words and says how many
/// times they are there; called last for the words of the search returned.
pub fn bar(ui: &mut egui::Ui, tab_id: u64, hint: &str, from_last: bool, area: egui::Rect, mut count: impl FnMut(&str) -> usize) -> Find {
    let ctx = ui.ctx().clone();
    opened(&ctx, tab_id);
    let mut find = get(&ctx, tab_id);
    if !find.open {
        set(&ctx, tab_id, find.clone());
        return find;
    }
    let found = count(&find.query);
    let t = style::theme(ui);
    let mut close = false;
    let before = find.query.clone();
    let mut step: i64 = 0;
    let width = (area.width() - 40.0).clamp(200.0, 300.0);
    egui::Area::new(egui::Id::NULL.with(("find_area", tab_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(area.right() - width - 30.0, area.top() + 8.0))
        .show(&ctx, |ui| {
            style::card(ui).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(style::image(icons::SEARCH, 14.0).tint(t.dim));
                    let edit = egui::TextEdit::singleline(&mut find.query)
                        .id(egui::Id::NULL.with(("find_field", tab_id)))
                        .frame(egui::Frame::NONE)
                        .hint_text(hint)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(width - 150.0);
                    let r = ui.add(edit);
                    if find.focus && r.enabled() {
                        find.focus = false;
                        r.request_focus();
                    }
                    if r.has_focus() || r.lost_focus() {
                        let (enter, shift, esc) =
                            ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
                        if esc {
                            close = true;
                        } else if enter {
                            step = if shift { -1 } else { 1 };
                            r.request_focus();
                        }
                    }
                    let count = if find.query.trim().is_empty() {
                        String::new()
                    } else if found == 0 {
                        "none".to_owned()
                    } else {
                        format!("{} / {found}", find.current.min(found - 1) + 1)
                    };
                    ui.label(egui::RichText::new(count).small().color(t.dim));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if style::icon_button(ui, icons::X, "Close (Escape)", false).clicked() {
                            close = true;
                        }
                        if style::icon_button(ui, icons::CHEVRON_DOWN, "Next (Enter)", false).clicked() {
                            step = 1;
                        }
                        if style::icon_button(ui, icons::CHEVRON_UP, "Previous (Shift+Enter)", false).clicked() {
                            step = -1;
                        }
                    });
                });
            });
        });
    if find.query != before {
        let now = count(&find.query);
        find.current = if from_last { now.saturating_sub(1) } else { 0 };
        find.jump = now > 0;
        set(&ctx, tab_id, find.clone());
        return find;
    }
    if close {
        find.open = false;
        find.jump = false;
    } else if step != 0 && found > 0 {
        find.current = (find.current.min(found - 1) as i64 + step).rem_euclid(found as i64) as usize;
        find.jump = true;
    }
    set(&ctx, tab_id, find.clone());
    find
}

/// Opens the search on `query`, at its match number `current` once the conversation is there (past the last: the last).
pub fn open_with(ctx: &egui::Context, tab_id: u64, query: &str, current: usize) {
    set(ctx, tab_id, Find { open: true, query: query.to_owned(), current, jump: true, focus: false });
}

/// The jump is done: the current match is in sight.
pub fn jumped(ctx: &egui::Context, tab_id: u64) {
    let mut find = get(ctx, tab_id);
    find.jump = false;
    ctx.data_mut(|d| d.insert_temp(id(tab_id), find));
}

/// Tints what the open search looks for in `job` (text about to be drawn), case ignored.
pub fn mark(ui: &egui::Ui, job: &mut LayoutJob) {
    let q: String = ui.data(|d| d.get_temp(query_id())).unwrap_or_default();
    if q.is_empty() {
        return;
    }
    let hits = hits(&job.text, &q);
    if hits.is_empty() {
        return;
    }
    style::tint_words(job, &hits, style::theme(ui).yellow.gamma_multiply(0.4));
}

/// Where lower-case `q` is in `text`, case ignored, as byte ranges of `text` that start and end between its letters.
fn hits(text: &str, q: &str) -> Vec<(usize, usize)> {
    // The text in lower case, each of its bytes mapped back to where its letter starts in the text: a letter may
    // change length in lower case (İ, ẞ, K), and a cut must still fall between two of the text's letters.
    let mut lower = String::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        let from = lower.len();
        lower.extend(c.to_lowercase());
        origin.resize(origin.len() + (lower.len() - from), at);
    }
    origin.push(text.len());
    lower.match_indices(q).map(|(at, m)| (origin[at], origin[at + m.len()])).filter(|(a, b)| a < b).collect()
}

/// Where `query` is in `text`, line by line, case ignored: ranges counted in characters, as a laid out text counts.
pub fn hits_in_lines(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let q = query.trim().to_lowercase();
    let mut found = Vec::new();
    if q.is_empty() {
        return found;
    }
    let mut chars = 0;
    for line in text.split_inclusive('\n') {
        // Counted on from the last match: a line can be a whole minified file.
        let mut counted = 0;
        let mut chars_to = |byte: usize| {
            chars += line[counted..byte].chars().count();
            counted = byte;
            chars
        };
        found.extend(hits(line, &q).into_iter().map(|(a, b)| chars_to(a)..chars_to(b)));
        chars_to(line.len());
    }
    found
}

/// Plain text as a job of one format, tinted where the search finds it.
pub fn text(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
    mark(ui, &mut job);
    job
}

#[cfg(test)]
mod tests {
    use super::{hits, hits_in_lines};

    #[test]
    fn a_files_matches_are_counted_in_characters() {
        assert_eq!(hits_in_lines("été Rust\nrust, RUST\n", " rust "), [4..8, 9..13, 15..19]);
        assert!(hits_in_lines("abc", " ").is_empty());
    }

    #[test]
    fn finds_whatever_the_case_and_cuts_between_letters() {
        assert_eq!(hits("Release notes", "release"), vec![(0, 7)]);
        // İ (2 bytes) is 3 in lower case and ẞ (3 bytes) is 2: the lengths match, the places do not.
        let text = "İ ẞ Rust";
        let found = hits(text, "rust");
        assert_eq!(found, vec![(text.len() - 4, text.len())]);
        for (a, b) in hits(text, "i") {
            assert!(text.is_char_boundary(a) && text.is_char_boundary(b));
        }
    }
}
