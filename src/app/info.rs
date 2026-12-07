//! Right column: what waits for the user across tabs, then the active conversation's files, restore points and context.

use super::{open_in_editor, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Kind, tool_summary};
use pier::workspace::{Tab, Workspace};

/// Below this window width the column is not shown; the top bar keeps the context gauge.
pub const MIN_WINDOW: f32 = 1100.0;

pub fn show(ws: &mut Workspace, ui: &mut egui::Ui) {
    let side = style::Theme::of(ui.visuals().dark_mode).side;
    let frame = egui::Frame::new().fill(side).inner_margin(egui::Margin::symmetric(12, 10));
    egui::Panel::right("info").resizable(false).exact_size(260.0).frame(frame).show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            waiting(ws, ui);
            if let Some(tab) = ws.active_tab() {
                files(tab, ui);
                restore_points(tab, ui);
                context(tab, ui);
            }
        });
    });
}

/// A section title; sections after the first sit under a hairline.
fn heading(ui: &mut egui::Ui, text: &str) {
    if text != "Waiting for you" {
        ui.add_space(8.0);
        ui.separator();
    }
    ui.add_space(6.0);
    ui.label(RichText::new(text).family(style::bold()));
    ui.add_space(2.0);
}

/// Every tab with a pending approval; a click goes to it.
fn waiting(ws: &mut Workspace, ui: &mut egui::Ui) {
    heading(ui, "Waiting for you");
    let mut go = None;
    for (i, tab) in ws.tabs.iter().enumerate() {
        let Some(a) = tab.t.approvals().front() else { continue };
        let text = RichText::new(format!("{}\n{}", tab.title(), a.title)).color(ui.visuals().warn_fg_color);
        let row = ui
            .add(egui::Button::new(text).frame_when_inactive(false).wrap().right_text("").min_size(egui::vec2(ui.available_width(), 0.0)));
        if row.clicked() {
            go = Some(i);
        }
    }
    match go {
        Some(i) => ws.active = i,
        None if !ws.any_approval_pending() => {
            ui.weak("Nothing.");
        }
        None => {}
    }
}

/// Files this conversation wrote or edited, with how many times; a click opens one.
fn files(tab: &mut Tab, ui: &mut egui::Ui) {
    let mut touched: Vec<(String, usize)> = Vec::new();
    for e in tab.t.entries().iter().filter(|e| e.kind == Kind::Tool && e.ok == Some(true)) {
        let (name, target) = tool_summary(&e.text);
        if !matches!(name, "edit" | "write") || target.is_empty() {
            continue;
        }
        match touched.iter_mut().find(|(p, _)| *p == target) {
            Some((_, n)) => *n += 1,
            None => touched.push((target, 1)),
        }
    }
    heading(ui, "Files touched");
    if touched.is_empty() {
        ui.weak("None yet.");
    }
    for (path, n) in touched {
        let text = if n > 1 { format!("{path}  ×{n}") } else { path.clone() };
        let row = ui.add(egui::Button::new(RichText::new(text).monospace()).frame_when_inactive(false).truncate());
        if row.on_hover_text(format!("Open {path}")).clicked()
            && let Err(e) = open_in_editor(&tab.folder.join(&path))
        {
            tab.t.error(format!("Cannot open {path}: {e}"));
        }
    }
}

/// Checkpoints taken before each message: restore puts the folder's files back (after a confirmation).
fn restore_points(tab: &mut Tab, ui: &mut egui::Ui) {
    let points: Vec<(String, String)> =
        tab.t.entries().iter().filter_map(|e| Some((e.checkpoint.clone()?, e.before.clone().unwrap_or_else(|| e.text.clone())))).collect();
    if points.is_empty() {
        return;
    }
    heading(ui, "Restore points");
    let confirm_id = super::transcript_view::confirm_id(tab.id);
    let mut confirming: Option<String> = ui.data(|d| d.get_temp(confirm_id));
    let can_restore = tab.can_restore();
    let mut restore = None;
    for (id, before) in points.iter().rev() {
        let first = before.lines().next().unwrap_or_default();
        let row = ui.add_enabled(can_restore, egui::Button::new(format!("Before \"{first}\"")).frame_when_inactive(false).truncate());
        if row.on_hover_text(before).on_disabled_hover_text("Available once the run has ended").clicked() {
            confirming = Some(id.clone());
        }
        if confirming.as_ref() == Some(id) {
            ui.weak("Put the files back as they were? Files created since are deleted. You can undo.");
            ui.horizontal(|ui| {
                if ui.add_enabled(can_restore, egui::Button::new("Restore")).clicked() {
                    restore = Some(id.clone());
                    confirming = None;
                }
                if ui.button("Cancel").clicked() {
                    confirming = None;
                }
            });
        }
    }
    ui.data_mut(|d| match &confirming {
        Some(c) => {
            d.insert_temp(confirm_id, c.clone());
        }
        None => d.remove::<String>(confirm_id),
    });
    if let Some(id) = restore {
        tab.restore(&id);
    }
}

/// How full the model's window is, and what the session cost.
fn context(tab: &Tab, ui: &mut egui::Ui) {
    let Some(stats) = tab.t.stats() else { return };
    heading(ui, "Context");
    if let Some(c) = &stats.context_usage {
        let p = c.percent.unwrap_or(0.0);
        let color = super::status_bar::context_color(c.percent, ui.visuals());
        let tokens = c.tokens.map_or_else(|| "?".to_owned(), |t| t.to_string());
        ui.add(egui::ProgressBar::new((p / 100.0) as f32).desired_height(6.0).fill(color));
        ui.label(RichText::new(format!("{p:.0}%  ·  {tokens} of {} tokens", c.context_window)).small());
    }
    let cost = if stats.cost >= 0.01 { format!("${:.2}", stats.cost) } else { format!("${:.4}", stats.cost) };
    ui.label(RichText::new(format!("{cost} this session")).small().weak());
}
