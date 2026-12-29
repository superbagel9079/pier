//! Search: a field at the top of a card over the dimmed window, the results grouped
//! (open tabs, every project's saved conversations, recent folders, a few actions, settings pages), the keys at the
//! bottom. Opened from the rail's magnifier or Ctrl+K.

use super::style::Tip;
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
/// What the lit row does, to stay on it while others come above it.
fn lit_id() -> egui::Id {
    egui::Id::NULL.with("palette_lit")
}
/// Whether the conversations were listed since the palette opened.
fn listed_id() -> egui::Id {
    egui::Id::NULL.with("palette_listed")
}
fn field_id() -> egui::Id {
    egui::Id::NULL.with("palette_field")
}
/// The field that had the keyboard before: it gets it back when nothing is chosen.
fn from_id() -> egui::Id {
    egui::Id::NULL.with("palette_from")
}

pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false)
}

pub fn open(ctx: &egui::Context) {
    let from = ctx.memory(|m| m.focused());
    ctx.data_mut(|d| {
        d.insert_temp(from_id(), from);
        d.insert_temp(open_id(), true);
        d.insert_temp(query_id(), String::new());
        d.insert_temp(chosen_id(), 0usize);
        d.insert_temp(listed_id(), false);
    });
    ctx.memory_mut(|m| m.request_focus(field_id()));
}

