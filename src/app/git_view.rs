//! The project's git repository: a view of the right column (the branch, the changed files, the branches, the
//! history as a tree) and the head's branch chip with its menu. Read in the background, every few seconds while
//! shown; git's own commands do the work, started by the user.

use super::files_view::FilePage;
use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, Color32, RichText};
use pier::git::{self, OnlyHere, ProjectCopy, Repo};
use pier::workspace::{Tab, Workspace};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Read again after this long, while shown.
const STALE: Duration = Duration::from_secs(4);
/// The same with Pier behind another window: each reading starts five gits.
const STALE_BEHIND: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Entry {
    /// `Some(None)`: not a repository. Shared, not copied: the head's chip reads it every frame.
    repo: Option<Option<Arc<Repo>>>,
    error: Option<String>,
    loading: bool,
    at: Option<Instant>,
    /// What runs now (Pull, Push…).
    job: Option<String>,
    /// How the last action went: done, or what git said.
    said: Option<(bool, String)>,
    /// Repositories of their own right inside the project's folder (a clone put there).
    nested: Vec<PathBuf>,
}

static STATE: Mutex<Option<HashMap<PathBuf, Entry>>> = Mutex::new(None);

fn with<R>(folder: &Path, f: impl FnOnce(&mut Entry) -> R) -> R {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(HashMap::new).entry(folder.to_path_buf()).or_default())
}

/// The repository of `folder` as last read, read again in the background when stale.
fn repo(ctx: &egui::Context, folder: &Path) -> (Option<Option<Arc<Repo>>>, Option<String>) {
    let most = if ctx.input(|i| i.focused) { STALE } else { STALE_BEHIND };
    ctx.request_repaint_after(most);
    repo_as_of(ctx, folder, most)
}

/// `repo`, read again only when older than `most`.
fn repo_as_of(ctx: &egui::Context, folder: &Path, most: Duration) -> (Option<Option<Arc<Repo>>>, Option<String>) {
    let reload = with(folder, |e| {
        let stale = e.at.is_none_or(|at| at.elapsed() > most);
        let go = stale && !e.loading && e.job.is_none();
        if go {
            e.loading = true;
        }
        go
    });
    if reload {
        load(ctx, folder);
    }
    with(folder, |e| (e.repo.clone(), e.error.clone()))
}

/// What waits in `folder`'s repository, in a few words ("7 files not committed", "2 to push"): nothing for one that is
/// clean, or not a repository. Read once a minute at most: the New conversation page shows several.
pub(super) fn waiting(ctx: &egui::Context, folder: &Path) -> Option<String> {
    let repo = repo_as_of(ctx, folder, Duration::from_secs(60)).0??;
    match repo.changed.len() {
        0 if repo.ahead + repo.behind == 0 || repo.upstream.is_none() => None,
        0 => Some(distance(&repo)),
        1 => Some("1 file not committed".to_owned()),
        n => Some(format!("{n} files not committed")),
    }
}

/// How many files of `folder` are not committed, and its last commit's words. `None`: not read yet.
pub(super) fn state(ctx: &egui::Context, folder: &Path) -> Option<(usize, Option<String>)> {
    let (read, error) = repo(ctx, folder);
    let Some(read) = read else { return error.map(|_| (0, None)) };
    Some(read.map_or((0, None), |r| (r.changed.len(), r.commits.iter().find(|c| c.is_head()).map(|c| c.subject.clone()))))
}

/// The branches a new worktree of `folder` can start from, the current one first: none when it is not a repository or has
/// no commit, or git cannot read it. `None`: not read yet.
pub(super) fn starts(ctx: &egui::Context, folder: &Path) -> Option<Vec<String>> {
    let (read, error) = repo(ctx, folder);
    let Some(repo) = read.or(error.map(|_| None))? else { return Some(Vec::new()) };
    let (current, others): (Vec<_>, Vec<_>) = repo.branches.iter().partition(|b| b.current);
    Some(current.into_iter().chain(others).map(|b| b.name.clone()).collect())
}

/// Whether git reads `folder` right now.
#[cfg(test)]
pub(super) fn reading(folder: &Path) -> bool {
    with(folder, |e| e.loading)
}

fn load(ctx: &egui::Context, folder: &Path) {
    let (ctx, folder) = (ctx.clone(), folder.to_path_buf());
    std::thread::spawn(move || {
        let read = git::read(&folder);
        let nested = git::repositories_in(&folder);
        with(&folder, |e| {
            e.nested = nested;
            match read {
                Ok(r) => {
                    e.repo = Some(r.map(Arc::new));
                    e.error = None;
                }
                Err(err) => e.error = Some(err),
            }
            e.loading = false;
            e.at = Some(Instant::now());
        });
        ctx.request_repaint();
    });
}

