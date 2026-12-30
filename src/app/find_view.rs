//! "Find what broke it", on top of the Restore tab: what to try the project with, the search as it goes, and the message
//! it comes to.

use super::style::Tip;
use super::{icons, info, style, transcript_view};
use eframe::egui::{self, RichText};
use pier::find::{End, How};
use pier::text::count;
use pier::workspace::Tab;

/// The files named under the message found, at most.
const FILES: usize = 6;

pub fn show(tab: &mut Tab, ui: &mut egui::Ui) {
    let id = egui::Id::NULL.with(("find what broke", tab.id));
    if tab.finding.is_some() {
        info::section(ui, "Find what broke it", "", |ui| found(tab, ui));
        return;
    }
    let mut draft = ui.data(|d| d.get_temp::<How>(id));
    // What was typed last: shown while it folds, and when it opens again.
    let last = id.with("last");
    if info::row(ui, icons::BUG, "Find what broke it", "", Default::default(), false, 0.0)
        .tip("Pier tries the project as it was before each message, and finds the one after which it no longer works")
        .clicked()
    {
        draft = match draft {
            Some(_) => None,
            None => Some(
                ui.data(|d| d.get_temp::<How>(last))
                    .unwrap_or_else(|| How { command: pier::find::likely(&tab.folder).to_owned(), look: false }),
            ),
        };
    }
    if let Some(draft) = &draft {
        ui.data_mut(|d| d.insert_temp(last, draft.clone()));
    }
    let mut go = false;
    let mut shown = draft.clone().or_else(|| ui.data(|d| d.get_temp::<How>(last)));
    super::motion::section(ui, id.with("fold"), draft.is_some(), true, |ui| {
        if let Some(shown) = &mut shown {
            go = ask(tab, ui, shown);
        }
    });
    ui.add_space(12.0);
    let draft = draft.and(shown);
    match draft {
        Some(draft) if go => {
            tab.find_broken(draft, super::waker(ui.ctx()));
            ui.data_mut(|d| d.remove::<How>(id));
        }
        Some(draft) => ui.data_mut(|d| {
            d.insert_temp(id, draft);
        }),
        None => ui.data_mut(|d| d.remove::<How>(id)),
    }
}

/// What to try the project with. True to begin.
fn ask(tab: &Tab, ui: &mut egui::Ui, how: &mut How) -> bool {
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.label(RichText::new("Pier tries a copy of the project as it was before each message. Your files stay as they are.").small().weak());
    let t = style::theme(ui);
    let hint = if how.look { "A command that opens it: npm run dev" } else { "A command that fails now: npm test" };
    let field = egui::TextEdit::singleline(&mut how.command)
        .hint_text(hint)
        .font(egui::TextStyle::Monospace)
        .background_color(t.wash(0.06))
        .margin(egui::vec2(8.0, 6.0))
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    let ready = tab.can_restore() && !how.command.trim().is_empty();
    let mut go = ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    info::head(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            style::dropdown(ui, &mut how.look, &[(false, "Pier checks"), (true, "I check")], None);
        },
        |ui| {
            let tip = if tab.can_restore() { "Runs this command in a copy, a few times" } else { "Available once the run has ended" };
            go |= ui.add_enabled(ready, style::primary(ui, "Find")).tip(tip).clicked();
        },
    );
    ui.add_space(4.0);
    go
}

/// What the user picked under a search.
enum Pick {
    Close,
    Ask,
    /// Go back to before the message found, once confirmed in the list below.
    Back(String),
    /// Show the message found.
    Show(String),
}

