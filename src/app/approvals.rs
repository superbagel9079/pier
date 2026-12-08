//! The oldest pending tool call as a card pinned above the composer, so it stays in sight however far the
//! conversation is scrolled: what Pi wants to do, its risks, Allow / Always / Deny with their keys, the time left.

use super::style::Tip;
use super::{diff_view, icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::ARM_DELAY;
use pier::workspace::Tab;
use std::time::{Duration, Instant};

pub enum Answer {
    Allow,
    AllowAlways,
    Deny,
}

/// The card's keys, with Alt: typing in the editor never answers, and AltGr (Ctrl+Alt) is not taken.
const ALLOW_KEY: (egui::Key, &str) = (egui::Key::Y, "Alt+Y");
const ALWAYS_KEY: (egui::Key, &str) = (egui::Key::A, "Alt+A");
const DENY_KEY: (egui::Key, &str) = (egui::Key::N, "Alt+N");
/// The countdown turns red in its last seconds.
const HURRY: Duration = Duration::from_secs(10);

/// The card of the tab's oldest approval, if any, under the conversation and above the composer; answers it on a
/// click or a key. Call it after the composer, so it sits just above it.
pub fn show(tab: &mut Tab, ui: &mut egui::Ui) {
    if tab.t.approvals().is_empty() {
        return;
    }
    let mut answer = None;
    egui::Panel::bottom("approval")
        .frame(style::clear(egui::Margin { left: 24, right: 24, top: 8, bottom: 0 }))
        .show_separator_line(false)
        .show(ui, |ui| answer = card(tab, ui));
    if let Some(a) = answer {
        apply(tab, a);
    }
}

/// Draws the card; returns the approval's id and the user's answer.
fn card(tab: &Tab, ui: &mut egui::Ui) -> Option<(String, Answer)> {
    let a = tab.t.approvals().front()?;
    let waiting = tab.t.approvals().len() - 1;
    let now = Instant::now();
    // Disabled for a moment after a new approval appears, so a click or key meant for the previous one cannot land here.
    let armed = tab.t.can_answer(now);
    // Taken while a card shows, armed or not, so the keys never reach another widget; Deny wins if both are pressed.
    let (allow, always, deny) = ui.input_mut(|i| {
        let alt = egui::Modifiers::ALT;
        (i.consume_key(alt, ALLOW_KEY.0), i.consume_key(alt, ALWAYS_KEY.0), i.consume_key(alt, DENY_KEY.0))
    });
    let mut answer = if !armed {
        None
    } else if deny {
        Some(Answer::Deny)
    } else if always && a.allow_as.is_some() {
        Some(Answer::AllowAlways)
    } else if allow {
        Some(Answer::Allow)
    } else {
        None
    };
    let t = style::theme(ui);
    // A long command or diff must not push the conversation out of a small window.
    let room = (ui.ctx().content_rect().height() * 0.4).clamp(120.0, 420.0);
    let pad = ((ui.available_width() - super::transcript_view::COLUMN) / 2.0).max(0.0) as i8;
    // As pier-interface's notices: a card with a yellow edge and a dot before its title.
    style::card(ui)
        .stroke(egui::Stroke::new(1.0, t.tint(t.yellow, 0.55)))
        .outer_margin(egui::Margin { left: pad, right: pad, ..Default::default() })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").small().color(t.yellow));
                ui.label(style::strong(&a.title));
                if waiting > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(format!("{waiting} more waiting"));
                    });
                }
            });
            // Risks as chips with an icon: red alone would not tell a colour-blind reader.
            if !a.risks.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(style::image(icons::CIRCLE_ALERT, 14.0).tint(t.red));
                    for why in &a.risks {
                        style::chip(ui, &format!("Risky: {why}"), t.red);
                    }
                });
            }
            if let Some(warning) = &a.outside {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(style::image(icons::CIRCLE_ALERT, 14.0).tint(t.red));
                    ui.colored_label(t.red, warning);
                });
            }
            if a.unchecked {
                ui.weak("Folder not checked for this tool");
            }
            let message_height = if a.diff.is_some() { (room * 0.3).min(150.0) } else { room };
            if !a.message.is_empty() {
                // Keyed by the approval: each one opens at its first line, not where the previous one was scrolled.
                egui::ScrollArea::vertical()
                    .id_salt(("approval_message", &a.id))
                    .max_height(message_height)
                    .show(ui, |ui| ui.monospace(&a.message));
            }
            if let Some(diff) = &a.diff {
                ui.add_space(2.0);
                let (added, removed) = a.diff_counts;
                ui.weak(format!("Planned changes (+{added} −{removed}), against the file as it was when asked"));
                if a.same_file_pending {
                    ui.colored_label(ui.visuals().warn_fg_color, "Another pending change targets this file; this preview does not include it.");
                }
                diff_view::show(ui, ("approval_diff", &a.id), diff, (room - message_height).max(100.0));
            }
            ui.add_space(2.0);
            // Wrapped: in a narrow window the three buttons and the countdown are wider than the column, and a plain
            // row would push the card past the composer's edge.
            ui.horizontal_wrapped(|ui| {
                if !armed {
                    ui.ctx().request_repaint_after(ARM_DELAY);
                }
                let key = |k: &str| RichText::new(k).small().weak();
                let allow = style::primary(ui, "Allow").right_text(key(ALLOW_KEY.1));
                if ui.add_enabled(armed, allow).tip(format!("Run it this once ({})", ALLOW_KEY.1)).clicked() {
                    answer = Some(Answer::Allow);
                }
                if let Some(entry) = &a.allow_as {
                    let hint = format!(
                        "Adds \"{entry}\" to the allowlist: a single command starting with it, inside the folder, will run without asking ({}).\nEdit the list from the mode menu.",
                        ALWAYS_KEY.1
                    );
                    let always = egui::Button::new(format!("Always allow \"{entry}\"")).right_text(key(ALWAYS_KEY.1));
                    if ui.add_enabled(armed, always).tip(hint).clicked() {
                        answer = Some(Answer::AllowAlways);
                    }
                }
                let deny = egui::Button::new("Deny").right_text(key(DENY_KEY.1));
                if ui.add_enabled(armed, deny).tip(format!("Pi is told it was refused ({})", DENY_KEY.1)).clicked() {
                    answer = Some(Answer::Deny);
                }
                if let Some(d) = a.deadline {
                    let left = d.saturating_duration_since(now);
                    let color = if left <= HURRY { t.red } else { t.dim };
                    let text = RichText::new(format!("auto-deny in {} s", left.as_secs())).color(color);
                    ui.add(egui::Label::new(text).extend());
                }
            });
            if let Some(d) = a.deadline {
                countdown(ui, a.front_since, d, now);
            }
        });
    answer.map(|answer| (a.id.clone(), answer))
}

/// The time left before the automatic Deny, as a thin bar that shrinks to nothing (red in its last seconds).
fn countdown(ui: &mut egui::Ui, since: Instant, deadline: Instant, now: Instant) {
    let t = style::theme(ui);
    let total = deadline.saturating_duration_since(since).as_secs_f32().max(0.001);
    let left = deadline.saturating_duration_since(now);
    let share = (left.as_secs_f32() / total).clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 1, t.tint(t.fg, 0.08));
    let mut done = rect;
    done.set_width(rect.width() * share);
    let color = if left <= HURRY { t.red } else { t.tint(t.yellow, 0.7) };
    ui.painter().rect_filled(done, 1, color);
}

pub fn apply(tab: &mut Tab, (id, answer): (String, Answer)) {
    match answer {
        Answer::Allow => tab.approve(&id, true),
        Answer::AllowAlways => tab.approve_always(&id),
        Answer::Deny => tab.approve(&id, false),
    }
}
