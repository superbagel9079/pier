//! Checkpoints: the project's files saved before each message, in a shadow git repository per folder under
//! `%APPDATA%\pier\checkpoints\`. The project's own git is never touched; `.gitignore` is honored; git must be installed.

use crate::command::quiet_command;
use crate::pi::process::fingerprint;
use crate::session::diff;
use crate::session::transcript::PATCH_MAX_LINES;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// A checkpoint that would save more than this (new or changed since the last one) is refused: a folder
/// without a `.gitignore` can hold build output or a whole home directory.
const MAX_FILES: usize = 20_000;
const MAX_BYTES: u64 = 500 * 1024 * 1024;
/// After a refusal for size, checkpoints are skipped this long instead of walking the whole folder at each message.
const TOO_BIG_RETRY: Duration = Duration::from_secs(300);
/// The last checkpoint. Those before it are held by this ref's log alone: git's cleanup drops the lines older than Settings
/// keeps restore points, then the checkpoints no line names (see `Repo::cleanup`).
const HEAD_REF: &str = "refs/pier/checkpoints";
/// A gitlink: a nested repository, recorded as a commit id, not as files.
const GITLINK_MODE: &str = "160000";

/// Touched each time Pier uses a shadow repository: what `prune` reads its age from.
const LAST_USED: &str = "pier-last-used";
/// Touched each time `prune` has packed a repository whole, and how often it does. What git runs by itself (`gc --auto`)
/// never deletes a dropped checkpoint from the packs.
const LAST_PACKED: &str = "pier-last-packed";
const PACK_EVERY: Duration = Duration::from_secs(7 * 24 * 3600);
/// Which message each checkpoint was taken before, one JSON line each: in the repository, so it goes with it.
const POINTS: &str = "points.jsonl";
const BEFORE: &str = "checkpoint";
const AFTER: &str = "after";
/// A repository being deleted by `prune` is first renamed with this extension.
const DELETING: &str = "deleting";

/// When a shadow repository was last used: the newest of the files a checkpoint rewrites. Not `HEAD_REF` alone: git's
/// cleanup (`gc --auto`, `pack-refs`) moves it into `packed-refs` and deletes the file.
fn last_used(repo: &Path) -> Option<std::time::SystemTime> {
    [repo.join(LAST_USED), repo.join(HEAD_REF), repo.join("packed-refs"), repo.join("index"), repo.join("HEAD")]
        .iter()
        .filter_map(|f| f.metadata().and_then(|m| m.modified()).ok())
        .max()
}

/// Deletes the shadow repositories under `root` unused for longer than `max_age`; returns how many. Each is renamed
/// first, so a tab that opens its folder meanwhile starts a new repository instead of writing into one being deleted
/// (and a repository git holds open cannot be renamed on Windows, so it stays). Leftovers of an interrupted
/// deletion go too. In those still in use, drops the checkpoints older than `max_age`.
pub fn prune(root: &Path, max_age: Duration) -> usize {
    let Ok(dirs) = std::fs::read_dir(root) else { return 0 };
    let stale = |repo: &Path| last_used(repo).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > max_age);
    let mut pruned = 0;
    for repo in dirs.filter_map(Result::ok).map(|d| d.path()) {
        if repo.extension().is_some_and(|x| x == DELETING) {
            let _ = std::fs::remove_dir_all(&repo);
            continue;
        }
        if !repo.extension().is_some_and(|x| x == "git") {
            continue;
        }
        if !stale(&repo) {
            pack_whole(repo, max_age);
            continue;
        }
        let mut doomed = repo.clone().into_os_string();
        doomed.push(format!(".{DELETING}"));
        let doomed = PathBuf::from(doomed);
        if std::fs::rename(&repo, &doomed).is_ok() && std::fs::remove_dir_all(&doomed).is_ok() {
            pruned += 1;
        }
    }
    pruned
}

/// Packs a repository used since the last time, once a week, without its checkpoints older than `max_age`.
fn pack_whole(git_dir: PathBuf, max_age: Duration) {
    let marker = git_dir.join(LAST_PACKED);
    if let Ok(packed) = marker.metadata().and_then(|m| m.modified())
        && (packed.elapsed().is_ok_and(|age| age < PACK_EVERY) || last_used(&git_dir).is_none_or(|used| used <= packed))
    {
        return;
    }
    let repo = Repo { work: git_dir.clone(), git_dir, index: None };
    // Two weeks: git's own margin, so nothing another window is saving just now is taken for a leftover.
    repo.cleanup(Some(max_age.as_secs() / (24 * 3600)), "--prune=2.weeks.ago");
    // After it: packing touches files `last_used` reads, and a folder no longer used would never grow old.
    let _ = std::fs::write(marker, b"");
}

/// What the project's git ignores by files the shadow repository does not see: its `.git/info/exclude`, and the
/// `.gitignore` of the folders above when the project is a part of a repository. These files (`.env.local`, say) must
/// stay out of checkpoints, or a restore would delete them as "created since". `None` when there are none.
fn project_excludes(work: &Path) -> Result<Option<String>, String> {
    let Some((top, dot_git)) = work.ancestors().map(|d| (d, d.join(".git"))).find(|(_, g)| g.exists()) else { return Ok(None) };
    // One there and unreadable (held by another program) is no empty one: all it ignores would look new.
    let read = |file: PathBuf| match file.is_file() {
        true => std::fs::read(&file)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| format!("cannot read {}: {e}", file.display())),
        false => Ok(String::new()),
    };
    let mut out = vec![seen_from(&read(common_dir(&dot_git).join("info").join("exclude"))?, top, work)];
    let above: Vec<&Path> = work.ancestors().skip(1).take_while(|d| d.starts_with(top)).collect();
    // The nearest last: it has the last word, as in git.
    for d in above.iter().rev() {
        out.push(seen_from(&read(d.join(".gitignore"))?, d, work));
    }
    out.retain(|t| !t.is_empty());
    Ok((!out.is_empty()).then(|| out.join("\n")))
}

/// The folder a `.git` keeps `info` in: itself, or for a linked worktree (where it is a file) the main repository's.
pub(crate) fn common_dir(dot_git: &Path) -> PathBuf {
    let Ok(link) = std::fs::read_to_string(dot_git) else { return dot_git.to_path_buf() };
    let own = dot_git.with_file_name("").join(link.trim().trim_start_matches("gitdir:").trim());
    match std::fs::read_to_string(own.join("commondir")) {
        Ok(common) => own.join(common.trim()),
        Err(_) => own,
    }
}

/// The ignore patterns written in `from`, for the folder `work` under it: one that names a place under `work` from
/// there, one that names another place dropped, the others as they are (they mean the same everywhere). One for all files
/// (`*`, in a home folder kept in git) is dropped too: nothing would be saved, with no word of it.
fn seen_from(patterns: &str, from: &Path, work: &Path) -> String {
    if from == work {
        return patterns.to_owned();
    }
    let inside = work.strip_prefix(from).unwrap_or(Path::new("")).to_string_lossy().replace('\\', "/") + "/";
    let seen = |line: &str| {
        let (not, p) = line.strip_prefix('!').map_or(("", line), |p| ("!", p));
        let anywhere =
            p.trim().is_empty() || p.starts_with('#') || p.starts_with("**/") || !p.trim_end().trim_end_matches('/').contains('/');
        if anywhere {
            return Some(line.to_owned());
        }
        p.trim_start_matches('/').strip_prefix(&inside).filter(|p| !p.trim().is_empty()).map(|p| format!("{not}/{p}"))
    };
    let all = |p: &str| {
        let p = p.trim().trim_start_matches('/');
        p.starts_with('*') && p.chars().all(|c| matches!(c, '*' | '/' | '.'))
    };
    patterns.lines().filter_map(seen).filter(|p| !all(p)).collect::<Vec<_>>().join("\n")
}

