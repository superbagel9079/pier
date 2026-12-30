//! The agents Pi calls (the `subagent` tool): a card where Pi calls them in the conversation, and a section of their
//! own in Details, each agent with what it does now, its model and what it cost. An agent that worked in a git
//! worktree of its own shows what it changed there, to merge into the user's branch or discard.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::git::AgentChanges;
use pier::session::agents::{Agent, Call, Mode, Status, Worktree};
use pier::session::transcript::Entry;
use pier::workspace::Tab;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Height of one agent's row.
const CHIP_H: f32 = 28.0;

/// A first guess of the card's height, before it is drawn.
pub fn estimate(e: &Entry) -> f32 {
    let n = e.agents.as_ref().map_or(1, |c| c.agents.len().max(1));
    // Its title, then its chips (four to a line at most).
    8.0 + 22.0 + 6.0 + (CHIP_H + 6.0) * n.div_ceil(4) as f32 + 8.0
}

/// The card in the conversation: what Pi asked of each agent, where each one is, and its answer once done.
/// `asking`: the agents that wait for the user, by name.
pub fn card(ui: &mut egui::Ui, tab_id: u64, i: usize, e: &Entry, asking: &[String]) {
    let t = style::theme(ui);
    egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        let call = e.agents.as_deref();
        // A quiet title, as the steps have theirs: who Pi called and how; the cost on the right.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(style::image(icons::BOT, 14.0).tint(t.dim));
            ui.label(RichText::new(title(call, e.ok)).color(t.dim));
            if let Some(call) = call {
                ui.label(RichText::new(note(call)).small().color(t.dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(money(call.cost())).small().color(t.dim));
                });
            }
        });
        let Some(call) = call else { return };
        // One chip per agent, side by side; a click opens what it was asked and said, under them.
        let mut opened = Vec::new();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for (k, agent) in call.agents.iter().enumerate() {
                let id = egui::Id::NULL.with(("agent", tab_id, i, k));
                let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                if chip(ui, agent, open, asking.contains(&agent.name)).clicked() {
                    ui.data_mut(|d| d.insert_temp(id, !open));
                }
                if open {
                    opened.push(agent);
                }
            }
        });
        for agent in opened {
            if call.agents.len() > 1 {
                ui.label(RichText::new(&agent.name).small().strong().color(t.dim));
            }
            detail(ui, agent);
        }
    });
}

/// "Pi called 3 agents", or while Pi is still writing the call.
fn title(call: Option<&Call>, ok: Option<bool>) -> String {
    match call {
        Some(c) if c.agents.len() == 1 => format!("Pi called {}", c.agents[0].name),
        Some(c) => format!("Pi called {} agents", c.agents.len()),
        None if ok == Some(false) => "Pi's call of agents failed".into(),
        None => "Pi is calling agents…".into(),
    }
}

/// How they run, and how many still do.
fn note(call: &Call) -> String {
    let how = match call.mode {
        Mode::Single => "",
        Mode::Parallel => "in parallel",
        Mode::Chain => "one after the other",
    };
    let running = call.running();
    let state = if running > 0 { format!("{running} running") } else { String::new() };
    [how, state.as_str()].iter().filter(|s| !s.is_empty()).map(|s| format!("· {s}")).collect::<Vec<_>>().join(" ")
}

fn money(cost: f64) -> String {
    if cost <= 0.0 {
        String::new()
    } else if cost < 0.01 {
        "<$0.01".into()
    } else {
        format!("${cost:.2}")
    }
}

/// The agents of a conversation that wait for the user, by name.
pub fn asking(tab: &Tab) -> Vec<String> {
    tab.t.approvals().iter().filter_map(|a| a.agent.clone()).collect()
}

/// Its state as an icon: a spinner while it runs, a still dot while it waits for the user (for hours, maybe).
fn state_icon(ui: &mut egui::Ui, agent: &Agent, asks: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    state_icon_at(ui, rect, agent, asks);
}

