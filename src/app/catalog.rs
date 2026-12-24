//! The models Pi may use, for the pickers that have no conversation to ask (New conversation, Settings › Models):
//! `pi --list-models`, run on a thread, again when Pi's keys or its models.json change.

use eframe::egui;
use pier::pi::config::{self, Listed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
struct State {
    list: Option<Arc<Vec<Listed>>>,
    loading: bool,
    checked: Option<Instant>,
    /// auth.json's, models.json's and roles.json's modification times when the list was asked for.
    auth: Option<[Option<SystemTime>; 3]>,
    /// Pier's accounts: provider id, name.
    accounts: Vec<(String, String)>,
}

static STATE: Mutex<State> = Mutex::new(State { list: None, loading: false, checked: None, auth: None, accounts: Vec::new() });

/// A provider's name for a heading: an account's own name, Pier for Auto, else Pier's name for it or its id.
pub fn provider_name(id: &str) -> String {
    if id == "pier" {
        return "Pier".into();
    }
    let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.accounts.iter().find(|(a, _)| a == id).map_or_else(|| config::provider_name(id).to_owned(), |(_, name)| name.clone())
}

/// How a picker's button names a model: its id, with the account it goes through when that is one of Pier's.
pub fn model_label(key: &str) -> String {
    match key.split_once('/') {
        Some(("pier", "auto")) => "Auto".into(),
        Some(("pier", role)) => format!("Pier's {role}"),
        Some((provider, id)) if provider.contains('~') => format!("{id} · {}", provider_name(provider)),
        Some((_, id)) => id.to_owned(),
        None => key.to_owned(),
    }
}

/// The list, `None` while the first one loads. Asked again (on a thread) when auth.json has changed.
pub fn models(ctx: &egui::Context) -> Option<Arc<Vec<Listed>>> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.loading && s.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
        s.checked = Some(Instant::now());
        let modified = |p: std::path::PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let auth = Some([modified(config::auth_path()), modified(pier::pi::models::models_path()), modified(pier::roles::path())]);
        if s.list.is_none() || auth != s.auth {
            s.auth = auth;
            let roles = pier::roles::load(&pier::roles::path()).unwrap_or_default();
            s.accounts = roles.accounts.into_iter().map(|a| (a.id, a.name)).collect();
            s.loading = true;
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let said = pier::pi::process::list_models();
                let answered = said.is_ok();
                let mut list = said.map(|t| config::parse_list(&t)).unwrap_or_default();
                // Pier's agents' own models (pier/worker…) are theirs to use, not a choice for a conversation.
                list.retain(|m| m.provider != "pier" || m.id == "auto");
                let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
                // Pi could not answer (being updated, missing): what was known stays, and it is asked again in a while.
                if !answered {
                    s.list.get_or_insert_default();
                    s.checked = Some(Instant::now() + Duration::from_secs(30));
                    s.auth = None;
                } else {
                    s.list = Some(Arc::new(list));
                }
                s.loading = false;
                ctx.request_repaint();
            });
        }
    }
    s.list.clone()
}

/// A button with the chosen model (or `unset`), its menu: `unset` first, then the models under their providers, a
/// search. `Some(choice)` when one was picked (`None` inside: `unset`).
pub fn picker(ui: &mut egui::Ui, chosen: Option<&str>, unset: &str, id: egui::Id) -> Option<Option<String>> {
    models(ui.ctx()); // the accounts' names, for the label
    let label = chosen.map_or_else(|| unset.to_owned(), model_label);
    let button = ui.add(egui::Button::new(super::style::picked(label, ui)));
    menu_of_models(ui, button, chosen, Some(unset), id)
}

/// A small `label` button whose menu adds a model: the one picked.
pub fn add_picker(ui: &mut egui::Ui, label: &str, id: egui::Id) -> Option<String> {
    use super::style::Tip;
    let button = ui
        .add(egui::Button::new(label).min_size(egui::vec2(24.0, 0.0)))
        .tip("Another model, to carry on with when the ones before run out: a limit, no credit, a key refused");
    menu_of_models(ui, button, None, None, id).flatten()
}

