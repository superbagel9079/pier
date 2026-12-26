//! Pi's saved sessions on disk: Pier lists them, Pi itself reopens them with `--session`. Pier only ever moves one to
//! the Recycle Bin, when the user deletes it.

use serde::Deserialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Titles already read, by file and modification time: finding one reads the whole file, so only changed files are reread.
pub type TitleCache = HashMap<PathBuf, (SystemTime, String, String, Option<PathBuf>)>;

const TITLE_CHARS: usize = 60;

#[derive(Debug, Clone)]
pub struct SavedSession {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub bytes: u64,
    /// First user message, or the file name when there is none yet.
    pub title: String,
    /// The start of Pi's last answer, on one line; empty when it has none.
    pub last: String,
    /// The session it was forked from (Pi's `parentSession`), if it is a fork.
    pub parent: Option<PathBuf>,
}

/// The session `path` was forked from: Pi writes it in the file's first line, its header.
pub fn parent_of(path: &Path) -> Option<PathBuf> {
    let file = std::fs::File::open(path).ok()?;
    let mut first = String::new();
    BufReader::new(file).read_line(&mut first).ok()?;
    let header: serde_json::Value = serde_json::from_str(&first).ok()?;
    (header["type"] == "session").then(|| header["parentSession"].as_str().map(PathBuf::from)).flatten()
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default())
}

/// Pi's folder name for a cwd: separators and `:` become `-`, wrapped in `--`.
// shortcut: default session dir only (ignores `--session-dir` and settings), read Pi's setting if someone moves it.
pub fn dir_for(cwd: &Path) -> PathBuf {
    super::config::agent_dir().join("sessions").join(dir_name(&cwd.to_string_lossy()))
}

/// A path as Pi writes it: without the verbatim `\\?\` prefix Windows gives a canonical one.
pub(super) fn plain(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    }
}

/// As Pi names it after its plain cwd: no trailing separator but a drive's or a share's own, one leading separator
/// dropped. Case does not matter.
fn dir_name(cwd: &str) -> String {
    let plain = plain(cwd);
    let s = plain.trim_end_matches(['/', '\\']);
    let share_root = s.starts_with(r"\\") && s[2..].split(['/', '\\']).count() == 2;
    let root = if s.ends_with(':') || share_root { "-" } else { "" };
    let name = s.strip_prefix(['/', '\\']).unwrap_or(s).replace(['/', '\\', ':'], "-");
    format!("--{name}{root}--")
}

/// Holds a conversation for as long as the file returned lives: two Pi writing one conversation lose messages, and
/// each Pier window only knows its own tabs. `WouldBlock`: another window has it. `dir`: where the holds are.
// shortcut: the empty lock files stay, one per conversation ever opened; clear those no window holds if they add up.
pub fn hold(dir: &Path, session: &Path) -> std::io::Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    // Over the whole path: the same name from every version of Pier.
    let path = session.to_string_lossy().to_lowercase();
    let hash = super::process::fingerprint(path.as_bytes());
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(dir.join(format!("{hash:016x}.lock")))?;
    file.try_lock()?;
    Ok(file)
}

/// Where the conversations open in a window are held.
pub fn holds() -> PathBuf {
    crate::files::data_dir().join("open")
}

/// Moves a saved session to the Recycle Bin (deleted for good elsewhere): the one thing Pier writes in Pi's folder,
/// on the user's confirmed Delete, and it can be put back from the bin.
pub fn to_recycle_bin(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW,
        };
        // A list of paths, each ended by a nul, the list by another.
        let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
        let mut op = SHFILEOPSTRUCTW {
            hwnd: std::ptr::null_mut(),
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            pTo: std::ptr::null(),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
            fAnyOperationsAborted: 0,
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: std::ptr::null(),
        };
        // SAFETY: `from` is a double-nul-terminated wide string that outlives the call; the struct is fully set.
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 || op.fAnyOperationsAborted != 0 {
            return Err(std::io::Error::other(format!("Windows could not move it to the Recycle Bin (code {code})")));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    std::fs::remove_file(path)
}

