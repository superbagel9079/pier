//! Accounts on GitHub, GitLab and Forgejo, through each forge's own command-line tool (`gh`, `glab`, `tea`):
//! they keep the accounts and the tokens (in Windows' credential store), Pier only asks them who is signed in and
//! starts their sign-in. Pi uses the same tools in its terminal, so an account added here is Pi's too.
//!
//! A sign-in runs one at a time; its progress (the one-time code to enter, the wait, the account) is read by the
//! settings, the Git view and the approval Pi asked it with.

use crate::command::quiet_command;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Forge {
    GitHub,
    GitLab,
    Forgejo,
}

pub const ALL: [Forge; 3] = [Forge::GitHub, Forge::GitLab, Forge::Forgejo];

impl Forge {
    pub fn name(self) -> &'static str {
        match self {
            Forge::GitHub => "GitHub",
            Forge::GitLab => "GitLab",
            Forge::Forgejo => "Forgejo",
        }
    }

    /// The key Pi's tool names it by.
    pub fn key(self) -> &'static str {
        match self {
            Forge::GitHub => "github",
            Forge::GitLab => "gitlab",
            Forge::Forgejo => "forgejo",
        }
    }

    pub fn from_key(key: &str) -> Option<Forge> {
        ALL.into_iter().find(|f| f.key().eq_ignore_ascii_case(key.trim()) || f.name().eq_ignore_ascii_case(key.trim()))
    }

    /// From a repository's web address, as `git::forge` names it.
    pub fn from_name(name: &str) -> Option<Forge> {
        ALL.into_iter().find(|f| f.name() == name)
    }

    pub fn cli(self) -> &'static str {
        match self {
            Forge::GitHub => "gh",
            Forge::GitLab => "glab",
            Forge::Forgejo => "tea",
        }
    }

    pub fn winget(self) -> &'static str {
        match self {
            Forge::GitHub => "GitHub.cli",
            Forge::GitLab => "GLab.GLab",
            Forge::Forgejo => "Gitea.tea",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            Forge::GitHub => "github.com",
            Forge::GitLab => "gitlab.com",
            Forge::Forgejo => "codeberg.org",
        }
    }

    /// The sign-in happens in Pier (a code to enter in the browser), or in a window of the tool's own.
    pub fn signs_in_here(self) -> bool {
        self == Forge::GitHub
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub forge: Forge,
    pub host: String,
    pub user: String,
    /// The one the tool uses for this host.
    pub active: bool,
    /// The tool says its token no longer works.
    pub broken: bool,
    /// tea's name for the login (what signing out takes).
    pub name: String,
}

// ------------------------------------------------------------------------------------------------- the tools

/// Where `cli` is: on Pier's PATH, or where winget puts it (installed after Pier started, PATH is not read again).
pub fn find(forge: Forge) -> Option<PathBuf> {
    let exe = format!("{}.exe", forge.cli());
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links"));
        dirs.push(PathBuf::from(&local).join("Programs").join("glab"));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(var) {
            dirs.push(PathBuf::from(&pf).join("GitHub CLI"));
            dirs.push(PathBuf::from(&pf).join("glab"));
            dirs.push(PathBuf::from(&pf).join("tea"));
        }
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

fn command(program: &std::path::Path) -> Command {
    let mut cmd = quiet_command(program);
    // No prompt ever waits on a closed stdin; no colours in what is read.
    cmd.env("GH_PROMPT_DISABLED", "1").env("NO_COLOR", "1").env("GLAB_NO_PROMPT", "1").env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

/// Runs the forge's tool; all it printed (both streams), and whether it succeeded.
fn run(forge: Forge, args: &[&str]) -> Result<(bool, String), String> {
    let exe = find(forge).ok_or_else(|| format!("{} is not installed", forge.cli()))?;
    let out = command(&exe).args(args).stdin(Stdio::null()).output().map_err(|e| format!("cannot run {}: {e}", forge.cli()))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), text))
}