fn state_icon_at(ui: &egui::Ui, rect: egui::Rect, agent: &Agent, asks: bool) {
    let t = style::theme(ui);
    match agent.status {
        Status::Running if asks => _ = ui.painter().circle_filled(rect.center(), 3.5, t.yellow),
        Status::Running => style::spinner(ui, rect, 12.0, t.dim),
        Status::Done => style::paint_icon(ui, icons::CHECK, rect, 14.0, t.green),
        Status::Failed => style::paint_icon(ui, icons::CIRCLE_X, rect, 14.0, t.red),
        Status::Waiting => {
            ui.painter().circle_stroke(rect.center(), 4.0, egui::Stroke::new(1.0, t.dim));
        }
    }
}

/// What it does, did, or why it failed: one line, its Markdown marks taken off (`**file.py**` reads file.py).
fn line(agent: &Agent) -> String {
    let text = match agent.status {
        Status::Failed => agent.error.clone().unwrap_or_else(|| "failed".into()),
        Status::Done if !agent.said.is_empty() => agent.said.clone(),
        Status::Waiting => "waiting for the one before".into(),
        _ if !agent.doing.is_empty() => agent.doing.clone(),
        _ => agent.task.clone(),
    };
    unmark(text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default())
}

/// A line of Markdown as plain text: no heading or list mark, no emphasis or code marks.
fn unmark(line: &str) -> String {
    let line = line.trim().trim_start_matches('#').trim_start();
    let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line);
    line.replace("**", "").replace("__", "").replace('`', "").trim().to_owned()
}

/// The model's short name: its id without the provider.
/// A model as a chip says it: its id without its provider or Claude's prefix, and its version as one
/// (`anthropic/claude-sonnet-5-5` reads `sonnet-5.5`).
fn short_model(model: &str) -> String {
    let id = model.rsplit('/').next().unwrap_or(model);
    let id = id.strip_prefix("claude-").unwrap_or(id);
    // `…-5-5` at the end: a version written with a dash.
    let parts: Vec<&str> = id.rsplitn(3, '-').collect();
    match parts.as_slice() {
        [minor, major, rest] if is_number(minor) && is_number(major) && !rest.is_empty() => format!("{rest}-{major}.{minor}"),
        _ => id.to_owned(),
    }
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// One agent as a chip: its state, its name, its model in short. Under the pointer: what it does or did, and its cost.
fn chip(ui: &mut egui::Ui, agent: &Agent, open: bool, asks: bool) -> egui::Response {
    let t = style::theme(ui);
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let most = ui.max_rect().width() - 42.0;
    let name = style::faded(ui, &agent.name, body, t.fg, most.max(40.0));
    let model = agent.model.as_deref().map(short_model).unwrap_or_default();
    let model = ui.painter().layout_no_wrap(model, small, t.dim);
    let name_width = name.size().x.min(most.max(40.0));
    // A narrow pane: the model goes (its help says it), the name fades.
    let model = (model.size().x > 0.0 && name_width + 6.0 + model.size().x <= most).then_some(model);
    let gap = model.as_ref().map_or(0.0, |m| 6.0 + m.size().x);
    let width = 10.0 + 14.0 + 6.0 + name_width + gap + 12.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, CHIP_H), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, &agent.name));
    let lit = style::hover_fade(ui, &response, response.hovered());
    let fill = t.wash(0.05 + 0.04 * lit + if open { 0.05 } else { 0.0 });
    let r = style::radius(ui).min(8);
    ui.painter().rect_filled(rect, r, fill);
    let icon = egui::Rect::from_center_size(egui::pos2(rect.left() + 17.0, rect.center().y), egui::vec2(14.0, 14.0));
    state_icon_at(ui, icon, agent, asks);
    let x = icon.right() + 6.0;
    let base = rect.center().y - name.size().y / 2.0 + style::baseline(&name);
    ui.painter().galley(egui::pos2(x, base - style::baseline(&name)), name.clone(), t.fg);
    if let Some(model) = model {
        ui.painter().galley(egui::pos2(x + name_width + 6.0, base - style::baseline(&model)), model, t.dim);
    }
    style::focus_ring(ui, &response, rect);
    let mut tip = line(agent);
    let cost = money(agent.cost);
    if !cost.is_empty() {
        tip = if tip.is_empty() { cost } else { format!("{tip}\n{cost}") };
    }
    if tip.is_empty() { response } else { response.tip(tip) }
}

