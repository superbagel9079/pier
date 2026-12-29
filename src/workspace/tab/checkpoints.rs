//! The tab's side of checkpoints: saving before each message, restoring, and forking with the files restored.

use super::{BEFORE_MESSAGE, Tab};
use crate::checkpoint::{Done, Job, Saved, Worker};
use crate::pi::protocol::Command;
use crate::session::journal::Record;
use crate::session::transcript::{Entry, Kind, Transcript, same_message};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// A tab's line to its folder's checkpoint worker (shared with the other tabs on that folder): answers come back here.
pub(in crate::workspace) struct Checkpoints {
    pub(in crate::workspace) worker: Arc<Worker>,
    reply: Sender<Done>,
    pub(super) done: Receiver<Done>,
}

impl Checkpoints {
    pub(super) fn new(worker: Arc<Worker>) -> Self {
        let (reply, done) = channel();
        Self { worker, reply, done }
    }

    pub(super) fn send(&self, job: Job) -> bool {
        self.worker.send(job, &self.reply)
    }
}

impl Tab {
    /// Restorable only while nothing touches the files: no run or send in this tab or any tab on the same folder.
    pub fn can_restore(&self) -> bool {
        self.checkpoints.is_some() && !self.busy() && !self.folder_busy_elsewhere
    }

