//! What a conversation changed, three ways: the Changes tree on the right (folders, then files with their lines
//! added and removed), the chips over the composer (agents at work, what changed), and the Changes page in the middle
//! (every diff of the session one after another, a click on a line writes a note to Pi in the composer), which also shows
//! what a commit changed.

use super::info::Touched;
use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::git::{Commit, CommitChanges};
use pier::session::diff::{LineKind, classify};
use pier::workspace::Tab;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The commit whose changes show in the middle.
#[derive(Clone)]
pub struct OpenCommit {
    root: PathBuf,
    pub commit: Commit,
    /// Empty while git reads it.
    changes: Arc<OnceLock<Result<CommitChanges, String>>>,
}

type Request = (u64, Option<OpenCommit>);

fn request_id() -> egui::Id {
    egui::Id::NULL.with("review request")
}

/// Asks for the Changes page of conversation `tab_id`.
pub fn request(ctx: &egui::Context, tab_id: u64) {
    ctx.data_mut(|d| d.insert_temp::<Request>(request_id(), (tab_id, None)));
}

/// Asks for what `commit` changed, over conversation `tab_id`.
pub(super) fn request_commit(ctx: &egui::Context, tab_id: u64, root: &Path, commit: &Commit) {
    let open = OpenCommit { root: root.to_path_buf(), commit: commit.clone(), changes: Arc::default() };
    let (asked, ctx2) = (open.clone(), ctx.clone());
    std::thread::spawn(move || {
        _ = asked.changes.set(pier::git::commit_changes(&asked.root, &asked.commit.hash));
        ctx2.request_repaint();
    });
    ctx.data_mut(|d| d.insert_temp::<Request>(request_id(), (tab_id, Some(open))));
}

/// The conversation whose Changes page was asked for this frame, and the commit to show there if it is not for its own.
pub fn take_request(ctx: &egui::Context) -> Option<Request> {
    ctx.data_mut(|d| d.remove_temp(request_id()))
}

/// `path` as the tree shows it: relative to the folder when inside it, with `/`.
pub(super) fn shown_path(folder: &Path, path: &str) -> String {
    let p = Path::new(path);
    let relative = p.strip_prefix(folder).unwrap_or(p);
    relative.to_string_lossy().replace('\\', "/")
}

/// The folder part and the name of a shown path (`src/app`, `mod.rs`); a file at the top has no folder.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// `+a −r` in small green and red.
pub(super) fn counts(ui: &egui::Ui, added: usize, removed: usize) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    append_counts(ui, &mut job, 0.0, added, removed);
    job
}

/// The same at the end of a line of words, `lead` points after them.
pub(super) fn append_counts(ui: &egui::Ui, job: &mut egui::text::LayoutJob, lead: f32, added: usize, removed: usize) {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    job.append(&format!("+{added}"), lead, egui::TextFormat::simple(small.clone(), t.green));
    job.append(&format!("−{removed}"), 4.0, egui::TextFormat::simple(small, t.red));
}

/// How many files, and their lines.
pub(super) fn total(ui: &mut egui::Ui, touched: &[Touched]) {
    ui.label(pier::text::count(touched.len(), "file"));
    if touched.iter().any(|f| !f.diffs.is_empty()) {
        let (a, r) = touched.iter().fold((0, 0), |s, f| (s.0 + f.added, s.1 + f.removed));
        ui.label(counts(ui, a, r));
    }
}

/// What a file's row says at its right: the agent that wrote it, "new", or its lines ("written" when they are not known:
/// a very long file, or a conversation from before Pier kept them).
fn side(ui: &egui::Ui, f: &Touched) -> egui::text::LayoutJob {
    let t = style::theme(ui);
    match f.by.as_slice() {
        by if f.diffs.is_empty() && !by.is_empty() => super::info::small(ui, &format!("by {}", by.join(", ")), t.dim),
        _ if f.diffs.is_empty() && f.added + f.removed > 0 => counts(ui, f.added, f.removed),
        _ if !f.why.is_empty() => super::info::small(ui, f.word, t.dim),
        _ if f.diffs.is_empty() => super::info::small(ui, "written", t.dim),
        _ if f.new && f.removed == 0 => super::info::small(ui, "new", t.green),
        _ => counts(ui, f.added, f.removed),
    }
}

