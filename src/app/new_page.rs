//! The "New conversation" page: pick a folder, write the first message, start. Also the screen with no tab open.

use super::{PierApp, folder_name, pick_folder, style, waker};
use eframe::egui::{self, RichText};
use pier::workspace::Launch;
use std::path::PathBuf;

#[derive(Default)]
pub struct NewPage {
    pub folder: Option<PathBuf>,
    pub text: String,
}

const WIDTH: f32 = 620.0;

impl PierApp {
    /// Draws the page in the middle column; it closes once a conversation starts (or on Cancel / Escape).
    pub(super) fn new_page(&mut self, ui: &mut egui::Ui) {
        let mut start = false;
        let mut cancel = false;
        let mut open_settings = false;
        let can_cancel = !self.ws.tabs.is_empty();
        let folders = self.recent_folders();
        let first = folders.first().cloned();
        let page = self.new_page.get_or_insert_with(|| NewPage { folder: first, text: String::new() });
        egui::CentralPanel::default().show(ui, |ui| {
            let pad = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(WIDTH));
                    ui.add_space((ui.available_height() * 0.18).min(140.0));
                    ui.label(RichText::new("New conversation").size(24.0).family(style::bold()));
                    ui.add_space(14.0);

                    ui.horizontal(|ui| {
                        ui.label("In");
                        let current = page.folder.as_deref().map_or_else(|| "Choose a folder".to_owned(), folder_name);
                        ui.menu_button(current, |ui| {
                            for folder in &folders {
                                if ui.button(folder_name(folder)).on_hover_text(folder.display().to_string()).clicked() {
                                    page.folder = Some(folder.clone());
                                    ui.close();
                                }
                            }
                            if ui.button("Other folder…").clicked() {
                                if let Some(f) = pick_folder() {
                                    page.folder = Some(f);
                                }
                                ui.close();
                            }
                        })
                        .response
                        .on_hover_text(
                            page.folder.as_ref().map_or_else(|| "Pi will work in this folder.".to_owned(), |f| f.display().to_string()),
                        );
                    });
                    ui.add_space(8.0);

                    // Enter starts, Shift+Enter makes a new line, as in the composer.
                    let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                    let card = egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(10).inner_margin(12);
                    card.show(ui, |ui| {
                        let edit = egui::TextEdit::multiline(&mut page.text)
                            .hint_text("What should Pi do? Shift+Enter for a new line")
                            .frame(egui::Frame::NONE)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY);
                        let r = ui.add(edit);
                        if !r.has_focus() && page.text.is_empty() {
                            r.request_focus();
                        }
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let ready = page.folder.is_some();
                                let fill = ui.visuals().widgets.active.weak_bg_fill;
                                let b = ui
                                    .add_enabled(ready, egui::Button::new("Start").fill(fill))
                                    .on_disabled_hover_text("Choose a folder first");
                                start = (b.clicked() || enter) && ready;
                                if can_cancel && ui.button("Cancel").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    });
                    cancel |= can_cancel && ui.input(|i| i.key_pressed(egui::Key::Escape));
                    ui.add_space(6.0);
                    ui.weak("Pi starts in the folder, Supervised: every write and command waits for your approval.");
                    if !can_cancel {
                        ui.add_space(24.0);
                        open_settings = ui.add(egui::Button::new(RichText::new("Settings").weak()).frame(false)).clicked();
                    }
                });
            });
        });
        if cancel {
            self.new_page = None;
        }
        self.settings_open |= open_settings;
        if start {
            let page = self.new_page.take().unwrap_or_default();
            let Some(folder) = page.folder else { return };
            self.ws.open(&folder, Launch::New, waker(ui.ctx()));
            if let Some(tab) = self.ws.active_tab()
                && !page.text.trim().is_empty()
            {
                tab.input = page.text;
                tab.send_when_ready = true;
            }
        }
    }

    /// Folders of the open tabs first, then the recent ones, each once.
    fn recent_folders(&self) -> Vec<PathBuf> {
        let mut list: Vec<PathBuf> = Vec::new();
        for f in self.ws.tabs.iter().map(|t| &t.folder).chain(&self.ws.recent) {
            if !list.contains(f) {
                list.push(f.clone());
            }
        }
        list
    }
}
