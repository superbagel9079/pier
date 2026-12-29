//! A `pi --mode rpc` process spoken to in JSONL over stdio: launch, framing, orderly shutdown.
//! Threads per process: stdout reader, stderr reader, stdin writer. The UI thread never blocks on Pi.

use super::protocol::{Command, Event, read_event};
use crate::command::quiet_command;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub enum Incoming {
    /// With the moment the reader thread got it: Pi's dialog timeouts run from then, not from when the UI looks.
    Event(Event, Instant),
    Stderr(String),
    Exited,
}

pub struct Process {
    child: Child,
    /// Lines for the writer thread; dropping it closes Pi's stdin (orderly shutdown).
    writer: Option<Sender<Vec<u8>>>,
    pub rx: Receiver<Incoming>,
    next_id: u64,
    /// Holds the launcher, the real Pi it starts and everything Pi's tools start; closing it kills them all.
    #[cfg(windows)]
    _job: Option<job::Job>,
}

/// The address of Pier's browser for Pi (`PIER_BROWSER`), set once Pier listens for it: Pi's `pier-browser`
/// server drives the page in Pier's pane through it.
pub static BROWSER: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The Node that Pi's installer brought, if it did.
pub fn bundled_node() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("pi-node/current/node.exe")).filter(|node| node.is_file())
}

/// What Pi's launcher starts, to start it as the launcher does but without it: it stays there doing nothing, with 20 MB,
/// for as long as Pi runs. `None` when the launcher is not the one known here, or something is missing.
fn behind_launcher(agent: &Path) -> Option<PathBuf> {
    let launcher = std::fs::read_to_string(agent.join("bin/pi-launcher.js")).ok()?;
    let known = [
        "spawnSync(process.execPath, [cliPath, ...process.argv.slice(2)], {",
        "env: { ...process.env, PI_MANAGED_INSTALL_ROOT: installRoot },",
        "path.join(releaseDir, \"node_modules\", ...packageName.split(\"/\"))",
    ];
    if !known.iter().all(|line| launcher.contains(line)) {
        return None;
    }
    let version = std::fs::read_to_string(agent.join("install/current-version")).ok()?;
    let version = version.trim();
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return None;
    }
    let package = agent.join("install/releases").join(version).join("node_modules/@earendil-works/pi-coding-agent");
    let about: serde_json::Value = serde_json::from_slice(&std::fs::read(package.join("package.json")).ok()?).ok()?;
    let bin = about["bin"].as_str().or_else(|| about["bin"]["pi"].as_str())?;
    Some(package.join(bin)).filter(|cli| !bin.contains("..") && Path::new(bin).is_relative() && cli.is_file())
}

/// `pi` on Windows is a .ps1/.cmd shim: run node and the launcher directly so no cmd.exe sits in between.
// shortcut: paths are the default managed-install ones, add a setting when another install layout shows up.
fn pi_command() -> process::Command {
    let home = super::sessions::home();
    let mut cmd = quiet_command(bundled_node().unwrap_or_else(|| PathBuf::from("node")));
    let agent = home.join(".pi/agent");
    if let Some(cli) = behind_launcher(&agent) {
        // Node keeps up to 48 MB for what is just made; Pi idles in 95 MB instead of 117 with less, as fast to start.
        cmd.arg("--max-semi-space-size=2").arg(cli).env("PI_MANAGED_INSTALL_ROOT", agent.join("install"));
    } else {
        cmd.arg(agent.join("bin/pi-launcher.js"));
    }
    if let Some(endpoint) = BROWSER.get() {
        cmd.env("PIER_BROWSER", endpoint);
    }
    cmd
}

/// Pi in a console window of its own, for what only its terminal does (signing in with /login).
pub fn open_console() -> std::io::Result<()> {
    let mut cmd = pi_command();
    cmd.arg("-e").arg(models_extension()?); // Pier's accounts: /login lists them
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x10;
        cmd.creation_flags(CREATE_NEW_CONSOLE); // instead of the "no window" of pi_command
    }
    cmd.current_dir(super::sessions::home()).spawn().map(drop)
}

