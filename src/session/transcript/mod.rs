//! The transcript rebuilt from Pi's events (testable without a window). Tool approvals live in `approvals`.

mod approvals;

pub use approvals::{ARM_DELAY, Approval};

use super::diff;
use super::journal::Record;
use super::state::State;
use crate::pi::process::Incoming;
use crate::pi::protocol::{
    AssistantPart, ClearedQueue, Command, Event, ForkMessage, HistoryMessage, ImageContent, ModelInfo, PiCommand, Queued, Role,
    SessionStats, StateData, StreamEvent, UiRequest, patch_of,
};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

/// Status key set by Pier's approval extension once it is active in Pi.
pub const SUPERVISION_KEY: &str = "pier-supervision";
/// Permission modes of Pier's extension: the key `/pier-mode` takes, and the label it reports as its status.
pub const MODES: [(&str, &str); 3] = [("supervised", "Supervised"), ("accept-edits", "Accept edits"), ("plan", "Plan (read-only)")];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    User,
    Assistant,
    Thinking,
    /// A tool call: `name {arguments}`; its `ok` says how it ended.
    Tool,
    /// A tool's result line; it carries the edit's patch, if any.
    ToolResult,
    Notice,
    Error,
    /// The project's files saved at this point (`Entry::checkpoint`), with a Restore button.
    Checkpoint,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: Kind,
    pub text: String,
    /// For tool entries: the call id, linking a call to its result.
    pub tool_id: Option<String>,
    /// For a tool call: `Some(true)` once it ran fine, `Some(false)` if it failed or was refused.
    pub ok: Option<bool>,
    /// For an `edit` that ran: the exact unified patch Pi reports.
    pub diff: Option<String>,
    /// Lines added and removed in diff, counted once.
    pub diff_counts: (usize, usize),
    /// For a checkpoint entry: its id in the folder's checkpoint repository.
    pub checkpoint: Option<String>,
    /// For a checkpoint taken before a message: that message's text (what Fork pairs it by).
    pub before: Option<String>,
    /// For a tool call that needed a permission: who allowed it ("allowed by you", "allowlist", a mode's name).
    pub allowed: Option<String>,
    /// For a message of the user's: the images sent with it; for a tool's result: the pictures it gave Pi (a
    /// screenshot). Base64, shared, so copies of the entry stay cheap.
    pub images: Vec<std::sync::Arc<str>>,
    /// For a call of the agents Pi runs (`subagent`): them, as last reported. Shared, so copies stay cheap.
    pub agents: Option<std::sync::Arc<crate::session::agents::Call>>,
    /// The model that wrote an answer (`provider/id`), as Pi reports it.
    pub model: Option<String>,
    /// For a tool call once it is whole: what it acts on (`tool_summary`'s target), read once, so the views that go
    /// over every call at every frame do not parse its arguments again.
    pub target: Option<String>,
}

impl Entry {
    /// A call of the agents Pi runs: a card of its own, shown even in a folded run.
    pub fn is_agents(&self) -> bool {
        self.kind == Kind::Tool && self.text.split(' ').next() == Some(crate::session::agents::TOOL)
    }
}

impl Entry {
    pub fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            tool_id: None,
            ok: None,
            diff: None,
            diff_counts: (0, 0),
            checkpoint: None,
            before: None,
            allowed: None,
            images: vec![],
            agents: None,
            model: None,
            target: None,
        }
    }

    /// A tool call's name and target, as `tool_summary` reads them: kept from when the call was whole, else read now.
    pub fn tool_summary(&self) -> (&str, std::borrow::Cow<'_, str>) {
        match &self.target {
            Some(target) => (tool_name(&self.text), target.as_str().into()),
            None => {
                let (name, target) = tool_summary(&self.text);
                (name, target.into())
            }
        }
    }

    /// A tool call made whole: its text, and the target read from it once.
    /// Read before the text is cut: a written file's content comes before its path.
    fn set_call(&mut self, text: String) {
        self.target = Some(cap(tool_summary(&text).1));
        self.text = cap(text);
    }
}

/// Lines of an edit's patch kept for the whole session (the full patch stays in Pi's session file).
const PATCH_MAX_LINES: usize = 3000;
/// Tool call text kept for display; the full arguments (a whole written file) stay in Pi's session file.
const TOOL_TEXT_MAX: usize = 2000;

/// Stderr lines kept, and the length of one: an unreadable event is logged whole.
const STDERR_LINES: usize = 200;
const STDERR_LINE_MAX: usize = 2000;

/// A message the user wrote: its text and images.
pub(crate) type Written = (String, Vec<ImageContent>);

fn cap(text: String) -> String {
    crate::text::cap_bytes(text, TOOL_TEXT_MAX)
}

