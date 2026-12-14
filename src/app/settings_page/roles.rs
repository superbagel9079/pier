//! Settings › Models: Roles (a model for each role, then the ones that carry on when it runs out) and Accounts (a second
//! key or sign-in for a provider, under a name of its own). Both live in Pier's roles.json.

use super::{PI_FILES, Row, pi_change, pi_files, status};
use crate::app::style::Tip;
use crate::app::{catalog, menu, style};
use eframe::egui::{self, RichText};
use pier::pi::config::{self, PROVIDERS};
use pier::roles::{self, ROLES, Roles};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// The providers an account can be of: those Pier has a key for, and the subscriptions Pi signs in to.
fn bases() -> Vec<(&'static str, &'static str)> {
    PROVIDERS.iter().map(|p| (p.id, p.name)).chain([("openai-codex", "ChatGPT (Codex)"), ("github-copilot", "GitHub Copilot")]).collect()
}

/// A model a role may run on at most, the first and those that carry on.
const CHAIN_MAX: usize = 4;

#[derive(Default)]
struct Edit {
    read: Option<(Instant, Roles)>,
    /// The account being added: the provider's index in `bases()`, its name.
    adding: (usize, String),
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
        section: "Provider accounts",
        wide: true,
        title: "Provider accounts",
        help: "A second key or sign-in for a provider, under a name of its own: its models show apart in the pickers \
               (Anthropic (work) › claude-sonnet-4-5), and a role can carry on with it when another runs out.",
        control: Box::new(accounts),
    });
    rows
}

/// A role's models, right to left as the row lays them out: `+`, then the last that carries on … the first.
fn role(ui: &mut egui::Ui, role: &'static str) {
    let chain = current().chain(role).to_vec();
    let unset = match role {
        "orchestrator" => "Not set",
        "vision" => "Same as the orchestrator",
        _ => "Same as the conversation",
    };
    let id = egui::Id::NULL.with(("role", role));
    let mut new: Option<Vec<String>> = None;
    if !chain.is_empty() && chain.len() < CHAIN_MAX {
        let add = catalog::add_picker(ui, "+", id.with("add"));
        if let Some(key) = add {
            new = Some(chain.iter().cloned().chain([key]).collect());
        }
    }
    if chain.is_empty()
        && let Some(Some(key)) = catalog::picker(ui, None, unset, id)
    {
        new = Some(vec![key]);
    }
    for i in (0..chain.len()).rev() {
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
        if i > 0 {
            ui.label(RichText::new("then").small().color(style::theme(ui).dim));
        }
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

/// The accounts: each with its credential and buttons, then a line to add one.
fn accounts(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let list = current().accounts;
    let bases = bases();
    style::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        for a in &list {
            let base = bases.iter().find(|b| b.0 == a.base).map_or(a.base.as_str(), |b| b.1);
            let has = pi_files(|p| p.auth.get(&a.id).and_then(|v| v.get("type")).and_then(|v| v.as_str()).map(str::to_owned));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(style::strong(&a.name));
                    ui.label(RichText::new(format!("An account of {base} · {}", a.id)).small().color(t.dim));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| account(ui, a, has.as_deref()));
            });
            ui.separator();
        }
        if list.is_empty() {
            ui.label(RichText::new("None yet. Add one:").color(t.dim));
        } else {
            ui.label(RichText::new("Add another:").small().color(t.dim));
        }
        ui.horizontal(|ui| {
            let (mut at, mut name) = EDIT.with_borrow(|e| e.adding.clone());
            at = at.min(bases.len() - 1);
            menu::show(ui, egui::Button::new(style::picked(bases[at].1.to_owned(), ui)), |ui| {
                for (n, b) in bases.iter().enumerate() {
                    if menu::Item::new(b.1).chosen(n == at).show(ui).clicked() {
                        at = n;
                        ui.close();
                    }
                }
            });
            let field = egui::TextEdit::singleline(&mut name).hint_text("Its name: work, personal…").desired_width(200.0);
            let r = ui.add(field);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !name.trim().is_empty();
            if (ui.add_enabled(ready, egui::Button::new("Add")).clicked() || enter) && ready {
                let (base, base_name) = bases[at];
                change(|r| {
                    r.add_account(base, base_name, &name);
                });
                name.clear();
            }
            EDIT.with_borrow_mut(|e| e.adding = (at, name));
        });
    });
}

/// One account's buttons and credential, right to left.
fn account(ui: &mut egui::Ui, a: &roles::Account, has: Option<&str>) {
    let t = style::theme(ui);
    let (typing, removing) = EDIT.with_borrow(|e| (e.key_for.as_deref() == Some(&a.id), e.removing.as_deref() == Some(&a.id)));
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
            pi_change(config::set_key(&config::auth_path(), &a.id, &key));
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
        let remove = ui.button(RichText::new("Remove it").color(t.red));
        if remove.tip("Removes the account, its key or sign-in, and its models from the roles").clicked() {
            let id = a.id.clone();
            change(|r| r.remove_account(&id));
            pi_change(config::remove(&config::auth_path(), &a.id));
            EDIT.with_borrow_mut(|e| e.removing = None);
        }
        return;
    }
    if ui.button("Remove").clicked() {
        EDIT.with_borrow_mut(|e| e.removing = Some(a.id.clone()));
    }
    let sign_in = ui.button("Sign in…").tip(format!("Opens Pi in a window: type /login there and choose {}", a.name));
    if sign_in.clicked() {
        let opened = pier::pi::process::open_console().map_err(|e| format!("Cannot start Pi: {e}"));
        if opened.is_ok() {
            PI_FILES.with_borrow_mut(|p| p.changed = true);
        }
        pi_change(opened);
    }
    let key_label = if has == Some("api_key") { "Replace key" } else { "Add key" };
    if ui.button(key_label).clicked() {
        EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (Some(a.id.clone()), String::new()));
    }
    match has {
        Some("api_key") => status(ui, "Key saved", t.green),
        Some(_) => status(ui, "Signed in", t.green),
        None => status(ui, "No key or sign-in yet", t.dim),
    }
}