/// `pi --list-models`: Pi's table of the models it has credentials for, with no window.
pub fn list_models() -> std::io::Result<String> {
    let mut cmd = pi_command();
    cmd.arg("-e").arg(models_extension()?).arg("--list-models").stdin(process::Stdio::null()).stderr(process::Stdio::null());
    let out = cmd.current_dir(super::sessions::home()).output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `pi <args>` in `cwd`, with no window, to its end: `pi install`, `pi remove`.
pub fn run(args: &[&str], cwd: &Path) -> std::io::Result<process::Output> {
    let mut cmd = pi_command();
    cmd.args(args).stdin(process::Stdio::null());
    cmd.current_dir(cwd).output()
}

/// As `run`, ended with all it started once `stop` is set.
pub fn run_until(args: &[&str], cwd: &Path, stop: &AtomicBool) -> std::io::Result<process::Output> {
    let mut cmd = pi_command();
    cmd.args(args).current_dir(cwd);
    until(cmd, "", stop)
}

/// `pi <args>` given `input`, away from any project, with Pier's accounts and roles.
pub fn answer(args: &[&str], input: &str, stop: &AtomicBool) -> std::io::Result<process::Output> {
    let mut cmd = pi_command();
    cmd.arg("-e").arg(models_extension()?).args(args).current_dir(super::sessions::home());
    until(cmd, input, stop)
}

/// Python writes to a program that reads it in Windows' old encoding, which has no `✓`, and fails. In a terminal it does
/// not: only what it says and reads there is set, not how it opens files, which would differ from the user's own runs.
pub(crate) fn python_speaks_utf8(cmd: &mut std::process::Command) {
    if std::env::var_os("PYTHONIOENCODING").is_none() {
        cmd.env("PYTHONIOENCODING", "utf-8");
    }
}

/// Runs `cmd` with `input` to its end, or until `stop` is set.
pub(crate) fn until(mut cmd: process::Command, input: &str, stop: &AtomicBool) -> std::io::Result<process::Output> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    let mut job = Some(Job::new()?);
    let mut child = cmd.spawn()?;
    #[cfg(windows)]
    if let Some(job) = &job {
        job.assign(&child)?;
    }
    // All three at once: a pipe holds some 4 KB, and the program would wait for ever on a full one.
    let (mut stdin, input) = (child.stdin.take().expect("piped stdin"), input.as_bytes().to_owned());
    std::thread::spawn(move || stdin.write_all(&input)); // fails if the program ended: what it said tells why
    fn all(mut from: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = from.read_to_end(&mut out);
            out
        })
    }
    let (stdout, stderr) = (all(child.stdout.take().expect("piped stdout")), all(child.stderr.take().expect("piped stderr")));
    while child.try_wait()?.is_none() {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            #[cfg(windows)]
            drop(job.take());
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let status = child.wait()?;
    Ok(process::Output { status, stdout: stdout.join().unwrap_or_default(), stderr: stderr.join().unwrap_or_default() })
}

pub(crate) const APPROVALS_EXTENSION: &str = include_str!("../../extension/pier-approvals.ts");

/// FNV-1a: a stable content fingerprint (not for security, only to name the file after its content).
pub(crate) fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Pier's agents: Pi's `subagent` tool as Pier ships it (supervised, a git worktree per agent run in parallel).
pub(crate) const AGENTS_EXTENSION: &str = include_str!("../../extension/pier-agents.ts");

/// Pier's accounts (a second key or sign-in for a provider) and roles (`pier/auto`, a model for each of its agents).
pub(crate) const MODELS_EXTENSION: &str = include_str!("../../extension/pier-models.ts");

/// Writes Pier's models extension, as `approvals_extension` does.
fn models_extension() -> std::io::Result<PathBuf> {
    extension_file("pier-models", MODELS_EXTENSION)
}

/// Writes Pier's approval extension where Pi can load it, named by content hash so two Pier builds never clash.
// shortcut: old versions' files are never pruned, prune them if the folder ever matters.
fn approvals_extension() -> std::io::Result<PathBuf> {
    extension_file("pier-approvals", APPROVALS_EXTENSION)
}

