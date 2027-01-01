//! A project's git repository, as Pier shows it: the branch and how far it is from its remote, the changed files,
//! the branches, the recent commits with the lanes to draw them as a tree. Read with git itself (no window), and
//! the few actions the user starts from Pier: switch, create a branch, commit, pull, push, fetch.

use crate::session::agents::Worktree;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many commits the history shows.
pub const COMMITS: usize = 80;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Repo {
    pub root: PathBuf,
    /// `None` when detached.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Each changed file: git's two status letters ("M ", "??", " D") and its path from the root.
    pub changed: Vec<(String, String)>,
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
    /// Where the commits' lanes go, row by row (as many as `commits`).
    pub graph: Vec<GraphRow>,
    /// The `origin` remote, as a web address when it is one ("https://github.com/owner/repo").
    pub remote: Option<String>,
    /// There is an `origin` remote to push to (a web address or not).
    pub has_origin: bool,
    /// Set when this is a copy Pier made for a conversation (see `new_worktree`).
    pub copy: Option<ProjectCopy>,
}

/// A copy of a project, to bring back into it or to discard.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectCopy {
    pub tree: Worktree,
    /// The branch the project itself is on. `None` when detached.
    pub into: Option<String>,
    /// It has work the project does not: something to merge.
    pub ahead: bool,
    pub only_here: OnlyHere,
}

/// What a copy alone holds: lost for good if it is discarded.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OnlyHere {
    pub files: usize,
    /// Commits on no other branch, tag or remote.
    pub commits: usize,
    /// It has files git ignores (a `.env`, what was built).
    pub ignored: bool,
    /// Git repositories of their own at its top, with their history.
    // shortcut: one deeper counts as a file not committed; look for them all if a copy ever holds such a one.
    pub repositories: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub name: String,
    pub current: bool,
    /// The other folder it is open in (the project, a copy): git keeps a branch in one place at a time.
    pub elsewhere: Option<PathBuf>,
    pub upstream: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub parents: Vec<String>,
    /// "2 hours ago".
    pub when: String,
    pub author: String,
    /// Branches and tags pointing at it ("HEAD -> main", "origin/main", "tag: v1").
    pub refs: Vec<String>,
    pub subject: String,
}

impl Commit {
    /// The one the folder is on.
    pub fn is_head(&self) -> bool {
        self.refs.iter().any(|r| r == "HEAD" || r.starts_with("HEAD -> "))
    }
}

/// One commit's row of the tree: its lane, and the lines down to the next row (from a lane here to a lane there).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphRow {
    pub lane: usize,
    pub lines: Vec<(usize, usize)>,
    /// Lanes used on this row, the widest it gets.
    pub width: usize,
}

/// Runs git in `dir`; its output, or what it said went wrong.
pub fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = crate::command::quiet_command("git");
    // Names as they are: `résumé.md`, not `"r\303\251sum\303\251.md"`.
    cmd.args(["-c", "core.quotepath=false"]).args(args).current_dir(dir).stdin(std::process::Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    cmd.envs(crate::pi::process::git_hardening_env(std::env::var("GIT_CONFIG_COUNT").ok().as_deref()));
    // The branch chip's `git status` every few seconds must not take index.lock and make Pi's own `git add` fail.
    cmd.env("GIT_OPTIONAL_LOCKS", "0");
    let out = cmd.output().map_err(|e| format!("cannot run git: {e}"))?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(reason(&crate::command::said(&out))) }
}

/// What an agent changed in its worktree since it started: each file (git's status letter and its path), and the
/// diff. Its new files count: they are added to the worktree's index first (the agent's copy, not the user's).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentChanges {
    pub files: Vec<(String, String)>,
    pub diff: String,
}

pub fn agent_changes(w: &Worktree) -> Result<AgentChanges, String> {
    git(&w.path, &["add", "-A"])?;
    let names = git(&w.path, &["diff", "--cached", "--name-status", &w.base])?;
    let files = names
        .lines()
        .filter_map(|l| {
            let (status, path) = l.split_once('\t')?;
            // A rename: "R100\told\tnew", shown as the new name.
            Some((status.chars().next().unwrap_or('M').to_string(), path.rsplit('\t').next().unwrap_or(path).to_owned()))
        })
        .collect();
    let diff = git(&w.path, &["diff", "--cached", &w.base])?;
    Ok(AgentChanges { files, diff })
}

/// What a commit changed, as its page shows it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommitChanges {
    /// What its message says under the subject.
    pub text: String,
    pub files: Vec<FileDiff>,
    /// How many files are left out, past the first `COMMIT_FILES`.
    pub more: usize,
}

/// One file of a commit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileDiff {
    /// From the repository's root, with `/`.
    pub path: String,
    /// Its hunks; empty when there is no line to show, and `why` says it in place of them.
    pub diff: String,
    pub added: usize,
    pub removed: usize,
    /// In a word, when no line says it: "renamed", "not text".
    pub word: &'static str,
    pub why: String,
    /// Not in the folder any more.
    pub gone: bool,
}

/// The most a commit's page shows: every line in sight or not is numbered at each frame.
const COMMIT_FILES: usize = 300;
const FILE_LINES: usize = 2000;
const COMMIT_LINES: usize = 6000;

/// The message and the changes of a commit; a merge's, against the branch it was made on.
pub fn commit_changes(root: &Path, hash: &str) -> Result<CommitChanges, String> {
    // Whatever the user's own settings of git: the same words to read.
    let said = git(
        root,
        &[
            "show",
            "--first-parent",
            "-m",
            "-M",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-show-signature",
            "--no-notes",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--format=%b%x00",
            hash,
            "--",
        ],
    )?;
    let (text, diff) = said.split_once('\0').unwrap_or(("", &said));
    // In a hunk every line starts with a sign or a space: this one can only start a file.
    let mut files: Vec<&str> = files_of(diff);
    let more = files.len().saturating_sub(COMMIT_FILES);
    files.truncate(COMMIT_FILES);
    let mut room = COMMIT_LINES;
    let files = files.into_iter().map(|f| file_diff(f, &mut room)).map(|f| FileDiff { gone: !root.join(&f.path).is_file(), ..f }).collect();
    Ok(CommitChanges { text: text.trim().to_owned(), files, more })
}

/// The files of a diff, each from the names after its "diff --git ".
fn files_of(diff: &str) -> Vec<&str> {
    let diff = diff.trim_start();
    let Some(diff) = diff.strip_prefix("diff --git ") else { return Vec::new() };
    diff.split("\ndiff --git ").collect()
}

/// A file of a commit from its part of the diff. `room`: how many lines the commit's page can still take.
fn file_diff(text: &str, room: &mut usize) -> FileDiff {
    let (header, hunks) = text.find("\n@@ ").map_or((text, ""), |at| (&text[..at], &text[at + 1..]));
    let line = |start: &str| header.lines().skip(1).find_map(|l| l.strip_prefix(start)).map(|p| p.trim_end_matches('\t'));
    // With no line that names it (a picture, an empty file), "a/<name> b/<name>": the second half.
    let names = header.lines().next().unwrap_or_default();
    let half = names.get(names.len() / 2 + 1..).map(|p| p.trim_matches('"')).and_then(|p| p.strip_prefix("b/"));
    let path = line("rename to ").or(line("+++ b/")).or(line("--- a/")).or(half).unwrap_or(names);
    let (added, removed) = crate::session::diff::counts(hunks);
    let (word, why) = if !hunks.is_empty() {
        ("", String::new())
    } else if header.contains("\nBinary files ") {
        ("not text", "Not a text file.".to_owned())
    } else if let Some(old) = line("rename from ") {
        ("renamed", format!("It was {old}."))
    } else if line("new file mode").is_some() {
        ("new", "An empty file.".to_owned())
    } else if line("deleted file mode").is_some() {
        ("deleted", "It was empty.".to_owned())
    } else {
        ("", "No line of it changed.".to_owned())
    };
    let mut f = FileDiff { path: path.to_owned(), added, removed, word, why, ..FileDiff::default() };
    let lines = hunks.lines().count().min(FILE_LINES);
    if lines > *room {
        f.why = "This commit is too long to show whole: this file is left out.".to_owned();
    } else {
        *room -= lines;
        f.diff = crate::session::diff::cap_lines(hunks.to_owned(), FILE_LINES);
    }
    f
}

