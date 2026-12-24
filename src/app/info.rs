//! Right side, an inspector: tabs (Overview: what waits for the user, the agents at work, the context; Changes: the
//! files this conversation changed; Files; History: the restore points; Git), its sections flat, split by a line.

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
/// The column's views, behind its icons.
#[derive(Clone, Copy, PartialEq)]
enum View {
    Details,
    Changes,
    Restore,
    Files,
    Git,
}

fn set_view(ui: &egui::Ui, view: View) {
    ui.data_mut(|d| d.insert_temp(view_id(), view));
}

fn go_id() -> egui::Id {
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
    ui.data_mut(|d| {
        d.insert_temp(hidden_id(), false);
        d.insert_temp(asked_id(), true);
    });
    set_view(ui, View::Git);
}

/// The column shown, whatever its view (a sign-in to follow).
pub fn reveal(ui: &egui::Ui) {
    ui.data_mut(|d| {
        d.insert_temp(hidden_id(), false);
        d.insert_temp(asked_id(), true);
    });
}

/// Back on Details, shown (the rail's Waiting for you).
pub fn show_again(ui: &egui::Ui) {
    ui.data_mut(|d| {
        d.insert_temp(hidden_id(), false);
        d.insert_temp(asked_id(), true);
    });
    set_view(ui, View::Details);
}

/// `new_page`: the New conversation page is shown, so no conversation is active. `current`: the file open over the
/// conversation, marked in the Files view.
pub fn show(ws: &mut Workspace, ui: &mut egui::Ui, new_page: bool, current: Option<&std::path::Path>) {
    // Resizable from its left edge, as the conversations column is from its right one; narrower in a small window,
    // where the conversation keeps most of the room.
    let wide = ui.ctx().content_rect().width() >= MIN_WINDOW;
    let (id, size, range) = if wide { ("info", 360.0, 300.0..=560.0) } else { ("info narrow", 280.0, 240.0..=400.0) };
    egui::Panel::right(id).resizable(true).default_size(size).size_range(range).frame(style::clear(0)).show(ui, |ui| {
        let view = ui.data(|d| d.get_temp::<View>(view_id())).unwrap_or(View::Details);
        // The views' icons, under each an underline for the chosen one; a hairline under them all, level with the head's.
        ui.spacing_mut().item_spacing.y = 0.0;
        let row = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), 44.0));
        let changed = if new_page { 0 } else { ws.active_tab().map_or(0, |t| touched(t.t.entries()).len()) };
        // The head's row holds the window's buttons; the inspector's tabs go in a row of their own under it.
        ui.advance_cursor_after_rect(row);
        style::hairline_under(ui, row);
        let row = egui::Rect::from_min_size(row.left_bottom(), egui::vec2(ui.available_width(), 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            // Words while they fit, the icons alone in a narrow column.
            let words = ui.available_width() >= 300.0;
            let count = if changed > 0 { format!("Changes {changed}") } else { "Changes".to_owned() };
            for (icon, name, this) in [
                (icons::INFO, "Overview", View::Details),
                (icons::FILE_DIFF, count.as_str(), View::Changes),
                (icons::FOLDER, "Files", View::Files),
                (icons::HISTORY, "History", View::Restore),
                (icons::GIT_BRANCH, "Git", View::Git),
            ] {
                let r = if words { inspector_tab(ui, name, view == this) } else { style::icon_button(ui, icon, name, view == this) };
                if r.clicked() {
                    set_view(ui, this);
                }
            }
        });
        ui.advance_cursor_after_rect(row);
        super::style::scrolled(ui, egui::ScrollArea::vertical().auto_shrink(false), [false, true], |ui| {
            egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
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
                            let changed: Vec<_> =
                                touched(tab.t.entries()).into_iter().map(|f| (tab.folder.join(&f.path), f.added, f.removed)).collect();
                            super::files_view::tree(ui, &tab.folder, &changed, current);
                        }
                        Some(_) => {
                            ui.label(RichText::new("This conversation has no project folder.").weak());
                        }
                        None => empty(ui),
                    }
                    return;
                }
                if view == View::Git {
                    match tab.and_then(|id| ws.tabs.iter().find(|t| t.id == id)) {
                        Some(tab) if !pier::recent::is_no_folder(&tab.folder) => super::git_view::view(ui, &tab.folder),
                        Some(_) => {
                            ui.label(RichText::new("This conversation has no project folder.").weak());
                        }
                        None => empty(ui),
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
                waiting(ws, ui);
                let pending = ws.any_approval_pending();
                match tab.and_then(|id| ws.tabs.iter_mut().find(|t| t.id == id)) {
                    Some(tab) => {
                        super::agents_view::section(tab, ui);
                        context(tab, ui);
                        extensions(tab, ui);
                    }
                    None if !pending => empty(ui),
                    None => {}
                }
            });
        });
    });
}

