//! Right side, an inspector: tabs (Overview: what waits for the user, the agents at work, the context; Changes: the
//! files this conversation changed; Files; Restore: the restore points; Git). Each thing said once, its sections flat.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Kind, SUPERVISION_KEY};
use pier::workspace::{Tab, Workspace};
use std::time::Instant;

/// From this window width the column shows unless hidden; below it, only when asked for (narrower).
pub const MIN_WINDOW: f32 = 1100.0;

fn hidden_id() -> egui::Id {
    egui::Id::NULL.with("info_hidden")
}
fn view_id() -> egui::Id {
    egui::Id::NULL.with("info_view")
}

fn asked_id() -> egui::Id {
    egui::Id::NULL.with("info_asked")
}

/// Whether the column shows: in a wide window unless the user hid it (the head's panel button), in a narrow one
/// only when they asked for it, as the conversations column does.
pub fn shown(ui: &egui::Ui, wide: bool) -> bool {
    if wide {
        !ui.data(|d| d.get_temp::<bool>(hidden_id())).unwrap_or(false)
    } else {
        ui.data(|d| d.get_temp::<bool>(asked_id())).unwrap_or(false)
    }
}

pub fn toggle(ui: &egui::Ui, wide: bool) {
    let now = shown(ui, wide);
    let (id, value) = if wide { (hidden_id(), now) } else { (asked_id(), !now) };
    ui.data_mut(|d| d.insert_temp(id, value));
}
/// The column's views, in the order of its tabs.
#[derive(Clone, Copy, PartialEq)]
enum View {
    Overview,
    Changes,
    Files,
    Restore,
    Git,
}

fn set_view(ui: &egui::Ui, view: View) {
    ui.data_mut(|d| d.insert_temp(view_id(), view));
}

pub(super) fn go_id() -> egui::Id {
    egui::Id::NULL.with("go to conversation")
}

/// The conversation (its tab's id) asked for from this column, once.
pub fn take_go(ctx: &egui::Context) -> Option<u64> {
    ctx.data_mut(|d| d.remove_temp(go_id()))
}

/// The Changes tab, chosen (a preview of it).
#[cfg(test)]
pub fn choose_changes(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(view_id(), View::Changes));
}

/// The Git view, shown (the head's branch menu).
pub fn show_view_git(ui: &egui::Ui) {
    reveal(ui);
    set_view(ui, View::Git);
}

/// The column shown, whatever its view (a sign-in to follow).
pub fn reveal(ui: &egui::Ui) {
    ui.data_mut(|d| {
        d.insert_temp(hidden_id(), false);
        d.insert_temp(asked_id(), true);
    });
}

/// The Overview, shown (the rail's Waiting for you, the agents at work).
pub fn show_overview(ui: &egui::Ui) {
    reveal(ui);
    set_view(ui, View::Overview);
}