/// Removes `dir` when it holds nothing but empty folders. Links are not followed: one makes it hold something.
fn remove_empty(dir: &Path) -> bool {
    let real_dir = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_dir());
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().all(|e| real_dir(&e.path()) && remove_empty(&e.path())) && std::fs::remove_dir(dir).is_ok()
}

/// A lock older than this was left by a git that was killed: nothing Pier runs here takes as long.
const LOCK_LEFT: Duration = Duration::from_secs(600);
/// How long another Pier window's git is waited for.
const LOCK_WAIT: Duration = Duration::from_secs(5);

pub fn dir() -> PathBuf {
    crate::files::data_dir().join("checkpoints")
}

/// A checkpoint taken: its id, and the files another program held locked (left out of it).
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub id: String,
    pub locked: Vec<String>,
}

/// What a run changed in a document (Word, Excel, PowerPoint, PDF).
#[derive(Debug, Clone, PartialEq)]
pub struct Reworked {
    /// From the folder, with `/`.
    pub path: String,
    pub diff: String,
    /// Lines added and removed in `diff`.
    pub counts: (usize, usize),
}

/// More documents than this in one run are listed, not compared.
const COMPARED: usize = 30;
/// Nor is a document of more bytes.
const COMPARED_BYTES: usize = 30 * 1024 * 1024;

#[derive(Clone)]
pub struct Repo {
    git_dir: PathBuf,
    work: PathBuf,
    /// Git's list of the files in `work`, when it is not the folder's own (see `beside`).
    index: Option<PathBuf>,
}

impl Repo {
    /// The shadow repository for `work`, under `root`; created on first use.
    pub fn new(root: &Path, work: &Path) -> Self {
        let key = std::fs::canonicalize(work).unwrap_or_else(|_| work.to_path_buf()).to_string_lossy().to_lowercase();
        Self { git_dir: root.join(format!("{:016x}.git", fingerprint(key.as_bytes()))), work: work.to_path_buf(), index: None }
    }

    pub fn work(&self) -> &Path {
        &self.work
    }

    /// The same checkpoints, to be taken out into the folder `work` rather than the project's.
    pub fn beside(&self, work: &Path, index: PathBuf) -> Self {
        Self { git_dir: self.git_dir.clone(), work: work.to_path_buf(), index: Some(index) }
    }

