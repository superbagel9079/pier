//! A model's review of what is not committed, in the Git view, before the button that commits: asked for with a click, its
//! remarks each at their line, and a button that hands them to Pi.

use super::style::{self, Tip};
use super::{catalog, files_view, icons, info};
use eframe::egui::{self, RichText};
use pier::git::Repo;
use pier::review::{self, Review};
use pier::session::transcript::Kind;
use pier::workspace::Tab;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone)]
enum State {
    /// Set to stop it.
    Asked(Arc<AtomicBool>),
    Done(Result<Arc<Review>, String>, Instant),
}

/// By repository: a review goes on while another conversation shows.
static STATE: Mutex<Option<HashMap<PathBuf, State>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut HashMap<PathBuf, State>) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new))
}

/// Its changes are committed: what was said of them is no longer of use.
pub(super) fn forget(root: &Path) {
    if let Some(State::Asked(stop)) = with(|s| s.remove(root)) {
        stop.store(true, Ordering::Relaxed);
    }
}

fn start(ctx: &egui::Context, tab: &Tab, root: &Path, reviewer: bool) {
    let stop = Arc::new(AtomicBool::new(false));
    with(|s| s.insert(root.to_path_buf(), State::Asked(stop.clone())));
    // The Reviewer's models when it has some, else the conversation's.
    let own = tab.t.model().map(|m| m.key()).filter(|_| !reviewer);
    let model = if reviewer { Some("pier/reviewer".to_owned()) } else { own.clone() };
    let thinking = own.and(tab.t.thinking().map(str::to_owned));
    let wish = tab.t.entries().iter().rev().find(|e| e.kind == Kind::User).map(|e| e.text.clone()).unwrap_or_default();
    let (ctx, root) = (ctx.clone(), root.to_path_buf());
    std::thread::spawn(move || {
        let result = review::ask(&root, model.as_deref(), thinking.as_deref(), &wish, &stop);
        if let Err(e) = &result
            && !stop.load(Ordering::Relaxed)
        {
            pier::diag::error(pier::diag::Source::Pier, format!("Review of the changes: {e}"));
        }
        with(|s| {
            // Stopped, committed or asked again meanwhile: not this one's to say.
            if matches!(s.get(&root), Some(State::Asked(now)) if Arc::ptr_eq(now, &stop)) {
                s.insert(root, State::Done(result.map(Arc::new), Instant::now()));
            }
        });
        ctx.request_repaint();
    });
}

fn fix_id() -> egui::Id {
    egui::Id::NULL.with("review: ask Pi to fix")
}

/// The conversation whose message box gets the remarks, and the words, taken once.
pub(super) fn take_fix(ctx: &egui::Context) -> Option<(u64, String)> {
    ctx.data_mut(|d| d.remove_temp(fix_id()))
}