/// Sessions saved for `cwd`, newest first, at most `max`.
pub fn list(cwd: &Path, max: usize) -> Vec<SavedSession> {
    list_cached(cwd, max, &mut TitleCache::new())
}

/// Like `list`, reading only the files that are new or changed since they went into `cache`.
pub fn list_cached(cwd: &Path, max: usize, cache: &mut TitleCache) -> Vec<SavedSession> {
    list_dir(&dir_for(cwd), max, cache)
}

fn list_dir(folder: &Path, max: usize, cache: &mut TitleCache) -> Vec<SavedSession> {
    let Ok(dir) = std::fs::read_dir(folder) else { return vec![] };
    let mut files: Vec<(PathBuf, SystemTime, u64)> = dir
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|p| {
            let meta = p.metadata().ok()?;
            Some((p, meta.modified().ok()?, meta.len()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files.truncate(max);
    files
        .into_iter()
        .map(|(path, modified, bytes)| {
            let (title, last, parent) = match cache.get(&path) {
                Some((at, title, last, parent)) if *at == modified => (title.clone(), last.clone(), parent.clone()),
                _ => {
                    let (title, last) = title_of(&path);
                    let parent = parent_of(&path);
                    cache.insert(path.clone(), (modified, title.clone(), last.clone(), parent.clone()));
                    (title, last, parent)
                }
            };
            SavedSession { title, last, path, modified, bytes, parent }
        })
        .collect()
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    message: Option<super::protocol::Message>,
    /// Set on `session_info` entries.
    #[serde(default)]
    name: Option<String>,
}

fn shorten(text: &str) -> String {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    crate::text::shorten(first, TITLE_CHARS)
}

/// A saved session's title, when it was last written and its size: what is shown while it opens.
pub fn about(path: &Path) -> Option<(String, std::time::SystemTime, u64)> {
    let meta = path.metadata().ok()?;
    Some((title_of(path).0, meta.modified().ok()?, meta.len()))
}

/// The session's name (its last `session_info` entry) if it has one, else its first user message; and the start of
/// Pi's last answer. Only lines that can hold these are parsed (the last answer once, at the end): files can be large.
fn title_of(path: &Path) -> (String, String) {
    let fallback = || path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(file) = std::fs::File::open(path) else { return (fallback(), String::new()) };
    let (mut name, mut first_prompt, mut last_answer) = (None, None, None);
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if line.contains(r#""role":"assistant""#) && line.contains(r#""type":"text""#) {
            last_answer = Some(line);
            continue;
        }
        let maybe_name = line.contains(r#""type":"session_info""#);
        let maybe_prompt = first_prompt.is_none() && line.contains(r#""role":"user""#);
        if !maybe_name && !maybe_prompt {
            continue;
        }
        let Ok(l) = serde_json::from_str::<Line>(&line) else { continue };
        if l.kind == "session_info" {
            name = l.name.filter(|n| !n.trim().is_empty()); // a later entry without a name clears it
        } else if let Some(m) = l.message
            && m.role == super::protocol::Role::User
        {
            first_prompt = Some(shorten(&crate::attach::titled(&m.content.text())));
        }
    }
    let last = last_answer
        .and_then(|l| serde_json::from_str::<Line>(&l).ok()?.message)
        .map(|m| m.content.text().split_whitespace().collect::<Vec<_>>().join(" "))
        .map(|t| crate::text::shorten(&t, LAST_CHARS))
        .unwrap_or_default();
    (name.map(|n| shorten(&n)).or(first_prompt).unwrap_or_else(fallback), last)
}

/// Characters kept of the last answer: more than a row shows, it fades out.
const LAST_CHARS: usize = 120;

/// Characters shown on each side of a match.
const SNIPPET_SIDE: usize = 40;

/// The first user or assistant message of the session containing `query` (case-insensitive), as a one-line excerpt
/// around the match; `None` when no message has it. Tool calls, tool output and thinking are not searched.
pub fn search(path: &Path, query: &str) -> Option<String> {
    let q = query.to_lowercase();
    // Written as they are in the file, so a line without the words is not parsed. JSON writes `"` and `\` otherwise.
    let as_written = !q.contains(['"', '\\']);
    let file = std::fs::File::open(path).ok()?;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if !line.contains(r#""type":"message""#) || !(line.contains(r#""role":"user""#) || line.contains(r#""role":"assistant""#)) {
            continue;
        }
        if as_written && !line.to_lowercase().contains(&q) {
            continue;
        }
        let Some(m) = serde_json::from_str::<Line>(&line).ok().and_then(|l| l.message) else { continue };
        if let Some(s) = snippet(&m.content.text(), &q) {
            return Some(s);
        }
    }
    None
}

/// `text` around the first match of the lowercase `q`, on one line.
fn snippet(text: &str, q: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let at = lower.find(q)?;
    // Positions in `lower` match `text` only if every character keeps its byte length when lowercased.
    // Otherwise the excerpt is shown in lowercase rather than cut mid-character.
    let same_offsets = text.chars().all(|c| {
        let mut l = c.to_lowercase();
        matches!((l.next(), l.next()), (Some(x), None) if x.len_utf8() == c.len_utf8())
    });
    let source = if same_offsets { text } else { lower.as_str() };
    let before: String = source[..at].chars().rev().take(SNIPPET_SIDE).collect::<Vec<_>>().into_iter().rev().collect();
    let rest: String = source[at..].chars().take(q.chars().count() + SNIPPET_SIDE).collect();
    let lead = if before.chars().count() < source[..at].chars().count() { "…" } else { "" };
    let tail = if rest.len() < source.len() - at { "…" } else { "" };
    Some(format!("{lead}{before}{rest}{tail}").split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_fork_names_the_session_it_came_from() {
        let dir = std::env::temp_dir().join(format!("pier-fork-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fork = dir.join("fork.jsonl");
        std::fs::write(&fork, r#"{"type":"session","version":3,"id":"b","parentSession":"C:/s/a.jsonl"}"#.to_owned() + "\n").unwrap();
        let plain = dir.join("plain.jsonl");
        std::fs::write(&plain, r#"{"type":"session","version":3,"id":"a"}"#.to_owned() + "\n").unwrap();
        assert_eq!(parent_of(&fork), Some(PathBuf::from("C:/s/a.jsonl")));
        assert_eq!(parent_of(&plain), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn titles_are_cached_until_the_file_changes() {
        let dir = std::env::temp_dir().join(format!("pier-titles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.jsonl");
        std::fs::write(&file, r#"{"type":"message","message":{"role":"user","content":"first"}}"#).unwrap();
        let mut cache = TitleCache::new();
        assert_eq!(list_dir(&dir, 5, &mut cache)[0].title, "first");

        let at = std::fs::metadata(&file).unwrap().modified().unwrap();
        cache.insert(file.clone(), (at, "from cache".into(), String::new(), None));
        assert_eq!(list_dir(&dir, 5, &mut cache)[0].title, "from cache", "unchanged file: not read again");

        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&file, r#"{"type":"message","message":{"role":"user","content":"second"}}"#).unwrap();
        assert_eq!(list_dir(&dir, 5, &mut cache)[0].title, "second", "changed file: read again");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn search_finds_messages_not_tool_output() {
        let path = std::env::temp_dir().join(format!("pier-search-{}.jsonl", std::process::id()));
        std::fs::write(
            &path,
            concat!(
                r#"{"type":"message","message":{"role":"user","content":"Fix the PARSER please"}}"#,
                "\n",
                r#"{"type":"message","message":{"role":"toolResult","toolName":"bash","content":[{"type":"text","text":"zebra in a log"}]}}"#,
                "\n",
                r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"Done.\nThe tokenizer now handles nested quotes, which the old parser choked on."}]}}"#,
                "\n",
            ),
        )
        .unwrap();
        assert_eq!(search(&path, "parser").as_deref(), Some("Fix the PARSER please"), "case-insensitive, first match");
        assert_eq!(search(&path, "TOKENIZER").as_deref(), Some("Done. The tokenizer now handles nested quotes, which the ol…"));
        assert_eq!(search(&path, "zebra"), None, "tool output is not searched");
        let quoted = r#"{"type":"message","message":{"role":"user","content":"Open \"C:\\Été\" now"}}"#;
        std::fs::write(&path, quoted).unwrap();
        for words in [r#""c:"#, r"C:\été", "éTÉ", "now"] {
            assert!(search(&path, words).is_some(), "{words}, however JSON writes it");
        }
        let long = format!("{}needle{}", "a".repeat(100), "b".repeat(100));
        // 'ẞ' (3 bytes) lowercases to 'ß' (2) and 'İ' (2) to 'i̇' (3): same total length, shifted positions.
        assert!(snippet("ẞİ needle", "needle").unwrap().contains("needle"), "no panic on shifted positions");
        let s = snippet(&long, "needle").unwrap();
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("needle"), "{s}");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn dir_name_matches_pi() {
        let d = dir_for(Path::new(r"C:\Users\leo\Downloads\brainstorming\pier"));
        assert_eq!(d.file_name().unwrap(), "--C--Users-leo-Downloads-brainstorming-pier--");
        assert_eq!(dir_for(Path::new("/home/a/b")).file_name().unwrap(), "--home-a-b--");
        assert_eq!(d, dir_for(Path::new(r"C:\Users\leo\Downloads\brainstorming\pier\")), "trailing separator");
        assert_eq!(d, dir_for(Path::new(r"\\?\C:\Users\leo\Downloads\brainstorming\pier")), "verbatim prefix");
    }

    #[test]
    fn title_is_the_first_user_message() {
        let path = std::env::temp_dir().join(format!("pier-title-{}.jsonl", std::process::id()));
        std::fs::write(
            &path,
            concat!(
                r#"{"type":"session","version":3,"id":"x","cwd":"/p"}"#,
                "\n",
                r#"{"type":"message","message":{"role":"system","content":""}}"#,
                "\n",
                r#"{"type":"message","message":{"role":"user","content":[{"type":"text","text":"\nfix the build\nplease"}]}}"#,
                "\n",
                r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"Looking."}]}}"#,
                "\n",
                r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"Fixed:\n  the import was missing."}]}}"#,
                "\n",
            ),
        )
        .unwrap();
        assert_eq!(title_of(&path), ("fix the build".to_owned(), "Fixed: the import was missing.".to_owned()), "and the last answer");
        let named = concat!(
            r#"{"type":"message","message":{"role":"user","content":"ls"}}"#,
            "\n",
            r#"{"type":"session_info","id":"a","name":"Old name"}"#,
            "\n",
            r#"{"type":"message","message":{"role":"user","content":"again"}}"#,
            "\n",
            r#"{"type":"session_info","id":"b","name":"Parser rewrite"}"#,
            "\n",
        );
        std::fs::write(&path, named).unwrap();
        assert_eq!(title_of(&path).0, "Parser rewrite", "the last name wins over the first prompt");
        std::fs::write(&path, r#"{"type":"session","version":3}"#).unwrap();
        assert_eq!(title_of(&path), (path.file_stem().unwrap().to_string_lossy().into_owned(), String::new()));

        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_conversation_is_held_by_one_window_at_a_time() {
        let dir = std::env::temp_dir().join(format!("pier-holds-{}", std::process::id()));
        let file = Path::new(r"\\?\C:\Users\me\.pi\agent\sessions\a.jsonl");
        let first = hold(&dir, file).unwrap();
        let again = hold(&dir, Path::new(r"\\?\c:\users\me\.pi\agent\sessions\a.jsonl"));
        assert_eq!(again.unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
        assert!(hold(&dir, Path::new(r"\\?\C:\Users\me\.pi\agent\sessions\b.jsonl")).is_ok(), "another one is free");
        drop(first);
        assert!(hold(&dir, file).is_ok(), "let go with its tab");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn folders_are_named_as_pi_names_them() {
        for (cwd, name) in [
            (r"C:\work\blog", "--C--work-blog--"),
            (r"\\?\C:\work\blog\", "--C--work-blog--"),
            (r"D:\", "--D----"),
            (r"\\nas\share\blog", "---nas-share-blog--"),
            (r"\\?\UNC\nas\share\blog", "---nas-share-blog--"),
            (r"\\nas\share", "---nas-share---"),
            ("/home/me", "--home-me--"),
        ] {
            assert_eq!(dir_name(cwd), name, "{cwd}");
        }
    }
}
