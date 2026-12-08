//! Left side, as in pier-interface: the rail of icons, then the conversations grouped by folder (open ones, and the
//! active folder's saved sessions under them). Replaces the Resume window.

use super::style::Tip;
use super::{PierApp, ago, folder_name, icons, pick_folder, style, waker};
use eframe::egui::{self, Color32, RichText};
use pier::session::state::State;
use pier::workspace::{Launch, NAME_MAX};
use std::path::PathBuf;

#[derive(Default)]
pub struct History {
    show_archived: bool,
    /// Folder and tab count the list was loaded for: a change (new tab, closed tab, other folder) lists again.
    loaded_for: Option<(PathBuf, usize)>,
}

/// Below this window width the column only shows when asked for, from the rail.
pub const MIN_WINDOW: f32 = 760.0;
/// Saved sessions shown before "N more".
const FIRST_SAVED: usize = 5;
/// A row of the list.
const ROW: f32 = 32.0;
/// From a row's edge to its text: the column's title and a project's mark start there.
const EDGE: f32 = 12.0;
/// A project's mark, and the gap after it.
const MARK: f32 = 16.0;
const MARK_GAP: f32 = 8.0;
/// A conversation's title starts under its project's name.
const CHILD: f32 = EDGE + MARK + MARK_GAP;

/// 5 min ago as 5 min, to fit beside a title.
fn short_ago(when: &str) -> &str {
    when.strip_suffix(" ago").unwrap_or(when)
}

/// What a row shows at its right end.
enum End {
    None,
    Text(String, Color32),
    Dot(Color32),
    Working,
}

/// A list row (a conversation, a saved session): its title indented under the folder's, `end` at the right; a hovered row that
/// can close shows ×. Returns the row's response and whether × was clicked.
fn row(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    color: Color32,
    selected: bool,
    end: End,
    closable: bool,
) -> (egui::Response, bool) {
    let t = style::theme(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, selected, title));
    let hovered = ui.rect_contains_pointer(rect);
    let lit = style::hover_fade(ui, &response, hovered);
    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), egui::vec2(22.0, 22.0));
    let close = (closable && hovered).then(|| ui.interact(close_rect, ui.make_persistent_id(("close", id)), egui::Sense::click()));
    if ui.is_rect_visible(rect) {
        let r = style::radius(ui);
        if selected {
            ui.painter().rect_filled(rect, r, t.tint(t.accent, 0.10));
        } else if lit > 0.0 {
            ui.painter().rect_filled(rect, r, t.tint(t.fg, 0.05).gamma_multiply(lit));
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let mut right = rect.right() - 10.0;
        if let Some(close) = &close {
            if close.hovered() {
                ui.painter().rect_filled(close_rect, r, t.tint(t.fg, 0.10));
            }
            style::paint_icon(ui, icons::X, close_rect, 14.0, if close.hovered() { t.fg } else { t.dim });
            right = close_rect.left() - 4.0;
        } else {
            match end {
                End::None => {}
                End::Text(text, c) => {
                    let g = ui.painter().layout_no_wrap(text, small, c);
                    right -= g.size().x;
                    ui.painter().galley(egui::pos2(right, rect.center().y - g.size().y / 2.0), g, c);
                    right -= 8.0;
                }
                End::Dot(c) => {
                    ui.painter().circle_filled(egui::pos2(right - 3.0, rect.center().y), 3.5, c);
                    right -= 14.0;
                }
                End::Working => {
                    let spot = egui::Rect::from_center_size(egui::pos2(right - 6.0, rect.center().y), egui::vec2(14.0, 14.0));
                    style::paint_icon(ui, icons::LOADER_CIRCLE, spot, 13.0, t.dim);
                    right -= 20.0;
                }
            }
        }
        let left = rect.left() + CHILD;
        let g = style::faded(ui, title, font, color, right - left);
        ui.painter().galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, color);
    }
    let closed = close.is_some_and(|c| c.clicked());
    (response, closed)
}