/// The copy `repo` is, when Pier made it and a branch of Pier's is on it.
fn project_copy(repo: &Repo) -> Option<ProjectCopy> {
    let branch = repo.branch.clone().filter(|b| b.starts_with("pier/"))?;
    // The project itself comes first: "worktree <path>", "HEAD <commit>", "branch refs/heads/<name>" or "detached".
    let list = git(&repo.root, &["worktree", "list", "--porcelain"]).ok()?;
    let mut lines = list.lines().take_while(|l| !l.is_empty());
    let project = PathBuf::from(lines.next()?.strip_prefix("worktree ")?);
    let head = lines.next()?.strip_prefix("HEAD ")?;
    let into = lines.next().and_then(|l| l.strip_prefix("branch refs/heads/")).map(str::to_owned);
    let base = git(&repo.root, &["merge-base", "HEAD", head]).ok()?.trim().to_owned();
    let tree = Worktree { path: repo.root.clone(), branch, base, repo: project };
    if !tree.is_piers() || crate::recent::same(&tree.path, &tree.repo) {
        return None;
    }
    let only_here = only_here(&tree).ok()?;
    let ahead = only_here.files > 0 || git(&repo.root, &["rev-parse", "HEAD"]).ok()?.trim() != tree.base;
    Some(ProjectCopy { tree, into, ahead, only_here })
}

fn only_here(w: &Worktree) -> Result<OnlyHere, String> {
    let status = git(&w.path, &["status", "--porcelain", "--untracked-files=all", "--ignored=matching"])?;
    let ignored = status.lines().filter(|l| l.starts_with("!!")).count();
    let (its, but) = (format!("refs/heads/{}", w.branch), format!("--exclude={}", w.branch));
    let own = git(&w.path, &["rev-list", "--count", "HEAD", &its, "--not", &but, "--branches", "--tags", "--remotes"])?;
    let commits = own.trim().parse().map_err(|_| "Cannot count the commits".to_owned())?;
    let repositories = repositories_in(&w.path).len();
    Ok(OnlyHere { files: status.lines().count() - ignored, commits, ignored: ignored > 0, repositories })
}

/// Deletes a copy and its branch, all or nothing, if it holds alone what the user was told (`told`) and no more. Its
/// conversations are closed: what still ends there is waited for.
pub fn discard_copy(w: &Worktree, told: OnlyHere) -> Result<(), String> {
    if only_here(w)? != told {
        return Err("Not discarded: the copy has changed meanwhile".into());
    }
    let name = w.path.file_name().unwrap_or_default().to_string_lossy();
    let going = w.path.with_file_name(format!("{name}.deleting"));
    let _ = std::fs::remove_dir_all(&going); // left by a discard that could not end
    // Windows does not rename a folder a program is in: nothing is deleted then.
    let moved = (0..20).any(|_| {
        let moved = std::fs::rename(&w.path, &going).is_ok();
        if !moved {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        moved
    });
    if !moved {
        return Err(format!("Not discarded: a program is open in {name}. Close it, then try again"));
    }
    let deleted = std::fs::remove_dir_all(&going);
    discard_agent(w)?;
    deleted.map_err(|e| format!("Discarded, but {} is still there: {e}", going.display()))
}

/// Brings an agent's work into the user's branch (see `merge_copy`), then removes the worktree and its branch.
pub fn merge_agent(w: &Worktree, message: &str) -> Result<String, String> {
    let merged = merge_copy(w, message)?;
    let _ = remove_worktree(w); // merged all the same; a folder in use stays
    let _ = git(&w.repo, &["branch", "-d", &w.branch]);
    Ok(merged)
}

/// Brings a worktree's work into the project: its changes committed there (`message`), then merged into the project's
/// current branch. On a conflict the merge is undone.
pub fn merge_copy(w: &Worktree, message: &str) -> Result<String, String> {
    // The user's own merge under way: git would refuse, and undoing "ours" below would undo theirs.
    if git(&w.repo, &["rev-parse", "--quiet", "--verify", "MERGE_HEAD"]).is_ok() {
        return Err("A merge is already under way in your folder: finish it first".into());
    }
    add_all(&w.path)?;
    if git(&w.path, &["diff", "--cached", "--quiet"]).is_err() {
        git(&w.path, &["commit", "--quiet", "-m", message])?;
    }
    // A repository inside its folder is recorded as a commit id only: its files would go with the worktree.
    let raw = git(&w.path, &["diff", "--raw", "-z", "--no-renames", &w.base, "HEAD"])?;
    let mut fields = raw.split('\0');
    while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
        if meta.split(' ').nth(1) == Some("160000") {
            let at = w.path.join(path).display().to_string();
            return Err(format!(
                "Not merged: {path}, a git repository of its own, changed, and what is only in the copy would be lost. Merge it by hand from {at}"
            ));
        }
    }
    // What its folder has checked out: an agent may have made a branch of its own, or left its first one.
    let head = git(&w.path, &["rev-parse", "HEAD"])?.trim().to_owned();
    let ahead = git(&w.repo, &["rev-list", "--count", &format!("{}..{head}", w.base)])?;
    if ahead.trim() == "0" {
        return Err("Nothing to merge".into());
    }
    let into = git(&w.repo, &["branch", "--show-current"]).map(|b| b.trim().to_owned()).unwrap_or_default();
    if let Err(e) = git(&w.repo, &["merge", "--no-ff", "-m", &format!("Merge branch '{}'", w.branch), &head]) {
        // Else git did not start, or a hook refused: its own words say it.
        let conflict = in_conflict(&w.repo).unwrap_or(false);
        let undone = git(&w.repo, &["merge", "--abort"]).is_ok();
        return Err(if conflict && undone { "Not merged: the project has other changes in the same lines".into() } else { e });
    }
    Ok(if into.is_empty() { "Merged".into() } else { format!("Merged into {into}") })
}

/// Commits every changed file of the repository at `root`.
pub fn commit_all(root: &Path, message: &str) -> Result<String, String> {
    add_all(root)?;
    git(root, &["commit", "--quiet", "-m", message])
}

/// Adds every changed file. Not with a conflict among them: git would take it as settled, its marks still in the file.
fn add_all(root: &Path) -> Result<(), String> {
    if in_conflict(root)? {
        return Err("A file is in conflict: settle it first".into());
    }
    git(root, &["add", "-A"]).map(|_| ())
}

fn in_conflict(root: &Path) -> Result<bool, String> {
    git(root, &["ls-files", "--unmerged"]).map(|files| !files.is_empty())
}

/// Throws an agent's work away: its worktree and its branch.
pub fn discard_agent(w: &Worktree) -> Result<(), String> {
    remove_worktree(w)?;
    git(&w.repo, &["branch", "-D", &w.branch]).map(|_| ())
}

/// Removes an agent's folder. When a program still runs in it, git deletes its files and forgets it, but the folder
/// stays, and git then no longer knows it: what is left is deleted here, now or the next time.
fn remove_worktree(w: &Worktree) -> Result<(), String> {
    if w.path.exists()
        && let Err(e) = git(&w.repo, &["worktree", "remove", "--force", &w.path.to_string_lossy()])
        && w.path.exists()
    {
        if w.path.join(".git").exists() {
            return Err(e);
        }
        std::fs::remove_dir_all(&w.path).map_err(|_| format!("Close what still runs in {}, then try again", w.path.display()))?;
    }
    let _ = git(&w.repo, &["worktree", "prune"]);
    remove_if_empty(&w.path);
    Ok(())
}

/// The folder Pier's worktrees of a repository go in, once its last one is gone.
fn remove_if_empty(worktree: &Path) {
    if let Some(parent) = worktree.parent() {
        let _ = std::fs::remove_dir(parent); // fails, and stays, while it holds anything
    }
}

