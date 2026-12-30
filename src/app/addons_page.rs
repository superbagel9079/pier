//! Settings › Skills, MCP servers and Packages: what is installed, everywhere or in one project (a list to turn
//! things on and off), and what can be found (cards, from the MCP registry, GitHub and npm), each looked at on its
//! own sheet before it is installed. The network and Pi's commands run on threads; the page never waits on them.

use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, RichText};
use pier::addons::{self, McpEntry, PackageEntry, Scope, SkillEntry};
use pier::pi::config;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The three pages.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Skills,
    Mcp,
    Packages,
}

impl Kind {
    pub fn of(page: &str) -> Option<Kind> {
        match page {
            "skills" => Some(Kind::Skills),
            "mcp" => Some(Kind::Mcp),
            "packages" => Some(Kind::Packages),
            _ => None,
        }
    }

    fn icon(self) -> icons::Icon {
        match self {
            Kind::Skills => icons::BOOK_OPEN,
            Kind::Mcp => icons::PLUG,
            Kind::Packages => icons::PACKAGE,
        }
    }

    /// The colour its cards and icons are tinted with, from the theme's states.
    fn color(self, t: &style::Theme) -> egui::Color32 {
        match self {
            Kind::Skills => t.accent,
            Kind::Mcp => t.green,
            Kind::Packages => t.yellow,
        }
    }
}

/// Something found in a catalog.
#[derive(Clone)]
enum Found {
    Skill(SkillEntry),
    Mcp(McpEntry),
    Package(PackageEntry),
}

impl Found {
    fn kind(&self) -> Kind {
        match self {
            Found::Skill(_) => Kind::Skills,
            Found::Mcp(_) => Kind::Mcp,
            Found::Package(_) => Kind::Packages,
        }
    }
    fn title(&self) -> &str {
        match self {
            Found::Skill(s) => &s.name,
            Found::Mcp(m) => &m.title,
            Found::Package(p) => &p.name,
        }
    }
    fn description(&self) -> &str {
        match self {
            Found::Skill(s) => &s.description,
            Found::Mcp(m) => &m.description,
            Found::Package(p) => &p.description,
        }
    }
    /// Who it comes from, and where.
    fn source(&self) -> String {
        match self {
            Found::Skill(s) => format!("{} · GitHub", s.repo),
            Found::Mcp(m) => format!("{} · MCP registry", m.id),
            Found::Package(p) => {
                if p.publisher.is_empty() {
                    format!("npm · {}", p.version)
                } else {
                    format!("{} · npm {}", p.publisher, p.version)
                }
            }
        }
    }
    /// Its picture: the registry's icon, the package's gallery image, the GitHub owner's avatar.
    fn picture(&self) -> Option<String> {
        match self {
            Found::Skill(s) => s.repo.split('/').next().map(|owner| format!("https://github.com/{owner}.png?size=128")),
            Found::Mcp(m) => m.icon.clone(),
            Found::Package(p) => p.image.clone(),
        }
    }
}

/// A catalog's answer: loading, found, or why not.
#[derive(Clone)]
enum Answer {
    Loading,
    /// With why a part of it could not be read.
    Found(Vec<Found>, Option<String>),
    Failed(String),
}

#[derive(Default)]
struct State {
    /// Catalog answers by kind and query.
    answers: HashMap<(Kind, String), Answer>,
    /// Pictures: downloading (None) or handed to egui (Some(true)) or not to be had (Some(false)).
    pictures: HashMap<String, Option<bool>>,
    /// What runs now (installing, removing), shown with a spinner.
    busy: Option<String>,
    /// Gives up what runs now, when it can be: a sign-in the user left.
    stop: Option<Arc<AtomicBool>>,
    /// What the last action said: true when it went well.
    said: Option<(bool, String)>,
    /// What was typed by hand to add, done: cleared from the page (kept when it failed, to put right).
    added: Option<(Kind, String)>,
    /// Installed lists, read again when older than a few seconds or after a change.
    installed: HashMap<(Kind, Scope), (Instant, Installed)>,
    /// Whether Pi skips a project's files, and when that was looked at (None: to look at again).
    skipped: HashMap<PathBuf, (Option<Instant>, bool)>,
}

#[derive(Clone)]
enum Installed {
    Skills(Vec<addons::Skill>),
    Servers(Result<Vec<addons::Server>, String>),
    Packages(Vec<String>),
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(State::default))
}

/// Runs `job` on a thread as `what`, then shows what it said and reads the lists again.
fn run(ctx: &egui::Context, what: String, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
    if with(|s| s.busy.is_some()) {
        return;
    }
    with(|s| {
        s.busy = Some(what);
        s.said = None;
    });
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = job();
        with(|s| {
            s.busy = None;
            s.stop = None;
            s.said = Some(match result {
                Ok(m) => (true, m),
                Err(e) => (false, e),
            });
            s.installed.clear();
            s.skipped.values_mut().for_each(|known| known.0 = None);
        });
        ctx.request_repaint();
    });
}

/// Adds a server, then connects to it when it is at an address: the browser opens where one signs in. For `run`.
fn add_server(ctx: &egui::Context, scope: &Scope, name: &str, title: &str, entry: serde_json::Value) -> Result<String, String> {
    let signs_in = addons::signs_in(&entry);
    addons::add_server(scope, name, entry)?;
    if !signs_in {
        return Ok(format!("{title} added. New conversations connect to it."));
    }
    connect(ctx, scope, name, title).map_err(|e| format!("{title} is added, but not connected: {e} Its key, in Installed, tries again."))
}