/// `new_page`: the New conversation page is shown, so no conversation is active. `current`: the file open over the
/// conversation, marked in the Files view.
/// `shown`: it slides in and out from the window's right edge.
pub fn show(
    ws: &mut Workspace,
    files_open: &[super::files_view::FilePage],
    ui: &mut egui::Ui,
    mut shown: bool,
    new_page: bool,
    current: Option<&std::path::Path>,
) {
    // Resizable from its left edge, as the conversations column is from its right one; narrower in a small window,
    // where the conversation keeps most of the room.
    let wide = ui.ctx().content_rect().width() >= MIN_WINDOW;
    let (id, size, range) = if wide { ("info", 360.0, 300.0..=560.0) } else { ("info narrow", 280.0, 240.0..=400.0) };
    let column = egui::Panel::right(id).resizable(true).drag_to_open(false).default_size(size).size_range(range);
    // `shown` is this frame's own: dragging the edge resizes the column, only its button hides it.
    column.frame(style::clear(0)).show_collapsible(ui, &mut shown, |ui| {
        let view = ui.data(|d| d.get_temp::<View>(view_id())).unwrap_or(View::Overview);
        ui.spacing_mut().item_spacing.y = 0.0;
        let row = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), 44.0));
        let changed = if new_page { 0 } else { ws.active_tab().map_or(0, |t| touched(&t.folder, t.t.entries()).len()) };
        // The head's row holds the window's buttons; the inspector's tabs go in a row of their own under it.
        ui.advance_cursor_after_rect(row);
        style::hairline_under(ui, row);
        let row = egui::Rect::from_min_size(row.left_bottom(), egui::vec2(ui.available_width(), 38.0));
        style::hairline_under(ui, row);
        let mut chosen = egui::Rect::NOTHING;
        ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            // The first word on the content's edge, the pointer's tint reaching past it.
            ui.add_space(MARGIN - 7.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            // Words while they fit, the icons alone in a narrow column.
            let words = ui.available_width() >= 290.0;
            for (icon, name, this) in [
                (icons::INFO, "Overview", View::Overview),
                (icons::FILE_DIFF, "Changes", View::Changes),
                (icons::FOLDER, "Files", View::Files),
                (icons::HISTORY, "Restore", View::Restore),
                (icons::GIT_BRANCH, "Git", View::Git),
            ] {
                let count = if this == View::Changes { changed } else { 0 };
                let r = if words {
                    inspector_tab(ui, this as u8, name, count, view == this)
                } else {
                    style::icon_button(ui, icon, name, view == this)
                };
                if view == this {
                    chosen = r.rect;
                }
                if r.clicked() {
                    set_view(ui, this);
                }
            }
        });
        // The line under the chosen one, over the hairline: it slides to another. Measured from the column's edge, so
        // resizing it does not make it trail.
        let (from, to) = super::motion::stretch(ui.ctx(), view_id(), chosen.left() - row.left(), chosen.right() - row.left());
        let under = egui::Rect::from_x_y_ranges(row.left() + from..=row.left() + to, row.bottom() - 2.0..=row.bottom());
        ui.painter().rect_filled(under, 0, style::theme(ui).fg);
        ui.advance_cursor_after_rect(row);
        // Another view comes in from its tab's side.
        let (come, off) = super::motion::arrival_along(ui.ctx(), view_id().with("arrival"), view as usize);
        ui.multiply_opacity(come);
        let mark = style::paint_mark(ui);
        super::style::scrolled(ui, egui::ScrollArea::vertical().auto_shrink(false), [false, true], |ui| {
            egui::Frame::NONE.inner_margin(MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                // A sign-in going on (Pi asked for one, or a button): its code and progress on top, in every view.
                super::accounts_page::sign_in_card(ui);
                // Pi cloned a repository: work there, or stay.
                if !new_page {
                    clone_offer(ws, ui);
                }
                let tab = if new_page { None } else { ws.active_tab().map(|t| t.id) };
                if view == View::Files {
                    match tab.and_then(|id| ws.tabs.iter().find(|t| t.id == id)) {
                        Some(tab) if !pier::recent::is_no_folder(&tab.folder) => {
                            let changed: Vec<_> = touched(&tab.folder, tab.t.entries())
                                .into_iter()
                                .map(|f| (tab.folder.join(&f.path), f.added, f.removed, f.by.join(", ")))
                                .collect();
                            super::files_view::tree(ui, &tab.folder, &changed, current);
                        }
                        Some(_) => nothing(ui, "No project folder", "This conversation is not about a folder of yours."),
                        None => empty(ui),
                    }
                    return;
                }
                if view == View::Git {
                    let mut discard = None;
                    match tab.and_then(|id| ws.tabs.iter().find(|t| t.id == id)) {
                        Some(tab) if !pier::recent::is_no_folder(&tab.folder) => discard = super::git_view::view(ui, ws, files_open, tab),
                        Some(_) => nothing(ui, "No project folder", "This conversation is not about a folder of yours."),
                        None => empty(ui),
                    }
                    if let Some(copy) = discard {
                        super::git_view::discard(ws, ui.ctx(), copy);
                    }
                    return;
                }
                if view == View::Changes {
                    match tab.and_then(|id| ws.tabs.iter_mut().find(|t| t.id == id)) {
                        Some(tab) => files(tab, ui),
                        None => empty(ui),
                    }
                    return;
                }
                if view == View::Restore {
                    match tab.and_then(|id| ws.tabs.iter_mut().find(|t| t.id == id)) {
                        Some(tab) => restore_points(tab, ui),
                        None => empty(ui),
                    }
                    return;
                }
                let top = ui.cursor().top();
                let pending = waiting(ws, ui, tab);
                match tab.and_then(|id| ws.tabs.iter_mut().find(|t| t.id == id)) {
                    Some(tab) => {
                        super::agents_view::section(tab, ui);
                        context(tab, ui);
                        extensions(tab, ui);
                        if ui.cursor().top() == top {
                            nothing(ui, "Nothing yet", "The agents at work and Pi's context show here.");
                        }
                    }
                    None if !pending => empty(ui),
                    None => {}
                }
            });
        });
        super::motion::shift(ui, mark, egui::vec2(off, 0.0));
    });
}

