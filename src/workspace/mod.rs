//! The open tabs and what they share, without any UI: launching Pi in a folder, closing, recent folders, the
//! saved sessions, and which state changes need the user. The egui layer only draws this and asks the user.

mod browser;
mod tab;

pub use browser::{Browser, Listed};
pub use tab::check;
pub use tab::{Launch, NAME_MAX, Tab};

use crate::archive::Archive;
use crate::checkpoint::{self, Repo, Worker};
use crate::git::project_of;
use crate::left::{Left, Open};
use crate::recent;
use crate::session::state::{Attention, State};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// How long a conversation is left before its Pi is stopped.
const REST: Duration = Duration::from_secs(600);

/// All open tabs, the active one, and the recent project folders.
pub struct Workspace {
    pi_args: Vec<String>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Project folders opened before, newest first.
    pub recent: Vec<PathBuf>,
    recent_file: PathBuf,
    /// Session files of closed tabs whose Pi is still shutting down: still "open", not to be resumed yet.
    closing: Arc<Mutex<Vec<PathBuf>>>,
    /// The conversations closed since Pier opened, the last one last: their folder, their file and its canonical path.
    closed: Vec<(PathBuf, PathBuf, PathBuf)>,
    /// Every project's saved conversations, for the palette.
    pub browser: Browser,
    /// Sessions hidden from the sidebar.
    pub archive: Archive,
    /// The messages written and not sent.
    pub left: Left,
    /// The conversations open when Pier last stopped, until one is opened: offered on the New conversation page.
    pub last_time: Vec<Open>,
    /// A conversation was opened in this window: what is open is now its to say.
    opened: bool,
    /// The checkpoint worker of each folder, by shadow repository, while a tab uses it.
    workers: HashMap<PathBuf, Weak<Worker>>,
}

/// One of the two folders is the other, or in it.
fn overlap(a: &Path, b: &Path) -> bool {
    let within = |a: &Path, b: &Path| a.ancestors().any(|d| recent::same(d, b));
    within(a, b) || within(b, a)
}

/// The checkpoint worker of `folder`, shared with the tabs already on it, or a new one.
fn worker_for(workers: &mut HashMap<PathBuf, Weak<Worker>>, folder: &Path, wake: impl Fn() + Send + 'static) -> Arc<Worker> {
    let repo = Repo::new(&checkpoint::dir(), folder);
    let key = repo.git_dir().to_path_buf();
    if let Some(w) = workers.get(&key).and_then(Weak::upgrade) {
        return w;
    }
    workers.retain(|_, w| w.strong_count() > 0);
    let w = Worker::start(repo, wake);
    workers.insert(key, Arc::downgrade(&w));
    w
}

fn once_each(folders: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if !out.iter().any(|f| recent::same(f, &folder)) {
            out.push(folder);
        }
    }
    out
}

impl Workspace {
    /// Starts with no tab: the user picks the project folder first. Pier's other lists (archived sessions, messages not
    /// sent) live next to `recent_file`.
    pub fn new(pi_args: Vec<String>, recent_file: PathBuf) -> Self {
        let recent = recent::load(&recent_file);
        let archive = Archive::load(recent_file.with_file_name("archived.json"));
        let left = Left::load(recent_file.with_file_name("left.json"));
        let last_time =
            left.open().iter().filter(|(folder, file)| folder.is_dir() && file.exists() && !archive.contains(file)).cloned().collect();
        Self {
            pi_args,
            tabs: vec![],
            active: 0,
            recent,
            recent_file,
            closing: Arc::default(),
            closed: Vec::new(),
            browser: Browser::default(),
            archive,
            left,
            last_time,
            opened: false,
            workers: HashMap::new(),
        }
    }

    /// The projects: the open tabs', then the recent ones, each once. A copy Pi works in apart counts as its project.
    pub fn folders(&self) -> Vec<PathBuf> {
        once_each(self.known().map(|f| project_of(f)))
    }

    /// Where `project`'s conversations work: its folder, then its copies.
    pub fn places(&self, project: &Path) -> Vec<PathBuf> {
        let copies = self.known().filter(|f| recent::same(&project_of(f), project)).cloned();
        once_each(std::iter::once(project.to_path_buf()).chain(copies))
    }

    /// The open tabs of `project`, those in its copies too.
    pub fn tabs_of(&self, project: &Path) -> Vec<usize> {
        (0..self.tabs.len()).filter(|&i| recent::same(&project_of(&self.tabs[i].folder), project)).collect()
    }