/// Unfolded: what it was asked, then its answer.
fn detail(ui: &mut egui::Ui, agent: &Agent) {
    let t = style::theme(ui);
    ui.indent("agent detail", |ui| {
        ui.add_space(2.0);
        if !agent.task.is_empty() {
            ui.label(RichText::new("Asked").small().color(t.dim));
            ui.label(&agent.task);
        }
        let answer = if agent.said.is_empty() { agent.error.clone().unwrap_or_default() } else { agent.said.clone() };
        if !answer.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(if agent.status == Status::Done { "Answered" } else { "Said last" }).small().color(t.dim));
            ui.label(answer);
        }
        let mut facts = vec![];
        if agent.turns > 0 {
            facts.push(pier::text::count(agent.turns as usize, "turn"));
        }
        if agent.context > 0 {
            facts.push(format!("{:.1}k tokens of context", agent.context as f64 / 1000.0));
        }
        if let Some(m) = &agent.model {
            facts.push(super::catalog::model_label(m)); // "claude-sonnet-5-5 · Anthropic (work)"
        }
        if !facts.is_empty() {
            ui.label(RichText::new(facts.join(" · ")).small().color(t.dim));
        }
        if let Some(w) = &agent.worktree {
            ui.add_space(4.0);
            worktree(ui, agent, w);
        }
        ui.add_space(4.0);
    });
}

/// An agent's worktree, as Pier knows it: what it changed (read on a thread), and what the user did with it.
#[derive(Default)]
struct Work {
    /// Shared: asked for at every frame, and a whole diff.
    changes: Option<std::sync::Arc<Result<AgentChanges, String>>>,
    reading: bool,
    read_at: Option<Instant>,
    /// Merging or discarding now.
    busy: bool,
    /// What merging or discarding gave: "Merged into main", "Discarded", or git's reason.
    outcome: Option<Result<String, String>>,
    /// Whether it is still on disk, and when that was looked at.
    on_disk: Option<(Instant, bool)>,
}

/// Whether the worktree is still there, looked at every two seconds rather than at every frame.
fn on_disk(w: &Worktree) -> bool {
    with_work(&w.path, |s| match s.on_disk {
        Some((at, there)) if at.elapsed() < Duration::from_secs(2) => there,
        _ => s.on_disk.insert((Instant::now(), w.path.exists())).1,
    })
}

static WORK: Mutex<Option<HashMap<PathBuf, Work>>> = Mutex::new(None);

fn with_work<R>(path: &std::path::Path, f: impl FnOnce(&mut Work) -> R) -> R {
    let mut all = WORK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(all.get_or_insert_with(HashMap::new).entry(path.to_path_buf()).or_default())
}

/// Reads what the agent changed, again every few seconds while shown (the user may edit there too).
fn read_changes(ctx: &egui::Context, w: &Worktree) {
    let due = with_work(&w.path, |s| {
        let stale = s.read_at.is_none_or(|t| t.elapsed() > Duration::from_secs(5));
        let due = !s.reading && !s.busy && !matches!(s.outcome, Some(Ok(_))) && stale;
        s.reading |= due;
        due
    });
    if !due {
        return;
    }
    let (ctx, w) = (ctx.clone(), w.clone());
    std::thread::spawn(move || {
        let changes = pier::git::agent_changes(&w);
        with_work(&w.path, |s| {
            s.changes = Some(std::sync::Arc::new(changes));
            s.reading = false;
            s.read_at = Some(Instant::now());
        });
        ctx.request_repaint();
    });
}

/// Merges or discards on a thread; `merge`: with this commit message.
fn act(ctx: &egui::Context, w: &Worktree, merge: Option<String>) {
    with_work(&w.path, |s| s.busy = true);
    let (ctx, w) = (ctx.clone(), w.clone());
    std::thread::spawn(move || {
        let outcome = match merge {
            Some(message) => pier::git::merge_agent(&w, &message),
            None => pier::git::discard_agent(&w).map(|()| "Discarded".to_owned()),
        };
        with_work(&w.path, |s| {
            s.busy = false;
            // A failed merge leaves the worktree as it was: its changes are read again.
            if outcome.is_err() {
                s.read_at = None;
            }
            s.outcome = Some(outcome);
        });
        ctx.request_repaint();
    });
}

