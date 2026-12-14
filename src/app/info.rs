//! Right side, as pier-interface's: two views behind icons (Details: what waits for the user, the files this
//! conversation changed, its context; Restore: the restore points), each section a card.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{Kind, SUPERVISION_KEY, tool_summary};
use pier::workspace::{Tab, Workspace};
use std::path::Path;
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
    Restore,
    Files,
    Git,
}

fn set_view(ui: &egui::Ui, view: View) {
    ui.data_mut(|d| d.insert_temp(view_id(), view));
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
        let row = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.available_width(), 40.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            for (icon, hint, this) in [
                (icons::INFO, "Details", View::Details),
                (icons::FOLDER, "Files", View::Files),
                (icons::HISTORY, "Restore points", View::Restore),
                (icons::GIT_BRANCH, "Git", View::Git),
            ] {
                let r = style::icon_button(ui, icon, hint, view == this);
                if view == this {
                    let t = style::theme(ui);
                    let line = egui::Rect::from_min_size(egui::pos2(r.rect.left() + 4.0, row.bottom() - 2.0), egui::vec2(20.0, 2.0));
                    ui.painter().rect_filled(line, 0, t.fg);
                }
                if r.clicked() {
                    set_view(ui, this);
                }
            }
        });
        ui.advance_cursor_after_rect(row);
        // Drawn as the head's is (inside its 40 px, not under them), so the two meet as one line.
        style::hairline_under(ui, row);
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
                        files(tab, ui);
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
        ui.add(egui::Label::new(RichText::new(path.display().to_string()).small().monospace().color(t.dim)).wrap());
        ui.label(RichText::new("Work in it as this conversation's project? Its Git view, files and restore points follow.").small());
        ui.horizontal_wrapped(|ui| {
            if session.is_some() {
                let b = ui.add_enabled(!busy, style::primary(ui, "Continue there"));
                let b = if busy {
                    b.on_disabled_hover_text("When Pi has finished")
                } else {
                    b.on_hover_text("This conversation, carried over to it")
                };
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
    style::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.label(style::strong(title));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(note).small().weak()));
        });
        body(ui);
    });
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
    section(ui, "Waiting for you", &count.to_string(), |ui| {
        let t = style::theme(ui);
        for (i, tab) in ws.tabs.iter().enumerate() {
            let Some(a) = tab.t.approvals().front() else { continue };
            let armed = tab.t.can_answer(Instant::now());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if answer_button(ui, icons::CHECK, t.fg, "Allow", armed) {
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
        ws.active = i;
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
pub(super) struct Touched {
    /// As Pi wrote it: relative to the folder, or whole.
    pub path: String,
    pub edits: usize,
    pub added: usize,
    pub removed: usize,
    pub diffs: Vec<String>,
}

/// Each file the conversation wrote or edited, once: how many edits, lines added and removed, and the edits' diffs
/// (a result's diff goes with the call just before it).
pub(super) fn touched(entries: &[pier::session::transcript::Entry]) -> Vec<Touched> {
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
                    }
                }
            }
            Kind::Tool => {
                last = None;
                let (name, target) = tool_summary(&e.text);
                if e.ok != Some(true) || !matches!(name, "edit" | "write") || target.is_empty() {
                    continue;
                }
                let at = touched.iter().position(|f| f.path == target).unwrap_or_else(|| {
                    touched.push(Touched { path: target, ..Default::default() });
                    touched.len() - 1
                });
                touched[at].edits += 1;
                last = Some(at);
            }
            Kind::ToolResult => {
                if let (Some(at), Some(diff)) = (last.take(), &e.diff) {
                    let f = &mut touched[at];
                    f.added += e.diff_counts.0;
                    f.removed += e.diff_counts.1;
                    f.diffs.push(diff.clone());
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
        for f in &touched {
            let id = egui::Id::NULL.with(("changes_open", tab.id, &f.path));
            let mut shown = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            ui.horizontal(|ui| {
                let path = &f.path;
                if super::files_view::inside_by_name(&tab.folder, Path::new(path)) {
                    let chip = egui::Button::new(RichText::new(path).small().color(t.link)).fill(t.tint(t.link, 0.10)).small();
                    if ui.add(chip).tip(format!("Open {path}")).clicked() {
                        open = Some(path.clone());
                    }
                } else {
                    // Outside the project: named, not opened in Pier.
                    let chip = egui::Button::new(RichText::new(path).small().color(t.dim)).fill(t.tint(t.dim, 0.08)).small();
                    ui.add_enabled(false, chip).on_disabled_hover_text("Outside the project: Pier opens only the project's files");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let edits = if f.edits > 1 { format!("{} edits", f.edits) } else { "edited".to_owned() };
                    if f.diffs.is_empty() {
                        ui.label(RichText::new(edits).small().weak());
                        return;
                    }
                    // +added −removed, a click shows or hides the changes under the file.
                    let mut counts = egui::text::LayoutJob::default();
                    let small = egui::TextStyle::Small.resolve(ui.style());
                    counts.append(&format!("+{}", f.added), 0.0, egui::TextFormat::simple(small.clone(), t.green));
                    counts.append(&format!("−{}", f.removed), 4.0, egui::TextFormat::simple(small, t.red));
                    let hint = if shown { "Hide the changes".to_owned() } else { format!("Show the changes ({edits})") };
                    let toggle = ui.add(egui::Button::new(counts).frame_when_inactive(false).small()).tip(hint);
                    // Right while folded, turning down as the changes open.
                    let turn = super::motion::toggle(ui.ctx(), id.with("chevron"), shown, 0.16, super::motion::ease_out);
                    let half = std::f32::consts::FRAC_PI_2;
                    ui.add(style::image(icons::CHEVRON_RIGHT, 12.0).tint(t.dim).rotate(turn * half, egui::Vec2::splat(0.5)));
                    if toggle.clicked() {
                        shown = !shown;
                        ui.data_mut(|d| d.insert_temp(id, shown));
                    }
                });
            });
            if shown {
                for (n, diff) in f.diffs.iter().enumerate() {
                    super::diff_view::show(ui, ("changes_diff", tab.id, &f.path, n), diff, 240.0);
                }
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
        if let Some(m) = tab.t.model() {
            // Auto: the model it picked last, as the box says it.
            let name = match tab.t.answered_by.as_deref() {
                Some(by) if m.provider == "pier" => format!("Auto → {}", super::catalog::model_label(by)),
                _ => m.name.clone().unwrap_or_else(|| m.id.clone()),
            };
            pair(ui, "Model", name);
        }
        if let Some(level) = tab.t.thinking() {
            pair(ui, "Thinking", level.to_owned());
        }
        if let Some(mode) = tab.mode() {
            pair(ui, "Mode", mode.to_owned());
        }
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
