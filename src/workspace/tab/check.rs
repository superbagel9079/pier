//! The project's own check (`cargo test`, say: `Look::check`). Once Pi has changed files and is done, Pier runs it in the
//! folder itself; when it fails, Pi is given what it printed and mends it, `FIXES` times at most.

use super::Tab;
use crate::checkpoint::Job;
use crate::find;
use crate::pi::protocol::Command;
use crate::session::journal::Record;
use crate::session::state::State;
use crate::session::transcript::{Kind, tool_name};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// How many times Pi is asked to mend, for one message of the user's.
pub const FIXES: usize = 2;
/// Of what the command printed, given to Pi: its end, where the failures are told.
const TOLD: usize = 3000;
/// What Pi is asked starts with this, then the command.
const FAILED: &str = "The project's check failed: `";
const PRINTED: (&str, &str) = ("`\n\n````\n", "\n````\n\n");

/// What the command came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub command: String,
    /// Whether it passed, or why it could not tell.
    pub passed: Result<bool, String>,
    /// The end of what it printed.
    pub said: String,
    pub took: Duration,
}

/// The command under way. Dropped, it stops, with all it started.
struct Running {
    command: String,
    stop: Arc<AtomicBool>,
    done: Receiver<Report>,
}

impl Running {
    fn start(command: String, folder: &Path, wake: Arc<std::sync::Mutex<dyn Fn() + Send>>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let output = format!("pier-check-{}-{}.txt", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let output = std::env::temp_dir().join(output);
        let (tell, done) = channel();
        let (stop, began) = (Arc::new(AtomicBool::new(false)), Instant::now());
        let mut cmd = find::shell(&command);
        cmd.current_dir(folder);
        let (told, stopped) = (command.clone(), stop.clone());
        std::thread::spawn(move || {
            let passed = find::wait(&stopped, find::unattended(&mut cmd), &output, |ended, _| match ended {
                None if began.elapsed() > find::LONGEST => Err(find::too_long()),
                _ => Ok(ended),
            });
            let bytes = std::fs::read(&output).unwrap_or_default();
            let _ = std::fs::remove_file(&output);
            let said = crate::text::tail(String::from_utf8_lossy(&bytes).trim_end(), 60, TOLD);
            let _ = tell.send(Report { command: told, passed, said, took: began.elapsed() }); // the tab may have closed
            crate::workspace::lock(&wake)();
        });
        Self { command, stop, done }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Where a tab is with its project's check.
#[derive(Default)]
pub struct Check {
    /// A run has just ended.
    pub(super) run_over: bool,
    /// The worker was asked whether that run changed files.
    asked: bool,
    /// Files changed that were not checked since.
    due: bool,
    running: Option<Running>,
    /// Times Pi was asked to mend since the user's last message.
    fixes: usize,
    /// What the last one came to, until the user's next message.
    pub last: Option<Report>,
}

impl Check {
    /// The command under way.
    pub fn running(&self) -> Option<&str> {
        self.running.as_ref().map(|r| r.command.as_str())
    }

    /// Waits for another conversation to be done in the folder.
    pub fn waits(&self) -> bool {
        self.due
    }

    /// The user wrote: what follows is about that.
    pub(super) fn user_wrote(&mut self) {
        (self.fixes, self.last) = (0, None);
    }

    /// `running` or not, for what interface previews draw.
    pub fn at(running: Option<&str>, last: Option<Report>) -> Self {
        let still = |command: &str| Running { command: command.into(), stop: Arc::default(), done: channel().1 };
        Self { running: running.map(still), last, ..Self::default() }
    }
}

impl Tab {
    /// Pi is done, but not its work: the check goes on, or Pi is about to mend what failed.
    pub fn checking(&self) -> bool {
        let owed = self.check.due && !self.folder_busy_elsewhere;
        self.t.state == State::Completed
            && (self.check.run_over || self.check.asked || owed || self.check.running.is_some() || self.run_going())
    }

    /// At every frame, once it is known whether another conversation works in this folder. `command`: the check of the
    /// project at a folder.
    pub(in crate::workspace) fn step_check(&mut self, command: impl Fn(&Path) -> Option<String>) {
        if std::mem::take(&mut self.check.run_over) && command(&self.folder).is_some() {
            let from = self.ran_from.as_ref().map(|(id, _)| id.clone());
            self.check.asked = from.is_some_and(|id| self.checkpoints.as_ref().is_some_and(|w| w.send(Job::Moved(id))));
            self.check.due |= !self.check.asked && self.may_have_written();
        }
        if self.busy() || self.folder_busy_elsewhere {
            // It would tell of files that change under it.
            self.check.due |= self.check.running.take().is_some();
            return;
        }
        if let Some(running) = &self.check.running {
            if let Ok(report) = running.done.try_recv() {
                self.check.running = None;
                self.checked(report);
            }
            return;
        }
        // Stopped by the user or cut by an error, Pi was not done: checked after its next run.
        if self.check.due && !self.check.asked && self.t.state == State::Completed {
            self.check.due = false;
            self.check.last = None;
            self.check.running = command(&self.folder).map(|c| Running::start(c, &self.folder, self.wake.clone()));
        }
    }

    fn checked(&mut self, report: Report) {
        let outcome = match report.passed {
            Ok(true) => "passed",
            Ok(false) => "failed",
            Err(_) => "unknown",
        };
        self.t.journal.push(Record::Checked { outcome });
        let mend = report.passed == Ok(false) && self.check.fixes < FIXES && self.t.supervised() && !self.pi_quit();
        self.check.last = Some(report);
        if mend {
            self.mend();
        }
    }

    /// Gives Pi what the check that failed printed.
    fn mend(&mut self) {
        let Some(report) = &self.check.last else { return };
        let text = to_mend(report);
        self.check.fixes += 1;
        self.dispatch(Command::prompt(text, None));
    }

    /// The user asks Pi to try again, once Pier no longer does by itself.
    pub fn mend_again(&mut self) {
        if !self.busy() {
            self.check.fixes = 0;
            self.mend();
        }
    }

    /// The user asks for the check again.
    pub fn check_again(&mut self) {
        let command = crate::projects::check_of(&self.folder).or_else(|| Some(self.check.last.take()?.command));
        self.check.last = None;
        self.check.running = command.map(|c| Running::start(c, &self.folder, self.wake.clone()));
    }

    /// Stops the check, which is not owed any more.
    pub fn stop_check(&mut self) {
        (self.check.running, self.check.due) = (None, false);
    }

    /// Without restore points to tell: whether the last message had Pi run anything but its reading tools.
    fn may_have_written(&self) -> bool {
        let run = self.t.entries.iter().rev().take_while(|e| e.kind != Kind::User);
        run.filter(|e| e.kind == Kind::Tool && e.ok == Some(true)).any(|e| !matches!(tool_name(&e.text), "read" | "grep" | "find" | "ls"))
    }

    pub(super) fn files_moved(&mut self, moved: bool) {
        self.check.asked = false;
        self.check.due |= moved;
    }
}

/// What Pi is asked when the check fails.
fn to_mend(report: &Report) -> String {
    let (command, said) = (&report.command, if report.said.is_empty() { "(It printed nothing.)" } else { &report.said });
    format!(
        "{FAILED}{command}{}{said}{}Fix what your changes broke, not the check itself. Do not run the whole check: Pier does it when you \
         are done. What the user asked still holds, limits included: if the fix would go against it, change nothing and say what is needed. \
         If it fails for another reason (it did before your changes, or the command cannot run here), change nothing and say so.",
        PRINTED.0, PRINTED.1
    )
}

/// The command and what it printed, when `text` is a message Pier sent about a check that failed.
pub fn failed_check(text: &str) -> Option<(&str, &str)> {
    let (command, rest) = text.strip_prefix(FAILED)?.split_once(PRINTED.0)?;
    Some((command, rest.rsplit_once(PRINTED.1)?.0))
}
