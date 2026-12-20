//! Central panel: the conversation. Your messages on the right; under each, Pi's steps folded into one summary line
//! (open while it works), then its answer. Only the entries on screen are laid out, so a long session costs no more
//! than a short one. Sections open on a click of their line, a chevron before it, as in pier-interface.

use super::style::Tip;
use super::{diff_view, icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Entry, Kind, Run, is_step, runs, step_verb};
use pier::workspace::Tab;

/// Width of the reading column, shared with the message card.
pub const COLUMN: f32 = 860.0;
/// The least room between the reading column and the conversation's sides.
const SIDE: f32 = 24.0;
/// Space above the conversation's first line.
const TOP: f32 = 16.0;
/// Space under the last line, above the composer.
const BOTTOM: f32 = 28.0;

/// Height of each entry as last drawn (at whatever width it was then); entries not drawn yet are estimated.
#[derive(Clone, Default)]
struct Heights {
    rows: Vec<f32>,
}

/// A first guess from the text length, corrected once the entry is drawn.
fn estimate(e: &Entry, row: f32, chars_per_line: usize) -> f32 {
    let lines: usize = e.text.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum::<usize>().max(1);
    match e.kind {
        Kind::Tool if e.is_agents() => super::agents_view::estimate(e),
        Kind::ToolResult if !e.images.is_empty() => SHOT_H + 8.0,
        Kind::Thinking | Kind::Tool | Kind::ToolResult => row,
        // Shown under its message, not as a line of its own.
        Kind::Checkpoint => 0.0,
        Kind::User => {
            let files = if pier::attach::leading_mentions(&e.text).0.is_empty() { 0.0 } else { 36.0 };
            let pictures = if e.images.is_empty() { 0.0 } else { SENT_THUMB + 8.0 };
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

/// `fold`: a finished run starts folded (setting); a click opens or folds it either way.
fn places(ui: &egui::Ui, tab_id: u64, entries: &[Entry], runs: &[Run], live: bool, fold: bool) -> Vec<Place> {
    // A restore point is offered under the message it was taken before.
    let mut places: Vec<Place> = entries.iter().map(|e| if e.kind == Kind::Checkpoint { Place::Hidden } else { Place::Shown }).collect();
    for (r, run) in runs.iter().enumerate() {
        // The run Pi works on stays open; a finished one folds unless it was opened.
        let working = live && r == runs.len() - 1;
        let open = working || ui.data(|d| d.get_temp::<bool>(run_id(tab_id, run.user))).unwrap_or(!fold);
        for (i, e) in entries.iter().enumerate().take(run.end).skip(run.user + 1) {
            places[i] = if e.is_agents() {
                Place::Shown // the agents Pi called: a card that stays, folded run or not
            } else if Some(i) == run.first_step && !working {
                Place::Summary { run: r, open }
            } else if (is_step(e.kind) && !open) || (e.kind == Kind::ToolResult && e.diff.is_none() && e.images.is_empty()) {
                Place::Hidden
            } else {
                Place::Shown
            };
        }
    }
    places
}

/// Where the checkpoint waiting for a Restore confirmation is kept; shared with the right column.
pub(super) fn confirm_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("restore_confirm", tab_id))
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
            (title.clone(), format!("{folder}  ·  {when}  ·  {} KB  ·  opening", bytes.div_ceil(1024)))
        }
        None => ("New conversation".to_owned(), format!("{folder}  ·  starting Pi")),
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
    ui.ctx().request_repaint();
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
            tab_id: tab.id,
            ends: std::collections::HashMap::new(),
            review: None,
            target: None,
            retry_at: (!tab.busy())
                .then(|| tab.t.entries().iter().rposition(|e| e.kind == Kind::Error))
                .flatten()
                .filter(|&i| tab.t.entries()[i..].iter().all(|e| e.kind != Kind::User))
                .filter(|_| tab.t.entries().iter().any(|e| e.kind == Kind::User)),
            retry: false,
            routed: tab.t.model().is_some_and(|m| m.provider == "pier"),
        };

        let heights_id = ui.make_persistent_id(("transcript_heights", tab.id));
        let mut heights: Heights = ui.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Heights>(heights_id)));
        // Not reset when the width changes: the heights measured at the last width stay as guesses until each row is
        // drawn again. Nearer than estimates, and free: estimating every entry at each frame of a resize cost ms.
        let width = ui.available_width();
        let entries = tab.t.entries();
        // Pi starting, or a conversation's history on its way: said in the middle, not an empty page.
        let starting = tab.mode().is_none() && tab.t.state() != pier::session::state::State::Crashed;
        if entries.is_empty() && (starting || tab.t.awaiting_history) {
            waiting_for_pi(ui, tab);
            ui.data_mut(|d| d.insert_temp(heights_id, heights));
            return;
        }
        heights.rows.truncate(entries.len()); // a fork starts the transcript over
        let row = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
        let chars_per_line = ((width / (row * 0.5)) as usize).max(20);
        let known = heights.rows.len();
        heights.rows.extend(entries[known..].iter().map(|e| estimate(e, row, chars_per_line)));

        let live = tab.t.state().is_running();
        let runs = runs(entries);
        // Ctrl+F: before anything is drawn, so the text drawn below tints what it looks for.
        let (find, found) = super::search::bar(ui, tab.id, entries, ui.max_rect());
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
        let places = places(ui, tab.id, entries, &runs, live, fold);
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
            end.checkpoint = checkpoints.get(entries[run.user].text.trim()).map(|c| (*c).to_owned());
            Some(end)
        };
        for (h, p) in heights.rows.iter_mut().zip(&places) {
            if *p == Place::Hidden {
                *h = 0.0;
            }
        }

        // Per tab: its own scroll position and unfolded sections. Faded at an edge with more beyond.
        let mark = style::paint_mark(ui);
        let mut scroll = egui::ScrollArea::vertical().id_salt(("transcript", tab.id)).stick_to_bottom(true).auto_shrink(false);
        // Toward a match not drawn yet, from the heights known; once drawn, it is brought to the middle exactly.
        if let Some(t) = target.filter(|_| find.jump) {
            let above: f32 = TOP + heights.rows[..t].iter().sum::<f32>();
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
                    while i < entries.len() && y + heights.rows[i] < viewport.min.y {
                        y += heights.rows[i];
                        i += 1;
                    }
                    ui.add_space(y);
                    while i < entries.len() && y < viewport.max.y {
                        if places[i] != Place::Hidden {
                            if act.answer_ends.binary_search(&i).is_ok()
                                && let Some(end) = end_of(i)
                            {
                                act.ends.insert(i, end);
                            }
                            let top = ui.cursor().top();
                            ui.push_id((tab.id, i), |ui| {
                                if let Place::Summary { run, open } = places[i] {
                                    summary_line(ui, tab.id, &runs[run], open);
                                }
                                if !matches!(places[i], Place::Summary { open: false, .. }) {
                                    entry(ui, i, &entries[i], &mut act);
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
                        y += heights.rows[i];
                        i += 1;
                    }
                    ui.add_space(heights.rows[i..].iter().sum());
                    // What the run is doing shows above the composer (composer.rs), always in sight.
                    // The pending approval is pinned above the composer (approvals.rs), not drawn here.
                    // Air between the last line and the composer, scrolled to the bottom.
                    ui.add_space(BOTTOM);
                });
            });
        });
        style::fade_scrolled(ui, mark, &area, 24.0);
        style::scroll_rail(ui, &area, [false, true]);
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
        // Review: the run's steps unfolded, and each of its changes open.
        if let Some(end) = act.review.take() {
            ui.data_mut(|d| {
                d.insert_temp(run_id(tab.id, end.user), true);
                for i in &end.diffs {
                    d.insert_temp(diff_id(tab.id, *i), true);
                }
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
        if let Some(id) = restore {
            tab.restore(&id);
        }
        if let Some((text, nth, with_files)) = edit {
            tab.edit_message(&text, nth, with_files);
        }
        if retry {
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
        "edit" => "Editing",
        "bash" | "powershell" => "Running",
        "grep" => "Searching",
        "find" => "Looking for",
        "ls" => "Listing",
        other => other,
    }
}

/// Where a run's open or folded state is kept: the same wherever it is read from.
fn run_id(tab_id: u64, user: usize) -> egui::Id {
    egui::Id::NULL.with(("run_open", tab_id, user))
}

/// The folded run: what Pi did, in one line; a click opens or closes its steps.
fn summary_line(ui: &mut egui::Ui, tab_id: u64, run: &Run, open: bool) {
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
    if fold_header(ui, egui::Id::NULL.with(("run_head", tab_id, run.user)), open, 14.0, job, false).clicked() {
        ui.data_mut(|d| d.insert_temp(run_id(tab_id, run.user), !open));
    }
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
    let turn = super::motion::toggle(ui.ctx(), id.with("turn"), open, 0.16, super::motion::ease_out);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let chevron = style::image(icons::CHEVRON_RIGHT, chevron_size).tint(style::mix(t.dim, t.fg, 0.6 * lit));
        ui.add(chevron.rotate(turn * std::f32::consts::FRAC_PI_2, egui::Vec2::splat(0.5)));
        // Wrapped (or cut): a long line must not widen a narrow column (side by side).
        let label = egui::Label::new(text).selectable(false);
        ui.add(if truncate { label.truncate() } else { label.wrap() });
    });
    // The whole line across the column: moving along it, or past the end of its text, keeps it lit.
    let rect = line_rect(ui, row.response.rect);
    let r = ui.interact(rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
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
fn fold(ui: &mut egui::Ui, id: egui::Id, header: impl Into<egui::WidgetText>, tip: Option<&str>, body: impl FnOnce(&mut egui::Ui)) {
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let head = fold_header(ui, id.with("head"), open, 12.0, header, true);
    let head = match tip {
        Some(tip) => head.tip(tip),
        None => head,
    };
    if head.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    // Faded in as it opens, so the text below does not jump in all at once.
    let shown = super::motion::toggle(ui.ctx(), id.with("shown"), open, 0.18, super::motion::ease_out);
    if open {
        // The open section's body, behind a thin line under its chevron.
        let top = ui.cursor().top();
        let r = ui.scope(|ui| {
            ui.set_opacity(shown);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.vertical(body);
            })
            .response
        });
        let t = style::theme(ui);
        let x = r.inner.rect.left() + 6.0;
        ui.painter().vline(x, top..=r.inner.rect.bottom(), egui::Stroke::new(1.0, t.line.gamma_multiply(shown)));
    }
}

