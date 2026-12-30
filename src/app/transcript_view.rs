//! Central panel: the conversation. Your messages on the right; under each, Pi's steps folded into one summary line
//! (open while it works), then its answer. Only the entries on screen are laid out, so a long session costs no more
//! than a short one. Sections open on a click of their line, a chevron before it.

use super::style::Tip;
use super::{diff_view, icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Entry, Kind, Run, browser_verb, is_step, runs, step_verb};
use pier::workspace::Tab;
use style::space;

/// Width of the reading column, shared with the message card.
pub const COLUMN: f32 = 860.0;
/// The least room between the reading column and the conversation's sides.
const SIDE: f32 = 24.0;
/// Space above the conversation's first line.
const TOP: f32 = 16.0;
/// Space under the last line, above the composer.
const BOTTOM: f32 = 28.0;
/// Pi's steps are a tight list: how tall each line is, two points from the next.
const STEP_H: f32 = 24.0;

/// Height of each entry as last drawn (at whatever width it was then); entries not drawn yet are estimated.
#[derive(Clone, Default)]
struct Heights {
    rows: Vec<f32>,
    /// The entries that just came, and when: they fade in.
    born: Vec<(usize, f64)>,
    /// The run Pi works on, by its message: it folds as it ends.
    live: Option<usize>,
    folding: Option<Folding>,
    /// The user reads something above the end.
    scrolled_up: bool,
    /// How far down it was scrolled when last drawn.
    offset: f32,
    /// How tall what shows after the last entry was: the project's check.
    under: f32,
    going: Option<Goal>,
    /// The message chosen in the list of the user's, until the conversation is scrolled: near the end, it cannot come up
    /// to the top.
    chosen: Option<usize>,
    /// The answers drawn last, by entry.
    docs: std::collections::HashMap<usize, super::markdown::Doc>,
}

/// Where the conversation is asked to go: an entry's top (past the last one, the end) `below` points under the view's.
/// Kept while the entries it meets there turn out taller or shorter than guessed.
#[derive(Clone, Copy)]
struct Goal {
    entry: usize,
    below: f32,
}

/// What a key or a message sent asks of a conversation's scroll.
#[derive(Clone, Copy, Default)]
pub(super) enum Go {
    /// Its end, followed again from then on.
    #[default]
    End,
    /// Up (-1) or down (1) by what is in sight, less two lines to carry on reading from.
    Page(f32),
    /// The user's message above what is in sight, or the one below; after the last, the end.
    Asked { next: bool },
    /// This one.
    Entry(usize),
}

fn go_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("transcript go", tab_id))
}

pub(super) fn go(ctx: &egui::Context, tab_id: u64, to: Go) {
    ctx.data_mut(|d| d.insert_temp(go_id(tab_id), to));
}

/// The run (by its message) whose steps are unfolding or folding back. `last`: folding as it ends, its last steps are
/// the ones in sight, so they go last; clicked, its first ones are.
#[derive(Clone, Copy)]
struct Folding {
    user: usize,
    last: bool,
}

/// What shows of a folding run's steps: a part of their whole height, from `from` to `to`.
struct Cut {
    /// Where each of the run's entries starts in that height, `None` for one that never folds.
    starts: Vec<Option<f32>>,
    /// The first of these entries.
    first: usize,
    from: f32,
    to: f32,
}

impl Cut {
    /// Of entry `i`, `height` tall: how much is hidden at its top, and how much shows after that.
    fn part(&self, i: usize, height: f32) -> Option<(f32, f32)> {
        let start = (*self.starts.get(i.checked_sub(self.first)?)?)?;
        let (from, to) = (self.from.max(start), self.to.min(start + height));
        Some((from - start, (to - from).max(0.0)))
    }
}

/// Where a conversation's fade is kept: put back to nothing as it takes another's place.
pub(super) fn fade_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("transcript fade", tab_id))
}

/// A first guess from the text length, corrected once the entry is drawn.
fn estimate(e: &Entry, row: f32, chars_per_line: usize) -> f32 {
    let lines: usize = e.text.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum::<usize>().max(1);
    match e.kind {
        Kind::Tool if e.is_agents() => super::agents_view::estimate(e),
        Kind::ToolResult if !e.images.is_empty() => SHOT_H + 8.0,
        Kind::Tool if starts_open(e) => {
            // The end of its output, 18 points a line and 22 around, under a link when there is more.
            let output = e.output.as_deref().unwrap_or_default();
            let start = end_of_output(output, FAILURE);
            let lines: usize = output[start..].lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum();
            let link = if start > 0 || !asked(e).is_empty() { 22.0 } else { 0.0 };
            STEP_H + 4.0 + link + 22.0 + 18.0 * lines as f32
        }
        Kind::Thinking | Kind::Tool | Kind::ToolResult => STEP_H + space::XXS,
        // Shown under its message, not as a line of its own.
        Kind::Checkpoint => 0.0,
        Kind::User => {
            let (words, films) = as_written(e);
            let lines = words.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum::<usize>().max(1);
            let files = if pier::attach::leading_mentions(words).0.is_empty() { 0.0 } else { 36.0 };
            let pictures = if e.images.is_empty() { 0.0 } else { SENT_THUMB + 8.0 };
            let pictures = if films.is_empty() { pictures } else { pictures + TIME_H };
            row * lines as f32 + 28.0 + files + pictures
        }
        _ => row * lines as f32,
    }
}

/// Where an entry stands in its run, decided once per frame for every entry.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Drawn as itself.
    Shown,
    /// The first step of a run: the summary line, then the step itself when the run is open.
    Summary { run: usize, open: bool },
    /// A step of a folded run, or a result line that says nothing more than its call.
    Hidden,
}

/// `fold`: a finished run starts folded (setting); a click opens or folds it either way. `folding`: the run whose
/// steps still show while they fold.
fn places(ui: &egui::Ui, tab_id: u64, entries: &[Entry], runs: &[Run], live: bool, fold: bool, folding: Option<usize>) -> Vec<Place> {
    // A restore point is offered under the message it was taken before.
    let mut places: Vec<Place> = entries.iter().map(|e| if e.kind == Kind::Checkpoint { Place::Hidden } else { Place::Shown }).collect();
    for (r, run) in runs.iter().enumerate() {
        // The run Pi works on stays open; a finished one folds unless it was opened.
        let working = live && r == runs.len() - 1;
        let open = working || run_open(ui, tab_id, run.user, fold);
        for (i, e) in entries.iter().enumerate().take(run.end).skip(run.user + 1) {
            places[i] = if e.is_agents() {
                Place::Shown // the agents Pi called: a card that stays, folded run or not
            } else if Some(i) == run.first_step && !working {
                Place::Summary { run: r, open }
            } else if (is_step(e.kind) && !open && folding != Some(run.user)) || (e.kind == Kind::ToolResult && e.images.is_empty()) {
                Place::Hidden
            } else {
                Place::Shown
            };
        }
    }
    places
}

/// What a step was asked that its line does not say. A change shows as its diff, which leaves only a path too long for
/// the line.
fn asked(e: &Entry) -> Vec<(Option<String>, String)> {
    if e.diff.is_none() {
        return arg_rows(e.text.split_once(' ').map_or("", |(_, args)| args));
    }
    let (_, path) = e.tool_summary();
    if path.chars().count() > SHOWN_WHOLE { vec![(Some("path".to_owned()), path.into_owned())] } else { vec![] }
}

/// Why a step failed is what one looks for; a refusal is the user's own.
fn starts_open(e: &Entry) -> bool {
    e.ok == Some(false) && e.output.is_some() && !e.is_refused()
}

/// Whether an entry is a line in the list of Pi's steps (its agents are a card, a screenshot a picture).
fn is_line(e: &Entry) -> bool {
    matches!(e.kind, Kind::Thinking | Kind::Tool) && !e.is_agents()
}

/// The space over entry `i` that ends the list of steps before it: more for the answer.
fn after_steps(entries: &[Entry], i: usize) -> f32 {
    let above = entries[..i].iter().rev().find(|e| e.kind != Kind::ToolResult);
    match entries[i].kind {
        _ if is_line(&entries[i]) || !above.is_some_and(is_line) => 0.0,
        Kind::Assistant => 10.0,
        _ => space::XS,
    }
}

/// The error the conversation stopped on: nothing asked or answered since. Another error (a picture not attached, a
/// message refused) leaves nothing to send again.
fn failure(entries: &[Entry]) -> Option<usize> {
    let went_on = |e: &Entry| matches!(e.kind, Kind::User | Kind::Assistant | Kind::Tool);
    entries.iter().rposition(|e| went_on(e) || e.is_failed_answer()).filter(|&i| entries[i].is_failed_answer())
}

/// Where the checkpoint waiting for a Restore confirmation is kept; shared with the right column.
pub(super) fn confirm_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("restore_confirm", tab_id))
}

/// Nothing to show yet, but something comes: Pi starts, a conversation's history is read, or the first message is sent
/// (its restore point is saved, then Pi says it back). Said in the middle, rather than an empty page.
pub(super) fn is_on_its_way(tab: &Tab) -> bool {
    let crashed = tab.t.state() == pier::session::state::State::Crashed;
    let coming = !crashed && (tab.mode().is_none() || tab.send_when_ready || tab.run_going());
    tab.t.entries().iter().all(|e| e.kind == Kind::Checkpoint) && (coming || tab.t.awaiting_history)
}