fn connect(ctx: &egui::Context, scope: &Scope, name: &str, title: &str) -> Result<String, String> {
    let stop = Arc::new(AtomicBool::new(false));
    with(|s| {
        s.busy = Some(format!("Connecting to {title}. If it asks you to sign in, your web browser opens…"));
        s.stop = Some(stop.clone());
    });
    ctx.request_repaint();
    addons::sign_in(scope, name, &stop).map(|tools| format!("{title} connected: {tools}. New conversations can use it."))
}

/// Whether Pi skips the files of the project in `folder`, looked at on a thread at most every 3 seconds.
fn skipped(ctx: &egui::Context, folder: &Path) -> bool {
    let (at, skipped) = with(|s| s.skipped.get(folder).copied()).unwrap_or_default();
    if at.is_none_or(|at| at.elapsed() > Duration::from_secs(3)) {
        with(|s| s.skipped.insert(folder.to_owned(), (Some(Instant::now()), skipped)));
        let (ctx, folder) = (ctx.clone(), folder.to_owned());
        std::thread::spawn(move || {
            let now = config::skips_project_files(&folder);
            with(|s| s.skipped.insert(folder, (Some(Instant::now()), now)));
            if now != skipped {
                ctx.request_repaint();
            }
        });
    }
    skipped
}

/// Where Pi skips a project's files because nobody trusted it: a line that says so, and the button that trusts it.
/// Nothing else in Pier does.
pub(super) fn trust_line(ui: &mut egui::Ui, folder: &Path) {
    if !skipped(ui.ctx(), folder) {
        return;
    }
    let t = style::theme(ui);
    let error_id = egui::Id::NULL.with(("trust error", folder));
    let text = "Pi skips this project's .pi files until you trust it. Its extensions and agents then run without asking.";
    if style::notice(ui, t.yellow, text, |ui| ui.add(style::button(ui, "Trust")).clicked()) {
        let error = config::trust_project(folder).err();
        if error.is_none() {
            with(|s| s.skipped.remove(folder));
        }
        ui.data_mut(|d| d.insert_temp(error_id, error));
    }
    if let Some(e) = ui.data(|d| d.get_temp::<Option<String>>(error_id)).flatten() {
        ui.add_space(4.0);
        style::notice(ui, t.red, &e, |_| ());
    }
    ui.add_space(8.0);
}

/// The installed list of `kind` in `scope`, read from disk at most every 3 seconds.
fn installed(kind: Kind, scope: &Scope) -> Installed {
    let key = (kind, scope.clone());
    if let Some((at, list)) = with(|s| s.installed.get(&key).cloned())
        && at.elapsed() < Duration::from_secs(3)
    {
        return list;
    }
    let list = match kind {
        Kind::Skills => Installed::Skills(addons::skills(scope)),
        Kind::Mcp => Installed::Servers(addons::servers(scope)),
        Kind::Packages => Installed::Packages(addons::packages(scope)),
    };
    with(|s| s.installed.insert(key, (Instant::now(), list.clone())));
    list
}

/// The catalog's answer for `query`, asked for on a thread the first time.
fn catalog(ctx: &egui::Context, kind: Kind, query: &str) -> Answer {
    // The known collections are read once, then searched here: nothing to wait for, and GitHub allows 60 questions an hour.
    if kind == Kind::Skills && !query.trim().is_empty() && !addons::valid_repo(query.trim()) {
        let wanted = query.trim().to_lowercase();
        let has = |f: &Found| f.title().to_lowercase().contains(&wanted) || f.description().to_lowercase().contains(&wanted);
        return match catalog(ctx, kind, "") {
            Answer::Found(list, unread) => Answer::Found(list.into_iter().filter(has).collect(), unread),
            other => other,
        };
    }
    let key = (kind, query.trim().to_owned());
    if let Some(a) = with(|s| s.answers.get(&key).cloned()) {
        return a;
    }
    with(|s| s.answers.insert(key.clone(), Answer::Loading));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let q = key.1.clone();
        let mut unread = None;
        let answer = match kind {
            Kind::Mcp if q.is_empty() => addons::featured_mcp().map(|l| l.into_iter().map(Found::Mcp).collect()),
            Kind::Mcp => addons::search_mcp(&q).map(|l| l.into_iter().filter(McpEntry::installable).map(Found::Mcp).collect()),
            Kind::Skills => {
                // A repository typed (owner/name) lists its skills; else the known repositories.
                let repos: Vec<&str> = if q.is_empty() { addons::SKILL_REPOS.to_vec() } else { vec![&q] };
                let (mut found, mut error) = (Vec::new(), None);
                for answer in addons::together(&repos, |r| addons::repo_skills(r)) {
                    match answer {
                        Ok(list) => found.extend(list.into_iter().map(Found::Skill)),
                        Err(e) => error = Some(e),
                    }
                }
                match error {
                    Some(e) if found.is_empty() => Err(e),
                    error => {
                        unread = error;
                        Ok(found)
                    }
                }
            }
            Kind::Packages => addons::search_packages(&q).map(|list| {
                let images = addons::together(&list, |p| addons::package_image(&p.name));
                list.into_iter().zip(images).map(|(p, image)| Found::Package(addons::PackageEntry { image, ..p })).collect()
            }),
        };
        with(|s| {
            s.answers.insert(
                key,
                match answer {
                    Ok(l) => Answer::Found(l, unread),
                    Err(e) => Answer::Failed(e),
                },
            )
        });
        ctx.request_repaint();
    });
    Answer::Loading
}

/// `url`'s picture, ready to draw, once downloaded (on a thread).
fn picture(ctx: &egui::Context, url: &str) -> bool {
    match with(|s| s.pictures.get(url).copied()) {
        Some(Some(ready)) => ready,
        Some(None) => false,
        None => {
            with(|s| s.pictures.insert(url.to_owned(), None));
            let (ctx, url) = (ctx.clone(), url.to_owned());
            std::thread::spawn(move || {
                let bytes = addons::fetch(&url).ok().filter(|b| !b.is_empty() && b.len() < 4_000_000).map(pier::attach::drawable);
                let ready = bytes.is_some();
                if let Some(bytes) = bytes {
                    ctx.include_bytes(url.clone(), bytes);
                }
                with(|s| s.pictures.insert(url, Some(ready)));
                ctx.request_repaint();
            });
            false
        }
    }
}

