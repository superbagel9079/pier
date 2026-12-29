//! Which message broke the project. The folder as it was before each message is taken out of the restore points into a
//! copy of its own, and tried there, from now backwards, until one that works stands just before one that does not. The
//! project itself is never touched, and no model is asked.

use crate::checkpoint::{Done, Job, Repo, Worker};
use crate::command::quiet_command;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A command that takes longer waits for something nobody will give it.
pub(crate) const LONGEST: Duration = Duration::from_secs(600);
/// Of what git ignores, copied at most: dependencies, not data.
const COPIED: u64 = 3 * 1024 * 1024 * 1024;
/// What a command makes again by itself, left out of the copy.
const MADE: [&str; 18] = [
    "target",
    "dist",
    "build",
    "out",
    "bin",
    "obj",
    "coverage",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    ".parcel-cache",
    ".svelte-kit",
    ".gradle",
    ".vs",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
];
/// The end of what the command said, kept to be shown.
const SAID: usize = 2000;

/// How the project is tried.
#[derive(Clone, Debug, PartialEq)]
pub struct How {
    pub command: String,
    /// The user looks and says; else the command's own result does.
    pub look: bool,
}

/// What the search came to.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// It worked before the message `at` (its place among those given), and no more after. The files changed in between,
    /// with the lines added and removed.
    Broken {
        at: usize,
        files: Vec<(String, u64, u64)>,
        said: String,
        missing: Vec<String>,
    },
    /// Nothing is broken now.
    Works,
    /// It fails at every point tried. `missing`: what the copy went without.
    Never {
        said: String,
        missing: Vec<String>,
    },
    /// No message can be named, and why.
    Unsure(String),
    Failed(String),
}

/// Where a search is.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    /// The message before which the files now tried were saved; `None` for those of now, and while getting ready.
    pub before: Option<usize>,
    pub tries: usize,
    /// The program runs, or has: the user can look at it.
    pub running: bool,
    /// The end of what it said.
    pub said: String,
    /// The program the user should look at ended by itself, and not well.
    pub gone: bool,
    pub end: Option<End>,
}

/// A search under way or ended. Dropped, it stops, with all it started.
pub struct Search {
    pub how: How,
    /// Each restore point, first to last, with the words of the message it was taken before.
    pub points: Vec<(String, String)>,
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
    seen: Sender<bool>,
}

impl Search {
    /// `wake`: called when there is something new to show.
    pub fn start(worker: Arc<Worker>, points: Vec<(String, String)>, how: How, wake: impl Fn() + Send + 'static) -> Self {
        let ids = points.iter().map(|(id, _)| id.clone()).collect();
        let (search, sees) = Self::at(how, points, Progress::default());
        let run = Run { how: search.how.clone(), progress: search.progress.clone(), stop: search.stop.clone(), sees, wake: Box::new(wake) };
        std::thread::spawn(move || {
            let end = run.search(&worker, ids).unwrap_or_else(End::Failed);
            run.tell(|p| p.end = Some(end));
        });
        search
    }

    /// One that stands still at `progress` (a preview), and what hears the user's answers.
    pub fn at(how: How, points: Vec<(String, String)>, progress: Progress) -> (Self, Receiver<bool>) {
        let (seen, sees) = channel();
        (Self { how, points, progress: Arc::new(Mutex::new(progress)), stop: Default::default(), seen }, sees)
    }