/// One of Pi's steps in an open run: an icon saying what kind of step, its line, and a chevron that shows under the
/// pointer (or while open); a click on the line opens what it holds, faded in, under the text.
fn step(
    ui: &mut egui::Ui,
    id: egui::Id,
    (icon, failed): (icons::Icon, bool),
    header: egui::text::LayoutJob,
    tip: Option<&str>,
    // Whether opening shows anything the line does not: if not, the line is not a button.
    openable: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    let mut open = openable && ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let t = style::theme(ui);
    let head_id = id.with("head");
    // Last frame's hover, so the icon and chevron light with the tint behind.
    let lit = ui.ctx().read_response(head_id).map_or(0.0, |r| style::hover_fade(ui, &r, openable && r.hovered()));
    let turn = super::motion::toggle(ui.ctx(), id.with("turn"), open, 0.16, super::motion::ease_out);
    let behind = ui.painter().add(egui::Shape::Noop);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tint = if failed { t.red } else { style::mix(t.dim, t.fg, 0.5 * lit) };
        ui.add(style::image(icon, 14.0).tint(tint));
        ui.add(egui::Label::new(header).selectable(false).truncate());
        let shown = lit.max(turn);
        if shown > 0.01 {
            let chevron = style::image(icons::CHEVRON_RIGHT, 12.0).tint(t.dim.gamma_multiply(shown));
            ui.add(chevron.rotate(turn * std::f32::consts::FRAC_PI_2, egui::Vec2::splat(0.5)));
        }
    });
    let rect = line_rect(ui, row.response.rect);
    let head = if openable {
        ui.interact(rect, head_id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        ui.interact(rect, head_id, egui::Sense::hover())
    };
    let lit = style::hover_fade(ui, &head, openable && head.hovered());
    if lit > 0.0 {
        ui.painter().set(behind, egui::Shape::rect_filled(rect, style::radius(ui).min(6), t.wash(0.035 * lit)));
    }
    let head = match tip {
        Some(tip) => head.tip(tip),
        None => head,
    };
    if head.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let shown = super::motion::toggle(ui.ctx(), id.with("shown"), open, 0.18, super::motion::ease_out);
    if open {
        // Under the text, with a thin line down from the icon tying it to its step.
        let top = ui.cursor().top();
        let r = ui.scope(|ui| {
            ui.set_opacity(shown);
            ui.horizontal(|ui| {
                // A block's text, inside its 10 px of padding, starts under the step's text (22 px in).
                ui.add_space(STEP_BODY);
                ui.vertical(body);
            })
            .response
        });
        let x = row.response.rect.left() + 7.0;
        ui.painter().vline(x, top..=r.inner.rect.bottom(), egui::Stroke::new(1.0, t.line.gamma_multiply(shown)));
        ui.add_space(4.0);
    }
}

