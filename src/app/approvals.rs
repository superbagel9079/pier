//! The oldest pending tool call as a card pinned above the composer, so it stays in sight however far the
//! conversation is scrolled: what Pi wants to do, its risks, Allow / Always / Deny, the time left. Calm on purpose: one
//! row when it can, a ring that empties and plain words, no coloured frame.

use super::style::Tip;
use super::{diff_view, icons, menu, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{ARM_DELAY, Approval, Ask};
use pier::workspace::Tab;
use std::time::{Duration, Instant};

pub enum Answer {
    Allow,
    AllowAlways,
    /// A gesture in the browser, and those to come on its sites: `always`, or in this conversation; on `all` sites.
    AllowSites {
        always: bool,
        all: bool,
    },
    Deny,
    /// An answer to an extension's question.
    Say(String),
}

/// The card's keys, with Alt: typing in the editor never answers, and AltGr (Ctrl+Alt) is not taken.
const ALLOW_KEY: (egui::Key, &str) = (egui::Key::Y, "Alt+Y");
const ALWAYS_KEY: (egui::Key, &str) = (egui::Key::A, "Alt+A");
const DENY_KEY: (egui::Key, &str) = (egui::Key::N, "Alt+N");
/// The ring turns red in the last seconds, and they are said.
const HURRY: Duration = Duration::from_secs(10);

fn seen_id(tab: u64) -> egui::Id {
    egui::Id::NULL.with(("approval place", tab))
}

/// Whether conversation `tab` was in sight a frame ago: its requests show there.
pub fn in_sight(ctx: &egui::Context, tab: u64) -> bool {
    ctx.data(|d| d.get_temp::<u64>(seen_id(tab))).is_some_and(|frame| frame + 1 >= ctx.cumulative_frame_nr())
}

/// The card of the tab's oldest approval, if any, under the conversation and above the composer; answers it on a
/// click or a key. Call it after the composer, so it sits just above it. `keys`: the conversation the keys are for (two
/// side by side may both wait).
pub fn show(tab: &mut Tab, ui: &mut egui::Ui, keys: bool) {
    let frame = ui.ctx().cumulative_frame_nr();
    ui.data_mut(|d| d.insert_temp(seen_id(tab.id), frame));
    // The conversation makes room for the card as it comes; answered, the card is gone at once and its room closes.
    let (room, waiting) = (egui::Id::NULL.with(("approval room", tab.id)), !tab.t.approvals().is_empty());
    if super::motion::unfolded(ui.ctx(), room, waiting) == 0.0 && !waiting {
        return;
    }
    let mut answer = None;
    let margin = egui::Margin { left: style::space::XXL as i8, right: style::space::XXL as i8, top: 8, bottom: 8 };
    egui::Panel::bottom(("approval", tab.id)).min_size(0.0).frame(style::clear(0)).show_separator_line(false).show(ui, |ui| {
        super::motion::section(ui, room, waiting, false, |ui| {
            style::clear(margin).show(ui, |ui| answer = card(tab, ui, keys));
        });
    });
    if let Some(a) = answer {
        apply(tab, a);
    }
}

/// Draws the card; returns the approval's id and the user's answer. One row while all there is to read fits beside the
/// buttons; else what it would do first, whole, and the buttons under it.
fn card(tab: &Tab, ui: &mut egui::Ui, keys: bool) -> Option<(String, Answer)> {
    let a = tab.t.approvals().front()?;
    let waiting = tab.t.approvals().len() - 1;
    let now = Instant::now();
    // Disabled for a moment after a new approval appears, so a click or key meant for the previous one cannot land here.
    let armed = tab.t.can_answer(now);
    if !armed {
        ui.ctx().request_repaint_after(ARM_DELAY);
    }
    // Taken while a card shows, armed or not, so the keys never reach another widget; Deny wins if both are pressed.
    // Not under a question, the search or a picture: what they answer must be in sight.
    let keys = keys && !style::covered(ui.ctx());
    let key = |key| keys && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key));
    if let Some(ask) = &a.ask {
        let skip = key(DENY_KEY.0) && armed;
        return question_card(ui, a, ask, armed, waiting).or(skip.then_some(Answer::Deny)).map(|answer| (a.id.clone(), answer));
    }
    let (allow, always, deny) = (key(ALLOW_KEY.0), key(ALWAYS_KEY.0), key(DENY_KEY.0));
    let mut answer = if !armed {
        None
    } else if deny {
        Some(Answer::Deny)
    } else if always && a.allow_as.is_some() {
        Some(Answer::AllowAlways)
    } else if always && !a.sites.is_empty() {
        Some(Answer::AllowSites { always: false, all: false })
    } else if allow {
        Some(Answer::Allow)
    } else {
        None
    };
    let t = style::theme(ui);
    // A long command or diff must not push the conversation out of a small window.
    let room = (ui.ctx().content_rect().height() * 0.4).clamp(120.0, 420.0);
    let margin = egui::Margin { left: 12, right: 8, top: 8, bottom: 8 };
    style::in_column(ui, |ui| {
        style::card(ui).inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 8.0);
            let body = egui::TextStyle::Body.resolve(ui.style());
            let words = |text: &str| {
                let bold = egui::TextFormat::simple(egui::FontId::new(body.size, style::bold()), t.fg);
                egui::text::LayoutJob::single_section(text.to_owned(), bold)
            };
            let width = |ui: &egui::Ui, job: &egui::text::LayoutJob| ui.fonts_mut(|f| f.layout_job(job.clone())).size().x;
            // What it would do, in the title when it is one short line (a file, a command) and all of it fits there:
            // nothing is allowed on a cut line.
            let mut title = words(&phrase(a, true));
            if !a.message.is_empty() {
                let mono = egui::TextStyle::Monospace.resolve(ui.style());
                let format = egui::TextFormat { background: t.wash(0.07), ..egui::TextFormat::simple(mono, t.fg) };
                title.append(&format!("\u{A0}{}\u{A0}", a.message), 8.0, format);
            }
            // The clock on the left, and on the right the room of its last seconds, kept from the start: nothing moves
            // under the pointer when they show.
            let around = CLOCK + 8.0 + if a.deadline.is_some() { SECONDS + 4.0 } else { 0.0 };
            let one_line = !a.message.contains('\n') && a.message.chars().count() <= 60;
            let one_line = one_line && width(ui, &title) + around <= ui.available_width();
            if !one_line {
                title = words(&phrase(a, false));
            }
            let more = (waiting > 0).then(|| {
                let small = egui::TextStyle::Small.resolve(ui.style());
                ui.painter().layout_no_wrap(format!("{waiting} more waiting"), small, t.dim)
            });
            let labels = [Some("Deny"), a.allow_as.as_ref().map(|_| "Always"), (!a.sites.is_empty()).then_some("Allow site"), Some("Allow")];
            let pad = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
            let buttons: f32 = labels
                .iter()
                .flatten()
                .map(|w| ui.painter().layout_no_wrap((*w).to_owned(), body.clone(), t.fg).size().x + pad)
                .sum();
            let more_width = more.as_ref().map_or(0.0, |g| g.size().x + 12.0);
            let nothing_else = a.diff.is_none() && a.risks.is_empty() && a.packages.is_empty() && a.outside.is_none() && !a.unchecked;
            let one_row =
                one_line && nothing_else && width(ui, &title) + around + buttons + more_width + 8.0 <= ui.available_width();
            // From the right: Allow the one filled, Always and Deny quiet; their tips say their keys.
            let mut answers = |ui: &mut egui::Ui| {
                if ui.add_enabled(armed, style::primary(ui, "Allow")).tip(format!("Run it this once ({})", ALLOW_KEY.1)).clicked() {
                    answer = Some(Answer::Allow);
                }
                let quiet = |word: &str| egui::Button::new(RichText::new(word).color(t.dim)).frame_when_inactive(false);
                if let Some(entry) = &a.allow_as {
                    let hint = format!(
                        "Pi will not ask again for commands that start with \"{entry}\", in any project ({}).\nTo change it: the mode menu, Edit allowed commands.",
                        ALWAYS_KEY.1
                    );
                    if ui.add_enabled(armed, quiet("Always")).tip(hint).clicked() {
                        answer = Some(Answer::AllowAlways);
                    }
                }
                if !a.sites.is_empty() {
                    let names = match a.sites.as_slice() {
                        [one] => pier::text::shorten(one, 40),
                        several => format!("these {} sites", several.len()),
                    };
                    let hint = format!("Pi goes on by itself on {} ({})", a.sites.join(", "), ALWAYS_KEY.1);
                    let button = ui.add_enabled(armed, quiet("Allow site")).tip(hint);
                    menu::under(ui, button, |ui| {
                        ui.set_min_width(250.0);
                        menu::heading(ui, &format!("On {names}"));
                        for (words, always) in [("In this conversation", false), ("Always", true)] {
                            if menu::Item::new(words).show(ui).clicked() {
                                answer = Some(Answer::AllowSites { always, all: false });
                                ui.close();
                            }
                        }
                        menu::separator(ui);
                        if menu::Item::new("Always, on all sites").danger().show(ui).clicked() {
                            answer = Some(Answer::AllowSites { always: true, all: true });
                            ui.close();
                        }
                        menu::note(ui, "To change it: Settings, Approvals.");
                    });
                }
                if ui.add_enabled(armed, quiet("Deny")).tip(format!("Pi is told it was refused ({})", DENY_KEY.1)).clicked() {
                    answer = Some(Answer::Deny);
                }
            };
            let said_more = |ui: &mut egui::Ui| {
                if let Some(g) = more.clone() {
                    ui.add_space(4.0);
                    ui.label(egui::WidgetText::Galley(g));
                    ui.add_space(4.0);
                }
            };
            ui.horizontal(|ui| {
                ui.set_min_height(style::CONTROL_H);
                clock(ui, a, now);
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if one_row {
                        answers(ui);
                        said_more(ui);
                    }
                    last_seconds(ui, a, now);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(title).truncate()).tip(a.tool.clone().unwrap_or_else(|| a.title.clone()));
                    });
                });
            });
            if one_row {
                return;
            }
            // Risks as chips with an icon: red alone would not tell a colour-blind reader.
            if !a.risks.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(style::image(icons::CIRCLE_ALERT, 14.0).tint(t.red));
                    for why in &a.risks {
                        style::chip(ui, &format!("Risky: {why}"), t.red);
                    }
                });
            }
            if !a.packages.is_empty() {
                ui.add(egui::Label::new(RichText::new(a.packages.join("\n")).color(t.dim)).wrap());
            }
            if let Some(warning) = &a.outside {
                style::notice(ui, t.red, warning, |_| ());
            }
            if a.unchecked {
                ui.weak("Pier cannot see which files this tool touches");
            }
            // A light frame, no fill: the command (when long) or the planned changes.
            let framed = |ui: &mut egui::Ui, body: &mut dyn FnMut(&mut egui::Ui)| {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, t.wash(0.10)))
                    .corner_radius(style::radius(ui).min(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .outer_margin(egui::Margin { right: 4, ..egui::Margin::ZERO })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        body(ui);
                    });
            };
            let message_height = if a.diff.is_some() { (room * 0.3).min(150.0) } else { room };
            if !a.message.is_empty() && !one_line {
                // Keyed by the approval: each one opens at its first line, not where the previous one was scrolled.
                framed(ui, &mut |ui| {
                    let area = egui::ScrollArea::vertical().id_salt(("approval_message", &a.id)).max_height(message_height);
                    style::scrolled(ui, area, [false, true], |ui| {
                        ui.add(egui::Label::new(RichText::new(&a.message).monospace().color(t.fg)).wrap())
                    });
                });
            }
            if let Some(diff) = &a.diff {
                if a.same_file_pending {
                    style::notice(ui, t.yellow, "Another request also changes this file. It is not shown here.", |_| ());
                }
                framed(ui, &mut |ui| diff_view::show(ui, ("approval_diff", &a.id), diff, (room - message_height).max(100.0)));
            }
            ui.horizontal(|ui| {
                ui.set_min_height(style::CONTROL_H);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    answers(ui);
                    // What else waits, where there is room for it.
                    if ui.available_width() >= more_width {
                        said_more(ui);
                    }
                });
            });
        })
    });
    answer.map(|answer| (a.id.clone(), answer))
}