#[derive(Clone, PartialEq)]
enum Target {
    Tab(usize),
    /// A conversation saved in a project's folder. `by_words`: found by the message search, not by its title.
    Saved {
        folder: PathBuf,
        file: PathBuf,
        by_words: bool,
    },
    Folder(PathBuf),
    Settings(&'static str),
    SearchMessages,
    Do(Action),
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    New,
    Close,
    Left,
    Right,
    Changes,
    Find,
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
        .take(if query.is_empty() { 8 } else { 30 });
    for l in saved {
        let s = &l.session;
        // Found by the message search: the words around the match, instead of when.
        let excerpt = found.and_then(|f| f.get(&s.path));
        let about = match excerpt {
            Some(excerpt) => pier::text::shorten(excerpt, 40),
            None => s.modified.elapsed().map(|d| ago(d.as_secs())).unwrap_or_default(),
        };
        out.push(Item {
            group: "Conversations",
            icon: icons::HISTORY,
            title: s.title.clone(),
            note: format!("{} · {about}", folder_name(&l.folder)),
            target: Target::Saved { folder: l.folder.clone(), file: s.path.clone(), by_words: excerpt.is_some() },
        });
    }
    for folder in &ws.folders() {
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
    // Once something is typed: the empty palette stays a list of places.
    if !query.is_empty() {
        let tab = ws.tabs.get(ws.active).filter(|_| !app.settings_open && app.new_page.is_none());
        let page = app.file_shown.is_some() || app.review.is_some();
        let close = tab.is_some_and(|t| page || !t.busy());
        let find = tab.is_some() && !page;
        let touched = |t: &pier::workspace::Tab| !super::info::touched(&t.folder, t.t.entries()).is_empty();
        let mut action = |possible: bool, icon, title: &str, note: &str, action| {
            if possible && hit(title) {
                out.push(Item { group: "Actions", icon, title: title.to_owned(), note: note.to_owned(), target: Target::Do(action) });
            }
        };
        action(true, icons::SQUARE_PEN, "New conversation", "Ctrl+T", Action::New);
        action(close, icons::X, "Close this tab", "Ctrl+W", Action::Close);
        action(!app.settings_open, icons::MESSAGE_SQUARE, "Show or hide the conversations", "", Action::Left);
        action(!app.settings_open && app.info_has_content(), icons::PANEL_RIGHT, "Show or hide the right side", "", Action::Right);
        action(hit("See the changes") && tab.is_some_and(touched), icons::FILE_DIFF, "See the changes", "", Action::Changes);
        action(find, icons::SEARCH, "Find in this conversation", "Ctrl+F", Action::Find);
    }
    for (key, title, icon) in super::settings_page::pages() {
        if hit(title) {
            out.push(Item { group: "Settings", icon, title: title.to_owned(), note: String::new(), target: Target::Settings(key) });
        }
    }
    if !query.is_empty() && (found.is_none() || ws.browser.searching) {
        let note = if ws.browser.searching { "searching…" } else { "in every project" };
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

/// A key of the footer, in a thin box.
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
            if is_open(&ctx) {
                ctx.data_mut(|d| d.insert_temp(open_id(), false));
            } else if !style::covered(&ctx) {
                open(&ctx);
            }
        }
        if !is_open(&ctx) {
            // Two frames after it closed: egui gives no focus under a dialog that was there a frame ago.
            if !style::covered(&ctx)
                && let Some(from) = ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(from_id())).flatten()
            {
                ctx.memory_mut(|m| m.request_focus(from));
            }
            return;
        }
        if !ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(listed_id()), true)) {
            self.ws.load_sessions(waker(&ctx));
        }
        let mut query: String = ctx.data(|d| d.get_temp(query_id())).unwrap_or_default();
        let mut chosen: usize = ctx.data(|d| d.get_temp(chosen_id())).unwrap_or(0);
        let wanted = query.trim().to_lowercase();
        let list = items(self, &wanted);
        let lit: Option<Target> = ctx.data(|d| d.get_temp(lit_id())).flatten();
        if chosen > 0
            && let Some(now) = list.iter().position(|item| Some(&item.target) == lit.as_ref())
        {
            chosen = now;
        }
        // Once Tab has gone on to a row, the keys are the row's.
        let typing = ctx.memory(|m| m.focused().is_none_or(|f| f == field_id()));
        let (down, up, enter) = if !typing {
            Default::default()
        } else {
            ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            })
        };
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
        let modal = super::motion::dialog(&ctx, egui::Id::NULL.with("palette"), Some(area), frame, |ui| {
            let width = WIDTH.min(ctx.content_rect().width() - 32.0);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            // The field: a magnifier and the text, no box of its own.
            ui.allocate_ui_with_layout(egui::vec2(width, 52.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(16.0);
                ui.add(style::image(icons::SEARCH, 18.0).tint(t.dim));
                ui.add_space(10.0);
                let edit = egui::TextEdit::singleline(&mut query)
                    .id(field_id())
                    .hint_text(
                        RichText::new("Search tabs, conversations, folders, actions, settings").size(style::text::LARGE).color(t.dim),
                    )
                    .font(egui::FontId::proportional(style::text::LARGE))
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(egui::Frame::NONE)
                    .desired_width(ui.available_width() - 16.0);
                let field = ui.add(edit);
                // egui measures a new dialog before it shows, and drops the focus asked for meanwhile.
                if ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                if field.changed() {
                    chosen = 0;
                    self.ws.browser.stop_search();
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
                        if r.gained_focus() {
                            chosen = i;
                            r.scroll_to_me(None);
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
                        let top = rect.center().y - title.size().y / 2.0;
                        let base = top + style::baseline(&title);
                        let cut = title.elided || note.elided;
                        ui.painter().galley(egui::pos2(rect.left() + 40.0, top), title, t.fg);
                        let at = egui::pos2(rect.right() - 12.0 - note.size().x, base - style::baseline(&note));
                        ui.painter().galley(at, note, t.dim);
                        style::focus_ring(ui, &r, rect);
                        let r = if cut { r.tip(format!("{}\n{}", item.title, item.note)) } else { r };
                        if r.clicked() {
                            picked = Some(i);
                        }
                    }
                    ui.add_space(6.0);
                });
            });
            style::hairline(ui);
            ui.allocate_ui_with_layout(egui::vec2(width, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(14.0);
                key(ui, "↑");
                key(ui, "↓");
                ui.label(RichText::new("choose").small().weak());
                ui.add_space(10.0);
                key(ui, "Enter");
                ui.label(RichText::new("open").small().weak());
                ui.add_space(10.0);
                key(ui, "Escape");
                ui.label(RichText::new("close").small().weak());
                // Not in a window too narrow for both sides.
                if ui.available_width() > 170.0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new("from anywhere").small().weak());
                        key(ui, "Ctrl+K");
                    });
                }
            });
        });
        let mut close = modal.should_close();
        if let Some(i) = picked {
            let target = list[i].target.clone();
            close = !matches!(target, Target::SearchMessages);
            if close {
                ctx.data_mut(|d| d.remove::<Option<egui::Id>>(from_id()));
            }
            match target {
                Target::Tab(i) => {
                    self.show_tab(i);
                }
                Target::Saved { folder, file, by_words } => {
                    self.ws.open(&folder, Launch::Resume(&file), waker(&ctx));
                    self.show_tab(self.ws.active);
                    if by_words && let Some(tab) = self.ws.active_tab() {
                        // The first match: the one the row's words come from.
                        super::search::open_with(&ctx, tab.id, query.trim(), 0);
                    }
                }
                Target::Folder(folder) => {
                    self.settings_open = false;
                    self.open_new_page(Some(folder));
                }
                Target::Settings(key) => {
                    ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), key));
                    self.settings_open = true;
                }
                Target::Do(action) => self.act(ui, action),
                Target::SearchMessages if self.ws.browser.searching => {}
                Target::SearchMessages => {
                    self.ws.browser.search(&query, waker(&ctx));
                    chosen = 0; // on what it finds
                }
            }
        }
        if close {
            ctx.request_repaint();
            self.ws.browser.stop_search();
        }
        ctx.data_mut(|d| {
            d.insert_temp(open_id(), !close);
            d.insert_temp(query_id(), query);
            d.insert_temp(chosen_id(), chosen);
            d.insert_temp(lit_id(), list.get(chosen).map(|item| item.target.clone()));
        });
    }

    fn act(&mut self, ui: &egui::Ui, action: Action) {
        let ctx = ui.ctx();
        let tab = self.ws.active_tab().map(|t| t.id);
        match action {
            Action::New => {
                self.settings_open = false;
                self.open_new_page(None);
            }
            Action::Close => self.close_shown(ctx),
            Action::Left => self.toggle_sidebar(),
            Action::Right => super::info::toggle(ui, ctx.content_rect().width() >= super::info::MIN_WINDOW),
            Action::Changes => tab.into_iter().for_each(|id| super::review::request(ctx, id)),
            Action::Find => tab.into_iter().for_each(|id| super::search::open(ctx, id)),
        }
    }
}

