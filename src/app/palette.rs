//! Search, as pier-interface's palette: a field at the top of a card over the dimmed window, the results grouped
//! (open tabs, the folder's saved conversations, recent folders, settings pages), the keys at the bottom. Opened from
//! the rail's magnifier or Ctrl+K.

use super::{PierApp, ago, folder_name, icons, style, waker};
use eframe::egui::{self, RichText};
use pier::workspace::Launch;
use std::path::PathBuf;

const WIDTH: f32 = 600.0;
const ROW: f32 = 34.0;

fn open_id() -> egui::Id {
    egui::Id::NULL.with("palette_open")
}
fn query_id() -> egui::Id {
    egui::Id::NULL.with("palette_query")
}
fn chosen_id() -> egui::Id {
    egui::Id::NULL.with("palette_chosen")
}
fn field_id() -> egui::Id {
    egui::Id::NULL.with("palette_field")
}

pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false)
}

pub fn open(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(open_id(), true);
        d.insert_temp(query_id(), String::new());
        d.insert_temp(chosen_id(), 0usize);
    });
    ctx.memory_mut(|m| m.request_focus(field_id()));
}

#[derive(Clone)]
enum Target {
    Tab(usize),
    Saved(PathBuf),
    Folder(PathBuf),
    Settings(&'static str),
    SearchMessages,
}

struct Item {
    group: &'static str,
    icon: icons::Icon,
    title: String,
    note: String,
    target: Target,
}

/// The results for `query` (lowercase), in the order they are shown.
fn items(app: &PierApp, query: &str) -> Vec<Item> {
    let hit = |text: &str| query.is_empty() || text.to_lowercase().contains(query);
    let mut out = Vec::new();
    for (i, tab) in app.ws.tabs.iter().enumerate() {
        let title = tab.title();
        if hit(&title) {
            out.push(Item { group: "Tabs", icon: icons::MESSAGE_SQUARE, title, note: folder_name(&tab.folder), target: Target::Tab(i) });
        }
    }
    let ws = &app.ws;
    let found = ws.browser.found.as_ref().filter(|(q, _)| q.trim().to_lowercase() == query).map(|(_, f)| f);
    let open_now = ws.open_files();
    let saved = ws
        .browser
        .sessions
        .iter()
        .filter(|l| !l.canonical.as_ref().is_some_and(|c| open_now.contains(c)) && !ws.archive.contains(&l.session.path))
        .filter(|l| query.is_empty() || l.title_lower.contains(query) || found.is_some_and(|f| f.contains_key(&l.session.path)))
        .take(8);
    for l in saved {
        let s = &l.session;
        // Found by the message search: the words around the match, instead of when.
        let note = match found.and_then(|f| f.get(&s.path)) {
            Some(excerpt) => pier::text::shorten(excerpt, 40),
            None => s.modified.elapsed().map(|d| ago(d.as_secs())).unwrap_or_default(),
        };
        out.push(Item {
            group: "Conversations",
            icon: icons::HISTORY,
            title: s.title.clone(),
            note,
            target: Target::Saved(s.path.clone()),
        });
    }
    for folder in &ws.recent {
        let name = folder_name(folder);
        if hit(&name) {
            out.push(Item {
                group: "Folders",
                icon: icons::FOLDER,
                title: format!("{name}: new conversation"),
                note: folder.display().to_string(),
                target: Target::Folder(folder.clone()),
            });
        }
    }
    for (key, title, icon) in super::settings_page::pages() {
        if hit(title) {
            out.push(Item { group: "Settings", icon, title: title.to_owned(), note: String::new(), target: Target::Settings(key) });
        }
    }
    if !query.is_empty() && found.is_none() {
        let note = if ws.browser.searching { "searching…" } else { "this folder's saved conversations" };
        out.push(Item {
            group: "Messages",
            icon: icons::SEARCH,
            title: format!("Search the messages for \"{query}\""),
            note: note.to_owned(),
            target: Target::SearchMessages,
        });
    }
    out
}

/// A key as pier-interface's footer shows it: in a thin box.
fn key(ui: &mut egui::Ui, text: &str) {
    let t = style::theme(ui);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::TextStyle::Small.resolve(ui.style()), t.dim);
    let (rect, _) = ui.allocate_exact_size(galley.size() + egui::vec2(10.0, 4.0), egui::Sense::hover());
    ui.painter().rect_stroke(rect, 2, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, t.dim);
}

