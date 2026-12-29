//! Left side: the rail of icons, then the conversations grouped by folder (open ones, and the
//! active folder's saved sessions under them).

use super::style::Tip;
use super::{PierApp, ago, folder_name, icons, menu, pick_folder, style, waker};
use eframe::egui::{self, Color32, RichText};
use pier::projects::{Pin, Projects};
use pier::session::state::State;
use pier::workspace::{Browser, Launch, NAME_MAX};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct History {
    show_archived: bool,
    /// The session each open conversation's file was forked from (read once from its header).
    parents: HashMap<PathBuf, Option<PathBuf>>,
    /// Each unfolded project's saved conversations, with the tab count they were listed for: a tab opened or
    /// closed lists again.
    pub(super) lists: HashMap<PathBuf, (Browser, usize)>,
    /// The projects' order and folding, as the user left them (loaded on first use).
    pub(super) projects: Option<Projects>,
    /// The project whose mark brought the column over the page: unfolded there, however the user keeps it.
    peeked: Option<PathBuf>,
    /// The active conversation's folder last frame: a conversation started elsewhere unfolds its project.
    active_folder: Option<PathBuf>,
    /// The list was drawn once: the conversations Pier starts with do not unfold their projects.
    started: bool,
    /// The project taken by the pointer to a new place among the others.
    dragging: Option<ProjectLift>,
    /// A saved conversation whose Delete waits for the user's confirmation: its file and its title.
    pub(super) deleting: Option<(PathBuf, String)>,
    /// Why the last Delete (or the last discard of a copy) failed, shown under the list until the next one.
    pub(super) delete_error: Option<String>,
}

impl History {
    /// The conversations saved for the project `folder`, those of its copies among them, listed again in the background
    /// when how many are open changes.
    fn saved_list(&mut self, ctx: &egui::Context, folder: &Path, ws: &pier::workspace::Workspace) -> &Browser {
        let tabs = ws.tabs.len();
        let (list, loaded_for) = self.lists.entry(folder.to_path_buf()).or_insert_with(|| (Browser::default(), usize::MAX));
        if *loaded_for != tabs {
            *loaded_for = tabs;
            list.load(ws.places(folder), waker(ctx));
        }
        list.poll();
        list
    }
}

/// A project taken by the pointer: it follows it, and the others move apart where it would land.
pub(super) struct ProjectLift {
    folder: PathBuf,
    ghost: super::panes::Ghost,
    /// Where it lands: before this project, or last.
    before: Option<PathBuf>,
    /// The other projects' middles as they would be without the room opened for it, last frame.
    middles: Vec<(PathBuf, f32)>,
    /// Taken from the folded column's marks, not from the list.
    rail: bool,
}

/// The room a held project would land in, opening between the others as it moves.
struct Room {
    /// The project held and where it would land, when it is held from this list.
    held: Option<(PathBuf, Option<PathBuf>)>,
    /// A project held, or settling: the rooms move.
    moving: bool,
    rail: bool,
    /// The room's height: a row's.
    height: f32,
    /// The room opened so far down the list.
    opened: f32,
    /// Where the room for it starts.
    top: Option<f32>,
}

impl Room {
    fn new(lift: Option<&ProjectLift>, rail: bool, height: f32) -> Self {
        let mine = lift.filter(|l| l.rail == rail);
        let held = mine.filter(|l| !l.ghost.is_dropped()).map(|l| (l.folder.clone(), l.before.clone()));
        Self { held, moving: mine.is_some(), rail, height, opened: 0.0, top: None }
    }

    /// Whether `folder` is the one held: it is not in the list meanwhile.
    fn holds(&self, folder: &PathBuf) -> bool {
        self.held.as_ref().is_some_and(|(f, _)| f == folder)
    }

    /// The room before `at` (None: after the last one), as wide open as it is by now.
    fn before(&mut self, ui: &mut egui::Ui, at: Option<&PathBuf>) {
        if !self.moving {
            return;
        }
        let here = self.held.as_ref().is_some_and(|(_, before)| before.as_ref() == at);
        if here {
            self.top = Some(ui.cursor().top());
        }
        let space = super::motion::glide(ui.ctx(), gap_id(at, self.rail), if here { self.height } else { 0.0 }, super::motion::MOVE);
        if space > 0.0 {
            ui.add_space(space);
            self.opened += space;
        }
    }
}

/// What the pointer on the folded rail has brought: see `PierApp::peek`.
#[derive(Clone, Default)]
struct Peek {
    /// The project whose list shows (empty: the whole column), and its mark in the rail.
    open: Option<(PathBuf, egui::Rect)>,
    /// The project the pointer is on, and since when.
    wants: Option<(PathBuf, f64)>,
    /// When the pointer was last on it.
    left: f64,
    /// Nothing comes until the pointer has left the mark: it was just clicked.
    blocked: bool,
}

impl Peek {
    fn id() -> egui::Id {
        egui::Id::NULL.with("rail peek")
    }

    fn kept(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(Self::id())).unwrap_or_default()
    }

    fn keep(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(Self::id(), self));
    }
}

/// Below this window width the column only shows when asked for, from the rail.
pub const MIN_WINDOW: f32 = 760.0;
/// Saved sessions shown before "N more".
const FIRST_SAVED: usize = 5;
/// A row of the list.
const ROW: f32 = 32.0;
/// A project's row: a heading over its conversations, lower and quieter than them.
const HEAD: f32 = 28.0;
/// From a row's edge to its text: the column's title, a project's mark and the conversations' titles start there.
const EDGE: f32 = 12.0;
/// A project's mark, and the gap after it.
const MARK: f32 = 14.0;
const MARK_GAP: f32 = 7.0;
/// Where a project's name starts, after its mark.
const NAME: f32 = EDGE + MARK + MARK_GAP;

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