/// While there is nothing to show yet, a card in the middle: the project's mark, what opens (the conversation's
/// title, or a new one), where and how old, and a thin bar running under it.
fn waiting_for_pi(ui: &mut egui::Ui, tab: &Tab) {
    let t = style::theme(ui);
    let rect = ui.max_rect();
    let painter = ui.painter();
    // A size up from the conversation's text: it is the only thing on the page.
    let body = egui::TextStyle::Body.resolve(ui.style());
    let heading = egui::FontId::new(body.size * 1.3, body.family.clone());
    let folder = super::folder_name(&tab.folder);
    let (title, detail) = match &tab.opening {
        Some((title, modified, bytes)) => {
            let when = modified.elapsed().map(|d| super::ago(d.as_secs())).unwrap_or_default();
            (title.clone(), format!("{folder}  ·  {when}  ·  {}  ·  opening", pier::text::size(*bytes)))
        }
        None => {
            let doing = if tab.mode().is_none() { "starting Pi" } else { "sending your message" };
            ("New conversation".to_owned(), format!("{folder}  ·  {doing}"))
        }
    };
    let room = (rect.width() - 48.0).clamp(120.0, 520.0);
    let mut job = egui::text::LayoutJob::single_section(title, egui::TextFormat::simple(heading, t.fg));
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    job.halign = egui::Align::Center;
    let title = painter.layout_job(job);
    let mut job = egui::text::LayoutJob::single_section(detail, egui::TextFormat::simple(body, t.dim));
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    job.halign = egui::Align::Center;
    let detail = painter.layout_job(job);

    const MARK: f32 = 48.0;
    const BAR: f32 = 4.0;
    let height = MARK + 16.0 + title.size().y + 6.0 + detail.size().y + 20.0 + BAR;
    let x = rect.center().x;
    // In the middle of the conversation's room, composer left out.
    let mut y = rect.top() + ((rect.height() - height) / 2.0).max(16.0);
    let mark = egui::Rect::from_center_size(egui::pos2(x, y + MARK / 2.0), egui::vec2(MARK, MARK));
    if pier::recent::is_no_folder(&tab.folder) {
        style::paint_icon(ui, icons::MESSAGE_SQUARE, mark, 32.0, t.dim);
    } else {
        style::paint_folder_mark(painter, mark, &tab.folder, 9);
    }
    y += MARK + 16.0;
    painter.galley(egui::pos2(x, y), title.clone(), t.fg);
    y += title.size().y + 6.0;
    painter.galley(egui::pos2(x, y), detail.clone(), t.dim);
    y += detail.size().y + 20.0;
    // The bar: a track, and a third of it running across, eased at both ends.
    let track = egui::Rect::from_center_size(egui::pos2(x, y + BAR / 2.0), egui::vec2(220.0, BAR));
    painter.rect_filled(track, 2, t.wash(0.08));
    let time = ui.input(|i| i.time);
    let k = ((time % 1.3) / 1.3) as f32;
    let k = k * k * (3.0 - 2.0 * k);
    let run = track.width() / 3.0;
    let left = track.left() - run + (track.width() + run) * k;
    let bar = egui::Rect::from_min_max(
        egui::pos2(left.max(track.left()), track.top()),
        egui::pos2((left + run).min(track.right()), track.bottom()),
    );
    if bar.width() > 0.0 {
        painter.rect_filled(bar, 2, t.accent);
    }
    super::motion::keep_moving(ui.ctx());
}