/// What the page shows: the list or the catalog, the scope, the sheet open.
#[derive(Clone, Default)]
struct View {
    discover: bool,
    /// The project chosen (None: everywhere).
    project: Option<PathBuf>,
    query: String,
    /// The query the catalog was asked (on Enter or after a pause).
    asked: String,
    sheet: Option<Found>,
    /// Install for the project (else everywhere), on the sheet.
    install_here: bool,
    /// What the user typed to add by hand.
    typed: String,
    typed_name: String,
    /// The variables a server needs, as typed.
    env: Vec<(String, String)>,
    /// A removal waiting for its confirmation: where, and what.
    removing: Option<(Scope, String)>,
}

fn view_id(kind: Kind) -> egui::Id {
    egui::Id::NULL.with(("addons view", kind))
}

/// The page of `kind`. `folders`: the projects, for the scope.
pub(super) fn show(ui: &mut egui::Ui, kind: Kind, folders: &[PathBuf]) {
    let mut v: View = ui.data(|d| d.get_temp(view_id(kind))).unwrap_or_default();
    if v.project.as_ref().is_some_and(|p| !folders.contains(p)) {
        v.project = None;
    }
    if let Some(found) = v.sheet.clone() {
        sheet(ui, &mut v, &found, folders);
    } else {
        let tabs = [(false, "Installed"), (true, "Discover")];
        let beside = ui.available_width() > style::segmented_width(ui, &tabs) + 150.0;
        ui.horizontal(|ui| {
            style::segmented(ui, &mut v.discover, &tabs);
            if beside && !v.discover {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| scope_picker(ui, kind, &mut v.project, folders));
            }
        });
        if !beside && !v.discover {
            scope_picker(ui, kind, &mut v.project, folders);
        }
        ui.add_space(12.0);
        status(ui);
        if v.discover {
            discover(ui, kind, &mut v);
        } else {
            if let Some(folder) = &v.project {
                trust_line(ui, folder);
            }
            list(ui, kind, &mut v);
        }
    }
    ui.data_mut(|d| d.insert_temp(view_id(kind), v));
}

/// Everywhere, or one of the projects.
fn scope_picker(ui: &mut egui::Ui, kind: Kind, project: &mut Option<PathBuf>, folders: &[PathBuf]) {
    let label = project.as_ref().map_or_else(|| "Everywhere".to_owned(), |p| super::folder_name(p));
    let button = style::value_button(ui, &label, None::<fn(&egui::Ui, egui::Rect)>);
    menu::under(ui, button, |ui| {
        ui.set_min_width(220.0);
        menu::heading(ui, "Show what applies");
        if menu::Item::new("Everywhere").icon(icons::GLOBE).chosen(project.is_none()).show(ui).clicked() {
            *project = None;
            ui.close();
        }
        for folder in folders {
            let name = super::folder_name(folder);
            if menu::Item::new(&name).mark(folder).chosen(project.as_ref() == Some(folder)).show(ui).clicked() {
                *project = Some(folder.clone());
                ui.close();
            }
        }
        menu::separator(ui);
        menu::note(
            ui,
            match kind {
                Kind::Skills => "A project's skills are in .pi/skills at its root.",
                Kind::Mcp => "A project's servers are in .pi/mcp.json at its root.",
                Kind::Packages => "A project's packages are listed in .pi/settings.json at its root.",
            },
        );
    });
}

/// What runs now, or what the last action said.
fn status(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let (busy, said) = with(|s| (s.busy.clone(), s.said.clone()));
    if let Some(what) = busy {
        ui.horizontal(|ui| {
            style::spinning(ui, 14.0, t.dim);
            ui.label(RichText::new(what).color(t.dim));
            if let Some(stop) = with(|s| s.stop.clone()).filter(|s| !s.load(Ordering::Relaxed))
                && ui.add(style::button(ui, "Stop")).clicked()
            {
                stop.store(true, Ordering::Relaxed);
            }
        });
        ui.add_space(8.0);
    } else if let Some((ok, text)) = said {
        let close =
            style::notice(ui, if ok { t.green } else { t.red }, &text, |ui| style::icon_button(ui, icons::X, "Dismiss", false).clicked());
        if close {
            with(|s| s.said = None);
        }
        ui.add_space(8.0);
    }
}

fn scope_of(project: &Option<PathBuf>) -> Scope {
    project.clone().map_or(Scope::Everywhere, Scope::Project)
}