/// An extension's question: its words whole, then a row for each choice, or a field and Send; Skip gives no answer.
fn question_card(ui: &mut egui::Ui, a: &Approval, ask: &Ask, armed: bool, waiting: usize) -> Option<Answer> {
    let t = style::theme(ui);
    let now = Instant::now();
    let room = (ui.ctx().content_rect().height() * 0.4).clamp(120.0, 420.0);
    let mut answer = None;
    style::in_column(ui, |ui| {
        style::card(ui).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 8.0);
            // Its whole height at once, up to `room`: the panel around it is as tall as it was, which would cut a choice.
            let area = egui::ScrollArea::vertical().id_salt(("question", &a.id)).max_height(room).min_scrolled_height(room);
            style::scrolled(ui, area, [false, true], |ui| {
                ui.horizontal_top(|ui| {
                    // Beside the question's first line.
                    let line = egui::vec2(CLOCK, ui.text_style_height(&egui::TextStyle::Body));
                    ui.allocate_ui_with_layout(line, egui::Layout::left_to_right(egui::Align::Center), |ui| clock(ui, a, now));
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(style::strong(a.title.trim())).wrap());
                });
                if let Ask::Choice(options) = ask {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    // Their words under the question's.
                    let left = (CLOCK + 8.0 - ui.spacing().button_padding.x) as i8;
                    style::clear(egui::Margin { left, ..Default::default() }).show(ui, |ui| {
                        for option in options {
                            let row = egui::Button::new((option.as_str(), egui::Atom::grow())).wrap().frame_when_inactive(false);
                            if ui.add_enabled(armed, row.min_size(egui::vec2(ui.available_width(), style::CONTROL_H))).clicked() {
                                answer = Some(Answer::Say(option.clone()));
                            }
                        }
                    });
                }
            });
            // What is written, kept while the question waits.
            let written = egui::Id::NULL.with(("answer", &a.id));
            let mut send = None;
            if let Ask::Words { hint, start, lines } = ask {
                let mut text: String = ui.data(|d| d.get_temp(written)).unwrap_or_else(|| start.clone());
                let field =
                    if *lines { egui::TextEdit::multiline(&mut text).desired_rows(3) } else { egui::TextEdit::singleline(&mut text) };
                let field = field.id(written).hint_text(hint).desired_width(f32::INFINITY).background_color(t.wash(0.06));
                let r = ui.add(field.margin(egui::vec2(8.0, 6.0)));
                let enter = !lines && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.data_mut(|d| d.insert_temp(written, text.clone()));
                if enter && armed && !text.is_empty() {
                    answer = Some(Answer::Say(text.clone()));
                }
                send = Some(text);
            }
            // The spending limit's (extension/pier-approvals.ts): no answer stops Pi, which this choice says better.
            let says_stop = matches!(ask, Ask::Choice(options) if options.iter().any(|o| o == "Stop here"));
            if says_stop && waiting == 0 {
                return;
            }
            ui.horizontal(|ui| {
                ui.set_min_height(style::CONTROL_H);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(text) = send
                        && ui.add_enabled(armed && !text.is_empty(), style::primary(ui, "Send")).clicked()
                    {
                        answer = Some(Answer::Say(text));
                    }
                    let skip = egui::Button::new(RichText::new("Skip").color(t.dim)).frame_when_inactive(false);
                    if !says_stop && ui.add_enabled(armed, skip).tip(format!("Give no answer ({})", DENY_KEY.1)).clicked() {
                        answer = Some(Answer::Deny);
                    }
                    last_seconds(ui, a, now);
                    if waiting > 0 {
                        ui.label(RichText::new(format!("{waiting} more waiting")).small().color(t.dim));
                    }
                });
            });
        })
    });
    answer
}

