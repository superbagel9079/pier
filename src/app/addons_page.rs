//! Settings › Skills, MCP servers and Packages: what is installed, everywhere or in one project (a list to turn
//! things on and off), and what can be found (cards, from the MCP registry, GitHub and npm), each looked at on its
//! own sheet before it is installed. The network and Pi's commands run on threads; the page never waits on them.

use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, RichText};
use pier::addons::{self, McpEntry, PackageEntry, Scope, SkillEntry};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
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
            Kind::Skills => icons::SPARKLES,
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
    Found(Vec<Found>),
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
    /// What the last action said: true when it went well.
    said: Option<(bool, String)>,
    /// Installed lists, read again when older than a few seconds or after a change.
    installed: HashMap<(Kind, Scope), (Instant, Installed)>,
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
            s.said = Some(match result {
                Ok(m) => (true, m),
                Err(e) => (false, e),
            });
            s.installed.clear();
        });
        ctx.request_repaint();
    });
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
    let key = (kind, query.trim().to_owned());
    if let Some(a) = with(|s| s.answers.get(&key).cloned()) {
        return a;
    }
    with(|s| s.answers.insert(key.clone(), Answer::Loading));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let q = key.1.clone();
        let answer = match kind {
            Kind::Mcp if q.is_empty() => Ok(addons::featured_mcp().into_iter().map(Found::Mcp).collect()),
            Kind::Mcp => addons::search_mcp(&q).map(|l| l.into_iter().filter(McpEntry::installable).map(Found::Mcp).collect()),
            Kind::Skills => {
                // A repository typed (owner/name) lists its skills; else the known repositories, filtered.
                let repos: Vec<String> =
                    if addons::valid_repo(&q) { vec![q.clone()] } else { addons::SKILL_REPOS.iter().map(|r| (*r).to_owned()).collect() };
                let mut all = Vec::new();
                let mut error = None;
                for repo in repos {
                    match addons::repo_skills(&repo) {
                        Ok(list) => all.extend(list),
                        Err(e) => error = Some(e),
                    }
                }
                let wanted = q.to_lowercase();
                let found: Vec<Found> = all
                    .into_iter()
                    .filter(|s| {
                        addons::valid_repo(&q)
                            || wanted.is_empty()
                            || s.name.to_lowercase().contains(&wanted)
                            || s.description.to_lowercase().contains(&wanted)
                    })
                    .map(Found::Skill)
                    .collect();
                match error {
                    Some(e) if found.is_empty() => Err(e),
                    _ => Ok(found),
                }
            }
            Kind::Packages => addons::search_packages(&q).map(|list| {
                list.into_iter()
                    .map(|mut p| {
                        p.image = addons::package_image(&p.name);
                        Found::Package(p)
                    })
                    .collect()
            }),
        };
        with(|s| {
            s.answers.insert(
                key,
                match answer {
                    Ok(l) => Answer::Found(l),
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
    /// A removal waiting for its confirmation.
    removing: Option<String>,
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
        ui.horizontal(|ui| {
            style::segmented(ui, &mut v.discover, &[(false, "Installed"), (true, "Discover")]);
            if !v.discover {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| scope_picker(ui, kind, &mut v.project, folders));
            }
        });
        ui.add_space(12.0);
        status(ui);
        if v.discover {
            discover(ui, kind, &mut v);
        } else {
            list(ui, kind, &mut v);
        }
    }
    ui.data_mut(|d| d.insert_temp(view_id(kind), v));
}

/// Everywhere, or one of the projects.
fn scope_picker(ui: &mut egui::Ui, kind: Kind, project: &mut Option<PathBuf>, folders: &[PathBuf]) {
    let label = project.as_ref().map_or_else(|| "Everywhere".to_owned(), |p| super::folder_name(p));
    let button = egui::Button::image_and_text(style::image(icons::CHEVRON_DOWN, 12.0).tint(style::theme(ui).dim), label);
    let (_, _) = menu::show(ui, button, |ui| {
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
            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            style::spinner(ui, r, 14.0, t.dim);
            ui.label(RichText::new(what).color(t.dim));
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
    let rows: Vec<(String, String, Option<bool>, String)> = match installed(kind, &scope) {
        // (key, title, detail, on, what Remove removes)
        Installed::Skills(list) => {
            list.into_iter().map(|s| (s.name, s.description, Some(s.enabled), s.dir.display().to_string())).collect()
        }
        Installed::Servers(Ok(list)) => list
            .into_iter()
            .map(|s| {
                let what = if s.only_override { "Turns the everywhere server of this name on or off here".to_owned() } else { s.what };
                (s.name.clone(), what, Some(s.enabled), s.name)
            })
            .collect(),
        Installed::Servers(Err(e)) => {
            style::notice(ui, t.red, &e, |_| ());
            Vec::new()
        }
        Installed::Packages(list) => list.into_iter().map(|p| (p.clone(), String::new(), None, p)).collect(),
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
        style::card(ui).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, (title, detail, on, target)) in rows.iter().enumerate() {
                if i > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range().shrink(8.0), y, egui::Stroke::new(1.0, t.line));
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(48.0);
                    ui.add_space(6.0);
                    let (spot, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    paint_icon_tile(ui, spot, kind);
                    ui.add_space(4.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        let removing = v.removing.as_deref() == Some(target.as_str());
                        if removing {
                            if ui.add(egui::Button::new(RichText::new("Remove").color(t.red))).clicked() {
                                remove(&ctx, kind, &scope, target);
                                v.removing = None;
                            }
                            if ui.button("Keep").clicked() {
                                v.removing = None;
                            }
                        } else if style::icon_button(ui, icons::TRASH, "Remove", false).clicked() {
                            v.removing = Some(target.clone());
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
        let field = ui.add(egui::TextEdit::singleline(&mut v.typed).hint_text(hint).desired_width(ui.available_width() - 110.0));
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let label = match kind {
            Kind::Skills => "Look",
            Kind::Mcp => "Add",
            Kind::Packages => "Install",
        };
        let go = ui.add_enabled(!busy && !v.typed.trim().is_empty(), style::primary(ui, label)).clicked() || (enter && !busy);
        if go && !v.typed.trim().is_empty() {
            let typed = v.typed.trim().to_owned();
            match kind {
                Kind::Skills => {
                    // The repository's skills, as cards to look at before installing.
                    let repo = typed.trim_start_matches("https://github.com/").trim_end_matches('/').to_owned();
                    v.discover = true;
                    v.query = repo.clone();
                    v.asked = repo;
                }
                Kind::Mcp => match addons::entry_from_text(&typed) {
                    Some(entry) => {
                        let name = if v.typed_name.trim().is_empty() { guess_name(&typed) } else { v.typed_name.trim().to_owned() };
                        let scope = scope.clone();
                        run(&ctx, format!("Adding {name}…"), move || {
                            addons::add_server(&scope, &name, entry).map(|()| format!("{name} added. New conversations connect to it."))
                        });
                        v.typed.clear();
                        v.typed_name.clear();
                    }
                    None => with(|s| s.said = Some((false, "Type a command or an address.".into()))),
                },
                Kind::Packages => {
                    let scope = scope.clone();
                    run(&ctx, format!("Installing {typed}…"), move || {
                        addons::package_command(&scope, true, &typed).map(|()| format!("{typed} installed. New conversations load it."))
                    });
                    v.typed.clear();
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

/// The catalog: a search, then cards.
fn discover(ui: &mut egui::Ui, kind: Kind, v: &mut View) {
    let t = style::theme(ui);
    let hint = match kind {
        Kind::Skills => "Search the known collections, or type owner/repository",
        Kind::Mcp => "Search the official MCP registry",
        Kind::Packages => "Search Pi packages on npm",
    };
    let id = egui::Id::NULL.with(("addons search", kind));
    let r = style::search(ui, &mut v.query, hint, id, false);
    // Asked once typing pauses (600 ms), or on Enter.
    let since: f64 = ui.data(|d| d.get_temp(id.with("typed"))).unwrap_or(0.0);
    let now = ui.input(|i| i.time);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(id.with("typed"), now));
    }
    if v.query != v.asked && (now - since > 0.6 || ui.input(|i| i.key_pressed(egui::Key::Enter))) {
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
    match catalog(&ctx, kind, &v.asked) {
        Answer::Loading => {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                style::spinner(ui, r, 14.0, t.dim);
                ui.label(RichText::new("Looking…").color(t.dim));
            });
        }
        Answer::Failed(e) => {
            if style::notice(ui, t.red, &e, |ui| ui.button("Try again").clicked()) {
                with(|s| s.answers.remove(&(kind, v.asked.clone())));
            }
        }
        Answer::Found(list) if list.is_empty() => {
            ui.label(RichText::new("Nothing found.").color(t.dim));
        }
        Answer::Found(list) => {
            if let Some(chosen) = cards(ui, &list) {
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

/// The cards, as many across as fit; the one clicked.
fn cards(ui: &mut egui::Ui, list: &[Found]) -> Option<Found> {
    const W: f32 = 210.0;
    const H: f32 = 176.0;
    const GAP: f32 = 12.0;
    let width = ui.available_width();
    let across = ((width + GAP) / (W + GAP)).floor().max(1.0) as usize;
    let w = (width - GAP * (across - 1) as f32) / across as f32;
    let mut chosen = None;
    for row in list.chunks(across) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for found in row {
                if card(ui, found, egui::vec2(w, H)).clicked() {
                    chosen = Some(found.clone());
                }
            }
        });
        ui.add_space(GAP);
    }
    chosen
}

/// One card: its cover (its picture, else its kind's tint and icon), its name, two lines of what it does, its source.
fn card(ui: &mut egui::Ui, found: &Found, size: egui::Vec2) -> egui::Response {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let radius = style::radius(ui).max(8);
    let lit = style::hover_fade(ui, &r, r.hovered());
    ui.painter().rect(rect, radius, t.card, egui::Stroke::new(1.0, style::mix(t.line, t.dim, 0.3 * lit)), egui::StrokeKind::Inside);
    let cover = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 72.0)).shrink(1.0);
    let kind = found.kind();
    let tint = kind.color(&t);
    ui.painter().rect_filled(cover, egui::CornerRadius { nw: radius - 1, ne: radius - 1, sw: 0, se: 0 }, t.tint(tint, 0.14));
    let spot = egui::Rect::from_center_size(cover.center(), egui::vec2(40.0, 40.0));
    match found.picture().filter(|u| picture(ui.ctx(), u)) {
        Some(url) => {
            egui::Image::new(url).corner_radius(style::radius(ui)).fit_to_exact_size(spot.size()).paint_at(ui, spot);
        }
        None => style::paint_icon(ui, kind.icon(), spot, 26.0, tint),
    }
    let inner = egui::Rect::from_min_max(egui::pos2(rect.left() + 12.0, cover.bottom() + 10.0), rect.max - egui::vec2(12.0, 10.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 3.0;
    child.add(egui::Label::new(RichText::new(found.title()).strong().color(t.fg)).truncate());
    let mut job = egui::text::LayoutJob::single_section(
        found.description().to_owned(),
        egui::TextFormat::simple(egui::TextStyle::Small.resolve(ui.style()), t.dim),
    );
    job.wrap = egui::text::TextWrapping { max_width: inner.width(), max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
    child.label(job);
    let foot = egui::Rect::from_min_max(egui::pos2(inner.left(), inner.bottom() - 16.0), inner.max);
    let mut foot_ui = ui.new_child(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::top_down(egui::Align::Min)));
    foot_ui.add(egui::Label::new(RichText::new(found.source()).small().color(t.dim)).truncate());
    r.tip(found.description())
}

fn paint_icon_tile(ui: &egui::Ui, rect: egui::Rect, kind: Kind) {
    let t = style::theme(ui);
    let tint = kind.color(&t);
    ui.painter().rect_filled(rect, style::radius(ui).min(8), t.tint(tint, 0.14));
    style::paint_icon(ui, kind.icon(), rect, 16.0, tint);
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
        Found::Mcp(_) => "This server runs elsewhere; Pi sends it what its tools are given. Its tools still ask before they run.",
        Found::Package(_) => {
            "A package's extensions are code that runs with your rights in every conversation. Install only what you trust."
        }
    };
    style::notice(ui, t.yellow, warning, |_| ());
    ui.add_space(12.0);
    // What it adds.
    ui.label(RichText::new("What it adds").small().color(t.dim));
    ui.add_space(4.0);
    style::card(ui).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mono = |s: &str| RichText::new(s).small();
        match found {
            Found::Skill(s) => {
                let prefix = if s.path.is_empty() { 0 } else { s.path.len() + 1 };
                for (path, size) in s.files.iter().take(30) {
                    ui.label(mono(&format!("{}  ·  {}", &path[prefix..], human(*size))));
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
                    let field = egui::TextEdit::singleline(value)
                        .password(var.is_some_and(|e| e.secret))
                        .hint_text(if var.is_some_and(|e| e.required) { "required" } else { "optional" });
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
        let install = ui
            .add_enabled(ready, style::primary(ui, "Install").min_size(egui::vec2(84.0, tall)))
            .on_disabled_hover_text(if missing { "Fill in what it needs first" } else { "" });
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
                open_link(&url);
            }
        }
    });
}

/// Opens a page in the default browser: only https addresses, since they come from the catalogs.
fn open_link(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return;
    }
    let mut cmd = std::process::Command::new("rundll32.exe");
    cmd.args(["url.dll,FileProtocolHandler", url]);
    if let Err(e) = cmd.spawn() {
        with(|s| s.said = Some((false, format!("Cannot open {url}: {e}"))));
    }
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
    run(ctx, format!("Installing {name}…"), move || match found {
        Found::Skill(s) => addons::install_skill(&scope, &s).map(|_| format!("{name} installed {place}. New conversations can use it.")),
        Found::Mcp(m) => {
            let entry = m.config(&env).ok_or("Pier cannot start this server")?;
            addons::add_server(&scope, &m.server_name(), entry).map(|()| format!("{name} added {place}. New conversations connect to it."))
        }
        Found::Package(p) => addons::package_command(&scope, true, &format!("npm:{}", p.name))
            .map(|()| format!("{name} installed {place}. New conversations load it.")),
    });
}

fn human(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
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
    with(|s| s.answers.insert((kind, String::new()), Answer::Found(found)));
    ctx.data_mut(|d| d.insert_temp(view_id(kind), v));
}
