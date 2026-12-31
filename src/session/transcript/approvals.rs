//! Tool approvals: the queue of confirm dialogs from Pier's extension, answered by the user, by expiry, or dropped. The
//! questions of other extensions wait in it too.

use super::{Kind, Transcript};
use crate::pi::protocol::Command;
use crate::session::diff;
use crate::session::journal::Record;
use crate::session::state::State;
use serde::Deserialize;
use std::time::{Duration, Instant};

/// Expire before Pi does, so an approval sent at the last second is never ignored by Pi while Pier shows it as granted.
const EXPIRY_MARGIN: Duration = Duration::from_secs(1);
/// A new approval at the front ignores clicks this long, so a double-click meant for the previous one cannot approve it.
pub const ARM_DELAY: Duration = Duration::from_millis(400);
/// Version of the structured message Pier's extension puts in the dialog.
pub(super) const ENVELOPE_VERSION: u32 = 1;

/// The structured dialog message of Pier's extension. Each part has its own field, so nothing in a command
/// (a fake warning line, a fake diff marker) can pass for something else.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    pier: u32,
    tool: String,
    #[serde(default)]
    path: Option<String>,
    detail: String,
    /// `None`: this tool's targets cannot be checked. Empty: checked, all inside the working folder.
    #[serde(default)]
    outside: Option<Vec<String>>,
    /// Shell targets are read from the command text: a hint, not a certainty.
    #[serde(default)]
    outside_guessed: bool,
    #[serde(default)]
    diff: Option<String>,
    #[serde(default)]
    risks: Vec<String>,
    #[serde(default)]
    packages: Vec<String>,
    #[serde(default)]
    allow_as: Option<String>,
    #[serde(default)]
    sites: Vec<String>,
    /// Pi asks Pier to sign in to a forge (its `pier_connect` tool).
    #[serde(default)]
    connect: Option<Connect>,
    /// One of Pier's agents asks, not the conversation's Pi: its name.
    #[serde(default)]
    agent: Option<String>,
}

/// What Pi asks to connect to, and why.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Connect {
    pub forge: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub reason: String,
}

/// What an extension's question takes for an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// One of these.
    Choice(Vec<String>),
    /// Words: `hint` in the empty field, `start` already written, on several `lines` or one.
    Words { hint: String, start: String, lines: bool },
}

/// A tool call waiting for the user's decision, or an extension's question (`ask`) for an answer.
#[derive(Debug, Clone)]
pub struct Approval {
    pub id: String,
    pub title: String,
    /// `Some`: a question, answered by `answer_with`; it is never allowed.
    pub ask: Option<Ask>,
    /// The tool, when Pier's extension asks (`None` for another extension's confirm dialog).
    pub tool: Option<String>,
    /// What the user reads to decide: the command, the path next to a diff, or all the arguments.
    pub message: String,
    /// Warning when a target lies outside the working folder.
    pub outside: Option<String>,
    /// Pier cannot tell where this tool acts (MCP and extension tools).
    pub unchecked: bool,
    /// The file a write or edit targets.
    pub path: Option<String>,
    /// Another pending approval targets the same file: this preview does not include its change.
    pub same_file_pending: bool,
    pub deadline: Option<Instant>,
    /// When it reached the front of the queue, i.e. when the user could first see it.
    pub front_since: Instant,
    /// Unified diff preview of a write or edit, computed by the extension before anything changes.
    pub diff: Option<String>,
    /// Why a shell command looks dangerous, one reason per pattern found (a hint, not a guarantee).
    pub risks: Vec<String>,
    /// What is known of each package a command installs, when nothing is wrong with it.
    pub packages: Vec<String>,
    /// What "always allow" would add to the allowlist; `None` when this command can never be allowlisted.
    pub allow_as: Option<String>,
    /// The sites a gesture in Pier's browser is on: the user may allow them. Empty: it asks each time.
    pub sites: Vec<String>,
    /// A sign-in Pi asks for: allowing it starts the sign-in in Pier.
    pub connect: Option<Connect>,
    /// The agent that asks (one Pi called), when it is not the conversation's Pi.
    pub agent: Option<String>,
}

fn outside_warning(targets: &[String], guessed: bool) -> String {
    let what = if guessed { "May touch files outside the project" } else { "Outside the project" };
    format!("{what}: {}", targets.join(", "))
}

/// A tool call in a line: a command as it is, a file's tool with its path, another tool by its name (its arguments are
/// on its step). `detail`: the command, the path, or all the arguments as JSON.
pub(super) fn call_in_words(tool: &str, detail: &str) -> String {
    let first = detail.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    match tool {
        "bash" | "powershell" if !first.is_empty() => first.to_owned(),
        "write" | "edit" => format!("{tool} {}", super::tool_summary(&format!("{tool} {detail}")).1),
        "make_document" if !first.is_empty() => format!("make {first}"),
        _ => tool.to_owned(),
    }
}