/// The commit an agent's changes are merged as: its name and the first line of what it was asked.
fn commit_message(agent: &Agent) -> String {
    let first = agent.task.lines().find(|l| !l.trim().is_empty()).unwrap_or("its task").trim();
    let first: String =
        if first.chars().count() > 72 { format!("{}…", first.chars().take(71).collect::<String>()) } else { first.to_owned() };
    format!("{}: {first}", agent.name)
}

/// Its branch, the files it changed, and Changes, Merge, Discard once it is done.
fn worktree(ui: &mut egui::Ui, agent: &Agent, w: &Worktree) {
    let t = style::theme(ui);
    let small = |text: &str, color| RichText::new(text).small().color(color);
    let (outcome, busy) = with_work(&w.path, |s| (s.outcome.clone(), s.busy));
    let branch_line = |ui: &mut egui::Ui, note: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add(style::image(icons::GIT_BRANCH, 12.0).tint(t.dim));
            ui.label(small(&w.branch, t.fg));
            if !note.is_empty() {
                ui.label(small(note, t.dim));
            }
        });
    };
    if let Some(Ok(done)) = &outcome {
        branch_line(ui, "");
        ui.label(small(done, if done == "Discarded" { t.dim } else { t.green }));
        return;
    }
    if matches!(agent.status, Status::Running | Status::Waiting) {
        branch_line(ui, "· its own copy of the repository");
        return;
    }
    if !on_disk(w) {
        branch_line(ui, "· no longer on disk (merged or discarded)");
        return;
    }
    read_changes(ui.ctx(), w);
    let changes = with_work(&w.path, |s| s.changes.clone());
    let changes = changes.as_deref();
    let files = match changes {
        Some(Ok(c)) => c.files.len(),
        _ => 0,
    };
    let note = match changes {
        None => "· reading its changes…".to_owned(),
        Some(Err(e)) => format!("· {e}"),
        Some(Ok(_)) if files == 0 => "· no change".to_owned(),
        Some(Ok(_)) => format!("· {} changed", pier::text::count(files, "file")),
    };
    branch_line(ui, &note);
    ui.spacing_mut().item_spacing.y = 2.0;
    if let Some(Ok(c)) = changes {
        for (status, path) in c.files.iter().take(8) {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let color = match status.as_str() {
                    "A" => t.green,
                    "D" => t.red,
                    _ => t.yellow,
                };
                ui.label(RichText::new(status).small().strong().color(color));
                style::file_label(ui, path, egui::TextStyle::Small.resolve(ui.style()), t.fg);
            });
        }
        if c.files.len() > 8 {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.label(small(&format!("and {} more", c.files.len() - 8), t.dim));
            });
        }
    }
    let shown = egui::Id::NULL.with(("agent diff", &w.path));
    // Of this place alone: the right column may show the same agent, and a click here is no click there.
    let armed = ui.make_persistent_id(("agent discard", &w.path));
    let show_diff = ui.data(|d| d.get_temp::<bool>(shown)).unwrap_or(false);
    let discard_armed = ui.data(|d| d.get_temp::<bool>(armed)).unwrap_or(false);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!busy, |ui| {
            if files > 0 {
                if ui
                    .add(style::primary(ui, "Merge"))
                    .tip(format!("Commits its changes as \"{}\" and merges {} into your branch", commit_message(agent), w.branch))
                    .clicked()
                {
                    act(ui.ctx(), w, Some(commit_message(agent)));
                }
                if ui.selectable_label(show_diff, "Changes").clicked() {
                    ui.data_mut(|d| d.insert_temp(shown, !show_diff));
                }
            }
            let label = if discard_armed { "Discard? Click again" } else { "Discard" };
            let discard =
                ui.add(egui::Button::new(RichText::new(label).color(if discard_armed { t.red } else { t.dim })).frame_when_inactive(false));
            if discard.clicked() {
                if discard_armed {
                    act(ui.ctx(), w, None);
                }
                ui.data_mut(|d| d.insert_temp(armed, !discard_armed));
            } else if discard_armed && ui.input(|i| i.pointer.any_click()) {
                ui.data_mut(|d| d.insert_temp(armed, false));
            }
            if busy {
                style::spinning(ui, 12.0, t.dim);
            }
        });
    });
    if let Some(Err(e)) = &outcome {
        ui.label(small(e, t.red));
    }
    if show_diff && let Some(Ok(c)) = changes {
        ui.add_space(4.0);
        super::diff_view::show(ui, ("agent diff view", &w.path), &c.diff, 360.0);
    }
}