/// A changed file's row, here and on the Changes page: its name, its folder, what changed; a button opens it whole, there
/// when the row is pointed at, focused or `unfolded`. Whether the row, then the button, was clicked.
fn file_row(ui: &mut egui::Ui, folder: &Path, f: &Touched, icon: icons::Icon, id: egui::Id, unfolded: bool) -> (bool, bool) {
    let shown = shown_path(folder, &f.path);
    let (dir, name) = split(&shown);
    let inside = super::files_view::inside_by_name(folder, Path::new(&f.path));
    // An agent and Pi both wrote it: its lines are Pi's, the agent named beside its folder.
    let after = match f.by.as_slice() {
        by if f.diffs.is_empty() || by.is_empty() => dir.to_owned(),
        by if dir.is_empty() => format!("by {}", by.join(", ")),
        by => format!("{dir} · by {}", by.join(", ")),
    };
    let right = side(ui, f);
    let taken = ui.fonts_mut(|x| x.layout_job(right.clone())).size().x;
    let r = super::info::file_row(ui, icon, name, &after, right, !inside, 24.0);
    let button = id.with("open the file");
    let mut whole = false;
    if inside && !f.gone && (r.contains_pointer() || r.has_focus() || unfolded || ui.memory(|m| m.has_focus(button))) {
        let spot = egui::Rect::from_center_size(egui::pos2(r.rect.right() - taken - 20.0, r.rect.center().y), egui::Vec2::splat(24.0));
        let sensed = ui.interact(spot, button, egui::Sense::click());
        whole = style::icon_button_in(ui, spot, sensed, icons::EXTERNAL_LINK, "Open the file", false).clicked();
    }
    let r = if f.gone {
        r.tip(format!("{shown}\nNot in the folder any more"))
    } else if inside {
        r.tip(&shown)
    } else {
        r.tip(format!("{shown}\nOutside the project: Pier opens only the project's files"))
    };
    (r.clicked(), whole)
}

/// The Changes list: a row per file. A click shows its edits under it (or opens it, when an agent wrote it: there is
/// no edit to show). Returns the file to open (as Pi named it).
pub(super) fn tree(tab: &Tab, ui: &mut egui::Ui, touched: &[Touched]) -> Option<String> {
    let mut open = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for f in touched {
        let id = egui::Id::NULL.with(("changes_open", tab.id, &f.path));
        let mut unfolded = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let icon = super::files_view::file_icon(Path::new(&f.path));
        let (clicked, whole) = file_row(ui, &tab.folder, f, icon, id, unfolded);
        if whole || (clicked && f.diffs.is_empty() && super::files_view::inside_by_name(&tab.folder, Path::new(&f.path))) {
            open = Some(f.path.clone());
        } else if clicked && !f.diffs.is_empty() {
            unfolded = !unfolded;
            ui.data_mut(|d| d.insert_temp(id, unfolded));
        }
        super::motion::section(ui, id.with("room"), unfolded, true, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for (n, diff) in f.diffs.iter().enumerate() {
                super::diff_view::show(ui, ("changes_diff", tab.id, &f.path, n), diff, 240.0);
            }
            ui.add_space(8.0);
        });
    }
    open
}

/// A chip over the composer: tinted, small text, lit under the pointer when it does something.
fn chip(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui), clickable: bool, hint: &str) -> bool {
    let t = style::theme(ui);
    let sense = if clickable { egui::Sense::click() } else { egui::Sense::hover() };
    let inner = egui::Frame::new()
        .fill(t.wash(0.06))
        .corner_radius(style::radius(ui).min(7))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.horizontal(content);
        });
    let r = ui.interact(inner.response.rect, ui.auto_id_with(("summary chip", hint)), sense);
    if clickable && r.hovered() {
        ui.painter().rect_filled(inner.response.rect, style::radius(ui).min(7), t.wash(0.05));
    }
    if clickable {
        style::focus_ring(ui, &r, inner.response.rect);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hint));
    }
    let r = if clickable { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r };
    r.tip(hint).clicked()
}