/// Where an open step's body starts, and the padding inside its blocks: together, the step's text column (icon 14
/// and a gap of 8), so a command's text lines up with the line above it.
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

/// An open tool step's rows (`arg_rows`): the command, and long texts, as blocks; the rest as "name value" lines.
fn tool_args(ui: &mut egui::Ui, rows: Vec<(Option<String>, String)>) {
    let t = style::theme(ui);
    let block = |ui: &mut egui::Ui, text: &str| {
        let total = text.lines().count();
        let mut shown: String = text.lines().take(ARG_LINES).collect::<Vec<_>>().join("\n");
        if total > ARG_LINES {
            shown.push_str(&format!("\n… {} more lines", total - ARG_LINES));
        }
        egui::Frame::new()
            .fill(t.wash(0.05))
            .corner_radius(style::radius(ui).min(6))
            .inner_margin(egui::Margin::symmetric(BLOCK_PAD as i8, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(shown).monospace().color(style::mix(t.dim, t.fg, 0.6))).wrap());
            });
    };
    ui.spacing_mut().item_spacing.y = 6.0;
    for (key, text) in rows {
        match key {
            // The command (or arguments that are not JSON): a block, no name needed.
            None => block(ui, &text),
            Some(key) if text.contains('\n') || text.chars().count() > 80 => {
                in_step_column(ui, |ui| {
                    ui.label(RichText::new(key).small().color(t.dim));
                });
                block(ui, &text);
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
                let link = ui.add(egui::Label::new(RichText::new(label).small().color(t.dim)).sense(egui::Sense::click()));
                let link = link.on_hover_cursor(egui::CursorIcon::PointingHand);
                if link.clicked() {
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
    /// Message text to the checkpoint taken before it.
    checkpoints: &'a std::collections::HashMap<&'a str, &'a str>,
    /// The checkpoint whose Restore was clicked, waiting for the user to confirm.
    confirming: Option<String>,
    restore: Option<String>,
    /// Edit on entry i, with the files put back or not.
    edit: Option<(usize, bool)>,
    /// The last answer of each finished run, in order (searched by halves): Copy goes under it.
    answer_ends: Vec<usize>,
    tab_id: u64,
    /// By last answer drawn this frame: what its run did (files, lines, time), said under it.
    ends: std::collections::HashMap<usize, RunEnd>,
    /// The run whose Review was clicked.
    review: Option<RunEnd>,
    /// The search's current match.
    target: Option<usize>,
    /// The error Retry goes under: the last one, after the last message, while nothing runs.
    retry_at: Option<usize>,
    retry: bool,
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
    /// The entries holding its changes (to open on Review).
    diffs: Vec<usize>,
    took: Option<std::time::Duration>,
    /// The checkpoint taken before its message: Undo all goes back there.
    checkpoint: Option<String>,
}

/// The files a run wrote or edited, and the lines its edits added and removed.
fn run_end(entries: &[Entry], run: &Run) -> RunEnd {
    let mut end = RunEnd { user: run.user, ..Default::default() };
    for (i, e) in entries.iter().enumerate().take(run.end).skip(run.user + 1) {
        match e.kind {
            Kind::Tool if e.ok == Some(true) => {
                let (name, target) = e.tool_summary();
                if matches!(name, "write" | "edit") && !target.is_empty() && !end.files.iter().any(|f| *f == target) {
                    end.files.push(target.into_owned());
                }
            }
            Kind::ToolResult if e.diff.is_some() => {
                end.added += e.diff_counts.0;
                end.removed += e.diff_counts.1;
                end.diffs.push(i);
            }
            _ => {}
        }
    }
    end
}

/// Where an edit's change is kept open or folded: the same from the step and from Review.
fn diff_id(tab_id: u64, i: usize) -> egui::Id {
    egui::Id::NULL.with(("diff_open", tab_id, i))
}

/// "2 files +24 −6 · 1 m 12 s", Review and Undo all, under a run's last answer when it changed files.
fn run_end_line(ui: &mut egui::Ui, end: &RunEnd, act: &mut Actions) {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let n = end.files.len();
    job.append(&if n == 1 { "1 file".to_owned() } else { format!("{n} files") }, 0.0, egui::TextFormat::simple(small.clone(), t.dim));
    if end.added + end.removed > 0 {
        job.append(&format!("+{}", end.added), 8.0, egui::TextFormat::simple(small.clone(), t.green));
        job.append(&format!("−{}", end.removed), 6.0, egui::TextFormat::simple(small.clone(), t.red));
    }
    if let Some(took) = end.took {
        let s = took.as_secs();
        let time = if s < 60 { format!("· {s} s") } else { format!("· {} min {:02} s", s / 60, s % 60) };
        job.append(&time, 8.0, egui::TextFormat::simple(small, t.dim));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(job).tip(end.files.join("\n"));
        ui.add_space(8.0);
        style::quiet(ui);
        let small = |s: &str| egui::Button::new(RichText::new(s).small()).frame_when_inactive(false);
        if !end.diffs.is_empty() && ui.add(small("Review")).tip("Open this run's steps and its changes").clicked() {
            act.review = Some(end.clone());
        }
        if let Some(id) = &end.checkpoint
            && act.can_restore
            && ui.add(small("Undo all")).tip("Put the folder's files back as they were before this message").clicked()
        {
            act.confirming = Some(format!("end:{id}"));
        }
    });
    if let Some(id) = &end.checkpoint
        && act.confirming.as_deref() == Some(&format!("end:{id}"))
    {
        confirm_restore(ui, id, act);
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

/// Under a finished answer: Copy, quiet until hovered ("Copied" for a moment once clicked).
/// Copy, then the model that wrote it when the conversation's model routes (Auto): "claude-opus-5-5 · Anthropic (work)".
fn answer_footer(ui: &mut egui::Ui, i: usize, text: &str, by: Option<&str>) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        // The icon lines up with the text, its button reaching 6 px past it. Sensed there rather than laid out
        // there: a widget placed left of the column widens it, and each answer after it would start further left.
        let (slot, _) = ui.allocate_exact_size(egui::vec2(22.0, 28.0), egui::Sense::hover());
        let rect = egui::Rect::from_min_size(slot.min - egui::vec2(6.0, 0.0), egui::vec2(28.0, 28.0));
        let sensed = ui.interact(rect, ui.make_persistent_id(("answer_copy", i)), egui::Sense::click());
        let id = egui::Id::NULL.with(("answer_copied", i, text.len()));
        let now = ui.input(|t| t.time);
        let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|at| now - at < 1.5);
        let (icon, hint) = if copied { (icons::CHECK, "Copied") } else { (icons::COPY, "Copy the answer") };
        if style::icon_button_in(ui, rect, sensed, icon, hint, false).clicked() {
            ui.ctx().copy_text(text.to_owned());
            ui.data_mut(|d| d.insert_temp(id, now));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
        }
        if let Some(by) = by {
            ui.label(RichText::new(super::catalog::model_label(by)).small().color(style::theme(ui).dim)).tip(by);
        }
    });
}

