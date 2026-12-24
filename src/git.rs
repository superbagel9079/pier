//! A project's git repository, as Pier shows it: the branch and how far it is from its remote, the changed files,
//! the branches, the recent commits with the lanes to draw them as a tree. Read with git itself (no window), and
//! the few actions the user starts from Pier: switch, create a branch, pull, push, fetch.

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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub name: String,
    pub current: bool,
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
    let mut cmd = std::process::Command::new("git");
    // Names as they are: `résumé.md`, not `"r\303\251sum\303\251.md"`.
    cmd.args(["-c", "core.quotepath=false"]).args(args).current_dir(dir).stdin(std::process::Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    cmd.envs(crate::pi::process::git_hardening_env(std::env::var("GIT_CONFIG_COUNT").ok().as_deref()));
    // The branch chip's `git status` every few seconds must not take index.lock and make Pi's own `git add` fail.
    cmd.env("GIT_OPTIONAL_LOCKS", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("cannot run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let said = if err.trim().is_empty() { String::from_utf8_lossy(&out.stdout).into_owned() } else { err.into_owned() };
        Err(reason(&said))
    }
}

/// What an agent changed in its worktree since it started: each file (git's status letter and its path), and the
/// diff. Its new files count: they are added to the worktree's index first (the agent's copy, not the user's).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentChanges {
    pub files: Vec<(String, String)>,
    pub diff: String,
}

pub fn agent_changes(w: &crate::session::agents::Worktree) -> Result<AgentChanges, String> {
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

/// Brings an agent's work into the user's branch: its changes committed in its worktree (`message`), then merged
/// into the repository's current branch, and the worktree and its branch removed. On a conflict the merge is undone
/// and git's reason returned: the worktree stays, to merge by hand.
pub fn merge_agent(w: &crate::session::agents::Worktree, message: &str) -> Result<String, String> {
    // The user's own merge under way: git would refuse, and undoing "ours" below would undo theirs.
    if git(&w.repo, &["rev-parse", "--quiet", "--verify", "MERGE_HEAD"]).is_ok() {
        return Err("A merge is already under way in your folder: finish it first".into());
    }
    git(&w.path, &["add", "-A"])?;
    if git(&w.path, &["diff", "--cached", "--quiet"]).is_err() {
        git(&w.path, &["commit", "--quiet", "-m", message])?;
    }
    let ahead = git(&w.repo, &["rev-list", "--count", &format!("{}..{}", w.base, w.branch)])?;
    if ahead.trim() == "0" {
        return Err("Nothing to merge: the agent changed nothing".into());
    }
    let into = git(&w.repo, &["branch", "--show-current"]).map(|b| b.trim().to_owned()).unwrap_or_default();
    if let Err(e) = git(&w.repo, &["merge", "--no-ff", "--no-edit", &w.branch]) {
        let _ = git(&w.repo, &["merge", "--abort"]);
        return Err(e);
    }
    let _ = git(&w.repo, &["worktree", "remove", "--force", &w.path.to_string_lossy()]);
    let _ = git(&w.repo, &["branch", "-d", &w.branch]);
    remove_if_empty(&w.path);
    Ok(if into.is_empty() { "Merged".into() } else { format!("Merged into {into}") })
}

/// Throws an agent's work away: its worktree and its branch.
pub fn discard_agent(w: &crate::session::agents::Worktree) -> Result<(), String> {
    if w.path.exists() {
        git(&w.repo, &["worktree", "remove", "--force", &w.path.to_string_lossy()])?;
    }
    let _ = git(&w.repo, &["worktree", "prune"]);
    remove_if_empty(&w.path);
    git(&w.repo, &["branch", "-D", &w.branch]).map(|_| ())
}

/// The folder Pier's worktrees of a repository go in, once its last one is gone.
fn remove_if_empty(worktree: &Path) {
    if let Some(parent) = worktree.parent() {
        let _ = std::fs::remove_dir(parent); // fails, and stays, while it holds anything
    }
}

/// What git said went wrong, in a line: its first `fatal:` or `error:` (the cause; the last one is often only
/// "failed to push some refs"), else its last line.
fn reason(said: &str) -> String {
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let cause = lines.iter().find(|l| l.starts_with("fatal:")).or_else(|| lines.iter().find(|l| l.starts_with("error:"))).or(lines.last());
    let line = cause.map_or("git failed", |l| l.trim_start_matches("fatal:").trim_start_matches("error:").trim());
    let mut out = line.to_owned();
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
    let refs = git(&root, &["for-each-ref", "--format=%(refname:short)%09%(upstream:short)%09%(HEAD)", "refs/heads"])?;
    repo.branches = refs
        .lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let name = p.next()?.to_owned();
            let upstream = p.next().filter(|u| !u.is_empty()).map(str::to_owned);
            Some(Branch { name, upstream, current: p.next() == Some("*") })
        })
        .collect();
    // A repository with no commit yet has no log.
    let n = format!("-n{COMMITS}");
    let log = git(&root, &["log", "--all", "--topo-order", &n, "--format=%H%x1f%P%x1f%h%x1f%cr%x1f%an%x1f%D%x1f%s"]).unwrap_or_default();
    repo.commits = log.lines().filter_map(commit).collect();
    repo.graph = graph(&repo.commits);
    let origin = git(&root, &["remote", "get-url", "origin"]).ok();
    repo.has_origin = origin.is_some();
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
        } else if let Some(rest) = line.strip_prefix("1 ").or_else(|| line.strip_prefix("u ")) {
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
    let rest = if let Some(r) = remote.strip_prefix("git@") {
        r.replacen(':', "/", 1)
    } else if let Some(r) = remote.strip_prefix("ssh://git@") {
        r.to_owned()
    } else {
        // Credentials in the address stay out of it.
        let r = remote.strip_prefix("https://").or_else(|| remote.strip_prefix("http://"))?;
        r.rsplit_once('@').map_or(r, |(_, host)| host).to_owned()
    };
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    Some(format!("https://{rest}"))
}

/// Which forge hosts a web address, by its name: GitHub, GitLab, or Forgejo/Gitea (Codeberg runs Forgejo).
pub fn forge(web: &str) -> Option<&'static str> {
    let host = web.strip_prefix("https://")?.split('/').next()?.to_ascii_lowercase();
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
        assert_eq!(web_address("https://user:tok@gitlab.com/o/r.git").as_deref(), Some("https://gitlab.com/o/r"));
        assert_eq!(forge("https://codeberg.org/o/r"), Some("Forgejo"));
        assert_eq!(forge("https://github.com/o/r"), Some("GitHub"));
        assert!(valid_branch("feat/cafe") && !valid_branch("a b") && !valid_branch("-x") && !valid_branch("a..b"));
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
        use crate::session::agents::Worktree;
        let root = std::env::temp_dir().join(format!("pier-agent-wt-{}", std::process::id()));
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
        let make = |name: &str| {
            let w = Worktree { path: root.join(name), branch: format!("pier/{name}"), base: base.clone(), repo: repo.clone() };
            git(&repo, &["worktree", "add", "-q", "-b", &w.branch, &w.path.to_string_lossy(), &base]).unwrap();
            w
        };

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
        git(&repo, &["checkout", "-q", "-b", "side", &base]).unwrap();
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
}