/// Details' section: the agents of this conversation, the latest call first, each with its model and cost.
pub fn section(tab: &Tab, ui: &mut egui::Ui) {
    let calls: Vec<&Call> = tab.t.entries().iter().rev().filter_map(|e| e.agents.as_deref()).collect();
    if calls.is_empty() {
        return;
    }
    let t = style::theme(ui);
    let all: Vec<&Agent> = calls.iter().flat_map(|c| c.agents.iter()).collect();
    let running = all.iter().filter(|a| a.status == Status::Running).count();
    // The conversation shows each agent's line already: here only while one works, or one's copy waits to be merged.
    let waiting = all.iter().any(|a| a.worktree.as_ref().is_some_and(on_disk));
    if running == 0 && !waiting {
        return;
    }
    let note = if running > 0 { format!("{} · {running} running", all.len()) } else { all.len().to_string() };
    super::info::section(ui, "Agents", &note, |ui| {
        // The latest call's agents, then a line for the earlier ones.
        let latest = calls[0];
        let asking = asking(tab);
        for agent in &latest.agents {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                state_icon(ui, agent, asking.contains(&agent.name));
                ui.label(RichText::new(&agent.name).color(t.fg));
                if let Some(m) = &agent.model {
                    let small = egui::TextStyle::Small.resolve(ui.style());
                    let tag = egui::TextFormat { background: t.wash(0.07), ..egui::TextFormat::simple(small, t.dim) };
                    let mut job = egui::text::LayoutJob::default();
                    job.append(&format!(" {} ", short_model(m)), 0.0, tag);
                    ui.label(job);
                }
            });
            let doing = line(agent);
            if agent.status == Status::Running && !doing.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    let small = egui::TextStyle::Small.resolve(ui.style());
                    let g = style::faded(ui, &doing, small, t.dim, ui.available_width());
                    ui.label(egui::WidgetText::Galley(g));
                });
            }
            if let Some(w) = &agent.worktree {
                ui.indent(("agent worktree", &w.path), |ui| worktree(ui, agent, w));
            }
        }
        let earlier: Vec<&Agent> = calls[1..].iter().flat_map(|c| c.agents.iter()).collect();
        if !earlier.is_empty() {
            let cost: f64 = earlier.iter().map(|a| a.cost).sum();
            let cost = money(cost);
            let cost = if cost.is_empty() { String::new() } else { format!(" · {cost}") };
            ui.label(RichText::new(format!("{} earlier in this conversation{cost}", earlier.len())).small().color(t.dim));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_titled_and_noted() {
        let agent = |name: &str, status| Agent {
            name: name.into(),
            task: String::new(),
            status,
            model: None,
            cost: 0.0,
            context: 0,
            turns: 0,
            doing: String::new(),
            said: String::new(),
            error: None,
            worktree: None,
            files: Vec::new(),
        };
        let call = Call { mode: Mode::Parallel, agents: vec![agent("scout", Status::Done), agent("worker", Status::Running)] };
        assert_eq!(title(Some(&call), None), "Pi called 2 agents");
        assert_eq!(note(&call), "· in parallel · 1 running");
        assert_eq!(title(None, None), "Pi is calling agents…");
        assert_eq!((money(0.0), money(0.004), money(0.123)), (String::new(), "<$0.01".into(), "$0.12".into()));
        assert_eq!(short_model("anthropic/claude-haiku-4-5"), "haiku-4.5");
        assert_eq!(short_model("openai/gpt-5.6-sol"), "gpt-5.6-sol");
        assert_eq!(short_model("deepseek-v4.1-flash"), "deepseek-v4.1-flash");
        let asked = Agent { task: "Fix the parser\nthen the tests".into(), ..agent("worker", Status::Done) };
        assert_eq!(commit_message(&asked), "worker: Fix the parser");
        assert_eq!(unmark("Done! I've created **goodbye.py** with `print`"), "Done! I've created goodbye.py with print");
        assert_eq!(unmark("## Files changed"), "Files changed");
    }
}