/// A list row (a conversation, a saved session): its title at the column's edge, `end` at the right; a hovered row that
/// can close shows ×. Returns the row's response, whether × was clicked and whether the title is cut short.
fn row(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    // The title, and dimmer after it a detail ("" for none).
    (title, detail): (&str, &str),
    color: Color32,
    selected: bool,
    end: End,
    // Whether it has a close button, and whether it is a fork (drawn under the conversation it came from).
    (closable, fork): (bool, Fork),
) -> (egui::Response, bool, bool) {
    let t = style::theme(ui);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, selected, title));
    style::focus_ring(ui, &response, rect);
    let hovered = ui.rect_contains_pointer(rect);
    let lit = style::hover_fade(ui, &response, hovered);
    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), egui::vec2(22.0, 22.0));
    let close_id = ui.make_persistent_id(("close", id));
    // For the keyboard too: under Tab as under the pointer.
    let reached = hovered || response.has_focus() || ui.memory(|m| m.has_focus(close_id));
    let close = (closable && reached).then(|| ui.interact(close_rect, close_id, egui::Sense::click()));
    let mut cut = false;
    if ui.is_rect_visible(rect) {
        let r = style::radius(ui);
        if selected {
            ui.painter().rect_filled(rect, r, t.tint(t.accent, 0.10));
        } else if lit > 0.0 {
            ui.painter().rect_filled(rect, r, t.wash(0.05 * lit));
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let small = egui::TextStyle::Small.resolve(ui.style());
        // The title is centred; the smaller texts after it (what Pi said, how long ago) sit on its baseline.
        let line = ui.painter().layout_no_wrap("A".into(), font.clone(), color);
        let base = rect.center().y - line.size().y / 2.0 + baseline(&line);
        let on_base = |g: &egui::Galley| base - baseline(g);
        let mut right = rect.right() - 10.0;
        if let Some(close) = &close {
            close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
            if close.hovered() {
                ui.painter().rect_filled(close_rect, r, t.wash(0.10));
            }
            style::paint_icon(ui, icons::X, close_rect, 14.0, if close.hovered() { t.fg } else { t.dim });
            style::focus_ring(ui, close, close_rect);
            right = close_rect.left() - 4.0;
        } else {
            match end {
                End::None => {}
                End::Text(text, c) => {
                    // A long folder leaves the title its room.
                    let most = rect.width() * 0.4;
                    let g = style::faded(ui, &text, small.clone(), c, most);
                    right -= g.size().x.min(most);
                    ui.painter().galley(egui::pos2(right, on_base(&g)), g, c);
                    right -= 8.0;
                }
                End::Dot(c) => {
                    ui.painter().circle_filled(egui::pos2(right - 3.0, rect.center().y), 3.5, c);
                    right -= 14.0;
                }
                End::Working => {
                    let spot = egui::Rect::from_center_size(egui::pos2(right - 6.0, rect.center().y), egui::vec2(14.0, 14.0));
                    style::spinner(ui, spot, 13.0, t.dim);
                    right -= 20.0;
                }
            }
        }
        let mut left = rect.left() + EDGE;
        // A fork: an elbow from the row above (the conversation it came from) and a branch, then its title.
        if fork != Fork::No {
            let (x, y) = (left + 2.0, rect.center().y);
            if fork == Fork::Under {
                let stroke = egui::Stroke::new(1.0, t.dim.gamma_multiply(0.6));
                ui.painter().line_segment([egui::pos2(x, rect.top() + 3.0), egui::pos2(x, y)], stroke);
                ui.painter().line_segment([egui::pos2(x, y), egui::pos2(x + 6.0, y)], stroke);
            }
            let icon = egui::Rect::from_center_size(egui::pos2(x + 16.0, y), egui::vec2(12.0, 12.0));
            style::paint_icon(ui, icons::GIT_BRANCH, icon, 12.0, t.dim);
            left = x + 26.0;
        }
        let g = style::faded(ui, title, font, color, right - left);
        let used = g.size().x;
        cut = used > right - left;
        ui.painter().galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, color);
        // After the title, dimmer, what Pi last said: the room a short title leaves says which one it is.
        let room = right - (left + used + 8.0);
        if !detail.is_empty() && room > 40.0 {
            let d = style::faded(ui, detail, small, t.dim.gamma_multiply(0.85), room);
            ui.painter().galley(egui::pos2(left + used + 8.0, on_base(&d)), d, t.dim);
        }
    }
    let closed = close.is_some_and(|c| c.clicked());
    (response, closed, cut)
}

/// A row's help: its whole title first when the row cuts it short.
fn help(cut: bool, title: &str, more: &str) -> String {
    if cut { format!("{title}\n{more}") } else { more.to_owned() }
}

use style::baseline;

impl PierApp {
    /// What waits for the user, under the rail's icon: what Pi asks, then the runs that ended out of sight (the dots of the
    /// conversations). The conversation chosen.
    fn inbox(&self, ui: &egui::Ui, button: egui::Response) -> Option<usize> {
        let mut go = None;
        super::menu::under(ui, button, |ui| {
            ui.set_width(380.0);
            let mut row = |ui: &mut egui::Ui, i: usize, words: &str| {
                let title = pier::text::shorten(&self.ws.tabs[i].title(), 24);
                if super::menu::Item::new(&pier::text::shorten(words, 44)).mark(&self.ws.tabs[i].folder).note(&title).show(ui).clicked() {
                    go = Some(i);
                    ui.close();
                }
            };
            let tabs = || self.ws.tabs.iter().enumerate();
            let asks: Vec<(usize, String)> =
                tabs().filter_map(|(i, t)| Some((i, super::approvals::question(t.t.approvals().front()?)))).collect();
            let ended: Vec<usize> = tabs().filter(|(_, t)| t.unread && t.t.approvals().is_empty()).map(|(i, _)| i).collect();
            super::menu::heading(ui, "Waiting for you");
            for (i, asked) in &asks {
                row(ui, *i, asked);
            }
            if asks.is_empty() {
                super::menu::note(ui, "Pi asks nothing for now.");
            }
            if !ended.is_empty() {
                super::menu::heading(ui, "Finished");
                for i in ended {
                    row(ui, i, "Pi has finished");
                }
            }
        });
        go
    }

