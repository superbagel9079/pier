//! Settings › Updates: what has a newer version (Pier from its repository, Pi, Pier's browser server, Pi's
//! packages) and the updates themselves, each started by the user. Checking only looks: it asks npm's registry
//! and fetches the repository, it changes nothing.

use crate::command::{quiet_command, said};
use crate::diag::{self, Source};
use crate::git::git;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How often Pier looks for updates by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Every {
    Never,
    Day,
    Week,
}

/// What the last check found; kept between runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Found {
    /// Seconds since 1970, to know when the next check is due.
    pub checked_secs: u64,
    /// "2026-12-10 14:02", shown.
    pub checked_at: String,
    pub pi_latest: Option<String>,
    pub mcp_latest: Option<String>,
    /// New commits on the repository's main branch, not in this folder yet.
    pub pier_behind: Option<u32>,
    /// The version of the last installer on GitHub, for a Pier that came from one.
    pub pier_latest: Option<String>,
    /// Pi's packages, installed for all projects, that `pi update` would change.
    pub packages: Vec<String>,
    /// What could not be checked, and why.
    pub errors: Vec<String>,
}

/// What can be updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    Pier,
    Pi,
    BrowserServer,
    Packages,
}

/// Where an update is.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    Working(String),
    Done(String),
    Failed(String),
    /// Pier was built anew, here: it takes over when Pier restarts.
    Relaunch(PathBuf),
}

#[derive(Default)]
struct State {
    found: Option<Found>,
    checking: bool,
    jobs: Vec<(Item, Job)>,
}

static STATE: Mutex<State> = Mutex::new(State { found: None, checking: false, jobs: Vec::new() });

/// Pier's browser server, the version Pier was made with.
pub const PINNED_MCP: &str = "0.0.86";
const MCP_PACKAGE: &str = "@playwright/mcp";
const PI_PACKAGE: &str = "@earendil-works/pi-coding-agent";
/// The commit Pier was built from (build.rs).
pub const COMMIT: &str = env!("PIER_COMMIT");
/// The folder Pier was built from.
pub const SOURCE: &str = env!("CARGO_MANIFEST_DIR");

/// Whether this Pier came with the installer (.github/workflows/release.yml): there is no source here to build from.
pub const RELEASED: bool = option_env!("PIER_RELEASED").is_some();
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn file() -> PathBuf {
    crate::settings::path().with_file_name("updates.json")
}

/// What the last check found (read from disk the first time).
pub fn found() -> Option<Found> {
    let mut s = lock();
    if s.found.is_none() {
        s.found = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok());
    }
    s.found.clone()
}

pub fn checking() -> bool {
    lock().checking
}

pub fn job(item: Item) -> Option<Job> {
    lock().jobs.iter().find(|(i, _)| *i == item).map(|(_, j)| j.clone())
}

