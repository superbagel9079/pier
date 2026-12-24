//! Settings › Models: Roles (a model for each role, then the ones that carry on when it runs out) and Accounts (a second
//! key or sign-in for a provider, under a name of its own). Both live in Pier's roles.json.

use super::{PI_FILES, Row, pi_change, pi_files, status};
use crate::app::style::Tip;
use crate::app::{catalog, style};
use eframe::egui::{self, RichText};
use pier::pi::config::{self, PROVIDERS};
use pier::roles::{self, ROLES, Roles};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// A provider as the list shows it: Pi's id, its name, what it is, and how Pi gets in (a key, a sign-in).
struct Base {
    id: &'static str,
    name: &'static str,
    help: &'static str,
    /// Pier's entry for it, when Pier takes a key for it (and the variable Pi also reads it from).
    keyed: Option<&'static config::Provider>,
    /// Pi's /login signs in to it.
    signs_in: bool,
}

/// Every provider the list shows: those Pier takes a key for, then the subscriptions Pi signs in to.
fn bases() -> Vec<Base> {
    PROVIDERS
        .iter()
        .map(|p| Base { id: p.id, name: p.name, help: p.help, keyed: Some(p), signs_in: p.id == "anthropic" })
        .chain([
            Base {
                id: "openai-codex",
                name: "ChatGPT (Codex)",
                help: "ChatGPT Plus or Pro: sign in, Pi uses your plan.",
                keyed: None,
                signs_in: true,
            },
            Base { id: "github-copilot", name: "GitHub Copilot", help: "A Copilot plan: sign in.", keyed: None, signs_in: true },
        ])
        .collect()
}

/// A model a role may run on at most, the first and those that carry on.
const CHAIN_MAX: usize = 4;

#[derive(Default)]
struct Edit {
    read: Option<(Instant, Roles)>,
    /// The provider an account is being added to, and its name so far.
    adding: Option<(&'static str, String)>,
    /// The account whose key is being typed, and the key.
    key_for: Option<String>,
    key: String,
    /// The account a click on Remove asked about.
    removing: Option<String>,
}

thread_local! {
    static EDIT: RefCell<Edit> = RefCell::new(Edit::default());
}

/// roles.json, read again each second.
fn current() -> Roles {
    EDIT.with_borrow_mut(|e| {
        if e.read.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(1)) {
            match roles::load(&roles::path()) {
                Ok(r) => e.read = Some((Instant::now(), r)),
                Err(err) => {
                    pi_change(Err(err));
                    e.read = Some((Instant::now(), Roles::default()));
                }
            }
        }
        e.read.as_ref().map(|(_, r)| r.clone()).unwrap_or_default()
    })
}

/// Changes roles.json; new conversations and agents use it, open ones keep what they started with.
fn change(f: impl FnOnce(&mut Roles)) {
    let file = roles::path();
    let result = roles::load(&file).and_then(|mut r| {
        f(&mut r);
        roles::save(&file, &r)
    });
    pi_change(result);
    EDIT.with_borrow_mut(|e| e.read = None);
    PI_FILES.with_borrow_mut(|p| p.changed = true);
}

pub(super) fn rows<'a>() -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = ROLES
        .iter()
        .map(|&(id, title, help)| Row {
            page: "models",
            section: "Roles",
            wide: false,
            title,
            help,
            control: Box::new(move |ui: &mut egui::Ui| role(ui, id)),
        })
        .collect();
    rows.push(Row {
        page: "models",
        section: "Providers and accounts",
        wide: true,
        title: "Providers and accounts",
        help: "A key or a sign-in for each provider Pi may use. + Account adds another one under a name of its own: its \
               models show apart in the pickers (Anthropic (work) › claude-sonnet-4-5), and a role can carry on with it \
               when another runs out.",
        control: Box::new(accounts),
    });
    rows
}

/// A role's models, right to left as the row lays them out: `+`, then the last that carries on … the first. Three or
/// more do not fit beside the title: one under the other then, from the first.
fn role(ui: &mut egui::Ui, role: &'static str) {
    if current().chain(role).len() > 2 {
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.spacing_mut().item_spacing.y = style::space::XS;
            ui.add_space(style::space::L);
            role_models(ui, role, true);
            ui.add_space(style::space::L);
        });
    } else {
        role_models(ui, role, false);
    }
}

