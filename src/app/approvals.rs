//! The oldest pending tool call as a card at the end of the conversation: Allow / Deny, countdown.

use super::diff_view;
use eframe::egui;
use pier::session::transcript::ARM_DELAY;
use pier::workspace::Tab;
use std::time::Instant;

pub enum Answer {
    Allow,
    AllowAlways,
    Deny,
}

/// Draws the card; returns the approval's id and the user's answer.
pub fn card(tab: &Tab, ui: &mut egui::Ui) -> Option<(String, Answer)> {
    let a = tab.t.approvals().front()?;
    let waiting = tab.t.approvals().len() - 1;
    // Disabled for a moment after a new approval appears, so a click meant for the previous one cannot land here.
    let armed = tab.t.can_answer(Instant::now());
    let mut answer = None;
    let t = super::style::theme(ui);
    ui.add_space(10.0);
    // As pier-interface's notices: a card with a yellow edge and a dot before its title.
    super::style::card(ui).stroke(egui::Stroke::new(1.0, t.tint(t.yellow, 0.55))).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("●").small().color(t.yellow));
            ui.label(super::style::strong(&a.title));
        });
        for why in &a.risks {
            ui.colored_label(ui.visuals().error_fg_color, format!("Risky: {why}"));
        }
        if let Some(warning) = &a.outside {
            ui.colored_label(ui.visuals().error_fg_color, warning);
        }
        if a.unchecked {
            ui.weak("Folder not checked for this tool");
        }
        if !a.message.is_empty() {
            // Keyed by the approval: each one opens at its first line, not where the previous one was scrolled.
            egui::ScrollArea::vertical().id_salt(("approval_message", &a.id)).max_height(150.0).show(ui, |ui| ui.monospace(&a.message));
        }
        if let Some(diff) = &a.diff {
            ui.add_space(2.0);
            let (added, removed) = a.diff_counts;
            ui.weak(format!("Planned changes (+{added} −{removed}), against the file as it was when asked"));
            if a.same_file_pending {
                ui.colored_label(ui.visuals().warn_fg_color, "Another pending change targets this file; this preview does not include it.");
            }
            diff_view::show(ui, ("approval_diff", &a.id), diff, 300.0);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if !armed {
                ui.ctx().request_repaint_after(ARM_DELAY);
            }
            if ui.add_enabled(armed, super::style::primary(ui, "Allow")).clicked() {
                answer = Some(Answer::Allow);
            }
            if let Some(entry) = &a.allow_as {
                let hint = format!(
                    "Adds \"{entry}\" to the allowlist: a single command starting with it, inside the folder, will run without asking.\nEdit the list from the mode menu."
                );
                if ui.add_enabled(armed, egui::Button::new(format!("Allow + always allow \"{entry}\""))).on_hover_text(hint).clicked() {
                    answer = Some(Answer::AllowAlways);
                }
            }
            if ui.add_enabled(armed, egui::Button::new("Deny")).clicked() {
                answer = Some(Answer::Deny);
            }
            if let Some(d) = a.deadline {
                ui.weak(format!("auto-deny in {} s", d.saturating_duration_since(Instant::now()).as_secs()));
            }
            if waiting > 0 {
                ui.weak(format!("· {waiting} more waiting"));
            }
        });
    });
    answer.map(|answer| (a.id.clone(), answer))
}

pub fn apply(tab: &mut Tab, (id, answer): (String, Answer)) {
    match answer {
        Answer::Allow => tab.approve(&id, true),
        Answer::AllowAlways => tab.approve_always(&id),
        Answer::Deny => tab.approve(&id, false),
    }
}