/// Writes Pier's agents extension, as `approvals_extension` does.
fn agents_extension() -> std::io::Result<PathBuf> {
    extension_file("pier-agents", AGENTS_EXTENSION)
}

fn extension_file(name: &str, source: &str) -> std::io::Result<PathBuf> {
    let dir = crate::files::data_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{name}-{:016x}.ts", fingerprint(source.as_bytes())));
    // Written atomically: another tab's Pi may be loading the file right now.
    if std::fs::read(&path).ok().as_deref() != Some(source.as_bytes()) {
        crate::files::write_atomic(&path, source.as_bytes())?;
    }
    Ok(path)
}

/// Git settings for every command Pi starts, above any repository's own (`GIT_CONFIG_*` has command-line scope).
/// A bare repository found in the working folder is ignored: the agent could write one there (`HEAD`, a `config`
/// with `core.fsmonitor=./x.sh`, `objects/`, `refs/`) and an allowed `git status` would run its script. No
/// fsmonitor hook runs either.
const GIT_HARDENING: [(&str, &str); 2] = [("safe.bareRepository", "explicit"), ("core.fsmonitor", "false")];

/// The `GIT_CONFIG_*` variables that add `GIT_HARDENING` after the `count` entries the user's environment may set.
/// Pier's own git takes them too: the branch chip runs `git status` in any folder opened, before Pi does anything.
pub(crate) fn git_hardening_env(count: Option<&str>) -> Vec<(String, String)> {
    let first = count.and_then(|c| c.trim().parse::<usize>().ok()).unwrap_or(0);
    let mut vars = vec![("GIT_CONFIG_COUNT".to_owned(), (first + GIT_HARDENING.len()).to_string())];
    for (i, (key, value)) in GIT_HARDENING.iter().enumerate() {
        vars.push((format!("GIT_CONFIG_KEY_{}", first + i), (*key).to_owned()));
        vars.push((format!("GIT_CONFIG_VALUE_{}", first + i), (*value).to_owned()));
    }
    vars
}

/// Programs that Pi, its tools or an MCP server start by name.
// shortcut: not `python` (CPython's own sources have a `python.bat` there), nor what else an MCP server may name.
const PLANTED: [&str; 18] = [
    "npx",
    "npm",
    "node",
    "git",
    "gh",
    "glab",
    "tea",
    "pwsh",
    "powershell",
    "bash",
    "where",
    "taskkill",
    "uv",
    "uvx",
    "bun",
    "bunx",
    "deno",
    "docker",
];

/// A program at the top of `folder` with the name of one that Pi, its tools or an MCP server start by name: Windows
/// looks in the folder first, so opening a project someone sent would run it, with no question. The approval
/// extension asks before the model writes one (`PLANTED` there).
fn planted_program(folder: &Path) -> Option<String> {
    let mut files = PLANTED.iter().flat_map(|n| ["exe", "com", "cmd", "bat"].map(|x| format!("{n}.{x}")));
    files.find(|f| cfg!(windows) && folder.join(f).is_file())
}

impl Process {
    /// Always loads Pier's approval extension: no launch without supervision.
    pub fn spawn(extra_args: &[impl AsRef<OsStr>], wake: impl Fn() + Send + Clone + 'static) -> std::io::Result<Self> {
        Self::spawn_in(extra_args, None, wake)
    }

