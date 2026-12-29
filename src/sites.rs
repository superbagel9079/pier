//! Sites where Pi clicks and types in Pier's browser without asking, in `%APPDATA%\pier\sites.json`
//! (`{"all": false, "sites": ["example.com"]}`). Pier decides with it; Pi's extension only says which sites a gesture is on.

use crate::files::write_atomic;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Sites {
    /// Every site.
    pub all: bool,
    pub sites: Vec<String>,
}

/// `PIER_SITES` points elsewhere (tests).
pub fn path() -> PathBuf {
    std::env::var_os("PIER_SITES").map_or_else(|| crate::files::data_dir().join("sites.json"), Into::into)
}

/// The name of the site in what is written, an address or a name: `https://www.Example.com/a` is `example.com`.
pub fn name(written: &str) -> Option<String> {
    let s = written.trim().to_lowercase();
    let s = s.split_once("://").map_or(s.as_str(), |(_, rest)| rest);
    let host = s.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? };
    let host = host.trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']' | ':');
    (!host.is_empty() && host.chars().all(is_plain)).then(|| host.to_owned())
}

pub fn load(file: &Path) -> Result<Sites, String> {
    match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Sites::default()),
        Err(e) => Err(e.to_string()),
        Ok(bytes) => {
            serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).map_err(|e| format!("{}: {e}", file.display()))
        }
    }
}

/// The file as last read, and when.
static KNOWN: Mutex<Option<(Instant, Result<Sites, String>)>> = Mutex::new(None);

/// The sites allowed, read again each second at most (they are drawn, and asked for each gesture). A file that cannot be
/// read allows none.
pub fn current() -> Result<Sites, String> {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, sites)) = known.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(1)) {
        return sites.clone();
    }
    let sites = load(&path());
    *known = Some((Instant::now(), sites.clone()));
    sites
}

/// Changes the file. A broken one is not overwritten: the user's edits would be lost.
pub fn change(file: &Path, how: impl FnOnce(&mut Sites)) -> Result<(), String> {
    let mut sites = load(file)?;
    how(&mut sites);
    sites.sites.sort();
    sites.sites.dedup();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_atomic(file, &serde_json::to_vec_pretty(&sites).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_kept_by_its_name_and_a_broken_file_is_left() {
        for (written, site) in [
            ("https://www.Example.com:8443/a?b#c", Some("example.com")),
            (" localhost:5173 ", Some("localhost")),
            ("http://[::1]:80/", Some("[::1]")),
            ("https://example.com@evil.org/", Some("evil.org")),
            ("https://", None),
            ("two words", None),
        ] {
            assert_eq!(name(written).as_deref(), site, "{written}");
        }
        let dir = std::env::temp_dir().join(format!("pier-sites-{}", std::process::id()));
        let file = dir.join("sites.json");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&file).unwrap(), Sites::default());
        for site in ["b.org", "a.org", "b.org"] {
            change(&file, |s| s.sites.push(site.into())).unwrap();
        }
        assert_eq!(load(&file).unwrap(), Sites { all: false, sites: vec!["a.org".into(), "b.org".into()] });
        std::fs::write(&file, "{ broken").unwrap();
        assert!(change(&file, |s| s.all = true).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ broken");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
