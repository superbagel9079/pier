//! The oldest pending tool call as a card pinned above the composer, so it stays in sight however far the
//! conversation is scrolled: what Pi wants to do, its risks, Allow / Always / Deny with their keys, the time left.
//! Calm on purpose: a breathing dot and plain words, no coloured frame.

use super::style::Tip;
use super::{diff_view, icons, style};
use eframe::egui::{self, RichText};
use pier::session::transcript::{ARM_DELAY, Approval};
use pier::workspace::Tab;
use std::time::{Duration, Instant};

pub enum Answer {
    Allow,
    AllowAlways,
    Deny,
}

/// The card's keys, with Alt: typing in the editor never answers, and AltGr (Ctrl+Alt) is not taken.
const ALLOW_KEY: (egui::Key, &str) = (egui::Key::Y, "Alt+Y");
const ALWAYS_KEY: (egui::Key, &str) = (egui::Key::A, "Alt+A");
const DENY_KEY: (egui::Key, &str) = (egui::Key::N, "Alt+N");
/// The countdown turns red in its last seconds.
const HURRY: Duration = Duration::from_secs(10);

/// The card of the tab's oldest approval, if any, under the conversation and above the composer; answers it on a
/// click or a key. Call it after the composer, so it sits just above it. `keys`: the conversation the keys are for (two
/// side by side may both wait).
pub fn show(tab: &mut Tab, ui: &mut egui::Ui, keys: bool) {
    if tab.t.approvals().is_empty() {
        return;
    }
    let mut answer = None;
    egui::Panel::bottom(("approval", tab.id))
        .frame(style::clear(egui::Margin { left: style::space::XXL as i8, right: style::space::XXL as i8, top: 8, bottom: 8 }))
        .show_separator_line(false)
        .show(ui, |ui| answer = card(tab, ui, keys));
    if let Some(a) = answer {
        apply(tab, a);
    }
}

/// Draws the card; returns the approval's id and the user's answer.
fn card(tab: &Tab, ui: &mut egui::Ui, keys: bool) -> Option<(String, Answer)> {
    let a = tab.t.approvals().front()?;
    let waiting = tab.t.approvals().len() - 1;
    let now = Instant::now();
    // Disabled for a moment after a new approval appears, so a click or key meant for the previous one cannot land here.
    let armed = tab.t.can_answer(now);
    // Taken while a card shows, armed or not, so the keys never reach another widget; Deny wins if both are pressed.
    let key = |key| keys && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key));
    let (allow, always, deny) = (key(ALLOW_KEY.0), key(ALWAYS_KEY.0), key(DENY_KEY.0));
    let mut answer = if !armed {
        None
    } else if deny {
        Some(Answer::Deny)
    } else if always && a.allow_as.is_some() {
        Some(Answer::AllowAlways)
    } else if allow {
        Some(Answer::Allow)
    } else {
        None
    };
    let t = style::theme(ui);
    // A long command or diff must not push the conversation out of a small window.
    let room = (ui.ctx().content_rect().height() * 0.4).clamp(120.0, 420.0);
    // A calm card: what asks for attention is the dot breathing before its title, not a coloured edge.
    style::in_column(ui, |ui| {
        style::card(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            // What it would do, in the title when it is one short line (a file, a command): no block for one word.
            let one_line = !a.message.is_empty() && !a.message.contains('\n') && a.message.chars().count() <= 60;
            ui.horizontal(|ui| {
                pulsing_dot(ui, t.yellow);
                ui.add_space(2.0);
                // The countdown on the right, quiet until it hurries; the title in what is left.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(d) = a.deadline {
                        let left = d.saturating_duration_since(now);
                        let color = if left <= HURRY { t.red } else { t.dim };
                        ui.label(RichText::new(format!("{} s", left.as_secs())).small().color(color))
                            .tip("Refused by itself when nobody answers in time: Pi is told so.");
                        ui.ctx().request_repaint_after(Duration::from_millis(250));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let title = heading(a);
                        let mut job = egui::text::LayoutJob::default();
                        let body = egui::TextStyle::Body.resolve(ui.style());
                        job.append(&title, 0.0, egui::TextFormat::simple(egui::FontId::new(body.size, style::bold()), t.fg));
                        if one_line {
                            let mono = egui::TextStyle::Monospace.resolve(ui.style());
                            let format = egui::TextFormat { background: t.tint(t.link, 0.10), ..egui::TextFormat::simple(mono, t.link) };
                            job.append(&format!("\u{A0}{}\u{A0}", a.message), 8.0, format);
                        }
                        ui.add(egui::Label::new(job).truncate()).tip(a.tool.clone().unwrap_or(title));
                    });
                });
            });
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
            if let Some(warning) = &a.outside {
                style::notice(ui, t.red, warning, |_| ());
            }
            if a.unchecked {
                ui.weak("Folder not checked for this tool");
            }
            // A light frame, no fill: the command (when long) or the planned changes.
            let framed = |ui: &mut egui::Ui, body: &mut dyn FnMut(&mut egui::Ui)| {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, t.wash(0.10)))
                    .corner_radius(style::radius(ui).min(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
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
                    style::notice(ui, t.yellow, "Another pending change targets this file; this preview does not include it.", |_| ());
                }
                // Its hunks only: the file is named in the title already.
                let hunks: String = diff.lines().filter(|l| !l.starts_with("--- ") && !l.starts_with("+++ ")).map(|l| format!("{l}\n")).collect();
                framed(ui, &mut |ui| diff_view::show(ui, ("approval_diff", &a.id), &hunks, (room - message_height).max(100.0)));
            }
            // What else waits on the left; Deny and Always quiet, Allow the one filled, on the right.
            ui.horizontal_wrapped(|ui| {
                if !armed {
                    ui.ctx().request_repaint_after(ARM_DELAY);
                }
                if waiting > 0 {
                    ui.label(RichText::new(format!("{waiting} more waiting")).small().color(t.dim));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let allow = style::primary_with(ui, keyed(ui, "Allow", ALLOW_KEY.1, t.primary_fg));
                    if ui.add_enabled(armed, allow).tip(format!("Run it this once ({})", ALLOW_KEY.1)).clicked() {
                        answer = Some(Answer::Allow);
                    }
                    if let Some(entry) = &a.allow_as {
                        let hint = format!(
                            "Adds \"{entry}\" to the allowlist: a single command starting with it, inside the folder, will run without asking ({}).\nEdit the list from the mode menu.",
                            ALWAYS_KEY.1
                        );
                        let always = egui::Button::new(keyed(ui, "Always allow", ALWAYS_KEY.1, t.dim)).frame_when_inactive(false);
                        if ui.add_enabled(armed, always).tip(hint).clicked() {
                            answer = Some(Answer::AllowAlways);
                        }
                    }
                    let deny = egui::Button::new(keyed(ui, "Deny", DENY_KEY.1, t.fg)).frame_when_inactive(false);
                    if ui.add_enabled(armed, deny).tip(format!("Pi is told it was refused ({})", DENY_KEY.1)).clicked() {
                        answer = Some(Answer::Deny);
                    }
                });
            });
        })
    });
    answer.map(|answer| (a.id.clone(), answer))
}