pub fn show(tab: &mut Tab, ui: &mut egui::Ui, fold: bool) {
    // No side margin: the scroll area spans the conversation, so its bar runs at the very right; the reading column
    // keeps its own 24 points (SIDE) from the edges inside it.
    egui::CentralPanel::default().frame(style::clear(egui::Margin::ZERO)).show(ui, |ui| {
        // The checkpoint whose Restore was clicked, waiting for the user to confirm.
        let confirm_id = confirm_id(tab.id);
        let checkpoints = tab.checkpoints_by_message();
        let mut act = Actions {
            can_restore: tab.can_restore(),
            can_edit: !tab.busy(),
            checkpoints: &checkpoints,
            confirming: ui.data(|d| d.get_temp(confirm_id)),
            restore: None,
            edit: None,
            answer_ends: Vec::new(),
            writing: tab.t.state().is_running().then(|| tab.t.entries().len().saturating_sub(1)),
            fresh: Vec::new(),
            docs: Default::default(),
            tab_id: tab.id,
            asking: super::agents_view::asking(tab),
            ends: std::collections::HashMap::new(),
            review: None,
            target: None,
            retry_at: (!tab.busy())
                .then(|| failure(tab.t.entries()))
                .flatten()
                .filter(|_| tab.pi_quit() || tab.t.entries().iter().any(|e| e.kind == Kind::User)),
            retry: false,
            work_done: tab.work_done(),
            crashed: tab.t.state() == pier::session::state::State::Crashed,
            routed: tab.t.model().is_some_and(|m| m.provider == "pier"),
        };

        let heights_id = ui.make_persistent_id(("transcript_heights", tab.id));
        let mut heights: Heights = ui.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Heights>(heights_id)));
        // Not reset when the width changes: the heights measured at the last width stay as guesses until each row is
        // drawn again. Nearer than estimates, and free: estimating every entry at each frame of a resize cost ms.
        let width = ui.available_width();
        let entries = tab.t.entries();
        if is_on_its_way(tab) {
            waiting_for_pi(ui, tab);
            super::motion::place(ui.ctx(), fade_id(tab.id), 0.0);
            ui.data_mut(|d| d.insert_temp(heights_id, heights));
            return;
        }
        act.docs[0] = std::mem::take(&mut heights.docs);
        ui.multiply_opacity(super::motion::glide(ui.ctx(), fade_id(tab.id), 1.0, super::motion::SHOW));
        // A fork starts the transcript over: what was opened or closed in what is gone is no other step's.
        ui.data_mut(|d| {
            for i in entries.len()..heights.rows.len() {
                d.remove::<bool>(step_id(tab.id, i));
                d.remove::<bool>(run_id(tab.id, i));
            }
        });
        heights.rows.truncate(entries.len());
        let row = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
        let chars_per_line = ((width.min(COLUMN) / (row * 0.5)) as usize).max(20);
        let known = heights.rows.len();
        heights.rows.extend(entries[known..].iter().map(|e| estimate(e, row, chars_per_line)));
        let now = ui.input(|i| i.time);
        heights.born.retain(|(i, at)| *i < entries.len() && now - at < f64::from(super::motion::SHOW));
        if known > 0 {
            heights.born.extend((known..entries.len()).map(|i| (i, now)));
        }

        let live = tab.t.state().is_running();
        if live {
            act.fresh = heights.born.iter().map(|(i, _)| *i).collect();
        }
        let runs = runs(entries);
        // Ctrl+F: before anything is drawn, so the text drawn below tints what it looks for.
        let (ctx, mut found) = (ui.ctx().clone(), Vec::new());
        // The last match first: the eye is at the bottom.
        let find = super::search::bar(ui, tab.id, "Find in the conversation", true, ui.max_rect(), |words| {
            found = super::search::matches_cached(&ctx, tab.id, entries, words);
            found.len()
        });
        let target = (find.open && !found.is_empty()).then(|| found[find.current.min(found.len() - 1)]).filter(|t| *t < entries.len());
        if let Some(t) = target.filter(|_| find.jump) {
            // The match's run unfolded, and its step open when the words are inside it.
            if let Some(run) = runs.iter().find(|r| t > r.user && t < r.end) {
                ui.data_mut(|d| d.insert_temp(run_id(tab.id, run.user), true));
            }
            if matches!(entries[t].kind, Kind::Thinking | Kind::Tool) {
                ui.data_mut(|d| d.insert_temp(step_id(tab.id, t), true));
            }
        }
        act.target = target;
        // A run just ended, and folds: its steps go into its line instead of vanishing.
        let live_run = if live { runs.last().map(|r| r.user) } else { None };
        if let Some(user) = std::mem::replace(&mut heights.live, live_run).filter(|u| live_run != Some(*u))
            && !run_open(ui, tab.id, user, fold)
        {
            if heights.scrolled_up {
                // What is being read stays under the eyes: the run folds when its line is clicked.
                ui.data_mut(|d| d.insert_temp(run_id(tab.id, user), true));
            } else {
                heights.folding = Some(Folding { user, last: true });
                super::motion::place(ui.ctx(), folding_id(tab.id), 1.0);
            }
        }
        let (mut cut, mut unfolded, mut first_step) = (None, 1.0_f32, 1.0);
        if let Some(f) = heights.folding {
            let open = if run_open(ui, tab.id, f.user, fold) { 1.0 } else { 0.0 };
            unfolded = super::motion::glide(ui.ctx(), folding_id(tab.id), open, super::motion::MOVE);
            if unfolded == open || live_run == Some(f.user) || !runs.iter().any(|r| r.user == f.user) {
                heights.folding = None;
            }
        }
        let folding = heights.folding.map(|f| f.user);
        let places = places(ui, tab.id, entries, &runs, live, fold, folding);
        if let Some(f) = heights.folding
            && let Some(run) = runs.iter().find(|r| r.user == f.user)
        {
            let (first, mut whole) = (run.user + 1, 0.0);
            let starts = (first..run.end)
                .map(|i| {
                    (is_step(entries[i].kind) && places[i] == Place::Shown).then(|| {
                        whole += heights.rows[i];
                        whole - heights.rows[i]
                    })
                })
                .collect();
            // Of a long run, a screen of it at most: what is past that is out of sight either way.
            let part = whole.min(ui.available_height()) * unfolded;
            let from = if f.last { whole - part } else { 0.0 };
            // The first step, right under the run's line, is the first in sight; folding as the run ends, the first gone.
            first_step = if f.last { 3.0 * unfolded - 2.0 } else { 3.0 * unfolded }.clamp(0.0, 1.0);
            cut = Some(Cut { starts, first, from, to: from + part });
        }
        let seen = |i: usize, height: f32| {
            cut.as_ref().and_then(|c| c.part(i, height)).map_or(if places[i] == Place::Hidden { 0.0 } else { height }, |(_, seen)| seen)
        };
        let mut toggled = None;
        let mut check = None;
        // Copy under the last answer of each run, once Pi is done with it.
        act.answer_ends = runs
            .iter()
            .enumerate()
            .filter(|(r, _)| !(live && *r == runs.len() - 1))
            .filter_map(|(_, run)| (run.user + 1..run.end).rev().find(|&i| entries[i].kind == Kind::Assistant))
            .collect();
        // What a finished run did, for the line under its last answer: worked out only for the answers drawn (reading
        // every run's calls at every frame cost milliseconds in a long conversation).
        let end_of = |last: usize| {
            let run = &runs[runs.partition_point(|r| r.user < last).checked_sub(1)?];
            let mut end = run_end(entries, run);
            end.took = tab.t.run_time(run.user, run.end);
            end.followed = run.end < entries.len();
            end.checkpoint = checkpoints.get(&run.user).map(|c| (*c).to_owned());
            Some(end)
        };

        // Per tab: its own scroll position and unfolded sections. Faded at an edge with more beyond.
        let mark = style::paint_mark(ui);
        let view = ui.available_height();
        if let Some(to) = ui.data_mut(|d| d.remove_temp::<Go>(go_id(tab.id))) {
            heights.chosen = None;
            let mut under = TOP;
            let tops = heights.rows.iter().enumerate().map(|(i, h)| {
                under += seen(i, *h);
                under - seen(i, *h)
            });
            let tops: Vec<f32> = tops.collect();
            let at = heights.offset;
            // Each of the user's messages, and the offset that has it at the top.
            let mut asked = tops.iter().enumerate().filter(|(i, _)| entries[*i].kind == Kind::User).map(|(i, y)| (i, y - TOP));
            let to_entry = |(entry, _)| Goal { entry, below: TOP };
            // A point too far: egui stops at the end itself, and sticks to it.
            let end = heights.scrolled_up.then_some(Goal { entry: usize::MAX, below: view - BOTTOM - heights.under - 1.0 });
            heights.going = match to {
                Go::Entry(entry) => Some(Goal { entry, below: TOP }),
                Go::End => end,
                Go::Page(pages) => {
                    // From the first entry in sight, drawn already: what is above it may not be as tall as guessed.
                    let entry = tops.partition_point(|y| *y <= at).saturating_sub(1);
                    tops.get(entry).map(|y| Goal { entry, below: y - at - pages * (view - 2.0 * row) })
                }
                Go::Asked { next: false } => asked.take_while(|(_, y)| *y < at - 1.0).last().map(to_entry),
                Go::Asked { next: true } => asked.find(|(_, y)| *y > at + 1.0).map(to_entry).or(end),
            };
        }
        let offset_of = |goal: Goal, rows: &[f32]| {
            let above = rows.iter().enumerate().take(goal.entry).map(|(i, h)| seen(i, *h));
            (TOP + above.sum::<f32>() - goal.below).max(0.0)
        };
        let gone_to = heights.going.map(|goal| offset_of(goal, &heights.rows));
        let mut scroll = egui::ScrollArea::vertical().id_salt(("transcript", tab.id)).stick_to_bottom(gone_to.is_none()).auto_shrink(false);
        if let Some(offset) = gone_to {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        // Toward a match not drawn yet, from the heights known; once drawn, it is brought to the middle exactly.
        if let Some(t) = target.filter(|_| find.jump) {
            let above: f32 = TOP + (0..t).map(|i| seen(i, heights.rows[i])).sum::<f32>();
            scroll = scroll.vertical_scroll_offset((above - ui.available_height() / 3.0).max(0.0));
        }
        let area = scroll.show_viewport(ui, |ui, viewport| {
            // A reading column in the middle, not a line across a wide window.
            let pad = ((ui.available_width() - COLUMN) / 2.0).max(SIDE);
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - SIDE).min(COLUMN));
                    // Room under the tabs before the first line.
                    let mut y = TOP;
                    let mut i = 0;
                    while i < entries.len() && y + seen(i, heights.rows[i]) < viewport.min.y {
                        y += seen(i, heights.rows[i]);
                        i += 1;
                    }
                    ui.add_space(y);
                    while i < entries.len() && y < viewport.max.y {
                        let line = is_line(&entries[i]);
                        ui.spacing_mut().item_spacing.y = if line { space::XXS } else { space::S };
                        ui.spacing_mut().interact_size.y = if line { STEP_H } else { style::CONTROL_H };
                        if let Some((up, part)) = cut.as_ref().and_then(|c| c.part(i, heights.rows[i])) {
                            if part > 0.0 {
                                let draw = |ui: &mut egui::Ui| entry(ui, i, entries, &mut act);
                                heights.rows[i] = super::motion::cut(ui, (tab.id, i), up, unfolded, draw, |_| part);
                            }
                            y += part;
                            i += 1;
                            continue;
                        }
                        if places[i] != Place::Hidden {
                            if act.answer_ends.binary_search(&i).is_ok()
                                && let Some(end) = end_of(i)
                            {
                                act.ends.insert(i, end);
                            }
                            let top = ui.cursor().top();
                            ui.push_id((tab.id, i), |ui| {
                                if let Some((_, at)) = heights.born.iter().find(|(b, _)| *b == i) {
                                    ui.multiply_opacity(super::motion::entrance(ui.ctx(), *at, super::motion::SHOW));
                                }
                                let mut draw = |ui: &mut egui::Ui| entry(ui, i, entries, &mut act);
                                let Place::Summary { run, open } = places[i] else { return draw(ui) };
                                let user = runs[run].user;
                                if summary_line(ui, tab.id, &runs[run], open) {
                                    toggled = Some((user, open));
                                }
                                if folding == Some(user) {
                                    // Nothing shown, no gap over it either: the fold ends where the folded line does.
                                    ui.add_space((first_step - 1.0) * ui.spacing().item_spacing.y);
                                    super::motion::cut(ui, "first step", 0.0, unfolded, draw, |height| height * first_step);
                                } else if open {
                                    draw(ui);
                                }
                            });
                            // The current match: a mark in the margin, and in sight once it is drawn.
                            if act.target == Some(i) {
                                let rect = egui::Rect::from_x_y_ranges(
                                    ui.max_rect().left() - 14.0..=ui.max_rect().left() - 11.0,
                                    top..=ui.cursor().top(),
                                );
                                ui.painter().rect_filled(rect, 2, style::theme(ui).yellow);
                                if find.jump {
                                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                    super::search::jumped(ui.ctx(), tab.id);
                                }
                            }
                            heights.rows[i] = ui.cursor().top() - top;
                        }
                        y += seen(i, heights.rows[i]);
                        i += 1;
                    }
                    ui.add_space((i..entries.len()).map(|i| seen(i, heights.rows[i])).sum());
                    let top = ui.cursor().top();
                    check = super::check_view::under(ui, tab);
                    heights.under = ui.cursor().top() - top;
                    // What the run is doing shows above the composer (composer.rs), always in sight.
                    // The pending approval is pinned above the composer (approvals.rs), not drawn here.
                    // Air between the last line and the composer, scrolled to the bottom.
                    ui.add_space(BOTTOM);
                });
            });
        });
        let offset = area.state.clamped_offset().y;
        if heights.going.is_none() && (offset - heights.offset).abs() > 0.5 {
            heights.chosen = None;
        }
        heights.offset = offset;
        heights.scrolled_up = area.content_size.y - area.inner_rect.height() - heights.offset > 1.0;
        heights.going = heights.going.filter(|goal| gone_to.is_none_or(|o| (offset_of(*goal, &heights.rows) - o).abs() > 0.5));
        if heights.going.is_some() {
            ui.ctx().request_repaint();
        }
        style::fade_scrolled(ui, mark, &area, 24.0);
        let bar = style::scroll_rail(ui, &area, [false, true]);
        // The user's messages beside the bar, to find one in a long conversation. The current one: the last to have reached
        // the top of the view, or nearly.
        let asked: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].kind == Kind::User).collect();
        let reached = if heights.scrolled_up {
            let mut y = TOP;
            entries
                .iter()
                .zip(&heights.rows)
                .enumerate()
                .take_while(|(i, (_, h))| {
                    let top = y;
                    y += seen(*i, **h);
                    top - TOP <= offset + 40.0
                })
                .filter(|(_, (e, _))| e.kind == Kind::User)
                .count()
        } else {
            asked.len()
        };
        let chosen = heights.chosen.and_then(|entry| asked.binary_search(&entry).ok());
        let title = |n: usize| asked_title(&entries[asked[n]]);
        let id = heights_id.with("asked");
        if let Some(n) = super::asked::show(ui, id, area.inner_rect, bar, asked.len(), chosen.unwrap_or(reached.saturating_sub(1)), title) {
            heights.going = Some(Goal { entry: asked[n], below: TOP });
            heights.chosen = Some(asked[n]);
            ui.ctx().request_repaint();
        }
        if let Some((user, open)) = toggled {
            // Clicked again halfway, it turns back from where it is.
            if folding != Some(user) {
                super::motion::place(ui.ctx(), folding_id(tab.id), if open { 1.0 } else { 0.0 });
            }
            heights.folding = Some(Folding { user, last: false });
        }
        heights.docs = std::mem::take(&mut act.docs[1]);
        ui.data_mut(|d| {
            d.insert_temp(heights_id, heights);
            match &act.confirming {
                Some(c) => {
                    d.insert_temp(confirm_id, c.clone());
                }
                None => d.remove::<String>(confirm_id),
            }
        });
        let restore = act.restore;
        // Show changes: the run's steps unfolded, and each of its changes open.
        if let Some(end) = act.review.take() {
            ui.data_mut(|d| {
                d.insert_temp(run_id(tab.id, end.user), true);
                for i in &end.diffs {
                    d.insert_temp(step_id(tab.id, *i), true);
                }
                // Under a long answer they open out of sight: the first one comes under the eyes.
                let entry = end.diffs[0];
                let heights = d.get_temp_mut_or_default::<Heights>(heights_id);
                (heights.going, heights.chosen) = (Some(Goal { entry, below: TOP }), None);
            });
        }
        // The message text and which occurrence of it: what Pi's list is matched by.
        let edit = act.edit.map(|(i, with_files)| {
            let text = entries[i].text.trim().to_owned();
            let nth = entries[..i].iter().filter(|e| e.kind == Kind::User && e.text.trim() == text).count();
            (text, nth, with_files)
        });
        let retry = act.retry;
        drop(checkpoints);
        match check {
            Some(super::check_view::Pick::Stop) => tab.stop_check(),
            Some(super::check_view::Pick::Mend) => tab.mend_again(),
            Some(super::check_view::Pick::Again) => tab.check_again(),
            None => {}
        }
        if let Some(id) = restore {
            tab.restore(&id);
        }
        if let Some((text, nth, with_files)) = edit {
            tab.edit_message(&text, nth, with_files);
        }
        if retry && tab.t.state() == pier::session::state::State::Crashed {
            tab.reopen = true;
            ui.ctx().request_repaint();
        } else if retry {
            tab.retry();
        }
    });
}