/// The state of one Pi session, rebuilt from its events. Outside the core it is read through the accessors below and
/// changed only through methods (here or on `Tab`); the queue draft is the one thing the UI edits, as a form.
#[derive(Default)]
pub struct Transcript {
    pub(crate) entries: Vec<Entry>,
    /// The model that wrote the last answer (`provider/id`): under Pier's Auto, the one it picked.
    pub answered_by: Option<String>,
    pub(crate) state: State,
    /// The last assistant message of the current run ended in error.
    run_failed: bool,
    /// Messages Pi has accepted but not yet read (steer / follow-up), from `queue_update`.
    pub(crate) queued: Vec<QueueItem>,
    /// Queued texts handed back by `clear_queue`, for the UI to put back in the editor.
    pub(crate) restored: Vec<String>,
    /// Images of a message handed back with its text in `restored` (Pi refused it, or exited before answering).
    pub(crate) restored_images: Vec<ImageContent>,
    /// Prompts sent and not yet answered, oldest first, by the id they left with (Pi may refuse the second before it
    /// accepts the first): what goes back to the editor if Pi refuses one; `None` for Pier's own (`/pier-mode`),
    /// which the user did not write.
    prompts_sent: VecDeque<(String, Option<Written>)>,
    /// Images of the messages waiting in Pi's queue: Pi gives back the texts alone.
    queued_images: Vec<Written>,
    /// Images of the message a fork starts from, for the editor once Pi has forked.
    pub(crate) fork_images: Vec<ImageContent>,
    /// The queue taken back from Pi to be edited; Pi reads none of it until it is sent back.
    pub(crate) queue_draft: Option<Vec<QueueItem>>,
    /// The next `clear_queue` answer is for editing, not for the editor.
    pub(crate) queue_edit_pending: bool,
    pub(crate) stderr: VecDeque<String>,
    /// Extension status lines (`setStatus`), keyed by statusKey.
    pub(crate) status: std::collections::BTreeMap<String, String>,
    /// Records the transcript needs sent back to Pi (dialog replies); the UI flushes them.
    pub(crate) outbox: Vec<Command>,
    /// Confirm dialogs waiting for the user, oldest first.
    pub(crate) approvals: VecDeque<Approval>,
    /// Pi's session file, from `get_state` (or the one being resumed): two Pi writing one file would corrupt it.
    pub(crate) session_file: Option<PathBuf>,
    /// A resumed or forked session's past messages are asked for and not here yet (the view says so meanwhile).
    pub awaiting_history: bool,
    /// Lines for the tab's journal file; the UI writes them out.
    pub(crate) journal: Vec<Record>,
    /// Current model and thinking level, from `get_state`.
    pub(crate) model: Option<ModelInfo>,
    pub(crate) thinking: Option<String>,
    /// Models Pi knows, from `get_available_models` (asked when the model menu opens).
    pub(crate) models: Vec<ModelInfo>,
    /// provider/id of each model in lowercase, for the menu's search.
    pub(crate) model_keys: Vec<String>,
    /// Pi has answered `get_available_models` at least once: an empty list then means no provider is set up.
    pub(crate) models_known: bool,
    /// Thinking levels the current model accepts.
    pub(crate) thinking_levels: Vec<String>,
    /// The session's display name, from `get_state` and `session_info_changed`.
    pub(crate) session_name: Option<String>,
    /// Cost and context usage, refreshed after each assistant message and each model change.
    pub(crate) stats: Option<SessionStats>,
    /// Pi's `/` commands (extensions, prompt templates, skills), from `get_commands`.
    pub(crate) commands: Vec<PiCommand>,
    /// User messages a fork can start from, from `get_fork_messages` (asked when the Fork menu opens).
    pub(crate) fork_messages: Vec<ForkMessage>,
    /// A fork just switched the session: the history about to load is the fork's, not a resume.
    forked: bool,
    /// Checkpoint entry kept across a fork (the undo point of a restore made for it), shown after the fork's history.
    carried: Option<Entry>,
    /// contentIndex -> entry index, for the assistant message being streamed.
    blocks: HashMap<u64, usize>,
    /// State to return to once the approval queue empties (an approval can arrive outside a run).
    blocked_from: Option<State>,
    /// When the current (or last) run started, for the Working clock.
    run_started: Option<Instant>,
    /// How long each finished run took, by the number of entries when it ended (its end).
    run_times: Vec<(usize, std::time::Duration)>,
}