/// Where Pier's worktrees go (the agents' too: extension/pier-agents.ts).
pub fn worktrees_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("pier").join("worktrees")
}

/// The copy of a project (`…/pier/worktrees/<project>/<copy>`) that `folder` is or is in, by its path alone.
pub fn copy_root(folder: &Path) -> Option<PathBuf> {
    let parts: Vec<_> = folder.components().collect();
    let is = |n: usize, name: &str| parts[n].as_os_str().eq_ignore_ascii_case(name);
    let at = (0..parts.len().saturating_sub(3)).find(|&n| is(n, "pier") && is(n + 1, "worktrees"))?;
    Some(parts[..at + 4].iter().collect())
}

/// The project `folder` belongs to: for a copy Pi works in apart, the folder it is a copy of; any other, itself.
pub fn project_of(folder: &Path) -> PathBuf {
    // Asked at each frame, for each conversation: git's files are read once per copy.
    // shortcut: a copy made again under the same name for another project of that name is seen after a restart.
    static HOMES: std::sync::Mutex<BTreeMap<PathBuf, PathBuf>> = std::sync::Mutex::new(BTreeMap::new());
    let Some(copy) = copy_root(folder) else { return folder.to_path_buf() };
    let mut homes = HOMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(home) = homes.get(folder) {
        return home.clone();
    }
    let inside = folder.strip_prefix(&copy).unwrap_or(Path::new(""));
    let home = crate::projects::home_of(&copy).map(|home| if inside.as_os_str().is_empty() { home } else { home.join(inside) });
    let Some(home) = home.filter(|h| h.is_dir()) else { return folder.to_path_buf() };
    homes.insert(folder.to_path_buf(), home.clone());
    home
}

/// A copy of the project at `folder` to work in apart: a worktree of its repository under `root`, on a new branch
/// `pier/<what>` that starts from the branch `from`. Returns the folder in it that is `folder`'s.
pub fn new_worktree(root: &Path, folder: &Path, what: &str, from: &str) -> Result<PathBuf, String> {
    let top = PathBuf::from(git(folder, &["rev-parse", "--show-toplevel"])?.trim());
    let inside = git(folder, &["rev-parse", "--show-prefix"])?.trim().to_owned();
    let root = root.join(top.file_name().unwrap_or("project".as_ref()));
    let what = worktree_name(what);
    let free = |name: &String| {
        !root.join(name).exists() && git(&top, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/pier/{name}")]).is_err()
    };
    let mut names = std::iter::once(what.clone()).chain((2..1000).map(|n| format!("{what}-{n}")));
    let name = names.find(free).ok_or("Too many worktrees with this name")?;
    let path = root.join(&name);
    let (branch, from) = (format!("pier/{name}"), format!("refs/heads/{from}"));
    git(&top, &["worktree", "add", "--quiet", "--no-track", "-b", &branch, &path.to_string_lossy(), &from])?;
    let at = path.join(inside.trim_end_matches('/'));
    std::fs::create_dir_all(&at).map_err(|e| format!("cannot make {}: {e}", at.display()))?; // not committed yet
    Ok(at)
}

/// `count` copies from the same commit, all or none.
pub fn new_worktrees(root: &Path, folder: &Path, what: &str, from: &str, count: usize) -> Result<Vec<PathBuf>, String> {
    let mut made: Vec<PathBuf> = Vec::new();
    for _ in 0..count {
        match new_worktree(root, folder, what, from) {
            Ok(at) => made.push(at),
            Err(e) => {
                // Made a moment ago: nothing was done in them yet.
                for copy in made.iter().filter_map(|at| read(at).ok()??.copy) {
                    let _ = discard_agent(&copy.tree);
                }
                return Err(e);
            }
        }
    }
    Ok(made)
}

/// A folder and branch name from the first words of a message: "Fix the login page!" is `fix-the-login-page`.
fn worktree_name(what: &str) -> String {
    let words = what.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(4);
    let name: String = words.collect::<Vec<_>>().join("-").to_lowercase().chars().take(32).collect();
    let name = name.trim_end_matches('-');
    match name.len() {
        0 => "work".to_owned(),
        // Names Windows keeps for itself (con, nul, com1) are this short.
        1..=4 => format!("work-{name}"),
        _ => name.to_owned(),
    }
}

/// What git said went wrong, in a line: its first `fatal:` or `error:` (the cause; the last one is often only
/// "failed to push some refs"), else its last line.
fn reason(said: &str) -> String {
    // A hook refused a merge: its own words come just before this line of git's.
    let useful = |l: &&str| !l.is_empty() && !l.starts_with("Not committing merge");
    let lines: Vec<&str> = said.lines().map(str::trim).filter(useful).collect();
    let starts = |with: &str| lines.iter().position(|l| l.starts_with(with));
    let cause = starts("fatal:").or_else(|| starts("error:")).or(lines.len().checked_sub(1));
    let line = cause.map_or("git failed", |i| lines[i].trim_start_matches("fatal:").trim_start_matches("error:").trim());
    let mut out = line.to_owned();
    // "…would be overwritten by merge:", then the files, a line each.
    if let Some(i) = cause.filter(|_| line.ends_with(':')) {
        let files: Vec<&str> =
            lines[i + 1..].iter().take_while(|l| !l.starts_with("Please") && !l.starts_with("Aborting")).copied().collect();
        let more = if files.len() > 3 { format!(" and {} more", files.len() - 3) } else { String::new() };
        out.push_str(&format!(" {}{more}", files[..files.len().min(3)].join(", ")));
    }
    if let Some(first) = out.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    out
}

/// The repository `folder` is in; `Ok(None)` when it is in none.
pub fn read(folder: &Path) -> Result<Option<Repo>, String> {
    let root = match git(folder, &["rev-parse", "--show-toplevel"]) {
        Ok(root) => root,
        Err(e) if e.to_ascii_lowercase().contains("not a git repository") => return Ok(None),
        Err(e) => return Err(e), // git missing, a folder of someone else's: not "no repository"
    };
    let root = PathBuf::from(root.trim());
    let mut repo = Repo { root: root.clone(), ..Repo::default() };
    status(&mut repo, &git(&root, &["status", "--porcelain=v2", "--branch", "--untracked-files=normal"])?);
    let refs = git(&root, &["for-each-ref", "--format=%(refname:short)%09%(upstream:short)%09%(HEAD)%09%(worktreepath)", "refs/heads"])?;
    repo.branches = refs
        .lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let name = p.next()?.to_owned();
            let upstream = p.next().filter(|u| !u.is_empty()).map(str::to_owned);
            let current = p.next() == Some("*");
            let elsewhere = p.next().filter(|at| !current && !at.is_empty()).map(|at| crate::recent::native(Path::new(at)));
            Some(Branch { name, upstream, current, elsewhere })
        })
        .collect();
    // A repository with no commit yet has no log.
    let n = format!("-n{COMMITS}");
    let log =
        git(&root, &["log", "--exclude=refs/stash", "--all", "--topo-order", &n, "--format=%H%x1f%P%x1f%h%x1f%cr%x1f%an%x1f%D%x1f%s"])
            .unwrap_or_default();
    repo.commits = log.lines().filter_map(commit).collect();
    repo.graph = graph(&repo.commits);
    let origin = git(&root, &["remote", "get-url", "origin"]).ok();
    repo.has_origin = origin.is_some();
    repo.copy = project_copy(&repo);
    repo.remote = origin.and_then(|u| web_address(u.trim()));
    Ok(Some(repo))
}