/// How many steps (tool calls) the run under way has taken so far.
pub(super) fn steps_so_far(entries: &[Entry]) -> usize {
    entries.iter().rev().take_while(|e| e.kind != Kind::User).filter(|e| e.kind == Kind::Tool).count()
}

/// The step Pi is on: its last tool call still running ("Reading src/main.rs").
pub(super) fn current_step(entries: &[Entry]) -> Option<String> {
    let e = entries.iter().rev().find(|e| e.kind == Kind::Tool)?;
    if e.ok.is_some() {
        return None;
    }
    if e.is_agents() {
        let running = e.agents.as_ref().map_or(0, |c| c.running());
        return Some(match running {
            0 => "Calling agents".into(),
            1 => "1 agent working".into(),
            n => format!("{n} agents working"),
        });
    }
    let (name, target) = e.tool_summary();
    Some(format!("{} {target}", verb_now(name)).trim().to_owned())
}

/// A tool step under way: step_verb's present ("Running", not "Ran").
fn verb_now(tool: &str) -> &str {
    match tool {
        "read" => "Reading",
        "write" => "Writing",
        "make_document" => "Making",
        "edit" => "Editing",
        "bash" | "powershell" => "Running",
        "grep" => "Searching",
        "find" | "tool_search" => "Looking for",
        "ls" => "Listing",
        other => browser_verb(other).map_or(other, |(_, now)| now),
    }
}

/// Where a run's open or folded state is kept: the same wherever it is read from.
fn run_id(tab_id: u64, user: usize) -> egui::Id {
    egui::Id::NULL.with(("run_open", tab_id, user))
}

/// Whether a finished run is unfolded: as it was left, else as the setting says.
fn run_open(ui: &egui::Ui, tab_id: u64, user: usize, fold: bool) -> bool {
    ui.data(|d| d.get_temp::<bool>(run_id(tab_id, user))).unwrap_or(!fold)
}

/// How far the run that is folding is unfolded: one at a time in a conversation.
fn folding_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("run folding", tab_id))
}

/// The folded run: what Pi did, in one line; a click opens or closes its steps. True on that click.
fn summary_line(ui: &mut egui::Ui, tab_id: u64, run: &Run, open: bool) -> bool {
    // Grey, like the steps it stands for; only the failures are red.
    let text = run.summary.text();
    let failed = format!(", {} failed", run.summary.failed);
    let (quiet, loud) = match text.strip_suffix(failed.as_str()) {
        Some(rest) if run.summary.failed > 0 => (rest.to_owned(), failed),
        _ => (text, String::new()),
    };
    let mut job = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let v = ui.visuals();
    job.append(&quiet, 0.0, egui::TextFormat::simple(font.clone(), v.weak_text_color()));
    job.append(&loud, 0.0, egui::TextFormat::simple(font, v.error_fg_color));
    ui.add_space(6.0);
    let clicked = fold_header(ui, egui::Id::NULL.with(("run_head", tab_id, run.user)), open, 14.0, job, false).clicked();
    if clicked {
        ui.data_mut(|d| d.insert_temp(run_id(tab_id, run.user), !open));
    }
    clicked
}

/// The line that opens or folds a section: its chevron and text as one target, lit under the pointer as the
/// column's rows are (a tint behind it, faded in), so it reads as something to click.
fn fold_header(
    ui: &mut egui::Ui,
    id: egui::Id,
    open: bool,
    chevron_size: f32,
    text: impl Into<egui::WidgetText>,
    truncate: bool,
) -> egui::Response {
    let behind = ui.painter().add(egui::Shape::Noop);
    let t = style::theme(ui);
    // Read from last frame, so the chevron brightens with the tint behind.
    let lit = ui.ctx().read_response(id).map_or(0.0, |r| style::hover_fade(ui, &r, r.hovered()));
    // The chevron turns down as the section opens (160 ms).
    let turn = super::motion::toggle(ui.ctx(), id.with("turn"), open, super::motion::SHOW);
    let text: egui::WidgetText = text.into();
    let name = text.text().to_owned();
    let row = ui.horizontal(|ui| {
        // The chevron in the room of a step's icon: the text starts under the steps' own.
        let around = (14.0 - chevron_size) / 2.0;
        ui.add_space(around);
        ui.spacing_mut().item_spacing.x = 8.0 + around;
        let chevron = style::image(icons::CHEVRON_RIGHT, chevron_size).tint(style::mix(t.dim, t.fg, 0.6 * lit));
        ui.add(chevron.rotate(turn * std::f32::consts::FRAC_PI_2, egui::Vec2::splat(0.5)));
        // Wrapped (or cut): a long line must not widen a narrow column (side by side).
        let label = egui::Label::new(text).selectable(false);
        ui.add(if truncate { label.truncate() } else { label.wrap() });
    });
    // The whole line across the column: moving along it, or past the end of its text, keeps it lit.
    let rect = line_rect(ui, row.response.rect);
    let r = ui.interact(rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, &name));
    style::focus_ring(ui, &r, rect);
    // Faint: it says "you can open this", it is not a selection.
    let lit = style::hover_fade(ui, &r, r.hovered());
    if lit > 0.0 {
        ui.painter().set(behind, egui::Shape::rect_filled(rect, style::radius(ui).min(6), t.wash(0.035 * lit)));
    }
    r
}

/// A clickable line's target and tint: the column's width, a little room above and below its text.
fn line_rect(ui: &egui::Ui, text: egui::Rect) -> egui::Rect {
    let x = ui.max_rect().x_range();
    egui::Rect::from_x_y_ranges(x.min - 6.0..=x.max + 6.0, text.top() - 1.0..=text.bottom() + 1.0)
}

/// A section that opens and closes when its header text is clicked; the open state lives in egui's memory.
pub(super) fn fold(ui: &mut egui::Ui, id: egui::Id, header: impl Into<egui::WidgetText>, body: impl FnOnce(&mut egui::Ui)) {
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if fold_header(ui, id.with("head"), open, 12.0, header, true).clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    super::motion::section(ui, id, open, false, |ui| {
        // The open section's body, behind a thin line under its chevron.
        let r = ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.vertical(body);
        });
        let rect = r.response.rect;
        ui.painter().vline(rect.left() + 7.0, rect.y_range(), egui::Stroke::new(1.0, style::theme(ui).line));
    });
}

/// What a step's line shows.
struct Line {
    icon: icons::Icon,
    failed: bool,
    words: egui::text::LayoutJob,
    /// The words whole, when `words` has them cut.
    whole: Option<String>,
    /// At the line's right end: the lines a change added and removed.
    count: Option<(usize, usize)>,
    tip: String,
    /// Whether opening shows anything the line does not: if not, the line is not a button.
    openable: bool,
    /// Open until it is clicked.
    starts_open: bool,
}

/// One of Pi's steps in an open run: an icon saying what kind of step, its line, and a chevron that shows under the
/// pointer (or while open); a click on the line opens what it holds, faded in, under the text.
fn step(ui: &mut egui::Ui, id: egui::Id, line: Line, body: impl FnOnce(&mut egui::Ui)) {
    let Line { icon, failed, words, whole, count, tip, openable, starts_open } = line;
    let mut open = openable && ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(starts_open);
    let t = style::theme(ui);
    let head_id = id.with("head");
    // Last frame's hover, so the icon and chevron light with the tint behind.
    let lit = ui.ctx().read_response(head_id).map_or(0.0, |r| style::hover_fade(ui, &r, openable && r.hovered()));
    let turn = super::motion::toggle(ui.ctx(), id.with("turn"), open, super::motion::SHOW);
    let behind = ui.painter().add(egui::Shape::Noop);
    let count = count.map(|(added, removed)| super::review::counts(ui, added, removed));
    // Said with the spaces the line only draws.
    let said = whole.is_none().then_some(&words);
    let mut name = whole.unwrap_or_default();
    for job in said.into_iter().chain(&count) {
        for s in &job.sections {
            if !name.is_empty() && (s.leading_space > 0.0 || s.byte_range.start.0 == 0) {
                name.push(' ');
            }
            name += &job.text[s.byte_range.start.0..s.byte_range.end.0];
        }
    }
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let left = |ui: &mut egui::Ui| {
            let tint = if failed { t.red } else { style::mix(t.dim, t.fg, 0.5 * lit) };
            ui.add(style::image(icon, 14.0).tint(tint));
            // Room kept for the chevron: a long name cut without it would push it past the column, or over the count.
            let room = ui.available_width();
            ui.scope(|ui| {
                ui.set_max_width(room - 20.0);
                ui.add(egui::Label::new(words).selectable(false).truncate());
            });
            let shown = lit.max(turn);
            if shown > 0.01 {
                let chevron = style::image(icons::CHEVRON_RIGHT, 12.0).tint(t.dim.gamma_multiply(shown));
                ui.add(chevron.rotate(turn * std::f32::consts::FRAC_PI_2, egui::Vec2::splat(0.5)));
            }
        };
        let Some(count) = count else { return left(ui) };
        // Placed first: a long name is cut before it.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(count).selectable(false).extend());
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), left);
        });
    });
    let rect = line_rect(ui, row.response.rect);
    let head = if openable {
        ui.interact(rect, head_id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        ui.interact(rect, head_id, egui::Sense::hover())
    };
    if openable {
        head.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, &name));
        style::focus_ring(ui, &head, rect);
    }
    let lit = style::hover_fade(ui, &head, openable && head.hovered());
    if lit > 0.0 {
        ui.painter().set(behind, egui::Shape::rect_filled(rect, style::radius(ui).min(6), t.wash(0.035 * lit)));
    }
    let head = if tip.is_empty() { head } else { head.tip(tip) };
    if head.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    // Nothing shown, no gap over it either: the fold ends where the closed line does.
    ui.add_space((super::motion::unfolded(ui.ctx(), id, open) - 1.0) * ui.spacing().item_spacing.y);
    let k = super::motion::section(ui, id, open, false, |ui| {
        ui.spacing_mut().item_spacing.y = space::S;
        ui.spacing_mut().interact_size.y = style::CONTROL_H;
        // Under the text, with a thin line down from the icon tying it to its step.
        let r = ui.horizontal(|ui| {
            // A block's text, inside its 10 px of padding, starts under the step's text (22 px in).
            ui.add_space(STEP_BODY);
            ui.vertical(body);
        });
        let x = row.response.rect.left() + 7.0;
        ui.painter().vline(x, r.response.rect.y_range(), egui::Stroke::new(1.0, t.line));
    });
    if k > 0.0 {
        ui.add_space(4.0 * k);
    }
}