impl Transcript {
    /// A confirm dialog from Pi. `at`: when its line was read; the deadline counts from there, like Pi's own timer.
    /// Pier's extension sends a structured message; any other extension's text is shown as it is.
    pub(super) fn request_approval(&mut self, id: &str, title: &str, message: &str, timeout: Option<u64>, at: Instant) {
        let deadline = timeout.map(|ms| at + Duration::from_millis(ms).saturating_sub(EXPIRY_MARGIN));
        let env = serde_json::from_str::<Envelope>(message).ok().filter(|e| e.pier == ENVELOPE_VERSION);
        let connect = env.as_ref().and_then(|e| e.connect.clone()).filter(|_| env.as_ref().is_some_and(|e| e.tool == "pier_connect"));
        let agent = env.as_ref().and_then(|e| e.agent.clone()).filter(|a| !a.trim().is_empty());
        let sites = env.as_ref().map(|e| e.sites.clone()).unwrap_or_default();
        let packages = env.as_ref().map(|e| e.packages.clone()).unwrap_or_default();
        let (tool, message, outside, unchecked, path, diff, risks, allow_as) = match env {
            Some(e) => {
                let outside = e.outside.as_ref().filter(|t| !t.is_empty()).map(|t| outside_warning(t, e.outside_guessed));
                (Some(e.tool), e.detail, outside, e.outside.is_none(), e.path, e.diff, e.risks, e.allow_as)
            }
            None => (None, message.to_owned(), None, false, None, None, vec![], None),
        };
        // Bounded like an edit's patch: the extension already cuts at 3000 lines, another sender may not.
        let diff = diff.map(|d| diff::cap_lines(d, super::PATCH_MAX_LINES));
        // The journal keeps what was asked and how big the change is, not the diff (it can hold a file's old content).
        self.journal.push(Record::ApprovalRequested {
            id: id.to_owned(),
            title: title.to_owned(),
            detail: message.clone(),
            outside: outside.clone(),
            changes: diff.as_deref().map(diff::counts).map(|(added, removed)| format!("+{added} -{removed}")),
            risks: risks.clone(),
            timeout_ms: timeout,
        });
        let same_file_pending = path.is_some() && self.approvals.iter().any(|a| a.path == path);
        let front_since = Instant::now();
        self.approvals.push_back(Approval {
            id: id.to_owned(),
            title: title.to_owned(),
            ask: None,
            tool,
            message,
            outside,
            unchecked,
            path,
            same_file_pending,
            deadline,
            front_since,
            diff,
            risks,
            packages,
            allow_as,
            sites,
            connect,
            agent,
        });
        // Also outside a run (an extension command can ask): the tab waits on the user either way.
        if !matches!(self.state, State::Blocked | State::Crashed) {
            self.blocked_from = Some(self.state);
            self.state = State::Blocked;
        }
    }

    /// An extension's question, in the same queue.
    pub(super) fn request_answer(&mut self, id: &str, title: &str, ask: Ask, timeout: Option<u64>, at: Instant) {
        self.request_approval(id, title, "", timeout, at);
        if let Some(a) = self.approvals.back_mut() {
            a.ask = Some(ask);
        }
    }

    /// Answers question `id`, only if it is the one shown.
    pub fn answer_with(&mut self, id: &str, value: String) {
        if self.approvals.front().is_some_and(|a| a.id == id && a.ask.is_some()) {
            self.resolve(Command::answer_dialog(id, value), None, "Answered", "answered");
        }
    }

    /// Answers approval `id`, only if it is the one shown (the front of the queue). Returns whether it was answered.
    pub fn answer(&mut self, id: &str, approved: bool) -> bool {
        let Some(a) = self.approvals.front().filter(|a| a.id == id) else { return false };
        if a.ask.is_some() {
            self.resolve(Command::cancel_dialog(id), None, "Skipped", "refused");
        } else if approved {
            self.resolve(Command::confirm(id, true), Some("allowed by you"), "Allowed", "allowed");
        } else {
            self.resolve(Command::confirm(id, false), None, "Denied", "refused");
        }
        true
    }

    /// Allows the gestures in the browser that wait on sites the user `allowed`, without a card.
    pub(crate) fn pass_sites(&mut self, allowed: impl Fn(&str) -> bool) {
        while let Some(a) = self.approvals.front().filter(|a| !a.sites.is_empty() && a.sites.iter().all(|s| allowed(s))) {
            let command = Command::confirm(&a.id, true);
            self.resolve(command, Some("allowed site"), "Allowed", "allowed");
        }
    }

