//! Settings › Models: Roles (a model for each role, then the ones that carry on when it runs out) and the providers Pi
//! has a way in to, with accounts of Pier's own (a second key or sign-in, under a name). Both live in Pier's roles.json.

use super::{CUSTOM, Row, keys_changed, pi_change, pi_files, row, status};
use crate::app::style::Tip;
use crate::app::{catalog, icons, menu, style};
use eframe::egui::{self, RichText};
use pier::pi::config::{self, PROVIDERS};
use pier::roles::{self, ROLES, Roles};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// A provider as the list shows it: Pi's id, its name, what it is, and how Pi gets in (a key, a sign-in).
struct Base<'a> {
    id: &'a str,
    name: &'a str,
    help: &'static str,
    /// Pier's entry for it, when Pier takes a key for it (and the variable Pi also reads it from).
    keyed: Option<&'static config::Provider>,
    /// Pi's /login signs in to it.
    signs_in: bool,
    /// In Pier's own list: a second account can be added. The others were signed in to in Pi's window.
    listed: bool,
}

/// Every provider the list shows: those Pier takes a key for, then the subscriptions Pi signs in to.
fn bases() -> Vec<Base<'static>> {
    PROVIDERS
        .iter()
        .map(|p| Base { id: p.id, name: p.name, help: p.help, keyed: Some(p), signs_in: p.id == "anthropic", listed: true })
        .chain([
            Base {
                id: "openai-codex",
                name: config::provider_name("openai-codex"),
                help: "ChatGPT Plus or Pro: sign in, Pi uses your plan.",
                keyed: None,
                signs_in: true,
                listed: true,
            },
            Base {
                id: "github-copilot",
                name: config::provider_name("github-copilot"),
                help: "A Copilot plan: sign in.",
                keyed: None,
                signs_in: true,
                listed: true,
            },
        ])
        .collect()
}

/// A model a role may run on at most, the first and those that carry on.
const CHAIN_MAX: usize = 4;
/// The width of a page where two models fit on one line.
const TWO_BESIDE: f32 = 560.0;
/// A model's line when they are one under the other.
const LINE: f32 = 32.0;

#[derive(Default)]
struct Edit {
    read: Option<(Instant, Roles)>,
    /// The provider chosen in the list to add, until Pi has a way in.
    chosen: Option<&'static str>,
    /// The account being named (its id) and its name so far: a new one with its key, or one renamed.
    naming: Option<(String, String)>,
    /// The provider an account is being added to, and its name so far.
    adding: Option<(String, String)>,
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

/// Changes roles.json; new conversations and agents use it, open ones keep what they started with. Whether it was saved.
fn change(f: impl FnOnce(&mut Roles)) -> bool {
    let file = roles::path();
    let result = roles::load(&file).and_then(|mut r| {
        f(&mut r);
        roles::save(&file, &r)
    });
    let saved = result.is_ok();
    keys_changed(result);
    EDIT.with_borrow_mut(|e| e.read = None);
    saved
}

pub(super) fn rows() -> Vec<Row> {
    let mut rows: Vec<Row> =
        ROLES.iter().map(|&(id, title, help)| Row { quiet: true, ..row("Roles", title, help, move |ui, _, _| role(ui, id)) }).collect();
    let title = "Providers and accounts";
    let help = "Keys, sign-ins, and servers on this PC such as Ollama.";
    rows.push(Row { wide: true, ..row(title, title, help, |ui, _, _| accounts(ui)) });
    rows
}

/// A role's models, right to left as the row lays them out: `+`, then the last that carries on … the first. Three or
/// more do not fit beside the title, nor two in a narrow page: one under the other then, from the first, with the `+` on
/// the last line.
fn role(ui: &mut egui::Ui, role: &'static str) {
    let chain = current().chain(role).to_vec();
    let unset = match role {
        "orchestrator" => "Not set",
        "vision" => "Same as the orchestrator",
        _ => "Same as the conversation",
    };
    let id = egui::Id::NULL.with(("role", role));
    let mut new: Option<Vec<String>> = None;
    let plus = |ui: &mut egui::Ui, new: &mut Option<Vec<String>>, shown: bool| {
        if !shown {
            ui.add_space(28.0 + ui.spacing().item_spacing.x); // the +'s place: the models line up
        } else if let Some(key) = catalog::add_picker(ui, id.with("add")) {
            *new = Some(chain.iter().cloned().chain([key]).collect());
        }
    };
    let model = |ui: &mut egui::Ui, new: &mut Option<Vec<String>>, i: usize| {
        let remove = if chain.len() > 1 { "Remove" } else { unset };
        if let Some(pick) = catalog::picker(ui, Some(&chain[i]), remove, id.with(i)) {
            let mut models = chain.clone();
            match pick {
                Some(key) => models[i] = key,
                None => {
                    models.remove(i);
                }
            }
            *new = Some(models);
        }
        if i > 0 {
            ui.label(RichText::new("then").small().color(style::theme(ui).dim));
        }
    };
    if chain.is_empty() {
        plus(ui, &mut new, false);
        if let Some(Some(key)) = catalog::picker(ui, None, unset, id) {
            new = Some(vec![key]);
        }
    } else if chain.len() == 1 || (chain.len() == 2 && ui.clip_rect().width() > TWO_BESIDE) {
        plus(ui, &mut new, true);
        for i in (0..chain.len()).rev() {
            model(ui, &mut new, i);
        }
    } else {
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.spacing_mut().item_spacing.y = 0.0;
            let around = (super::ROW - LINE) / 2.0; // the first model level with the title
            ui.add_space(around);
            for i in 0..chain.len() {
                ui.horizontal(|ui| {
                    ui.set_min_height(LINE);
                    plus(ui, &mut new, i + 1 == chain.len() && chain.len() < CHAIN_MAX);
                    model(ui, &mut new, i);
                });
            }
            ui.add_space(around);
        });
    }
    if let Some(models) = new {
        let set = !models.is_empty();
        if change(|r| r.set(role, models)) && role == "orchestrator" {
            // Auto is what uses the roles: new conversations start on it once there is an orchestrator.
            let default = pi_files(|p| config::default_model(&p.settings));
            if set && default.is_none() {
                pi_change(config::set_default_model(&config::settings_path(), Some(roles::AUTO)));
            } else if !set {
                pi_change(keep_default_valid(None));
            }
        }
    }
}