/// Read-only view for the UI and the live tests.
impl Transcript {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn run_started(&self) -> Option<Instant> {
        self.run_started
    }
    /// How long the run that ended within entries `from..=to` took, if Pier saw it start and end.
    pub fn run_time(&self, from: usize, to: usize) -> Option<std::time::Duration> {
        self.run_times.iter().find(|(end, _)| (from..=to).contains(end)).map(|(_, d)| *d)
    }
    /// Messages Pi has accepted but not yet read.
    pub fn queued(&self) -> &[QueueItem] {
        &self.queued
    }
    /// Queued texts handed back by `clear_queue`, not yet put back in the editor.
    pub fn restored(&self) -> &[String] {
        &self.restored
    }
    pub fn queue_draft(&self) -> Option<&[QueueItem]> {
        self.queue_draft.as_deref()
    }
    /// The queue taken back for editing, to change in place before sending it back.
    pub fn queue_draft_mut(&mut self) -> Option<&mut Vec<QueueItem>> {
        self.queue_draft.as_mut()
    }
    pub fn queue_edit_pending(&self) -> bool {
        self.queue_edit_pending
    }
    pub fn stderr(&self) -> &VecDeque<String> {
        &self.stderr
    }
    pub fn status(&self) -> &std::collections::BTreeMap<String, String> {
        &self.status
    }
    pub fn approvals(&self) -> &VecDeque<Approval> {
        &self.approvals
    }
    pub fn session_file(&self) -> Option<&PathBuf> {
        self.session_file.as_ref()
    }
    /// Journal lines not written out yet.
    pub fn journal(&self) -> &[Record] {
        &self.journal
    }
    pub fn model(&self) -> Option<&ModelInfo> {
        self.model.as_ref()
    }
    pub fn thinking(&self) -> Option<&str> {
        self.thinking.as_deref()
    }
    pub fn models(&self) -> &[ModelInfo] {
        &self.models
    }
    pub fn models_known(&self) -> bool {
        self.models_known
    }
    pub fn model_keys(&self) -> &[String] {
        &self.model_keys
    }
    pub fn thinking_levels(&self) -> &[String] {
        &self.thinking_levels
    }
    pub fn session_name(&self) -> Option<&str> {
        self.session_name.as_deref()
    }
    pub fn stats(&self) -> Option<&SessionStats> {
        self.stats.as_ref()
    }
    pub fn commands(&self) -> &[PiCommand] {
        &self.commands
    }
    pub fn fork_messages(&self) -> &[ForkMessage] {
        &self.fork_messages
    }
    /// The replies to send to Pi; whoever drives Pi sends them.
    pub fn take_outbox(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.outbox)
    }
}

/// A tool call entry's tool name, its arguments left unread: cheap enough to ask of every call at every frame.
pub fn tool_name(text: &str) -> &str {
    text.split_once(' ').map_or(text, |(name, _)| name)
}

/// A tool call entry (`name {arguments}`, possibly cut) as one short line: the name, and what the call acts on (the
/// command, the path, the pattern), else its arguments on one line.
pub fn tool_summary(text: &str) -> (&str, String) {
    const KEYS: [&str; 5] = ["command", "path", "pattern", "query", "url"];
    let (name, args) = text.split_once(' ').unwrap_or((text, ""));
    let value: Option<serde_json::Value> = serde_json::from_str(args).ok();
    let target = match &value {
        Some(v) => KEYS.iter().find_map(|k| v.get(k)?.as_str().map(str::to_owned)),
        // Still being written (or cut at the cap): the first known field as far as it goes.
        None => KEYS.iter().find_map(|k| partial_field(args, k)),
    };
    let target = match target {
        Some(t) => t,
        // Half-written JSON with none of the known fields yet: nothing, rather than its first characters.
        None if value.is_none() && args.trim_start().starts_with('{') => String::new(),
        // Whole arguments with none of them (another tool): the arguments themselves.
        None => args.to_owned(),
    };
    (name, target.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The string value of `"key": "…"` in JSON that may stop anywhere, unescaped up to its closing quote or the end.
fn partial_field(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n' | 't' | 'r') => out.push(' '),
                Some(other) => out.push(other),
                None => break,
            },
            c => out.push(c),
        }
    }
    Some(out)
}

/// One request and what Pi did for it: entries `user..end`, the user's message first.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub user: usize,
    pub end: usize,
    /// The first step (thinking or tool), where the folded summary line goes.
    pub first_step: Option<usize>,
    pub summary: RunSummary,
}

/// What a run did, counted for its one-line summary.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunSummary {
    pub thought: usize,
    pub read: usize,
    pub edited: usize,
    pub wrote: usize,
    pub ran: usize,
    pub other: usize,
    pub failed: usize,
}

/// Thinking and tool lines: what folds away under a run's summary. Answers, notices and errors always show.
pub fn is_step(kind: Kind) -> bool {
    matches!(kind, Kind::Thinking | Kind::Tool | Kind::ToolResult)
}

/// The runs of a transcript, in order. Entries before the first user message (a resumed session's notice) belong to
/// none.
pub fn runs(entries: &[Entry]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if e.kind == Kind::User {
            runs.push(Run { user: i, end: i + 1, first_step: None, summary: RunSummary::default() });
            continue;
        }
        let Some(run) = runs.last_mut() else { continue };
        run.end = i + 1;
        if e.is_agents() {
            continue; // a card of its own, not a step under the run's summary
        }
        if is_step(e.kind) && e.kind != Kind::ToolResult {
            run.first_step.get_or_insert(i);
        }
        let s = &mut run.summary;
        match e.kind {
            Kind::Thinking => s.thought += 1,
            Kind::Tool => {
                match tool_name(&e.text) {
                    "read" => s.read += 1,
                    "edit" => s.edited += 1,
                    "write" => s.wrote += 1,
                    "bash" | "powershell" => s.ran += 1,
                    _ => s.other += 1,
                }
                s.failed += usize::from(e.ok == Some(false));
            }
            _ => {}
        }
    }
    runs
}