/// From the column's edges to what it shows.
const MARGIN: f32 = 14.0;

/// A view with nothing in it: why, and what will be here.
pub(super) fn nothing(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(style::strong(title));
        ui.label(RichText::new(detail).small().weak());
    });
}

fn empty(ui: &mut egui::Ui) {
    nothing(ui, "Open a conversation", "What Pi waits for, the files it changed and its context show here.");
}

/// The folder the active conversation's last successful `git clone` made, when it is a repository of its own
/// (not the conversation's folder). Read once per new entry, not every frame.
fn cloned(ui: &egui::Ui, tab: &Tab) -> Option<std::path::PathBuf> {
    let entries = tab.t.entries();
    let key = egui::Id::NULL.with(("cloned", tab.id));
    if let Some((n, found)) = ui.data(|d| d.get_temp::<(usize, Option<std::path::PathBuf>)>(key))
        && n == entries.len()
    {
        return found;
    }
    let found = entries
        .iter()
        .rev()
        .filter(|e| e.kind == Kind::Tool && e.ok == Some(true))
        .find_map(|e| {
            let (name, args) = e.text.split_once(' ')?;
            if !matches!(name, "bash" | "powershell") {
                return None;
            }
            let v: serde_json::Value = serde_json::from_str(args).ok()?;
            pier::git::cloned_into(v.get("command")?.as_str()?, &tab.folder)
        })
        .filter(|p| p.join(".git").exists() && !pier::recent::same(p, &tab.folder));
    ui.data_mut(|d| d.insert_temp(key, (entries.len(), found.clone())));
    found
}

/// After Pi cloned a repository: continue this conversation in it, start a new one there, or stay here.
fn clone_offer(ws: &mut Workspace, ui: &mut egui::Ui) {
    let i = ws.active;
    let Some(tab) = ws.tabs.get(i) else { return };
    let Some(path) = cloned(ui, tab) else { return };
    let dismissed = egui::Id::NULL.with(("clone offer done", tab.id, &path));
    if ui.data(|d| d.get_temp::<bool>(dismissed).unwrap_or(false)) {
        return;
    }
    let t = style::theme(ui);
    let name = pier::text::file_name(&path);
    let session = tab.t.session_file().cloned();
    let busy = tab.busy();
    enum Choice {
        Continue,
        New,
        Stay,
    }
    let mut choice = None;
    section(ui, &format!("Pi cloned {name}"), "", |ui| {
        ui.add(egui::Label::new(RichText::new(path.display().to_string()).small().color(t.dim)).wrap());
        ui.label(RichText::new("Go on in this folder?").small());
        ui.horizontal_wrapped(|ui| {
            if session.is_some() {
                let b = ui.add_enabled(!busy, style::primary(ui, "Continue there"));
                if b.tip(if busy { "When Pi has finished" } else { "Moves this conversation there" }).clicked() {
                    choice = Some(Choice::Continue);
                }
            }
            if ui.add(style::button(ui, "New conversation there")).clicked() {
                choice = Some(Choice::New);
            }
            if ui.add(style::button(ui, "Stay here")).clicked() {
                choice = Some(Choice::Stay);
            }
        });
    });
    let Some(choice) = choice else { return };
    ui.data_mut(|d| d.insert_temp(dismissed, true));
    let wake = super::waker(ui.ctx());
    match choice {
        Choice::Continue => {
            // Pi resumes a session in the folder it began in: a fork carries it over to the clone, and the
            // conversation here closes (its file stays, in the history of the first project).
            if let Some(file) = session {
                // What was being written goes along, the messages taken back from Pi's queue first, its files by their
                // whole path: they are not in the clone.
                let tab = &mut ws.tabs[i];
                let text = tab.unsent().into_owned();
                tab.discard_queue();
                tab.input.clear();
                let (images, attached, preparing) =
                    (std::mem::take(&mut tab.images), std::mem::take(&mut tab.attached), std::mem::take(&mut tab.preparing));
                let from = tab.folder.clone();
                ws.close(i);
                ws.open(&path, pier::workspace::Launch::Fork(&file), wake);
                if let Some(tab) = ws.active_tab() {
                    let whole = |a: pier::attach::Attached| pier::attach::Attached { name: from.join(&a.name).display().to_string(), ..a };
                    (tab.input, tab.images, tab.attached) = (text, images, attached.into_iter().map(whole).collect());
                    tab.preparing = preparing;
                }
            }
        }
        Choice::New => ws.open(&path, pier::workspace::Launch::New, wake),
        Choice::Stay => {}
    }
}