/// The padding inside an open step's blocks.
const BLOCK_PAD: f32 = 10.0;
/// An open step's body: a block's text, inside its padding, starts under the step's verb (icon 14 and a gap of 8).
const STEP_BODY: f32 = 22.0 - BLOCK_PAD;

/// What the step line already shows whole is not shown again when it opens: a value this short, on one line.
const SHOWN_WHOLE: usize = 60;

/// A tool call's arguments as its open step shows them: the name (none for the command, which needs none) and the
/// text, leaving out the one its line already shows whole. Whatever is not JSON comes as it is.
fn arg_rows(args: &str) -> Vec<(Option<String>, String)> {
    const ON_THE_LINE: [&str; 5] = ["command", "path", "pattern", "query", "url"];
    let Some(map) = serde_json::from_str::<serde_json::Value>(args).ok().and_then(|v| v.as_object().cloned()) else {
        return if args.trim().is_empty() { vec![] } else { vec![(None, args.to_owned())] };
    };
    let on_the_line = ON_THE_LINE.iter().find(|k| map.get(**k).is_some_and(|v| v.is_string()));
    let mut rows = Vec::new();
    for (key, value) in &map {
        let text = match value {
            serde_json::Value::Null => continue,
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let whole = !text.contains('\n') && text.chars().count() <= SHOWN_WHOLE;
        if on_the_line.is_some_and(|k| *k == key) && whole {
            continue;
        }
        rows.push(((key != "command").then(|| key.clone()), text));
    }
    rows
}

/// Text in an open step's body that is not in a block: moved in by a block's padding, to line up with it.
fn in_step_column(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        ui.add_space(BLOCK_PAD);
        add(ui);
    });
}

/// Lines of a long argument (a whole written file) shown before "N more lines".
const ARG_LINES: usize = 24;

/// Text as it was written or printed, on a faint block.
pub(super) fn block(ui: &mut egui::Ui, text: String) {
    let t = style::theme(ui);
    egui::Frame::new()
        .fill(t.wash(0.05))
        .corner_radius(style::radius(ui).min(6))
        .inner_margin(egui::Margin::symmetric(BLOCK_PAD as i8, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).monospace().color(style::mix(t.dim, t.fg, 0.6))).wrap());
        });
}

/// A quiet line that shows more, or less, of what is beside it. True on a click.
fn more_link(ui: &mut egui::Ui, label: &str) -> bool {
    let text = RichText::new(label).small().color(style::theme(ui).dim);
    ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Of a failure's output, shown without a click: a few lines and letters say why.
const FAILURE: (usize, usize) = (6, 600);

/// Where the last `lines` lines of `output` start, at most `letters` bytes from its end.
fn end_of_output(output: &str, (lines, letters): (usize, usize)) -> usize {
    let near = output.ceil_char_boundary(output.len().saturating_sub(letters));
    output[near..].rmatch_indices('\n').nth(lines - 1).map_or(near, |(at, _)| near + at + 1)
}

/// What a command printed, from its end (where the result is), as much as `size` says; a click shows what is before,
/// and the `more` its caller holds back. Whether all of it shows.
fn tool_output(ui: &mut egui::Ui, id: egui::Id, output: &str, size: (usize, usize), more: bool) -> bool {
    let all_id = id.with("all output");
    let all = ui.data(|d| d.get_temp::<bool>(all_id)).unwrap_or(false);
    let start = end_of_output(output, size);
    if start > 0 || more {
        let label = match output[..start].matches('\n').count() {
            _ if all => "Show less".to_owned(),
            0 => "… Show all".to_owned(),
            before => format!("… {}", pier::text::count(before, "earlier line")),
        };
        in_step_column(ui, |ui| {
            if more_link(ui, &label) {
                ui.data_mut(|d| d.insert_temp(all_id, !all));
            }
        });
    }
    block(ui, output[if all { 0 } else { start }..].to_owned());
    all
}

/// An open tool step's rows (`arg_rows`): the command, and long texts, as blocks; the rest as "name value" lines.
fn tool_args(ui: &mut egui::Ui, rows: Vec<(Option<String>, String)>) {
    let t = style::theme(ui);
    let first_lines = |ui: &mut egui::Ui, text: &str| {
        let total = text.lines().count();
        let mut shown: String = text.lines().take(ARG_LINES).collect::<Vec<_>>().join("\n");
        if total > ARG_LINES {
            shown.push_str(&format!("\n… {} more lines", total - ARG_LINES));
        }
        block(ui, shown);
    };
    for (key, text) in rows {
        match key {
            // The command (or arguments that are not JSON): a block, no name needed.
            None => first_lines(ui, &text),
            Some(key) if text.contains('\n') || text.chars().count() > 80 => {
                in_step_column(ui, |ui| {
                    ui.label(RichText::new(key).small().color(t.dim));
                });
                first_lines(ui, &text);
            }
            // "timeout 5": one line of text, the name and its value the same size on the same baseline.
            Some(key) => in_step_column(ui, |ui| {
                let size = egui::TextStyle::Small.resolve(ui.style()).size;
                let mut job = egui::text::LayoutJob::default();
                job.append(&key, 0.0, egui::TextFormat::simple(egui::FontId::proportional(size), t.dim));
                let value = egui::TextFormat::simple(egui::FontId::proportional(size), style::mix(t.dim, t.fg, 0.45));
                job.append(&text, 8.0, value);
                ui.add(egui::Label::new(job).wrap());
            }),
        }
    }
}

/// Lines of a thought shown before "Show all".
const THOUGHT_ROWS: usize = 6;

/// About how many sentences a thought has ("1.9" and "e.g." aside, near enough for a size).
fn sentences(text: &str) -> usize {
    let text = text.trim();
    // A stop followed by a space or the end; a last sentence without one counts too.
    let ends = text
        .char_indices()
        .filter(|&(k, c)| matches!(c, '.' | '!' | '?') && text[k + c.len_utf8()..].chars().next().is_none_or(char::is_whitespace))
        .count();
    let open_end = !text.is_empty() && !text.ends_with(['.', '!', '?']);
    ends + usize::from(open_end)
}

/// An open thought, as one thinks it: grey italics behind the step's thin line, cut after a few lines with Show all.
fn thought(ui: &mut egui::Ui, id: egui::Id, text: &str) {
    let all_id = id.with("all");
    let all = ui.data(|d| d.get_temp::<bool>(all_id)).unwrap_or(false);
    in_step_column(ui, |ui| {
        ui.vertical(|ui| {
            let t = style::theme(ui);
            let font = egui::TextStyle::Body.resolve(ui.style());
            let format = egui::TextFormat { italics: true, ..egui::TextFormat::simple(font, style::mix(t.dim, t.fg, 0.35)) };
            let mut job = egui::text::LayoutJob::single_section(text.trim().to_owned(), format);
            job.wrap.max_width = ui.available_width();
            super::search::mark(ui, &mut job);
            if !all {
                job.wrap.max_rows = THOUGHT_ROWS;
            }
            let galley = ui.painter().layout_job(job);
            let cut = galley.elided;
            ui.add(egui::Label::new(galley).selectable(true));
            if cut || all {
                let label = if all { "Show less" } else { "Show all" };
                if more_link(ui, label) {
                    ui.data_mut(|d| d.insert_temp(all_id, !all));
                }
            }
        });
    });
}
/// What the entries can do, and what the user asked for this frame.
struct Actions<'a> {
    can_restore: bool,
    can_edit: bool,
    /// By a message's place in the conversation: the checkpoint taken before it.
    checkpoints: &'a std::collections::HashMap<usize, &'a str>,
    /// The checkpoint whose Restore was clicked, waiting for the user to confirm.
    confirming: Option<String>,
    restore: Option<String>,
    /// Edit on entry i, with the files put back or not.
    edit: Option<(usize, bool)>,
    /// The last answer of each finished run, in order (searched by halves): Copy goes under it.
    answer_ends: Vec<usize>,
    /// The entry Pi is on, while it works: its text may stop anywhere.
    writing: Option<usize>,
    /// The entries that came a moment ago, while Pi works: their text flows in from its first word.
    fresh: Vec<usize>,
    /// The answers drawn in the last frame, and in this one (`Heights::docs`).
    docs: [std::collections::HashMap<usize, super::markdown::Doc>; 2],
    tab_id: u64,
    /// The agents that wait for the user, by name.
    asking: Vec<String>,
    /// By last answer drawn this frame: what its run did (files, lines, time), said under it.
    ends: std::collections::HashMap<usize, RunEnd>,
    /// The run whose Show changes was clicked.
    review: Option<RunEnd>,
    /// The search's current match.
    target: Option<usize>,
    /// The error Retry goes under (`failure`), while nothing runs.
    retry_at: Option<usize>,
    retry: bool,
    /// Pi had done part of the last message: Retry carries on instead.
    work_done: bool,
    /// Pi has quit: Retry starts it again instead.
    crashed: bool,
    /// The conversation's model picks another for each request (Pier's Auto): each answer names the one that wrote it.
    routed: bool,
}

/// Where a step's open state is kept: the same from its line and from the search.
fn step_id(tab_id: u64, i: usize) -> egui::Id {
    egui::Id::NULL.with(("step_open", tab_id, i))
}

/// What a finished run changed and how long it took: the line under its last answer.
#[derive(Clone, Default)]
struct RunEnd {
    user: usize,
    files: Vec<String>,
    added: usize,
    removed: usize,
    /// The steps that hold its changes (Show changes opens them).
    diffs: Vec<usize>,
    took: Option<std::time::Duration>,
    /// The checkpoint taken before its message: Undo goes back there.
    checkpoint: Option<String>,
    /// Runs came after it, which going back undoes too.
    followed: bool,
}