/// Runs `git args` in the background.
fn act(ctx: &egui::Context, folder: &Path, label: &str, args: Vec<String>) {
    let at = folder.to_path_buf();
    start(ctx, folder, label, move || git::git(&at, &args.iter().map(String::as_str).collect::<Vec<_>>()));
}

/// Does `work` in the background (one action at a time per project), then reads the repository again.
pub(super) fn start(ctx: &egui::Context, folder: &Path, label: &str, work: impl FnOnce() -> Result<String, String> + Send + 'static) {
    let busy = with(folder, |e| {
        if e.job.is_some() {
            return true;
        }
        e.job = Some(label.to_owned());
        e.said = None;
        false
    });
    if busy {
        return;
    }
    let (ctx, folder, label) = (ctx.clone(), folder.to_path_buf(), label.to_owned());
    std::thread::spawn(move || {
        let result = work();
        match &result {
            Ok(_) => pier::diag::info(pier::diag::Source::Pier, format!("Git, {label}: done in {}", folder.display())),
            Err(e) => pier::diag::error(pier::diag::Source::Pier, format!("Git, {label} in {}: {e}", folder.display())),
        }
        with(&folder, |e| {
            e.job = None;
            e.said = Some(match result {
                Ok(_) => (true, format!("{label}: done")),
                Err(err) => (false, err),
            });
            e.at = None;
        });
        ctx.request_repaint();
    });
}

pub(super) fn job(folder: &Path) -> Option<String> {
    with(folder, |e| e.job.clone())
}

/// Why the last action in `folder` failed.
pub(super) fn failed(folder: &Path) -> Option<String> {
    with(folder, |e| e.said.clone()).filter(|(ok, _)| !ok).map(|(_, why)| why)
}

/// The copy of a project `folder` is in, once read: `Err` when it is none, or no longer one Pier can merge or delete.
pub(super) fn copy_of(ctx: &egui::Context, folder: &Path) -> Option<Result<ProjectCopy, String>> {
    let (read, error) = repo(ctx, folder);
    let none = || format!("{} is no longer on the branch Pier made", pier::text::file_name(folder));
    error.map(Err).or_else(|| Some(read?.and_then(|r| r.copy.clone()).ok_or_else(none)))
}

/// Brings the work of `copy`, where `folder` is, into its project.
pub(super) fn merge(ctx: &egui::Context, folder: &Path, copy: &ProjectCopy, message: String) {
    let tree = copy.tree.clone();
    start(ctx, folder, "Merge", move || git::merge_copy(&tree, &message));
}

/// What was not sent or saved in `copy`, which discarding it would lose.
pub(super) fn unfinished(ws: &Workspace, files: &[FilePage], copy: &Path) -> Option<&'static str> {
    if tabs_in(ws, copy).any(|(_, t)| t.has_additions() || !t.unsent().trim().is_empty()) {
        Some("A message is written and not sent")
    } else if super::files_view::unsaved_in(files, copy) {
        Some("A file of the copy is edited and not saved")
    } else {
        None
    }
}

// ------------------------------------------------------------------------------------------------- the right column

/// The conversations open in the repository at `root`.
fn tabs_in<'a>(ws: &'a Workspace, root: &'a Path) -> impl Iterator<Item = (usize, &'a Tab)> {
    ws.tabs.iter().enumerate().filter(move |(_, t)| t.folder.ancestors().any(|d| pier::recent::same(d, root)))
}

