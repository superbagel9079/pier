//! What a conversation changed, three ways: the Changes tree on the right (folders, then files with their lines
//! added and removed), the chips over the composer (agents at work, what changed), and the Changes page in the middle
//! (every diff of the session one after another, a click on a line writes a note to Pi in the composer).

use super::info::Touched;
use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::session::diff::{LineKind, classify};
use pier::workspace::Tab;
use std::path::Path;

fn request_id() -> egui::Id {
    egui::Id::NULL.with("review request")
}

/// Asks for the Changes page of conversation `tab_id`.
pub fn request(ctx: &egui::Context, tab_id: u64) {
    ctx.data_mut(|d| d.insert_temp(request_id(), tab_id));
}

/// The conversation whose Changes page was asked for this frame.
pub fn take_request(ctx: &egui::Context) -> Option<u64> {
    ctx.data_mut(|d| d.remove_temp(request_id()))
}

/// `path` as the tree shows it: relative to the folder when inside it, with `/`.
fn shown_path(folder: &Path, path: &str) -> String {
    let p = Path::new(path);
    let relative = p.strip_prefix(folder).unwrap_or(p);
    relative.to_string_lossy().replace('\\', "/")
}

/// The folder part and the name of a shown path (`src/app`, `mod.rs`); a file at the top has no folder.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// `+a −r` in small green and red.
fn counts(ui: &egui::Ui, added: usize, removed: usize) -> egui::text::LayoutJob {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(&format!("+{added}"), 0.0, egui::TextFormat::simple(small.clone(), t.green));
    job.append(&format!("−{removed}"), 4.0, egui::TextFormat::simple(small, t.red));
    job
}

/// The Changes list: one line per file (its icon, its name, its folder in grey, the agent that wrote it), and on the
/// right what changed ("new", its lines, or "edited" when an agent wrote it). The name opens the file; the counts
/// show its edits under it. Returns the file to open (as Pi named it).
pub(super) fn tree(tab: &Tab, ui: &mut egui::Ui, touched: &[Touched]) -> Option<String> {
    let t = style::theme(ui);
    let mut open = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for f in touched {
        let shown = shown_path(&tab.folder, &f.path);
        let (dir, name) = split(&shown);
        let id = egui::Id::NULL.with(("changes_open", tab.id, &f.path));
        let mut unfolded = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.set_min_height(24.0);
            let path = Path::new(&shown);
            ui.add(style::image(super::files_view::file_icon(path), 14.0).tint(super::files_view::kind_color(path, &t)));
            let inside = super::files_view::inside_by_name(&tab.folder, Path::new(&f.path));
            let label = ui.add(egui::Label::new(RichText::new(name).color(if inside { t.fg } else { t.dim })).sense(egui::Sense::click()));
            if inside {
                if label.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Open {shown}")).clicked() {
                    open = Some(f.path.clone());
                }
            } else {
                label.tip("Outside the project: Pier opens only the project's files");
            }
            // Its folder, then who wrote it, both quiet; cut before the right side rather than under it.
            let quiet = match f.by.as_slice() {
                [] => dir.to_owned(),
                by if dir.is_empty() => by.join(", "),
                by => format!("{dir} · {}", by.join(", ")),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if f.diffs.is_empty() {
                    let (word, color) = if f.new { ("new", t.green) } else { ("edited", t.yellow) };
                    ui.label(RichText::new(word).small().color(color)).tip("Written by an agent: open it to see it");
                } else {
                    let what = if f.new && f.removed == 0 {
                        let mut job = egui::text::LayoutJob::default();
                        let small = egui::TextStyle::Small.resolve(ui.style());
                        job.append("new", 0.0, egui::TextFormat::simple(small, t.green));
                        job
                    } else {
                        counts(ui, f.added, f.removed)
                    };
                    let hint = if unfolded { "Hide the changes" } else { "Show the changes here" };
                    if ui.add(egui::Button::new(what).frame_when_inactive(false).small()).tip(hint).clicked() {
                        unfolded = !unfolded;
                        ui.data_mut(|d| d.insert_temp(id, unfolded));
                    }
                }
                if !quiet.is_empty() {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(quiet).small().color(t.dim)).truncate());
                    });
                }
            });
        });
        if unfolded {
            for (n, diff) in f.diffs.iter().enumerate() {
                super::diff_view::show(ui, ("changes_diff", tab.id, &f.path, n), diff, 240.0);
            }
        }
    }
    open
}

