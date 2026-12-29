//! Recently opened project folders, newest first, kept in `%APPDATA%\pier\recent.json`.

use std::path::{Path, PathBuf};

const MAX: usize = 10;
/// Kept in the file, the folders not there for now among them.
const STORED: usize = 40;

pub fn path() -> PathBuf {
    crate::files::data_dir().join("recent.json")
}

/// Where a conversation with "No folder" runs: an empty folder of Pier's, as Pi always needs one. Made on first use.
pub fn no_folder() -> PathBuf {
    let dir = no_folder_path();
    let _ = std::fs::create_dir_all(&dir); // if it fails, Pi says so when it starts there
    dir
}

fn no_folder_path() -> PathBuf {
    crate::files::data_dir().join("no-folder")
}

/// Whether `folder` is the "No folder" one.
pub fn is_no_folder(folder: &Path) -> bool {
    same(folder, &no_folder_path())
}

/// A missing or unreadable file gives an empty list: it is a convenience, losing it costs one folder pick.
/// Folders that are not there are left out.
pub fn load(file: &Path) -> Vec<PathBuf> {
    present(stored(file).unwrap_or_default())
}

fn present(mut list: Vec<PathBuf>) -> Vec<PathBuf> {
    list.retain(|p| p.is_dir());
    bounded(list)
}

/// The first `MAX` projects. The copies Pi works in apart show under theirs: they take no place here.
fn bounded(mut list: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut projects = 0;
    list.retain(|p| {
        let copy = crate::git::copy_root(p).is_some();
        projects += usize::from(!copy);
        copy || projects <= MAX
    });
    list
}

/// The list as the file has it, the folders not there too: a drive unplugged comes back. An error when the file
/// cannot be read for now: it must not be written over.
fn stored(file: &Path) -> std::io::Result<Vec<PathBuf>> {
    let list: Vec<PathBuf> = match crate::files::read_json(file) {
        Err(e) if e.held => return Err(std::io::Error::other(e.why)),
        read => read.ok().flatten().unwrap_or_default(),
    };
    // One entry per folder, however it was written (a `/` path from Git Bash beside the `\` one).
    let mut out: Vec<PathBuf> = Vec::new();
    for p in list {
        if !out.iter().any(|o| same(o, &p)) {
            out.push(native(&p));
        }
    }
    Ok(out)
}

/// Windows paths ignore case and a trailing separator.
pub fn same(a: &Path, b: &Path) -> bool {
    // `C:/x\y` and `C:\x\y` are one folder on Windows: a Git Bash path must not make a second project.
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    if cfg!(windows) { norm(a) == norm(b) } else { a == b }
}

/// A folder as Windows writes it, `\` between its parts (Git Bash and Pi may write `/`); as it is elsewhere.
pub fn native(folder: &Path) -> PathBuf {
    if cfg!(windows) { PathBuf::from(folder.to_string_lossy().replace('/', "\\")) } else { folder.to_path_buf() }
}

/// Of `list`, what is shown now. The disk is not asked again: a network drive gone would hold the window each time.
fn still(mut list: Vec<PathBuf>, shown: &[PathBuf]) -> Vec<PathBuf> {
    list.retain(|p| shown.iter().any(|s| same(s, p)));
    bounded(list)
}

/// Puts `folder` first, without duplicates, and saves. `shown`: the list as it was. Returns the new one, of at most
/// `MAX`.
pub fn remember(file: &Path, folder: &Path, shown: &[PathBuf]) -> std::io::Result<Vec<PathBuf>> {
    let mut list = stored(file)?;
    list.retain(|p| !same(p, folder));
    list.insert(0, folder.to_path_buf());
    list.truncate(STORED);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Atomic: another Pier window may read or write the list at the same moment.
    crate::files::write_atomic(file, &serde_json::to_vec_pretty(&list)?)?;
    let shown: Vec<PathBuf> = shown.iter().cloned().chain([folder.to_path_buf()]).collect();
    Ok(still(list, &shown))
}

/// Takes `folder` out of the list, and saves. Returns the new list.
pub fn forget(file: &Path, folder: &Path, shown: &[PathBuf]) -> std::io::Result<Vec<PathBuf>> {
    let mut list = stored(file)?;
    list.retain(|p| !same(p, folder));
    crate::files::write_atomic(file, &serde_json::to_vec_pretty(&list)?)?;
    Ok(still(list, shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_no_duplicates_bounded() {
        let root = std::env::temp_dir().join(format!("pier-recent-{}", std::process::id()));
        let file = root.join("recent.json");
        let dirs: Vec<PathBuf> = (0..12).map(|i| root.join(format!("p{i}"))).collect();
        for d in &dirs {
            std::fs::create_dir_all(d).unwrap();
        }
        assert!(load(&file).is_empty(), "no file yet");
        for d in &dirs {
            remember(&file, d, &load(&file)).unwrap();
        }
        let list = remember(&file, &dirs[5], &load(&file)).unwrap();
        assert_eq!(list.len(), MAX);
        assert_eq!(list[0], dirs[5], "reopened folder moves to the top");
        assert_eq!(list.iter().filter(|p| **p == dirs[5]).count(), 1);
        assert_eq!(list[1], dirs[11]);
        let copy = root.join("pier/worktrees/p5/try");
        std::fs::create_dir_all(&copy).unwrap();
        assert_eq!(remember(&file, &copy, &load(&file)).unwrap().len(), MAX + 1, "a copy pushes no project out");
        forget(&file, &copy, &load(&file)).unwrap();

        std::fs::remove_dir(&dirs[11]).unwrap();
        assert!(!load(&file).contains(&dirs[11]), "deleted folders are left out");
        remember(&file, &dirs[0], &load(&file)).unwrap();
        std::fs::create_dir(&dirs[11]).unwrap();
        assert!(load(&file).contains(&dirs[11]), "back once it is there again (a drive plugged in)");
        std::fs::write(&file, "not json").unwrap();
        assert!(load(&file).is_empty(), "a broken file is not fatal");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