fn set_job(item: Item, job: Job) {
    let mut s = lock();
    s.jobs.retain(|(i, _)| *i != item);
    s.jobs.push((item, job));
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether a check is due by itself, `every` asking.
pub fn due(every: Every) -> bool {
    let wait = match every {
        Every::Never => return false,
        Every::Day => 24 * 3600,
        Every::Week => 7 * 24 * 3600,
    };
    found().is_none_or(|f| now_secs().saturating_sub(f.checked_secs) >= wait)
}

/// Looks for updates, in the background; `wake` when found.
pub fn check(wake: impl Fn() + Send + 'static) {
    {
        let mut s = lock();
        if s.checking {
            return;
        }
        s.checking = true;
    }
    std::thread::spawn(move || {
        let f = look();
        let _ = std::fs::write(file(), serde_json::to_vec_pretty(&f).unwrap_or_default());
        let mut s = lock();
        s.found = Some(f);
        s.checking = false;
        drop(s);
        wake();
    });
}

fn look() -> Found {
    let mut errors = Vec::new();
    let mut latest = |package: &str| match crate::addons::fetch(&format!("https://registry.npmjs.org/{package}/latest")) {
        Ok(body) => serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v["version"].as_str().map(str::to_owned)),
        Err(e) => {
            errors.push(format!("{package}: {e}"));
            None
        }
    };
    let pi_latest = latest(PI_PACKAGE);
    let mcp_latest = latest(MCP_PACKAGE);
    let pier = if RELEASED { pier_released().map(|v| (None, Some(v))) } else { pier_behind().map(|n| (Some(n), None)) };
    let (pier_behind, pier_latest) = pier.unwrap_or_else(|e| {
        errors.push(format!("Pier: {e}"));
        (None, None)
    });
    let mut packages = Vec::new();
    for source in crate::addons::packages(&crate::addons::Scope::Everywhere) {
        match package_new(&source) {
            Ok(true) => packages.push(source),
            Ok(false) => {}
            Err(e) => errors.push(format!("{source}: {e}")),
        }
    }
    let (day, time) = (diag::today(), diag::clock());
    let f = Found {
        checked_secs: now_secs(),
        checked_at: format!("{day} {}", &time[..5]),
        pi_latest,
        mcp_latest,
        pier_behind,
        pier_latest,
        packages,
        errors,
    };
    diag::info(
        Source::Pier,
        format!(
            "updates checked: Pi {} (have {}), browser server {} (have {}), Pier: {}",
            f.pi_latest.as_deref().unwrap_or("?"),
            pi_version(),
            f.mcp_latest.as_deref().unwrap_or("?"),
            mcp_version(),
            pier_new(&f).as_deref().unwrap_or("nothing new")
        ),
    );
    for e in &f.errors {
        diag::error(Source::Pier, format!("update check: {e}"));
    }
    f
}

/// Where a package comes from, for one that `pi update` may change.
#[derive(Debug, PartialEq)]
enum Follows<'a> {
    Npm(&'a str),
    /// The folder of its clone, in Pi's own.
    Git(PathBuf),
}

/// What `source` follows, as Pi reads it (its core/package-manager.js); `None` for a folder of this computer, and for a
/// version the source names: Pi keeps that one.
/// shortcut: an npm range (`^1.2`) counts as a version, though Pi moves inside it; read ranges if one is ever used.
fn follows(source: &str) -> Option<Follows<'_>> {
    if let Some(name) = source.strip_prefix("npm:") {
        let name = name.trim();
        return (!name.chars().skip(1).any(|c| c == '@')).then_some(Follows::Npm(name));
    }
    let address = source.strip_prefix("git:").unwrap_or(source).trim();
    let address = address.split_once("://").map_or(address, |(_, a)| a);
    let address = address.strip_prefix("git@").unwrap_or(address);
    let (host, path) = address.split_once(['/', ':'])?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    let plain = host.contains('.') && !host.starts_with('.') && path.contains('/') && !path.contains(['@', '\\']) && !path.contains("..");
    plain.then(|| Follows::Git(crate::pi::config::agent_dir().join("git").join(host).join(path)))
}

/// Whether Pi keeps a package at the version it has.
pub fn package_kept(source: &str) -> bool {
    follows(source).is_none()
}

/// Whether `pi update` would bring a newer version of a package.
fn package_new(source: &str) -> Result<bool, String> {
    match follows(source) {
        Some(Follows::Npm(name)) => {
            let file = crate::pi::config::agent_dir().join("npm").join("node_modules").join(name).join("package.json");
            let version = |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).ok()?["version"].as_str().map(str::to_owned);
            let Some(have) = std::fs::read(file).ok().and_then(|b| version(&b)) else { return Ok(false) };
            let latest = crate::addons::fetch(&format!("https://registry.npmjs.org/{}/latest", name.replace('/', "%2F")))?;
            Ok(newer(version(&latest).as_deref(), &have))
        }
        Some(Follows::Git(dir)) if dir.join(".git").exists() => {
            let there = git(&dir, &["-c", "credential.interactive=false", "ls-remote", "origin", "HEAD"])?;
            let here = git(&dir, &["rev-parse", "HEAD"])?;
            Ok(there.split_whitespace().next().is_some_and(|c| c != here.trim()))
        }
        _ => Ok(false),
    }
}