/// What is installed in the scope: a row each, with its switch and Remove; then a way to add one by hand.
fn list(ui: &mut egui::Ui, kind: Kind, v: &mut View) {
    let t = style::theme(ui);
    let scope = scope_of(&v.project);
    let ctx = ui.ctx().clone();
    let mut sign_in: Vec<String> = Vec::new();
    let rows: Vec<(String, String, Option<bool>, String)> = match installed(kind, &scope) {
        // (name, detail, on, what Remove removes)
        Installed::Skills(list) => {
            list.into_iter().map(|s| (s.name, s.description, Some(s.enabled), s.dir.display().to_string())).collect()
        }
        Installed::Servers(Ok(list)) => list
            .into_iter()
            .map(|s| {
                if s.signs_in && s.enabled {
                    sign_in.push(s.name.clone());
                }
                let what = if s.only_override {
                    "Installed for all projects. This switch is for this project only.".to_owned()
                } else {
                    pier::diag::redact(&s.what) // a key can be in its command or address
                };
                (s.name.clone(), what, Some(s.enabled), s.name)
            })
            .collect(),
        Installed::Servers(Err(e)) => {
            style::notice(ui, t.red, &e, |_| ());
            Vec::new()
        }
        Installed::Packages(list) => list.into_iter().map(|p| (pier::diag::redact(&p), String::new(), None, p)).collect(),
    };
    if rows.is_empty() {
        let none = match (kind, &v.project) {
            (Kind::Skills, None) => "No skill yet. Find some in Discover, or put a folder with a SKILL.md in ~/.pi/agent/skills.",
            (Kind::Skills, Some(_)) => "No skill in this project. Find some in Discover, and install them for this project.",
            (Kind::Mcp, _) => "No MCP server here yet. Find one in Discover, or add it below.",
            (Kind::Packages, _) => "No package here yet. Find one in Discover, or install one below.",
        };
        ui.label(RichText::new(none).color(t.dim));
    } else {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(ui.available_width());
            for (i, (title, detail, on, target)) in rows.iter().enumerate() {
                if i > 0 {
                    style::hairline(ui);
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(50.0);
                    let (spot, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    paint_icon_tile(ui, spot, kind);
                    ui.add_space(4.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let removing = v.removing.as_ref().is_some_and(|(s, t)| *s == scope && t == target);
                        if removing {
                            // Keep where the bin was: a double click removes nothing.
                            if ui.add(style::button(ui, "Keep")).clicked() {
                                v.removing = None;
                            }
                            if ui.add(egui::Button::new(RichText::new("Remove").color(t.red))).clicked() {
                                remove(&ctx, kind, &scope, target);
                                v.removing = None;
                            }
                        } else if style::icon_button(ui, icons::TRASH, "Remove", false).clicked() {
                            v.removing = Some((scope.clone(), target.clone()));
                        }
                        if !removing
                            && sign_in.contains(target)
                            && style::icon_button(ui, icons::KEY, "Connect or sign in", false).clicked()
                        {
                            let (ctx, scope, name) = (ctx.clone(), scope.clone(), target.clone());
                            run(&ctx.clone(), String::new(), move || connect(&ctx, &scope, &name, &name));
                        }
                        if let Some(mut now) = *on {
                            let was = now;
                            style::switch(ui, &mut now, title);
                            if now != was {
                                set_enabled(kind, &scope, target, now);
                            }
                        }
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.add_space(7.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(egui::Label::new(RichText::new(title).color(if on == &Some(false) { t.dim } else { t.fg })).truncate());
                            if !detail.is_empty() {
                                ui.add(egui::Label::new(RichText::new(detail).small().color(t.dim)).truncate());
                            }
                        });
                    });
                });
            }
        });
    }
    ui.add_space(16.0);
    by_hand(ui, kind, v, &scope);
}

/// Adds one by hand: a GitHub repository's skills, a server's command or address, a package's source.
fn by_hand(ui: &mut egui::Ui, kind: Kind, v: &mut View, scope: &Scope) {
    let t = style::theme(ui);
    let ctx = ui.ctx().clone();
    let busy = with(|s| s.busy.is_some());
    // Not what is being typed since, for the next one.
    if with(|s| s.added.take_if(|a| a.0 == kind)).is_some_and(|(_, done)| v.typed.trim() == done) {
        v.typed.clear();
        v.typed_name.clear();
    }
    ui.label(RichText::new(match kind {
        Kind::Skills => "Skills of a GitHub repository",
        Kind::Mcp => "Add a server",
        Kind::Packages => "Install a package",
    }));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if kind == Kind::Mcp {
            ui.add(egui::TextEdit::singleline(&mut v.typed_name).hint_text("name").desired_width(120.0));
        }
        let hint = match kind {
            Kind::Skills => "owner/repository, as on skills.sh",
            Kind::Mcp => "npx -y some-mcp-server, or https://…/mcp",
            Kind::Packages => "npm:@scope/name, git:github.com/user/repo or a folder",
        };
        let label = match kind {
            Kind::Skills => "Look",
            Kind::Mcp => "Add",
            Kind::Packages => "Install",
        };
        // The room its button takes, so it ends at the page's edge; added after the field, where the Tab key finds it.
        let word = ui.painter().layout_no_wrap(label.to_owned(), egui::TextStyle::Button.resolve(ui.style()), t.fg).size().x;
        let after = word + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
        let field = ui.add(egui::TextEdit::singleline(&mut v.typed).hint_text(hint).desired_width(ui.available_width() - after));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let go = ui.add_enabled(!busy && !v.typed.trim().is_empty(), style::primary(ui, label)).clicked() || (enter && !busy);
        if go && !v.typed.trim().is_empty() {
            let typed = v.typed.trim().to_owned();
            match kind {
                Kind::Skills => {
                    // The repository's skills, listed to look at before installing.
                    let repo = typed.trim_start_matches("https://github.com/").trim_end_matches('/').to_owned();
                    v.discover = true;
                    v.query = repo.clone();
                    v.asked = repo;
                }
                Kind::Mcp => match addons::entry_from_text(&typed) {
                    Some(entry) => {
                        let name = if v.typed_name.trim().is_empty() { guess_name(&typed) } else { v.typed_name.trim().to_owned() };
                        let scope = scope.clone();
                        run(&ctx.clone(), format!("Adding {name}…"), move || {
                            let done = add_server(&ctx, &scope, &name, &name, entry);
                            // Kept in the fields when it could not be written, to put right.
                            if addons::servers(&scope).is_ok_and(|l| l.iter().any(|s| s.name == name)) {
                                with(|s| s.added = Some((kind, typed)));
                            }
                            done
                        });
                    }
                    None => with(|s| s.said = Some((false, "Type a command or an address.".into()))),
                },
                Kind::Packages => {
                    let scope = scope.clone();
                    let shown = pier::diag::redact(&typed);
                    run(&ctx, format!("Installing {shown}…"), move || {
                        addons::package_command(&scope, true, &typed)?;
                        with(|s| s.added = Some((kind, typed)));
                        Ok(format!("{shown} installed. New conversations load it."))
                    });
                }
            }
        }
    });
    let note = match kind {
        Kind::Skills => "Pier shows the repository's skills; you choose which to install, after reading them.",
        Kind::Mcp => "A command runs a program on your computer: add only what you trust. Its tools still ask before they run.",
        Kind::Packages => "A package's extensions run as code with your rights in every conversation: install only what you trust.",
    };
    ui.label(RichText::new(note).small().color(t.dim));
}