/// The Git view of the right column, for the project of `tab`. Gives the copy the user asked to discard.
pub(super) fn view(ui: &mut egui::Ui, ws: &Workspace, files: &[FilePage], tab: &Tab) -> Option<ProjectCopy> {
    let folder = tab.folder.as_path();
    let t = style::theme(ui);
    let (repo, error) = repo(ui.ctx(), folder);
    // Said whatever else shows: git missing, a folder it refuses, an action that failed.
    if let Some(e) = &error {
        style::notice(ui, t.red, e, |_| ());
    }
    let Some(repo) = repo else {
        if error.is_none() {
            ui.label(RichText::new("Reading the repository…").weak());
        }
        return None;
    };
    let nested = with(folder, |e| e.nested.clone());
    let Some(repo) = repo else {
        nested_card(ui, &nested);
        super::info::section(ui, &format!("{} has no git repository", super::folder_name(folder)), "", |ui| {
            if ui.add(style::button(ui, "Start a repository")).clicked() {
                act(ui.ctx(), folder, "git init", vec!["init".into()]);
            }
            let said = with(folder, |e| e.said.clone());
            status_line(ui, job(folder).as_deref(), said.as_ref());
        });
        return None;
    };
    nested_card(ui, &nested);
    let running = job(folder);
    let said = with(folder, |e| e.said.clone());

    // The branch, how far from its remote, and what can be done about it: a button only when it does something.
    let enabled = running.is_none();
    let mut run: Option<(&str, &[&str])> = None;
    super::info::head(
        ui,
        |ui| {
            ui.scope(|ui| {
                style::quiet(ui);
                let name = repo.branch.clone().unwrap_or_else(|| "detached".into());
                let name = RichText::new(pier::text::shorten(&name, 28)).color(t.fg);
                let icon = style::image(icons::GIT_BRANCH, 14.0).tint(t.dim);
                // The icon on the column's edge, the button's tint past it.
                ui.spacing_mut().button_padding.x = 0.0;
                let caret = style::image(icons::CARET_DOWN, 10.0).tint(t.dim);
                let button = egui::Button::new((icon, name, caret)).truncate().frame(false).min_size(egui::vec2(0.0, style::CONTROL_H));
                menu::show(ui, button, |ui| branch_items(ui, folder, &repo, enabled)).0.tip("Switch branch, or start one");
            });
            // With no remote at all, the line under it says so.
            if repo.has_origin || repo.upstream.is_some() {
                // Whole, or not at all: cut to its first letters it says nothing, and the buttons say what there is to do.
                let words = egui::WidgetText::from(RichText::new(distance(&repo)).small().weak());
                let words = words.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Small);
                if words.size().x <= ui.available_width() {
                    ui.label(words);
                }
            }
        },
        |ui| {
            let mut button = |ui: &mut egui::Ui, quiet: bool, name: &'static str, args: &'static [&'static str]| {
                let b = if quiet {
                    egui::Button::new(RichText::new(name).color(t.dim)).frame_when_inactive(false)
                } else {
                    style::button(ui, name)
                };
                if ui.add_enabled(enabled, b.min_size(egui::vec2(0.0, style::CONTROL_H))).tip(format!("git {}", args.join(" "))).clicked() {
                    run = Some((name, args));
                }
            };
            if repo.upstream.is_some() && repo.ahead > 0 && repo.branch.is_some() {
                button(ui, false, "Push", &["push"]);
            }
            if repo.upstream.is_some() && repo.behind > 0 {
                button(ui, false, "Pull", &["pull", "--ff-only"]);
            }
            if repo.upstream.is_none() && pushable(&repo) {
                button(ui, false, "Publish", &["push", "-u", "origin", "HEAD"]);
            }
            if repo.has_origin {
                button(ui, true, "Fetch", &["fetch", "--all", "--prune"]);
            }
        },
    );
    if let Some((name, args)) = run {
        act(ui.ctx(), folder, name, args.iter().map(|a| (*a).to_owned()).collect());
    }
    status_line(ui, running.as_deref(), said.as_ref());
    if let Some(why) = not_pushable(&repo) {
        ui.label(RichText::new(why).small().weak());
    }
    if let Some(web) = &repo.remote {
        remote_line(ui, web);
    }
    ui.add_space(12.0);

    // In the order of the work: the files, the review, the commit, then where the branch goes.
    let busy = tab.busy() || tabs_in(ws, &repo.root).any(|(_, t)| t.busy());
    // The changed files, as git sees them: a few, then all of them if asked.
    let n = repo.changed.len();
    let note = if n == 0 { "nothing".to_owned() } else { pier::text::count(n, "file") };
    super::info::section(ui, "Not committed", &note, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        const FEW: usize = 6;
        let all_id = egui::Id::NULL.with(("git view: all files", folder));
        let all = n <= FEW + 1 || ui.data(|d| d.get_temp(all_id)).unwrap_or(false);
        for (xy, path) in repo.changed.iter().take(if all { n } else { FEW }) {
            let (now, dir, name) = parts(path);
            let (word, color) = what(xy, &t);
            let file = !path.ends_with('/');
            let icon = if file { super::files_view::file_icon(Path::new(now)) } else { icons::FOLDER };
            let r = super::info::file_row(ui, icon, name, dir, super::info::small(ui, word, color), false, 0.0);
            let whole = repo.root.join(now);
            if r.tip(path).clicked() && file && whole.is_file() {
                super::files_view::request(ui.ctx(), whole, None);
            }
        }
        if n > FEW + 1 {
            let words = if all { "Show fewer".to_owned() } else { format!("Show all {n}") };
            if super::info::row(ui, if all { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN }, &words, "", Default::default(), true, 0.0)
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(all_id, !all));
            }
        }
        if n > 0 {
            super::review_view::part(ui, tab, &repo, busy);
            ui.add_space(8.0);
            commit_line(ui, folder, &repo, busy, enabled);
        }
    });
    let top = ui.cursor().top();
    super::pull_view::part(ui, folder, &repo, enabled);
    if ui.cursor().top() > top {
        ui.add_space(12.0);
    }
    let discard = repo.copy.as_ref().filter(|copy| copy_part(ui, ws, files, tab, copy, busy, enabled)).cloned();

    // The history, as a tree; nothing to show before the first commit.
    if !repo.commits.is_empty() {
        super::info::section(ui, "Commits", "", |ui| tree(ui, &repo, tab.id));
    }
    discard
}

