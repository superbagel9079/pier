//! The saved sessions of one or more folders, listed and searched off the UI thread: there can be hundreds.

use super::lock;
use crate::pi::sessions::{self, SavedSession, TitleCache};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// A saved session as it is listed, with what the list needs prepared once.
pub struct Listed {
    pub session: SavedSession,
    /// The folder it was saved for: where it opens again.
    pub folder: PathBuf,
    /// To tell whether a tab has it open.
    pub canonical: Option<PathBuf>,
    /// For the title filter.
    pub title_lower: String,
}

impl Listed {
    fn new(session: SavedSession, folder: &Path) -> Self {
        Self {
            canonical: std::fs::canonicalize(&session.path).ok(),
            title_lower: session.title.to_lowercase(),
            folder: folder.to_path_buf(),
            session,
        }
    }
}

/// From the background threads, with the number of the listing or the search it belongs to.
enum Browsed {
    Listed(u64, PathBuf, Vec<Listed>),
    AllListed(u64),
    Found(u64, PathBuf, String),
    Searched(u64),
}

#[derive(Default)]
pub struct Browser {
    folders: Vec<PathBuf>,
    /// Newest first.
    pub sessions: Vec<Listed>,
    pub loading: bool,
    /// The last message search: its query, and the matching sessions so far with an excerpt.
    pub found: Option<(String, HashMap<PathBuf, String>)>,
    pub searching: bool,
    pub error: Option<String>,
    /// Titles already read, kept across openings so unchanged files are not read again.
    titles: Arc<Mutex<TitleCache>>,
    /// Bumped by each listing; only the latest one's lists are kept.
    listing: u64,
    /// Bumped by each search; an older one stops.
    search: Arc<AtomicU64>,
    results: Results,
}

struct Results {
    tx: Sender<Browsed>,
    rx: Receiver<Browsed>,
}

impl Default for Results {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx }
    }
}

impl Browser {
    /// Lists every session saved for `folders`, in the background, one folder after another; `wake` repaints as they
    /// come. A folder listed before keeps its list until the new one comes, so nothing flickers.
    pub fn load(&mut self, folders: Vec<PathBuf>, wake: impl Fn() + Send + 'static) {
        self.sessions.retain(|l| folders.contains(&l.folder));
        self.folders.clone_from(&folders);
        self.loading = true;
        self.listing += 1;
        let (listing, titles, tx) = (self.listing, Arc::clone(&self.titles), self.results.tx.clone());
        std::thread::spawn(move || {
            for folder in folders {
                let list = sessions::list_cached(&folder, usize::MAX, &mut lock(&titles));
                let list = list.into_iter().map(|s| Listed::new(s, &folder)).collect();
                let _ = tx.send(Browsed::Listed(listing, folder, list));
                wake();
            }
            let _ = tx.send(Browsed::AllListed(listing));
            wake();
        });
    }

    /// Searches the messages of the folders' sessions for `query`, the newest first, in the background; `wake`
    /// repaints at each one found and when done.
    pub fn search(&mut self, query: &str, wake: impl Fn() + Send + 'static) {
        self.stop_search();
        let query = query.trim().to_owned();
        if query.is_empty() {
            self.found = None;
            return;
        }
        self.found = Some((query.clone(), HashMap::new()));
        self.searching = true;
        let (search, latest) = (self.search.load(Ordering::Relaxed), Arc::clone(&self.search));
        let (folders, titles, tx) = (self.folders.clone(), Arc::clone(&self.titles), self.results.tx.clone());
        std::thread::spawn(move || {
            // Listed here too: the list may still be on its way.
            let list = |folder: &PathBuf| sessions::list_cached(folder, usize::MAX, &mut lock(&titles));
            let mut all: Vec<SavedSession> = folders.iter().flat_map(list).collect();
            all.sort_by_key(|s| std::cmp::Reverse(s.modified));
            for session in all {
                if latest.load(Ordering::Relaxed) != search {
                    return;
                }
                if let Some(excerpt) = sessions::search(&session.path, &query) {
                    let _ = tx.send(Browsed::Found(search, session.path, excerpt));
                    wake();
                }
            }
            let _ = tx.send(Browsed::Searched(search));
            wake();
        });
    }

    /// The words changed: a search still going stops, and what it had found, only a part, is dropped.
    pub fn stop_search(&mut self) {
        self.search.fetch_add(1, Ordering::Relaxed);
        if std::mem::take(&mut self.searching) {
            self.found = None;
        }
    }

    /// Takes in what the background threads finished.
    pub fn poll(&mut self) {
        let search = self.search.load(Ordering::Relaxed);
        while let Ok(msg) = self.results.rx.try_recv() {
            match msg {
                Browsed::Listed(n, folder, list) if n == self.listing => {
                    self.sessions.retain(|l| l.folder != folder);
                    self.sessions.extend(list);
                    self.sessions.sort_by_key(|l| std::cmp::Reverse(l.session.modified));
                }
                Browsed::AllListed(n) if n == self.listing => self.loading = false,
                Browsed::Found(n, path, excerpt) if n == search => {
                    if let Some((_, found)) = &mut self.found {
                        found.insert(path, excerpt);
                    }
                }
                Browsed::Searched(n) if n == search => self.searching = false,
                _ => {} // of an older listing or search
            }
        }
    }
}
