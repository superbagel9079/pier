//! What Pier writes down to find a bug or see what is slow: a line per thing that happened, from Pi, the approvals,
//! the browser, MCP servers, the frames and Pier itself. The last lines are kept in memory (Settings › Diagnostics
//! shows them live) and written to `%LOCALAPPDATA%\Pier\logs`, a file per day, kept for the days the settings say.
//! Keys, tokens and passwords are blanked before anything is kept; nothing is sent anywhere.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// How much is written down. Errors always are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Errors,
    Normal,
    Everything,
}

/// Where a line comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Pier,
    Pi,
    Approvals,
    Browser,
    Mcp,
    Frames,
}

impl Source {
    pub const ALL: [Source; 6] = [Source::Pi, Source::Approvals, Source::Browser, Source::Mcp, Source::Frames, Source::Pier];

    pub fn name(self) -> &'static str {
        match self {
            Source::Pier => "pier",
            Source::Pi => "pi",
            Source::Approvals => "approval",
            Source::Browser => "browser",
            Source::Mcp => "mcp",
            Source::Frames => "frames",
        }
    }
}

/// How much a line matters: an error is always kept, a detail only with Everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Error,
    Info,
    Detail,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Local time, "14:02:11.204".
    pub at: String,
    pub source: Source,
    pub kind: Kind,
    pub text: String,
}

/// Lines kept in memory for the page.
const KEPT: usize = 3000;
/// A longer line is cut (a whole file written by Pi, a page's text).
const LINE_MAX: usize = 2000;

static LEVEL: AtomicU8 = AtomicU8::new(1);
/// Lines kept in memory only (Pier's previews: their made-up lines stay out of the user's files).
static NO_FILES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// From now on, lines are kept in memory only.
pub fn memory_only() {
    NO_FILES.store(true, Ordering::Relaxed);
}
static ERRORS: AtomicU64 = AtomicU64::new(0);
static LINES: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());
/// Today's file, and the day it is for.
static FILE: Mutex<Option<(String, std::fs::File)>> = Mutex::new(None);

pub fn set_level(level: Level) {
    LEVEL.store(level as u8, Ordering::Relaxed);
}

pub fn level() -> Level {
    match LEVEL.load(Ordering::Relaxed) {
        0 => Level::Errors,
        1 => Level::Normal,
        _ => Level::Everything,
    }
}

/// Whether a line of this kind would be kept now: to skip building one that would not.
pub fn wanted(kind: Kind) -> bool {
    match kind {
        Kind::Error => true,
        Kind::Info => level() >= Level::Normal,
        Kind::Detail => level() == Level::Everything,
    }
}

/// Writes a line down, blanked of secrets and cut if long, if the level keeps its kind.
pub fn log(source: Source, kind: Kind, text: impl AsRef<str>) {
    if !wanted(kind) {
        return;
    }
    let (day, at) = now();
    let mut text = redact(text.as_ref().trim_end());
    if text.chars().count() > LINE_MAX {
        let cut: String = text.chars().take(LINE_MAX).collect();
        text = format!("{cut}… (cut, {} characters in all)", text.chars().count());
    }
    let line = Line { at, source, kind, text };
    write_to_file(&day, &line);
    let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
    if lines.len() >= KEPT {
        lines.pop_front();
    }
    lines.push_back(line);
    if kind == Kind::Error {
        ERRORS.fetch_add(1, Ordering::Relaxed);
    }
}

/// How many errors were written down since Pier started.
pub fn error_count() -> u64 {
    ERRORS.load(Ordering::Relaxed)
}

pub fn error(source: Source, text: impl AsRef<str>) {
    log(source, Kind::Error, text);
}

pub fn info(source: Source, text: impl AsRef<str>) {
    log(source, Kind::Info, text);
}

pub fn detail(source: Source, text: impl AsRef<str>) {
    log(source, Kind::Detail, text);
}

/// Today, local, "2026-12-10".
pub fn today() -> String {
    now().0
}

/// The local time now, "14:02:11.204".
pub fn clock() -> String {
    now().1
}