    pub fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The user looked at what runs now: it `works`, or not.
    pub fn say(&self, works: bool) {
        self.progress().running = false; // asked once
        let _ = self.seen.send(works);
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The search's own thread.
struct Run {
    how: How,
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
    sees: Receiver<bool>,
    wake: Box<dyn Fn() + Send>,
}

impl Run {
    fn tell(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut self.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        (self.wake)();
    }

    fn search(&self, worker: &Worker, ids: Vec<String>) -> Result<End, String> {
        if names_folder(&self.how.command, worker.repo.work()) {
            return Err("the command names the project's own folder. Leave it out: Pier already runs it in the copy".into());
        }
        let (reply, saved) = channel();
        worker.send(Job::Snapshot, &reply);
        let now = match saved.recv() {
            Ok(Done::Snapshot(now)) => now?.id,
            _ => return Err("the files could not be saved first".into()),
        };
        if let Some(name) = worker.repo.nested(&now)?.first() {
            return Err(format!("the folder {name} keeps a git history of its own, so restore points do not hold its files"));
        }
        let states = states(&worker.repo, ids, now)?;
        let last = states.len() - 1;
        if last == 0 {
            return Err("no file changed since the first restore point".into());
        }
        let room = Room::new(&worker.repo)?;
        let (mut keep, missing) = self.bring(&worker.repo, &room)?;
        // What cargo built, it checks by itself. Maven would run the tests of another state.
        if !worker.repo.work().join("pom.xml").exists() {
            keep.push("target/".into());
        }
        let works = |i: usize| -> Result<bool, String> {
            let (id, before) = &states[i];
            room.repo.check_out(id, &keep)?;
            while self.sees.try_recv().is_ok() {} // said of the files before
            self.tell(|p| *p = Progress { before: *before, tries: p.tries + 1, running: true, ..Default::default() });
            self.works(&room)
        };
        let said = || self.progress.lock().map(|p| p.said.clone()).unwrap_or_default();
        // The user would not be looking for what broke something that works.
        if !self.how.look && works(last)? {
            return Ok(End::Works);
        }
        let Some(good) = narrow(last, works)? else { return Ok(End::Never { said: said(), missing }) };
        // A test that fails now and then would accuse anyone: both sides once more, in the other order.
        let mut broken = String::new();
        if !self.how.look {
            let fails = !works(good + 1)?;
            broken = said();
            if !fails || !works(good)? {
                return Ok(End::Unsure("The same files work once and fail once: this command cannot tell.".into()));
            }
        }
        // Every state is tried with the packages of now: with others in its lists, one may fail for that alone.
        let since = worker.repo.changes(&states[good + 1].0, &states[last].0)?;
        if let Some((list, ..)) = since.iter().find(|(path, ..)| lists_packages(path, worker.repo.work())) {
            return Ok(End::Unsure(format!(
                "The packages changed on the way ({list}), and the older files cannot be tried with those of now."
            )));
        }
        let files = worker.repo.changes(&states[good].0, &states[good + 1].0)?;
        let at = states[good].1.expect("only the last state, which does not work, is not a message's");
        Ok(End::Broken { at, files, said: broken, missing })
    }

    /// Copies what git ignores and a program may need (its dependencies, its settings). Returns what is there now, as
    /// `check_out` keeps it, and what was left out.
    // shortcut: a file git ignores that the command writes to (a database) goes changed from a try to the next.
    fn bring(&self, from: &Repo, room: &Room) -> Result<(Vec<String>, Vec<String>), String> {
        let (mut room_left, mut links, mut keep, mut missing) = (COPIED, vec![], vec![], vec![]);
        for name in from.ignored()? {
            let name = name.trim_end_matches('/');
            if MADE.contains(&name.rsplit('/').next().unwrap_or_default().to_lowercase().as_str()) {
                continue;
            }
            let (source, target) = (from.work().join(name), room.repo.work().join(name));
            if !fits(&source, &mut room_left, &mut links) {
                missing.push(name.to_owned());
                continue;
            }
            keep.push(format!("/{name}"));
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("cannot copy {name}: {e}"))?;
            }
            if source.is_symlink() {
                // Made again below.
            } else if source.is_dir() {
                wait(&self.stop, &mut copy_folder(&source, &target), &room.at.join("copied"), |child, _| {
                    Ok(child.is_some().then_some(true))
                })?;
            } else {
                let _ = std::fs::copy(&source, &target); // held by another program: the command says what it misses
            }
        }
        missing.extend(self.link(&links, from.work(), room)?);
        Ok((keep, missing))
    }