/// A part of a view: its title and, at its right, a dim note; space parts it from the next, no line.
pub(super) fn section(ui: &mut egui::Ui, title: &str, note: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        head(
            ui,
            |ui| ui.label(title),
            |ui| {
                ui.label(RichText::new(note).small().weak());
            },
        );
        body(ui);
    });
    ui.add_space(12.0);
}

/// A part's first row: what it is at the left (cut before the rest), `right` at the right.
pub(super) fn head<R>(ui: &mut egui::Ui, left: impl FnOnce(&mut egui::Ui) -> R, right: impl FnOnce(&mut egui::Ui)) -> R {
    let size = egui::vec2(ui.available_width(), style::CONTROL_H);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_height(style::CONTROL_H);
        ui.spacing_mut().item_spacing.x = 6.0;
        right(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), left).inner
    })
    .inner
}

/// A row of the column: an icon, a name, a dim word after it (its folder), and `right` at the right end. Lit from edge
/// to edge under the pointer; what it holds stays on the column's margins. `quiet`: its name is dim too. `spare`: room
/// kept before `right`, for a button that comes.
pub(super) fn row(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    name: &str,
    after: &str,
    right: egui::text::LayoutJob,
    quiet: bool,
    spare: f32,
) -> egui::Response {
    row_named(ui, icon, (name, style::faded), after, right, quiet, spare)
}

/// `row`, for a file: a long name is cut in its middle.
pub(super) fn file_row(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    name: &str,
    after: &str,
    right: egui::text::LayoutJob,
    quiet: bool,
    spare: f32,
) -> egui::Response {
    row_named(ui, icon, (name, style::file_name), after, right, quiet, spare)
}

/// How a name is drawn in the room it has: `style::faded` or `style::file_name`.
type Cut = fn(&egui::Ui, &str, egui::FontId, egui::Color32, f32) -> std::sync::Arc<egui::Galley>;

fn row_named(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    (name, cut): (&str, Cut),
    after: &str,
    right: egui::text::LayoutJob,
    quiet: bool,
    spare: f32,
) -> egui::Response {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let wide = rect.expand2(egui::vec2(6.0, 0.0));
    let lit = style::hover_fade(ui, &r, r.contains_pointer());
    if lit > 0.0 {
        ui.painter().rect_filled(wide, style::radius(ui), t.wash(0.05 * lit));
    }
    style::focus_ring(ui, &r, wide);
    let mid = rect.center().y;
    let right = ui.fonts_mut(|f| f.layout_job(right));
    let mut end = rect.right() - right.size().x;
    ui.painter().galley(egui::pos2(end, mid - right.size().y / 2.0), right, t.dim);
    end -= 8.0 + spare;
    style::paint_icon(ui, icon, egui::Rect::from_center_size(egui::pos2(rect.left() + 7.0, mid), egui::Vec2::splat(14.0)), 14.0, t.dim);
    let x = rect.left() + 22.0;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let g = cut(ui, name, body, if quiet { t.dim } else { t.fg }, (end - x).max(0.0));
    let (after_x, base) = (x + g.size().x + 8.0, mid - g.size().y / 2.0 + style::baseline(&g));
    ui.painter().galley(egui::pos2(x, mid - g.size().y / 2.0), g, t.fg);
    if !after.is_empty() && end - after_x > 16.0 {
        let small = egui::TextStyle::Small.resolve(ui.style());
        let g = style::faded(ui, after, small, t.dim, end - after_x);
        ui.painter().galley(egui::pos2(after_x, base - style::baseline(&g)), g, t.dim);
    }
    r
}