/// A sent picture's side in the conversation, in points.
const SENT_THUMB: f32 = 120.0;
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
                super::composer::chip(ui, icons::FILE, t.dim, "image", "A picture Pier cannot show (GIF or WebP)", false);
                continue;
            };
            let [w, h] = texture.size().map(|v| v as f32);
            let k = (SHOT_W / w.max(1.0)).min(SHOT_H / h.max(1.0));
            let (rect, r) = ui.allocate_exact_size(egui::vec2(w * k, h * k).max(egui::vec2(24.0, 24.0)), egui::Sense::click());
            let radius = style::radius(ui).min(8);
            egui::Image::new((texture.id(), rect.size())).corner_radius(radius).paint_at(ui, rect);
            let line = if r.hovered() { t.tint(t.accent, 0.7) } else { t.line };
            ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
            if r.on_hover_cursor(egui::CursorIcon::ZoomIn).on_hover_text("What Pi saw: click to see it full size").clicked() {
                super::viewer::open(ui.ctx(), data, "Pi's screenshot");
            }
        }
    });
}

/// Above a message of yours, on the right: the pictures sent with it, then its files and folders as chips (a file
/// of the project opens on a click). Returns the row's rect.
fn sent_attachments(ui: &mut egui::Ui, named: &[pier::attach::Attached], images: &[std::sync::Arc<str>], max: f32) -> egui::Rect {
    let t = style::theme(ui);
    let width = ui.available_width();
    let row =
        ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::right_to_left(egui::Align::Max).with_main_wrap(true), |ui| {
            ui.set_max_width(max.max(SENT_THUMB));
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            // Right to left: the last first, so they read in the order they were added.
            for a in named.iter().rev() {
                let path = std::path::Path::new(&a.name);
                let (icon, color) = super::composer::kind_look(path, a.folder, &t);
                let file = if a.folder { None } else { super::markdown::file_named(ui, &a.name) };
                let hint = if file.is_some() { format!("Open {}", a.name) } else { a.name.clone() };
                if super::composer::chip(ui, icon, color, a.short(), &hint, false)
                    && let Some(path) = file
                {
                    super::files_view::request(ui.ctx(), path, None);
                }
            }
            for data in images.iter().rev() {
                match sent_texture(ui, data) {
                    Some(texture) => {
                        if super::composer::thumbnail(ui, &texture, SENT_THUMB, "", false).1 {
                            super::viewer::open(ui.ctx(), data, "");
                        }
                    }
                    None => {
                        super::composer::chip(ui, icons::FILE, t.dim, "image", "An image Pier cannot show (GIF or WebP)", false);
                    }
                }
            }
        });
    row.response.rect
}