/// Lets Pi choose the model new conversations start with when the one set is no more: Auto without an orchestrator, a
/// model of the account just removed.
fn keep_default_valid(removed: Option<&str>) -> Result<(), String> {
    let Some(default) = pi_files(|p| config::default_model(&p.settings)) else { return Ok(()) };
    let no_auto = default == roles::AUTO && current().chain("orchestrator").is_empty();
    let went_with_it = default.split_once('/').is_some_and(|(provider, _)| Some(provider) == removed);
    if no_auto || went_with_it { config::set_default_model(&config::settings_path(), None) } else { Ok(()) }
}

/// What Pi can go through now, a line each: the providers' own accounts, those Pier adds, the servers. Then what adds one.
fn accounts(ui: &mut egui::Ui) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 0.0;
    let list = current().accounts;
    let bases = bases();
    let (chosen, key_for, adding) = EDIT.with_borrow(|e| (e.chosen, e.key_for.clone(), e.adding.as_ref().map(|a| a.0.clone())));
    let mut missing = Vec::new();
    for base in &bases {
        if stored(base.id).is_some() || in_env(base) {
            let arrived = EDIT.with_borrow_mut(|e| e.chosen.take_if(|c| *c == base.id && key_for.is_none())).is_some();
            if arrived {
                save_name(base, base.id);
                ui.ctx().request_repaint(); // `list` was read before
            }
        } else {
            missing.push(base);
        }
        if chosen == Some(base.id) || !missing.last().is_some_and(|m| m.id == base.id) {
            let name = list.iter().find(|a| a.id == base.id).map_or(base.name, |a| &a.name);
            account(ui, base, base.id, name);
        }
        for a in list.iter().filter(|a| a.base == base.id && a.id != base.id) {
            account(ui, base, &a.id, &a.name);
        }
        if adding.as_deref() == Some(base.id) {
            name_account(ui, base);
        }
    }
    // Signed in elsewhere, to a provider the list does not know (Google AI Ultra…).
    for id in pi_files(|p| config::stored(&p.auth)).into_iter().filter(|id| !id.contains('~') && bases.iter().all(|b| b.id != id)) {
        let base = Base { id: &id, name: config::provider_name(&id), help: "", keyed: None, signs_in: true, listed: false };
        let name = list.iter().find(|a| a.id == id).map_or(base.name, |a| &a.name);
        account(ui, &base, &id, name);
    }
    super::custom_models(ui);
    ui.add_space(style::space::L);
    if CUSTOM.with_borrow(|c| c.form.is_some()) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            super::custom_form(ui);
        });
        return;
    }
    let add = egui::Button::image_and_text(style::image(icons::PLUS, 14.0).tint(style::theme(ui).fg), "Add a provider");
    menu::show(ui, add, |ui| add_menu(ui, &missing));
}

