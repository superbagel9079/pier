//! A pull request for the branch a repository is on: what it would bring, the one it has already, and opening a new one.
//! On GitHub with `gh`, which keeps the account; elsewhere, or signed out, on the forge's own page in the browser.
//! shortcut: `origin` is where it goes; a fork's request to the project it comes from is made on GitHub's page.

use crate::forge::Forge;
use crate::git::git;
use serde_json::Value;
use std::path::Path;

/// What the branch would bring.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The branch it goes into: the project's main one.
    pub base: String,
    pub commits: usize,
    /// Proposed from the commits.
    pub title: String,
    pub text: String,
}

/// One that exists.
#[derive(Debug, Clone, PartialEq)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub merged: bool,
}

/// What `branch` would bring to the main branch of `origin`, as of the last fetch. `None`: it is that branch, or has nothing
/// of its own.
pub fn offer(root: &Path, branch: &str) -> Option<Offer> {
    let base = base(root)?;
    let from = format!("refs/remotes/origin/{base}..refs/heads/{branch}");
    let log = git(root, &["log", "--reverse", "--no-merges", "--format=%s%x1f%b%x1e", &from]).ok()?;
    let commits: Vec<(&str, &str)> = log.split('\x1e').filter_map(|c| c.trim().split_once('\x1f')).collect();
    if branch == base || commits.is_empty() {
        return None;
    }
    let (title, mut text) = match commits[..] {
        [(subject, body)] => (subject.to_owned(), body.trim().to_owned()),
        _ => (spoken(branch), commits.iter().map(|(s, _)| format!("- {s}\n")).collect()),
    };
    if let Some(form) = template(root) {
        text = format!("{}\n\n{}", text.trim_end(), form.trim()).trim_start().to_owned();
    }
    Some(Offer { base, commits: commits.len(), title, text: text.trim_end().to_owned() })
}

/// The main branch of `origin`: what it says, else the usual names.
fn base(root: &Path) -> Option<String> {
    let said = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).ok();
    if let Some(name) = said.as_deref().and_then(|s| s.trim().strip_prefix("origin/")) {
        return Some(name.to_owned());
    }
    let has = |name: &&str| git(root, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{name}")]).is_ok();
    ["main", "master"].into_iter().find(has).map(str::to_owned)
}