    /// Makes the project's `links` again in the copy, to the same place in it: as they are, they lead to the user's own
    /// files. Those that go out of the project are left out, and returned.
    fn link(&self, links: &[PathBuf], work: &Path, room: &Room) -> Result<Vec<String>, String> {
        let real = std::fs::canonicalize(work).map_err(|e| e.to_string())?;
        let (mut script, mut missing, mut made) = ("@echo off\r\nchcp 65001 >nul\r\n".to_owned(), vec![], vec![]);
        for link in links {
            let Ok(name) = link.strip_prefix(work) else { continue };
            let place = room.repo.work().join(name);
            let to = std::fs::canonicalize(link).ok().and_then(|to| Some(room.repo.work().join(to.strip_prefix(&real).ok()?)));
            match to {
                Some(_) if link.is_file() => drop(std::fs::copy(link, &place)),
                Some(to) => {
                    let line = format!("mklink /J \"{}\" \"{}\"\r\n", place.display(), to.display());
                    script.push_str(&line.replace('%', "%%"));
                    made.push((name, place));
                }
                None => missing.push(name.display().to_string()),
            }
        }
        if !made.is_empty() {
            let file = room.at.join("links.cmd");
            std::fs::write(&file, script).map_err(|e| e.to_string())?;
            wait(&self.stop, &mut shell(&format!("\"{}\"", file.display())), &room.at.join("copied"), |child, _| {
                Ok(child.is_some().then_some(true))
            })?;
        }
        missing.extend(made.into_iter().filter(|(_, place)| !place.is_symlink()).map(|(name, _)| name.display().to_string()));
        Ok(missing)
    }

    /// Whether the project, as it is in `room` now, works.
    fn works(&self, room: &Room) -> Result<bool, String> {
        let mut cmd = shell(&self.how.command);
        cmd.current_dir(room.repo.work());
        // Python: the code of this copy before that of the project, where an installed package points to it; and nothing
        // compiled from the files of another try.
        let path = std::env::join_paths([room.repo.work().join("src"), room.repo.work().to_path_buf()]).map_err(|e| e.to_string())?;
        cmd.env("PYTHONPATH", path).env("PYTHONDONTWRITEBYTECODE", "1");
        let output = room.at.join("output");
        let began = Instant::now();
        let mut told = Instant::now();
        let works = wait(&self.stop, unattended(&mut cmd), &output, |ended, last| {
            if last || told.elapsed() > Duration::from_millis(300) {
                told = Instant::now();
                let bytes = std::fs::read(&output).unwrap_or_default();
                let said = crate::text::tail(String::from_utf8_lossy(&bytes).trim_end(), 40, SAID);
                if self.progress.lock().is_ok_and(|p| p.said != said) {
                    self.tell(|p| p.said = said);
                }
            }
            if self.how.look {
                if ended == Some(false) && self.progress.lock().is_ok_and(|p| !p.gone) {
                    self.tell(|p| p.gone = true);
                }
                return Ok(self.sees.try_recv().ok());
            }
            if ended.is_none() && began.elapsed() > LONGEST {
                return Err(too_long());
            }
            Ok(ended)
        });
        self.tell(|p| p.running = false);
        works
    }
}

/// Set for a command nobody attends to.
pub(crate) fn unattended(cmd: &mut std::process::Command) -> &mut std::process::Command {
    // Set, or a test program goes on watching the files; but not "true", which makes some builds fail for a warning.
    crate::pi::process::python_speaks_utf8(cmd);
    cmd.env("CI", "false").env("NO_COLOR", "1")
}

pub(crate) fn too_long() -> String {
    format!("the command did not end after {} minutes", LONGEST.as_secs() / 60)
}