/// Nothing to show yet: what will be here.
fn empty(ui: &mut egui::Ui) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let t = style::theme(ui);
        ui.add(style::image(icons::MESSAGE_SQUARE, 20.0).tint(t.dim));
        ui.add_space(4.0);
        ui.label(style::strong("Open a conversation"));
        ui.label(RichText::new("What Pi waits for, the files it changed and its context show here.").small().weak());
    });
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
    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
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
        ui.label(RichText::new("Work in it as this conversation's project? Its Git view, files and restore points follow.").small());
        ui.horizontal_wrapped(|ui| {
            if session.is_some() {
                let b = ui.add_enabled(!busy, style::primary(ui, "Continue there"));
                let b =
                    if busy { b.on_disabled_hover_text("When Pi has finished") } else { b.tip("This conversation, carried over to it") };
                if b.clicked() {
                    choice = Some(Choice::Continue);
                }
            }
            if ui.button("New conversation there").clicked() {
                choice = Some(Choice::New);
            }
            if ui.button("Stay here").clicked() {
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
                ws.close(i);
                ws.open(&path, pier::workspace::Launch::Fork(&file), wake);
            }
        }
        Choice::New => ws.open(&path, pier::workspace::Launch::New, wake),
        Choice::Stay => {}
    }
}

/// A card with its title and, at its right, a dim note.
pub(super) fn section(ui: &mut egui::Ui, title: &str, note: &str, body: impl FnOnce(&mut egui::Ui)) {
    let t = style::theme(ui);
    let top = ui.cursor().top();
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).small().strong().color(t.dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(note).small().weak()));
        });
        body(ui);
    });
    // A line under it, from edge to edge of the column: the sections are split, not boxed.
    let column = ui.clip_rect();
    let y = ui.cursor().top() + 6.0;
    if y > top {
        ui.painter().hline(column.x_range(), y, egui::Stroke::new(1.0, t.wash(0.07)));
    }
    ui.add_space(12.0);
}

/// One of the inspector's tabs: its name, lit when chosen or under the pointer.
fn inspector_tab(ui: &mut egui::Ui, name: &str, chosen: bool) -> egui::Response {
    let t = style::theme(ui);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let color = if chosen { t.fg } else { t.dim };
    let galley = ui.painter().layout_no_wrap(name.to_owned(), font, color);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(galley.size().x + 16.0, 26.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, name));
    let lit = style::hover_fade(ui, &r, r.hovered());
    if chosen {
        ui.painter().rect_filled(rect, style::radius(ui).min(6), t.wash(0.09));
    } else if lit > 0.0 {
        ui.painter().rect_filled(rect, style::radius(ui).min(6), t.wash(0.05 * lit));
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    style::focus_ring(ui, &r, rect);
    r
}

/// A small square answer button (✕ or ✓), tinted.
fn answer_button(ui: &mut egui::Ui, icon: icons::Icon, color: egui::Color32, hint: &str, enabled: bool) -> bool {
    let t = style::theme(ui);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), sense);
    let lit = style::hover_fade(ui, &r, r.hovered() && enabled);
    let fill = t.tint(color, 0.16 + 0.14 * lit);
    ui.painter().rect_filled(rect, style::radius(ui), fill);
    style::paint_icon(ui, icon, rect, 14.0, if enabled { color } else { t.dim });
    style::focus_ring(ui, &r, rect);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint));
    enabled && r.tip(hint).clicked()
}

