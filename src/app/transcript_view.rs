//! Central panel: the streamed transcript. Only the entries on screen are laid out, so a long session costs no more
//! memory or time per frame than a short one. No icons: kinds read from color and weight, sections open on a click.

use super::diff_view;
use eframe::egui::{self, RichText};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use pier::session::transcript::{Entry, Kind, tool_summary};
use pier::workspace::Tab;

/// Height of each entry as last drawn at `width`; entries not drawn yet are estimated.
#[derive(Clone, Default)]
struct Heights {
    width: f32,
    rows: Vec<f32>,
}

/// A result line says nothing its call line does not (the call turns grey or red): only an edit's patch is shown.
fn hidden(e: &Entry) -> bool {
    e.kind == Kind::ToolResult && e.diff.is_none()
}

/// A first guess from the text length, corrected once the entry is drawn.
fn estimate(e: &Entry, row: f32, chars_per_line: usize) -> f32 {
    let lines: usize = e.text.lines().map(|l| l.chars().count().div_ceil(chars_per_line).max(1)).sum::<usize>().max(1);
    match e.kind {
        _ if hidden(e) => 0.0,
        Kind::Thinking | Kind::Tool | Kind::ToolResult | Kind::Checkpoint => row,
        Kind::User => row * lines as f32 + 22.0,
        _ => row * lines as f32,
    }
}

pub fn show(tab: &mut Tab, ui: &mut egui::Ui, markdown: &mut CommonMarkCache) {
    egui::CentralPanel::default().show(ui, |ui| {
        // The checkpoint whose Restore was clicked, waiting for the user to confirm.
        let confirm_id = ui.make_persistent_id(("restore_confirm", tab.id));
        let mut confirming: Option<String> = ui.data(|d| d.get_temp(confirm_id));
        let mut restore = None;
        let can_restore = tab.can_restore();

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

        // Per tab: its own scroll position and unfolded sections.
        egui::ScrollArea::vertical().id_salt(("transcript", tab.id)).stick_to_bottom(true).auto_shrink(false).show_viewport(
            ui,
            |ui, viewport| {
                let mut y = 0.0;
                let mut i = 0;
                while i < entries.len() && y + heights.rows[i] < viewport.min.y {
                    y += heights.rows[i];
                    i += 1;
                }
                ui.add_space(y);
                while i < entries.len() && y < viewport.max.y {
                    if !hidden(&entries[i]) {
                        let top = ui.cursor().top();
                        entry(ui, (tab.id, i), &entries[i], markdown, can_restore, &mut confirming, &mut restore);
                        heights.rows[i] = ui.cursor().top() - top;
                    }
                    y += heights.rows[i];
                    i += 1;
                }
                ui.add_space(heights.rows[i..].iter().sum());
            },
        );
        ui.data_mut(|d| {
            d.insert_temp(heights_id, heights);
            match &confirming {
                Some(c) => {
                    d.insert_temp(confirm_id, c.clone());
                }
                None => d.remove::<String>(confirm_id),
            }
        });
        if let Some(id) = restore {
            tab.restore(&id);
        }
    });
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

fn entry(
    ui: &mut egui::Ui,
    key: (u64, usize),
    e: &Entry,
    markdown: &mut CommonMarkCache,
    can_restore: bool,
    confirming: &mut Option<String>,
    restore: &mut Option<String>,
) {
    // Many entries share a title ("Thinking"); the tab and index keep their ids apart.
    ui.push_id(key, |ui| {
        let v = ui.visuals().clone();
        match e.kind {
            Kind::User => {
                ui.add_space(6.0);
                egui::Frame::new().fill(v.faint_bg_color).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(&e.text);
                });
                ui.add_space(2.0);
            }
            Kind::Assistant => {
                CommonMarkViewer::new().show(ui, markdown, &e.text);
            }
            Kind::Thinking => {
                let first = e.text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
                let header = RichText::new(format!("Thinking  {}", first.trim())).weak().italics();
                fold(ui, ui.make_persistent_id((key, "thinking")), header, |ui| {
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
                let header = RichText::new(format!("{name}  {target}")).monospace().color(color);
                ui.scope(|ui| {
                    fold(ui, ui.make_persistent_id((key, "tool")), header, |ui| {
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
                    fold(ui, ui.make_persistent_id((key, "diff")), header, |ui| diff_view::show(ui, ("entry_diff", key.1), diff, 400.0));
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
                        *confirming = Some(id.clone());
                    }
                });
                if confirming.as_ref() == Some(id) {
                    ui.horizontal(|ui| {
                        ui.label("Put the folder's files back as they were here? Files created since are deleted. You can undo.");
                        if ui.add_enabled(can_restore, egui::Button::new("Restore")).clicked() {
                            *restore = Some(id.clone());
                            *confirming = None;
                        }
                        if ui.button("Cancel").clicked() {
                            *confirming = None;
                        }
                    });
                }
            }
        }
    });
}