    /// The rail: New conversation, Conversations, Search, Waiting for you (with its count); Settings at the bottom.
    pub(super) fn rail(&mut self, ui: &mut egui::Ui, sidebar_shown: bool) {
        let frame = style::clear(egui::Margin::symmetric(8, 6));
        let rail = egui::Panel::left("rail").resizable(false).exact_size(44.0).frame(frame).show_separator_line(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            if style::icon_button(ui, icons::SQUARE_PEN, "New conversation (Ctrl+T)", false).clicked() {
                self.open_new_page(None);
            }
            let list = style::icon_button(ui, icons::MESSAGE_SQUARE, "Conversations", sidebar_shown);
            let k = super::motion::toggle(ui.ctx(), list.id.with("bar"), sidebar_shown, super::motion::SHOW);
            if k > 0.0 {
                let at = egui::pos2(ui.max_rect().left() - 7.0, list.rect.center().y);
                let bar = egui::Rect::from_center_size(at, egui::vec2(2.0, 20.0 * k));
                ui.painter().rect_filled(bar, 0, style::theme(ui).fg);
            }
            if list.clicked() {
                self.toggle_sidebar();
                // Just folded, with the pointer still there: the column does not come straight back.
                Peek { blocked: true, ..Default::default() }.keep(ui.ctx());
            }
            if style::icon_button(ui, icons::SEARCH, "Search (Ctrl+K)", false).clicked() {
                super::palette::open(ui.ctx());
            }
            let waiting = self.ws.waiting_approvals();
            let inbox = style::icon_button(ui, icons::INBOX, "Waiting for you", false);
            style::badge(ui, inbox.rect, waiting);
            if let Some(i) = self.inbox(ui, inbox) {
                self.show_tab(i);
            }
            let bottom = ui.max_rect().bottom() - 28.0 - 16.0;
            if !sidebar_shown {
                let mut under = self.rail_projects(ui, bottom);
                if self.settings.peek_column {
                    // One column, whatever the pointer is on; the project it is on unfolded.
                    if let Some((folder, _)) = &under {
                        self.history.peeked = Some(folder.clone());
                    }
                    under = under.map(|(_, rect)| rect).or(list.hovered().then_some(list.rect)).map(|rect| (PathBuf::new(), rect));
                }
                self.peek(ui, under);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if style::icon_button(ui, icons::SETTINGS, "Settings (Ctrl+,)", false).clicked() {
                    self.settings_open = true;
                }
            });
        });
        style::hairline_right(ui, rail.response.rect);
    }

    /// Whether a folder is listed (in the list, and as a mark in the rail): every project is; "No folder" only when it
    /// has a conversation, one open or one saved and not archived (its saved list loads for this).
    fn listed(&mut self, ctx: &egui::Context, folder: &Path) -> bool {
        if !pier::recent::is_no_folder(folder) || self.ws.tabs.iter().any(|t| pier::recent::same(&t.folder, folder)) {
            return true;
        }
        let list = self.history.saved_list(ctx, folder, &self.ws);
        list.sessions.iter().any(|s| !self.ws.archive.contains(&s.session.path))
    }

    /// The list folded: the projects, as the list has them, as marks under the rail's buttons (as many as fit above
    /// `bottom`). A click goes to the project's conversation (the one shown last), or starts one in a project with
    /// none open; the active one has a bar.
    /// Returns the mark under the pointer and its project.
    fn rail_projects(&mut self, ui: &mut egui::Ui, bottom: f32) -> Option<(PathBuf, egui::Rect)> {
        let mut present = self.ws.folders();
        present.retain(|folder| self.listed(ui.ctx(), folder));
        if present.is_empty() {
            return None;
        }
        let projects = self.history.projects.get_or_insert_with(|| Projects::load_folded(pier::projects::path()));
        let folders = projects.arrange(&present);
        let t = style::theme(ui);
        // A line between the buttons and the projects.
        let y = ui.cursor().top() + 2.0;
        ui.painter().hline(ui.max_rect().x_range().shrink(4.0), y, egui::Stroke::new(1.0, t.line));
        ui.add_space(12.0);
        let active = self.ws.active_project();
        // Each project's conversation shown last, kept by id: a click on the project goes back to it.
        let last_id = |folder: &Path| egui::Id::NULL.with(("rail last tab", folder.to_string_lossy().to_lowercase()));
        if let Some(tab) = self.ws.tabs.get(self.ws.active) {
            let (id, tab_id) = (last_id(&pier::git::project_of(&tab.folder)), tab.id);
            ui.data_mut(|d| d.insert_temp(id, tab_id));
        }
        let (mut go, mut start) = (None, None);
        let mut under = None;
        // Taken by the pointer, a mark moves among the others, as a project does in the list.
        let mut room = Room::new(self.history.dragging.as_ref(), true, 28.0 + ui.spacing().item_spacing.y);
        let mut middles = Vec::new();
        for folder in &folders {
            if room.holds(folder) {
                continue;
            }
            if ui.cursor().top() + 28.0 > bottom {
                break;
            }
            room.before(ui, Some(folder));
            let (rect, r) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click_and_drag());
            middles.push((folder.clone(), rect.center().y - room.opened));
            if r.drag_started()
                && let Some(at) = r.interact_pointer_pos()
            {
                let next = folders.iter().skip_while(|f| *f != folder).nth(1).cloned();
                let ghost = super::panes::Ghost::lift(rect, at, rect.size());
                self.history.dragging = Some(ProjectLift { folder: folder.clone(), ghost, before: next, middles: Vec::new(), rail: true });
            }
            let tabs = self.ws.tabs_of(folder);
            let name = if pier::recent::is_no_folder(folder) { "No folder".to_owned() } else { super::folder_name(folder) };
            let count = tabs.len();
            // Its conversations show beside it (`peek`): no help over them, its words are for screen readers.
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            let label = match count {
                0 => format!("{name}, start a conversation"),
                1 => format!("{name}, 1 conversation open"),
                n => format!("{name}, {n} conversations open"),
            };
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            if r.hovered() {
                under = Some((folder.clone(), rect));
            }
            let on = match &self.new_page {
                Some(page) => page.folder.as_ref().is_some_and(|f| pier::recent::same(f, folder)),
                None => active.as_ref().is_some_and(|a| pier::recent::same(a, folder)),
            };
            style::focus_ring(ui, &r, rect);
            let lit = style::hover_fade(ui, &r, r.hovered());
            if lit > 0.0 {
                ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.08 * lit));
            }
            if on {
                let bar = egui::Rect::from_min_size(egui::pos2(ui.max_rect().left() - 8.0, rect.top() + 4.0), egui::vec2(2.0, 20.0));
                ui.painter().rect_filled(bar, 0, t.fg);
            }
            let mark = egui::Rect::from_center_size(rect.center(), egui::vec2(18.0, 18.0));
            if pier::recent::is_no_folder(folder) {
                style::paint_icon(ui, icons::MESSAGE_SQUARE, mark, 16.0, if on { t.fg } else { t.dim });
            } else {
                style::paint_folder_mark(ui.painter(), mark, folder, style::radius(ui).min(4));
            }
            // Something waits for you there: the attention dot, as on the tabs.
            if tabs.iter().any(|&i| !self.ws.tabs[i].t.approvals().is_empty()) {
                ui.painter().circle_filled(egui::pos2(mark.right(), mark.top()), 3.5, t.yellow);
            }
            if r.clicked() {
                // The conversation of the project shown last, or its first.
                let last: Option<u64> = ui.data(|d| d.get_temp(last_id(folder)));
                go = tabs.iter().copied().find(|&i| Some(self.ws.tabs[i].id) == last).or_else(|| tabs.first().copied());
                if tabs.is_empty() {
                    start = Some(folder.clone());
                }
            }
        }
        if ui.cursor().top() + 28.0 <= bottom {
            room.before(ui, None);
        }
        self.drop_project(ui, middles, room.top, true);
        if let Some(i) = go {
            self.show_tab(i);
        } else if let Some(folder) = start {
            self.open_new_page(Some(folder));
        }
        under
    }

    /// The column folded: the conversations of the project `under` the pointer beside its mark, or the whole column over
    /// the page (setting). They come after a moment, so a pointer passing by opens nothing, and go a moment after it
    /// has left them.
    fn peek(&mut self, ui: &mut egui::Ui, under: Option<(PathBuf, egui::Rect)>) {
        const COMES: f64 = 0.25;
        const GOES: f64 = 0.3;
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let soon = |secs: f64| ctx.request_repaint_after(std::time::Duration::from_secs_f64(secs.max(0.0) + 0.01));
        let mut p = Peek::kept(&ctx);
        if self.history.dragging.as_ref().is_some_and(|d| d.rail) {
            p = Peek { blocked: true, ..Default::default() };
        }
        match &under {
            None => (p.blocked, p.wants) = (false, None),
            Some(_) if p.blocked => {}
            // Open already: from one mark to the next at once.
            Some(at) if p.open.is_some() => p.open = Some(at.clone()),
            Some(at) => {
                let since = p.wants.as_ref().filter(|(f, _)| *f == at.0).map_or(now, |(_, since)| *since);
                p.wants = Some((at.0.clone(), since));
                if now - since >= COMES {
                    (p.open, p.left) = (Some(at.clone()), now);
                } else {
                    soon(COMES - (now - since));
                }
            }
        }
        if let Some((folder, mark)) = p.open.clone() {
            let state = |app: &Self| (app.ws.tabs.get(app.ws.active).map(|t| t.id), app.new_page.is_some(), app.sidebar_shown());
            let before = state(self);
            let (rect, chosen) =
                if self.settings.peek_column { (self.peek_column(ui), false) } else { self.peek_list(&ctx, &folder, mark) };
            let way = egui::Rect::from_x_y_ranges(mark.left()..=rect.left(), mark.y_range());
            let near = ctx.pointer_hover_pos().is_some_and(|q| rect.expand(10.0).contains(q) || way.contains(q));
            // A menu of a row's, the question before a deletion, a project being moved: the list stays under them.
            let busy = egui::Popup::is_any_open(&ctx) || self.history.deleting.is_some() || self.history.dragging.is_some();
            if chosen || state(self) != before {
                p = Peek { blocked: under.is_some(), ..Default::default() };
            } else if under.is_some() || near || busy {
                p.left = now;
            } else if now - p.left >= GOES || ctx.input(|i| i.pointer.any_pressed()) {
                p.open = None;
            } else {
                soon(GOES - (now - p.left));
            }
        }
        if p.open.is_none() && under.is_none() {
            self.history.peeked = None;
        }
        if p.open.is_none() {
            super::motion::place(&ctx, Peek::id().with("slide"), 0.0);
        }
        if p.open.is_none() || !self.settings.peek_column {
            self.delete_confirm(ui); // the column asks it itself
        }
        p.keep(&ctx);
    }

    /// `folder`'s conversations beside its `mark` in the rail: its name and +, then what the column has under it.
    /// Returns where it is, and whether a conversation was chosen in it.
    fn peek_list(&mut self, ctx: &egui::Context, folder: &PathBuf, mark: egui::Rect) -> (egui::Rect, bool) {
        let (mut select, mut close, mut rename, mut start) = (None, None, None, false);
        let window = ctx.content_rect();
        // It comes out from its mark.
        let k = super::motion::glide(ctx, Peek::id().with("slide"), 1.0, super::motion::SHOW);
        let area = egui::Area::new(Peek::id().with("list"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(mark.right() + 14.0 - 8.0 * (1.0 - k), mark.top() - 6.0))
            .constrain_to(window.shrink(8.0));
        let shown = area.show(ctx, |ui| {
            style::floating(ctx).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                ui.set_width(268.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let t = style::theme(ui);
                ui.allocate_ui_with_layout(egui::vec2(268.0, HEAD), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let name = folder_name(folder);
                    start = style::icon_button(ui, icons::PLUS, &format!("New conversation in {name}"), false).clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(EDGE);
                        ui.add(egui::Label::new(RichText::new(name).small().color(t.dim)).truncate());
                    });
                });
                let most = (window.height() - 80.0).min(420.0);
                super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(most), [false, true], |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.folder_contents(ui, folder, (&mut select, &mut close, &mut rename));
                });
            });
        });
        super::motion::leaves(ctx, shown.response.layer_id);
        let chosen = select.is_some() || start;
        if let Some((i, name)) = rename {
            self.ws.tabs[i].rename(&name);
        }
        if let Some(i) = select {
            self.show_tab(i);
        }
        if start {
            self.open_new_page(Some(folder.clone()));
        }
        if let Some(i) = close {
            self.close_tab(ctx, i);
        }
        (shown.response.rect, chosen)
    }

    /// The whole column, slid over the page beside the rail. Returns where it is.
    fn peek_column(&mut self, ui: &egui::Ui) -> egui::Rect {
        const WIDTH: f32 = 244.0;
        let ctx = ui.ctx().clone();
        let window = ctx.content_rect();
        let k = super::motion::glide(&ctx, Peek::id().with("slide"), 1.0, super::motion::SHOW);
        let left = ui.max_rect().right() + 8.0;
        let top = ui.max_rect().top() - 6.0 - window.top();
        let area = egui::Area::new(Peek::id().with("column"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(left - 24.0 * (1.0 - k), window.top()))
            .constrain(false);
        let shown = area.show(&ctx, |ui| {
            ui.multiply_opacity(k);
            style::floating(&ctx).corner_radius(0).inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| {
                ui.set_width(WIDTH - 16.0);
                ui.set_height(window.height());
                ui.add_space(top); // its title where the column's is
                self.conversations(ui, true);
            });
        });
        super::motion::leaves(&ctx, shown.response.layer_id);
        shown.response.rect
    }

    /// The column beside the page, sliding in and out from the rail.
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui, mut shown: bool) {
        let frame = style::clear(egui::Margin { left: 8, right: 8, top: 0, bottom: 0 });
        let column = egui::Panel::left("conversations").resizable(true).drag_to_open(false).default_size(236.0).size_range(200.0..=420.0);
        // `shown` is this frame's own: dragging the edge resizes the column, only its button hides it.
        column.frame(frame).show_collapsible(ui, &mut shown, |ui| self.conversations(ui, false));
    }

    /// The column's contents: its head, the search, the list; "Keeping the PC awake" at the bottom while it is.
    /// `over`: shown over the page for a moment, with a pin to keep it.
    pub(super) fn conversations(&mut self, ui: &mut egui::Ui, over: bool) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(EDGE);
            ui.label(style::strong("Conversations"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if over && style::icon_button(ui, icons::PIN, "Keep the conversations open", false).clicked() {
                    self.toggle_sidebar();
                    self.history.peeked = None;
                }
                self.archived_button(ui);
                if style::icon_button(ui, icons::PLUS, "Open a folder…", false).clicked()
                    && let Some(folder) = pick_folder()
                {
                    self.ws.open(&folder, Launch::New, waker(ui.ctx()));
                    self.leave_new_page();
                }
            });
        });
        if self.awake.is_on() {
            egui::Panel::bottom("sidebar_bottom").frame(egui::Frame::NONE).show_separator_line(true).show(ui, |ui| {
                // One row, lit under the pointer as the list's rows are; its help opens above it.
                ui.add_space(4.0);
                let height = 30.0;
                let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
                let rect = rect.shrink2(egui::vec2(EDGE / 2.0, 0.0));
                let t = style::theme(ui);
                let lit = style::hover_fade(ui, &r, r.hovered());
                if lit > 0.0 {
                    ui.painter().rect_filled(rect, style::radius(ui).min(6), t.wash(0.06 * lit));
                }
                let color = style::mix(t.dim, t.fg, lit);
                let icon =
                    egui::Rect::from_center_size(egui::pos2(rect.left() + EDGE / 2.0 + 7.0, rect.center().y), egui::vec2(14.0, 14.0));
                style::paint_icon(ui, icons::ZAP, icon, 14.0, color);
                let font = egui::TextStyle::Body.resolve(ui.style());
                ui.painter().text(
                    egui::pos2(icon.right() + 8.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Keeping the PC awake",
                    font,
                    color,
                );
                r.tip("Keeping the PC awake\nA run is in progress: Windows will not sleep until it ends.");
                ui.add_space(4.0);
            });
        }
        super::style::scrolled(ui, egui::ScrollArea::vertical().auto_shrink(false), [false, true], |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            self.folders(ui);
            if let Some(e) = self.history.delete_error.as_ref().or(self.ws.browser.error.as_ref()) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(EDGE);
                    ui.add(egui::Label::new(RichText::new(e).small().color(style::theme(ui).red)).wrap());
                });
            }
        });
        self.delete_confirm(ui);
    }

    /// Asks before a saved conversation's file goes to the Recycle Bin.
    fn delete_confirm(&mut self, ui: &egui::Ui) {
        let Some((path, title)) = self.history.deleting.clone() else { return };
        let id = egui::Id::NULL.with("delete_saved");
        // Neither the Enter that chose Delete… in the menu, at this same frame, nor that one held down.
        let asked = ui.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(egui::Order::Foreground, id)));
        let pressed = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, .. });
        let enter = asked && ui.input(|i| i.events.iter().any(pressed));
        let answer = style::ask(
            ui,
            id,
            format!("Delete \"{title}\"?"),
            |ui| {
                ui.label(RichText::new("It goes to the Recycle Bin. You can restore it from there.").weak());
            },
            |ui, answer| {
                if ui.add(style::danger(ui, "Delete")).clicked() || enter {
                    *answer = Some(true);
                }
                if ui.add(style::button(ui, "Cancel")).clicked() {
                    *answer = Some(false);
                }
            },
            false,
        );
        let Some(delete) = answer else { return };
        self.history.deleting = None;
        if delete {
            let held = std::fs::canonicalize(&path)
                .and_then(|file| pier::pi::sessions::hold(&pier::pi::sessions::holds(), &file))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock);
            self.history.delete_error = if held {
                Some("Not deleted: it is open in another Pier window.".into())
            } else {
                pier::pi::sessions::to_recycle_bin(&path).err().map(|e| format!("Not deleted: {e}"))
            };
            if self.history.delete_error.is_none() {
                self.ws.set_archived(&path, false);
            }
            self.history.lists.clear(); // list again
        }
    }

    /// Shows the archived conversations in the list, or hides them: nothing while there are none.
    fn archived_button(&mut self, ui: &mut egui::Ui) {
        let (shown, archived) = (self.history.show_archived, self.ws.archive.len());
        if archived == 0 && !shown {
            return;
        }
        let hint =
            if shown { "Hide the archived conversations".to_owned() } else { format!("Show the archived conversations ({archived})") };
        if style::icon_button(ui, icons::ARCHIVE, &hint, shown).clicked() {
            self.history.show_archived = !shown;
        }
    }

    /// The last conversation saved for `folder`: its file, its title and when. `None` while the list is read.
    pub(super) fn last_saved(&mut self, ctx: &egui::Context, folder: &Path) -> Option<Option<Last>> {
        let list = self.history.saved_list(ctx, folder, &self.ws);
        if list.loading && list.sessions.is_empty() {
            return None;
        }
        let last = list.sessions.iter().find(|l| !self.ws.archive.contains(&l.session.path));
        Some(last.map(|l| Last {
            tab: self.ws.tabs.iter().position(|t| l.canonical.is_some() && t.canonical_file() == l.canonical.as_ref()),
            folder: l.folder.clone(),
            file: l.session.path.clone(),
            title: l.session.title.clone(),
            when: l.session.modified.elapsed().map(|d| short_ago(&ago(d.as_secs())).to_owned()).unwrap_or_default(),
        }))
    }

    /// Each folder of the open conversations: its row (fold, mark, name; + on hover), then its conversations.
    fn folders(&mut self, ui: &mut egui::Ui) {
        let mut present = self.ws.folders();
        present.retain(|folder| self.listed(ui.ctx(), folder));
        if present.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(EDGE);
                ui.weak("No conversation yet.");
            });
            return;
        }
        self.history.projects.get_or_insert_with(|| Projects::load_folded(pier::projects::path()));
        self.pinned(ui);
        let projects = self.history.projects.as_mut().expect("loaded above");
        // A conversation just started or picked in a folded project: unfold it, so it is in sight.
        let active = self.ws.active_project();
        if active != self.history.active_folder {
            if let Some(f) = &active
                && self.history.started
            {
                projects.set_open(f, true);
            }
            // The first conversation leaves the list folded; later ones unfold theirs.
            self.history.started |= active.is_some();
            self.history.active_folder = active;
        }
        // In the user's order: opening or closing a conversation moves nothing.
        let folders = projects.arrange(&present);
        let (mut select, mut close, mut start_in, mut rename) = (None, None, None, None);
        let mut remove: Option<PathBuf> = None;
        // While a project is held: it is not in the list, and the room where it would land opens.
        let mut room = Room::new(self.history.dragging.as_ref(), false, HEAD);
        let mut middles = Vec::new();
        for folder in &folders {
            if room.holds(folder) {
                continue;
            }
            room.before(ui, Some(folder));
            let projects = self.history.projects.as_mut().expect("loaded above");
            // Folded until the user unfolds it (Pier starts with every project folded).
            let peeked = self.history.peeked.as_ref().is_some_and(|p| pier::recent::same(p, folder));
            let open = peeked || projects.open_state(folder).unwrap_or(false);
            let top = ui.cursor().top();
            let (head, new_in) = folder_row(ui, folder, open);
            // Right-click: its page in the settings (name, icon, colour, what Pi is told there, Remove).
            if !pier::recent::is_no_folder(folder) {
                let open_here = self.ws.tabs_of(folder).len();
                super::menu::context(ui, &head, 210.0, |ui| {
                    if super::menu::Item::new("Edit project…").icon(icons::SETTINGS).show(ui).clicked() {
                        super::projects_page::edit(ui.ctx(), folder);
                        ui.close();
                    }
                    super::menu::separator(ui);
                    // Out of Pier's lists, on a second click; armed only while this menu stays open.
                    let armed_id = egui::Id::NULL.with(("remove project armed", folder));
                    let frame = ui.ctx().cumulative_frame_nr();
                    let armed = ui.data(|d| d.get_temp::<u64>(armed_id)).is_some_and(|at| at + 1 >= frame);
                    if open_here > 0 {
                        let conversations = pier::text::count(open_here, "open conversation");
                        super::menu::note(ui, &format!("To remove it, close its {conversations} first."));
                    } else if armed {
                        ui.data_mut(|d| d.insert_temp(armed_id, frame));
                        if super::menu::Item::new("Click again to remove").icon(icons::TRASH).danger().show(ui).clicked() {
                            remove = Some(folder.clone());
                            ui.data_mut(|d| d.remove::<u64>(armed_id));
                            ui.close();
                        }
                        super::menu::note(ui, "Its files and Pi's conversations stay on disk.");
                    } else if super::menu::Item::new("Remove from Pier…").icon(icons::TRASH).danger().show(ui).clicked() {
                        ui.data_mut(|d| d.insert_temp(armed_id, frame));
                    }
                });
            }
            if new_in {
                start_in = Some(folder.clone());
            } else if head.clicked() {
                projects.set_open(folder, !open);
                if peeked {
                    self.history.peeked = None;
                }
            }
            // Taken by its row to a new place among the projects: room opens where it was.
            if head.drag_started()
                && let Some(at) = head.interact_pointer_pos()
            {
                let next = folders.iter().skip_while(|f| *f != folder).nth(1).cloned();
                let ghost = super::panes::Ghost::lift(head.rect, at, head.rect.size());
                self.history.dragging = Some(ProjectLift { folder: folder.clone(), ghost, before: next, middles: Vec::new(), rail: false });
            }
            // Its conversations unfold under it, and make room for the saved ones once they are read, or all shown.
            let k = super::motion::section(ui, egui::Id::NULL.with(("project open", folder)), open, true, |ui| {
                self.folder_contents(ui, folder, (&mut select, &mut close, &mut rename));
            });
            if k > 0.0 {
                ui.add_space(style::space::L * k);
            }
            middles.push((folder.clone(), (top + ui.cursor().top()) / 2.0 - room.opened));
        }
        room.before(ui, None);
        self.drop_project(ui, middles, room.top, false);
        if let Some(i) = select {
            self.show_tab(i);
        }
        if let Some((i, name)) = rename {
            self.ws.tabs[i].rename(&name);
        }
        if let Some(i) = close {
            self.close_tab(ui.ctx(), i);
        }
        if let Some(folder) = remove {
            self.remove_project(&folder);
        }
        if let Some(folder) = start_in {
            self.open_new_page(Some(folder));
        }
    }

    /// While a project is held: it follows the pointer, and lands before the first project whose middle is below its
    /// own; let go, it moves there and settles into the room opened for it.
    fn drop_project(&mut self, ui: &mut egui::Ui, middles: Vec<(PathBuf, f32)>, gap_top: Option<f32>, rail: bool) {
        let Some(lift) = self.history.dragging.as_mut().filter(|l| l.rail == rail) else { return };
        let ctx = ui.ctx().clone();
        let (down, pointer) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        if !lift.ghost.is_dropped() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            let y = lift.ghost.rect().center().y;
            // Its first frame has no list without it yet: it lands where it was taken from until then.
            if !lift.middles.is_empty() {
                lift.before = lift.middles.iter().find(|(_, m)| y < *m).map(|(f, _)| f.clone());
            }
            lift.middles = middles.into_iter().filter(|(f, _)| *f != lift.folder).collect();
            if !down {
                if let Some(projects) = self.history.projects.as_mut() {
                    projects.move_before(&lift.folder, lift.before.as_deref());
                }
                let to = egui::pos2(ui.max_rect().left(), gap_top.unwrap_or(lift.ghost.rect().top()));
                lift.ghost.drop_at(&ctx, to);
            }
        }
        let t = style::theme(ui);
        match lift.ghost.step(&ctx, pointer) {
            Some(alpha) => {
                let rect = lift.ghost.rect();
                let folder = lift.folder.clone();
                lift.ghost.paint(&ctx, alpha, |painter, turn| {
                    // In the folded column, the mark alone.
                    if rail {
                        if !pier::recent::is_no_folder(&folder) {
                            let mark = egui::Rect::from_center_size(turn.at(rect.center()), egui::vec2(18.0, 18.0));
                            style::paint_folder_mark(painter, mark, &folder, 4);
                        }
                        return;
                    }
                    let mark = egui::Rect::from_center_size(
                        turn.at(egui::pos2(rect.left() + EDGE + MARK / 2.0, rect.center().y)),
                        egui::vec2(MARK, MARK),
                    );
                    // "No folder" has an icon, not a mark: it moves with its name alone.
                    if !pier::recent::is_no_folder(&folder) {
                        style::paint_folder_mark(painter, mark, &folder, 3);
                    }
                    let left = rect.left() + NAME;
                    let mut job = egui::text::LayoutJob::single_section(
                        folder_name(&folder),
                        egui::TextFormat::simple(egui::TextStyle::Small.resolve(&ctx.global_style()), t.fg),
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - 12.0 - left);
                    let g = painter.layout_job(job);
                    turn.text(painter, g.clone(), egui::pos2(left, rect.center().y - g.size().y / 2.0), t.fg);
                });
            }
            None => {
                // Settled: the rooms opened while it moved close at once, so nothing slides after it.
                for (f, _) in &lift.middles {
                    super::motion::land(&ctx, gap_id(Some(f), rail));
                }
                super::motion::land(&ctx, gap_id(None, rail));
                self.history.dragging = None;
            }
        }
    }

    /// An unfolded project's conversations: the open ones, then the saved ones, each fork right under the one it
    /// came from (open or not), so opening a conversation never parts it from its forks.
    fn folder_contents(
        &mut self,
        ui: &mut egui::Ui,
        folder: &PathBuf,
        (select, close, rename): (&mut Option<usize>, &mut Option<usize>, &mut Option<(usize, String)>),
    ) {
        let t = style::theme(ui);
        // The saved list, out of the map while drawn, so the rows can change the rest of the history.
        self.history.saved_list(ui.ctx(), folder, &self.ws);
        let (list, loaded_for) = self.history.lists.remove(folder).expect("listed above");

        let here = self.ws.tabs_of(folder);
        let files: Vec<Option<PathBuf>> = here.iter().map(|&i| self.ws.tabs[i].t.session_file().cloned()).collect();
        let parents: Vec<Option<PathBuf>> = files
            .iter()
            .map(|f| {
                let f = f.as_ref()?;
                self.history.parents.entry(f.clone()).or_insert_with(|| pier::pi::sessions::parent_of(f)).clone()
            })
            .collect();
        // Listed again (a tab opened or closed): the rows already there stay until the new list comes.
        let waiting = list.loading && list.sessions.is_empty();
        let open_now = self.ws.open_files();
        let saved: Vec<usize> = if waiting {
            vec![]
        } else {
            (0..list.sessions.len())
                .filter(|&k| {
                    let listed = &list.sessions[k];
                    let is_open = listed.canonical.as_ref().is_some_and(|c| open_now.contains(c));
                    let archived = self.ws.archive.contains(&listed.session.path);
                    !is_open && (!archived || self.history.show_archived)
                })
                .collect()
        };
        let mut keys: Vec<(Option<&Path>, Option<&Path>)> = files.iter().zip(&parents).map(|(f, p)| (f.as_deref(), p.as_deref())).collect();
        keys.extend(saved.iter().map(|&k| (Some(list.sessions[k].session.path.as_path()), list.sessions[k].session.parent.as_deref())));

        let more_id = egui::Id::NULL.with(("saved_more", folder));
        let all = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
        let mut acts = SavedActs::default();
        let (mut shown, mut hidden) = (0, 0);
        for (k, fork) in branch_order(&keys) {
            if k < here.len() {
                let file = self.ws.tabs[here[k]].canonical_file();
                let saved = list.sessions.iter().find(|l| file.is_some() && l.canonical.as_ref() == file).map(|l| l.session.modified);
                self.open_row(ui, (here[k], saved), fork, (&mut *select, &mut *close, &mut *rename));
                continue;
            }
            // A saved one: the first few, then "N more"; one right under its open conversation always shows.
            let under_open = fork == Fork::Under && list.sessions[saved[k - here.len()]].session.parent.is_some() && {
                let p = list.sessions[saved[k - here.len()]].session.parent.as_deref();
                files.iter().flatten().any(|f| p.is_some_and(|p| same_file(f, p)))
            };
            if !under_open {
                if shown >= FIRST_SAVED && !all {
                    hidden += 1;
                    continue;
                }
                shown += 1;
            }
            self.saved_row(ui, &list.sessions[saved[k - here.len()]], fork, &mut acts);
        }

        let note = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(EDGE);
                ui.label(RichText::new(text).small().weak());
            });
            ui.add_space(4.0);
        };
        if let Some(e) = &list.error {
            style::notice(ui, t.red, e, |_| ());
        }
        if waiting {
            note(ui, "Loading…");
        } else if here.is_empty() && saved.is_empty() {
            note(ui, "No saved conversation.");
        }
        if hidden > 0 || (all && shown > FIRST_SAVED) {
            let label = if all { "Show fewer".to_owned() } else { format!("{hidden} more") };
            let (response, ..) = row(ui, ("more", folder), (&label, ""), t.dim, false, End::None, (false, Fork::No));
            if response.clicked() {
                ui.data_mut(|d| d.insert_temp(more_id, !all));
            }
        }
        self.history.lists.insert(folder.clone(), (list, loaded_for));

        if let Some((path, on)) = acts.archive {
            self.ws.set_archived(&path, on);
        }
        // Resumed in the folder it was saved for: not the active one, and no folder to pick.
        if let Some((folder, path)) = acts.chosen {
            self.ws.open(&folder, Launch::Resume(&path), waker(ui.ctx()));
            self.leave_new_page();
        }
        // Only Pi writes its session files: a saved conversation is opened to be renamed, the name sent once Pi runs.
        if let Some((folder, path, name)) = acts.rename {
            let before = self.ws.tabs.len();
            self.ws.open(&folder, Launch::Resume(&path), waker(ui.ctx()));
            if self.ws.tabs.len() > before {
                self.ws.tabs[before].rename(&name);
                self.leave_new_page();
            }
        }
    }

    /// An open conversation's row: its state at the end, a click goes to it, × closes it.
    fn open_row(
        &mut self,
        ui: &mut egui::Ui,
        // Which conversation, and when its file was last written as the list was read.
        (i, saved): (usize, Option<std::time::SystemTime>),
        fork: Fork,
        (select, close, rename): (&mut Option<usize>, &mut Option<usize>, &mut Option<(usize, String)>),
    ) {
        let t = style::theme(ui);
        let tab = &self.ws.tabs[i];
        let title = tab.title();
        let state = tab.t.state();
        let (label, _) = super::status_bar::state_style(state, ui.visuals());
        let end = match state {
            State::Running => End::Working,
            State::Blocked => End::Text("asks".into(), t.yellow),
            // Done while the user was elsewhere: a dot, until it is looked at.
            _ if tab.unread => End::Dot(if matches!(state, State::Failed | State::Crashed) { t.red } else { t.accent }),
            State::Failed | State::Crashed => End::Text("failed".into(), t.red),
            State::Stopped => End::Text("stopped".into(), t.dim),
            _ => {
                let when = tab.changed.or(saved).and_then(|at| at.elapsed().ok());
                when.map_or(End::None, |d| End::Text(short_ago(&ago(d.as_secs())).to_owned(), t.dim))
            }
        };
        let selected = i == self.ws.active && self.new_page.is_none();
        let detail = open_detail(tab);
        let (response, closed, cut) = row(ui, ("tab", tab.id), (&title, &detail), t.fg, selected, end, (true, fork));
        let label = if tab.unread { format!("{label}, not read yet") } else { label.to_owned() };
        let response = response.tip(help(cut, &title, &format!("{label}{}", in_copy(&tab.folder))));
        let file = tab.t.session_file().cloned();
        let projects = self.history.projects.as_mut();
        let pin = |ui: &mut egui::Ui| {
            if let (Some(file), Some(projects)) = (file, projects) {
                pin_item(ui, projects, Pin { file, folder: tab.folder.clone(), title: title.clone() });
            }
        };
        if let Some(name) = conversation_menu(ui, &response, &title, pin) {
            *rename = Some((i, name));
        }
        if response.clicked() && !closed {
            *select = Some(i);
        }
        if closed {
            *close = Some(i);
        }
    }

    /// A saved conversation's row: a click resumes it in a new conversation; its menu pins, archives, deletes.
    fn saved_row(&mut self, ui: &mut egui::Ui, listed: &pier::workspace::Listed, fork: Fork, acts: &mut SavedActs) {
        let (folder, s) = (&listed.folder, &listed.session);
        let t = style::theme(ui);
        let h = &mut self.history;
        let archived = self.ws.archive.contains(&s.path);
        let when = s.modified.elapsed().map(|d| ago(d.as_secs())).unwrap_or_default();
        // When and how long, then what Pi last said (Pi's file path says nothing to read).
        let said = if s.last.is_empty() { String::new() } else { format!("\n{}", s.last) };
        let hover = format!("{when}  ·  {}{}{said}", pier::text::size(s.bytes), in_copy(folder));
        // A little paler than the open ones.
        let color = if archived { t.dim } else { style::mix(t.dim, t.fg, 0.8) };
        let end = End::Text(short_ago(&when).to_owned(), t.dim);
        let (response, _, cut) = row(ui, ("saved", &s.path), (&s.title, &s.last), color, false, end, (false, fork));
        let response = response.tip(help(cut, &s.title, &hover));
        if response.clicked() {
            acts.chosen = Some((folder.clone(), s.path.clone()));
        }
        let renamed = conversation_menu(ui, &response, &s.title, |ui| {
            if let Some(projects) = h.projects.as_mut() {
                pin_item(ui, projects, Pin { file: s.path.clone(), folder: folder.clone(), title: s.title.clone() });
            }
            let (label, icon, tip) = if archived {
                ("Unarchive", icons::ARCHIVE_RESTORE, "Shows it in the list again")
            } else {
                ("Archive", icons::ARCHIVE, "Hides it from the list. Nothing is deleted.")
            };
            if menu::Item::new(label).icon(icon).show(ui).tip(tip).clicked() {
                acts.archive = Some((s.path.clone(), !archived));
                ui.close();
            }
            menu::separator(ui);
            if menu::Item::new("Delete…")
                .icon(icons::TRASH)
                .danger()
                .show(ui)
                .tip("Asks first, then moves Pi's file to the Recycle Bin")
                .clicked()
            {
                h.deleting = Some((s.path.clone(), s.title.clone()));
                ui.close();
            }
        });
        if let Some(name) = renamed {
            acts.rename = Some((folder.clone(), s.path.clone(), name));
        }
    }
}

