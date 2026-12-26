//! What was written and not sent when Pier stopped, whatever stopped it, and the conversations open then:
//! `%APPDATA%\pier\left.json`. Written a second after the last change, on a thread; a message sent or erased leaves
//! the file.

use crate::files::{read_json, write_atomic};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_secs(1);

/// The message on the New conversation page, and the folder chosen there.
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Page {
    pub folder: Option<PathBuf>,
    pub text: String,
}

/// An open conversation: its folder and its session file.
pub type Open = (PathBuf, PathBuf);

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kept {
    open: Vec<Open>,
    page: Option<Page>,
    /// By the conversation's session file, in its canonical form.
    messages: BTreeMap<PathBuf, String>,
}

/// What changed since the file was written; `None` in it: taken out.
#[derive(Default)]
struct Changes {
    open: Option<Vec<Open>>,
    page: Option<Option<Page>>,
    messages: BTreeMap<PathBuf, Option<String>>,
}

impl Changes {
    fn is_empty(&self) -> bool {
        self.open.is_none() && self.page.is_none() && self.messages.is_empty()
    }

    /// Into the file as it is now: another Pier window may have written its own.
    fn write(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // One window at a time, from the read to the write: else each writes over what the other has just added.
        let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(file.with_extension("lock"))?;
        let _ = lock.lock(); // a disk that cannot lock: written all the same
        let mut kept = read(file)?;
        if let Some(open) = &self.open {
            kept.open.clone_from(open);
        }
        if let Some(page) = &self.page {
            kept.page.clone_from(page);
        }
        for (session, text) in &self.messages {
            match text {
                Some(text) => kept.messages.insert(session.clone(), text.clone()),
                None => kept.messages.remove(session),
            };
        }
        write_atomic(file, &serde_json::to_vec_pretty(&kept)?)
    }
}

/// The file, without the conversations deleted since. An error when it cannot be read for now: it must not be written
/// over.
fn read(file: &Path) -> io::Result<Kept> {
    let mut kept: Kept = match read_json(file) {
        Err(e) if e.held => return Err(io::Error::other(e.why)),
        read => read.ok().flatten().unwrap_or_default(),
    };
    kept.messages.retain(|session, _| session.exists());
    Ok(kept)
}

pub struct Left {
    file: PathBuf,
    kept: Kept,
    changes: Changes,
    /// The last change, not on its way to the disk yet.
    changed_at: Option<Instant>,
    writing: Option<JoinHandle<Result<(), Changes>>>,
    /// The last write failed: what is kept here would be lost with Pier.
    failed: bool,
}

impl Left {
    pub fn load(file: PathBuf) -> Self {
        let kept = read(&file).unwrap_or_default();
        Self { file, kept, changes: Changes::default(), changed_at: None, writing: None, failed: false }
    }

    pub fn page(&self) -> Option<&Page> {
        self.kept.page.as_ref()
    }

    /// The message written to a conversation and not sent.
    pub fn message(&self, session: &Path) -> Option<&str> {
        self.kept.messages.get(session).map(String::as_str)
    }