/// The files a run wrote or edited, and the lines its edits added and removed.
fn run_end(entries: &[Entry], run: &Run) -> RunEnd {
    let mut end = RunEnd { user: run.user, ..Default::default() };
    for (i, e) in entries.iter().enumerate().take(run.end).skip(run.user + 1).filter(|(_, e)| e.kind == Kind::Tool && e.ok == Some(true)) {
        let (name, target) = e.tool_summary();
        if matches!(name, "write" | "edit" | "make_document") && !target.is_empty() && !end.files.iter().any(|f| *f == target) {
            end.files.push(target.into_owned());
        }
        if e.diff.is_some() {
            end.added += e.diff_counts.0;
            end.removed += e.diff_counts.1;
            end.diffs.push(i);
        }
    }
    end
}

/// "42 s", "1 min 12 s".
pub(super) fn seconds(s: u64) -> String {
    if s < 60 { format!("{s} s") } else { format!("{} min {:02} s", s / 60, s % 60) }
}

/// In the line under a run's last answer, when it changed files: "2 files +24 −6 · 1 min 12 s", Show changes and Undo.
fn run_end_line(ui: &mut egui::Ui, end: &RunEnd, act: &mut Actions) {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let n = end.files.len();
    job.append(&pier::text::count(n, "file"), 0.0, egui::TextFormat::simple(small.clone(), t.dim));
    if end.added + end.removed > 0 {
        super::review::append_counts(ui, &mut job, 8.0, end.added, end.removed);
    }
    if let Some(took) = end.took {
        job.append(&format!("· {}", seconds(took.as_secs())), 8.0, egui::TextFormat::simple(small, t.dim));
    }
    style::quiet(ui);
    // 14 points between two words of the line, a button's own padding counted.
    ui.spacing_mut().button_padding.x = 4.0;
    ui.spacing_mut().item_spacing.x = 10.0;
    // On one line: a wrapping label is not centred with the buttons.
    ui.add(egui::Label::new(job).extend()).tip(end.files.join("\n"));
    let undo = end.checkpoint.as_ref().filter(|_| act.can_restore);
    if undo.is_some() {
        ui.spacing_mut().item_spacing.x = 6.0;
    }
    let small = |s: &str| egui::Button::new(RichText::new(s).small()).frame_when_inactive(false);
    if !end.diffs.is_empty() && ui.add(small("Show changes")).tip("Opens this run's steps and what they changed").clicked() {
        act.review = Some(end.clone());
    }
    let undo_tip = "Put the folder's files back as they were before this message";
    ui.spacing_mut().item_spacing.x = 10.0;
    if let Some(id) = undo
        && ui.add(small(if end.followed { "Undo from here" } else { "Undo" })).tip(undo_tip).clicked()
    {
        act.confirming = Some(format!("end:{id}"));
    }
}

/// Where Pi's part starts, under your message: its mark and name, so a reply reads as one.
fn pi_header(ui: &mut egui::Ui) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
        style::paint_project_mark(ui.painter(), rect, "Pi", style::radius(ui).min(5));
        ui.label(style::strong("Pi").color(style::theme(ui).dim));
    });
    ui.add_space(2.0);
}

/// Under a finished answer, on one line: Copy ("Copied" for a moment once clicked), what its run changed, then the model
/// that wrote it when the conversation's model routes (Auto): "claude-opus-5-5 · Anthropic (work)".
fn answer_footer(ui: &mut egui::Ui, i: usize, text: &str, by: Option<&str>, act: &mut Actions) {
    let end = act.ends.get(&i).filter(|e| !e.files.is_empty()).cloned();
    // Wrapped: in a narrow pane its buttons go under it, not past the edge.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(space::S, 0.0);
        // The icon lines up with the text, its button reaching 6 px past it. Sensed there rather than laid out
        // there: a widget placed left of the column widens it, and each answer after it would start further left.
        let (slot, _) = ui.allocate_exact_size(egui::vec2(22.0, 28.0), egui::Sense::hover());
        let rect = egui::Rect::from_min_size(slot.min - egui::vec2(6.0, 0.0), egui::vec2(28.0, 28.0));
        let sensed = ui.interact(rect, ui.make_persistent_id(("answer_copy", i)), egui::Sense::click());
        let id = ui.make_persistent_id(("answer_copied", i, text.len()));
        let now = ui.input(|t| t.time);
        let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
        let (icon, hint) = if copied { (icons::CHECK, "Copied") } else { (icons::COPY, "Copy the answer") };
        if style::icon_button_in(ui, rect, sensed, icon, hint, false).clicked() {
            ui.ctx().copy_text(text.to_owned());
            ui.data_mut(|d| d.insert_temp(id, now));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
        }
        if let Some(end) = &end {
            run_end_line(ui, end, act);
        }
        if let Some(by) = by {
            let label = RichText::new(super::catalog::model_label(by)).small().color(style::theme(ui).dim);
            ui.add(egui::Label::new(label).extend()).tip(by);
        }
    });
    if let Some(id) = end.and_then(|e| e.checkpoint)
        && act.confirming.as_deref() == Some(&format!("end:{id}"))
    {
        confirm_restore(ui, &id, act);
    }
}

/// A sent picture's side in the conversation, in points.
const SENT_THUMB: f32 = 120.0;
/// The room for a time under a film's picture.
const TIME_H: f32 = 18.0;
/// A tool's picture (Pi's screenshot), shown whole: at most this wide and tall.
const SHOT_W: f32 = 280.0;
const SHOT_H: f32 = 170.0;

/// The pictures a tool gave Pi (the browser's screenshots): what Pi saw, whole, a click away from full size.
fn screenshots(ui: &mut egui::Ui, images: &[std::sync::Arc<str>]) {
    let t = style::theme(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for data in images {
            let Some(texture) = sent_texture(ui, data) else {
                super::composer::chip(ui, icons::FILE, t.dim, "image", "An image Pier cannot read", false);
                continue;
            };
            let [w, h] = texture.size().map(|v| v as f32);
            let k = (SHOT_W / w.max(1.0)).min(SHOT_H / h.max(1.0));
            let (rect, r) = ui.allocate_exact_size(egui::vec2(w * k, h * k).max(egui::vec2(24.0, 24.0)), egui::Sense::click());
            let radius = style::radius(ui).min(8);
            egui::Image::new((texture.id(), rect.size())).corner_radius(radius).paint_at(ui, rect);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Pi's screenshot, see it full size"));
            style::focus_ring(ui, &r, rect);
            let line = if r.hovered() { t.tint(t.accent, 0.7) } else { t.line };
            ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
            if r.on_hover_cursor(egui::CursorIcon::ZoomIn).tip("What Pi saw: click to see it full size").clicked() {
                super::viewer::open(ui.ctx(), data, "Pi's screenshot");
            }
        }
    });
}

/// Above a message of yours, on the right: the pictures sent with it, then its files and folders as chips (a file
/// of the project opens on a click). A film's pictures have their time under them. Returns the row's rect.
fn sent_attachments(
    ui: &mut egui::Ui,
    named: &[pier::attach::Attached],
    images: &[std::sync::Arc<str>],
    films: &[(usize, pier::film::Moment)],
    max: f32,
) -> egui::Rect {
    const GAP: f32 = 8.0;
    let t = style::theme(ui);
    let max = max.max(SENT_THUMB);
    let files = |ui: &mut egui::Ui| {
        for a in named.iter().rev() {
            let path = std::path::Path::new(&a.name);
            let (icon, color) = super::composer::kind_look(path, a.folder, &t);
            let file = if a.folder { None } else { super::markdown::file_named(ui, &a.name) };
            let hint = if file.is_some() { format!("Open {}", a.name) } else { a.name.clone() };
            if super::composer::chip(ui, icon, color, a.short(), &hint, false)
                && let Some((path, line)) = file
            {
                super::files_view::request_line(ui.ctx(), path, line);
            }
        }
    };
    let picture = |ui: &mut egui::Ui, i: usize| {
        let Some(texture) = sent_texture(ui, &images[i]) else {
            super::composer::chip(ui, icons::FILE, t.dim, "image", "An image Pier cannot read", false);
            return;
        };
        let film = films.iter().find(|(at, _)| *at == i).map(|(_, moment)| moment);
        let name = film.map(pier::film::Moment::name).unwrap_or_default();
        // Beside a film, a picture without a time keeps the same room: they stay aligned.
        let size = egui::vec2(SENT_THUMB, SENT_THUMB + if films.is_empty() { 0.0 } else { TIME_H });
        ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.set_min_size(size);
            ui.spacing_mut().item_spacing.y = 2.0;
            if super::composer::thumbnail(ui, &texture, SENT_THUMB, &name, false).1 {
                super::viewer::open(ui.ctx(), &images[i], name);
            }
            if let Some(film) = film {
                ui.label(egui::RichText::new(film.time()).small().color(t.dim));
            }
        });
    };
    // Right to left, the last first, so a row reads in the order they were added; row by row, or a wrapped one would put
    // the first pictures at the bottom.
    let row = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
        let layout = egui::Layout::right_to_left(egui::Align::Max).with_main_wrap(true);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
            ui.set_max_width(max);
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            add(ui);
        });
    };
    let per = (((max + GAP) / (SENT_THUMB + GAP)) as usize).max(1);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let chip = |a: &pier::attach::Attached| {
        ui.painter().layout_no_wrap(a.short().to_owned(), font.clone(), t.fg).size().x + 14.0 + 3.0 * ui.spacing().button_padding.x + GAP
    };
    let files_width: f32 = named.iter().map(chip).sum();
    // The files beside the last pictures when there is room, else under them.
    let left = images.len() - images.len().saturating_sub(1) / per * per;
    let beside = !named.is_empty() && left as f32 * (SENT_THUMB + GAP) + files_width <= max;
    let row = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = GAP;
        let mut from = 0;
        while from < images.len() {
            let to = (from + per).min(images.len());
            row(ui, &mut |ui| {
                if beside && to == images.len() {
                    files(ui);
                }
                (from..to).rev().for_each(|i| picture(ui, i));
            });
            from = to;
        }
        if !named.is_empty() && (!beside || images.is_empty()) {
            row(ui, &mut |ui| files(ui));
        }
    });
    row.response.rect
}