/// For a copy Pier made for a conversation: bring its work into the project, or discard it, which asks first. Says whether
/// to discard it now.
fn copy_part(ui: &mut egui::Ui, ws: &Workspace, files: &[FilePage], tab: &Tab, copy: &ProjectCopy, busy: bool, free: bool) -> bool {
    let t = style::theme(ui);
    let asked_id = egui::Id::NULL.with(("discard copy", &tab.folder));
    let mut asked = ui.data(|d| d.get_temp::<bool>(asked_id)).unwrap_or(false);
    let unfinished = unfinished(ws, files, &copy.tree.path);
    let merging_under_pi = tabs_in(ws, &copy.tree.repo).any(|(_, t)| t.busy());
    let mut discard = false;
    let into = copy.into.as_deref().map(|into| pier::text::shorten(into, 18));
    let merged = into.as_ref().filter(|_| !copy.ahead).map(|into| format!("all in {into}"));
    let title = format!("A copy of {}", super::folder_name(&copy.tree.repo));
    super::info::section(ui, &title, merged.as_deref().unwrap_or_default(), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let merges = into.filter(|_| copy.ahead);
            // Alone, it is a button as the others; beside Merge, a quieter one.
            let mut button = style::button(ui, "Discard copy…");
            if merges.is_some() {
                button = egui::Button::new(RichText::new("Discard copy…").color(t.dim)).frame_when_inactive(false);
            }
            if let Some(into) = merges {
                let wait = busy || merging_under_pi;
                let button = style::button(ui, format!("Merge into {into}"));
                let tip = if wait { "Wait until Pi is done" } else { "Commits the files left, then merges it all. The copy stays." };
                if ui.add_enabled(free && !wait, button.min_size(egui::vec2(0.0, style::CONTROL_H))).tip(tip).clicked() {
                    merge(ui.ctx(), &tab.folder, copy, tab.title());
                }
            }
            if ui
                .add_enabled(free && !busy, button.min_size(egui::vec2(0.0, style::CONTROL_H)))
                .tip(if busy { "Wait until Pi is done" } else { "Says what is lost, and asks" })
                .clicked()
            {
                asked = !asked;
            }
        });
        super::motion::section(ui, asked_id, asked, true, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(lost_words(&copy.only_here, tabs_in(ws, &copy.tree.path).count())).small().weak());
            ui.horizontal(|ui| {
                let button = ui.add_enabled(free && !busy && unfinished.is_none(), style::danger(ui, "Discard"));
                discard = button.tip(unfinished.unwrap_or("Deletes the folder and its branch")).clicked();
                asked &= !discard && !ui.add(style::button(ui, "Cancel")).clicked();
            });
        });
    });
    ui.data_mut(|d| d.insert_temp(asked_id, asked));
    discard
}

/// What discarding a copy loses, with `open` conversations in it.
fn lost_words(only: &OnlyHere, open: usize) -> String {
    format!(
        "{} {}",
        lost(only),
        if open == 1 { "This conversation closes.".to_owned() } else { format!("Its {open} conversations close.") }
    )
}