impl PierApp {
    /// The rail: New conversation, Conversations, Search, Waiting for you (with its count); Settings at the bottom.
    pub(super) fn rail(&mut self, ui: &mut egui::Ui, sidebar_shown: bool) {
        let frame = style::clear(egui::Margin::symmetric(8, 6));
        let rail = egui::Panel::left("rail").resizable(false).exact_size(44.0).frame(frame).show_separator_line(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if style::icon_button(ui, icons::SQUARE_PEN, "New conversation (Ctrl+T)", false).clicked() {
                self.new_page = Some(super::new_page::NewPage { folder: self.ws.active_folder(), ..Default::default() });
            }
            let list = style::icon_button(ui, icons::MESSAGE_SQUARE, "Conversations", sidebar_shown);
            if sidebar_shown {
                let t = style::theme(ui);
                let bar = egui::Rect::from_min_size(egui::pos2(ui.max_rect().left() - 8.0, list.rect.top() + 4.0), egui::vec2(2.0, 20.0));
                ui.painter().rect_filled(bar, 0, t.fg);
            }
            if list.clicked() {
                self.sidebar_open = !self.sidebar_open;
            }
            if style::icon_button(ui, icons::SEARCH, "Search (Ctrl+K)", false).clicked() {
                super::palette::open(ui.ctx());
            }
            let waiting = self.ws.waiting_approvals();
            let hint = if waiting == 0 { "Waiting for you: nothing".to_owned() } else { format!("Waiting for you: {waiting}") };
            let inbox = style::icon_button(ui, icons::INBOX, &hint, false);
            style::badge(ui, inbox.rect, waiting);
            if inbox.clicked()
                && let Some(i) = self.ws.tabs.iter().position(|t| !t.t.approvals().is_empty())
            {
                self.ws.active = i;
                self.new_page = None;
                super::info::show_again(ui);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if style::icon_button(ui, icons::SETTINGS, "Settings (Ctrl+,)", false).clicked() {
                    self.settings_open = true;
                }
            });
        });
        style::hairline_right(ui, rail.response.rect);
    }

    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let frame = style::clear(egui::Margin { left: 8, right: 8, top: 0, bottom: 0 });
        egui::Panel::left("conversations").resizable(true).default_size(236.0).size_range(200.0..=420.0).frame(frame).show(ui, |ui| {
            self.conversations(ui);
        });
    }

    /// The column's contents: its head, the search, the list; "Keeping the PC awake" at the bottom while it is.
    pub(super) fn conversations(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(EDGE);
            ui.label(style::strong("Conversations"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                self.options_menu(ui);
                if style::icon_button(ui, icons::PLUS, "Open a folder…", false).clicked()
                    && let Some(folder) = pick_folder()
                {
                    self.ws.open(&folder, Launch::New, waker(ui.ctx()));
                    self.new_page = None;
                }
            });
        });
        if self.awake.is_on() {
            egui::Panel::bottom("sidebar_bottom").frame(egui::Frame::NONE).show_separator_line(true).show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(style::image(icons::ZAP, 14.0).tint(style::theme(ui).dim));
                    ui.weak("Keeping the PC awake").tip("A run is in progress: Windows will not sleep until it ends.");
                });
                ui.add_space(8.0);
            });
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.folders(ui);
        });
    }

    /// The ⋯ menu of the column: presets, archived sessions.
    fn options_menu(&mut self, ui: &mut egui::Ui) {
        let t = style::theme(ui);
        let button = egui::Button::image(style::image(icons::SLIDERS_HORIZONTAL, 16.0).tint(t.dim).alt_text("Display options and presets"))
            .frame_when_inactive(false)
            .min_size(egui::vec2(28.0, 28.0));
        ui.spacing_mut().button_padding = egui::vec2(6.0, 6.0);
        let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(200.0);
            self.presets_menu(ui);
            let label =
                if self.history.show_archived { "Hide archived".to_owned() } else { format!("Show archived ({})", self.ws.archive.len()) };
            if ui.add_enabled(!self.ws.archive.is_empty() || self.history.show_archived, egui::Button::new(label)).clicked() {
                self.history.show_archived = !self.history.show_archived;
                ui.close();
            }
        });
        if response.clicked() {
            self.presets = pier::presets::load(&pier::presets::path());
        }
        response.tip("Display options and presets");
    }

    /// Each folder of the open conversations: its row (fold, mark, name; + on hover), then its conversations.
    fn folders(&mut self, ui: &mut egui::Ui) {
        let mut folders: Vec<PathBuf> = Vec::new();
        for tab in &self.ws.tabs {
            if !folders.contains(&tab.folder) {
                folders.push(tab.folder.clone());
            }
        }
        // Recent project folders with no conversation open: a click starts one there.
        let recent: Vec<PathBuf> = self.ws.recent.iter().filter(|f| !folders.contains(f)).cloned().collect();
        if folders.is_empty() && recent.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(EDGE);
                ui.weak("No conversation yet.");
            });
            return;
        }
        let (mut select, mut close, mut start_in, mut rename) = (None, None, None, None);
        let active_folder = self.ws.active_folder();
        for folder in &folders {
            let open_id = egui::Id::NULL.with(("folder_open", folder));
            let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(true);
            let t = style::theme(ui);
            let (head, new_in) = folder_row(ui, folder, Some(open));
            if new_in {
                start_in = Some(folder.clone());
            } else if head.clicked() {
                ui.data_mut(|d| d.insert_temp(open_id, !open));
            }
            if !open {
                continue;
            }
            for (i, tab) in self.ws.tabs.iter().enumerate().filter(|(_, t)| t.folder == *folder) {
                let title = tab.title();
                let state = tab.t.state();
                let (label, _) = super::status_bar::state_style(state, ui.visuals());
                let end = match state {
                    State::Running => End::Working,
                    State::Blocked => End::Dot(t.yellow),
                    State::Failed | State::Crashed => End::Text("failed".into(), t.red),
                    State::Stopped => End::Text("stopped".into(), t.dim),
                    _ => End::None,
                };
                let selected = i == self.ws.active && self.new_page.is_none();
                let (response, closed) = row(ui, ("tab", tab.id), &title, t.fg, selected, end, true);
                let response = response.tip(label);
                if let Some(name) = conversation_menu(&response, &title, |_| {}) {
                    rename = Some((i, name));
                }
                if response.clicked() && !closed {
                    select = Some(i);
                }
                if closed {
                    close = Some(i);
                }
            }
            if active_folder.as_ref() == Some(folder) {
                self.saved(ui, folder);
            }
            ui.add_space(6.0);
        }
        for folder in &recent {
            let (head, new_in) = folder_row(ui, folder, None);
            if new_in || head.clicked() {
                start_in = Some(folder.clone());
            }
        }
        if let Some(i) = select {
            self.ws.active = i;
            self.new_page = None;
        }
        if let Some((i, name)) = rename {
            self.ws.tabs[i].rename(&name);
        }
        if let Some(i) = close {
            self.ws.close(i);
        }
        if let Some(folder) = start_in {
            self.new_page = Some(super::new_page::NewPage { folder: Some(folder), ..Default::default() });
        }
    }

    /// The active folder's saved sessions that are not open: a click resumes one in a new conversation.
    fn saved(&mut self, ui: &mut egui::Ui, folder: &PathBuf) {
        let key = (folder.clone(), self.ws.tabs.len());
        if self.history.loaded_for.as_ref() != Some(&key) {
            self.history.loaded_for = Some(key);
            self.ws.load_sessions(waker(ui.ctx()));
        }
        let t = style::theme(ui);
        let ws = &mut self.ws;
        let h = &mut self.history;
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(CHILD);
                ui.label(RichText::new(text).small().weak());
            });
            ui.add_space(4.0);
        };
        if let Some(e) = &ws.browser.error {
            ui.colored_label(t.red, e);
        }
        if ws.browser.loading {
            note(ui, "Loading…");
            return;
        }
        let more_id = egui::Id::NULL.with(("saved_more", folder));
        let all = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
        let open_now = ws.open_files();
        let (mut chosen, mut archive, mut rename) = (None, None, None);
        let mut shown = 0;
        let mut hidden = 0;
        for listed in &ws.browser.sessions {
            let s = &listed.session;
            let archived = ws.archive.contains(&s.path);
            let is_open = listed.canonical.as_ref().is_some_and(|c| open_now.contains(c));
            if is_open || (archived && !h.show_archived) {
                continue;
            }
            if shown >= FIRST_SAVED && !all {
                hidden += 1;
                continue;
            }
            shown += 1;
            let when = s.modified.elapsed().map(|d| ago(d.as_secs())).unwrap_or_default();
            let hover = format!("{when}  ·  {} KB\n{}", s.bytes.div_ceil(1024), s.path.display());
            let color = if archived { t.dim } else { t.fg };
            let (response, _) = row(ui, ("saved", &s.path), &s.title, color, false, End::Text(short_ago(&when).to_owned(), t.dim), false);
            let response = response.tip(hover);
            if response.clicked() {
                chosen = Some(s.path.clone());
            }
            let renamed = conversation_menu(&response, &s.title, |ui| {
                ui.separator();
                let label = if archived { "Unarchive" } else { "Archive" };
                let icon = if archived { icons::ARCHIVE_RESTORE } else { icons::ARCHIVE };
                let button = egui::Button::image_and_text(style::image(icon, 14.0).tint(t.dim), label);
                if ui.add(button).tip("Hides it from this list only; Pi's file stays as it is").clicked() {
                    archive = Some((s.path.clone(), !archived));
                    ui.close();
                }
            });
            if let Some(name) = renamed {
                rename = Some((s.path.clone(), name));
            }
        }
        if hidden > 0 || (all && shown > FIRST_SAVED) {
            let label = if all { "Show fewer".to_owned() } else { format!("{hidden} more") };
            let (response, _) = row(ui, ("more", folder), &label, t.dim, false, End::None, false);
            if response.clicked() {
                ui.data_mut(|d| d.insert_temp(more_id, !all));
            }
        }
        if let Some((path, on)) = archive {
            ws.set_archived(&path, on);
        }
        if let Some(path) = chosen {
            self.open_here(Launch::Resume(&path), ui.ctx());
            self.new_page = None;
        }
        // Only Pi writes its session files: a saved conversation is opened to be renamed, the name sent once Pi runs.
        if let Some((path, name)) = rename {
            let before = self.ws.tabs.len();
            self.open_here(Launch::Resume(&path), ui.ctx());
            if self.ws.tabs.len() > before {
                self.ws.tabs[before].rename(&name);
                self.new_page = None;
            }
        }
    }
}