/// A server's name from what was typed: the package's or the host's last word.
fn guess_name(typed: &str) -> String {
    let word = if typed.starts_with("http") {
        typed.split('/').nth(2).unwrap_or("server").split('.').rev().nth(1).unwrap_or("server").to_owned()
    } else {
        typed
            .split_whitespace()
            .filter(|w| !w.starts_with('-'))
            .nth(1)
            .or_else(|| typed.split_whitespace().next())
            .unwrap_or("server")
            .to_owned()
    };
    let word = word.rsplit('/').next().unwrap_or(&word).split('@').next().unwrap_or("server");
    let name: String = word.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if name.is_empty() { "server".into() } else { name }
}

fn set_enabled(kind: Kind, scope: &Scope, target: &str, on: bool) {
    let result = match kind {
        Kind::Skills => addons::set_skill_enabled(scope, std::path::Path::new(target), on),
        Kind::Mcp => addons::set_server_enabled(scope, target, on),
        Kind::Packages => Ok(()),
    };
    with(|s| {
        s.installed.clear();
        s.said = match result {
            Ok(()) => Some((
                true,
                format!(
                    "{} {}. New conversations follow it.",
                    target.rsplit(['/', '\\']).next().unwrap_or(target),
                    if on { "on" } else { "off" }
                ),
            )),
            Err(e) => Some((false, e)),
        };
    });
}

fn remove(ctx: &egui::Context, kind: Kind, scope: &Scope, target: &str) {
    let (scope, target) = (scope.clone(), target.to_owned());
    let name = target.rsplit(['/', '\\']).next().unwrap_or(&target).to_owned();
    run(ctx, format!("Removing {name}…"), move || {
        match kind {
            Kind::Skills => addons::remove_skill(&scope, std::path::Path::new(&target)),
            Kind::Mcp => addons::remove_server(&scope, &target),
            Kind::Packages => addons::package_command(&scope, false, &target),
        }
        .map(|()| format!("{name} removed."))
    });
}

/// The catalog: a search, then what it found.
fn discover(ui: &mut egui::Ui, kind: Kind, v: &mut View) {
    let t = style::theme(ui);
    let hint = match kind {
        Kind::Skills => "Search the known collections, or type owner/repository",
        Kind::Mcp => "Search the official MCP registry",
        Kind::Packages => "Search Pi packages on npm",
    };
    let id = egui::Id::NULL.with(("addons search", kind));
    let r = style::search(ui, &mut v.query, hint, id, false);
    // Asked once typing pauses (600 ms), or on Enter; at once where nothing is asked of the network.
    let since: f64 = ui.data(|d| d.get_temp(id.with("typed"))).unwrap_or(0.0);
    let now = ui.input(|i| i.time);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(id.with("typed"), now));
    }
    let here = kind == Kind::Skills && !addons::valid_repo(v.query.trim());
    if v.query != v.asked && (here || now - since > 0.6 || ui.input(|i| i.key_pressed(egui::Key::Enter))) {
        v.asked = v.query.trim().to_owned();
    } else if v.query != v.asked {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }
    ui.add_space(4.0);
    let from = match kind {
        Kind::Skills => {
            "From GitHub: Anthropic's skills, Pi's author's, obra/superpowers, or the repository you type. skills.sh lists many more."
        }
        Kind::Mcp => {
            "From registry.modelcontextprotocol.io. Its namespaces are checked (a domain, a GitHub account); the servers are not reviewed."
        }
        Kind::Packages => "From npm, packages marked pi-package. Anyone can publish one; nothing there is reviewed.",
    };
    ui.label(RichText::new(from).small().color(t.dim));
    ui.add_space(12.0);
    let ctx = ui.ctx().clone();
    let answer = catalog(&ctx, kind, &v.asked);
    let failure = match &answer {
        Answer::Failed(e) => Some(e.clone()),
        Answer::Found(_, Some(e)) => Some(format!("Some skills could not be read: {e}")),
        _ => None,
    };
    if let Some(e) = failure {
        if style::notice(ui, t.red, &e, |ui| ui.add(style::button(ui, "Try again")).clicked()) {
            let asked = if here { String::new() } else { v.asked.clone() };
            with(|s| s.answers.remove(&(kind, asked)));
        }
        ui.add_space(8.0);
    }
    match answer {
        Answer::Loading => {
            ui.horizontal(|ui| {
                style::spinning(ui, 14.0, t.dim);
                ui.label(RichText::new("Looking…").color(t.dim));
            });
        }
        Answer::Failed(_) => {}
        Answer::Found(list, _) if list.is_empty() => {
            ui.label(RichText::new("Nothing found.").color(t.dim));
        }
        Answer::Found(list, _) => {
            let chosen = if kind == Kind::Mcp && v.asked.is_empty() { featured(ui, &list) } else { found_rows(ui, &list) };
            if let Some(chosen) = chosen {
                v.install_here = v.project.is_some();
                v.env = match &chosen {
                    Found::Mcp(m) => m.env.iter().map(|e| (e.name.clone(), String::new())).collect(),
                    _ => Vec::new(),
                };
                v.sheet = Some(chosen);
            }
        }
    }
}