/// What Pi asks to do, short: "Run" before the command itself (`target`: it is said right after), else "Run a command".
/// "worker: Run" when one of the agents Pi called asks.
fn phrase(a: &Approval, target: bool) -> String {
    let said = match a.tool.as_deref() {
        Some("bash" | "powershell") => if target { "Run" } else { "Run a command" }.to_owned(),
        Some("write") => if target { "Write" } else { "Write a file" }.to_owned(),
        Some("edit") => if target { "Edit" } else { "Edit a file" }.to_owned(),
        Some("make_document") => if target { "Make" } else { "Make a document" }.to_owned(),
        Some("subagent") => "Call agents".to_owned(),
        Some(tool) if tool.starts_with("mcp__pier_browser__") || tool.starts_with("mcp__pier-browser__") => {
            let action = tool.rsplit("__").next().unwrap_or(tool).trim_start_matches("browser_");
            let what = match action {
                "navigate" | "navigate_back" => "Open a page",
                "click" | "double_click" => "Click",
                "type" | "fill_form" | "press_key" => "Type",
                "snapshot" => "Read the page",
                "take_screenshot" => "Take a screenshot",
                "select_option" => "Choose an option",
                "hover" => "Point at something",
                "drag" => "Drag something",
                "evaluate" => "Run a script on the page",
                "file_upload" => "Upload a file",
                "handle_dialog" => "Answer a dialog",
                "wait_for" => "Wait for the page",
                "tabs" => "Use the tabs",
                "steps" => "Do several things",
                "resize" => "Change the size of the page",
                "console_messages" | "network_requests" => "Read what the page logged",
                _ => &format!("Use {action}"),
            };
            match a.sites.as_slice() {
                [site] => format!("{what} on {}", pier::text::shorten(site, 40)),
                _ => format!("{what} in the browser"),
            }
        }
        // Another MCP server's tool: the tool, and the server it comes from.
        Some(tool) if tool.starts_with("mcp__") => {
            let mut parts = tool.trim_start_matches("mcp__").splitn(2, "__");
            let (server, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(tool));
            format!("Use {name} from {server}")
        }
        Some(tool) => format!("Use {tool}"),
        // Another extension's dialog: its own title.
        None => a.title.clone(),
    };
    match &a.agent {
        Some(agent) => format!("{agent}: {said}"),
        None => said,
    }
}