/// A project's row: its mark where the column's title starts, its name, then at the right + (on hover) and the fold
/// chevron. `open` is None for a recent project with no conversation open: nothing to fold, the row starts one.
/// Returns the row's response and whether + was clicked.
fn folder_row(ui: &mut egui::Ui, folder: &PathBuf, open: Option<bool>) -> (egui::Response, bool) {
    let t = style::theme(ui);
    let name = folder_name(folder);
    let (rect, head) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    let end =
        |from_right: f32| egui::Rect::from_center_size(egui::pos2(rect.right() - from_right, rect.center().y), egui::vec2(22.0, 22.0));
    let (chevron_rect, plus_rect) = (end(14.0), end(38.0));
    let plus = (hovered && open.is_some()).then(|| ui.interact(plus_rect, ui.make_persistent_id(("new_in", folder)), egui::Sense::click()));
    if hovered {
        ui.painter().rect_filled(rect, style::radius(ui), t.tint(t.fg, 0.05));
    }
    let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + EDGE + MARK / 2.0, rect.center().y), egui::vec2(MARK, MARK));
    style::mark(&mut ui.new_child(egui::UiBuilder::new().max_rect(mark)), &name);
    let left = rect.left() + CHILD;
    let right = if plus.is_some() { plus_rect.left() } else { chevron_rect.left() } - 4.0;
    let color = if open.is_some() { t.fg } else { t.dim };
    let g = style::faded(ui, &name, egui::TextStyle::Body.resolve(ui.style()), color, right - left);
    ui.painter().galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, color);
    let chevron = match open {
        Some(true) => icons::CHEVRON_DOWN,
        Some(false) | None => icons::CHEVRON_RIGHT,
    };
    // A recent project's chevron only shows on hover: it says the row leads somewhere, not that it folds.
    if open.is_some() || hovered {
        style::paint_icon(ui, chevron, chevron_rect, 12.0, t.dim);
    }
    let mut new_in = false;
    if let Some(plus) = plus {
        if plus.hovered() {
            ui.painter().rect_filled(plus_rect, style::radius(ui), t.tint(t.fg, 0.10));
        }
        style::paint_icon(ui, icons::PLUS, plus_rect, 14.0, if plus.hovered() { t.fg } else { t.dim });
        new_in = plus.tip(format!("New conversation in {name}")).clicked();
    }
    let hint = match open {
        Some(_) => folder.display().to_string(),
        None => format!("New conversation in {}", folder.display()),
    };
    (head.tip(hint), new_in)
}