/// A sent picture's texture, made once (`None` kept too, so an unreadable one is not decoded every frame).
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

fn entry(ui: &mut egui::Ui, i: usize, e: &Entry, act: &mut Actions) {
    let v = ui.visuals().clone();
    match e.kind {
        Kind::User => {
            ui.add_space(14.0);
            let checkpoint = act.checkpoints.get(e.text.trim()).map(|c| c.to_string());
            // Your words on the right, in a tinted bubble as wide as they are, at most most of the column.
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let max = ui.available_width() * 0.78;
                let t = style::theme(ui);
                // Files and folders added with the + menu lead the text as `@path`: shown as chips, with the pictures.
                let (named, words) = pier::attach::leading_mentions(&e.text);
                let mut rect = None;
                let mut words_rect = None;
                if !named.is_empty() || !e.images.is_empty() {
                    rect = Some(sent_attachments(ui, &named, &e.images, max));
                    ui.add_space(4.0);
                }
                if !words.is_empty() {
                    let body = egui::TextStyle::Body.resolve(ui.style());
                    let width = ui.painter().layout(words.to_owned(), body, t.fg, max).size().x.ceil();
                    let bubble =
                        egui::Frame::new().fill(t.bubble).corner_radius(style::radius(ui)).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(width);
                                let job = super::search::text(ui, words, egui::TextStyle::Body.resolve(ui.style()), t.fg, width);
                                ui.add(egui::Label::new(job).wrap());
                            });
                        });
                    words_rect = Some(bubble.response.rect);
                    rect = Some(rect.map_or(bubble.response.rect, |r: egui::Rect| r.union(bubble.response.rect)));
                }
                // Beside the bubble, centred on its first line (beside the pictures, centred on them, when there are no
                // words), while the pointer is over the message's row.
                let rect = rect.unwrap_or_else(|| egui::Rect::from_min_size(ui.cursor().right_top(), egui::Vec2::ZERO));
                let beside = words_rect.unwrap_or(rect);
                let level = beside.top() + (beside.height() / 2.0).min(22.0);
                let mut actions = vec![(icons::GIT_BRANCH, "Fork from here", None)];
                if let Some(id) = &checkpoint
                    && act.can_restore
                {
                    actions.push((icons::HISTORY, "Fork with files as they were", None));
                    actions.push((icons::UNDO_2, "Restore files…", Some(id.clone())));
                }
                let row = egui::Rect::from_min_max(egui::pos2(rect.left() - 30.0 * actions.len() as f32 - 8.0, rect.top()), rect.max);
                // Faded in and slid a few pixels toward the bubble, then out a little slower.
                let shown = super::motion::hover(ui.ctx(), egui::Id::NULL.with(("message_actions", i)), ui.rect_contains_pointer(row));
                if act.can_edit && shown > 0.0 {
                    let fork = "A new conversation goes on from just before this message, with its text back in the editor. This one stays in History.";
                    for (k, (icon, name, restore)) in actions.into_iter().enumerate() {
                        let x = beside.left() - 20.0 - 30.0 * k as f32 - 6.0 * (1.0 - shown);
                        let spot = egui::Rect::from_center_size(egui::pos2(x, level), egui::vec2(28.0, 28.0));
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
                        child.set_opacity(shown);
                        let hint = match (&restore, k) {
                            (Some(_), _) => format!("{name}
The folder's files as they were before this message."),
                            (None, 0) => format!("{name}
{fork}"),
                            (None, _) => format!("{name}
{fork} The folder's files go back too."),
                        };
                        if style::icon_button(&mut child, icon, &hint, false).clicked() {
                            match restore {
                                Some(id) => act.confirming = Some(id),
                                None => act.edit = Some((i, k == 1)),
                            }
                        }
                    }
                }
            });
            if let Some(id) = checkpoint
                && act.confirming.as_ref() == Some(&id)
            {
                confirm_restore(ui, &id, act);
            }
            pi_header(ui);
        }
        Kind::Assistant => {
            ui.add_space(2.0);
            super::markdown::show(ui, &e.text);
            if act.answer_ends.binary_search(&i).is_ok() {
                let by = e.model.as_deref().filter(|_| act.routed);
                answer_footer(ui, i, &e.text, by);
                if let Some(end) = act.ends.get(&i).filter(|e| !e.files.is_empty()).cloned() {
                    run_end_line(ui, &end, act);
                }
            }
        }
        Kind::Thinking => {
            // "Thought · 2 sentences": how long, not its words, which show once open (said once, not twice).
            let t = style::theme(ui);
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mut header = egui::text::LayoutJob::default();
            header.append("Thought", 0.0, egui::TextFormat::simple(body.clone(), v.weak_text_color()));
            let n = sentences(&e.text);
            let size = if n == 1 { "· 1 sentence".to_owned() } else { format!("· {n} sentences") };
            header.append(&size, 6.0, egui::TextFormat::simple(body, t.dim.gamma_multiply(0.75)));
            let id = step_id(act.tab_id, i);
            step(ui, id, (icons::LIGHTBULB, false), header, None, !e.text.trim().is_empty(), |ui| thought(ui, id, &e.text));
        }
        Kind::Tool if e.is_agents() => super::agents_view::card(ui, act.tab_id, i, e),
        Kind::Tool => {
            let (name, target) = e.tool_summary();
            // Running: normal text; done: grey; failed or denied: red.
            let (color, state) = match e.ok {
                None => (v.text_color(), "running"),
                Some(true) => (v.weak_text_color(), "done"),
                Some(false) => (v.error_fg_color, "failed or denied"),
            };
            let mut header = egui::text::LayoutJob::default();
            let body = egui::TextStyle::Body.resolve(ui.style());
            let verb = if e.ok.is_none() { verb_now(name) } else { step_verb(name) };
            let centred = |font, color| egui::TextFormat { valign: egui::Align::Center, ..egui::TextFormat::simple(font, color) };
            header.append(verb, 0.0, centred(body.clone(), color));
            header.append(&target, 6.0, centred(body, color));
            let icon = match name {
                "bash" | "powershell" => icons::TERMINAL,
                "read" => icons::FILE_TEXT,
                "write" | "edit" => icons::PENCIL,
                "grep" | "find" => icons::SEARCH,
                "ls" => icons::FOLDER,
                _ => icons::ZAP,
            };
            let icon = if e.ok == Some(false) { icons::CIRCLE_X } else { icon };
            // Who let it run, when it had to ask: a quiet tag rather than a line of its own.
            let tip = match &e.allowed {
                Some(who) => {
                    let t = style::theme(ui);
                    let small = egui::TextStyle::Small.resolve(ui.style());
                    let tag = egui::TextFormat { background: t.wash(0.07), ..egui::TextFormat::simple(small, t.dim) };
                    header.append(&format!(" {who} "), 8.0, tag);
                    format!("{state}\nNeeded a permission: {who}.")
                }
                None => state.to_owned(),
            };
            // Its state as the header's help only, not over the open body.
            let rows = arg_rows(e.text.split_once(' ').map_or("", |(_, a)| a));
            let openable = !rows.is_empty();
            super::search::mark(ui, &mut header);
            step(ui, step_id(act.tab_id, i), (icon, e.ok == Some(false)), header, Some(&tip), openable, |ui| {
                tool_args(ui, rows);
            });
        }
        Kind::ToolResult => {
            if !e.images.is_empty() {
                screenshots(ui, &e.images);
            }
            if let Some(diff) = &e.diff {
                let (added, removed) = e.diff_counts;
                let header = RichText::new(format!("Changes  +{added} −{removed}")).weak();
                fold(ui, diff_id(act.tab_id, i), header, None, |ui| diff_view::show(ui, ("entry_diff", i), diff, 400.0));
            }
        }
        Kind::Notice => {
            let text = style::plain(&e.text);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let t = style::theme(ui);
                ui.add(style::image(icons::INFO, 12.0).tint(t.dim));
                ui.add(egui::Label::new(RichText::new(text).small().weak()).wrap());
            });
        }
        Kind::Error => {
            if error(ui, i, &e.text, act.retry_at == Some(i)) {
                act.retry = true;
            }
        }
        // Offered under the message it was taken before (Restore files…).
        Kind::Checkpoint => {}
    }
}