/// The lines kept in memory, oldest first.
pub fn lines() -> Vec<Line> {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

/// The folder the files are in.
pub fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier").join("logs")
}

/// Deletes the files older than `days`; returns the size of those left, in bytes.
pub fn prune(days: u64) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder()) else { return 0 };
    let limit = std::time::Duration::from_secs(days.max(1).saturating_mul(24 * 3600)); // any number from settings.json
    let mut left = 0;
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        let old = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age > limit);
        if old && e.file_name().to_string_lossy().starts_with("pier-") {
            let _ = std::fs::remove_file(e.path());
        } else {
            left += meta.len();
        }
    }
    left
}

fn write_to_file(day: &str, line: &Line) {
    if cfg!(test) || NO_FILES.load(Ordering::Relaxed) {
        return;
    }
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.as_ref().is_none_or(|(d, _)| d != day) {
        let dir = folder();
        let _ = std::fs::create_dir_all(&dir);
        *file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("pier-{day}.log")))
            .ok()
            .map(|f| (day.to_owned(), f));
    }
    if let Some((_, f)) = file.as_mut() {
        let kind = match line.kind {
            Kind::Error => "ERROR ",
            Kind::Info => "",
            Kind::Detail => "· ",
        };
        let _ = writeln!(f, "{} {:<8} {kind}{}", line.at, line.source.name(), line.text);
    }
}

/// Today ("2026-12-10") and the time ("14:02:11.204"), local.
#[cfg(windows)]
fn now() -> (String, String) {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: fills a plain struct.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    (
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        format!("{:02}:{:02}:{:02}.{:03}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds),
    )
}

#[cfg(not(windows))]
fn now() -> (String, String) {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let days = (ms / 86_400_000) as i64;
    let in_day = ms % 86_400_000;
    // Days to a civil date (Howard Hinnant's algorithm), UTC.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{:02}:{:02}:{:02}.{:03}", in_day / 3_600_000, in_day / 60_000 % 60, in_day / 1000 % 60, in_day % 1000),
    )
}

/// Words after which a value is a secret, in JSON (`"apiKey": "…"`), an assignment (`TOKEN=…`) or a header.
const SECRET_NAMES: [&str; 8] = ["key", "token", "secret", "password", "passwd", "authorization", "cookie", "credential"];

/// `text` with what looks like a secret blanked: values named like one, bearer tokens, provider keys (`sk-…`,
/// `ghp_…`, `xoxb-…`) and long runs of base64 (pictures, encoded blobs, shown by their size instead).
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // `https://user:password@host`: who signs in, and with what.
        if chars[i..].starts_with(&[':', '/', '/']) {
            out.push_str("://");
            i += 3;
            let end = chars[i..]
                .iter()
                .position(|c| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\''))
                .map_or(chars.len(), |n| i + n);
            if let Some(at) = chars[i..end].iter().rposition(|c| *c == '@') {
                out.push_str("[hidden]");
                i += at;
            }
            continue;
        }
        // A run of token characters: a word, a key, a blob.
        if is_token(chars[i]) {
            let start = i;
            while i < chars.len() && is_token(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if looks_like_key(&word) {
                out.push_str(&format!("[{}…, hidden]", word.chars().take(4).collect::<String>()));
            } else if word.len() >= 200 {
                out.push_str(&format!("[{} characters of data]", word.len()));
            } else {
                out.push_str(&word);
                let lower = word.to_ascii_lowercase();
                // A secret's name: blank the value that follows its separator.
                // An option's value follows a space alone: `--token abc`.
                let spaced = lower == "bearer" || word.starts_with("--");
                if lower == "bearer" || names_secret(&word) {
                    i = blank_value(&chars, i, &mut out, spaced);
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Whether `name` (a variable, a field, an option) is a secret's.
pub fn names_secret(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_NAMES.iter().any(|n| lower.ends_with(n))
}

fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '.')
}

fn looks_like_key(word: &str) -> bool {
    const PREFIXES: [&str; 23] = [
        "sk-",
        "sk_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "xapp-",
        "AIza",
        "AKIA",
        "gsk_",
        "nvapi-",
        "xai-",
        "csk-",
        "fw_",
        "hf_",
        "npm_",
        "pplx-",
        "tvly-",
    ];
    PREFIXES.iter().any(|p| word.starts_with(p)) && word.len() >= 16
}

/// After a secret's name at `i`: copies the separator (`": "`, `=`, `: `, a space after Bearer) and blanks the value.
fn blank_value(chars: &[char], mut i: usize, out: &mut String, bearer: bool) -> usize {
    let start = i;
    while i < chars.len() && (matches!(chars[i], '"' | '\'' | ':' | '=' | ' ') || (bearer && chars[i] == ' ')) {
        i += 1;
        if i - start > 4 {
            break;
        }
    }
    let sep: String = chars[start..i].iter().collect();
    let has_sep = bearer || sep.contains(':') || sep.contains('=');
    if !has_sep || i >= chars.len() {
        out.push_str(&sep);
        return i;
    }
    out.push_str(&sep);
    let quoted = sep.ends_with('"') || sep.ends_with('\'');
    let value_start = i;
    while i < chars.len()
        && if quoted { !matches!(chars[i], '"' | '\'') } else { !chars[i].is_whitespace() && !matches!(chars[i], ',' | '}' | ';' | '&') }
    {
        i += 1;
    }
    if i > value_start {
        out.push_str("[hidden]");
    }
    // `Authorization: Bearer <token>`: the scheme was the value's first word, the token follows.
    let value: String = chars[value_start..i].iter().collect::<String>().to_ascii_lowercase();
    if !quoted && matches!(value.as_str(), "bearer" | "basic" | "token") {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], ',' | '}' | ';' | '"') {
            i += 1;
        }
    }
    i
}

