//! The project's check, under the conversation: while it runs, and what it came to. And what Pier told Pi of one that
//! failed, in place of a message of the user's.

use super::style::Tip;
use super::{icons, info, style};
use eframe::egui::{self, RichText};
use pier::workspace::Tab;
use pier::workspace::check::FIXES;

/// What the user clicked.
pub enum Pick {
    Stop,
    Mend,
    Again,
}

/// The line under the last answer, once Pi is done. Nothing without a check.
pub fn under(ui: &mut egui::Ui, tab: &Tab) -> Option<Pick> {
    let waits = tab.check.waits() && tab.folder_busy_elsewhere;
    if tab.busy() || !(waits || tab.check.running().is_some() || tab.check.last.is_some()) {
        return None;
    }
    let t = style::theme(ui);
    let mut pick = None;
    let mut quiet = |ui: &mut egui::Ui, name: &str, tip: &str, what: Pick| {
        if ui.add(style::button(ui, name)).tip(tip).clicked() {
            pick = Some(what);
        }
    };
    let line = |ui: &mut egui::Ui, text: String| ui.add(egui::Label::new(RichText::new(text).small().color(t.dim)).truncate());
    ui.add_space(10.0);
    if let Some(command) = tab.check.running() {
        info::head(
            ui,
            |ui| {
                let (spot, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                style::spinner(ui, spot, 14.0, t.dim);
                line(ui, format!("Pier checks the project: {command}"));
            },
            |ui| quiet(ui, "Stop", "Stops this check", Pick::Stop),
        );
    } else if waits {
        line(ui, "The check waits: another conversation works in this folder.".into());
    } else if let Some(report) = &tab.check.last {
        let time = match report.took.as_secs() {
            0 => String::new(),
            s => format!(" · {}", super::transcript_view::seconds(s)),
        };
        match &report.passed {
            Ok(true) => {
                ui.horizontal(|ui| {
                    ui.add(style::image(icons::CHECK, 14.0).tint(t.green));
                    line(ui, format!("Checked: {} passed{time}", report.command));
                });
            }
            failed => {
                let what = match failed {
                    Err(why) => format!("Not checked: {why}."),
                    Ok(_) => format!("Check failed: {}{time}", report.command),
                };
                info::head(
                    ui,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add(style::image(icons::CIRCLE_ALERT, 14.0).tint(if failed.is_err() { t.dim } else { t.red }));
                        line(ui, what);
                    },
                    |ui| {
                        if failed.is_ok() {
                            let tip = format!(
                                "Pi gets what the check printed. Pier already asks by itself, {FIXES} times at most for a message."
                            );
                            quiet(ui, "Ask Pi to fix it", &tip, Pick::Mend);
                        }
                        quiet(ui, "Check again", "Runs the same command now", Pick::Again);
                    },
                );
                if !report.said.is_empty() {
                    super::transcript_view::block(ui, pier::text::tail(&report.said, 8, 900));
                }
            }
        }
    }
    pick
}

/// What Pier told Pi: one line, which opens on what the check had printed.
pub fn told(ui: &mut egui::Ui, id: egui::Id, command: &str, said: &str) {
    ui.add_space(14.0);
    let title = RichText::new(format!("Check failed: {command}. Pier asked Pi to fix it.")).color(style::theme(ui).dim);
    super::transcript_view::fold(ui, id, title, |ui| super::transcript_view::block(ui, said.to_owned()));
}