/// A button's words and its key as one line of text, the key smaller and fainter on the same baseline: laid out apart,
/// each would be centred on its own and the key would sit higher than the words.
fn keyed(ui: &egui::Ui, text: &str, key: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat { font_id: body, color, valign: egui::Align::BOTTOM, ..Default::default() });
    let faint = color.gamma_multiply(0.6);
    job.append(key, 10.0, egui::TextFormat { font_id: small, color: faint, valign: egui::Align::BOTTOM, ..Default::default() });
    job
}

/// What Pi asks, in words: "Pi wants to run a command" rather than the tool's "Allow bash?"; "The worker agent wants
/// to run a command" when one of the agents Pi called asks.
pub(super) fn heading(a: &Approval) -> String {
    let said = pi_heading(a);
    match (&a.agent, said.strip_prefix("Pi ")) {
        (Some(agent), Some(rest)) => format!("The {agent} agent {rest}"),
        _ => said,
    }
}

fn pi_heading(a: &Approval) -> String {
    match a.tool.as_deref() {
        Some("bash" | "powershell") => "Pi wants to run a command".into(),
        Some("write") => "Pi wants to write a file".into(),
        Some("edit") => "Pi wants to edit a file".into(),
        Some("subagent") => "Pi wants to call agents".into(),
        Some(tool) if tool.starts_with("mcp__pier_browser__") || tool.starts_with("mcp__pier-browser__") => {
            let action = tool.rsplit("__").next().unwrap_or(tool).trim_start_matches("browser_");
            let what = match action {
                "navigate" | "navigate_back" => "open a page",
                "click" | "double_click" => "click",
                "type" | "fill_form" | "press_key" => "type",
                "snapshot" => "read the page",
                "take_screenshot" => "take a screenshot",
                "select_option" => "choose an option",
                "hover" => "point at something",
                "drag" => "drag something",
                "evaluate" => "run a script on the page",
                "file_upload" => "upload a file",
                "handle_dialog" => "answer a dialog",
                "wait_for" => "wait for the page",
                "tabs" => "use the tabs",
                "console_messages" | "network_requests" => "read what the page logged",
                _ => return format!("Pi wants to use the browser ({action})"),
            };
            format!("Pi wants to {what} in the browser")
        }
        // Another MCP server's tool: the tool, and the server it comes from.
        Some(tool) if tool.starts_with("mcp__") => {
            let mut parts = tool.trim_start_matches("mcp__").splitn(2, "__");
            let (server, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(tool));
            format!("Pi wants to use {name} from {server}")
        }
        Some(tool) => format!("Pi wants to use {tool}"),
        // Another extension's dialog: its own title.
        None => a.title.clone(),
    }
}

/// A dot that breathes (still when Animations are off): something waits on you, without a loud frame.
fn pulsing_dot(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    let glow = if super::motion::reduced() {
        0.0
    } else {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        let phase = (ui.input(|i| i.time) * std::f64::consts::TAU / 1.6).sin() as f32;
        (phase + 1.0) / 2.0
    };
    let p = ui.painter();
    p.circle_filled(rect.center(), 3.5 + 2.5 * glow, color.gamma_multiply(0.25 * (1.0 - glow * 0.6)));
    p.circle_filled(rect.center(), 3.5, color);
}

pub fn apply(tab: &mut Tab, (id, answer): (String, Answer)) {
    match answer {
        Answer::Allow => tab.approve(&id, true),
        Answer::AllowAlways => tab.approve_always(&id),
        Answer::Deny => tab.approve(&id, false),
    }
}