/// The id of a thumbnail's texture, from the picture's data: the same picture, attached or sent, reloaded or not,
/// has one texture.
pub(super) fn picture_id(data: &str) -> egui::Id {
    // Its length and a few kilobytes from each end (a picture can be megabytes, hashed every frame): two pictures
    // alike there are the same picture.
    const SAMPLE: usize = 4096;
    let head = data.get(..SAMPLE.min(data.len())).unwrap_or("");
    let tail = data.get(data.len().saturating_sub(SAMPLE)..).unwrap_or("");
    egui::Id::NULL.with(("picture_thumb", data.len(), head, tail))
}

/// A sent picture's texture, made once (`None` kept too, so an unreadable one is not decoded every frame).
fn sent_texture(ui: &egui::Ui, data: &std::sync::Arc<str>) -> Option<egui::TextureHandle> {
    let id = picture_id(data).with("sent");
    if let Some(found) = ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return found;
    }
    let texture = pier::attach::Thumb::from_base64(data).map(|th| {
        let image = egui::ColorImage::from_rgba_unmultiplied([th.width as usize, th.height as usize], &th.rgba);
        ui.ctx().load_texture("sent_thumb", image, egui::TextureOptions::LINEAR)
    });
    ui.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// A message without the lines Pi adds for the model when it makes a picture smaller ("[Image: original 3000x2000, …]").
fn without_picture_notes(text: &str) -> &str {
    let mut text = text.trim_end();
    while let Some(at) = text.rfind("[Image: original ").filter(|&at| text[at..].ends_with(']') && !text[at..].contains('\n')) {
        text = text[..at].trim_end();
    }
    text
}

/// A message of the user's as they wrote it, without what Pi or Pier added for the model, and its films' moments.
pub(super) fn as_written(e: &Entry) -> (&str, Vec<(usize, pier::film::Moment)>) {
    if e.images.is_empty() { (&e.text, vec![]) } else { pier::film::unsaid(without_picture_notes(&e.text)) }
}

/// A message of the user's in one line: its first words, else the files or the pictures it was sent with.
fn asked_title(e: &Entry) -> String {
    let (text, _) = as_written(e);
    // Asked at every frame the list shows: of a long paste, only the start.
    let title = pier::attach::titled(&text[..text.floor_char_boundary(1000)]);
    match title.lines().map(str::trim).find(|l| !l.is_empty()) {
        // More than the list is wide.
        Some(line) => line.chars().take(120).collect(),
        None if e.images.len() == 1 => "1 picture".to_owned(),
        None => format!("{} pictures", e.images.len()),
    }
}

/// Your words on the right, in a tinted bubble as wide as they are, at most most of the column.
fn user_message(ui: &mut egui::Ui, i: usize, e: &Entry, act: &mut Actions) {
    if let Some((command, said)) = pier::workspace::check::failed_check(&e.text) {
        super::check_view::told(ui, step_id(act.tab_id, i), command, said);
        return pi_header(ui);
    }
    ui.add_space(14.0);
    let checkpoint = act.checkpoints.get(&i).copied();
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        // Room kept beside it for its buttons (three at most), and for its own margins: a narrow pane cut them.
        let max = (ui.available_width() * 0.78).min(ui.available_width() - 32.0 - 3.0 * 30.0 - 12.0).max(80.0);
        let t = style::theme(ui);
        // Files and folders added with the + menu lead the text as `@path`: shown as chips, with the pictures.
        let (text, films) = as_written(e);
        let (named, words) = pier::attach::leading_mentions(text);
        let mut rect = None;
        let mut words_rect = None;
        if !named.is_empty() || !e.images.is_empty() {
            // The buttons go beside the words when there are some.
            let wide = if words.is_empty() { max } else { ui.available_width() * 0.78 };
            rect = Some(sent_attachments(ui, &named, &e.images, &films, wide));
            ui.add_space(4.0);
        }
        if !words.is_empty() {
            let body = egui::TextStyle::Body.resolve(ui.style());
            let width = ui.painter().layout(words.to_owned(), body, t.fg, max).size().x.ceil();
            let bubble = egui::Frame::new()
                .fill(t.card)
                .corner_radius(style::radius(ui))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(width);
                        let job = super::search::text(ui, words, egui::TextStyle::Body.resolve(ui.style()), t.fg, width);
                        ui.add(egui::Label::new(job).wrap());
                    });
                });
            words_rect = Some(bubble.response.rect);
            rect = Some(rect.map_or(bubble.response.rect, |r: egui::Rect| r.union(bubble.response.rect)));
        }
        let rect = rect.unwrap_or_else(|| egui::Rect::from_min_size(ui.cursor().right_top(), egui::Vec2::ZERO));
        message_buttons(ui, i, checkpoint, rect, words_rect.unwrap_or(rect), act);
    });
    if let Some(id) = checkpoint
        && act.confirming.as_deref() == Some(id)
    {
        confirm_restore(ui, id, act);
    }
    pi_header(ui);
}