fn role_models(ui: &mut egui::Ui, role: &'static str, down: bool) {
    let chain = current().chain(role).to_vec();
    let unset = match role {
        "orchestrator" => "Not set",
        "vision" => "Same as the orchestrator",
        _ => "Same as the conversation",
    };
    let id = egui::Id::NULL.with(("role", role));
    let mut new: Option<Vec<String>> = None;
    let more = |ui: &mut egui::Ui, new: &mut Option<Vec<String>>| {
        if !chain.is_empty()
            && chain.len() < CHAIN_MAX
            && let Some(key) = catalog::add_picker(ui, "+", id.with("add"))
        {
            *new = Some(chain.iter().cloned().chain([key]).collect());
        }
    };
    let then = |ui: &mut egui::Ui| ui.label(RichText::new("then").small().color(style::theme(ui).dim));
    if !down {
        more(ui, &mut new);
    }
    if chain.is_empty()
        && let Some(Some(key)) = catalog::picker(ui, None, unset, id)
    {
        new = Some(vec![key]);
    }
    for k in 0..chain.len() {
        let i = if down { k } else { chain.len() - 1 - k };
        if down && i > 0 {
            then(ui);
        }
        let remove = if chain.len() > 1 { "Remove" } else { unset };
        if let Some(pick) = catalog::picker(ui, Some(&chain[i]), remove, id.with(i)) {
            let mut models = chain.clone();
            match pick {
                Some(key) => models[i] = key,
                None => {
                    models.remove(i);
                }
            }
            new = Some(models);
        }
        if !down && i > 0 {
            then(ui);
        }
    }
    if down {
        more(ui, &mut new);
    }
    if let Some(models) = new {
        let set = !models.is_empty();
        change(|r| r.set(role, models));
        if role == "orchestrator" {
            // Auto is what uses the roles: new conversations start on it once there is an orchestrator.
            let default = pi_files(|p| config::default_model(&p.settings));
            if set && default.is_none() {
                pi_change(config::set_default_model(&config::settings_path(), Some(roles::AUTO)));
            } else if !set && default.as_deref() == Some(roles::AUTO) {
                pi_change(config::set_default_model(&config::settings_path(), None));
            }
        }
    }
}

/// Every provider: its own account (a key, a sign-in) on its line, the accounts Pier adds under it.
fn accounts(ui: &mut egui::Ui) {
    let list = current().accounts;
    style::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        for (n, base) in bases().iter().enumerate() {
            if n > 0 {
                ui.separator();
            }
            provider(ui, base, &list);
        }
        // Signed in elsewhere, to a provider the list does not show (Google AI Ultra…).
        let others: Vec<String> = pi_files(|p| config::stored(&p.auth))
            .into_iter()
            .filter(|id| !id.contains('~') && bases().iter().all(|b| b.id != id))
            .collect();
        if !others.is_empty() {
            ui.separator();
            let t = style::theme(ui);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Also signed in: {}", others.join(", "))).small().color(t.dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open Pi to sign in…").tip("For a provider not listed here: type /login and follow it").clicked() {
                        sign_in();
                    }
                });
            });
        }
    });
}

fn sign_in() {
    let opened = pier::pi::process::open_console().map_err(|e| format!("Cannot start Pi: {e}"));
    if opened.is_ok() {
        PI_FILES.with_borrow_mut(|p| p.changed = true);
    }
    pi_change(opened);
}