    /// `message` for a conversation being opened: as the file has it now, as another Pier window may have had it open since.
    pub fn message_now(&mut self, session: &Path) -> Option<String> {
        self.written();
        if !self.changes.messages.contains_key(session)
            && let Ok(mut now) = read(&self.file)
        {
            match now.messages.remove(session) {
                Some(text) => self.kept.messages.insert(session.to_path_buf(), text),
                None => self.kept.messages.remove(session),
            };
        }
        self.message(session).map(str::to_owned)
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The conversations open when the file was last written; those open now, after `set_open`.
    pub fn open(&self) -> &[Open] {
        &self.kept.open
    }

    pub fn set_open(&mut self, open: Vec<Open>) {
        self.changes.open = Some(open.clone());
        self.kept.open = open;
        self.changed_at = Some(Instant::now());
    }

    /// The New conversation page as it is now. Called at every frame.
    pub fn set_page(&mut self, folder: Option<&Path>, text: &str) {
        let same = match &self.kept.page {
            Some(page) => page.text == text && page.folder.as_deref() == folder,
            None => text.trim().is_empty(),
        };
        if !same {
            self.kept.page = (!text.trim().is_empty()).then(|| Page { folder: folder.map(Path::to_path_buf), text: text.to_owned() });
            self.changes.page = Some(self.kept.page.clone());
            self.changed_at = Some(Instant::now());
        }
    }

    /// A conversation's message box as it is now. Called at every frame.
    pub fn set_message(&mut self, session: &Path, text: &str) {
        let text = if text.trim().is_empty() { "" } else { text };
        if self.message(session).unwrap_or_default() == text {
            return;
        }
        let text = (!text.is_empty()).then(|| text.to_owned());
        match &text {
            Some(text) => self.kept.messages.insert(session.to_path_buf(), text.clone()),
            None => self.kept.messages.remove(session),
        };
        self.changes.messages.insert(session.to_path_buf(), text);
        self.changed_at = Some(Instant::now());
    }

    /// Writes what changed once nothing has for a second. How long until there is something to do, if any.
    pub fn save(&mut self, now: Instant) -> Option<Duration> {
        if self.writing.as_ref().is_some_and(JoinHandle::is_finished) {
            self.written();
        }
        let left = (self.changed_at? + PAUSE).saturating_duration_since(now);
        if !left.is_zero() || self.writing.is_some() {
            return Some(left.max(Duration::from_millis(50)));
        }
        self.changed_at = None;
        let (file, changes) = (self.file.clone(), std::mem::take(&mut self.changes));
        self.writing = Some(std::thread::spawn(move || changes.write(&file).map_err(|e| lost(&e, changes))));
        None
    }

    /// Waits for the write under way. One that failed is tried again with the next change, and when Pier closes.
    fn written(&mut self) {
        let Some(Ok(result)) = self.writing.take().map(JoinHandle::join) else { return };
        self.failed = result.is_err();
        if let Err(old) = result {
            self.changes.open = self.changes.open.take().or(old.open);
            self.changes.page = self.changes.page.take().or(old.page);
            for (session, text) in old.messages {
                self.changes.messages.entry(session).or_insert(text);
            }
        }
    }

    /// Writes all of it now: Pier closes.
    pub fn finish(&mut self) {
        self.written();
        if !self.changes.is_empty() {
            let changes = std::mem::take(&mut self.changes);
            self.failed = changes.write(&self.file).map_err(|e| lost(&e, changes)).is_err();
        }
    }
}

fn lost(why: &io::Error, changes: Changes) -> Changes {
    crate::diag::error(crate::diag::Source::Pier, format!("left.json was not written: {why}"));
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_not_sent_survives_a_restart_and_a_sent_one_leaves_the_disk() {
        let dir = std::env::temp_dir().join(format!("pier-left-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, a, b) = (dir.join("left.json"), dir.join("a.jsonl"), dir.join("b.jsonl"));
        std::fs::write(&a, "").unwrap();
        std::fs::write(&b, "").unwrap();
        let mut one = Left::load(file.clone());
        let mut two = Left::load(file.clone()); // another window
        one.set_message(&a, "not sent");
        one.set_page(Some(Path::new("C:/work/blog")), "first message");
        let start = Instant::now();
        assert!(one.save(start).is_some(), "still typing");
        assert!(one.save(start + PAUSE * 2).is_none());
        one.written();
        two.set_message(&b, "from the other window");
        two.finish();
        let again = Left::load(file.clone());
        assert_eq!((again.message(&a), again.message(&b)), (Some("not sent"), Some("from the other window")));
        assert!(again.page().is_some_and(|p| p.text == "first message" && p.folder.as_deref() == Some(Path::new("C:/work/blog"))));

        one.set_message(&a, " \n");
        one.set_page(None, "");
        one.finish();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("not sent") && !text.contains("first message") && text.contains("the other window"));
        std::fs::remove_file(&b).unwrap();
        assert!(Left::load(file.clone()).message(&b).is_none(), "its conversation was deleted");
        std::fs::write(&file, "not json").unwrap();
        assert!(Left::load(file).page().is_none(), "a broken file is not fatal");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_windows_writing_at_once_keep_both_messages() {
        let dir = std::env::temp_dir().join(format!("pier-left-at-once-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sessions: Vec<PathBuf> = (0..24).map(|i| dir.join(format!("{i}.jsonl"))).collect();
        sessions.iter().for_each(|s| std::fs::write(s, "").unwrap());
        let window = |mine: &[PathBuf]| {
            let (mut left, mine) = (Left::load(dir.join("left.json")), mine.to_vec());
            std::thread::spawn(move || {
                for session in mine {
                    left.set_message(&session, "not sent");
                    left.finish();
                }
            })
        };
        let windows: Vec<_> = sessions.chunks(12).map(window).collect();
        windows.into_iter().for_each(|w| w.join().unwrap());
        assert_eq!(Left::load(dir.join("left.json")).kept.messages.len(), sessions.len());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_could_not_be_written_is_tried_again() {
        let dir = std::env::temp_dir().join(format!("pier-left-failed-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("left.json")).unwrap(); // a folder in the file's place
        let session = dir.join("a.jsonl");
        std::fs::write(&session, "").unwrap();
        let mut left = Left::load(dir.join("left.json"));
        left.set_message(&session, "not sent");
        left.save(Instant::now() + PAUSE * 2);
        left.written();
        assert!(left.failed());
        std::fs::remove_dir(dir.join("left.json")).unwrap();
        left.finish();
        assert!(!left.failed());
        assert_eq!(Left::load(dir.join("left.json")).message(&session), Some("not sent"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
