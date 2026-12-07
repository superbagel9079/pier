//! Central panel: the conversation. Your messages on the right; under each, Pi's steps folded into one summary line
//! (open while it works), then its answer. Only the entries on screen are laid out, so a long session costs no more
//! than a short one. No icons: state reads from color and weight, sections open on a click of their text.

use super::diff_view;
use eframe::egui::{self, RichText};
use pier::session::transcript::{Entry, Kind, Run, is_step, runs, step_verb, tool_summary};
use pier::workspace::Tab;
use std::time::Instant;

/// Width of the reading column, shared with the message card.
pub const COLUMN: f32 = 860.0;

/// Height of each entry as last drawn at `width`; entries not drawn yet are estimated.
#[derive(Clone, Default)]
struct Heights {
    width: f32,
    rows: Vec<f32>,
}

/// A first guess from the text length, corrected once the entry is drawn.
fn estimate(e: &Entry, row: f32, chars_per_line: usize) -> f32 {
    let lines: usize = e.text.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum::<usize>().max(1);
    match e.kind {
        Kind::Thinking | Kind::Tool | Kind::ToolResult | Kind::Checkpoint => row,
        Kind::User => row * lines as f32 + 28.0,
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
    let mut places = vec![Place::Shown; entries.len()];
    for (r, run) in runs.iter().enumerate() {
        // The run Pi works on stays open; a finished one folds unless it was opened.
        let working = live && r == runs.len() - 1;
        let open = working || ui.data(|d| d.get_temp::<bool>(run_id(tab_id, run.user))).unwrap_or(!fold);
        for (i, e) in entries.iter().enumerate().take(run.end).skip(run.user + 1) {
            places[i] = if Some(i) == run.first_step && !working {
                Place::Summary { run: r, open }
            } else if (is_step(e.kind) && !open) || (e.kind == Kind::ToolResult && e.diff.is_none()) {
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

pub fn show(tab: &mut Tab, ui: &mut egui::Ui, fold: bool) {
    egui::CentralPanel::default().show(ui, |ui| {
        // The checkpoint whose Restore was clicked, waiting for the user to confirm.
        let confirm_id = confirm_id(tab.id);
        let checkpoints = tab.checkpoints_by_message();
        let mut answer = None;
        let mut act = Actions {
            can_restore: tab.can_restore(),
            can_edit: !tab.busy(),
            checkpoints: &checkpoints,
            confirming: ui.data(|d| d.get_temp(confirm_id)),
            restore: None,
            edit: None,
        };

        let heights_id = ui.make_persistent_id(("transcript_heights", tab.id));
        let mut heights: Heights = ui.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Heights>(heights_id)));
        let width = ui.available_width();
        if (heights.width - width).abs() > 0.5 {
            heights = Heights { width, rows: Vec::new() }; // wrapping changed: every height is stale
        }
        let entries = tab.t.entries();
        heights.rows.truncate(entries.len()); // a fork starts the transcript over
        let row = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
        let chars_per_line = ((width / (row * 0.5)) as usize).max(20);
        let known = heights.rows.len();
        heights.rows.extend(entries[known..].iter().map(|e| estimate(e, row, chars_per_line)));

        let live = tab.t.state().is_running();
        let runs = runs(entries);
        let places = places(ui, tab.id, entries, &runs, live, fold);
        for (h, p) in heights.rows.iter_mut().zip(&places) {
            if *p == Place::Hidden {
                *h = 0.0;
            }
        }

        // Per tab: its own scroll position and unfolded sections.
        egui::ScrollArea::vertical().id_salt(("transcript", tab.id)).stick_to_bottom(true).auto_shrink(false).show_viewport(
            ui,
            |ui, viewport| {
                // A reading column in the middle, not a line across a wide window.
                let pad = ((ui.available_width() - COLUMN) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().min(COLUMN));
                        let mut y = 0.0;
                        let mut i = 0;
                        while i < entries.len() && y + heights.rows[i] < viewport.min.y {
                            y += heights.rows[i];
                            i += 1;
                        }
                        ui.add_space(y);
                        while i < entries.len() && y < viewport.max.y {
                            if places[i] != Place::Hidden {
                                let top = ui.cursor().top();
                                ui.push_id((tab.id, i), |ui| {
                                    if let Place::Summary { run, open } = places[i] {
                                        summary_line(ui, tab.id, &runs[run], open);
                                    }
                                    if !matches!(places[i], Place::Summary { open: false, .. }) {
                                        entry(ui, i, &entries[i], &mut act);
                                    }
                                });
                                heights.rows[i] = ui.cursor().top() - top;
                            }
                            y += heights.rows[i];
                            i += 1;
                        }
                        ui.add_space(heights.rows[i..].iter().sum());
                        if live {
                            working(ui, tab.t.run_started());
                        }
                        answer = super::approvals::card(tab, ui);
                    });
                });
            },
        );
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
        // The message text and which occurrence of it: what Pi's list is matched by.
        let edit = act.edit.map(|(i, with_files)| {
            let text = entries[i].text.trim().to_owned();
            let nth = entries[..i].iter().filter(|e| e.kind == Kind::User && e.text.trim() == text).count();
            (text, nth, with_files)
        });
        drop(checkpoints);
        if let Some(id) = restore {
            tab.restore(&id);
        }
        if let Some(a) = answer {
            super::approvals::apply(tab, a);
        }
        if let Some((text, nth, with_files)) = edit {
            tab.edit_message(&text, nth, with_files);
        }
    });
}