/// A folder's last conversation, to go on with from the New conversation page.
pub(super) struct Last {
    /// Where it is open, when it is.
    pub tab: Option<usize>,
    pub folder: PathBuf,
    pub file: PathBuf,
    pub title: String,
    pub when: String,
}

/// What the saved rows asked for, done once they are drawn: a conversation's folder, then its file.
#[derive(Default)]
struct SavedActs {
    chosen: Option<(PathBuf, PathBuf)>,
    archive: Option<(PathBuf, bool)>,
    rename: Option<(PathBuf, PathBuf, String)>,
}

/// Pin or Unpin in a conversation's menu.
fn pin_item(ui: &mut egui::Ui, projects: &mut Projects, pin: Pin) {
    let on = projects.is_pinned(&pin.file);
    let label = if on { "Unpin" } else { "Pin to the top" };
    if menu::Item::new(label)
        .icon(icons::PIN)
        .show(ui)
        .tip("Pinned conversations stay at the top of the list, whatever their project")
        .clicked()
    {
        projects.pin(pin, !on);
        ui.close();
    }
}

impl PierApp {
    /// The pinned conversations, above the projects: a click goes to its tab, or resumes it in its folder.
    fn pinned(&mut self, ui: &mut egui::Ui) {
        let Some(projects) = self.history.projects.as_ref() else { return };
        let pins = projects.pinned().to_vec();
        if pins.is_empty() {
            return;
        }
        let t = style::theme(ui);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(EDGE);
            ui.label(RichText::new("PINNED").small().color(t.dim).extra_letter_spacing(0.6));
        });
        ui.add_space(2.0);
        let (mut go, mut resume, mut unpin) = (None, None, None);
        for pin in &pins {
            let tab = self.ws.tabs.iter().position(|tab| tab.t.session_file().is_some_and(|f| pier::recent::same(f, &pin.file)));
            let title = tab.map_or_else(|| pin.title.clone(), |i| self.ws.tabs[i].title());
            let selected = tab == Some(self.ws.active) && self.new_page.is_none();
            let file = pin.file.clone();
            let missing = tab.is_none() && super::from_disk(ui.ctx(), ("pin", &pin.file), 2.0, move || !file.exists()).unwrap_or(false);
            let end = match tab.map(|i| self.ws.tabs[i].t.state()) {
                Some(State::Running) => End::Working,
                Some(State::Blocked) => End::Dot(t.yellow),
                _ => End::Text(folder_name(&pin.folder), t.dim),
            };
            let color = if missing { t.dim } else { t.fg };
            let (response, _, cut) = row(ui, ("pin", &pin.file), (&title, ""), color, selected, end, (false, Fork::No));
            let more = if missing { "Pi's file is gone (deleted or moved)".to_owned() } else { pin.folder.display().to_string() };
            let response = response.tip(help(cut, &title, &more));
            if response.clicked() && !missing {
                match tab {
                    Some(i) => go = Some(i),
                    // Not while its tab is still closing, or asked for twice.
                    None if std::fs::canonicalize(&pin.file).is_ok_and(|f| self.ws.open_files().contains(&f)) => {}
                    None => resume = Some(pin.clone()),
                }
            }
            menu::context(ui, &response, 200.0, |ui| {
                if menu::Item::new("Unpin").icon(icons::PIN).show(ui).clicked() {
                    unpin = Some(pin.clone());
                    ui.close();
                }
            });
        }
        ui.add_space(8.0);
        if let Some(i) = go {
            self.show_tab(i);
        }
        if let Some(pin) = resume {
            self.ws.open(&pin.folder, Launch::Resume(&pin.file), waker(ui.ctx()));
            self.leave_new_page();
        }
        if let (Some(pin), Some(projects)) = (unpin, self.history.projects.as_mut()) {
            projects.pin(pin, false);
        }
    }
}