/// An account's line: its name, or the field it is typed in; its credential, or what ends a renaming.
fn account(ui: &mut egui::Ui, base: &Base, id: &str, name: &str) {
    let (naming, new) =
        EDIT.with_borrow(|e| (e.naming.as_ref().filter(|n| n.0 == id).map(|n| n.1.clone()), e.chosen == Some(base.id) && id == base.id));
    let Some(mut label) = naming else {
        line(ui, name, |ui| credential(ui, base, id, name));
        return;
    };
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(super::ROW);
            ui.label(base.name);
            let hint = if id == base.id { "Name (optional)" } else { "Its name" };
            let r = ui.add(egui::TextEdit::singleline(&mut label).hint_text(hint).char_limit(40).desired_width(140.0));
            EDIT.with_borrow_mut(|e| e.naming = Some((id.to_owned(), label.clone())));
            if new {
                r.tip("To tell it from another account: work, personal…");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| credential(ui, base, id, name));
                return;
            }
            if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
                r.request_focus();
            }
            let ready = id == base.id || !label.trim().is_empty();
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cancel = ui.add(style::button(ui, "Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                if ui.add_enabled(ready, egui::Button::new("Save")).clicked() || (enter && ready) {
                    save_name(base, id);
                } else if cancel {
                    EDIT.with_borrow_mut(|e| e.naming = None);
                }
            });
        });
    });
    style::hairline(ui);
}

/// Keeps the name typed for `id`, if it is another one.
fn save_name(base: &Base, id: &str) {
    let Some((_, label)) = EDIT.with_borrow_mut(|e| e.naming.take_if(|n| n.0 == id)) else { return };
    if label.trim() != current().label(id, base.name) {
        change(|r| r.rename(id, base.id, base.name, &label));
    }
}

/// A line of the list: its name, its controls at the right, a hairline under it.
pub(super) fn line(ui: &mut egui::Ui, name: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.push_id(name, |ui| {
        style::sides(ui, super::ROW, |ui| ui.label(name), control);
    });
    style::hairline(ui);
}

/// The menu at the end of `name`'s line.
pub(super) fn more(ui: &mut egui::Ui, name: &str, content: impl FnOnce(&mut egui::Ui)) {
    let button = style::icon_button(ui, icons::ELLIPSIS, &format!("Change {name}"), false);
    menu::under(ui, button, content);
}