    /// `cwd`: the folder Pi works in; Pier's own when `None`.
    pub fn spawn_in(
        extra_args: &[impl AsRef<OsStr>],
        cwd: Option<&Path>,
        wake: impl Fn() + Send + Clone + 'static,
    ) -> std::io::Result<Self> {
        if let Some(name) = cwd.and_then(planted_program) {
            let why = format!(
                "this folder holds {name}, which Windows would run instead of the real one. Rename or delete it, then open the folder again"
            );
            crate::diag::error(crate::diag::Source::Pi, format!("Pi did not start: {why}"));
            return Err(std::io::Error::other(why));
        }
        let mut cmd = pi_command();
        let approvals = approvals_extension()?;
        let models = models_extension()?;
        cmd.args(["--mode", "rpc", "-e"]).arg(&approvals).arg("-e").arg(agents_extension()?).arg("-e").arg(&models);
        cmd.args(extra_args);
        // Each agent Pier's agents extension starts loads them too: no agent without supervision, every agent with
        // Pier's accounts and roles.
        cmd.env("PIER_APPROVALS_EXTENSION", &approvals).env("PIER_MODELS_EXTENSION", &models);
        let timeout = crate::settings::APPROVAL_TIMEOUT_MS.load(std::sync::atomic::Ordering::Relaxed);
        cmd.env("PIER_APPROVAL_TIMEOUT_MS", timeout.to_string()); // read by the approval extension
        cmd.env("PIER_SETTINGS", crate::settings::path()); // the spending limits, read there at each request
        // It reads and makes documents: `pier document …` (extension/pier-approvals.ts).
        if let Ok(exe) = std::env::current_exe() {
            cmd.env("PIER_EXE", exe);
        }
        cmd.envs(git_hardening_env(std::env::var("GIT_CONFIG_COUNT").ok().as_deref()));
        python_speaks_utf8(&mut cmd);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().inspect_err(|e| crate::diag::error(crate::diag::Source::Pi, format!("Pi did not start: {e}")))?;
        let folder = cwd.map(|d| d.display().to_string()).unwrap_or_else(|| "Pier's folder".into());
        crate::diag::info(crate::diag::Source::Pi, format!("Pi started (process {}) in {folder}", child.id()));
        // shortcut: assigned right after spawn, before node starts Pi, use a suspended start if that gap ever matters.
        #[cfg(windows)]
        let job = job::Job::new().and_then(|j| j.assign(&child).map(|()| j));
        #[cfg(windows)]
        let job = match job {
            Ok(j) => Some(j),
            Err(e) => {
                let _ = child.kill();
                return Err(std::io::Error::other(format!("Job Object: {e}")));
            }
        };
        let (tx, rx) = channel();

        // stdout must be read continuously or Pi blocks on backpressure.
        let stdout = child.stdout.take().expect("piped stdout");
        let (out_tx, out_wake) = (tx.clone(), wake.clone());
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = frame(&buf);
                        if let Some(line) = line {
                            crate::diag::pi_event(line);
                        }
                        let msg = match line.map(read_event) {
                            None => continue,
                            Some(Ok(v)) => Incoming::Event(v, Instant::now()),
                            // Not silent: a shape Pier misreads shows up in the status bar.
                            Some(Err(e)) => {
                                let what = format!("unreadable event ({e}): {}", String::from_utf8_lossy(&buf).trim_end());
                                crate::diag::error(crate::diag::Source::Pi, &what);
                                Incoming::Stderr(what)
                            }
                        };
                        if out_tx.send(msg).is_err() {
                            break;
                        }
                        out_wake();
                    }
                }
            }
            crate::diag::info(crate::diag::Source::Pi, "Pi's output closed: the process ended");
            let _ = out_tx.send(Incoming::Exited);
            out_wake();
        });

        let stderr = child.stderr.take().expect("piped stderr");
        let (err_tx, err_wake) = (tx.clone(), wake.clone());
        std::thread::spawn(move || {
            // By bytes: a line in Windows' own code page (a French cmd's error) is no UTF-8, and must not end the reading.
            for line in BufReader::new(stderr).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).trim_end().to_owned();
                let kind = if line.to_ascii_lowercase().contains("error") { crate::diag::Kind::Error } else { crate::diag::Kind::Info };
                crate::diag::log(crate::diag::Source::Pi, kind, format!("stderr: {line}"));
                if err_tx.send(Incoming::Stderr(line)).is_err() {
                    break;
                }
                err_wake();
            }
        });

        // A big prompt while Pi is busy can block on the pipe: that wait belongs here, not on the UI thread.
        let mut stdin = child.stdin.take().expect("piped stdin");
        let (line_tx, line_rx) = channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for line in line_rx {
                if let Err(e) = stdin.write_all(&line).and_then(|()| stdin.flush()) {
                    crate::diag::error(crate::diag::Source::Pi, format!("cannot write to Pi: {e}"));
                    let _ = tx.send(Incoming::Stderr(format!("cannot write to Pi: {e}")));
                    wake();
                    break;
                }
            }
        });

        Ok(Self {
            child,
            writer: Some(line_tx),
            rx,
            next_id: 0,
            #[cfg(windows)]
            _job: job,
        })
    }

    /// Queues a command for Pi. Fails only once the writer has stopped (Pi gone or its stdin broken).
    /// The id it left with, which Pi's answer repeats.
    pub fn send(&mut self, cmd: &Command) -> std::io::Result<String> {
        let mut cmd = serde_json::to_value(cmd)?;
        // Replies (extension_ui_response) must echo the request id; only commands get a fresh one.
        if cmd.get("id").is_none() {
            self.next_id += 1;
            cmd["id"] = json!(format!("pier-{}", self.next_id));
        }
        crate::diag::approval_answer(&cmd);
        // An answer typed for an extension may be a key or a sign-in address: it is not written down.
        if cmd.get("value").is_none() && crate::diag::wanted(crate::diag::Kind::Detail) {
            crate::diag::detail(crate::diag::Source::Pi, format!("sent: {cmd}"));
        }
        let mut line = serde_json::to_vec(&cmd)?;
        line.push(b'\n');
        let writer = self.writer.as_ref().ok_or(std::io::ErrorKind::BrokenPipe)?;
        writer.send(line).map_err(|_| std::io::Error::from(std::io::ErrorKind::BrokenPipe))?;
        Ok(cmd["id"].as_str().unwrap_or_default().to_owned())
    }

    /// OS id of the launcher, the root of the tab's process tree.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Something a command of Pi's started still runs, a web server for instance: it would end with this Pi.
    pub fn left_something(&self) -> bool {
        #[cfg(windows)]
        return self._job.as_ref().is_none_or(|job| job.strays(self.child.id()));
        #[cfg(not(windows))]
        true
    }

    /// Closes Pi's stdin, its orderly shutdown; `Drop` then waits for the exit.
    fn begin_shutdown(&mut self) {
        self.writer.take();
    }
}