fn status(repo: &mut Repo, text: &str) {
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            repo.branch = (head != "(detached)").then(|| head.to_owned());
        } else if let Some(up) = line.strip_prefix("# branch.upstream ") {
            repo.upstream = Some(up.to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut p = ab.split(' ');
            repo.ahead = p.next().and_then(|a| a.trim_start_matches('+').parse().ok()).unwrap_or(0);
            repo.behind = p.next().and_then(|b| b.trim_start_matches('-').parse().ok()).unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("u ") {
            // "u XY sub m1 m2 m3 mW h1 h2 h3 path"
            let parts: Vec<&str> = rest.splitn(10, ' ').collect();
            if let (Some(xy), Some(path)) = (parts.first(), parts.get(9)) {
                repo.changed.push(((*xy).to_owned(), (*path).to_owned()));
            }
        } else if let Some(rest) = line.strip_prefix("1 ") {
            // "1 XY sub mH mI mW hH hI path"
            let parts: Vec<&str> = rest.splitn(8, ' ').collect();
            if let (Some(xy), Some(path)) = (parts.first(), parts.get(7)) {
                repo.changed.push((xy.replace('.', " "), (*path).to_owned()));
            }
        } else if let Some(rest) = line.strip_prefix("2 ") {
            // "2 XY sub mH mI mW hH hI Xscore path<TAB>orig"
            let parts: Vec<&str> = rest.splitn(9, ' ').collect();
            if let (Some(xy), Some(paths)) = (parts.first(), parts.get(8)) {
                repo.changed.push((xy.replace('.', " "), paths.split('\t').next().unwrap_or(paths).to_owned()));
            }
        } else if let Some(path) = line.strip_prefix("? ") {
            repo.changed.push(("??".into(), path.to_owned()));
        }
    }
}

fn commit(line: &str) -> Option<Commit> {
    let p: Vec<&str> = line.split('\x1f').collect();
    if p.len() < 7 {
        return None;
    }
    Some(Commit {
        hash: p[0].to_owned(),
        parents: p[1].split_whitespace().map(str::to_owned).collect(),
        short: p[2].to_owned(),
        when: p[3].to_owned(),
        author: p[4].to_owned(),
        refs: p[5].split(", ").filter(|r| !r.is_empty()).map(str::to_owned).collect(),
        subject: p[6..].join("\x1f"),
    })
}

/// The lanes of the commits (newest first, parents after children): each commit on the lane that waited for it,
/// its first parent down the same lane, its others on lanes of their own; lanes freed are used again.
pub fn graph(commits: &[Commit]) -> Vec<GraphRow> {
    let mut lanes: Vec<Option<&str>> = Vec::new();
    let mut rows: Vec<GraphRow> = Vec::with_capacity(commits.len());
    for (r, c) in commits.iter().enumerate() {
        let lane = match lanes.iter().position(|l| *l == Some(c.hash.as_str())) {
            Some(i) => i,
            None => free(&mut lanes),
        };
        // Lanes that also waited for it (branches meeting here) end here.
        let met: Vec<usize> = (0..lanes.len()).filter(|&i| i != lane && lanes[i] == Some(c.hash.as_str())).collect();
        for &i in &met {
            lanes[i] = None;
        }
        // The lines from the row above end on this commit, whichever lane they came down.
        if let Some(above) = r.checked_sub(1).and_then(|a| rows.get_mut(a)) {
            for line in &mut above.lines {
                if met.contains(&line.1) {
                    line.1 = lane;
                }
            }
        }
        lanes[lane] = c.parents.first().map(String::as_str);
        let mut lines: Vec<(usize, usize)> = Vec::new();
        for p in c.parents.iter().skip(1) {
            match lanes.iter().position(|l| *l == Some(p.as_str())) {
                Some(i) => lines.push((lane, i)),
                None => {
                    let i = free(&mut lanes);
                    lanes[i] = Some(p.as_str());
                    lines.push((lane, i));
                }
            }
        }
        // Every lane still waiting goes down; this commit's to its first parent.
        for (i, l) in lanes.iter().enumerate() {
            if l.is_some() && !lines.contains(&(lane, i)) {
                lines.push((if i == lane { lane } else { i }, i));
            }
        }
        while lanes.last() == Some(&None) {
            lanes.pop();
        }
        let width = lanes.len().max(lane + 1);
        rows.push(GraphRow { lane, lines, width });
    }
    // The last row's lines lead to commits not shown: they stop there.
    if let Some(last) = rows.last_mut() {
        last.lines.clear();
    }
    rows
}

fn free(lanes: &mut Vec<Option<&str>>) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

/// A remote's web address: `git@github.com:o/r.git` and `https://github.com/o/r.git` give `https://github.com/o/r`.
pub fn web_address(remote: &str) -> Option<String> {
    // A company's own server may have a one-word name.
    let scheme_given = remote.starts_with("http://") || remote.starts_with("https://");
    // Who signs in, and with what, stays out of the address: before the host only, as a path may have an `@`.
    let without_user = |authority: &str| authority.rsplit_once('@').map_or(authority, |(_, host)| host).to_owned();
    let (scheme, host, path) = if let Some((scheme, rest)) = remote.split_once("://") {
        let (authority, path) = rest.split_once('/')?;
        let host = without_user(authority);
        match scheme {
            "http" | "https" => (scheme, host, path),
            // ssh's own port is not the web's.
            "ssh" | "git+ssh" | "git" => ("https", host.split(':').next()?.to_owned(), path),
            _ => return None,
        }
    } else {
        // `git@github.com:o/r.git`; a path (`C:\\x`, `../r`) has no web address, nor an ssh alias (`work:o/r`).
        let (authority, path) = remote.split_once(':').filter(|(authority, _)| authority.contains('.'))?;
        ("https", without_user(authority), path)
    };
    // GitHub's and GitLab's ssh through the web's port.
    let host = host.strip_prefix("ssh.").or(host.strip_prefix("altssh.")).unwrap_or(&host);
    let path = path.trim_matches('/').trim_end_matches(".git");
    ((host.contains('.') || scheme_given) && !path.is_empty()).then(|| format!("{scheme}://{host}/{path}"))
}

/// A project to download.
#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub url: String,
    pub web: String,
    /// Its folder's name.
    pub name: String,
}

/// The project `text` names: an address as sites give it, of a page inside it too on GitHub, or GitHub's "owner/name".
pub fn address(text: &str) -> Option<Address> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let short = !text.contains([':', '\\']) && text.split('/').count() == 2;
    let bare = text.starts_with("github.com/");
    let url = if short { format!("https://github.com/{text}") } else { format!("{}{text}", if bare { "https://" } else { "" }) };
    let web = web_address(url.split(['?', '#']).next()?)?;
    let hub = forge(&web) == Some("GitHub");
    let (web, url) = if hub {
        let web = web.split('/').take(5).collect::<Vec<_>>().join("/");
        // By ssh when asked so: the user may have a key and no account signed in.
        let url = if url.starts_with("http") { web.clone() } else { url };
        (web, url)
    } else {
        (web, url)
    };
    let path: Vec<&str> = web.split('/').skip(3).collect();
    let name = *path.last().filter(|_| !hub || path.len() == 2)?;
    let plain = name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')) && !name.trim_matches('.').is_empty();
    plain.then(|| Address { name: name.to_owned(), url, web: web.clone() })
}

/// Downloads a project in a folder of its name inside `into`: that folder. There already: only said where.
pub fn download(from: &Address, into: &Path) -> Result<PathBuf, String> {
    let dest = into.join(&from.name);
    if dest.join(".git").exists() {
        let there = git(&dest, &["remote", "get-url", "origin"]).ok().and_then(|u| web_address(u.trim()));
        if there.is_some_and(|web| web.eq_ignore_ascii_case(&from.web)) {
            return Ok(dest);
        }
    }
    let to = dest.to_string_lossy();
    // git alone first: `gh` asks GitHub's API before it, which some connections reach badly. No window asks for a password.
    let Err(why) = git(into, &["-c", "credential.interactive=false", "clone", "--", &from.url, &to]) else { return Ok(dest) };
    // With `gh`, the account signed in there opens the private ones.
    let hub = crate::forge::Forge::GitHub;
    let host = from.web.split('/').nth(2).unwrap_or_default();
    let signed_in = || crate::forge::accounts(hub).is_ok_and(|a| a.iter().any(|a| a.host == host && !a.broken));
    if dest.exists() || from.url != from.web || forge(&from.web) != Some(hub.name()) || !signed_in() {
        return Err(why);
    }
    crate::forge::ask(hub, &["repo", "clone", &from.web, &to], "").map_err(|_| why)?;
    Ok(dest)
}