/// The chips over the composer: the agents at work (a click shows them on the right) and, unless the right column says
/// it (`beside`), what changed (a click opens the Changes page). The cost and the steps are said elsewhere (the ring, the line under the chips).
pub fn summary(tab: &Tab, ui: &mut egui::Ui, beside: bool) {
    let touched = if beside { Vec::new() } else { super::info::touched(&tab.folder, tab.t.entries()) };
    let busy = tab
        .t
        .entries()
        .iter()
        .filter_map(|e| e.agents.as_deref())
        .flat_map(|c| c.agents.iter())
        .filter(|a| a.status == pier::session::agents::Status::Running)
        .count();
    let (room, open) = (egui::Id::NULL.with(("summary room", tab.id)), !touched.is_empty() || busy > 0);
    if super::motion::unfolded(ui.ctx(), room, open) == 0.0 && !open {
        return;
    }
    egui::Panel::bottom(("summary", tab.id)).min_size(0.0).frame(style::clear(0)).show_separator_line(false).show(ui, |ui| {
        super::motion::section(ui, room, open, false, |ui| {
            style::clear(egui::Margin { left: 24, right: 24, top: 6, bottom: 0 }).show(ui, |ui| {
                let t = style::theme(ui);
                // Lined up with the composer, in the reading column.
                style::in_column(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if busy > 0 {
                            let label = format!("{} at work", pier::text::count(busy, "agent"));
                            let show = chip(
                                ui,
                                |ui| {
                                    ui.add(style::image(icons::BOT, 12.0).tint(t.dim));
                                    ui.label(RichText::new(label).small().color(t.fg));
                                },
                                true,
                                "Show them on the right",
                            );
                            if show {
                                super::info::show_overview(ui);
                            }
                        }
                        if !touched.is_empty() {
                            let open = chip(ui, |ui| changed_label(ui, tab, &touched), true, "Review every change of this conversation");
                            if open {
                                request(ui.ctx(), tab.id);
                            }
                        }
                    })
                });
            });
        });
    });
}

/// What changed, in a chip: one file by its name, more by their count; then their lines, or "new" or the agent that
/// wrote them (no diff to count).
fn changed_label(ui: &mut egui::Ui, tab: &Tab, touched: &[Touched]) {
    let t = style::theme(ui);
    ui.add(style::image(icons::FILE_DIFF, 12.0).tint(t.dim));
    let name = match touched {
        [one] => split(&shown_path(&tab.folder, &one.path)).1.to_owned(),
        _ => format!("{} files", touched.len()),
    };
    ui.label(RichText::new(name).small().color(t.fg));
    let (added, removed) = touched.iter().fold((0, 0), |s, f| (s.0 + f.added, s.1 + f.removed));
    if touched.iter().any(|f| !f.diffs.is_empty()) {
        ui.label(counts(ui, added, removed));
    } else if touched.iter().all(|f| f.new) {
        ui.label(RichText::new("new").small().color(t.green));
    } else {
        let mut by: Vec<&str> = touched.iter().flat_map(|f| &f.by).map(String::as_str).collect();
        by.sort_unstable();
        by.dedup();
        let how = if by.is_empty() { "written".to_owned() } else { format!("by {}", by.join(", ")) };
        ui.label(RichText::new(how).small().color(t.dim));
    }
}

/// A line of a diff with the numbers it has in the old and the new file (none for a header).
struct Line<'a> {
    kind: LineKind,
    text: &'a str,
    old: Option<usize>,
    new: Option<usize>,
}