/// Under the list: how many files and their lines, and the way to the Changes page. True when it was asked for.
pub(super) fn footer(ui: &mut egui::Ui, touched: &[Touched]) -> bool {
    let t = style::theme(ui);
    let mut review = false;
    ui.add_space(4.0);
    let line = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), line, egui::Stroke::new(1.0, t.wash(0.06)));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let files = touched.len();
        ui.label(RichText::new(format!("{files} file{}", if files == 1 { "" } else { "s" })).small().color(t.dim));
        if touched.iter().any(|f| !f.diffs.is_empty()) {
            let (a, r) = touched.iter().fold((0, 0), |s, f| (s.0 + f.added, s.1 + f.removed));
            ui.label(counts(ui, a, r));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let link = egui::Button::image_and_text(
                style::image(icons::ARROW_RIGHT, 12.0).tint(t.dim),
                RichText::new("Review all").small().color(t.dim),
            )
            .frame_when_inactive(false)
            .small();
            review = ui.add(link).tip("Every change of this conversation, in the middle").clicked();
        });
    });
    review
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
    let r = if clickable { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r };
    r.tip(hint).clicked()
}

/// The chips over the composer: the agents at work (a click shows them on the right) and what changed (a click
/// opens the Changes page). The cost and the steps are said elsewhere (the ring, the line under the chips).
pub fn summary(tab: &Tab, ui: &mut egui::Ui) {
    let touched = super::info::touched(tab.t.entries());
    let busy = tab
        .t
        .entries()
        .iter()
        .filter_map(|e| e.agents.as_deref())
        .flat_map(|c| c.agents.iter())
        .filter(|a| a.status == pier::session::agents::Status::Running)
        .count();
    if touched.is_empty() && busy == 0 {
        return;
    }
    egui::Panel::bottom(("summary", tab.id))
        .frame(style::clear(egui::Margin { left: 24, right: 24, top: 6, bottom: 0 }))
        .show_separator_line(false)
        .show(ui, |ui| {
            let t = style::theme(ui);
            // Lined up with the composer, in the reading column.
            style::in_column(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if busy > 0 {
                        let label = format!("{busy} agent{} at work", if busy == 1 { "" } else { "s" });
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
                            super::info::show_again(ui);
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
}

/// What changed, in a chip: one file by its name, more by their count; then their lines, or "new" / "edited" when an
/// agent wrote them (no diff to count).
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
        ui.label(RichText::new("edited").small().color(t.yellow));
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

/// Lines of a file shown on the page when only the file says what an agent wrote; the rest is a click away.
const WHOLE_LINES: usize = 40;

/// A file as it is now, its first lines and how many more, or why it cannot be shown.
type Whole = std::sync::Arc<Result<(Vec<String>, usize), String>>;

/// `path` as it is on disk, looked at every two seconds and read again when it was written since.
fn whole(ui: &egui::Ui, path: &Path) -> Whole {
    type Kept = (f64, Option<std::time::SystemTime>, Whole);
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
/// opens a note under it; Enter adds it to the composer (`file:line: note`), for the next message. Returns true when
/// closed.
pub fn page(tab: &mut Tab, ui: &mut egui::Ui) -> bool {
    let t = style::theme(ui);
    let touched = super::info::touched(tab.t.entries());
    let note_id = egui::Id::NULL.with(("review note", tab.id));
    let added_id = egui::Id::NULL.with(("review note added", tab.id));
    let mut note: Option<Note> = ui.data(|d| d.get_temp(note_id));
    let mut closed = false;
    let mut add_note = None;
    let mut open = None;
    let (added, removed) = touched.iter().fold((0, 0), |s, f| (s.0 + f.added, s.1 + f.removed));
    egui::Panel::top(("review head", tab.id)).frame(style::clear(egui::Margin::symmetric(24, 8))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(style::strong("Changes"));
            let files = touched.len();
            ui.label(RichText::new(format!("{files} file{} in this conversation", if files == 1 { "" } else { "s" })).weak());
            if added + removed > 0 {
                ui.label(counts(ui, added, removed));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                closed = style::icon_button(ui, icons::X, "Back to the conversation", false).clicked();
                let shown = ui.data(|d| d.get_temp::<f64>(added_id));
                if shown.is_some_and(|at| ui.input(|i| i.time) - at < 3.0) {
                    ui.label(RichText::new("Note added to your message").small().color(t.green));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                } else {
                    ui.label(RichText::new("Click a line to leave Pi a note").small().weak());
                }
            });
        });
    });
    egui::CentralPanel::default().frame(style::clear(egui::Margin { left: 24, right: 24, top: 4, bottom: 12 })).show(ui, |ui| {
        style::scrolled(ui, egui::ScrollArea::vertical().auto_shrink([false, false]), [false, true], |ui| {
            if touched.is_empty() {
                ui.weak("No file changed yet.");
            }
            for f in &touched {
                let shown = shown_path(&tab.folder, &f.path);
                let (dir, name) = split(&shown);
                let inside = super::files_view::inside_by_name(&tab.folder, Path::new(&f.path));
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let path = Path::new(&shown);
                    ui.add(style::image(super::files_view::file_icon(path), 14.0).tint(super::files_view::kind_color(path, &t)));
                    ui.label(RichText::new(name).color(t.fg));
                    // Its folder and who wrote it, as the list on the right says them.
                    let quiet = [dir.to_owned(), f.by.join(", ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if inside {
                            let link = egui::Label::new(RichText::new("Open").small().color(t.link)).sense(egui::Sense::click());
                            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Open {shown}")).clicked() {
                                open = Some(tab.folder.join(&f.path));
                            }
                        }
                        let word = |ui: &mut egui::Ui, word: &str, color| ui.label(RichText::new(word).small().color(color));
                        if !f.diffs.is_empty() && !(f.new && f.removed == 0) {
                            ui.label(counts(ui, f.added, f.removed));
                        } else if f.new {
                            word(ui, "new", t.green);
                        } else {
                            word(ui, "edited", t.yellow);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(quiet).small().color(t.dim)).truncate());
                        });
                    });
                });
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.wash(0.08)));
                ui.add_space(style::space::S);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // An agent's file has no diff here: the file itself, as it is now.
                    let now = (f.diffs.is_empty() && inside).then(|| whole(ui, &tab.folder.join(&f.path)));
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
                            ui.label(RichText::new("Outside the project: Pier shows only the project's files.").small().color(t.dim));
                        }
                        None => {}
                    }
                    for (d, lines) in parts.iter().enumerate() {
                        // A file of one version only (new, or shown whole): one column of numbers.
                        let gutter = if lines.iter().all(|l| l.old.is_none()) { 52.0 } else { 92.0 };
                        for (n, line) in lines.iter().enumerate() {
                            let noted = note.as_ref().is_some_and(|x| x.file == f.path && x.diff == d && x.line == n);
                            if diff_line(ui, line, noted, gutter) {
                                note = Some(Note { file: f.path.clone(), diff: d, line: n, text: String::new(), focused: false });
                            }
                            if let Some(x) = note.as_mut().filter(|x| x.file == f.path && x.diff == d && x.line == n) {
                                let at = line.new.or(line.old);
                                match note_editor(ui, x, gutter) {
                                    Some(true) => {
                                        let place = match at {
                                            Some(l) => format!("{shown}:{l}"),
                                            None => shown.clone(),
                                        };
                                        add_note = Some(format!("{place}: {}", x.text.trim()));
                                    }
                                    Some(false) => add_note = Some(String::new()),
                                    None => {}
                                }
                            }
                        }
                    }
                    if let Some(Ok((_, more))) = now.as_deref()
                        && *more > 0
                    {
                        ui.add_space(style::space::XS);
                        let s = if *more == 1 { "" } else { "s" };
                        ui.label(RichText::new(format!("{more} more line{s}: Open shows the whole file.")).small().color(t.dim));
                    }
                });
                ui.add_space(style::space::XXL);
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