impl PierApp {
    pub(super) fn palette(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            open(&ctx);
        }
        if !is_open(&ctx) {
            return;
        }
        let mut query: String = ctx.data(|d| d.get_temp(query_id())).unwrap_or_default();
        let mut chosen: usize = ctx.data(|d| d.get_temp(chosen_id())).unwrap_or(0);
        let wanted = query.trim().to_lowercase();
        let list = items(self, &wanted);
        let (down, up, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        if down {
            chosen = (chosen + 1).min(list.len().saturating_sub(1));
        }
        if up {
            chosen = chosen.saturating_sub(1);
        }
        chosen = chosen.min(list.len().saturating_sub(1));
        let mut picked = enter.then_some(chosen).filter(|&c| c < list.len());

        let t = style::theme(ui);
        let area = egui::Modal::default_area(egui::Id::NULL.with("palette")).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 108.0));
        let frame = egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(style::radius(ui));
        let modal = egui::Modal::new(egui::Id::NULL.with("palette")).area(area).frame(frame).show(&ctx, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            // The field: a magnifier and the text, no box of its own.
            ui.allocate_ui_with_layout(egui::vec2(WIDTH, 52.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(16.0);
                ui.add(style::image(icons::SEARCH, 18.0).tint(t.dim));
                ui.add_space(10.0);
                let edit = egui::TextEdit::singleline(&mut query)
                    .id(field_id())
                    .hint_text(RichText::new("Search tabs, conversations, folders, settings").size(style::text::LARGE).color(t.dim))
                    .font(egui::FontId::proportional(style::text::LARGE))
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(egui::Frame::NONE)
                    .desired_width(ui.available_width() - 16.0);
                if ui.add(edit).changed() {
                    chosen = 0;
                }
            });
            style::hairline(ui);
            super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(440.0).auto_shrink([false, true]), [false, true], |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                    if list.is_empty() {
                        ui.add_space(10.0);
                        ui.label(RichText::new("Nothing matches.").weak());
                        ui.add_space(10.0);
                    }
                    let mut group = "";
                    for (i, item) in list.iter().enumerate() {
                        if item.group != group {
                            group = item.group;
                            ui.add_space(if i == 0 { 8.0 } else { 14.0 });
                            ui.horizontal(|ui| {
                                ui.add_space(12.0);
                                ui.label(RichText::new(group).small().weak());
                            });
                            ui.add_space(6.0);
                        }
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &item.title));
                        if r.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            chosen = i;
                        }
                        if i == chosen {
                            ui.painter().rect_filled(rect, style::radius(ui), t.tint(t.accent, 0.10));
                            if down || up {
                                ui.scroll_to_rect(rect, None);
                            }
                        }
                        let icon = egui::Rect::from_min_size(rect.left_top() + egui::vec2(12.0, 0.0), egui::vec2(16.0, ROW));
                        style::paint_icon(ui, item.icon, icon, 16.0, t.dim);
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let small = egui::TextStyle::Small.resolve(ui.style());
                        // At most half the row: a long path leaves the title readable.
                        let mut note = egui::text::LayoutJob::simple_singleline(item.note.clone(), small, t.dim);
                        note.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() * 0.5 - 26.0);
                        let note = ui.painter().layout_job(note);
                        let room = rect.width() - 52.0 - note.size().x - 12.0;
                        let mut job = egui::text::LayoutJob::simple_singleline(item.title.clone(), font, t.fg);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(40.0));
                        let title = ui.painter().layout_job(job);
                        ui.painter().galley(egui::pos2(rect.left() + 40.0, rect.center().y - title.size().y / 2.0), title, t.fg);
                        let at = egui::pos2(rect.right() - 12.0 - note.size().x, rect.center().y - note.size().y / 2.0);
                        ui.painter().galley(at, note, t.dim);
                        if r.clicked() {
                            picked = Some(i);
                        }
                    }
                    ui.add_space(6.0);
                });
            });
            style::hairline(ui);
            ui.allocate_ui_with_layout(egui::vec2(WIDTH, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(14.0);
                key(ui, "↑");
                key(ui, "↓");
                ui.label(RichText::new("choose").small().weak());
                ui.add_space(10.0);
                key(ui, "Enter");
                ui.label(RichText::new("open").small().weak());
                ui.add_space(10.0);
                key(ui, "Esc");
                ui.label(RichText::new("close").small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new("from anywhere").small().weak());
                    key(ui, "Ctrl+K");
                });
            });
        });
        let mut close = modal.should_close();
        if let Some(i) = picked {
            let target = list[i].target.clone();
            close = !matches!(target, Target::SearchMessages);
            match target {
                Target::Tab(i) => {
                    self.show_tab(i);
                }
                Target::Saved(path) => {
                    self.open_here(Launch::Resume(&path), &ctx);
                    self.show_tab(self.ws.active);
                }
                Target::Folder(folder) => {
                    self.settings_open = false;
                    self.new_page = Some(super::new_page::NewPage { folder: Some(folder), ..Default::default() });
                }
                Target::Settings(key) => {
                    ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), key));
                    self.settings_open = true;
                }
                Target::SearchMessages => self.ws.browser.search(query.trim(), waker(&ctx)),
            }
        }
        ctx.data_mut(|d| {
            d.insert_temp(open_id(), !close);
            d.insert_temp(query_id(), query);
            d.insert_temp(chosen_id(), chosen);
        });
    }
}