/// The request as one short question, for the conversations' list and the notification: "Run cargo test?".
pub(super) fn question(a: &Approval) -> String {
    let first = a.message.lines().next().unwrap_or_default().trim();
    let named = matches!(a.tool.as_deref(), Some("bash" | "powershell" | "write" | "edit" | "make_document")) && !first.is_empty();
    let said = if named { format!("{} {first}", phrase(a, true)) } else { phrase(a, false) };
    let cut = named && a.message.trim().lines().count() > 1;
    let said = pier::text::shorten(said.lines().next().unwrap_or_default(), 80);
    let said = if cut && !said.ends_with('…') { format!("{said}…") } else { said };
    if said.ends_with('?') { said } else { format!("{said}?") }
}

/// The ring of the time left, across.
const CLOCK: f32 = 14.0;
/// The room of the last seconds ("10 s").
const SECONDS: f32 = 30.0;

/// The time left to answer, as a ring that empties; a still dot when Pi waits for as long as it takes.
fn clock(ui: &mut egui::Ui, a: &Approval, now: Instant) {
    let t = style::theme(ui);
    let Some(deadline) = a.deadline else {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(CLOCK), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, t.yellow);
        return;
    };
    let left = deadline.saturating_duration_since(now);
    let share = share_left(deadline, a.front_since, now);
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(CLOCK), egui::Sense::hover());
    let (center, radius) = (rect.center(), CLOCK / 2.0 - 1.0);
    ui.painter().circle_stroke(center, radius, egui::Stroke::new(2.0, t.wash(0.14)));
    let steps = (share * 40.0).ceil().max(1.0);
    let arc = (0..=steps as usize).map(|i| {
        let turn = std::f32::consts::TAU * share * i as f32 / steps - std::f32::consts::FRAC_PI_2;
        center + radius * egui::Vec2::angled(turn)
    });
    let color = if left <= HURRY { t.red } else { t.yellow };
    ui.painter().add(egui::Shape::line(arc.collect(), egui::Stroke::new(2.0, color)));
    let how = if a.ask.is_some() { "skipped" } else { "denied" };
    let hint = format!("{} s left, then it is {how}", left.as_secs());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &hint));
    r.tip(hint);
    ui.ctx().request_repaint_after(Duration::from_millis(250));
}