/// The question a Restore files… click asks, under the message.
fn confirm_restore(ui: &mut egui::Ui, id: &str, act: &mut Actions) {
    let t = style::theme(ui);
    egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui)).inner_margin(12).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.label("Put the folder's files back as they were before this message? Files created since are deleted. You can undo.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(act.can_restore, style::primary(ui, "Restore")).clicked() {
                    act.restore = Some(id.to_owned());
                    act.confirming = None;
                }
                if ui.button("Cancel").clicked() {
                    act.confirming = None;
                }
            });
        },
    );
}

/// What a provider's error says, out of its JSON: `401: {"message": "API key expired.", ...}` gives
/// ("API key expired.", Some("401")); other text stays whole.
fn error_parts(text: &str) -> (String, Option<String>) {
    let Some(start) = text.find('{') else { return (text.trim().to_owned(), None) };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text[start..]) else { return (text.trim().to_owned(), None) };
    let message = json["message"].as_str().or_else(|| json["error"]["message"].as_str()).or_else(|| json["error"].as_str());
    let code = text[..start].trim().trim_end_matches(':').trim();
    let code = code.chars().all(|c| c.is_ascii_digit()).then(|| code.to_owned()).filter(|c| !c.is_empty());
    match message {
        Some(m) => (m.trim().to_owned(), code),
        None => (text.trim().to_owned(), None),
    }
}

