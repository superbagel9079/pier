//! The models Pi may use, for the pickers that have no conversation to ask (New conversation, Settings › Models):
//! `pi --list-models`, run on a thread, again when Pi's keys or its models.json change.

use super::style::Tip;
use eframe::egui;
use pier::pi::config::{self, Listed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
struct State {
    list: Option<Arc<Vec<Listed>>>,
    loading: bool,
    /// Pi did not answer the last time it was asked.
    silent: bool,
    checked: Option<Instant>,
    /// auth.json's, models.json's and roles.json's modification times when the list was asked for.
    auth: Option<[Option<SystemTime>; 3]>,
    /// Pier's accounts: provider id, name.
    accounts: Vec<(String, String)>,
}

static STATE: Mutex<State> =
    Mutex::new(State { list: None, loading: false, silent: false, checked: None, auth: None, accounts: Vec::new() });

/// A provider's name for a heading: an account's own name, Pier for Auto, else Pier's name for it or its id.
pub fn provider_name(id: &str) -> String {
    if id == "pier" {
        return "Pier".into();
    }
    let s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.accounts.iter().find(|(a, _)| a == id).map_or_else(|| config::provider_name(id).to_owned(), |(_, name)| name.clone())
}

/// Whether the user named this provider's account.
fn named(id: &str) -> bool {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).accounts.iter().any(|(a, _)| a == id)
}

/// How a picker's button names a model: its id, with the account it goes through when that is one of Pier's.
pub fn model_label(key: &str) -> String {
    match key.split_once('/') {
        Some(("pier", "auto")) => "Auto".into(),
        Some(("pier", role)) => format!("Pier's {role}"),
        Some((provider, id)) if provider.contains('~') || named(provider) => format!("{id} · {}", provider_name(provider)),
        Some((_, id)) => id.to_owned(),
        None => key.to_owned(),
    }
}

/// `model_label` without the account when only that one has the model: said six times down a page, it is noise.
fn short_label(key: &str, list: Option<&[Listed]>) -> String {
    let (provider, id) = key.split_once('/').unwrap_or_default();
    let mut has_it = list.unwrap_or_default().iter().filter(|m| m.id == id).map(|m| m.provider.as_str());
    if has_it.next() == Some(provider) && has_it.next().is_none() && provider != "pier" { id.to_owned() } else { model_label(key) }
}

/// How a conversation names its model: with the account it goes through where another has that model too.
pub fn label(key: &str) -> String {
    let list = STATE.lock().unwrap_or_else(|e| e.into_inner()).list.clone();
    short_label(key, list.as_deref().map(Vec::as_slice))
}

/// The list, `None` while the first one loads. Asked again (on a thread) when auth.json has changed.
pub fn models(ctx: &egui::Context) -> Option<Arc<Vec<Listed>>> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    // A test gives its own list (`show`): the real Pi's answer, a second later, would take its place.
    if !cfg!(test) && !s.loading && s.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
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
                s.silent = !answered;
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
    let list = models(ui.ctx());
    let label = chosen.map_or_else(|| unset.to_owned(), |key| short_label(key, list.as_deref().map(Vec::as_slice)));
    let mut button = super::style::value_button(ui, &label, None::<fn(&egui::Ui, egui::Rect)>);
    if let Some(full) = chosen.map(model_label).filter(|full| *full != label) {
        button = button.tip(full);
    }
    menu_of_models(ui, button, chosen, Some((unset, "")), id, |_| {}, |_| {})
}

/// The menu of `picker` under `button`, `first` over the models and the thinking levels under them: the model and the
/// level picked.
#[allow(clippy::type_complexity)]
pub fn model_and_thinking(
    ui: &mut egui::Ui,
    button: egui::Response,
    chosen: Option<&str>,
    thinking: Option<&str>,
    id: egui::Id,
    first: impl FnOnce(&mut egui::Ui),
) -> (Option<Option<String>>, Option<Option<String>>) {
    let mut level = None;
    let model = menu_of_models(ui, button, chosen, Some(("Default model", "The one set in Settings, Models")), id, first, |ui| {
        super::menu::separator(ui);
        let names: Vec<String> = std::iter::once("Default".to_owned()).chain(config::THINKING.map(level_name)).collect();
        let on = thinking.map_or(Some(0), |l| config::THINKING.iter().position(|k| *k == l).map(|n| n + 1));
        level = super::menu::choices(ui, "Thinking", &names, on).map(|n| (n > 0).then(|| config::THINKING[n - 1].to_owned()));
    });
    (model, level)
}

/// What a model can do, as the menu's foot says it.
pub fn abilities(thinks: bool, images: bool) -> &'static str {
    match (thinks, images) {
        (true, true) => "Thinks before it answers, reads images",
        (true, false) => "Thinks before it answers",
        (false, true) => "Reads images",
        (false, false) => "Text only",
    }
}

/// A thinking level as a word: Pi's own, with a capital.
pub fn level_name(level: &str) -> String {
    if level == "xhigh" {
        return "Extra high".into();
    }
    let mut letters = level.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

/// A quiet + whose menu adds a model: the one picked.
pub fn add_picker(ui: &mut egui::Ui, id: egui::Id) -> Option<String> {
    let hint = "Add a backup model, used when the one before cannot answer";
    let button = super::style::icon_button(ui, super::icons::PLUS, hint, false);
    menu_of_models(ui, button, None, None, id, |_| {}, |_| {}).flatten()
}

/// Whether Pi failed to answer the last time it was asked for its models.
fn silent() -> bool {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).silent
}