/// The servers shown before any search, by what they are for, on two columns where there is room; the one clicked.
fn featured(ui: &mut egui::Ui, list: &[Found]) -> Option<Found> {
    let t = style::theme(ui);
    let mut chosen = None;
    for (group, servers) in addons::MCP_FEATURED {
        let here: Vec<&Found> =
            servers.iter().filter_map(|(_, id, _)| list.iter().find(|f| matches!(f, Found::Mcp(m) if m.id == *id))).collect();
        if here.is_empty() {
            continue;
        }
        ui.label(RichText::new(group).small().color(t.dim));
        ui.add_space(2.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(32.0, 0.0);
            let columns = if ui.available_width() > 680.0 { 2 } else { 1 };
            ui.columns(columns, |columns| {
                let n = columns.len();
                for (i, found) in here.into_iter().enumerate() {
                    let ui = &mut columns[i % n];
                    if i >= n {
                        style::hairline(ui);
                    }
                    if found_row(ui, found, false).clicked() {
                        chosen = Some(found.clone());
                    }
                }
            });
        });
        ui.add_space(18.0);
    }
    chosen
}

/// What was found, a row each; the one clicked.
fn found_rows(ui: &mut egui::Ui, list: &[Found]) -> Option<Found> {
    let mut chosen = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, found) in list.iter().enumerate() {
            if i > 0 {
                style::hairline(ui);
            }
            if found_row(ui, found, true).clicked() {
                chosen = Some(found.clone());
            }
        }
    });
    chosen
}

/// One of them: its picture (else its kind's icon), its name with its source after it (`source`), a line of what it does.
fn found_row(ui: &mut egui::Ui, found: &Found, source: bool) -> egui::Response {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, found.title()));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let lit = style::hover_fade(ui, &r, r.hovered());
    let ground = rect.expand2(egui::vec2(8.0, 0.0));
    ui.painter().rect_filled(ground, style::radius(ui), t.wash(0.05 * lit));
    let spot = egui::Rect::from_center_size(egui::pos2(rect.left() + 15.0, rect.center().y), egui::vec2(30.0, 30.0));
    match found.picture().filter(|u| picture(ui.ctx(), u)) {
        Some(url) => {
            egui::Image::new(url).corner_radius(style::radius(ui).min(8)).fit_to_exact_size(spot.size()).paint_at(ui, spot);
        }
        None => paint_icon_tile(ui, spot, found.kind()),
    }
    let (left, small) = (spot.right() + 12.0, egui::TextStyle::Small.resolve(ui.style()));
    let room = (rect.right() - left).max(40.0);
    let title = style::faded(ui, found.title(), egui::TextStyle::Body.resolve(ui.style()), t.fg, room);
    let top = rect.center().y - 9.0 - title.size().y / 2.0;
    let after = left + title.size().x.min(room) + 10.0;
    let base = top + style::baseline(&title);
    ui.painter().galley(egui::pos2(left, top), title, t.fg);
    if source && rect.right() - after > 60.0 {
        let source = style::faded(ui, &found.source(), small.clone(), t.dim, rect.right() - after);
        ui.painter().galley(egui::pos2(after, base - style::baseline(&source)), source, t.dim);
    }
    let what = found.description().lines().next().unwrap_or_default().to_owned();
    let what = style::faded(ui, &what, small, t.dim, room);
    ui.painter().galley(egui::pos2(left, rect.center().y + 10.0 - what.size().y / 2.0), what, t.dim);
    style::focus_ring(ui, &r, ground);
    r.tip(found.description())
}

fn paint_icon_tile(ui: &egui::Ui, rect: egui::Rect, kind: Kind) {
    let t = style::theme(ui);
    ui.painter().rect_filled(rect, style::radius(ui).min(8), t.wash(0.06));
    style::paint_icon(ui, kind.icon(), rect, 16.0, t.fg);
}

