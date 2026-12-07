//! Left column: the open conversations grouped by folder, then the sessions saved for the active folder (History).
//! Replaces the tab strip and the Resume window.

use super::{PierApp, ago, folder_name, pick_folder, status_bar, style, waker};
use eframe::egui::{self, RichText};
use pier::session::state::State;
use pier::workspace::Launch;
use std::path::PathBuf;

#[derive(Default)]
pub struct History {
    query: String,
    show_archived: bool,
    /// Folder and tab count the list was loaded for: a change (new tab, closed tab, other folder) lists again.
    loaded_for: Option<(PathBuf, usize)>,
}

/// Below this window width the column folds into a "Conversations" menu.
pub const MIN_WINDOW: f32 = 760.0;

/// 5 min ago as 5 min, to fit beside a title.
fn short_ago(when: &str) -> &str {
    when.strip_suffix(" ago").unwrap_or(when)
}

impl PierApp {
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let side = style::Theme::of(ui.visuals().dark_mode).side;
        let frame = egui::Frame::new().fill(side).inner_margin(egui::Margin::symmetric(10, 10));
        egui::Panel::left("conversations").resizable(true).default_size(240.0).size_range(180.0..=420.0).frame(frame).show(ui, |ui| {
            self.conversations(ui);
        });
    }

    /// The column's contents, also shown in the "Conversations" menu of a narrow window.
    pub(super) fn conversations(&mut self, ui: &mut egui::Ui) {
        if ui.add(egui::Button::new("New conversation").right_text("").min_size(egui::vec2(ui.available_width(), 28.0))).clicked() {
            self.settings_open = false;
            self.new_page = Some(super::new_page::NewPage { folder: self.ws.active_folder(), ..Default::default() });
        }
        ui.horizontal(|ui| {
            if ui.button("Open folder…").clicked()
                && let Some(folder) = pick_folder()
            {
                self.ws.open(&folder, Launch::New, waker(ui.ctx()));
            }
            self.presets_menu(ui);
        });
        if self.awake.is_on() {
            ui.weak("Sleep blocked").on_hover_text("A run is in progress: Windows will not sleep until it ends.");
        }
        ui.add_space(8.0);
        // The Settings link stays at the bottom; the lists scroll above it.
        egui::Panel::bottom("sidebar_bottom").frame(egui::Frame::NONE).show_separator_line(false).show(ui, |ui| {
            ui.add_space(6.0);
            if ui.add(egui::Button::new("Settings").frame_when_inactive(false).selected(self.settings_open)).clicked() {
                self.settings_open = !self.settings_open;
            }
        });
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.open_tabs(ui);
            self.history(ui);
        });
    }

    /// Open tabs, under their folder's name, in the order the folders were first opened.
    fn open_tabs(&mut self, ui: &mut egui::Ui) {
        let mut folders: Vec<PathBuf> = Vec::new();
        for tab in &self.ws.tabs {
            if !folders.contains(&tab.folder) {
                folders.push(tab.folder.clone());
            }
        }
        let (mut select, mut close) = (None, None);
        for folder in &folders {
            ui.add_space(6.0);
            ui.label(RichText::new(folder_name(folder)).small().weak()).on_hover_text(folder.display().to_string());
            for (i, tab) in self.ws.tabs.iter().enumerate().filter(|(_, t)| t.folder == *folder) {
                let (state, color) = status_bar::state_style(tab.t.state(), ui.visuals());
                let mut title = RichText::new(tab.title());
                if matches!(tab.t.state(), State::Running | State::Blocked | State::Failed | State::Crashed) {
                    title = title.color(color); // a tab that needs a look takes its state's color
                }
                let button = egui::Button::selectable(i == self.ws.active && self.new_page.is_none(), title).truncate();
                let row = ui.add(button.right_text("").min_size(egui::vec2(ui.available_width(), 24.0)));
                if row.clone().on_hover_text(state).clicked() {
                    select = Some(i);
                }
                // The close button shows on the row the pointer is over, so the list stays quiet.
                if ui.rect_contains_pointer(row.rect) {
                    let rect = egui::Rect::from_min_size(row.rect.right_top() - egui::vec2(24.0, 0.0), egui::vec2(24.0, row.rect.height()));
                    if ui.put(rect, egui::Button::new("×").frame(false)).on_hover_text("Close (stops its Pi)").clicked() {
                        close = Some(i);
                    }
                }
            }
        }
        if let Some(i) = select {
            self.ws.active = i;
            self.new_page = None;
            self.settings_open = false;
        }
        if let Some(i) = close {
            self.ws.close(i);
        }
    }

    /// Sessions saved for the active folder that are not open: one click resumes one in a new tab.
    fn history(&mut self, ui: &mut egui::Ui) {
        let Some(folder) = self.ws.active_folder() else { return };
        let key = (folder, self.ws.tabs.len());
        if self.history.loaded_for.as_ref() != Some(&key) {
            self.history.loaded_for = Some(key);
            self.ws.load_sessions(waker(ui.ctx()));
        }
        ui.add_space(16.0);
        ui.label(RichText::new("History").small().weak());
        let h = &mut self.history;
        let edit = ui.add(egui::TextEdit::singleline(&mut h.query).hint_text("Search").desired_width(f32::INFINITY));
        let ws = &mut self.ws;
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            ws.browser.search(&h.query, waker(ui.ctx()));
        }
        let query = h.query.trim().to_lowercase();
        let found = ws.browser.found.as_ref().filter(|(q, _)| q.to_lowercase() == query).map(|(_, f)| f);
        if !query.is_empty() && found.is_none() {
            ui.weak(if ws.browser.searching { "Searching messages…" } else { "Enter searches the messages too." });
        }
        if let Some(e) = &ws.browser.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if ws.browser.loading {
            ui.weak("Loading…");
            return;
        }
        let open_now = ws.open_files();
        let (mut chosen, mut archive) = (None, None);
        let mut shown = 0;
        for listed in &ws.browser.sessions {
            let s = &listed.session;
            let archived = ws.archive.contains(&s.path);
            let is_open = listed.canonical.as_ref().is_some_and(|c| open_now.contains(c));
            let matches = query.is_empty() || listed.title_lower.contains(&query) || found.is_some_and(|f| f.contains_key(&s.path));
            if is_open || (archived && !h.show_archived) || !matches {
                continue;
            }
            shown += 1;
            let when = s.modified.elapsed().map(|d| ago(d.as_secs())).unwrap_or_default();
            let mut hover = format!("{when}  ·  {} KB\n{}", s.bytes.div_ceil(1024), s.path.display());
            if let Some(excerpt) = found.and_then(|f| f.get(&s.path)) {
                hover = format!("{excerpt}\n\n{hover}");
            }
            let title = if archived { RichText::new(&s.title).weak() } else { RichText::new(&s.title) };
            let button =
                egui::Button::new(title).frame_when_inactive(false).truncate().right_text(RichText::new(short_ago(&when)).small().weak());
            let row = ui.add(button.min_size(egui::vec2(ui.available_width(), 24.0))).on_hover_text(hover);
            if row.clicked() {
                chosen = Some(s.path.clone());
            }
            row.context_menu(|ui| {
                let label = if archived { "Unarchive" } else { "Archive" };
                if ui.button(label).on_hover_text("Hides it from this list only; Pi's file stays as it is").clicked() {
                    archive = Some((s.path.clone(), !archived));
                    ui.close();
                }
            });
        }
        if shown == 0 {
            ui.weak(if ws.browser.sessions.is_empty() { "No saved session for this folder." } else { "Nothing else." });
        }
        if !ws.archive.is_empty() {
            let label = if h.show_archived { "Hide archived".to_owned() } else { format!("Show archived ({})", ws.archive.len()) };
            if ui.add(egui::Button::new(RichText::new(label).small()).frame(false)).clicked() {
                h.show_archived = !h.show_archived;
            }
        }
        if let Some((path, on)) = archive {
            ws.set_archived(&path, on);
        }
        if let Some(path) = chosen {
            self.open_here(Launch::Resume(&path), ui.ctx());
        }
    }
}