pub(super) fn lost(only: &OnlyHere) -> String {
    let count = |n: usize, one: &str, many: &str| (n > 0).then(|| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") });
    let lost: Vec<String> = [
        count(only.files, "file not committed", "files not committed"),
        count(only.commits, "commit not merged", "commits not merged"),
        count(only.repositories, "git repository inside it", "git repositories inside it"),
        only.ignored.then(|| "the files git ignores".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect();
    if lost.is_empty() { "Nothing is lost.".to_owned() } else { format!("Lost for good: {}.", lost.join(", ")) }
}

fn discarded_id() -> egui::Id {
    egui::Id::NULL.with("git view: copy discarded")
}

/// How a discard ended: its conversations are closed, so the app says it.
#[derive(Clone, Default)]
pub(super) struct Discarded {
    pub copy: PathBuf,
    /// Its folder is no longer there.
    pub gone: bool,
    pub error: Option<String>,
}

/// The discard that has just ended, taken once.
pub(super) fn take_discarded(ctx: &egui::Context) -> Option<Discarded> {
    ctx.data_mut(|d| d.remove_temp(discarded_id()))
}

/// Closes the conversations of `copy`, waits for their Pi to stop, then deletes it.
pub(super) fn discard(ws: &mut Workspace, ctx: &egui::Context, copy: ProjectCopy) {
    let Some(folder) = ws.active_folder() else { return };
    let open: Vec<usize> = tabs_in(ws, &copy.tree.path).map(|(i, _)| i).collect();
    let stopping: Vec<_> = open.into_iter().rev().map(|i| ws.close(i)).collect();
    let done = ctx.clone();
    start(ctx, &folder, "Discard copy", move || {
        for pi in stopping {
            let _ = pi.join();
        }
        let result = git::discard_copy(&copy.tree, copy.only_here);
        let (copy, error) = (copy.tree.path, result.clone().err());
        let ended = Discarded { gone: !copy.exists(), copy, error };
        done.data_mut(|d| d.insert_temp(discarded_id(), ended));
        result.map(|()| String::new())
    });
}

/// Under the changed files and their review: what changed, in the user's words, and a button to commit them all. `busy`: Pi may be in the
/// middle of an edit. `free`: no git action is going.
fn commit_line(ui: &mut egui::Ui, folder: &Path, repo: &Repo, busy: bool, free: bool) {
    let t = style::theme(ui);
    let id = egui::Id::NULL.with(("commit message", folder));
    let mut message: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let n = repo.changed.len();
    let conflict = repo.changed.iter().any(|(xy, _)| in_conflict(xy));
    let ready = free && !busy && !conflict && !message.trim().is_empty();
    let tip = match (busy, conflict, n) {
        (true, ..) => "Wait until Pi is done".to_owned(),
        (_, true, _) => "A file is in conflict: settle it first".to_owned(),
        (.., 1) => "Commits this file".to_owned(),
        (.., n) => format!("Commits all {n} files"),
    };
    let mut go = false;
    let field = super::info::head(
        ui,
        |ui| {
            let field = egui::TextEdit::singleline(&mut message)
                .id(id.with("field"))
                .hint_text("What changed")
                .background_color(t.wash(0.06))
                .margin(egui::vec2(8.0, 6.0))
                .desired_width(f32::INFINITY);
            ui.add_enabled(free, field)
        },
        |ui| {
            let button = style::button(ui, "Commit").min_size(egui::vec2(0.0, style::CONTROL_H));
            go = ui.add_enabled(ready, button).tip(tip).clicked();
        },
    );
    go |= ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if go {
        let (ctx, root, message) = (ui.ctx().clone(), repo.root.clone(), message.trim().to_owned());
        start(ui.ctx(), folder, "Commit", move || {
            let done = git::commit_all(&root, &message)?;
            super::review_view::forget(&root);
            ctx.data_mut(|d| d.remove::<String>(id));
            Ok(done)
        });
    }
    // Only what was typed: a commit done meanwhile has emptied it.
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, message));
    }
}

/// How far the branch is from its remote, in words.
fn distance(repo: &Repo) -> String {
    match (&repo.upstream, repo.ahead, repo.behind) {
        (None, ..) => "not on a remote".to_owned(),
        (Some(_), 0, 0) => "up to date".to_owned(),
        (Some(_), a, 0) => format!("{a} to push"),
        (Some(_), 0, b) => format!("{b} to pull"),
        (Some(_), a, b) => format!("{a} to push, {b} to pull"),
    }
}

/// A changed path as git says it: where the file is now, its folder and its name. A renamed file says "old -> new", an
/// untracked folder ends with `/`.
fn parts(path: &str) -> (&str, &str, &str) {
    let now = path.rsplit_once(" -> ").map_or(path, |(_, new)| new);
    let (dir, name) = now.trim_end_matches('/').rsplit_once('/').unwrap_or(("", now.trim_end_matches('/')));
    (now, dir, name)
}

/// The repository's page and who git works as there, on one line.
fn remote_line(ui: &mut egui::Ui, web: &str) {
    let t = style::theme(ui);
    let where_ = web.trim_start_matches("https://");
    // "owner/repo" is enough beside the forge's icon; the whole address in the tip.
    let short = if git::forge(web).is_some() { where_.split_once('/').map_or(where_, |(_, path)| path) } else { where_ };
    super::info::head(
        ui,
        |ui| {
            let icon = git::forge(web).and_then(pier::forge::Forge::from_name).map_or(icons::GLOBE, super::accounts_page::icon);
            ui.add(style::image(icon, 14.0).tint(t.dim));
            let link = egui::Label::new(RichText::new(short).small().color(t.link)).truncate().sense(egui::Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Open {where_} in the browser")).clicked() {
                super::open_link(web);
            }
        },
        |ui| account(ui, web),
    );
}

/// Who git works as on the repository's forge, or a button to sign in.
fn account(ui: &mut egui::Ui, web: &str) {
    let Some(f) = git::forge(web).and_then(pier::forge::Forge::from_name) else { return };
    let Some(host) = web.split_once("://").and_then(|(_, rest)| rest.split('/').next()) else { return };
    let busy = pier::forge::sign_in_state().is_some_and(|s| s.running());
    match super::accounts_page::account_for(ui.ctx(), f, host) {
        None => {}
        Some(Some(a)) => {
            ui.label(RichText::new(&a.user).small().weak()).tip(format!("Signed in to {} as {}", f.name(), a.user));
        }
        Some(None) => {
            let button = ui.add_enabled(!busy, style::button(ui, "Sign in")).tip(format!("Not signed in to {}", f.name()));
            if button.clicked() {
                pier::forge::start_sign_in(f, host, None);
            }
        }
    }
}