/// The version of the last release on GitHub.
fn pier_released() -> Result<String, String> {
    version_of(&crate::addons::fetch("https://api.github.com/repos/superbagel9079/pier/releases/latest")?)
}

/// "0.2.0", from GitHub's words about the release tagged "v0.2.0".
fn version_of(release: &[u8]) -> Result<String, String> {
    let release: serde_json::Value = serde_json::from_slice(release).map_err(|e| format!("GitHub said something else: {e}"))?;
    let tag = release["tag_name"].as_str().ok_or("GitHub named no version")?;
    Ok(tag.trim_start_matches('v').to_owned())
}

/// What is new for Pier by the last check, in words.
pub fn pier_new(f: &Found) -> Option<String> {
    if RELEASED {
        return f.pier_latest.as_deref().filter(|l| newer(Some(l), VERSION)).map(|l| format!("{l} available"));
    }
    f.pier_behind.filter(|n| *n > 0).map(|n| crate::text::count(n as usize, "new commit"))
}

/// How many commits the repository's main branch has that this folder has not (it fetches, nothing more).
fn pier_behind() -> Result<u32, String> {
    let dir = Path::new(SOURCE);
    if !dir.join(".git").exists() {
        return Err(format!("{SOURCE} is not a git repository any more"));
    }
    // Nobody asked for this one: no sign-in window.
    git(dir, &["-c", "credential.interactive=false", "fetch", "--quiet", "origin", "main"])?;
    // From the commit this Pier was built from: the folder can be ahead of the program that runs.
    let from = if !COMMIT.is_empty() && git(dir, &["cat-file", "-e", &format!("{COMMIT}^{{commit}}")]).is_ok() { COMMIT } else { "HEAD" };
    git(dir, &["rev-list", "--count", &format!("{from}..origin/main")])?.trim().parse().map_err(|e| format!("git said something else: {e}"))
}

fn quiet(program: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = quiet_command(program);
    cmd.args(args).current_dir(dir).stdin(std::process::Stdio::null());
    let out = cmd.output().map_err(|e| format!("cannot run {}: {e}", program.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(said(&out).lines().last().unwrap_or("it failed").trim().to_owned())
    }
}

/// Cargo: on PATH, or where rustup puts it.
fn cargo() -> PathBuf {
    let on_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("cargo.exe")).find(|p| p.is_file()));
    on_path
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo").join("bin").join("cargo.exe")).filter(|p| p.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("cargo"))
}

/// The Pi installed: its installer's current version.
pub fn pi_version() -> String {
    let install = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join(".pi").join("agent").join("install");
    if let Ok(v) = std::fs::read_to_string(install.join("current-version"))
        && !v.trim().is_empty()
    {
        return v.trim().to_owned();
    }
    let mut found: Vec<String> = std::fs::read_dir(install.join("releases"))
        .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    found.sort_by(|a, b| compare(a, b));
    found.pop().unwrap_or_else(|| "not found".into())
}

/// The browser server's version in Pi's mcp.json (Pier's own when it is not there).
pub fn mcp_version() -> String {
    let path = crate::addons::Scope::Everywhere.mcp_path();
    let file: serde_json::Value = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let args = file["mcpServers"][crate::addons::BROWSER_SERVER]["args"].as_array().cloned().unwrap_or_default();
    args.iter()
        .filter_map(|a| a.as_str())
        .find_map(|a| a.strip_prefix(&format!("{MCP_PACKAGE}@")).map(str::to_owned))
        .unwrap_or_else(|| PINNED_MCP.into())
}

/// Versions compared by their numbers ("0.0.100" after "0.0.86").
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| v.split(['.', '-']).map(|n| n.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a).cmp(&parts(b))
}

pub fn newer(latest: Option<&str>, have: &str) -> bool {
    latest.is_some_and(|l| compare(l, have).is_gt())
}