const ROW: f32 = 28.0;

/// `text` in small `color`, for a row's right end.
pub(super) fn small(ui: &egui::Ui, text: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Small.resolve(ui.style());
    egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color)
}

/// One of the inspector's tabs: its name and a dim count, lit when chosen or under the pointer.
fn inspector_tab(ui: &mut egui::Ui, place: u8, name: &str, count: usize, chosen: bool) -> egui::Response {
    let t = style::theme(ui);
    let on = super::motion::toggle(ui.ctx(), egui::Id::NULL.with(("inspector tab", place)), chosen, super::motion::QUICK);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let size = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), t.dim).size().x;
    let label = if count > 0 { format!("{name} {count}") } else { name.to_owned() };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(size(&label) + 14.0, ui.available_height()), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, &label));
    let lit = style::hover_fade(ui, &r, r.hovered()).max(on);
    let mut job = egui::text::LayoutJob::default();
    job.append(name, 0.0, egui::TextFormat::simple(font.clone(), style::mix(t.dim, t.fg, lit)));
    if count > 0 {
        job.append(&format!(" {count}"), 0.0, egui::TextFormat::simple(font, t.dim));
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, t.fg);
    style::focus_ring(ui, &r, rect.shrink(4.0));
    r
}

/// What Pi asks in the conversations not in sight, the oldest of each: a click on its text goes there; ✕ denies, ✓
/// allows, or Read where there is more to read. `active`: the conversation shown, if one is. True when anything waits.
fn waiting(ws: &mut Workspace, ui: &mut egui::Ui, active: Option<u64>) -> bool {
    if ws.waiting_approvals() == 0 {
        return false;
    }
    // The card of a conversation in sight says it already, larger.
    let there: Vec<bool> = ws.tabs.iter().map(|tab| tab.t.approvals().is_empty() || super::approvals::in_sight(ui.ctx(), tab.id)).collect();
    let count = there.iter().filter(|there| !**there).count();
    if count == 0 {
        return true;
    }
    let also = active.is_some_and(|id| ws.tabs.iter().any(|t| t.id == id && !t.t.approvals().is_empty()));
    let mut go = None;
    let mut answer = None;
    // When a row goes, the next one slides under the pointer: every row waits ARM_DELAY again before taking a click.
    let now = Instant::now();
    let rows: Vec<&str> = ws.tabs.iter().filter_map(|tab| tab.t.approvals().front().map(|a| a.id.as_str())).collect();
    let rows_id = egui::Id::NULL.with("waiting rows");
    let key = egui::Id::NULL.with(&rows);
    let since = match ui.data(|d| d.get_temp::<(egui::Id, Instant)>(rows_id)) {
        Some((k, since)) if k == key => since,
        _ => {
            ui.data_mut(|d| d.insert_temp(rows_id, (key, now)));
            now
        }
    };
    let settled = now >= since + pier::session::transcript::ARM_DELAY;
    if !settled {
        ui.ctx().request_repaint_after(since + pier::session::transcript::ARM_DELAY - now);
    }
    let title = if also { "Also waiting" } else { "Waiting for you" };
    section(ui, title, &if count > 1 { count.to_string() } else { String::new() }, |ui| {
        let t = style::theme(ui);
        for (i, tab) in ws.tabs.iter().enumerate() {
            let Some(a) = tab.t.approvals().front().filter(|_| !there[i]) else { continue };
            // Allowed from here only when the row shows all there is to read: one line that fits beside the buttons, no
            // change to a file, no red warning.
            let small = egui::FontId::new(egui::TextStyle::Small.resolve(ui.style()).size, egui::FontFamily::Monospace);
            let width = |text: &str| ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), small.clone(), t.link)).size().x;
            let whole = !a.message.contains('\n') && a.message.len() < 400 && width(&a.message) <= ui.available_width() - 80.0;
            let plain = whole
                && a.diff.is_none()
                && a.risks.is_empty()
                && a.packages.is_empty()
                && a.outside.is_none()
                && !a.unchecked
                && a.connect.is_none()
                && a.ask.is_none();
            let armed = settled && tab.t.can_answer(now);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let press = |ui: &mut egui::Ui, icon, hint| {
                        ui.add_enabled_ui(armed, |ui| style::icon_button(ui, icon, hint, true)).inner.clicked()
                    };
                    if !plain {
                        let (word, hint) = match a.ask {
                            Some(_) => ("Answer", "Go to the question"),
                            None => ("Read", "There is more to read before you allow it"),
                        };
                        if ui.add(style::button(ui, word)).tip(hint).clicked() {
                            go = Some(i);
                        }
                    } else if press(ui, icons::CHECK, "Allow") {
                        answer = Some((i, a.id.clone(), true));
                    }
                    if press(ui, icons::X, if a.ask.is_some() { "Skip" } else { "Deny" }) {
                        answer = Some((i, a.id.clone(), false));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 20.0), egui::Sense::hover());
                        // Yellow, as everywhere a request waits for you (the tab, the header).
                        ui.painter().circle_filled(dot.center(), 3.5, t.yellow);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let asked = super::approvals::question(a);
                            // A command is in the question already.
                            let said = asked.contains(&a.message);
                            let title = ui.add(egui::Label::new(asked).wrap().sense(egui::Sense::click()));
                            if !said {
                                let line = a.message.lines().next().unwrap_or_default();
                                ui.add(egui::Label::new(RichText::new(line).small().monospace().color(t.link)).truncate());
                            }
                            let left = a
                                .deadline
                                .map(|d| format!(" · {} s", d.saturating_duration_since(Instant::now()).as_secs()))
                                .unwrap_or_default();
                            ui.label(RichText::new(format!("{}{left}", tab.title())).small().weak());
                            if title.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Go to the conversation").clicked() {
                                go = Some(i);
                            }
                        });
                    });
                });
            });
        }
    });
    if let Some(i) = go {
        ui.data_mut(|d| d.insert_temp(go_id(), ws.tabs[i].id));
    }
    if let Some((i, id, allow)) = answer
        && let Some(tab) = ws.tabs.get_mut(i)
    {
        tab.approve(&id, allow);
    }
    true
}