    /// Makes the files saved in `id` those of this folder, which must not be the project's: the rest goes, but for `keep`
    /// (paths from the folder, or a name found anywhere).
    pub fn check_out(&self, id: &str, keep: &[String]) -> Result<(), String> {
        assert!(self.index.is_some(), "never over the user's files");
        let keep: Vec<String> = keep.iter().map(|k| format!("--exclude={}", k.replace('\\', "\\\\").replace('[', "\\["))).collect();
        let clean: Vec<&str> = ["clean", "-ffdxq"].into_iter().chain(keep.iter().map(String::as_str)).collect();
        let mut tries = 0;
        loop {
            let done = self.git(&["read-tree", "--reset", "-u", id], None).and_then(|_| self.git(&clean, None));
            // A program just ended may hold its files a moment more.
            if done.is_ok() || tries == 10 {
                return done.map(|_| ());
            }
            tries += 1;
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The folders of checkpoint `id`, the last one saved, that are git repositories of their own: it does not hold their files.
    pub fn nested(&self, id: &str) -> Result<Vec<String>, String> {
        let names = |out: Vec<u8>| -> Vec<String> {
            out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect()
        };
        let saved = names(self.git(&["ls-tree", "-r", "-z", id], None)?);
        let linked =
            saved.iter().filter(|line| line.starts_with(GITLINK_MODE)).filter_map(|line| Some(line.split_once('\t')?.1.to_owned()));
        // One without a commit yet cannot even be named in a checkpoint.
        let left = names(self.git(&["ls-files", "-z", "--others", "--exclude-standard", "--directory"], None)?);
        Ok(linked.chain(left.into_iter().filter(|p| p.ends_with('/') && self.work.join(p).join(".git").exists())).collect())
    }

    /// What git ignores in the folder: files, and whole folders with a `/` at the end.
    pub fn ignored(&self) -> Result<Vec<String>, String> {
        let out = self.git(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"], None)?;
        Ok(out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
    }

    /// What tells the files of each checkpoint from another's; nothing for one that is gone.
    pub fn trees<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Result<HashMap<String, String>, String> {
        let ids = ids.collect::<Vec<_>>().join("\n");
        let out = self
            .git(&["rev-list", "--no-walk", "--ignore-missing", "--no-commit-header", "--format=%H %T", "--stdin"], Some(ids.as_bytes()))?;
        Ok(String::from_utf8_lossy(&out).lines().filter_map(|l| l.split_once(' ')).map(|(id, t)| (id.into(), t.into())).collect())
    }

    /// The files that changed from checkpoint `a` to `b`, with the lines added and removed (none counted in a binary one).
    pub fn changes(&self, a: &str, b: &str) -> Result<Vec<(String, u64, u64)>, String> {
        let out = self.git(&["diff", "--numstat", "-z", "--no-renames", a, b], None)?;
        let read = |line: &[u8]| {
            let line = String::from_utf8_lossy(line);
            let mut parts = line.splitn(3, '\t');
            let mut count = || parts.next().map(|n| n.parse().unwrap_or(0));
            let (added, removed) = (count()?, count()?);
            Some((parts.next()?.to_owned(), added, removed))
        };
        Ok(out.split(|b| *b == 0).filter_map(read).collect())
    }

    /// Whether a file changed since checkpoint `from`, of those `counts` says yes to.
    fn moved(&self, from: &str, counts: impl Fn(&[u8]) -> bool) -> Result<bool, String> {
        self.init()?;
        // Since the last checkpoint, then from `from` to it: another message may have been sent meanwhile.
        let now = self.git(&["ls-files", "-z", "--modified", "--others", "--exclude-standard"], None)?;
        let before = self.git(&["diff", "--cached", "--name-only", "-z", from], None)?;
        Ok([now, before].iter().flat_map(|list| list.split(|b| *b == 0)).any(|f| !f.is_empty() && counts(f)))
    }

    /// The documents made or changed from checkpoint `a` to `b`.
    fn reworked(&self, a: &str, b: &str) -> Result<Vec<Reworked>, String> {
        let raw = self.git(&["diff", "--raw", "-z", "--no-renames", "--no-abbrev", "--diff-filter=AM", a, b], None)?;
        let mut fields = raw.split(|b| *b == 0).filter(|f| !f.is_empty());
        let mut out = vec![];
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            if !is_document(path) {
                continue;
            }
            let (meta, path) = (String::from_utf8_lossy(meta), String::from_utf8_lossy(path).into_owned());
            let ids: Vec<&str> = meta.split(' ').collect();
            let [_, _, old, new, how] = ids[..] else { continue };
            let old = (how != "A").then_some(old);
            let size = |id: &str| self.text(&["cat-file", "-s", id])?.parse::<usize>().map_err(|e| e.to_string());
            let bytes = |id: &str| self.git(&["cat-file", "blob", id], None);
            let diff = if out.len() >= COMPARED {
                "(Not compared: many documents changed at once.)".to_owned()
            } else if size(new)?.max(old.map_or(Ok(0), size)?) > COMPARED_BYTES {
                "(Not compared: it is too big.)".to_owned()
            } else {
                crate::document::compared(Path::new(&path), old.map(bytes).transpose()?, bytes(new)?)
            };
            let counts = diff::counts(&diff);
            out.push(Reworked { path, counts, diff: diff::cap_lines(diff, PATCH_MAX_LINES) });
        }
        Ok(out)
    }

    /// Identifies the folder: two spellings of one folder give the same value.
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// Runs git on the shadow repository: whether it succeeded, its output and its errors.
    fn run(&self, args: &[&str], stdin: Option<&[u8]>) -> Result<(bool, Vec<u8>, String), String> {
        let mut cmd = quiet_command("git");
        cmd.arg("--git-dir")
            .arg(&self.git_dir)
            .arg("--work-tree")
            .arg(&self.work)
            .arg("--literal-pathspecs") // a file named `*.rs` is that file, not a pattern
            // Exact bytes back on restore, long Windows paths, and no fsmonitor daemon from the user's config.
            .args(["-c", "core.autocrlf=false", "-c", "core.safecrlf=false", "-c", "core.longpaths=true", "-c", "core.fsmonitor=false"])
            .args(["-c", "core.quotepath=false"])
            // The user's hooks (a global `core.hooksPath`) are for their repositories, not this one.
            .args(["-c", &format!("core.hooksPath={}", self.git_dir.join("no-hooks").display())])
            .args(args)
            .current_dir(&self.work)
            .env("GIT_AUTHOR_NAME", "Pier")
            .env("GIT_AUTHOR_EMAIL", "pier@localhost")
            .env("GIT_COMMITTER_NAME", "Pier")
            .env("GIT_COMMITTER_EMAIL", "pier@localhost")
            .stdin(if stdin.is_some() { process::Stdio::piped() } else { process::Stdio::null() })
            .stdout(process::Stdio::piped())
            .stderr(process::Stdio::piped());
        if let Some(index) = &self.index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let mut child = cmd.spawn().map_err(|e| format!("cannot run git ({e}); is git installed?"))?;
        if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(bytes).map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        Ok((out.status.success(), out.stdout, String::from_utf8_lossy(&out.stderr).into_owned()))
    }

    fn git(&self, args: &[&str], stdin: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let (ok, out, err) = self.run(args, stdin)?;
        if !ok {
            return Err(format!("git {}: {}", args[0], err.lines().next().unwrap_or("failed")));
        }
        Ok(out)
    }

    /// `git add` that skips files another program holds open instead of failing; returns the output and the skipped files.
    fn add(&self, args: &[&str]) -> Result<(Vec<u8>, Vec<String>), String> {
        let (ok, out, err) = self.run(args, None)?;
        let locked: Vec<String> =
            err.lines().filter_map(|l| l.strip_prefix("error: unable to index file '")?.strip_suffix('\'')).map(str::to_owned).collect();
        if ok || !locked.is_empty() {
            return Ok((out, locked));
        }
        Err(format!("git add: {}", err.lines().next().unwrap_or("failed")))
    }

    fn text(&self, args: &[&str]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.git(args, None)?).trim().to_owned())
    }

    /// Creates the repository on first use; each time, marks it as in use (see `prune`) and brings the project's own
    /// excludes over (see `project_excludes`).
    fn init(&self) -> Result<(), String> {
        if !self.git_dir.join("HEAD").is_file() {
            std::fs::create_dir_all(&self.git_dir).map_err(|e| e.to_string())?;
            // The project's .gitattributes must not change what is saved (line ends, LFS): a restore gives the same
            // bytes back. Only from the start: a repository made before holds files saved the other way.
            std::fs::create_dir_all(self.git_dir.join("info"))
                .and_then(|()| {
                    std::fs::write(self.git_dir.join("info").join("attributes"), "* -text -ident -filter -working-tree-encoding\n")
                })
                .map_err(|e| format!("cannot set up restore points: {e}"))?;
            let out = quiet_command("git")
                .args(["init", "--bare", "--quiet"])
                .arg(&self.git_dir)
                .stdin(process::Stdio::null())
                .output()
                .map_err(|e| format!("cannot run git ({e}); is git installed?"))?;
            if !out.status.success() {
                return Err(format!("git init: {}", String::from_utf8_lossy(&out.stderr).trim()));
            }
        }
        let _ = std::fs::write(self.git_dir.join(LAST_USED), b"");
        self.free_index();
        let exclude = self.git_dir.join("info").join("exclude");
        let wanted = project_excludes(&self.work)?.unwrap_or_default();
        if std::fs::read_to_string(&exclude).ok().as_deref() != Some(wanted.as_str()) {
            // Fails closed: without them, a restore could delete what the project's git ignores.
            std::fs::create_dir_all(self.git_dir.join("info"))
                .and_then(|()| std::fs::write(&exclude, &wanted))
                .map_err(|e| format!("cannot copy the project's .git/info/exclude: {e}"))?;
        }
        Ok(())
    }

    /// Waits for another window's git to be done with the index, and removes the lock of one that was killed: left
    /// there, it would refuse every checkpoint of this folder from then on.
    fn free_index(&self) {
        let lock = self.git_dir.join("index.lock");
        let start = Instant::now();
        while let Ok(made) = lock.metadata().and_then(|m| m.modified()) {
            if made.elapsed().is_ok_and(|age| age > LOCK_LEFT) {
                let _ = std::fs::remove_file(&lock);
                return;
            }
            if start.elapsed() > LOCK_WAIT {
                return; // git says it
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Whether the folder changed since the last checkpoint. Refuses one that would save too much (see `MAX_FILES`).
    fn changed(&self) -> Result<bool, String> {
        let (listed, locked) = self.add(&["add", "--all", "--dry-run", "--ignore-errors"])?;
        let listed = String::from_utf8_lossy(&listed);
        let (mut files, mut bytes) = (0usize, 0u64);
        for line in listed.lines() {
            let Some(path) = line.strip_prefix("add '").and_then(|l| l.strip_suffix('\'')) else { continue };
            files += 1;
            bytes += std::fs::metadata(self.work.join(path)).map(|m| m.len()).unwrap_or(0);
        }
        if files > MAX_FILES || bytes > MAX_BYTES {
            return Err(format!(
                "{TOO_BIG}{files} files, {} MB to save (limits {MAX_FILES} files, {} MB); a .gitignore can leave build output out",
                bytes / (1024 * 1024),
                MAX_BYTES / (1024 * 1024)
            ));
        }
        Ok(!listed.trim().is_empty() || !locked.is_empty())
    }

    /// The folder's files, `/`-separated and sorted, without ignored ones (for `@` mentions); at most `MAX_FILES`.
    pub fn list_files(&self) -> Result<Vec<String>, String> {
        self.init()?;
        // Saved by the last checkpoint, or new since; a file deleted since the checkpoint is filtered out below.
        let out = self.git(&["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"], None)?;
        let mut files: Vec<String> = out
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .filter(|p| self.work.join(p).is_file())
            .take(MAX_FILES)
            .collect();
        files.sort();
        Ok(files)
    }

    /// Saves the folder's files as they are now.
    pub fn snapshot(&self) -> Result<Saved, String> {
        self.init()?;
        let locked = if self.changed()? { self.add(&["add", "--all", "--ignore-errors"])?.1 } else { Vec::new() };
        let tree = self.text(&["write-tree"])?;
        // The files it could not read, kept with it: a restore must not take them for new ones and delete them.
        // And first what was ignored from outside the folder: a file it no longer hides is not a new one.
        let exclude = std::fs::read(self.git_dir.join("info").join("exclude")).unwrap_or_default();
        let title = format!("pier checkpoint {:016x}", fingerprint(&exclude));
        // The same files saved twice within a second would share one id without it. No file has a `*` in its name.
        let moment = format!("* {:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default());
        let lines: Vec<&str> = std::iter::once(title.as_str()).chain(locked.iter().map(String::as_str)).chain([moment.as_str()]).collect();
        // On its input: a command line has no room for hundreds of names.
        let id = String::from_utf8_lossy(&self.git(&["commit-tree", &tree], Some(lines.join("\n").as_bytes()))?).trim().to_owned();
        self.git(&["update-ref", "--create-reflog", HEAD_REF, &id], None)?;
        Ok(Saved { id, locked })
    }

    /// Writes down that checkpoint `id` was taken before (`BEFORE`) the message Pi keeps with the time `sent_at`, or once its
    /// run had ended (`AFTER`).
    fn note(&self, sent_at: u64, when: &str, id: &str) -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().append(true).create(true).open(self.git_dir.join(POINTS))?;
        file.write_all(format!("{}\n", serde_json::json!({ "message": sent_at, when: id })).as_bytes())
    }

    /// The checkpoints written down (`when`: `BEFORE` or `AFTER`) and still there, by the time of their message.
    // shortcut: the lines of those dropped stay, about 80 bytes each; leave them out in `cleanup` if the file gets big.
    fn points(&self, when: &str) -> HashMap<u64, String> {
        let lines = std::fs::read_to_string(self.git_dir.join(POINTS)).unwrap_or_default();
        let read = |line: &str| {
            let v: serde_json::Value = serde_json::from_str(line).ok()?;
            let id = v[when].as_str().filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit()))?;
            Some((v["message"].as_u64()?, id.to_owned()))
        };
        let mut points: HashMap<u64, String> = lines.lines().filter_map(read).collect();
        if !points.is_empty() {
            let ids = points.values().map(String::as_str).collect::<Vec<_>>().join("\n");
            let there = self.git(&["rev-list", "--no-walk", "--ignore-missing", "--stdin"], Some(ids.as_bytes())).unwrap_or_default();
            let there: HashSet<&str> = std::str::from_utf8(&there).unwrap_or_default().lines().collect();
            points.retain(|_, id| there.contains(id.as_str()));
        }
        points
    }

    /// Runs git's cleanup, which drops the restore points older than `days` (`None`: none of them). `how`: `--auto`, only
    /// once thousands of objects are loose, or all of it. It can take seconds: never before a message leaves.
    fn cleanup(&self, days: Option<u64>, how: &str) {
        // Git takes a date before 1970 for now, and would drop everything.
        let age = days.map_or_else(|| "never".to_owned(), |d| format!("{}.days", d.clamp(1, 3650)));
        let (seen, unseen) = (format!("gc.reflogExpire={age}"), format!("gc.reflogExpireUnreachable={age}"));
        let _ = self.run(&["-c", &seen, "-c", &unseen, "gc", how, "--quiet"], None);
    }

    /// Puts the files back as at `to`; `now` is the undo checkpoint taken just before. Newer files are removed, except
    /// nested repositories and files under a changed `.gitignore`, and nothing `now` does not hold is written over.
    /// Best effort: returns the files left as is.
    pub fn restore(&self, to: &str, now: &str) -> Result<Vec<String>, String> {
        if self.git(&["cat-file", "-e", &format!("{to}^{{commit}}")], None).is_err() {
            return Err("this restore point is gone: it was older than Settings says to keep".into());
        }
        let raw = self.git(&["diff", "--raw", "-z", "--no-renames", "--no-abbrev", to, now], None)?;
        // `-z --raw`: ":<old mode> <new mode> <old id> <new id> <status>\0<path>\0" per change.
        let mut fields = raw.split(|b| *b == 0).filter(|f| !f.is_empty());
        let (mut back, mut created, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        let mut kept = Vec::new();
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let meta = String::from_utf8_lossy(meta);
            let parts: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let path = String::from_utf8_lossy(path).into_owned();
            match (parts.get(4).copied(), parts.get(1).copied()) {
                (Some("A"), Some(GITLINK_MODE)) => {}
                (Some("A"), _) => created.push(path),
                (Some("D"), _) => gone.push(path),
                // Its folder would be deleted for the file it was, and the undo has none of its files.
                (Some("T"), Some(GITLINK_MODE)) => kept.push(format!("{path} (kept: it is a git repository of its own now)")),
                _ => back.push(path),
            }
        }
        // Folders (as path prefixes, "" for the top) whose .gitignore changed: conservative, files there are kept.
        let changed_ignores: Vec<String> = back
            .iter()
            .chain(&created)
            .chain(&gone)
            .filter(|p| *p == ".gitignore" || p.ends_with("/.gitignore"))
            .map(|p| p[..p.len() - ".gitignore".len()].to_owned())
            .collect();
        // Locked then: neither removed as new, nor put back older than it was. Locked now: the undo has no copy of it.
        let message = |id: &str| self.text(&["log", "-1", "--format=%B", id]);
        let messages = [message(to)?, message(now)?];
        let locked: Vec<String> = messages.iter().flat_map(|m| m.lines().skip(1)).map(str::to_owned).collect();
        // `None` for one saved before the title held it: taken for the same.
        let ignored = |m: &str| m.lines().next()?.strip_prefix("pier checkpoint ").map(str::to_owned);
        let ignores_moved = matches!((ignored(&messages[0]), ignored(&messages[1])), (Some(a), Some(b)) if a != b);
        // Only files really inside the folder are deleted: not through a junction or link to elsewhere.
        let base = std::fs::canonicalize(&self.work).map_err(|e| format!("cannot find the folder: {e}"))?;
        for list in [&mut created, &mut back, &mut gone] {
            for path in list.extract_if(.., |p| locked.contains(p)) {
                kept.push(format!("{path} (kept: another program held it when the files were saved)"));
            }
        }
        for path in created {
            if ignores_moved {
                kept.push(format!("{path} (kept: what git ignores above the folder changed since)"));
                continue;
            }
            if changed_ignores.iter().any(|dir| path.starts_with(dir)) {
                kept.push(format!("{path} (kept: a .gitignore above it changed since)"));
                continue;
            }
            let full = self.work.join(&path);
            if full.is_dir() || full.symlink_metadata().is_err() {
                continue; // a folder, or already gone
            }
            let inside = full.parent().and_then(|p| std::fs::canonicalize(p).ok()).is_some_and(|p| p.starts_with(&base));
            if !inside {
                kept.push(format!("{path} (not removed: it lies outside the folder, through a link)"));
                continue;
            }
            if let Err(e) = std::fs::remove_file(&full) {
                kept.push(format!("{path} (not removed: {e})"));
            }
        }
        // Not in `now`: what stands in their place, if anything, is in no checkpoint (ignored, say).
        for path in gone {
            match self.in_the_way(&path) {
                Some(why) => kept.push(format!("{path} (not put back: {why})")),
                None => back.push(path),
            }
        }
        if !back.is_empty() {
            let list: Vec<u8> = back.iter().map(|p| p.as_bytes()).collect::<Vec<_>>().join(&0u8);
            let (ok, _, err) = self.run(&["checkout", to, "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&list))?;
            if !ok {
                // git puts back all it can: files in use are left, the rest is done.
                let failed: Vec<String> =
                    err.lines().filter_map(not_written).map(|p| format!("{p} (not put back: another program uses it)")).collect();
                if failed.is_empty() {
                    return Err(format!("git checkout: {}", err.lines().next().unwrap_or("failed")));
                }
                kept.extend(failed);
            }
        }
        Ok(kept)
    }

    /// Why a file that is gone cannot be put back at `path` without writing over something. Empty folders give way.
    fn in_the_way(&self, path: &str) -> Option<&'static str> {
        let full = self.work.join(path);
        let above = full.ancestors().skip(1).take_while(|d| *d != self.work);
        for dir in above {
            match dir.symlink_metadata() {
                Ok(m) if m.is_symlink() => return Some("its folder is a link to elsewhere now"),
                Ok(m) if !m.is_dir() => return Some("a file has taken its folder's place"),
                _ => {}
            }
        }
        match full.symlink_metadata() {
            Err(_) => None,
            Ok(m) if m.is_dir() && remove_empty(&full) => None,
            Ok(_) => Some("something else is there now, and the undo does not have it"),
        }
    }
}

/// Whether git's `path` is of a document Pier reads. Not the `~$` Office keeps beside one that is open.
fn is_document(path: &[u8]) -> bool {
    let path = String::from_utf8_lossy(path);
    let path = Path::new(&*path);
    crate::document::kind(path).is_some() && !crate::text::file_name(path).starts_with("~$")
}

/// The file a line of `git checkout`'s errors says could not be written.
fn not_written(line: &str) -> Option<&str> {
    let line = line.strip_prefix("error: ")?;
    match line.strip_prefix("unable to unlink old '") {
        Some(rest) => rest.split_once("': ").map(|(path, _)| path),
        None => line.strip_prefix("unable to create file ")?.rsplit_once(": ").map(|(path, _)| path),
    }
}

/// How many days Settings keeps restore points, read each time: another Pier window may have changed it. `None` when it
/// cannot be read: nothing is dropped on a guess.
fn days_kept() -> Option<u64> {
    if cfg!(test) {
        return None;
    }
    let (settings, error) = crate::settings::load(&crate::settings::path());
    error.is_none().then_some(settings.restore_points_days)
}

/// Start of the error when a checkpoint is refused for size.
const TOO_BIG: &str = "too big to save: ";

/// What the checkpoint thread is asked to do.
pub enum Job {
    Snapshot,
    /// Restore to this checkpoint, after saving the current files.
    Restore(String),
    /// Write down which message a checkpoint was taken before, by its time. No answer.
    Note {
        sent_at: u64,
        id: String,
    },
    /// The checkpoints written down.
    Points,
    /// The run of the message sent at `sent_at`, after checkpoint `from`, has ended: which documents changed? A program Pi
    /// runs does not say. No answer when there are none.
    Ran {
        sent_at: Option<u64>,
        from: String,
    },
    /// Whether any file changed since this checkpoint.
    Moved(String),
    /// As `Ran`, for the runs of a conversation opened again: their messages' times and checkpoints.
    Documents(Vec<(u64, String)>),
    /// List the folder's files, for `@` mentions.
    ListFiles,
}

/// The checkpoint thread's answer to a `Job`.
#[derive(Debug)]
pub enum Done {
    Snapshot(Result<Saved, String>),
    /// `undo`: checkpoint of the files just before the restore (no restore without it). `result`: files left as is.
    Restored {
        to: String,
        undo: Result<Saved, String>,
        result: Result<Vec<String>, String>,
    },
    /// The checkpoints still there, by the time of their message.
    Points(HashMap<u64, String>),
    /// The documents a run changed, and the checkpoint before it.
    Documents(String, Vec<Reworked>),
    Moved(bool),
    Files(Result<Vec<String>, String>),
}

/// One git thread per folder, shared by its tabs: jobs never overlap on one shadow repository and the window never
/// freezes. Each answer goes back to the tab that asked; the thread ends with the last `Arc`.
pub struct Worker {
    pub repo: Repo,
    jobs: Sender<(Job, Sender<Done>)>,
}

impl Worker {
    /// `wake`: called after each job, so the UI picks up the result.
    pub fn start(repo: Repo, wake: impl Fn() + Send + 'static) -> Arc<Self> {
        let (jobs, todo) = channel::<(Job, Sender<Done>)>();
        let wake = Arc::new(std::sync::Mutex::new(wake));
        let wake = move || wake.lock().unwrap_or_else(|e| e.into_inner())();
        let ours = repo.clone();
        std::thread::spawn(move || {
            let mut too_big_since: Option<Instant> = None;
            let mut snapshot = || {
                if too_big_since.is_some_and(|t| t.elapsed() < TOO_BIG_RETRY) {
                    return Err("folder too big to save (checked a few minutes ago); add a .gitignore".to_owned());
                }
                let saved = repo.snapshot();
                too_big_since = matches!(&saved, Err(e) if e.starts_with(TOO_BIG)).then(Instant::now);
                saved
            };
            // Beside the other jobs: a long document must not hold back the next message.
            let compare = |repo: &Repo, runs: Vec<(String, String)>, reply: Sender<Done>| {
                let (repo, wake) = (repo.clone(), wake.clone());
                std::thread::spawn(move || {
                    // The last run first, each as it comes, until its tab is closed.
                    for (from, to) in runs.into_iter().rev() {
                        let changed = repo.reworked(&from, &to).unwrap_or_default();
                        if !changed.is_empty() && reply.send(Done::Documents(from, changed)).is_err() {
                            return;
                        }
                        wake();
                    }
                });
            };
            for (job, reply) in todo {
                let saves = matches!(job, Job::Snapshot | Job::Restore(_));
                let result = match job {
                    Job::Snapshot => Done::Snapshot(snapshot()),
                    Job::Restore(to) => {
                        let undo = snapshot();
                        let result = match &undo {
                            Ok(now) => repo.restore(&to, &now.id),
                            Err(e) => Err(format!("the current files could not be saved first: {e}")),
                        };
                        Done::Restored { to, undo, result }
                    }
                    Job::Note { sent_at, id } => {
                        let _ = repo.note(sent_at, BEFORE, &id); // lost, it only cannot be found again once Pier has closed
                        continue;
                    }
                    Job::Points => Done::Points(repo.points(BEFORE)),
                    Job::Ran { sent_at, from } => {
                        if repo.moved(&from, is_document).unwrap_or(false)
                            // Not `snapshot`: refused, it would refuse the next message's too for a while.
                            && let Ok(now) = repo.snapshot()
                        {
                            if let Some(at) = sent_at {
                                let _ = repo.note(at, AFTER, &now.id); // as above
                            }
                            compare(&repo, vec![(from, now.id)], reply);
                        }
                        continue;
                    }
                    // Not known, taken for yes.
                    Job::Moved(from) => Done::Moved(repo.moved(&from, |_| true).unwrap_or(true)),
                    Job::Documents(messages) => {
                        let mut after = repo.points(AFTER);
                        let runs: Vec<_> = messages.into_iter().filter_map(|(at, from)| Some((from, after.remove(&at)?))).collect();
                        if !runs.is_empty() {
                            compare(&repo, runs, reply);
                        }
                        continue;
                    }
                    Job::ListFiles => Done::Files(repo.list_files()),
                };
                let _ = reply.send(result); // the tab may have closed meanwhile
                wake();
                if saves {
                    repo.cleanup(days_kept(), "--auto");
                }
            }
        });
        Arc::new(Self { repo: ours, jobs })
    }

    pub fn send(&self, job: Job, reply: &Sender<Done>) -> bool {
        self.jobs.send((job, reply.clone())).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 3600);

    fn folder(name: &str) -> (PathBuf, Repo) {
        let root = std::env::temp_dir().join(format!("pier-checkpoint-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let work = root.join("project");
        fs::create_dir_all(work.join("src")).unwrap();
        let repo = Repo::new(&root.join("shadow"), &work);
        (root, repo)
    }

    #[test]
    fn a_restore_that_cannot_save_first_says_why() {
        let (root, _) = folder("no-undo");
        let worker = Worker::start(Repo::new(&root.join("shadow"), &root.join("gone")), || {});
        let (reply, done) = channel();
        assert!(worker.send(Job::Restore("x".into()), &reply));
        let Done::Restored { undo: Err(why), result: Err(said), .. } = done.recv().unwrap() else { panic!("restored") };
        assert!(said.ends_with(&why), "{said}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_puts_files_back_and_can_be_undone() {
        let (root, repo) = folder("restore");
        let w = repo.work.clone();
        fs::write(w.join("a.txt"), "one\r\n").unwrap();
        fs::write(w.join("src/b.rs"), "fn b() {}").unwrap();
        fs::write(w.join("gone.txt"), "deleted later").unwrap();
        fs::write(w.join(".gitignore"), "target/\n").unwrap();
        fs::create_dir_all(w.join("target")).unwrap();
        fs::write(w.join("target/out.bin"), "build").unwrap();
        let before = repo.snapshot().unwrap().id;

        fs::write(w.join("a.txt"), "two").unwrap();
        fs::remove_file(w.join("gone.txt")).unwrap();
        fs::write(w.join("src/new [1].rs"), "created").unwrap();
        fs::write(w.join("target/out.bin"), "rebuilt").unwrap();
        let after = repo.snapshot().unwrap().id;
        assert_ne!(before, after);

        assert_eq!(repo.restore(&before, &after).unwrap(), Vec::<String>::new());
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one\r\n", "exact bytes, line endings included");
        assert_eq!(fs::read_to_string(w.join("gone.txt")).unwrap(), "deleted later");
        assert!(!w.join("src/new [1].rs").exists(), "created since: removed");
        assert_eq!(fs::read_to_string(w.join("target/out.bin")).unwrap(), "rebuilt", "ignored files are untouched");
        assert_eq!(fs::read_to_string(w.join("src/b.rs")).unwrap(), "fn b() {}");

        let now = repo.snapshot().unwrap().id;
        repo.restore(&after, &now).unwrap();
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "two", "undo");
        assert!(w.join("src/new [1].rs").exists() && !w.join("gone.txt").exists());

        fs::write(w.join("fresh.md"), "not in any checkpoint").unwrap();
        assert_eq!(
            repo.list_files().unwrap(),
            [".gitignore", "a.txt", "fresh.md", "src/b.rs", "src/new [1].rs"],
            "new files in, deleted and ignored ones out"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_unchanged_folder_is_saved_as_it_is_after_a_restore() {
        let (root, repo) = folder("unchanged");
        let tree = |saved: &Saved| repo.text(&["rev-parse", &format!("{}^{{tree}}", saved.id)]).unwrap();
        fs::write(repo.work.join("a.txt"), "one").unwrap();
        let first = repo.snapshot().unwrap();
        fs::write(repo.work.join("a.txt"), "two").unwrap();
        fs::write(repo.work.join("new.txt"), "new").unwrap();
        let second = repo.snapshot().unwrap();
        repo.restore(&first.id, &second.id).unwrap();
        repo.snapshot().unwrap();
        let again = repo.snapshot().unwrap();
        assert_eq!(tree(&again), tree(&first), "the restored files, not those before the restore");
        assert_ne!(again.id, first.id, "each message has a restore point of its own");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_keeps_files_that_were_only_ignored_and_skips_nested_repositories() {
        let (root, repo) = folder("audit");
        let w = repo.work.clone();
        fs::write(w.join(".gitignore"), "data/\n").unwrap();
        fs::create_dir_all(w.join("data")).unwrap();
        fs::write(w.join("data/keep.txt"), "the user's").unwrap();
        fs::write(w.join("a.txt"), "one").unwrap();
        let before = repo.snapshot().unwrap().id;

        fs::write(w.join(".gitignore"), "").unwrap(); // data/ is no longer ignored: keep.txt looks "created"
        fs::create_dir_all(w.join("sub")).unwrap();
        let init = quiet_command("git").args(["init", "--quiet"]).arg(w.join("sub")).output().unwrap();
        assert!(init.status.success());
        fs::write(w.join("sub/x.txt"), "x").unwrap();
        let commit = |args: &[&str]| quiet_command("git").arg("-C").arg(w.join("sub")).args(args).output().unwrap();
        commit(&["add", "x.txt"]);
        commit(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "x"]);
        fs::write(w.join("a.txt"), "two").unwrap();
        let after = repo.snapshot().unwrap().id;

        let kept = repo.restore(&before, &after).unwrap();
        assert!(w.join("data/keep.txt").exists(), "existed at the checkpoint, only ignored: not deleted");
        assert!(kept.iter().any(|k| k.starts_with("data/keep.txt")), "and said so: {kept:?}");
        assert!(w.join("sub/x.txt").exists(), "a nested repository is left alone");
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one", "the rest is still restored");
        assert_eq!(fs::read_to_string(w.join(".gitignore")).unwrap(), "data/\n");
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_left_out_not_fatal() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, repo) = folder("locked");
        let w = repo.work.clone();
        fs::write(w.join("a.txt"), "a").unwrap();
        fs::write(w.join("b.txt"), "b").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(w.join("a.txt")).unwrap(); // no sharing at all
        let saved = repo.snapshot().unwrap();
        assert_eq!(saved.locked, ["a.txt"]);
        drop(held);
        fs::write(w.join("b.txt"), "changed").unwrap();
        let now = repo.snapshot().unwrap();
        let kept = repo.restore(&saved.id, &now.id).unwrap();
        assert_eq!(fs::read_to_string(w.join("b.txt")).unwrap(), "b");
        assert!(w.join("a.txt").exists() && kept[0].contains("a.txt"), "it was there before: not deleted as a new file");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_projects_attributes_do_not_change_the_bytes_put_back() {
        let (root, repo) = folder("attributes");
        let w = repo.work.clone();
        fs::write(w.join(".gitattributes"), "* text=auto\n*.txt eol=lf\n").unwrap();
        fs::write(w.join("run.sh"), "one\ntwo\n").unwrap();
        fs::write(w.join("win.txt"), "one\r\ntwo\r\n").unwrap();
        let before = repo.snapshot().unwrap();
        for name in ["run.sh", "win.txt"] {
            fs::write(w.join(name), "changed\n").unwrap();
        }
        let now = repo.snapshot().unwrap();
        repo.restore(&before.id, &now.id).unwrap();
        assert_eq!(fs::read(w.join("run.sh")).unwrap(), b"one\ntwo\n");
        assert_eq!(fs::read(w.join("win.txt")).unwrap(), b"one\r\ntwo\r\n");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_worker_saves_before_restoring() {
        let (root, repo) = folder("worker");
        let w = repo.work.clone();
        fs::write(w.join("a.txt"), "one").unwrap();
        let worker = Worker::start(repo, || {});
        let (reply, done) = channel();
        worker.send(Job::Snapshot, &reply);
        let Done::Snapshot(Ok(first)) = done.recv().unwrap() else { panic!("no checkpoint") };
        fs::write(w.join("a.txt"), "two").unwrap();
        worker.send(Job::Restore(first.id.clone()), &reply);
        let Done::Restored { to, undo: Ok(_), result: Ok(_) } = done.recv().unwrap() else { panic!("not restored") };
        assert_eq!(to, first.id);
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one");
        worker.send(Job::ListFiles, &reply);
        done.recv().unwrap(); // the cleanup after the restore is over: no git is left in the folder
        drop(worker);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Makes the log of a repository say its checkpoints were taken this many days ago, the oldest first.
    fn aged(repo: &Repo, days: &[u64]) {
        let log = repo.git_dir.join("logs").join(HEAD_REF);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let text = fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), days.len());
        let line = |(line, days): (&str, &u64)| {
            let (who, rest) = line.split_once("> ").unwrap();
            format!("{who}> {} {}\n", now - days * 24 * 3600, rest.split_once(' ').unwrap().1)
        };
        fs::write(&log, text.lines().zip(days).map(line).collect::<String>()).unwrap();
    }

    #[test]
    fn only_the_restore_points_older_than_asked_are_dropped() {
        let (root, repo) = folder("old-points");
        let w = repo.work.clone();
        let save = |text: &str| {
            fs::write(w.join("a.txt"), text).unwrap();
            repo.snapshot().unwrap().id
        };
        let there = |id: &str| repo.git(&["cat-file", "-e", &format!("{id}^{{tree}}")], None).is_ok();
        // As an earlier Pier left them: each the parent of the next, with no log.
        fs::write(w.join("a.txt"), "chained").unwrap();
        repo.init().unwrap();
        repo.git(&["add", "--all"], None).unwrap();
        let tree = repo.text(&["write-tree"]).unwrap();
        let first = String::from_utf8(repo.git(&["commit-tree", &tree], Some(b"pier checkpoint 1")).unwrap()).unwrap();
        let chained =
            String::from_utf8(repo.git(&["commit-tree", &tree, "-p", first.trim()], Some(b"pier checkpoint 1")).unwrap()).unwrap();
        repo.git(&["update-ref", HEAD_REF, chained.trim()], None).unwrap();

        let ids: Vec<String> = ["60", "40", "5", "0"].map(save).to_vec();
        repo.cleanup(Some(30), "--prune=now");
        assert!(there(first.trim()) && ids.iter().all(|id| there(id)), "all taken today: an older Pier's stay too");

        aged(&repo, &[60, 40, 5, 0]);
        for keeps_all in [None, Some(90), Some(1_000_000)] {
            repo.cleanup(keeps_all, "--prune=now");
            assert!(ids.iter().all(|id| there(id)), "{keeps_all:?} drops none");
        }
        // As Pier does at start, on files as old as these points.
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(60 * 24 * 3600);
        for dir in fs::read_dir(repo.git_dir.join("objects")).unwrap().flatten() {
            for file in fs::read_dir(dir.path()).unwrap().flatten() {
                let mut open = file.metadata().unwrap().permissions();
                #[allow(clippy::permissions_set_readonly_false)] // git's files are read-only
                open.set_readonly(false);
                fs::set_permissions(file.path(), open).unwrap();
                fs::OpenOptions::new().write(true).open(file.path()).unwrap().set_modified(long_ago).unwrap();
            }
        }
        let shadow = root.join("shadow");
        prune(&shadow, KEPT_FOR);
        assert!(!there(first.trim()) && !there(&ids[0]), "older than 30 days");
        assert!(ids[1..].iter().all(|id| there(id)), "40 days: was the last one until 5 days ago");

        // Packed this week: left alone. Not used since: left alone too, so that it grows old and goes.
        let packed = || repo.git_dir.join(LAST_PACKED).metadata().unwrap().modified().unwrap();
        let at = packed();
        prune(&shadow, KEPT_FOR);
        assert_eq!(packed(), at);
        assert!(last_used(&repo.git_dir).unwrap() <= at);

        let now = repo.snapshot().unwrap().id;
        for (at, id) in ids.iter().enumerate() {
            repo.note(at as u64, BEFORE, id).unwrap();
        }
        let mut kept: Vec<u64> = repo.points(BEFORE).into_keys().collect();
        kept.sort();
        assert_eq!(kept, [1, 2, 3], "the one dropped is not offered");
        let gone = repo.restore(&ids[0], &now).unwrap_err();
        assert!(gone.contains("is gone"), "{gone}");
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "0", "nothing touched");
        assert_eq!(repo.restore(&ids[1], &now).unwrap(), Vec::<String>::new());
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "40");
        assert_ne!(repo.snapshot().unwrap().id, repo.snapshot().unwrap().id, "one id each, even in the same second");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn repositories_unused_for_long_are_pruned() {
        let (root, repo) = folder("prune");
        fs::write(repo.work.join("a.txt"), "a").unwrap();
        repo.snapshot().unwrap();
        let shadow = root.join("shadow");
        let stale = shadow.join("0000000000000000.git");
        fs::create_dir_all(stale.join("refs/pier")).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(40 * 24 * 3600);
        fs::File::create(stale.join("HEAD")).unwrap().set_modified(old).unwrap();
        fs::File::create(stale.join(HEAD_REF)).unwrap().set_modified(old).unwrap();
        fs::write(shadow.join("notes.txt"), "not a repository").unwrap();

        assert_eq!(prune(&shadow, KEPT_FOR), 1);
        assert!(!stale.exists() && repo.git_dir.exists() && shadow.join("notes.txt").exists(), "only the stale repository goes");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_repository_whose_ref_git_packed_away_is_kept_while_used() {
        let (root, repo) = folder("packed");
        fs::write(repo.work.join("a.txt"), "a").unwrap();
        repo.snapshot().unwrap();
        // As after `gc --auto`: the ref file gone into packed-refs, HEAD as old as the repository.
        let _ = fs::remove_file(repo.git_dir.join(HEAD_REF));
        let old = std::time::SystemTime::now() - Duration::from_secs(40 * 24 * 3600);
        fs::OpenOptions::new().write(true).open(repo.git_dir.join("HEAD")).unwrap().set_modified(old).unwrap();
        let leftover = root.join("shadow").join("1111111111111111.git.deleting");
        fs::create_dir_all(&leftover).unwrap();

        assert_eq!(prune(&root.join("shadow"), KEPT_FOR), 0, "used today: kept");
        assert!(repo.git_dir.exists());
        assert!(!leftover.exists(), "an interrupted deletion is finished");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_keeps_what_the_projects_own_exclude_ignores() {
        let (root, repo) = folder("exclude");
        let w = repo.work.clone();
        fs::create_dir_all(w.join(".git/info")).unwrap();
        fs::write(w.join(".git/info/exclude"), "# local\n.env.local\n").unwrap();
        fs::write(w.join("a.txt"), "one").unwrap();
        let before = repo.snapshot().unwrap().id;

        fs::write(w.join(".env.local"), "SECRET=1").unwrap();
        fs::write(w.join("a.txt"), "two").unwrap();
        let after = repo.snapshot().unwrap().id;
        repo.restore(&before, &after).unwrap();
        assert_eq!(fs::read_to_string(w.join(".env.local")).unwrap(), "SECRET=1", "ignored by the project: never deleted");
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one");
        assert!(!repo.list_files().unwrap().contains(&".env.local".to_owned()));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn excludes_from_a_repository_above_keep_only_unplaced_patterns() {
        let (root, repo) = folder("exclude-above");
        let top = root.join("project");
        fs::create_dir_all(top.join(".git/info")).unwrap();
        fs::write(top.join(".git/info/exclude"), "# note\n.env.local\nbuild/\n/out\nsrc/gen\n").unwrap();
        assert_eq!(project_excludes(&top).unwrap().unwrap(), "# note\n.env.local\nbuild/\n/out\nsrc/gen\n", "at the top: all");
        assert_eq!(
            project_excludes(&top.join("src")).unwrap().unwrap(),
            "# note\n.env.local\nbuild/\n/gen",
            "below it: what applies there"
        );
        drop(repo);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_home_folder_kept_in_git_hides_nothing_and_a_pattern_removed_above_deletes_nothing() {
        let (root, repo) = folder("home-in-git");
        let w = repo.work.clone();
        let above = w.parent().unwrap();
        fs::create_dir_all(above.join(".git")).unwrap();
        fs::write(above.join(".gitignore"), "*\n**/*\n!.gitignore\n.env\n").unwrap();
        fs::write(w.join("a.txt"), "one").unwrap();
        fs::write(w.join(".env"), "SECRET=1").unwrap();
        let before = repo.snapshot().unwrap().id;
        assert_eq!(repo.list_files().unwrap(), ["a.txt"], "saved, whatever `*` says above");

        fs::write(above.join(".gitignore"), "*\n").unwrap();
        fs::write(w.join("a.txt"), "two").unwrap();
        let after = repo.snapshot().unwrap().id;
        let kept = repo.restore(&before, &after).unwrap();
        assert_eq!(fs::read_to_string(w.join(".env")).unwrap(), "SECRET=1", "ignored then: not a new file");
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one");
        assert!(kept.iter().any(|k| k.starts_with(".env (kept")), "{kept:?}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_is_one_repository_whatever_the_spelling() {
        let (root, repo) = folder("key");
        let other = Repo::new(&root.join("shadow"), &repo.work.join("src").join(".."));
        assert_eq!(repo.git_dir, other.git_dir);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restore_never_writes_over_what_the_undo_does_not_hold() {
        let (root, repo) = folder("not-in-undo");
        let w = repo.work.clone();
        fs::write(w.join("config.local"), "old").unwrap();
        fs::write(w.join("data"), "a file").unwrap();
        fs::create_dir_all(w.join("out")).unwrap();
        fs::write(w.join("out/r.txt"), "r").unwrap();
        fs::write(w.join("back.txt"), "back").unwrap();
        fs::create_dir_all(w.join("was")).unwrap();
        fs::write(w.join("was/x.txt"), "x").unwrap();
        let before = repo.snapshot().unwrap().id;

        for f in ["config.local", "data", "back.txt"] {
            fs::remove_file(w.join(f)).unwrap();
        }
        fs::remove_dir_all(w.join("out")).unwrap();
        fs::remove_dir_all(w.join("was")).unwrap();
        repo.snapshot().unwrap();
        // Made again since, all ignored: no checkpoint has them. `back.txt` is a folder with nothing left in it.
        fs::write(w.join(".gitignore"), "config.local\n/data\n/out\n").unwrap();
        fs::write(w.join("config.local"), "new secret").unwrap();
        fs::create_dir_all(w.join("data")).unwrap();
        fs::write(w.join("data/keep.bin"), "kept").unwrap();
        fs::write(w.join("out"), "now a file").unwrap();
        fs::create_dir_all(w.join("back.txt/empty")).unwrap();
        let after = repo.snapshot().unwrap().id;

        let kept = repo.restore(&before, &after).unwrap();
        assert_eq!(fs::read_to_string(w.join("config.local")).unwrap(), "new secret");
        assert_eq!(fs::read_to_string(w.join("data/keep.bin")).unwrap(), "kept");
        assert_eq!(fs::read_to_string(w.join("out")).unwrap(), "now a file");
        assert_eq!(fs::read_to_string(w.join("back.txt")).unwrap(), "back", "empty folders give way");
        assert_eq!(fs::read_to_string(w.join("was/x.txt")).unwrap(), "x", "the rest is restored");
        for f in ["config.local", "data", "out/r.txt"] {
            assert!(kept.iter().any(|k| k.starts_with(&format!("{f} "))), "{f} is said: {kept:?}");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn restore_leaves_the_folder_behind_a_junction_alone() {
        let (root, repo) = folder("junction");
        let w = repo.work.clone();
        fs::write(w.join("data"), "a file").unwrap();
        let before = repo.snapshot().unwrap().id;
        fs::remove_file(w.join("data")).unwrap();
        let outside = root.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("precious.txt"), "precious").unwrap();
        let made = process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(w.join("data")).arg(&outside).output().unwrap();
        assert!(made.status.success());
        let after = repo.snapshot().unwrap().id;
        repo.restore(&before, &after).unwrap();
        assert_eq!(fs::read_to_string(outside.join("precious.txt")).unwrap(), "precious");
        fs::remove_dir(w.join("data")).unwrap(); // the link, not what it leads to
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_does_not_fail_the_restore_of_the_others() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, repo) = folder("in-use");
        let w = repo.work.clone();
        for f in ["a.txt", "b.txt", "c.txt"] {
            fs::write(w.join(f), "one").unwrap();
        }
        let before = repo.snapshot().unwrap().id;
        for f in ["a.txt", "b.txt", "c.txt"] {
            fs::write(w.join(f), "two").unwrap();
        }
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(w.join("b.txt")).unwrap(); // reading only
        let after = repo.snapshot().unwrap().id;
        let kept = repo.restore(&before, &after).unwrap();
        assert_eq!(fs::read_to_string(w.join("a.txt")).unwrap(), "one");
        assert_eq!(fs::read_to_string(w.join("c.txt")).unwrap(), "one");
        assert!(kept.iter().any(|k| k.starts_with("b.txt ")), "{kept:?}");
        drop(held);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_lock_left_by_a_crash_does_not_end_the_checkpoints() {
        let (root, repo) = folder("stale-lock");
        fs::write(repo.work.join("a.txt"), "a").unwrap();
        repo.snapshot().unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        fs::File::create(repo.git_dir.join("index.lock")).unwrap().set_modified(old).unwrap();
        repo.snapshot().unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ignore_files_above_the_folder_count() {
        let (root, repo) = folder("ignored-above");
        let top = root.join("project");
        fs::create_dir_all(top.join(".git/info")).unwrap();
        fs::write(top.join(".gitignore"), "node_modules/\n.env\n/src/dist\n/other\n").unwrap();
        fs::create_dir_all(top.join("src/node_modules")).unwrap();
        fs::create_dir_all(top.join("src/dist")).unwrap();
        for f in ["src/.env", "src/node_modules/x.js", "src/dist/y.js", "src/other", "src/a.rs"] {
            fs::write(top.join(f), "x").unwrap();
        }
        drop(repo);
        let repo = Repo::new(&root.join("shadow"), &top.join("src"));
        assert_eq!(repo.list_files().unwrap(), ["a.rs", "other"]);
        fs::remove_dir_all(&root).unwrap();
    }
}
