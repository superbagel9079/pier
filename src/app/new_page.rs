//! The "New conversation" page, as pier-interface's: the folder, the first message, then other ways to start (a
//! folder, a preset) and the recent folders. Also the screen with no conversation open.

use super::style::Tip;
use super::{PierApp, folder_name, icons, menu, pick_folder, style, waker};
use eframe::egui::{self, RichText};
use pier::workspace::Launch;
use std::path::PathBuf;

#[derive(Default)]
pub struct NewPage {
    pub folder: Option<PathBuf>,
    pub text: String,
}

const WIDTH: f32 = 560.0;

/// The folder picker's button: tinted as the settings' dropdowns are, a project's mark (once one is chosen), its name
/// and a chevron; lit more under the pointer and while its menu is open.
fn folder_button(ui: &mut egui::Ui, name: &str, chosen: bool) -> egui::Response {
    const PAD: f32 = 10.0;
    const MARK: f32 = 16.0;
    let t = style::theme(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(name.to_owned(), font, t.fg);
    let lead = if chosen { MARK + 8.0 } else { 0.0 };
    let size = egui::vec2(PAD + lead + galley.size().x + 8.0 + 14.0 + PAD, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if ui.is_rect_visible(rect) {
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let lit = 0.10 + 0.08 * style::hover_fade(ui, &response, response.hovered() || open);
        ui.painter().rect_filled(rect, style::radius(ui), t.tint(t.accent, lit));
        let mut x = rect.left() + PAD;
        if chosen {
            let spot = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - MARK / 2.0), egui::vec2(MARK, MARK));
            style::paint_project_mark(ui.painter(), spot, name, style::radius(ui).min(3));
            x += lead;
        }
        let text_y = rect.center().y - galley.size().y / 2.0;
        let text_w = galley.size().x;
        ui.painter().galley(egui::pos2(x, text_y), galley, t.fg);
        let chevron = egui::Rect::from_center_size(egui::pos2(x + text_w + 8.0 + 7.0, rect.center().y), egui::vec2(14.0, 14.0));
        style::turned_chevron(ui, response.id, 14.0).tint(t.dim).paint_at(ui, chevron);
    }
    response
}

/// A folder's path with the user's home as `~`: short enough for a menu's note.
fn home_relative(folder: &std::path::Path) -> String {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    match home.as_deref().and_then(|h| folder.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => folder.display().to_string(),
    }
}

/// A row of the page: an icon, its title, a dim note at the right, on a card.
fn action_row(ui: &mut egui::Ui, icon: icons::Icon, title: &str, note: &str) -> egui::Response {
    let t = style::theme(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let fill = style::mix(t.card, t.tint(t.fg, 0.07), style::hover_fade(ui, &response, response.hovered()));
        ui.painter().rect(rect, style::radius(ui), fill, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
        let icon_rect = egui::Rect::from_min_size(rect.left_top() + egui::vec2(14.0, 0.0), egui::vec2(16.0, rect.height()));
        style::paint_icon(ui, icon, icon_rect, 16.0, t.dim);
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let g = ui.painter().layout_no_wrap(title.to_owned(), body, t.fg);
        ui.painter().galley(egui::pos2(rect.left() + 42.0, rect.center().y - g.size().y / 2.0), g, t.fg);
        let n = ui.painter().layout_no_wrap(note.to_owned(), small, t.dim);
        ui.painter().galley(egui::pos2(rect.right() - 14.0 - n.size().x, rect.center().y - n.size().y / 2.0), n, t.dim);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    response
}

/// First messages offered under the box.
const IDEAS: [&str; 4] = [
    "Explain how this project is organised",
    "Find a failing test and fix it",
    "Review my uncommitted changes",
    "Write a README for this folder",
];

/// A recent folder as a card: its project mark, its name, where it is (home as ~).
fn folder_card(ui: &mut egui::Ui, folder: &std::path::Path, width: f32, chosen: bool) -> egui::Response {
    let t = style::theme(ui);
    let name = folder_name(folder);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 52.0), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, &name));
    if ui.is_rect_visible(rect) {
        let lit = style::hover_fade(ui, &response, response.hovered());
        let fill = if chosen { t.tint(t.accent, 0.12) } else { style::mix(t.card, t.tint(t.fg, 0.07), lit) };
        let stroke = egui::Stroke::new(1.0, if chosen { t.tint(t.accent, 0.5) } else { t.line });
        ui.painter().rect(rect, style::radius(ui), fill, stroke, egui::StrokeKind::Inside);
        let mark = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 10.0), egui::vec2(20.0, 20.0));
        style::paint_project_mark(ui.painter(), mark, &name, style::radius(ui).min(4));
        let left = mark.right() + 10.0;
        let room = rect.right() - 10.0 - left;
        let body = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        let title = style::faded(ui, &name, body, t.fg, room);
        let parent = folder.parent().map(home_relative).unwrap_or_default();
        let place = style::faded(ui, &parent, small, t.dim, room);
        ui.painter().galley(egui::pos2(left, rect.center().y - title.size().y + 1.0), title, t.fg);
        ui.painter().galley(egui::pos2(left, rect.center().y + 2.0), place, t.dim);
    }
    response
}