/// A file Pi changed in the session.
#[derive(Default)]
pub(super) struct Touched<'a> {
    /// As Pi wrote it: relative to the folder, or whole.
    pub path: String,
    pub edits: usize,
    pub added: usize,
    pub removed: usize,
    /// Borrowed from the transcript: this is worked out at every frame, and a session's patches can weigh megabytes.
    pub diffs: Vec<&'a str>,
    /// Pi created it (its first change starts from nothing).
    pub new: bool,
    /// The agents that wrote it, each once.
    pub by: Vec<String>,
    /// In a commit with no line of it to show: why, in a word and in a sentence.
    pub word: &'a str,
    pub why: &'a str,
    /// In a commit: it is not in the folder any more.
    pub gone: bool,
}

/// Each file the conversation wrote or edited, once: how many edits, lines added and removed, and the edits' diffs.
pub(super) fn touched<'a>(folder: &std::path::Path, entries: &'a [pier::session::transcript::Entry]) -> Vec<Touched<'a>> {
    // Pi names a file from the folder or in full, an agent as it likes: one file all the same.
    let mut places = std::collections::HashMap::new();
    let mut place = |touched: &mut Vec<Touched>, path: &str| {
        *places.entry(super::review::shown_path(folder, path)).or_insert_with(|| {
            touched.push(Touched { path: path.to_owned(), ..Default::default() });
            touched.len() - 1
        })
    };
    let mut touched: Vec<Touched> = Vec::new();
    let add = |f: &mut Touched<'a>, diff: &'a str, (added, removed): (usize, usize)| {
        f.new |= f.diffs.is_empty() && f.removed == 0 && diff.contains("@@ -0,0 ");
        f.added += added;
        f.removed += removed;
        f.diffs.push(diff);
    };
    for e in entries {
        // Whatever changed them: Pi's tool, or a program it ran.
        for d in &e.documents {
            let at = place(&mut touched, &d.path);
            touched[at].edits += 1;
            add(&mut touched[at], &d.diff, d.counts);
        }
        if e.kind != Kind::Tool {
            continue;
        }
        // The files Pier's agents changed in the folder itself (an agent in a worktree changes its own copy).
        if let Some(call) = &e.agents {
            for agent in call.agents.iter().filter(|a| a.worktree.is_none()) {
                for path in &agent.files {
                    let at = place(&mut touched, path);
                    touched[at].edits += 1;
                    if !touched[at].by.contains(&agent.name) {
                        touched[at].by.push(agent.name.clone());
                    }
                }
            }
            continue;
        }
        let (name, target) = e.tool_summary();
        if e.ok != Some(true) || !matches!(name, "edit" | "write" | "make_document") || target.is_empty() {
            continue;
        }
        let at = place(&mut touched, &target);
        let f = &mut touched[at];
        f.edits += 1;
        if let Some(diff) = &e.diff {
            add(f, diff, e.diff_counts);
        }
    }
    touched
}