/// For the help of a conversation that works in a copy of its project: which one.
fn in_copy(folder: &Path) -> String {
    pier::git::copy_root(folder).map_or_else(String::new, |copy| format!("  ·  in the copy {}", pier::text::file_name(&copy)))
}

/// What an open conversation's row says after its title, as a saved one's does: the step under way while Pi works,
/// what it waits for, else the first line of its last answer.
fn open_detail(tab: &pier::workspace::Tab) -> String {
    let entries = tab.t.entries();
    match tab.t.state() {
        State::Running => super::transcript_view::current_step(entries).unwrap_or_else(|| "Working…".into()),
        State::Blocked => tab.t.approvals().front().map(super::approvals::question).unwrap_or_default(),
        _ => entries
            .iter()
            .rev()
            .find(|e| e.kind == pier::session::transcript::Kind::Assistant && !e.text.trim().is_empty())
            .and_then(|e| e.text.lines().map(str::trim).find(|l| !l.is_empty()))
            .map(style::plain)
            .unwrap_or_default(),
    }
}

/// The room opened before a project (None: after the last one) while another is moved.
fn gap_id(before: Option<&PathBuf>, rail: bool) -> egui::Id {
    egui::Id::NULL.with(("project gap", before, rail))
}

/// A project's row: its mark where the column's title starts, its name, then at the right + (on hover) and the fold
/// chevron. Returns the row's response and whether + was clicked.
fn folder_row(ui: &mut egui::Ui, folder: &PathBuf, open: bool) -> (egui::Response, bool) {
    let t = style::theme(ui);
    let name = folder_name(folder);
    // Dragged to reorder the projects.
    let (rect, head) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEAD), egui::Sense::click_and_drag());
    let hovered = ui.rect_contains_pointer(rect);
    let end =
        |from_right: f32| egui::Rect::from_center_size(egui::pos2(rect.right() - from_right, rect.center().y), egui::vec2(22.0, 22.0));
    let (chevron_rect, plus_rect) = (end(14.0), end(38.0));
    let plus_id = ui.make_persistent_id(("new_in", folder));
    let reached = hovered || head.has_focus() || ui.memory(|m| m.has_focus(plus_id));
    let plus = reached.then(|| ui.interact(plus_rect, plus_id, egui::Sense::click()));
    head.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, &name));
    style::focus_ring(ui, &head, rect);
    let lit = style::hover_fade(ui, &head, hovered);
    if lit > 0.0 {
        ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.05 * lit));
    }
    let mark = egui::Rect::from_center_size(egui::pos2(rect.left() + EDGE + MARK / 2.0, rect.center().y), egui::vec2(MARK, MARK));
    if pier::recent::is_no_folder(folder) {
        style::paint_icon(ui, icons::MESSAGE_SQUARE, mark, 14.0, t.dim);
    } else {
        style::paint_folder_mark(ui.painter(), mark, folder, style::radius(ui).min(3));
    }
    let left = rect.left() + NAME;
    let right = if plus.is_some() { plus_rect.left() } else { chevron_rect.left() } - 4.0;
    let color = style::mix(t.dim, t.fg, lit);
    let g = style::faded(ui, &name, egui::TextStyle::Small.resolve(ui.style()), color, right - left);
    ui.painter().galley(egui::pos2(left, rect.center().y - g.size().y / 2.0), g, color);
    style::paint_icon(ui, if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, chevron_rect, 12.0, t.dim);
    let mut new_in = false;
    if let Some(plus) = plus {
        if plus.hovered() {
            ui.painter().rect_filled(plus_rect, style::radius(ui), t.wash(0.10));
        }
        style::paint_icon(ui, icons::PLUS, plus_rect, 14.0, if plus.hovered() { t.fg } else { t.dim });
        plus.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("New conversation in {name}")));
        style::focus_ring(ui, &plus, plus_rect);
        new_in = plus.tip(format!("New conversation in {name}")).clicked();
    }
    (head.tip(folder.display().to_string()), new_in)
}