impl RunSummary {
    /// "Thought twice, read 2 files, ran 1 command, 1 failed"; empty when the run had no step.
    pub fn text(&self) -> String {
        let n = |count: usize, one: &str, many: &str| match count {
            0 => None,
            1 => Some(one.replace('#', "1")),
            c => Some(many.replace('#', &c.to_string())),
        };
        let thought = match self.thought {
            0 => None,
            1 => Some("thought once".to_owned()),
            2 => Some("thought twice".to_owned()),
            c => Some(format!("thought {c} times")),
        };
        let parts: Vec<String> = [
            thought,
            n(self.read, "read # file", "read # files"),
            n(self.edited, "edited #", "edited #"),
            n(self.wrote, "wrote #", "wrote #"),
            n(self.ran, "ran # command", "ran # commands"),
            n(self.other, "used # tool", "used # tools"),
            n(self.failed, "# failed", "# failed"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let text = parts.join(", ");
        let mut chars = text.chars();
        chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
    }
}

/// A tool step in words: "Read", "Ran", "Edited"…, or the tool's own name.
pub fn step_verb(tool: &str) -> &str {
    match tool {
        "read" => "Read",
        "write" => "Wrote",
        "edit" => "Edited",
        "bash" | "powershell" => "Ran",
        "grep" => "Searched",
        "find" => "Looked for",
        "ls" => "Listed",
        other => other,
    }
}

fn texts(steering: &[Queued], follow_up: &[Queued]) -> Vec<String> {
    steering.iter().chain(follow_up).map(Queued::text).collect()
}

/// A message waiting in Pi's queue.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub text: String,
    /// A follow-up (read when Pi is done), not a steer (read after the current tool calls).
    pub after: bool,
}

fn items(steering: &[Queued], follow_up: &[Queued]) -> Vec<QueueItem> {
    let steers = steering.iter().map(|q| QueueItem { text: q.text(), after: false });
    steers.chain(follow_up.iter().map(|q| QueueItem { text: q.text(), after: true })).collect()
}

impl Transcript {
    /// A line telling the user something went wrong.
    pub fn error(&mut self, text: impl Into<String>) {
        self.push(Kind::Error, text);
    }

    /// A line telling the user what happened.
    pub fn notice(&mut self, text: impl Into<String>) {
        self.push(Kind::Notice, text);
    }

    fn push(&mut self, kind: Kind, text: impl Into<String>) -> usize {
        self.entries.push(Entry::new(kind, text));
        self.entries.len() - 1
    }

    /// A prompt has left for Pi as `id`. `back`: the user's text and images, handed back if Pi refuses it; `None` for
    /// Pier's own.
    pub(crate) fn prompt_sent(&mut self, id: String, back: Option<Written>) {
        self.prompts_sent.push_back((id, back));
    }

    /// The prompt Pi answered (the oldest when the answer has no id).
    fn answered(&mut self, id: Option<&str>) -> Option<Written> {
        let at = id.map_or(Some(0), |id| self.prompts_sent.iter().position(|(sent, _)| sent == id))?;
        self.prompts_sent.remove(at)?.1
    }

    /// A message of the user's has left and Pi has not said yet what it does with it: its run may be about to start.
    pub(crate) fn unanswered(&self) -> bool {
        self.prompts_sent.iter().any(|(_, back)| back.is_some())
    }

    /// Puts a message the user wrote back in the editor (`restored`); false when there is none (Pier's own).
    pub(crate) fn give_back(&mut self, sent: Option<Written>) -> bool {
        let Some((text, images)) = sent else { return false };
        if !text.is_empty() {
            self.restored.push(text); // an image alone has no text: no empty line in the editor
        }
        self.restored_images.extend(images);
        true
    }

    /// True only once Pier's approval extension has reported in; until then tools may run unasked.
    pub fn supervised(&self) -> bool {
        self.status.contains_key(SUPERVISION_KEY)
    }