/// `busy`: Pi may be in the middle of an edit.
pub(super) fn part(ui: &mut egui::Ui, tab: &Tab, repo: &Repo, busy: bool) {
    let t = style::theme(ui);
    let root = repo.root.as_path();
    let own = super::from_disk(ui.ctx(), "reviewer's model", 2.0, || {
        pier::roles::load(&pier::roles::path()).ok().and_then(|r| r.chain("reviewer").first().cloned())
    });
    let reviewer = own.flatten();
    let state = with(|s| s.get(root).cloned());
    let small = |words: String| egui::Label::new(RichText::new(words).small().color(t.dim)).truncate();
    let quiet = |ui: &mut egui::Ui, name: &str| {
        let b = egui::Button::new(RichText::new(name).color(t.dim)).frame_when_inactive(false);
        ui.add(b.min_size(egui::vec2(0.0, style::CONTROL_H)))
    };
    // One button to ask, whatever was said before.
    let ask = |ui: &mut egui::Ui, name: &str| {
        let model = reviewer.clone().or_else(|| tab.t.model().map(|m| m.key()));
        let who = model.map_or_else(|| "A model".to_owned(), |m| catalog::label(&m));
        let tip = format!("{who} reads the changes and says what looks wrong.\nOne request, paid as any other. It changes nothing.");
        let b = style::button(ui, name).min_size(egui::vec2(0.0, style::CONTROL_H));
        if ui.add_enabled(!busy, b).tip(if busy { "Wait until Pi is done" } else { &tip }).clicked() {
            start(ui.ctx(), tab, root, reviewer.is_some());
        }
    };
    ui.add_space(8.0);
    match state {
        None => {
            info::head(ui, |ui| ui.add(small("A model reads the changes".into())), |ui| ask(ui, "Find mistakes"));
        }
        Some(State::Asked(stop)) => {
            info::head(
                ui,
                |ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    style::spinner(ui, rect, 12.0, t.dim);
                    ui.add(small("Reading the changes…".into()));
                },
                |ui| {
                    if quiet(ui, "Stop").clicked() {
                        stop.store(true, Ordering::Relaxed);
                        with(|s| s.remove(root));
                    }
                },
            );
        }
        Some(State::Done(Err(why), _)) => {
            info::head(ui, |ui| ui.add(small("Not reviewed".into())), |ui| ask(ui, "Try again"));
            ui.add(egui::Label::new(RichText::new(why).small().color(t.red)).wrap());
        }
        Some(State::Done(Ok(r), at)) => {
            let title = if r.remarks.is_empty() { "Nothing wrong found".to_owned() } else { pier::text::count(r.remarks.len(), "remark") };
            info::head(
                ui,
                |ui| ui.label(title),
                |ui| {
                    ask(ui, "Again");
                    if style::icon_button(ui, icons::X, "Close the review", false).clicked() {
                        forget(root);
                    }
                },
            );
            remarks(ui, tab, root, &r);
            let mut about: Vec<String> = Vec::new();
            if !r.model.is_empty() {
                about.push(catalog::label(&r.model));
                about.extend((r.cost > 0.0).then(|| super::spending_page::dollars(r.cost)));
                about.push(super::ago(at.elapsed().as_secs()));
            }
            if !r.unread.is_empty() {
                let more = if r.unread.len() > 3 { format!(" and {} more", r.unread.len() - 3) } else { String::new() };
                about.push(format!("not read: {}{more}", r.unread[..r.unread.len().min(3)].join(", ")));
            }
            ui.add_space(8.0);
            let label = egui::Label::new(RichText::new(about.join(" · ")).small().weak()).wrap();
            ui.add(label).tip(r.unread.join("\n"));
        }
    }
}

fn remarks(ui: &mut egui::Ui, tab: &Tab, root: &Path, r: &Review) {
    let t = style::theme(ui);
    for remark in &r.remarks {
        ui.add_space(8.0);
        if let Some((path, line)) = &remark.at {
            let words = line.map_or_else(|| path.clone(), |n| format!("{path}:{n}"));
            let words = style::middle(ui, &words, &egui::TextStyle::Small.resolve(ui.style()), ui.available_width() - 1.0);
            let link = egui::Label::new(RichText::new(words).small().color(t.link)).truncate().sense(egui::Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Open {path} there")).clicked() {
                files_view::request_line(ui.ctx(), root.join(path), *line);
            }
            ui.add_space(2.0);
        }
        // As Pi's answers are drawn: the code in it reads as code.
        let id = egui::Id::NULL.with(("review: remark", &remark.text));
        let mut doc: super::markdown::Doc = ui.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
        super::markdown::show(ui, &mut doc, &remark.text);
        ui.data_mut(|d| d.insert_temp(id, doc));
    }
    if r.remarks.is_empty() {
        return;
    }
    ui.add_space(10.0);
    let tip = "Writes them in the message box: you read them, take out those you do not want, then send";
    if ui.add(style::primary(ui, "Ask Pi to fix")).tip(tip).clicked() {
        ui.data_mut(|d| {
            d.insert_temp(fix_id(), (tab.id, review::to_fix(&r.remarks)));
            d.insert_temp(info::go_id(), tab.id);
        });
    }
}

/// As if the review of `root` had ended so (tests and previews).
#[cfg(test)]
pub(super) fn ended(root: &Path, result: Result<Review, String>) {
    with(|s| s.insert(root.to_path_buf(), State::Done(result.map(Arc::new), Instant::now())));
}