    fn known(&self) -> impl Iterator<Item = &PathBuf> {
        self.tabs.iter().map(|t| &t.folder).chain(&self.recent)
    }

    /// Lists the sessions saved for every project (the active one first, the open tabs', the recent ones), in the
    /// background; `wake` repaints as they come.
    pub fn load_sessions(&mut self, wake: impl Fn() + Send + 'static) {
        let mut folders = once_each(self.known().cloned());
        if let Some(tab) = self.tabs.get(self.active) {
            folders.sort_by_key(|f| !recent::same(f, &tab.folder)); // stable: the others keep their order
        }
        self.browser.load(folders, wake);
    }

    /// Hides a session from the sidebar, or brings it back; Pi's file is not touched. Hidden or deleted, it is no longer
    /// offered from last time.
    pub fn set_archived(&mut self, session: &Path, archived: bool) {
        self.last_time.retain(|(_, file)| !recent::same(file, session) || (!archived && file.exists()));
        self.browser.error = self.archive.set(session, archived).err().map(|e| format!("Archive list not saved: {e}"));
    }

    pub fn active_tab(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub fn active_folder(&self) -> Option<PathBuf> {
        self.tabs.get(self.active).map(|t| t.folder.clone())
    }

    /// The active conversation's project.
    pub fn active_project(&self) -> Option<PathBuf> {
        self.tabs.get(self.active).map(|t| project_of(&t.folder))
    }

    /// Opens a tab running Pi in `folder` and makes it active; the folder goes to the top of the recent list.
    pub fn open(&mut self, folder: &Path, launch: Launch, wake: impl Fn() + Send + Clone + 'static) {
        let workers = &mut self.workers;
        let worker_wake = wake.clone();
        let folder = &recent::native(folder);
        let tab = Tab::new(&self.pi_args, folder, launch, wake, |f| worker_for(workers, f, worker_wake));
        self.push(tab);
    }

    /// Starts Pi again for tab `i`, whose Pi has quit: the same conversation, in the same place.
    pub fn reopen(&mut self, i: usize, wake: impl Fn() + Send + Clone + 'static) {
        let mut old = self.tabs.remove(i);
        let folder = old.folder.clone();
        // A conversation Pi had not written yet starts anew.
        let file = old.t.session_file.take().filter(|f| f.exists());
        old.let_go();
        let workers = &mut self.workers;
        let worker_wake = wake.clone();
        let launch = file.as_deref().map_or(Launch::New, Launch::Resume);
        let mut tab = Tab::new(&self.pi_args, &folder, launch, wake, |f| worker_for(workers, f, worker_wake));
        tab.take_over(&mut old);
        self.tabs.insert(i, tab);
    }

    fn push(&mut self, mut tab: Tab) {
        let file = tab.t.session_file.as_ref().and_then(|f| std::fs::canonicalize(f).ok());
        if let Some(text) = file.and_then(|f| self.left.message_now(&f)) {
            tab.input = text;
        }
        self.last_time.clear();
        self.opened = true;
        if let Ok(list) = recent::remember(&self.recent_file, &tab.folder, &self.recent) {
            self.recent = list; // a write failure only costs the shortcut next time
        }
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    /// Takes `folder` out of the recent projects (its conversations must be closed first).
    pub fn forget_folder(&mut self, folder: &Path) {
        if let Ok(list) = recent::forget(&self.recent_file, folder, &self.recent) {
            self.recent = list;
        } else {
            self.recent.retain(|p| !recent::same(p, folder));
        }
    }

    /// Closing stops the tab's Pi. Pi keeps the conversation in its own session dir (unless `--no-session`).
    /// The thread it gives ends once Pi has stopped.
    // shortcut: no confirmation when closing a running tab, add one if runs get lost by mistake.
    pub fn close(&mut self, i: usize) -> std::thread::JoinHandle<()> {
        let was_active = i == self.active;
        self.keep_message(i);
        let tab = self.tabs.remove(i);
        let tab_folder = tab.folder.clone();
        let file = tab.t.session_file.as_ref().and_then(|p| std::fs::canonicalize(p).ok());
        if let Some(f) = &file {
            lock(&self.closing).push(f.clone());
            self.closed.extend(tab.t.session_file.clone().map(|raw| (tab_folder.clone(), raw, f.clone())));
        }
        let closing = Arc::clone(&self.closing);
        // Process::drop waits up to 3 s for Pi to exit; keep that off the caller's (UI) thread.
        let stopping = std::thread::spawn(move || {
            drop(tab);
            if let Some(f) = file {
                let mut list = lock(&closing);
                if let Some(i) = list.iter().position(|p| *p == f) {
                    list.remove(i);
                }
            }
        });
        if was_active {
            // The one shown closed: the nearest conversation of the same project (on its right, else its left), so
            // the sidebar and the right column stay where they were; else its neighbour in the strip.
            let same = |j: &usize| crate::recent::same(&self.tabs[*j].folder, &tab_folder);
            self.active =
                (i..self.tabs.len()).find(same).or_else(|| (0..i).rev().find(same)).unwrap_or(i.min(self.tabs.len().saturating_sub(1)));
        } else if i < self.active {
            self.active -= 1;
        }
        stopping
    }

    /// Whether the last conversation closed is still held by its Pi: `take_closed` in a moment. Those whose folder or file
    /// is gone, or open again, are passed over.
    pub fn last_still_closing(&mut self) -> bool {
        let tabs = &self.tabs;
        let lost = |(folder, _, canonical): &mut (PathBuf, PathBuf, PathBuf)| {
            !folder.is_dir() || !canonical.exists() || tabs.iter().any(|t| t.canonical_file() == Some(canonical))
        };
        while self.closed.pop_if(lost).is_some() {}
        self.closed.last().is_some_and(|(.., canonical)| lock(&self.closing).contains(canonical))
    }

    /// The last conversation closed that can be opened again now: its folder and its file.
    pub fn take_closed(&mut self) -> Option<(PathBuf, PathBuf)> {
        if self.last_still_closing() {
            return None;
        }
        self.closed.pop().map(|(folder, file, _)| (folder, file))
    }

    pub fn update(&mut self, now: Instant) {
        for tab in &mut self.tabs {
            let before = tab.canonical_file().cloned();
            tab.update(now);
            // A fork takes the message box along: the original keeps nothing of it.
            if let Some(original) = before.filter(|b| tab.canonical_file() != Some(b)) {
                self.left.set_message(&original, "");
            }
        }
        (0..self.tabs.len()).for_each(|i| self.keep_message(i));
        self.keep_open();
        // A restore waits for Pi to be idle in every conversation on its folder (one checkpoint worker, however the folder
        // is written), and on a folder inside or around it: it would take back what Pi writes there.
        let worker = |t: &Tab| t.checkpoints.as_ref().map(|c| Arc::as_ptr(&c.worker));
        let busy: Vec<_> = self.tabs.iter().filter(|t| t.busy()).map(|t| (t.id, worker(t), t.folder.clone())).collect();
        for tab in &mut self.tabs {
            let mine = worker(tab);
            let shared = |other: &Option<*const Worker>, folder: &Path| (mine.is_some() && *other == mine) || overlap(folder, &tab.folder);
            tab.folder_busy_elsewhere = busy.iter().any(|(id, other, folder)| *id != tab.id && shared(other, folder));
            tab.step_check(crate::projects::check_of);
        }
        self.browser.poll();
    }

    /// Conversations not on screen (`shown`: those that are, by id) for `REST` give back the memory of their Pi, about
    /// 100 MB each and more with MCP servers; it starts again when they are shown, or have something to tell it. Returns
    /// when to look again.
    pub fn rest(&mut self, shown: &[u64], now: Instant) -> Option<Duration> {
        let mut again = None;
        for tab in &mut self.tabs {
            let on = shown.contains(&tab.id);
            if on || tab.busy() {
                tab.used = now;
            }
            if tab.asleep() {
                if on || !tab.late.is_empty() {
                    tab.wake_up(&self.pi_args);
                    if tab.asleep() {
                        again = Some(Duration::from_millis(50)); // its last Pi is still stopping
                    }
                }
            } else if now.saturating_duration_since(tab.used) >= REST {
                tab.used = now; // not possible now: looked at again later
                tab.sleep();
            } else if !on {
                again = again.or(Some(REST / 10));
            }
        }
        again
    }

    /// Tab `i`'s message as it is written now, kept for when its conversation is opened again.
    fn keep_message(&mut self, i: usize) {
        if let Some(file) = self.tabs[i].canonical_file() {
            self.left.set_message(file, &self.tabs[i].unsent());
        }
    }

    /// The conversations open now, for the next time Pier starts: those Pi has a file for, as it names it.
    fn keep_open(&mut self) {
        let open = || self.tabs.iter().filter(|t| t.canonical_file().is_some()).filter_map(|t| Some((&t.folder, t.t.session_file()?)));
        if self.opened && !open().eq(self.left.open().iter().map(|(folder, file)| (folder, file))) {
            self.left.set_open(open().map(|(folder, file)| (folder.clone(), file.to_path_buf())).collect());
        }
    }

    /// Closing `tab` would lose something Pi has not read: the words are kept, once Pi has a file to find them by.
    pub fn loses(&self, tab: &Tab) -> bool {
        let kept = tab.canonical_file().is_some() && !self.left.failed();
        tab.has_additions() || tab.unread_images() || (!kept && !tab.unsent().trim().is_empty())
    }

    pub fn flush(&mut self) {
        for tab in &mut self.tabs {
            tab.flush();
        }
    }

    /// A run is going in some tab (blocked on an approval counts: the run is not over).
    pub fn any_running(&self) -> bool {
        self.tabs.iter().any(|t| t.t.state.is_running())
    }

    /// Some conversation goes on by itself: one that only waits for the user does not keep the PC awake.
    pub fn any_at_work(&self) -> bool {
        self.tabs.iter().any(|t| t.t.works() || t.checking())
    }

    /// Some request is refused by itself when its time is over.
    pub fn any_deadline(&self) -> bool {
        self.tabs.iter().any(|t| t.t.approvals.iter().any(|a| a.deadline.is_some()))
    }

    pub fn any_approval_pending(&self) -> bool {
        self.tabs.iter().any(|t| !t.t.approvals.is_empty())
    }

    /// Tabs waiting for an approval, for the window title.
    pub fn waiting_approvals(&self) -> usize {
        self.tabs.iter().filter(|t| !t.t.approvals.is_empty()).count()
    }

    /// The strongest reason to call the user back since the last check, among tabs they are not looking at
    /// (`focused`: the window has the focus), and the tab it comes from. Each state change counts once; a request left
    /// unanswered counts when the user looks away, as Pi waits for as long as it takes.
    pub fn attention(&mut self, focused: bool) -> Option<(Attention, usize)> {
        let mut strongest: Option<(Attention, usize)> = None;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            // Told once, with what the check says.
            if tab.checking() {
                continue;
            }
            let in_sight = focused && i == self.active;
            let why = tab.t.state.attention(tab.seen).filter(|_| !in_sight);
            if let Some(why) = why
                && strongest.is_none_or(|(s, _)| s != Attention::Approval)
            {
                strongest = Some((why, i));
            }
            // A run that ended is unread until its conversation is looked at, or works again.
            tab.unread = !in_sight && !tab.t.state.is_running() && (tab.unread || why == Some(Attention::RunEnded));
            // Pi getting ready is not news.
            if tab.seen != tab.t.state && tab.seen.is_running() {
                tab.changed = Some(std::time::SystemTime::now());
            }
            if !(in_sight && tab.t.state == State::Blocked) {
                tab.seen = tab.t.state;
            }
        }
        strongest
    }

    /// Session files open in a tab (or still closing), canonical so that Pi's spelling of a path matches the
    /// listing's. A session must not be opened twice: two Pi writing one file would corrupt it.
    pub fn open_files(&self) -> Vec<PathBuf> {
        let mut open: Vec<PathBuf> = self.tabs.iter().filter_map(|t| t.canonical_session.as_ref().map(|(_, c)| c.clone())).collect();
        open.extend(lock(&self.closing).iter().cloned());
        open
    }
}

/// A poisoned lock only means a thread panicked while holding it; the data itself is still usable.
pub(crate) fn lock<T: ?Sized>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drop for Workspace {
    /// Quitting Pier: every tab's Pi shuts down at the same time, so the wait is 3 s at most, not 3 s per tab.
    fn drop(&mut self) {
        // Said again: another window closed since may have written its own.
        if self.opened && !self.left.open().is_empty() {
            self.left.set_open(self.left.open().to_vec());
        }
        self.left.finish();
        let stopping: Vec<_> = self.tabs.drain(..).map(|t| std::thread::spawn(move || drop(t))).collect();
        for h in stopping {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pi::sessions;

    fn ws(folders: &[&str], active: usize) -> Workspace {
        let file = std::env::temp_dir().join(format!("pier-ws-recent-{}-{}.json", std::process::id(), folders.len()));
        let mut w = Workspace::new(vec![], file);
        w.tabs = folders.iter().map(|f| Tab::offline(f)).collect();
        w.active = active;
        w
    }

    #[test]
    fn a_run_that_ended_out_of_sight_is_unread_until_looked_at() {
        let mut w = ws(&["C:/a", "C:/b"], 0);
        let to = |w: &mut Workspace, i: usize, state: State, focused: bool| {
            w.tabs[i].t.state = state;
            w.attention(focused);
            (w.tabs[0].unread, w.tabs[1].unread)
        };
        to(&mut w, 0, State::Running, true);
        to(&mut w, 1, State::Running, true);
        assert_eq!(to(&mut w, 0, State::Completed, true), (false, false), "the user saw it end");
        assert_eq!(to(&mut w, 1, State::Completed, true), (false, true));
        assert_eq!(to(&mut w, 1, State::Completed, true), (false, true), "still not read");
        w.active = 1;
        assert_eq!(to(&mut w, 1, State::Completed, false), (false, true), "Pier behind another window");
        assert_eq!(to(&mut w, 1, State::Completed, true), (false, false), "looked at");
        assert!(w.tabs[1].changed.is_some());
    }

    #[test]
    fn a_project_is_listed_once_the_open_ones_first() {
        let mut w = ws(&["C:/a", "C:/b", "C:/a"], 0);
        w.recent = vec![r"c:\B\".into(), "C:/c".into()];
        assert_eq!(w.folders(), ["C:/a", "C:/b", "C:/c"].map(PathBuf::from));
    }

    #[test]
    fn a_restore_waits_for_pi_in_a_folder_inside_or_around() {
        let mut w = ws(&["C:/work", "C:/work/api", "C:/work-old"], 0);
        for (working, waits) in [(1, [true, false, false]), (0, [false, true, false]), (2, [false, false, false])] {
            (0..3).for_each(|i| w.tabs[i].t.state = if i == working { State::Running } else { State::Ready });
            w.update(Instant::now());
            assert_eq!([0, 1, 2].map(|i| w.tabs[i].folder_busy_elsewhere), waits, "Pi works in {}", w.tabs[working].folder.display());
        }
    }

    fn active_folder(w: &Workspace) -> Option<String> {
        w.active_folder().map(|p| p.display().to_string())
    }

    #[test]
    fn closing_keeps_a_sensible_active_tab() {
        let mut a = ws(&["0", "1", "2"], 2);
        a.close(0); // before the active one: same tab stays active
        assert_eq!(active_folder(&a).as_deref(), Some("2"));
        a.close(1); // the active one, last: previous becomes active
        assert_eq!(active_folder(&a).as_deref(), Some("1"));
        let mut b = ws(&["0", "1", "2"], 1);
        b.close(1); // the active one, not last: next becomes active
        assert_eq!(active_folder(&b).as_deref(), Some("2"));
        let mut c = ws(&["0"], 0);
        c.close(0);
        assert_eq!(active_folder(&c), None);
    }

    #[test]
    fn attention_skips_the_tab_being_looked_at() {
        let mut w = ws(&["a", "b"], 0);
        w.tabs[0].t.state = State::Blocked;
        assert_eq!(w.attention(true), None, "the user is looking at tab a");
        assert_eq!(w.attention(false), Some((Attention::Approval, 0)), "and leaves without an answer");
        assert_eq!(w.attention(false), None, "told once");

        w.tabs[1].t.state = State::Completed;
        w.tabs[1].seen = State::Running;
        w.tabs[0].t.state = State::Running;
        w.tabs[0].seen = State::Running;
        assert_eq!(w.attention(true), Some((Attention::RunEnded, 1)), "tab b is in the background");
        assert_eq!(w.attention(true), None, "once per change");

        w.tabs[0].t.state = State::Blocked;
        w.tabs[1].t.state = State::Running;
        w.tabs[1].seen = State::Running;
        assert_eq!(w.attention(false), Some((Attention::Approval, 0)), "window unfocused: even the active tab counts");
    }

    #[test]
    fn any_running_counts_blocked_runs() {
        let mut w = ws(&["a", "b"], 0);
        assert!(!w.any_running());
        w.tabs[1].t.state = State::Blocked;
        assert!(w.any_running(), "waiting on an approval is still a run");
        assert!(!w.any_at_work(), "but nothing to keep the PC awake for");
        w.tabs[1].t.state = State::Completed;
        assert!(!w.any_running());
    }

    #[test]
    fn a_closing_tab_still_holds_its_session_file() {
        let file = std::env::temp_dir().join(format!("pier-ws-closing-{}.jsonl", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let mut w = ws(&["a"], 0);
        w.tabs[0].t.session_file = Some(file.clone());
        w.update(Instant::now()); // where the tab resolves its canonical path
        let canonical = std::fs::canonicalize(&file).unwrap();
        assert!(w.open_files().contains(&canonical));
        lock(&w.closing).push(canonical.clone()); // what close() does while the Pi is still shutting down
        w.tabs.clear();
        assert!(w.open_files().contains(&canonical), "must not be reopened yet");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_message_not_sent_comes_back_with_its_conversation() {
        let root = std::env::temp_dir().join(format!("pier-ws-left-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.jsonl");
        std::fs::write(&file, "").unwrap();
        let open = |w: &mut Workspace| {
            let mut tab = Tab::offline(root.to_str().unwrap());
            tab.t.session_file = Some(file.clone());
            w.push(tab);
            w.update(Instant::now());
        };
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        open(&mut w);
        w.tabs[0].input = "half a mess".into();
        w.update(Instant::now());
        w.tabs[0].input = "half a message".into();
        assert!(!w.loses(&w.tabs[0]));
        w.close(0);
        open(&mut w);
        assert_eq!(w.tabs[0].input, "half a message", "closed and opened again");
        drop(w);
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        open(&mut w);
        assert_eq!(w.tabs[0].input, "half a message", "Pier started again");
        w.tabs[0].input.clear(); // sent
        w.update(Instant::now());
        drop(w);
        assert!(Workspace::new(vec![], root.join("recent.json")).left.message(&std::fs::canonicalize(&file).unwrap()).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_message_pi_has_not_read_is_kept_when_its_conversation_closes() {
        use crate::session::transcript::QueueItem;
        let root = std::env::temp_dir().join(format!("pier-ws-unread-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.jsonl");
        std::fs::write(&file, "").unwrap();
        let tab = || {
            let mut tab = Tab::offline(root.to_str().unwrap());
            tab.t.session_file = Some(file.clone());
            tab
        };
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        w.push(tab());
        w.tabs[0].t.queue_draft = Some(vec![QueueItem { text: "taken back".into(), after: false }]);
        w.tabs[0].t.queued = vec![QueueItem { text: "then the docs".into(), after: true }];
        w.tabs[0].t.prompt_sent("pier-1".into(), Some(("and the tests".into(), vec![])));
        w.tabs[0].input = "half a mess".into();
        w.update(Instant::now());
        assert!(!w.loses(&w.tabs[0]), "nothing to ask before closing it");
        drop(w);
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        w.push(tab());
        assert_eq!(w.tabs[0].input, "taken back\nthen the docs\nand the tests\nhalf a mess");
        drop(w);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn two_windows_agree_on_what_was_left() {
        let root = std::env::temp_dir().join(format!("pier-ws-two-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| root.join(format!("{n}.jsonl"))).collect();
        files.iter().for_each(|f| std::fs::write(f, "").unwrap());
        let window = || Workspace::new(vec![], root.join("recent.json"));
        let open = |w: &mut Workspace, file: &Path| {
            let mut tab = Tab::offline(root.to_str().unwrap());
            tab.t.session_file = Some(file.to_path_buf());
            w.push(tab);
            w.update(Instant::now());
        };
        let (mut one, mut two) = (window(), window());
        open(&mut one, &files[0]);
        one.tabs[0].input = "written in one".into();
        one.close(0);
        one.left.finish();
        open(&mut two, &files[0]);
        assert_eq!(two.tabs[0].input, "written in one", "the other window finds it");
        two.tabs[0].input.clear(); // sent there
        two.close(0);
        two.left.finish();
        open(&mut one, &files[0]);
        assert_eq!(one.tabs[0].input, "", "not offered again once sent");

        open(&mut one, &files[1]);
        one.left.finish();
        open(&mut two, &files[2]);
        drop(two);
        drop(one);
        assert_eq!(window().last_time.len(), 2, "those of the window closed last");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_fork_leaves_no_message_with_the_original() {
        let root = std::env::temp_dir().join(format!("pier-ws-fork-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let original = root.join("a.jsonl");
        std::fs::write(&original, "").unwrap();
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        w.tabs = vec![Tab::offline(root.to_str().unwrap())];
        w.tabs[0].t.session_file = Some(original.clone());
        let now = Instant::now();
        w.update(now);
        // Pi gives the message back first, and says which file the fork has a moment later.
        w.tabs[0].input = "asked again".into();
        w.update(now);
        w.tabs[0].t.session_file = Some(root.join("fork.jsonl"));
        w.update(now + std::time::Duration::from_secs(2));
        assert!(w.left.message(&std::fs::canonicalize(&original).unwrap()).is_none());
        assert_eq!(w.tabs[0].input, "asked again");
        drop(w);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_conversations_open_when_pier_stopped_are_offered_until_one_is_opened() {
        let root = std::env::temp_dir().join(format!("pier-ws-open-again-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let files: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| root.join(format!("{n}.jsonl"))).collect();
        let open = |w: &mut Workspace, file: &Path| {
            std::fs::write(file, "").unwrap();
            let mut tab = Tab::offline(root.to_str().unwrap());
            tab.t.session_file = Some(file.to_path_buf());
            w.push(tab);
            w.update(Instant::now());
        };
        let start = || Workspace::new(vec![], root.join("recent.json"));
        let mut w = start();
        files.iter().for_each(|f| open(&mut w, f));
        drop(w);
        let mut idle = start();
        assert_eq!(idle.last_time, files.iter().map(|f| (root.clone(), f.clone())).collect::<Vec<_>>());
        idle.update(Instant::now());
        drop(idle);
        std::fs::remove_file(&files[1]).unwrap();
        let mut w = start();
        assert_eq!(w.last_time.len(), 2, "kept by a window that opened nothing; the one deleted is not offered");
        w.set_archived(&files[0], true);
        assert_eq!(w.last_time.len(), 1, "nor one archived since");
        w.set_archived(&files[0], false);
        open(&mut w, &files[2]);
        assert!(w.last_time.is_empty());
        drop(w);
        assert_eq!(start().last_time, [(root.clone(), files[2].clone())]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_last_conversation_closed_can_be_taken_back() {
        let file = |name: &str| std::env::temp_dir().join(format!("pier-ws-closed-{name}-{}.jsonl", std::process::id()));
        let copy = std::env::temp_dir().join(format!("pier-ws-closed-copy-{}", std::process::id()));
        std::fs::create_dir_all(&copy).unwrap();
        let here = std::env::temp_dir();
        let names = ["a", "b", "c", "d"];
        let mut w = ws(&[here.to_str().unwrap(), here.to_str().unwrap(), here.to_str().unwrap(), copy.to_str().unwrap()], 0);
        for (tab, name) in w.tabs.iter_mut().zip(names) {
            std::fs::write(file(name), "").unwrap();
            tab.t.session_file = Some(file(name));
        }
        // All let go: one still held by its Pi is not given back.
        for closing in names.map(|_| w.close(0)) {
            closing.join().unwrap();
        }
        std::fs::remove_file(file("c")).unwrap();
        std::fs::remove_dir(&copy).unwrap();
        let b = std::fs::canonicalize(file("b")).unwrap();
        lock(&w.closing).push(b);
        assert_eq!(w.take_closed(), None, "its Pi has not let go of it yet");
        lock(&w.closing).clear();
        assert_eq!(w.take_closed(), Some((here.clone(), file("b"))), "d's folder was discarded, c's file is gone");
        assert_eq!(w.take_closed(), Some((here, file("a"))));
        assert_eq!(w.take_closed(), None);
        std::fs::remove_file(file("a")).unwrap();
        std::fs::remove_file(file("b")).unwrap();
        std::fs::remove_file(file("d")).unwrap();
    }

    #[test]
    fn opening_records_the_folder_as_recent() {
        let root = std::env::temp_dir().join(format!("pier-ws-open-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut w = Workspace::new(vec![], root.join("recent.json"));
        w.push(Tab::offline(root.to_str().unwrap()));
        assert_eq!(w.recent, std::slice::from_ref(&root));
        assert_eq!(w.active, 0);

        // The sessions of every project are listed in the background; archiving hides one, next to recent.json.
        let other = root.join("other");
        std::fs::create_dir_all(&other).unwrap();
        w.recent.push(other.clone());
        let saved = |folder: &Path, text: &str| {
            let dir = sessions::dir_for(folder);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("pier-ws-{}.jsonl", std::process::id()));
            std::fs::write(&file, format!(r#"{{"type":"message","message":{{"role":"user","content":"{text}"}}}}"#)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30)); // one after the other, by date
            file
        };
        let (file, elsewhere) = (saved(&root, "find the zebra"), saved(&other, "a zebra too"));
        let settle = |w: &mut Workspace| {
            for _ in 0..100 {
                w.update(Instant::now());
                if !w.browser.loading && !w.browser.searching {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        };
        w.load_sessions(|| {});
        settle(&mut w);
        let listed: Vec<_> = w.browser.sessions.iter().map(|l| (l.session.title.as_str(), l.folder.as_path())).collect();
        assert_eq!(listed, [("a zebra too", other.as_path()), ("find the zebra", root.as_path())], "each with its project");
        w.browser.search("ZEBRA", || {});
        settle(&mut w);
        assert!(w.browser.found.as_ref().is_some_and(|(_, f)| f.contains_key(&file) && f.contains_key(&elsewhere)));
        w.browser.search("find", || {});
        w.browser.stop_search();
        settle(&mut w);
        assert!(w.browser.found.is_none(), "the words changed: a part of the answer is not the answer");
        w.set_archived(&file, true);
        assert!(Archive::load(root.join("archived.json")).contains(&file), "saved next to recent.json");
        drop(w);
        std::fs::remove_dir_all(sessions::dir_for(&root)).unwrap();
        std::fs::remove_dir_all(sessions::dir_for(&other)).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Left for a while, a conversation gives its Pi's memory back; shown again, it goes on as it was. A real Pi and a
    /// pretend model: nothing is paid.
    #[test]
    #[ignore = "needs Pi, a pretend model server and folders of its own: PI_CODING_AGENT_DIR, APPDATA, PIER_WORK"]
    fn a_real_pi_sleeps_and_wakes() {
        crate::diag::memory_only();
        let work = PathBuf::from(std::env::var_os("PIER_WORK").unwrap());
        let mut w = Workspace::new(vec!["--model".into(), "fake/fake-1".into()], work.join("../recent.json"));
        w.open(&work, Launch::New, || {});
        let until = |w: &mut Workspace, what: &str, ok: &dyn Fn(&Tab) -> bool| {
            let start = Instant::now();
            while !ok(&w.tabs[0]) {
                assert!(start.elapsed().as_secs() < 20, "{what}: {:?}", w.tabs[0].t.entries().last().map(|e| &e.text));
                w.update(Instant::now());
                w.flush();
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let later = || Instant::now() + REST + Duration::from_secs(1);
        until(&mut w, "ready", &|t| t.mode() == Some("Supervised"));
        assert!(w.rest(&[], later()).is_none() && !w.tabs[0].asleep(), "nothing saved yet: it stays");
        w.tabs[0].set_mode("plan");
        until(&mut w, "plan", &|t| t.mode() == Some("Plan"));
        w.tabs[0].input = "hello".into();
        w.tabs[0].submit();
        until(&mut w, "first answer", &|t| t.t.state() == State::Completed && t.canonical_file().is_some() && !t.checking());
        let (said, file) = (w.tabs[0].t.entries().len(), w.tabs[0].canonical_file().cloned());

        let id = w.tabs[0].id;
        w.rest(&[id], later());
        assert!(!w.tabs[0].asleep(), "on screen");
        w.tabs[0].used = Instant::now();
        w.rest(&[], later());
        assert!(w.tabs[0].asleep());
        assert_eq!(w.tabs[0].t.entries().len(), said, "it stays as it is on screen");
        // A name given from the list wakes it.
        w.tabs[0].rename("A new name");
        let start = Instant::now();
        while w.tabs[0].asleep() {
            w.rest(&[], Instant::now());
            std::thread::sleep(Duration::from_millis(20));
        }
        until(&mut w, "awake", &|t| t.mode() == Some("Plan") && t.title() == "A new name");
        println!("awake in {:?}", start.elapsed());
        assert_eq!((w.tabs[0].t.entries().len(), w.tabs[0].canonical_file().cloned()), (said, file));
        assert_eq!(w.tabs[0].t.model().map(|m| m.key()).as_deref(), Some("fake/fake-1"));
        w.tabs[0].input = "again".into();
        w.tabs[0].submit();
        until(&mut w, "second answer", &|t| t.t.state() == State::Completed && t.t.entries().len() > said + 1);
        assert!(w.tabs[0].t.entries().iter().all(|e| e.kind != crate::session::transcript::Kind::Error));
    }
}
