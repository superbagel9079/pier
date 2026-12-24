//! The project's git repository: a view of the right column (the branch, the changed files, the branches, the
//! history as a tree) and the head's branch chip with its menu. Read in the background, every few seconds while
//! shown; git's own commands do the work, started by the user.

use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, Color32, RichText};
use pier::git::{self, Repo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Read again after this long, while shown.
const STALE: Duration = Duration::from_secs(4);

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
    let reload = with(folder, |e| {
        let stale = e.at.is_none_or(|at| at.elapsed() > STALE);
        let go = stale && !e.loading && e.job.is_none();
        if go {
            e.loading = true;
        }
        go
    });
    if reload {
        load(ctx, folder);
    }
    ctx.request_repaint_after(STALE);
    with(folder, |e| (e.repo.clone(), e.error.clone()))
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

/// Runs `git args` in the background (one action at a time per project), then reads the repository again.
fn act(ctx: &egui::Context, folder: &Path, label: &str, args: Vec<String>) {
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
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let result = git::git(&folder, &args);
        match &result {
            Ok(_) => pier::diag::info(pier::diag::Source::Pier, format!("git {}: done in {}", args.join(" "), folder.display())),
            Err(e) => pier::diag::error(pier::diag::Source::Pier, format!("git {} in {}: {e}", args.join(" "), folder.display())),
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

fn job(folder: &Path) -> Option<String> {
    with(folder, |e| e.job.clone())
}

// ------------------------------------------------------------------------------------------------- the right column

/// The Git view of the right column, for the project at `folder`.
pub(super) fn view(ui: &mut egui::Ui, folder: &Path) {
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
        return;
    };
    let nested = with(folder, |e| e.nested.clone());
    let Some(repo) = repo else {
        nested_card(ui, &nested);
        let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
        super::info::section(ui, "Not a git repository", "", |ui| {
            ui.label(RichText::new(format!("This conversation's project, {name}, is not under git:")).small().weak());
            ui.add(egui::Label::new(RichText::new(folder.display().to_string()).small()).wrap());
            ui.label(
                RichText::new(
                    "Start a repository here, or open the conversation in the project of a repository to see its branches and history.",
                )
                .small()
                .weak(),
            );
            if ui.button("Start a repository").clicked() {
                act(ui.ctx(), folder, "git init", vec!["init".into()]);
            }
            let said = with(folder, |e| e.said.clone());
            status_line(ui, job(folder).as_deref(), said.as_ref());
        });
        return;
    };
    nested_card(ui, &nested);
    let running = job(folder);
    let said = with(folder, |e| e.said.clone());

    // The branch, how far from its remote, and what to do about it.
    let note = match (&repo.upstream, repo.ahead, repo.behind) {
        (None, ..) => "not on a remote".to_owned(),
        (Some(_), 0, 0) => "up to date".to_owned(),
        (Some(_), a, b) => format!("↑{a} ↓{b}"),
    };
    super::info::section(ui, "Branch", &note, |ui| {
        ui.horizontal(|ui| {
            ui.add(style::image(icons::GIT_BRANCH, 14.0).tint(t.fg));
            ui.label(repo.branch.as_deref().unwrap_or("detached"));
            if let Some(up) = &repo.upstream {
                ui.label(RichText::new(format!("→ {up}")).small().weak());
            }
        });
        // No row at all when there is no button (a fresh repository without a remote): no empty line.
        let any_button = repo.upstream.is_some() || pushable(&repo) || repo.has_origin;
        if any_button {
            ui.horizontal_wrapped(|ui| {
                let enabled = running.is_none();
                if repo.upstream.is_some() && ui.add_enabled(enabled, egui::Button::new("Pull")).tip("git pull --ff-only").clicked() {
                    act(ui.ctx(), folder, "Pull", vec!["pull".into(), "--ff-only".into()]);
                }
                let push = if repo.upstream.is_some() { "Push" } else { "Publish" };
                let push_args: Vec<String> = if repo.upstream.is_some() {
                    vec!["push".into()]
                } else {
                    vec!["push".into(), "-u".into(), "origin".into(), "HEAD".into()]
                };
                let can_push = repo.branch.is_some() && (repo.upstream.is_none() || repo.ahead > 0);
                if pushable(&repo)
                    && ui.add_enabled(enabled && can_push, egui::Button::new(push)).tip(format!("git {}", push_args.join(" "))).clicked()
                {
                    act(ui.ctx(), folder, push, push_args);
                }
                if repo.has_origin && ui.add_enabled(enabled, egui::Button::new("Fetch")).tip("git fetch --all --prune").clicked() {
                    act(ui.ctx(), folder, "Fetch", vec!["fetch".into(), "--all".into(), "--prune".into()]);
                }
            });
        }
        if let Some(why) = not_pushable(&repo) {
            ui.label(RichText::new(why).small().weak());
        }
        status_line(ui, running.as_deref(), said.as_ref());
        if let Some(web) = &repo.remote {
            let label = format!("{} · {}", git::forge(web).unwrap_or("Remote"), web.trim_start_matches("https://"));
            if ui
                .add(egui::Label::new(RichText::new(label).small().color(t.link)).sense(egui::Sense::click()))
                .tip("Open in the browser")
                .clicked()
            {
                open_link(web);
            }
            account_line(ui, web);
        }
    });

    // The changed files, as git sees them.
    let n = repo.changed.len();
    let note = if n == 0 { "clean".to_owned() } else { format!("{n} file{}", if n == 1 { "" } else { "s" }) };
    super::info::section(ui, "Changes", &note, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if n == 0 {
            ui.label(RichText::new("Nothing to commit.").small().weak());
        }
        for (xy, path) in repo.changed.iter().take(12) {
            ui.horizontal(|ui| {
                let (letter, color) = letter(xy, &t);
                ui.label(RichText::new(letter).monospace().small().color(color));
                ui.add(egui::Label::new(RichText::new(path).small()).truncate());
            });
        }
        if n > 12 {
            ui.label(RichText::new(format!("and {} more", n - 12)).small().weak());
        }
    });

    // Nothing to list before the first commit.
    if repo.commits.is_empty() {
        return;
    }
    // The branches: a click switches.
    super::info::section(ui, "Branches", &repo.branches.len().to_string(), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for b in &repo.branches {
            let text = if b.current { style::strong(&b.name) } else { RichText::new(&b.name) };
            let r = ui.add(egui::Button::selectable(b.current, text).min_size(egui::vec2(ui.available_width(), 26.0)));
            let r = if b.current { r.tip("The branch you are on") } else { r.tip(format!("Switch to {}", b.name)) };
            if r.clicked() && !b.current && running.is_none() {
                act(ui.ctx(), folder, &format!("Switch to {}", b.name), vec!["switch".into(), b.name.clone()]);
            }
        }
    });

    // The history, as a tree.
    super::info::section(ui, "History", &format!("{} commits", repo.commits.len()), |ui| tree(ui, &repo));
}