/// Runs `cmd`, what it says going to `output`, until `over` gives an answer: asked again and again with whether it
/// ended, and how (`true`: well); or until `stop`. What it started ends with it.
pub(crate) fn wait(
    stop: &AtomicBool,
    cmd: &mut std::process::Command,
    output: &Path,
    mut over: impl FnMut(Option<bool>, bool) -> Result<Option<bool>, String>,
) -> Result<bool, String> {
    let file = std::fs::File::create(output).map_err(|e| format!("cannot write what the command says: {e}"))?;
    let errors = file.try_clone().map_err(|e| e.to_string())?;
    cmd.stdin(Stdio::null()).stdout(file).stderr(errors);
    #[cfg(windows)]
    let job = crate::pi::process::Job::new().map_err(|e| e.to_string())?;
    let mut child = cmd.spawn().map_err(|e| format!("cannot run it: {e}"))?;
    #[cfg(windows)]
    let _ = job.assign(&child); // one that has ended already cannot be
    let answer = loop {
        if stop.load(Ordering::Relaxed) {
            break Err("stopped".into());
        }
        let ended = child.try_wait().map_err(|e| e.to_string())?.map(|status| status.success());
        match over(ended, ended.is_some()) {
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Ok(Some(answer)) => break Ok(answer),
            Err(e) => break Err(e),
        }
    };
    #[cfg(windows)]
    drop(job);
    let _ = child.kill();
    let _ = child.wait();
    answer
}

/// The different states of the files, first to last: each with the message after which they changed (its place in `ids`).
/// The last one, `now`, has none.
fn states(repo: &Repo, ids: Vec<String>, now: String) -> Result<Vec<(String, Option<usize>)>, String> {
    let points: Vec<_> = ids.into_iter().enumerate().map(|(i, id)| (id, Some(i))).chain([(now, None)]).collect();
    let trees = repo.trees(points.iter().map(|(id, _)| id.as_str()))?;
    let mut states: Vec<(String, Option<usize>)> = vec![];
    for (id, at) in points {
        let Some(tree) = trees.get(&id) else { continue }; // older than Settings keeps
        // The files of an earlier state again: what came in between changed nothing, or was undone.
        if let Some(back) = states.iter().position(|(before, _)| trees.get(before) == Some(tree)) {
            states.truncate(back);
        }
        states.push((id, at));
    }
    Ok(states)
}

/// The last state that works just before one that does not, `last` being one that does not. From the end, by bigger and
/// bigger steps (what broke did so lately, and a project made in this conversation did not work at its start either), then
/// by halves. `None`: none of those tried works.
fn narrow(last: usize, mut works: impl FnMut(usize) -> Result<bool, String>) -> Result<Option<usize>, String> {
    let (mut bad, mut step, mut tried) = (last, 1, vec![last]);
    let mut good = None;
    while bad > 0 && good.is_none() {
        let i = last.saturating_sub(step);
        if works(i)? {
            good = Some(i);
        } else {
            bad = i;
            tried.push(i);
            step *= 2;
        }
    }
    let mut good = match good {
        Some(good) => good,
        None => {
            // The last of those stepped over: the one after each has just been tried, or was before. Not all: a command that
            // cannot work in the copy fails everywhere.
            let mut found = None;
            for i in (0..last).rev().filter(|i| !tried.contains(i)).take(8) {
                if works(i)? {
                    found = Some(i);
                    break;
                }
            }
            return Ok(found);
        }
    };
    while bad - good > 1 {
        let middle = good + (bad - good) / 2;
        if works(middle)? { good = middle } else { bad = middle }
    }
    Ok(Some(good))
}

/// The folder a search tries things in, removed with it.
struct Room {
    at: PathBuf,
    repo: Repo,
    /// Open as long as the room is in use: Windows then does not let `sweep` rename it.
    held: Option<std::fs::File>,
}

impl Room {
    fn new(of: &Repo) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let at = dir().join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        // Its own name: some programs show it, or read it.
        let work = at.join(of.work().file_name().unwrap_or("project".as_ref()));
        std::fs::create_dir_all(&work).map_err(|e| format!("cannot make a copy of the project: {e}"))?;
        let held = std::fs::File::create(at.join("held")).map_err(|e| e.to_string())?;
        Ok(Self { repo: of.beside(&work, at.join("index")), at, held: Some(held) })
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.held = None;
        // The programs just ended may hold their files a moment more.
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.at).is_ok() || !self.at.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("pier-find-copies");
    }
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("pier").join("find")
}