    pub fn apply(&mut self, msg: Incoming) {
        match msg {
            Incoming::Event(ev, at) => self.apply_event_at(&ev, at),
            Incoming::Stderr(line) => {
                self.stderr.push_back(crate::text::cap_bytes(line, STDERR_LINE_MAX));
                if self.stderr.len() > STDERR_LINES {
                    self.stderr.pop_front();
                }
            }
            Incoming::Exited => {
                self.state = State::Crashed;
                self.drop_approvals(false);
                // Its agents went with it: none works any more.
                for call in self.entries.iter_mut().filter_map(|e| e.agents.as_mut()) {
                    if call.agents.iter().any(|a| a.status.is_going()) {
                        for a in std::sync::Arc::make_mut(call).agents.iter_mut().filter(|a| a.status.is_going()) {
                            a.status = crate::session::agents::Status::Failed;
                            a.error.get_or_insert_with(|| "Pi exited".into());
                        }
                    }
                }
                self.journal.push(Record::PiExited);
                self.push(Kind::Error, "The Pi process exited.");
                // Never answered: most likely never read. Back to the editor rather than lost.
                // Every one is given back: no `any`, which would stop at the first.
                // What waited in Pi's queue died with it, unread.
                let mut back = !self.queued.is_empty();
                self.restored.extend(self.queued.drain(..).map(|q| q.text));
                self.restored_images.extend(self.queued_images.drain(..).flat_map(|(_, images)| images));
                for (_, sent) in std::mem::take(&mut self.prompts_sent) {
                    back |= self.give_back(sent);
                }
                if back {
                    self.push(Kind::Notice, "Messages Pi had not read are back in the editor.");
                }
            }
        }
    }

    pub fn apply_event(&mut self, ev: &Event) {
        self.apply_event_at(ev, Instant::now());
    }