/// Who git works as on the repository's forge, or a button to sign in.
fn account_line(ui: &mut egui::Ui, web: &str) {
    let t = style::theme(ui);
    let Some(f) = git::forge(web).and_then(pier::forge::Forge::from_name) else { return };
    let Some(host) = web.trim_start_matches("https://").split('/').next() else { return };
    let busy = pier::forge::sign_in_state().is_some_and(|s| s.running());
    ui.horizontal(|ui| {
        ui.add(style::image(super::accounts_page::icon(f), 12.0).tint(t.dim));
        match super::accounts_page::account_for(ui.ctx(), f, host) {
            None => {
                ui.label(RichText::new("Looking for your account…").small().weak());
            }
            Some(Some(a)) => {
                ui.label(RichText::new(format!("Signed in as {}", a.user)).small().weak());
            }
            Some(None) => {
                ui.label(RichText::new(format!("Not signed in to {}", f.name())).small().weak());
                if ui.add_enabled(!busy, egui::Button::new(RichText::new("Sign in").small())).clicked() {
                    pier::forge::start_sign_in(f, host, None);
                }
            }
        }
    });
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
                let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                ui.label(name).tip(path.display().to_string());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open as a project").tip("A new conversation in it").clicked() {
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
        Some("No commit yet: commit once to push.")
    } else if !repo.has_origin {
        Some("No remote yet: add one (origin) to push.")
    } else {
        None
    }
}

fn letter(xy: &str, t: &style::Theme) -> (&'static str, Color32) {
    match xy.trim() {
        "??" => ("U", t.green),
        x if x.contains('A') => ("A", t.green),
        x if x.contains('D') => ("D", t.red),
        x if x.contains('R') => ("R", t.link),
        x if x.contains('U') => ("!", t.red),
        _ => ("M", t.yellow),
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

/// The commits, each on its lane, the lines from one row to the next; its branches and tags, its subject and age.
fn tree(ui: &mut egui::Ui, repo: &Repo) {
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
        let head = c.refs.iter().any(|r| r.starts_with("HEAD"));
        painter.circle_filled(center, if head { 4.5 } else { 3.5 }, lane_color(&t, g.lane));
        if head {
            painter.circle_stroke(center, 6.5, egui::Stroke::new(1.0, lane_color(&t, g.lane)));
        }
        let row = egui::Rect::from_min_max(egui::pos2(rect.left() + left, y(r) - ROW / 2.0), egui::pos2(rect.right(), y(r) + ROW / 2.0));
        let mut cursor = row.left();
        // Its branches and tags, as small chips (local ones only: origin's twin says the same).
        for name in
            c.refs.iter().map(|r| r.trim_start_matches("HEAD -> ")).filter(|r| *r != "HEAD" && !r.starts_with("origin/HEAD")).take(2)
        {
            let text = painter.layout_no_wrap(name.to_owned(), small.clone(), t.fg);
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
        ui.interact(row, egui::Id::NULL.with(("commit", &c.hash)), egui::Sense::hover()).on_hover_ui(|ui| {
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

fn open_link(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return;
    }
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
}

// ------------------------------------------------------------------------------------------------------ the head

fn new_branch_id(folder: &Path) -> egui::Id {
    egui::Id::NULL.with(("new branch", folder))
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
                if item.show(ui).clicked() {
                    if !b.current && running.is_none() {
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
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && git::valid_branch(&wanted) {
            act(ui.ctx(), folder, &format!("New branch {wanted}"), vec!["switch".into(), "-c".into(), wanted]);
            typed.clear();
            ui.close();
        } else if !wanted.is_empty() && !git::valid_branch(&wanted) {
            menu::note(ui, "No spaces, nor ~ ^ : ? * [ \\ or ..");
        }
        ui.data_mut(|d| d.insert_temp(id, typed));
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
            open_link(web);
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