    /// Whether the shown approval has been on screen long enough to take a click.
    pub fn can_answer(&self, now: Instant) -> bool {
        self.approvals.front().is_some_and(|a| now >= a.front_since + ARM_DELAY)
    }

    /// Refuses the oldest approval once its deadline has passed (Pi refuses it on its side too).
    pub fn expire(&mut self, now: Instant) {
        let Some(a) = self.approvals.front().filter(|a| a.deadline.is_some_and(|d| now >= d)) else { return };
        let (command, verdict) = match a.ask {
            Some(_) => (Command::cancel_dialog(&a.id), "No answer in time"),
            None => (Command::confirm(&a.id, false), "Denied, no answer in time"),
        };
        self.resolve(command, None, verdict, "expired");
    }

    /// The entries since the last message, the newest first.
    fn this_run(&self) -> impl Iterator<Item = &super::Entry> {
        self.entries.iter().rev().take_while(|e| e.kind != Kind::User)
    }

    /// Whether Pi goes on without the user: at work, or some of its agents or tools are while an agent waits for an
    /// answer. (Pi itself asks for all its calls first, then runs them together: nothing runs while it waits.)
    pub fn works(&self) -> bool {
        let busy = |e: &super::Entry| match &e.agents {
            Some(call) => call.running(),
            None => usize::from(e.kind == Kind::Tool && e.ok.is_none()),
        };
        let agents_ask = || self.approvals.iter().all(|a| a.agent.is_some());
        self.state == State::Running
            || self.state == State::Blocked && agents_ask() && self.this_run().map(busy).sum::<usize>() > self.approvals.len()
    }

    /// Takes away what an agent asked before it ended (stopped, crashed): nobody waits for the answer, and it would hide
    /// the requests behind it.
    pub(super) fn drop_ended_agents(&mut self) {
        let going = |name: &str| {
            self.this_run().filter_map(|e| e.agents.as_ref()).flat_map(|c| &c.agents).any(|a| a.status.is_going() && a.name == name)
        };
        let ended: Vec<bool> = self.approvals.iter().map(|a| a.agent.as_deref().is_some_and(|name| !going(name))).collect();
        if !ended.contains(&true) {
            return;
        }
        let front = self.approvals.front().map(|a| a.id.clone());
        let mut ended = ended.into_iter();
        let (gone, kept) = std::mem::take(&mut self.approvals).into_iter().partition(|_| ended.next() == Some(true));
        self.approvals = gone;
        self.drop_approvals(true);
        self.approvals = kept;
        if self.approvals.front().map(|a| &a.id) != front.as_ref() {
            self.next_request();
        }
    }

    fn resolve(&mut self, command: Command, allowed: Option<&str>, verdict: &str, decision: &'static str) {
        let Some(a) = self.approvals.pop_front() else { return };
        self.outbox.push(command);
        self.journal.push(Record::ApprovalDecided { id: a.id.clone(), decision });
        // Allowed: a tag on its step, folded with it; only refusals stay in sight as a line.
        let tagged = allowed.zip(a.tool.as_deref()).is_some_and(|(by, tool)| self.tag_allowed(tool, by));
        if !tagged {
            // Another extension's dialog: the first line of its title.
            let what = match a.tool.as_deref() {
                Some(tool) => call_in_words(tool, &a.message),
                None => a.title.trim().lines().next().unwrap_or_default().to_owned(),
            };
            self.push(Kind::Notice, super::cap(format!("{verdict}: {what}")));
        }
        self.next_request();
    }

    /// The front of the queue has gone: the next one shows, or Pi goes on.
    fn next_request(&mut self) {
        match self.approvals.front_mut() {
            Some(next) => next.front_since = Instant::now(),
            None if self.state == State::Blocked => self.state = self.blocked_from.take().unwrap_or(State::Running),
            None => {}
        }
    }

    /// Cancels what a command asked outside a run: it has ended. What waits in a run stays.
    pub(super) fn drop_outside_run(&mut self) {
        if self.state == State::Blocked && self.blocked_from.is_some_and(|s| !s.is_running()) {
            self.drop_all_asked();
        }
    }

    /// Cancels all that waits for the user, who stops Pi: a dialog would hold Pi until it is answered.
    pub(crate) fn drop_all_asked(&mut self) {
        self.drop_approvals(true);
        self.next_request();
    }

    /// `answer_pi`: tell Pi too, in case some dialog still waits (not when Pi is gone).
    pub(super) fn drop_approvals(&mut self, answer_pi: bool) {
        for a in std::mem::take(&mut self.approvals) {
            if answer_pi {
                self.outbox.push(Command::cancel_dialog(&a.id));
            }
            self.journal.push(Record::ApprovalDecided { id: a.id, decision: "dropped" });
        }
    }
}