impl Drop for Process {
    /// Closing stdin is Pi's orderly shutdown; after 3 s, the whole process tree is killed (the Job Object goes with it).
    fn drop(&mut self) {
        self.begin_shutdown();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return; // the Job Object still kills whatever Pi's tools left behind
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
pub(crate) use job::Job;

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    };

    /// A Windows Job Object that kills every process in it when its last handle closes (on drop, or when Pier dies).
    pub struct Job(HANDLE);

    // The handle is only used through kernel calls that are safe from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn new() -> std::io::Result<Self> {
            // SAFETY: plain Win32 calls; the handle is checked and owned by `Job`.
            unsafe {
                let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if h.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = Job(h);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(job)
            }
        }

        /// Whether the job holds more than `root` and what it started itself (its MCP servers): a program whose own starter
        /// has ended, as what a shell leaves behind, or a shell. Yes when Windows does not say.
        pub fn strays(&self, root: u32) -> bool {
            // Two counts of 32 bits, then the numbers.
            let mut list = [0usize; 1025];
            let mut all: Vec<(u32, u32, String)> = Vec::new();
            // SAFETY: `list` is as long as said and aligned for what is written there; `entry` says its size, as asked;
            // the snapshot's handle is checked, and closed once.
            unsafe {
                let size = size_of_val(&list) as u32;
                if QueryInformationJobObject(self.0, JobObjectBasicProcessIdList, list.as_mut_ptr().cast(), size, std::ptr::null_mut()) == 0
                {
                    return true;
                }
                let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
                if snapshot == INVALID_HANDLE_VALUE {
                    return true;
                }
                let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut more = Process32FirstW(snapshot, &mut entry) != 0;
                while more {
                    let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
                    all.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
                    more = Process32NextW(snapshot, &mut entry) != 0;
                }
                CloseHandle(snapshot);
            }
            let listed = list[0] >> 32;
            let mut others: Vec<&(u32, u32, String)> =
                all.iter().filter(|p| p.0 != root && list[1..].iter().take(listed).any(|id| *id == p.0 as usize)).collect();
            if others.iter().any(|p| ["bash.exe", "sh.exe", "powershell.exe", "pwsh.exe"].contains(&p.2.as_str())) {
                return true;
            }
            // Those started by `root`, then by these, and so on: what is left has lost its starter.
            let mut known = vec![root];
            while let Some(i) = others.iter().position(|p| known.contains(&p.1)) {
                known.push(others.swap_remove(i).0);
            }
            !others.is_empty()
        }

        /// Puts the process in the job; the processes it starts afterwards join it too.
        pub fn assign(&self, child: &std::process::Child) -> std::io::Result<()> {
            // SAFETY: both handles are valid for the duration of the call.
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: we own the handle; closing the last one kills the job's processes.
            unsafe { CloseHandle(self.0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{Duration, Instant};

        /// What Pi started itself does not keep it awake; what a command left behind does.
        #[test]
        fn a_program_whose_starter_is_gone_is_seen() {
            let ping = |args: &[&str]| std::process::Command::new("cmd").args(args).stdout(std::process::Stdio::null()).spawn().unwrap();
            let mut root = ping(&["/c", "ping -n 60 127.0.0.1 >nul"]);
            let job = Job::new().unwrap();
            job.assign(&root).unwrap();
            std::thread::sleep(Duration::from_millis(500)); // let cmd start ping
            assert!(!job.strays(root.id()), "itself and its ping");
            // Started by this test, which is not in the job: as good as a starter gone.
            let mut left = ping(&["/c", "ping -n 60 127.0.0.1 >nul"]);
            job.assign(&left).unwrap();
            assert!(job.strays(root.id()));
            drop(job);
            let _ = (root.wait(), left.wait());
        }

        /// A grandchild (started by the child, like Pi started by its launcher) dies with the job.
        #[test]
        fn dropping_the_job_kills_the_whole_tree() {
            let mut child = std::process::Command::new("cmd").args(["/c", "ping -n 60 127.0.0.1 >nul"]).spawn().unwrap();
            let job = Job::new().unwrap();
            job.assign(&child).unwrap();
            std::thread::sleep(Duration::from_millis(500)); // let cmd start ping, the grandchild
            let ping_running = || {
                let out = std::process::Command::new("tasklist").args(["/fi", &format!("pid ne {}", std::process::id())]).output().unwrap();
                String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.to_lowercase().starts_with("ping.exe")).count()
            };
            let before = ping_running();
            assert!(before >= 1, "ping should run");
            drop(job);
            let end = Instant::now() + Duration::from_secs(5);
            while ping_running() >= before && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            assert!(ping_running() < before, "the grandchild must die with the job");
            assert!(child.wait().is_ok());
        }
    }
}