/// Which forge hosts a web address, by its name: GitHub, GitLab, or Forgejo/Gitea (Codeberg runs Forgejo).
pub fn forge(web: &str) -> Option<&'static str> {
    let host = web.split_once("://")?.1.split('/').next()?.to_ascii_lowercase();
    if host == "github.com" || host.starts_with("github.") {
        Some("GitHub")
    } else if host == "gitlab.com" || host.contains("gitlab") {
        Some("GitLab")
    } else if host == "codeberg.org" || host.contains("forgejo") || host.contains("gitea") {
        Some("Forgejo")
    } else {
        None
    }
}

/// A path as Git Bash writes it, as Windows knows it: `/c/x` is `C:/x`, `/tmp` the user's temp folder, `~` home.
fn native(p: &str) -> PathBuf {
    crate::recent::native(&bash_path(p))
}

fn bash_path(p: &str) -> PathBuf {
    let b = p.as_bytes();
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        return PathBuf::from(format!("{}:/{}", (b[1] as char).to_ascii_uppercase(), p.get(3..).unwrap_or("")));
    }
    if p == "/tmp" || p.starts_with("/tmp/") {
        let temp = std::env::var_os("TEMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        return temp.join(p.trim_start_matches("/tmp").trim_start_matches('/'));
    }
    if (p == "~" || p.starts_with("~/"))
        && let Some(home) = std::env::var_os("USERPROFILE")
    {
        return PathBuf::from(home).join(p.trim_start_matches('~').trim_start_matches('/'));
    }
    PathBuf::from(p)
}

/// The folders right inside `folder` that are git repositories of their own (a clone put in a project).
pub fn repositories_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(folder) else { return vec![] };
    let mut found: Vec<PathBuf> = dir.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join(".git").exists()).collect();
    found.sort();
    found.truncate(20);
    found
}

/// Where a shell command's `git clone` puts the repository: its folder argument, or the address's last part,
/// from the folder the command `cd`s to before it (else `cwd`). `None` when the command clones nothing.
pub fn cloned_into(command: &str, cwd: &Path) -> Option<PathBuf> {
    // Options of `git clone` that take a value as the next word.
    const VALUED: [&str; 12] =
        ["-b", "--branch", "-o", "--origin", "--depth", "-c", "--config", "--reference", "-j", "--jobs", "-u", "--upload-pack"];
    let mut base = cwd.to_path_buf();
    for part in command.split(['\n', ';', '|']).flat_map(|p| p.split("&&")) {
        let words: Vec<String> = part.split_whitespace().map(|w| w.trim_matches(['"', '\'']).to_owned()).collect();
        let Some(first) = words.first() else { continue };
        if (first == "cd" || first.eq_ignore_ascii_case("set-location")) && words.len() >= 2 {
            let to = native(words[1..].join(" ").trim_start_matches("/d ").trim());
            base = if to.is_absolute() { to } else { base.join(to) };
            continue;
        }
        // git [-C dir] clone ...
        let mut i = 0;
        if !first.eq_ignore_ascii_case("git") && !first.to_ascii_lowercase().ends_with("git.exe") {
            continue;
        }
        i += 1;
        let mut at = base.clone();
        while i + 1 < words.len() && words[i] == "-C" {
            at = at.join(&words[i + 1]);
            i += 2;
        }
        if words.get(i).map(String::as_str) != Some("clone") {
            continue;
        }
        let mut plain = vec![];
        let mut k = i + 1;
        while k < words.len() {
            let w = &words[k];
            if VALUED.contains(&w.as_str()) {
                k += 2;
                continue;
            }
            if !w.starts_with('-') {
                plain.push(w.clone());
            }
            k += 1;
        }
        let url = plain.first()?;
        let dir = match plain.get(1) {
            Some(d) => native(d),
            None => PathBuf::from(url.trim_end_matches('/').rsplit(['/', ':', '\\']).next()?.trim_end_matches(".git")),
        };
        return Some(if dir.is_absolute() { dir } else { at.join(dir) });
    }
    None
}