/// Right-click on a conversation: Rename (its field in the same menu, Enter or Save), then `more` (Archive...).
/// Returns the new name once saved.
pub(super) fn conversation_menu(
    ui: &egui::Ui,
    response: &egui::Response,
    current: &str,
    more: impl FnOnce(&mut egui::Ui),
) -> Option<String> {
    let draft_id = response.id.with("rename");
    if response.secondary_clicked() {
        response.ctx.data_mut(|d| d.remove::<String>(draft_id)); // each opening starts with the menu, not the field
    }
    menu::context(ui, response, 240.0, |ui| {
        let Some(mut draft) = ui.data(|d| d.get_temp::<String>(draft_id)) else {
            if menu::Item::new("Rename").icon(icons::PENCIL).show(ui).tip("Pi keeps the name in the conversation's file").clicked() {
                ui.data_mut(|d| d.insert_temp(draft_id, current.to_owned()));
            }
            more(ui);
            return None;
        };
        // The field in place of the menu: Enter or Save keeps the name, Escape or a click outside leaves it.
        let edit = menu::field(ui, &mut draft, "Conversation name", icons::PENCIL, NAME_MAX);
        if draft == current && !edit.has_focus() {
            edit.request_focus(); // type right away
        }
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(2.0);
        let save = menu::Item::new("Save").icon(icons::CHECK).keys(&["Enter"]).show(ui).clicked();
        let done = (save || enter) && !draft.trim().is_empty();
        ui.data_mut(|d| d.insert_temp(draft_id, draft.clone()));
        done.then(|| {
            ui.close();
            draft
        })
    })
    .flatten()
}