impl PierApp {
    /// Draws the page in the middle column; it closes once a conversation starts (or on Escape, or the tab's ×).
    pub(super) fn new_page(&mut self, ui: &mut egui::Ui) {
        let mut start = false;
        let mut cancel = false;
        let mut open_folder = false;
        let can_cancel = !self.ws.tabs.is_empty();
        let folders = self.recent_folders();
        let first = folders.first().cloned();
        let presets_open = egui::Id::NULL.with("new_page_presets");
        let mut show_presets = false;
        let page = self.new_page.get_or_insert_with(|| NewPage { folder: first, text: String::new() });
        egui::CentralPanel::default().frame(style::clear(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
            // No scrollbar, as on the settings page: over a material it showed as a line down the page's right.
            let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
            egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(hidden).show(ui, |ui| {
                let pad = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().min(WIDTH));
                        let t = style::theme(ui);
                        ui.add_space((ui.ctx().content_rect().height() * 0.16).clamp(24.0, 160.0));
                        ui.label(RichText::new("New conversation").heading());
                        ui.add_space(10.0);

                        // The folder: a tinted button with its mark, its name and a chevron; the menu offers the others.
                        ui.horizontal(|ui| {
                            let current = page.folder.as_deref().map_or_else(|| "Choose a folder".to_owned(), folder_name);
                            // Ctrl+O: the menu's last row, from anywhere on the page.
                            let other = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O));
                            if other && let Some(f) = pick_folder() {
                                page.folder = Some(f);
                            }
                            ui.scope(|ui| {
                                let filter_id = egui::Id::NULL.with("new_page_folder_filter");
                                let trigger = folder_button(ui, &current, page.folder.is_some());
                                let (response, _) = menu::under(ui, trigger, |ui| {
                                    let names: Vec<(String, String)> = folders.iter().map(|f| (folder_name(f), home_relative(f))).collect();
                                    let mut filter =
                                        (folders.len() > menu::FILTER_OVER).then(|| menu::Filter::show(ui, filter_id, "Filter folders"));
                                    let matching: Vec<_> = names
                                        .iter()
                                        .zip(&folders)
                                        .filter_map(|((name, path), folder)| match &filter {
                                            Some(f) => f.find(name).map(|found| (name, path, folder, found)),
                                            None => Some((name, path, folder, None)),
                                        })
                                        .collect();
                                    let (lit, entered) = filter.as_mut().map_or((usize::MAX, None), |f| f.rows(ui, matching.len()));
                                    let mut pick = entered.map(|n| matching[n].2.clone());
                                    if !folders.is_empty() {
                                        menu::heading(ui, "Recent");
                                    }
                                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                        for (n, (name, path, folder, found)) in matching.iter().enumerate() {
                                            let item = menu::Item::new(name)
                                                .chosen(page.folder.as_ref() == Some(*folder))
                                                .mark(name)
                                                .note(path)
                                                .lit(n == lit)
                                                .found(found.clone());
                                            if item.show(ui).clicked() {
                                                pick = Some((*folder).clone());
                                            }
                                        }
                                    });
                                    if pick.is_some() {
                                        page.folder = pick;
                                        ui.close();
                                    }
                                    if !folders.is_empty() {
                                        menu::separator(ui);
                                    }
                                    let other = menu::Item::new("Other folder…").icon(icons::FOLDER_PLUS).keys(&["Ctrl", "O"]);
                                    // Lined up with the folders' marks when there are some; alone, flush left.
                                    let other = if folders.is_empty() { other } else { other.chosen(false) };
                                    if other.show(ui).clicked() {
                                        if let Some(f) = pick_folder() {
                                            page.folder = Some(f);
                                        }
                                        ui.close();
                                    }
                                    if filter.is_some() {
                                        menu::Filter::footer(ui);
                                    }
                                });
                                response.tip(
                                    page.folder
                                        .as_ref()
                                        .map_or_else(|| "Pi will work in this folder.".to_owned(), |f| f.display().to_string()),
                                );
                            });
                        });
                        ui.add_space(6.0);