/// Right-click on a conversation: Rename (its field in the same menu, Enter or Save), then `more` (Archive...).
/// Returns the new name once saved.
pub(super) fn conversation_menu(response: &egui::Response, current: &str, more: impl FnOnce(&mut egui::Ui)) -> Option<String> {
    let draft_id = response.id.with("rename");
    if response.secondary_clicked() {
        response.ctx.data_mut(|d| d.remove::<String>(draft_id)); // each opening starts with the menu, not the field
    }
    let popup = egui::Popup::context_menu(response).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    popup
        .show(|ui| {
            let t = style::theme(ui);
            let Some(mut draft) = ui.data(|d| d.get_temp::<String>(draft_id)) else {
                let button = egui::Button::image_and_text(style::image(icons::PENCIL, 14.0).tint(t.dim), "Rename");
                if ui.add(button).tip("Pi keeps the name in the session file").clicked() {
                    ui.data_mut(|d| d.insert_temp(draft_id, current.to_owned()));
                }
                more(ui);
                return None;
            };
            ui.set_min_width(260.0);
            let field = egui::TextEdit::singleline(&mut draft).char_limit(NAME_MAX).hint_text("Conversation name");
            let edit = ui.add(field);
            if draft == current && !edit.has_focus() {
                edit.request_focus(); // type right away
            }
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let save = ui.add_enabled(!draft.trim().is_empty(), egui::Button::new("Save")).clicked();
            let done = (save || enter) && !draft.trim().is_empty();
            ui.data_mut(|d| d.insert_temp(draft_id, draft.clone()));
            done.then(|| {
                ui.close();
                draft
            })
        })
        .and_then(|r| r.inner)
}