/// `@@ -a,b +c,d @@`: where the old and the new lines start.
fn hunk_start(line: &str) -> Option<(usize, usize)> {
    let mut parts = line.split_whitespace().skip(1);
    let old = parts.next()?.trim_start_matches('-').split(',').next()?.parse().ok()?;
    let new = parts.next()?.trim_start_matches('+').split(',').next()?.parse().ok()?;
    Some((old, new))
}

/// A diff's lines, numbered: context in both files, added in the new one, removed in the old one.
fn numbered(diff: &str) -> Vec<Line<'_>> {
    let (mut old, mut new) = (0, 0);
    classify(diff)
        .into_iter()
        .filter(|(kind, _)| *kind != LineKind::Header)
        .map(|(kind, text)| {
            let (o, n) = match kind {
                LineKind::Hunk => {
                    (old, new) = hunk_start(text).unwrap_or((old, new));
                    (None, None)
                }
                LineKind::Added => {
                    new += 1;
                    (None, Some(new - 1))
                }
                LineKind::Removed => {
                    old += 1;
                    (Some(old - 1), None)
                }
                LineKind::Context => {
                    (old, new) = (old + 1, new + 1);
                    (Some(old - 1), Some(new - 1))
                }
                _ => (None, None),
            };
            Line { kind, text, old: o, new: n }
        })
        .collect()
}

/// The note being written: on which file and line of which diff, and its words.
#[derive(Clone, Default)]
struct Note {
    file: String,
    diff: usize,
    line: usize,
    text: String,
    /// Its field has been given the keyboard, once: it does not take it back from the search.
    focused: bool,
}

/// Where a note goes, for Pi: the file, the line's number and its words, since the file may have changed since that
/// edit. A removed line has no number in the file as it is now.
fn place(file: &str, line: &Line) -> String {
    let code = pier::text::shorten(line.text.get(1..).unwrap_or_default().trim(), 80);
    let place = match line.new {
        // A document has no numbered lines for Pi: the words say where.
        _ if pier::document::kind(Path::new(file)).is_some() => file.to_owned(),
        Some(n) => format!("{file}:{n}"),
        None => format!("{file}, removed line"),
    };
    match code.as_str() {
        "" => place,
        c if c.contains('`') => format!("{place} `` {c} ``"),
        c => format!("{place} `{c}`"),
    }
}

/// Lines of a file shown on the page when only the file says what an agent wrote; the rest is a click away.
const WHOLE_LINES: usize = 40;

/// A file as it is now, its first lines and how many more, or why it cannot be shown.
type Whole = std::sync::Arc<Result<(Vec<String>, usize), String>>;

const OUTSIDE: &str = "Outside the project: Pier shows only the project's files.";

/// `file` of `folder` as it is on disk, looked at every two seconds and read again when it was written since. Not one a
/// link of the project leads out to.
fn whole(ui: &egui::Ui, folder: &Path, file: &str) -> Whole {
    type Kept = (f64, Option<std::time::SystemTime>, Whole);
    let path = &folder.join(file);
    let id = egui::Id::NULL.with(("changes whole file", path));
    let now = ui.input(|i| i.time);
    let kept: Option<Kept> = ui.data(|d| d.get_temp(id));
    if let Some((at, _, whole)) = &kept
        && now - at < 2.0
    {
        return whole.clone();
    }
    let written = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let whole = match kept {
        _ if !super::files_view::inside(folder, path) => std::sync::Arc::new(Err(OUTSIDE.to_owned())),
        Some((_, before, whole)) if before == written && written.is_some() => whole,
        _ if written.is_none() => std::sync::Arc::new(Err("It is not in the folder any more.".to_owned())),
        _ => std::sync::Arc::new(super::files_view::text_of(path).map(|text| {
            let lines: Vec<String> = text.lines().take(WHOLE_LINES).map(|l| format!(" {l}")).collect();
            (lines, text.lines().count().saturating_sub(WHOLE_LINES))
        })),
    };
    ui.data_mut(|d| d.insert_temp::<Kept>(id, (now, written, whole.clone())));
    whole
}