fn open_id() -> egui::Id {
    egui::Id::NULL.with("git view: open as project")
}

/// The folder a "Open as a project" click asked for, taken once (the app starts a conversation there).
pub(super) fn take_open(ctx: &egui::Context) -> Option<PathBuf> {
    ctx.data_mut(|d| d.remove_temp::<PathBuf>(open_id()))
}

/// The repositories inside the project's folder, each to open as a project of its own.
fn nested_card(ui: &mut egui::Ui, nested: &[PathBuf]) {
    if nested.is_empty() {
        return;
    }
    let t = style::theme(ui);
    let n = nested.len();
    let title = if n == 1 { "A repository inside" } else { "Repositories inside" };
    super::info::section(ui, title, "", |ui| {
        ui.label(RichText::new("Each has its own branches and history: open it as a project to work in it.").small().weak());
        for path in nested {
            ui.horizontal(|ui| {
                ui.add(style::image(icons::GIT_BRANCH, 14.0).tint(t.dim));
                style::cut_before(ui, 150.0, egui::Label::new(super::folder_name(path))).tip(path.display().to_string());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(style::button(ui, "Open as a project")).tip("A new conversation in it").clicked() {
                        ui.data_mut(|d| d.insert_temp(open_id(), path.clone()));
                    }
                });
            });
        }
    });
}

/// Pushing can work: a branch with a commit, and a remote to push it to.
fn pushable(repo: &Repo) -> bool {
    repo.branch.is_some() && !repo.commits.is_empty() && repo.has_origin
}

/// Why there is no Push, when there is none.
fn not_pushable(repo: &Repo) -> Option<&'static str> {
    if repo.commits.is_empty() {
        Some("Nothing to push yet: no commit.")
    } else if !repo.has_origin {
        Some("No remote yet: add one (origin) to push.")
    } else {
        None
    }
}

/// Both sides changed the file and git could not merge them.
fn in_conflict(xy: &str) -> bool {
    xy.contains('U') || matches!(xy, "AA" | "DD")
}

/// What happened to a changed file, in a word; nothing for the usual, an edit.
fn what(xy: &str, t: &style::Theme) -> (&'static str, Color32) {
    match xy.trim() {
        "??" => ("new", t.green),
        x if in_conflict(x) => ("conflict", t.red),
        x if x.contains('A') => ("new", t.green),
        x if x.contains('D') => ("deleted", t.red),
        x if x.contains('R') => ("renamed", t.dim),
        _ => ("", t.dim),
    }
}

fn status_line(ui: &mut egui::Ui, running: Option<&str>, said: Option<&(bool, String)>) {
    let t = style::theme(ui);
    if let Some(job) = running {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            style::spinner(ui, r, 12.0, t.dim);
            ui.label(RichText::new(format!("{job}…")).small().weak());
        });
    } else if let Some((ok, text)) = said {
        let color = if *ok { t.green } else { t.red };
        ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
    }
}

/// The lanes' colours, one per lane.
fn lane_color(t: &style::Theme, lane: usize) -> Color32 {
    [t.link, t.accent, t.green, t.yellow, t.red, t.dim][lane % 6]
}