    /// `at`: when Pi's line was read; dialog deadlines count from there, like Pi's own timer.
    pub fn apply_event_at(&mut self, ev: &Event, at: Instant) {
        if *ev == Event::AgentStart {
            self.run_failed = false;
            // Pi starts again by itself after an error or a compaction: still the same run.
            if !self.state.is_running() {
                self.run_started = Some(at);
            }
            self.journal.push(Record::RunStarted);
        }
        self.state = self.state.on_event(ev, self.run_failed);
        if matches!(ev, Event::AgentSettled { .. }) {
            // Pi no longer waits on these (abort or its own timeout); answering them later would be meaningless.
            self.drop_approvals(true);
            self.blocked_from = None;
            let outcome = match self.state {
                State::Stopped => "stopped",
                State::Failed => "failed",
                _ => "completed",
            };
            self.journal.push(Record::RunEnded { outcome });
            if let Some(start) = self.run_started {
                self.run_times.push((self.entries.len(), at.saturating_duration_since(start)));
            }
            if self.queued.is_empty() {
                self.queued_images.clear(); // nothing waits any more
            }
            // Something may have switched the session file meanwhile; the "already open" guard needs the current one.
            self.outbox.extend([Command::GetState, Command::GetSessionStats]);
        }
        match ev {
            Event::AgentSettled { aborted: true } => {
                self.push(Kind::Notice, "Run stopped.");
            }
            Event::MessageStart { message } => match message.role {
                // User messages appear when Pi actually reads them, so a queued steer shows up at the right place.
                Role::User => {
                    let i = self.push(Kind::User, message.content.text());
                    self.entries[i].images = message.content.images();
                    // Read: its images wait no more. By the text (Pi adds a line to it when it makes a picture smaller), or
                    // by the picture when Pi rewrote the text (a template).
                    let read = &self.entries[i];
                    let same = |(text, images): &Written| {
                        let words = read.text.strip_prefix(text.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with("\n\n["));
                        !read.images.is_empty() && (words || images.first().zip(read.images.first()).is_some_and(|(a, b)| a.data == **b))
                    };
                    if let Some(k) = self.queued_images.iter().position(same) {
                        self.queued_images.remove(k);
                    }
                }
                Role::Assistant => self.blocks.clear(),
                Role::Other => {}
            },
            Event::MessageUpdate { assistant_message_event } => self.apply_stream(assistant_message_event),
            // Each finished answer moves the context gauge, even in the middle of a long run.
            Event::MessageEnd { message } if message.role == Role::Assistant && !message.is_error() => {
                self.outbox.push(Command::GetSessionStats);
                if let Some(by) = message.written_by() {
                    // The answer it wrote, if this message wrote one (not a call to tools alone).
                    let user = self.entries.iter().rposition(|e| e.kind == Kind::User).unwrap_or(0);
                    if let Some(e) = self.entries[user..].iter_mut().rev().find(|e| e.kind == Kind::Assistant) {
                        e.model.get_or_insert_with(|| by.clone());
                    }
                    self.answered_by = Some(by);
                }
            }
            Event::MessageEnd { message } if message.is_error() => {
                self.run_failed = true;
                let err = message.error_message.as_deref().unwrap_or("provider error");
                self.push(Kind::Error, err);
            }
            Event::ToolExecutionUpdate { tool_call_id, tool_name, partial_result: Some(r) }
                if tool_name == crate::session::agents::TOOL =>
            {
                self.set_agents(tool_call_id.as_deref(), &r.details);
            }
            Event::ToolExecutionEnd { tool_call_id, tool_name, is_error, result } => {
                if tool_name == crate::session::agents::TOOL
                    && let Some(r) = result
                {
                    self.set_agents(tool_call_id.as_deref(), &r.details);
                }
                let patch = result.as_ref().and_then(|r| patch_of(&r.details));
                let images = result.as_ref().map(|r| r.content.images()).unwrap_or_default();
                self.tool_result(tool_call_id.as_deref(), tool_name, *is_error, patch, images);
            }
            Event::QueueUpdate { steering, follow_up } => self.queued = items(steering, follow_up),
            Event::AutoRetryStart { attempt } => {
                self.push(Kind::Notice, format!("Retry {attempt}…"));
            }
            Event::Response { id, command, success: false, error, .. } => {
                if command == "clear_queue" {
                    self.queue_edit_pending = false; // or Edit queue stays disabled, and the next Stop goes astray
                }
                let err = error.as_deref().unwrap_or("failed");
                self.push(Kind::Error, format!("{command}: {err}"));
                // The editor was emptied when it left: a refused message comes back instead of being lost.
                if command == "prompt"
                    && let Some(sent) = self.answered(id.as_deref())
                    && self.give_back(Some(sent))
                {
                    self.push(Kind::Notice, "Not sent: your message is back in the editor.");
                }
            }
            Event::Response { id, command, data, .. } if command == "prompt" => {
                // Accepted. Put in the queue: its images are kept until Pi reads it, or it is taken back.
                if let Some((text, images)) = self.answered(id.as_deref())
                    && data["disposition"] == "queued"
                    && !images.is_empty()
                {
                    self.queued_images.push((text, images));
                }
            }
            Event::Response { command, data, .. } if command == "clear_queue" => {
                let q: ClearedQueue = serde_json::from_value(data.clone()).unwrap_or_default();
                let images = std::mem::take(&mut self.queued_images);
                if std::mem::take(&mut self.queue_edit_pending) {
                    let taken = items(&q.steering, &q.follow_up);
                    if taken.is_empty() {
                        self.push(Kind::Notice, "Nothing left to edit: Pi had already read the queue.");
                    } else {
                        self.queue_draft.get_or_insert_default().extend(taken);
                    }
                } else {
                    // Appended: a second Stop's empty answer must not erase what the first one gave back.
                    self.restored.extend(texts(&q.steering, &q.follow_up));
                    self.restored_images.extend(images.into_iter().flat_map(|(_, images)| images));
                }
            }
            Event::Response { command, data, .. } if command == "get_state" => {
                let s: StateData = serde_json::from_value(data.clone()).unwrap_or_default();
                if let Some(f) = s.session_file.map(PathBuf::from)
                    && self.session_file.as_ref() != Some(&f)
                {
                    self.journal.push(Record::SessionFile { path: f.clone() });
                    self.session_file = Some(f);
                }
                self.model = s.model.or(self.model.take());
                self.thinking = s.thinking_level.or(self.thinking.take());
                self.session_name = s.session_name; // absent means no name: not "keep the old one"
            }
            Event::Response { command, data, .. } if command == "get_available_models" => {
                self.models = serde_json::from_value(data["models"].clone()).unwrap_or_default();
                self.models.sort_by_key(ModelInfo::key);
                self.model_keys = self.models.iter().map(|m| m.key().to_lowercase()).collect();
                self.models_known = true;
            }
            Event::Response { command, data, .. } if command == "get_available_thinking_levels" => {
                self.thinking_levels = serde_json::from_value(data["levels"].clone()).unwrap_or_default();
            }
            Event::Response { command, .. } if command == "set_model" || command == "set_thinking_level" => {
                // Pi may clamp the thinking level and the context window changes: read both back.
                self.outbox.extend([Command::GetState, Command::GetAvailableThinkingLevels, Command::GetSessionStats]);
            }
            Event::Response { command, .. } if command == "set_session_name" => self.outbox.push(Command::GetState),
            Event::Response { command, data, .. } if command == "get_commands" => {
                self.commands = serde_json::from_value(data["commands"].clone()).unwrap_or_default();
                self.commands.sort_by(|a, b| a.name.cmp(&b.name));
            }
            Event::Response { command, data, .. } if command == "get_session_stats" => {
                self.stats = serde_json::from_value(data.clone()).ok();
            }
            Event::Response { command, data, .. } if command == "get_fork_messages" => {
                self.fork_messages = serde_json::from_value(data["messages"].clone()).unwrap_or_default();
            }
            Event::Response { command, data, .. } if command == "fork" => self.forked_to(data),
            Event::ThinkingLevelChanged { level } => self.thinking = Some(level.clone()),
            Event::SessionInfoChanged { name } => self.session_name = name.clone(),
            Event::Response { command, data, .. } if command == "get_messages" => self.load_history(&data["messages"]),
            Event::ExtensionUiRequest(req) => match req {
                // Dialogs block Pi until answered.
                UiRequest::Confirm { id, title, message, timeout } => self.request_approval(id, title, message, *timeout, at),
                // shortcut: other dialogs are refused (fail-closed), add them when an extension Pier relies on needs them.
                UiRequest::Select { id, title } | UiRequest::Input { id, title } | UiRequest::Editor { id, title } => {
                    self.push(Kind::Notice, format!("Dialog \"{title}\" denied (type not handled by Pier)."));
                    self.outbox.push(Command::cancel_dialog(id));
                }
                UiRequest::SetStatus { status_key, status_text } => {
                    match status_text {
                        Some(text) => self.status.insert(status_key.clone(), text.clone()),
                        None => self.status.remove(status_key),
                    };
                }
                UiRequest::Notify { message } => self.notified(message),
                UiRequest::Other => {}
            },
            _ => {}
        }
    }