/// One thing found, to look at before installing: who makes it, what it adds, what it may do, where it goes.
fn sheet(ui: &mut egui::Ui, v: &mut View, found: &Found, folders: &[PathBuf]) {
    let t = style::theme(ui);
    let ctx = ui.ctx().clone();
    let back = egui::Button::image_and_text(style::image(icons::ARROW_LEFT, 14.0).tint(t.dim), RichText::new("Back").color(t.dim))
        .frame_when_inactive(false);
    // Taken: the settings under it would close with it.
    let escape = style::escape(&ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if ui.add(back).clicked() || escape {
        v.sheet = None;
        return;
    }
    ui.add_space(10.0);
    status(ui);
    if let Some(folder) = v.project.as_ref().filter(|_| v.install_here) {
        trust_line(ui, folder);
    }
    ui.horizontal(|ui| {
        let (spot, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
        match found.picture().filter(|u| picture(ui.ctx(), u)) {
            Some(url) => {
                egui::Image::new(url).corner_radius(style::radius(ui)).fit_to_exact_size(spot.size()).paint_at(ui, spot);
            }
            None => {
                let kind = found.kind();
                ui.painter().rect_filled(spot, style::radius(ui), t.tint(kind.color(&t), 0.14));
                style::paint_icon(ui, kind.icon(), spot, 24.0, kind.color(&t));
            }
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(found.title()).heading());
            ui.label(RichText::new(found.source()).small().color(t.dim));
        });
    });
    ui.add_space(12.0);
    if !found.description().is_empty() {
        ui.label(found.description());
        ui.add_space(12.0);
    }
    let warning = match found {
        Found::Skill(_) => "A skill is instructions Pi follows when a task fits. They can ask Pi to run commands: read them first.",
        Found::Mcp(m) if m.package.is_some() => {
            "This server is a program that runs on your computer, started by Pi. Its tools still ask before they run."
        }
        Found::Mcp(_) => {
            "This server runs on the internet: what Pi gives its tools is sent there. They still ask first. If it needs an account, your web browser opens to sign in."
        }
        Found::Package(_) => {
            "A package's extensions are code that runs with your rights in every conversation. Install only what you trust."
        }
    };
    style::notice(ui, t.yellow, warning, |_| ());
    ui.add_space(12.0);
    // What it adds.
    ui.label(RichText::new("What it adds").small().color(t.dim));
    ui.add_space(4.0);
    egui::Frame::new().fill(t.wash(0.04)).corner_radius(style::radius(ui)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mono = |s: &str| RichText::new(s).small();
        match found {
            Found::Skill(s) => {
                let prefix = if s.path.is_empty() { 0 } else { s.path.len() + 1 };
                for (path, size) in s.files.iter().take(30) {
                    ui.label(mono(&format!("{}  ·  {}", &path[prefix..], pier::text::size(*size))));
                }
                if s.files.len() > 30 {
                    ui.label(mono(&format!("and {} more", s.files.len() - 30)));
                }
            }
            Found::Mcp(m) => match m.config(&[]) {
                Some(entry) => {
                    let line = entry.get("url").and_then(|u| u.as_str()).map(str::to_owned).unwrap_or_else(|| {
                        let cmd = entry.get("command").and_then(|c| c.as_str()).unwrap_or_default();
                        let args: Vec<&str> =
                            entry.get("args").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|a| a.as_str()).collect();
                        std::iter::once(cmd).chain(args).collect::<Vec<_>>().join(" ")
                    });
                    ui.label(mono(&format!("{}  →  {line}", m.server_name())));
                    ui.label(RichText::new("Its tools show once a conversation connects to it.").small().color(t.dim));
                }
                None => {
                    ui.label(
                        RichText::new("Pier cannot start this one: it is neither an address nor an npm or PyPI package.").color(t.dim),
                    );
                }
            },
            Found::Package(p) => {
                ui.label(mono(&format!("npm:{}", p.name)));
                ui.label(RichText::new("Its extensions, skills, prompts and themes, as its author declared them.").small().color(t.dim));
            }
        }
    });
    // A server's variables (keys, tokens): asked here, kept in its entry.
    if !v.env.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("What it needs").small().color(t.dim));
        if let Found::Mcp(m) = found {
            for (name, value) in &mut v.env {
                let var = m.env.iter().find(|e| &e.name == name);
                ui.horizontal(|ui| {
                    // The name at the left of a fixed column, so the fields line up.
                    ui.allocate_ui_with_layout(egui::vec2(180.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(180.0);
                        ui.add(egui::Label::new(RichText::new(name.as_str()).small()).truncate());
                    });
                    let hint = match var {
                        Some(e) if e.required => "required",
                        Some(e) if m.remote.is_some() && m.package.is_none() && e.name.eq_ignore_ascii_case("authorization") => {
                            "or sign in: leave empty"
                        }
                        _ => "optional",
                    };
                    let field = egui::TextEdit::singleline(value)
                        .password(var.is_some_and(|e| e.secret) || pier::diag::names_secret(name))
                        .hint_text(hint);
                    ui.add(field);
                });
                if let Some(e) = var.filter(|e| !e.description.is_empty()) {
                    ui.label(RichText::new(&e.description).small().color(t.dim));
                }
            }
            ui.label(
                RichText::new("Kept in mcp.json in plain text; ${NAME} reads it from an environment variable instead.")
                    .small()
                    .color(t.dim),
            );
        }
    }
    ui.add_space(16.0);
    // Where it goes: everywhere, or the project chosen.
    // The controls of the two rows below share the selector's height, all of them centred on one line.
    let mut tall = ui.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("addons row height"))).unwrap_or(28.0);
    ui.horizontal(|ui| {
        ui.label("Install for");
        tall = style::segmented(ui, &mut v.install_here, &[(false, "Everywhere"), (true, "One project")]).rect.height();
        ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("addons row height"), tall));
        if v.install_here {
            if v.project.is_none() {
                v.project = folders.first().cloned();
            }
            let label = v.project.as_ref().map_or_else(|| "No project".to_owned(), |p| super::folder_name(p));
            let button =
                egui::Button::image_and_text(style::image(icons::CHEVRON_DOWN, 12.0).tint(t.dim), label).min_size(egui::vec2(0.0, tall));
            menu::show(ui, button, |ui| {
                for folder in folders {
                    if menu::Item::new(&super::folder_name(folder))
                        .mark(folder)
                        .chosen(v.project.as_ref() == Some(folder))
                        .show(ui)
                        .clicked()
                    {
                        v.project = Some(folder.clone());
                        ui.close();
                    }
                }
            });
        }
    });
    ui.add_space(12.0);
    let scope = if v.install_here { v.project.clone().map(Scope::Project) } else { Some(Scope::Everywhere) };
    let missing = match found {
        Found::Mcp(m) => m.env.iter().filter(|e| e.required).any(|e| v.env.iter().any(|(n, val)| n == &e.name && val.trim().is_empty())),
        _ => false,
    };
    let busy = with(|s| s.busy.is_some());
    ui.horizontal(|ui| {
        let ready = scope.is_some() && !busy && !missing && !matches!(found, Found::Mcp(m) if !m.installable());
        let mut install = ui.add_enabled(ready, style::primary(ui, "Install").min_size(egui::vec2(84.0, tall)));
        if missing {
            install = install.tip("Fill in what it needs first");
        } else if busy {
            install = install.tip("Wait until the other change is done");
        }
        if install.clicked()
            && let Some(scope) = scope
        {
            install_found(&ctx, found.clone(), scope, v.env.clone());
        }
        for (label, url) in links(found) {
            let b = egui::Button::image_and_text(style::image(icons::EXTERNAL_LINK, 13.0).tint(t.dim), label)
                .frame_when_inactive(false)
                .min_size(egui::vec2(0.0, tall));
            if ui.add(b).tip(&url).clicked() {
                super::open_link(&url);
            }
        }
    });
}