fn menu_of_models(
    ui: &mut egui::Ui,
    button: egui::Response,
    chosen: Option<&str>,
    unset: Option<&str>,
    id: egui::Id,
) -> Option<Option<String>> {
    use super::{icons, menu, style};
    let list = models(ui.ctx());
    let (_, picked) = menu::under(ui, button, |ui| {
        ui.set_min_width(340.0);
        let mut pick = None;
        if let Some(unset) = unset
            && menu::Item::new(unset).chosen(chosen.is_none()).show(ui).clicked()
        {
            pick = Some(None);
        }
        match list.as_deref().map(Vec::as_slice) {
            None => {
                menu::separator(ui);
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    style::spinning(ui, 12.0, style::theme(ui).dim);
                    menu::note(ui, "Asking Pi for its models…");
                });
            }
            Some([]) => {
                menu::separator(ui);
                menu::note(ui, "No model yet: Pi lists those of the providers it has a key or a sign-in for.");
                if menu::Item::new("Set up a provider…").icon(icons::SETTINGS).chosen(false).show(ui).clicked() {
                    super::settings_page::open_at(ui.ctx(), "models");
                    ui.close();
                }
            }
            Some(list) => {
                let mut filter = menu::Filter::show(ui, id.with("filter"), "Search models");
                let matching: Vec<_> = list
                    .iter()
                    .filter_map(|m| filter.find(&m.id).or_else(|| filter.find(&m.key()).map(|_| None)).map(|f| (m, f)))
                    .take(300)
                    .collect();
                let (lit, entered) = filter.rows(ui, matching.len());
                if let Some(n) = entered {
                    pick = Some(Some(matching[n].0.key()));
                }
                super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(340.0), [false, true], |ui| {
                    if matching.is_empty() {
                        menu::note(ui, "No model matches.");
                    }
                    let mut provider = "";
                    for (n, (m, found)) in matching.iter().enumerate() {
                        if m.provider != provider {
                            if !provider.is_empty() {
                                ui.add_space(4.0);
                            }
                            provider = &m.provider;
                            menu::heading(ui, &provider_name(provider));
                        }
                        let key = m.key();
                        let mut what = vec![m.context.as_str()];
                        if m.thinks {
                            what.push("thinks");
                        }
                        if m.images {
                            what.push("images");
                        }
                        let note = what.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ");
                        let item =
                            menu::Item::new(&m.id).chosen(chosen == Some(key.as_str())).lit(n == lit).found(found.clone()).note(&note);
                        if item.show(ui).clicked() {
                            pick = Some(Some(key));
                        }
                    }
                });
                menu::Filter::footer(ui);
            }
        }
        if pick.is_some() {
            ui.close();
        }
        pick
    });
    picked.flatten()
}

/// A button with the thinking level (or `unset`) and its menu, as `picker`.
pub fn thinking_picker(ui: &mut egui::Ui, chosen: Option<&str>, unset: &str) -> Option<Option<String>> {
    use super::{menu, style};
    let label = chosen.map_or_else(|| unset.to_owned(), |c| format!("thinking: {c}"));
    let (_, picked) = menu::show(ui, egui::Button::new(style::picked(label, ui)), |ui| {
        let mut pick = None;
        if menu::Item::new(unset).chosen(chosen.is_none()).show(ui).clicked() {
            pick = Some(None);
        }
        menu::separator(ui);
        for level in config::THINKING {
            if menu::Item::new(level).chosen(chosen == Some(level)).show(ui).clicked() {
                pick = Some(Some(level.to_owned()));
            }
        }
        menu::note(ui, "Pi lowers it to what the model accepts.");
        if pick.is_some() {
            ui.close();
        }
        pick
    });
    picked.flatten()
}

/// A fixed list, for previews.
#[cfg(test)]
pub fn show(list: Vec<Listed>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.list = Some(Arc::new(list));
    s.checked = Some(Instant::now() + Duration::from_secs(3600));
}
