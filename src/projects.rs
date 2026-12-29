//! The sidebar's projects as the user arranged them, kept in `%APPDATA%\pier\projects.json`: their order (dragged, or
//! a new project on top), which ones are folded, and how each looks (its name, icon and colour in Pier). Opening or
//! closing a conversation never moves a project.

use crate::recent::same;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    order: Vec<PathBuf>,
    #[serde(default)]
    opened: Vec<PathBuf>,
    #[serde(default)]
    folded: Vec<PathBuf>,
    /// Conversations pinned at the top of the list, in the order they were pinned.
    #[serde(default)]
    pinned: Vec<Pin>,
    /// The projects given a name, an icon or a colour of their own; kept when a project is removed, so adding its
    /// folder again brings them back.
    #[serde(default)]
    looks: Vec<Look>,
}

impl Stored {
    /// One place per folder, however it was written.
    fn once_each(&mut self) {
        let mut seen: Vec<PathBuf> = Vec::new();
        self.order.retain(|f| {
            let new = !seen.iter().any(|s| same(s, f));
            seen.push(f.clone());
            new
        });
    }
}

/// How a project shows in Pier. Pier's own: Pi and the folder never see it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub folder: PathBuf,
    /// Shown instead of the folder's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One of Pier's project icons by key (`code`, `book`...), instead of the name's first letter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Instead of the one picked from the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// A picture of the user's, over the icon and the colour: a file in `pictures()`, as `import_picture` made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The command that tells whether the project works, run when Pi has changed files; off without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

impl Look {
    fn is_plain(&self) -> bool {
        self.name.is_none() && self.icon.is_none() && self.color.is_none() && self.picture.is_none() && self.check.is_none()
    }

    /// Its picture's file, when it has one.
    pub fn picture_path(&self) -> Option<PathBuf> {
        self.picture.as_deref().map(|p| pictures().join(p))
    }
}

/// The side of a project's picture as kept, in pixels: a mark is at most 26 points, twice that on a sharp screen,
/// with room to spare.
pub const PICTURE_SIDE: u32 = 128;

/// Where the projects' pictures are kept, beside `projects.json`.
pub fn pictures() -> PathBuf {
    path().with_file_name("project-pictures")
}

/// Makes `source` (PNG, JPEG or BMP) a project's picture: the middle square, `PICTURE_SIDE` wide, kept as a PNG in
/// `pictures()`. Returns its file name, new each time (so nothing shows an older one).
pub fn import_picture(source: &Path) -> Result<String, String> {
    let image = image::open(source).map_err(|e| format!("{} can't be read as a picture: {e}", source.display()))?;
    let side = image.width().min(image.height());
    if side == 0 {
        return Err(format!("{} is empty", source.display()));
    }
    let square = image.crop_imm((image.width() - side) / 2, (image.height() - side) / 2, side, side);
    let small =
        if side > PICTURE_SIDE { square.resize_exact(PICTURE_SIDE, PICTURE_SIDE, image::imageops::FilterType::Lanczos3) } else { square };
    let dir = pictures();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let name = format!("{stamp}.png");
    small.to_rgba8().save_with_format(dir.join(&name), image::ImageFormat::Png).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(name)
}

/// Deletes a picture `import_picture` made, once no look shows it.
pub fn drop_picture(name: &str) {
    // Only a plain file name in `pictures()`: never a path from elsewhere.
    if !name.is_empty() && !name.contains(['/', '\\', ':']) && name != ".." {
        let _ = std::fs::remove_file(pictures().join(name));
    }
}

/// The looks, for drawing anywhere (a project's name and mark are drawn from places without the store at hand).
static LOOKS: std::sync::RwLock<Vec<Look>> = std::sync::RwLock::new(Vec::new());

/// Whether the looks were read from the file yet.
static PUBLISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `folder`'s look, if given one. Read from the file on first use, whatever draws first (a tab, the new page).
pub fn look_of(folder: &Path) -> Option<Look> {
    if !PUBLISHED.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = Projects::load(path());
    }
    LOOKS.read().ok()?.iter().find(|l| same(&l.folder, folder)).cloned()
}