/// A provider: its name and own account, its added accounts indented under it, then the line adding one.
fn provider(ui: &mut egui::Ui, base: &Base, list: &[roles::Account]) {
    let t = style::theme(ui);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(style::strong(base.name));
            ui.label(RichText::new(base.help).small().color(t.dim));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let adding = EDIT.with_borrow(|e| e.adding.as_ref().is_some_and(|a| a.0 == base.id));
            if !adding && ui.button("+ Account").tip(format!("Another {} account, under a name of its own", base.name)).clicked() {
                EDIT.with_borrow_mut(|e| e.adding = Some((base.id, String::new())));
            }
            credential(ui, base, base.id, base.name, false);
        });
    });
    for a in list.iter().filter(|a| a.base == base.id) {
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(&a.name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| credential(ui, base, &a.id, &a.name, true));
        });
    }
    let adding = EDIT.with_borrow(|e| e.adding.clone().filter(|a| a.0 == base.id));
    if let Some((_, mut name)) = adding {
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text("Its name: work, personal…").desired_width(220.0));
            if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !name.trim().is_empty();
            let add = ui.add_enabled(ready, egui::Button::new("Add")).clicked() || (enter && ready);
            let cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            if add {
                change(|r| {
                    r.add_account(base.id, base.name, &name);
                });
                EDIT.with_borrow_mut(|e| e.adding = None);
            } else if cancel {
                EDIT.with_borrow_mut(|e| e.adding = None);
            } else {
                EDIT.with_borrow_mut(|e| e.adding = Some((base.id, name)));
            }
        });
    }
}

/// An account's credential and buttons, right to left: the provider's own (`added` false) or one Pier added.
fn credential(ui: &mut egui::Ui, base: &Base, id: &str, name: &str, added: bool) {
    let t = style::theme(ui);
    let (typing, removing) = EDIT.with_borrow(|e| (e.key_for.as_deref() == Some(id), e.removing.as_deref() == Some(id)));
    if typing {
        let mut key = EDIT.with_borrow(|e| e.key.clone());
        let cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        let save = ui.add_enabled(!key.trim().is_empty(), egui::Button::new("Save")).clicked();
        let r = ui.add(egui::TextEdit::singleline(&mut key).password(true).hint_text("Paste the key").desired_width(220.0));
        if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (save || enter) && !key.trim().is_empty() {
            pi_change(config::set_key(&config::auth_path(), id, &key));
            PI_FILES.with_borrow_mut(|p| p.changed = true);
            EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (None, String::new()));
        } else if cancel {
            EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (None, String::new()));
        } else {
            EDIT.with_borrow_mut(|e| e.key = key);
        }
        return;
    }
    if removing {
        if ui.button("Cancel").clicked() {
            EDIT.with_borrow_mut(|e| e.removing = None);
        }
        let what =
            if added { "Removes the account, its key or sign-in, and its models from the roles" } else { "Removes it from Pi's auth.json" };
        if ui.button(RichText::new("Remove it").color(t.red)).tip(what).clicked() {
            if added {
                let id = id.to_owned();
                change(|r| r.remove_account(&id));
            }
            pi_change(config::remove(&config::auth_path(), id));
            PI_FILES.with_borrow_mut(|p| p.changed = true);
            EDIT.with_borrow_mut(|e| e.removing = None);
        }
        return;
    }
    let stored = pi_files(|p| p.auth.get(id).and_then(|v| v.get("type")).and_then(|v| v.as_str()).map(str::to_owned));
    let from_env = !added && stored.is_none() && base.keyed.is_some_and(|p| std::env::var_os(p.env).is_some_and(|v| !v.is_empty()));
    if (added || stored.is_some()) && ui.button("Remove").clicked() {
        EDIT.with_borrow_mut(|e| e.removing = Some(id.to_owned()));
    }
    if base.signs_in && stored.as_deref() != Some("api_key") {
        let label = if stored.is_some() { "Sign in again…" } else { "Sign in…" };
        if ui.button(label).tip(format!("Opens Pi in a window: type /login there and choose {name}")).clicked() {
            sign_in();
        }
    }
    if base.keyed.is_some() && stored.as_deref() != Some("oauth") {
        let label = match stored.as_deref() {
            Some("api_key") => "Replace key",
            _ => "Add key",
        };
        if ui.button(label).clicked() {
            EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (Some(id.to_owned()), String::new()));
        }
    }
    match stored.as_deref() {
        Some("api_key") => status(ui, "Key saved", t.green),
        Some(_) => status(ui, "Signed in", t.green),
        None if from_env => status(ui, &format!("From {}", base.keyed.map_or("", |p| p.env)), t.dim),
        None => {}
    }
}
