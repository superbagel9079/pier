//! Pier's data folder, and file writes that another Pier window or tab may read at the same moment.

use std::path::{Path, PathBuf};

/// Pier's own folder, `%APPDATA%\pier`: its settings, lists, checkpoints and the extensions it gives Pi.
pub fn data_dir() -> PathBuf {
    // For this library's own tests only: those of src/app and tests/live.rs get the user's folder, and give their own paths.
    if cfg!(test) { std::env::temp_dir().join("pier-tests") } else { users_dir() }
}

fn users_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("pier")
}

/// Writes a temp file next to `path` and renames it over `path`, so a reader never sees half a file. On the disk
/// before the rename: a power cut leaves the old file or the new one, not an empty one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let nth = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed); // two threads may save the same file
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}-{nth}.tmp", std::process::id()));
    std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
}

/// Why `read_json` gave nothing.
#[derive(Debug)]
pub struct Unread {
    /// The file is there but could not be read (another program holds it): it must not be written over. An invalid
    /// one may be, as it was copied aside.
    pub held: bool,
    pub why: String,
}

/// How long a file another program holds is waited for, by steps.
const HELD: [u64; 4] = [10, 30, 60, 100];

/// A file's bytes, tried again for a moment when something holds it (an antivirus, a sync client).
fn read_held(path: &Path) -> std::io::Result<Vec<u8>> {
    for wait in HELD {
        match std::fs::read(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && !path.is_dir() => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    std::fs::read(path)
}

/// A JSON file Pier keeps. `None` when there is none yet. A byte order mark at its start is fine (PowerShell 5.1,
/// Notepad). One that cannot be read as such is copied aside first (`x.invalid.json`), as the next save writes over it;
/// the error says where.
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, Unread> {
    let bytes = match read_held(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Unread { held: true, why: format!("cannot read {}: {e}", path.display()) }),
    };
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).map(Some).map_err(|e| {
        let kept = path.with_extension("invalid.json");
        let note = match std::fs::copy(path, &kept) {
            Ok(_) => format!("; it was kept as {}", kept.display()),
            Err(_) => String::new(),
        };
        Unread { held: false, why: format!("{} is invalid, defaults used: {e}{note}", path.display()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another name, and what the user keeps there would seem lost.
    #[test]
    fn what_pier_keeps_stays_where_it_was() {
        let appdata = std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        assert_eq!(users_dir(), appdata.join("pier"));
        for (path, name) in [
            (crate::settings::path(), "settings.json"),
            (crate::presets::path(), "presets.json"),
            (crate::recent::path(), "recent.json"),
            (crate::checkpoint::dir(), "checkpoints"),
            (crate::session::journal::dir(), "journal"),
            (crate::pi::sessions::holds(), "open"),
        ] {
            assert_eq!(path.as_os_str(), data_dir().join(name).as_os_str());
        }
    }

    #[test]
    fn replaces_content_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("pier-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temp file left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