/// The providers Pi has no way in to yet, then the servers, under a search.
fn add_menu(ui: &mut egui::Ui, missing: &[&Base<'static>]) {
    use pier::pi::models::PRESETS;
    ui.set_min_width(300.0);
    let mut filter = menu::Filter::show(ui, egui::Id::NULL.with("add_provider_filter"), "Search providers");
    let names = missing.iter().map(|b| b.name).chain(PRESETS.iter().map(|p| p.name)).chain(["Another one, in Pi…"]);
    let matching: Vec<_> = names.enumerate().filter_map(|(n, name)| filter.find(name).map(|found| (n, name, found))).collect();
    let (lit, entered) = filter.rows(ui, matching.len(), None);
    let mut pick = entered.map(|k| matching[k].0);
    style::scrolled(ui, egui::ScrollArea::vertical().max_height(340.0), [false, true], |ui| {
        if matching.is_empty() {
            menu::note(ui, "No provider matches.");
        }
        for (k, (n, name, found)) in matching.iter().enumerate() {
            let server = n.checked_sub(missing.len());
            if server.is_some() && (k == 0 || matching[k - 1].0 < missing.len()) {
                menu::heading(ui, "Servers");
            }
            let detail = match server {
                None => missing[*n].help,
                Some(s) => PRESETS.get(s).map_or("Type /login there and follow it.", |p| p.base_url),
            };
            let r = menu::Item::new(name).chosen(false).lit(k == lit).found(found.clone()).detail(detail).show(ui);
            filter.follow(ui, k, &r);
            if r.clicked() {
                pick = Some(*n);
            }
        }
    });
    let Some(n) = pick else { return };
    ui.close();
    if let Some(base) = missing.get(n) {
        EDIT.with_borrow_mut(|e| {
            e.chosen = Some(base.id);
            e.naming = Some((base.id.to_owned(), String::new()));
            e.key = String::new();
            // One way in only: straight to it.
            e.key_for = (base.keyed.is_some() && !base.signs_in).then(|| base.id.to_owned());
        });
        if base.keyed.is_none() {
            sign_in();
        }
    } else if let Some(preset) = PRESETS.get(n - missing.len()) {
        super::add_custom(preset);
    } else {
        sign_in();
    }
}

/// How Pi gets in with `id`, from its auth.json: "api_key", "oauth"…
fn stored(id: &str) -> Option<String> {
    pi_files(|p| p.auth.get(id).and_then(|v| v.get("type")).and_then(|v| v.as_str()).map(str::to_owned))
}

/// Whether Pi finds the provider's key in the environment.
fn in_env(base: &Base) -> bool {
    base.keyed.is_some_and(|p| std::env::var_os(p.env).is_some_and(|v| !v.is_empty()))
}

fn sign_in() {
    keys_changed(pier::pi::process::open_console().map_err(|e| format!("Cannot start Pi: {e}")));
}

/// The line naming an account being added to `base`.
fn name_account(ui: &mut egui::Ui, base: &Base) {
    let Some((_, mut name)) = EDIT.with_borrow(|e| e.adding.clone()) else { return };
    ui.horizontal(|ui| {
        ui.set_min_height(super::ROW);
        let hint = format!("Another {} account: work, personal…", base.name);
        let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(hint).desired_width(280.0));
        if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ready = !name.trim().is_empty();
        let add = ui.add_enabled(ready, egui::Button::new("Add")).clicked() || (enter && ready);
        let cancel = ui.add(style::button(ui, "Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        if add {
            let mut id = String::new();
            let saved = change(|r| id = r.add_account(base.id, base.name, &name));
            // One way in only: straight to it.
            if saved && base.keyed.is_some() && !base.signs_in {
                EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (Some(id), String::new()));
            }
        }
        EDIT.with_borrow_mut(|e| e.adding = (!add && !cancel).then_some((base.id.to_owned(), name)));
    });
    style::hairline(ui);
}