/// A branch's name as a title: `pier/fix-the-login` is "Fix the login".
fn spoken(branch: &str) -> String {
    let words = branch.rsplit('/').next().unwrap_or(branch).replace(['-', '_'], " ");
    let mut c = words.trim().chars();
    c.next().map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

/// What the project asks each pull request to say.
fn template(root: &Path) -> Option<String> {
    let at = |dir: &str| std::fs::read_to_string(root.join(dir).join("pull_request_template.md")).ok();
    [".github", "", "docs"].into_iter().find_map(at).filter(|t| !t.trim().is_empty())
}

/// The pull request `branch` has on GitHub: open, or merged with nothing new since.
pub fn existing(root: &Path, web: &str, branch: &str) -> Option<Pull> {
    let head = git(root, &["rev-parse", &format!("refs/heads/{branch}")]).ok()?;
    let head_is = format!("--head={branch}");
    let args = ["pr", "list", "-R", web, "--state=all", &head_is, "--json=number,title,url,state,isCrossRepository,headRefOid"];
    // Not reachable, or not allowed: none known, and GitHub itself refuses a second one.
    current(&crate::forge::ask(Forge::GitHub, &args, "").ok()?, head.trim())
}

fn current(list: &str, head: &str) -> Option<Pull> {
    let list: Vec<Value> = serde_json::from_str(list).ok()?;
    let mine = || list.iter().filter(|p| p["isCrossRepository"] != true);
    let found = mine().find(|p| p["state"] == "OPEN").or_else(|| mine().find(|p| p["state"] == "MERGED" && p["headRefOid"] == head))?;
    Some(Pull {
        number: found["number"].as_u64()?,
        title: found["title"].as_str()?.to_owned(),
        url: found["url"].as_str()?.to_owned(),
        merged: found["state"] == "MERGED",
    })
}

/// Sends `branch` to `origin`: a pull request is between two branches of the server.
pub fn publish(root: &Path, branch: &str) -> Result<String, String> {
    git(root, &["push", "-u", "origin", branch])
}

/// Sends `branch`, then opens its pull request on GitHub.
pub fn open(root: &Path, web: &str, base: &str, branch: &str, title: &str, text: &str) -> Result<Pull, String> {
    publish(root, branch)?;
    let (into, from, called) = (format!("--base={base}"), format!("--head={branch}"), format!("--title={title}"));
    let said = crate::forge::ask(Forge::GitHub, &["pr", "create", "-R", web, &into, &from, &called, "--body-file=-"], text)?;
    let url = said.split_whitespace().rev().find(|w| w.starts_with("https://") || w.starts_with("http://"));
    let url = url.ok_or("gh did not say where the pull request is")?.to_owned();
    let number = url.rsplit('/').next().and_then(|n| n.parse().ok()).unwrap_or(0);
    Ok(Pull { number, title: title.to_owned(), url, merged: false })
}

/// The forge's own page to open one, filled with the branches.
pub fn page(forge: Forge, web: &str, base: &str, branch: &str) -> String {
    let (base, branch) = (crate::addons::encode(base), crate::addons::encode(branch));
    match forge {
        Forge::GitHub => format!("{web}/compare/{base}...{branch}?expand=1"),
        Forge::GitLab => {
            format!("{web}/-/merge_requests/new?merge_request%5Bsource_branch%5D={branch}&merge_request%5Btarget_branch%5D={base}")
        }
        Forge::Forgejo => format!("{web}/compare/{base}...{branch}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_says_what_it_would_bring_and_is_sent() {
        let root = std::env::temp_dir().join(format!("pier-pull-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let repo = root.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |args: &[&str]| git(&repo, args).unwrap();
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.name", "a"]);
        run(&["config", "user.email", "a@example.org"]);
        run(&["commit", "--allow-empty", "-qm", "first"]);
        run(&["init", "-q", "--bare", "../server"]);
        run(&["remote", "add", "origin", "../server"]);
        assert_eq!(offer(&repo, "main"), None, "nothing on the server yet");
        publish(&repo, "main").unwrap();
        run(&["checkout", "-qb", "pier/fix-the-login"]);
        assert_eq!(offer(&repo, "pier/fix-the-login"), None, "no commit of its own");

        run(&["commit", "--allow-empty", "-qm", "Ask again\n\nAfter a wrong password."]);
        let one = offer(&repo, "pier/fix-the-login").unwrap();
        assert_eq!(
            (one.base.as_str(), one.commits, one.title.as_str(), one.text.as_str()),
            ("main", 1, "Ask again", "After a wrong password.")
        );

        run(&["commit", "--allow-empty", "-qm", "Say why"]);
        std::fs::write(repo.join("PULL_REQUEST_TEMPLATE.md"), "## Tests\n").unwrap();
        let two = offer(&repo, "pier/fix-the-login").unwrap();
        assert_eq!((two.commits, two.title.as_str()), (2, "Fix the login"));
        assert!(two.text.starts_with("- Ask again\n- Say why"));
        #[cfg(windows)]
        assert_eq!(two.text, "- Ask again\n- Say why\n\n## Tests");

        // Made from origin/main, a branch follows it: it still goes to one of its own name.
        run(&["branch", "-u", "origin/main"]);
        publish(&repo, "pier/fix-the-login").unwrap();
        assert_eq!(run(&["rev-parse", "HEAD"]), run(&["rev-parse", "origin/pier/fix-the-login"]));
        assert_ne!(run(&["rev-parse", "HEAD"]), run(&["rev-parse", "origin/main"]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_pull_request_of_a_branch_is_the_open_one_or_the_one_just_merged() {
        let one = |n: u64, state: &str, head: &str, fork: bool| {
            format!(
                r#"{{"number":{n},"title":"T","url":"https://x/pull/{n}","state":"{state}","headRefOid":"{head}","isCrossRepository":{fork}}}"#
            )
        };
        let of = |list: &[String]| current(&format!("[{}]", list.join(",")), "abc").map(|p| (p.number, p.merged));
        assert_eq!(of(&[one(3, "MERGED", "abc", false), one(2, "OPEN", "old", false)]), Some((2, false)));
        assert_eq!(of(&[one(3, "MERGED", "abc", false)]), Some((3, true)));
        assert_eq!(of(&[one(3, "MERGED", "old", false)]), None, "work since");
        assert_eq!(of(&[one(3, "CLOSED", "abc", false), one(4, "OPEN", "abc", true)]), None, "given up, and a fork's own");
        assert_eq!(current("not json", "abc"), None);
    }

    #[test]
    fn each_forge_has_its_page() {
        let page = |f| page(f, "https://h/o/r", "main", "pier/a&b");
        assert_eq!(page(Forge::GitHub), "https://h/o/r/compare/main...pier%2Fa%26b?expand=1");
        assert_eq!(page(Forge::Forgejo), "https://h/o/r/compare/main...pier%2Fa%26b");
        assert!(page(Forge::GitLab).ends_with("source_branch%5D=pier%2Fa%26b&merge_request%5Btarget_branch%5D=main"));
    }
}