/// Three conversations saved in two projects, as listed from the disk.
#[cfg(test)]
pub(super) fn saved_samples() -> Vec<pier::workspace::Listed> {
    let ago = |hours: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600);
    [("Fix the RSS feed dates", "blog", 2), ("Add a login page", "api", 5), ("Why is the build slow", "blog", 30)]
        .map(|(title, project, hours)| pier::workspace::Listed {
            session: pier::pi::sessions::SavedSession {
                title: title.into(),
                last: String::new(),
                path: format!("{title}.jsonl").into(),
                modified: ago(hours),
                bytes: 0,
                parent: None,
            },
            folder: format!("C:/work/{project}").into(),
            canonical: None,
            title_lower: title.to_lowercase(),
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn the_lit_row_stays_lit_when_others_come_above_it() {
        let size = egui::vec2(1000.0, 700.0);
        let (mut h, app) = super::super::preview::harness_app(egui_kittest::Harness::builder(), 1.0, size, true, open, |app| {
            app.ws.recent = vec!["C:/work/blog".into(), "C:/work/api".into()];
            app.ws.browser.sessions = saved_samples();
        });
        let titles = ["Fix the RSS feed dates", "Add a login page", "Why is the build slow"];
        assert!(titles.iter().all(|t| h.query_by_label(t).is_some()), "of both projects");
        let newest = app.borrow_mut().ws.browser.sessions.remove(0);
        h.run_steps(2);
        h.key_press(egui::Key::ArrowDown); // on "Why is the build slow"
        h.run_steps(2);
        app.borrow_mut().ws.browser.sessions.insert(0, newest);
        h.run_steps(2);
        assert_eq!(h.ctx.data(|d| d.get_temp::<usize>(chosen_id())), Some(2));
    }
}