/// What has a newer version, by the last check.
pub fn available() -> Vec<Item> {
    let Some(f) = found() else { return Vec::new() };
    let mut out = Vec::new();
    if pier_new(&f).is_some() {
        out.push(Item::Pier);
    }
    if newer(f.pi_latest.as_deref(), &pi_version()) {
        out.push(Item::Pi);
    }
    if newer(f.mcp_latest.as_deref(), &mcp_version()) {
        out.push(Item::BrowserServer);
    }
    if !f.packages.is_empty() {
        out.push(Item::Packages);
    }
    out
}

/// Starts an update, in the background; `wake` at each step.
pub fn update(item: Item, wake: impl Fn() + Send + Clone + 'static) {
    if matches!(job(item), Some(Job::Working(_))) {
        return;
    }
    set_job(item, Job::Working("Starting…".into()));
    std::thread::spawn(move || {
        let step = |text: &str| {
            set_job(item, Job::Working(text.into()));
            wake();
        };
        let result = match item {
            Item::Pi => pi_update(&["update", "--self"], &step).map(|()| Job::Done(format!("Pi {} installed", pi_version()))),
            Item::Packages => pi_update(&["update", "--extensions"], &step).map(|()| {
                if let Some(f) = lock().found.as_mut() {
                    f.packages.clear();
                    let _ = std::fs::write(file(), serde_json::to_vec_pretty(f).unwrap_or_default());
                }
                Job::Done("Packages up to date".into())
            }),
            Item::BrowserServer => browser_server_update().map(|v| Job::Done(format!("{MCP_PACKAGE} {v}: new conversations use it"))),
            Item::Pier if RELEASED => pier_download(&step),
            Item::Pier => pier_update(&step),
        };
        let job = result.unwrap_or_else(Job::Failed);
        match &job {
            Job::Failed(e) => diag::error(Source::Pier, format!("update of {item:?} failed: {e}")),
            Job::Done(d) => diag::info(Source::Pier, format!("update of {item:?}: {d}")),
            Job::Relaunch(p) => diag::info(Source::Pier, format!("Pier built anew at {}", p.display())),
            Job::Working(_) => {}
        }
        set_job(item, job);
        wake();
    });
}