/// What the forge's tool answers to `args`, given `input`; or what it said went wrong.
pub(crate) fn ask(forge: Forge, args: &[&str], input: &str) -> Result<String, String> {
    match ask_once(forge, args, input) {
        // Never reached, so nothing was done: a phone's connection may lose the forge's name now and then.
        Err(said) if said.starts_with("error connecting to ") => ask_once(forge, args, input),
        answer => answer,
    }
}

fn ask_once(forge: Forge, args: &[&str], input: &str) -> Result<String, String> {
    let failed = |e: std::io::Error| format!("cannot run {}: {e}", forge.cli());
    let exe = find(forge).ok_or_else(|| format!("{} is not installed", forge.cli()))?;
    let mut cmd = command(&exe);
    cmd.args(args).current_dir(crate::pi::sessions::home()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(failed)?;
    if let Some(mut to) = child.stdin.take() {
        let _ = to.write_all(input.as_bytes()); // ended before it read all: its own words say why
    }
    let out = child.wait_with_output().map_err(failed)?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(crate::command::said(&out)) }
}

/// The projects of the account signed in on github.com, its teams' too, the last worked on first: "owner/name", and whether
/// it is private.
/// shortcut: the first 100; an older one is found by its address.
pub fn projects() -> Result<Vec<(String, bool)>, String> {
    let list = ask(Forge::GitHub, &["api", "user/repos?per_page=100&sort=pushed", "--jq", ".[]|[.full_name,.private]|@tsv"], "")?;
    Ok(list.lines().filter_map(|l| l.split_once('\t')).map(|(name, private)| (name.to_owned(), private == "true")).collect())
}