/// The part of the time to answer still left, 1 to 0, counted from when the request could first be seen.
fn share_left(deadline: Instant, seen: Instant, now: Instant) -> f32 {
    let whole = deadline.saturating_duration_since(seen).as_secs_f32();
    if whole <= 0.0 { 0.0 } else { (deadline.saturating_duration_since(now).as_secs_f32() / whole).clamp(0.0, 1.0) }
}

/// The last seconds, in red; their room is there from the start.
fn last_seconds(ui: &mut egui::Ui, a: &Approval, now: Instant) {
    let Some(deadline) = a.deadline else { return };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(SECONDS, 16.0), egui::Sense::hover());
    let left = deadline.saturating_duration_since(now);
    if left <= HURRY {
        let small = egui::TextStyle::Small.resolve(ui.style());
        let red = style::theme(ui).red;
        ui.painter().text(rect.right_center(), egui::Align2::RIGHT_CENTER, format!("{} s", left.as_secs()), small, red);
    }
}

pub fn apply(tab: &mut Tab, (id, answer): (String, Answer)) {
    match answer {
        Answer::Allow => tab.approve(&id, true),
        Answer::AllowAlways => tab.approve_always(&id),
        Answer::AllowSites { always, all } => tab.approve_sites(&id, always, all),
        Answer::Deny => tab.approve(&id, false),
        Answer::Say(value) => tab.answer(&id, value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(tool: Option<&str>, message: &str) -> Approval {
        let tab = crate::app::preview::sample_tab(true);
        let mut a = tab.t.approvals().front().unwrap().clone();
        a.tool = tool.map(str::to_owned);
        a.message = message.into();
        a.title = "Connect to GitHub?".into();
        a
    }

    #[test]
    fn a_request_is_one_short_question() {
        assert_eq!(question(&asked(Some("bash"), "cargo test")), "Run cargo test?");
        assert_eq!(question(&asked(Some("edit"), "src/main.rs")), "Edit src/main.rs?");
        assert_eq!(question(&asked(Some("bash"), "git log \\\n | head")), "Run git log \\…?", "more lines are told");
        assert_eq!(question(&asked(Some("bash"), "")), "Run a command?");
        assert_eq!(question(&asked(Some("mcp__docs__find"), "{\"q\":1}")), "Use find from docs?");
        assert_eq!(question(&asked(None, "a long text")), "Connect to GitHub?", "its own question mark is enough");
        let long = Approval { title: "Which database?\nThe notes are kept in it.".into(), ..asked(None, "") };
        assert_eq!(question(&long), "Which database?", "its first line");
        let agent = Approval { agent: Some("worker".into()), ..asked(Some("bash"), "cargo test") };
        assert_eq!(question(&agent), "worker: Run cargo test?");
        assert!(question(&asked(Some("bash"), &"x".repeat(500))).chars().count() < 90);
    }

    #[test]
    fn the_ring_empties_with_the_time_left() {
        let seen = Instant::now();
        let at = |s| seen + Duration::from_secs(s);
        assert_eq!(share_left(at(60), seen, seen), 1.0);
        assert!((share_left(at(60), seen, at(45)) - 0.25).abs() < 1e-3);
        assert_eq!(share_left(at(60), seen, at(90)), 0.0);
        assert_eq!(share_left(seen, seen, seen), 0.0, "no time at all");
    }
}
