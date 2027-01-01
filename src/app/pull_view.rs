//! The branch's pull request, in the Git view: the one it has, or a button to open one, with its title and text to read
//! first. Nothing goes out before that second click.

use super::style::{self, Tip};
use super::{git_view, icons, info};
use eframe::egui::{self, RichText};
use pier::forge::Forge;
use pier::git::{self, Repo};
use pier::pull::{self, Pull};
use std::path::Path;
use std::time::Instant;

/// `free`: no git action is going.
pub(super) fn part(ui: &mut egui::Ui, folder: &Path, repo: &Repo, free: bool) {
    let (Some(web), Some(branch)) = (&repo.remote, &repo.branch) else { return };
    let Some(forge) = git::forge(web).and_then(Forge::from_name) else { return };
    let Some(host) = web.split_once("://").and_then(|(_, rest)| rest.split('/').next()) else { return };
    let Some(account) = super::accounts_page::account_for(ui.ctx(), forge, host) else { return };
    // GitHub's own tool opens it from here; else its page does.
    let here = forge == Forge::GitHub && account.is_some();
    let t = style::theme(ui);
    let key = (repo.root.clone(), branch.clone());
    let made = egui::Id::NULL.with(("pull request: made", &key));

    let (root, name) = key.clone();
    let offer = super::from_disk(ui.ctx(), ("pull request: offer", &key), 4.0, move || pull::offer(&root, &name)).flatten();
    // On the main branch, or with nothing of its own: GitHub is not asked.
    let Some(offer) = offer else { return };
    if here {
        let (root, name, on) = (repo.root.clone(), branch.clone(), web.clone());
        let read = super::from_disk(ui.ctx(), ("pull request", &key), 60.0, move || pull::existing(&root, &on, &name));
        // Just opened here: known before GitHub is asked again.
        let made: Option<(Pull, Instant)> = ui.data(|d| d.get_temp(made));
        let made = made.filter(|(_, at)| at.elapsed().as_secs() < 90).map(|(p, _)| Some(p));
        let Some(read) = read.clone().filter(Option::is_some).or(made).or(read) else { return };
        if let Some(p) = read {
            return line(ui, &p);
        }
    }
    let what = if forge == Forge::GitLab { "Merge request" } else { "Pull request" };
    let id = egui::Id::NULL.with(("pull request: written", &key));
    let written: Option<(String, String)> = ui.data(|d| d.get_temp(id));
    let small = |words: String| egui::Label::new(RichText::new(words).small().color(t.dim)).truncate();
    let Some((mut title, mut text)) = written else {
        info::head(
            ui,
            |ui| ui.add(small(format!("{} for {}", pier::text::count(offer.commits, "commit"), offer.base))),
            |ui| {
                let button = style::button(ui, what).min_size(egui::vec2(0.0, style::CONTROL_H));
                let tip = if here {
                    "You read its title and text first".to_owned()
                } else {
                    format!("Pushes the branch, then opens the page on {host}")
                };
                if !ui.add_enabled(free, button).tip(tip).clicked() {
                    return;
                }
                if here {
                    ui.data_mut(|d| d.insert_temp(id, (offer.title.clone(), offer.text.clone())));
                    return;
                }
                let (root, name, page) = (repo.root.clone(), branch.clone(), pull::page(forge, web, &offer.base, branch));
                git_view::start(ui.ctx(), folder, "Push", move || {
                    let done = pull::publish(&root, &name)?;
                    super::open_link(&page);
                    Ok(done)
                });
            },
        );
        return;
    };

    ui.add_space(8.0);
    let changed = ui.add_enabled(free, field(egui::TextEdit::singleline(&mut title), id.with("title"), "Title", t.wash(0.06))).changed();
    ui.add_space(6.0);
    let area = egui::ScrollArea::vertical().id_salt(id).max_height(180.0);
    let lines = field(egui::TextEdit::multiline(&mut text).desired_rows(5), id.with("text"), "What it does, and why", t.wash(0.06));
    let changed = style::scrolled(ui, area, [false, true], |ui| ui.add_enabled(free, lines)).inner.changed() || changed;
    if changed {
        ui.data_mut(|d| d.insert_temp(id, (title.clone(), text.clone())));
    }
    ui.add_space(6.0);
    let left_out = match repo.changed.len() {
        0 => String::new(),
        n => format!(" · {} left out", pier::text::count(n, "file")),
    };
    info::head(
        ui,
        |ui| {
            let r = ui.add(small(format!("Into {}{left_out}", offer.base)));
            if !left_out.is_empty() {
                r.tip("Only what is committed goes into it");
            }
        },
        |ui| {
            let create = style::primary(ui, "Create").min_size(egui::vec2(0.0, style::CONTROL_H));
            let tip = format!("Pushes the branch, then opens the {} on {}", what.to_lowercase(), web.trim_start_matches("https://"));
            if ui.add_enabled(free && !title.trim().is_empty(), create).tip(tip).clicked() {
                let (ctx, root, web, name) = (ui.ctx().clone(), repo.root.clone(), web.clone(), branch.clone());
                let (base, title, text) = (offer.base.clone(), title.trim().to_owned(), text.clone());
                git_view::start(ui.ctx(), folder, what, move || {
                    let p = pull::open(&root, &web, &base, &name, &title, &text)?;
                    ctx.data_mut(|d| {
                        d.insert_temp(made, (p.clone(), Instant::now()));
                        d.remove::<(String, String)>(id);
                    });
                    Ok(p.url)
                });
            }
            let cancel = egui::Button::new(RichText::new("Cancel").color(t.dim)).frame_when_inactive(false);
            if ui.add_enabled(free, cancel.min_size(egui::vec2(0.0, style::CONTROL_H))).clicked() {
                ui.data_mut(|d| d.remove::<(String, String)>(id));
            }
        },
    );
}

fn field<'a>(field: egui::TextEdit<'a>, id: egui::Id, hint: &str, fill: egui::Color32) -> egui::TextEdit<'a> {
    let field = field.id(id).hint_text(hint.to_owned()).background_color(fill);
    field.margin(egui::vec2(8.0, 6.0)).desired_width(f32::INFINITY)
}

/// The one the branch has: its page, and where it stands.
fn line(ui: &mut egui::Ui, p: &Pull) {
    let t = style::theme(ui);
    info::head(
        ui,
        |ui| {
            ui.add(style::image(icons::GIT_BRANCH, 14.0).tint(t.dim));
            let words = RichText::new(format!("#{} {}", p.number, p.title)).small().color(t.link);
            let link = egui::Label::new(words).truncate().sense(egui::Sense::click());
            if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("Open {}", p.url)).clicked() {
                super::open_link(&p.url);
            }
        },
        |ui| {
            ui.label(RichText::new(if p.merged { "merged" } else { "open" }).small().weak());
        },
    );
}