/// The Changes page: every file the conversation changed, its diffs one after another, numbered. A click on a line
/// opens a note under it; Enter adds it to the composer after the file and line it is on. With a `commit`, its changes
/// in place of the conversation's. Returns true when closed.
pub fn page(tab: &mut Tab, ui: &mut egui::Ui, commit: Option<&OpenCommit>) -> bool {
    let t = style::theme(ui);
    let changes = commit.and_then(|c| c.changes.get());
    let (folder, touched) = match commit {
        None => (tab.folder.clone(), super::info::touched(&tab.folder, tab.t.entries())),
        Some(c) => (c.root.clone(), changes.and_then(|c| c.as_ref().ok()).map(of_commit).unwrap_or_default()),
    };
    let hash = commit.map(|c| c.commit.hash.as_str());
    let note_id = egui::Id::NULL.with(("review note", tab.id, hash));
    let added_id = egui::Id::NULL.with(("review note added", tab.id));
    let mut note: Option<Note> = ui.data(|d| d.get_temp(note_id));
    let mut closed = false;
    let mut add_note = None;
    let mut open = None;
    let tab_id = tab.id;
    let fold_id = |f: &Touched| egui::Id::NULL.with(("changes page folded", tab_id, hash, &f.path));
    // A commit's picture, or a file only renamed: its row says it all.
    let at_first = |f: &Touched| commit.is_some() && f.diffs.is_empty();
    let is_folded = |ui: &egui::Ui, f: &Touched| ui.data(|d| d.get_temp::<bool>(fold_id(f))).unwrap_or(at_first(f));
    let hint = |ui: &mut egui::Ui| {
        // Where there is room for it.
        if ui.available_width() > 230.0 {
            ui.add_space(style::space::S);
            let shown = ui.data(|d| d.get_temp::<f64>(added_id));
            if shown.is_some_and(|at| ui.input(|i| i.time) - at < 3.0) {
                ui.label(RichText::new("Note added to your message").small().color(t.green));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                ui.label(RichText::new("Click a line to leave Pi a note").small().weak());
            }
        }
    };
    egui::Panel::top(("review head", tab.id, commit.is_some())).frame(style::clear(egui::Margin::symmetric(24, 8))).show(ui, |ui| {
        super::info::head(
            ui,
            |ui| {
                closed = style::icon_button(ui, icons::ARROW_LEFT, "Back to the conversation", false).clicked();
                if let Some(c) = commit {
                    ui.add(egui::Label::new(style::strong(&c.commit.subject)).truncate()).tip(&c.commit.subject);
                } else {
                    total(ui, &touched);
                    hint(ui);
                }
            },
            |ui| {
                if touched.len() > 1 {
                    let all = touched.iter().all(|f| is_folded(ui, f));
                    let words = RichText::new(if all { "Unfold all" } else { "Fold all" }).color(t.dim);
                    if ui.add(egui::Button::new(words).frame_when_inactive(false)).clicked() {
                        ui.data_mut(|d| {
                            for f in &touched {
                                d.insert_temp(fold_id(f), !all);
                            }
                        });
                    }
                }
            },
        );
        if let Some(OpenCommit { commit: c, .. }) = commit {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} · {} · {}", c.short, c.author, c.when)).small().weak());
                if !touched.is_empty() {
                    ui.add_space(style::space::S);
                    total(ui, &touched);
                    hint(ui);
                }
            });
        }
    });
    egui::CentralPanel::default().frame(style::clear(egui::Margin { left: 24, right: 24, top: 4, bottom: 12 })).show(ui, |ui| {
        style::scrolled(ui, egui::ScrollArea::vertical().id_salt(hash).auto_shrink([false, false]), [false, true], |ui| {
            match (commit, changes) {
                (None, _) if touched.is_empty() => super::info::nothing(ui, "No changes yet", "Files Pi writes or edits show here."),
                (None, _) => {}
                (_, None) => {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        style::spinner(ui, rect, 12.0, t.dim);
                        ui.label(RichText::new("Reading the commit…").small().weak());
                    });
                }
                (_, Some(Err(why))) => super::info::nothing(ui, "Not read", why),
                (_, Some(Ok(c))) => {
                    if !c.text.is_empty() {
                        ui.label(&c.text);
                        ui.add_space(style::space::L);
                    }
                    if touched.is_empty() {
                        super::info::nothing(ui, "No file changed", "This commit has a message only.");
                    }
                }
            }
            for (n, f) in touched.iter().enumerate() {
                let shown = shown_path(&folder, &f.path);
                let inside = super::files_view::inside_by_name(&folder, Path::new(&f.path));
                let language = super::files_view::language(Path::new(&f.path));
                if n > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
                    ui.add_space(style::space::XS);
                }
                let mut folded = is_folded(ui, f);
                let icon = if folded { icons::CHEVRON_RIGHT } else { icons::CHEVRON_DOWN };
                let (clicked, whole_file) = file_row(ui, &folder, f, icon, fold_id(f), false);
                if whole_file {
                    open = Some(folder.join(&f.path));
                } else if clicked {
                    folded = !folded;
                    ui.data_mut(|d| d.insert_temp(fold_id(f), folded));
                }
                super::motion::section(ui, fold_id(f).with("room"), !folded, false, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(style::space::XS);
                    // An agent's file has no diff here: the file itself, as it is now.
                    let now = (f.diffs.is_empty() && inside && commit.is_none()).then(|| whole(ui, &folder, &f.path));
                    let mut parts: Vec<Vec<Line>> = f.diffs.iter().map(|d| numbered(d)).collect();
                    match now.as_deref() {
                        Some(Ok((lines, _))) => parts.push(
                            lines
                                .iter()
                                .enumerate()
                                .map(|(i, text)| Line { kind: LineKind::Context, text, old: None, new: Some(i + 1) })
                                .collect(),
                        ),
                        Some(Err(why)) => {
                            ui.label(RichText::new(why).small().color(t.dim));
                        }
                        None if f.diffs.is_empty() => {
                            ui.label(RichText::new(if commit.is_some() { f.why } else { OUTSIDE }).small().color(t.dim));
                        }
                        None => {}
                    }
                    for (d, lines) in parts.iter().enumerate() {
                        // The lines down to the one with a note, the note, then the others.
                        let noted = note.as_ref().filter(|x| x.file == f.path && x.diff == d).map(|x| x.line);
                        let cut = noted.map_or(lines.len(), |n| (n + 1).min(lines.len()));
                        let mut clicked = None;
                        for (from, part) in [(0, &lines[..cut]), (cut, &lines[cut..])] {
                            rows_in_sight(ui, part.len(), |ui, i| {
                                if diff_line(ui, lines, from + i, noted == Some(from + i), language) {
                                    clicked = Some(from + i);
                                }
                            });
                            if from == 0
                                && let Some(line) = noted.and_then(|n| lines.get(n))
                                && let Some(x) = note.as_mut()
                            {
                                match note_editor(ui, x) {
                                    Some(true) => {
                                        let place = place(&shown, line);
                                        // The file may have changed since: Pi is told which one it was.
                                        let place = commit.map_or(place.clone(), |c| format!("In commit {}, {place}", c.commit.short));
                                        add_note = Some(format!("{place}: {}", x.text.trim()));
                                    }
                                    Some(false) => add_note = Some(String::new()),
                                    None => {}
                                }
                            }
                        }
                        if let Some(line) = clicked {
                            // What was being written goes to the new line: a click never loses it.
                            let text = note.take().map(|n| n.text).unwrap_or_default();
                            note = Some(Note { file: f.path.clone(), diff: d, line, text, focused: false });
                            ui.ctx().request_repaint();
                        }
                    }
                    if let Some(Ok((_, more))) = now.as_deref()
                        && *more > 0
                    {
                        ui.add_space(style::space::XS);
                        let more = pier::text::count(*more, "more line");
                        ui.label(RichText::new(format!("{more}: open the file to see them all.")).small().color(t.dim));
                    }
                    ui.add_space(style::space::L);
                });
                ui.add_space(style::space::XS);
            }
            if let Some(Ok(CommitChanges { more: more @ 1.., .. })) = changes {
                ui.label(RichText::new(format!("{} not shown", pier::text::count(*more, "more file"))).small().weak());
            }
        });
    });
    if let Some(path) = open {
        super::files_view::request(ui.ctx(), path, None);
    }
    if let Some(text) = add_note {
        if !text.is_empty() {
            if !tab.input.is_empty() && !tab.input.ends_with('\n') {
                tab.input.push('\n');
            }
            tab.input.push_str(&text);
            let now = ui.input(|i| i.time);
            ui.data_mut(|d| d.insert_temp(added_id, now));
        }
        note = None;
    }
    ui.data_mut(|d| match &note {
        Some(n) => {
            d.insert_temp(note_id, n.clone());
        }
        None => d.remove::<Note>(note_id),
    });
    closed
}

