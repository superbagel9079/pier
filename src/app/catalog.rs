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
    /// auth.json's and models.json's modification times when the list was asked for.
    auth: Option<(Option<SystemTime>, Option<SystemTime>)>,
}

static STATE: Mutex<State> = Mutex::new(State { list: None, loading: false, checked: None, auth: None });

/// The list, `None` while the first one loads. Asked again (on a thread) when auth.json has changed.
pub fn models(ctx: &egui::Context) -> Option<Arc<Vec<Listed>>> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.loading && s.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
        s.checked = Some(Instant::now());
        let modified = |p: std::path::PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let auth = Some((modified(config::auth_path()), modified(pier::pi::models::models_path())));
        if s.list.is_none() || auth != s.auth {
            s.auth = auth;
            s.loading = true;
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let list = pier::pi::process::list_models().map(|t| config::parse_list(&t)).unwrap_or_default();
                let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
                s.list = Some(Arc::new(list));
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
    use super::{icons, menu, style};
    let list = models(ui.ctx());
    let label = chosen.map_or_else(|| unset.to_owned(), |c| c.split_once('/').map_or(c, |(_, id)| id).to_owned());
    let (_, picked) = menu::show(ui, egui::Button::new(style::picked(label, ui)), |ui| {
        ui.set_min_width(340.0);
        let mut pick = None;
        if menu::Item::new(unset).chosen(chosen.is_none()).show(ui).clicked() {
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
                            menu::heading(ui, config::provider_name(provider));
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