/// Where to read more: its page, its repository, its skills.sh page.
fn links(found: &Found) -> Vec<(&'static str, String)> {
    match found {
        Found::Skill(s) => vec![
            ("On GitHub", format!("https://github.com/{}/tree/HEAD/{}", s.repo, s.path)),
            ("On skills.sh", format!("https://skills.sh/{}", s.repo)),
        ],
        Found::Mcp(m) => {
            m.website.iter().map(|w| ("Website", w.clone())).chain(m.repository.iter().map(|r| ("Repository", r.clone()))).collect()
        }
        Found::Package(p) => p.link.iter().map(|l| ("On npm", l.clone())).collect(),
    }
}

fn install_found(ctx: &egui::Context, found: Found, scope: Scope, env: Vec<(String, String)>) {
    let place = match &scope {
        Scope::Everywhere => "everywhere".to_owned(),
        Scope::Project(f) => format!("in {}", super::folder_name(f)),
    };
    let name = found.title().to_owned();
    let shown = ctx.clone();
    run(ctx, format!("Installing {name}…"), move || match found {
        Found::Skill(s) => addons::install_skill(&scope, &s).map(|_| format!("{name} installed {place}. New conversations can use it.")),
        Found::Mcp(m) => {
            let entry = m.config(&env).ok_or("Pier cannot start this server")?;
            add_server(&shown, &scope, &m.server_name(), &name, entry)
        }
        Found::Package(p) => addons::package_command(&scope, true, &format!("npm:{}", p.name))
            .map(|()| format!("{name} installed {place}. New conversations load it.")),
    });
}

/// For the previews: one of the collections of the catalog could not be read.
#[cfg(test)]
pub fn preset_unread(kind: Kind, why: &str) {
    with(|s| {
        if let Some(Answer::Found(_, unread)) = s.answers.get_mut(&(kind, String::new())) {
            *unread = Some(why.to_owned());
        }
    });
}

/// For the previews: a catalog answered beforehand, so no network is asked, and the page on Discover (with the
/// sheet of the first one found, when `sheet`).
#[cfg(test)]
pub fn preset(ctx: &egui::Context, kind: Kind, entries: Vec<McpEntry>, sheet: bool) {
    let found: Vec<Found> = entries.into_iter().map(Found::Mcp).collect();
    let env = match &found[0] {
        Found::Mcp(m) if sheet => m.env.iter().map(|e| (e.name.clone(), String::new())).collect(),
        _ => Vec::new(),
    };
    let v = View { discover: true, sheet: sheet.then(|| found[0].clone()), env, ..Default::default() };
    with(|s| {
        s.answers.insert((kind, String::new()), Answer::Found(found, None));
        s.pictures.clear(); // handed to another window's context
    });
    ctx.data_mut(|d| d.insert_temp(view_id(kind), v));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_skills_are_searched_without_the_network() {
        let skill = |name: &str, description: &str| {
            Found::Skill(SkillEntry {
                name: name.into(),
                description: description.into(),
                repo: "a/b".into(),
                path: name.into(),
                files: vec![],
            })
        };
        let all = vec![skill("pdf", "Reads and fills forms"), skill("docx", "Writes Word files"), skill("brand", "Colours of a FORM")];
        with(|s| s.answers.insert((Kind::Skills, String::new()), Answer::Found(all, Some("GitHub's limit".into()))));
        let ctx = egui::Context::default();
        let names = |query: &str| match catalog(&ctx, Kind::Skills, query) {
            Answer::Found(l, unread) => {
                assert!(unread.is_some(), "a skill can be missing: said with every search");
                l.iter().map(|f| f.title().to_owned()).collect::<Vec<_>>()
            }
            _ => panic!("\"{query}\" asked the network"),
        };
        assert_eq!(names(" Form "), ["pdf", "brand"]);
        assert_eq!(names("DOC"), ["docx"]);
        assert!(names("nothing").is_empty());
    }

    #[test]
    fn a_removal_asked_in_one_project_is_not_asked_in_another() {
        use egui_kittest::kittest::Queryable;
        let project = |name: &str| {
            let folder = std::env::temp_dir().join(format!("pier-addons-{name}-{}", std::process::id()));
            std::fs::create_dir_all(folder.join(".pi")).unwrap();
            std::fs::write(
                folder.join(".pi/mcp.json"),
                r#"{"mcpServers":{"docs":{"command":"npx"},"web":{"url":"https://a.example/mcp"}}}"#,
            )
            .unwrap();
            folder
        };
        let v = std::rc::Rc::new(std::cell::RefCell::new(View { project: Some(project("one")), ..Default::default() }));
        let shown = v.clone();
        let mut h = egui_kittest::Harness::builder().with_size([700.0, 400.0]).build_ui(move |ui| {
            if !style::fonts_ready(ui) {
                return;
            }
            list(ui, Kind::Mcp, &mut shown.borrow_mut());
        });
        h.run_steps(3);
        // Only the one at an address is signed in to.
        assert_eq!(h.query_all_by_label("Connect or sign in").count(), 1);
        h.query_all_by_label("Remove").next().unwrap().click();
        h.run_steps(3);
        assert!(h.query_by_label("Keep").is_some());
        v.borrow_mut().project = Some(project("two"));
        h.run_steps(3);
        assert!(h.query_by_label("Keep").is_none());
    }
}