/// One summary line per Pi event worth knowing about at Normal (and every event, cut, with Everything): from the
/// reader thread, on the raw line Pi wrote.
pub fn pi_event(raw: &[u8]) {
    // A token: nothing to say about it, and parsing the whole answer so far at every token cost O(n²) per answer.
    if !wanted(Kind::Info) || crate::pi::protocol::is_update(raw) {
        return;
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(raw) else { return };
    let kind = v["type"].as_str().unwrap_or("");
    let tool = v["toolName"].as_str().unwrap_or("");
    let source = tool_source(tool);
    match kind {
        "tool_execution_start" => detail(source, format!("{tool} started")),
        "tool_execution_end" => {
            let failed = v["isError"].as_bool().unwrap_or(false);
            let ms = v["durationMs"].as_f64().map(|d| format!(" · {d:.0} ms")).unwrap_or_default();
            if failed {
                let why = first_text(&v["result"]["content"]);
                error(source, format!("{tool} failed{ms}: {why}"));
            } else {
                info(source, format!("{tool} ok{ms}"));
            }
        }
        "message_end" if v["message"]["stopReason"].as_str() == Some("error") => {
            error(Source::Pi, format!("model error: {}", v["message"]["errorMessage"].as_str().unwrap_or("?")));
        }
        "message_end" if v["message"]["role"].as_str() == Some("assistant") => {
            let usage = &v["message"]["usage"];
            let tokens = usage["totalTokens"].as_u64().or_else(|| usage["output"].as_u64()).unwrap_or(0);
            let model = v["message"]["model"].as_str().unwrap_or("");
            info(Source::Pi, format!("answer from {model} · {tokens} tokens"));
        }
        "agent_start" => info(Source::Pi, "run started"),
        "agent_end" => info(Source::Pi, "run ended"),
        "auto_retry_start" => {
            error(Source::Pi, format!("retrying, attempt {}: {}", v["attempt"], v["errorMessage"].as_str().unwrap_or("")))
        }
        "compaction_start" => info(Source::Pi, "making a summary of the conversation"),
        "extension_error" => error(Source::Pi, format!("extension error: {}", v["error"].as_str().unwrap_or(&v.to_string()))),
        "response" if v["success"].as_bool() == Some(false) => {
            error(Source::Pi, format!("{} refused: {}", v["command"].as_str().unwrap_or("command"), v["error"].as_str().unwrap_or("")))
        }
        "extension_ui_request" => approval_request(&v),
        _ => {}
    }
    if wanted(Kind::Detail) {
        detail(Source::Pi, String::from_utf8_lossy(raw));
    }
}

/// An approval asked of Pier, or one decided without asking (Pier's extension tells it).
fn approval_request(v: &serde_json::Value) {
    match v["method"].as_str() {
        Some("confirm") => {
            let message: serde_json::Value = serde_json::from_str(v["message"].as_str().unwrap_or("")).unwrap_or_default();
            let tool = message["tool"].as_str().unwrap_or_else(|| v["title"].as_str().unwrap_or("?"));
            info(Source::Approvals, format!("asked: {tool} {}", message["detail"].as_str().unwrap_or("")));
        }
        Some("notify") => {
            let message: serde_json::Value = serde_json::from_str(v["message"].as_str().unwrap_or("")).unwrap_or_default();
            if let Some(decision) = message["auto"].as_str() {
                let tool = message["tool"].as_str().unwrap_or("?");
                info(Source::Approvals, format!("{decision} without asking ({}): {tool}", message["mode"].as_str().unwrap_or("")));
            }
        }
        _ => {}
    }
}

/// Pier's answer to an approval, from the command it sends.
pub fn approval_answer(command: &serde_json::Value) {
    if command["type"].as_str() != Some("extension_ui_response") {
        return;
    }
    let answer = match command["confirmed"].as_bool() {
        Some(true) => "allowed",
        Some(false) => "denied",
        None => return,
    };
    info(Source::Approvals, format!("answered: {answer}"));
}

/// Pier's browser for its tools, MCP for the others, Pi for its own.
pub fn tool_source(tool: &str) -> Source {
    if tool.starts_with("mcp__pier_browser__") || tool.starts_with("mcp__pier-browser__") {
        Source::Browser
    } else if tool.starts_with("mcp__") {
        Source::Mcp
    } else {
        Source::Pi
    }
}

fn first_text(content: &serde_json::Value) -> String {
    content.as_array().and_then(|parts| parts.iter().find_map(|p| p["text"].as_str())).unwrap_or("").lines().next().unwrap_or("").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_blanked() {
        let r = redact(r#"{"apiKey": "abc123def", "model": "x"}"#);
        assert!(!r.contains("abc123def") && r.contains("\"model\": \"x\""), "{r}");
        assert_eq!(redact("npx -y server --api-key abc123 --verbose"), "npx -y server --api-key [hidden] --verbose");
        assert_eq!(redact("https://mcp.example.com/mcp?apiKey=abc123&x=1"), "https://mcp.example.com/mcp?apiKey=[hidden]&x=1");
        assert!(!redact("got gsk_1234567890abcdefghij").contains("567890"));
        let r = redact("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig");
        assert!(!r.contains("eyJ"), "{r}");
        let r = redact("using sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUV and ghp_1234567890abcdefghij");
        assert!(!r.contains("ABCDEFGHIJ") && !r.contains("1234567890abc"), "{r}");
        assert_eq!(redact("git clone https://bob:hunter2@host/x.git now"), "git clone https://[hidden]@host/x.git now");
        assert_eq!(redact("see https://host/a@b?c"), "see https://host/a@b?c");
        let r = redact("OPENAI_API_KEY=supersecretvalue other=fine");
        assert!(!r.contains("supersecretvalue") && r.contains("other=fine"), "{r}");
        let blob = "A".repeat(5000);
        let r = redact(&format!("image {blob} end"));
        assert!(r.contains("5000 characters of data") && r.len() < 100, "{r}");
        assert_eq!(redact("the key point is clear"), "the key point is clear", "a word alone is not a secret");
    }

    #[test]
    fn tools_go_to_their_source() {
        assert_eq!(tool_source("mcp__pier_browser__browser_click"), Source::Browser);
        assert_eq!(tool_source("mcp__context7__resolve"), Source::Mcp);
        assert_eq!(tool_source("bash"), Source::Pi);
    }
}