/// A commit's files, as the page draws a conversation's.
fn of_commit(c: &CommitChanges) -> Vec<Touched<'_>> {
    c.files
        .iter()
        .map(|f| Touched {
            path: f.path.clone(),
            added: f.added,
            removed: f.removed,
            new: f.diff.contains("@@ -0,0 "),
            diffs: if f.diff.is_empty() { Vec::new() } else { vec![&f.diff] },
            word: f.word,
            why: &f.why,
            gone: f.gone,
            ..Default::default()
        })
        .collect()
}

fn row_height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Monospace) + 4.0
}

/// `count` lines of `row_height`, only those in sight drawn (`draw`, by their place): a change set of thousands of lines
/// costs no more than a screenful.
fn rows_in_sight(ui: &mut egui::Ui, count: usize, mut draw: impl FnMut(&mut egui::Ui, usize)) {
    let height = row_height(ui);
    let (top, clip) = (ui.cursor().top(), ui.clip_rect());
    let first = ((clip.top() - top) / height).floor().clamp(0.0, count as f32) as usize;
    let last = ((clip.bottom() - top) / height).ceil().clamp(first as f32, count as f32) as usize;
    // Those left out keep their room, and their ids: what comes after is the same widget wherever the page is scrolled.
    ui.add_space(first as f32 * height);
    ui.skip_ahead_auto_ids(first);
    (first..last).for_each(|i| draw(ui, i));
    ui.skip_ahead_auto_ids(count - last);
    ui.add_space((count - last) as f32 * height);
}