/// Every pending approval, the oldest of each conversation: a click on its text goes there; ✕ denies, ✓ allows.
fn waiting(ws: &mut Workspace, ui: &mut egui::Ui) {
    let count = ws.waiting_approvals();
    if count == 0 {
        return;
    }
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
    section(ui, "Waiting for you", &count.to_string(), |ui| {
        let t = style::theme(ui);
        for (i, tab) in ws.tabs.iter().enumerate() {
            let Some(a) = tab.t.approvals().front() else { continue };
            // Allowed from here only when the row shows all there is to read: one short line, no red warning.
            let whole = !a.message.contains('\n') && a.message.chars().count() <= 60;
            let plain = whole && a.risks.is_empty() && a.outside.is_none() && !a.unchecked && a.connect.is_none();
            let armed = settled && tab.t.can_answer(now);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let allow_hint = if plain { "Allow" } else { "Open the conversation to allow: there is more to read" };
                    if answer_button(ui, icons::CHECK, t.fg, allow_hint, armed && plain) {
                        answer = Some((i, a.id.clone(), true));
                    }
                    if answer_button(ui, icons::X, t.red, "Deny", armed) {
                        answer = Some((i, a.id.clone(), false));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 20.0), egui::Sense::hover());
                        // Yellow, as everywhere a request waits for you (the tab, the header).
                        ui.painter().circle_filled(dot.center(), 3.5, t.yellow);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = ui.add(egui::Label::new(super::approvals::heading(a)).wrap().sense(egui::Sense::click()));
                            if !a.message.is_empty() {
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
}

/// Files this conversation wrote or edited, with how many times; a click opens one.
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
}

/// Each file the conversation wrote or edited, once: how many edits, lines added and removed, and the edits' diffs
/// (a result's diff goes with the call just before it).
pub(super) fn touched(entries: &[pier::session::transcript::Entry]) -> Vec<Touched<'_>> {
    let mut touched: Vec<Touched> = Vec::new();
    let mut last: Option<usize> = None;
    for e in entries {
        match e.kind {
            // The files Pier's agents changed in the folder itself (an agent in a worktree changes its own copy).
            Kind::Tool if e.agents.is_some() => {
                last = None;
                for agent in e.agents.iter().flat_map(|c| &c.agents).filter(|a| a.worktree.is_none()) {
                    for path in &agent.files {
                        let at = touched.iter().position(|f| &f.path == path).unwrap_or_else(|| {
                            touched.push(Touched { path: path.clone(), ..Default::default() });
                            touched.len() - 1
                        });
                        touched[at].edits += 1;
                        if !touched[at].by.contains(&agent.name) {
                            touched[at].by.push(agent.name.clone());
                        }
                    }
                }
            }
            Kind::Tool => {
                last = None;
                let (name, target) = e.tool_summary();
                if e.ok != Some(true) || !matches!(name, "edit" | "write") || target.is_empty() {
                    continue;
                }
                let at = touched.iter().position(|f| f.path == target).unwrap_or_else(|| {
                    touched.push(Touched { path: target.into_owned(), ..Default::default() });
                    touched.len() - 1
                });
                touched[at].edits += 1;
                last = Some(at);
            }
            Kind::ToolResult => {
                if let (Some(at), Some(diff)) = (last.take(), &e.diff) {
                    let f = &mut touched[at];
                    f.new |= f.diffs.is_empty() && f.removed == 0 && diff.contains("@@ -0,0 ");
                    f.added += e.diff_counts.0;
                    f.removed += e.diff_counts.1;
                    f.diffs.push(diff);
                }
            }
            _ => {}
        }
    }
    touched
}

fn files(tab: &mut Tab, ui: &mut egui::Ui) {
    let touched = touched(tab.t.entries());
    let mut open = None;
    let mut to_restore = false;
    section(ui, "Changes", "this session", |ui| {
        let t = style::theme(ui);
        if touched.is_empty() {
            ui.weak("No file changed yet.");
        }
        if !touched.is_empty() {
            open = super::review::tree(tab, ui, &touched);
            if super::review::footer(ui, &touched) {
                super::review::request(ui.ctx(), tab.id);
            }
        }
        let has_points = tab.t.entries().iter().any(|e| e.checkpoint.is_some());
        if has_points {
            let link = egui::Button::image_and_text(style::image(icons::HISTORY, 14.0).tint(t.dim), RichText::new("Restore points").weak())
                .frame_when_inactive(false);
            to_restore = ui.add(link).clicked();
        }
    });
    // In Pier's own file view, on what changed.
    if let Some(path) = open {
        super::files_view::request(ui.ctx(), tab.folder.join(&path), Some(super::files_view::Mode::Changes));
    }
    if to_restore {
        set_view(ui, View::Restore);
    }
}

/// Checkpoints taken before each message: restore puts the folder's files back (after a confirmation).
fn restore_points(tab: &mut Tab, ui: &mut egui::Ui) {
    let points: Vec<(String, String)> =
        tab.t.entries().iter().filter_map(|e| Some((e.checkpoint.clone()?, e.before.clone().unwrap_or_else(|| e.text.clone())))).collect();
    let confirm_id = super::transcript_view::confirm_id(tab.id);
    let mut confirming: Option<String> = ui.data(|d| d.get_temp(confirm_id));
    let can_restore = tab.can_restore();
    let mut restore = None;
    section(ui, "Restore points", &points.len().to_string(), |ui| {
        if points.is_empty() {
            ui.weak("Pier saves the folder's files before each of your messages.");
            return;
        }
        let t = style::theme(ui);
        for (id, before) in points.iter().rev() {
            let first = before.lines().next().unwrap_or_default();
            let row = egui::Button::image_and_text(style::image(icons::UNDO_2, 14.0).tint(t.dim), format!("Before \"{first}\""))
                .frame_when_inactive(false)
                .truncate()
                .min_size(egui::vec2(ui.available_width(), 28.0));
            let row = ui.add_enabled(can_restore, row);
            if row.tip(before).on_disabled_hover_text("Available once the run has ended").clicked() {
                confirming = Some(id.clone());
            }
            if confirming.as_ref() == Some(id) {
                ui.label(RichText::new("Put the files back as they were? Files created since are deleted. You can undo.").small().weak());
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_restore, style::primary(ui, "Restore")).clicked() {
                        restore = Some(id.clone());
                        confirming = None;
                    }
                    if ui.button("Cancel").clicked() {
                        confirming = None;
                    }
                });
            }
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

/// How full the model's window is, what the session cost, which model and mode.
fn context(tab: &Tab, ui: &mut egui::Ui) {
    let Some(stats) = tab.t.stats() else { return };
    let cost = if stats.cost >= 0.01 { format!("${:.2}", stats.cost) } else { format!("${:.4}", stats.cost) };
    let percent = stats.context_usage.as_ref().and_then(|c| c.percent);
    let note = match percent {
        Some(p) => format!("{p:.0}% · {cost}"),
        None => cost,
    };
    section(ui, "Context", &note, |ui| {
        let t = style::theme(ui);
        ui.spacing_mut().interact_size.y = 18.0;
        let pair = |ui: &mut egui::Ui, key: &str, value: String| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(key).small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(value).small()));
            });
        };
        if let Some(c) = &stats.context_usage {
            let p = c.percent.unwrap_or(0.0);
            let color = match super::status_bar::context_color(c.percent, ui.visuals()) {
                c if c == ui.visuals().hyperlink_color => t.fg,
                c => c,
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2, t.tint(t.fg, 0.12));
            let mut done = rect;
            done.set_width(rect.width() * (p / 100.0).clamp(0.0, 1.0) as f32);
            ui.painter().rect_filled(done, 2, color);
            let tokens = c.tokens.map_or_else(|| "?".to_owned(), thousands);
            pair(ui, "Used", format!("{tokens} of {} tokens", thousands(c.context_window)));
        }
        // The model, thinking and mode: the box says them, with their menus.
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