/// The search under way, or what it came to.
fn found(tab: &mut Tab, ui: &mut egui::Ui) {
    let Some(search) = &tab.finding else { return };
    let now = search.progress().clone();
    let mut pick = None;
    let words = |at: usize| pier::attach::titled(&search.points[at].1).lines().next().unwrap_or_default().to_owned();
    let t = style::theme(ui);
    let close = |ui: &mut egui::Ui, name: &str| ui.add(style::button(ui, name)).clicked().then_some(Pick::Close);
    match &now.end {
        None => {
            info::head(
                ui,
                |ui| {
                    let (spot, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    style::spinner(ui, spot, 14.0, t.dim);
                    let what = match (now.tries, now.before) {
                        (0, _) => "Making a copy…".to_owned(),
                        (n, None) => format!("Try {n} · as it is now"),
                        (n, Some(at)) => format!("Try {n} · before “{}”", words(at)),
                    };
                    ui.add(egui::Label::new(what).truncate());
                },
                |ui| pick = close(ui, "Stop"),
            );
            said(ui, &now.said, 4);
            if search.how.look && now.running {
                if now.gone {
                    let why = "The program stopped by itself. If the project is already open elsewhere, close it there, then start again.";
                    ui.label(RichText::new(why).small().weak());
                }
                ui.label("Does it work?");
                ui.horizontal(|ui| {
                    for (name, works) in [("It works", true), ("It is broken", false)] {
                        if ui.add(style::button(ui, name)).clicked() {
                            search.say(works);
                        }
                    }
                });
            }
        }
        Some(End::Broken { at, files, said: failed, missing }) => {
            let id = &search.points[*at].0;
            ui.label(RichText::new("It worked before this message, and not after:").small().weak());
            if info::row(ui, icons::BUG, &words(*at), "", Default::default(), false, 0.0).tip("Show it in the conversation").clicked() {
                pick = Some(Pick::Show(id.clone()));
            }
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (path, added, removed) in files.iter().take(FILES) {
                    let lines = info::small(ui, &format!("+{added} −{removed}"), t.dim);
                    let icon = super::files_view::file_icon(std::path::Path::new(path));
                    if info::file_row(ui, icon, path, "", lines, true, 0.0).tip(path).clicked() {
                        super::files_view::request(ui.ctx(), tab.folder.join(path), None);
                    }
                }
            });
            if files.len() > FILES {
                ui.label(RichText::new(format!("and {}", count(files.len() - FILES, "more file"))).small().weak());
            }
            let unsure = "Something else done meanwhile may be the cause: an earlier message, another conversation, or you.";
            ui.label(RichText::new(format!("{unsure}{}", left_out(missing))).small().weak());
            said(ui, failed, 6);
            ui.horizontal_wrapped(|ui| {
                if ui.add(style::primary(ui, "Ask Pi to fix it")).tip("Writes it in the message box: you read it, then send it").clicked() {
                    pick = Some(Pick::Ask);
                }
                if ui.add(style::button(ui, "Go back…")).tip("Puts the files back as they were before this message").clicked() {
                    pick = Some(Pick::Back(id.clone()));
                }
                if let Some(p) = close(ui, "Close") {
                    pick = Some(p);
                }
            });
        }
        Some(end) => {
            let (title, detail) = match end {
                End::Works => ("It works now", "The command does not fail on the files as they are.".to_owned()),
                End::Never { missing, .. } => {
                    let why = "It was broken before the first message, or it needs something the copy does not have.";
                    ("It does not work at any point tried", format!("{why}{}", left_out(missing)))
                }
                End::Unsure(why) => ("No sure answer", why.clone()),
                End::Failed(why) => ("Search stopped", format!("{}.", capital(why))),
                End::Broken { .. } => unreachable!("shown above"),
            };
            ui.label(title);
            ui.label(RichText::new(detail).small().weak());
            if let End::Never { said: failed, .. } = end {
                said(ui, failed, 6);
            }
            pick = close(ui, "Close");
        }
    }
    // The conversation, in place of a file open over it.
    if matches!(pick, Some(Pick::Ask | Pick::Back(_) | Pick::Show(_))) {
        ui.data_mut(|d| d.insert_temp(info::go_id(), tab.id));
    }
    if let Some(Pick::Back(id)) = &pick {
        ui.data_mut(|d| d.insert_temp(transcript_view::confirm_id(tab.id), id.clone()));
    }
    match pick {
        None => {}
        Some(Pick::Close) => tab.finding = None,
        Some(Pick::Ask) => {
            let Some(End::Broken { at, files, .. }) = &now.end else { return };
            let text = to_fix(&search.how, &words(*at), files);
            if !tab.input.contains(&text) {
                tab.input = format!("{}\n\n{text}", tab.input.trim_end()).trim_start().to_owned();
            }
        }
        // The question is under the message too.
        Some(Pick::Back(id) | Pick::Show(id)) => {
            let entry = tab.checkpoints_by_message().into_iter().find(|(_, of)| **of == *id).map(|(entry, _)| entry);
            if let Some(entry) = entry {
                transcript_view::go(ui.ctx(), tab.id, transcript_view::Go::Entry(entry));
            }
        }
    }
}

/// What the copy went without, in a sentence of its own.
fn left_out(missing: &[String]) -> String {
    match missing {
        [] => String::new(),
        [some @ .., _] if some.len() < 4 => format!(" Left out of the copy: {}.", missing.join(", ")),
        _ => format!(" Left out of the copy: {} and {} more.", missing[..3].join(", "), missing.len() - 3),
    }
}

/// The last `lines` of what the command said, small and dim.
fn said(ui: &mut egui::Ui, text: &str, lines: usize) {
    if text.is_empty() {
        return;
    }
    let t = style::theme(ui);
    let font = egui::FontId::monospace(egui::TextStyle::Small.resolve(ui.style()).size);
    ui.add(egui::Label::new(RichText::new(pier::text::tail(text, lines, 600)).font(font).color(t.dim)).wrap());
}

/// What Pi is asked, once the message is known.
fn to_fix(how: &How, message: &str, files: &[(String, u64, u64)]) -> String {
    let names: Vec<&str> = files.iter().take(20).map(|(path, ..)| path.as_str()).collect();
    let what = if how.look { "The project".to_owned() } else { format!("`{}`", how.command.trim()) };
    format!(
        "{what} worked before my message “{message}” and no longer after it. These files changed in between: {}. \
         Find what broke it and fix it, keeping what the changes were for. Check first: it may have been repaired and broken \
         again since, or come from an earlier message, another conversation or an edit of mine.",
        names.join(", ")
    )
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