fn menu_of_models(
    ui: &mut egui::Ui,
    button: egui::Response,
    chosen: Option<&str>,
    // No model of its own: its words, and what they mean, said at the foot (or nothing).
    unset: Option<(&str, &'static str)>,
    id: egui::Id,
    first: impl FnOnce(&mut egui::Ui),
    after: impl FnOnce(&mut egui::Ui),
) -> Option<Option<String>> {
    use super::{icons, menu, style};
    let list = models(ui.ctx());
    let unset_row = |(text, detail): (_, &'static str)| {
        let item = menu::Item::new(text).chosen(chosen.is_none());
        if detail.is_empty() { item } else { item.detail(detail) }
    };
    let (_, picked) = menu::under(ui, button, |ui| {
        ui.set_min_width(340.0);
        first(ui);
        let mut pick = None;
        // With a list, it is the first of the rows the arrows go through.
        if let Some(unset) = unset
            && list.as_ref().is_none_or(|l| l.is_empty())
            && unset_row(unset).show(ui).clicked()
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
            Some([]) if silent() => {
                menu::separator(ui);
                menu::note(ui, "Pi did not send its models. Pier tries again. See Settings, Health.");
            }
            Some([]) => {
                menu::separator(ui);
                menu::note(ui, "No model yet. Add a key or sign in first.");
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
                let unset = unset.filter(|_| filter.text.trim().is_empty());
                let before = usize::from(unset.is_some());
                let current = matching.iter().position(|(m, _)| chosen == Some(m.key().as_str())).map(|n| n + before);
                let (lit, entered) = filter.rows(ui, before + matching.len(), current);
                if let Some(n) = entered {
                    pick = Some(n.checked_sub(before).map(|n| matching[n].0.key()));
                }
                if let Some(unset) = unset {
                    let r = unset_row(unset).lit(lit == 0).show(ui);
                    filter.follow(ui, 0, &r);
                    if r.clicked() {
                        pick = Some(None);
                    }
                }
                // Fewer in sight under something else: the menu stays within the window.
                let most = if ui.min_rect().height() > 120.0 { 230.0 } else { 340.0 };
                super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(most), [false, true], |ui| {
                    if matching.is_empty() {
                        menu::note(ui, "No model matches.");
                    }
                    let mut provider = "";
                    for (n, (m, found)) in matching.iter().enumerate() {
                        if m.provider != provider {
                            if n + before > 0 {
                                ui.add_space(4.0);
                            }
                            provider = &m.provider;
                            menu::heading(ui, &provider_name(provider));
                        }
                        let key = m.key();
                        let item = menu::Item::new(&m.id).chosen(chosen == Some(key.as_str())).lit(n + before == lit).found(found.clone());
                        let r = item.note(&m.context).detail(abilities(m.thinks, m.images)).show(ui);
                        filter.follow(ui, n + before, &r);
                        if r.clicked() {
                            pick = Some(Some(key));
                        }
                    }
                });
            }
        }
        after(ui);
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
    let label = chosen.map_or_else(|| unset.to_owned(), level_name);
    let (_, picked) = {
        let button = style::value_button(ui, &label, None::<fn(&egui::Ui, egui::Rect)>);
        menu::under(ui, button, |ui| {
            let mut pick = None;
            if menu::Item::new(unset).chosen(chosen.is_none()).show(ui).clicked() {
                pick = Some(None);
            }
            menu::separator(ui);
            for level in config::THINKING {
                if menu::Item::new(&level_name(level)).chosen(chosen == Some(level)).show(ui).clicked() {
                    pick = Some(Some(level.to_owned()));
                }
            }
            menu::note(ui, "Pi lowers it to what the model accepts.");
            if pick.is_some() {
                ui.close();
            }
            pick
        })
    };
    picked.flatten()
}

/// A fixed list, for previews.
#[cfg(test)]
pub fn show(list: Vec<Listed>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.list = Some(Arc::new(list));
    s.checked = Some(Instant::now() + Duration::from_secs(3600));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_named_only_where_two_have_the_model() {
        let listed = |provider: &str, id: &str| Listed {
            provider: provider.into(),
            id: id.into(),
            context: String::new(),
            thinks: false,
            images: false,
        };
        let list = [listed("anthropic~work", "opus"), listed("anthropic", "haiku"), listed("anthropic~work", "haiku")];
        assert_eq!(short_label("anthropic~work/opus", Some(&list)), "opus");
        assert_eq!(short_label("anthropic~work/haiku", Some(&list)), model_label("anthropic~work/haiku"));
        assert_eq!(short_label("anthropic~old/opus", Some(&list)), model_label("anthropic~old/opus"), "not one of Pi's now");
        assert_eq!(short_label("anthropic~work/opus", None), model_label("anthropic~work/opus"), "not known yet");
        assert_eq!(short_label("pier/auto", Some(&[listed("pier", "auto")])), "Auto");
    }
}