/// Removes the copies left by a Pier that was closed or killed in the middle.
pub fn sweep() {
    for old in std::fs::read_dir(dir()).into_iter().flatten().flatten().map(|d| d.path()) {
        // Refused while another window uses it.
        let doomed = old.with_extension("deleting");
        if std::fs::rename(&old, &doomed).is_ok() {
            let _ = std::fs::remove_dir_all(&doomed);
        }
    }
}

/// Whether what is at `path` fits in `left` bytes, which it then takes. Links are not followed: they go to `links`.
fn fits(path: &Path, left: &mut u64, links: &mut Vec<PathBuf>) -> bool {
    fn size(path: &Path, left: u64, links: &mut Vec<PathBuf>) -> Option<u64> {
        let meta = path.symlink_metadata().ok()?;
        if meta.is_symlink() {
            links.push(path.to_path_buf());
            return Some(0);
        }
        if !meta.is_dir() {
            return Some(meta.len()).filter(|n| *n <= left);
        }
        let mut sum = 0;
        for entry in std::fs::read_dir(path).ok()?.flatten() {
            sum += size(&entry.path(), left - sum, links)?;
        }
        Some(sum)
    }
    let before = links.len();
    let size = size(path, *left, links);
    match size {
        Some(n) => *left -= n,
        None => links.truncate(before),
    }
    size.is_some()
}

/// Whether `command` holds the path of `folder`: run in the copy, it would still work in the project.
fn names_folder(command: &str, folder: &Path) -> bool {
    let plain = |s: &str| s.replace('/', "\\").to_lowercase();
    plain(command).contains(plain(&folder.to_string_lossy()).trim_end_matches('\\'))
}

/// Whether the file at `path` says which packages the project in `folder` uses, the ones git ignores.
fn lists_packages(path: &str, folder: &Path) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    const LOCKS: [&str; 6] = ["package-lock.json", "npm-shrinkwrap.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb"];
    match name {
        // Changed for a script or a version too: the lock tells better.
        "package.json" => !LOCKS.iter().any(|lock| folder.join(lock).exists()),
        "pyproject.toml" | "uv.lock" | "poetry.lock" | "Pipfile.lock" | "composer.lock" | "Gemfile.lock" => true,
        _ => LOCKS.contains(&name) || (name.starts_with("requirements") && name.ends_with(".txt")),
    }
}

/// Below what the user does: a game, or Pi in the project itself.
#[cfg(windows)]
fn behind(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000 | 0x4000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
}

#[cfg(windows)]
pub(crate) fn shell(command: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = quiet_command("cmd");
    // As typed: `cmd` has its own way with quotes.
    cmd.raw_arg(format!("/D /S /C \"{command}\""));
    behind(&mut cmd);
    cmd
}

#[cfg(windows)]
fn copy_folder(from: &Path, to: &Path) -> std::process::Command {
    let mut cmd = quiet_command("robocopy");
    // Many files at once, no link (see `Run::link`), and no second try for one in use.
    cmd.arg(from).arg(to).args(["/E", "/XJ", "/MT:16", "/R:0", "/W:0", "/NFL", "/NDL", "/NJH", "/NJS", "/NP"]);
    behind(&mut cmd);
    cmd
}

#[cfg(not(windows))]
pub(crate) fn shell(command: &str) -> std::process::Command {
    let mut cmd = quiet_command("sh");
    cmd.args(["-c", command]);
    cmd
}

#[cfg(not(windows))]
fn copy_folder(from: &Path, to: &Path) -> std::process::Command {
    let mut cmd = quiet_command("cp");
    cmd.arg("-R").arg(from).arg(to);
    cmd
}