/// "Working · 0:42" under a live run; repaints once a second for the clock.
fn working(ui: &mut egui::Ui, since: Option<Instant>) {
    let secs = since.map_or(0, |t| t.elapsed().as_secs());
    ui.add_space(4.0);
    ui.label(RichText::new(format!("Working · {}:{:02}", secs / 60, secs % 60)).weak());
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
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
    let clicked = ui
        .add(egui::Label::new(job).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if open { "Hide the steps" } else { "Show the steps" })
        .clicked();
    if clicked {
        ui.data_mut(|d| d.insert_temp(run_id(tab_id, run.user), !open));
    }
}

/// A section that opens and closes when its header text is clicked; the open state lives in egui's memory.
fn fold(ui: &mut egui::Ui, id: egui::Id, header: impl Into<egui::WidgetText>, body: impl FnOnce(&mut egui::Ui)) {
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let clicked =
        ui.add(egui::Label::new(header).truncate().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    if clicked {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.vertical(body);
        });
    }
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
}

fn entry(ui: &mut egui::Ui, i: usize, e: &Entry, act: &mut Actions) {
    let can_restore = act.can_restore;
    let v = ui.visuals().clone();
    match e.kind {
        Kind::User => {
            ui.add_space(14.0);
            // Your words on the right, in a tinted bubble no wider than most of the column.
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                let max = ui.available_width() * 0.78;
                let t = super::style::Theme::of(v.dark_mode);
                let radius = v.widgets.noninteractive.corner_radius.nw.saturating_add(2);
                let bubble = egui::Frame::new().fill(t.bubble).corner_radius(radius).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_max_width(max);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| ui.label(&e.text));
                });
                // Under the bubble, shown while the pointer is over it; the row's space is always kept, so nothing
                // moves when it appears.
                let shown = act.can_edit && ui.rect_contains_pointer(bubble.response.rect.expand2(egui::vec2(0.0, 22.0)));
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let link = |text: &str| egui::Button::new(RichText::new(text).small().weak()).frame(false);
                        let hint = "A new conversation goes on from just before this message, with its text back in the editor. This one stays in History.";
                        if ui.add_visible(shown, link("Edit")).on_hover_text(hint).clicked() {
                            act.edit = Some((i, false));
                        }
                        let restorable = act.can_restore && act.checkpoints.contains_key(e.text.trim());
                        if restorable
                            && ui.add_visible(shown, link("Edit with files as they were")).on_hover_text(hint).clicked()
                        {
                            act.edit = Some((i, true));
                        }
                    });
                });
            });
        }
        Kind::Assistant => {
            ui.add_space(2.0);
            super::markdown::show(ui, &e.text);
        }
        Kind::Thinking => {
            fold(ui, ui.make_persistent_id((i, "thinking")), RichText::new("Thinking").weak(), |ui| {
                ui.label(RichText::new(&e.text).weak());
            });
        }
        Kind::Tool => {
            let (name, target) = tool_summary(&e.text);
            // Running: normal text; done: grey; failed or denied: red.
            let (color, state) = match e.ok {
                None => (v.text_color(), "running"),
                Some(true) => (v.weak_text_color(), "done"),
                Some(false) => (v.error_fg_color, "failed or denied"),
            };
            let mut header = egui::text::LayoutJob::default();
            let body = egui::TextStyle::Body.resolve(ui.style());
            let mono = egui::TextStyle::Monospace.resolve(ui.style());
            header.append(step_verb(name), 0.0, egui::TextFormat::simple(body, color));
            header.append(&target, 6.0, egui::TextFormat::simple(mono, color));
            ui.scope(|ui| {
                fold(ui, ui.make_persistent_id((i, "tool")), header, |ui| {
                    let args = e.text.split_once(' ').map_or("", |(_, a)| a);
                    ui.label(RichText::new(args).monospace().weak());
                });
            })
            .response
            .on_hover_text(state);
        }
        Kind::ToolResult => {
            if let Some(diff) = &e.diff {
                let (added, removed) = e.diff_counts;
                let header = RichText::new(format!("Changes  +{added} −{removed}")).weak();
                fold(ui, ui.make_persistent_id((i, "diff")), header, |ui| diff_view::show(ui, ("entry_diff", i), diff, 400.0));
            }
        }
        Kind::Notice => {
            ui.label(RichText::new(&e.text).small().weak());
        }
        Kind::Error => {
            ui.colored_label(v.error_fg_color, &e.text);
        }
        Kind::Checkpoint => {
            let Some(id) = &e.checkpoint else { return };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&e.text).small().weak());
                let button = ui.add_enabled(can_restore, egui::Button::new(RichText::new("Restore files…").small()).frame(false));
                if button.on_disabled_hover_text("Available once the run has ended").clicked() {
                    act.confirming = Some(id.clone());
                }
            });
            if act.confirming.as_ref() == Some(id) {
                ui.horizontal(|ui| {
                    ui.label("Put the folder's files back as they were here? Files created since are deleted. You can undo.");
                    if ui.add_enabled(can_restore, egui::Button::new("Restore")).clicked() {
                        act.restore = Some(id.clone());
                        act.confirming = None;
                    }
                    if ui.button("Cancel").clicked() {
                        act.confirming = None;
                    }
                });
            }
        }
    }
}