/// Whether a conversation is a fork, and whether it is listed right under the one it came from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fork {
    No,
    Under,
    Apart,
}

/// The same session file, however its path is written (Pi writes `\`, Pier may join with `/`; case does not matter).
fn same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

/// The order to list conversations in, given each one's file and the file it was forked from: each fork right after
/// the conversation it came from when that one is listed, else where it was. With whether each is a fork.
fn branch_order(items: &[(Option<&Path>, Option<&Path>)]) -> Vec<(usize, Fork)> {
    // Each file's name written one way once: comparing every pair anew cost milliseconds a frame with many forks.
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    if items.iter().any(|(_, parent)| parent.is_some()) {
        for (j, (file, _)) in items.iter().enumerate() {
            if let Some(f) = file {
                at.entry(norm(f)).or_insert(j);
            }
        }
    }
    let parent_index = |i: usize| at.get(&norm(items[i].1?)).copied().filter(|&j| j != i);
    let parents: Vec<Option<usize>> = (0..items.len()).map(parent_index).collect();
    // Each one's forks, gathered once: looking for them among all of them for each cost milliseconds a frame too.
    let mut forks = vec![Vec::new(); items.len()];
    for (i, parent) in parents.iter().enumerate() {
        if let Some(p) = parent {
            forks[*p].push(i);
        }
    }
    let mut out = Vec::with_capacity(items.len());
    let mut placed = vec![false; items.len()];
    fn place(
        i: usize,
        parents: &[Option<usize>],
        forks: &[Vec<usize>],
        items: &[(Option<&Path>, Option<&Path>)],
        placed: &mut [bool],
        out: &mut Vec<(usize, Fork)>,
    ) {
        if placed[i] {
            return;
        }
        placed[i] = true;
        let fork = match (items[i].1, parents[i]) {
            (None, _) => Fork::No,
            (Some(_), Some(_)) => Fork::Under,
            (Some(_), None) => Fork::Apart,
        };
        out.push((i, fork));
        for &c in &forks[i] {
            place(c, parents, forks, items, placed, out);
        }
    }
    for i in 0..items.len() {
        if parents[i].is_none() {
            place(i, &parents, &forks, items, &mut placed, &mut out);
        }
    }
    // Forks of forks in a loop (not something Pi makes): listed anyway.
    for i in 0..items.len() {
        place(i, &parents, &forks, items, &mut placed, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn delete_chosen_with_enter_asks_and_enter_answers_only_once_it_shows() {
        let builder = egui_kittest::Harness::builder();
        let (mut h, app) = super::super::preview::harness_app(
            builder,
            1.0,
            egui::vec2(1000.0, 700.0),
            true,
            |_| {},
            |app| {
                let folder = PathBuf::from("C:/work/blog");
                app.ws.tabs = vec![pier::workspace::Tab::offline("C:/work/blog")];
                let mut list = Browser::default();
                list.sessions = super::super::palette::saved_samples();
                app.history.lists.insert(folder.clone(), (list, 1));
                app.history.peeked = Some(folder);
            },
        );
        h.run_steps(3);
        let row = h.get_by_label("Fix the RSS feed dates").rect().center();
        for pressed in [true, false] {
            h.event(egui::Event::PointerMoved(row));
            let button = egui::PointerButton::Secondary;
            h.event(egui::Event::PointerButton { pos: row, button, pressed, modifiers: Default::default() });
            h.run_steps(2);
        }
        h.get_by_label("Delete…").focus();
        h.run_steps(2);
        let enter = |h: &mut egui_kittest::Harness<'_>, pressed| {
            let key = egui::Key::Enter;
            h.event(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() });
            h.run_steps(3);
        };
        enter(&mut h, true);
        assert!(app.borrow().history.deleting.is_some(), "the Enter that chose Delete… only asks");
        enter(&mut h, true);
        assert!(app.borrow().history.deleting.is_some(), "nor does it answer held down");
        enter(&mut h, false);
        enter(&mut h, true);
        assert!(app.borrow().history.deleting.is_none(), "pressed again, it answers");
        assert!(app.borrow().history.delete_error.is_some(), "that file cannot be deleted");
    }

    #[test]
    fn a_fork_is_listed_under_the_conversation_it_came_from() {
        let (a, b, c, d) = (Path::new("C:/s/a.jsonl"), Path::new("C:/s/b.jsonl"), Path::new("C:/s/c.jsonl"), Path::new("C:/s/d.jsonl"));
        let from_a = Path::new(r"C:\S\A.jsonl");
        let gone = Path::new("C:/s/gone.jsonl");
        // Newest first: c (a fork of a), b, a, d (a fork of a session not listed).
        let items = [(Some(c), Some(from_a)), (Some(b), None), (Some(a), None), (Some(d), Some(gone))];
        assert_eq!(branch_order(&items), vec![(1, Fork::No), (2, Fork::No), (0, Fork::Under), (3, Fork::Apart)]);
    }
}
