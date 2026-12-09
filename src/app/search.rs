//! Ctrl+F in a conversation: a small bar at the top right, the matches tinted wherever they are written (your
//! messages, Pi's answers, its steps and thoughts), Enter / Shift+Enter from one to the next, Escape closes it.

use super::{icons, style};
use eframe::egui::{self, Color32, text::LayoutJob};
use pier::session::transcript::{Entry, Kind};

/// One tab's search: open or not, what is looked for, which match is the current one.
#[derive(Clone, Default)]
pub struct Find {
    pub open: bool,
    pub query: String,
    pub current: usize,
    /// Set when the current match changed: the conversation scrolls to it once.
    pub jump: bool,
}

fn id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("find", tab_id))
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

/// Side by side: which conversation Ctrl+F opens in (the one under the pointer); `None`: the only one shown.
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
        .filter(|(_, e)| e.text.to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

/// What the search last found in a conversation: its words, the entries' count and the last one's length (what
/// grows as Pi writes), and the matches.
type Found = (String, usize, usize, Vec<usize>);

/// `matches`, walked again only when the words or the conversation changed.
fn matches_cached(ctx: &egui::Context, tab_id: u64, entries: &[Entry], query: &str) -> Vec<usize> {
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

/// Ctrl+F opens the bar (or selects its text again); returns the search as it stands this frame.
pub fn bar(ui: &mut egui::Ui, tab_id: u64, entries: &[Entry], area: egui::Rect) -> (Find, Vec<usize>) {
    let ctx = ui.ctx().clone();
    let mut find = get(&ctx, tab_id);
    let field = egui::Id::NULL.with(("find_field", tab_id));
    let ours = ctx.data(|d| d.get_temp::<Option<u64>>(keys_id())).flatten().is_none_or(|to| to == tab_id);
    if ours && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        find.open = true;
        ctx.memory_mut(|m| m.request_focus(field));
    }
    if !find.open {
        set(&ctx, tab_id, find.clone());
        return (find, vec![]);
    }
    let found = matches_cached(&ctx, tab_id, entries, &find.query);
    let t = style::theme(ui);
    let mut close = false;
    let before = find.query.clone();
    let mut step: i64 = 0;
    egui::Area::new(egui::Id::NULL.with(("find_area", tab_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(area.right() - 330.0, area.top() + 8.0))
        .show(&ctx, |ui| {
            style::card(ui).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_width(300.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(style::image(icons::SEARCH, 14.0).tint(t.dim));
                    let edit = egui::TextEdit::singleline(&mut find.query)
                        .id(field)
                        .frame(egui::Frame::NONE)
                        .hint_text("Find in the conversation")
                        .desired_width(150.0);
                    let r = ui.add(edit);
                    if r.has_focus() || r.lost_focus() {
                        let (enter, shift, esc) =
                            ui.input(|i| (i.key_pressed(egui::Key::Enter), i.modifiers.shift, i.key_pressed(egui::Key::Escape)));
                        if esc {
                            close = true;
                        } else if enter {
                            step = if shift { -1 } else { 1 };
                            ui.memory_mut(|m| m.request_focus(field));
                        }
                    }
                    let count = if find.query.trim().is_empty() {
                        String::new()
                    } else if found.is_empty() {
                        "none".to_owned()
                    } else {
                        format!("{} / {}", find.current.min(found.len() - 1) + 1, found.len())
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
        // A new search starts from the last match (the latest in the conversation), as the eye is at the bottom.
        let now = matches_cached(&ctx, tab_id, entries, &find.query);
        find.current = now.len().saturating_sub(1);
        find.jump = !now.is_empty();
        set(&ctx, tab_id, find.clone());
        return (find, now);
    }
    if close {
        find.open = false;
        find.jump = false;
    } else if step != 0 && !found.is_empty() {
        let n = found.len() as i64;
        find.current = ((find.current.min(found.len() - 1) as i64 + step).rem_euclid(n)) as usize;
        find.jump = true;
    }
    set(&ctx, tab_id, find.clone());
    (find, found)
}

/// Opens the search on `query`, at its last match (the previews).
#[cfg(test)]
pub fn open_with(ctx: &egui::Context, tab_id: u64, query: &str) {
    set(ctx, tab_id, Find { open: true, query: query.to_owned(), current: usize::MAX, jump: true });
}

/// The jump is done: the conversation is on the current match.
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
    let tint = style::theme(ui).yellow.gamma_multiply(0.4);
    let mut sections = Vec::new();
    for s in std::mem::take(&mut job.sections) {
        let (start, end): (usize, usize) = (s.byte_range.start.into(), s.byte_range.end.into());
        let mut cuts = vec![start, end];
        for &(a, b) in &hits {
            for x in [a, b] {
                if x > start && x < end {
                    cuts.push(x);
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for (k, w) in cuts.windows(2).enumerate() {
            let mut piece = s.clone();
            piece.byte_range = egui::text::ByteIndex(w[0])..egui::text::ByteIndex(w[1]);
            if k > 0 {
                piece.leading_space = 0.0;
            }
            if hits.iter().any(|&(a, b)| w[0] >= a && w[1] <= b) {
                piece.format.background = tint;
            }
            sections.push(piece);
        }
    }
    job.sections = sections;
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

/// Plain text as a job of one format, tinted where the search finds it.
pub fn text(ui: &egui::Ui, text: &str, font: egui::FontId, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width);
    mark(ui, &mut job);
    job
}

#[cfg(test)]
mod tests {
    use super::hits;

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