/// An account's state and what changes it, right to left.
fn credential(ui: &mut egui::Ui, base: &Base, id: &str, name: &str) {
    let added = id != base.id; // one of Pier's, not the provider's own
    let t = style::theme(ui);
    let (typing, removing) = EDIT.with_borrow(|e| (e.key_for.as_deref() == Some(id), e.removing.as_deref() == Some(id)));
    if typing {
        let mut key = EDIT.with_borrow(|e| e.key.clone());
        let cancel = ui.add(style::button(ui, "Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        let save = ui.add_enabled(!key.trim().is_empty(), egui::Button::new("Save")).clicked();
        let r = ui.add(
            egui::TextEdit::singleline(&mut key)
                .password(true)
                .hint_text("Paste the key")
                .desired_width(ui.available_width().clamp(80.0, 220.0) - 8.0),
        );
        if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (save || enter) && !key.trim().is_empty() {
            let saved = config::set_key(&config::auth_path(), id, &key);
            if saved.is_ok() {
                save_name(base, id);
                EDIT.with_borrow_mut(|e| (e.chosen, e.key_for, e.key) = (None, None, String::new()));
            }
            keys_changed(saved); // not saved: the key typed stays, the reason above
        } else if cancel {
            EDIT.with_borrow_mut(|e| (e.chosen, e.naming, e.key_for, e.key) = (None, None, None, String::new()));
        } else {
            EDIT.with_borrow_mut(|e| e.key = key);
        }
        return;
    }
    if removing {
        // Taken: the settings under it would close with it.
        let escape = style::escape(ui.ctx()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if ui.add(style::button(ui, "Cancel")).clicked() || escape {
            EDIT.with_borrow_mut(|e| e.removing = None);
        }
        let what =
            if added { "Removes the account, its key or sign-in, and its models from the roles" } else { "Removes it from Pi's auth.json" };
        if ui.add(style::button(ui, RichText::new("Remove it").color(t.red))).tip(what).clicked() {
            let saved = if added {
                change(|r| r.remove_account(id))
            } else {
                current().account_name(id).is_none() || change(|r| r.rename(id, base.id, base.name, ""))
            };
            if saved {
                let removed = (added || !in_env(base)).then_some(id); // else its key in the environment still answers
                keys_changed(config::remove(&config::auth_path(), id).and_then(|()| keep_default_valid(removed)));
            }
            EDIT.with_borrow_mut(|e| e.removing = None);
        }
        return;
    }
    let stored = stored(id);
    let from_env = !added && stored.is_none() && in_env(base);
    let type_key = || EDIT.with_borrow_mut(|e| (e.key_for, e.key) = (Some(id.to_owned()), String::new()));
    let opens = format!("Opens Pi in a window: type /login there and choose {}", if added { name } else { base.name });
    let connected = stored.is_some() || from_env;
    if connected || added {
        more(ui, name, |ui| {
            let mut item = |label: &str, icon| {
                let clicked = menu::Item::new(label).icon(icon).show(ui).clicked();
                if clicked {
                    ui.close();
                }
                clicked
            };
            if item("Rename…", icons::PENCIL) {
                let label = current().label(id, base.name).to_owned();
                EDIT.with_borrow_mut(|e| e.naming = Some((id.to_owned(), label)));
            }
            if connected && base.keyed.is_some() && stored.as_deref() != Some("oauth") && item("Replace the key…", icons::KEY) {
                type_key();
            }
            if stored.as_deref() == Some("oauth") && item("Sign in again…", icons::USER) {
                sign_in();
            }
            if base.listed && item("Add another account…", icons::PLUS) {
                EDIT.with_borrow_mut(|e| e.adding = Some((base.id.to_owned(), String::new())));
            }
            if (added || stored.is_some()) && menu::Item::new("Remove…").icon(icons::TRASH).danger().show(ui).clicked() {
                EDIT.with_borrow_mut(|e| e.removing = Some(id.to_owned()));
                ui.close();
            }
        });
    }
    if !connected {
        if !added && ui.add(style::button(ui, "Cancel")).clicked() {
            EDIT.with_borrow_mut(|e| (e.chosen, e.naming) = (None, None));
        }
        if base.signs_in && ui.add(style::button(ui, "Sign in…")).tip(&opens).clicked() {
            save_name(base, id);
            sign_in();
        }
        if base.keyed.is_some() && ui.add(style::button(ui, "Add key")).clicked() {
            type_key();
        }
    }
    match stored.as_deref() {
        Some("api_key") => status(ui, "Key saved", t.green),
        Some(_) => status(ui, "Signed in", t.green),
        None if from_env => status(ui, &format!("From {}", base.keyed.map_or("", |p| p.env)), t.dim),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::sync::{Mutex, MutexGuard};

    /// Pi's files and roles.json in a folder of the tests' own, one test at a time: the user's are not read or changed.
    fn files(auth: &str, roles: &str) -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("pier-accounts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: on Windows, variables can be set while other threads read them.
        unsafe {
            std::env::set_var("PI_CODING_AGENT_DIR", &dir);
            std::env::set_var("PIER_ROLES", dir.join("roles.json"));
        }
        let _ = std::fs::remove_file(config::settings_path());
        std::fs::write(config::auth_path(), auth).unwrap();
        std::fs::write(roles::path(), roles).unwrap();
        one
    }

    fn page() -> Harness<'static> {
        Harness::builder().with_size([700.0, 600.0]).build_ui(|ui| {
            if style::fonts_ready(ui) {
                accounts(ui);
            }
        })
    }

    /// Pi has written its files: they are read again.
    fn read_again(h: &mut Harness<'_>) {
        pi_change(Ok(()));
        h.run_steps(4);
    }

    #[test]
    fn the_name_typed_before_a_sign_in_is_kept_once_signed_in() {
        let _files = files("{}", "{}");
        // As choosing it in "Add a provider" leaves it, then "work" typed.
        EDIT.with_borrow_mut(|e| (e.chosen, e.naming) = (Some("openai-codex"), Some(("openai-codex".into(), "work".into()))));
        let mut h = page();
        read_again(&mut h);
        std::fs::write(config::auth_path(), r#"{"openai-codex":{"type":"oauth"}}"#).unwrap();
        read_again(&mut h);
        assert_eq!(roles::load(&roles::path()).unwrap().label("openai-codex", "ChatGPT (Codex)"), "work");
        let _line = h.get_by_label("Signed in");
        assert!(h.query_by_label("Save").is_none());
    }

    #[test]
    fn a_second_account_with_a_key_only_asks_for_it_at_once() {
        let _files = files(r#"{"openai":{"type":"api_key","key":"x"}}"#, "{}");
        EDIT.with_borrow_mut(|e| e.adding = Some(("openai".into(), "work".into())));
        let mut h = page();
        read_again(&mut h);
        h.get_by_label("Add").click();
        read_again(&mut h);
        assert!(roles::load(&roles::path()).unwrap().account_name("openai~work").is_some());
        let _key = h.get_by_role(egui::accesskit::Role::PasswordInput);
    }

    #[test]
    fn removing_an_account_leaves_no_default_model_that_went_with_it() {
        let account = r#"{"accounts":[{"id":"anthropic~work","base":"anthropic","name":"Anthropic (work)"}],
            "roles":{"orchestrator":["anthropic~work/opus"]}}"#;
        for (default, kept) in [(roles::AUTO, false), ("anthropic~work/opus", false), ("google/gemini", true)] {
            let _files = files(r#"{"anthropic~work":{"type":"api_key","key":"x"}}"#, account);
            config::set_default_model(&config::settings_path(), Some(default)).unwrap();
            EDIT.with_borrow_mut(|e| (e.read, e.removing) = (None, Some("anthropic~work".into())));
            let mut h = page();
            read_again(&mut h);
            h.get_by_label("Remove it").click();
            read_again(&mut h);
            assert!(config::read_object(&config::auth_path()).unwrap().is_empty());
            let now = config::default_model(&config::read_object(&config::settings_path()).unwrap());
            assert_eq!(now.is_some(), kept, "{default}");
        }
    }

    #[test]
    fn escape_answers_the_question_before_removing_an_account_and_leaves_the_settings_open() {
        let _files = files(r#"{"openai":{"type":"api_key","key":"x"}}"#, "{}");
        EDIT.with_borrow_mut(|e| (e.read, e.removing) = (None, Some("openai".into())));
        let mut h = Harness::builder().with_size([700.0, 600.0]).build_ui(|ui| {
            if style::fonts_ready(ui) {
                accounts(ui);
                assert!(!style::escape(ui.ctx()), "the settings would close");
            }
        });
        read_again(&mut h);
        let _question = h.get_by_label("Remove it");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(h.query_by_label("Remove it").is_none());
        assert!(!config::read_object(&config::auth_path()).unwrap().is_empty());
    }

    #[test]
    fn a_role_with_two_models_stays_within_a_narrow_page() {
        let _files =
            files("{}", r#"{"roles":{"orchestrator":["anthropic/claude-sonnet-4-5","anthropic~work/a-model-whose-name-is-long"]}}"#);
        EDIT.with_borrow_mut(|e| e.read = None);
        let mut h = Harness::builder().with_size([340.0, 600.0]).build_ui(|ui| {
            if style::fonts_ready(ui) {
                crate::app::settings_page::groups(ui, "models", &rows(), &mut Default::default(), &mut None);
            }
        });
        h.run_steps(6);
        assert!(h.get_all_by_role(egui::accesskit::Role::ComboBox).all(|model| model.rect().left() >= 0.0));
        assert_eq!(h.get_by_label("Reviewer").rect().left(), h.get_by_label("Orchestrator").rect().left());
    }

    #[test]
    fn only_a_saved_change_says_open_conversations_keep_what_they_had() {
        let _files = files("{}", "not json");
        assert!(!change(|_| ()));
        assert!(pi_files(|p| !p.changed && p.error.is_some()));
        std::fs::write(roles::path(), "{}").unwrap();
        assert!(change(|_| ()));
        assert!(pi_files(|p| p.changed && p.error.is_none()));
    }

    #[test]
    fn a_provider_added_in_pi_is_renamed_and_removed_too() {
        let _files = files(r#"{"kimi-coding":{"type":"api_key","key":"x"}}"#, "{}");
        let mut h = page();
        read_again(&mut h);
        let _status = h.get_by_label("Key saved");
        h.get_by_label("Change kimi-coding").click();
        h.run_steps(3);
        assert!(h.query_by_label("Add another account…").is_none(), "Pier cannot copy a provider it does not know");
        h.get_by_label("Rename…").click();
        h.run_steps(3);
        h.event(egui::Event::Text("work".into()));
        h.run_steps(2);
        h.get_by_label("Save").click();
        read_again(&mut h);
        h.get_by_label("Change kimi-coding (work)").click();
        h.run_steps(3);
        h.get_by_label("Remove…").click();
        h.run_steps(3);
        h.get_by_label("Remove it").click();
        read_again(&mut h);
        assert!(config::read_object(&config::auth_path()).unwrap().is_empty());
        assert_eq!(roles::load(&roles::path()).unwrap(), Roles::default());
    }
}