/// A branch name git takes: no spaces, no `..`, none of `~^:?*[\`, not starting with `-` or ending with `.lock`.
pub fn valid_branch(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '/'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && !name.chars().any(|c| c.is_whitespace() || c.is_control() || "~^:?*[\\".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(hash: &str, parents: &[&str]) -> Commit {
        Commit {
            hash: hash.into(),
            short: hash.into(),
            parents: parents.iter().map(|p| (*p).to_owned()).collect(),
            when: String::new(),
            author: String::new(),
            refs: Vec::new(),
            subject: String::new(),
        }
    }

    #[test]
    fn a_branch_and_its_merge_take_two_lanes() {
        // m merges b into a; b and a both come from root.
        let commits = [c("m", &["a", "b"]), c("b", &["root"]), c("a", &["root"]), c("root", &[])];
        let g = graph(&commits);
        assert_eq!(g.iter().map(|r| r.lane).collect::<Vec<_>>(), vec![0, 1, 0, 0]);
        assert!(g[0].lines.contains(&(0, 1)), "the merge reaches its second parent's lane: {:?}", g[0].lines);
        assert!(g[1].lines.contains(&(1, 1)), "the branch goes on down its lane: {:?}", g[1].lines);
        assert!(g[2].lines.contains(&(1, 0)), "and joins the main lane at root: {:?}", g[2].lines);
        assert!(g[3].lines.is_empty());
    }

    #[test]
    fn a_commit_gives_its_message_and_each_files_changes() {
        let root = std::env::temp_dir().join(format!("pier-commit-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let run = |args: &[&str]| git(&root, args).unwrap();
        let write = |name: &str, text: &[u8]| std::fs::write(root.join(name), text).unwrap();
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "a"), ("user.email", "a@example.org"), ("core.autocrlf", "false"), ("diff.noprefix", "true")] {
            run(&["config", key, value]);
        }
        write("a b.txt", b"one\ntwo\n");
        write("old.txt", b"a file that\nkeeps all\nits lines\n");
        write("gone.txt", b"-- bye\n");
        run(&["add", "-A"]);
        run(&["commit", "-qm", "first"]);
        write("a b.txt", b"one\n2\ndiff --git a/x b/x\n");
        std::fs::rename(root.join("old.txt"), root.join("sub/new.txt")).unwrap();
        std::fs::remove_file(root.join("gone.txt")).unwrap();
        write("sub/pic.png", b"\0\x01\x02");
        write("sub/r\u{e9}sum\u{e9}.md", b"");
        run(&["add", "-A"]);
        run(&["commit", "-qm", "second", "-m", "Why it was done."]);
        let all = commit_changes(&root, "HEAD").unwrap();
        assert_eq!((all.text.as_str(), all.more), ("Why it was done.", 0));
        let of = |name: &str| all.files.iter().find(|f| f.path == name).unwrap_or_else(|| panic!("{name} in {:?}", all.files));
        assert_eq!(all.files.len(), 5, "{:?}", all.files);
        let edited = of("a b.txt");
        assert_eq!((edited.added, edited.removed, edited.gone), (2, 1, false));
        assert!(edited.diff.starts_with("@@ -1,2 +1,3 @@") && edited.diff.ends_with("+diff --git a/x b/x"), "{}", edited.diff);
        assert_eq!((of("gone.txt").removed, of("gone.txt").gone), (1, true));
        assert_eq!((of("sub/new.txt").word, of("sub/new.txt").why.as_str()), ("renamed", "It was old.txt."));
        assert_eq!(of("sub/pic.png").word, "not text");
        assert_eq!(of("sub/r\u{e9}sum\u{e9}.md").word, "new");
        // The first commit has no parent, and a merge says what it brought to its branch.
        assert_eq!(commit_changes(&root, "HEAD~").unwrap().files.len(), 3);
        run(&["checkout", "-qb", "side", "HEAD~"]);
        write("side.txt", b"side\n");
        run(&["add", "-A"]);
        run(&["commit", "-qm", "side"]);
        run(&["checkout", "-q", "main"]);
        run(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
        let merge = commit_changes(&root, "HEAD").unwrap();
        assert_eq!(merge.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["side.txt"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_very_long_commit_is_cut() {
        let file = |n: usize| format!("f b/f\n--- a/f\n+++ b/f\n@@ -0,0 +1,{n} @@\n{}", "+x\n".repeat(n));
        let mut room = 2500;
        let long = file_diff(&file(3000), &mut room);
        assert_eq!((long.added, long.diff.lines().count(), room), (3000, FILE_LINES + 1, 500));
        let left_out = file_diff(&file(600), &mut room);
        assert!(left_out.diff.is_empty() && left_out.added == 600 && !left_out.why.is_empty() && room == 500);
        assert!(!file_diff(&file(10), &mut room).diff.is_empty(), "a short one after it still fits");
    }

    #[test]
    fn status_reads_the_branch_and_the_files() {
        let mut r = Repo::default();
        status(
            &mut r,
            "# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n1 .M N... 100644 100644 100644 a b src/lib.rs\n? new.txt\n",
        );
        assert_eq!((r.branch.as_deref(), r.ahead, r.behind), (Some("main"), 2, 1));
        assert_eq!(r.changed, vec![(" M".to_owned(), "src/lib.rs".to_owned()), ("??".to_owned(), "new.txt".to_owned())]);
    }

    #[test]
    fn a_clone_says_where_it_goes() {
        let here = Path::new("C:/work/test");
        assert_eq!(cloned_into("git clone https://github.com/acme/shop.git", here), Some(PathBuf::from("C:/work/test/shop")));
        assert_eq!(
            cloned_into("cd C:/Users/me/Documents && git clone https://github.com/acme/shop.git", here),
            Some(PathBuf::from("C:/Users/me/Documents/shop"))
        );
        assert_eq!(
            cloned_into("git clone --depth 1 -b dev git@github.com:acme/shop.git app", here),
            Some(PathBuf::from("C:/work/test/app"))
        );
        assert_eq!(cloned_into("git clone https://x.org/a/b C:/elsewhere/b2", here), Some(PathBuf::from("C:/elsewhere/b2")));
        let bash = cloned_into("cd /c/Users/me && git clone https://x.org/a/b", here).unwrap();
        assert!(crate::recent::same(&bash, Path::new(r"C:\Users\me\b")), "{bash:?}");
        assert!(
            cloned_into("cd /tmp && git clone https://github.com/acme/conclave", here)
                .is_some_and(|p| p.is_absolute() && p.ends_with("conclave"))
        );
        assert_eq!(cloned_into("git status", here), None);
        assert_eq!(cloned_into("echo git clone", here), None);
    }

    #[test]
    fn git_says_why_in_one_line() {
        let push = "fatal: your current branch 'master' does not have any commits yet
error: src refspec HEAD does not match any
error: failed to push some refs to 'origin'
";
        assert_eq!(reason(push), "Your current branch 'master' does not have any commits yet");
        let merge = "error: Your local changes to the following files would be overwritten by merge:\n\ta.txt\n\tb.txt\nPlease commit your changes or stash them before you merge.\nAborting";
        assert_eq!(reason(merge), "Your local changes to the following files would be overwritten by merge: a.txt, b.txt");
        assert_eq!(
            reason(
                "error: a
error: failed to push some refs"
            ),
            "A"
        );
        assert_eq!(
            reason(
                "Already up to date.
"
            ),
            "Already up to date."
        );
    }

    #[test]
    fn remotes_become_web_addresses_and_forges() {
        assert_eq!(web_address("git@github.com:o/r.git").as_deref(), Some("https://github.com/o/r"));
        assert_eq!(web_address("ssh://git@ssh.github.com:443/o/r.git").as_deref(), Some("https://github.com/o/r"));
        assert_eq!(web_address("ssh://me@git.example.org:2222/o/r").as_deref(), Some("https://git.example.org/o/r"));
        assert_eq!(web_address("http://git.example.org:3000/o/r@2.git").as_deref(), Some("http://git.example.org:3000/o/r@2"));
        assert_eq!(web_address("http://gitea:3000/o/r").as_deref(), Some("http://gitea:3000/o/r"));
        assert_eq!((web_address("work:o/r.git"), web_address(r"C:\\repos\\r"), web_address("../r")), (None, None, None));
        assert_eq!(web_address("https://user:tok@gitlab.com/o/r.git").as_deref(), Some("https://gitlab.com/o/r"));
        assert_eq!(forge("https://codeberg.org/o/r"), Some("Forgejo"));
        assert_eq!(forge("https://github.com/o/r"), Some("GitHub"));
        assert!(valid_branch("feat/cafe") && !valid_branch("a b") && !valid_branch("-x") && !valid_branch("a..b"));
    }

    #[test]
    fn a_project_to_download_is_named_as_sites_do() {
        let of = |text: &str| address(text).map(|a| (a.url, a.name));
        let hub = Some(("https://github.com/acme/blog".to_owned(), "blog".to_owned()));
        for text in [
            "acme/blog",
            " https://github.com/acme/blog.git ",
            "github.com/acme/blog",
            "https://github.com/acme/blog/tree/main/src?tab=readme#top",
            "https://token@github.com/acme/blog",
        ] {
            assert_eq!(of(text), hub, "{text}");
        }
        assert_eq!(of("git@github.com:acme/blog.git"), Some(("git@github.com:acme/blog.git".into(), "blog".into())));
        assert_eq!(
            of("https://git.example.org/team/sub/site.git"),
            Some(("https://git.example.org/team/sub/site.git".into(), "site".into()))
        );
        for text in ["", "blog", "a/b/c", "https://github.com/acme", "C:\\work\\blog", "acme/..", "two words/x", "ext::sh/x", "file:///c/x"]
        {
            assert_eq!(of(text), None, "{text}");
        }
    }

    #[test]
    fn a_project_is_downloaded_once_and_never_over_another() {
        let (root, _) = repo_with_agents("download");
        let from = |web: &str| Address { url: root.join("repo").to_string_lossy().into_owned(), web: web.into(), name: "blog".into() };
        let at = download(&from("https://example.org/a/blog"), &root).unwrap();
        assert!(at == root.join("blog") && read(&at).unwrap().unwrap().has_origin);
        git(&at, &["remote", "set-url", "origin", "git@example.org:a/blog.git"]).unwrap();
        std::fs::write(at.join("mine.txt"), "mine").unwrap();
        assert_eq!(download(&from("https://example.org/a/blog"), &root).as_ref(), Ok(&at), "there already");
        assert!(download(&from("https://example.org/other/blog"), &root).unwrap_err().contains("already exists"));
        assert_eq!(std::fs::read_to_string(at.join("mine.txt")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_bare_repository_in_the_folder_is_not_used() {
        // A folder made a bare repository (its `config` could name an fsmonitor script): Pier's git refuses it.
        let dir = std::env::temp_dir().join(format!("pier-bare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "--bare", "."]).unwrap();
        assert!(git(&dir, &["rev-parse", "--git-dir"]).is_err(), "safe.bareRepository=explicit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_agents_worktree_is_merged_or_discarded() {
        let (root, make) = repo_with_agents("merged");
        let repo = root.join("repo");

        let w = make("worker-1");
        std::fs::write(w.path.join("a.txt"), "two\n").unwrap();
        std::fs::write(w.path.join("b.txt"), "new\n").unwrap();
        let changes = agent_changes(&w).unwrap();
        assert_eq!(changes.files, vec![("M".into(), "a.txt".into()), ("A".into(), "b.txt".into())]);
        assert!(changes.diff.contains("+two"));
        assert_eq!(merge_agent(&w, "worker: change a").unwrap(), "Merged into main");
        assert_eq!(std::fs::read_to_string(repo.join("b.txt")).unwrap().trim(), "new");
        assert!(!w.path.exists());

        // The user in the middle of a merge of their own: an agent's work waits, and theirs is not undone.
        let late = make("worker-3");
        std::fs::write(late.path.join("c.txt"), "c\n").unwrap();
        git(&repo, &["checkout", "-q", "-b", "side", &late.base]).unwrap();
        std::fs::write(repo.join("a.txt"), "three\n").unwrap();
        git(&repo, &["commit", "-q", "-am", "side"]).unwrap();
        assert!(git(&repo, &["merge", "main"]).is_err(), "a conflict");
        std::fs::write(repo.join("a.txt"), "resolved by hand\n").unwrap();
        assert!(merge_agent(&late, "c").unwrap_err().contains("already under way"));
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "resolved by hand\n");
        git(&repo, &["merge", "--abort"]).unwrap();
        discard_agent(&late).unwrap();

        std::fs::write(repo.join("résumé.md"), "x").unwrap();
        let mut r = Repo::default();
        status(&mut r, &git(&repo, &["status", "--porcelain=v2", "--branch"]).unwrap());
        assert!(format!("{:?}", r).contains("résumé.md"), "a name with accents, as it is");

        let idle = make("scout-2");
        assert!(merge_agent(&idle, "nothing").unwrap_err().starts_with("Nothing to merge"));
        discard_agent(&idle).unwrap();
        assert!(!idle.path.exists());
        assert!(git(&repo, &["rev-parse", "--verify", "pier/scout-2"]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A repository with one commit and a way to make an agent's worktree of it.
    fn repo_with_agents(name: &str) -> (PathBuf, impl Fn(&str) -> Worktree) {
        let root = std::env::temp_dir().join(format!("pier-agent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "t"], &["config", "user.email", "t@t"]] {
            git(&repo, args).unwrap();
        }
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "first"]).unwrap();
        let base = git(&repo, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
        let at = root.clone();
        let make = move |name: &str| {
            let (path, branch) = (at.join("worktrees").join(name), format!("pier/{name}"));
            git(&repo, &["worktree", "add", "-q", "-b", &branch, &path.to_string_lossy(), &base]).unwrap();
            Worktree { path, branch, base: base.clone(), repo: repo.clone() }
        };
        (root, make)
    }

    #[test]
    fn a_conversation_gets_a_worktree_of_its_own() {
        let (root, _) = repo_with_agents("own-tree");
        let (repo, trees) = (root.join("repo"), root.join("trees"));
        git(&repo, &["branch", "old"]).unwrap();
        std::fs::create_dir_all(repo.join("app")).unwrap();
        std::fs::write(repo.join("app/b.txt"), "b\n").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        git(&repo, &["commit", "-q", "-m", "second"]).unwrap();
        std::fs::write(repo.join("a.txt"), "not committed\n").unwrap();

        let first = new_worktree(&trees, &repo.join("app"), "Fix the login page, please", "main").unwrap();
        assert_eq!(first, trees.join("repo/fix-the-login-page/app"), "the same folder, in the copy");
        assert!(first.join("b.txt").exists());
        let second = new_worktree(&trees, &repo, "fix the login: page", "old").unwrap();
        assert_eq!(second, trees.join("repo/fix-the-login-page-2"), "a name of its own");
        assert!(!second.join("app/b.txt").exists(), "from the branch asked for");
        assert_eq!(git(&second, &["branch", "--show-current"]).unwrap().trim(), "pier/fix-the-login-page-2");
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "not committed\n", "the user's files stay");
        assert_eq!(git(&repo, &["branch", "--show-current"]).unwrap().trim(), "main");
        assert!(new_worktree(&trees, &repo, "x", "no such branch").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Pier's logs make the folder `Pier`: git then names the copies under it so, whatever Pier asked for.
    #[test]
    #[cfg(windows)]
    fn a_copy_is_known_whatever_the_case_of_its_folder() {
        let (root, _) = repo_with_agents("case");
        std::fs::create_dir_all(root.join("Case/Pier")).unwrap();
        let copy = new_worktree(&root.join("Case/pier/worktrees"), &root.join("repo"), "try it out", "main").unwrap();
        assert!(read(&copy).unwrap().unwrap().copy.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_belongs_to_its_project() {
        let (root, _) = repo_with_agents("home");
        let repo = root.join("repo");
        std::fs::create_dir_all(repo.join("web")).unwrap();
        let trees = root.join("pier/worktrees");
        let (copy, web) =
            (new_worktree(&trees, &repo, "try it out", "main"), new_worktree(&trees, &repo.join("web"), "try it out", "main"));
        let is = |folder: &Path, home: &Path| std::fs::canonicalize(project_of(folder)).unwrap() == std::fs::canonicalize(home).unwrap();
        assert!(is(&copy.unwrap(), &repo) && is(&web.unwrap(), &repo.join("web")));
        assert_eq!(project_of(&repo.join("web")), repo.join("web"), "any other folder is itself");
        assert_eq!(project_of(&trees.join("repo/gone")), trees.join("repo/gone"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn two_copies_are_made_or_none() {
        let (root, _) = repo_with_agents("two-copies");
        let (repo, trees) = (root.join("repo"), root.join("pier").join("worktrees"));
        assert_eq!(new_worktrees(&trees, &repo, "try it out", "main", 2).unwrap().len(), 2);
        // The second name free for a folder, not for git: the first copy goes too.
        git(&repo, &["branch", "pier/one-more-try-2/z"]).unwrap();
        assert!(new_worktrees(&trees, &repo, "one more try", "main", 2).is_err());
        assert!(!trees.join("repo/one-more-try").exists());
        assert!(git(&repo, &["rev-parse", "--verify", "--quiet", "refs/heads/pier/one-more-try"]).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn all_is_committed_but_a_conflict() {
        let (root, _) = repo_with_agents("commit-all");
        let repo = root.join("repo");
        git(&repo, &["checkout", "-q", "-b", "side"]).unwrap();
        std::fs::write(repo.join("a.txt"), "side\n").unwrap();
        std::fs::write(repo.join("new.txt"), "new\n").unwrap();
        commit_all(&repo, "-1 bug: \"quoted\"").unwrap();
        let now = read(&repo).unwrap().unwrap();
        assert_eq!((now.changed.len(), now.commits[0].subject.as_str()), (0, "-1 bug: \"quoted\""));
        assert!(commit_all(&repo, "again").is_err(), "nothing to commit");

        git(&repo, &["checkout", "-q", "main"]).unwrap();
        std::fs::write(repo.join("a.txt"), "main\n").unwrap();
        commit_all(&repo, "main").unwrap();
        assert!(git(&repo, &["merge", "side"]).is_err());
        assert!(commit_all(&repo, "merge").unwrap_err().contains("in conflict"));
        assert!(read(&repo).unwrap().unwrap().changed.contains(&("UU".into(), "a.txt".into())), "still to settle");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stash_is_not_in_the_history() {
        let (root, _) = repo_with_agents("stash");
        let repo = root.join("repo");
        std::fs::write(repo.join("a.txt"), "two\n").unwrap();
        git(&repo, &["stash"]).unwrap();
        let subjects: Vec<String> = read(&repo).unwrap().unwrap().commits.into_iter().map(|c| c.subject).collect();
        assert_eq!(subjects, ["first"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_conversations_copy_is_merged_then_discarded() {
        let (root, _) = repo_with_agents("copy");
        let (repo, trees) = (root.join("repo"), root.join("pier/worktrees"));
        std::fs::write(repo.join(".gitignore"), "*.env\n").unwrap();
        commit_all(&repo, "ignore").unwrap();
        assert_eq!(read(&repo).unwrap().unwrap().copy, None, "the project itself");
        let at = new_worktree(&trees, &repo, "Fix the login", "main").unwrap();
        let copy = || read(&at).unwrap().unwrap().copy.expect("a copy");
        assert_eq!((copy().into.as_deref(), copy().ahead, copy().only_here), (Some("main"), false, OnlyHere::default()));
        // Each branch says where else it is open: it cannot be opened here too.
        let elsewhere =
            |folder: &Path, name: &str| read(folder).unwrap().unwrap().branches.into_iter().find(|b| b.name == name).unwrap().elsewhere;
        assert!(elsewhere(&at, "main").unwrap().ends_with("repo") && elsewhere(&at, "pier/fix-the-login").is_none());
        assert!(elsewhere(&repo, "pier/fix-the-login").unwrap().ends_with("fix-the-login") && elsewhere(&repo, "main").is_none());
        assert!(merge_copy(&copy().tree, "x").unwrap_err().starts_with("Nothing to merge"));

        std::fs::write(at.join("b.txt"), "b\n").unwrap();
        commit_all(&at, "b").unwrap();
        std::fs::create_dir_all(at.join("new")).unwrap();
        std::fs::write(at.join("new/c.txt"), "c\n").unwrap();
        std::fs::write(at.join("new/d.txt"), "d\n").unwrap();
        std::fs::write(at.join("my.env"), "KEY=1\n").unwrap();
        assert_eq!(copy().only_here, OnlyHere { files: 2, commits: 1, ignored: true, ..OnlyHere::default() });
        assert!(copy().ahead);

        // The same lines changed in the project: undone, and both stay as they were.
        std::fs::write(at.join("a.txt"), "copy\n").unwrap();
        std::fs::write(repo.join("a.txt"), "project\n").unwrap();
        commit_all(&repo, "a in the project").unwrap();
        assert!(merge_copy(&copy().tree, "the rest").unwrap_err().starts_with("Not merged"));
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap().trim(), "project");
        assert!(read(&repo).unwrap().unwrap().changed.is_empty());
        std::fs::write(at.join("a.txt"), "one\n").unwrap();
        assert_eq!(merge_copy(&copy().tree, "a as it was").unwrap(), "Merged into main");
        assert!(repo.join("new/c.txt").exists() && at.join("b.txt").exists(), "merged, and the copy stays");
        assert!(!copy().ahead, "all in the project");
        assert_eq!(copy().only_here, OnlyHere { ignored: true, ..OnlyHere::default() });

        // Told of nothing, then a file more: kept.
        let told = copy();
        std::fs::write(at.join("late.txt"), "late\n").unwrap();
        assert!(discard_copy(&told.tree, told.only_here).unwrap_err().contains("changed meanwhile"));
        assert!(at.join("late.txt").exists());
        let told = copy();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(at.join("new/c.txt")).unwrap();
            assert!(discard_copy(&told.tree, told.only_here).unwrap_err().contains("a program is open"));
            assert!(at.join("late.txt").exists() && at.join("a.txt").exists(), "nothing deleted");
            drop(held);
        }
        discard_copy(&told.tree, told.only_here).unwrap();
        assert!(!at.exists() && !trees.join("repo").exists());
        assert!(git(&repo, &["rev-parse", "--verify", "pier/fix-the-login"]).is_err());
        assert_eq!(git(&repo, &["worktree", "list"]).unwrap().lines().count(), 1);
        assert_eq!(std::fs::read_to_string(repo.join("new/c.txt")).unwrap().trim(), "c", "the project keeps what was merged");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_is_not_merged_over_a_conflict_and_a_hook_that_refuses_is_not_one() {
        let (root, _) = repo_with_agents("copy-refused");
        let repo = root.join("repo");
        let at = new_worktree(&root.join("pier/worktrees"), &repo, "Fix the login", "main").unwrap();
        let copy = || read(&at).unwrap().unwrap().copy.expect("a copy");
        std::fs::write(at.join("a.txt"), "copy\n").unwrap();
        commit_all(&at, "a in the copy").unwrap();
        std::fs::write(repo.join("a.txt"), "project\n").unwrap();
        commit_all(&repo, "a in the project").unwrap();
        // Pi merges the project into the copy, and stops at the conflict.
        assert!(git(&at, &["merge", "main"]).is_err());
        assert!(merge_copy(&copy().tree, "x").unwrap_err().contains("in conflict"));
        assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap().trim(), "project", "no conflict marks in the project");
        git(&at, &["merge", "--abort"]).unwrap();

        git(&at, &["reset", "-q", "--hard", "main"]).unwrap();
        std::fs::write(at.join("b.txt"), "b\n").unwrap();
        commit_all(&at, "b").unwrap();
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::write(repo.join(".git/hooks/commit-msg"), "#!/bin/sh\necho 'No ticket number' >&2\nexit 1\n").unwrap();
        assert_eq!(merge_copy(&copy().tree, "x").unwrap_err(), "No ticket number");
        assert!(read(&repo).unwrap().unwrap().changed.is_empty(), "undone");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_says_the_repositories_in_it_and_goes_over_what_an_earlier_one_left() {
        let (root, _) = repo_with_agents("copy-nested");
        let repo = root.join("repo");
        let at = new_worktree(&root.join("pier/worktrees"), &repo, "Fix the login", "main").unwrap();
        std::fs::create_dir_all(at.join("tool")).unwrap();
        for args in [&["init", "-q"][..], &["config", "user.name", "t"], &["config", "user.email", "t@t"]] {
            git(&at.join("tool"), args).unwrap();
        }
        git(&at.join("tool"), &["commit", "-q", "--allow-empty", "-m", "tool"]).unwrap();
        // Told of still once the copy has it committed, as a link without its files.
        commit_all(&at, "tool").unwrap();
        let copy = read(&at).unwrap().unwrap().copy.unwrap();
        assert_eq!(copy.only_here, OnlyHere { commits: 1, repositories: 1, ..OnlyHere::default() });
        let left = at.with_file_name("fix-the-login.deleting");
        std::fs::create_dir_all(left.join("old")).unwrap();
        discard_copy(&copy.tree, copy.only_here).unwrap();
        assert!(!at.exists() && !left.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_worktrees_name_is_one_windows_and_git_take() {
        assert_eq!(worktree_name("  "), "work");
        assert_eq!(worktree_name("con"), "work-con");
        assert_eq!(worktree_name("../..\\Évite: l'erreur"), "évite-l-erreur");
        assert!(valid_branch(&worktree_name(&"long".repeat(40))));
    }

    #[test]
    fn an_agents_own_repository_is_not_lost_by_a_merge() {
        let (root, make) = repo_with_agents("nested");
        let w = make("worker-1");
        let app = w.path.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("main.rs"), "work").unwrap();
        for args in [&["init", "-q"][..], &["config", "user.name", "t"], &["config", "user.email", "t@t"], &["add", "-A"]] {
            git(&app, args).unwrap();
        }
        git(&app, &["commit", "-q", "-m", "app"]).unwrap();
        let why = merge_agent(&w, "app").unwrap_err();
        assert!(why.contains("app"), "{why}");
        assert_eq!(std::fs::read_to_string(app.join("main.rs")).unwrap(), "work");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_the_agent_has_checked_out_is_merged() {
        let (root, make) = repo_with_agents("head");
        let w = make("worker-1");
        std::fs::write(w.path.join("b.txt"), "b").unwrap();
        git(&w.path, &["add", "-A"]).unwrap();
        git(&w.path, &["commit", "-q", "-m", "b"]).unwrap();
        git(&w.path, &["checkout", "-q", "-b", "feature/x"]).unwrap();
        std::fs::write(w.path.join("c.txt"), "c").unwrap();
        assert_eq!(merge_agent(&w, "c").unwrap(), "Merged into main");
        assert!(w.repo.join("b.txt").exists() && w.repo.join("c.txt").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_worktree_git_no_longer_knows_can_still_be_discarded() {
        let (root, make) = repo_with_agents("half");
        let w = make("worker-1");
        // As left when a program was running in it: its files gone from git's side, the folder still there.
        std::fs::remove_file(w.path.join(".git")).unwrap();
        git(&w.repo, &["worktree", "prune"]).unwrap();
        discard_agent(&w).unwrap();
        assert!(!w.path.exists());
        assert!(git(&w.repo, &["rev-parse", "--verify", &w.branch]).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
