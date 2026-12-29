//! Two models on the same request, side by side: over each conversation, what it took, and the button that keeps it and
//! lets the other go. Each works in its own copy of the project, or both only read (Plan).

use super::files_view::FilePage;
use super::style::{self, Tip};
use super::{PierApp, catalog, git_view, info, motion, panes, transcript_view};
use eframe::egui::{self, RichText};
use pier::git::ProjectCopy;
use pier::session::transcript::Kind;
use pier::workspace::{Tab, Workspace};
use std::path::PathBuf;

/// Two conversations compared, by their ids, until one is kept or closed.
// shortcut: forgotten when Pier closes, the conversations and their copies stay; save it if comparisons last for days.
pub struct Pair {
    pub ids: [u64; 2],
    /// Each has a copy of the project; else both are in the same folder, and only read.
    pub copies: bool,
}

/// A kept conversation's work on its way into the project: once there, the other's copy goes.
pub struct Keeping {
    id: u64,
    folder: PathBuf,
    into: String,
    other: ProjectCopy,
}

pub(super) enum Pick {
    /// Both in sight again.
    Show([u64; 2]),
    /// The other is only closed: it stays in the list.
    Close(u64),
    /// The other is closed and its copy deleted; the copy kept, and the branch it goes into first, if asked.
    Keep { id: u64, other: Box<ProjectCopy>, merge: Option<(Box<ProjectCopy>, String)> },
}

/// How a conversation's model is named here.
fn model_of(tab: &Tab) -> String {
    tab.t.model().map_or_else(|| "This model".to_owned(), |m| catalog::label(&m.key()))
}

/// The line over the conversation `id`, when it is compared with another. `in_pane`: whether one has a pane.
pub(super) fn bar(
    ui: &mut egui::Ui,
    pairs: &[Pair],
    ws: &Workspace,
    files: &[FilePage],
    id: u64,
    in_pane: impl Fn(u64) -> bool,
) -> Option<Pick> {
    let pair = pairs.iter().find(|p| p.ids.contains(&id))?;
    let tab = |id: u64| ws.tabs.iter().find(|t| t.id == id);
    let me = tab(id)?;
    let other = tab(if pair.ids[0] == id { pair.ids[1] } else { pair.ids[0] })?;
    let t = style::theme(ui);
    let asked_id = egui::Id::NULL.with(("keep this one", id));
    let mut asked = ui.data(|d| d.get_temp::<bool>(asked_id)).unwrap_or(false);
    let job = git_view::job(&me.folder);
    let answered = me.t.entries().iter().any(|e| e.kind == Kind::Assistant);
    let wait = if job.is_some() {
        Some("Wait until git is done")
    } else if me.busy() || !answered {
        Some("Wait until Pi is done")
    } else if other.busy() {
        Some("The other still works: wait for it, or stop it")
    } else if pair.copies {
        git_view::unfinished(ws, files, &other.folder)
    } else {
        (other.has_additions() || !other.unsent().trim().is_empty()).then_some("The other has a message written and not sent")
    };
    let mut pick = None;
    egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 6)).show(ui, |ui| {
        info::head(
            ui,
            |ui| {
                let mut words = vec![model_of(me)];
                words.extend(me.t.stats().filter(|s| s.cost > 0.0).map(|s| super::spending_page::dollars(s.cost)));
                let took = me.t.worked().as_secs();
                words.extend((took > 0).then(|| transcript_view::seconds(took)));
                // Cut between two of them, never inside one.
                let words: Vec<String> = words.iter().map(|w| w.replace(' ', "\u{a0}")).collect();
                ui.add(egui::Label::new(info::small(ui, &words.join("\u{a0}· "), t.dim)).wrap());
            },
            |ui| {
                let keep = style::button(ui, RichText::new("Keep this one").small());
                let tip = if pair.copies { "Says what is lost, and asks" } else { "Closes the other, which stays in the list" };
                if ui.add_enabled(wait.is_none(), keep).tip(wait.unwrap_or(tip)).clicked() {
                    if pair.copies {
                        asked = !asked;
                    } else {
                        pick = Some(Pick::Close(other.id));
                    }
                }
                if !pair.ids.iter().all(|&id| in_pane(id)) {
                    let b = egui::Button::new(RichText::new("Show both").small().color(t.dim)).frame_when_inactive(false);
                    if ui.add(b).tip(format!("Beside {}", model_of(other))).clicked() {
                        pick = Some(Pick::Show(pair.ids));
                    }
                }
            },
        );
        motion::section(ui, asked_id, asked, true, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            let (mine, its) = (git_view::copy_of(ui.ctx(), &me.folder), git_view::copy_of(ui.ctx(), &other.folder));
            let words = match (&mine, &its) {
                (Some(Err(e)), _) | (_, Some(Err(e))) => format!("{e}. Close the conversation you do not want: its copy stays."),
                (Some(Ok(_)), Some(Ok(c))) => {
                    format!("The conversation of {} closes, and its copy is deleted. {}", model_of(other), git_view::lost(&c.only_here))
                }
                _ => "Looking at what each one changed…".to_owned(),
            };
            ui.add(egui::Label::new(RichText::new(words).small().weak()).wrap());
            if let Some(e) = git_view::failed(&me.folder) {
                ui.add(egui::Label::new(RichText::new(e).small().color(t.red)).wrap());
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
                let ready = wait.is_none();
                if let (Some(Ok(mine)), Some(Ok(its))) = (mine, its) {
                    if let Some(into) = mine.into.clone().filter(|_| mine.ahead) {
                        let under_pi =
                            ws.tabs.iter().any(|t| t.busy() && t.folder.ancestors().any(|d| pier::recent::same(d, &mine.tree.repo)));
                        let b = style::primary(ui, &format!("Merge into {}", pier::text::shorten(&into, 18)));
                        let tip =
                            if under_pi { "Pi works in the project: wait until it is done" } else { "Its changes go into the project" };
                        if ui.add_enabled(ready && !under_pi, b).tip(tip).clicked() {
                            pick = Some(Pick::Keep { id, other: Box::new(its.clone()), merge: Some((Box::new(mine), into)) });
                        }
                    }
                    let b = style::button(ui, "Keep in its copy");
                    if ui.add_enabled(ready, b).tip("Go on here; merge later, in the Git tab").clicked() {
                        pick = Some(Pick::Keep { id, other: Box::new(its), merge: None });
                        asked = false;
                    }
                }
                asked &= !ui.add(style::button(ui, "Cancel")).clicked();
            });
        });
    });
    ui.data_mut(|d| d.insert_temp(asked_id, asked));
    let line = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), line, egui::Stroke::new(1.0, t.line));
    ui.add_space(1.0);
    pick
}