fn files(tab: &mut Tab, ui: &mut egui::Ui) {
    let touched = touched(&tab.folder, tab.t.entries());
    if touched.is_empty() {
        nothing(ui, "No changes yet", "Files Pi writes or edits show here.");
        return;
    }
    let mut review = false;
    head(
        ui,
        |ui| super::review::total(ui, &touched),
        |ui| {
            review = ui.add(style::button(ui, "Review")).tip("Every change of this conversation, in the middle").clicked();
        },
    );
    if review {
        super::review::request(ui.ctx(), tab.id);
    }
    // In Pier's own file view, on what changed when Pier knows it.
    if let Some(path) = super::review::tree(tab, ui, &touched) {
        let known = touched.iter().any(|f| f.path == path && !f.diffs.is_empty());
        super::files_view::request(ui.ctx(), tab.folder.join(&path), known.then_some(super::files_view::Mode::Changes));
    }
}

/// Checkpoints taken before each message: restore puts the folder's files back (after a confirmation).
fn restore_points(tab: &mut Tab, ui: &mut egui::Ui) {
    let points = tab.points();
    let confirm_id = super::transcript_view::confirm_id(tab.id);
    let can_restore = tab.can_restore();
    let mut restore = None;
    if points.is_empty() {
        nothing(ui, "Nothing to go back to yet", "Pier saves the folder's files before each of your messages.");
        return;
    }
    super::find_view::show(tab, ui);
    // After it: it may ask to go back to a point.
    let mut confirming: Option<String> = ui.data(|d| d.get_temp(confirm_id));
    section(ui, "Go back to before…", "", |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (id, before) in points.iter().rev() {
            let words = pier::attach::titled(before);
            let first = words.lines().next().unwrap_or_default();
            let row = ui.add_enabled_ui(can_restore, |ui| row(ui, icons::UNDO_2, first, "", Default::default(), !can_restore, 0.0)).inner;
            if row.tip(if can_restore { before } else { "Available once the run has ended" }).clicked() {
                confirming = Some(id.clone());
            }
            super::motion::section(ui, confirm_id.with(id), confirming.as_ref() == Some(id), true, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(RichText::new(super::transcript_view::ASK_RESTORE).small().weak());
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_restore, style::primary(ui, "Restore")).clicked() {
                        restore = Some(id.clone());
                        confirming = None;
                    }
                    if ui.add(style::button(ui, "Cancel")).clicked() {
                        confirming = None;
                    }
                });
                ui.add_space(8.0);
            });
        }
    });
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