/// The tool's version line, or `None` when it is not installed.
pub fn version(forge: Forge) -> Option<String> {
    let (_, text) = run(forge, &["--version"]).ok()?;
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

/// Who is signed in, on every host the tool knows.
pub fn accounts(forge: Forge) -> Result<Vec<Account>, String> {
    match forge {
        Forge::GitHub | Forge::GitLab => {
            // Signed out, the tool fails and says so: no account, not an error.
            let (_, text) = run(forge, &["auth", "status"])?;
            Ok(parse_status(forge, &text))
        }
        Forge::Forgejo => {
            let (ok, text) = run(forge, &["logins", "list", "--output", "csv"])?;
            if !ok {
                return Err(text.trim().lines().last().unwrap_or("tea failed").to_owned());
            }
            Ok(parse_tea(&text))
        }
    }
}

/// `gh auth status` and `glab auth status`: "Logged in to github.com account me (keyring)", then
/// "Active account: true"; glab says "Logged in to gitlab.com as me".
fn parse_status(forge: Forge, text: &str) -> Vec<Account> {
    let mut found: Vec<Account> = Vec::new();
    for line in text.lines() {
        let l = line.trim().trim_start_matches(['✓', 'X', '×', '!', '-', '*']).trim();
        let (broken, rest) = if let Some(r) = l.strip_prefix("Logged in to ") {
            (false, r)
        } else if let Some(r) = l.strip_prefix("Failed to log in to ") {
            (true, r)
        } else {
            if let Some(v) = l.strip_prefix("Active account:")
                && let Some(last) = found.last_mut()
            {
                last.active = v.trim() == "true";
            }
            continue;
        };
        let mut words = rest.split_whitespace();
        let Some(host) = words.next() else { continue };
        let user = match words.next() {
            Some("account") | Some("as") => words.next().unwrap_or("").trim_end_matches(['.', ',']),
            _ => "",
        };
        if user.is_empty() {
            continue;
        }
        // glab has one account per host, and says nothing of being active.
        let active = forge == Forge::GitLab;
        found.push(Account { forge, host: host.to_owned(), user: user.to_owned(), active, broken, name: String::new() });
    }
    found
}

/// `tea logins list --output csv`: a header line, then a quoted row per login.
fn parse_tea(text: &str) -> Vec<Account> {
    let rows: Vec<Vec<String>> =
        text.lines().filter(|l| l.contains(',')).map(|l| l.split(',').map(|c| c.trim().trim_matches('"').to_owned()).collect()).collect();
    let Some((head, rows)) = rows.split_first() else { return vec![] };
    let col = |name: &str| head.iter().position(|h| h.eq_ignore_ascii_case(name));
    let (Some(url), Some(user)) = (col("url"), col("user")) else { return vec![] };
    let (name, default) = (col("name"), col("default"));
    rows.iter()
        .filter_map(|r| {
            let host = r.get(url)?.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_owned();
            Some(Account {
                forge: Forge::Forgejo,
                host,
                user: r.get(user)?.clone(),
                active: default.and_then(|d| r.get(d)).is_some_and(|v| v == "true"),
                broken: false,
                name: name.and_then(|n| r.get(n)).cloned().unwrap_or_default(),
            })
        })
        .collect()
}

/// A host name the tools take: letters, digits, dots, dashes, an optional port.
pub fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() < 254
        && !host.starts_with(['.', '-'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

/// Signs `account` out of its tool.
pub fn sign_out(account: &Account) -> Result<(), String> {
    let args: Vec<&str> = match account.forge {
        Forge::GitHub => vec!["auth", "logout", "--hostname", &account.host, "--user", &account.user],
        Forge::GitLab => vec!["auth", "logout", "--hostname", &account.host],
        Forge::Forgejo => vec!["logins", "delete", &account.name],
    };
    said(run(account.forge, &args)?)
}

/// Makes `account` the one `gh` uses on its host (only gh keeps several per host).
pub fn switch(account: &Account) -> Result<(), String> {
    said(run(account.forge, &["auth", "switch", "--hostname", &account.host, "--user", &account.user])?)
}

fn said((ok, text): (bool, String)) -> Result<(), String> {
    if ok { Ok(()) } else { Err(text.trim().lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed").trim().to_owned()) }
}

/// Installs the forge's tool with winget, in a window the user watches (winget may ask to accept its terms).
pub fn install(forge: Forge) -> Result<(), String> {
    console(forge, &format!("Install {}", forge.cli()), &["winget", "install", "--id", forge.winget(), "-e", "--source", "winget"])
}

/// Runs `args` in a console window of its own, left open at the end so its last words can be read.
fn console(forge: Forge, title: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("cmd.exe");
    // From the user's folder: Windows looks for `gh` or `winget` in the current one first, and a project may hold one.
    cmd.args(["/c", "start", title, "cmd.exe", "/k"]).args(args).current_dir(crate::pi::sessions::home());
    // Installed since Pier started, it is not on Pier's PATH: its folder first.
    if let Some(dir) = find(forge).as_deref().and_then(std::path::Path::parent) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths(std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path))) {
            cmd.env("PATH", path);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // this cmd only starts the window
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("cannot open a window: {e}"))
}

// ------------------------------------------------------------------------------------------------- signing in

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Starting,
    /// Enter `code` at `url`, in the browser.
    Code {
        code: String,
        url: String,
    },
    /// The tool asks its questions in its own window.
    Window,
    Done {
        user: String,
    },
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct SignIn {
    pub forge: Forge,
    pub host: String,
    pub phase: Phase,
    /// Asked by Pi (its reason), or started in Pier.
    pub asked_by_pi: Option<String>,
    pub started: Instant,
}

impl SignIn {
    pub fn running(&self) -> bool {
        !matches!(self.phase, Phase::Done { .. } | Phase::Failed(_))
    }
}

/// How long a sign-in may wait for the user.
const WAIT: Duration = Duration::from_secs(15 * 60);

/// How long gh may take to give its code.
const START: Duration = Duration::from_secs(30);

static SIGN_IN: Mutex<Option<SignIn>> = Mutex::new(None);
static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn cancelled() -> bool {
    CANCEL.load(std::sync::atomic::Ordering::Relaxed)
}

/// Stops the sign-in going on (the tool is ended; nothing is saved).
pub fn cancel() {
    CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The sign-in going on, or the last one.
pub fn sign_in_state() -> Option<SignIn> {
    SIGN_IN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Shows `s` as the sign-in going on (previews).
#[doc(hidden)]
pub fn show_for_preview(s: Option<SignIn>) {
    *SIGN_IN.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

/// Forgets a finished sign-in (its card is closed).
pub fn dismiss() {
    let mut s = SIGN_IN.lock().unwrap_or_else(|e| e.into_inner());
    if s.as_ref().is_some_and(|s| !s.running()) {
        *s = None;
    }
}

fn set_phase(phase: Phase) {
    if let Some(s) = SIGN_IN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        s.phase = phase;
    }
}

/// Starts signing in to `host` on `forge`, unless a sign-in already runs. `reason`: why Pi asked, when it did.
pub fn start_sign_in(forge: Forge, host: &str, reason: Option<String>) {
    let host = if valid_host(host.trim()) { host.trim().to_ascii_lowercase() } else { forge.default_host().to_owned() };
    {
        let mut s = SIGN_IN.lock().unwrap_or_else(|e| e.into_inner());
        if s.as_ref().is_some_and(SignIn::running) {
            return;
        }
        *s = Some(SignIn { forge, host: host.clone(), phase: Phase::Starting, asked_by_pi: reason, started: Instant::now() });
        CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    crate::diag::info(crate::diag::Source::Pier, format!("sign-in to {} ({host}) started", forge.name()));
    std::thread::spawn(move || {
        let before: Vec<String> = accounts(forge).unwrap_or_default().into_iter().filter(|a| a.host == host).map(|a| a.user).collect();
        let result = if forge.signs_in_here() { gh_sign_in(&host) } else { window_sign_in(forge, &host, &before) };
        let phase = match result {
            Ok(user) => {
                crate::diag::info(crate::diag::Source::Pier, format!("signed in to {} as {user}", forge.name()));
                Phase::Done { user }
            }
            Err(e) => {
                crate::diag::error(crate::diag::Source::Pier, format!("sign-in to {}: {e}", forge.name()));
                Phase::Failed(e)
            }
        };
        set_phase(phase);
    });
}

/// `gh auth login --web`: gh prints a one-time code and the page to enter it on, then waits for GitHub's answer.
fn gh_sign_in(host: &str) -> Result<String, String> {
    let exe = find(Forge::GitHub).ok_or("gh is not installed")?;
    let mut child = command(&exe)
        .args(["auth", "login", "--hostname", host, "--web", "--git-protocol", "https", "--skip-ssh-key"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run gh: {e}"))?;
    // gh may wait for Enter before opening the browser: it gets one.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"\n");
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for stream in [child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), child.stdout.take().map(|s| Box::new(s) as _)]
        .into_iter()
        .flatten()
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
    }
    drop(tx);
    let (mut code, mut url, mut last) = (None::<String>, None::<String>, String::new());
    let started = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => {
                if let Some(c) = one_time_code(&line) {
                    code = Some(c);
                }
                if let Some(u) = line.split_whitespace().find(|w| w.starts_with("https://")) {
                    url = Some(u.trim_end_matches(['.', ',']).to_owned());
                }
                if let Some(c) = one_time_code(&line).filter(|_| code.is_some()) {
                    crate::diag::info(crate::diag::Source::Pier, format!("gh gave its one-time code ({} characters)", c.len()));
                }
                if let Some(c) = &code {
                    let page = url.clone().unwrap_or_else(|| format!("https://{host}/login/device"));
                    set_phase(Phase::Code { code: c.clone(), url: page });
                }
                if !line.trim().is_empty() {
                    last = line.trim().to_owned();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if cancelled() {
                    let _ = child.kill();
                    return Err("Cancelled".into());
                }
                if code.is_none() && started.elapsed() > START {
                    let _ = child.kill();
                    let said = if last.is_empty() { String::new() } else { format!(": {last}") };
                    return Err(format!("gh gave no code in {} s{said}", START.as_secs()));
                }
                if started.elapsed() > WAIT {
                    let _ = child.kill();
                    return Err("no answer from the browser in 15 minutes".into());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(if last.is_empty() { "gh could not sign in".into() } else { last });
    }
    // git push and pull over https then use this account.
    let _ = run(Forge::GitHub, &["auth", "setup-git", "--hostname", host]);
    accounts(Forge::GitHub)?
        .into_iter()
        .find(|a| a.host == host && a.active)
        .map(|a| a.user)
        .ok_or_else(|| "signed in, but gh shows no account".into())
}

/// "! First copy your one-time code: 4F2A-9C1D".
/// Newer gh: "! One-time code (8BCD-B5FA) copied to clipboard". Any word shaped XXXX-XXXX on a line about a code.
fn one_time_code(line: &str) -> Option<String> {
    if !line.to_ascii_lowercase().contains("code") {
        return None;
    }
    line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .find(|w| w.len() == 9 && w.as_bytes()[4] == b'-' && w.chars().filter(|c| c.is_ascii_alphanumeric()).count() == 8)
        .map(str::to_owned)
}

/// glab and tea ask their questions in a window of their own; Pier waits until a new account shows on `host`.
fn window_sign_in(forge: Forge, host: &str, before: &[String]) -> Result<String, String> {
    if find(forge).is_none() {
        return Err(format!("{} is not installed", forge.cli()));
    }
    let title = format!("Sign in to {}", forge.name());
    match forge {
        Forge::GitLab => console(forge, &title, &[forge.cli(), "auth", "login", "--hostname", host, "--git-protocol", "https"])?,
        _ => console(forge, &title, &[forge.cli(), "logins", "add", "--url", &format!("https://{host}")])?,
    }
    set_phase(Phase::Window);
    let started = Instant::now();
    while started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_secs(2));
        if cancelled() {
            return Err("Cancelled".into());
        }
        if let Some(a) = accounts(forge).unwrap_or_default().into_iter().find(|a| a.host == host && !before.contains(&a.user)) {
            return Ok(a.user);
        }
    }
    Err("no account appeared in 15 minutes".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gh_and_glab_say_who_is_signed_in() {
        let gh = "github.com\n  ✓ Logged in to github.com account octo (keyring)\n  - Active account: true\n  - Git operations protocol: https\n\n  ✓ Logged in to github.com account work-octo (keyring)\n  - Active account: false\n  X Failed to log in to ghe.corp.example account old (keyring)\n";
        let a = parse_status(Forge::GitHub, gh);
        assert_eq!(
            a.iter().map(|a| (a.host.as_str(), a.user.as_str(), a.active, a.broken)).collect::<Vec<_>>(),
            vec![("github.com", "octo", true, false), ("github.com", "work-octo", false, false), ("ghe.corp.example", "old", false, true),]
        );
        let glab = "gitlab.com\n  ✓ Logged in to gitlab.com as tanuki (C:\\Users\\x\\config.yml)\n  ✓ Git operations for gitlab.com configured to use https protocol.\n";
        let a = parse_status(Forge::GitLab, glab);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].user.as_str(), a[0].active), ("tanuki", true));
        assert!(parse_status(Forge::GitHub, "You are not logged into any GitHub hosts. To log in, run: gh auth login").is_empty());
    }

    #[test]
    fn tea_lists_its_logins() {
        let csv = "\"Name\",\"URL\",\"SSHHost\",\"User\",\"Default\"\n\"codeberg.org\",\"https://codeberg.org\",\"codeberg.org\",\"me\",\"true\"\n";
        let a = parse_tea(csv);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].host.as_str(), a[0].user.as_str(), a[0].name.as_str(), a[0].active), ("codeberg.org", "me", "codeberg.org", true));
    }

    #[test]
    fn the_one_time_code_and_hosts() {
        assert_eq!(one_time_code("! First copy your one-time code: 4F2A-9C1D").as_deref(), Some("4F2A-9C1D"));
        assert_eq!(one_time_code("! One-time code (8BCD-B5FA) copied to clipboard").as_deref(), Some("8BCD-B5FA"));
        assert_eq!(one_time_code("Open this URL to continue in your web browser: https://github.com/login/device"), None);
        assert!(valid_host("github.com") && valid_host("git.example.org:3000"));
        assert!(!valid_host("") && !valid_host("-x") && !valid_host("a b") && !valid_host("x&calc"));
        assert_eq!(Forge::from_key("GitHub"), Some(Forge::GitHub));
        assert_eq!(Forge::from_key("codeberg"), None);
    }
}