fn pi_update(args: &[&str], step: &dyn Fn(&str)) -> Result<(), String> {
    step("Pi is updating…");
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let out = crate::pi::process::run(args, &home).map_err(|e| format!("cannot run Pi: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(said(&out).lines().last().unwrap_or("Pi could not update").to_owned()) }
}

/// Puts the newest version of the browser server in Pi's mcp.json (Pier keeps a newer one than its own).
fn browser_server_update() -> Result<String, String> {
    let latest = found().and_then(|f| f.mcp_latest).ok_or("no version found: check again")?;
    download_browser_server(&latest)?;
    crate::addons::set_browser_server_version(&latest)?;
    Ok(latest)
}

/// Downloads `version` of the browser server, before Pi is pointed at it: Pi starts it from the copy on disk
/// (`addons::browser_server`), and npm does not find there a version newer than what it last read of the package.
pub fn download_browser_server(version: &str) -> Result<(), String> {
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    quiet(Path::new(npx), &home, &["-y", &format!("{MCP_PACKAGE}@{version}"), "--version"])
        .map(drop)
        .map_err(|e| format!("could not download {MCP_PACKAGE} {version}: {e}"))
}

/// The last installer, from GitHub: Relaunch runs it.
fn pier_download(step: &dyn Fn(&str)) -> Result<Job, String> {
    step("Downloading Pier…");
    let setup = std::env::temp_dir().join("pier-setup.exe");
    let url = "https://github.com/superbagel9079/pier/releases/latest/download/pier-setup.exe";
    crate::addons::curl(&["--retry", "3", "-o", &setup.display().to_string(), url])?;
    if let Some(f) = lock().found.as_mut() {
        f.pier_latest = None;
    }
    Ok(Job::Relaunch(setup))
}

/// Brings the folder up to date and builds Pier aside (the running one is locked): Relaunch swaps them.
fn pier_update(step: &dyn Fn(&str)) -> Result<Job, String> {
    let dir = Path::new(SOURCE);
    step("Getting the new commits…");
    git(dir, &["pull", "--ff-only", "origin", "main"]).map_err(|e| format!("git pull: {e}"))?;
    step("Building Pier (a few minutes)…");
    let target = dir.join("target").join("update");
    let target_arg = target.display().to_string();
    quiet(&cargo(), dir, &["build", "--release", "--target-dir", &target_arg]).map_err(|e| format!("cargo build: {e}"))?;
    let built = target.join("release").join(if cfg!(windows) { "pier.exe" } else { "pier" });
    if !built.is_file() {
        return Err(format!("the build left no {}", built.display()));
    }
    if let Some(f) = lock().found.as_mut() {
        f.pier_behind = Some(0);
    }
    Ok(Job::Relaunch(built))
}

/// The build to start once Pier has closed; `None` when the user kept it open after all.
static NEXT: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn relaunch_at_exit(built: Option<PathBuf>) {
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = built;
}

/// The window has closed: starts the new build if that is why.
pub fn at_exit() {
    let next = NEXT.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(built) = next
        && let Err(e) = relaunch(&built)
    {
        diag::error(Source::Pier, e);
    }
}

/// Once Pier has ended, a helper puts the new build in place of this one (or runs the installer) and starts it.
fn relaunch(built: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from(SOURCE));
    let script = format!(
        "Wait-Process -Id {} -ErrorAction SilentlyContinue; {}; Start-Process -FilePath {} -WorkingDirectory {}",
        std::process::id(),
        if RELEASED { setup_script(built) } else { swap_script(built, &exe) },
        quoted(&exe),
        quoted(&cwd)
    );
    helper(&script).spawn().map(drop).map_err(|e| format!("cannot start the helper: {e}"))?;
    // What it says was found for this build: the next one looks for itself.
    let _ = std::fs::remove_file(file());
    diag::info(Source::Pier, "relaunching into the new build");
    Ok(())
}

/// What does the work once Pier has ended. Not a `DETACHED_PROCESS`: PowerShell then ends at once, says all is well, and
/// has run nothing.
fn helper(script: &str) -> std::process::Command {
    let mut cmd = quiet_command("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    cmd
}

/// The PowerShell that installs without a window. Another Pier open is not closed: the old version then stays.
fn setup_script(setup: &Path) -> String {
    let setup = quoted(setup);
    let quiet = "'/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOCLOSEAPPLICATIONS'";
    format!("Start-Process -FilePath {setup} -ArgumentList {quiet} -Wait; Remove-Item -LiteralPath {setup} -Force")
}

/// The PowerShell that puts `built` in place of `exe`. The old one is moved aside first: Windows writes over no program
/// that runs (another Pier window), but it lets it be renamed. It comes back when the new one cannot be copied.
fn swap_script(built: &Path, exe: &Path) -> String {
    let (built, old, exe) = (quoted(built), quoted(&exe.with_extension("exe.old")), quoted(exe));
    format!(
        "Move-Item -LiteralPath {exe} -Destination {old} -Force; $moved = $?; \
         Copy-Item -LiteralPath {built} -Destination {exe} -Force; \
         if ($?) {{ Remove-Item -LiteralPath {old} -Force }} elseif ($moved) {{ Move-Item -LiteralPath {old} -Destination {exe} -Force }}"
    )
}

/// A path as PowerShell reads it literally: it ends a quoted text at a curly quote too.
fn quoted(path: &Path) -> String {
    let mut quoted = String::from("'");
    for c in path.display().to_string().chars() {
        quoted.extend(std::iter::repeat_n(c, if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') { 2 } else { 1 }));
    }
    quoted + "'"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// npx found and run as Pier does it (network, or npm's copy): `cargo test --lib live_browser_server -- --ignored`.
    #[test]
    #[ignore]
    fn live_browser_server() {
        download_browser_server(PINNED_MCP).unwrap();
        assert!(download_browser_server("0.0.0-none").is_err());
    }

    #[test]
    #[cfg(windows)]
    fn a_new_build_takes_the_place_of_a_program_that_runs() {
        let dir = std::env::temp_dir().join(format!("pier-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, built) = (dir.join("it's pier.exe"), dir.join("built.exe"));
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(system.join("PING.EXE"), &exe).unwrap();
        std::fs::write(&built, "new").unwrap();
        let mut ping = std::process::Command::new(&exe);
        std::os::windows::process::CommandExt::creation_flags(&mut ping, 0x0800_0000); // CREATE_NO_WINDOW
        let mut runs = ping.args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let powershell = system.join("WindowsPowerShell/v1.0/powershell.exe");
        let swap = |built: &Path| quiet(&powershell, &dir, &["-NoProfile", "-NonInteractive", "-Command", &swap_script(built, &exe)]);
        let _ = swap(&built);
        let after = std::fs::read(&exe);
        // Ended first: the program still running holds the name the old one is moved aside to.
        let _ = runs.kill();
        let _ = runs.wait();
        let _ = swap(&dir.join("none.exe"));
        let kept = std::fs::read(&exe);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(after.unwrap() == b"new");
        assert!(kept.unwrap() == b"new", "nothing to copy: the old one comes back");
    }

    #[test]
    #[cfg(windows)]
    fn the_helper_does_its_work() {
        let done = std::env::temp_dir().join(format!("pier-helper-{}", std::process::id()));
        let ended = helper(&format!("Set-Content -LiteralPath {} done", quoted(&done))).spawn().unwrap().wait();
        let worked = std::fs::remove_file(&done).is_ok();
        assert!(ended.unwrap().success() && worked);
    }

    #[test]
    fn a_package_kept_at_its_version_is_not_offered_again() {
        for kept in [
            "git:github.com/acme/tools@v5.4.0",
            "https://github.com/acme/tools@main",
            "git:git@github.com:acme/tools@v1",
            "npm:tools@1.2.3",
            "npm:@acme/tools@1.2.3",
            "./tools",
            "../tools/here",
            "C:/work/tools",
            "~/tools",
            "git:github.com/../tools",
        ] {
            assert!(package_kept(kept), "{kept}");
        }
        assert_eq!(follows("npm:@acme/tools"), Some(Follows::Npm("@acme/tools")));
        let clone = Some(Follows::Git(crate::pi::config::agent_dir().join("git/github.com/acme/tools")));
        for source in [
            "git:github.com/acme/tools",
            "https://github.com/acme/tools.git",
            "git:git@github.com:acme/tools",
            "ssh://git@github.com/acme/tools",
        ] {
            assert_eq!(follows(source), clone, "{source}");
        }
    }

    #[test]
    fn a_package_that_follows_its_repository_is_offered_when_it_has_moved() {
        let root = crate::pi::config::agent_dir().join("git").join("example.org").join(format!("own{}", std::process::id()));
        let (there, here) = (root.join("there"), root.join("here"));
        std::fs::create_dir_all(&there).unwrap();
        let commit =
            || git(&there, &["-c", "user.name=a", "-c", "user.email=a@example.org", "commit", "--allow-empty", "-qm", "x"]).unwrap();
        git(&there, &["init", "-q"]).unwrap();
        commit();
        git(&root, &["clone", "-q", "there", "here"]).unwrap();
        let source = format!("git:example.org/own{}/here", std::process::id());
        let before = package_new(&source);
        commit();
        let after = package_new(&source);
        let _ = std::fs::remove_dir_all(&root);
        assert!(here.starts_with(&root) && before == Ok(false) && after == Ok(true), "{before:?} {after:?}");
    }

    #[test]
    fn a_release_says_its_version() {
        assert_eq!(version_of(br#"{"tag_name":"v0.2.0","name":"Pier"}"#).unwrap(), "0.2.0");
        assert!(version_of(br#"{"message":"Not Found"}"#).is_err() && version_of(b"<html>").is_err());
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(compare("0.0.100", "0.0.86").is_gt());
        assert!(compare("1.9.0", "1.8.0").is_gt());
        assert!(compare("1.8.0", "1.8.0").is_eq());
        assert!(newer(Some("1.9.0"), "1.8.0") && !newer(Some("1.8.0"), "1.9.0") && !newer(None, "1.0.0"));
    }
}