impl PierApp {
    pub(super) fn compared(&mut self, ctx: &egui::Context, pick: Pick) {
        let at = |ws: &Workspace, id: u64| ws.tabs.iter().position(|t| t.id == id);
        match pick {
            Pick::Show(ids) => self.panes = Some(panes::Preset::Columns.build(&ids)),
            Pick::Close(other) => {
                if let Some(i) = at(&self.ws, other) {
                    self.ws.close(i);
                }
            }
            Pick::Keep { other, merge: None, .. } => git_view::discard(&mut self.ws, ctx, *other),
            Pick::Keep { id, other, merge: Some((mine, into)) } => {
                let Some(i) = at(&self.ws, id) else { return };
                let (folder, message) = (self.ws.tabs[i].folder.clone(), self.ws.tabs[i].title());
                git_view::merge(ctx, &folder, &mine, message);
                self.keeping = Some(Keeping { id, folder, into, other: *other });
            }
        }
    }

    /// Forgets the pairs with a conversation closed, and ends what "Merge into" started. A merge that failed leaves
    /// both as they were, its reason over the conversation.
    pub(super) fn compare_goes_on(&mut self, ctx: &egui::Context) {
        let open: Vec<u64> = self.ws.tabs.iter().map(|t| t.id).collect();
        self.compared.retain(|p| p.ids.iter().all(|id| open.contains(id)));
        let Some(k) = self.keeping.take_if(|k| git_view::job(&k.folder).is_none()) else { return };
        if git_view::failed(&k.folder).is_some() {
            return;
        }
        if let Some(tab) = self.ws.tabs.iter_mut().find(|t| t.id == k.id) {
            tab.t.notice(format!("Merged into {}. The other conversation is closed.", k.into));
        }
        git_view::discard(&mut self.ws, ctx, k.other);
    }
}
