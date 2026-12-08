//! Central panel: the conversation. Your messages on the right; under each, Pi's steps folded into one summary line
//! (open while it works), then its answer. Only the entries on screen are laid out, so a long session costs no more
//! than a short one. Sections open on a click of their line, a chevron before it, as in pier-interface.

use super::style::Tip;
use super::{diff_view, icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Entry, Kind, Run, is_step, runs, step_verb, tool_summary};
use pier::workspace::Tab;
use std::time::Instant;

/// Width of the reading column, shared with the message card.
pub const COLUMN: f32 = 860.0;
/// Space above the conversation's first line.
const TOP: f32 = 16.0;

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
        Kind::Thinking | Kind::Tool | Kind::ToolResult => row,
        // Shown under its message, not as a line of its own.
        Kind::Checkpoint => 0.0,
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
    // A restore point is offered under the message it was taken before.
    let mut places: Vec<Place> = entries.iter().map(|e| if e.kind == Kind::Checkpoint { Place::Hidden } else { Place::Shown }).collect();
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
    egui::CentralPanel::default().frame(style::clear(egui::Margin::symmetric(24, 0))).show(ui, |ui| {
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
                            working(ui, tab.t.run_started(), current_step(entries));
                        }
                        // The pending approval is pinned above the composer (approvals.rs), not drawn here.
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
        if let Some((text, nth, with_files)) = edit {
            tab.edit_message(&text, nth, with_files);
        }
    });
}

/// "Working · 0:42 · Reading src/main.rs" under a live run: the time it has taken, and the step under way if any;
/// repaints once a second for the clock.
fn working(ui: &mut egui::Ui, since: Option<Instant>, step: Option<String>) {
    let secs = since.map_or(0, |t| t.elapsed().as_secs());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        style::spinning(ui, 14.0, style::theme(ui).dim);
        let mut text = format!("Working · {}:{:02}", secs / 60, secs % 60);
        if let Some(step) = step {
            text = format!("{text} · {step}");
        }
        ui.add(egui::Label::new(RichText::new(text).weak()).truncate());
    });
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

/// The step Pi is on: its last tool call still running ("Reading src/main.rs").
pub(super) fn current_step(entries: &[Entry]) -> Option<String> {
    let e = entries.iter().rev().find(|e| e.kind == Kind::Tool)?;
    if e.ok.is_some() {
        return None;
    }
    let (name, target) = tool_summary(&e.text);
    // Under way, so not step_verb's past.
    let verb = match name {
        "read" => "Reading",
        "write" => "Writing",
        "edit" => "Editing",
        "bash" | "powershell" => "Running",
        "grep" => "Searching",
        "find" => "Looking for",
        "ls" => "Listing",
        other => other,
    };
    Some(format!("{verb} {target}").trim().to_owned())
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
    let clicked = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let chevron = if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
            let icon = ui.add(style::image(chevron, 14.0).tint(style::theme(ui).dim).sense(egui::Sense::click()));
            let text = ui.add(egui::Label::new(job).sense(egui::Sense::click()));
            icon.clicked() || text.clicked()
        })
        .inner;
    if clicked {
        ui.data_mut(|d| d.insert_temp(run_id(tab_id, run.user), !open));
    }
}

/// A section that opens and closes when its header text is clicked; the open state lives in egui's memory.
fn fold(ui: &mut egui::Ui, id: egui::Id, header: impl Into<egui::WidgetText>, body: impl FnOnce(&mut egui::Ui)) {
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let clicked = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let chevron = if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT };
            let icon = ui.add(style::image(chevron, 12.0).tint(style::theme(ui).dim).sense(egui::Sense::click()));
            let text =
                ui.add(egui::Label::new(header).truncate().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
            icon.clicked() || text.clicked()
        })
        .inner;
    if clicked {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    if open {
        // The open section's body, behind a thin line under its chevron.
        let top = ui.cursor().top();
        let r = ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.vertical(body);
        });
        let t = style::theme(ui);
        let x = r.response.rect.left() + 6.0;
        ui.painter().vline(x, top..=r.response.rect.bottom(), egui::Stroke::new(1.0, t.line));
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
                let body = egui::TextStyle::Body.resolve(ui.style());
                let width = ui.painter().layout(e.text.clone(), body, t.fg, max).size().x.ceil();
                let bubble = egui::Frame::new().fill(t.bubble).corner_radius(style::radius(ui)).inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(width);
                        ui.add(egui::Label::new(&e.text).wrap());
                    });
                });
                // To the bubble's left, level with its first line, while the pointer is over the message's row.
                let rect = bubble.response.rect;
                let mut actions = vec![(icons::GIT_BRANCH, "Fork from here", None)];
                if let Some(id) = &checkpoint
                    && act.can_restore
                {
                    actions.push((icons::HISTORY, "Fork with files as they were", None));
                    actions.push((icons::UNDO_2, "Restore files…", Some(id.clone())));
                }
                let row = egui::Rect::from_min_max(egui::pos2(rect.left() - 30.0 * actions.len() as f32 - 8.0, rect.top()), rect.max);
                if act.can_edit && ui.rect_contains_pointer(row) {
                    let fork = "A new conversation goes on from just before this message, with its text back in the editor. This one stays in History.";
                    for (k, (icon, name, restore)) in actions.into_iter().enumerate() {
                        let spot = egui::Rect::from_center_size(egui::pos2(rect.left() - 20.0 - 30.0 * k as f32, rect.top() + 20.0), egui::vec2(28.0, 28.0));
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(spot));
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
            .tip(state);
        }
        Kind::ToolResult => {
            if let Some(diff) = &e.diff {
                let (added, removed) = e.diff_counts;
                let header = RichText::new(format!("Changes  +{added} −{removed}")).weak();
                fold(ui, ui.make_persistent_id((i, "diff")), header, |ui| diff_view::show(ui, ("entry_diff", i), diff, 400.0));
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
        Kind::Error => error(ui, i, &e.text),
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

/// An error as a card: its icon, what it says in a sentence, the provider's code, the raw text behind Details.
fn error(ui: &mut egui::Ui, i: usize, text: &str) {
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
                ui.add(egui::Label::new(RichText::new(&message).color(t.fg)).wrap());
                if let Some(code) = &code {
                    ui.label(RichText::new(format!("Error {code}")).small().color(t.red));
                }
            });
            if message != text.trim() {
                fold(ui, ui.make_persistent_id((i, "error")), RichText::new("Details").small().weak(), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).small().monospace().weak()).wrap());
                });
            }
        },
    );
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_provider_error_says_its_message() {
        let raw = r#"401: {"message":"API key expired.","code":401,"metadata":{"headers":{}}}"#;
        assert_eq!(super::error_parts(raw), ("API key expired.".into(), Some("401".into())));
        let nested = r#"{"error":{"message":"Rate limited"}}"#;
        assert_eq!(super::error_parts(nested), ("Rate limited".into(), None));
        assert_eq!(super::error_parts("The Pi process exited."), ("The Pi process exited.".into(), None));
    }
}