/// The buttons of `message`, while the pointer is over its row: left of `beside`, centred on its first line (its words,
/// or its pictures when it has none).
fn message_buttons(ui: &mut egui::Ui, i: usize, checkpoint: Option<&str>, message: egui::Rect, beside: egui::Rect, act: &mut Actions) {
    let level = beside.top() + (beside.height() / 2.0).min(22.0);
    let mut actions = vec![(icons::GIT_BRANCH, "Fork from here", None)];
    if let Some(id) = checkpoint
        && act.can_restore
    {
        actions.push((icons::HISTORY, "Fork with files as they were", None));
        actions.push((icons::UNDO_2, "Restore files…", Some(id)));
    }
    let row = egui::Rect::from_min_max(egui::pos2(message.left() - 30.0 * actions.len() as f32 - 8.0, message.top()), message.max);
    // Faded in and slid a few pixels toward the bubble, then out a little slower.
    let id = egui::Id::NULL.with(("message_actions", act.tab_id, i));
    let shown = super::motion::hover(ui.ctx(), id, ui.rect_contains_pointer(row));
    if act.can_edit && shown > 0.0 {
        let fork = "A new conversation goes on from just before this message, with its text back in the message box. \
                    This one stays in the list.";
        for (k, (icon, name, restore)) in actions.into_iter().enumerate() {
            let x = beside.left() - 20.0 - 30.0 * k as f32 - 6.0 * (1.0 - shown);
            let spot = egui::Rect::from_center_size(egui::pos2(x, level), egui::vec2(28.0, 28.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
            child.set_opacity(shown);
            let hint = match (&restore, k) {
                (Some(_), _) => format!("{name}\nThe folder's files as they were before this message."),
                (None, 0) => format!("{name}\n{fork}"),
                (None, _) => format!("{name}\n{fork} The folder's files go back too."),
            };
            if style::icon_button(&mut child, icon, &hint, false).clicked() {
                match restore {
                    Some(id) => act.confirming = Some(id.to_owned()),
                    None => act.edit = Some((i, k == 1)),
                }
            }
        }
    }
}

fn entry(ui: &mut egui::Ui, i: usize, entries: &[Entry], act: &mut Actions) {
    let e = &entries[i];
    ui.add_space(after_steps(entries, i));
    let v = ui.visuals().clone();
    match e.kind {
        Kind::User => user_message(ui, i, e, act),
        Kind::Assistant => {
            ui.add_space(2.0);
            let shown = super::motion::flow(ui.ctx(), step_id(act.tab_id, i).with("flow"), &e.text, act.fresh.contains(&i));
            let whole = shown.len() == e.text.len();
            let text = if act.writing == Some(i) || !whole { super::markdown::settled(shown) } else { shown.into() };
            let mut doc = act.docs[0].remove(&i).unwrap_or_default();
            super::markdown::show(ui, &mut doc, &text);
            act.docs[1].insert(i, doc);
            if whole && act.answer_ends.binary_search(&i).is_ok() {
                let by = e.model.as_deref().filter(|_| act.routed);
                answer_footer(ui, i, &e.text, by, act);
            }
        }
        Kind::Thinking => {
            // "Thought · 2 sentences": how long, not its words, which show once open (said once, not twice).
            let t = style::theme(ui);
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mut words = egui::text::LayoutJob::default();
            words.append("Thought", 0.0, egui::TextFormat::simple(body.clone(), v.weak_text_color()));
            let n = sentences(&e.text);
            let size = format!("· {}", pier::text::count(n, "sentence"));
            words.append(&size, 6.0, egui::TextFormat::simple(body, t.dim.gamma_multiply(0.75)));
            let id = step_id(act.tab_id, i);
            let openable = !e.text.trim().is_empty();
            let line = Line {
                icon: icons::LIGHTBULB,
                failed: false,
                words,
                whole: None,
                count: None,
                tip: String::new(),
                openable,
                starts_open: false,
            };
            step(ui, id, line, |ui| thought(ui, id, &e.text));
        }
        Kind::Tool if e.is_agents() => super::agents_view::card(ui, act.tab_id, i, e, &act.asking),
        Kind::Tool => {
            let (name, target) = e.tool_summary();
            // Running: normal text; done: grey; failed or denied: red.
            let color = match e.ok {
                None => v.text_color(),
                Some(true) => v.weak_text_color(),
                Some(false) => v.error_fg_color,
            };
            let mut header = egui::text::LayoutJob::default();
            let body = egui::TextStyle::Body.resolve(ui.style());
            let verb = if e.ok.is_none() { verb_now(name) } else { step_verb(name) };
            let centred = |font, color| egui::TextFormat { valign: egui::Align::Center, ..egui::TextFormat::simple(font, color) };
            header.append(verb, 0.0, centred(body.clone(), color));
            // A path is known by its end: cut in its middle, clear of the icon, the chevron and the lines counted.
            let mut whole = None;
            let mut target = target;
            if matches!(name, "read" | "write" | "edit" | "make_document" | "ls") {
                let verb = ui.painter().layout_no_wrap(verb.to_owned(), body.clone(), color).size().x;
                let counts = if e.diff.is_some() { 90.0 } else { 0.0 };
                let cut = style::middle(ui, &target, &body, ui.available_width() - verb - 52.0 - counts);
                if cut != target {
                    whole = Some(target.into_owned());
                    target = cut.into();
                }
            }
            header.append(&target, 6.0, centred(body, color));
            let icon = match name {
                "bash" | "powershell" => icons::TERMINAL,
                "read" => icons::FILE_TEXT,
                "write" | "edit" | "make_document" => icons::PENCIL,
                "grep" | "find" | "tool_search" => icons::SEARCH,
                "ls" => icons::FOLDER,
                _ if browser_verb(name).is_some() => icons::GLOBE,
                _ => icons::ZAP,
            };
            let icon = if e.ok == Some(false) { icons::CIRCLE_X } else { icon };
            // What the line's words do not say, as the header's help only, not over the open body.
            let mut tip = if e.ok == Some(false) { "Failed or denied.\n".to_owned() } else { String::new() };
            // Who let it run, when it had to ask: a quiet tag rather than a line of its own.
            if let Some(who) = &e.allowed {
                let t = style::theme(ui);
                let small = egui::TextStyle::Small.resolve(ui.style());
                let tag = egui::TextFormat { background: t.wash(0.07), ..egui::TextFormat::simple(small, t.dim) };
                header.append(&format!(" {who} "), 8.0, tag);
                tip += &format!("Needed a permission: {who}.");
            }
            if let Some(path) = &mut whole {
                tip = format!("{path}\n{tip}");
                *path = format!("{verb} {path}");
            }
            super::search::mark(ui, &mut header);
            let id = step_id(act.tab_id, i);
            let rows = asked(e);
            let line = Line {
                icon,
                failed: e.ok == Some(false),
                words: header,
                whole,
                count: e.diff.is_some().then_some(e.diff_counts),
                tip: tip.trim_end().to_owned(),
                openable: e.diff.is_some() || !rows.is_empty() || e.output.is_some(),
                starts_open: starts_open(e),
            };
            step(ui, id, line, |ui| {
                let output = e.output.as_deref();
                // A failure says why first; what was asked comes with the rest of its output.
                if let Some(why) = output.filter(|_| starts_open(e)) {
                    // The browser says why, then the page as it is: that is for Pi.
                    if let Some(at) = why.find("\n### Page").filter(|_| browser_verb(name).is_some()) {
                        if tool_output(ui, id, &why[..at], FAILURE, true) {
                            tool_args(ui, rows);
                            block(ui, why[at + 1..].to_owned());
                        }
                        return;
                    }
                    if tool_output(ui, id, why, FAILURE, !rows.is_empty()) {
                        tool_args(ui, rows);
                    }
                    return;
                }
                tool_args(ui, rows);
                if let Some(diff) = &e.diff {
                    diff_view::show(ui, ("entry_diff", i), diff, 400.0);
                }
                if let Some(output) = output {
                    tool_output(ui, id, output, (ARG_LINES, usize::MAX), false);
                }
            });
        }
        Kind::ToolResult => {
            if !e.images.is_empty() {
                screenshots(ui, &e.images);
            }
        }
        Kind::Notice => {
            let text = style::plain(&e.text);
            ui.horizontal(|ui| {
                // Its words under the steps' own: their icons are 14 wide, with a gap of 8.
                ui.add_space(1.0);
                ui.spacing_mut().item_spacing.x = 9.0;
                let t = style::theme(ui);
                ui.add(style::image(icons::INFO, 12.0).tint(t.dim));
                ui.add(egui::Label::new(RichText::new(text).small().weak()).wrap());
            });
        }
        Kind::Error => {
            let retry = if act.crashed {
                ("Open again", "Starts Pi again on this conversation; what you were writing stays")
            } else if act.work_done {
                ("Go on", "Pi carries on from where it stopped")
            } else {
                ("Retry", "Sends your last message again")
            };
            if error(ui, i, &e.text, (act.retry_at == Some(i)).then_some(retry)) {
                act.retry = true;
            }
        }
        // Offered under the message it was taken before (Restore files…).
        Kind::Checkpoint => {}
    }
}

/// What going back undoes: the folder is saved whole, so more than what Pi changed.
pub(super) const ASK_RESTORE: &str = "Put the folder's files back as they were at this point? Everything changed since is undone, your own edits \
     too, and files created since are deleted. You can undo.";

/// The question a Restore files… click asks, under the message.
fn confirm_restore(ui: &mut egui::Ui, id: &str, act: &mut Actions) {
    let t = style::theme(ui);
    egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui)).inner_margin(12).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.label(ASK_RESTORE);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(act.can_restore, style::primary(ui, "Restore")).clicked() {
                    act.restore = Some(id.to_owned());
                    act.confirming = None;
                }
                if ui.add(style::button(ui, "Cancel")).clicked() {
                    act.confirming = None;
                }
            });
        },
    );
}

/// Whether an error is about a key or a sign-in, which sending again does not mend. `message` and `code`: `error_parts`.
fn needs_key(message: &str, code: Option<&str>) -> bool {
    matches!(code, Some("401" | "403")) || message.contains("No API key found") || message.contains("No model selected")
}

/// An error as a card: its icon, what it says in a sentence, the provider's code, the raw text behind Details; `retry`,
/// a button's word and tip, when the last message failed. True when that was clicked.
fn error(ui: &mut egui::Ui, i: usize, text: &str, retry: Option<(&str, &str)>) -> bool {
    let mut clicked = false;
    let t = style::theme(ui);
    let (message, code) = pier::text::error_parts(text);
    ui.add_space(4.0);
    egui::Frame::new().fill(t.tint(t.red, 0.10)).corner_radius(style::radius(ui)).inner_margin(egui::Margin::symmetric(14, 10)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_height(style::CONTROL_H);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add(style::image(icons::CIRCLE_ALERT, 14.0).tint(t.red));
                // Retry and the code placed first, at the right: the message wraps in what is left, so a long one (or
                // a large text size) never pushes them out of the card.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((word, tip)) = retry {
                        clicked = ui.add(style::button(ui, word)).tip(tip).clicked();
                    }
                    // Its code stays in Details: a narrow card keeps the room for its message.
                    if needs_key(&message, code.as_deref()) {
                        if ui.add(style::button(ui, "Fix in settings")).tip("Opens Models: the keys and sign-ins").clicked() {
                            super::settings_page::open_at(ui.ctx(), "models");
                        }
                    } else if let Some(code) = &code {
                        ui.label(RichText::new(format!("Error {code}")).small().color(t.red));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&message).color(t.fg)).wrap());
                    });
                });
            });
            if message != text.trim() {
                fold(ui, ui.make_persistent_id((i, "error")), RichText::new("Details").small().weak(), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).small().monospace().weak()).wrap());
                });
            }
        },
    );
    ui.add_space(4.0);
    clicked
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_thought_is_counted_in_sentences() {
        use super::sentences;
        assert_eq!(sentences("The user said \"hello\". This is a greeting."), 2);
        assert_eq!(sentences("Since 1.9 three sections; I will read it"), 1);
        assert_eq!(sentences("Done! Next?  Then this"), 3);
        assert_eq!(sentences("  "), 0);
    }

    #[test]
    fn a_failures_output_is_cut_to_its_last_lines_or_letters() {
        use super::end_of_output;
        assert_eq!(end_of_output("one\ntwo", (6, 600)), 0, "short: whole");
        assert_eq!(&"1\n2\n3\n4"[end_of_output("1\n2\n3\n4", (2, 600))..], "3\n4");
        let long = "é".repeat(400);
        assert_eq!(&long[end_of_output(&long, (6, 601))..], "é".repeat(300), "one endless line, never cut inside a letter");
    }

    #[test]
    fn an_open_step_shows_only_what_its_line_does_not() {
        use super::arg_rows;
        assert!(arg_rows(r#"{"command":"ls -la","timeout":null}"#).is_empty(), "a short command is on the line already");
        let long = "cargo test --locked --all-targets -- --nocapture --test-threads 1 x";
        assert_eq!(arg_rows(&format!(r#"{{"command":"{long}"}}"#)), [(None, long.to_owned())]);
        let rows = arg_rows(r#"{"path":"a.py","content":"import os\nprint(1)"}"#);
        assert_eq!(rows, [(Some("content".to_owned()), "import os\nprint(1)".to_owned())]);
        assert_eq!(arg_rows("raw"), [(None, "raw".to_owned())]);
    }

    #[test]
    fn a_refused_key_leads_to_the_settings() {
        use super::needs_key;
        assert!(needs_key("API key expired.", Some("401")) && needs_key("No API key found for openai.", None));
        assert!(needs_key("No summary made: No model selected.", None));
        assert!(!needs_key("Overloaded", Some("529")) && !needs_key("busy", None));
    }

    #[test]
    fn retry_is_offered_for_an_answer_that_failed_only() {
        use pier::session::transcript::{Entry, Kind};
        let failed = Entry { ok: Some(false), ..Entry::new(Kind::Error, "529") };
        let refused = Entry::new(Kind::Error, "Image not attached");
        let [user, answer] = [Kind::User, Kind::Assistant].map(|kind| Entry::new(kind, "x"));
        assert_eq!(super::failure(&[user.clone(), answer.clone(), refused.clone()]), None, "that message was answered");
        assert_eq!(super::failure(&[user.clone(), failed.clone(), refused]), Some(1));
        assert_eq!(super::failure(&[user, failed, answer]), None, "Pi went on by itself");
    }

    #[test]
    fn pis_note_about_a_smaller_picture_is_not_the_users_words() {
        let note = "[Image: original 3000x2000, displayed at 2000x1333. Multiply coordinates by 1.50 to map to original image.]";
        assert_eq!(super::without_picture_notes(&format!("look at this\n{note}\n{note}")), "look at this");
        assert_eq!(super::without_picture_notes(note), "");
        assert_eq!(super::without_picture_notes("[Image: original] is my word"), "[Image: original] is my word");
    }
}