                        // Enter starts, Shift+Enter makes a new line, as in the composer.
                        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                        style::card(ui).inner_margin(egui::Margin { left: 12, right: 10, top: 12, bottom: 8 }).show(ui, |ui| {
                            let edit = egui::TextEdit::multiline(&mut page.text)
                                .hint_text("What should Pi do? Shift+Enter for a new line")
                                .frame(egui::Frame::NONE)
                                .background_color(t.card)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY);
                            let r = ui.add(edit);
                            // Not while a menu is open: its filter field has the keys.
                            if !r.has_focus() && page.text.is_empty() && !ui.ctx().any_popup_open() {
                                r.request_focus();
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Supervised: every write and command waits for you").small().weak());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let ready = page.folder.is_some();
                                    let hint = if ready { "Start (Enter)" } else { "Choose a folder first" };
                                    start = (super::composer::send_button(ui, ready, hint) || enter) && ready;
                                });
                            });
                        });
                        cancel |= can_cancel && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        // While nothing is typed: a few first messages to start from; a click puts one in the box.
                        if page.text.is_empty() {
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for idea in IDEAS {
                                    let chip = egui::Button::new(RichText::new(idea).small().color(t.dim))
                                        .fill(t.fg.gamma_multiply(0.05))
                                        .stroke(egui::Stroke::NONE);
                                    if ui.add(chip).tip("Puts it in the box, to send or change").clicked() {
                                        page.text = idea.to_owned();
                                    }
                                }
                            });
                        }
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        open_folder = action_row(ui, icons::FOLDER_PLUS, "Open a folder…", "any folder of this PC").clicked();
                        let presets = action_row(ui, icons::ZAP, "Start from a preset", "model, tools and folder at once");
                        show_presets = presets.clicked();
                        let open = ui.data(|d| d.get_temp::<bool>(presets_open)).unwrap_or(false) ^ show_presets;
                        ui.data_mut(|d| d.insert_temp(presets_open, open));

                        if !folders.is_empty() {
                            ui.add_space(14.0);
                            ui.label(RichText::new("Recent folders").small().weak());
                            // Two by two, as cards with the project's mark; the chosen one lit.
                            let gap = 8.0;
                            let width = ((ui.available_width() - gap) / 2.0).floor();
                            for pair in folders.chunks(2).take(3) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for folder in pair {
                                        let chosen = page.folder.as_ref() == Some(folder);
                                        if folder_card(ui, folder, width, chosen).tip(folder.display().to_string()).clicked() {
                                            page.folder = Some(folder.clone());
                                        }
                                    }
                                });
                            }
                        }
                        ui.add_space(24.0);
                    });
                });
            });
        });
        // The presets, under their row, while it is open.
        if ui.data(|d| d.get_temp::<bool>(presets_open)).unwrap_or(false) {
            if show_presets {
                self.presets = pier::presets::load(&pier::presets::path());
            }
            let mut open = true;
            egui::Window::new("Presets")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(260.0);
                    self.presets_items(ui);
                });
            if !open || self.new_page.is_none() {
                ui.data_mut(|d| d.insert_temp(presets_open, false));
            }
        }
        if cancel {
            self.new_page = None;
        }
        if open_folder && let Some(folder) = pick_folder() {
            self.ws.open(&folder, Launch::New, waker(ui.ctx()));
            self.new_page = None;
            return;
        }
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