/// The command that most likely tests the project in `folder`.
pub fn likely(folder: &Path) -> &'static str {
    let has = |name: &str| folder.join(name).is_file();
    let script = |name: &str| {
        let package = std::fs::read(folder.join("package.json")).unwrap_or_default();
        serde_json::from_slice::<serde_json::Value>(&package).is_ok_and(|p| p["scripts"][name].is_string())
    };
    match () {
        () if has("Cargo.toml") => "cargo test",
        () if script("test") => "npm test",
        () if script("build") => "npm run build",
        () if has("go.mod") => "go test ./...",
        () if has("pyproject.toml") || has("pytest.ini") || has("setup.py") => "python -m pytest",
        () => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_narrowing_finds_a_change_from_good_to_bad_in_few_tries() {
        for last in 1..70 {
            for first_bad in 1..=last {
                let mut tries = 0;
                let found = narrow(last, |i| {
                    tries += 1;
                    Ok(i < first_bad)
                });
                assert_eq!(found, Ok(Some(first_bad - 1)), "{first_bad} of {last}");
                assert!(tries <= 13, "{tries} tries for {first_bad} of {last}");
            }
        }
        // A project made on the way: it did not work at its start either.
        assert_eq!(narrow(40, |i| Ok((10..33).contains(&i))), Ok(Some(32)));
        // Only a state the steps jump over works.
        assert_eq!(narrow(40, |i| Ok(i == 35)), Ok(Some(35)));
        assert_eq!(narrow(5, |_| Ok(false)), Ok(None));
        let mut tries = 0;
        let never = |_| {
            tries += 1;
            Ok(false)
        };
        assert_eq!(narrow(300, never), Ok(None));
        assert!(tries < 20, "a command that cannot work is not tried {tries} times");
    }

    /// A project whose `a.txt` takes each of `texts` in turn, saved before each message and changed after it.
    fn project(name: &str, texts: &[&str]) -> (PathBuf, Arc<Worker>, Vec<(String, String)>) {
        let root = std::env::temp_dir().join(format!("pier-find-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let work = root.join("my project");
        fs::create_dir_all(work.join("deps/one")).unwrap();
        fs::create_dir_all(work.join("target")).unwrap();
        fs::write(work.join(".gitignore"), "deps/\ntarget/\n.env\n").unwrap();
        fs::write(work.join("deps/one/i.js"), "dependency").unwrap();
        fs::write(work.join("target/old.txt"), "built").unwrap();
        fs::write(work.join(".env"), "KEY=1").unwrap();
        let repo = Repo::new(&root.join("shadow"), &work);
        let mut points = vec![];
        for (i, text) in texts.iter().enumerate() {
            fs::write(work.join("a.txt"), text).unwrap();
            if i + 1 < texts.len() {
                points.push((repo.snapshot().unwrap().id, format!("message {i}")));
            }
        }
        (root, Worker::start(repo, || {}), points)
    }

    fn end(search: &Search) -> End {
        let began = Instant::now();
        loop {
            if let Some(end) = search.progress().end.clone() {
                return end;
            }
            assert!(began.elapsed() < Duration::from_secs(60), "too long");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn told(command: &str) -> How {
        How { command: command.into(), look: false }
    }

    #[cfg(windows)]
    #[test]
    fn the_message_that_broke_it_is_found_and_the_project_not_touched() {
        let (root, worker, points) = project("found", &["good 1", "good 1", "good 2", "bad 3", "bad 4", "bad 5"]);
        // The dependencies and the settings are there, what a build makes is not.
        let command = r#"type "deps\one\i.js" && type .env && if exist target (exit 3) else findstr "good" a.txt"#;
        let search = Search::start(worker.clone(), points.clone(), told(command), || {});
        let End::Broken { at, files, .. } = end(&search) else { panic!("{:?}", search.progress()) };
        assert_eq!((at, search.points[at].1.as_str()), (2, "message 2"), "the files were good before it, bad after");
        assert_eq!(files, [("a.txt".to_owned(), 1, 1)]);
        let work = worker.repo.work();
        assert_eq!(fs::read_to_string(work.join("a.txt")).unwrap(), "bad 5");
        assert!(work.join("target/old.txt").exists());

        let search = Search::start(worker.clone(), points.clone(), told("exit 0"), || {});
        assert_eq!(end(&search), End::Works);
        let search = Search::start(worker.clone(), points, told("echo no luck& exit 1"), || {});
        assert_eq!(end(&search), End::Never { said: "no luck".into(), missing: vec![] });
        drop((search, worker));
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn the_user_can_look_and_say() {
        let (root, worker, points) = project("look", &["good 1", "good 2", "bad 3", "bad 4"]);
        // A program that goes on until it is told to end.
        let how = How { command: "type a.txt & ping -n 60 127.0.0.1 >nul".into(), look: true };
        let search = Search::start(worker.clone(), points, how, || {});
        let began = Instant::now();
        while search.progress().end.is_none() {
            assert!(began.elapsed() < Duration::from_secs(40), "too long");
            let said = Some(search.progress().clone()).filter(|p| p.running && !p.said.is_empty()).map(|p| p.said);
            if let Some(said) = said {
                search.say(said.contains("good"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let End::Broken { at, .. } = end(&search) else { panic!("{:?}", search.progress()) };
        assert_eq!(at, 1);
        drop((search, worker));
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_command_that_gives_another_result_the_second_time_accuses_nobody() {
        let (root, worker, points) = project("unsteady", &["good", "bad"]);
        // It works with the good files the first time only.
        let command = r#"findstr good a.txt && if exist ..\once (exit 1) else echo.>..\once"#;
        let search = Search::start(worker.clone(), points, told(command), || {});
        assert!(matches!(end(&search), End::Unsure(_)), "{:?}", search.progress());
        drop((search, worker));
        fs::remove_dir_all(&root).unwrap();
    }

    /// A folder of its own, changed by each of `steps` in turn: saved before each message, the first step being before all.
    #[cfg(windows)]
    fn history(name: &str, steps: &[&dyn Fn(&Path)]) -> (PathBuf, Arc<Worker>, Vec<(String, String)>) {
        let root = std::env::temp_dir().join(format!("pier-find-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let work = root.join("my project");
        fs::create_dir_all(&work).unwrap();
        let repo = Repo::new(&root.join("shadow"), &work);
        let mut points = vec![];
        for (i, step) in steps.iter().enumerate() {
            step(&work);
            if i + 1 < steps.len() {
                points.push((repo.snapshot().unwrap().id, format!("message {i}")));
            }
        }
        (root, Worker::start(repo, || {}), points)
    }

    #[cfg(windows)]
    fn write(work: &Path, name: &str, text: &str) {
        fs::create_dir_all(work.join(name).parent().unwrap()).unwrap();
        fs::write(work.join(name), text).unwrap();
    }

    #[cfg(windows)]
    fn junction(link: &Path, to: &Path) {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
        assert!(made.status.success());
    }

    /// The search over `steps` with `command`, and the folder it was in, to look at before it goes.
    #[cfg(windows)]
    fn after(name: &str, steps: &[&dyn Fn(&Path)], command: &str, look: impl FnOnce(End, &Path)) {
        let (root, worker, points) = history(name, steps);
        let search = Search::start(worker.clone(), points, told(command), || {});
        look(end(&search), worker.repo.work());
        drop((search, worker));
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    fn accused(end: End) -> usize {
        let End::Broken { at, .. } = end else { panic!("{end:?}") };
        at
    }

    /// npm workspaces: a package of the project itself, found through a link in the ignored `deps`.
    #[cfg(windows)]
    #[test]
    fn a_link_to_a_package_of_the_project_leads_to_the_one_of_the_copy() {
        let start = |w: &Path| {
            write(w, ".gitignore", "deps/\ndata\n");
            write(w, "packages/ui/i.txt", "good");
            fs::create_dir_all(w.join("deps")).unwrap();
            junction(&w.join("deps/ui"), &w.join("packages/ui"));
            // And one that goes out of the project.
            write(w, "../photos/keep.txt", "mine");
            junction(&w.join("data"), &w.join("../photos"));
        };
        let command = r"echo x> deps\ui\made.txt & del /q data\*.* 2>nul & if exist test.txt findstr good deps\ui\i.txt";
        after(
            "links",
            &[&start, &|w| write(w, "test.txt", "tests ui"), &|w| write(w, "b.txt", ""), &|w| write(w, "packages/ui/i.txt", "bad")],
            command,
            |end, work| {
                let End::Broken { missing, .. } = &end else { panic!("{end:?}") };
                assert_eq!(missing, &["data"]);
                assert_eq!(accused(end), 2, "not the message that added the test");
                assert!(!work.join("packages/ui/made.txt").exists(), "the command wrote in the project");
                assert!(work.join("../photos/keep.txt").exists(), "or emptied a folder of the user's");
            },
        );
    }

    #[cfg(windows)]
    #[test]
    fn what_a_try_leaves_does_not_make_the_next_fail() {
        // A test that makes a file and removes it at its end, which it does not reach once broken.
        let command =
            "if not exist test.txt exit 0\r\nif exist made.db exit 1\r\necho x> made.db\r\nfindstr good a.txt || exit 1\r\ndel made.db\r\n";
        after(
            "left",
            &[
                &|w| {
                    write(w, "a.txt", "good");
                    write(w, "check.cmd", command);
                },
                &|w| write(w, "test.txt", ""),
                &|w| write(w, "b.txt", ""),
                &|w| write(w, "a.txt", "bad"),
            ],
            r".\check.cmd",
            |end, _| assert_eq!(accused(end), 2),
        );
    }

    #[cfg(windows)]
    #[test]
    fn what_was_undone_accuses_nobody() {
        let text = |text: &'static str| move |w: &Path| write(w, "a.txt", text);
        // Broken by the first message, repaired by the second, then the files of before the second put back.
        after("undone", &[&text("good"), &text("bad"), &text("good again"), &text("bad")], "findstr good a.txt", |end, _| {
            assert_eq!(accused(end), 0);
        });
    }

    #[cfg(windows)]
    #[test]
    fn no_message_is_named_when_the_copy_cannot_tell() {
        let good = |w: &Path| write(w, "a.txt", "good");
        let bad = |w: &Path| write(w, "a.txt", "bad");
        let packages = |w: &Path| write(w, "package.json", "{}");
        after("packages", &[&good, &bad, &packages], "findstr good a.txt", |end, _| {
            assert!(matches!(&end, End::Unsure(why) if why.contains("package.json")), "{end:?}");
        });
        let git = |w: &Path| {
            assert!(quiet_command("git").args(["init", "-q", "app"]).current_dir(w).status().unwrap().success());
            write(w, "app/i.txt", "good");
        };
        after("nested", &[&good, &git], "exit 1", |end, _| {
            assert!(matches!(&end, End::Failed(why) if why.contains("app")), "{end:?}");
        });
        assert!(names_folder("cd C:/Work/Blog && npm test", Path::new(r"c:\work\blog")));
        assert!(!names_folder("npm test", Path::new(r"c:\work\blog")));
        assert!(lists_packages("web/requirements-dev.txt", Path::new("nowhere")) && !lists_packages("src/a.js", Path::new("nowhere")));
    }

    #[cfg(windows)]
    #[test]
    fn a_copy_in_use_is_not_swept() {
        let root = std::env::temp_dir().join(format!("pier-find-room-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let room = Room::new(&Repo::new(&root.join("shadow"), &root)).unwrap();
        // As one whose Pier is gone. Its name is out of the way of the other tests' copies.
        let old = dir().join(format!("{}-gone", std::process::id()));
        fs::create_dir_all(&old).unwrap();
        sweep();
        assert!(room.at.join("held").exists() && !old.exists());
        drop(room);
        fs::remove_dir_all(&root).unwrap();
    }
}