    /// Shows a resumed session's past messages, in the same entry kinds as a live run.
    fn load_history(&mut self, messages: &serde_json::Value) {
        self.awaiting_history = false;
        let list = messages.as_array().map(Vec::as_slice).unwrap_or_default();
        for raw in list {
            match <HistoryMessage as serde::Deserialize>::deserialize(raw) {
                Ok(HistoryMessage::User { content }) => {
                    let i = self.push(Kind::User, content.text());
                    self.entries[i].images = content.images();
                }
                Ok(HistoryMessage::Assistant { content, stop_reason, error_message }) => {
                    for part in content {
                        match part {
                            AssistantPart::Text { text } => self.push(Kind::Assistant, text),
                            AssistantPart::Thinking { thinking } => self.push(Kind::Thinking, thinking),
                            AssistantPart::ToolCall { id, name, arguments } => {
                                let i = self.push(Kind::Tool, String::new());
                                self.entries[i].set_call(format!("{name} {arguments}"));
                                self.entries[i].tool_id = id;
                                i
                            }
                            AssistantPart::Other => continue,
                        };
                    }
                    if stop_reason.as_deref() == Some("error") {
                        self.push(Kind::Error, error_message.unwrap_or_else(|| "provider error".into()));
                    }
                }
                Ok(HistoryMessage::ToolResult { tool_call_id, tool_name, is_error, details, content }) => {
                    if tool_name == crate::session::agents::TOOL {
                        self.set_agents(tool_call_id.as_deref(), &details);
                    }
                    self.tool_result(tool_call_id.as_deref(), &tool_name, is_error, patch_of(&details), content.images());
                }
                Ok(HistoryMessage::Other) => {}
                Err(e) => {
                    self.push(Kind::Notice, format!("Unreadable history message ({e})."));
                }
            }
        }
        if std::mem::take(&mut self.forked) {
            self.push(Kind::Notice, "Forked: a new session goes on from here; the original is in Resume.");
            self.entries.extend(self.carried.take());
        } else if !list.is_empty() {
            self.push(Kind::Notice, "Session resumed.");
        }
    }

    /// A notification: a decision Pier's extension took without asking (a permission mode), or plain text.
    fn notified(&mut self, message: &str) {
        #[derive(serde::Deserialize)]
        struct Auto {
            pier: u32,
            auto: String,
            tool: String,
            detail: String,
            mode: String,
            /// One of the agents Pi called decided it, not the conversation's Pi.
            #[serde(default)]
            agent: Option<String>,
        }
        match serde_json::from_str::<Auto>(message) {
            Ok(a) if a.pier == approvals::ENVELOPE_VERSION && (a.auto == "allowed" || a.auto == "denied") => {
                // Allowed: a tag on its step, folded with it. Refused, or no step to put it on: a line of its own.
                // An agent's allowed step is its own business (its card shows it); a refusal is said, with its name.
                let tagged = a.auto == "allowed" && (a.agent.is_some() || self.tag_allowed(&a.tool, &a.mode.to_lowercase()));
                if !tagged {
                    let first = a.detail.lines().next().unwrap_or_default();
                    let who = a.agent.as_deref().map(|n| format!("{n}: ")).unwrap_or_default();
                    self.push(Kind::Notice, cap(format!("{who}{} {first} → {} ({})", a.tool, a.auto, a.mode)));
                }
                let decision = if a.auto == "allowed" { "auto-allowed" } else { "auto-denied" };
                self.journal.push(Record::AutoDecided { tool: a.tool, detail: a.detail, decision, mode: a.mode });
            }
            _ => {
                self.push(Kind::Notice, message);
            }
        }
    }

    /// Marks the oldest step of this run calling `tool` that is still under way and not yet marked as allowed by
    /// `who`; false when there is none (Pi asks before the call runs, so it is normally there).
    pub(super) fn tag_allowed(&mut self, tool: &str, who: &str) -> bool {
        let start = self.entries.iter().rposition(|e| e.kind == Kind::User).map_or(0, |i| i + 1);
        let step = self.entries[start..]
            .iter_mut()
            .find(|e| e.kind == Kind::Tool && e.ok.is_none() && e.allowed.is_none() && e.text.split(' ').next() == Some(tool));
        match step {
            Some(e) => {
                e.allowed = Some(who.to_owned());
                true
            }
            None => false,
        }
    }

