//! One tab: a Pi process, its transcript, and what goes through it (messages, checkpoints, forks, approvals).

pub mod check;
mod checkpoints;

use crate::attach::Image;
use crate::checkpoint::{Done, Job, Worker};
use crate::complete;
use crate::pi::process::Process;
use crate::pi::protocol::{Command, ModelInfo, StreamingBehavior};
use crate::presets::Preset;
use crate::session::journal::{self, Journal, Record};
use crate::session::state::State;
use crate::session::transcript::{COMPACT, Entry, Kind, MODES, Transcript};
use checkpoints::Checkpoints;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Longer titles are cut without "…": the list and the tabs fade them out where they end.
const TITLE_CHARS: usize = 80;
/// Text of the checkpoint taken before a message (the Fork menu pairs them by it).
const BEFORE_MESSAGE: &str = "Files before this message";
/// Sent in place of the last message when Pi had done part of it before it failed.
const CARRY_ON: &str = "Carry on with the request above.";
/// Longer names are cut: they are labels, not notes.
pub const NAME_MAX: usize = 80;

/// What a new tab starts from.
pub enum Launch<'a> {
    New,
    /// New, with the model (`provider/id`) and thinking level chosen on the New conversation page.
    With {
        model: Option<&'a str>,
        thinking: Option<&'a str>,
    },
    /// A saved Pi session file to reopen, with its history.
    Resume(&'a Path),
    /// A saved session copied into a new one in this tab's folder, with its history (it goes on elsewhere).
    Fork(&'a Path),
    Preset(&'a Preset),
}

/// Tab ids are never reused, so per-tab UI state (scroll, unfolded sections) never leaks to another tab.
static NEXT_TAB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_tab_id() -> u64 {
    NEXT_TAB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// "Fork from here" on a message: its text and how many of the same come after it (what Pi's list is matched by), the
/// checkpoint to put the files back to, and its images.
struct Edit {
    text: String,
    after: usize,
    checkpoint: Option<String>,
    images: Vec<crate::pi::protocol::ImageContent>,
}

/// One session: a `pi --mode rpc` process, its transcript and its editor text.
pub struct Tab {
    /// Unique for the life of Pier; keys the tab's UI state.
    pub id: u64,
    /// The sites where Pi clicks and types without asking, in this conversation while it is open.
    pub sites: std::collections::HashSet<String>,
    /// A resumed or forked conversation's title, last write and size, read from its file: shown while it opens.
    pub opening: Option<(String, std::time::SystemTime, u64)>,
    proc: Option<Process>,
    /// Keeps the conversation from being opened in another Pier window; after `proc`: let go once Pi has stopped.
    held: Option<(PathBuf, std::fs::File)>,
    pub t: Transcript,
    /// Editor text; a cleared steer comes back here.
    pub input: String,
    /// Preset name, shown until the first prompt gives a title.
    label: Option<String>,
    /// `None` once it failed; the failure is shown in the transcript.
    journal: Option<Journal>,
    /// Where Pi works: outside-folder warnings and its saved sessions depend on it.
    pub folder: PathBuf,
    /// State when last checked, to notice the changes that need the user.
    pub(super) seen: State,
    /// Its run ended while the user looked elsewhere.
    pub unread: bool,
    /// When its state last changed, for the list.
    pub changed: Option<std::time::SystemTime>,
    /// Saves and restores the folder's files, off the UI thread. `None` without a Pi.
    pub(super) checkpoints: Option<Checkpoints>,
    /// The search for the message that broke the project, until it is closed.
    pub finding: Option<crate::find::Search>,
    /// The project's check after Pi's changes.
    pub check: check::Check,
    /// Wakes the window: something new to show.
    wake: Arc<std::sync::Mutex<dyn Fn() + Send>>,
    /// Another tab on the same folder is running or sending: restoring here would change files under its feet.
    pub folder_busy_elsewhere: bool,
    /// Messages waiting for their checkpoint; each goes to Pi once its files are saved.
    waiting: VecDeque<Command>,
    /// Checkpoints still to come for messages Stop took back.
    orphan_snapshots: usize,
    /// The last `@` query and its matches, so typing elsewhere does not filter 20 000 paths each frame.
    file_matches: Option<(String, Vec<String>, usize)>,
    /// The checkpoint before the run under way, or before the last one (true: it is over).
    ran_from: Option<(String, bool)>,
    restoring: bool,
    /// A fork (entry id) to send once its files are restored.
    fork_after_restore: Option<String>,
    /// Images to send with the next message.
    pub images: Vec<Image>,
    /// Files and folders added to the next message (the + menu): shown as chips, named to Pi as `@path` at the
    /// start of the message when it is sent.
    pub attached: Vec<crate::attach::Attached>,
    /// The project's files, for `@` mentions; reread each time a new mention starts.
    files: Vec<String>,
    files_asked: bool,
    /// A message waiting in Pi's queue carries images (editing the queue would lose them).
    pub queued_images: bool,
    /// Send the editor text as soon as Pier's approval extension reports in (a message typed before Pi was up).
    pub send_when_ready: bool,
    /// A permission mode (a `MODES` key) to switch to as soon as the extension reports in.
    pub start_mode: Option<String>,
    /// Pi has quit and the user wants it back: `Workspace::reopen` takes it from here.
    pub reopen: bool,
    /// When it was last on screen, or at work.
    pub used: Instant,
    /// Its Pi was stopped to free its memory, or is about to be: nothing else changes. `wake_up` starts another.
    asleep: Option<std::thread::JoinHandle<()>>,
    /// What there was to tell Pi meanwhile (a new name).
    pub(super) late: Vec<Command>,
    /// An Edit waiting for Pi's list of messages.
    edit_pending: Option<Edit>,
    /// Images on their way to the next message.
    pub preparing: crate::attach::Preparing,
    /// Since when Stop was asked for, the run not over yet: Pi would read a new message only to drop it.
    stopping: Option<Instant>,
    /// The session file as Pi names it and its canonical form, resolved once per change rather than per frame.
    pub(super) canonical_session: Option<(PathBuf, PathBuf)>,
    /// When a session file not written yet was last looked for: once a second, not at every frame.
    canonical_tried: Option<Instant>,
}

impl Tab {
    /// `folder`: where Pi works, unless a preset names its own. `wake`: called when Pi sends something.
    /// `worker`: the checkpoint worker of the folder the tab ends up in.
    pub(super) fn new(
        pi_args: &[String],
        folder: &Path,
        launch: Launch,
        wake: impl Fn() + Send + Clone + 'static,
        worker: impl FnOnce(&Path) -> Arc<Worker>,
    ) -> Self {
        let mut t = Transcript::default();
        let mut args: Vec<OsString> = pi_args.iter().map(OsString::from).collect();
        let (mut cwd, mut label) = (folder, None);
        match launch {
            Launch::New => {}
            Launch::With { model, thinking } => {
                if let Some(m) = model {
                    args.extend(["--model".into(), m.into()]);
                }
                if let Some(level) = thinking {
                    args.extend(["--thinking".into(), level.into()]);
                }
            }
            Launch::Resume(path) => {
                args.extend(["--session".into(), path.as_os_str().to_owned()]); // as is: non-UTF-8 paths survive
                t.session_file = Some(path.to_path_buf()); // listed as open before get_state answers
            }
            Launch::Fork(path) => {
                args.extend(["--fork".into(), path.as_os_str().to_owned()]);
            }
            Launch::Preset(p) => {
                args.extend(p.args().into_iter().map(OsString::from));
                cwd = p.cwd.as_deref().unwrap_or(folder);
                label = Some(p.name.clone());
            }
        }
        let opening = match launch {
            Launch::Resume(path) | Launch::Fork(path) => crate::pi::sessions::about(path),
            _ => None,
        };
        let resumed = matches!(launch, Launch::Resume(_));
        let forked = matches!(launch, Launch::Fork(_));
        let folder = cwd.to_path_buf();
        t.journal.push(Record::TabOpened {
            preset: label.clone(),
            resumed: resumed.then(|| t.session_file.clone()).flatten(),
            cwd: folder.clone(),
        });
        let mut held = None;
        if let Launch::Resume(path) = launch
            && let Ok(file) = std::fs::canonicalize(path)
        {
            match crate::pi::sessions::hold(&crate::pi::sessions::holds(), &file) {
                Ok(hold) => held = Some((file, hold)),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Self::elsewhere(&folder, opening, t),
                Err(e) => t.error(format!("Other Pier windows cannot see that this conversation is open here: {e}")),
            }
        }
        let proc = Process::spawn_in(&args, Some(cwd), wake.clone()).map_err(|e| t.error(format!("Cannot start Pi: {e}"))).ok();
        if proc.is_none() {
            t.state = State::Crashed;
        }
        let journal = Journal::create(&journal::dir())
            .map_err(|e| t.error(format!("Pier cannot write its log of requests: {e}. The conversation is not affected.")))
            .ok();
        let seen = t.state;
        let checkpoints = proc.is_some().then(|| Checkpoints::new(worker(&folder)));
        let mut tab = Self {
            id: next_tab_id(),
            opening,
            proc,
            held,
            t,
            input: String::new(),
            label: label.take(),
            journal,
            folder,
            seen,
            unread: false,
            changed: None,
            checkpoints,
            finding: None,
            check: Default::default(),
            wake: Arc::new(std::sync::Mutex::new(wake)),
            folder_busy_elsewhere: false,
            waiting: VecDeque::new(),
            orphan_snapshots: 0,
            file_matches: None,
            ran_from: None,
            sites: Default::default(),
            restoring: false,
            fork_after_restore: None,
            images: vec![],
            attached: vec![],
            files: vec![],
            files_asked: false,
            queued_images: false,
            send_when_ready: false,
            start_mode: None,
            reopen: false,
            used: Instant::now(),
            asleep: None,
            late: vec![],
            edit_pending: None,
            preparing: Default::default(),
            stopping: None,
            canonical_session: None,
            canonical_tried: None,
        };
        tab.send(Command::GetState);
        tab.send(Command::GetAvailableThinkingLevels);
        tab.send(Command::GetSessionStats);
        tab.send(Command::GetCommands);
        if resumed || forked {
            tab.t.awaiting_history = true;
            tab.send(Command::GetEntries);
        }
        tab
    }

    /// Stops what is left of its Pi, and frees the conversation to be opened again.
    // shortcut: a Pi that closed its output but still runs holds the window up to 3 s, wait elsewhere if that is met.
    pub(super) fn let_go(&mut self) {
        self.proc = None;
        self.held = None;
    }

    /// Its Pi is stopped, to free its memory, when that loses nothing: idle, its conversation saved in a file of its own,
    /// nothing under way nor left running by a command. The conversation stays as it is on screen.
    pub(super) fn sleep(&mut self) {
        // A preset gave its Pi instructions the conversation's file does not have.
        let saved = self.canonical_file().is_some() && self.held.is_some() && self.label.is_none();
        let quiet = !self.t.awaiting_history && self.t.approvals.is_empty() && self.t.queued.is_empty() && self.t.queue_draft.is_none();
        let still = !self.busy() && !self.checking() && self.finding.is_none() && self.edit_pending.is_none() && !self.send_when_ready;
        let Some(mode) = self.mode().and_then(|label| MODES.iter().find(|m| m.1 == label)).map(|m| m.0) else { return };
        let gone = self.t.state == State::Crashed || self.proc.as_ref().is_none_or(Process::left_something);
        if !(saved && quiet && still && self.start_mode.is_none()) || gone {
            return;
        }
        // The next Pi starts supervised, as any: the mode is set again once it says so.
        self.start_mode = Some(mode.to_owned()).filter(|m| m != MODES[0].0);
        self.t.status.clear();
        let proc = self.proc.take();
        crate::diag::info(crate::diag::Source::Pier, format!("Pi stopped to free its memory: {} is not in use", self.folder.display()));
        self.asleep = Some(std::thread::spawn(move || drop(proc)));
    }

    /// Starts a Pi again for a conversation put to sleep, once the last one has let go of its file.
    pub(super) fn wake_up(&mut self, pi_args: &[String]) {
        let Some(file) = self.t.session_file.clone() else { return };
        if self.asleep.take_if(|stopping| stopping.is_finished()).is_none() {
            return;
        }
        let mut args: Vec<OsString> = pi_args.iter().map(OsString::from).collect();
        args.extend(["--session".into(), file.into_os_string()]);
        let wake = Arc::clone(&self.wake);
        match Process::spawn_in(&args, Some(&self.folder), move || super::lock(&wake)()) {
            Ok(proc) => self.proc = Some(proc),
            Err(e) => {
                self.t.error(format!("Cannot start Pi: {e}"));
                self.t.state = State::Crashed;
                return;
            }
        }
        for cmd in [Command::GetState, Command::GetAvailableThinkingLevels, Command::GetSessionStats, Command::GetCommands] {
            self.send(cmd);
        }
        for cmd in std::mem::take(&mut self.late) {
            self.send(cmd);
        }
    }

    pub fn asleep(&self) -> bool {
        self.asleep.is_some()
    }

    /// Takes the place of `old`, a tab whose Pi has quit: its panes, and what was being written there. Its restore points
    /// come back with the history (`keep_checkpoints`).
    pub(super) fn take_over(&mut self, old: &mut Tab) {
        self.id = old.id;
        self.input = std::mem::take(&mut old.input);
        self.images = std::mem::take(&mut old.images);
        self.attached = std::mem::take(&mut old.attached);
        self.preparing = std::mem::take(&mut old.preparing);
        self.t.take_over(&mut old.t);
    }

    /// A conversation another Pier window has open: said, and no Pi started on it.
    fn elsewhere(folder: &Path, opening: Option<(String, std::time::SystemTime, u64)>, mut t: Transcript) -> Self {
        t.session_file = None; // not open here: it can be asked for again
        t.state = State::Crashed;
        t.error("This conversation is open in another Pier window. Go on there, or close it there and open it here again.");
        let mut tab = Self::offline("");
        (tab.opening, tab.t, tab.seen, tab.folder) = (opening, t, State::Crashed, folder.into());
        tab
    }

    /// Its session file as the saved list spells it.
    pub fn canonical_file(&self) -> Option<&PathBuf> {
        self.canonical_session.as_ref().map(|(_, c)| c)
    }

    /// The conversation's name, else the first prompt, so tabs can be told apart.
    pub fn title(&self) -> String {
        if let Some(name) = &self.t.session_name {
            return name.chars().take(TITLE_CHARS).collect();
        }
        let Some(first) = self.t.entries.iter().find(|e| e.kind == Kind::User) else {
            // Its history on its way: the title its file gives.
            if let Some((title, ..)) = &self.opening {
                return title.clone();
            }
            return self.label.clone().unwrap_or_else(|| "New conversation".into());
        };
        crate::attach::titled(&first.text).lines().next().unwrap_or_default().chars().take(TITLE_CHARS).collect()
    }

    /// Runs every frame for every tab, visible or not: background sessions keep streaming, answering and expiring.
    pub(super) fn update(&mut self, now: Instant) {
        // Before Pi's events: a message's checkpoint is done before the message reaches Pi, so it shows first.
        let finished: Vec<Done> = self.checkpoints.iter().flat_map(|w| w.done.try_iter()).collect();
        for done in finished {
            self.checkpoint_done(done);
        }
        if let Some(p) = &self.proc {
            while let Ok(msg) = p.rx.try_recv() {
                self.t.apply(msg);
            }
        }
        self.pass_sites();
        self.keep_checkpoints();
        if self.edit_pending.is_some() {
            self.edit_ready();
        }
        // The mode chosen on the New conversation page, once the extension is up: before the first message.
        if self.mode().is_some()
            && let Some(mode) = self.start_mode.take()
        {
            self.set_mode(&mode);
        }
        while let Some(image) = self.preparing.ready() {
            // The user sees why, and sends without the picture if they want.
            self.send_when_ready &= image.is_ok();
            self.attach(image);
        }
        if self.send_when_ready && self.mode().is_some() && self.preparing.left() == 0 {
            self.send_when_ready = false;
            self.submit();
        }
        self.stopping = self.stopping.filter(|_| self.t.state.is_running());
        self.t.expire(now);
        if self.t.session_file.as_ref() != self.canonical_session.as_ref().map(|(raw, _)| raw)
            && self.canonical_tried.is_none_or(|at| now.saturating_duration_since(at).as_secs() >= 1)
        {
            self.canonical_tried = Some(now);
            self.canonical_session = self.t.session_file.as_ref().and_then(|p| Some((p.clone(), std::fs::canonicalize(p).ok()?)));
            // Pi writes a fork's file at its first message: until then, the original is free all the same.
            if self.canonical_session.is_none() && self.t.session_file.is_some() {
                self.held = None;
            }
            // The conversation this tab writes from now on (a new one, or a fork). The one resumed is held already.
            if let Some((_, file)) = self.canonical_session.as_ref().filter(|_| self.proc.is_some())
                && self.held.as_ref().is_none_or(|(held, _)| held != file)
            {
                self.held = crate::pi::sessions::hold(&crate::pi::sessions::holds(), file).ok().map(|hold| (file.clone(), hold));
            }
        }
        if !self.run_going() {
            self.queued_images = false; // the run is over: nothing waits in Pi's queue any more
        }
        let mut films = vec![];
        if !self.t.restored.is_empty() {
            let mut back = std::mem::take(&mut self.t.restored);
            // Its pictures are a film's again. Of several messages, whose picture is whose is not known: their text says it.
            if let [only] = &mut back[..] {
                let (words, of) = crate::film::unsaid(only);
                (*only, films) = (words.to_owned(), of);
            }
            let back = back.join("\n");
            self.input = if self.input.is_empty() { back } else { format!("{back}\n{}", self.input) };
        }
        // A refused message's images come back with it (their file names were not kept).
        for (i, content) in std::mem::take(&mut self.t.restored_images).into_iter().enumerate() {
            let bytes = content.data.len() / 4 * 3; // base64: about the file's size
            let film = films.iter().find(|(at, _)| *at == i).map(|(_, moment)| moment.clone());
            let name = film.as_ref().map_or_else(|| "image (not sent)".into(), crate::film::Moment::name);
            self.images.push(Image { name, bytes, content, thumb: None, film });
        }
    }

    /// Sends queued replies to Pi and writes queued journal lines.
    pub(super) fn flush(&mut self) {
        for reply in std::mem::take(&mut self.t.outbox) {
            self.send(reply);
        }
        let records = std::mem::take(&mut self.t.journal);
        if let Some(j) = &mut self.journal
            && let Err(e) = records.iter().try_for_each(|r| j.write(r))
        {
            self.t.error(format!("Pier cannot write its log of requests: {e}. The conversation is not affected."));
            self.journal = None;
        }
    }

    fn send(&mut self, cmd: Command) {
        if self.asleep.is_some() {
            self.late.push(cmd);
            return;
        }
        self.send_as(cmd, true);
    }

    /// `users`: a prompt is the user's message, handed back to the editor if it cannot leave or Pi refuses it;
    /// false for Pier's own prompts (`/pier-mode`).
    fn send_as(&mut self, cmd: Command, users: bool) {
        let sent = match self.proc.as_mut() {
            // Its pipe still takes a line for a moment after Pi has gone, and nobody would read it.
            Some(_) if self.t.state == State::Crashed && matches!(cmd, Command::Prompt { .. } | Command::Compact { .. }) => {
                Err("Pi has quit".into())
            }
            Some(p) => p.send(&cmd).map_err(|e| e.to_string()),
            None => Err("Pi is not running".to_owned()),
        };
        // `Some(back)` for any prompt (Pi answers each one, Pier's own too); `back` is what the editor would get.
        let prompt = match cmd {
            Command::Prompt { message, images, .. } => Some(users.then_some((message, images))),
            _ => None,
        };
        match (sent, prompt) {
            (Err(e), prompt) => {
                self.t.summarising = false;
                self.t.error(format!("Cannot send: {e}"));
                if self.t.give_back(prompt.flatten()) {
                    self.t.notice("Your message is back in the message box.");
                }
            }
            (Ok(id), Some(back)) => self.t.prompt_sent(id, back),
            (Ok(_), None) => {}
        }
    }

    /// Its Pi was started and has quit (not a conversation another window has).
    pub fn pi_quit(&self) -> bool {
        self.proc.is_some() && self.t.state == State::Crashed
    }

    /// Pi finished steps for the last message: given the same order again, it might do them twice.
    pub fn work_done(&self) -> bool {
        self.t.entries.iter().rev().take_while(|e| e.kind != Kind::User).any(|e| e.kind == Kind::Tool && e.ok == Some(true))
    }

    /// After a failure: sends the last message again, its text and images, or asks Pi to carry on when it had done part
    /// of it. What the editor holds stays there.
    pub fn retry(&mut self) {
        if self.busy() {
            return;
        }
        let Some(last) = self.t.entries.iter().rev().find(|e| e.kind == Kind::User) else { return };
        let (text, images) = if self.work_done() { (CARRY_ON.to_owned(), vec![]) } else { (last.text.clone(), contents(last)) };
        let images: Vec<Image> = images
            .into_iter()
            .map(|content| Image { name: "image".into(), bytes: content.data.len() / 4 * 3, content, thumb: None, film: None })
            .collect();
        let draft =
            (std::mem::replace(&mut self.input, text), std::mem::take(&mut self.attached), std::mem::replace(&mut self.images, images));
        self.send_input(false);
        (self.input, self.attached, self.images) = draft;
    }

    /// Sends the editor text: a prompt, or a steer while a run is going.
    /// Refused until Pier's approval extension has reported in: without it, tools would run unasked.
    pub fn submit(&mut self) {
        self.send_input(false);
    }

    /// Like `submit`, but while a run is going the message waits until Pi is done (a follow-up), not a steer.
    pub fn queue_after(&mut self) {
        self.send_input(true);
    }

    /// Whether a run is going or about to start (a message waits for its checkpoint, or for Pi's answer: Pi may first
    /// shorten a long conversation, and refuses a second prompt meanwhile unless told how to queue it).
    pub fn run_going(&self) -> bool {
        self.t.state.is_running() || !self.waiting.is_empty() || self.t.unanswered() || self.t.summarising
    }

    /// Asks Pi to go on from a summary of the conversation. `focus`: what it must keep, when not empty.
    pub fn compact(&mut self, focus: &str) {
        if self.busy() {
            self.t.error("No summary made: wait until Pi is done."); // it would stop the run
            return;
        }
        self.t.summarising = true;
        let focus = focus.trim();
        self.send(Command::Compact { custom_instructions: (!focus.is_empty()).then(|| focus.to_owned()) });
    }

    /// The words after `/compact`, when that is what `text` asks and the command is Pi's own.
    fn compact_asked<'a>(&self, text: &'a str) -> Option<&'a str> {
        let focus = text.strip_prefix('/')?.strip_prefix(COMPACT)?;
        (self.t.compact_is_pis() && (focus.is_empty() || focus.starts_with(char::is_whitespace))).then_some(focus)
    }

    /// Sends a prompt once its checkpoint is taken (directly when there are no checkpoints).
    fn dispatch(&mut self, prompt: Command) {
        match &self.checkpoints {
            Some(w) if w.send(Job::Snapshot) => self.waiting.push_back(prompt),
            _ => self.send(prompt),
        }
    }

    /// The words of the next message: the files added, then what was typed.
    fn words(&self) -> String {
        let typed = self.input.trim();
        // The files and folders added, named first, as Pi reads mentions.
        let named: Vec<String> = self.attached.iter().map(crate::attach::Attached::mention).collect();
        match (named.is_empty(), typed.is_empty()) {
            (true, _) => typed.to_owned(),
            (false, true) => named.join(" "),
            (false, false) => format!("{}\n\n{typed}", named.join(" ")),
        }
    }

    /// `text`, then where the pictures of a film come from: last, so the conversation keeps the user's words for its title.
    fn with_films(&self, text: String) -> String {
        match crate::film::said(&self.images) {
            Some(films) if text.is_empty() => films,
            // The space ends a command's name: Pi would read it on to the first one, inside the line on the film.
            Some(films) => format!("{text} \n\n{films}"),
            None => text,
        }
    }

    fn send_input(&mut self, after: bool) {
        let text = self.words();
        if text.is_empty() && self.images.is_empty() {
            return;
        }
        if !self.t.supervised() {
            self.t.error("Not sent: Pi is not ready yet.");
            return;
        }
        if let Some(focus) = self.compact_asked(&text).map(str::to_owned) {
            if !self.busy() {
                self.input.clear();
            }
            self.compact(&focus);
            return;
        }
        if self.t.summarising {
            self.t.error("Not sent yet: Pi is making a summary. Send again when it is done.");
            return;
        }
        if self.preparing.talking() {
            self.t.error("Not sent yet: a dictation is going on. Click the microphone to end it.");
            return;
        }
        if self.preparing.left() > 0 {
            self.t.error("Not sent yet: an image is still being prepared. Send again in a moment.");
            return;
        }
        if self.stopping.is_some_and(|since| since.elapsed().as_secs() < 10) {
            self.t.error("Not sent yet: Pi is still stopping. Send again in a moment.");
            return;
        }
        if let Some(m) = self.t.model.as_ref().filter(|m| !self.images.is_empty() && !m.takes_images()) {
            let msg = format!("Not sent: {} does not read images. Remove them or pick another model.", m.key());
            self.t.error(msg);
            return;
        }
        let text = self.with_films(text);
        // While a run is going (or about to), Pi requires a streamingBehavior; steer lands after the current turn.
        let behavior = self.run_going().then_some(if after { StreamingBehavior::FollowUp } else { StreamingBehavior::Steer });
        let images: Vec<_> = std::mem::take(&mut self.images).into_iter().map(|i| i.content).collect();
        // Editing the queue gives back text only: remember that a waiting message carries images.
        self.queued_images |= behavior.is_some() && !images.is_empty();
        self.check.user_wrote();
        self.dispatch(Command::Prompt { message: text, streaming_behavior: behavior, images });
        self.input.clear();
        self.attached.clear();
    }

    /// The permission mode Pier's extension reports (its label), once supervised.
    pub fn mode(&self) -> Option<&str> {
        self.t.status.get(crate::session::transcript::SUPERVISION_KEY).map(String::as_str)
    }

    /// Asks Pier's extension to switch mode (a `MODES` key). Runs at once, even during a run, and never reaches the
    /// model; the status shows the new mode once the extension has applied it.
    pub fn set_mode(&mut self, key: &str) {
        self.send_as(Command::prompt(format!("/pier-mode {key}"), None), false);
    }

    /// Takes the waiting messages back from Pi to edit them (Pi reads none of them meanwhile).
    pub fn edit_queue(&mut self) {
        if self.t.queued.is_empty() || self.t.queue_edit_pending {
            return;
        }
        self.t.queue_edit_pending = true;
        self.queued_images = false; // they are lost from here on; the warning was shown before the click
        self.send(Command::ClearQueue);
    }

    /// Sends the edited queue back in order, dropping empty messages; if the run ended, the first starts a new run.
    pub fn send_queue_back(&mut self) {
        let Some(draft) = self.t.queue_draft.take() else { return };
        if !self.t.supervised() {
            self.t.queue_draft = Some(draft);
            self.t.error("Not sent: Pi is not ready yet.");
            return;
        }
        self.check.user_wrote();
        for item in draft.into_iter().filter(|i| !i.text.trim().is_empty()) {
            let behavior = self.run_going().then_some(if item.after { StreamingBehavior::FollowUp } else { StreamingBehavior::Steer });
            self.dispatch(Command::prompt(item.text.trim(), behavior));
        }
    }

    /// Drops the messages taken back for editing: Pi never reads them.
    pub fn discard_queue(&mut self) {
        self.t.queue_draft = None;
    }

    /// While the editor ends with `@partial`: matching project files (the first `max`) and how many match in all.
    /// The file list is asked for once per mention, so files created meanwhile show up next time.
    pub fn file_suggestions(&mut self, max: usize) -> Option<(Vec<String>, usize)> {
        let Some(query) = complete::mention_query(&self.input) else {
            // Mention over: the list (up to 20 000 paths) is freed and read again at the next `@`.
            self.files_asked = false;
            self.files = Vec::new();
            self.file_matches = None;
            return None;
        };
        if !self.files_asked {
            self.files_asked = true;
            if let Some(w) = &self.checkpoints {
                w.send(Job::ListFiles);
            }
        }
        if self.file_matches.as_ref().is_none_or(|(q, ..)| q != query) {
            let found = complete::files(&self.files, query);
            let first = found.iter().take(max).map(|s| s.to_string()).collect();
            self.file_matches = Some((query.to_owned(), first, found.len()));
        }
        self.file_matches.as_ref().map(|(_, first, total)| (first.clone(), *total))
    }

    /// Replaces the trailing `@partial` with the picked file.
    pub fn mention(&mut self, path: &str) {
        self.input = complete::insert_mention(&self.input, path);
    }

    /// Adds an image to the next message; a refused one is said in the transcript.
    pub fn attach(&mut self, image: Result<Image, String>) {
        match image {
            Ok(i) => self.images.push(i),
            Err(e) => self.t.error(format!("Image not attached: {e}")),
        }
    }

    /// Prepares an image (read, encode) on its own thread; it joins the next message when ready.
    pub fn attach_later(&mut self, prepare: impl FnOnce() -> Result<Image, String> + Send + 'static) {
        self.preparing.add(prepare);
    }

    /// Adds files and folders to the next message: pictures go with it, the rest is named to Pi.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if crate::attach::is_picture(&path) {
                self.attach_later(move || Image::from_file(&path));
            } else {
                self.attached.push(crate::attach::Attached::new(&path, &self.folder, path.is_dir()));
            }
        }
    }

    /// Something beside its words waits in the message box: pictures, files.
    pub fn has_additions(&self) -> bool {
        !self.images.is_empty() || !self.attached.is_empty() || self.preparing.left() > 0
    }

    /// The message box as it would be if this conversation stopped now: the messages taken back from Pi's queue and those
    /// Pi has not read come before what is being written.
    pub fn unsent(&self) -> Cow<'_, str> {
        let waiting = self.waiting.iter().filter_map(|c| match c {
            Command::Prompt { message, .. } => Some(message.as_str()),
            _ => None,
        });
        let taken_back = self.t.queue_draft().unwrap_or_default().iter().map(|q| q.text.as_str());
        let mut texts: Vec<&str> = taken_back.chain(self.t.unread()).chain(waiting).filter(|t| !t.is_empty()).collect();
        if texts.is_empty() {
            return Cow::Borrowed(&self.input);
        }
        texts.extend((!self.input.is_empty()).then_some(self.input.as_str()));
        Cow::Owned(texts.join("\n"))
    }

    /// A message Pi has not read carries images.
    pub(super) fn unread_images(&self) -> bool {
        self.t.unread_images() || self.waiting.iter().any(|c| matches!(c, Command::Prompt { images, .. } if !images.is_empty()))
    }

    /// The folder's files are being put back as they were.
    pub fn restoring(&self) -> bool {
        self.restoring
    }

    /// Images still being prepared: the UI keeps repainting until they arrive.
    pub fn preparing_images(&self) -> usize {
        self.preparing.left()
    }

    /// A run is going, or a message, a restore or a fork is on its way.
    pub fn busy(&self) -> bool {
        self.run_going() || self.restoring || self.fork_after_restore.is_some()
    }

    /// Answers the approval the user saw (by id), if it is still the one shown.
    pub fn approve(&mut self, id: &str, allowed: bool) {
        // Pi asked to sign in to a forge: allowed, Pier starts the sign-in; Pi's tool waits for the account.
        let connect = self.t.approvals.front().filter(|a| a.id == id).and_then(|a| a.connect.clone());
        if self.t.answer(id, allowed)
            && allowed
            && let Some(c) = connect
            && let Some(forge) = crate::forge::Forge::from_key(&c.forge)
        {
            let reason = if c.reason.trim().is_empty() { "Pi asked to sign in".to_owned() } else { c.reason };
            crate::forge::start_sign_in(forge, &c.host, Some(reason));
        }
    }

    /// Answers the extension's question the user saw (by id), if it is still the one shown.
    pub fn answer(&mut self, id: &str, value: String) {
        self.t.answer_with(id, value);
    }

    /// Allows the shown approval and adds what its command was offered as to the allowlist, so it runs without
    /// asking next time. Only the extension's own proposal is added, never a text from elsewhere.
    pub fn approve_always(&mut self, id: &str) {
        let entry = self.t.approvals.front().filter(|a| a.id == id).and_then(|a| a.allow_as.clone());
        if let Some(entry) = entry
            && let Err(e) = crate::allowlist::add(&crate::allowlist::path(), &entry)
        {
            self.t.error(format!("\"{entry}\" was not added to the allowed commands: {e}"));
        }
        self.approve(id, true);
    }

    /// Allows the shown gesture in the browser, and those to come on its sites: in this conversation, `always`, or on
    /// every site (`all`). Only the sites the extension itself said.
    pub fn approve_sites(&mut self, id: &str, always: bool, all: bool) {
        let Some(sites) = self.t.approvals.front().filter(|a| a.id == id && !a.sites.is_empty()).map(|a| a.sites.clone()) else { return };
        if always || all {
            let kept = crate::sites::change(&crate::sites::path(), |known| {
                known.all |= all;
                known.sites.extend(sites.iter().filter(|_| !all).cloned());
            });
            if let Err(e) = kept {
                self.t.error(format!("{} was not added to the allowed sites: {e}", sites.join(", ")));
            }
        }
        self.sites.extend(sites);
        self.approve(id, true);
        self.pass_sites();
    }

    /// The gestures that wait on sites already allowed go on.
    fn pass_sites(&mut self) {
        if self.t.approvals.front().is_some_and(|a| !a.sites.is_empty()) {
            let known = crate::sites::current().unwrap_or_default();
            self.t.pass_sites(|s| known.all || known.sites.iter().any(|k| k == s) || self.sites.contains(s));
        }
    }

    /// Asks Pi for its model list (the model menu shows it).
    pub fn refresh_models(&mut self) {
        self.send(Command::GetAvailableModels);
    }

    pub fn set_model(&mut self, m: &ModelInfo) {
        self.send(Command::SetModel { provider: m.provider.clone(), model_id: m.id.clone() });
    }

    pub fn set_thinking(&mut self, level: &str) {
        self.send(Command::SetThinkingLevel { level: level.to_owned() });
    }

    /// Names the session (blank names are ignored); Pi keeps it in the session file, so the sidebar shows it.
    pub fn rename(&mut self, name: &str) {
        let name: String = name.trim().chars().take(NAME_MAX).collect();
        if !name.is_empty() {
            self.send(Command::SetSessionName { name });
        }
    }

    /// Like Pi's Esc: take queued messages back (they return to the editor), then abort.
    pub fn stop(&mut self) {
        self.t.journal.push(Record::StopRequested);
        // Told to Pi after the abort below: a call refused before it would be one more thing for Pi to answer.
        self.t.drop_all_asked();
        self.stopping = self.t.state.is_running().then(Instant::now);
        // Messages still waiting for a checkpoint come back to the editor too, or they would start a new run after Stop;
        // their images with them.
        let mut held = Vec::new();
        for c in self.waiting.drain(..) {
            if let Command::Prompt { message, images, .. } = c {
                self.t.restored_images.extend(images);
                held.push(message);
            }
        }
        // Their checkpoints still come back, in order: they must not take the next message's place.
        self.orphan_snapshots += held.len();
        self.t.restored.extend(held);
        self.send(Command::ClearQueue);
        self.send(Command::Abort);
    }

    /// Restore points, for what tests and interface previews draw: ids, and the messages they were taken before.
    pub fn with_points(mut self, points: &[(String, String)]) -> Self {
        let saved = |(id, before): &(String, String)| Entry {
            checkpoint: Some(id.clone()),
            before: Some(before.clone()),
            ..Entry::new(Kind::Checkpoint, BEFORE_MESSAGE)
        };
        self.t.entries.splice(0..0, points.iter().map(saved));
        self
    }

    /// A tab with no Pi behind it: what tests and interface previews draw.
    pub fn offline(folder: &str) -> Self {
        Self {
            id: next_tab_id(),
            opening: None,
            proc: None,
            held: None,
            t: Transcript::default(),
            input: String::new(),
            label: None,
            journal: None,
            folder: folder.into(),
            seen: State::Ready,
            unread: false,
            changed: None,
            checkpoints: None,
            finding: None,
            check: Default::default(),
            wake: Arc::new(std::sync::Mutex::new(|| {})),
            folder_busy_elsewhere: false,
            waiting: VecDeque::new(),
            orphan_snapshots: 0,
            file_matches: None,
            ran_from: None,
            sites: Default::default(),
            restoring: false,
            fork_after_restore: None,
            images: vec![],
            attached: vec![],
            files: vec![],
            files_asked: false,
            queued_images: false,
            send_when_ready: false,
            start_mode: None,
            reopen: false,
            used: Instant::now(),
            asleep: None,
            late: vec![],
            edit_pending: None,
            preparing: Default::default(),
            stopping: None,
            canonical_session: None,
            canonical_tried: None,
        }
    }
}

impl Drop for Tab {
    /// Closing the tab or the whole window: the last journal lines reach the disk before the tab's Pi stops.
    fn drop(&mut self) {
        self.t.journal.push(Record::TabClosed);
        if let Some(j) = &mut self.journal {
            for r in &self.t.journal {
                let _ = j.write(r); // nowhere left to show a failure
            }
        }
    }
}

#[cfg(test)]
mod tests;

/// A sent message's images, as they are sent.
fn contents(e: &crate::session::transcript::Entry) -> Vec<crate::pi::protocol::ImageContent> {
    let one =
        |data: &Arc<str>| crate::pi::protocol::ImageContent { kind: "image", data: data.to_string(), mime_type: image_type(data).into() };
    e.images.iter().map(one).collect()
}

/// An image's type from its first bytes, in base64: PNG, JPEG, GIF, WebP.
fn image_type(base64: &str) -> &'static str {
    match base64.get(..4) {
        Some("/9j/") => "image/jpeg",
        Some("R0lG") => "image/gif",
        Some("UklG") => "image/webp",
        _ => "image/png",
    }
}