/// "24.0k" for 24000.
fn thousands(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

/// How full the model's window is and what the session cost. The model, thinking and mode: the box says them.
fn context(tab: &Tab, ui: &mut egui::Ui) {
    let Some(stats) = tab.t.stats() else { return };
    let cost = if stats.cost >= 0.01 { format!("${:.2}", stats.cost) } else { format!("${:.4}", stats.cost) };
    let Some(c) = &stats.context_usage else {
        section(ui, "Cost", &cost, |_| {});
        return;
    };
    let tokens = c.tokens.map_or_else(|| "?".to_owned(), thousands);
    section(ui, "Context", &format!("{tokens} of {} · {cost}", thousands(c.context_window)), |ui| {
        let t = style::theme(ui);
        let color = match super::status_bar::context_color(c.percent, ui.visuals()) {
            c if c == ui.visuals().hyperlink_color => t.fg,
            c => c,
        };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2, t.wash(0.15));
        let mut done = rect;
        let share = (c.percent.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
        done.set_width(
            rect.width() * super::motion::glide(ui.ctx(), egui::Id::NULL.with(("context bar", tab.id)), share, super::motion::MOVE),
        );
        ui.painter().rect_filled(done, 2, color);
    });
}

/// What the user's own Pi extensions report (a pruner, a timer...) and Pi's last error output: theirs, not Pier's, so here
/// rather than under the conversation.
fn extensions(tab: &Tab, ui: &mut egui::Ui) {
    // In Pier's words: no emoji, and none that says nothing (a timer's "[ -]").
    let statuses: Vec<(&String, String)> = tab
        .t
        .status()
        .iter()
        .filter(|(k, _)| *k != SUPERVISION_KEY)
        .map(|(k, v)| (k, style::plain(v)))
        .filter(|(_, v)| v.chars().any(char::is_alphanumeric))
        .collect();
    let stderr = tab.t.stderr();
    if statuses.is_empty() && stderr.is_empty() {
        return;
    }
    section(ui, "Extensions", "", |ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        for (key, value) in statuses {
            ui.horizontal(|ui| {
                ui.label(RichText::new(key).small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(value).small()).truncate());
                });
            });
        }
        if let Some(last) = stderr.back() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Pi's output").small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(last).small()).truncate()).on_hover_ui(|ui| {
                        // Built on hover only: joining 200 lines every frame was wasted work.
                        ui.label(stderr.iter().map(String::as_str).collect::<Vec<_>>().join(
                            "
",
                        ));
                    });
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use pier::session::transcript::Entry;

    #[test]
    fn a_file_edited_twice_is_one_row_with_both_diffs() {
        let call = |text: &str, diff: Option<&str>| Entry {
            ok: Some(true),
            diff: diff.map(str::to_owned),
            diff_counts: diff.map(pier::session::diff::counts).unwrap_or_default(),
            ..Entry::new(Kind::Tool, text)
        };
        let entries = [
            call(r#"edit {"path":"a.rs"}"#, Some("@@ -1 +1 @@\n-a\n+A")),
            call(r#"bash {"command":"cargo test"}"#, None),
            call(r#"edit {"path":"b.rs"}"#, Some("@@ -1 +1,2 @@\n-b\n+B\n+C")),
            call(r#"edit {"path":"C:/work/a.rs"}"#, Some("@@ -1 +1 @@\n-A\n+z")),
        ];
        let mut entries = entries.to_vec();
        entries.push(call(r#"make_document {"from":"t.md","path":"t.docx"}"#, None));
        entries.insert(0, Entry::new(Kind::Checkpoint, "Files saved"));
        let of = |path: &str, diff: &str, counts| pier::checkpoint::Reworked { path: path.into(), diff: diff.into(), counts };
        entries[0].documents = vec![of("t.docx", "@@ -0,0 +1,1 @@\n+Tea", (1, 0)), of("p.xlsx", "(The same words)", (0, 0))];
        let touched = touched(std::path::Path::new("C:/work"), &entries);
        let documents: Vec<_> = touched[..2].iter().map(|f| (f.path.as_str(), f.new, f.diffs.len(), f.added)).collect();
        assert_eq!(documents, [("t.docx", true, 1, 1), ("p.xlsx", false, 1, 0)]);
        let touched = &touched[2..];
        let seen: Vec<_> = touched.iter().map(|f| (f.path.as_str(), f.diffs.len(), f.added, f.removed)).collect();
        assert_eq!(seen, [("a.rs", 2, 2, 2), ("b.rs", 1, 2, 1)]);
        assert!(touched[0].diffs[0].contains("+A"));
    }
}