/// The commits, each on its lane, the lines from one row to the next; its branches and tags, its subject and age. A click
/// shows what it changed, in the middle.
fn tree(ui: &mut egui::Ui, repo: &Repo, tab: u64) {
    let t = style::theme(ui);
    const ROW: f32 = 26.0;
    const LANE: f32 = 12.0;
    let lanes = repo.graph.iter().map(|g| g.width).max().unwrap_or(1).min(8);
    let left = LANE * lanes as f32 + 10.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW * repo.commits.len() as f32), egui::Sense::hover());
    // The head's ring (6.5 and its stroke) whole inside the card: the first lane 8 in.
    let x = |lane: usize| rect.left() + 8.0 + LANE * lane.min(7) as f32;
    let y = |row: usize| rect.top() + ROW * row as f32 + ROW / 2.0;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    // The lines first, under the dots.
    for (r, g) in repo.graph.iter().enumerate() {
        for &(from, to) in &g.lines {
            let color = lane_color(&t, if from == to { from } else { from.max(to) });
            let (a, b) = (egui::pos2(x(from), y(r)), egui::pos2(x(to), y(r + 1)));
            if from == to {
                painter.line_segment([a, b], egui::Stroke::new(1.5, color));
            } else {
                // A soft bend from one lane to the other.
                let mid = (a.y + b.y) / 2.0;
                let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                    [a, egui::pos2(a.x, mid), egui::pos2(b.x, mid), b],
                    false,
                    Color32::TRANSPARENT,
                    egui::Stroke::new(1.5, color),
                );
                painter.add(curve);
            }
        }
    }
    let small = egui::TextStyle::Small.resolve(ui.style());
    let body = egui::TextStyle::Body.resolve(ui.style());
    for (r, (c, g)) in repo.commits.iter().zip(&repo.graph).enumerate() {
        let center = egui::pos2(x(g.lane), y(r));
        let head = c.is_head();
        painter.circle_filled(center, if head { 4.5 } else { 3.5 }, lane_color(&t, g.lane));
        if head {
            painter.circle_stroke(center, 6.5, egui::Stroke::new(1.0, lane_color(&t, g.lane)));
        }
        let row = egui::Rect::from_min_max(egui::pos2(rect.left() + left, y(r) - ROW / 2.0), egui::pos2(rect.right(), y(r) + ROW / 2.0));
        let r = ui.interact(row, egui::Id::NULL.with(("commit", &c.hash)), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.subject));
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        let wide = row.expand2(egui::vec2(6.0, 0.0));
        let lit = style::hover_fade(ui, &r, r.contains_pointer());
        if lit > 0.0 {
            ui.painter().rect_filled(wide, style::radius(ui), t.wash(0.05 * lit));
        }
        style::focus_ring(ui, &r, wide);
        if r.clicked() {
            super::review::request_commit(ui.ctx(), tab, &repo.root, c);
        }
        let mut cursor = row.left();
        // Its branches and tags, as small chips (local ones only: origin's twin says the same).
        for name in
            c.refs.iter().map(|r| r.trim_start_matches("HEAD -> ")).filter(|r| *r != "HEAD" && !r.starts_with("origin/HEAD")).take(2)
        {
            let text = painter.layout_no_wrap(name.trim_start_matches("tag: ").to_owned(), small.clone(), t.fg);
            let chip = egui::Rect::from_min_size(egui::pos2(cursor, row.center().y - 8.0), egui::vec2(text.size().x + 10.0, 16.0));
            if chip.right() > row.right() - 60.0 {
                break;
            }
            painter.rect_filled(chip, 4, t.tint(lane_color(&t, g.lane), 0.18));
            painter.galley(egui::pos2(chip.left() + 5.0, chip.center().y - text.size().y / 2.0), text, t.fg);
            cursor = chip.right() + 4.0;
        }
        let when = painter.layout_no_wrap(short_when(&c.when), small.clone(), t.dim);
        let room = row.right() - cursor - when.size().x - 8.0;
        let subject = style::faded(ui, &c.subject, body.clone(), t.fg, room.max(20.0));
        painter.galley(egui::pos2(cursor, row.center().y - subject.size().y / 2.0), subject, t.fg);
        painter.galley(egui::pos2(row.right() - when.size().x, row.center().y - when.size().y / 2.0), when, t.dim);
        r.on_hover_ui(|ui| {
            ui.label(style::strong(&c.subject));
            ui.label(RichText::new(format!("{} · {} · {}", c.short, c.author, c.when)).small().weak());
        });
    }
}

/// "2 hours ago" as "2 h", "3 weeks ago" as "3 w".
fn short_when(when: &str) -> String {
    let mut p = when.split_whitespace();
    let (Some(n), Some(unit)) = (p.next(), p.next()) else { return when.to_owned() };
    let u = match unit.trim_end_matches('s') {
        "second" => "s",
        "minute" => "min",
        "hour" => "h",
        "day" => "d",
        "week" => "w",
        "month" => "mo",
        "year" => "y",
        _ => return when.to_owned(),
    };
    format!("{n} {u}")
}

// ------------------------------------------------------------------------------------------------------ the head

fn new_branch_id(folder: &Path) -> egui::Id {
    egui::Id::NULL.with(("new branch", folder))
}

/// A menu's rows for the branches: a click switches, a field starts one. `free`: no git action is going.
fn branch_items(ui: &mut egui::Ui, folder: &Path, repo: &Repo, free: bool) {
    if repo.branches.is_empty() {
        menu::note(ui, "No commit yet: the branch starts with the first one.");
    } else {
        menu::heading(ui, "Branches");
    }
    // Many branches scroll: what follows them stays within the window.
    let most = (ui.ctx().content_rect().height() * 0.4).min(300.0);
    super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(most), [false, true], |ui| {
        for b in &repo.branches {
            let item = menu::Item::new(&b.name).chosen(b.current);
            if let Some(at) = &b.elsewhere {
                let why = format!("Open in {}\nGit opens a branch in one folder at a time.", at.display());
                ui.add_enabled_ui(false, |ui| item.note("in use").show(ui)).inner.tip(why);
            } else if item.show(ui).clicked() {
                if !b.current && free {
                    act(ui.ctx(), folder, &format!("Switch to {}", b.name), vec!["switch".into(), b.name.clone()]);
                }
                ui.close();
            }
        }
    });
    menu::separator(ui);
    let id = new_branch_id(folder);
    let mut typed: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let field = menu::field(ui, &mut typed, "New branch", icons::PLUS, 80);
    let wanted = typed.trim().to_owned();
    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && git::valid_branch(&wanted) && free {
        act(ui.ctx(), folder, &format!("New branch {wanted}"), vec!["switch".into(), "-c".into(), wanted]);
        typed.clear();
        ui.close();
    } else if !wanted.is_empty() && !git::valid_branch(&wanted) {
        menu::note(ui, "No spaces, nor ~ ^ : ? * [ \\ or ..");
    }
    ui.data_mut(|d| d.insert_temp(id, typed));
}