/// The lines' numbers, before the lines.
const GUTTER: f32 = 56.0;

/// Line `i` of `lines`, numbered: its numbers, its sign and text in its colour, tinted when added or removed, lit under the
/// pointer. `gutter`: the width its numbers take. True on a click (a note to open), never for a hunk's header.
fn diff_line(ui: &mut egui::Ui, lines: &[Line], i: usize, noted: bool, language: Option<&str>) -> bool {
    let line = &lines[i];
    let t = style::theme(ui);
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let clickable = !matches!(line.kind, LineKind::Hunk | LineKind::Note);
    let sense = if clickable { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_height(ui)), sense);
    ui.painter().rect_filled(rect, 0, super::diff_view::ground(&t, line.kind));
    if clickable && (r.hovered() || noted) {
        ui.painter().rect_filled(rect, 0, t.tint(t.accent, 0.14));
    }
    // Its number in the file it is in: the new one, or the old one for a line that goes.
    let y = rect.center().y;
    let number = line.new.or(line.old).map(|n| n.to_string()).unwrap_or_default();
    ui.painter().text(
        egui::pos2(rect.left() + GUTTER - 12.0, y),
        egui::Align2::RIGHT_CENTER,
        number,
        mono.clone(),
        t.dim.gamma_multiply(0.8),
    );
    // As much of the line as the page is wide, the rest under the pointer (a line can be a whole minified file).
    let letters = ((rect.width() - GUTTER) / ui.fonts_mut(|f| f.glyph_width(&mono, ' '))).max(2.0) as usize;
    let cut = line.text.char_indices().nth(letters).and_then(|_| line.text.char_indices().nth(letters - 1)).map(|(i, _)| i);
    let shown = cut.map_or(std::borrow::Cow::Borrowed(line.text), |i| format!("{}…", &line.text[..i]).into());
    let painter = ui.painter().with_clip_rect(rect);
    let changed = super::diff_view::changed(ui, |k| lines.get(k).map(|l| (l.kind, l.text)), i);
    let job = super::diff_view::line_job(ui, line.kind, &shown, language, &changed);
    let words = ui.fonts_mut(|f| f.layout_job(job));
    painter.galley(egui::pos2(rect.left() + GUTTER, y - words.size().y / 2.0), words, t.fg);
    if clickable {
        style::focus_ring(ui, &r, rect);
        let at = line.new.or(line.old).unwrap_or_default();
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Line {at}: {}", line.text.get(..200).unwrap_or(line.text)))
        });
    }
    let r = if cut.is_some() && r.hovered() { r.tip(line.text.chars().take(2000).collect::<String>()) } else { r };
    clickable && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The note under a line: a field (focused), Enter adds it, Escape or Cancel drops it. Some(true): add it;