/// One numbered line: its numbers, its sign and text in its colour, tinted when added or removed, lit under the
/// pointer. `gutter`: the width its numbers take. True on a click (a note to open), never for a hunk's header.
fn diff_line(ui: &mut egui::Ui, line: &Line, noted: bool, gutter: f32) -> bool {
    let t = style::theme(ui);
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let height = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    // A long change set: only the lines in sight are painted (three texts each).
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let clickable = !matches!(line.kind, LineKind::Hunk | LineKind::Note);
    let fill = match line.kind {
        LineKind::Added => Some(t.tint(t.green, 0.12)),
        LineKind::Removed => Some(t.tint(t.red, 0.12)),
        LineKind::Hunk => Some(t.wash(0.03)),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, 0, fill);
    }
    if clickable && (r.hovered() || noted) {
        ui.painter().rect_filled(rect, 0, t.tint(t.accent, 0.14));
    }
    let number = |n: Option<usize>| n.map(|n| n.to_string()).unwrap_or_default();
    let y = rect.center().y;
    let quiet = t.dim.gamma_multiply(0.8);
    ui.painter().text(egui::pos2(rect.left() + gutter - 52.0, y), egui::Align2::RIGHT_CENTER, number(line.old), mono.clone(), quiet);
    ui.painter().text(egui::pos2(rect.left() + gutter - 12.0, y), egui::Align2::RIGHT_CENTER, number(line.new), mono.clone(), quiet);
    let color = match line.kind {
        LineKind::Added => t.green,
        LineKind::Removed => t.red,
        LineKind::Hunk => t.link,
        LineKind::Note => t.dim,
        _ => t.fg,
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(egui::pos2(rect.left() + gutter, y), egui::Align2::LEFT_CENTER, line.text, mono, color);
    clickable && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The note under a line: a field (focused), Enter adds it, Escape or Cancel drops it. Some(true): add it;
/// Some(false): dropped.
fn note_editor(ui: &mut egui::Ui, note: &mut Note, gutter: f32) -> Option<bool> {
    let mut out = None;
    egui::Frame::new().inner_margin(egui::Margin { left: gutter as i8, right: 12, top: 6, bottom: 8 }).show(ui, |ui| {
        let id = egui::Id::NULL.with(("review note field", &note.file, note.diff, note.line));
        let edit = egui::TextEdit::singleline(&mut note.text).id(id).hint_text("A note for Pi on this line").desired_width(f32::INFINITY);
        let r = ui.add(edit);
        if !std::mem::replace(&mut note.focused, true) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.horizontal(|ui| {
            let add = ui.add_enabled(!note.text.trim().is_empty(), style::primary(ui, "Add to my message")).clicked();
            if add || (enter && !note.text.trim().is_empty()) {
                out = Some(true);
            }
            if ui.button("Cancel").clicked() || escape {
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
    fn a_path_shows_from_its_folder() {
        assert_eq!(shown_path(Path::new("C:/work/blog"), "C:/work/blog/src/a.rs"), "src/a.rs");
        assert_eq!(split("src/app/mod.rs"), ("src/app", "mod.rs"));
        assert_eq!(split("README.md"), ("", "README.md"));
    }
}