/// The command that checks the project at `folder`; for a copy Pi works in apart (a git worktree), its project's.
pub fn check_of(folder: &Path) -> Option<String> {
    let own = |folder: &Path| look_of(folder)?.check;
    own(folder).or_else(|| own(&home_of(folder)?))
}

/// The project a git worktree is a copy of; a repository's own folder for itself, `None` out of git.
pub(crate) fn home_of(folder: &Path) -> Option<PathBuf> {
    let git = std::fs::canonicalize(crate::checkpoint::common_dir(&folder.join(".git"))).ok()?;
    Some(PathBuf::from(git.parent()?.to_string_lossy().trim_start_matches(r"\\?\")))
}

fn publish(looks: &[Look]) {
    if let Ok(mut l) = LOOKS.write() {
        *l = looks.to_vec();
    }
    PUBLISHED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A pinned conversation: Pi's session file, the folder it belongs to, its title when pinned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub file: PathBuf,
    pub folder: PathBuf,
    pub title: String,
}

pub struct Projects {
    file: PathBuf,
    stored: Stored,
}

pub fn path() -> PathBuf {
    crate::recent::path().with_file_name("projects.json")
}

impl Projects {
    /// A missing or broken file (copied aside) starts with no order: projects then come as they are first seen.
    pub fn load(file: PathBuf) -> Self {
        let mut stored: Stored = crate::files::read_json(&file)
            .unwrap_or_else(|e| {
                crate::diag::error(crate::diag::Source::Pier, e.why);
                None
            })
            .unwrap_or_default();
        stored.once_each();
        publish(&stored.looks);
        Self { file, stored }
    }

    /// As `load`, every project folded: Pier starts with the list folded, the user unfolds what they want.
    pub fn load_folded(file: PathBuf) -> Self {
        let mut p = Self::load(file);
        if !p.stored.opened.is_empty() {
            let opened = std::mem::take(&mut p.stored.opened);
            p.stored.folded.extend(opened);
            p.change(|_| ());
        }
        p
    }

    /// `present`, in the user's order; a project never seen goes on top (in the order given) and is remembered.
    pub fn arrange(&mut self, present: &[PathBuf]) -> Vec<PathBuf> {
        let known = |p: &Path, order: &[PathBuf]| order.iter().position(|o| same(o, p));
        let new: Vec<PathBuf> = present.iter().filter(|p| known(p, &self.stored.order).is_none()).cloned().collect();
        if !new.is_empty() {
            self.change(|s| {
                let mut order = new;
                order.append(&mut s.order);
                s.order = order;
                s.once_each();
            });
        }
        let mut out: Vec<PathBuf> = present.to_vec();
        out.sort_by_cached_key(|p| known(p, &self.stored.order));
        out
    }

    /// Puts `folder` just before `before` (at the end when `None`).
    pub fn move_before(&mut self, folder: &Path, before: Option<&Path>) {
        self.change(|s| {
            let order = &mut s.order;
            let Some(from) = order.iter().position(|o| same(o, folder)) else { return };
            let moved = order.remove(from);
            let to = before.and_then(|b| order.iter().position(|o| same(o, b))).unwrap_or(order.len());
            order.insert(to, moved);
        });
    }

    /// Whether the user unfolded (`Some(true)`) or folded the project; `None` if they never did.
    pub fn open_state(&self, folder: &Path) -> Option<bool> {
        if self.stored.opened.iter().any(|f| same(f, folder)) {
            Some(true)
        } else if self.stored.folded.iter().any(|f| same(f, folder)) {
            Some(false)
        } else {
            None
        }
    }

    pub fn set_open(&mut self, folder: &Path, open: bool) {
        if self.open_state(folder) == Some(open) {
            return;
        }
        self.stored.opened.retain(|f| !same(f, folder));
        self.stored.folded.retain(|f| !same(f, folder));
        let list = if open { &mut self.stored.opened } else { &mut self.stored.folded };
        list.push(folder.to_path_buf());
        self.change(|_| ());
    }

    pub fn pinned(&self) -> &[Pin] {
        &self.stored.pinned
    }

    pub fn is_pinned(&self, file: &Path) -> bool {
        self.stored.pinned.iter().any(|p| same(&p.file, file))
    }

    /// Pins the conversation (its title kept fresh if already pinned), or unpins it with `on` false.
    pub fn pin(&mut self, pin: Pin, on: bool) {
        self.change(|s| {
            let at = s.pinned.iter().position(|p| same(&p.file, &pin.file));
            match (at, on) {
                (Some(i), true) => s.pinned[i].title = pin.title,
                (None, true) => s.pinned.push(pin),
                (Some(i), false) => {
                    s.pinned.remove(i);
                }
                (None, false) => {}
            }
        });
    }

    /// This list's own look for `folder` (`look_of`: the last list read, whichever).
    pub fn look(&self, folder: &Path) -> Option<&Look> {
        self.stored.looks.iter().find(|l| same(&l.folder, folder))
    }

    /// Gives `look.folder` that look (a plain one takes its own away).
    pub fn set_look(&mut self, look: Look) {
        self.change(|s| {
            s.looks.retain(|l| !same(&l.folder, &look.folder));
            if !look.is_plain() {
                s.looks.push(look);
            }
        });
        publish(&self.stored.looks);
    }

    /// Takes `folder` out of the list, its pinned conversations too (its look is kept, for when it comes back).
    pub fn forget(&mut self, folder: &Path) {
        self.stored.opened.retain(|f| !same(f, folder));
        self.stored.folded.retain(|f| !same(f, folder));
        self.change(|s| {
            s.pinned.retain(|p| !same(&p.folder, folder));
            s.order.retain(|f| !same(f, folder));
        });
    }

    /// Makes `change` to the list as the file has it now, and saves: another Pier window may have pinned or moved
    /// something since. What is folded stays this window's own. A failed write only costs the change next time.
    fn change(&mut self, change: impl FnOnce(&mut Stored)) {
        let on_disk = crate::files::read_json::<Stored>(&self.file);
        let held = matches!(&on_disk, Err(e) if e.held);
        if let Ok(Some(mut s)) = on_disk {
            s.once_each();
            (s.opened, s.folded) = (std::mem::take(&mut self.stored.opened), std::mem::take(&mut self.stored.folded));
            self.stored = s;
        }
        change(&mut self.stored);
        let save = || {
            if held {
                return Err(std::io::Error::other("another program holds it"));
            }
            self.file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            crate::files::write_atomic(&self.file, &serde_json::to_vec_pretty(&self.stored)?)
        };
        if let Err(e) = save() {
            crate::diag::error(crate::diag::Source::Pier, format!("projects not saved: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The looks are the whole program's: a list read by another test would take the place of this one's.
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn order_is_kept_new_on_top_and_moves_stick() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("pier-projects-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let (a, b, c) = (PathBuf::from("C:/a"), PathBuf::from("C:/b"), PathBuf::from("C:/c"));
        let mut p = Projects::load(file.clone());
        assert_eq!(p.arrange(&[a.clone(), b.clone()]), [a.clone(), b.clone()]);
        assert_eq!(p.arrange(&[b.clone(), a.clone()]), [a.clone(), b.clone()], "a different order of tabs moves nothing");
        assert_eq!(p.arrange(&[a.clone(), b.clone(), c.clone()]), [c.clone(), a.clone(), b.clone()], "a new project on top");
        p.move_before(&c, None);
        p.move_before(&b, Some(&a));
        assert_eq!(p.arrange(&[a.clone(), b.clone(), c.clone()]), [b.clone(), a.clone(), c.clone()]);
        p.set_open(&a, false);
        let p = Projects::load(file.clone());
        assert_eq!((p.open_state(&a), p.open_state(&b)), (Some(false), None), "folding is kept");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn two_windows_keep_each_others_pins() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("pier-two-windows-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let a = PathBuf::from("C:/a");
        let (mut one, mut two) = (Projects::load(file.clone()), Projects::load(file.clone()));
        two.pin(Pin { file: "C:/s.jsonl".into(), folder: a.clone(), title: "s".into() }, true);
        one.arrange(std::slice::from_ref(&a));
        one.set_open(&a, true);
        let now = Projects::load(file.clone());
        assert_eq!((now.pinned().len(), now.open_state(&a)), (1, Some(true)));
        let _ = std::fs::remove_file(&file);
    }

    #[cfg(windows)]
    #[test]
    fn a_list_another_program_holds_is_not_written_over() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        use std::os::windows::fs::OpenOptionsExt;
        let file = std::env::temp_dir().join(format!("pier-held-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let a = PathBuf::from("C:/a");
        Projects::load(file.clone()).pin(Pin { file: "C:/s.jsonl".into(), folder: a.clone(), title: "s".into() }, true);
        // Deleting shared, not reading: the file can be replaced though it cannot be read.
        let held = std::fs::OpenOptions::new().read(true).share_mode(4).open(&file).unwrap();
        Projects::load(file.clone()).arrange(&[a]);
        drop(held);
        assert_eq!(Projects::load(file.clone()).pinned().len(), 1);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_look_is_kept_found_by_name_and_outlives_removal() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("pier-looks-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let folder = PathBuf::from("C:/work/looks-test");
        let mut p = Projects::load(file.clone());
        p.arrange(std::slice::from_ref(&folder));
        p.set_look(Look {
            folder: folder.clone(),
            name: Some("Site".into()),
            icon: Some("code".into()),
            color: Some([1, 2, 3]),
            picture: None,
            check: Some("npm test".into()),
        });
        p.forget(&folder);
        let p = Projects::load(file.clone());
        assert!(p.stored.order.is_empty(), "out of the list");
        assert_eq!(look_of(Path::new("c:/WORK/looks-test/")).and_then(|l| l.color), Some([1, 2, 3]), "kept, found whatever the case");
        assert_eq!(check_of(&folder).as_deref(), Some("npm test"));
        let copy = std::env::temp_dir().join(format!("pier-look-copy-{}", std::process::id()));
        let project = copy.join("project");
        std::fs::create_dir_all(project.join(".git/worktrees/one")).unwrap();
        std::fs::create_dir_all(copy.join("one")).unwrap();
        std::fs::write(project.join(".git/worktrees/one/commondir"), "../..\n").unwrap();
        std::fs::write(copy.join("one/.git"), format!("gitdir: {}\n", project.join(".git/worktrees/one").display())).unwrap();
        let real = std::fs::canonicalize(&project).unwrap().to_string_lossy().trim_start_matches(r"\\?\").into();
        let mut p = p;
        p.set_look(Look { folder: real, check: Some("go test".into()), ..Look::default() });
        assert_eq!(check_of(&copy.join("one")).as_deref(), Some("go test"), "a copy is checked as its project");
        std::fs::remove_dir_all(&copy).unwrap();
        p.set_look(Look { folder: folder.clone(), ..Look::default() });
        assert!(look_of(&folder).is_none(), "a plain look is no look");
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn pins_are_kept_once_and_can_be_taken_off() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let file = std::env::temp_dir().join(format!("pier-pins-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let pin = |t: &str| Pin { file: "C:/s/a.jsonl".into(), folder: "C:/w".into(), title: t.into() };
        let mut p = Projects::load(file.clone());
        p.pin(pin("Notes"), true);
        p.pin(pin("Release notes"), true);
        let p2 = Projects::load(file.clone());
        assert_eq!(p2.pinned(), [pin("Release notes")], "once, with its last title");
        let mut p = p2;
        p.pin(pin("x"), false);
        assert!(!Projects::load(file.clone()).is_pinned(Path::new("C:/s/a.jsonl")));
        let _ = std::fs::remove_file(&file);
    }
}