/// Some(false): dropped.
fn note_editor(ui: &mut egui::Ui, note: &mut Note) -> Option<bool> {
    let mut out = None;
    egui::Frame::new().inner_margin(egui::Margin { left: GUTTER as i8, right: 12, top: 6, bottom: 8 }).show(ui, |ui| {
        let id = egui::Id::NULL.with(("review note field", &note.file, note.diff, note.line));
        let edit = egui::TextEdit::singleline(&mut note.text).id(id).hint_text("A note for Pi on this line").desired_width(f32::INFINITY);
        let r = ui.add(edit);
        if !std::mem::replace(&mut note.focused, true) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        // Not the Escape that closes a menu: the words would go with it.
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape)) && !style::keys_before(ui.ctx()).1;
        ui.horizontal(|ui| {
            let add = ui.add_enabled(!note.text.trim().is_empty(), style::primary(ui, "Add to my message")).clicked();
            if add || (enter && !note.text.trim().is_empty()) {
                out = Some(true);
            }
            if ui.add(style::button(ui, "Cancel")).clicked() || escape {
                out = Some(false);
            }
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diffs_lines_are_numbered_in_both_files() {
        let diff = "--- a/x\n+++ b/x\n@@ -3,3 +3,3 @@\n one\n-two\n+deux\n three";
        let lines = numbered(diff);
        let nums: Vec<_> = lines.iter().map(|l| (l.old, l.new)).collect();
        assert_eq!(nums, [(None, None), (Some(3), Some(3)), (Some(4), None), (None, Some(4)), (Some(5), Some(5))]);
    }

    #[test]
    fn a_note_says_the_line_it_is_on() {
        let place = |kind, text, old, new| place("src/a.rs", &Line { kind, text, old, new });
        assert_eq!(place(LineKind::Added, "+    let n = 42;", None, Some(42)), "src/a.rs:42 `let n = 42;`");
        assert_eq!(place(LineKind::Removed, "-let n = 41;", Some(42), None), "src/a.rs, removed line `let n = 41;`");
        assert_eq!(place(LineKind::Context, " // `n`", Some(7), Some(7)), "src/a.rs:7 `` // `n` ``");
        assert_eq!(place(LineKind::Added, "+", None, Some(3)), "src/a.rs:3");
        assert_eq!(place(LineKind::Added, &format!("+{}", "é".repeat(200)), None, Some(1)), format!("src/a.rs:1 `{}…`", "é".repeat(80)));
    }

    #[test]
    fn a_path_shows_from_its_folder() {
        assert_eq!(shown_path(Path::new("C:/work/blog"), "C:/work/blog/src/a.rs"), "src/a.rs");
        assert_eq!(split("src/app/mod.rs"), ("src/app", "mod.rs"));
        assert_eq!(split("README.md"), ("", "README.md"));
    }
}