    /// A message waits for its files to be saved before it goes to Pi.
    pub fn saving(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Asks Pi which messages a fork can start from (the Fork menu shows them).
    pub fn refresh_fork_messages(&mut self) {
        self.send(Command::GetForkMessages);
    }

    /// The conversation's restore points, first to last, with the message each was taken before.
    pub fn points(&self) -> Vec<(String, String)> {
        let point = |e: &Entry| Some((e.checkpoint.clone()?, e.before.clone().unwrap_or_else(|| e.text.clone())));
        self.t.entries.iter().filter_map(point).collect()
    }

    /// Looks for the message that broke the project (`finding`), instead of the search under way if any.
    pub fn find_broken(&mut self, how: crate::find::How, wake: impl Fn() + Send + 'static) {
        // Not those of no message: the files before a restore, or before a message taken back.
        let none = |e: &&Entry| e.kind == Kind::Checkpoint && e.before.is_none();
        let nobodys: Vec<_> = self.t.entries.iter().filter(none).filter_map(|e| e.checkpoint.clone()).collect();
        let points = self.points().into_iter().filter(|(id, _)| !nobodys.contains(id)).collect();
        if let Some(w) = &self.checkpoints {
            self.finding = Some(crate::find::Search::start(w.worker.clone(), points, how, wake));
        }
    }

    /// The checkpoint taken just before each message sent in this tab, by the message's place among the entries. A
    /// message takes the last checkpoint of its text not taken yet: the same words sent twice keep each their own, and
    /// a message taken back by Stop cannot shift the pairs. Build once per frame, not per message.
    pub fn checkpoints_by_message(&self) -> HashMap<usize, &str> {
        let (mut free, mut pairs) = (HashMap::new(), HashMap::new());
        for (i, e) in self.t.entries.iter().enumerate() {
            match (e.kind, e.before.as_deref(), e.checkpoint.as_deref()) {
                (Kind::Checkpoint, Some(before), Some(id)) => {
                    free.insert(before.trim(), id);
                }
                (Kind::User, _, Some(id)) => {
                    pairs.insert(i, id);
                }
                (Kind::User, ..) => {
                    let text = e.text.trim();
                    let sent = if free.contains_key(text) { Some(text) } else { free.keys().find(|k| same_message(k, text)).copied() };
                    if let Some(id) = sent.and_then(|text| free.remove(text)) {
                        pairs.insert(i, id);
                    }
                }
                _ => {}
            }
        }
        pairs
    }

    /// Writes down the checkpoint of each message Pi has just read, and asks for those of a history that has just come.
    pub(super) fn keep_checkpoints(&mut self) {
        let read = std::mem::take(&mut self.t.just_read);
        let loaded = std::mem::take(&mut self.t.history_loaded);
        let Some(w) = &self.checkpoints else { return };
        if !read.is_empty() {
            let pairs = self.checkpoints_by_message();
            for i in read {
                if let (Some(id), Some(sent_at)) = (pairs.get(&i), self.t.entries.get(i).and_then(|e| e.sent_at)) {
                    w.send(Job::Note { sent_at, id: (*id).to_owned() });
                }
            }
        }
        if loaded {
            w.send(Job::Points);
        }
        // The run is over: what Pi did to documents, whatever it did it with. The checkpoint stays: an extension may
        // start Pi again with no message, and what it does is then of the same one.
        let run_over = std::mem::take(&mut self.t.run_over);
        self.check.run_over |= run_over;
        if run_over && let Some((from, over)) = &mut self.ran_from {
            *over = true;
            let from = from.clone();
            let message = self.checkpoints_by_message().iter().find(|(_, id)| **id == from).map(|(i, _)| *i);
            let sent_at = message.and_then(|i| self.t.entries[i].sent_at);
            if let Some(w) = &self.checkpoints {
                w.send(Job::Ran { sent_at, from });
            }
        }
    }

    /// Switches the tab to a new session going on from just before the user message `entry_id` (the original stays
    /// in the sidebar); its text comes back to the editor. `restore`: first put the files back as they were before it.
    pub fn fork(&mut self, entry_id: &str, restore: Option<String>) {
        if self.busy() {
            self.t.error("Not forked: wait until the run ends.");
            return;
        }
        self.check = Default::default();
        match (restore, &self.checkpoints) {
            (Some(_), _) if self.folder_busy_elsewhere => {
                self.t.error("Not forked: another tab on this folder is running.");
            }
            (Some(checkpoint), Some(w)) => {
                if w.send(Job::Restore(checkpoint)) {
                    self.restoring = true;
                    self.fork_after_restore = Some(entry_id.to_owned());
                }
            }
            _ => self.send(Command::Fork { entry_id: entry_id.to_owned() }),
        }
    }

    /// "Fork from here" on the `nth` sent message with text `text` (0 for its first occurrence): asks Pi for the messages
    /// afresh, then forks from just before that one (`restore`: with the files as they were then). See `edit_ready`.
    pub fn edit_message(&mut self, text: &str, nth: usize, restore: bool) {
        if self.busy() {
            self.t.error("Not forked: wait until the run ends.");
            return;
        }
        self.t.fork_messages.clear();
        self.refresh_fork_messages();
        let text = text.trim().to_owned();
        let same: Vec<_> = self.t.entries.iter().enumerate().filter(|(_, e)| e.kind == Kind::User && e.text.trim() == text).collect();
        let message = same.get(nth).copied();
        // Pi's list also has the messages of branches left behind, which the tab does not show: counted from the last.
        let after = same.len().saturating_sub(nth + 1);
        let checkpoint = message.filter(|_| restore).and_then(|(i, _)| self.checkpoints_by_message().get(&i).map(|c| c.to_string()));
        let images = message.map(|(_, e)| super::contents(e)).unwrap_or_default();
        self.edit_pending = Some(super::Edit { text, after, checkpoint, images });
    }

    /// Runs the pending Edit once Pi's list has come back.
    // shortcut: a session with no message to fork from leaves the Edit pending (harmless; the next Edit replaces it).
    pub(super) fn edit_ready(&mut self) {
        if self.t.fork_messages.is_empty() {
            return;
        }
        let Some(edit) = self.edit_pending.take() else { return };
        let found = self.t.fork_messages.iter().rev().filter(|m| m.text.trim() == edit.text).nth(edit.after).map(|m| m.entry_id.clone());
        let Some(entry_id) = found else {
            self.t.error("Not forked: Pi no longer has that message.");
            return;
        };
        self.t.fork_images = edit.images;
        self.fork(&entry_id, edit.checkpoint);
    }

    /// Restores the files to checkpoint `id`, checkpointing the current files first so the restore can be undone.
    pub fn restore(&mut self, id: &str) {
        if !self.can_restore() {
            let why = if self.folder_busy_elsewhere { "another tab on this folder is running" } else { "wait until the run ends" };
            self.t.error(format!("Not restored: {why}."));
            return;
        }
        if let Some(w) = &self.checkpoints
            && w.send(Job::Restore(id.to_owned()))
        {
            self.restoring = true;
        }
    }

    pub(super) fn checkpoint_done(&mut self, done: Done) {
        let saved = |t: &mut Transcript, saved: &Saved, text: &str, before: Option<String>| {
            t.journal.push(Record::Checkpoint { id: saved.id.clone() });
            t.entries.push(Entry { checkpoint: Some(saved.id.clone()), before, ..Entry::new(Kind::Checkpoint, text) });
            if !saved.locked.is_empty() {
                let msg = format!("Not in this restore point, in use by another program: {}", saved.locked.join(", "));
                t.notice(msg);
            }
        };
        match done {
            Done::Files(Ok(files)) => {
                self.files = files;
                self.file_matches = None;
            }
            Done::Points(points) => {
                for e in self.t.entries.iter_mut().filter(|e| e.kind == Kind::User) {
                    e.checkpoint = e.sent_at.and_then(|at| points.get(&at).cloned());
                }
                let runs: Vec<_> = self.t.entries.iter().filter_map(|e| Some((e.sent_at?, e.checkpoint.clone()?))).collect();
                if let Some(w) = self.checkpoints.as_ref().filter(|_| !runs.is_empty()) {
                    w.send(Job::Documents(runs));
                }
            }
            Done::Documents(from, documents) => {
                if let Some(e) = self.t.entries.iter_mut().find(|e| e.checkpoint.as_ref() == Some(&from)) {
                    e.documents = documents;
                }
            }
            Done::Moved(moved) => self.files_moved(moved),
            Done::Files(Err(e)) => self.t.notice(format!("File list unavailable for @: {e}")),
            Done::Snapshot(result) => {
                // Stop may have taken the message back meanwhile: the checkpoint then belongs to no message.
                let prompt = if self.orphan_snapshots > 0 {
                    self.orphan_snapshots -= 1;
                    None
                } else {
                    self.waiting.pop_front()
                };
                let text = match &prompt {
                    Some(Command::Prompt { message, .. }) => Some(message.clone()),
                    _ => None,
                };
                match &result {
                    Ok(s) => {
                        // The first of a run: those of the messages sent during it are inside.
                        if text.is_some() && self.ran_from.as_ref().is_none_or(|(_, over)| *over) {
                            self.ran_from = Some((s.id.clone(), false));
                        }
                        saved(&mut self.t, s, if text.is_some() { BEFORE_MESSAGE } else { "Files saved (message not sent)" }, text)
                    }
                    Err(e) => self.t.notice(format!("No restore point: {e}")),
                }
                // Sent even without a checkpoint: the notice says so, and holding the message back would lose it.
                if let Some(prompt) = prompt {
                    self.send(prompt);
                }
            }
            Done::Restored { to, undo, result } => {
                self.restoring = false;
                self.check = Default::default(); // of files no longer there
                if let Ok(undo) = &undo {
                    saved(&mut self.t, undo, "Files before the restore", None);
                }
                let fork = self.fork_after_restore.take();
                match (result, undo) {
                    (Ok(kept), Ok(undo)) => {
                        self.t.journal.push(Record::CheckpointRestored { to, undo: undo.id });
                        if !kept.is_empty() {
                            self.t.notice(format!("Left as they are: {}", kept.join("; ")));
                        }
                        match fork {
                            Some(entry_id) => {
                                self.t.notice("Files restored; forking…");
                                self.send(Command::Fork { entry_id });
                            }
                            None => self.t.notice("Files restored. Pi does not know: tell it if needed."),
                        }
                    }
                    (Err(e), _) | (Ok(_), Err(e)) => {
                        let what = if fork.is_some() { "Not forked: the files could not be restored" } else { "Restore failed" };
                        self.t.error(format!("{what}: {e}"));
                    }
                }
            }
        }
    }
}