/// Split on LF only (never U+2028/U+2029), strip an optional CR, skip blank lines.
fn frame(raw: &[u8]) -> Option<&[u8]> {
    let line = raw.strip_suffix(b"\n").unwrap_or(raw);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    (!line.iter().all(u8::is_ascii_whitespace)).then_some(line)
}

pub fn parse_line<T: DeserializeOwned>(raw: &[u8]) -> Option<serde_json::Result<T>> {
    frame(raw).map(serde_json::from_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pi is started as its launcher does; anything unknown there, and the launcher is used.
    #[test]
    fn pi_starts_without_its_launcher_when_that_one_is_known() {
        let agent = std::env::temp_dir().join(format!("pier-launcher-{}", std::process::id()));
        let package = agent.join("install/releases/1.2.3/node_modules/@earendil-works/pi-coding-agent");
        std::fs::create_dir_all(package.join("dist")).unwrap();
        std::fs::create_dir_all(agent.join("bin")).unwrap();
        let write = |file: &str, text: &str| std::fs::write(agent.join(file), text).unwrap();
        let known = r#"const packageDir = path.join(releaseDir, "node_modules", ...packageName.split("/"));
            spawnSync(process.execPath, [cliPath, ...process.argv.slice(2)], {
            env: { ...process.env, PI_MANAGED_INSTALL_ROOT: installRoot },"#;
        write("bin/pi-launcher.js", known);
        write("install/current-version", "1.2.3\n");
        std::fs::write(package.join("package.json"), r#"{"bin":{"pi":"dist/cli.js"}}"#).unwrap();
        assert_eq!(behind_launcher(&agent), None, "its script is missing");
        std::fs::write(package.join("dist/cli.js"), "").unwrap();
        assert_eq!(behind_launcher(&agent), Some(package.join("dist/cli.js")));
        write("install/current-version", "../releases/1.2.3");
        assert_eq!(behind_launcher(&agent), None, "not a version");
        write("install/current-version", "1.2.3");
        write("bin/pi-launcher.js", "another launcher");
        assert_eq!(behind_launcher(&agent), None);
        std::fs::remove_dir_all(&agent).unwrap();
    }

    #[test]
    fn extension_file_name_follows_its_content() {
        assert_eq!(fingerprint(b"a"), 0xaf63_dc4c_8601_ec8c, "names files older versions of Pier look for");
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
        let p = approvals_extension().unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), APPROVALS_EXTENSION);
        assert!(p.file_name().unwrap().to_string_lossy().starts_with("pier-approvals-"));
        let a = agents_extension().unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), AGENTS_EXTENSION);
        assert!(a.file_name().unwrap().to_string_lossy().starts_with("pier-agents-"));
        let m = models_extension().unwrap();
        assert_eq!(std::fs::read_to_string(&m).unwrap(), MODELS_EXTENSION);
    }

    #[test]
    fn git_hardening_goes_after_the_users_own_entries() {
        let vars = git_hardening_env(None);
        assert!(vars.contains(&("GIT_CONFIG_COUNT".into(), "2".into())));
        assert!(vars.contains(&("GIT_CONFIG_KEY_0".into(), "safe.bareRepository".into())));
        assert!(vars.contains(&("GIT_CONFIG_VALUE_0".into(), "explicit".into())));
        assert!(vars.contains(&("GIT_CONFIG_KEY_1".into(), "core.fsmonitor".into())));
        // The user's environment already sets three: Pier's come fourth and fifth, the user's are kept.
        let vars = git_hardening_env(Some("3"));
        assert!(vars.contains(&("GIT_CONFIG_COUNT".into(), "5".into())));
        assert!(vars.contains(&("GIT_CONFIG_KEY_3".into(), "safe.bareRepository".into())));
        assert!(vars.contains(&("GIT_CONFIG_VALUE_4".into(), "false".into())));
        assert_eq!(git_hardening_env(Some("not a number"))[0].1, "2");
    }

    #[test]
    fn framing_keeps_unicode_separators_and_strips_crlf() {
        let v: serde_json::Value = parse_line("{\"t\":\"a\u{2028}b\"}\r\n".as_bytes()).unwrap().unwrap();
        assert_eq!(v["t"], "a\u{2028}b");
        assert!(parse_line::<serde_json::Value>(b"  \r\n").is_none());
    }

    #[test]
    #[cfg(windows)]
    fn pi_does_not_start_in_a_folder_that_plants_a_program() {
        let dir = std::env::temp_dir().join(format!("pier-planted-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::fs::write(dir.join("git.txt"), "").unwrap();
        assert_eq!(planted_program(&dir), None);
        std::fs::write(dir.join("NPX.cmd"), "").unwrap();
        assert_eq!(planted_program(&dir).as_deref(), Some("npx.cmd"));
        assert!(Process::spawn_in(&[] as &[&str], Some(&dir), || ()).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn planted_names_match_the_extensions() {
        for (source, more) in [(AGENTS_EXTENSION, &[][..]), (APPROVALS_EXTENSION, &["python", "python3", "py"][..])] {
            let line = source.lines().find(|l| l.contains("/^(npx|")).expect("the names in the extension");
            let names: Vec<&str> = line.split(['(', ')']).nth(1).unwrap().split('|').collect();
            assert_eq!(names, [&PLANTED[..], more].concat());
        }
    }
}
