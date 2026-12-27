//! Messages waiting for Pi to read them, just above the editor they were written in; the pencil takes them back to
//! change, reorder or drop.

use super::style::{self, Tip};
use super::{icons, menu};
use eframe::egui::{self, RichText};
use pier::workspace::Tab;

/// When Pi reads a waiting message, by whether it is one for after.
const WHEN: [(bool, &str); 2] = [(false, "next step"), (true, "when done")];
const WHEN_HELP: [&str; 2] = ["After the tool calls going now", "Once it is done with everything else"];

pub fn show(tab: &mut Tab, ui: &mut egui::Ui) {
    let (room, open) = (egui::Id::NULL.with(("queue room", tab.id)), tab.t.queue_draft().is_some() || !tab.t.queued().is_empty());
    if super::motion::unfolded(ui.ctx(), room, open) == 0.0 && !open {
        return;
    }
    super::motion::section(ui, room, open, false, |ui| {
        style::in_column(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 0, top: 0, bottom: 4 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                if tab.t.queue_draft().is_some() {
                    editor(tab, ui);
                } else {
                    waiting(tab, ui);
                }
            });
        });
    });
}

/// A row for each: a clock, its first line, when Pi reads it.
fn waiting(tab: &mut Tab, ui: &mut egui::Ui) {
    let mut edit = false;
    // A long queue scrolls: the conversation keeps its room.
    let area = egui::ScrollArea::vertical().id_salt(("queue rows", tab.id)).auto_shrink([false, true]).max_height(ROW * 4.5);
    style::scrolled(ui, area, [false, true], |ui| {
        for (n, item) in tab.t.queued().iter().enumerate() {
            row(ui, |ui| {
                if n == 0 {
                    let hint = if tab.queued_images {
                        "Edit the waiting messages. Their images are lost: only the text comes back"
                    } else {
                        "Edit the waiting messages: Pi reads none of them until you send them back"
                    };
                    edit = ui
                        .add_enabled_ui(!tab.t.queue_edit_pending(), |ui| style::icon_button(ui, icons::PENCIL, hint, false))
                        .inner
                        .clicked();
                } else {
                    ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                }
                ui.label(RichText::new(WHEN[usize::from(item.after)].1).small().weak());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let t = style::theme(ui);
                    let (spot, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    style::paint_icon(ui, icons::CLOCK, spot, 14.0, t.dim);
                    let words = pier::attach::titled(&item.text);
                    let line = words.lines().next().unwrap_or_default();
                    ui.add(egui::Label::new(RichText::new(line).small()).truncate()).tip(pier::film::unsaid(&item.text).0);
                });
            });
        }
    });
    if edit {
        tab.edit_queue();
    }
}

const ROW: f32 = 30.0;

fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_height(ROW);
        add(ui);
    });
}

/// The messages taken back, each in its field, with when Pi reads it, its place and an ×.
fn editor(tab: &mut Tab, ui: &mut egui::Ui) {
    let (mut send, mut discard) = (false, false);
    let Some(draft) = tab.t.queue_draft_mut() else { return };
    let (mut up, mut remove) = (None, None);
    let last = draft.len().saturating_sub(1);
    let area = egui::ScrollArea::vertical().id_salt("queue draft").auto_shrink([false, true]).max_height(ROW * 6.5);
    style::scrolled(ui, area, [false, true], |ui| {
        for (i, item) in draft.iter_mut().enumerate() {
            ui.push_id(("queue_item", i), |ui| {
                let size = egui::vec2(ui.available_width(), style::CONTROL_H);
                ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if style::icon_button(ui, icons::X, "Drop this message", false).clicked() {
                        remove = Some(i);
                    }
                    let place = |ui: &mut egui::Ui, can, icon, hint| {
                        ui.add_enabled_ui(can, |ui| style::icon_button(ui, icon, hint, false)).inner.clicked()
                    };
                    if place(ui, i < last, icons::CHEVRON_DOWN, "Later") {
                        up = Some(i + 1);
                    }
                    if place(ui, i > 0, icons::CHEVRON_UP, "Sooner") {
                        up = Some(i);
                    }
                    style::quiet(ui);
                    let now = WHEN[usize::from(item.after)].1;
                    let button = egui::Button::new(style::picked(RichText::new(now).small(), ui));
                    let button = ui.add(button.min_size(egui::vec2(96.0, style::CONTROL_H)));
                    menu::choose(ui, button, &mut item.after, &WHEN, &WHEN_HELP, None);
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::multiline(&mut item.text)
                            .hint_text("Empty: it is dropped")
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
            ui.add_space(4.0);
        }
    });
    if let Some(i) = up {
        draft.swap(i - 1, i);
    }
    if let Some(i) = remove {
        draft.remove(i);
    }
    row(ui, |ui| {
        send = ui.add(style::primary(ui, "Send back")).tip("Pi reads them again, in this order").clicked();
        discard = ui.add(style::button(ui, "Discard")).tip("Pi never reads them").clicked();
    });
    ui.add_space(4.0);
    if send {
        tab.send_queue_back();
    } else if discard {
        tab.discard_queue();
    }
}