/// The head's branch chip: the branch, and ↑↓ when it is ahead or behind; its menu switches, creates a branch,
/// pulls and pushes. Nothing when the project is not under git.
pub(super) fn chip(ui: &mut egui::Ui, folder: &Path) {
    let t = style::theme(ui);
    let (Some(Some(repo)), _) = repo(ui.ctx(), folder) else { return };
    let name = repo.branch.clone().unwrap_or_else(|| "detached".into());
    let counts = match (repo.ahead, repo.behind) {
        (0, 0) => String::new(),
        (a, 0) => format!(" ↑{a}"),
        (0, b) => format!(" ↓{b}"),
        (a, b) => format!(" ↑{a} ↓{b}"),
    };
    // What the last action here ended with, when it failed: nothing else says it with the right column closed.
    let failed = with(folder, |e| e.said.clone()).filter(|(ok, _)| !ok).map(|(_, why)| why);
    let color = if failed.is_some() { t.red } else { t.dim };
    let label = RichText::new(format!("{}{counts}", pier::text::shorten(&name, 24))).small().color(color);
    let button = egui::Button::image_and_text(style::image(icons::GIT_BRANCH, 12.0).tint(color), label).frame_when_inactive(false);
    let running = job(folder);
    let (chip, _) = menu::show(ui, button, |ui| {
        ui.set_min_width(240.0);
        if let Some(why) = &failed {
            menu::error(ui, why);
            menu::separator(ui);
        }
        branch_items(ui, folder, &repo, running.is_none());
        menu::separator(ui);
        if let Some(job) = &running {
            menu::note(ui, &format!("{job}…"));
        }
        if repo.upstream.is_some() && menu::Item::new("Pull").icon(icons::DOWNLOAD).show(ui).clicked() {
            act(ui.ctx(), folder, "Pull", vec!["pull".into(), "--ff-only".into()]);
            ui.close();
        }
        let (push, args): (&str, Vec<String>) = if repo.upstream.is_some() {
            ("Push", vec!["push".into()])
        } else {
            ("Publish the branch", vec!["push".into(), "-u".into(), "origin".into(), "HEAD".into()])
        };
        if pushable(&repo) && menu::Item::new(push).icon(icons::ARROW_UP).show(ui).clicked() {
            act(ui.ctx(), folder, push, args);
            ui.close();
        }
        if let Some(web) = &repo.remote
            && menu::Item::new(&format!("Open on {}", git::forge(web).unwrap_or("the web"))).icon(icons::EXTERNAL_LINK).show(ui).clicked()
        {
            super::open_link(web);
            ui.close();
        }
        if menu::Item::new("Show the Git view").icon(icons::GIT_BRANCH).show(ui).clicked() {
            super::info::show_view_git(ui);
            ui.close();
        }
    });
    if let Some(why) = &failed {
        chip.tip(why);
    }
    if running.is_some() {
        let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        style::spinner(ui, r, 12.0, t.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::{OnlyHere, lost_words, parts};

    #[test]
    fn discarding_a_copy_says_all_that_is_lost() {
        let only = OnlyHere { files: 2, commits: 1, ignored: true, repositories: 1 };
        assert_eq!(
            lost_words(&only, 2),
            "Lost for good: 2 files not committed, 1 commit not merged, 1 git repository inside it, the files git ignores. Its 2 conversations close."
        );
        assert_eq!(lost_words(&OnlyHere::default(), 1), "Nothing is lost. This conversation closes.");
    }

    #[test]
    fn a_changed_path_gives_its_folder_and_name() {
        assert_eq!(parts("src/app/info.rs"), ("src/app/info.rs", "src/app", "info.rs"));
        assert_eq!(parts("README.md"), ("README.md", "", "README.md"));
        assert_eq!(parts("old/a.rs -> new/b.rs"), ("new/b.rs", "new", "b.rs"));
        assert_eq!(parts("design-b/"), ("design-b/", "", "design-b"));
        assert_eq!(parts("a/b/"), ("a/b/", "a", "b"));
    }
}