/// An error as a card: its icon, what it says in a sentence, the provider's code, the raw text behind Details; Retry
/// when `retry` (the last message failed). True when Retry was clicked.
fn error(ui: &mut egui::Ui, i: usize, text: &str, retry: bool) -> bool {
    let mut clicked = false;
    let t = style::theme(ui);
    let (message, code) = error_parts(text);
    ui.add_space(4.0);
    egui::Frame::new().fill(t.tint(t.red, 0.10)).corner_radius(style::radius(ui)).inner_margin(egui::Margin::symmetric(14, 10)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add(style::image(icons::CIRCLE_ALERT, 16.0).tint(t.red));
                // Retry and the code placed first, at the right: the message wraps in what is left, so a long one (or
                // a large text size) never pushes them out of the card.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if retry {
                        clicked = ui.button("Retry").tip("Sends your last message again").clicked();
                    }
                    if let Some(code) = &code {
                        ui.label(RichText::new(format!("Error {code}")).small().color(t.red));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.add(egui::Label::new(RichText::new(&message).color(t.fg)).wrap());
                    });
                });
            });
            if message != text.trim() {
                fold(ui, ui.make_persistent_id((i, "error")), RichText::new("Details").small().weak(), None, |ui| {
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
    fn a_provider_error_says_its_message() {
        let raw = r#"401: {"message":"API key expired.","code":401,"metadata":{"headers":{}}}"#;
        assert_eq!(super::error_parts(raw), ("API key expired.".into(), Some("401".into())));
        let nested = r#"{"error":{"message":"Rate limited"}}"#;
        assert_eq!(super::error_parts(nested), ("Rate limited".into(), None));
        assert_eq!(super::error_parts("The Pi process exited."), ("The Pi process exited.".into(), None));
    }
}