    /// Pi switched to a fork: the transcript starts over from the fork's history, and the message it was forked
    /// from goes back to the editor, to be edited and sent again.
    fn forked_to(&mut self, data: &serde_json::Value) {
        let images = std::mem::take(&mut self.fork_images);
        if data["cancelled"].as_bool() == Some(true) {
            self.push(Kind::Notice, "Fork cancelled by an extension.");
            return;
        }
        self.journal.push(Record::Forked { from: self.session_file.clone() });
        // Files restored for this fork keep their undo point; only notices, no conversation, may follow it.
        let last = self
            .entries
            .iter()
            .rposition(|e| matches!(e.kind, Kind::Checkpoint | Kind::User | Kind::Assistant | Kind::Tool | Kind::ToolResult));
        self.carried = last.filter(|&i| self.entries[i].kind == Kind::Checkpoint).map(|i| self.entries[i].clone());
        self.entries.clear();
        self.run_times.clear();
        self.blocks.clear();
        self.queued.clear();
        self.queued_images.clear();
        self.restored_images.extend(images);
        self.fork_messages.clear();
        self.stats = None;
        self.forked = true;
        if let Some(text) = data["text"].as_str().filter(|t| !t.is_empty()) {
            self.restored.push(text.to_owned());
        }
        self.outbox.extend([Command::GetState, Command::GetMessages, Command::GetSessionStats]);
    }

    /// The agents of a `subagent` call, onto its step.
    fn set_agents(&mut self, id: Option<&str>, details: &serde_json::Value) {
        let Some(call) = crate::session::agents::Call::from_details(details) else { return };
        if let Some(e) = self.entries.iter_mut().rev().find(|e| e.kind == Kind::Tool && id.is_some() && e.tool_id.as_deref() == id) {
            e.agents = Some(std::sync::Arc::new(call));
        }
    }

    /// A tool finished: marks its call entry and adds a result line tagged with the call id.
    /// An edit's exact patch goes on the result line, where the transcript shows it.
    fn tool_result(&mut self, id: Option<&str>, tool_name: &str, is_error: bool, patch: Option<String>, images: Vec<std::sync::Arc<str>>) {
        if let Some(id) = id
            && let Some(call) = self.entries.iter_mut().rev().find(|e| e.tool_id.as_deref() == Some(id) && e.ok.is_none())
        {
            call.ok = Some(!is_error);
        }
        let status = if is_error { "error" } else { "ok" };
        let i = self.push(Kind::ToolResult, format!("{tool_name} → {status}"));
        self.entries[i].tool_id = id.map(str::to_owned);
        self.entries[i].ok = Some(!is_error);
        let patch = patch.map(|p| diff::cap_lines(p, PATCH_MAX_LINES));
        self.entries[i].diff_counts = patch.as_deref().map(diff::counts).unwrap_or_default();
        self.entries[i].diff = patch;
        self.entries[i].images = images;
    }

    fn apply_stream(&mut self, e: &StreamEvent) {
        match e {
            StreamEvent::TextStart { content_index } => {
                let i = self.push(Kind::Assistant, "");
                self.blocks.insert(*content_index, i);
            }
            StreamEvent::ThinkingStart { content_index } => {
                let i = self.push(Kind::Thinking, "");
                self.blocks.insert(*content_index, i);
            }
            StreamEvent::ToolcallStart { content_index, id, tool_name } => {
                let i = self.push(Kind::Tool, format!("{} ", tool_name.as_deref().unwrap_or("?")));
                self.entries[i].tool_id = id.clone();
                self.blocks.insert(*content_index, i);
            }
            StreamEvent::TextDelta { content_index, delta } | StreamEvent::ThinkingDelta { content_index, delta } => {
                if let Some(&i) = self.blocks.get(content_index) {
                    self.entries[i].text.push_str(delta);
                }
            }
            StreamEvent::ToolcallDelta { content_index, delta } => {
                if let Some(&i) = self.blocks.get(content_index)
                    && self.entries[i].text.len() <= TOOL_TEXT_MAX
                {
                    self.entries[i].text.push_str(delta);
                }
            }
            StreamEvent::TextEnd { content_index, content } | StreamEvent::ThinkingEnd { content_index, content } => {
                if let (Some(&i), Some(c)) = (self.blocks.get(content_index), content) {
                    self.entries[i].text = c.clone();
                }
            }
            StreamEvent::ToolcallEnd { content_index, tool_call } => {
                if let Some(&i) = self.blocks.get(content_index) {
                    self.entries[i].set_call(format!("{} {}", tool_call.name, tool_call.arguments));
                }
            }
            StreamEvent::Other => {}
        }
    }
}

#[cfg(test)]
mod tests;
